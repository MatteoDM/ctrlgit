//! Stashes.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

#[test]
fn e2e_toolbar_stash_then_pop_restores_the_change() {
    run_isolated!("e2e_toolbar_stash_then_pop_restores_the_change", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);

        d.click_label("Stash");
        d.run_until("the working tree to be stashed", |app| {
            app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
        });
        assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);

        d.click_label("Pop");
        // `git stash pop` applies the changes before it drops the stash: a refresh can show
        // them while git still rewrites `refs/stash`, so wait for the command too.
        d.run_until("the stash to be popped", |app| {
            app.repo_state.as_ref().is_some_and(|r| r.changes > 0) && !app.repo_busy(&app.repo_root)
        });
        assert_eq!(git_stdout(&repo, &["stash", "list"]).trim(), "");
        assert_eq!(
            fs::read_to_string(repo.join("dir/b.txt")).expect("read restored file"),
            "bee changed\n"
        );
    });
}

#[test]
fn e2e_a_stash_applied_onto_conflicts_shows_the_working_changes() {
    run_isolated!(
        "e2e_a_stash_applied_onto_conflicts_shows_the_working_changes",
        |area| {
            let repo = stash_that_conflicts(area);
            let stash = git_stdout(&repo, &["rev-parse", "stash@{0}"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.app.selected_hashes.clear();
            d.app.selected_hashes.insert(stash);

            d.app.run_git_action_async("Apply stash", |root| {
                ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
            });
            d.run_until("the apply to stop at its conflict", |app| {
                app.git_actions.is_empty() && !app.is_refreshing
            });
            assert!(has_unmerged_files(&repo), "git stopped at the conflict");
            assert!(
                d.app.selected_hashes.contains("WORKTREE") && d.app.inspector_state.is_working_tree,
                "the conflict is a working-tree change to resolve, not the stash still selected"
            );
        }
    );
}

/// A repository whose `stash@{0}` changes `dir/b.txt`, committed differently since: applying
/// it stops on that file.
fn stash_that_conflicts(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
    fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("write");
    git(&repo, &["commit", "-qam", "clash"]);
    // A change of another file, which the stash does not touch.
    fs::write(repo.join("notes.txt"), "unrelated\n").expect("write");
    repo
}

/// The status bar once the stash job ran and the refresh after it ended.
fn status_after_stash_job(d: &mut Driver, label: &'static str) -> String {
    let stash_ref = "stash@{0}";
    d.app.run_git_action_async(label, move |root| {
        if label == "Pop stash" {
            ctrlgit_core::stash_pop(&root, stash_ref)
        } else {
            ctrlgit_core::stash_apply(&root, stash_ref)
        }
        .map_err(|e| e.to_string())
    });
    d.run_until("the stash job to stop at its conflict", |app| {
        app.git_actions.is_empty() && !app.is_refreshing
    });
    d.app
        .status_message
        .as_ref()
        .map(|(m, _)| m.clone())
        .unwrap_or_default()
}

/// M1 (plan 0.34, phase 2): a stash applied in conflict has no operation in progress, so the
/// status says what is true: the stash stays, and there is nothing to continue or abort.
#[test]
fn stash_apply__a_conflict_says_the_stash_stays_and_nothing_to_continue_or_abort() {
    run_isolated!(
        "stash_apply__a_conflict_says_the_stash_stays_and_nothing_to_continue_or_abort",
        |area| {
            let repo = stash_that_conflicts(area);
            let mut d = Driver::open(&repo);
            let status = status_after_stash_job(&mut d, "Apply stash");
            assert!(has_unmerged_files(&repo), "git stopped at the conflict");
            assert_eq!(
                status,
                "Applied the stash with 1 conflicted file: resolve it (Resolve Conflicts); the stash stays in the list"
            );
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
        }
    );
}

/// M1 (plan 0.34, phase 2): a pop in conflict keeps the stash, as git does, and says so.
#[test]
fn stash_pop__a_conflict_says_the_stash_is_kept_and_to_drop_it_once_resolved() {
    run_isolated!(
        "stash_pop__a_conflict_says_the_stash_is_kept_and_to_drop_it_once_resolved",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nstashed\n").expect("write");
            git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
            fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("write");
            fs::write(repo.join("a.txt"), "one\ntwo\ncommitted\n").expect("write");
            git(&repo, &["commit", "-qam", "clash"]);
            fs::write(repo.join("notes.txt"), "unrelated\n").expect("write");
            let mut d = Driver::open(&repo);
            let status = status_after_stash_job(&mut d, "Pop stash");
            assert!(has_unmerged_files(&repo), "git stopped at the conflicts");
            assert_eq!(
                status,
                "Applied the stash with 2 conflicted files and kept it, as git does: resolve them (Resolve Conflicts), then drop the stash"
            );
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
        }
    );
}

/// M1 (plan 0.34, phase 2): a stash applied in conflict in a repository not shown names it,
/// with no operation to continue or abort there either.
#[test]
fn stash_apply__a_conflict_in_another_repository_names_it_without_continue_or_abort() {
    run_isolated!(
        "stash_apply__a_conflict_in_another_repository_names_it_without_continue_or_abort",
        |area| {
            let repo = stash_that_conflicts(&area.join("first"));
            let other = fixture_repo(&area.join("second"));
            let mut d = Driver::open(&repo);
            d.app.run_git_action_async("Apply stash", |root| {
                ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
            });
            // Another repository shown before the apply comes back.
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the stop said", |app| {
                status_text(app).contains("conflicted file")
            });
            assert!(has_unmerged_files(&repo), "git stopped at the conflict");
            let status = status_text(&d.app);
            assert!(
                status.ends_with(
                    ": the stash was applied with 1 conflicted file: switch to it to resolve it"
                ) && status.starts_with("'repo"),
                "{status}"
            );
            assert!(!status.contains("continue"), "{status}");
        }
    );
}

#[test]
fn e2e_sidebar_stash_with_message_saves_a_named_stash() {
    run_isolated!(
        "e2e_sidebar_stash_with_message_saves_a_named_stash",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.click_label("Stash changes...");
            d.type_text("e2e named stash");
            d.click_label("Save Stash");
            d.run_until("the stash to be saved", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert!(git_stdout(&repo, &["stash", "list"]).contains("e2e named stash"));
        },
    );
}

#[test]
fn e2e_sidebar_drop_stash_is_confirmed_before_it_runs() {
    run_isolated!(
        "e2e_sidebar_drop_stash_is_confirmed_before_it_runs",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "to drop"]);
            fs::write(repo.join("dir/b.txt"), "bee changed\n")
                .expect("recreate working-tree change");
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            assert!(git_stdout(&repo, &["stash", "list"]).contains("to drop"));

            d.context_click_label("Stash stash@{0}");
            d.click_label("\u{E4A6} Drop Stash…");
            d.click_label("Drop Stash");
            // The drop runs in the background after the dialog closes: wait for its result.
            d.run_until("the stash to be dropped", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.stashes.is_empty())
            });
            assert_eq!(git_stdout(&repo, &["stash", "list"]).trim(), "");
        },
    );
}

