//! A repository hook that stops an operation is said in line where the user looks, with the way
//! on (docs/reviews/PIANO_DISCARD_DROP_HOOKS.md, phase 3): the operation panel's warning and
//! *Continue without hooks*, *Commit without hooks* in the commit's note, *Push without hooks*,
//! *Retry without pre-rebase* and *Retry without any hooks* above the graph. Nothing is said when there is no hook, or when a
//! conflict stopped it. Hooks are `sh` scripts, which Git for Windows runs too.

use super::*;
use crate::modals::command_palette::PaletteCommand;
use ctrlgit_core::hooks::HookedOperation;

/// Writes the hook `name`: `body` after a `#!/bin/sh` line.
pub(super) fn hook(repo: &Path, name: &str, body: &str) {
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

/// Nothing runs in the repository: no Git action, read, local job or background fetch. The
/// note's *… without hooks* buttons are disabled while any of them runs, and a click on a
/// disabled button is lost.
pub(super) fn idle(app: &CtrlGitApp) -> bool {
    !app.git_action_running()
        && !app.is_refreshing
        && app.local_jobs_pending == 0
        && app.auto_fetch_running.is_none()
}

/// Opens `repo` trusted, with its first background fetch put off an hour. The fetch starts
/// three seconds after the open, which on a slow machine (Windows, an antivirus, the whole
/// suite running) is when a test clicks a note's button: the fetch disables it and the click is
/// lost. A fetch already running is waited for by [`idle`].
pub(super) fn open(repo: &Path) -> Driver {
    let mut d = Driver::open_trusted(repo);
    d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
    d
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
            let mut d = open(&repo);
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
            let mut d = open(&repo);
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
            let mut d = open(&repo);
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
            let mut d = open(&repo);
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

/// `pre-rebase` refuses the rebase before anything starts: *Retry without pre-rebase* runs the
/// same rebase again without that hook.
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
            let mut d = open(&repo);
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
            d.click_label("Retry without pre-rebase");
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
            let mut d = open(&repo);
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
            // The panel is drawn again once the resolution is read: clicked while it still
            // moves, the click can land beside the button (seen once in a full suite).
            d.settle_until_still();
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
        let mut d = open(&repo);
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

/// `drop_fixture` (base, second, third, fourth on `main`) without its unstaged edit, an
/// untracked file in its place for the driver to wait for.
fn clean_drop_fixture(area: &Path) -> PathBuf {
    let repo = super::rewrite::drop_fixture(area);
    git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
    fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
    repo
}

/// Asks to drop "third" (in the middle: a rebase) and answers *Drop Commit*. The question says
/// which hooks run, when some do.
fn drop_third(d: &mut Driver, repo: &Path) {
    super::rewrite::select_rows(d, repo, &[("HEAD~1", "third")]);
    d.key(Key::Delete, Modifiers::NONE);
    d.run_until("the question", super::rewrite::drop_asked);
    d.settle_until_still();
    let hooks = d
        .app
        .repo_state
        .as_ref()
        .is_some_and(|r| !r.hooks.run_by(HookedOperation::RebaseStart).is_empty());
    assert_eq!(
        d.has_text_starting_with("Hooks run here:"),
        hooks,
        "{:?}",
        d.visible_labels()
    );
    d.click_label("Drop Commit");
}

/// `pre-rebase` refuses a drop: the note says *the drop*, in place of the note an earlier
/// refused rebase left, and *Retry without pre-rebase* runs the drop again, not that rebase.
#[test]
fn e2e_a_drop_refused_by_pre_rebase_is_retried_without_hooks() {
    run_isolated!(
        "e2e_a_drop_refused_by_pre_rebase_is_retried_without_hooks",
        |area| {
            let repo = clean_drop_fixture(area);
            // A branch "other" beside main, to rebase onto first.
            let tree = git_stdout(&repo, &["rev-parse", "HEAD~2^{tree}"]);
            let other = git_stdout(
                &repo,
                &["commit-tree", tree.trim(), "-p", "HEAD~2", "-m", "other"],
            );
            git(&repo, &["branch", "other", other.trim()]);
            hook(&repo, "pre-rebase", "echo 'never rewrite main' >&2\nexit 1");
            let tip = super::rewrite::rev(&repo, "HEAD");
            let mut d = open(&repo);
            d.settle();
            d.app.handle_branch_action(
                &d.ctx.clone(),
                BranchAction::RebaseCurrentOnto("other".into()),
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

            drop_third(&mut d, &repo);
            d.run_until("the drop to be refused", |app| {
                idle(app)
                    && app
                        .hook_notice
                        .as_ref()
                        .is_some_and(|notice| notice.title.ends_with("stopped the drop"))
            });
            d.settle();
            assert!(
                d.has("The 'pre-rebase' hook stopped the drop"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("never rewrite main"));
            assert!(!d.has("The 'pre-rebase' hook stopped the rebase"));
            assert_eq!(super::rewrite::rev(&repo, "HEAD"), tip);

            d.click_label("Retry without pre-rebase");
            d.run_until("the drop", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.head.as_deref() != Some(tip.as_str()))
            });
            assert_eq!(super::rewrite::subjects(&repo), "fourth second base");
            assert!(
                status_text(&d.app).starts_with("Dropped 1 commit from 'main'"),
                "{}",
                status_text(&d.app)
            );
            assert!(d.app.hook_notice.is_none());
            assert!(repo.join(".git/hooks/pre-rebase").is_file());
        }
    );
}

/// `prepare-commit-msg` stops a drop on a commit it replays: the operation panel says so at
/// once (not after a failed Continue), *Continue without hooks* finishes the drop, and Undo
/// puts the commit back as after any drop.
#[test]
fn e2e_a_drop_stopped_by_prepare_commit_msg_is_said_at_once_and_undone() {
    run_isolated!(
        "e2e_a_drop_stopped_by_prepare_commit_msg_is_said_at_once_and_undone",
        |area| {
            let repo = clean_drop_fixture(area);
            hook(
                &repo,
                "prepare-commit-msg",
                "git symbolic-ref -q HEAD >/dev/null || { echo 'GEN: no branch name, no ticket' >&2; exit 1; }",
            );
            let tip = super::rewrite::rev(&repo, "HEAD");
            let mut d = open(&repo);
            d.settle();
            drop_third(&mut d, &repo);
            d.run_until("the drop to stop", |app| {
                idle(app) && app.inspector_state.hook_stop.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'prepare-commit-msg' hook stopped the drop"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("GEN: no branch name, no ticket"));
            // Nothing is in conflict: the title names the hook as the reason, not conflicts.
            assert!(d.has("Drop Stopped by a Hook"), "{:?}", d.visible_labels());
            assert!(!d.has("Drop Conflicts"));
            assert!(d.has("Abort Drop"));
            assert!(
                !d.has_text_starting_with("\u{E182} All conflicts resolved"),
                "no conflict stopped it"
            );
            // Nor are the commit's changes said to be resolutions (manual check 2026-11-25): no
            // conflicts section, no *Restart conflicts*, and the bar says a hook stopped it.
            let labels = d.visible_labels();
            let shows = |text: &str| labels.iter().any(|l| l.contains(text));
            assert!(shows("Staged Files ("), "{labels:?}");
            assert!(d.has("Continue Drop commits these changes."), "{labels:?}");
            for gone in [
                "Resolved Files",
                "Conflicted Files",
                "Mark all resolved",
                "Restart conflicts",
                "Restart Conflicts",
                "all conflicts resolved",
            ] {
                assert!(!shows(gone), "{gone}: {labels:?}");
            }
            assert!(shows("stopped by a hook"), "{labels:?}");
            // A drop everywhere, never "rebase": the bar under the toolbar and its buttons, the
            // panel's, the confirmations.
            assert!(d.has("Drop in progress"), "{:?}", d.visible_labels());
            assert!(!d.has("Rebase in progress"));
            assert!(d.has("Continue Drop"), "{:?}", d.visible_labels());
            assert!(d.has("Continue Drop…"));
            assert!(!d.has("Continue Rebase"));
            d.click_label("Abort Drop");
            d.settle_until_still();
            assert_eq!(d.dialog_title().as_deref(), Some("Abort Drop"));
            assert!(
                d.has_text_starting_with("Abort the drop? The branch goes back"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Keep operation");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            d.app.execute_palette_command(PaletteCommand::SkipCommit);
            d.settle_until_still();
            assert!(
                d.has_text_starting_with("Skip commit")
                    && d.visible_labels()
                        .iter()
                        .any(|l| l.contains("go on with the drop")),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            // The palette names it too: what is listed is what runs.
            super::palette::palette_with(&mut d, "continue");
            assert!(d.has("Git: Continue Drop"), "{:?}", d.visible_labels());
            assert!(d.has("Git: Continue Drop Without Hooks"));
            assert!(!d.has("Git: Continue Merge / Rebase / Cherry-pick / Revert"));
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            d.app.execute_palette_command(PaletteCommand::DiscardAll);
            d.settle_until_still();
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|l| l.contains("The drop stays in progress")),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());

            d.click_label("Continue without hooks");
            d.run_until("the drop to finish", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(super::rewrite::subjects(&repo), "fourth second base");

            d.settle();
            d.click_label("Undo");
            d.run_until("the undo", |app| {
                idle(app) && status_text(app).starts_with("Undid")
            });
            assert!(
                status_text(&d.app).starts_with("Undid the drop"),
                "{}",
                status_text(&d.app)
            );
            assert_eq!(super::rewrite::rev(&repo, "HEAD"), tip);
        }
    );
}

/// A hook that stops the Continue of a step whose conflicts were resolved: its staged files are
/// still the resolutions, with *Restart conflicts*, as before the hook stopped it; only a step
/// never in conflict shows its changes as such.
#[test]
fn e2e_a_hook_that_stops_resolved_conflicts_keeps_them_resolutions() {
    run_isolated!(
        "e2e_a_hook_that_stops_resolved_conflicts_keeps_them_resolutions",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(&repo, &["checkout", "-q", "-b", "topic", "HEAD~1"]);
            fs::write(repo.join("clash.txt"), "topic\n").expect("write clash.txt");
            git(&repo, &["add", "clash.txt"]);
            git(&repo, &["commit", "-qm", "topic work"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("clash.txt"), "main\n").expect("write clash.txt");
            git(&repo, &["add", "clash.txt"]);
            git(&repo, &["commit", "-qm", "main work"]);
            git(&repo, &["checkout", "-q", "topic"]);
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
            assert!(!out.status.success(), "the rebase stops at the conflict");
            // Resolved in a terminal before CtrlGit opens: git's records say so, not what
            // CtrlGit saw.
            fs::write(repo.join("clash.txt"), "both\n").expect("write clash.txt");
            git(&repo, &["add", "clash.txt"]);
            let mut d = open(&repo);
            d.run_until("the resolved rebase to be read", |app| {
                idle(app)
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.operation.as_deref() == Some("rebase") && r.working.conflicts.is_empty()
                    })
            });
            d.settle();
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
            let labels = d.visible_labels();
            let shows = |text: &str| labels.iter().any(|l| l.contains(text));
            assert!(shows("Resolved Files (1)"), "{labels:?}");
            assert!(shows("Restart conflicts"), "{labels:?}");
            assert!(!shows("Staged Files"), "{labels:?}");
            // The bar says what stopped it, whatever came before.
            assert!(shows("stopped by a hook"), "{labels:?}");
        }
    );
}

/// A commit a hook stopped, skipped: the note of that stop goes with it, and the hook that stops
/// the next commit replayed puts up its own (a skip is a continue for the hooks), so the panel
/// never shows a note of a commit already gone.
#[test]
fn e2e_a_skipped_commit_takes_its_hook_note_along() {
    run_isolated!("e2e_a_skipped_commit_takes_its_hook_note_along", |area| {
        let repo = clean_drop_fixture(area);
        hook(
            &repo,
            "prepare-commit-msg",
            "git symbolic-ref -q HEAD >/dev/null || { echo 'GEN: no branch name' >&2; exit 1; }",
        );
        let mut d = open(&repo);
        d.settle();
        // "second" dropped: "third" and "fourth" are replayed, and the hook stops each one.
        super::rewrite::select_rows(&mut d, &repo, &[("HEAD~2", "second")]);
        d.key(Key::Delete, Modifiers::NONE);
        d.run_until("the question", super::rewrite::drop_asked);
        d.click_label("Drop Commit");
        let stopped_at = |app: &CtrlGitApp| {
            app.repo_state
                .as_ref()
                .and_then(|r| r.operation_detail.as_ref())
                .and_then(|o| o.commit.clone())
        };
        d.run_until("the drop to stop", |app| {
            idle(app) && app.inspector_state.hook_stop.is_some()
        });
        d.settle();
        let first = stopped_at(&d.app).expect("the stopped commit");
        assert!(d.has("Drop Stopped by a Hook"), "{:?}", d.visible_labels());

        d.click_label(&format!("Skip commit {first}"));
        d.settle();
        d.click_label("Skip commit");
        d.run_until("the next commit stopped", |app| {
            idle(app)
                && stopped_at(app).is_some_and(|commit| commit != first)
                && app.inspector_state.hook_stop.is_some()
        });
        d.settle();
        assert!(
            d.has("The 'prepare-commit-msg' hook stopped the drop"),
            "{:?}",
            d.visible_labels()
        );

        d.click_label("Continue without hooks");
        d.run_until("the drop to finish", |app| {
            idle(app)
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.operation.is_none())
        });
        assert_eq!(super::rewrite::subjects(&repo), "fourth base");
        assert!(d.app.inspector_state.hook_stop.is_none());
    });
}

/// A reword of the rebase editor refused by `prepare-commit-msg` (it runs with `--no-verify`
/// too): said at once, and *Continue without hooks* gives the commit the message typed, not
/// the old one.
#[test]
fn e2e_a_reword_refused_by_prepare_commit_msg_keeps_the_message_typed() {
    run_isolated!(
        "e2e_a_reword_refused_by_prepare_commit_msg_keeps_the_message_typed",
        |area| {
            let repo = fixture_repo(area);
            hook(
                &repo,
                "prepare-commit-msg",
                "grep -q reworded \"$1\" && { echo 'JIRA: no ticket key' >&2; exit 1; }\nexit 0",
            );
            let mut d = open(&repo);
            d.app.selected_hashes = ["HEAD", "HEAD~1"]
                .iter()
                .map(|rev| super::rewrite::rev(&repo, rev))
                .collect();
            d.context_click_label("second");
            d.click_label("\u{E3B4} Edit messages of 2 commits...");
            d.target("Start Rebase").expect("the editor is shown");
            assert!(
                d.has_text_starting_with("Hooks run here: prepare-commit-msg"),
                "said before it starts: {:?}",
                d.visible_labels()
            );
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("second, reworded");
            d.click_label("Start Rebase");
            d.run_until("the reword to stop", |app| {
                idle(app) && app.inspector_state.hook_stop.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'prepare-commit-msg' hook stopped the rebase"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("JIRA: no ticket key"));
            assert_eq!(
                d.app.inspector_state.operation_summary, "second, reworded",
                "the message typed is in the panel, to change or keep"
            );
            // A refresh that ran while the rebase went on, between the `pick` of 'second' and
            // the `exec` that rewords it, read its old message at the step of this stop: shown
            // first, that message was kept by every later read, and *Continue* would have
            // committed it (the Windows suite under load). The next read puts back the message
            // git prepared for this stop.
            d.app.inspector_state.operation_message_key = None;
            d.app
                .repo_state
                .as_mut()
                .and_then(|repo| repo.operation_detail.as_mut())
                .expect("the stop is read")
                .message = Some("second".into());
            d.settle();
            assert_eq!(d.app.inspector_state.operation_summary, "second");
            d.app.refresh_state();
            d.run_until("the read again", idle);
            d.settle();
            assert_eq!(
                d.app.inspector_state.operation_summary, "second, reworded",
                "a read made while the rebase ran is replaced by the next"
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
                git_stdout(&repo, &["log", "--format=%s"]).trim(),
                "second, reworded\nbase"
            );
        }
    );
}

/// The last commit's message changed from its dialog is a `git commit --amend`: a `commit-msg`
/// hook that refuses it is said with *Retry without any hooks*, which keeps the message typed.
#[test]
fn e2e_the_last_commits_reword_refused_by_a_hook_is_retried_without_hooks() {
    run_isolated!(
        "e2e_the_last_commits_reword_refused_by_a_hook_is_retried_without_hooks",
        |area| {
            let repo = fixture_repo(area);
            hook(
                &repo,
                "commit-msg",
                "echo 'commitlint: subject may not be sentence-case' >&2\nexit 1",
            );
            let mut d = open(&repo);
            d.context_click_label("second");
            d.click_label("\u{E3B4} Edit commit message...");
            d.run_until("the dialog", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::RewordCommit {
                        impact: RewordScope::Head,
                        ..
                    })
                )
            });
            if let Some(PromptModal::RewordCommit { message, .. }) = d.app.prompt_modal.as_mut() {
                *message = "Second, reworded".into();
            }
            d.settle();
            d.click_label("Save Message");
            d.run_until("the reword to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'commit-msg' hook stopped the reword"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has("Message to save: Second, reworded"),
                "what Retry saves: {:?}",
                d.visible_labels()
            );
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "second"
            );
            d.click_label("Retry without any hooks");
            d.run_until("the reword", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "Second, reworded"
            );
        }
    );
}

/// A drop whose uncommitted changes conflict on the way back is done in part: git's words stay
/// in the status bar, never a conflict stop to continue nor a hook's refusal.
#[test]
fn e2e_a_drop_whose_changes_conflict_on_the_way_back_says_it_was_done() {
    run_isolated!(
        "e2e_a_drop_whose_changes_conflict_on_the_way_back_says_it_was_done",
        |area| {
            let repo = super::rewrite::drop_fixture(area);
            hook(&repo, "pre-commit", "exit 0");
            // `third.txt` edited and not committed: the drop removes it.
            fs::write(repo.join("third.txt"), "third, edited\n").expect("edit third.txt");
            let mut d = open(&repo);
            d.settle();
            drop_third(&mut d, &repo);
            d.run_until("the drop", |app| {
                idle(app) && status_text(app).starts_with("The commits were rewritten")
            });
            let status = status_text(&d.app);
            assert!(status.contains("'third.txt'"), "{status}");
            assert!(status.contains("autostash"), "{status}");
            assert!(!status.contains("Stopped on"), "{status}");
            assert!(d.app.hook_notice.is_none());
            assert!(d.app.inspector_state.hook_stop.is_none());
            assert_eq!(super::rewrite::subjects(&repo), "fourth second base");
        }
    );
}

/// An operation a hook stopped, then aborted in a terminal (which moves no ref, so only the
/// working-tree read sees it): the note goes with it, and never shows on a later operation.
#[test]
fn e2e_a_hook_note_goes_with_an_operation_aborted_in_a_terminal() {
    run_isolated!(
        "e2e_a_hook_note_goes_with_an_operation_aborted_in_a_terminal",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(&repo, &["checkout", "-q", "-b", "side", "HEAD~1"]);
            fs::write(repo.join("s.txt"), "s\n").expect("write s.txt");
            git(&repo, &["add", "s.txt"]);
            git(&repo, &["commit", "-qm", "side work"]);
            git(&repo, &["checkout", "-q", "main"]);
            hook(
                &repo,
                "prepare-commit-msg",
                "echo 'GEN: refused' >&2\nexit 1",
            );
            let out = Command::new("git")
                .args(["cherry-pick", "side"])
                .current_dir(&repo)
                .output()
                .expect("run git cherry-pick");
            assert!(!out.status.success(), "the hook stops it");
            let mut d = open(&repo);
            d.run_until("the cherry-pick to be detected", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.operation.as_deref() == Some("cherry-pick"))
            });
            d.settle();
            d.click_label("Continue Cherry-pick");
            d.run_until("Continue to fail", |app| {
                idle(app) && app.inspector_state.hook_stop.is_some()
            });

            git(&repo, &["cherry-pick", "--abort"]);
            d.app.refresh_incremental();
            d.run_until("the abort to be seen", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert!(d.app.inspector_state.hook_stop.is_none());

            // A merge started in a terminal has nothing to do with that hook.
            git(&repo, &["merge", "--no-commit", "--no-ff", "side"]);
            d.app.refresh_incremental();
            d.run_until("the merge to be seen", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.as_deref() == Some("merge"))
            });
            d.settle();
            assert!(
                !d.has("The 'prepare-commit-msg' hook stopped the merge"),
                "{:?}",
                d.visible_labels()
            );
            git(&repo, &["merge", "--abort"]);
        }
    );
}

