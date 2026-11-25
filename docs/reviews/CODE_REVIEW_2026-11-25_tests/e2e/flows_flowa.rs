//! Exploratory tests of the review of 2026-11-25 (reviewer `flowa`): hooks and operations in
//! progress, used as a user would — every button of the hook notes and of the operation panel
//! clicked where it is drawn, a visit to another repository and back, a cancel while a hook
//! runs, a stash applied in conflict undone from the sidebar.

#[allow(unused_imports)]
use super::*;
use crate::modals::command_palette::PaletteCommand;

/// Writes the hook `name` in `.git/hooks`: `body` after a `#!/bin/sh` line.
fn hook(repo: &Path, name: &str, body: &str) {
    hook_at(&repo.join(".git/hooks"), name, body);
}

fn hook_at(dir: &Path, name: &str, body: &str) {
    fs::create_dir_all(dir).expect("create the hooks folder");
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make executable");
    }
}

fn idle(app: &CtrlGitApp) -> bool {
    !app.git_action_running()
        && !app.is_refreshing
        && app.local_jobs_pending == 0
        && !app.auto_fetch_running
}

fn open(repo: &Path) -> Driver {
    let mut d = Driver::open_trusted(repo);
    d.app.next_auto_fetch = std::time::Instant::now() + Duration::from_secs(3600);
    d
}

/// base, second, third, fourth on `main`, clean, an untracked `notes.txt` for the driver.
fn clean_drop_fixture(area: &Path) -> PathBuf {
    let repo = super::rewrite::drop_fixture(area);
    git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
    fs::write(repo.join("notes.txt"), "notes\n").expect("write notes.txt");
    repo
}

/// A second repository, `area/second/repo`, with a change for the driver to wait for.
fn second_repo(area: &Path) -> PathBuf {
    let second = area.join("second");
    fs::create_dir_all(&second).expect("create the second area");
    fixture_repo(&second)
}

fn switch_to(d: &mut Driver, repo: &Path) {
    let root = repo.to_string_lossy().into_owned();
    d.app.open_repository(root.clone());
    d.run_until("the repository to be shown", |app| {
        app.repo_root == root && idle(app) && app.repo_state.is_some()
    });
    d.settle();
}

const NO_TICKET: &str =
    "git symbolic-ref -q HEAD >/dev/null || { echo 'GEN: no branch name, no ticket' >&2; exit 1; }";

/// Drops "third" (a rebase) with a `prepare-commit-msg` hook that refuses the detached HEAD:
/// the drop stops at once on "fourth", the operation panel saying so.
fn drop_stopped_by_a_hook(area: &Path) -> (PathBuf, Driver) {
    let repo = clean_drop_fixture(area);
    hook(&repo, "prepare-commit-msg", NO_TICKET);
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

fn shows(d: &Driver, text: &str) -> bool {
    d.visible_labels().iter().any(|label| label.contains(text))
}

/// The operation panel of a drop stopped by a hook, as the CHANGELOG describes it: the title
/// names the hook as the reason, its changes are *Staged Files*, never resolutions.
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

/// A visit to another repository tab and back: the drop is still stopped by the hook, and the
/// panel must still say so (it said *Drop Conflicts*, *All conflicts resolved*, *Resolved
/// Files* with *Restart conflicts* instead, and the note with *Continue without hooks* was gone).
#[test]
fn flowa_a_drop_stopped_by_a_hook_is_still_said_after_another_repository() {
    run_isolated!(
        "flowa_a_drop_stopped_by_a_hook_is_still_said_after_another_repository",
        |area| {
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
        }
    );
}

/// *Dismiss* in the operation panel's hook note: the note goes, but the step is still one a
/// hook stopped and never in conflict.
#[test]
fn flowa_dismissing_the_panels_hook_note_does_not_turn_it_into_resolved_conflicts() {
    run_isolated!(
        "flowa_dismissing_the_panels_hook_note_does_not_turn_it_into_resolved_conflicts",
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
        }
    );
}

