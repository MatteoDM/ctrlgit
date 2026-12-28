//! An operation that stops shows where to go on, at once and from wherever the window was: the
//! working changes with the operation panel and, on conflicts, the first conflicted file in the
//! merge tool; an `edit` its panel; a stop in another repository is said there, and opens when
//! that repository is shown again (decisions of Matteo of 13/12/2026, plan of the 0.32, phase 5).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;
use crate::branch_menu::BranchAction;
use crate::sidebar::SidebarAction;

/// `main` and `topic` both change `f.txt` from `base`, twice each: merging, rebasing or
/// picking one onto the other stops on it. `topic` is checked out; an untracked file is the
/// change `Driver::open` waits for.
fn conflicting_branches(area: &Path, name: &str) -> PathBuf {
    let repo = area.join(name);
    fs::create_dir_all(&repo).expect("create repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("f.txt"), "base\n").expect("write base");
    fs::write(repo.join("g.txt"), "g\n").expect("write g");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    fs::write(repo.join("f.txt"), "topic one\n").expect("write topic");
    git(&repo, &["commit", "-qam", "topic one"]);
    fs::write(repo.join("f.txt"), "topic two\n").expect("write topic");
    git(&repo, &["commit", "-qam", "topic two"]);
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("f.txt"), "main one\n").expect("write main");
    git(&repo, &["commit", "-qam", "main one"]);
    fs::write(repo.join("f.txt"), "main two\n").expect("write main");
    git(&repo, &["commit", "-qam", "main two"]);
    git(&repo, &["checkout", "-q", "topic"]);
    fs::write(
        repo.join("untracked.txt"),
        "a change for the driver to wait for\n",
    )
    .expect("write");
    canonical_path(&repo).expect("canonicalize")
}

/// Opens `repo` and moves away from the working changes: `away` shows *Compare*, or a commit
/// selected in the graph.
fn opened_elsewhere(repo: &Path, away: AppTab) -> Driver {
    let mut d = Driver::open(repo);
    d.run_until("the repository to load", |app| {
        !app.is_refreshing && app.repo_state.is_some()
    });
    d.settle();
    let head = git_stdout(repo, &["rev-parse", "HEAD~1"])
        .trim()
        .to_string();
    d.app.selected_hashes.clear();
    d.app.selected_hashes.insert(head);
    d.app.active_tab = away;
    d.settle();
    d
}

/// Holds back what the repository's reads find, as on a large repository where reading it
/// again takes seconds: the stop comes back first. [`the_stop_shows_at_once`] lets them in.
pub(super) fn hold_refreshes(d: &mut Driver) -> crossbeam_channel::Receiver<RefreshMessage> {
    std::mem::replace(&mut d.app.refresh_rx, crossbeam_channel::unbounded().1)
}

/// On the frame the merge tool opens, before the repository is read again (`held`), the panel
/// around it is there too: the graph, the working changes selected, the right panel shown.
/// Then, once read, the operation's panel.
fn the_stop_shows_at_once(
    d: &mut Driver,
    held: crossbeam_channel::Receiver<RefreshMessage>,
    title: &str,
) {
    d.run_until("the merge tool", |app| {
        app.inspector_state.conflict_editor.is_some()
    });
    assert_eq!(d.app.active_tab, AppTab::Graph, "the graph, at once");
    assert!(
        d.app.selected_hashes.len() == 1 && d.app.selected_hashes.contains("WORKTREE"),
        "the working changes, at once: {:?}",
        d.app.selected_hashes
    );
    assert!(d.app.config.show_inspector);
    assert!(d.app.editor_file_path.is_none(), "the file open is gone");
    d.app.refresh_rx = held;
    d.run_until("the repository read", jobs_and_their_refresh_done);
    d.settle();
    assert!(
        d.app.inspector_state.conflict_editor.is_some(),
        "the merge tool stays open"
    );
    assert!(d.has(title), "{title}: {:?}", d.visible_labels());
}

#[test]
fn operation_panel__a_merge_stopped_on_conflicts_shows_at_once_from_compare() {
    run_isolated!(
        "operation_panel__a_merge_stopped_on_conflicts_shows_at_once_from_compare",
        |area| {
            let repo = conflicting_branches(area, "merge");
            let mut d = opened_elsewhere(&repo, AppTab::Compare);
            // A file open in the centre too, which would keep it ahead of the merge tool.
            d.app.editor_file_path = Some("g.txt".to_string());
            let ctx = d.ctx.clone();
            let held = hold_refreshes(&mut d);
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::MergeBranch("main".into()));
            the_stop_shows_at_once(&mut d, held, "Merge Conflicts");
        }
    );
}