/// A remote `origin` with `main` pushed (hooks off), the local `main` amended since (so only a
/// force push updates it), a tag `v1`, and a `pre-push` hook that refuses everything.
fn pushed_and_amended(area: &Path) -> (PathBuf, PathBuf) {
    let repo = fixture_repo(area);
    git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    let remote = area.join("origin.git");
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    git(&repo, &["commit", "-q", "--amend", "-m", "second, amended"]);
    git(&repo, &["tag", "v1"]);
    hook(
        &repo,
        "pre-push",
        "echo 'tests failed: 2 of 40' >&2\nexit 1",
    );
    (repo, remote)
}

/// Every way to push gets the note when `pre-push` refuses it, and its button pushes the same
/// thing again without hooks: a force push (same lease), *Push To…*, a tag.
#[test]
fn e2e_a_force_push_a_push_to_and_a_tag_refused_by_pre_push_are_pushed_without_hooks() {
    run_isolated!(
        "e2e_a_force_push_a_push_to_and_a_tag_refused_by_pre_push_are_pushed_without_hooks",
        |area| {
            let (repo, remote) = pushed_and_amended(area);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
            let mut d = open(&repo);
            d.settle();

            // A force push, with the lease.
            d.app.start_push(
                PushRequest::Force {
                    branch: "main".into(),
                    flag: "forceWithLease".into(),
                },
                SubmodulesFirst::Skip,
            );
            d.run_until("the force push to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'pre-push' hook stopped the force push"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("tests failed: 2 of 40"));
            assert_ne!(git_stdout(&remote, &["rev-parse", "main"]), head);
            d.click_label("Force push without hooks");
            d.run_until("the force push", |app| {
                idle(app) && app.hook_notice.is_none()
            });
            assert_eq!(git_stdout(&remote, &["rev-parse", "main"]), head);

            // *Push To…* another branch of the remote.
            d.app.start_push(
                PushRequest::To {
                    remote: "origin".into(),
                    target: "other".into(),
                    set_upstream: false,
                },
                SubmodulesFirst::Skip,
            );
            d.run_until("the push to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'pre-push' hook stopped the push to 'origin/other'"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Push without hooks");
            d.run_until("the push to", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(git_stdout(&remote, &["rev-parse", "other"]), head);

            // A tag.
            d.app.push_tags(vec!["v1".into()], false);
            d.run_until("the tag push to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'pre-push' hook stopped the push of tag 'v1'"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Push tag without hooks");
            d.run_until("the tag push", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&remote, &["rev-parse", "v1^{commit}"]),
                git_stdout(&repo, &["rev-parse", "v1^{commit}"])
            );
            assert!(repo.join(".git/hooks/pre-push").is_file());
        }
    );
}

/// A checkout whose `post-checkout` hook failed is done: the note above the graph says the hook
/// failed after it, with its words and its folder, and nothing to run again.
#[test]
fn e2e_a_post_checkout_hook_that_fails_is_said_after_the_checkout() {
    run_isolated!(
        "e2e_a_post_checkout_hook_that_fails_is_said_after_the_checkout",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
            git(&repo, &["branch", "feature", "HEAD~1"]);
            hook(
                &repo,
                "post-checkout",
                "echo 'npm install failed (offline)' >&2\nexit 1",
            );
            let mut d = open(&repo);
            d.settle();
            d.app.checkout_branch("feature");
            d.run_until("the checkout", |app| idle(app) && app.hook_notice.is_some());
            d.settle();
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "feature"
            );
            assert!(
                d.has("The 'post-checkout' hook failed after the checkout"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("npm install failed (offline)"));
            assert!(d.has_text_starting_with("Switched to 'feature': the checkout is done"));
            assert!(d.has("Open Hooks Folder"));
            assert!(!d.has("Retry without pre-rebase") && !d.has("Retry without any hooks"));
            // The status bar says it as the note does: done, with a warning, never a failure.
            let status = status_text(&d.app);
            assert!(crate::app::is_warning_status(&status), "{status}");
            assert!(!is_failure_status(&status), "{status}");
        }
    );
}

/// The retry of a push of the branch checked out runs only from the branch refused: another
/// checked out since (in a terminal, or a branch created in CtrlGit) is never pushed in its
/// place, forced or not.
#[test]
fn e2e_a_push_retry_never_pushes_a_branch_checked_out_since() {
    run_isolated!(
        "e2e_a_push_retry_never_pushes_a_branch_checked_out_since",
        |area| {
            let (repo, remote) = pushed_and_amended(area);
            git(&repo, &["checkout", "-q", "-b", "release"]);
            fs::write(repo.join("rel.txt"), "release work\n").expect("write rel.txt");
            git(&repo, &["add", "rel.txt"]);
            git(&repo, &["commit", "-qm", "release work"]);
            git(
                &repo,
                &["push", "-q", "--no-verify", "-u", "origin", "release"],
            );
            let release = git_stdout(&remote, &["rev-parse", "release"]);
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            git(&repo, &["checkout", "-q", "main"]);
            // The driver waits for a change to show; an untracked file is in nobody's way.
            fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
            let mut d = open(&repo);
            d.settle();

            // A plain force push of main, refused; release checked out in a terminal.
            d.app.start_push(
                PushRequest::Force {
                    branch: "main".into(),
                    flag: "--force".into(),
                },
                SubmodulesFirst::Skip,
            );
            d.run_until("the force push to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            git(&repo, &["checkout", "-q", "release"]);
            d.settle();
            d.click_label("Force push without hooks");
            d.run_until("the retry", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&remote, &["rev-parse", "release"]),
                release,
                "release is never forced in main's place"
            );
            assert!(
                status_text(&d.app).contains("'main' is no longer checked out"),
                "{}",
                status_text(&d.app)
            );

            // *Push To…* refused, then a branch created and checked out in CtrlGit.
            git(&repo, &["checkout", "-q", "main"]);
            d.app.refresh_state();
            d.run_until("main", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branch.as_deref() == Some("main"))
            });
            d.app.start_push(
                PushRequest::To {
                    remote: "origin".into(),
                    target: "other".into(),
                    set_upstream: false,
                },
                SubmodulesFirst::Skip,
            );
            d.run_until("the push to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            let QueuedJob {
                label,
                follow_up,
                job,
            } = create_branch_job("topic", "HEAD~1", true, false).expect("a job");
            d.app.queue_local_job(&label, follow_up, job);
            d.run_until("the branch", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branch.as_deref() == Some("topic"))
            });
            d.settle();
            d.click_label("Push without hooks");
            d.run_until("the retry", |app| idle(app) && app.hook_notice.is_none());
            let other = Command::new("git")
                .args(["rev-parse", "--verify", "-q", "other"])
                .current_dir(&remote)
                .output()
                .expect("run git rev-parse");
            assert!(!other.status.success(), "topic is never pushed to other");
        }
    );
}