#[test]
fn e2e_stash_of_only_untracked_files_lists_shows_and_applies_them() {
    run_isolated!(
        "e2e_stash_of_only_untracked_files_lists_shows_and_applies_them",
        |area| {
            let repo = fixture_repo(area);
            // Only an untracked file: `git stash -u` keeps it in the stash's third parent, so the
            // stash itself changes no file. The fixture's edit of dir/b.txt stays in the tree.
            fs::write(repo.join("notes.txt"), "hello untracked\n").expect("write untracked file");
            git(
                &repo,
                &[
                    "stash",
                    "push",
                    "-u",
                    "-q",
                    "-m",
                    "only untracked",
                    "--",
                    "notes.txt",
                ],
            );
            assert!(!repo.join("notes.txt").exists());
            let stash = git_stdout(&repo, &["rev-parse", "stash@{0}"])
                .trim()
                .to_string();

            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.click_label("Stash stash@{0}");
            d.run_until("the stash detail to load", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.hash == stash)
            });
            d.settle();
            assert!(
                d.has("Changed Files (1)"),
                "labels: {:?}",
                d.visible_labels()
            );
            assert!(
                d.has("Untracked Files (1)"),
                "labels: {:?}",
                d.visible_labels()
            );

            d.click_label("notes.txt");
            d.run_until("the untracked file's diff to load", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|diff| diff.contains("+hello untracked"))
            });

            // The sidebar stepped aside for the diff: back to the graph to reach the stash.
            d.key(Key::Escape, Modifiers::NONE);
            d.context_click_label("Stash stash@{0}");
            d.click_label("\u{E010} Apply Stash");
            d.run_until("the stash to be applied", |app| !app.git_action_running());
            assert_eq!(
                fs::read_to_string(repo.join("notes.txt")).expect("restored untracked file"),
                "hello untracked\n"
            );
            // The restored file is a change like any other, and the inspector switches from the
            // stash details to the Changes panel, which lists it.
            d.run_until("the restored file to be listed as a change", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "notes.txt"))
            });
            d.settle();
            assert!(
                d.app.commit_detail.is_none(),
                "the Changes panel should replace the stash details"
            );
            assert!(d.app.selected_hashes.contains("WORKTREE"));
            assert!(
                !d.has("Untracked Files (1)"),
                "labels: {:?}",
                d.visible_labels()
            );
            assert!(d.has("notes.txt"), "labels: {:?}", d.visible_labels());
        },
    );
}

#[test]
fn e2e_stash_file_menu_applies_one_file_and_keeps_the_stash() {
    run_isolated!(
        "e2e_stash_file_menu_applies_one_file_and_keeps_the_stash",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("edit a.txt");
            git(&repo, &["stash", "push", "-q", "-m", "two files"]);
            fs::write(repo.join("scratch.txt"), "scratch\n").expect("write an unrelated change");
            let stash = git_stdout(&repo, &["rev-parse", "stash@{0}"])
                .trim()
                .to_string();

            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.click_label("Stash stash@{0}");
            d.run_until("the stash detail to load", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.hash == stash)
            });
            d.settle();

            d.context_click_label("b.txt");
            d.click_label("Apply This File from Stash");
            d.run_until("the file to be applied", |app| app.local_jobs_pending == 0);

            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "one\ntwo\n"
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "stash@{0}"]).trim(), stash);
            // The stash stays selected, so its other files can follow.
            d.settle();
            assert!(
                d.app
                    .commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.hash == stash)
            );

            // A commit's files have no such entry.
            d.key(Key::Escape, Modifiers::NONE);
            d.click_label("second");
            d.run_until("the commit detail to load", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.subject == "second")
            });
            d.settle();
            d.context_click_label("a.txt");
            assert!(
                d.has("Copy Relative Path"),
                "labels: {:?}",
                d.visible_labels()
            );
            assert!(
                !d.has("Apply This File from Stash"),
                "labels: {:?}",
                d.visible_labels()
            );
        },
    );
}

#[test]
fn e2e_clear_all_stashes_asks_before_removing_everything() {
    run_isolated!(
        "e2e_clear_all_stashes_asks_before_removing_everything",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "first"]);
            fs::write(repo.join("dir/b.txt"), "bee changed again\n").expect("recreate change");
            git(&repo, &["stash", "push", "-q", "-m", "second"]);
            fs::write(repo.join("dir/b.txt"), "bee changed\n").expect("recreate change");
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);

            d.click_label("Clear All Stashes…");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::ClearStashes,
                    ..
                })
            ));
            assert_eq!(
                git_stdout(&repo, &["stash", "list"]).lines().count(),
                2,
                "nothing removed yet"
            );

            d.click_label("Clear All Stashes");
            // The dialog closes at once; `git stash clear` runs on the local job queue, and
            // reading the stash list while it deletes the ref fails on Windows.
            d.run_until("the stashes to be cleared", |app| {
                app.prompt_modal.is_none() && app.local_jobs_pending == 0
            });
            assert_eq!(git_stdout(&repo, &["stash", "list"]).trim(), "");
        },
    );
}

#[test]
fn e2e_stash_message_is_typed_and_saved_in_the_prompt() {
    run_isolated!(
        "e2e_stash_message_is_typed_and_saved_in_the_prompt",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);

            d.click_label("Stash changes...");
            d.type_text("typed stash message");
            d.click_label("Save Stash");
            d.run_until("the stash to be saved", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert!(git_stdout(&repo, &["stash", "list"]).contains("typed stash message"));
        },
    );
}

#[test]
fn e2e_individual_tag_and_stash_muting() {
    run_isolated!("e2e_individual_tag_and_stash_muting", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Individual Mute E2E"]);
        git(
            &repo,
            &["config", "user.email", "ind-mute-e2e@example.invalid"],
        );

        fs::write(repo.join("file1.txt"), "first content\n").unwrap();
        git(&repo, &["add", "file1.txt"]);
        git(&repo, &["commit", "-qm", "First commit"]);
        git(&repo, &["tag", "v1.0.0"]);

        fs::write(repo.join("file2.txt"), "second content\n").unwrap();
        git(&repo, &["add", "file2.txt"]);
        git(&repo, &["commit", "-qm", "Second commit"]);
        git(&repo, &["tag", "v2.0.0"]);

        fs::write(repo.join("file1.txt"), "stash content\n").unwrap();
        git(&repo, &["stash", "push", "-qm", "my stash item"]);
        fs::write(repo.join("wip.txt"), "wip\n").unwrap();

        let mut d = Driver::open(&repo);
        let ctx = d.ctx.clone();

        // Check initial state: both tags and stash are present in graph_state
        assert!(
            d.app
                .graph_state
                .tags_by_hash
                .values()
                .any(|tags| tags.iter().any(|t| t.name == "v1.0.0"))
        );
        assert!(
            d.app
                .graph_state
                .tags_by_hash
                .values()
                .any(|tags| tags.iter().any(|t| t.name == "v2.0.0"))
        );
        assert!(
            !d.app.graph_state.stashes_by_hash.is_empty(),
            "stash must be present initially"
        );

        // 1. Mute only tag v1.0.0
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteTag("v1.0.0".to_string()));
        d.run_until("tag v1.0.0 to be muted", |app| {
            !app.is_refreshing && app.muted_tags.contains("v1.0.0")
        });

        // v1.0.0 must be gone from graph canvas, but v2.0.0 must remain!
        assert!(
            !d.app
                .graph_state
                .tags_by_hash
                .values()
                .any(|tags| tags.iter().any(|t| t.name == "v1.0.0")),
            "v1.0.0 must be hidden"
        );
        assert!(
            d.app
                .graph_state
                .tags_by_hash
                .values()
                .any(|tags| tags.iter().any(|t| t.name == "v2.0.0")),
            "v2.0.0 must remain visible"
        );

        // 2. Mute stash item
        let stash_hash = d.app.repo_state.as_ref().unwrap().stashes[0].hash.clone();
        d.app.handle_sidebar_action(
            &ctx,
            SidebarAction::ToggleMuteStash("stash@{0}".to_string()),
        );
        d.run_until("stash@{0} to be muted", |app| {
            !app.is_refreshing && app.muted_stashes.contains(&stash_hash)
        });

        // Stash must be gone from graph canvas
        assert!(
            d.app.graph_state.stashes_by_hash.is_empty(),
            "stash item must be hidden from graph canvas"
        );

        // 3. Unmute tag v1.0.0
        d.app
            .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteTag("v1.0.0".to_string()));
        d.run_until("tag v1.0.0 to be unmuted", |app| {
            !app.is_refreshing && !app.muted_tags.contains("v1.0.0")
        });
        assert!(
            d.app
                .graph_state
                .tags_by_hash
                .values()
                .any(|tags| tags.iter().any(|t| t.name == "v1.0.0")),
            "v1.0.0 must reappear"
        );

        // 4. Click Show All to restore stash
        d.click_label(crate::app::SHOW_ALL_HIDDEN);
        d.run_until("all items to be unmuted", |app| {
            !app.is_refreshing && app.muted_stashes.is_empty() && app.muted_tags.is_empty()
        });
        assert!(
            !d.app.graph_state.stashes_by_hash.is_empty(),
            "stash must reappear after unmute all"
        );
    });
}