#[test]
fn operation_panel__a_rebase_stopped_on_conflicts_shows_at_once_from_a_selected_commit() {
    run_isolated!(
        "operation_panel__a_rebase_stopped_on_conflicts_shows_at_once_from_a_selected_commit",
        |area| {
            let repo = conflicting_branches(area, "rebase");
            let mut d = opened_elsewhere(&repo, AppTab::Graph);
            let ctx = d.ctx.clone();
            let held = hold_refreshes(&mut d);
            d.app
                .handle_branch_action(&ctx, BranchAction::RebaseCurrentOnto("main".into()));
            the_stop_shows_at_once(&mut d, held, "Rebase Conflicts");
            assert!(d.has("Commit 1 of 2"), "{:?}", d.visible_labels());
        }
    );
}

#[test]
fn operation_panel__an_interactive_rebase_stopped_on_conflicts_shows_at_once() {
    run_isolated!(
        "operation_panel__an_interactive_rebase_stopped_on_conflicts_shows_at_once",
        |area| {
            let repo = conflicting_branches(area, "interactive");
            let mut d = opened_elsewhere(&repo, AppTab::Graph);
            d.app
                .open_onto_rebase_editor("topic".to_string(), "main".to_string());
            d.run_until("the rebase editor", |app| app.rebase_editor.is_some());
            d.settle();
            // Back to a commit, as the editor's own view put the graph first.
            let head = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            d.app.selected_hashes.clear();
            d.app.selected_hashes.insert(head);
            let held = hold_refreshes(&mut d);
            d.click_label("Start Rebase");
            the_stop_shows_at_once(&mut d, held, "Rebase Conflicts");
        }
    );
}

#[test]
fn operation_panel__a_cherry_pick_stopped_on_conflicts_shows_at_once_from_reflog() {
    run_isolated!(
        "operation_panel__a_cherry_pick_stopped_on_conflicts_shows_at_once_from_reflog",
        |area| {
            let repo = conflicting_branches(area, "pick");
            let mut d = opened_elsewhere(&repo, AppTab::Reflog);
            // Picked as listed, without the review step.
            d.app.config.cherry_pick_prompt_confirmation = false;
            let main = git_stdout(&repo, &["rev-parse", "main"]).trim().to_string();
            let held = hold_refreshes(&mut d);
            d.app.replay_without_merges(false, vec![main]);
            // CtrlGit picks with an interactive rebase of the commits onto HEAD.
            the_stop_shows_at_once(&mut d, held, "Conflicted Files (1)");
        }
    );
}

#[test]
fn operation_panel__a_revert_stopped_on_conflicts_shows_at_once_from_compare() {
    run_isolated!(
        "operation_panel__a_revert_stopped_on_conflicts_shows_at_once_from_compare",
        |area| {
            let repo = conflicting_branches(area, "revert");
            let mut d = opened_elsewhere(&repo, AppTab::Compare);
            // Taking back "topic one" conflicts with "topic two", which changed it again.
            let one = git_stdout(&repo, &["rev-parse", "topic~1"])
                .trim()
                .to_string();
            let held = hold_refreshes(&mut d);
            d.app.replay_without_merges(true, vec![one]);
            the_stop_shows_at_once(&mut d, held, "Revert Conflicts");
        }
    );
}

#[test]
fn operation_panel__an_interactive_rebase_stopped_at_an_edit_shows_its_panel() {
    run_isolated!(
        "operation_panel__an_interactive_rebase_stopped_at_an_edit_shows_its_panel",
        |area| {
            let repo = conflicting_branches(area, "edit");
            // Two commits on `topic` that change g.txt, replayed onto `topic`: no conflict, the
            // first one stopped at to edit it.
            git(&repo, &["checkout", "-q", "-b", "edits", "topic"]);
            fs::write(repo.join("g.txt"), "g one\n").expect("write g");
            git(&repo, &["commit", "-qam", "edit one"]);
            fs::write(repo.join("g.txt"), "g two\n").expect("write g");
            git(&repo, &["commit", "-qam", "edit two"]);
            let mut d = opened_elsewhere(&repo, AppTab::Graph);
            d.app
                .open_onto_rebase_editor("edits".to_string(), "topic".to_string());
            d.run_until("the rebase editor", |app| app.rebase_editor.is_some());
            d.settle();
            let editor = d.app.rebase_editor.as_mut().expect("the editor");
            // Newest first: the oldest, "edit one", is last.
            let last = editor.rows.len() - 1;
            editor.set_action(last, ctrlgit_core::interactive_rebase::RebaseAction::Edit);
            let head = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            d.app.selected_hashes.clear();
            d.app.selected_hashes.insert(head);
            d.app.active_tab = AppTab::Graph;
            // One of that commit's files open in the centre.
            d.app.inspector_state.selected_file = Some(ctrlgit_core::FileChange {
                status: "M".to_string(),
                path: "g.txt".to_string(),
                old_path: None,
            });
            d.app.inspector_state.is_working_tree = false;
            d.settle();
            d.click_label("Start Rebase");
            d.run_until("the stop", |app| {
                app.rebase_editor.is_none() && app.repo_work.pending_in(&app.repo_root) == 0
            });
            let status = status_text(&d.app);
            assert!(status.starts_with("Stopped at "), "{status}");
            assert_eq!(d.app.active_tab, AppTab::Graph);
            assert!(
                d.app.selected_hashes.len() == 1 && d.app.selected_hashes.contains("WORKTREE"),
                "the working changes, at once: {:?}",
                d.app.selected_hashes
            );
            assert!(
                d.app.inspector_state.conflict_editor.is_none(),
                "nothing to resolve"
            );
            assert!(
                d.app.inspector_state.selected_file.is_none(),
                "the commit's file is gone from the centre"
            );
            d.run_until("the repository read", jobs_and_their_refresh_done);
            d.settle();
            assert!(
                d.has("Continue Rebase"),
                "the operation's panel: {:?}",
                d.visible_labels()
            );
        }
    );
}