/// With a `pre-push` hook that passes, git's own refusal of a push (a tag deleted meanwhile:
/// "src refspec … does not match any") is never put on the hook.
#[test]
fn e2e_a_push_of_a_missing_tag_is_not_put_on_a_passing_hook() {
    run_isolated!(
        "e2e_a_push_of_a_missing_tag_is_not_put_on_a_passing_hook",
        |area| {
            let (repo, _remote) = pushed_and_amended(area);
            hook(&repo, "pre-push", "exit 0");
            git(&repo, &["tag", "-d", "v1"]);
            let mut d = open(&repo);
            d.settle();
            d.app.push_tags(vec!["v1".into()], false);
            d.run_until("the push", |app| {
                idle(app) && status_text(app).contains("Failed to push tag 'v1'")
            });
            assert!(d.app.hook_notice.is_none());
        }
    );
}

/// *Reset Local to Here* whose checkout's `post-checkout` hook failed: the note says the reset
/// did not happen, and only the hook's own words are shown as the hook's.
#[test]
fn e2e_a_post_checkout_failure_before_a_reset_says_the_reset_was_not_done() {
    run_isolated!(
        "e2e_a_post_checkout_failure_before_a_reset_says_the_reset_was_not_done",
        |area| {
            let (repo, _remote) = pushed_and_amended(area);
            git(&repo, &["checkout", "-q", "-b", "release"]);
            fs::write(repo.join("rel.txt"), "release work\n").expect("write rel.txt");
            git(&repo, &["add", "rel.txt"]);
            git(&repo, &["commit", "-qm", "release work"]);
            git(
                &repo,
                &["push", "-q", "--no-verify", "-u", "origin", "release"],
            );
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            git(&repo, &["checkout", "-q", "main"]);
            // The driver waits for a change to show; an untracked file is in nobody's way.
            fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
            hook(
                &repo,
                "post-checkout",
                "echo 'npm install failed (offline)' >&2\nexit 1",
            );
            let mut d = open(&repo);
            d.settle();
            let QueuedJob {
                label,
                follow_up,
                job,
            } = reset_local_to_remote_job("origin/release", false).expect("a job");
            d.app.queue_local_job(&label, follow_up, job);
            d.run_until("the note", |app| idle(app) && app.hook_notice.is_some());
            let notice = d.app.hook_notice.clone().expect("the note");
            assert_eq!(notice.stop.tail, ["npm install failed (offline)"]);
            let detail = notice.detail.unwrap_or_default();
            assert!(detail.contains("was not reset"), "{detail}");
            assert!(!detail.contains("the checkout is done"), "{detail}");
            // The reset not done is a failure, whatever the hook.
            let status = status_text(&d.app);
            assert!(is_failure_status(&status), "{status}");
            assert!(!crate::app::is_warning_status(&status), "{status}");
        }
    );
}

