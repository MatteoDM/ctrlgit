//! What git can't read is said in the window, which goes on showing it as it was; nothing of the
//! user's changes for it, and what goes by it is off with the reason (plan by roots, R2).

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;
use ctrlgit_core::types::RepoPart;

/// A file of a filter git can't do without, committed: `git status` fails once [`break_filter`] takes
/// its program away.
fn add_filtered_file(repo: &Path) {
    fs::write(repo.join(".git/info/attributes"), "*.bin filter=gone\n").unwrap();
    fs::write(repo.join("big.bin"), "content\n").unwrap();
    git(repo, &["add", "big.bin"]);
}

fn break_filter(repo: &Path) {
    git(
        repo,
        &["config", "filter.gone.clean", "ctrlgit-no-such-program"],
    );
    git(repo, &["config", "filter.gone.required", "true"]);
    fs::write(repo.join("big.bin"), "CONTENT\n").unwrap();
}

fn mend_filter(repo: &Path) {
    git(repo, &["config", "--unset", "filter.gone.clean"]);
    git(repo, &["config", "--unset", "filter.gone.required"]);
}

fn has_text(d: &Driver, part: &str) -> bool {
    d.texts.iter().any(|hit| hit.text.contains(part))
}

fn unread(app: &CtrlGitApp, part: RepoPart) -> bool {
    app.repo_state
        .as_ref()
        .is_some_and(|repo| repo.unread(part).is_some())
}

/// The sides picked in the merge tool stay when `git status` fails under them (STATUSREAD-2): the
/// conflict was taken for solved, and the tool closed with them, two seconds later and no click.
#[test]
fn repo_refresh__e2e_a_failed_status_keeps_the_picks_of_the_merge_tool() {
    run_isolated!(
        "repo_refresh__e2e_a_failed_status_keeps_the_picks_of_the_merge_tool",
        |area| {
            let repo = merge_conflict_repo(area);
            add_filtered_file(&repo);
            let mut d = Driver::open(&repo);
            d.run_until("the merge", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.click_label("Take all of B");
            let editor = d.app.inspector_state.conflict_editor.as_ref().unwrap();
            assert!(editor.has_unsaved_work());
            break_filter(&repo);
            for _ in 0..3 {
                d.app.refresh_incremental();
                d.run_until("the read", |app| {
                    !app.is_refreshing && !app.pending_full_refresh
                });
                d.settle();
            }
            let editor = d.app.inspector_state.conflict_editor.as_ref();
            assert!(
                editor.is_some_and(|editor| editor.has_unsaved_work()),
                "the picks are gone"
            );
            assert!(unread(&d.app, RepoPart::Changes));
            let repo_state = d.app.repo_state.as_ref().unwrap();
            assert_eq!(repo_state.working.conflicts.len(), 1);

            mend_filter(&repo);
            d.app.refresh_state();
            d.run_until("the changes read again", |app| {
                !unread(app, RepoPart::Changes) && !app.is_refreshing
            });
            d.settle();
            let editor = d.app.inspector_state.conflict_editor.as_ref();
            assert!(editor.is_some_and(|editor| editor.has_unsaved_work()));
        }
    );
}

/// The list stays with what it had, never *Working tree clean*; the note above the graph names the part
/// and gives git's words; and Stage, Stash and Commit are off with the reason until it is read again.
#[test]
fn repo_refresh__e2e_changes_that_cannot_be_read_are_never_a_clean_tree() {
    run_isolated!(
        "repo_refresh__e2e_changes_that_cannot_be_read_are_never_a_clean_tree",
        |area| {
            let repo = fixture_repo(area);
            add_filtered_file(&repo);
            git(&repo, &["commit", "-q", "-m", "filtered"]);
            let mut d = Driver::open(&repo);
            d.run_until("the change", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 1)
            });
            assert!(!d.has_text_starting_with("Can't read"));
            break_filter(&repo);
            d.app.refresh_state();
            d.run_until("the failed read", |app| unread(app, RepoPart::Changes));
            d.settle();
            let labels = d.visible_labels();
            assert!(!d.has("Working tree clean"), "{labels:?}");
            assert!(d.has("Can't read the changes"), "{labels:?}");
            assert!(has_text(&d, "filter 'gone' failed"), "{labels:?}");
            assert_eq!(d.app.repo_state.as_ref().unwrap().changes, 1, "kept");
            let context = d.app.palette_context();
            for command in [
                PaletteCommand::StageAll,
                PaletteCommand::StashSave,
                PaletteCommand::DiscardAll,
                PaletteCommand::AmendLastCommit,
            ] {
                let why = command.unavailable(&context).unwrap_or_default();
                assert!(why.contains("changes can't be read"), "{command:?}: {why}");
            }
            assert_eq!(PaletteCommand::Refresh.unavailable(&context), None);
            // From a button or a key too, not only the palette.
            d.app
                .commit_staged("a message".into(), false, false, false, false);
            d.settle();
            let said = d.app.status_message.as_ref().unwrap().0.clone();
            assert!(
                said.starts_with("Not now: the changes can't be read"),
                "{said}"
            );
            assert_eq!(d.app.local_jobs_pending, 0);

            mend_filter(&repo);
            d.click_label("Try Again");
            d.run_until("the changes read again", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 2)
            });
            d.settle();
            assert!(!d.has("Can't read the changes"), "{:?}", d.visible_labels());
        }
    );
}

