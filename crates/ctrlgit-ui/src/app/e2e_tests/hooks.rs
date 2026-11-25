//! A repository hook that stops an operation is said in line where the user looks, with the way
//! on (docs/reviews/PIANO_DISCARD_DROP_HOOKS.md, phase 3): the operation panel's warning and
//! *Continue without hooks*, *Commit without hooks* in the commit's note, *Push without hooks*
//! and *Retry without hooks* above the graph. Nothing is said when there is no hook, or when a
//! conflict stopped it. Hooks are `sh` scripts, which Git for Windows runs too.

use super::*;
use crate::modals::command_palette::PaletteCommand;

/// Writes the hook `name`: `body` after a `#!/bin/sh` line.
fn hook(repo: &Path, name: &str, body: &str) {
    let path = repo.join(".git/hooks").join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make executable");
    }
}

/// `topic` (one commit on `main~1`) rebased onto `main` and stopped by a `prepare-commit-msg`
/// hook that needs a branch name (HEAD is detached during a rebase).
fn rebase_stopped_by_a_hook(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
    git(&repo, &["checkout", "-q", "-b", "topic", "HEAD~1"]);
    fs::write(repo.join("t.txt"), "t\n").expect("write t.txt");
    git(&repo, &["add", "t.txt"]);
    git(&repo, &["commit", "-qm", "topic work"]);
    hook(
        &repo,
        "prepare-commit-msg",
        "git symbolic-ref -q HEAD >/dev/null || { echo 'GEN: no branch name, no ticket' >&2; exit 1; }",
    );
    let out = Command::new("git")
        .args(["rebase", "main"])
        .current_dir(&repo)
        .output()
        .expect("run git rebase");
    assert!(!out.status.success(), "the hook stops the rebase");
    repo
}

fn idle(app: &CtrlGitApp) -> bool {
    !app.git_action_running() && !app.is_refreshing && app.local_jobs_pending == 0
}

/// Continue stopped by the hook: the panel says which hook, with its words, and *Continue
/// without hooks* (a real button now) finishes the rebase. Before that, only the discreet line
/// says which hooks run.
#[test]
fn e2e_a_hook_that_stops_continue_is_said_in_the_panel_with_the_way_on() {
    run_isolated!(
        "e2e_a_hook_that_stops_continue_is_said_in_the_panel_with_the_way_on",
        |area| {
            let repo = rebase_stopped_by_a_hook(area);
            let mut d = Driver::open_trusted(&repo);
            d.run_until("the rebase to be detected", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.operation.as_deref() == Some("rebase"))
            });
            d.settle();
            assert!(
                d.has_text_starting_with("Hooks run here: prepare-commit-msg"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.app.inspector_state.hook_stop.is_none());

            d.click_label("Continue Rebase");
            d.run_until("Continue to fail", |app| {
                idle(app) && app.inspector_state.hook_stop.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'prepare-commit-msg' hook stopped the rebase"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has("GEN: no branch name, no ticket"),
                "the hook's own words: {:?}",
                d.visible_labels()
            );
            assert!(d.has("Open Hooks Folder"));
            assert!(d.has("Always skip hooks when replaying commits…"));
            assert!(
                !d.has_text_starting_with("Hooks run here:"),
                "the warning replaces the line"
            );

            d.click_label("Continue without hooks");
            d.run_until("the rebase to finish", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "topic work"
            );
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s", "HEAD~1"]).trim(),
                "second"
            );
            // The hook is still there: CtrlGit never removes one.
            assert!(repo.join(".git/hooks/prepare-commit-msg").is_file());
            assert!(d.app.inspector_state.hook_stop.is_none());
        },
    );
}

