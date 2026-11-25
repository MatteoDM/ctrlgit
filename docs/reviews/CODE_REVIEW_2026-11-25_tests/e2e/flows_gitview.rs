//! Exploratory tests of the review of 2026-11-25 (reviewer `gitview`).

#[allow(unused_imports)]
use super::*;

/// How many files `slow` adds; each one git writes takes a fifth of a second.
const SLOW_FILES: usize = 40;

/// The fixture with a branch `slow` that adds [`SLOW_FILES`] files under `many/` and appends a
/// line to `a.txt`. On `main` the user has changed the first line of `a.txt` (a change git
/// refuses to carry over, so the checkout goes through the autostash) and `dir/b.txt` (the
/// fixture's own change).
fn slow_branch_over_the_users_change(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    // The fixture's change of dir/b.txt is carried by the checkout.
    git(&repo, &["stash", "-q"]);
    git(&repo, &["checkout", "-q", "-b", "slow"]);
    fs::create_dir_all(repo.join("many")).unwrap();
    for i in 0..SLOW_FILES {
        fs::write(
            repo.join(format!("many/f{i:02}.txt")),
            format!("slow {i}\n"),
        )
        .unwrap();
    }
    fs::write(repo.join("a.txt"), "one\ntwo\nslow\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "slow"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["stash", "pop", "-q"]);
    // The user's own change, in a hunk of its own: a stash pop on `slow` merges it cleanly.
    fs::write(repo.join("a.txt"), "zero\none\ntwo\n").unwrap();
    repo
}

/// A checkout of `slow` with the autostash, cancelled once git has written a few files.
fn cancel_a_slow_autostash_checkout(d: &mut Driver, repo: &Path) {
    d.run_until("the repository", |app| !app.is_refreshing);
    assert!(d.app.config.checkout_autostash, "on by default");
    fs::write(repo.join(".git/info/attributes"), "many/* filter=slow\n").unwrap();
    git(repo, &["config", "filter.slow.smudge", "sleep 0.2; cat"]);
    let written = |repo: &Path| {
        (0..SLOW_FILES)
            .filter(|i| repo.join(format!("many/f{i:02}.txt")).is_file())
            .count()
    };
    d.app.checkout_branch("slow");
    d.run_until("git writing the files", |_| written(repo) >= 3);
    d.click_label("Cancel");
    d.run_until("what the cancel left", |app| {
        app.local_jobs_pending == 0
            && !app.is_refreshing
            && status_text(app).contains("git had already changed")
    });
    d.settle();
    assert_eq!(d.dialog_title().as_deref(), Some("Checkout Cancelled"));
    assert!(
        status_text(&d.app).contains("Your own changes are kept in the stash"),
        "{}",
        status_text(&d.app)
    );
}

fn stash_count(repo: &Path) -> usize {
    git_output(repo, &["stash", "list"]).lines().count()
}

fn git_output(repo: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("run git");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// *Finish Checking Out* after a checkout with the autostash was cancelled: the dialog promises
/// the checkout "carrying the user's changes as any checkout does" (module `half_done`). A
/// checkout of `slow` that is not cancelled brings `a.txt`'s first line and `dir/b.txt` along;
/// Finish leaves them in the autostash, and the status does not say so.
#[test]
fn gitview_finish_after_a_cancelled_autostash_checkout_brings_the_users_changes() {
    run_isolated!(
        "gitview_finish_after_a_cancelled_autostash_checkout_brings_the_users_changes",
        |area| {
            let repo = slow_branch_over_the_users_change(area);
            let mut d = Driver::open(&repo);
            cancel_a_slow_autostash_checkout(&mut d, &repo);
            assert_eq!(stash_count(&repo), 1, "the autostash");
            d.click_label("Finish Checking Out 'slow'");
            d.run_until("the checkout finished", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some("slow")
            });
            let status = status_text(&d.app);
            let a = fs::read_to_string(repo.join("a.txt")).unwrap();
            let b = fs::read_to_string(repo.join("dir/b.txt")).unwrap();
            eprintln!(
                "status: {status}\na.txt: {a:?}\ndir/b.txt: {b:?}\nstashes: {}",
                stash_count(&repo)
            );
            assert!(
                a == "zero\none\ntwo\nslow\n" && b == "bee changed\n" && stash_count(&repo) == 0,
                "after Finish the user's changes are neither in the files nor named by the \
                 status: a.txt {a:?}, dir/b.txt {b:?}, status {status:?}, {} stash(es)",
                stash_count(&repo)
            );
        }
    );
}

/// *Put Back 'main'* after a checkout with the autostash was cancelled: the status says "'main'
/// is as it was before the checkout", but the user's own changes stay in the autostash.
#[test]
fn gitview_put_back_after_a_cancelled_autostash_checkout_is_as_it_was() {
    run_isolated!(
        "gitview_put_back_after_a_cancelled_autostash_checkout_is_as_it_was",
        |area| {
            let repo = slow_branch_over_the_users_change(area);
            let mut d = Driver::open(&repo);
            cancel_a_slow_autostash_checkout(&mut d, &repo);
            d.click_label("Put Back 'main'");
            d.run_until("the files put back", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && status_text(app).starts_with("Put back")
            });
            let status = status_text(&d.app);
            let a = fs::read_to_string(repo.join("a.txt")).unwrap();
            let b = fs::read_to_string(repo.join("dir/b.txt")).unwrap();
            eprintln!(
                "status: {status}\na.txt: {a:?}\ndir/b.txt: {b:?}\nstashes: {}",
                stash_count(&repo)
            );
            assert!(
                (a == "zero\none\ntwo\n" && b == "bee changed\n") || status.contains("stash"),
                "\"as it was before the checkout\" without the user's changes: a.txt {a:?}, \
                 dir/b.txt {b:?}, status {status:?}"
            );
        }
    );
}