#[test]
fn operation_panel__a_rebase_stopped_in_another_repository_is_said_and_opens_on_return() {
    run_isolated!(
        "operation_panel__a_rebase_stopped_in_another_repository_is_said_and_opens_on_return",
        |area| {
            let first = conflicting_branches(area, "first");
            let second = conflicting_branches(area, "second");
            let mut d = opened_elsewhere(&first, AppTab::Graph);
            let ctx = d.ctx.clone();
            d.app
                .handle_branch_action(&ctx, BranchAction::RebaseCurrentOnto("main".into()));
            // Another repository shown before the rebase comes back.
            d.app.open_repository(second.to_string_lossy().into_owned());
            d.run_until("the stop said", |app| {
                status_text(app).contains("stopped on 1 conflicted file")
            });
            let status = status_text(&d.app);
            assert!(!status.contains("failed"), "no error: {status}");
            assert!(status.contains("'first'"), "names the repository: {status}");
            assert_eq!(
                d.app.repo_root,
                second.to_string_lossy(),
                "still the second"
            );
            assert!(d.app.inspector_state.conflict_editor.is_none());

            d.app.open_repository(first.to_string_lossy().into_owned());
            d.run_until("the merge tool on return", |app| {
                app.repo_root == first.to_string_lossy()
                    && app.inspector_state.conflict_editor.is_some()
            });
            assert!(d.app.selected_hashes.contains("WORKTREE"));
        }
    );
}

/// The merge tool closed (`Esc`) between the stop and the read that follows it, which on a large
/// repository comes seconds later: that read does not open it again.
#[test]
fn operation_panel__the_merge_tool_closed_before_the_read_stays_closed() {
    run_isolated!(
        "operation_panel__the_merge_tool_closed_before_the_read_stays_closed",
        |area| {
            let repo = conflicting_branches(area, "closed");
            let mut d = opened_elsewhere(&repo, AppTab::Compare);
            let ctx = d.ctx.clone();
            let held = hold_refreshes(&mut d);
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::MergeBranch("main".into()));
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some()
            });
            d.app.close_conflict_editor();
            d.settle();
            d.app.refresh_rx = held;
            d.run_until("the repository read", jobs_and_their_refresh_done);
            d.settle();
            assert!(
                d.app.inspector_state.conflict_editor.is_none(),
                "closed stays closed until the next stop"
            );
            assert!(d.has("Merge Conflicts"), "{:?}", d.visible_labels());
        }
    );
}

/// `git rebase -i` run in a terminal with `todo` (commits named by their message) from `main` on
/// `topic`, which changes only `g.txt`: it stops where the todo says.
fn rebase_in_a_terminal(area: &Path, repo: &Path, todo: &str) {
    let mut lines = String::new();
    for line in todo.lines() {
        let line = line.trim();
        let hash = |message: &str| {
            git_stdout(repo, &["rev-parse", &format!(":/{message}")])
                .trim()
                .to_string()
        };
        let line = match line.split_once(' ') {
            Some((command @ ("pick" | "edit"), message)) => {
                format!("{command} {}", hash(message))
            }
            _ => line.to_string(),
        };
        lines.push_str(&line);
        lines.push('\n');
    }
    let file = area.join("todo");
    fs::write(&file, lines).expect("write todo");
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rebase", "-i", "main"])
        .env(
            "GIT_SEQUENCE_EDITOR",
            format!("cp '{}'", file.to_string_lossy().replace('\\', "/")),
        )
        .output()
        .expect("run git rebase");
    // An `exec` that fails stops the rebase with an error, as it stops a running one.
    let _ = output;
}

