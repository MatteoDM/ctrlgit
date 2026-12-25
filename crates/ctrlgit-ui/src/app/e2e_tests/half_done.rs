//! An action that checks out, stopped part way: what *Put Back* and *Finish* do for each of them,
//! what is said once git had switched, a checkout that failed, and a CtrlGit closed meanwhile.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::hooks::{idle, open};
use super::*;

const FILES: usize = 40;

/// `main`, with `slow` a commit ahead of it that adds `many/` and changes `a.txt`; on `main` the
/// user's own changes to `a.txt` and `dir/b.txt`.
fn slow_repo(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["stash", "-q"]);
    git(&repo, &["checkout", "-q", "-b", "slow"]);
    fs::create_dir_all(repo.join("many")).unwrap();
    for i in 0..FILES {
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
    fs::write(repo.join("a.txt"), "MY WORK\none\ntwo\n").unwrap();
    git(&repo, &["config", "filter.slow.smudge", "sleep 0.2; cat"]);
    repo
}

fn slow_down(repo: &Path) {
    fs::write(repo.join(".git/info/attributes"), "many/* filter=slow\n").unwrap();
}

fn written(repo: &Path) -> usize {
    (0..FILES)
        .filter(|i| repo.join(format!("many/f{i:02}.txt")).is_file())
        .count()
}

fn read(repo: &Path, path: &str) -> String {
    fs::read_to_string(repo.join(path)).unwrap_or_else(|error| format!("<{error}>"))
}

fn stashes(repo: &Path) -> usize {
    git_stdout(repo, &["stash", "list"]).lines().count()
}

fn dialog(d: &mut Driver, modal: PromptModal, button: &str) {
    let root = d.app.repo_root.clone();
    d.app.open_dialog(root, modal);
    d.settle();
    d.click_label(button);
}

/// Cancels once git has written a few files, and waits for the dialog.
fn cancel_when_writing(d: &mut Driver, repo: &Path) {
    let at = repo.to_path_buf();
    d.run_until("git writing the files", move |_| written(&at) >= 3);
    d.click_label("Cancel");
    d.run_until("what the cancel left", |app| {
        idle(app) && app.prompt_modal.is_some()
    });
    d.settle();
}

/// `button`, then every job of it ended.
fn answer(d: &mut Driver, button: &str) {
    d.click_label(button);
    d.run_until("the answer", |app| idle(app) && app.reads_pending == 0);
    d.settle();
}

fn new_branch(at: &str) -> PromptModal {
    PromptModal::CreateBranch {
        at: at.into(),
        name: "topic".into(),
    }
}

#[test]
fn branch_create__e2e_one_cancelled_part_way_is_put_back_or_finished() {
    run_isolated!(
        "branch_create__e2e_one_cancelled_part_way_is_put_back_or_finished",
        |area| {
            let repo = slow_repo(area);
            let mut d = open(&repo);
            slow_down(&repo);
            dialog(&mut d, new_branch("slow"), "Create & Check Out");
            cancel_when_writing(&mut d, &repo);
            answer(&mut d, "Put Back 'main'");
            let said = status_text(&d.app);
            assert_eq!(written(&repo), 0, "{said}");
            assert_eq!(read(&repo, "a.txt"), "MY WORK\none\ntwo\n", "{said}");
            assert_eq!(stashes(&repo), 0, "{said}");

            dialog(&mut d, new_branch("slow"), "Create & Check Out");
            cancel_when_writing(&mut d, &repo);
            git(&repo, &["config", "filter.slow.smudge", "cat"]);
            answer(&mut d, "Finish Creating 'topic'");
            let said = status_text(&d.app);
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "topic",
                "{said}"
            );
            assert_eq!(written(&repo), FILES, "{said}");
            assert_eq!(read(&repo, "a.txt"), "MY WORK\none\ntwo\nslow\n", "{said}");
            assert_eq!(stashes(&repo), 0, "{said}");
        }
    );
}