/// As with branches, after *Hide all* a single tag or stash can be shown again from its eye,
/// while the others, and tags made later, stay hidden.
#[test]
fn e2e_single_tags_and_stashes_show_again_after_hide_all() {
    run_isolated!(
        "e2e_single_tags_and_stashes_show_again_after_hide_all",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "Hide All E2E"]);
            git(
                &repo,
                &["config", "user.email", "hide-all-e2e@example.invalid"],
            );
            fs::write(repo.join("file1.txt"), "first\n").unwrap();
            git(&repo, &["add", "file1.txt"]);
            git(&repo, &["commit", "-qm", "First commit"]);
            git(&repo, &["tag", "v1.0.0"]);
            // A commit only a tag leads to: shown again, its history is walked again too.
            git(&repo, &["checkout", "-qb", "gone"]);
            fs::write(repo.join("tagged.txt"), "tagged\n").unwrap();
            git(&repo, &["add", "tagged.txt"]);
            git(&repo, &["commit", "-qm", "Commit only a tag leads to"]);
            git(&repo, &["tag", "v-only"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["branch", "-qD", "gone"]);
            fs::write(repo.join("file1.txt"), "stash one\n").unwrap();
            git(&repo, &["stash", "push", "-qm", "stash one"]);
            fs::write(repo.join("file1.txt"), "stash two\n").unwrap();
            git(&repo, &["stash", "push", "-qm", "stash two"]);
            fs::write(repo.join("wip.txt"), "wip\n").unwrap();

            let mut d = Driver::open(&repo);
            let ctx = d.ctx.clone();
            let tag_shown = |d: &Driver, name: &str| {
                d.app
                    .graph_state
                    .tags_by_hash
                    .values()
                    .any(|tags| tags.iter().any(|t| t.name == name))
            };
            let tagged_walked = |d: &Driver| {
                d.app
                    .repo_state
                    .as_ref()
                    .unwrap()
                    .rows
                    .iter()
                    .any(|r| r.subject == "Commit only a tag leads to")
            };
            assert!(tag_shown(&d, "v1.0.0") && tag_shown(&d, "v-only") && tagged_walked(&d));
            assert_eq!(d.app.graph_state.stashes_by_hash.len(), 2);

            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleHideTags);
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleHideStashes);
            d.run_until("tags and stashes hidden", |app| {
                !app.is_refreshing && app.hide_tags && app.hide_stashes
            });
            d.settle();
            assert!(
                d.app.graph_state.tags_by_hash.is_empty()
                    && d.app.graph_state.stashes_by_hash.is_empty()
            );
            assert!(
                !tagged_walked(&d),
                "with its tag hidden, nothing leads to the commit"
            );

            // One tag and one stash shown again, from their eyes.
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteTag("v-only".to_string()));
            d.run_until("v-only shown again", |app| {
                !app.is_refreshing && app.muted_tags.contains("v-only")
            });
            let stash_one = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .stashes
                .iter()
                .find(|s| s.message.contains("stash one"))
                .unwrap()
                .clone();
            d.app.handle_sidebar_action(
                &ctx,
                SidebarAction::ToggleMuteStash(stash_one.r#ref.clone()),
            );
            d.run_until("stash one shown again", |app| {
                !app.is_refreshing && app.muted_stashes.contains(&stash_one.hash)
            });
            d.settle();
            assert!(
                d.app.hide_tags && d.app.hide_stashes,
                "the others stay hidden"
            );
            assert!(tag_shown(&d, "v-only") && !tag_shown(&d, "v1.0.0"));
            assert!(tagged_walked(&d), "the tag shown again is walked");
            let stashes: Vec<&String> = d.app.graph_state.stashes_by_hash.keys().collect();
            assert_eq!(stashes, [&stash_one.hash], "only the stash shown again");
            assert!(
                d.has("Elements hidden in graph: all tags but 1, all stashes but 1"),
                "{:?}",
                d.visible_labels()
            );

            // A tag made later stays hidden, as all tags are.
            git(&repo, &["tag", "v3.0.0"]);
            d.app.refresh_state();
            d.run_until("v3.0.0 read", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.tags.iter().any(|t| t.name == "v3.0.0"))
            });
            d.settle();
            assert!(!tag_shown(&d, "v3.0.0") && tag_shown(&d, "v-only"));

            // Hidden again from its eye, then Show all brings back everything.
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleMuteTag("v-only".to_string()));
            d.run_until("v-only hidden again", |app| {
                !app.is_refreshing && !app.muted_tags.contains("v-only")
            });
            assert!(!tag_shown(&d, "v-only"));
            d.app
                .handle_sidebar_action(&ctx, SidebarAction::ToggleHideTags);
            d.run_until("all tags shown", |app| {
                !app.is_refreshing && !app.hide_tags && app.muted_tags.is_empty()
            });
            assert!(tag_shown(&d, "v1.0.0") && tag_shown(&d, "v-only") && tag_shown(&d, "v3.0.0"));
        },
    );
}

#[test]
fn e2e_selective_stash_stashes_only_selected_files_in_flat_and_tree_modes() {
    run_isolated!(
        "e2e_selective_stash_stashes_only_selected_files_in_flat_and_tree_modes",
        |area| {
            let repo = fixture_repo(area);
            for i in 1..=5 {
                fs::write(repo.join(format!("f{i}.txt")), format!("initial {i}\n")).unwrap();
            }
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "five files"]);
            for i in 1..=5 {
                fs::write(repo.join(format!("f{i}.txt")), format!("modified {i}\n")).unwrap();
            }

            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("five modified files in working tree", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.len() >= 5)
            });
            d.settle();

            // Select 3 out of 5 files (f1.txt, f2.txt, f3.txt)
            d.app.inspector_state.selected_files.clear();
            for p in ["f1.txt", "f2.txt", "f3.txt"] {
                d.app.inspector_state.selected_files.insert(p.to_string());
            }
            d.settle();

            // Right-click f1.txt and verify selective stash + editor + folder actions appear
            d.context_click_label("f1.txt");
            assert!(d.has("Stash 3 Selected Files…"), "{:?}", d.visible_labels());
            assert!(
                d.has("Quick Stash 3 Selected Files"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("Edit in CtrlGit"), "{:?}", d.visible_labels());
            assert!(d.has("Reveal in File Manager"), "{:?}", d.visible_labels());

            // Click Quick Stash 3 Selected Files
            d.click_label("Quick Stash 3 Selected Files");
            d.run_until("only 2 files remain modified", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    let wt = &r.working;
                    !wt.unstaged
                        .iter()
                        .any(|f| ["f1.txt", "f2.txt", "f3.txt"].contains(&f.path.as_str()))
                        && wt.unstaged.iter().any(|f| f.path == "f4.txt")
                        && wt.unstaged.iter().any(|f| f.path == "f5.txt")
                })
            });
            d.settle();

            // Now test Stash File… modal on f4.txt alone
            d.app.inspector_state.selected_files.clear();
            d.app
                .inspector_state
                .selected_files
                .insert("f4.txt".to_string());
            d.settle();
            d.context_click_label("f4.txt");
            assert!(d.has("Stash File…"), "{:?}", d.visible_labels());
            d.click_label("Stash File…");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::StashSave { paths: Some(ref p), .. }) if p == &vec!["f4.txt".to_string()]
            ));
            d.type_text("selective f4 stash");
            d.click_label("Save Stash");
            d.run_until("f4.txt is stashed and f5.txt remains", |app| {
                app.prompt_modal.is_none()
                    && app.repo_state.as_ref().is_some_and(|r| {
                        let wt = &r.working;
                        !wt.unstaged.iter().any(|f| f.path == "f4.txt")
                            && wt.unstaged.iter().any(|f| f.path == "f5.txt")
                    })
            });
            let stashes = git_stdout(&repo, &["stash", "list"]);
            assert!(
                stashes.contains("selective f4 stash"),
                "stash list: {stashes}"
            );
        },
    );
}