/// `topic` on `main` with two commits on `g.txt` alone: replayed onto `main` with no conflict.
fn two_commits_to_replay(area: &Path) -> PathBuf {
    let repo = conflicting_branches(area, "terminal");
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["checkout", "-q", "-B", "topic"]);
    fs::write(repo.join("g.txt"), "g one\n").expect("write g");
    git(&repo, &["commit", "-qam", "g one"]);
    fs::write(repo.join("g.txt"), "g two\n").expect("write g");
    git(&repo, &["commit", "-qam", "g two"]);
    repo
}

/// A rebase stopped at a `break` in a terminal: once read, its panel shows, as for an `edit`.
#[test]
fn operation_panel__a_rebase_a_terminal_stopped_at_a_break_shows_its_panel() {
    run_isolated!(
        "operation_panel__a_rebase_a_terminal_stopped_at_a_break_shows_its_panel",
        |area| {
            let repo = two_commits_to_replay(area);
            let mut d = opened_elsewhere(&repo, AppTab::Graph);
            rebase_in_a_terminal(area, &repo, "pick g one\nbreak\npick g two");
            d.app.refresh_incremental();
            d.run_until("the stop read", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.operation.as_deref() == Some("rebase"))
                    && !app.is_refreshing
            });
            d.settle();
            assert!(
                d.app.selected_hashes.len() == 1 && d.app.selected_hashes.contains("WORKTREE"),
                "{:?}",
                d.app.selected_hashes
            );
            assert!(d.has("Continue Rebase"), "{:?}", d.visible_labels());
        }
    );
}

/// A rebase in a terminal read between two of its steps (an `exec` still running, here one that
/// failed, which leaves the same state): the window stays where it was.
#[test]
fn operation_panel__a_terminal_rebase_between_its_steps_leaves_the_window_alone() {
    run_isolated!(
        "operation_panel__a_terminal_rebase_between_its_steps_leaves_the_window_alone",
        |area| {
            let repo = two_commits_to_replay(area);
            let mut d = opened_elsewhere(&repo, AppTab::Graph);
            let selected = d.app.selected_hashes.clone();
            rebase_in_a_terminal(area, &repo, "pick g one\nexec false\npick g two");
            d.app.refresh_incremental();
            d.run_until("the rebase read", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.operation.as_deref() == Some("rebase"))
                    && !app.is_refreshing
            });
            d.settle();
            assert_eq!(d.app.selected_hashes, selected, "the commit stays selected");
            assert!(d.app.inspector_state.conflict_editor.is_none());
        }
    );
}

/// The merge tool open on a stash applied in conflict; in a terminal the stash is undone and a
/// merge stops on the same file: once read, the tool shows the merge's conflict, never the
/// stash's (saving it would write the stash's resolution over the merge).
#[test]
fn conflict_resolve__a_new_stop_on_the_same_file_is_read_again() {
    run_isolated!(
        "conflict_resolve__a_new_stop_on_the_same_file_is_read_again",
        |area| {
            let repo = conflicting_branches(area, "again");
            fs::write(repo.join("f.txt"), "stashed\n").expect("write f");
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-q", "main"]);
            let popped = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["stash", "pop", "-q"])
                .output()
                .expect("run git stash pop");
            assert!(!popped.status.success(), "the stash conflicts");
            let mut d = Driver::open(&repo);
            d.run_until("the stash's conflict", |app| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| editor.proposal.contains("stashed"))
            });
            git(&repo, &["reset", "-q", "--hard"]);
            let merged = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["merge", "-q", "topic"])
                .output()
                .expect("run git merge");
            assert!(!merged.status.success(), "the merge conflicts");
            d.app.refresh_incremental();
            d.run_until("the merge read", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.operation.as_deref() == Some("merge"))
                    && !app.is_refreshing
            });
            d.settle();
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .expect("the merge tool");
            assert!(
                editor.proposal.contains("topic two") && !editor.proposal.contains("stashed"),
                "{}",
                editor.proposal
            );
        }
    );
}

/// A file opened in the merge tool before the repository is read after the stop (the next
/// one, after a save): the read gives it its step, and what was picked in it stays.
#[test]
fn conflict_resolve__a_file_opened_before_the_read_keeps_its_picks() {
    run_isolated!(
        "conflict_resolve__a_file_opened_before_the_read_keeps_its_picks",
        |area| {
            let repo = conflicting_branches(area, "picks");
            let mut d = opened_elsewhere(&repo, AppTab::Compare);
            let ctx = d.ctx.clone();
            let held = hold_refreshes(&mut d);
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::MergeBranch("main".into()));
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some()
            });
            // Opened again, as `open_conflict_after` opens the next file, and edited.
            d.app.close_conflict_editor();
            d.app.open_conflict_file(ctrlgit_core::FileChange {
                status: "C".to_string(),
                path: "f.txt".to_string(),
                old_path: None,
            });
            d.run_until("the merge tool again", |app| {
                app.inspector_state.conflict_editor.is_some()
            });
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_mut()
                .expect("the merge tool");
            editor.proposal.push_str("typed before the read\n");
            d.app.refresh_rx = held;
            d.run_until("the repository read", jobs_and_their_refresh_done);
            d.settle();
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .expect("the merge tool stays");
            assert!(
                editor.proposal.contains("typed before the read"),
                "{}",
                editor.proposal
            );
            assert!(
                d.app.stop_shown_at_once.is_none(),
                "the read recorded the stop"
            );
        }
    );
}