/// Every button of the operation panel's hook note: *Open Hooks Folder*, *Show Output* and the
/// link to the setting.
#[test]
fn flowa_the_panels_hook_note_buttons_do_what_they_say() {
    run_isolated!(
        "flowa_the_panels_hook_note_buttons_do_what_they_say",
        |area| {
            let (repo, mut d) = drop_stopped_by_a_hook(area);
            let _ = crate::external::take_opened();
            d.click_label("Open Hooks Folder");
            d.settle();
            let opened = crate::external::take_opened();
            assert_eq!(opened.len(), 1, "{opened:?}");
            assert_eq!(
                canonical_path(Path::new(&opened[0])).expect("opened folder"),
                canonical_path(&repo.join(".git/hooks")).expect("hooks folder")
            );
            d.click_label("Show Output");
            d.settle();
            assert!(d.app.console_state.is_open, "the Git Console");
            assert!(d.has("Drop Stopped by a Hook"), "the panel stays");
            d.app.console_state.is_open = false;
            d.settle();
            d.click_label("Always skip hooks when replaying commits…");
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Settings);
            assert_eq!(
                d.app.settings_state.active_category,
                crate::settings::SettingsCategory::GitIdentity
            );
        }
    );
}

/// A push refused by `pre-push`: the note above the graph's every button, in this repository
/// only, and still there after a visit to another one.
#[test]
fn flowa_the_note_above_the_graph_buttons_and_another_repository() {
    run_isolated!(
        "flowa_the_note_above_the_graph_buttons_and_another_repository",
        |area| {
            let other = second_repo(area);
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
            assert!(d.has("The 'pre-push' hook stopped the push"));
            let _ = crate::external::take_opened();
            d.click_label("Open Hooks Folder");
            d.settle();
            let opened = crate::external::take_opened();
            assert_eq!(opened.len(), 1, "{opened:?}");
            d.click_label("Show Output");
            d.settle();
            assert!(d.app.console_state.is_open);
            d.app.console_state.is_open = false;

            switch_to(&mut d, &other);
            assert!(
                !d.has("The 'pre-push' hook stopped the push"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("Push without hooks"));
            switch_to(&mut d, &repo);
            assert!(
                d.has("The 'pre-push' hook stopped the push"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Dismiss");
            d.settle();
            assert!(d.app.hook_notice.is_none());
            assert!(!d.has("The 'pre-push' hook stopped the push"));
        }
    );
}

/// husky 9: `core.hooksPath=.husky/_`, a stub per hook that runs `.husky/<name>`. The commit
/// note names husky, and its *Open Hooks Folder* opens `.husky`, where the user edits them;
/// *Show Output* and *Dismiss* do what they say.
#[test]
fn flowa_the_commit_note_of_a_husky_hook_and_its_buttons() {
    run_isolated!(
        "flowa_the_commit_note_of_a_husky_hook_and_its_buttons",
        |area| {
            let repo = fixture_repo(area);
            let stubs = repo.join(".husky/_");
            hook_at(
                &stubs,
                "h",
                "n=$(basename \"$0\")\ns=$(dirname \"$(dirname \"$0\")\")/$n\n[ -f \"$s\" ] || exit 0\nsh -e \"$s\" \"$@\"\nc=$?\n[ $c != 0 ] && echo \"husky - $n script failed (code $c)\"\nexit $c",
            );
            hook_at(&stubs, "pre-commit", ". \"$(dirname \"$0\")/h\"");
            hook_at(&stubs, "commit-msg", ". \"$(dirname \"$0\")/h\"");
            fs::write(
                repo.join(".husky/pre-commit"),
                "echo 'eslint: 2 problems (2 errors)' >&2\nexit 1\n",
            )
            .expect("write the husky script");
            git(&repo, &["add", ".husky"]);
            git(&repo, &["commit", "-qm", "husky", "--no-verify"]);
            git(&repo, &["config", "core.hooksPath", ".husky/_"]);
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
                d.has("The 'pre-commit' hook (husky) stopped the commit. Your message is back in the box."),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has("eslint: 2 problems (2 errors)"),
                "{:?}",
                d.visible_labels()
            );
            let _ = crate::external::take_opened();
            d.click_label("Open Hooks Folder");
            d.settle();
            let opened = crate::external::take_opened();
            assert_eq!(opened.len(), 1, "{opened:?}");
            assert_eq!(
                canonical_path(Path::new(&opened[0])).expect("opened"),
                canonical_path(&repo.join(".husky")).expect(".husky")
            );
            d.click_label("Show Output");
            d.settle();
            assert!(d.app.console_state.is_open);
            d.app.console_state.is_open = false;
            d.settle();
            d.click_label("Dismiss");
            d.settle();
            assert!(d.app.inspector_state.commit_error.is_none());
            assert_eq!(d.app.inspector_state.commit_message, "Fix the parser");
            // And again, then without hooks.
            d.click_label("Commit changes to 1 file");
            d.run_until("the commit to be refused again", |app| {
                idle(app) && app.inspector_state.commit_error.is_some()
            });
            d.settle();
            d.click_label("Commit without hooks");
            d.run_until("the commit", |_| {
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim() == "Fix the parser"
            });
            d.run_until("idle", idle);
            assert!(d.app.inspector_state.commit_error.is_none());
        }
    );
}

/// A commit cancelled while its `pre-commit` hook runs: the user stopped it, not the hook.
#[test]
fn flowa_a_commit_cancelled_while_its_hook_runs_is_not_put_on_the_hook() {
    run_isolated!(
        "flowa_a_commit_cancelled_while_its_hook_runs_is_not_put_on_the_hook",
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
        }
    );
}

/// A cherry-pick's Continue cancelled while its `prepare-commit-msg` hook runs: not the hook's
/// refusal either.
#[test]
fn flowa_a_continue_cancelled_while_its_hook_runs_is_not_put_on_the_hook() {
    run_isolated!(
        "flowa_a_continue_cancelled_while_its_hook_runs_is_not_put_on_the_hook",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(&repo, &["checkout", "-q", "-b", "topic", "HEAD~1"]);
            fs::write(repo.join("a.txt"), "topic\n").expect("write");
            git(&repo, &["commit", "-qam", "topic change"]);
            git(&repo, &["checkout", "-q", "main"]);
            let pick = Command::new("git")
                .args(["cherry-pick", "topic"])
                .current_dir(&repo)
                .output()
                .expect("cherry-pick");
            assert!(!pick.status.success());
            fs::write(repo.join("a.txt"), "resolved\n").expect("write");
            git(&repo, &["add", "a.txt"]);
            hook(&repo, "prepare-commit-msg", "sleep 6\nexit 0");
            let mut d = open(&repo);
            d.run_until("the cherry-pick", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.as_deref() == Some("cherry-pick"))
            });
            d.app.show_working_changes();
            d.settle();
            d.click_label("Continue Cherry-pick");
            d.run_until("the continue to run", |app| app.running_here().is_some());
            d.settle();
            d.click_label("Cancel");
            d.run_until("the continue to end", |app| {
                idle(app) && !app.git_action_running()
            });
            d.settle();
            let status = status_text(&d.app);
            assert!(
                d.app.inspector_state.hook_stop.is_none() && d.app.hook_notice.is_none(),
                "cancelled by the user, said as a hook's stop: {status} / {:?}",
                d.visible_labels()
            );
        }
    );
}