#[test]
fn branch_reset_to_remote__e2e_one_cancelled_part_way_is_put_back_or_finished() {
    run_isolated!(
        "branch_reset_to_remote__e2e_one_cancelled_part_way_is_put_back_or_finished",
        |area| {
            let repo = slow_repo(area);
            git(
                &repo,
                &["remote", "add", "origin", "https://example.invalid/r.git"],
            );
            git(&repo, &["update-ref", "refs/remotes/origin/main", "slow"]);
            let mut d = open(&repo);
            slow_down(&repo);
            let reset = || PromptModal::ResetLocalToRemote {
                branch: "main".into(),
                remote_branch: "origin/main".into(),
                ahead: 0,
                behind: 1,
                current: true,
            };
            dialog(&mut d, reset(), "Reset Local to Here");
            cancel_when_writing(&mut d, &repo);
            answer(&mut d, "Put Back 'main'");
            let said = status_text(&d.app);
            assert_eq!(written(&repo), 0, "{said}");
            assert_eq!(read(&repo, "a.txt"), "MY WORK\none\ntwo\n", "{said}");

            dialog(&mut d, reset(), "Reset Local to Here");
            cancel_when_writing(&mut d, &repo);
            git(&repo, &["config", "filter.slow.smudge", "cat"]);
            answer(&mut d, "Finish Resetting 'main'");
            let said = status_text(&d.app);
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "main"]),
                git_stdout(&repo, &["rev-parse", "slow"]),
                "{said}"
            );
            assert_eq!(read(&repo, "a.txt"), "MY WORK\none\ntwo\nslow\n", "{said}");
            assert_eq!(stashes(&repo), 0, "{said}");
        }
    );
}

/// The hook runs once git has switched: *Checkout cancelled* alone read as if nothing had been.
#[test]
fn branch_checkout__e2e_cancelled_after_the_switch_names_the_stash() {
    run_isolated!(
        "branch_checkout__e2e_cancelled_after_the_switch_names_the_stash",
        |area| {
            let repo = slow_repo(area);
            let ran = repo.join(".git/hook-ran");
            super::hooks::hook(&repo, "post-checkout", ": > .git/hook-ran; exec sleep 60");
            let mut d = open(&repo);
            d.app.checkout_branch("slow");
            d.run_until("the hook", |_| ran.exists());
            d.click_label("Cancel");
            d.run_until("the cancel", idle);
            d.settle();
            let said = status_text(&d.app);
            assert!(
                said.starts_with(
                    "Checkout cancelled, but git had already switched to 'slow'. Your own changes \
                     are kept in the stash"
                ),
                "{said}"
            );
            assert!(said.ends_with("apply it to have them back."), "{said}");
            assert_eq!(stashes(&repo), 1);
            assert!(d.dialog_title().is_none(), "{:?}", d.dialog_title());
        }
    );
}

/// Tried again without this, it put git's own files in a second stash.
#[test]
fn branch_checkout__e2e_one_that_fails_part_way_offers_to_put_back() {
    run_isolated!(
        "branch_checkout__e2e_one_that_fails_part_way_offers_to_put_back",
        |area| {
            let repo = slow_repo(area);
            git(&repo, &["config", "filter.slow.smudge", "false"]);
            git(&repo, &["config", "filter.slow.required", "true"]);
            let mut d = open(&repo);
            slow_down(&repo);
            d.app.checkout_branch("slow");
            d.run_until("the dialog", |app| idle(app) && app.prompt_modal.is_some());
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Checkout Not Finished"));
            assert_eq!(read(&repo, "a.txt"), "one\ntwo\nslow\n");
            answer(&mut d, "Put Back 'main'");
            let said = status_text(&d.app);
            assert_eq!(read(&repo, "a.txt"), "MY WORK\none\ntwo\n", "{said}");
            assert_eq!(stashes(&repo), 0, "{said}");

            // Refused before it wrote anything: no question, also with a file saved meanwhile.
            d.app.config.checkout_autostash = false;
            fs::write(repo.join("new.txt"), "mine\n").unwrap();
            d.app.checkout_branch("slow");
            d.run_until("the refusal", |app| idle(app) && app.reads_pending == 0);
            d.settle();
            assert!(d.dialog_title().is_none(), "{:?}", d.dialog_title());
            assert_eq!(read(&repo, "new.txt"), "mine\n");
        }
    );
}

/// `origin/<name>` at `at`.
fn remote_branch(repo: &Path, name: &str, at: &str) {
    if git_stdout(repo, &["remote"]).trim().is_empty() {
        let add = ["remote", "add", "origin", "https://example.invalid/r.git"];
        git(repo, &add);
    }
    let of = format!("refs/remotes/origin/{name}");
    git(repo, &["update-ref", &of, at]);
}

fn reset_feat() -> PromptModal {
    PromptModal::ResetLocalToRemote {
        branch: "feat".into(),
        remote_branch: "origin/feat".into(),
        ahead: 0,
        behind: 1,
        current: false,
    }
}

fn branch(repo: &Path) -> String {
    git_stdout(repo, &["branch", "--show-current"])
        .trim()
        .to_string()
}