#[test]
fn e2e_with_checkout_autostash_off_git_refuses_as_it_would() {
    run_isolated!(
        "e2e_with_checkout_autostash_off_git_refuses_as_it_would",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nmine\n").expect("change a.txt");
            let mut d = Driver::open(&repo);
            d.app.config.checkout_autostash = false;

            d.context_click_label("base");
            d.click_label("\u{E3D4} Create Branch Here…");
            d.type_text("refused");
            d.click_label("Create & Check Out");
            d.run_until("git to refuse", |app| {
                app.local_jobs_pending == 0
                    && app
                        .status_message
                        .as_ref()
                        .is_some_and(|(m, _)| m.contains("would be overwritten"))
            });
            assert_eq!(
                git_stdout(&repo, &["branch", "--show-current"]).trim(),
                "main"
            );
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "one\ntwo\nmine\n"
            );
        },
    );
}

#[test]
fn e2e_settings_turn_auto_prune_and_checkout_autostash_off() {
    run_isolated!(
        "e2e_settings_turn_auto_prune_and_checkout_autostash_off",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert!(
                d.app.config.fetch_auto_prune && d.app.config.checkout_autostash,
                "on by default"
            );

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("General");
            d.click_label("Check Out with Autostash");
            assert!(!d.app.config.checkout_autostash);
            d.click_label("\u{E30C} Filter settings...");
            d.type_text("prune");
            d.click_label("Auto-Prune");
            assert!(!d.app.config.fetch_auto_prune);
            assert!(!d.app.config.checkout_autostash);
            assert!(
                d.app.config.pull_autostash,
                "the pull's autostash is another setting"
            );
        },
    );
}

/// Stashes picked together with Ctrl+click and Shift+click are dropped together, after one
/// confirmation, from the last one (dropping one renumbers the ones after it).
#[test]
fn e2e_sidebar_picked_stashes_are_dropped_together() {
    run_isolated!("e2e_sidebar_picked_stashes_are_dropped_together", |area| {
        let repo = fixture_repo(area);
        for name in ["first", "second", "third"] {
            fs::write(repo.join("a.txt"), format!("{name}\n")).expect("edit a.txt");
            git(&repo, &["stash", "push", "-q", "-m", name]);
        }
        fs::write(repo.join("a.txt"), "local\n").expect("edit a.txt");
        let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
        d.run_until("the stashes", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.stashes.len() == 3)
        });
        d.settle();

        let row = |d: &Driver, r: &str| d.target(&format!("Stash {r}")).expect("stash row");
        let first = row(&d, "stash@{0}");
        d.click(first);
        let last = row(&d, "stash@{1}");
        d.shift_click(last);
        assert_eq!(
            d.app.sidebar_state.picks.names.len(),
            2,
            "a run from the one clicked"
        );
        // Picked by their commits (review of the 0.34, I3): named here by their places.
        let places = |d: &Driver| {
            let stashes = &d.app.repo_state.as_ref().unwrap().stashes;
            let mut places: Vec<String> = d
                .app
                .sidebar_state
                .picks
                .names
                .iter()
                .filter_map(|id| stashes.iter().find(|stash| &stash.hash == id))
                .map(|stash| stash.r#ref.clone())
                .collect();
            places.sort();
            places
        };
        d.ctrl_click(row(&d, "stash@{0}"));
        assert_eq!(places(&d), ["stash@{1}"]);
        d.ctrl_click(row(&d, "stash@{2}"));
        assert_eq!(places(&d), ["stash@{1}", "stash@{2}"]);

        d.context_click_label("Stash stash@{2}");
        assert!(d.has("2 stashes picked"), "{:?}", d.visible_labels());
        d.key(Key::Escape, Modifiers::NONE);
        d.key(Key::Delete, Modifiers::NONE);
        assert!(matches!(
            &d.app.prompt_modal,
            Some(PromptModal::DestructiveConfirm { action: DestructiveAction::DropStashes { stashes }, .. })
                if stashes.iter().map(|stash| stash.shown.as_str()).eq(["stash@{1}", "stash@{2}"])
        ));
        d.click_label("Drop Stashes");
        d.run_until("the stashes to be dropped", |app| {
            app.prompt_modal.is_none()
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.stashes.len() == 1)
        });
        assert!(
            git_stdout(&repo, &["stash", "list"]).contains("third"),
            "the one not picked is kept"
        );
        assert!(d.app.sidebar_state.picks.is_empty());
    });
}

/// A stash shown in the inspector is named, with what can be done with it, and so is the
/// diff of one of its files.
#[test]
fn e2e_a_stash_and_its_files_are_named_where_they_are_shown() {
    run_isolated!(
        "e2e_a_stash_and_its_files_are_named_where_they_are_shown",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "named stash"]);
            fs::write(repo.join("a.txt"), "one\ntwo\nlocal\n").expect("edit a.txt");
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.click_label("Stash stash@{0}");
            d.run_until("the stash's details", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|c| c.subject.contains("named stash"))
            });
            d.settle();
            assert!(
                d.count_text("stash@{0}") >= 1,
                "the inspector's title: {:?}",
                d.visible_labels()
            );
            assert!(
                d.has("Apply Stash") && d.has("Drop Stash…"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("Saved on"));
            assert!(
                !d.has("Merge of"),
                "its index snapshot is not a merge parent"
            );

            d.click_label("b.txt");
            d.run_until("the diff", |app| app.inspector_state.diff_content.is_some());
            d.settle();
            let context = d
                .app
                .diff_context()
                .expect("the diff names where it comes from");
            assert_eq!(context.1, "stash@{0}");
        },
    );
}

#[test]
fn e2e_a_branch_from_a_stash_takes_its_changes_and_drops_it() {
    run_isolated!(
        "e2e_a_branch_from_a_stash_takes_its_changes_and_drops_it",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "wip b"]);
            fs::write(
                repo.join("scratch.txt"),
                "untracked
",
            )
            .expect("write scratch.txt");
            let mut d = Driver::open(&repo);
            let ctx = d.ctx.clone();
            let open_dialog = |d: &mut Driver| {
                d.app.handle_sidebar_action(
                    &ctx,
                    SidebarAction::BranchFromStashPrompt("stash@{0}".to_string()),
                );
                d.settle();
                assert!(d.has("Branch from Stash"), "{:?}", d.visible_labels());
            };

            open_dialog(&mut d);
            d.type_text("from-stash");
            d.click_label("Cancel");
            d.settle();
            assert_eq!(local_branches(&repo), ["main"]);
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);

            open_dialog(&mut d);
            d.type_text("from-stash");
            d.click_label("Create Branch");
            d.run_until("the branch from the stash", |app| {
                app.local_jobs_pending == 0 && current_branch_is("from-stash")(app)
            });
            assert_eq!(git_stdout(&repo, &["stash", "list"]), "");
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read b.txt"),
                "bee changed\n"
            );
        },
    );
}