/// With *Skip hooks when replaying commits* on, the rebase editor does not say hooks run: they
/// don't.
#[test]
fn e2e_the_editor_says_no_hooks_run_when_they_are_skipped() {
    run_isolated!(
        "e2e_the_editor_says_no_hooks_run_when_they_are_skipped",
        |area| {
            let repo = fixture_repo(area);
            hook(&repo, "prepare-commit-msg", "exit 1");
            let mut d = open(&repo);
            d.app.config.git_skip_hooks_when_replaying = true;
            ctrlgit_core::git::exec::set_skip_hooks_when_replaying(true);
            d.app.selected_hashes = ["HEAD", "HEAD~1"]
                .iter()
                .map(|rev| super::rewrite::rev(&repo, rev))
                .collect();
            d.context_click_label("second");
            d.click_label("\u{E3B4} Edit messages of 2 commits...");
            d.target("Start Rebase").expect("the editor is shown");
            assert!(!d.has_text_starting_with("Hooks run here:"));
        }
    );
}

/// *Force Push* refused by `pre-push`: *Force push without hooks* keeps the exact
/// lease the user saw, so a remote branch moved meanwhile is never overwritten.
#[test]
fn e2e_a_replace_refused_by_pre_push_keeps_its_lease_without_hooks() {
    run_isolated!(
        "e2e_a_replace_refused_by_pre_push_keeps_its_lease_without_hooks",
        |area| {
            let (repo, remote) = pushed_and_amended(area);
            let seen = git_stdout(&remote, &["rev-parse", "main"])
                .trim()
                .to_string();
            let mut d = open(&repo);
            d.settle();
            let replace = PushRequest::Replace {
                branch: "main".into(),
                remote_branch: "origin/main".into(),
                tip: seen.clone(),
            };
            d.app.start_push(replace.clone(), SubmodulesFirst::Skip);
            d.run_until("the replace to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'pre-push' hook stopped the force push"),
                "{:?}",
                d.visible_labels()
            );
            // Someone else pushes meanwhile.
            git(
                &repo,
                &[
                    "push",
                    "-q",
                    "--no-verify",
                    "--force",
                    "origin",
                    "HEAD~1:refs/heads/main",
                ],
            );
            let moved = git_stdout(&remote, &["rev-parse", "main"]);
            d.click_label("Force push without hooks");
            d.run_until("the retry", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&remote, &["rev-parse", "main"]),
                moved,
                "the lease refused it: {}",
                status_text(&d.app)
            );
            assert!(
                status_text(&d.app).contains("changed since"),
                "{}",
                status_text(&d.app)
            );

            // With the lease on what the remote has now, it replaces it.
            d.app.start_push(
                PushRequest::Replace {
                    branch: "main".into(),
                    remote_branch: "origin/main".into(),
                    tip: moved.trim().to_string(),
                },
                SubmodulesFirst::Skip,
            );
            d.run_until("refused again", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            d.click_label("Force push without hooks");
            d.run_until("the replace", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&remote, &["rev-parse", "main"]),
                git_stdout(&repo, &["rev-parse", "main"])
            );
        }
    );
}

/// A branch dropped on a remote one, refused by `pre-push`: *Push without hooks* pushes that
/// branch, whatever is checked out.
#[test]
fn e2e_a_branch_dropped_on_a_remote_refused_by_pre_push_is_pushed_without_hooks() {
    run_isolated!(
        "e2e_a_branch_dropped_on_a_remote_refused_by_pre_push_is_pushed_without_hooks",
        |area| {
            let (repo, remote) = pushed_and_amended(area);
            git(&repo, &["branch", "feature", "HEAD~1"]);
            let mut d = open(&repo);
            d.settle();
            d.app.start_push(
                PushRequest::Branch {
                    label: "\u{E4C0} Push 'feature' to 'origin/feature'".into(),
                    local: "feature".into(),
                    remote: "origin".into(),
                    target: "feature".into(),
                    set_upstream: false,
                    force: false,
                },
                SubmodulesFirst::Skip,
            );
            d.run_until("the push to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'pre-push' hook stopped the push"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Push without hooks");
            d.run_until("the push", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&remote, &["rev-parse", "feature"]),
                git_stdout(&repo, &["rev-parse", "feature"])
            );
        }
    );
}

/// `pushed_and_amended`, with a commit of someone else's pushed on top of the old `main`:
/// *Integrate and Replace* re-applies it on the amended `main`, then replaces `origin/main`.
fn someone_elses_commit_on_top(area: &Path) -> (PathBuf, PathBuf, String, String) {
    let (repo, remote) = pushed_and_amended(area);
    git(&repo, &["checkout", "-q", "-b", "theirs", "origin/main"]);
    fs::write(repo.join("their.txt"), "theirs\n").expect("write their.txt");
    git(&repo, &["add", "their.txt"]);
    git(&repo, &["commit", "-qm", "their work"]);
    git(
        &repo,
        &["push", "-q", "--no-verify", "origin", "theirs:main"],
    );
    let theirs = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["branch", "-q", "-D", "theirs"]);
    git(&repo, &["fetch", "-q", "origin"]);
    fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
    let tip = git_stdout(&remote, &["rev-parse", "main"])
        .trim()
        .to_string();
    (repo, remote, tip, theirs)
}

fn integrate(tip: &str, theirs: &str) -> PushRequest {
    PushRequest::Integrate {
        branch: "main".into(),
        remote_branch: "origin/main".into(),
        tip: tip.to_string(),
        commits: vec![theirs.to_string()],
    }
}

/// *Integrate and Replace* whose force push `pre-push` refused: their commits are re-applied,
/// and *Force push without hooks* pushes only, with the lease (never re-applies them again).
#[test]
fn e2e_integrate_and_replace_refused_by_pre_push_is_pushed_without_hooks() {
    run_isolated!(
        "e2e_integrate_and_replace_refused_by_pre_push_is_pushed_without_hooks",
        |area| {
            let (repo, remote, tip, theirs) = someone_elses_commit_on_top(area);
            let mut d = open(&repo);
            d.settle();
            d.app
                .start_push(integrate(&tip, &theirs), SubmodulesFirst::Skip);
            d.run_until("the push to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'pre-push' hook stopped the force push"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "their work",
                "re-applied"
            );
            d.click_label("Force push without hooks");
            d.run_until("the push", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&remote, &["rev-parse", "main"]),
                git_stdout(&repo, &["rev-parse", "main"])
            );
            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s", "-3"]).trim(),
                "their work\nsecond, amended\nbase",
                "re-applied once"
            );
        }
    );
}