/// *Reset Local to Here* of another branch, cancelled in its reset: the user is on that branch, and was
/// told it was as before, with the changes of `main` in it. *Put Back* goes back to `main`.
#[test]
fn branch_reset_to_remote__e2e_put_back_returns_to_the_branch_of_before() {
    run_isolated!(
        "branch_reset_to_remote__e2e_put_back_returns_to_the_branch_of_before",
        |area| {
            let repo = slow_repo(area);
            git(&repo, &["branch", "feat", "main~1"]);
            remote_branch(&repo, "feat", "slow");
            let mut d = open(&repo);
            slow_down(&repo);
            dialog(&mut d, reset_feat(), "Reset Local to Here");
            cancel_when_writing(&mut d, &repo);
            assert_eq!(branch(&repo), "feat");
            let said = status_text(&d.app);
            assert!(
                said.contains("on 'feat', which it had checked out"),
                "{said}"
            );
            answer(&mut d, "Put Back 'main'");
            let said = status_text(&d.app);
            assert_eq!(branch(&repo), "main", "{said}");
            assert_eq!(written(&repo), 0, "{said}");
            assert_eq!(read(&repo, "a.txt"), "MY WORK\none\ntwo\n", "{said}");
            assert_eq!(stashes(&repo), 0, "{said}");
        }
    );
}

#[test]
fn branch_reset_to_remote__e2e_cancelled_after_the_switch_says_it_was_not_reset() {
    run_isolated!(
        "branch_reset_to_remote__e2e_cancelled_after_the_switch_says_it_was_not_reset",
        |area| {
            let repo = slow_repo(area);
            git(&repo, &["checkout", "-q", "--", "a.txt"]);
            git(&repo, &["branch", "feat", "main~1"]);
            remote_branch(&repo, "feat", "slow");
            let ran = repo.join(".git/hook-ran");
            super::hooks::hook(&repo, "post-checkout", ": > .git/hook-ran; exec sleep 60");
            let mut d = open(&repo);
            dialog(&mut d, reset_feat(), "Reset Local to Here");
            d.run_until("the hook", |_| ran.exists());
            d.click_label("Cancel");
            d.run_until("the cancel", idle);
            d.settle();
            let said = status_text(&d.app);
            assert!(
                said.contains("git had already switched to 'feat', and had not reset it"),
                "{said}"
            );
        }
    );
}

/// The hook of the checkout back to `main` fails: `HEAD` is there, and the changes are to come back all
/// the same.
#[test]
fn branch_reset_to_remote__e2e_put_back_goes_on_after_a_failed_hook() {
    run_isolated!(
        "branch_reset_to_remote__e2e_put_back_goes_on_after_a_failed_hook",
        |area| {
            let repo = slow_repo(area);
            git(&repo, &["branch", "feat", "main~1"]);
            remote_branch(&repo, "feat", "slow");
            let mut d = open(&repo);
            slow_down(&repo);
            dialog(&mut d, reset_feat(), "Reset Local to Here");
            cancel_when_writing(&mut d, &repo);
            super::hooks::hook(&repo, "post-checkout", "test \"$3\" = 0; exit $?");
            answer(&mut d, "Put Back 'main'");
            let said = status_text(&d.app);
            assert_eq!(branch(&repo), "main", "{said}");
            assert_eq!(read(&repo, "a.txt"), "MY WORK\none\ntwo\n", "{said}");
            assert_eq!(stashes(&repo), 0, "{said}");
            assert!(said.contains("the post-checkout hook failed"), "{said}");
        }
    );
}

/// The filter fails at the twenty-first file of a remote branch with no local one: tried again without
/// `--track`, git's own files went in the user's stash. With a new file of the user's, which the first
/// apply had put back, the second one stopped on it and kept the stash.
#[test]
fn branch_track_remote__e2e_one_that_fails_part_way_leaves_only_the_users_changes() {
    run_isolated!(
        "branch_track_remote__e2e_one_that_fails_part_way_leaves_only_the_users_changes",
        |area| {
            let repo = slow_repo(area);
            fs::write(repo.join("mine.txt"), "mine\n").unwrap();
            remote_branch(&repo, "feat", "slow");
            let mut d = open(&repo);
            git(&repo, &["config", "filter.slow.smudge", "false"]);
            git(&repo, &["config", "filter.slow.required", "true"]);
            git(&repo, &["config", "filter.slow.clean", "cat"]);
            let one = "many/f20.txt filter=slow\n";
            fs::write(repo.join(".git/info/attributes"), one).unwrap();
            d.app.checkout_branch("origin/feat");
            d.run_until("the dialog", |app| idle(app) && app.prompt_modal.is_some());
            d.settle();
            answer(&mut d, "Put Back 'main'");
            let said = status_text(&d.app);
            assert_eq!(written(&repo), 0, "{said}");
            assert_eq!(read(&repo, "a.txt"), "MY WORK\none\ntwo\n", "{said}");
            assert_eq!(read(&repo, "mine.txt"), "mine\n", "{said}");
            assert_eq!(stashes(&repo), 0, "{said}");
        }
    );
}