/// The Reflog on *Lost commits* with a search that never ends by itself (its sender kept),
/// standing for `git fsck` on a large repository; the flag its **Cancel** sets.
fn lost_search_running(
    d: &mut Driver,
) -> (
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    crossbeam_channel::Sender<ctrlgit_core::AppResult<ctrlgit_core::ops::LostSearch>>,
) {
    d.app.find_lost_commits();
    d.app.reflog_state.stop_lost_search();
    // A search running, as it is once it started: not stopped.
    d.app.reflog_state.lost_unfinished = false;
    let (tx, rx) = crossbeam_channel::bounded(1);
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    d.app.reflog_state.lost = Some(crate::app::reflog_view::LostRead {
        root: d.app.repo_root.clone(),
        rx,
        cancel: cancel.clone(),
    });
    d.settle();
    assert!(
        d.has("Searching the repository…"),
        "{:?}",
        d.visible_labels()
    );
    (cancel, tx)
}

/// M1 (plan 0.34, phase 2): a search stopped with **Cancel** never says that nothing is lost:
/// it never finished.
#[test]
fn reflog_lost_commits__cancel_never_says_no_lost_commits() {
    run_isolated!(
        "reflog_lost_commits__cancel_never_says_no_lost_commits",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let (cancel, _tx) = lost_search_running(&mut d);
            d.click_label("Cancel");
            d.settle();
            assert!(cancel.load(std::sync::atomic::Ordering::Relaxed));
            assert_eq!(status_text(&d.app), "Stopped looking for lost commits");
            let labels = d.visible_labels();
            assert!(
                !labels
                    .iter()
                    .any(|label| label.starts_with("No lost commits")),
                "{labels:?}"
            );
            assert!(!d.has("0 lost"), "{labels:?}");
            assert!(d.has("stopped"), "{labels:?}");
            assert!(
                d.has(crate::app::reflog_view::LOST_SEARCH_UNFINISHED),
                "{labels:?}"
            );

            // Reload searches again.
            d.app.reflog_state.dirty = true;
            d.app.load_reflog_if_needed();
            d.run_until("the search again", |app| app.reflog_state.lost.is_none());
            d.settle();
            assert!(d.has("0 lost"), "{:?}", d.visible_labels());
        }
    );
}

/// M1 (plan 0.34, phase 2): a search that fails (`git fsck` refused, its thread gone) never
/// says that nothing is lost either.
#[test]
fn reflog_lost_commits__a_failed_search_never_says_no_lost_commits() {
    run_isolated!(
        "reflog_lost_commits__a_failed_search_never_says_no_lost_commits",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let (_cancel, tx) = lost_search_running(&mut d);
            tx.send(Err(ctrlgit_core::AppError::General(
                "fatal: bad object".to_string(),
            )))
            .unwrap();
            d.run_until("the failure", |app| app.reflog_state.lost.is_none());
            d.settle();
            assert!(
                status_text(&d.app).starts_with("Could not look for lost commits"),
                "{}",
                status_text(&d.app)
            );
            let labels = d.visible_labels();
            assert!(
                !labels
                    .iter()
                    .any(|label| label.starts_with("No lost commits")),
                "{labels:?}"
            );
            assert!(!d.has("0 lost"), "{labels:?}");
            assert!(
                d.has(crate::app::reflog_view::LOST_SEARCH_UNFINISHED),
                "{labels:?}"
            );
        }
    );
}

/// STASHAPPLY-1: the server renamed its default branch, a stash was dropped: it is found and put
/// back, and the list says that some may be missing and why.
#[test]
fn reflog_lost_commits__e2e_a_dangling_remote_head_does_not_hide_a_dropped_stash() {
    run_isolated!(
        "reflog_lost_commits__e2e_a_dangling_remote_head_does_not_hide_a_dropped_stash",
        |area| {
            let repo = fixture_repo(area);
            git(
                &repo,
                &[
                    "symbolic-ref",
                    "refs/remotes/origin/HEAD",
                    "refs/remotes/origin/master",
                ],
            );
            git(&repo, &["stash", "push", "-q", "-m", "a week of work"]);
            git(&repo, &["stash", "drop", "-q"]);
            fs::write(repo.join("a.txt"), "x\n").expect("a change");
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.click_label(crate::sidebar::FIND_DROPPED_STASHES);
            d.run_until("the search", |app| app.reflog_state.lost.is_none());
            d.settle();
            assert!(d.has("On main: a week of work"), "{:?}", d.visible_labels());
            assert!(d.has("1 lost, maybe more"), "{:?}", d.visible_labels());
            let said = status_text(&d.app);
            assert!(
                said.starts_with("Found 1 lost commit, but some may be missing: ")
                    && said.contains("refs/remotes/origin/HEAD"),
                "{said}"
            );

            // Nothing lost: never said for sure.
            d.context_click_label("On main: a week of work");
            d.click_label(crate::app::reflog_view::RESTORE_STASH);
            d.run_until("the stash back", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.stashes.len() == 1)
            });
            d.app.find_lost_commits();
            d.run_until("the search again", |app| app.reflog_state.lost.is_none());
            d.settle();
            let labels = d.visible_labels();
            assert!(
                !labels
                    .iter()
                    .any(|label| label.starts_with("No lost commits")),
                "{labels:?}"
            );
            assert!(
                d.has_text_starting_with("None found, but some may be missing: "),
                "{labels:?}"
            );
        }
    );
}

/// M1 (plan 0.34, phase 2): another repository shown stops the search for lost commits, as
/// **Cancel** does: `git fsck` does not walk the whole history for a list nobody sees.
#[test]
fn reflog_lost_commits__switching_repository_stops_the_search() {
    run_isolated!(
        "reflog_lost_commits__switching_repository_stops_the_search",
        |area| {
            let repo = fixture_repo(&area.join("first"));
            let other = fixture_repo(&area.join("second"));
            let mut d = Driver::open(&repo);
            let (cancel, _tx) = lost_search_running(&mut d);
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                app.repo_root == other.to_string_lossy()
            });
            assert!(
                cancel.load(std::sync::atomic::Ordering::Relaxed),
                "the search of the first repository was stopped"
            );
        }
    );
}

#[test]
fn e2e_a_dropped_stash_is_found_and_put_back_in_the_list() {
    run_isolated!(
        "e2e_a_dropped_stash_is_found_and_put_back_in_the_list",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "dropped work"]);
            let stash = git_stdout(&repo, &["rev-parse", "stash@{0}"])
                .trim()
                .to_string();
            git(&repo, &["stash", "drop", "-q"]);
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("a change to open with");
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);

            d.click_label(crate::sidebar::FIND_DROPPED_STASHES);
            assert_eq!(d.app.active_tab, AppTab::Reflog);
            assert!(d.app.reflog_state.showing_lost());
            d.run_until("the search for lost commits", |app| {
                app.reflog_state.lost.is_none() && !app.reflog_state.entries.is_empty()
            });
            d.settle();
            assert_eq!(d.app.reflog_state.entries.len(), 1);
            assert_eq!(d.app.reflog_state.entries[0].full_hash, stash);
            assert!(d.has("On main: dropped work"), "{:?}", d.visible_labels());

            // It is not in the graph, and has no reflog selector.
            d.context_click_label("On main: dropped work");
            assert!(!d.has("View in Commit Graph"), "{:?}", d.visible_labels());
            assert!(!d.has("Copy Reflog Selector"));
            d.click_label(crate::app::reflog_view::RESTORE_STASH);
            d.run_until("the stash back in the list", |app| {
                app.local_jobs_pending == 0
            });

            assert_eq!(git_stdout(&repo, &["rev-parse", "stash@{0}"]).trim(), stash);
            assert!(d.app.reflog_state.entries.is_empty());

            // The palette opens the same list.
            d.app.active_tab = AppTab::Graph;
            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            d.type_text("find lost commits");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(d.app.active_tab, AppTab::Reflog);
            d.run_until("the second search", |app| app.reflog_state.lost.is_none());
            d.settle();
            assert!(d.app.reflog_state.entries.is_empty(), "nothing is lost now");
            let labels = d.visible_labels();
            assert!(
                labels
                    .iter()
                    .any(|label| label.starts_with("No lost commits")),
                "{labels:?}"
            );
        },
    );
}