/// *Integrate and Replace* where one of their commits changes nothing on the amended branch
/// (its change is already there): the cherry-pick stopped empty and said to skip it, and once
/// skipped the commit was offered again at every push (code review of 2026-11-25, M1). It is
/// kept as an empty commit saying where it comes from, and the force push goes on (here refused
/// by the fixture's `pre-push`, whose note offers to push without hooks).
#[test]
fn e2e_integrate_and_replace_keeps_a_pick_whose_change_is_already_there() {
    run_isolated!(
        "e2e_integrate_and_replace_keeps_a_pick_whose_change_is_already_there",
        |area| {
            let (repo, _remote, tip, theirs) = someone_elses_commit_on_top(area);
            fs::write(repo.join("their.txt"), "theirs\n").expect("write their.txt");
            git(&repo, &["add", "their.txt"]);
            git(&repo, &["commit", "-qm", "the same change, made here"]);
            let mut d = open(&repo);
            d.settle();
            d.app
                .start_push(integrate(&tip, &theirs), SubmodulesFirst::Skip);
            d.run_until("the force push to be refused by pre-push", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            assert_eq!(ctrlgit_core::git::gitdir::detect_operation(&repo), None);
            let message = git_stdout(&repo, &["show", "-s", "--format=%B", "HEAD"]);
            assert!(
                message.starts_with("their work")
                    && message.contains(&format!("(cherry picked from commit {theirs})")),
                "{message}"
            );
            assert_eq!(
                git_stdout(&repo, &["diff", "--name-only", "HEAD~1", "HEAD"]).trim(),
                "",
                "kept empty"
            );
        }
    );
}

/// *Integrate and Replace* whose force push Git LFS refused for files someone else locked: the
/// locks are said, as for any push, never a hook with *Force push without hooks*.
#[test]
fn e2e_integrate_and_replace_refused_by_lfs_locks_says_the_locks() {
    run_isolated!(
        "e2e_integrate_and_replace_refused_by_lfs_locks_says_the_locks",
        |area| {
            let (repo, _remote, tip, theirs) = someone_elses_commit_on_top(area);
            hook(
                &repo,
                "pre-push",
                "echo 'Unable to push locked files:' >&2\n\
                 echo '* assets/logo.psd - Ann' >&2\n\
                 echo 'ERROR: Cannot update locked files.' >&2\n\
                 exit 1",
            );
            let mut d = open(&repo);
            d.settle();
            d.app
                .start_push(integrate(&tip, &theirs), SubmodulesFirst::Skip);
            d.run_until("the push to be refused", |app| {
                idle(app) && status_text(app).contains("Push stopped by Git LFS locks")
            });
            // Their commits are re-applied all the same: the status still says so.
            assert!(
                status_text(&d.app).starts_with(
                    "Their commits are re-applied on 'main', but: Push stopped by Git LFS locks"
                ),
                "{}",
                status_text(&d.app)
            );
            d.settle();
            assert!(d.app.hook_notice.is_none(), "{:?}", status_text(&d.app));
            assert!(
                status_text(&d.app).contains("assets/logo.psd - Ann"),
                "{}",
                status_text(&d.app)
            );
            assert!(
                !d.has("Force push without hooks"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// *Integrate and Replace* whose cherry-pick `prepare-commit-msg` stopped: the panel names the
/// hook (not a conflict), and the status says to push again once it is continued.
#[test]
fn e2e_integrate_and_replace_stopped_by_prepare_commit_msg_is_said_in_the_panel() {
    run_isolated!(
        "e2e_integrate_and_replace_stopped_by_prepare_commit_msg_is_said_in_the_panel",
        |area| {
            let (repo, _remote, tip, theirs) = someone_elses_commit_on_top(area);
            hook(
                &repo,
                "prepare-commit-msg",
                "echo 'JIRA: no ticket key' >&2\nexit 1",
            );
            let mut d = open(&repo);
            d.settle();
            d.app
                .start_push(integrate(&tip, &theirs), SubmodulesFirst::Skip);
            d.run_until("the cherry-pick to stop", |app| {
                idle(app) && app.inspector_state.hook_stop.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'prepare-commit-msg' hook stopped the cherry-pick"),
                "{:?}",
                d.visible_labels()
            );
            // The hook's own words only, never CtrlGit's sentence.
            assert_eq!(
                d.app
                    .inspector_state
                    .hook_stop
                    .as_ref()
                    .map(|stop| stop.tail.clone()),
                Some(vec!["JIRA: no ticket key".to_string()])
            );
            assert!(
                status_text(&d.app).contains("once the cherry-pick is continued, Force Push again"),
                "{}",
                status_text(&d.app)
            );
            d.click_label("Continue without hooks");
            d.run_until("the cherry-pick", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "their work"
            );
        }
    );
}

/// `topic` rebased onto `main` and stopped at the conflict of its first commit, with a
/// `prepare-commit-msg` hook that needs a branch name. Its three commits: `f.txt`'s first line,
/// its second line (both in conflict with `main`'s), and `h.txt` (in conflict with `main`'s
/// whatever the first two became).
fn rebase_with_conflicts_after_a_hook(area: &Path) -> PathBuf {
    let repo = area.join("steps");
    fs::create_dir_all(&repo).expect("create the repository folder");
    let commit = |message: &str, files: &[(&str, &str)]| {
        for (name, content) in files {
            fs::write(repo.join(name), content).expect("write a file");
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", message]);
    };
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    commit("base", &[("f.txt", "one\ntwo\n"), ("h.txt", "h\n")]);
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    commit("topic: first line", &[("f.txt", "ONE\ntwo\n")]);
    commit("topic: second line", &[("f.txt", "ONE\nTWO\n")]);
    commit("topic: h", &[("h.txt", "h topic\n")]);
    git(&repo, &["checkout", "-q", "main"]);
    commit(
        "main: both",
        &[("f.txt", "one main\ntwo main\n"), ("h.txt", "h main\n")],
    );
    git(&repo, &["checkout", "-q", "topic"]);
    hook(
        &repo,
        "prepare-commit-msg",
        "git symbolic-ref -q HEAD >/dev/null || { echo 'GEN: no branch name' >&2; exit 1; }",
    );
    let out = Command::new("git")
        .args(["-c", "rerere.enabled=false", "rebase", "main"])
        .current_dir(&repo)
        .output()
        .expect("run git rebase");
    assert!(!out.status.success(), "a conflict stops the rebase");
    repo
}

/// The commit the operation in progress stopped at, as last read.
fn stopped_at(app: &CtrlGitApp) -> Option<String> {
    app.repo_state
        .as_ref()
        .and_then(|r| r.operation_detail.as_ref())
        .and_then(|o| o.commit.clone())
}

/// A commit skipped at a conflict, the next one stopping on the same file in conflict: the merge
/// tool shows the new conflict, not the one of the commit skipped (manual check 2026-11-25: it
/// kept the old one, its picks with it).
#[test]
fn e2e_a_skip_that_stops_on_the_same_file_shows_its_new_conflict() {
    run_isolated!(
        "e2e_a_skip_that_stops_on_the_same_file_shows_its_new_conflict",
        |area| {
            let repo = rebase_with_conflicts_after_a_hook(area);
            let mut d = open(&repo);
            d.run_until("the conflict to be read", |app| {
                idle(app) && stopped_at(app).is_some()
            });
            d.settle();
            let first = stopped_at(&d.app).expect("the stopped commit");
            d.click_label("f.txt");
            d.settle();
            let incoming = |app: &CtrlGitApp| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .and_then(|editor| editor.versions.incoming.clone())
            };
            assert!(
                incoming(&d.app).is_some_and(|text| text.contains("ONE") && !text.contains("TWO")),
                "{:?}",
                incoming(&d.app)
            );

            // A fetch that moves the branch the rebase goes onto is the same step: the
            // editor and its picks stay.
            let mut moved = d.app.repo_state.clone().expect("the state");
            let step = super::super::conflicts::operation_step_of(&moved);
            if let Some(detail) = moved.operation_detail.as_mut() {
                detail.target = "1234567".to_string();
                detail.source = "elsewhere".to_string();
            }
            assert_eq!(super::super::conflicts::operation_step_of(&moved), step);

            d.click_label(&format!("Skip commit {first}"));
            d.settle();
            d.click_label("Skip commit");
            d.run_until("the next commit stopped", |app| {
                idle(app) && stopped_at(app).is_some_and(|commit| commit != first)
            });
            d.settle();
            assert!(
                incoming(&d.app).is_some_and(|text| text.contains("TWO")),
                "the second commit's conflict: {:?}",
                incoming(&d.app)
            );
        }
    );
}

/// Continue without hooks after a conflict resolved, and the commit after it stops on another
/// conflict: its message is git's without the cut line git writes above the conflicts with
/// `commit.cleanup=scissors` (it was in the Description), and the panel gives back the room of
/// the hook's note (its message and buttons stayed halfway up).
#[test]
fn e2e_continue_without_hooks_that_stops_on_a_conflict_shows_a_clean_panel() {
    run_isolated!(
        "e2e_continue_without_hooks_that_stops_on_a_conflict_shows_a_clean_panel",
        |area| {
            let repo = rebase_with_conflicts_after_a_hook(area);
            let mut d = open(&repo);
            d.run_until("the conflict to be read", |app| {
                idle(app) && stopped_at(app).is_some()
            });
            d.settle();
            let abort_at = d.target("Abort Rebase").expect("Abort Rebase").y;

            // The first commit's conflict resolved with its side, then continued: the hook stops it.
            git(&repo, &["checkout", "--theirs", "f.txt"]);
            git(&repo, &["add", "f.txt"]);
            d.app.refresh_state();
            d.run_until("the conflict resolved", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.is_empty())
            });
            d.settle();
            d.click_label("Continue Rebase");
            d.run_until("the hook to stop it", |app| {
                idle(app) && app.inspector_state.hook_stop.is_some()
            });
            d.settle();
            assert!(
                d.has("Rebase Stopped by a Hook"),
                "{:?}",
                d.visible_labels()
            );

            d.click_label("Continue without hooks");
            d.run_until("the conflict of 'topic: h'", |app| {
                idle(app)
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.working.conflicts.iter().any(|file| file.path == "h.txt")
                    })
            });
            d.settle();
            assert_eq!(d.app.inspector_state.operation_summary, "topic: h");
            assert_eq!(
                d.app.inspector_state.operation_description, "",
                "git's cut line and conflicts are not the message"
            );
            assert!(d.app.inspector_state.hook_stop.is_none());
            let now = d.target("Abort Rebase").expect("Abort Rebase").y;
            assert!(
                (now - abort_at).abs() < 2.0,
                "the buttons are back at the bottom: {abort_at} then {now}"
            );
        }
    );
}

// Code review of 2026-11-25, phase 5: hooks and operations in progress.

/// A second repository, `area/second/repo`, with a change for the driver to wait for.
fn second_repo(area: &Path) -> PathBuf {
    let second = area.join("second");
    fs::create_dir_all(&second).expect("create the second area");
    fixture_repo(&second)
}

/// Shows the repository `repo` (another tab, or back) and waits for it to be read.
fn switch_to(d: &mut Driver, repo: &Path) {
    let root = repo.to_string_lossy().into_owned();
    d.app.open_repository(root.clone());
    d.run_until("the repository to be shown", |app| {
        app.repo_root == root && idle(app) && app.repo_state.is_some()
    });
    d.settle();
}

fn shows(d: &Driver, text: &str) -> bool {
    d.visible_labels().iter().any(|label| label.contains(text))
}

/// Drops "third" (a rebase) with a `prepare-commit-msg` hook that refuses the detached HEAD: the
/// drop stops at once on "fourth", the operation panel saying so.
fn drop_stopped_by_a_hook(area: &Path) -> (PathBuf, Driver) {
    let repo = clean_drop_fixture(area);
    hook(
        &repo,
        "prepare-commit-msg",
        "git symbolic-ref -q HEAD >/dev/null || { echo 'GEN: no branch name, no ticket' >&2; exit 1; }",
    );
    let mut d = open(&repo);
    d.settle();
    super::rewrite::select_rows(&mut d, &repo, &[("HEAD~1", "third")]);
    d.key(Key::Delete, Modifiers::NONE);
    d.run_until("the question", super::rewrite::drop_asked);
    d.settle_until_still();
    d.click_label("Drop Commit");
    d.run_until("the drop to stop", |app| {
        idle(app) && app.inspector_state.hook_stop.is_some()
    });
    d.settle();
    assert!(d.has("Drop Stopped by a Hook"), "{:?}", d.visible_labels());
    (repo, d)
}

/// The operation panel of a drop stopped by a hook: the title names the hook as the reason, its
/// changes are *Staged Files*, never resolutions.
fn assert_said_as_a_hooks_stop(d: &Driver, step: &str) {
    let labels = d.visible_labels();
    assert!(d.has("Drop Stopped by a Hook"), "{step}: {labels:?}");
    assert!(
        d.has("The 'prepare-commit-msg' hook stopped the drop"),
        "{step}: {labels:?}"
    );
    for wrong in [
        "Drop Conflicts",
        "Resolved Files",
        "Restart conflicts",
        "all conflicts resolved",
        "All conflicts resolved",
    ] {
        assert!(!shows(d, wrong), "{step}: '{wrong}' in {labels:?}");
    }
}

/// M4: a drop stopped by `prepare-commit-msg`; another repository's tab, and back. Nothing
/// changed in the repository: the panel still says the hook stopped it (it said *Drop
/// Conflicts*, "all conflicts resolved", *Restart conflicts*).
#[test]
fn e2e_the_hook_stop_survives_a_tab_switch() {
    run_isolated!("e2e_the_hook_stop_survives_a_tab_switch", |area| {
        let other = second_repo(area);
        let (repo, mut d) = drop_stopped_by_a_hook(area);
        assert_said_as_a_hooks_stop(&d, "before");

        // Another commit selected, then the changes again: still said.
        let first = super::rewrite::rev(&repo, "HEAD~1");
        if let Some(row) = d.commit_row(&first[..7], "second") {
            d.click(row);
            d.settle();
        }
        d.app.show_working_changes();
        d.settle();
        assert_said_as_a_hooks_stop(&d, "after another commit was selected");

        switch_to(&mut d, &other);
        assert!(!d.has("Drop Stopped by a Hook"), "not the other's");
        assert!(
            d.app.inspector_state.hook_stop.is_none(),
            "the other repository has no hook's stop"
        );
        switch_to(&mut d, &repo);
        d.app.show_working_changes();
        d.settle();
        assert_eq!(
            d.app
                .repo_state
                .as_ref()
                .and_then(|r| r.operation.as_deref()),
            Some("rebase"),
            "the drop is still in progress"
        );
        assert_said_as_a_hooks_stop(&d, "after a visit to another repository");
        assert!(d.has("Continue without hooks"), "{:?}", d.visible_labels());
    });
}

/// M5: *Dismiss* on the operation panel's hook note hides the note; the step is still one a
/// hook stopped, never in conflict, and *Continue without hooks* is still there.
#[test]
fn e2e_dismissing_the_panels_hook_note_does_not_turn_it_into_resolved_conflicts() {
    run_isolated!(
        "e2e_dismissing_the_panels_hook_note_does_not_turn_it_into_resolved_conflicts",
        |area| {
            let (_repo, mut d) = drop_stopped_by_a_hook(area);
            d.click_label("Dismiss");
            d.settle();
            assert!(!d.has("The 'prepare-commit-msg' hook stopped the drop"));
            let labels = d.visible_labels();
            for wrong in [
                "Resolved Files",
                "Restart conflicts",
                "Restart Conflicts",
                "all conflicts resolved",
                "All conflicts resolved",
            ] {
                assert!(!shows(&d, wrong), "'{wrong}' in {labels:?}");
            }
            assert!(d.has("Drop Stopped by a Hook"), "{labels:?}");
            assert!(d.has("Continue without hooks"), "{labels:?}");
        }
    );
}

/// The operation panel's message and buttons, drawn in full: a widget there and its text inside
/// what is shown of the panel (a panel cut short keeps its widgets, below the window's edge).
fn assert_operation_panel_whole(d: &Driver, step: &str) {
    for label in ["Continue without hooks", "Abort Drop", "Message of commit"] {
        assert!(
            shows_whole(d, label),
            "{step}: {label} not shown in {:?}",
            d.visible_labels()
        );
    }
    for label in ["Continue without hooks", "Abort Drop"] {
        assert!(d.has(label), "{step}: no {label} widget");
    }
}

/// A text starting with `prefix` (the message heading names the commit) shown whole.
fn shows_whole(d: &Driver, prefix: &str) -> bool {
    d.texts
        .iter()
        .any(|hit| hit.text.starts_with(prefix) && hit.clip.contains_rect(hit.rect))
}

/// A short window with the Git Console open leaves the operation panel little height: nothing in
/// it is drawn over anything else (user report 2026-11-28, v0.25.0: the message and the
/// progress were drawn over the list of files), and *Continue* and *Abort* stay in sight.
#[test]
fn e2e_the_operation_panel_fits_a_short_window_with_the_console_open() {
    run_isolated!(
        "e2e_the_operation_panel_fits_a_short_window_with_the_console_open",
        |area| {
            let (_repo, mut d) = drop_stopped_by_a_hook(area);
            d.app.console_state.is_open = true;
            d.app.console_state.height = 700.0;
            for viewport in [vec2(1280.0, 620.0), vec2(800.0, 500.0), vec2(1440.0, 900.0)] {
                d.viewport = viewport;
                d.settle();
                d.settle();
                let inspector = d.app.config.inspector_width.clamp(200.0, 750.0);
                let in_inspector = |hit: &TextHit| hit.rect.left() >= viewport.x - inspector - 1.0;
                let problems = text_problems(d.texts.iter().filter(|t| in_inspector(t)), &d.inputs);
                assert!(problems.is_empty(), "{viewport:?}: {problems:#?}");
                for label in ["Abort Drop", "Continue Drop"] {
                    assert!(
                        shows_whole(&d, label),
                        "{viewport:?}: {label} not in sight in {:?}",
                        d.visible_labels()
                    );
                }
            }
        }
    );
}

/// The operation panel's message and buttons survive a few frames with no room (the window
/// minimized, which Windows reports as a zero size, or made very short), and a hook note that
/// appears on a panel already shown without one: they came back no more, or were pushed out of
/// sight (user report 2026-11-28, v0.25.0: a rebase stopped by a hook showed only its staged
/// files, with no *Continue without hooks*, *Continue* or *Abort*). The height kept for them was
/// measured from the panel egui had already cut to that height and to the room left, so it could
/// never grow.
#[test]
fn e2e_the_operation_panels_buttons_come_back_after_a_frame_with_no_room() {
    run_isolated!(
        "e2e_the_operation_panels_buttons_come_back_after_a_frame_with_no_room",
        |area| {
            let (_repo, mut d) = drop_stopped_by_a_hook(area);
            assert_operation_panel_whole(&d, "before");
            let full = d.viewport;
            for room in [vec2(0.0, 0.0), vec2(full.x, 120.0)] {
                d.viewport = room;
                d.settle();
                d.viewport = full;
                d.settle();
                assert_operation_panel_whole(&d, &format!("after a frame of {room:?}"));
            }
            // The panel shown without the hook's note (its *Dismiss*), then the note again: it
            // takes its room. (The status bar says the hook's stop all along.)
            let stop = d.app.inspector_state.hook_stop.take();
            d.settle();
            assert!(!d.has("Dismiss"), "{:?}", d.visible_labels());
            d.app.inspector_state.hook_stop = stop;
            d.settle();
            assert!(d.has("Dismiss"), "{:?}", d.visible_labels());
            assert_operation_panel_whole(&d, "after the note came back");
        }
    );
}

/// M6: a commit cancelled while its `pre-commit` hook runs: the user stopped it, not the hook,
/// and *Commit without hooks* is not offered.
#[test]
fn e2e_a_commit_cancelled_while_its_hook_runs_is_not_put_on_the_hook() {
    run_isolated!(
        "e2e_a_commit_cancelled_while_its_hook_runs_is_not_put_on_the_hook",
        |area| {
            let repo = fixture_repo(area);
            hook(&repo, "pre-commit", "sleep 6\nexit 0");
            let mut d = open(&repo);
            d.click_label("Changes");
            d.settle();
            d.click_label("Stage all");
            d.run_until("the change to be staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty())
            });
            d.app.inspector_state.commit_message = "Slow lint".into();
            d.settle();
            d.click_label("Commit changes to 1 file");
            d.run_until("the commit to run", |app| app.running_here().is_some());
            d.settle();
            d.click_label("Cancel");
            d.run_until("the commit to end", |app| {
                idle(app) && app.inspector_state.commit_error.is_some()
            });
            d.settle();
            let status = status_text(&d.app);
            assert!(
                d.app.inspector_state.commit_hook_stop.is_none(),
                "cancelled by the user, said as a hook's refusal: {:?} / {status}",
                d.app.inspector_state.commit_hook_stop
            );
            assert!(!d.has("Commit without hooks"), "{:?}", d.visible_labels());
            assert_eq!(d.app.inspector_state.commit_message, "Slow lint");
        }
    );
}

/// B11: a commit refused by a slow `pre-commit` while another repository is shown: coming back,
/// the message is in the box and the note says the hook stopped it, with *Commit without hooks*.
#[test]
fn e2e_a_commit_refused_while_another_repository_is_shown_keeps_its_message() {
    run_isolated!(
        "e2e_a_commit_refused_while_another_repository_is_shown_keeps_its_message",
        |area| {
            let other = second_repo(area);
            let repo = fixture_repo(area);
            hook(
                &repo,
                "pre-commit",
                "sleep 3\necho 'lint-staged: 3 problems' >&2\nexit 1",
            );
            let mut d = open(&repo);
            d.click_label("Changes");
            d.settle();
            d.click_label("Stage all");
            d.run_until("the change to be staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty())
            });
            d.app.inspector_state.commit_message = "A message I typed".into();
            d.settle();
            d.click_label("Commit changes to 1 file");
            d.run_until("the commit to run", |app| app.local_jobs_pending > 0);
            let root = other.to_string_lossy().into_owned();
            d.app.open_repository(root.clone());
            d.run_until("the commit to be refused", |app| {
                app.repo_root == root && idle(app)
            });
            d.settle();
            assert!(
                d.app.inspector_state.commit_error.is_none()
                    && d.app.inspector_state.commit_message.is_empty(),
                "the other repository's box"
            );
            switch_to(&mut d, &repo);
            d.click_label("Changes");
            d.settle();
            let labels = d.visible_labels();
            assert_eq!(
                d.app.inspector_state.commit_message, "A message I typed",
                "the message typed is back in the box: {labels:?}"
            );
            assert!(
                d.has_text_starting_with("The 'pre-commit' hook stopped the commit"),
                "{labels:?}"
            );
            assert!(d.has("Commit without hooks"), "{labels:?}");
        }
    );
}

/// A repository with a remote whose `pre-push` hook refuses every push.
fn push_refusing_repo(area: &Path) -> PathBuf {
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
    repo
}

/// B10: two repositories whose pushes `pre-push` refused: each keeps its note above the graph.
#[test]
fn e2e_each_repository_keeps_its_note_above_the_graph() {
    run_isolated!(
        "e2e_each_repository_keeps_its_note_above_the_graph",
        |area| {
            let first = push_refusing_repo(area);
            let second_area = area.join("second");
            fs::create_dir_all(&second_area).expect("second area");
            let second = push_refusing_repo(&second_area);
            let mut d = open(&first);
            d.settle();
            d.app.execute_palette_command(PaletteCommand::Push);
            d.run_until("the first push to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.app.config.trusted_repositories.push(
                ctrlgit_core::trust::trust_key(second.to_str().expect("UTF-8")).expect("repo"),
            );
            switch_to(&mut d, &second);
            d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
            assert!(
                !d.has("The 'pre-push' hook stopped the push"),
                "not the first's"
            );
            d.app.execute_palette_command(PaletteCommand::Push);
            d.run_until("the second push to be refused", |app| {
                idle(app)
                    && app
                        .hook_notice
                        .as_ref()
                        .is_some_and(|n| n.root == app.repo_root)
            });
            switch_to(&mut d, &first);
            assert!(
                d.has("The 'pre-push' hook stopped the push"),
                "the first repository's note: {:?}",
                d.visible_labels()
            );
            assert!(d.has("Push without hooks"), "{:?}", d.visible_labels());
        }
    );
}

/// `topic` and `release` off `main`, `topic` checked out, a `pre-rebase` hook that refuses
/// every rebase; the tip of `release`.
fn rebase_refusing_repo(area: &Path) -> (PathBuf, String) {
    let repo = fixture_repo(area);
    git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
    git(&repo, &["checkout", "-q", "-b", "release", "HEAD~1"]);
    fs::write(repo.join("r.txt"), "r\n").expect("write r.txt");
    git(&repo, &["add", "r.txt"]);
    git(&repo, &["commit", "-qm", "release work"]);
    git(&repo, &["checkout", "-q", "-b", "topic", "main~1"]);
    fs::write(repo.join("t.txt"), "t\n").expect("write t.txt");
    git(&repo, &["add", "t.txt"]);
    git(&repo, &["commit", "-qm", "topic work"]);
    hook(
        &repo,
        "pre-rebase",
        "echo 'never rebase a published branch' >&2\nexit 1",
    );
    fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
    let release = git_stdout(&repo, &["rev-parse", "release"])
        .trim()
        .to_string();
    (repo, release)
}

/// A7: `pre-rebase` refuses rebasing `topic` onto `main`; the user checks out `release` in a
/// terminal. The note goes with the refresh that sees it, and a retry asked meanwhile (the note
/// still drawn) never rebases `release`: it is refused with the sentence of every such refusal.
#[test]
fn e2e_a_rebase_retry_never_rebases_a_branch_checked_out_since() {
    run_isolated!(
        "e2e_a_rebase_retry_never_rebases_a_branch_checked_out_since",
        |area| {
            let (repo, release) = rebase_refusing_repo(area);
            let mut d = open(&repo);
            d.settle();
            d.app.handle_branch_action(
                &d.ctx.clone(),
                BranchAction::RebaseCurrentOnto("main".into()),
            );
            d.run_until("the rebase to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(d.has("The 'pre-rebase' hook stopped the rebase"));
            // In a terminal, before any refresh sees it: the note is still drawn.
            git(&repo, &["checkout", "-q", "release"]);
            d.click_label("Retry without pre-rebase");
            d.run_until("the retry", |app| {
                idle(app) && status_text(app).starts_with("Nothing was rebased")
            });
            assert_eq!(
                status_text(&d.app),
                "Nothing was rebased: 'topic' is no longer checked out. Check it out and rebase again."
            );
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "release"]).trim(),
                release,
                "the retry rebased 'release', a branch never asked to rebase"
            );

            // Refused again, then the checkout: the refresh that sees it takes the note away.
            git(&repo, &["checkout", "-q", "topic"]);
            d.app.handle_branch_action(
                &d.ctx.clone(),
                BranchAction::RebaseCurrentOnto("main".into()),
            );
            // After the read of the configuration on its thread, if any (I2 of the release
            // review of 2026-12-07): a note still there from before would pass alone.
            d.run_until("the rebase to be refused again", |app| {
                app.reads_pending == 0 && idle(app) && app.hook_notice.is_some()
            });
            git(&repo, &["checkout", "-q", "release"]);
            d.app.refresh_state();
            d.run_until("the refresh", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branch.as_deref() == Some("release"))
            });
            d.settle();
            assert!(
                d.app.hook_notice.is_none(),
                "the note outlived the checkout"
            );
            assert!(
                !d.has("Retry without pre-rebase"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "release"]).trim(), release);
        }
    );
}