/// The file of the branch checked out is damaged: said above the graph with the way out, the graph and
/// the branch as they were, not a detached `HEAD` with every file staged; and the merge refused.
#[test]
fn graph_show__e2e_a_damaged_branch_is_said_above_the_graph_not_shown_detached() {
    run_isolated!(
        "graph_show__e2e_a_damaged_branch_is_said_above_the_graph_not_shown_detached",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "topic"]);
            let id = head_hash(&repo);
            let mut d = Driver::open(&repo);
            let rows = d.app.repo_state.as_ref().unwrap().rows.len();
            d.app.muted_branches.insert("topic".into());
            d.app.refresh_state();
            d.run_until("the branch hidden", |app| !app.is_refreshing);
            fs::write(repo.join(".git/refs/heads/main"), "").unwrap();
            for _ in 0..2 {
                d.app.refresh_state();
                d.run_until("the read", |app| {
                    !app.is_refreshing && unread(app, RepoPart::Commit)
                });
                d.settle();
            }
            let labels = d.visible_labels();
            assert!(
                d.has_text_starting_with("Can't read the commit checked out"),
                "{labels:?}"
            );
            assert!(has_text(&d, &id), "the way out: {labels:?}");
            // Nor in the sidebar, whose worktree git lists as detached too.
            assert!(
                !labels.iter().any(|label| label.contains("detached")),
                "{labels:?}"
            );
            let state = d.app.repo_state.as_ref().unwrap();
            assert_eq!(state.rows.len(), rows);
            assert_eq!(state.branch.as_deref(), Some("main"));
            assert!(
                state.working.staged.is_empty(),
                "{:?}",
                state.working.staged
            );
            assert!(d.app.muted_branches.contains("topic"), "still hidden");
            let why = PaletteCommand::MergeIntoCurrent.unavailable(&d.app.palette_context());
            assert!(
                why.is_some_and(|why| why.contains("can't be read")),
                "{why:?}"
            );

            fs::write(repo.join(".git/refs/heads/main"), format!("{id}\n")).unwrap();
            d.app.refresh_incremental();
            d.run_until("the branch back", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.unread.is_empty())
            });
            d.settle();
            assert!(!d.has_text_starting_with("Can't read"));
        }
    );
}

/// The stash list can't be read: the rows stay, and no stash is popped by a number that may name another
/// one now.
#[test]
fn stash_list__e2e_an_unread_list_stays_and_pops_nothing() {
    run_isolated!(
        "stash_list__e2e_an_unread_list_stays_and_pops_nothing",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "mine"]);
            fs::write(repo.join("new.txt"), "new\n").unwrap();
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.run_until("the stash", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.stashes.len() == 1)
            });
            let file = repo.join(".git/refs/stash");
            let id = fs::read(&file).unwrap();
            fs::write(&file, "").unwrap();
            d.app.refresh_state();
            d.run_until("the failed read", |app| unread(app, RepoPart::Stashes));
            d.settle();
            let labels = d.visible_labels();
            assert!(!d.has("No stashes"), "{labels:?}");
            assert!(d.has("Can't read the stashes"), "{labels:?}");
            assert_eq!(d.app.repo_state.as_ref().unwrap().stashes.len(), 1);
            d.app.pop_latest_stash();
            assert!(!d.app.git_action_running());
            let said = d.app.status_message.as_ref().unwrap().0.clone();
            assert!(
                said.starts_with("Not now: the stashes can't be read"),
                "{said}"
            );
            fs::write(&file, id).unwrap();
        }
    );
}