/// Lines 1 to 20 of `lines.txt`, `changes` replacing some of them.
fn twenty_lines(changes: &[(usize, &str)]) -> String {
    (1..=20)
        .map(|n| {
            let line = changes
                .iter()
                .find(|(at, _)| *at == n)
                .map_or_else(|| n.to_string(), |(_, text)| text.to_string());
            format!("{line}\n")
        })
        .collect()
}

/// Sets the destination of the Export Patch dialog that is open.
fn export_to(d: &mut Driver, path: &Path) {
    match d.app.prompt_modal.as_mut() {
        Some(crate::app::PromptModal::ExportPatch { output_path, .. }) => {
            *output_path = path.to_string_lossy().to_string();
        }
        _ => panic!("the Export Patch dialog is not open"),
    }
    d.settle();
}

#[test]
fn e2e_a_stash_exported_from_its_menu_is_its_changes_and_applies_beside_unstaged_ones() {
    run_isolated!(
        "e2e_a_stash_exported_from_its_menu_is_its_changes_and_applies_beside_unstaged_ones",
        |area| {
            // `git format-patch -1 <stash>` skipped the stash (a merge) and wrote the commit it
            // was made on; the dialog's 3-way default then refused the patch on any file with
            // unstaged changes.
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            fs::write(repo.join("lines.txt"), twenty_lines(&[])).expect("write");
            git(&repo, &["add", "lines.txt"]);
            git(&repo, &["commit", "-qm", "twenty lines"]);
            fs::write(repo.join("lines.txt"), twenty_lines(&[(2, "two")])).expect("write");
            fs::write(repo.join("dir/new.txt"), "new\n").expect("write");
            git(&repo, &["stash", "push", "-q", "-u", "-m", "my stash"]);
            // Being worked on, in the same file, when the patch comes back.
            fs::write(repo.join("lines.txt"), twenty_lines(&[(19, "nineteen")])).expect("write");
            let mut d = Driver::open(&repo);

            // The graph's row of the stash: its message.
            d.context_click_label("my stash");
            d.click_label("\u{EE52} Export Stash as Patch…");
            assert!(
                d.has_text_starting_with("Stash stash@{0} ("),
                "{:?}",
                d.visible_labels()
            );
            let patch_file = area.join("stash.patch");
            export_to(&mut d, &patch_file);
            d.click_label("Export Patch");
            d.run_until("the patch to be written", |app| {
                app.local_jobs_pending == 0 && patch_file.exists()
            });
            let patch = fs::read_to_string(&patch_file).expect("read the patch");
            assert!(!patch.contains("Subject: [PATCH]"), "{patch}");
            assert!(patch.contains("+two"), "{patch}");
            assert!(patch.contains("b/dir/new.txt"), "untracked file: {patch}");

            // The palette exports the same stash.
            d.app
                .execute_palette_command(crate::modals::PaletteCommand::ExportLatestStashPatch);
            d.settle();
            let stash = git_stdout(&repo, &["rev-parse", "stash@{0}"])
                .trim()
                .to_string();
            assert!(
                matches!(
                    &d.app.prompt_modal,
                    Some(crate::app::PromptModal::ExportPatch {
                        source: crate::app::PatchSource::Commit(rev),
                        note: Some(_),
                        ..
                    }) if *rev == stash
                ),
                "the palette should open the dialog for the latest stash"
            );
            d.click_label("Cancel");
            d.settle();

            // Applied as a commit, a plain diff is refused by the test before anything runs.
            d.app.open_apply_patch_prompt();
            d.settle();
            match d.app.prompt_modal.as_mut() {
                Some(crate::app::PromptModal::ApplyPatch {
                    patch_path,
                    as_commit,
                    ..
                }) => {
                    *patch_path = patch_file.to_string_lossy().to_string();
                    *as_commit = true;
                }
                _ => panic!("the Apply Patch dialog is not open"),
            }
            d.settle();
            d.click_label("Test Patch Cleanliness (apply --check)");
            d.settle();
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text.starts_with("\u{E4E0} Patch test failed:")
                        && hit
                            .text
                            .contains("This patch has no author or commit message")),
                "{:?}",
                d.visible_labels()
            );

            // To the working copy, with the dialog's defaults: beside the unstaged change.
            d.click_label("Apply to the Working Tree (git apply)");
            d.click_label("Test Patch Cleanliness (apply --check)");
            d.settle();
            assert!(
                d.has("\u{E182} The patch applies cleanly."),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Apply Patch");
            d.run_until("the patch to be applied", |app| {
                app.local_jobs_pending == 0 && repo.join("dir/new.txt").exists()
            });
            assert_eq!(
                fs::read_to_string(repo.join("lines.txt")).expect("read"),
                twenty_lines(&[(2, "two"), (19, "nineteen")])
            );
            assert_eq!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"]).trim(),
                ""
            );
        }
    );
}

#[test]
fn e2e_the_working_changes_export_says_and_lets_untracked_files_out() {
    run_isolated!(
        "e2e_the_working_changes_export_says_and_lets_untracked_files_out",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("untracked.txt"), "untracked\n").expect("write");
            let mut d = Driver::open(&repo);

            d.app.open_export_working_patch_prompt(false);
            d.settle();
            assert_eq!(d.toggled("Include untracked files (1)"), Some(true));
            d.click_label("Include untracked files (1)");
            let patch_file = area.join("tracked.patch");
            export_to(&mut d, &patch_file);
            d.click_label("Export Patch");
            d.run_until("the patch to be written", |app| {
                app.local_jobs_pending == 0 && patch_file.exists()
            });
            let patch = fs::read_to_string(&patch_file).expect("read the patch");
            assert!(patch.contains("+bee changed"), "{patch}");
            assert!(!patch.contains("untracked.txt"), "{patch}");

            d.app.open_export_working_patch_prompt(false);
            d.settle();
            let with_untracked = area.join("all.patch");
            export_to(&mut d, &with_untracked);
            d.click_label("Export Patch");
            d.run_until("the patch to be written", |app| {
                app.local_jobs_pending == 0 && with_untracked.exists()
            });
            let patch = fs::read_to_string(&with_untracked).expect("read the patch");
            assert!(patch.contains("b/untracked.txt"), "{patch}");
            assert_eq!(
                git_stdout(&repo, &["status", "--porcelain", "--untracked-files=all"]).trim(),
                "M dir/b.txt\n?? untracked.txt",
                "the export changed nothing"
            );

            // Of a file in Git LFS it has only the pointer, and says so.
            let oid = "1".repeat(64);
            let pointer = "version https://git-lfs.github.com/spec/v1";
            let pointer = format!("{pointer}\noid sha256:{oid}\nsize 12\n");
            fs::write(repo.join("art.psd"), pointer).expect("write");
            d.app.open_export_working_patch_prompt(false);
            d.settle();
            let with_pointer = area.join("pointer.patch");
            export_to(&mut d, &with_pointer);
            d.click_label("Export Patch");
            d.run_until("the pointer to be named", |app| {
                let said = app.status_message.as_ref().map(|(said, _)| said.as_str());
                let names = "only the Git LFS pointer of 'art.psd', not the content";
                app.local_jobs_pending == 0 && said.is_some_and(|said| said.contains(names))
            });
        }
    );
}