/// A commit refused by a slow `pre-commit` while another repository is shown: coming back, the
/// message is in the box and the note says the hook stopped it.
#[test]
fn flowa_a_commit_refused_while_another_repository_is_shown_keeps_its_message() {
    run_isolated!(
        "flowa_a_commit_refused_while_another_repository_is_shown_keeps_its_message",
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
        }
    );
}

/// *Undo Stash Apply…* from the stash's menu in the sidebar.
#[test]
fn flowa_undo_stash_apply_from_the_sidebar_menu() {
    run_isolated!("flowa_undo_stash_apply_from_the_sidebar_menu", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
        fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("write");
        git(&repo, &["commit", "-qam", "clash"]);
        fs::write(repo.join("notes.txt"), "unrelated\n").expect("write");
        let mut d = Driver::open(&repo);
        d.app.run_git_action_async("Apply stash", |root| {
            ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
        });
        d.run_until("the apply to stop at its conflict", |app| {
            app.git_actions.is_empty() && !app.is_refreshing && app.undoable_stash_apply().is_some()
        });
        d.app.conflict_sidebar_override = Some(true);
        d.settle();
        if d.target("clashes").is_none() && d.target("On main: clashes").is_none() {
            d.click_label("STASHES");
            d.settle();
        }
        let row = d
            .target("On main: clashes")
            .or_else(|| d.target("clashes"))
            .unwrap_or_else(|| panic!("no stash row: {:?}", d.visible_labels()));
        d.click_with(row, PointerButton::Secondary);
        d.settle();
        d.click_label("\u{E4A6} Undo Stash Apply…");
        d.settle();
        assert!(
            matches!(
                d.app.prompt_modal,
                Some(PromptModal::UndoStashApplyConfirm { .. })
            ),
            "{:?}",
            d.visible_labels()
        );
        d.click_label("Undo Apply");
        d.run_until("the apply to be undone", |app| {
            app.local_jobs_pending == 0
                && !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.conflict_files.is_empty())
        });
        assert_eq!(
            git_stdout(&repo, &["status", "--porcelain"]),
            "?? notes.txt\n"
        );
        assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
    });
}