/// Phase 6 of the plan after review 2026-11-25 (left open by the review's phase 5): a rebase
/// refused by a slow `pre-rebase` while another repository is shown was said in the status bar
/// only. Coming back, the note above the graph says the hook stopped it, with *Retry without
/// pre-rebase*, which rebases the branch refused, as for a refused commit (B11).
#[test]
fn e2e_a_rebase_refused_while_another_repository_is_shown_is_said_on_the_return() {
    run_isolated!(
        "e2e_a_rebase_refused_while_another_repository_is_shown_is_said_on_the_return",
        |area| {
            let other = second_repo(area);
            let (repo, _) = rebase_refusing_repo(area);
            hook(
                &repo,
                "pre-rebase",
                "sleep 3\necho 'never rebase a published branch' >&2\nexit 1",
            );
            let mut d = open(&repo);
            d.settle();
            d.app.handle_branch_action(
                &d.ctx.clone(),
                BranchAction::RebaseCurrentOnto("main".into()),
            );
            d.run_until("the rebase to run", |app| !idle(app));
            let root = other.to_string_lossy().into_owned();
            d.app.open_repository(root.clone());
            d.run_until("the rebase to be refused", |app| {
                app.repo_root == root && idle(app) && app.repo_state.is_some()
            });
            d.settle();
            assert!(
                !d.has("The 'pre-rebase' hook stopped the rebase"),
                "not the other repository's: {:?}",
                d.visible_labels()
            );

            switch_to(&mut d, &repo);
            let labels = d.visible_labels();
            assert!(
                d.has("The 'pre-rebase' hook stopped the rebase"),
                "said on the return: {labels:?} / {}",
                status_text(&d.app)
            );
            assert!(d.has("Retry without pre-rebase"), "{labels:?}");
            d.click_label("Retry without pre-rebase");
            d.run_until("the rebase", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s", "HEAD~1"]).trim(),
                "second",
                "topic rebased onto main: {}",
                status_text(&d.app)
            );
        }
    );
}