/// The palette's *Continue Without Hooks* runs the same path; *Open Hooks Folder* is offered
/// only where there are hooks.
#[test]
fn e2e_continue_without_hooks_and_the_hooks_folder_are_in_the_palette() {
    run_isolated!(
        "e2e_continue_without_hooks_and_the_hooks_folder_are_in_the_palette",
        |area| {
            let repo = rebase_stopped_by_a_hook(area);
            let mut d = Driver::open_trusted(&repo);
            d.run_until("the rebase to be detected", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.operation.as_deref() == Some("rebase"))
            });
            d.settle();
            let context = d.app.palette_context();
            assert_eq!(
                PaletteCommand::ContinueWithoutHooks.unavailable(&context),
                None
            );
            assert_eq!(PaletteCommand::OpenHooksFolder.unavailable(&context), None);
            d.app
                .execute_palette_command(PaletteCommand::ContinueWithoutHooks);
            d.run_until("the rebase to finish", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "topic work"
            );
            let context = d.app.palette_context();
            assert_eq!(
                PaletteCommand::ContinueWithoutHooks.unavailable(&context),
                Some("No merge, rebase, cherry-pick or revert in progress")
            );
            fs::remove_file(repo.join(".git/hooks/prepare-commit-msg")).expect("remove the hook");
            d.app.refresh_state();
            d.run_until("the hooks read again", |app| {
                idle(app) && app.repo_state.as_ref().is_some_and(|r| r.hooks.is_empty())
            });
            assert_eq!(
                PaletteCommand::OpenHooksFolder.unavailable(&d.app.palette_context()),
                Some("This repository runs no hooks")
            );
        },
    );
}

/// A commit refused by `pre-commit`: the note names the hook and *Commit without hooks* commits
/// the message put back in the box.
#[test]
fn e2e_a_commit_refused_by_a_hook_can_be_made_without_hooks() {
    run_isolated!(
        "e2e_a_commit_refused_by_a_hook_can_be_made_without_hooks",
        |area| {
            let repo = fixture_repo(area);
            hook(
                &repo,
                "pre-commit",
                "echo 'lint-staged: 3 problems' >&2\nexit 1",
            );
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
            let mut d = Driver::open_trusted(&repo);
            d.click_label("Changes");
            d.settle();
            d.click_label("Stage all");
            d.run_until("the change to be staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty())
            });
            d.app.inspector_state.commit_message = "Fix the parser".into();
            d.settle();
            d.click_label("Commit changes to 1 file");
            d.run_until("the commit to be refused", |app| {
                idle(app) && app.inspector_state.commit_error.is_some()
            });
            d.settle();
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head);
            assert!(
                d.has("The 'pre-commit' hook stopped the commit. Your message is back in the box."),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Commit without hooks");
            d.run_until("the commit", |app| {
                idle(app) && app.inspector_state.commit_error.is_none()
            });
            d.run_until("the commit to land", |_| {
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim() == "Fix the parser"
            });
            assert!(repo.join(".git/hooks/pre-commit").is_file());
        },
    );
}

/// A push refused by `pre-push`: the note above the graph names it, *Push without hooks* pushes.
#[test]
fn e2e_a_push_refused_by_pre_push_can_be_pushed_without_hooks() {
    run_isolated!(
        "e2e_a_push_refused_by_pre_push_can_be_pushed_without_hooks",
        |area| {
            let repo = fixture_repo(area);
            git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
            let remote = area.join("origin.git");
            git(
                &repo,
                &["remote", "add", "origin", remote.to_str().unwrap()],
            );
            hook(
                &repo,
                "pre-push",
                "echo 'tests failed: 2 of 40' >&2\nexit 1",
            );
            let mut d = Driver::open_trusted(&repo);
            d.settle();
            d.app.execute_palette_command(PaletteCommand::Push);
            d.run_until("the push to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'pre-push' hook stopped the push"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("tests failed: 2 of 40"), "{:?}", d.visible_labels());
            d.click_label("Push without hooks");
            d.run_until("the push", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&remote, &["rev-parse", "main"]),
                git_stdout(&repo, &["rev-parse", "HEAD"])
            );
        },
    );
}

/// `pre-rebase` refuses the rebase before anything starts: *Retry without hooks* runs the same
/// rebase again without them.
#[test]
fn e2e_a_rebase_refused_by_pre_rebase_is_retried_without_hooks() {
    run_isolated!(
        "e2e_a_rebase_refused_by_pre_rebase_is_retried_without_hooks",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(&repo, &["checkout", "-q", "-b", "topic", "HEAD~1"]);
            fs::write(repo.join("t.txt"), "t\n").expect("write t.txt");
            git(&repo, &["add", "t.txt"]);
            git(&repo, &["commit", "-qm", "topic work"]);
            hook(
                &repo,
                "pre-rebase",
                "echo 'never rebase a published branch' >&2\nexit 1",
            );
            // The driver waits for a change to show; an untracked file is in no rebase's way.
            fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
            let mut d = Driver::open_trusted(&repo);
            d.settle();
            d.app.handle_branch_action(
                &d.ctx.clone(),
                BranchAction::RebaseCurrentOnto("main".into()),
            );
            d.run_until("the rebase to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'pre-rebase' hook stopped the rebase"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Retry without hooks");
            d.run_until("the rebase", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s", "HEAD~1"]).trim(),
                "second"
            );
        },
    );
}