/// Two commits apart dropped with Delete, refused by `pre-rebase`, retried without hooks; then
/// Undo puts them back and Redo drops them again.
#[test]
fn flowa_two_commits_apart_refused_retried_undone_and_redone() {
    run_isolated!(
        "flowa_two_commits_apart_refused_retried_undone_and_redone",
        |area| {
            let repo = clean_drop_fixture(area);
            hook(&repo, "pre-rebase", "echo 'never rewrite main' >&2\nexit 1");
            let tip = super::rewrite::rev(&repo, "HEAD");
            let mut d = open(&repo);
            d.settle();
            super::rewrite::select_rows(&mut d, &repo, &[("HEAD~2", "second"), ("HEAD", "fourth")]);
            d.key(Key::Delete, Modifiers::NONE);
            d.run_until("the question", super::rewrite::drop_asked);
            d.settle_until_still();
            assert!(
                d.has_text_starting_with("Hooks run here:"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Drop 2 Commits");
            d.run_until("the drop to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            assert!(
                d.has("The 'pre-rebase' hook stopped the drop"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(super::rewrite::rev(&repo, "HEAD"), tip);
            d.click_label("Retry without hooks");
            d.run_until("the drop", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.head.as_deref() != Some(tip.as_str()))
            });
            assert_eq!(super::rewrite::subjects(&repo), "third base");
            d.settle();
            d.click_label("Undo");
            d.run_until("the undo", |app| {
                idle(app) && status_text(app).starts_with("Undid")
            });
            assert_eq!(
                super::rewrite::rev(&repo, "HEAD"),
                tip,
                "{}",
                status_text(&d.app)
            );
            assert!(d.app.hook_notice.is_none(), "no note left over");
            d.settle();
            d.click_label("Redo");
            d.run_until("the redo", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.head.as_deref() != Some(tip.as_str()))
            });
            d.settle();
            assert_eq!(
                super::rewrite::subjects(&repo),
                "third base",
                "{}",
                status_text(&d.app)
            );
            assert!(
                !d.has("The 'pre-rebase' hook stopped the drop"),
                "{} / {:?}",
                status_text(&d.app),
                d.visible_labels()
            );
        }
    );
}

/// Clicks the button `label` inside the window `title` (the panel behind may have one of the
/// same name).
fn click_in_window(d: &mut Driver, title: &str, label: &str) {
    let (_, widgets) = d
        .window(title)
        .unwrap_or_else(|| panic!("no window {title}: {:?}", d.visible_labels()));
    let at = widgets
        .iter()
        .find(|w| w.label == label && w.role == Role::Button)
        .map(|w| w.center)
        .unwrap_or_else(|| {
            let found: Vec<(&str, Role)> = widgets.iter().map(|w| (w.label.as_str(), w.role)).collect();
            panic!("no {label} in {title}: {found:?}")
        });
    d.click(at);
    d.settle();
}