/// A7: the branch refused moved since (a commit made in a terminal): the retry is refused too,
/// never rebasing what the hook did not see.
#[test]
fn e2e_a_rebase_retry_never_rebases_a_branch_moved_since() {
    run_isolated!(
        "e2e_a_rebase_retry_never_rebases_a_branch_moved_since",
        |area| {
            let (repo, _) = rebase_refusing_repo(area);
            let mut d = open(&repo);
            d.settle();
            d.app.handle_branch_action(
                &d.ctx.clone(),
                BranchAction::RebaseCurrentOnto("main".into()),
            );
            d.run_until("the rebase to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            git(
                &repo,
                &["commit", "-q", "--allow-empty", "-m", "more topic work"],
            );
            let topic = git_stdout(&repo, &["rev-parse", "topic"])
                .trim()
                .to_string();
            d.click_label("Retry without pre-rebase");
            d.run_until("the retry", |app| {
                idle(app) && status_text(app).starts_with("Nothing was rebased")
            });
            assert_eq!(
                status_text(&d.app),
                "Nothing was rebased: 'topic' has moved since the hook stopped it. Rebase again."
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "topic"]).trim(), topic);
        }
    );
}

/// B4: *Retry without pre-rebase* is `git rebase --no-verify`: the hooks of the commits the
/// rebase replays still run (`post-rewrite` here), as git runs them; a pull refused by
/// `pre-rebase` says that its retry turns every hook off.
#[test]
fn e2e_a_retry_without_pre_rebase_runs_the_other_hooks() {
    run_isolated!(
        "e2e_a_retry_without_pre_rebase_runs_the_other_hooks",
        |area| {
            let (repo, _) = rebase_refusing_repo(area);
            hook(
                &repo,
                "post-rewrite",
                "echo rewritten > \"$(git rev-parse --git-dir)/rewritten-by-hook\"",
            );
            let mut d = open(&repo);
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
                !d.has("Retry without any hooks"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Retry without pre-rebase");
            d.run_until("the rebase", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s", "HEAD~1"]).trim(),
                "second",
                "{}",
                status_text(&d.app)
            );
            assert!(
                repo.join(".git/rewritten-by-hook").is_file(),
                "post-rewrite did not run: every hook was off"
            );
        }
    );
}

/// `main` with a commit of mine and one of theirs on `origin`, `pull.rebase` on, the given
/// `pre-rebase` hook and a `post-rewrite` one that leaves a mark.
fn pull_refusing_repo(area: &Path, pre_rebase: &str) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
    git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    let remote = area.join("origin.git");
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    // Theirs, pushed from another clone.
    git(area, &["clone", "-q", remote.to_str().unwrap(), "theirs"]);
    let theirs = area.join("theirs");
    git(&theirs, &["config", "user.name", "T"]);
    git(&theirs, &["config", "user.email", "t@example.invalid"]);
    fs::write(theirs.join("theirs.txt"), "theirs\n").expect("write theirs.txt");
    git(&theirs, &["add", "theirs.txt"]);
    git(&theirs, &["commit", "-qm", "theirs"]);
    git(&theirs, &["push", "-q", "origin", "main"]);
    // Mine, here.
    fs::write(repo.join("mine.txt"), "mine\n").expect("write mine.txt");
    git(&repo, &["add", "mine.txt"]);
    git(&repo, &["commit", "-qm", "mine"]);
    git(&repo, &["config", "pull.rebase", "true"]);
    hook(&repo, "pre-rebase", pre_rebase);
    hook(
        &repo,
        "post-rewrite",
        "echo rewritten > \"$(git rev-parse --git-dir)/rewritten-by-hook\"",
    );
    fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
    repo
}