/// A stash applied in conflict has no operation to abort: the bar above the graph offers
/// *Undo Stash Apply…* (and the palette and the stash's menu), which asks first — *Keep changes*
/// changes nothing — then puts its files back as in HEAD, keeps the stash in the list and leaves
/// the change it never touched.
#[test]
fn e2e_a_stash_applied_in_conflict_is_undone_from_the_bar() {
    run_isolated!(
        "e2e_a_stash_applied_in_conflict_is_undone_from_the_bar",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
            fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("write");
            git(&repo, &["commit", "-qam", "clash"]);
            fs::write(repo.join("notes.txt"), "unrelated\n").expect("write");
            let mut d = Driver::open(&repo);
            assert!(
                crate::modals::command_palette::PaletteCommand::UndoStashApply
                    .unavailable(&d.app.palette_context())
                    .is_some(),
                "nothing applied yet"
            );

            d.app.run_git_action_async("Apply stash", |root| {
                ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
            });
            d.run_until("the apply to stop at its conflict", |app| {
                app.git_actions.is_empty()
                    && !app.is_refreshing
                    && app.undoable_stash_apply().is_some()
            });
            d.settle();
            assert!(has_unmerged_files(&repo), "git stopped at the conflict");
            assert_eq!(
                crate::modals::command_palette::PaletteCommand::UndoStashApply
                    .unavailable(&d.app.palette_context()),
                None
            );

            d.click_label("Undo Stash Apply…");
            d.settle();
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::UndoStashApplyConfirm(..))
            ));
            d.click_label("Keep changes");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert!(has_unmerged_files(&repo), "kept");

            // The palette's command asks the same question.
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::UndoStashApply,
            );
            d.settle();
            d.click_label("Undo Apply");
            d.run_until("the apply to be undone", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.conflict_files.is_empty())
            });
            d.settle();
            assert!(!has_unmerged_files(&repo));
            assert_eq!(
                git_stdout(&repo, &["status", "--porcelain"]),
                "?? notes.txt\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read"),
                "bee committed\n"
            );
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
            assert!(!d.has("Undo Stash Apply…"), "{:?}", d.visible_labels());
        }
    );
}

/// A file the stash applied cleanly and the user changed since is named in the question as
/// kept, stays as it is, and is named again once undone (review 2026-11-25, A5); the file in
/// conflict is listed as going back as in HEAD.
#[test]
fn e2e_undo_stash_apply_names_and_keeps_the_files_changed_since() {
    run_isolated!(
        "e2e_undo_stash_apply_names_and_keeps_the_files_changed_since",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nfrom the stash\n").expect("write");
            git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
            fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("write");
            git(&repo, &["commit", "-qam", "clash"]);
            fs::write(repo.join("notes.txt"), "unrelated\n").expect("write");
            let mut d = Driver::open(&repo);
            d.app.run_git_action_async("Apply stash", |root| {
                ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
            });
            d.run_until("the apply to stop at its conflict", |app| {
                app.git_actions.is_empty()
                    && !app.is_refreshing
                    && app.undoable_stash_apply().is_some()
            });
            fs::write(repo.join("a.txt"), "one\ntwo\nfrom the stash\nand mine\n").expect("write");

            d.click_label("Undo Stash Apply…");
            d.settle();
            let Some(PromptModal::UndoStashApplyConfirm(plan, _)) = &d.app.prompt_modal else {
                panic!("no question: {:?}", d.visible_labels());
            };
            assert_eq!(plan.restored, ["dir/b.txt"]);
            assert_eq!(plan.kept, ["a.txt"]);
            assert!(d.has("Back as in HEAD (1):"), "{:?}", d.visible_labels());
            assert!(
                d.has("Kept as they are (changed or staged since the apply) (1):"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                !d.visible_labels()
                    .iter()
                    .any(|l| l.contains("your other changes are kept"))
            );
            d.click_label("Undo Apply");
            d.run_until("the apply to be undone", jobs_and_their_refresh_done);
            assert!(!has_unmerged_files(&repo));
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).expect("read"),
                "one\ntwo\nfrom the stash\nand mine\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read"),
                "bee committed\n"
            );
            let status = status_text(&d.app);
            assert!(
                status.contains("'a.txt', changed since the apply, is kept"),
                "{status}"
            );
        }
    );
}

/// Once its conflicts are resolved, the stash applied is forgotten: *Undo Stash Apply* would
/// take back the resolution, and must not come back with later conflicts.
#[test]
fn e2e_a_stash_apply_resolved_is_no_longer_undone() {
    run_isolated!("e2e_a_stash_apply_resolved_is_no_longer_undone", |area| {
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
        let record = repo.join(".git/ctrlgit-stash-applied");
        assert!(record.is_file());

        fs::write(repo.join("dir/b.txt"), "resolved\n").expect("write");
        git(&repo, &["add", "dir/b.txt"]);
        d.app.refresh_state();
        d.run_until("the conflict to be resolved", |app| {
            !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.conflict_files.is_empty())
        });
        assert!(!record.exists(), "forgotten");
        assert!(d.app.undoable_stash_apply().is_none());
    });
}

/// Code review 2026-11-26, B17: a checkout through the autostash whose changes conflict on the
/// branch, with an older stash of the same message in the list (an earlier autostash never
/// dropped). The status names the new one by its id, and *Undo Stash Apply* takes back that one,
/// but the sidebar listed the two with the same words, in the row and in its tooltip: the row of
/// each shows the short id of its commit when another has its title.
#[test]
fn flowb_an_autostash_with_the_message_of_another_stash_is_told_apart() {
    run_isolated!(
        "flowb_an_autostash_with_the_message_of_another_stash_is_told_apart",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "--", "dir/b.txt"]);
            git(&repo, &["checkout", "-q", "-b", "other"]);
            fs::write(repo.join("a.txt"), "one\nTWO on other\n").unwrap();
            git(&repo, &["commit", "-qam", "other's a"]);
            git(&repo, &["checkout", "-q", "main"]);
            let message = "CtrlGit autostash before checking out 'other'";
            fs::write(repo.join("older.txt"), "older\n").unwrap();
            git(&repo, &["stash", "push", "-q", "-u", "-m", message]);
            let older = git_stdout(&repo, &["rev-parse", "--short", "stash@{0}"])
                .trim()
                .to_string();
            fs::write(repo.join("a.txt"), "one\ntwo mine\n").unwrap();
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.run_until("the repository", super::hooks::idle);
            d.app.checkout_branch("other");
            d.run_until("the checkout", |app| {
                jobs_and_their_refresh_done(app)
                    && app.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some("other")
                    && !status_text(app).is_empty()
            });
            d.settle_until_still();
            let status = status_text(&d.app);
            let autostash = git_stdout(&repo, &["rev-parse", "--short", "stash@{0}"])
                .trim()
                .to_string();
            assert!(
                status.contains(&format!("'{message}' ({autostash})")),
                "named by its id: {status}"
            );
            assert!(has_unmerged_files(&repo));
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 2);
            // The undo takes back the autostash, not the older one, and keeps both.
            d.click_label("Undo Stash Apply…");
            d.run_until("the question", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::UndoStashApplyConfirm(..))
                )
            });
            let Some(PromptModal::UndoStashApplyConfirm(plan, _)) = &d.app.prompt_modal else {
                unreachable!()
            };
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "stash@{0}"]).trim(),
                plan.stash,
                "the autostash, not the older one"
            );
            d.settle_until_still();
            d.click_label("Undo Apply");
            d.run_until("the undo", jobs_and_their_refresh_done);
            assert!(!has_unmerged_files(&repo));
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 2);
            d.settle_until_still();

            let rows: Vec<Rect> = d
                .widgets
                .iter()
                .filter(|w| w.label.starts_with("Stash stash@"))
                .map(|w| w.rect)
                .collect();
            assert_eq!(
                rows.len(),
                2,
                "both stashes listed: {:?}",
                d.visible_labels()
            );
            let row_texts = |row: Rect| -> Vec<String> {
                d.texts
                    .iter()
                    .filter(|t| row.contains(t.center))
                    .map(|t| t.text.clone())
                    .collect()
            };
            let (first, second) = (row_texts(rows[0]), row_texts(rows[1]));
            assert!(
                first.iter().any(|text| text == &autostash),
                "the new autostash's row shows no id ({autostash}): {first:?}"
            );
            assert!(
                second.iter().any(|text| text == &older),
                "the older one's row shows no id ({older}): {second:?}"
            );
            // And the tooltip of a row.
            hover(&mut d, rows[0].center());
            // egui shows a tooltip once the pointer rests for half a second.
            for _ in 0..45 {
                d.step(Vec::new());
            }
            assert!(
                d.texts
                    .iter()
                    .any(|t| t.text.starts_with(&format!("stash@{{0}} ({autostash}): "))),
                "the tooltip names the stash's id"
            );
        }
    );
}