/// A stop shown at once whose one file is resolved (in a terminal) before the read: that read
/// forgets it, so a later stop is shown.
#[test]
fn operation_panel__a_stop_over_before_the_read_lets_the_next_one_show() {
    run_isolated!(
        "operation_panel__a_stop_over_before_the_read_lets_the_next_one_show",
        |area| {
            let repo = conflicting_branches(area, "over");
            let mut d = opened_elsewhere(&repo, AppTab::Compare);
            let ctx = d.ctx.clone();
            let held = hold_refreshes(&mut d);
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::MergeBranch("main".into()));
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some()
            });
            assert!(d.app.stop_shown_at_once.is_some(), "not read yet");
            git(&repo, &["checkout", "--theirs", "--", "f.txt"]);
            git(&repo, &["add", "f.txt"]);
            // What was read before the resolution is outdated (dropped by its epoch): read
            // again after it.
            d.app.refresh_rx = held;
            d.app.drop_refresh_in_flight();
            d.app.refresh_incremental();
            d.run_until("the repository read", jobs_and_their_refresh_done);
            d.settle();
            assert!(d.app.stop_shown_at_once.is_none(), "nothing left to record");
        }
    );
}

/// The default, the merge tool filling the window: the stop shows the tool alone under the
/// operation's bar, whose **Abort** stays; `Esc` brings back the panel the other tests look at
/// (plan of the 0.32, phase 5b).
#[test]
fn operation_panel__a_merge_stopped_on_conflicts_fills_the_window_under_its_bar() {
    run_isolated!(
        "operation_panel__a_merge_stopped_on_conflicts_fills_the_window_under_its_bar",
        |area| {
            let repo = conflicting_branches(area, "merge");
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            d.run_until("the repository to load", |app| {
                !app.is_refreshing && app.repo_state.is_some()
            });
            d.app.active_tab = AppTab::Compare;
            d.settle();
            let ctx = d.ctx.clone();
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::MergeBranch("main".into()));
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some()
            });
            d.run_until("the repository read", jobs_and_their_refresh_done);
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Graph);
            assert!(!d.app.is_inspector_visible() && !d.app.is_sidebar_visible());
            assert!(d.app.config.show_inspector, "the setting is not touched");
            assert!(
                d.has("Merge in progress") && d.has("Abort") && !d.has("Merge Conflicts"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.has("Merge Conflicts"), "{:?}", d.visible_labels());
        }
    );
}

/// `topic`'s first commit conflicts with `main` on `f.txt`, its second on `h.txt`: rebased onto
/// `main`, it stops on `f.txt`, then, that commit skipped, on `h.txt`.
fn two_stops_on_two_files(area: &Path, name: &str) -> PathBuf {
    let repo = area.join(name);
    fs::create_dir_all(&repo).expect("create repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("f.txt"), "base\n").expect("write f");
    fs::write(repo.join("h.txt"), "base\n").expect("write h");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    fs::write(repo.join("f.txt"), "topic f\n").expect("write f");
    git(&repo, &["commit", "-qam", "topic f"]);
    fs::write(repo.join("h.txt"), "topic h\n").expect("write h");
    git(&repo, &["commit", "-qam", "topic h"]);
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("f.txt"), "main f\n").expect("write f");
    fs::write(repo.join("h.txt"), "main h\n").expect("write h");
    git(&repo, &["commit", "-qam", "main both"]);
    git(&repo, &["checkout", "-q", "topic"]);
    fs::write(
        repo.join("untracked.txt"),
        "a change for the driver to wait for\n",
    )
    .expect("write");
    canonical_path(&repo).expect("canonicalize")
}

/// The file the merge tool is open on.
fn merge_tool_file(app: &CtrlGitApp) -> Option<String> {
    app.inspector_state
        .conflict_editor
        .as_ref()
        .map(|editor| editor.path.clone())
}