/// Counter-review of phase 6 of the plan after review 2026-11-25: the same for an action of the
/// git-action thread, a pull refused by a slow `pre-rebase` while another repository is shown:
/// its note is there on the return, with *Retry without any hooks*.
#[test]
fn e2e_a_pull_refused_while_another_repository_is_shown_is_said_on_the_return() {
    run_isolated!(
        "e2e_a_pull_refused_while_another_repository_is_shown_is_said_on_the_return",
        |area| {
            let other = second_repo(area);
            let repo = pull_refusing_repo(area, "sleep 3\necho 'never rebase main' >&2\nexit 1");
            let mut d = open(&repo);
            d.settle();
            d.app.execute_palette_command(PaletteCommand::Pull);
            d.run_until("the pull to run", |app| app.git_action_running());
            let root = other.to_string_lossy().into_owned();
            d.app.open_repository(root.clone());
            d.run_until("the pull to be refused", |app| {
                app.repo_root == root && idle(app) && app.repo_state.is_some()
            });
            d.settle();
            assert!(!d.has("The 'pre-rebase' hook stopped the pull"));
            switch_to(&mut d, &repo);
            let labels = d.visible_labels();
            assert!(
                d.has("The 'pre-rebase' hook stopped the pull"),
                "said on the return: {labels:?} / {}",
                status_text(&d.app)
            );
            d.click_label("Retry without any hooks");
            d.run_until("the pull", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s", "-2"]).trim(),
                "mine\ntheirs",
                "{}",
                status_text(&d.app)
            );
        }
    );
}

/// B4: a pull that rebases, refused by `pre-rebase`: `git pull --no-verify` still runs that
/// hook, so the retry turns every hook off and its button says so (*Retry without any hooks*);
/// it pulls only into the branch refused.
#[test]
fn e2e_a_pull_refused_by_pre_rebase_is_retried_with_every_hook_off() {
    run_isolated!(
        "e2e_a_pull_refused_by_pre_rebase_is_retried_with_every_hook_off",
        |area| {
            let repo = pull_refusing_repo(area, "echo 'never rebase main' >&2\nexit 1");
            let mut d = open(&repo);
            d.settle();
            d.app.execute_palette_command(PaletteCommand::Pull);
            d.run_until("the pull to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'pre-rebase' hook stopped the pull"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                !d.has("Retry without pre-rebase"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Retry without any hooks");
            d.run_until("the pull", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s", "-2"]).trim(),
                "mine\ntheirs",
                "{}",
                status_text(&d.app)
            );
            assert!(
                !repo.join(".git/rewritten-by-hook").exists(),
                "every hook is off for the pull's retry"
            );
        }
    );
}

/// A7 (counter-review): a branch whose name is also a tag's. What the retry ran on is read as
/// the refresh reads the branch (`topic`, never `heads/topic`): the note stays until HEAD moves.
#[test]
fn e2e_a_retry_note_stays_for_a_branch_named_like_a_tag() {
    run_isolated!(
        "e2e_a_retry_note_stays_for_a_branch_named_like_a_tag",
        |area| {
            let (repo, _) = rebase_refusing_repo(area);
            git(&repo, &["tag", "topic", "main"]);
            let mut d = open(&repo);
            d.settle();
            d.app.handle_branch_action(
                &d.ctx.clone(),
                BranchAction::RebaseCurrentOnto("main".into()),
            );
            d.run_until("the rebase to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.app.refresh_state();
            d.run_until("the refresh", idle);
            d.settle();
            assert!(
                d.app.hook_notice.is_some(),
                "the note went at a refresh that saw nothing move"
            );
            d.click_label("Retry without pre-rebase");
            d.run_until("the rebase", |app| idle(app) && app.hook_notice.is_none());
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s", "refs/heads/topic~1"]).trim(),
                "second",
                "{}",
                status_text(&d.app)
            );
        }
    );
}

/// A7 (counter-review): another branch checked out while the slow `pre-rebase` runs (here by
/// the hook itself, as a terminal would): which branch it refused is not known, so nothing is
/// offered to retry and `release` is never rebased.
#[test]
fn e2e_a_checkout_while_the_hook_runs_leaves_nothing_to_retry() {
    run_isolated!(
        "e2e_a_checkout_while_the_hook_runs_leaves_nothing_to_retry",
        |area| {
            let (repo, release) = rebase_refusing_repo(area);
            hook(
                &repo,
                "pre-rebase",
                "git checkout -q release\necho 'never rebase a published branch' >&2\nexit 1",
            );
            let mut d = open(&repo);
            d.settle();
            d.app.handle_branch_action(
                &d.ctx.clone(),
                BranchAction::RebaseCurrentOnto("main".into()),
            );
            d.run_until("the rebase to be refused and read again", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branch.as_deref() == Some("release"))
            });
            d.settle();
            assert!(d.app.hook_notice.is_none(), "{:?}", d.visible_labels());
            assert!(!d.has("Retry without pre-rebase"));
            assert_eq!(git_stdout(&repo, &["rev-parse", "release"]).trim(), release);
        }
    );
}

/// A hook's note with a retry has it in the palette too, as *Git: Retry Without …* in the
/// note's words; *Continue Without Hooks*, with nothing in progress, points there (review
/// 2026-11-26, B7: the palette said only "No merge, rebase… in progress").
#[test]
fn e2e_a_hooks_retry_is_in_the_palette() {
    run_isolated!("e2e_a_hooks_retry_is_in_the_palette", |area| {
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
        fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
        let mut d = open(&repo);
        d.settle();
        assert_eq!(
            PaletteCommand::RetryWithoutHooks.unavailable(&d.app.palette_context()),
            Some("No action stopped by a hook to run again")
        );
        d.app.handle_branch_action(
            &d.ctx.clone(),
            BranchAction::RebaseCurrentOnto("main".into()),
        );
        d.run_until("the rebase to be refused", |app| {
            idle(app) && app.hook_notice.is_some()
        });
        d.settle();
        let context = d.app.palette_context();
        assert_eq!(
            PaletteCommand::RetryWithoutHooks.unavailable(&context),
            None
        );
        assert_eq!(
            PaletteCommand::RetryWithoutHooks.title_in(&context),
            "Git: Retry Without pre-rebase"
        );
        assert!(
            PaletteCommand::ContinueWithoutHooks
                .unavailable(&context)
                // The command as the palette lists it (interface review 0.33, C8).
                .is_some_and(|why| why.contains("Git: Retry Without pre-rebase runs again")),
            "{:?}",
            PaletteCommand::ContinueWithoutHooks.unavailable(&context)
        );
        // While a Git command runs, it waits, said before it is chosen.
        d.app
            .git_actions
            .insert(d.app.repo_root.clone(), "Fetch".into());
        assert_eq!(
            PaletteCommand::RetryWithoutHooks.unavailable(&d.app.palette_context()),
            Some("A Git operation is already running")
        );
        d.app.git_actions.clear();
        d.app
            .execute_palette_command(PaletteCommand::RetryWithoutHooks);
        d.run_until("the rebase", |app| idle(app) && app.hook_notice.is_none());
        assert_eq!(
            git_stdout(&repo, &["log", "-1", "--format=%s", "HEAD~1"]).trim(),
            "second"
        );
    });
}

/// *Cancel* of a commit in a hook that took the unstaged changes out: the bar and the note under
/// the message name the patch the hook wrote of, and the Git Console has all it wrote.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn commit_create__e2e_cancelled_in_a_hook_says_what_the_hook_wrote() {
    run_isolated!(
        "commit_create__e2e_cancelled_in_a_hook_says_what_the_hook_wrote",
        |area| {
            let repo = fixture_repo(area);
            hook(
                &repo,
                "pre-commit",
                "echo '[INFO] Stashing unstaged files to /somewhere/patch-1.' >&2\n\
                 echo 'checking the types'\n\
                 touch .git/ready\nsleep 60",
            );
            git(&repo, &["add", "-A"]);
            let mut d = open(&repo);
            d.click_label("Changes");
            d.settle();
            d.app.inspector_state.commit_message = "Slow".into();
            d.settle();
            d.click_label("Commit changes to 1 file");
            let ready = repo.join(".git/ready");
            d.run_until("the hook to run", |app| {
                app.running_here().is_some() && ready.exists()
            });
            d.settle();
            d.click_label("Cancel");
            d.run_until("the commit to end", |app| {
                idle(app) && app.inspector_state.commit_error.is_some()
            });
            let said = d.app.inspector_state.commit_error.clone().unwrap();
            assert!(
                said.starts_with("Commit cancelled. Before it stopped it wrote: [INFO] Stashing"),
                "{said}"
            );
            assert!(said.contains("/somewhere/patch-1"), "{said}");
            d.settle();
            d.click_label("Show Output");
            d.settle_until_still();
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text.contains("checking the types")),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}