/// The bar's *Continue Drop…* while the hook still refuses: stopped again, said again; then the
/// bar's *Abort* puts the branch back, with nothing left of the note or the panel.
#[test]
fn flowa_continue_from_the_bar_stops_again_then_abort_leaves_nothing() {
    run_isolated!(
        "flowa_continue_from_the_bar_stops_again_then_abort_leaves_nothing",
        |area| {
            let (repo, mut d) = drop_stopped_by_a_hook(area);
            let tip = git_stdout(&repo, &["rev-parse", "main"]).trim().to_string();
            d.click_label("Continue Drop…");
            d.run_until("the continue to end", |app| {
                idle(app) && app.inspector_state.hook_stop.is_some()
            });
            d.settle();
            assert_said_as_a_hooks_stop(&d, "stopped again");
            assert!(
                status_text(&d.app).starts_with("The 'prepare-commit-msg' hook stopped the drop"),
                "{}",
                status_text(&d.app)
            );
            d.click_label("Abort");
            d.settle_until_still();
            assert_eq!(d.dialog_title().as_deref(), Some("Abort Drop"));
            click_in_window(&mut d, "Abort Drop", "Abort drop");
            d.run_until("the abort", |app| {
                idle(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            d.settle();
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]).trim(), tip);
            assert_eq!(super::rewrite::subjects(&repo), "fourth third second base");
            assert!(d.app.inspector_state.hook_stop.is_none());
            assert!(d.app.hook_notice.is_none());
            for gone in [
                "Drop in progress",
                "Drop Stopped by a Hook",
                "The 'prepare-commit-msg' hook stopped the drop",
                "Continue without hooks",
            ] {
                assert!(!d.has(gone), "{gone}: {:?}", d.visible_labels());
            }
        }
    );
}

fn push_refusing_repo(area: &Path) -> (PathBuf, PathBuf) {
    let repo = fixture_repo(area);
    git(area, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
    let remote = area.join("origin.git");
    git(&repo, &["remote", "add", "origin", remote.to_str().unwrap()]);
    hook(&repo, "pre-push", "echo 'tests failed: 2 of 40' >&2\nexit 1");
    (repo, remote)
}

/// *Push without hooks* when the remote is gone meanwhile (no network): git's failure is said,
/// no note is left that would offer the same push again as if a hook had refused it.
#[test]
fn flowa_push_without_hooks_that_fails_for_another_reason() {
    run_isolated!(
        "flowa_push_without_hooks_that_fails_for_another_reason",
        |area| {
            let (repo, remote) = push_refusing_repo(area);
            let mut d = open(&repo);
            d.settle();
            d.app.execute_palette_command(PaletteCommand::Push);
            d.run_until("the push to be refused", |app| {
                idle(app) && app.hook_notice.is_some()
            });
            d.settle();
            fs::rename(&remote, area.join("gone.git")).expect("take the remote away");
            d.click_label("Push without hooks");
            d.run_until("the push to fail", |app| {
                idle(app) && !app.git_action_running()
            });
            d.settle();
            let status = status_text(&d.app);
            assert!(is_failure_status(&status), "{status}");
            assert!(d.app.hook_notice.is_none(), "{status}");
            assert!(!d.has("Push without hooks"), "{:?}", d.visible_labels());
            assert!(repo.join(".git/hooks/pre-push").is_file());
        }
    );
}

/// Two repositories whose pushes `pre-push` refused: each keeps its note.
#[test]
fn flowa_each_repository_keeps_its_note_above_the_graph() {
    run_isolated!(
        "flowa_each_repository_keeps_its_note_above_the_graph",
        |area| {
            let (first, _) = push_refusing_repo(area);
            let second_area = area.join("second");
            fs::create_dir_all(&second_area).expect("second area");
            let (second, _) = push_refusing_repo(&second_area);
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
        }
    );
}