/// *Skip commit* with the merge tool still open on the skipped commit's file: the next stop,
/// on another file, opens that file in it, beside the panel and filling the window (review
/// before 0.32.0, I5: the tool closed and the next stop's file was not opened).
#[test]
fn operation_skip__with_the_merge_tool_open_opens_the_next_stops_file() {
    run_isolated!(
        "operation_skip__with_the_merge_tool_open_opens_the_next_stops_file",
        |area| {
            for fill in [true, false] {
                let repo = two_stops_on_two_files(area, if fill { "fill" } else { "beside" });
                let config = if fill {
                    fill_window_config()
                } else {
                    test_config()
                };
                let mut d = Driver::open_with_config(&repo, config);
                d.run_until("the repository to load", |app| {
                    !app.is_refreshing && app.repo_state.is_some()
                });
                d.settle();
                let ctx = d.ctx.clone();
                d.app
                    .handle_branch_action(&ctx, BranchAction::RebaseCurrentOnto("main".into()));
                d.run_until("the merge tool", |app| {
                    app.inspector_state.conflict_editor.is_some()
                });
                d.run_until("the repository read", jobs_and_their_refresh_done);
                d.settle();
                assert_eq!(merge_tool_file(&d.app).as_deref(), Some("f.txt"));

                d.app.execute_palette_command(PaletteCommand::SkipCommit);
                d.settle();
                d.click_label("Skip commit");
                d.run_until("the next stop read", |app| {
                    jobs_and_their_refresh_done(app)
                        && app.repo_state.as_ref().is_some_and(|repo| {
                            repo.working
                                .conflicts
                                .iter()
                                .any(|file| file.path == "h.txt")
                        })
                });
                d.settle();
                d.settle();
                assert_eq!(
                    merge_tool_file(&d.app).as_deref(),
                    Some("h.txt"),
                    "fillWindow {fill}: the next stop's file, in the merge tool; status {:?}",
                    status_text(&d.app)
                );
                assert_eq!(d.app.is_inspector_visible(), !fill, "fillWindow {fill}");
            }
        }
    );
}

/// Whether a text in view has `needle` in it.
fn shows_text_containing(d: &Driver, needle: &str) -> bool {
    d.texts
        .iter()
        .any(|hit| hit.text.contains(needle) && hit.clip.contains(hit.center))
}

/// Every text of the window, its widgets' and its painted ones, that speaks of conflicts.
fn conflict_words(d: &Driver) -> Vec<String> {
    d.widgets
        .iter()
        .map(|widget| widget.label.clone())
        .chain(d.texts.iter().map(|hit| hit.text.clone()))
        .filter(|text| text.to_lowercase().contains("conflict"))
        .collect()
}

/// A rebase stopped at an `edit`, then at a `break`, with nothing in conflict: neither the
/// panel nor the bar above the graph speaks of conflicts (review before 0.32.0, minor 1: *Rebase
/// Conflicts*, *Conflicted Files (0)*, "All conflicts resolved"); the panel names the commit
/// to edit.
#[test]
fn operation_panel__a_rebase_stopped_at_an_edit_or_a_break_says_no_conflict() {
    run_isolated!(
        "operation_panel__a_rebase_stopped_at_an_edit_or_a_break_says_no_conflict",
        |area| {
            let repo = two_commits_to_replay(area);
            let mut d = opened_elsewhere(&repo, AppTab::Graph);
            rebase_in_a_terminal(area, &repo, "edit g one\nbreak\npick g two");
            let stopped_at = |app: &CtrlGitApp| {
                app.repo_state
                    .as_ref()
                    .and_then(|repo| repo.operation_detail.as_ref())
                    .map(|detail| (detail.waits_for_user, detail.commit.clone()))
            };
            d.app.refresh_incremental();
            d.run_until("the edit read", |app| {
                !app.is_refreshing && stopped_at(app).is_some_and(|(waits, _)| waits)
            });
            d.settle();
            let commit = stopped_at(&d.app)
                .and_then(|(_, commit)| commit)
                .expect("the commit to edit");
            assert!(
                d.has(&format!("Rebase Stopped at {commit}")) && d.has("Continue Rebase"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                shows_text_containing(&d, &format!("stopped at {commit}")),
                "the bar: {:?}",
                d.visible_labels()
            );
            assert_eq!(conflict_words(&d), Vec::<String>::new(), "at the edit");

            // On to the `break`.
            git(&repo, &["rebase", "--continue"]);
            d.app.refresh_incremental();
            d.run_until("the break read", |app| {
                !app.is_refreshing
                    && stopped_at(app).is_some_and(|(waits, commit)| waits && commit.is_none())
            });
            d.settle();
            assert!(
                d.has("Rebase Stopped") && d.has("Continue Rebase"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                shows_text_containing(&d, "nothing to resolve"),
                "the bar: {:?}",
                d.visible_labels()
            );
            assert_eq!(conflict_words(&d), Vec::<String>::new(), "at the break");
        }
    );
}

/// A rebase stopped on a conflict in a terminal, resolved there, and its `git rebase --continue`
/// refused by a `prepare-commit-msg` hook: git waits for the user with nothing in conflict (it
/// keeps the step's `stopped-sha`; before 2.56 it puts the step back on the todo list). Once
/// read, the panel shows, with *Continue Rebase*, as for an `edit` (counter-review of the 0.32's
/// phase 5).
#[test]
fn operation_panel__a_terminal_continue_a_hook_refused_shows_its_panel() {
    run_isolated!(
        "operation_panel__a_terminal_continue_a_hook_refused_shows_its_panel",
        |area| {
            let repo = conflicting_branches(area, "refused");
            let mut d = opened_elsewhere(&repo, AppTab::Graph);
            let rebase = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["rebase", "main"])
                .output()
                .expect("start the rebase");
            assert!(!rebase.status.success(), "the rebase stops on f.txt");
            fs::write(repo.join("f.txt"), "resolved\n").expect("resolve");
            git(&repo, &["add", "f.txt"]);
            let hook = repo.join(".git/hooks/prepare-commit-msg");
            fs::write(&hook, "#!/bin/sh\necho 'refused' >&2\nexit 1\n").expect("write hook");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).expect("chmod");
            }
            let continued = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["rebase", "--continue"])
                .env("GIT_EDITOR", "true")
                .output()
                .expect("continue the rebase");
            assert!(!continued.status.success(), "the hook refuses the commit");
            d.app.refresh_incremental();
            d.run_until("the stop read", |app| {
                app.repo_state.as_ref().is_some_and(|repo| {
                    repo.operation.as_deref() == Some("rebase") && repo.working.conflicts.is_empty()
                }) && !app.is_refreshing
            });
            d.settle();
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .and_then(|repo| repo.operation_detail.as_ref())
                    .is_some_and(|detail| detail.waits_for_user),
                "a stop that waits for the user"
            );
            assert!(
                d.app.selected_hashes.len() == 1 && d.app.selected_hashes.contains("WORKTREE"),
                "{:?}",
                d.app.selected_hashes
            );
            assert!(d.has("Continue Rebase"), "{:?}", d.visible_labels());
        }
    );
}

