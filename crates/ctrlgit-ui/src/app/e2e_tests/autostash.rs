//! git's autostash (a pull, a drop) and the user's stashes asked about first when they would
//! delete something the stash does not save (the restructuring's residues, phase 4).

use super::hooks::{idle, open};
use super::*;
use crate::modals::command_palette::PaletteCommand;

/// The content of every file in the tests' bin, folders moved there included, sorted.
fn binned_files() -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            } else {
                found.push(fs::read_to_string(entry.path()).unwrap_or_default());
            }
        }
    }
    found.sort();
    found
}

/// Waits for the autostash question and returns its text, as drawn.
fn the_question(d: &mut Driver) -> String {
    d.run_until("the autostash question", |app| {
        matches!(
            app.prompt_modal,
            Some(PromptModal::GitAutostashConfirm { .. })
        )
    });
    d.settle();
    d.visible_labels()
        .into_iter()
        .find(|label| label.contains("To keep") || label.contains("Git repository"))
        .unwrap_or_else(|| panic!("no question: {:?}", d.visible_labels()))
}

/// A pull with autostash, `x` deleted and an ignored file standing in its place: git's
/// autostash would reset `x` back and delete `x/build.log`, which it never saved. The pull asks
/// first and names it; *Cancel* touches nothing; *Stash Anyway* puts it in the bin and the pull
/// goes on, the deletion of `x` put back after it.
#[test]
fn e2e_a_pull_whose_autostash_would_delete_an_ignored_file_asks_first() {
    run_isolated!(
        "e2e_a_pull_whose_autostash_would_delete_an_ignored_file_asks_first",
        |area| {
            let (origin, me) = origin_and_clone(area, "me");
            fs::write(me.join("x"), "a file\n").expect("write x");
            fs::write(me.join(".gitignore"), "*.log\n").expect("write .gitignore");
            git(&me, &["add", "."]);
            git(&me, &["commit", "-qm", "x"]);
            git(&me, &["push", "-q", "origin", "main"]);
            let other = clone_of(area, &origin, "other");
            fs::write(other.join("theirs.txt"), "theirs\n").expect("write theirs.txt");
            git(&other, &["add", "."]);
            git(&other, &["commit", "-qm", "theirs"]);
            git(&other, &["push", "-q", "origin", "main"]);
            let theirs = super::rewrite::rev(&other, "HEAD");
            let mine = super::rewrite::rev(&me, "HEAD");
            fs::remove_file(me.join("x")).expect("delete x");
            fs::create_dir(me.join("x")).expect("create x/");
            fs::write(me.join("x/build.log"), "ignored\n").expect("write x/build.log");

            let mut d = open(&me);
            d.app.config.pull_autostash = true;
            d.settle();
            let bin = ctrlgit_core::trash::bin_name();

            d.app.execute_palette_command(PaletteCommand::PullMerge);
            let question = the_question(&mut d);
            assert!(
                question.contains("git's autostash saves your changes and resets the working tree")
                    && question.contains("(1 file):\n  x/build.log\n")
                    && question.contains(&format!("It goes to the {bin} first")),
                "{question}"
            );
            assert!(
                d.has("Autostash Would Delete Files"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.enabled("Stash Anyway"), Some(true));
            d.exercise_window("Autostash Would Delete Files", &[]);

            // Cancel: nothing pulled, nothing moved.
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            d.run_until("nothing running", idle);
            assert_eq!(super::rewrite::rev(&me, "HEAD"), mine);
            assert_eq!(
                fs::read_to_string(me.join("x/build.log")).ok().as_deref(),
                Some("ignored\n")
            );
            assert!(binned_files().is_empty());

            // *Pull with autostash* off: git autostashes all the same when its configuration
            // says so (`rebase.autoStash` for a pull that rebases), and the pull asks; without
            // it, git refuses the pull itself and nothing is asked (counter-review of phase 4).
            d.app.config.pull_autostash = false;
            git(&me, &["config", "rebase.autoStash", "true"]);
            d.app.execute_palette_command(PaletteCommand::PullRebase);
            let question = the_question(&mut d);
            assert!(question.contains("  x/build.log\n"), "{question}");
            d.click_label("Cancel");
            d.run_until("nothing running", idle);
            git(&me, &["config", "rebase.autoStash", "false"]);
            d.app.execute_palette_command(PaletteCommand::PullRebase);
            d.settle();
            d.run_until("the pull git refuses", idle);
            assert!(
                !matches!(
                    d.app.prompt_modal,
                    Some(PromptModal::GitAutostashConfirm { .. })
                ),
                "asked although git does not autostash"
            );
            assert_eq!(super::rewrite::rev(&me, "HEAD"), mine);
            assert_eq!(
                fs::read_to_string(me.join("x/build.log")).ok().as_deref(),
                Some("ignored\n")
            );
            d.app.config.pull_autostash = true;

            // Stash Anyway: the file in the bin, the pull done, the deletion of x back.
            d.app.execute_palette_command(PaletteCommand::PullMerge);
            the_question(&mut d);
            d.click_label("Stash Anyway");
            d.run_until("the pull and its refresh", |app| {
                idle(app) && jobs_and_their_refresh_done(app)
            });
            assert_eq!(
                super::rewrite::rev(&me, "HEAD"),
                theirs,
                "{}",
                status_text(&d.app)
            );
            assert_eq!(binned_files(), ["ignored\n"]);
            assert!(!me.join("x").exists(), "the deletion of x is put back");
            let status = status_text(&d.app);
            assert!(
                status.starts_with(&format!("Pull (merge) completed; 'x/' is in the {bin}")),
                "{status}"
            );
        }
    );
}

/// A drop of a commit in the middle replays the commits after it with git's autostash: with an
/// ignored file where the last commit has `dir/c.txt`, the drop asks first; *Stash Anyway*
/// bins it and the commit is dropped. A nested repository in the way is refused instead, the
/// button off and nothing done.
#[test]
fn e2e_a_drop_whose_autostash_would_delete_something_asks_first() {
    run_isolated!(
        "e2e_a_drop_whose_autostash_would_delete_something_asks_first",
        |area| {
            let repo = super::rewrite::drop_fixture(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            fs::write(repo.join(".git/info/exclude"), "*.log\n").expect("write exclude");
            fs::remove_file(repo.join("dir/c.txt")).expect("delete dir/c.txt");
            fs::create_dir(repo.join("dir/c.txt")).expect("create dir/c.txt/");
            let nested = repo.join("dir/c.txt/nested");
            fs::create_dir(&nested).expect("create the nested repository");
            git(&nested, &["init", "-q", "-b", "main"]);
            let tip = super::rewrite::rev(&repo, "HEAD");
            let mut d = open(&repo);
            d.settle();

            // A repository in the way: refused, saying why.
            super::rewrite::select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
            d.key(Key::Delete, Modifiers::NONE);
            d.run_until("the drop's question", super::rewrite::drop_asked);
            d.settle_until_still();
            d.click_label("Drop Commit");
            let refusal = the_question(&mut d);
            assert!(
                refusal
                    .starts_with("Nothing was dropped: 'dir/c.txt/' holds a Git repository, where")
                    && refusal.contains("git's autostash would delete it with its history"),
                "{refusal}"
            );
            assert!(d.has("Autostash Can't Run"), "{:?}", d.visible_labels());
            assert_eq!(d.enabled("Stash Anyway"), Some(false));
            d.click_label("Cancel");
            d.run_until("nothing running", idle);
            assert_eq!(super::rewrite::rev(&repo, "HEAD"), tip);
            assert!(nested.join(".git").is_dir());

            // An ignored file in the way instead: asked, binned, dropped.
            fs::remove_dir_all(&nested).expect("move the nested repository out");
            fs::write(repo.join("dir/c.txt/out.log"), "ignored\n").expect("write out.log");
            d.app.refresh_state();
            d.run_until("the refresh", idle);
            super::rewrite::select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
            d.key(Key::Delete, Modifiers::NONE);
            d.run_until("the drop's question", super::rewrite::drop_asked);
            d.settle_until_still();
            d.click_label("Drop Commit");
            let question = the_question(&mut d);
            assert!(
                question.starts_with("Before the drop, git's autostash")
                    && question.contains("  dir/c.txt/out.log\n"),
                "{question}"
            );
            d.click_label("Stash Anyway");
            d.run_until("the drop and its refresh", |app| {
                idle(app) && jobs_and_their_refresh_done(app)
            });
            assert_eq!(
                super::rewrite::subjects(&repo),
                "fourth second base",
                "{}",
                status_text(&d.app)
            );
            assert_eq!(binned_files(), ["ignored\n"]);
            assert!(!repo.join("dir/c.txt").exists(), "the deletion is put back");
            assert!(
                status_text(&d.app).starts_with("Dropped 1 commit from 'main'"),
                "{}",
                status_text(&d.app)
            );
        }
    );
}

/// The toolbar's *Stash* saves the untracked files but not the change of a file marked Assume
/// Unchanged, which its reset throws away: asked first, the file named; *Stash Anyway* puts it
/// in the bin and stashes. A stash that loses nothing asks nothing.
#[test]
fn e2e_a_stash_that_would_lose_an_assume_unchanged_change_asks_first() {
    run_isolated!(
        "e2e_a_stash_that_would_lose_an_assume_unchanged_change_asks_first",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["update-index", "--assume-unchanged", "a.txt"]);
            fs::write(repo.join("a.txt"), "mine, unseen\n").expect("write a.txt");
            let mut d = Driver::open(&repo);
            let bin = ctrlgit_core::trash::bin_name();

            d.click_label("Stash");
            let question = the_question(&mut d);
            assert!(
                d.has("Stash Would Delete Files"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                question.starts_with("The stash saves your changes, then resets the working tree")
                    && question.contains("(1 file):\n  a.txt\n")
                    && question
                        .contains(&format!("It goes to the {bin} first; then the stash runs.")),
                "{question}"
            );
            d.click_label("Cancel");
            d.run_until("nothing running", idle);
            assert_eq!(git_stdout(&repo, &["stash", "list"]).trim(), "");
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).ok().as_deref(),
                Some("mine, unseen\n")
            );

            d.click_label("Stash");
            the_question(&mut d);
            d.click_label("Stash Anyway");
            d.run_until("the stash and its refresh", |app| {
                idle(app) && app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
            assert_eq!(binned_files(), ["mine, unseen\n"]);
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).ok().as_deref(),
                Some("bee\n"),
                "the change of dir/b.txt is in the stash"
            );

            // Nothing that would be lost: no question.
            fs::write(repo.join("dir/b.txt"), "bee again\n").expect("write dir/b.txt");
            d.app.refresh_state();
            d.run_until("the change to be seen", |app| {
                idle(app) && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
            });
            d.click_label("Stash");
            d.run_until("the second stash", |app| {
                idle(app) && app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert!(
                !matches!(
                    d.app.prompt_modal,
                    Some(PromptModal::GitAutostashConfirm { .. })
                ),
                "asked although nothing would be lost"
            );
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 2);

            // Only a change of the file marked Assume Unchanged, which git does not see: git
            // stashes nothing and resets nothing, so nothing is asked, and nothing goes to the
            // bin (counter-review of phase 4: it went, and the file was gone from the disk).
            fs::write(repo.join("a.txt"), "mine again\n").expect("write a.txt");
            d.app.quick_stash();
            d.settle();
            d.run_until("the stash of nothing", idle);
            assert!(
                !matches!(
                    d.app.prompt_modal,
                    Some(PromptModal::GitAutostashConfirm { .. })
                ),
                "asked although git stashes nothing"
            );
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).ok().as_deref(),
                Some("mine again\n")
            );
            assert_eq!(binned_files(), ["mine, unseen\n"]);
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 2);
        }
    );
}