/// No hook: nothing about hooks is said. A conflict with hooks present: the conflict is said,
/// never a hook.
#[test]
fn e2e_no_hook_warning_without_a_hook_or_at_a_conflict() {
    run_isolated!(
        "e2e_no_hook_warning_without_a_hook_or_at_a_conflict",
        |area| {
            // Two commits of `topic` both conflict with `main`.
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(&repo, &["checkout", "-q", "-b", "topic", "HEAD~1"]);
            fs::write(repo.join("a.txt"), "topic one\n").expect("write a.txt");
            git(&repo, &["commit", "-qam", "topic one"]);
            fs::write(repo.join("a.txt"), "topic two\n").expect("write a.txt");
            git(&repo, &["commit", "-qam", "topic two"]);
            let out = Command::new("git")
                .args(["rebase", "main"])
                .current_dir(&repo)
                .output()
                .expect("run git rebase");
            assert!(!out.status.success(), "a conflict stops the rebase");
            let mut d = Driver::open_trusted(&repo);
            d.run_until("the rebase to be detected", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.operation.as_deref() == Some("rebase"))
            });
            d.settle();
            assert!(
                !d.has_text_starting_with("Hooks run here:"),
                "no hook here: {:?}",
                d.visible_labels()
            );

            // A hook that lets everything through, then the next conflict.
            hook(&repo, "prepare-commit-msg", "exit 0");
            fs::write(repo.join("a.txt"), "resolved\n").expect("resolve a.txt");
            git(&repo, &["add", "a.txt"]);
            d.app.refresh_state();
            d.run_until("the resolution read", |app| {
                idle(app)
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.working.conflicts.is_empty() && r.hooks.has("prepare-commit-msg")
                    })
            });
            d.settle();
            d.click_label("Continue Rebase");
            d.run_until("the next conflict", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| !r.working.conflicts.is_empty())
            });
            d.settle();
            assert!(d.app.inspector_state.hook_stop.is_none());
            assert!(
                !d.visible_labels()
                    .iter()
                    .any(|label| label.contains("hook stopped")),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

/// Hooks that pass (husky's `pre-commit`, `commit-msg`) are never blamed for git's own refusal:
/// a rebase with unstaged changes says git's reason, with no hook note.
#[test]
fn e2e_an_error_of_gits_own_is_not_put_on_a_hook() {
    run_isolated!("e2e_an_error_of_gits_own_is_not_put_on_a_hook", |area| {
        let repo = fixture_repo(area);
        // `dir/b.txt` stays changed: git refuses to rebase over it.
        git(&repo, &["checkout", "-q", "-b", "topic", "HEAD~1"]);
        fs::write(repo.join("t.txt"), "t\n").expect("write t.txt");
        git(&repo, &["add", "t.txt"]);
        git(&repo, &["commit", "-qm", "topic work"]);
        for name in ["pre-commit", "commit-msg", "prepare-commit-msg", "pre-push"] {
            hook(&repo, name, "exit 0");
        }
        let mut d = Driver::open_trusted(&repo);
        d.settle();
        d.app.handle_branch_action(
            &d.ctx.clone(),
            BranchAction::RebaseCurrentOnto("main".into()),
        );
        d.run_until("the rebase to be refused", |app| {
            idle(app)
                && app
                    .status_message
                    .as_ref()
                    .is_some_and(|(message, _)| message.contains("failed"))
        });
        d.settle();
        assert!(d.app.hook_notice.is_none());
        assert!(d.app.inspector_state.hook_stop.is_none());
        let (status, _) = d.app.status_message.clone().unwrap();
        assert!(
            status.contains("unstaged changes"),
            "git's reason: {status}"
        );
    });
}