/// The merge tool open on a conflict of a terminal's rebase; there the conflict is resolved and
/// the rebase goes on to an `edit`: once read, the merge tool is gone and the panel of the edit
/// is in the centre (counter-review of the 0.32's phase 5, which saw it stay open on a file no
/// longer in conflict; the read closes it since the fix of I5 before 0.32.0).
#[test]
fn operation_panel__a_stop_at_an_edit_after_a_conflict_closes_the_merge_tool() {
    run_isolated!(
        "operation_panel__a_stop_at_an_edit_after_a_conflict_closes_the_merge_tool",
        |area| {
            let repo = conflicting_branches(area, "edit-after");
            fs::write(repo.join("g.txt"), "g change\n").expect("write g");
            git(&repo, &["commit", "-qam", "g change"]);
            let mut d = opened_elsewhere(&repo, AppTab::Graph);
            rebase_in_a_terminal(area, &repo, "pick topic one\nedit g change");
            d.app.refresh_incremental();
            d.run_until("the merge tool on f.txt", |app| {
                !app.is_refreshing && merge_tool_file(app).as_deref() == Some("f.txt")
            });
            d.settle();

            fs::write(repo.join("f.txt"), "resolved\n").expect("resolve");
            git(&repo, &["add", "f.txt"]);
            let continued = Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["rebase", "--continue"])
                .env("GIT_EDITOR", "true")
                .output()
                .expect("continue the rebase");
            assert!(continued.status.success(), "it stops at the edit");
            d.app.refresh_incremental();
            d.run_until("the edit read", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .and_then(|repo| repo.operation_detail.as_ref())
                        .is_some_and(|detail| detail.waits_for_user)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.working.conflicts.is_empty())
            });
            d.settle();
            assert_eq!(merge_tool_file(&d.app), None, "the merge tool is gone");
            assert!(d.has("Continue Rebase"), "{:?}", d.visible_labels());
        }
    );
}

/// A rebase stopped at an `edit`, a file of *Changes* open in its diff, the summary emptied:
/// *Continue…* in the bar says to write the summary and leaves the diff open (counter-review of
/// the 0.32's phase 5: it closed the diff too).
#[test]
fn operation_panel__continue_with_no_summary_keeps_the_open_diff() {
    run_isolated!(
        "operation_panel__continue_with_no_summary_keeps_the_open_diff",
        |area| {
            let repo = two_commits_to_replay(area);
            let mut d = opened_elsewhere(&repo, AppTab::Graph);
            rebase_in_a_terminal(area, &repo, "edit g one\npick g two");
            d.app.refresh_incremental();
            d.run_until("the edit read", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .and_then(|repo| repo.operation_detail.as_ref())
                        .is_some_and(|detail| detail.waits_for_user)
            });
            d.settle();
            d.click_label("untracked.txt");
            d.run_until("the diff of untracked.txt", |app| {
                app.inspector_state.diff_content.is_some()
            });
            d.app.inspector_state.operation_summary.clear();
            d.settle();
            let button = d
                .widgets
                .iter()
                .find(|widget| widget.label.starts_with("Continue") && widget.label.ends_with('…'))
                .map(|widget| widget.label.clone())
                .unwrap_or_else(|| panic!("the bar's Continue…: {:?}", d.visible_labels()));
            d.click_label(&button);
            d.settle();
            assert_eq!(
                status_text(&d.app),
                "Enter a commit summary in the panel to continue"
            );
            assert_eq!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|file| file.path.as_str()),
                Some("untracked.txt"),
                "the file stays selected"
            );
            assert!(
                d.app.inspector_state.diff_content.is_some(),
                "its diff stays open"
            );
            assert!(d.app.is_inspector_visible(), "the panel is in view");
        }
    );
}