/// Stashes `A`, `B`, `C`, `D` (A the newest, at `stash@{0}`), each with its own `a.txt`, and a
/// change in the tree.
fn four_stashes(area: &Path) -> PathBuf {
    let repo = fixture_repo(area);
    for name in ["D", "C", "B", "A"] {
        fs::write(repo.join("a.txt"), format!("work {name}\n")).unwrap();
        git(&repo, &["stash", "push", "-q", "-m", name]);
    }
    fs::write(repo.join("dir/c.txt"), "local\n").unwrap();
    repo
}

/// The messages' last words of the stashes listed, newest first: `"ABCD"`.
fn stashes_left(repo: &Path) -> String {
    git_stdout(repo, &["stash", "list", "--format=%s"])
        .lines()
        .map(|line| line.rsplit(' ').next().unwrap_or_default().to_string())
        .collect()
}

fn with_four_stashes(repo: &Path, count: usize) -> Driver {
    let mut d = Driver::open_with(repo, |app| app.sidebar_state.stashes_open = true);
    d.run_until("the stashes", |app| {
        !app.is_refreshing
            && app
                .repo_state
                .as_ref()
                .is_some_and(|r| r.stashes.len() == count)
    });
    d.settle();
    d
}

/// A stash pushed in a terminal while the question is open (B at `stash@{1}`): the stash the
/// question named is dropped, not the one now at its place (review of the 0.34, I3).
#[test]
fn stash_drop__e2e_the_stash_asked_about_is_dropped_after_a_push_from_a_terminal() {
    run_isolated!(
        "stash_drop__e2e_the_stash_asked_about_is_dropped_after_a_push_from_a_terminal",
        |area| {
            let repo = four_stashes(area);
            let mut d = with_four_stashes(&repo, 4);
            d.context_click_label("Stash stash@{1}");
            d.click_label("\u{E4A6} Drop Stash…");
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text.starts_with("Drop stash@{1} (On main: B)?")),
                "the question names the stash's message: {:?}",
                d.visible_labels()
            );
            fs::write(repo.join("a.txt"), "shell\n").unwrap();
            git(&repo, &["stash", "push", "-q", "-m", "S", "--", "a.txt"]);
            d.app.refresh_state();
            d.run_until("the new list", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.stashes.len() == 5)
            });
            d.settle();
            d.click_label("Drop Stash");
            d.run_until("the drop", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.stashes.len() == 4)
            });
            assert_eq!(stashes_left(&repo), "SACD", "B was asked about");
        }
    );
}

/// The menu of B (`stash@{1}`) open, A dropped in a terminal before the list is read again:
/// *Pop Stash* pops B, which moved to `stash@{0}`, not C, now at B's place (review of the 0.34,
/// I3: the same as a pop queued behind a drop).
#[test]
fn stash_pop__e2e_the_stash_clicked_is_popped_after_a_drop_elsewhere() {
    run_isolated!(
        "stash_pop__e2e_the_stash_clicked_is_popped_after_a_drop_elsewhere",
        |area| {
            let repo = four_stashes(area);
            let mut d = with_four_stashes(&repo, 4);
            d.context_click_label("Stash stash@{1}");
            assert!(d.has("On main: B"), "B's menu: {:?}", d.visible_labels());
            git(&repo, &["stash", "drop", "-q", "stash@{0}"]);
            d.click_label("\u{EE54} Pop Stash");
            d.run_until("the pop", |app| {
                jobs_and_their_refresh_done(app)
                    && app.git_actions.is_empty()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.stashes.len() == 2)
            });
            assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), "work B\n");
            assert_eq!(stashes_left(&repo), "CD");
        }
    );
}

/// Stashes picked together, then a stash pushed in a terminal: the picks stay on the stashes,
/// not on their places.
#[test]
fn stash_drop__e2e_stashes_picked_together_stay_picked_after_a_push_from_a_terminal() {
    run_isolated!(
        "stash_drop__e2e_stashes_picked_together_stay_picked_after_a_push_from_a_terminal",
        |area| {
            let repo = four_stashes(area);
            let mut d = with_four_stashes(&repo, 4);
            d.click_label("Stash stash@{0}");
            let second = d.target("Stash stash@{1}").unwrap();
            d.shift_click(second);
            fs::write(repo.join("a.txt"), "shell\n").unwrap();
            git(&repo, &["stash", "push", "-q", "-m", "S", "--", "a.txt"]);
            d.app.refresh_state();
            d.run_until("the new list", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.stashes.len() == 5)
            });
            d.settle();
            d.key(Key::Delete, Modifiers::NONE);
            d.settle();
            d.click_label("Drop Stashes");
            d.run_until("the drops", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.stashes.len() == 3)
            });
            assert_eq!(stashes_left(&repo), "SCD", "A and B were picked");
        }
    );
}

/// The palette's *Drop Stash* picker open, a stash pushed in a terminal and the list read
/// again: the stash picked (B, listed at `stash@{1}` when the picker opened) is the one asked
/// about and dropped, not the one now at that place (counter-review of the 0.34 phase 9b).
#[test]
fn stash_drop__e2e_the_palettes_pick_follows_the_stash_after_a_push_from_a_terminal() {
    run_isolated!(
        "stash_drop__e2e_the_palettes_pick_follows_the_stash_after_a_push_from_a_terminal",
        |area| {
            let repo = four_stashes(area);
            let mut d = with_four_stashes(&repo, 4);
            super::palette::palette_with(&mut d, "Git: Drop Stash");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            fs::write(repo.join("a.txt"), "shell\n").unwrap();
            git(&repo, &["stash", "push", "-q", "-m", "S", "--", "a.txt"]);
            d.app.refresh_state();
            d.run_until("the new list", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.stashes.len() == 5)
            });
            d.settle();
            // The second item, B.
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(
                d.texts.iter().any(|hit| hit.text.contains("(On main: B)?")),
                "the question names B: {:?}",
                d.visible_labels()
            );
            d.click_label("Drop Stash");
            d.run_until("the drop", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.stashes.len() == 4)
            });
            assert_eq!(stashes_left(&repo), "SACD", "B was picked");
        }
    );
}