/// git makes the branch last, and could not: all of it is there but the branch, and the user's changes,
/// applied again, are mixed with it. *Finish* goes on with them.
#[test]
fn branch_track_remote__e2e_finish_after_the_index_was_written_keeps_the_users_changes() {
    run_isolated!(
        "branch_track_remote__e2e_finish_after_the_index_was_written_keeps_the_users_changes",
        |area| {
            let repo = slow_repo(area);
            remote_branch(&repo, "feat/x", "slow");
            git(&repo, &["branch", "feat"]);
            let mut d = open(&repo);
            d.app.checkout_branch("origin/feat/x");
            d.run_until("the dialog", |app| idle(app) && app.prompt_modal.is_some());
            d.settle();
            git(&repo, &["branch", "-D", "feat"]);
            answer(&mut d, "Finish Checking Out 'origin/feat/x'");
            let said = status_text(&d.app);
            assert_eq!(branch(&repo), "feat/x", "{said}");
            assert_eq!(written(&repo), FILES, "{said}");
            assert!(read(&repo, "a.txt").contains("MY WORK"), "{said}");
            assert_eq!(stashes(&repo), 0, "{said}");
        }
    );
}

/// The local branch, behind the remote one, is checked out first: the files are its.
#[test]
fn branch_track_remote__e2e_put_back_with_the_local_branch_behind_leaves_no_file() {
    run_isolated!(
        "branch_track_remote__e2e_put_back_with_the_local_branch_behind_leaves_no_file",
        |area| {
            let repo = slow_repo(area);
            git(&repo, &["branch", "feat", "slow"]);
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-q", "slow"]);
            for i in 0..FILES {
                fs::write(repo.join(format!("many/f{i:02}.txt")), "newer\n").unwrap();
            }
            git(&repo, &["commit", "-qam", "newer"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["stash", "pop", "-q"]);
            remote_branch(&repo, "feat", "slow");
            git(
                &repo,
                &["branch", "-q", "--set-upstream-to=origin/feat", "feat"],
            );
            let mut d = open(&repo);
            slow_down(&repo);
            d.app.checkout_branch("origin/feat");
            cancel_when_writing(&mut d, &repo);
            answer(&mut d, "Put Back 'main'");
            let said = status_text(&d.app);
            assert_eq!(written(&repo), 0, "{said}");
            assert_eq!(read(&repo, "a.txt"), "MY WORK\none\ntwo\n", "{said}");
        }
    );
}

/// git refused it before it wrote anything, and a file the user deleted in a terminal was said git's.
#[test]
fn branch_checkout__e2e_one_refused_says_nothing_of_a_file_the_user_deleted() {
    run_isolated!(
        "branch_checkout__e2e_one_refused_says_nothing_of_a_file_the_user_deleted",
        |area| {
            let repo = slow_repo(area);
            git(&repo, &["stash", "-q"]);
            fs::write(repo.join("same.txt"), "same\n").unwrap();
            git(&repo, &["add", "same.txt"]);
            git(&repo, &["commit", "-qm", "same"]);
            git(&repo, &["checkout", "-q", "slow"]);
            git(&repo, &["checkout", "-q", "main", "--", "same.txt"]);
            git(&repo, &["commit", "-qm", "same too"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["stash", "pop", "-q"]);
            let mut d = open(&repo);
            d.app.config.checkout_autostash = false;
            // The same in both commits, and not in the list the window read.
            fs::remove_file(repo.join("same.txt")).unwrap();
            d.app.checkout_branch("slow");
            d.run_until("the refusal", |app| idle(app) && app.reads_pending == 0);
            d.settle();
            assert!(d.dialog_title().is_none(), "{:?}", d.dialog_title());
        }
    );
}

/// CtrlGit was closed between a checkout's autostash and its pop: the list of stashes was the only
/// place that said it.
#[test]
fn stash_list__e2e_an_autostash_left_by_a_closed_ctrlgit_is_said_on_opening() {
    run_isolated!(
        "stash_list__e2e_an_autostash_left_by_a_closed_ctrlgit_is_said_on_opening",
        |area| {
            let repo = fixture_repo(area);
            let message = "CtrlGit autostash before checking out 'other'";
            git(&repo, &["stash", "push", "-q", "-u", "-m", message]);
            fs::write(repo.join("note.txt"), "a note\n").unwrap();
            let mut d = open(&repo);
            d.run_until("the first read", idle);
            d.settle();
            let said = status_text(&d.app);
            assert!(said.contains(message), "{said}");
            assert!(said.contains("are not in the files, apply it"), "{said}");
        }
    );
}