/// Nothing is said where nothing is wrong: a new repository, with no commit, remote, stash or tag.
#[test]
fn graph_show__e2e_a_new_repository_says_nothing_of_unread_parts() {
    run_isolated!(
        "graph_show__e2e_a_new_repository_says_nothing_of_unread_parts",
        |area| {
            let repo = area.join("new");
            fs::create_dir_all(&repo).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            fs::write(repo.join("new.txt"), "new\n").unwrap();
            let mut d = Driver::open_with(&repo, |app| {
                app.sidebar_state.stashes_open = true;
                app.sidebar_state.worktrees_open = true;
            });
            d.run_until("the repository", |app| app.repo_state.is_some());
            d.settle();
            assert!(
                !d.has_text_starting_with("Can't read"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("No stashes"));
        }
    );
}

fn read_again(d: &mut Driver) {
    d.app.refresh_state();
    d.run_until("the read", |app| {
        !app.is_refreshing && !app.pending_full_refresh
    });
    d.settle();
}

/// Opened with a hidden branch and the stash list damaged: neither was ever read, and what the user hid
/// is not forgotten for good.
#[test]
fn graph_hide_ref__e2e_what_is_hidden_stays_when_it_cannot_be_read_at_the_opening() {
    run_isolated!(
        "graph_hide_ref__e2e_what_is_hidden_stays_when_it_cannot_be_read_at_the_opening",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "hidden"]);
            git(&repo, &["stash", "push", "-q", "-m", "mine"]);
            fs::write(repo.join("new.txt"), "new\n").unwrap();
            let root = repo.to_str().unwrap().to_string();
            let stash = git_stdout(&repo, &["rev-parse", "stash@{0}"])
                .trim()
                .to_string();
            let mut config = test_config();
            config.graph_hidden_refs.insert(
                root.clone(),
                ctrlgit_core::config::HiddenRefs {
                    branches: vec!["hidden".into()],
                    stashes: vec![stash.clone()],
                    ..Default::default()
                },
            );
            let files = [".git/refs/heads/hidden", ".git/refs/stash"].map(|file| repo.join(file));
            let sound = files.clone().map(|file| fs::read(file).unwrap());
            for file in &files {
                fs::write(file, "").unwrap();
            }
            let mut d = Driver::open_with_config(&repo, config);
            read_again(&mut d);
            let kept = |d: &Driver| {
                let saved = d.app.config.graph_hidden_refs.get(&root).cloned();
                let saved = saved.unwrap_or_default();
                d.app.muted_branches.contains("hidden")
                    && d.app.muted_stashes.contains(&stash)
                    && saved.branches == ["hidden"]
                    && saved.stashes == [stash.clone()]
            };
            assert!(kept(&d), "{:?}", d.app.muted_branches);
            // Then the whole list fails, and the note no longer names it.
            fs::write(repo.join(".git/packed-refs"), "not a reference\n").unwrap();
            read_again(&mut d);
            read_again(&mut d);
            assert!(unread(&d.app, RepoPart::Branches));
            assert!(kept(&d), "after two failures: {:?}", d.app.muted_branches);
            fs::remove_file(repo.join(".git/packed-refs")).unwrap();
            for (file, text) in files.iter().zip(&sound) {
                fs::write(file, text).unwrap();
            }
            read_again(&mut d);
            assert!(d.app.repo_state.as_ref().unwrap().unread.is_empty());
            assert!(kept(&d));
            // One that is gone is still forgotten.
            git(&repo, &["branch", "-D", "-q", "hidden"]);
            read_again(&mut d);
            assert!(!d.app.muted_branches.contains("hidden"));
        }
    );
}

/// A merge with a file in conflict, opened while the changes can't be read: the bar above the graph
/// does not say every conflict is resolved, and its button does not commit.
#[test]
fn operation_banner__e2e_unread_changes_are_never_all_conflicts_resolved() {
    run_isolated!(
        "operation_banner__e2e_unread_changes_are_never_all_conflicts_resolved",
        |area| {
            let repo = merge_conflict_repo(area);
            add_filtered_file(&repo);
            break_filter(&repo);
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let key = ctrlgit_core::trust::trust_key(repo.to_str().unwrap()).unwrap();
            let config = CtrlGitConfig {
                trusted_repositories: vec![key],
                ..test_config()
            };
            let app = CtrlGitApp::started(&ctx, Some(repo.clone()), config);
            let mut d = Driver::around(ctx, app);
            d.run_until("the failed read", |app| unread(app, RepoPart::Changes));
            d.settle();
            let labels = d.visible_labels();
            assert!(!has_text(&d, "all conflicts resolved"), "{labels:?}");
            assert!(!has_text(&d, "All conflicts resolved"), "{labels:?}");
            d.app.continue_operation("merge".into(), None, false);
            assert!(!d.app.git_action_running());
            let said = d.app.status_message.as_ref().unwrap().0.clone();
            assert!(said.starts_with("Not now: the changes"), "{said}");
        }
    );
}