/// *Skip this patch* of a `git am` stopped on a conflict: the dialog speaks of a patch (*Skip
/// Patch*, *Keep patch*, *Skip patch*), never of a commit, and skipping it says so (0.32's phase
/// 5b: *Skip Commit* and "go on with the am").
#[test]
fn operation_skip__a_patch_is_skipped_as_a_patch() {
    run_isolated!("operation_skip__a_patch_is_skipped_as_a_patch", |area| {
        let repo = conflicting_branches(area, "patch");
        // `topic one` as a patch, applied on `main`, which changed the same line.
        let patch = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["format-patch", "-1", ":/topic one", "--stdout"])
            .output()
            .expect("make the patch")
            .stdout;
        let patch_file = area.join("one.patch");
        fs::write(&patch_file, patch).expect("write the patch");
        git(&repo, &["checkout", "-q", "main"]);
        let am = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["am", "--3way"])
            .arg(&patch_file)
            .output()
            .expect("run git am");
        assert!(!am.status.success(), "git am stops on the conflict");
        let mut d = Driver::open(&repo);
        d.run_until("the patch read", |app| {
            !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.operation.as_deref() == Some("am"))
        });
        d.settle();
        if d.app.merge_tool_open() {
            d.key(egui::Key::Escape, egui::Modifiers::NONE);
            d.settle();
        }
        d.click_label("Skip this patch");
        d.settle();
        assert!(d.has("Skip Patch"), "{:?}", d.visible_labels());
        assert!(
            d.has_text_starting_with("Skip this patch and go on with the next one?"),
            "{:?}",
            d.visible_labels()
        );
        assert!(
            d.has("Keep patch") && !d.has("Skip commit"),
            "{:?}",
            d.visible_labels()
        );
        d.click_label("Skip patch");
        d.run_until("the patch skipped", |app| {
            !app.git_action_running()
                && app.local_jobs_pending == 0
                && !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.operation.is_none())
        });
        assert_eq!(status_text(&d.app), "Skipped this patch");
        assert_eq!(
            git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
            "main two"
        );
    });
}

/// A command of the plan (`exec`) that failed, or a `break`: no commit waits, so *Continue Rebase* asks for no
/// message, in the panel and in the bar, and goes to the end; nothing is said of conflicts.
#[test]
fn operation_continue__e2e_after_a_command_of_the_plan_needs_no_message() {
    run_isolated!(
        "operation_continue__e2e_after_a_command_of_the_plan_needs_no_message",
        |area| {
            for (n, stop) in ["exec false", "break"].into_iter().enumerate() {
                for button in ["Continue Rebase", "Continue Rebase…"] {
                    let area = area.join(format!("{n}{}", button.len()));
                    fs::create_dir_all(&area).expect("create the area");
                    let repo = two_commits_to_replay(&area);
                    rebase_in_a_terminal(&area, &repo, &format!("pick g one\n{stop}\npick g two"));
                    let mut d = Driver::open(&repo);
                    let operation = |app: &CtrlGitApp| {
                        app.repo_state
                            .as_ref()
                            .and_then(|repo| repo.operation.clone())
                    };
                    d.run_until("the stop", |app| operation(app).is_some());
                    d.app.selected_hashes = ["WORKTREE".to_string()].into_iter().collect();
                    d.settle();
                    assert_eq!(conflict_words(&d), Vec::<String>::new(), "{stop}");
                    assert!(
                        shows_text_containing(&d, "Continue goes on with the rest of it"),
                        "{stop}: {:?}",
                        d.visible_labels()
                    );
                    assert_eq!(d.enabled("Continue Rebase"), Some(true), "{stop}");
                    d.click_label(button);
                    d.run_until("the end", |app| {
                        operation(app).is_none()
                            && app.reads_pending == 0
                            && jobs_and_their_refresh_done(app)
                    });
                    assert_eq!(
                        git_stdout(&repo, &["log", "--format=%s", "-2"]),
                        "g two\ng one\n",
                        "{stop}, {button}"
                    );
                }
            }
        }
    );
}