/// The commit selected stays so while the history can't be read, whatever is hidden meanwhile; and
/// *Refresh* shows the note dismissed again.
#[test]
fn repo_refresh__e2e_the_selection_stays_and_refresh_shows_a_note_dismissed() {
    run_isolated!(
        "repo_refresh__e2e_the_selection_stays_and_refresh_shows_a_note_dismissed",
        |area| {
            let repo = fixture_repo(area);
            let id = head_hash(&repo);
            let mut d = Driver::open(&repo);
            let rows = d.app.repo_state.as_ref().unwrap().rows.len();
            d.app.select_commit_in_graph(id.clone());
            d.settle();
            fs::write(repo.join(".git/packed-refs"), "not a reference\n").unwrap();
            for hide_tags in [false, true, false] {
                d.app.hide_tags = hide_tags;
                read_again(&mut d);
                assert!(unread(&d.app, RepoPart::Branches));
                assert_eq!(d.app.repo_state.as_ref().unwrap().rows.len(), rows);
                assert!(
                    d.app.selected_hashes.contains(&id),
                    "tags hidden: {hide_tags}"
                );
            }
            // Shown alone its commits could not be told from the others'.
            d.app.set_solo(Some("refs/heads/main".into()));
            assert_eq!(d.app.solo_ref, None);
            let title = "Can't read the branches and tags";
            assert!(d.has_text_starting_with(title), "{:?}", d.visible_labels());
            d.click_label("Dismiss");
            d.settle();
            assert!(!d.has("Try Again"));
            d.key(Key::F5, Modifiers::NONE);
            d.run_until("the read", |app| !app.is_refreshing);
            d.settle();
            assert!(d.has("Try Again"), "{:?}", d.visible_labels());
        }
    );
}

/// Out of the solo of a damaged branch, straight into the solo of a sound one.
#[test]
fn graph_solo__e2e_another_branch_can_be_shown_alone_when_the_one_shown_is_damaged() {
    run_isolated!(
        "graph_solo__e2e_another_branch_can_be_shown_alone_when_the_one_shown_is_damaged",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["branch", "topic"]);
            let mut d = Driver::open(&repo);
            d.app.set_solo(Some("refs/heads/topic".into()));
            d.run_until("the solo", |app| {
                !app.is_refreshing && !app.pending_full_refresh
            });
            fs::write(repo.join(".git/refs/heads/topic"), "").unwrap();
            read_again(&mut d);
            assert!(unread(&d.app, RepoPart::History));
            assert_eq!(d.app.solo_ref.as_deref(), Some("refs/heads/topic"));
            d.app.set_solo(Some("refs/heads/main".into()));
            read_again(&mut d);
            assert_eq!(d.app.solo_ref.as_deref(), Some("refs/heads/main"));
            assert!(!unread(&d.app, RepoPart::History));
            assert!(!d.app.repo_state.as_ref().unwrap().rows.is_empty());
        }
    );
}

/// With the changes unread every button of their lists is off, not only *Stage all*: *Unstage all* and
/// the signs at the end of each row, as a list and as a tree. A row can still be selected.
#[test]
fn changes_show__e2e_every_button_of_the_lists_is_off_while_they_cannot_be_read() {
    run_isolated!(
        "changes_show__e2e_every_button_of_the_lists_is_off_while_they_cannot_be_read",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "staged\n").unwrap();
            git(&repo, &["add", "a.txt"]);
            let mut d = Driver::open(&repo);
            open_working_changes(&mut d.app);
            let buttons = [
                "Stage all",
                "Unstage all",
                "Stage dir/b.txt",
                "Discard changes… dir/b.txt",
                "Unstage a.txt",
            ];
            let index = repo.join(".git/index");
            let sound = fs::read(&index).unwrap();
            for tree in [false, true] {
                d.app.set_file_view(tree);
                fs::write(&index, &sound).unwrap();
                read_again(&mut d);
                for button in buttons {
                    assert_eq!(d.enabled(button), Some(true), "{button}, tree: {tree}");
                }
                fs::write(&index, &sound[..sound.len() / 2]).unwrap();
                read_again(&mut d);
                assert!(unread(&d.app, RepoPart::Changes));
                for button in buttons {
                    assert_eq!(d.enabled(button), Some(false), "{button}, tree: {tree}");
                    d.click_label(button);
                    d.settle();
                    assert_eq!(d.app.local_jobs_pending, 0, "{button}, tree: {tree}");
                    assert!(d.app.prompt_modal.is_none(), "{button}, tree: {tree}");
                }
            }
        }
    );
}
