//! Working changes: staging, discarding, committing, the file lists.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

#[test]
fn e2e_multi_commit_selection_reads_files_in_the_background() {
    run_isolated!(
        "e2e_multi_commit_selection_reads_files_in_the_background",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            d.run_until("the history", |app| {
                app.repo_state.as_ref().is_some_and(|repo| {
                    repo.rows
                        .iter()
                        .filter(|row| row.hash != "WORKTREE")
                        .count()
                        >= 2
                })
            });
            let hashes: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .expect("repository state")
                .rows
                .iter()
                .filter(|row| row.hash != "WORKTREE")
                .map(|row| row.hash.clone())
                .collect();
            d.app.selected_hashes = hashes.iter().cloned().collect();
            d.app.update_commit_selection_details();
            assert!(
                d.app
                    .multi_commit_detail
                    .as_ref()
                    .is_some_and(|md| md.loading),
                "git diff must not run on the UI thread"
            );
            d.run_until("the files of the selection", |app| {
                app.multi_commit_detail
                    .as_ref()
                    .is_some_and(|md| !md.loading)
            });
            let md = d
                .app
                .multi_commit_detail
                .as_ref()
                .expect("multi-commit detail");
            assert_eq!(md.count, 2);
            assert!(md.pair, "two commits are compared with each other");
            let mut paths: Vec<&str> = md.files.iter().map(|f| f.path.as_str()).collect();
            paths.sort_unstable();
            // From the older commit itself: what it added is not a change.
            assert_eq!(paths, ["a.txt", "dir/c.txt"]);

            git(Path::new(&d.app.repo_root), &["commit", "-qam", "third"]);
            d.app.refresh_state();
            d.run_until("the third commit", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.rows.iter().any(|row| row.subject == "third"))
            });
            let hashes: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .rows
                .iter()
                .filter(|row| row.hash != "WORKTREE")
                .map(|row| row.hash.clone())
                .collect();
            assert_eq!(hashes.len(), 3);
            d.app.selected_hashes = hashes.into_iter().collect();
            d.app.update_commit_selection_details();
            d.run_until("the files of the selection", |app| {
                app.multi_commit_detail
                    .as_ref()
                    .is_some_and(|md| !md.loading)
            });
            let md = d
                .app
                .multi_commit_detail
                .as_ref()
                .expect("multi-commit detail");
            assert!(!md.pair);
            let mut paths: Vec<&str> = md.files.iter().map(|f| f.path.as_str()).collect();
            paths.sort_unstable();
            // The selection reaches the root commit: everything it added counts too.
            assert_eq!(paths, ["a.txt", "dir/b.txt", "dir/c.txt"]);
        },
    );
}

#[test]
fn e2e_changes_stage_all_then_unstage_all() {
    run_isolated!("e2e_changes_stage_all_then_unstage_all", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        assert_eq!(d.app.active_tab, AppTab::Graph);

        d.click_label("Stage all");
        d.run_until("the working-tree change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty() && r.working.unstaged.is_empty())
        });
        assert_eq!(
            git_stdout(&repo, &["diff", "--cached", "--name-only"]).trim(),
            "dir/b.txt"
        );

        d.click_label("Unstage all");
        d.run_until("the staged change to be unstaged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.is_empty() && !r.working.unstaged.is_empty())
        });
        assert_eq!(
            git_stdout(&repo, &["diff", "--cached", "--name-only"]).trim(),
            ""
        );
    });
}

/// The Changes tree is rebuilt when other files take the place of the listed ones in equal
/// number: in another repository, or in the same one.
#[test]
fn e2e_changes_tree_follows_the_files_not_their_count() {
    run_isolated!(
        "e2e_changes_tree_follows_the_files_not_their_count",
        |area| {
            let repo = fixture_repo(area);
            let other = area.join("other");
            fs::create_dir_all(&other).expect("create second repository");
            git(&other, &["init", "-q", "-b", "main"]);
            git(&other, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&other, &["config", "user.email", "ui-e2e@example.invalid"]);
            fs::write(other.join("o.txt"), "other\n").expect("write o.txt");
            git(&other, &["add", "-A"]);
            git(&other, &["commit", "-qm", "other base"]);
            fs::write(other.join("o.txt"), "other changed\n").expect("edit o.txt");
            let other = canonical_path(&other).expect("canonicalize second repository");

            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("the first repository to load", |app| !app.is_refreshing);
            d.settle();
            assert!(d.app.inspector_state.tree_mode);
            assert!(d.has("b.txt"), "{:?}", d.visible_labels());

            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the second repository's change", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working
                        .unstaged
                        .iter()
                        .map(|f| f.path.as_str())
                        .eq(["o.txt"])
                })
            });
            d.settle();
            assert!(d.has("o.txt"), "{:?}", d.visible_labels());
            assert!(!d.has("b.txt"), "{:?}", d.visible_labels());

            fs::write(other.join("o.txt"), "other\n").expect("revert o.txt");
            fs::write(other.join("p.txt"), "pee\n").expect("write p.txt");
            d.app.refresh_incremental();
            d.run_until("the new change to replace the old one", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working
                        .unstaged
                        .iter()
                        .map(|f| f.path.as_str())
                        .eq(["p.txt"])
                })
            });
            d.settle();
            assert!(d.has("p.txt"), "{:?}", d.visible_labels());
            assert!(!d.has("o.txt"), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn e2e_changes_commit_staged_file() {
    run_isolated!("e2e_changes_commit_staged_file", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.click_label("Stage all");
        d.run_until("the working-tree change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
        });

        d.click_label(&crate::inspector::commit_message_hint());
        d.type_text("Update dir/b.txt from E2E");
        d.click_label("Commit changes to 1 file");
        d.run_until("the commit to be created", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.is_empty() && r.working.unstaged.is_empty())
        });

        assert_eq!(
            git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
            "Update dir/b.txt from E2E"
        );
        assert_eq!(git_stdout(&repo, &["status", "--porcelain"]).trim(), "");
    });
}

#[test]
fn e2e_commit_box_controls_signoff_and_gpg_toggles() {
    run_isolated!("e2e_commit_box_controls_signoff_and_gpg_toggles", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.click_label("Stage all");
        d.run_until("the working-tree change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
        });

        // Verify the checkboxes exist in the Commit Box
        assert!(d.has("Sign-off"));
        assert!(d.has("Sign"));

        // Enable sign-off
        d.app.inspector_state.signoff = true;
        d.settle();

        d.click_label(&crate::inspector::commit_message_hint());
        d.type_text("feat: signed off commit");
        d.click_label("Commit changes to 1 file");
        d.run_until("the commit to be created", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.is_empty() && r.working.unstaged.is_empty())
        });

        let full_msg = git_stdout(&repo, &["log", "-1", "--format=%B"]);
        assert!(full_msg.contains("feat: signed off commit"));
        assert!(full_msg.contains("Signed-off-by:"));
        assert!(
            d.app.inspector_state.signoff,
            "sign-off setting remains active"
        );
    });
}

#[test]
fn e2e_a_refused_commit_keeps_its_message() {
    run_isolated!("e2e_a_refused_commit_keeps_its_message", |area| {
        // The message box empties on click; a commit-msg hook that rejects the commit used to
        // lose what was typed.
        let repo = fixture_repo(area);
        let hook = repo.join(".git/hooks/commit-msg");
        fs::write(
            &hook,
            "#!/bin/sh\necho 'subject must reference a ticket' >&2\nexit 1\n",
        )
        .expect("write hook");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&hook, fs::Permissions::from_mode(0o755))
                .expect("make hook executable");
        }
        let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
        let mut d = Driver::open_trusted(&repo);
        d.click_label("Changes");
        d.click_label("Stage all");
        d.run_until("the change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
        });
        d.click_label(&crate::inspector::commit_message_hint());
        d.type_text("Update b");
        d.click_label("Commit changes to 1 file");
        d.run_until("the commit to be refused", |app| {
            app.local_jobs_pending == 0 && !app.inspector_state.commit_message.is_empty()
        });
        assert_eq!(d.app.inspector_state.commit_message, "Update b");
        assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head);
    });
}

/// *Discard* of the Unstaged list throws away what that list shows, after asking, and keeps
/// what is staged, as `git restore --worktree` does (git-semantics, Discard).
#[test]
fn e2e_changes_discard_restores_the_working_tree() {
    run_isolated!("e2e_changes_discard_restores_the_working_tree", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("a.txt"), "one\ntwo\nstaged\n").expect("edit a.txt");
        git(&repo, &["add", "a.txt"]);
        fs::write(repo.join("a.txt"), "one\ntwo\nstaged\nunstaged\n").expect("edit a.txt");
        let mut d = Driver::open(&repo);
        d.click_label("Changes");

        d.click_discard_all();
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::DestructiveConfirm {
                action: DestructiveAction::DiscardUnstaged(_),
                ..
            })
        ));
        d.click_label("Discard unstaged changes");
        d.run_until("the unstaged changes to be discarded", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.is_empty())
        });
        assert_eq!(
            fs::read_to_string(repo.join("dir/b.txt")).expect("read restored file"),
            "bee\n"
        );
        assert_eq!(
            fs::read_to_string(repo.join("a.txt")).expect("read a.txt"),
            "one\ntwo\nstaged\n"
        );
        assert_eq!(staged_names(&repo), "a.txt", "what is staged stays");
        assert_eq!(git_stdout(&repo, &["show", ":a.txt"]), "one\ntwo\nstaged\n");
    });
}

#[test]
fn e2e_discard_all_is_cancelled_by_default_and_keeps_changes() {
    run_isolated!(
        "e2e_discard_all_is_cancelled_by_default_and_keeps_changes",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");

            d.click_discard_all();
            d.click_label("Cancel");
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read unchanged file"),
                "bee changed\n"
            );
            assert!(d.app.repo_state.as_ref().is_some_and(|r| r.changes > 0));
        },
    );
}

#[test]
fn e2e_discard_all_deletes_untracked_files_after_confirmation() {
    run_isolated!(
        "e2e_discard_all_deletes_untracked_files_after_confirmation",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("scratch.txt"), "temporary\n").expect("write untracked file");
            let mut d = Driver::open(&repo);
            d.click_label("Changes");

            d.click_discard_all();
            d.click_label("Discard unstaged changes");
            d.run_until("the untracked file to be removed", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert!(!repo.join("scratch.txt").exists());
        },
    );
}

#[test]
fn e2e_discard_one_file_from_its_context_menu_after_confirmation() {
    run_isolated!(
        "e2e_discard_one_file_from_its_context_menu_after_confirmation",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");

            d.context_click_label("b.txt");
            d.click_label("Discard Changes...");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::DiscardFiles(_),
                    ..
                })
            ));
            d.click_label("Discard changes");
            d.run_until("the file to be restored", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read restored file"),
                "bee\n"
            );
        },
    );
}

#[test]
fn e2e_changed_files_collapse_and_expand_all_folders() {
    run_isolated!(
        "e2e_changed_files_collapse_and_expand_all_folders",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            // The working changes: dir/b.txt is edited.
            d.click_label("Changes");
            d.run_until("the edit of dir/b.txt", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.unstaged.is_empty())
            });
            d.settle();
            assert!(d.has("b.txt"), "labels: {:?}", d.visible_labels());
            d.click_label("Collapse All Folders");
            d.settle();
            assert!(d.has("dir"));
            assert!(
                !d.has("b.txt"),
                "its folder is closed: {:?}",
                d.visible_labels()
            );
            d.click_label("Expand All Folders");
            d.settle();
            assert!(d.has("b.txt"));

            // A commit of only files at the top: nothing to collapse, so no button.
            let second = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            fs::write(repo.join("top.txt"), "top\n").expect("write top.txt");
            git(&repo, &["add", "top.txt"]);
            git(&repo, &["commit", "-qm", "top only"]);
            d.app.refresh_state();
            let top_only = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            d.run_until("the new commit", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.iter().any(|row| row.hash == top_only))
            });
            d.app.select_commit(top_only.clone());
            d.run_until("the top-only commit", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.hash == top_only)
            });
            d.settle();
            assert!(d.has("top.txt"), "labels: {:?}", d.visible_labels());
            assert!(!d.has("Collapse All Folders") && !d.has("Expand All Folders"));

            // A commit's changed files: a.txt and dir/c.txt.
            let head = second;
            d.app.select_commit(head.clone());
            d.run_until("the commit detail to load", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|detail| detail.hash == head)
            });
            d.settle();
            assert!(d.has("c.txt"), "labels: {:?}", d.visible_labels());
            d.click_label("Collapse All Folders");
            d.settle();
            assert!(d.has("dir") && d.has("a.txt"));
            assert!(
                !d.has("c.txt"),
                "its folder is closed: {:?}",
                d.visible_labels()
            );

            // Opening the folder by hand leaves the others closed by default.
            d.click_label("dir");
            d.settle();
            assert!(d.has("c.txt"));
            assert!(d.has("Expand All Folders"));

            // No folders in the flat list, so no button.
            d.click_label("Path View");
            d.settle();
            assert!(!d.has("Expand All Folders") && !d.has("Collapse All Folders"));
        },
    );
}

#[test]
fn e2e_discard_from_the_unstaged_list_keeps_what_is_staged() {
    run_isolated!(
        "e2e_discard_from_the_unstaged_list_keeps_what_is_staged",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("dir/b.txt"), "bee staged\n").expect("edit b.txt");
            git(&repo, &["add", "dir/b.txt"]);
            fs::write(repo.join("dir/b.txt"), "bee staged\nnot staged\n")
                .expect("edit b.txt again");
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("b.txt in both lists", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty() && !r.working.unstaged.is_empty())
            });
            d.settle();

            // b.txt is listed twice; the unstaged row's menu is the one with Discard.
            let rows: Vec<Pos2> = d
                .texts
                .iter()
                .filter(|hit| hit.text == "b.txt" && hit.clip.contains(hit.center))
                .map(|hit| hit.center)
                .collect();
            assert_eq!(
                rows.len(),
                2,
                "b.txt is staged and unstaged: {:?}",
                d.visible_labels()
            );
            let mut opened = false;
            for row in rows {
                d.click_with(row, PointerButton::Secondary);
                if d.has("Discard Changes...") {
                    opened = true;
                    break;
                }
                d.key(Key::Escape, Modifiers::NONE);
            }
            assert!(opened, "the unstaged row offers Discard");
            d.click_label("Discard Changes...");
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text.contains("Their staged changes are kept")),
                "the confirmation says what stays"
            );
            d.click_label("Discard changes");
            d.run_until("the unstaged change to be discarded", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.is_empty())
            });
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read"),
                "bee staged\n"
            );
            assert_eq!(git_stdout(&repo, &["show", ":dir/b.txt"]), "bee staged\n");
        },
    );
}

#[test]
fn e2e_ctrl_enter_in_a_dialog_does_not_commit_the_message_being_written() {
    run_isolated!(
        "e2e_ctrl_enter_in_a_dialog_does_not_commit_the_message_being_written",
        |area| {
            // The tag dialog creates its tag with Ctrl+Enter; the commit box took the same key
            // and committed the half-written message (docs/reviews/CODE_REVIEW_2026-11.md, 5.2).
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.click_label("Stage all");
            d.run_until("the change to be staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.staged.is_empty())
            });
            d.click_label(&crate::inspector::commit_message_hint());
            d.type_text("half written");
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
            d.context_click_label("base");
            d.click_label("\u{E478} Create Tag Here…");
            d.type_text("v1");
            d.key(Key::Enter, Modifiers::COMMAND);
            d.run_until("the tag", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.tags.iter().any(|t| t.name == "v1"))
                    && app.local_jobs_pending == 0
            });
            d.settle_until_still();
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head);
            assert_eq!(d.app.inspector_state.commit_message, "half written");

            // From the message itself Ctrl+Enter still commits.
            // The summary is the upper of the two message fields in the inspector.
            let summary = d
                .inputs
                .iter()
                .filter(|field| field.left() > VIEWPORT.x / 2.0)
                .min_by(|a, b| a.top().total_cmp(&b.top()))
                .map(|field| field.right_center() - vec2(8.0, 0.0))
                .expect("the summary field");
            d.click(summary);
            assert!(
                d.ctx.egui_wants_keyboard_input(),
                "the summary has the keyboard"
            );
            d.type_text(" message");
            d.key(Key::Enter, Modifiers::COMMAND);
            d.run_until("the commit", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.is_empty())
                    && app.local_jobs_pending == 0
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%s"]).trim(),
                "half written message"
            );
        },
    );
}

#[test]
fn e2e_ctrl_z_outside_text_fields_still_undoes_the_last_commit() {
    run_isolated!(
        "e2e_ctrl_z_outside_text_fields_still_undoes_the_last_commit",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.key(Key::Z, Modifiers::COMMAND);
            d.run_until("the undo", |app| {
                app.local_jobs_pending == 0 && app.redo_available
            });
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]).trim(), base);
        },
    );
}

#[test]
fn e2e_tools_live_in_the_action_bar_and_the_commit_header_does_not_overlap() {
    run_isolated!(
        "e2e_tools_live_in_the_action_bar_and_the_commit_header_does_not_overlap",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open_with(&repo, |app| app.config.inspector_width = 260.0);

            for label in ["Folder", "Search", "Open in Terminal"] {
                let in_bar = d
                    .widget_matches(label)
                    .iter()
                    .filter(|w| w.center.y < 120.0)
                    .count();
                assert_eq!(in_bar, 1, "one `{label}` at the top, in the action bar");
            }
            use crate::keys::Shortcut;
            for gone in [
                "Open System Terminal in repository root".to_string(),
                Shortcut::Find.hint("Find in Graph"),
                Shortcut::Refresh.hint("Reload the repository"),
            ] {
                assert!(
                    d.widget_matches(&gone).is_empty(),
                    "`{gone}` is no longer a top-bar icon"
                );
            }
            // Settings is a gear in the title bar, beside the panel toggles, not a tool of the
            // action bar.
            let settings = Shortcut::Settings.hint("Settings");
            let gears = d.widget_matches(&settings);
            let sidebar = d
                .target(&Shortcut::ToggleSidebar.hint("Hide Left Sidebar"))
                .expect("Left sidebar toggle");
            assert!(
                matches!(gears.as_slice(), [gear] if (gear.center.y - sidebar.y).abs() < 2.0),
                "one Settings gear, in the title bar: {:?}",
                gears.iter().map(|w| w.center).collect::<Vec<_>>()
            );
            d.click_label("Search");
            assert!(d.app.graph_search_open);
            assert!(
                d.has("Close search (Esc)"),
                "the search field opens in the action bar"
            );
            d.click_label("Close search (Esc)");

            // An older commit of the branch shows Reword and its hash next to the title.
            d.click_label("base");
            d.run_until("the commit details", |app| app.commit_detail.is_some());
            d.settle();
            let reword = d
                .target("Reword")
                .or_else(|| d.target("Edit commit message"))
                .expect("reword button");
            let title = d
                .texts
                .iter()
                .find(|hit| {
                    hit.text.starts_with("Commit")
                        && hit.center.y < reword.y + 10.0
                        && hit.center.x > 1000.0
                })
                .map(|hit| hit.rect)
                .expect("commit title");
            // The title ends before the buttons start (Reword is ~70px wide around its centre).
            assert!(
                title.max.x < reword.x - 30.0,
                "title {title:?} runs into the Reword button at {reword:?}"
            );
        },
    );
}

#[test]
fn e2e_a_long_commit_message_scrolls_in_an_area_the_user_resizes() {
    run_isolated!(
        "e2e_a_long_commit_message_scrolls_in_an_area_the_user_resizes",
        |area| {
            let repo = fixture_repo(area);
            let long: String = (1..=60)
                .map(|i| format!("line {i} of a long description\n"))
                .collect();
            git(
                &repo,
                &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "short one",
                    "-m",
                    "just two\nlines",
                ],
            );
            git(
                &repo,
                &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "long one",
                    "-m",
                    &long,
                ],
            );
            let mut d = Driver::open(&repo);
            let default_height = ctrlgit_core::config::default_commit_message_height();

            // The handle sits right below the message, wherever its scroll area ends.
            // A background refresh can request the details again; the inspector shows a spinner
            // until they are back, so wait for no request in flight, not only for the details.
            d.run_until("the repository to load", |app| !app.is_refreshing);
            let handle_below = |d: &mut Driver, subject: &str| {
                d.click_label(subject);
                d.run_until("the commit details", |app| {
                    app.commit_detail
                        .as_ref()
                        .is_some_and(|c| c.subject == subject)
                        && app.commit_detail_loading.is_none()
                        && !app.is_refreshing
                });
                d.settle();
                let title = d
                    .texts
                    .iter()
                    .find(|hit| hit.text == subject && hit.center.x > 1000.0)
                    .unwrap_or_else(|| {
                        panic!(
                            "title `{subject}` in the inspector: {:?}",
                            d.visible_labels()
                        )
                    })
                    .rect;
                d.target("Resize commit message").expect("message handle").y - title.max.y
            };

            // A short message takes only the room it needs.
            let short_gap = handle_below(&mut d, "short one");
            assert!(short_gap < 60.0, "two lines take {short_gap}px");

            // A long one stops at the chosen height and scrolls.
            let long_gap = handle_below(&mut d, "long one");
            assert!(
                (long_gap - default_height).abs() < 30.0,
                "60 lines are cut at {default_height}px, not {long_gap}px"
            );

            // Dragging the handle down shows more, and the height is saved.
            let handle = d.target("Resize commit message").unwrap();
            d.drag(handle, handle + vec2(0.0, 150.0));
            let grown = d.app.config.commit_message_height;
            assert!(
                (grown - (default_height + 150.0)).abs() < 20.0,
                "dragged to {grown}px"
            );
            assert!(handle_below(&mut d, "long one") > long_gap + 120.0);
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(saved.commit_message_height, grown, "the height is saved");

            // Double-click restores the default. Frames are 1/60 s apart here, so wait out egui's
            // triple-click window after the click on the commit, or this counts as a third click.
            for _ in 0..60 {
                d.step(Vec::new());
            }
            let handle = d.target("Resize commit message").unwrap();
            d.double_click(handle);
            assert_eq!(d.app.config.commit_message_height, default_height);
        },
    );
}

/// Lists of thousands of changed files drew, or stepped over one by one, every row each frame
/// (13 ms with 50 000 files as a tree). A frame now draws the rows in view, flat or as a tree,
/// in the working changes and in a commit, and the file stepped to with the arrow keys still
/// comes into view wherever it is.
#[test]
fn e2e_thousands_of_changed_files_draw_only_the_rows_in_view() {
    run_isolated!(
        "e2e_thousands_of_changed_files_draw_only_the_rows_in_view",
        |area| {
            let repo = fixture_repo(area);
            let path = |i: usize| format!("many/d{:02}/f{i:04}.txt", i / 100);
            for i in 0..3_000 {
                let file = repo.join(path(i));
                fs::create_dir_all(file.parent().unwrap()).expect("create folder");
                fs::write(&file, "x\n").expect("write file");
            }
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "many files"]);
            for i in 0..3_000 {
                fs::write(repo.join(path(i)), "y\n").expect("edit file");
            }
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let mut d = Driver::open(&repo);
            d.run_until("the changes", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.len() == 3_000)
            });
            let rows = |d: &Driver| {
                d.texts
                    .iter()
                    .filter(|hit| {
                        hit.text.contains("f0")
                            || hit.text.contains("f1")
                            || hit.text.contains("f2")
                    })
                    .count()
            };
            for tree in [false, true] {
                d.app.config.files_tree_view = tree;
                d.app.inspector_state.tree_mode = tree;

                open_working_changes(&mut d.app);
                // Past the moment after a change in which a tree is drawn whole.
                for _ in 0..30 {
                    d.step(Vec::new());
                }
                let drawn = rows(&d);
                assert!(
                    (5..120).contains(&drawn),
                    "working changes (tree: {tree}): {drawn} rows drawn of 3 000"
                );
                if tree {
                    // Folders out of view are passed over whole, not drawn (all 30 were).
                    let folders = d
                        .texts
                        .iter()
                        .filter(|hit| hit.text.len() == 3 && hit.text.starts_with('d'))
                        .count();
                    assert!(folders < 10, "{folders} folders of 30 drawn");
                }
                d.app.step_inspector_file(false);
                d.settle();
                let last = d
                    .app
                    .inspector_state
                    .selected_file
                    .clone()
                    .expect("a file is stepped to");
                let name = last.path.rsplit('/').next().unwrap().to_string();
                d.run_until("the file stepped to in view", |app| {
                    !app.inspector_state.scroll_to_selected
                });
                d.settle();
                assert!(
                    d.texts.iter().any(|hit| hit.text.contains(&name)),
                    "{name} is brought into view (tree: {tree})"
                );

                d.app.select_commit(head.clone());
                d.run_until("the commit of 3 000 files", |app| {
                    app.commit_detail.as_ref().is_some_and(|c| c.hash == head)
                });
                for _ in 0..30 {
                    d.step(Vec::new());
                }
                let drawn = rows(&d);
                assert!(
                    (5..120).contains(&drawn),
                    "commit files (tree: {tree}): {drawn} rows drawn of 3 000"
                );
            }

            // The sidebar's Files tab with every folder open.
            d.app.sidebar_state.tab = crate::sidebar::SidebarTab::Explorer;
            d.run_until("the files", |app| {
                app.sidebar_state.files_loaded && app.sidebar_state.cached_tree.is_some()
            });
            let all = crate::inspector::file_tree::TreeNode::collect_all_folder_paths(
                d.app.sidebar_state.cached_tree.as_ref().unwrap(),
            );
            d.app.sidebar_state.expanded_folders = all.into_iter().collect();
            for _ in 0..5 {
                d.step(Vec::new());
            }
            let folders = d
                .texts
                .iter()
                .filter(|hit| hit.text.len() == 3 && hit.text.starts_with('d'))
                .count();
            assert!(folders < 10, "Files tab: {folders} folders of 30 drawn");
            assert!(d.has("f0000.txt"), "the first files are drawn");
        },
    );
}

#[test]
fn e2e_an_edited_operation_message_survives_a_visit_to_another_repository() {
    run_isolated!(
        "e2e_an_edited_operation_message_survives_a_visit_to_another_repository",
        |area| {
            let (first, second) = two_merge_conflict_repos(area);
            let mut d = Driver::open(&first);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.app.inspector_state.operation_summary = "My own merge message".into();
            d.app.open_repository(second.to_string_lossy().into_owned());
            assert!(
                d.app.prompt_modal.is_none(),
                "the message is kept, not lost: no question"
            );
            d.run_until("the second repository", |app| {
                app.repo_root == second.to_string_lossy() && in_merge_with_conflicts(app)
            });
            d.settle();
            assert_eq!(
                d.app.inspector_state.operation_summary,
                "Merge branch 'incoming'"
            );

            d.app.open_repository(first.to_string_lossy().into_owned());
            d.run_until("the first repository", |app| {
                app.repo_root == first.to_string_lossy() && in_merge_with_conflicts(app)
            });
            d.settle();
            assert_eq!(
                d.app.inspector_state.operation_summary,
                "My own merge message"
            );
        },
    );
}

/// Committing every change removes the working-tree row: the new commit is selected.
#[test]
fn e2e_committing_everything_selects_the_new_commit() {
    run_isolated!("e2e_committing_everything_selects_the_new_commit", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.click_label("Stage all");
        d.run_until("the change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
        });
        d.click_label(&crate::inspector::commit_message_hint());
        d.type_text("Everything");
        // Read before the click: the click draws a few frames, and on a fast or loaded machine
        // the commit and its refresh land inside it (the macOS runner, 17/12/2026).
        let before = d.app.repo_state.as_ref().and_then(|r| r.head.clone());
        d.click_label("Commit changes to 1 file");
        d.run_until("the new commit to be read", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.head != before && r.changes == 0)
        });
        let head = super::rewrite::rev(&repo, "HEAD");
        assert!(
            d.app.selected_hashes.contains(&head),
            "the selection: {:?}, HEAD {head}",
            d.app.selected_hashes
        );
        assert!(!d.app.selected_hashes.contains("WORKTREE"));
        assert_eq!(d.app.selected_hashes.len(), 1);
    });
}

/// A read of the working tree that lands in the middle of the commit, with the changes gone and
/// `HEAD` not moved yet, does not lose the selection: the new commit is selected at the end.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn commit_create__a_refresh_in_the_middle_still_selects_the_new_commit() {
    run_isolated!(
        "commit_create__a_refresh_in_the_middle_still_selects_the_new_commit",
        |area| {
            a_read_in_the_middle_of_a_commit(area, |_| {
                let snapshot = ctrlgit_core::repo::WorkingSnapshot {
                    changes_set_aside: false,
                    working: Default::default(),
                    changes: 0,
                    conflict_files: Vec::new(),
                    operation: None,
                    operation_detail: None,
                    stash_applied: None,
                    submodules: None,
                    worktrees: None,
                    unread: Vec::new(),
                };
                ctrlgit_core::repo::RefreshOutcome::Working(snapshot)
            });
        }
    );
}

/// The same with a complete read: it selected the commit before, and stayed there.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn commit_create__a_complete_read_in_the_middle_still_selects_the_new_commit() {
    run_isolated!(
        "commit_create__a_complete_read_in_the_middle_still_selects_the_new_commit",
        |area| {
            a_read_in_the_middle_of_a_commit(area, |app| {
                let mut state = app.repo_state.clone().expect("the repository");
                state.working = Default::default();
                state.changes = 0;
                ctrlgit_core::repo::RefreshOutcome::Full(Box::new(state))
            });
        }
    );
}

/// Commits with a hook that waits, and applies `outcome` meanwhile: a read that landed between
/// git's write of the index and of the branch.
fn a_read_in_the_middle_of_a_commit(
    area: &Path,
    outcome: impl FnOnce(&CtrlGitApp) -> ctrlgit_core::repo::RefreshOutcome,
) {
    let repo = fixture_repo(area);
    let go = area.join("go");
    super::hooks::hook(
        &repo,
        "pre-commit",
        &format!(
            "i=0; while [ ! -e '{}' ] && [ $i -lt 300 ]; do sleep 0.1; i=$((i+1)); done",
            go.to_str().expect("UTF-8 path").replace('\\', "/")
        ),
    );
    let mut d = super::hooks::open(&repo);
    d.click_label("Changes");
    d.click_label("Stage all");
    d.run_until("the change to be staged", |app| {
        super::hooks::idle(app)
            && app
                .repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
    });
    d.click_label(&crate::inspector::commit_message_hint());
    d.type_text("Everything");
    d.click_label("Commit changes to 1 file");
    assert!(d.app.local_jobs_pending > 0, "the hook holds the commit");
    let outcome = outcome(&d.app);
    let cursor = d.app.refresh_cursor.clone().expect("a cursor");
    d.app
        .refresh_tx
        .send((
            d.app.refresh_epoch,
            d.app.repo_root.clone(),
            Some((outcome, cursor)),
            false,
            Default::default(),
        ))
        .expect("send the read");
    d.settle();
    assert_eq!(d.app.repo_state.as_ref().map(|r| r.changes), Some(0));
    assert!(d.app.local_jobs_pending > 0, "the commit still runs");
    fs::write(&go, "").expect("let the commit go on");
    d.run_until("the commit", super::hooks::idle);
    d.settle();
    assert_eq!(
        d.app.selected_hashes,
        HashSet::from([super::rewrite::rev(&repo, "HEAD")])
    );
    assert!(!d.app.follow_from.had_changes);
}

/// A file changed in both sections is selected in one: selecting files among the unstaged
/// changes offers to stage them, and nothing to unstage.
#[test]
fn e2e_changes_selection_belongs_to_one_section() {
    run_isolated!("e2e_changes_selection_belongs_to_one_section", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("a.txt"), "one\ntwo\nstaged\n").expect("edit a.txt");
        git(&repo, &["add", "-A"]);
        fs::write(repo.join("a.txt"), "one\ntwo\nstaged\nunstaged\n").expect("edit a.txt again");
        fs::write(repo.join("dir/b.txt"), "bee changed again\n").expect("edit dir/b.txt again");
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.run_until("both sections", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.len() == 2 && r.working.unstaged.len() == 2)
        });
        // A selection's buttons say what they do in words, or with a sign where the header is
        // too narrow for the words (their labels are measured).
        let stage = |d: &Driver| d.has("Stage (2)") || d.has("+ (2)");
        let unstage = |d: &Driver| d.has("Unstage (2)") || d.has("Sel (2)");
        d.app.inspector_state.selected_files = ["a.txt", "dir/b.txt"].map(String::from).into();
        d.settle();
        assert!(stage(&d), "{:?}", d.visible_labels());
        assert!(!unstage(&d), "the staged section has nothing selected");

        d.app.inspector_state.clear_file_selection();
        d.app.inspector_state.selected_staged_files =
            ["a.txt", "dir/b.txt"].map(String::from).into();
        d.settle();
        assert!(unstage(&d), "{:?}", d.visible_labels());
        assert!(!stage(&d));
    });
}

/// Unstaging a staged rename puts the old file back in the index too.
#[test]
fn e2e_unstaging_a_rename_unstages_both_names() {
    run_isolated!("e2e_unstaging_a_rename_unstages_both_names", |area| {
        let repo = fixture_repo(area);
        git(&repo, &["stash", "push", "-q"]);
        git(&repo, &["mv", "a.txt", "renamed.txt"]);
        let mut d = Driver::open_with(&repo, |app| app.config.files_tree_view = false);
        d.click_label("Changes");
        d.run_until("the staged rename", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.iter().any(|f| f.old_path.is_some()))
        });
        d.settle();
        d.context_click_label("a.txt → renamed.txt");
        d.click_label("Unstage File");
        d.run_until("the rename to be unstaged", |app| {
            app.local_jobs_pending == 0
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.is_empty())
        });
        assert!(
            git_stdout(&repo, &["diff", "--cached", "--name-only"])
                .trim()
                .is_empty()
        );
    });
}

/// A long path in the path view keeps the file's name whole, right after what fits of its folders.
#[test]
fn e2e_path_view_keeps_the_file_name_of_a_long_path_whole() {
    run_isolated!(
        "e2e_path_view_keeps_the_file_name_of_a_long_path_whole",
        |area| {
            let repo = fixture_repo(area);
            let folders = "packages/a-rather-long-folder-name/another-rather-long-folder-name/one-more-for-good-measure/src";
            fs::create_dir_all(repo.join(folders)).expect("create folders");
            fs::write(repo.join(folders).join("the_file.rs"), "x\n").expect("write the file");
            git(&repo, &["add", "-A"]);
            let mut d = Driver::open_with(&repo, |app| app.config.files_tree_view = false);
            d.click_label("Changes");
            d.settle();

            let name = d
                .texts
                .iter()
                .find(|hit| hit.text == "the_file.rs")
                .expect("the name, whole")
                .clone();
            let cut = d
                .texts
                .iter()
                .find(|hit| hit.text == folders)
                .expect("what fits of the folders");
            assert!(
                cut.rows[0] < folders.chars().count(),
                "the folders are shortened: {:?}",
                cut.rows
            );
            assert!(cut.rect.right() < name.rect.left(), "the name follows them");
            assert!(
                name.rect.right() <= name.clip.right(),
                "the name is not cut by the panel"
            );
            assert!(
                d.has(&format!("{folders}/the_file.rs")),
                "the row is named by its whole path"
            );

            d.key(Key::J, Modifiers::CTRL);
            d.settle();
            d.key(Key::J, Modifiers::CTRL);
            d.settle();
            // Short paths are left alone: folders and name, whole.
            let short = d
                .texts
                .iter()
                .find(|hit| hit.text == "dir/")
                .expect("the folder of a short path");
            assert_eq!(short.rows, ["dir/".len()]);
        },
    );
}

/// The graph and the sidebar put what a message says first and the rest after it; a stash has no
/// label of its own, and the commit being written shows on the WIP row once it has a title.
#[test]
fn e2e_lists_show_the_title_and_the_rest_of_the_message_after_it() {
    run_isolated!(
        "e2e_lists_show_the_title_and_the_rest_of_the_message_after_it",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "my named stash"]);
            git(
                &repo,
                &[
                    "commit",
                    "-q",
                    "--allow-empty",
                    "-m",
                    "A title",
                    "-m",
                    "why it was done,\nin two lines",
                    "-m",
                    "Signed-off-by: Someone <someone@example.invalid>",
                ],
            );
            git(
                &repo,
                &["commit", "-q", "--allow-empty", "-m", "Only a title"],
            );
            fs::write(repo.join("a.txt"), "edited\n").expect("edit a.txt");
            let branch = git_stdout(&repo, &["branch", "--show-current"])
                .trim()
                .to_string();

            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.stashes_open = true);
            d.settle();
            let text = |d: &Driver, label: &str| {
                d.texts
                    .iter()
                    .find(|hit| hit.text == label)
                    .unwrap_or_else(|| panic!("`{label}` is drawn"))
                    .clone()
            };

            let (title, tail) = (
                text(&d, "A title"),
                text(&d, "why it was done, in two lines"),
            );
            assert_eq!(title.center.y, tail.center.y);
            assert!(title.rect.right() < tail.rect.left());

            // The sidebar's row and the graph's.
            assert_eq!(
                d.texts
                    .iter()
                    .filter(|hit| hit.text == "my named stash")
                    .count(),
                2
            );
            assert_eq!(
                d.texts
                    .iter()
                    .filter(|hit| hit.text == format!("On {branch}"))
                    .count(),
                2
            );
            assert!(!d.has("Stash label stash@{0}"));

            assert!(d.has_text_starting_with("// WIP"));
            d.app.inspector_state.commit_message = "Draft title".to_string();
            d.app.inspector_state.commit_description = "Draft why\nand more".to_string();
            d.settle();
            let tail = text(&d, "Draft why and more");
            assert!(
                d.texts
                    .iter()
                    .any(|hit| hit.text == "Draft title" && hit.center.y == tail.center.y),
                "on the WIP row"
            );
            assert!(!d.has_text_starting_with("// WIP"));
        },
    );
}

/// The Files tree's folder menu closes and opens the folder.
#[test]
fn e2e_files_folder_menu_expands_and_collapses_it() {
    run_isolated!("e2e_files_folder_menu_expands_and_collapses_it", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Files");
        d.run_until("the repository files", |app| {
            app.sidebar_state.files_loaded && app.sidebar_state.cached_tree.is_some()
        });
        d.settle();
        // The inspector lists a `dir` folder too: the sidebar's is the leftmost.
        let folder = |d: &Driver| {
            d.texts
                .iter()
                .filter(|hit| hit.text == "dir" && hit.clip.contains(hit.center))
                .map(|hit| hit.center)
                .min_by(|a, b| a.x.total_cmp(&b.x))
                .expect("the dir folder")
        };
        assert!(
            !d.app.sidebar_state.expanded_folders.contains("dir"),
            "folders start closed"
        );

        let pos = folder(&d);
        d.click_with(pos, PointerButton::Secondary);
        d.click_label("Expand Folder");
        d.settle();
        assert!(d.app.sidebar_state.expanded_folders.contains("dir"));

        let pos = folder(&d);
        d.click_with(pos, PointerButton::Secondary);
        d.click_label("Collapse Folder");
        d.settle();
        assert!(!d.app.sidebar_state.expanded_folders.contains("dir"));
    });
}

/// A file opened from the Files tree keeps the tree beside it to browse on, and the inspector
/// on the right steps aside instead; a file opened any other way hides the sidebar as before.
#[test]
fn e2e_a_file_from_the_files_tree_keeps_the_tree_and_hides_the_inspector() {
    run_isolated!(
        "e2e_a_file_from_the_files_tree_keeps_the_tree_and_hides_the_inspector",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Files");
            d.run_until("the repository files", |app| {
                app.sidebar_state.files_loaded && app.sidebar_state.cached_tree.is_some()
            });
            d.settle();
            // The inspector may list the file too: the sidebar's is the leftmost.
            let file = d
                .texts
                .iter()
                .filter(|hit| hit.text == "a.txt" && hit.clip.contains(hit.center))
                .map(|hit| hit.center)
                .min_by(|a, b| a.x.total_cmp(&b.x))
                .expect("a.txt in the Files tree");
            d.click(file);
            d.run_until("a.txt open", |app| {
                app.editor_file_path.as_deref() == Some("a.txt")
            });
            d.settle();
            assert!(d.app.is_sidebar_visible(), "the Files tree stays");
            assert!(!d.app.is_inspector_visible(), "the inspector steps aside");
            assert!(d.app.config.show_inspector, "its setting is untouched");

            // Shown by hand, it comes back; the setting is still untouched.
            d.key(Key::B, Modifiers::COMMAND);
            d.settle();
            assert!(d.app.is_inspector_visible());
            assert!(d.app.config.show_inspector);
            d.key(Key::B, Modifiers::COMMAND);
            d.settle();
            assert!(!d.app.is_inspector_visible());

            // Shown by hand, then the file closed: both panels are back as set, and the next
            // file from the tree hides the inspector again (the hand override was for that file).
            d.key(Key::B, Modifiers::COMMAND);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.editor_file_path.is_none());
            assert!(d.app.is_inspector_visible() && d.app.is_sidebar_visible());
            d.click(file);
            d.run_until("a.txt open again", |app| {
                app.editor_file_path.as_deref() == Some("a.txt")
            });
            d.settle();
            assert!(!d.app.is_inspector_visible() && d.app.is_sidebar_visible());

            // Opened another way (Go to File), the file hides the sidebar as a diff does.
            d.app.open_editor_file("a.txt".into());
            d.settle();
            assert!(d.app.is_inspector_visible());
            assert!(!d.app.is_sidebar_visible());
        }
    );
}

#[test]
fn e2e_the_file_of_a_commit_is_shown_as_committed() {
    run_isolated!("e2e_the_file_of_a_commit_is_shown_as_committed", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("second");
        d.run_until("the commit's files", |app| app.commit_detail.is_some());
        d.settle();
        d.click_label("a.txt");
        d.run_until("the diff", |app| app.inspector_state.diff_content.is_some());
        d.click_label("Show the File as Committed");
        d.settle();
        assert!(d.has("two"), "{:?}", d.visible_labels());
        assert!(d.app.editors.is_empty(), "a committed file is not edited");
    });
}

#[test]
fn e2e_add_untracked_file_to_gitignore_from_context_menu() {
    run_isolated!(
        "e2e_add_untracked_file_to_gitignore_from_context_menu",
        |area| {
            let repo = fixture_repo(area);
            fs::write(
                repo.join("debug.log"),
                "some debug output
",
            )
            .expect("write debug.log");
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("debug.log to appear in unstaged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "debug.log"))
            });
            d.settle();

            // Right-click debug.log in working changes
            d.context_click_label("debug.log");
            d.settle();
            assert!(
                d.has("Add to .gitignore"),
                "context menu should have 'Add to .gitignore': {:?}",
                d.visible_labels()
            );

            // Open "Add to .gitignore" submenu
            d.click_label("Add to .gitignore");
            d.settle();
            assert!(
                d.has("File '/debug.log'"),
                "expected File '/debug.log': {:?}",
                d.visible_labels()
            );
            assert!(
                d.has("All '*.log' Files"),
                "expected All '*.log' Files: {:?}",
                d.visible_labels()
            );

            // Click "File '/debug.log'"
            d.click_label("File '/debug.log'");

            // Wait for background job to finish and refresh state
            d.run_until("debug.log to be ignored and removed from unstaged", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| !r.working.unstaged.iter().any(|f| f.path == "debug.log"))
            });

            // Verify .gitignore was created and contains /debug.log
            let content = fs::read_to_string(repo.join(".gitignore")).expect("read .gitignore");
            assert!(
                content.contains("/debug.log"),
                ".gitignore should contain /debug.log, got: {content}"
            );
        },
    );
}

#[test]
fn e2e_add_extension_and_directory_to_gitignore() {
    run_isolated!("e2e_add_extension_and_directory_to_gitignore", |area| {
        let repo = fixture_repo(area);
        let temp_dir = repo.join("temp_dir");
        fs::create_dir_all(&temp_dir).expect("create temp_dir");
        fs::write(
            temp_dir.join("one.tmp"),
            "temp1
",
        )
        .expect("write one.tmp");
        fs::write(
            temp_dir.join("two.tmp"),
            "temp2
",
        )
        .expect("write two.tmp");

        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.run_until("temp_dir files to appear in unstaged", |app| {
            app.repo_state.as_ref().is_some_and(|r| {
                r.working
                    .unstaged
                    .iter()
                    .any(|f| f.path == "temp_dir/one.tmp")
            })
        });
        d.settle();

        // Right-click one.tmp and ignore all *.tmp files
        d.context_click_label("one.tmp");
        d.settle();
        d.click_label("Add to .gitignore");
        d.settle();
        assert!(d.has("All '*.tmp' Files"), "{:?}", d.visible_labels());
        d.click_label("All '*.tmp' Files");

        d.run_until("all *.tmp files to be ignored", |app| {
            app.local_jobs_pending == 0
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.unstaged.iter().any(|f| f.path.ends_with(".tmp")))
        });

        let content = fs::read_to_string(repo.join(".gitignore")).expect("read .gitignore");
        assert!(
            content.contains("*.tmp"),
            ".gitignore should contain *.tmp, got: {content}"
        );
    });
}

#[test]
fn e2e_export_import_patch_and_archive() {
    run_isolated!("e2e_export_import_patch_and_archive", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit Patch E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        // Commit 1
        fs::write(repo.join("file1.txt"), "hello world\n").unwrap();
        git(&repo, &["add", "file1.txt"]);
        git(&repo, &["commit", "-qm", "initial commit"]);

        // Commit 2
        fs::write(repo.join("file2.txt"), "awesome feature\n").unwrap();
        git(&repo, &["add", "file2.txt"]);
        git(&repo, &["commit", "-qm", "add file2 feature"]);

        // Working change so Driver::open succeeds
        fs::write(repo.join("uncommitted.txt"), "work in progress\n").unwrap();

        let mut d = Driver::open(&repo);
        d.settle();

        // 1. Test Export Commit as Patch modal
        d.app
            .open_export_commit_patch_prompt("HEAD", "add file2 feature");
        d.settle();
        assert!(d.has("Export Patch"), "expected Export Patch modal");
        assert!(d.has("add file2 feature"), "expected target description");

        // Set target output path and click Export Patch
        let target_patch = area.join("exported_feature.patch");
        if let Some(crate::app::PromptModal::ExportPatch {
            ref mut output_path,
            ..
        }) = d.app.prompt_modal
        {
            *output_path = target_patch.to_string_lossy().to_string();
        }
        d.settle();
        d.click_label("Export Patch");
        // git creates the file before writing it: wait for the job, not for the file.
        d.run_until("the patch is written", |app| {
            app.local_jobs_pending == 0 && target_patch.exists()
        });
        d.settle();
        assert!(
            target_patch.exists(),
            "target patch file must have been created on disk"
        );
        let patch_text = fs::read_to_string(&target_patch).unwrap();
        assert!(patch_text.contains("Subject: [PATCH] add file2 feature"));
        assert!(patch_text.contains("awesome feature"));

        // 2. Test Export Archive modal
        d.app.open_export_archive_prompt("HEAD");
        d.settle();
        assert!(d.has("Export Archive"), "expected Export Archive modal");
        assert!(
            d.has("Archive Format:"),
            "expected Archive Format radio group"
        );

        let target_archive = area.join("repo_archive.zip");
        if let Some(crate::app::PromptModal::ExportArchive {
            ref mut output_path,
            ..
        }) = d.app.prompt_modal
        {
            *output_path = target_archive.to_string_lossy().to_string();
        }
        d.settle();
        d.click_label("Export Archive");
        d.run_until("the archive is written", |app| {
            app.local_jobs_pending == 0 && target_archive.exists()
        });
        d.settle();
        assert!(
            target_archive.exists(),
            "target archive must have been created on disk"
        );
        assert!(
            fs::metadata(&target_archive).unwrap().len() > 0,
            "archive must not be empty"
        );

        // 3. Test Apply Patch modal
        // Reset to commit 1 so commit 2 / file2 is gone
        git(&repo, &["reset", "--hard", "HEAD~1"]);
        assert!(
            !repo.join("file2.txt").exists(),
            "file2 should be gone after hard reset"
        );

        d.app.open_apply_patch_prompt();
        d.settle();
        assert!(d.has("Apply Patch from File"), "expected Apply Patch modal");
        assert!(
            d.has("Application Mode:"),
            "expected Application Mode section"
        );

        // Set patch path and switch to Apply as Commit (git am)
        if let Some(crate::app::PromptModal::ApplyPatch {
            ref mut patch_path,
            ref mut as_commit,
            ..
        }) = d.app.prompt_modal
        {
            *patch_path = target_patch.to_string_lossy().to_string();
            *as_commit = true;
        }
        d.settle();

        // Test cleanliness check button
        d.click_label("Test Patch Cleanliness (apply --check)");
        d.settle();
        assert!(
            d.has("\u{E182} The patch applies cleanly."),
            "cleanliness check should succeed"
        );

        // Click Apply Patch
        d.click_label("Apply Patch");
        d.run_until("patch to be applied", |app| {
            !app.git_action_running() && !app.is_refreshing && repo.join("file2.txt").exists()
        });
        d.settle();

        // Verify git am restored file2.txt
        assert!(
            repo.join("file2.txt").exists(),
            "file2 must be restored by patch apply"
        );
        assert_eq!(
            fs::read_to_string(repo.join("file2.txt")).unwrap(),
            "awesome feature\n"
        );
    });
}

/// Shift+click selects a run of files in the flat Staged list as it does in the Unstaged one,
/// and the run goes to the list it was picked in.
#[test]
fn e2e_shift_click_selects_a_run_in_the_flat_staged_and_unstaged_lists() {
    run_isolated!(
        "e2e_shift_click_selects_a_run_in_the_flat_staged_and_unstaged_lists",
        |area| {
            let repo = fixture_repo(area);
            for i in 1..=4 {
                fs::write(repo.join(format!("s{i}.txt")), format!("staged {i}\n")).unwrap();
                fs::write(repo.join(format!("u{i}.txt")), format!("unstaged {i}\n")).unwrap();
            }
            git(&repo, &["add", "s1.txt", "s2.txt", "s3.txt", "s4.txt"]);

            let config = CtrlGitConfig {
                files_tree_view: false,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.click_label("Changes");
            d.run_until("four staged and four untracked files", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.len() == 4 && r.working.unstaged.len() >= 4)
            });
            d.settle();
            assert!(!d.app.inspector_state.tree_mode, "the flat lists");

            let sorted = |set: &std::collections::HashSet<String>| {
                let mut v: Vec<String> = set.iter().cloned().collect();
                v.sort();
                v
            };

            d.click(d.target("s1.txt").expect("s1.txt row"));
            d.shift_click(d.target("s3.txt").expect("s3.txt row"));
            assert_eq!(
                sorted(&d.app.inspector_state.selected_staged_files),
                ["s1.txt", "s2.txt", "s3.txt"]
            );
            assert!(d.app.inspector_state.selected_files.is_empty());

            d.click(d.target("u2.txt").expect("u2.txt row"));
            d.shift_click(d.target("u4.txt").expect("u4.txt row"));
            assert_eq!(
                sorted(&d.app.inspector_state.selected_files),
                ["u2.txt", "u3.txt", "u4.txt"]
            );
            assert!(d.app.inspector_state.selected_staged_files.is_empty());
        },
    );
}

/// Files are listed, streamed and stepped through in the order people read names: `f2` before
/// `f10`, as the tree shows them.
#[test]
fn e2e_files_go_in_natural_order_everywhere() {
    run_isolated!("e2e_files_go_in_natural_order_everywhere", |area| {
        let repo = fixture_repo(area);
        for name in ["f10.txt", "f2.txt", "f1.txt"] {
            fs::write(repo.join(name), "x\n").expect("write file");
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "numbered"]);
        fs::write(repo.join("a.txt"), "local\n").expect("edit a.txt");
        let mut d = Driver::open(&repo);
        open_compare(&mut d);
        let paths: Vec<&str> = d
            .app
            .compare_files
            .iter()
            .map(|f| f.path.as_str())
            .collect();
        assert_eq!(paths, ["dir/b.txt", "f1.txt", "f2.txt", "f10.txt"]);
        d.click_label("f1.txt");
        d.key(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(
            d.app
                .compare_selected_file
                .as_ref()
                .map(|f| f.path.as_str()),
            Some("f2.txt")
        );
        d.key(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(
            d.app
                .compare_selected_file
                .as_ref()
                .map(|f| f.path.as_str()),
            Some("f10.txt")
        );
    });
}

/// A tree lists each level's folders before its files, as a file manager does, and stepping
/// through the files (the chevrons, `Alt+Down`) goes in that order — not git's, which puts
/// `README.md` before `a.txt` and `a.txt` before `dir/b.txt`.
#[test]
fn e2e_a_tree_lists_folders_first_and_steps_through_it_in_that_order() {
    run_isolated!(
        "e2e_a_tree_lists_folders_first_and_steps_through_it_in_that_order",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "local\n").expect("edit a.txt");
            fs::write(repo.join("README.md"), "readme\n").expect("write README.md");
            let mut d = Driver::open(&repo);
            d.run_until("the three changes", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 3)
            });
            d.settle();
            assert!(d.app.inspector_state.tree_mode);
            let y = |d: &Driver, label: &str| d.target(label).expect(label).y;
            assert!(
                y(&d, "dir") < y(&d, "a.txt") && y(&d, "a.txt") < y(&d, "README.md"),
                "{:?}",
                d.visible_labels()
            );

            d.click_label("b.txt");
            let selected = |d: &Driver| {
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| f.path.clone())
                    .unwrap_or_default()
            };
            assert_eq!(selected(&d), "dir/b.txt");
            let mut stepped = Vec::new();
            for _ in 0..3 {
                d.app.step_inspector_file(true);
                stepped.push(selected(&d));
            }
            assert_eq!(stepped, ["a.txt", "README.md", "dir/b.txt"]);
        }
    );
}

/// What the diff, the file view and Compare share has the same name and comes in the same order,
/// with the file steps on the left of the file and the change steps among the diff's controls.
#[test]
fn e2e_the_file_bars_show_the_same_actions_in_the_same_order() {
    run_isolated!(
        "e2e_the_file_bars_show_the_same_actions_in_the_same_order",
        |area| {
            use crate::keys::Shortcut;
            let order: Vec<String> = vec![
                Shortcut::PreviousFile.hint("Previous File"),
                Shortcut::NextFile.hint("Next File"),
                crate::labels::REVEAL_IN_FILE_MANAGER.to_string(),
                "Filter Graph by this File".to_string(),
                "File History".to_string(),
                crate::toolbar::edit_file_label(),
                "Toggle Git Blame".to_string(),
                Shortcut::Find.hint("Find"),
                "Show Leading/Trailing Whitespace Differences".to_string(),
                "Show Full File".to_string(),
                Shortcut::WordWrap.hint("Word Wrap"),
                Shortcut::PreviousChange.hint("Previous Change"),
                Shortcut::NextChange.hint("Next Change"),
                "Unified Diff".to_string(),
                "Side-by-Side Diff".to_string(),
            ];
            let order: Vec<&str> = order.iter().map(String::as_str).collect();
            let find = Shortcut::Find.hint("Find");
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            open_unstaged_diff(&mut d, "dir/b.txt", "+");
            assert_eq!(on_screen_order(&d, &order), order, "the diff has them all");
            d.key(Key::Escape, Modifiers::NONE);

            d.app.open_editor_file("a.txt".into());
            d.settle();
            let file: Vec<&str> = order
                .iter()
                .copied()
                .filter(|label| {
                    !label.contains("Change")
                        && !label.contains("Diff")
                        && !label.contains("Full")
                        && !label.contains("Whitespace")
                })
                .collect();
            assert_eq!(on_screen_order(&d, &order), file, "the file view");
            d.app.editor_file_path = None;
            d.app.editor_file_content = None;
            d.settle();

            open_compare(&mut d);
            let compare: Vec<&str> = order
                .iter()
                .copied()
                .filter(|label| {
                    !["File History", "Toggle Git Blame", find.as_str()].contains(label)
                })
                .collect();
            assert_eq!(on_screen_order(&d, &order), compare, "Compare");
        },
    );
}

/// The Files tab folds with one button, as the other lists do, and typing in its filter moves
/// nothing: the ✕ is inside the field.
#[test]
fn e2e_the_files_filter_row_keeps_its_buttons_in_place() {
    run_isolated!(
        "e2e_the_files_filter_row_keeps_its_buttons_in_place",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Files");
            d.run_until("the repository files", |app| {
                app.sidebar_state.files_loaded && app.sidebar_state.cached_tree.is_some()
            });
            d.settle();
            // The inspector's own tree has one as well: the sidebar's is the leftmost.
            let leftmost = |d: &Driver, label: &str| {
                d.widget_matches(label)
                    .iter()
                    .map(|w| w.center.x)
                    .min_by(f32::total_cmp)
            };
            let fold = leftmost(&d, "Expand All Folders").expect("the fold button");
            let reload = leftmost(&d, "Reload Files").expect("the reload button");
            assert!(fold < reload);
            assert!(reload < d.app.config.sidebar_width, "inside the sidebar");

            d.click_label("Filter files...");
            d.type_text("h");
            d.settle();
            assert_eq!(d.app.sidebar_state.files_filter, "h");
            assert_eq!(
                leftmost(&d, "Reload Files"),
                Some(reload),
                "typing moves nothing"
            );
            d.click_label("Clear filter");
            d.settle();
            assert!(d.app.sidebar_state.files_filter.is_empty());

            // One button, whichever folders are open.
            d.step(vec![egui::Event::PointerMoved(pos2(fold, 0.0))]);
            let y = d
                .widgets
                .iter()
                .find(|w| w.label == "Reload Files")
                .expect("reload")
                .center
                .y;
            d.click(pos2(fold, y));
            d.settle();
            assert!(d.app.sidebar_state.expanded_folders.contains("dir"));
            assert_eq!(
                leftmost(&d, "Collapse All Folders"),
                Some(fold),
                "in the same place"
            );
            d.click(pos2(fold, y));
            d.settle();
            assert!(d.app.sidebar_state.expanded_folders.is_empty());
        },
    );
}

/// A folder of the tree stages, unstages or discards every change under it, in its subfolders
/// too, with one `git add` for all of them; Discard asks first and says how many files.
#[test]
fn e2e_a_folder_stages_unstages_and_discards_everything_under_it() {
    run_isolated!(
        "e2e_a_folder_stages_unstages_and_discards_everything_under_it",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(repo.join("alpha/beta/gamma")).expect("create folders");
            fs::create_dir_all(repo.join("other")).expect("create folder");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            let files = [
                "alpha/a.txt",
                "alpha/beta/b.txt",
                "alpha/beta/gamma/c.txt",
                "other/d.txt",
            ];
            for file in files {
                fs::write(repo.join(file), "old\n").expect("write file");
            }
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            for file in files {
                fs::write(repo.join(file), "new\n").expect("edit file");
            }
            fs::write(repo.join("alpha/beta/new.txt"), "untracked\n").expect("write new");
            // The path the app opens and logs its commands under: on macOS the temporary
            // directory is under `/var`, a link to `/private/var`.
            let repo = canonical_path(&repo).expect("canonicalize repository");

            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            let listed = |app: &CtrlGitApp, staged: bool| -> Vec<String> {
                let mut paths: Vec<String> = app
                    .repo_state
                    .as_ref()
                    .map(|r| {
                        let list = if staged {
                            &r.working.staged
                        } else {
                            &r.working.unstaged
                        };
                        list.iter().map(|f| f.path.clone()).collect()
                    })
                    .unwrap_or_default();
                paths.sort();
                paths
            };
            d.run_until("the five changes", |app| listed(app, false).len() == 5);
            d.settle();

            // Stage Folder: the four changes under alpha, at every depth, in one `git add`.
            let before = last_git_command_id();
            d.context_click_label("alpha");
            d.click_label("Stage Folder");
            d.run_until("alpha is staged", |app| listed(app, true).len() == 4);
            assert_eq!(
                listed(&d.app, true),
                [
                    "alpha/a.txt",
                    "alpha/beta/b.txt",
                    "alpha/beta/gamma/c.txt",
                    "alpha/beta/new.txt"
                ]
            );
            assert_eq!(listed(&d.app, false), ["other/d.txt"]);
            let adds: Vec<String> = git_commands_since(&repo, before)
                .into_iter()
                .filter(|command| command.starts_with("git add"))
                .collect();
            assert_eq!(adds.len(), 1, "one git add for the folder: {adds:?}");
            d.settle();

            // Unstage Folder: all of it back.
            d.context_click_label("alpha");
            d.click_label("Unstage Folder");
            d.run_until("alpha is unstaged", |app| listed(app, true).is_empty());
            assert_eq!(listed(&d.app, false).len(), 5);
            d.settle();

            // Discard Changes in Folder asks first, naming how many files; Cancel keeps them.
            d.context_click_label("beta");
            d.click_label("Discard Changes in Folder...");
            match &d.app.prompt_modal {
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::DiscardFiles(paths),
                    ..
                }) => {
                    let mut paths = paths.clone();
                    paths.sort();
                    assert_eq!(
                        paths,
                        [
                            "alpha/beta/b.txt",
                            "alpha/beta/gamma/c.txt",
                            "alpha/beta/new.txt"
                        ]
                    );
                }
                other => panic!("no confirmation: {:?}", other.is_some()),
            }
            d.settle();
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("unstaged changes in 3 file(s)")),
                "the confirmation says how many: {:?}",
                d.visible_labels()
            );
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(
                fs::read_to_string(repo.join("alpha/beta/b.txt")).expect("read"),
                "new\n"
            );
            assert!(repo.join("alpha/beta/new.txt").exists());

            // Confirmed: the changes under beta go, the others stay.
            d.context_click_label("beta");
            d.click_label("Discard Changes in Folder...");
            d.click_label("Discard changes");
            d.run_until("beta is discarded", |app| listed(app, false).len() == 2);
            assert_eq!(listed(&d.app, false), ["alpha/a.txt", "other/d.txt"]);
            for file in ["alpha/beta/b.txt", "alpha/beta/gamma/c.txt"] {
                assert_eq!(fs::read_to_string(repo.join(file)).expect("read"), "old\n");
            }
            assert!(
                !repo.join("alpha/beta/new.txt").exists(),
                "untracked, deleted"
            );
            assert_eq!(
                fs::read_to_string(repo.join("alpha/a.txt")).expect("read"),
                "new\n"
            );
        }
    );
}

/// The commit button names the step that is missing. With a message typed and nothing staged
/// it used to ask for a message all the same.
#[test]
fn e2e_the_commit_button_says_which_step_is_missing() {
    run_isolated!("e2e_the_commit_button_says_which_step_is_missing", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        assert!(d.has("Stage files to commit"), "{:?}", d.visible_labels());

        // A message alone does not make a commit: the button still asks for files, and
        // Ctrl+Enter says so instead of doing nothing.
        d.click_label(&crate::inspector::commit_message_hint());
        d.type_text("A message before anything is staged");
        assert!(d.has("Stage files to commit"), "{:?}", d.visible_labels());
        d.key(Key::Enter, Modifiers::CTRL);
        assert!(
            d.app
                .status_message
                .as_ref()
                .is_some_and(|(message, _)| message.starts_with("Nothing is staged")),
            "{:?}",
            d.app.status_message
        );
        assert_eq!(
            d.app.inspector_state.commit_message, "A message before anything is staged",
            "the message stays"
        );
        assert_eq!(
            git_stdout(&repo, &["log", "--format=%s"]).lines().count(),
            2
        );

        // Staged with the message already there: the button commits.
        d.click_label("Stage all");
        d.run_until("the change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
        });
        assert!(d.has("Commit changes to 1 file"));

        // Staged and no message: now it is the summary that is missing.
        d.app.inspector_state.commit_message.clear();
        d.settle();
        assert!(
            d.has("Write a summary to commit"),
            "{:?}",
            d.visible_labels()
        );

        d.app.inspector_state.commit_message = "Change bee".to_string();
        d.settle();
        d.click_label("Commit changes to 1 file");
        d.run_until("the commit", |app| {
            app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
        });
        // What was committed is said with its subject, as good news.
        d.run_until("the commit to be told", |app| {
            app.status_message
                .as_ref()
                .is_some_and(|(message, _)| message == "Changes committed\nChange bee")
        });
    });
}

/// The small buttons at the end of a file's row have a name: what they do and to which file.
#[test]
fn e2e_the_buttons_of_a_changed_files_row_are_named() {
    run_isolated!("e2e_the_buttons_of_a_changed_files_row_are_named", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("edit a.txt");
        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.run_until("both changes", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.len() == 2)
        });

        // One file of two: the name tells the rows apart.
        d.click_label("Stage dir/b.txt");
        d.run_until("dir/b.txt to be staged", |app| {
            app.repo_state.as_ref().is_some_and(|r| {
                r.working.staged.iter().any(|f| f.path == "dir/b.txt")
                    && r.working.unstaged.iter().any(|f| f.path == "a.txt")
            })
        });
        assert_eq!(
            git_stdout(&repo, &["diff", "--cached", "--name-only"]).trim(),
            "dir/b.txt"
        );

        d.click_label("Unstage dir/b.txt");
        d.run_until("dir/b.txt to be unstaged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.is_empty())
        });

        // Discarding from the row asks first, like every discard.
        d.click_label("Discard changes… a.txt");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::DestructiveConfirm { .. })
        ));
        d.key(Key::Escape, Modifiers::NONE);
        assert_eq!(
            fs::read_to_string(repo.join("a.txt")).expect("read a.txt"),
            "one\ntwo\nthree\n"
        );
    });
}

/// A repository with two unstaged files, `a.txt` and `dir/b.txt`, on the Changes tab.
fn two_changes(area: &Path) -> (PathBuf, Driver) {
    let repo = fixture_repo(area);
    fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("edit a.txt");
    let mut d = Driver::open(&repo);
    d.click_label("Changes");
    d.run_until("both changes", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|r| r.working.unstaged.len() == 2)
    });
    (repo, d)
}

fn staged_names(repo: &Path) -> String {
    git_stdout(repo, &["diff", "--cached", "--name-only"])
        .trim()
        .replace('\n', " ")
}

/// Space stages the file shown and shows the next one, so a review goes down the list from
/// the keyboard; on a staged file it unstages.
#[test]
fn e2e_space_stages_the_file_shown_and_moves_on() {
    run_isolated!("e2e_space_stages_the_file_shown_and_moves_on", |area| {
        let (repo, mut d) = two_changes(area);
        d.click_label("a.txt");
        d.run_until("the diff of a.txt", |app| {
            app.inspector_state.diff_content.is_some()
        });

        d.key(Key::Space, Modifiers::NONE);
        d.run_until("a.txt to be staged", |app| {
            app.repo_state.as_ref().is_some_and(|r| {
                r.working.staged.iter().any(|f| f.path == "a.txt") && r.working.unstaged.len() == 1
            })
        });
        assert_eq!(staged_names(&repo), "a.txt");
        let shown = d
            .app
            .inspector_state
            .selected_file
            .as_ref()
            .expect("a file shown");
        assert_eq!(shown.path, "dir/b.txt", "the next unstaged file is shown");
        assert!(!d.app.inspector_state.is_staged);

        // The last one: staged too, and nothing is left to move on to.
        d.key(Key::Space, Modifiers::NONE);
        d.run_until("dir/b.txt to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.is_empty() && r.working.staged.len() == 2)
        });
        assert_eq!(staged_names(&repo), "a.txt dir/b.txt");

        // On a staged file Space unstages it.
        d.click_label("a.txt");
        d.run_until("the staged diff of a.txt", |app| {
            app.inspector_state.is_staged && app.inspector_state.diff_content.is_some()
        });
        d.key(Key::Space, Modifiers::NONE);
        d.run_until("a.txt to be unstaged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "a.txt"))
        });
        assert_eq!(staged_names(&repo), "dir/b.txt");
    });
}

/// Space types a space in the commit message, and stages nothing from there.
#[test]
fn e2e_space_in_the_commit_message_is_a_space() {
    run_isolated!("e2e_space_in_the_commit_message_is_a_space", |area| {
        let (repo, mut d) = two_changes(area);
        d.click_label("a.txt");
        d.run_until("the diff of a.txt", |app| {
            app.inspector_state.diff_content.is_some()
        });
        d.click_label(&crate::inspector::commit_message_hint());
        d.type_text("Two");
        d.key(Key::Space, Modifiers::NONE);
        d.type_text(" words");
        d.settle();
        assert_eq!(
            staged_names(&repo),
            "",
            "nothing was staged from the message"
        );
        assert!(
            d.app.inspector_state.commit_message.starts_with("Two"),
            "{:?}",
            d.app.inspector_state.commit_message
        );
        assert!(
            d.app
                .repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.is_empty())
        );
    });
}

/// A double click on a file's row is its + button (or its − in the staged list); two separate
/// clicks only show its diff.
#[test]
fn e2e_a_double_click_on_a_changed_file_stages_it() {
    run_isolated!("e2e_a_double_click_on_a_changed_file_stages_it", |area| {
        let (repo, mut d) = two_changes(area);
        let row = d.target("a.txt").expect("the row of a.txt");

        // Two clicks a second apart are not a double click.
        d.click(row);
        d.click(row);
        d.settle();
        assert_eq!(staged_names(&repo), "");

        d.double_click(row);
        d.run_until("a.txt to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.iter().any(|f| f.path == "a.txt"))
        });
        assert_eq!(staged_names(&repo), "a.txt");

        // The file's name is in the open diff's bar too: the row is the one its − button is on.
        let unstage = d.target("Unstage a.txt").expect("the staged row's button");
        d.double_click(pos2(unstage.x - 60.0, unstage.y));
        d.run_until("a.txt to be unstaged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.is_empty())
        });
        assert_eq!(staged_names(&repo), "");
    });
}

/// With no lines selected, the open diff's header stages the whole file and shows the next.
#[test]
fn e2e_the_diff_header_stages_the_whole_file() {
    run_isolated!("e2e_the_diff_header_stages_the_whole_file", |area| {
        let (repo, mut d) = two_changes(area);
        d.click_label("a.txt");
        d.run_until("the diff of a.txt", |app| {
            app.inspector_state.diff_content.is_some()
        });
        let stage = format!("{} Stage File", crate::icons::Codicon::Plus.glyph());
        assert!(d.has(&stage), "{:?}", d.visible_labels());
        d.click_label(&stage);
        d.run_until("a.txt to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.iter().any(|f| f.path == "a.txt"))
        });
        assert_eq!(staged_names(&repo), "a.txt");
        assert_eq!(
            d.app
                .inspector_state
                .selected_file
                .as_ref()
                .map(|f| f.path.as_str()),
            Some("dir/b.txt"),
            "the review moves on"
        );

        // Discarding from the header asks first.
        let discard = format!("{} Discard File…", crate::icons::Codicon::Discard.glyph());
        d.click_label(&discard);
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::DestructiveConfirm { .. })
        ));
        d.key(Key::Escape, Modifiers::NONE);
        assert_eq!(
            fs::read_to_string(repo.join("dir/b.txt")).expect("read dir/b.txt"),
            "bee changed\n"
        );
    });
}

/// *Discard File…* over the diff of a file's unstaged changes, confirmed, puts the file back as
/// the index has it, as `git restore --worktree` does: what is staged of it stays staged.
#[test]
fn e2e_discard_file_from_the_diff_header_keeps_what_is_staged() {
    run_isolated!(
        "e2e_discard_file_from_the_diff_header_keeps_what_is_staged",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nstaged\n").expect("edit a.txt");
            git(&repo, &["add", "a.txt"]);
            fs::write(repo.join("a.txt"), "one\ntwo\nstaged\nunstaged\n").expect("edit a.txt");
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            open_unstaged_diff(&mut d, "a.txt", "+unstaged");

            let discard = format!("{} Discard File…", crate::icons::Codicon::Discard.glyph());
            d.click_label(&discard);
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::DiscardFiles(_),
                    ..
                })
            ));
            d.click_label("Discard changes");
            d.run_until("the unstaged change to be discarded", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.unstaged.iter().any(|f| f.path == "a.txt"))
            });
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).expect("read a.txt"),
                "one\ntwo\nstaged\n",
                "the file is as the index has it"
            );
            assert_eq!(git_stdout(&repo, &["show", ":a.txt"]), "one\ntwo\nstaged\n");
            assert!(staged_names(&repo).contains("a.txt"), "still staged");
            // The other file's change was not touched.
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read dir/b.txt"),
                "bee changed\n"
            );
        },
    );
}

/// A commit git refuses is told beside the commit button, whole, until the next attempt.
#[test]
fn e2e_a_refused_commit_is_told_beside_the_button() {
    run_isolated!("e2e_a_refused_commit_is_told_beside_the_button", |area| {
        let repo = fixture_repo(area);
        let hook = repo.join(".git/hooks/commit-msg");
        fs::write(
            &hook,
            "#!/bin/sh\necho 'subject must reference a ticket' >&2\nexit 1\n",
        )
        .expect("write hook");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&hook, fs::Permissions::from_mode(0o755))
                .expect("make hook executable");
        }
        let mut d = Driver::open_trusted(&repo);
        d.click_label("Changes");
        d.click_label("Stage all");
        d.run_until("the change to be staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.staged.is_empty())
        });
        d.click_label(&crate::inspector::commit_message_hint());
        d.type_text("Update b");
        d.click_label("Commit changes to 1 file");
        d.run_until("the commit to be refused", |app| {
            app.local_jobs_pending == 0 && app.inspector_state.commit_error.is_some()
        });
        d.settle();
        let error = d
            .app
            .inspector_state
            .commit_error
            .clone()
            .expect("the refusal");
        assert!(error.contains("subject must reference a ticket"), "{error}");
        assert!(
            d.has("Show Output") && d.has("Dismiss"),
            "{:?}",
            d.visible_labels()
        );
        assert!(
            d.has("Commit changes to 1 file"),
            "the button stays in the panel under the note"
        );
        assert_eq!(d.layout_problems(), Vec::<String>::new());
        // It is kept in the console's Messages too.
        assert!(
            d.app
                .console_state
                .messages
                .iter()
                .any(|note| note.kind == crate::console::NoteKind::Failure
                    && note.text.contains("subject must reference a ticket")),
            "{:?}",
            d.app.console_state.messages
        );

        d.click_label("Show Output");
        assert!(d.app.console_state.is_open);
        d.click_label("Dismiss");
        assert!(d.app.inspector_state.commit_error.is_none());
    });
}

/// A discarded file goes to the system's bin first (the tests' own folder here), and the
/// question says so; with the setting off it says that nothing can take it back.
#[test]
fn e2e_a_discarded_file_goes_to_the_bin_and_the_question_says_so() {
    run_isolated!(
        "e2e_a_discarded_file_goes_to_the_bin_and_the_question_says_so",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.context_click_label("b.txt");
            d.click_label("Discard Changes...");
            let bin = ctrlgit_core::trash::bin_name();
            let question = format!("go to the {bin}, where you can restore them");
            assert!(
                d.visible_labels().iter().any(|l| l.contains(&question)),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Discard changes");
            d.run_until("the file to be restored", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 0)
            });
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read restored file"),
                "bee\n"
            );
            let binned: Vec<String> = fs::read_dir(ctrlgit_core::trash::stand_in_folder())
                .expect("the tests' bin")
                .flatten()
                .flat_map(|operation| fs::read_dir(operation.path()).into_iter().flatten())
                .flatten()
                .map(|item| fs::read_to_string(item.path()).unwrap_or_default())
                .collect();
            assert_eq!(binned, ["bee changed\n"]);
            let status = d.app.status_message.as_ref().map(|(m, _)| m.clone());
            assert!(
                status
                    .as_deref()
                    .is_some_and(|m| m.ends_with(&format!("(in the {bin})"))),
                "{status:?}"
            );

            // Turned off, the question says nothing takes it back.
            d.key(Key::Comma, Modifiers::CTRL);
            // On General, Discarded Files (interface review 0.33, D2): found by the search.
            d.click_label("\u{E30C} Filter settings...");
            d.type_text("discarded files");
            d.settle();
            d.click_label(&format!("Move discarded files to the {bin}"));
            assert!(!d.app.config.discard_to_trash);
            d.key(Key::Escape, Modifiers::NONE);
            fs::write(repo.join("dir/b.txt"), "changed again\n").expect("edit");
            d.run_until("the change to show", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.changes == 1)
            });
            d.app.active_tab = AppTab::Changes;
            d.settle();
            d.context_click_label("b.txt");
            d.click_label("Discard Changes...");
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|l| l.contains("This cannot be undone.")),
                "{:?}",
                d.visible_labels()
            );
            let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        },
    );
}

/// Code review 2026-11-26, merge of wave 1, U4: a discard that only brings back a deleted file
/// puts nothing in the bin, and its message said "(in the Trash)" all the same whenever the bin
/// was on. Now the core says whether the bin took anything, and the message says it only then.
#[test]
fn e2e_a_discard_that_binned_nothing_does_not_say_in_the_bin() {
    run_isolated!(
        "e2e_a_discard_that_binned_nothing_does_not_say_in_the_bin",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert!(d.app.config.discard_to_trash, "the bin is on by default");
            fs::remove_file(repo.join("dir/b.txt")).expect("delete b.txt");
            d.run_until("the deletion to show", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working
                        .unstaged
                        .iter()
                        .any(|f| f.path == "dir/b.txt" && f.status == "D")
                })
            });
            d.click_label("Changes");
            d.context_click_label("b.txt");
            d.click_label("Discard Changes...");
            d.click_label("Discard changes");
            d.run_until("the file to be back", |_| repo.join("dir/b.txt").is_file());
            d.run_until("the discard's message", |app| {
                app.status_message
                    .as_ref()
                    .is_some_and(|(m, _)| m.starts_with("Discarded"))
            });
            let status = d.app.status_message.as_ref().map(|(m, _)| m.clone());
            assert_eq!(status.as_deref(), Some("Discarded 1 file(s)"));
            let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        },
    );
}

/// A file's menu names the two editors: CtrlGit's own (*Edit in CtrlGit*) and the external one
/// by its name, disabled with the reason when it isn't found; the repository opens in the
/// external one from the Repository menu, not from a button of the status bar
/// (docs/reviews/PIANO_UI_2026-11-17.md, point 13).
#[test]
fn e2e_file_menus_name_the_built_in_and_the_external_editor() {
    run_isolated!(
        "e2e_file_menus_name_the_built_in_and_the_external_editor",
        |area| {
            let repo = fixture_repo(area);
            // A program that is surely there, never run by the test.
            let program = std::env::current_exe().expect("the test's own program");
            let command = format!("\"{}\"", program.display());
            let name = ctrlgit_core::ops::editor_display_name(&command);
            let mut d = Driver::open_with(&repo, |app| app.config.editor_command = command.clone());
            d.settle();
            assert!(
                !d.widgets
                    .iter()
                    .any(|w| w.label == name && w.center.y > d.viewport.y - 40.0),
                "no editor button in the status bar: {:?}",
                d.visible_labels()
            );
            d.context_click_label("b.txt");
            d.settle();
            let external = format!("Open in {name}");
            assert!(
                d.has("Edit in CtrlGit") && d.has(&external),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("Open in Editor"));
            d.click_label("Edit in CtrlGit");
            d.settle();
            assert!(d.app.editor_edit_mode, "CtrlGit's own editor");
            assert!(d.app.editors.contains_key("dir/b.txt"));

            // The Repository menu opens the repository in it.
            d.click_label("Repository");
            d.settle();
            assert!(
                d.has(&format!("Open Repository in {name}")),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // Without an editor the entry says why, and does nothing.
            d.app.config.editor_command = NO_EDITOR.into();
            d.app.editor_file_path = None;
            // The lookup runs on a thread, and the entry stays enabled until it answers: on
            // Windows, with a long PATH and every PATHEXT extension, that takes longer than a
            // few frames (review 2026-11-18, W8).
            d.run_until("the editor looked up", |_| {
                !ctrlgit_core::is_editor_available(NO_EDITOR)
            });
            d.settle();
            d.context_click_label("b.txt");
            d.settle();
            let missing = d
                .widgets
                .iter()
                .find(|w| w.label.starts_with("Open in no-such-editor"))
                .cloned()
                .unwrap_or_else(|| panic!("{:?}", d.visible_labels()));
            d.click(missing.center);
            d.settle();
            let status = status_text(&d.app);
            assert!(
                !status.contains("Opened") && !status.contains("Could not open"),
                "a disabled entry runs nothing: {status}"
            );
        }
    );
}

/// Files and folders show the icon of their type (Material Icon Theme) in the Files tree and in
/// the path lists, by exact name, extension and folder name, open and closed; the palette turns
/// them back into the simple icons.
#[test]
fn e2e_files_and_folders_show_the_icon_of_their_type() {
    run_isolated!(
        "e2e_files_and_folders_show_the_icon_of_their_type",
        |area| {
            let repo = fixture_repo(area);
            fs::create_dir_all(repo.join("src")).expect("mkdir src");
            fs::create_dir_all(repo.join("docs")).expect("mkdir docs");
            fs::write(repo.join("src/main.rs"), "fn main() {}\n").expect("write main.rs");
            fs::write(repo.join("Cargo.toml"), "[package]\n").expect("write Cargo.toml");
            fs::write(repo.join("README.md"), "# Demo\n").expect("write README.md");
            fs::write(repo.join("Dockerfile"), "FROM scratch\n").expect("write Dockerfile");
            fs::write(repo.join("docs/guide.md"), "# Guide\n").expect("write guide.md");
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "typed files"]);
            fs::write(repo.join("src/main.rs"), "fn main() { }\n").expect("edit main.rs");

            let mut d = Driver::open_with(&repo, |app| app.config.files_tree_view = false);
            d.click_label("Files");
            d.run_until("the repository files", |app| {
                app.sidebar_state.files_loaded && app.sidebar_state.cached_tree.is_some()
            });
            // Folders start closed: these are opened to show their files.
            d.app.sidebar_state.expanded_folders = ["src", "docs", "dir"].map(String::from).into();
            d.settle();
            for (label, icon) in [
                ("src", "folder-src-open"),
                ("docs", "folder-docs-open"),
                ("dir", "folder-open"),
                ("main.rs", "rust"),
                ("Cargo.toml", "toml"),
                ("README.md", "readme"),
                ("Dockerfile", "docker"),
                ("guide.md", "markdown"),
                ("a.txt", "document"),
            ] {
                assert_eq!(d.file_icon_of(label), Some(icon), "{label}");
            }
            d.app.sidebar_state.expanded_folders.remove("src");
            d.settle();
            assert_eq!(d.file_icon_of("src"), Some("folder-src"), "closed");

            // The path list of the working changes: the icon between the badge and the path.
            d.click_label("Changes");
            d.run_until("the edit of src/main.rs", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "src/main.rs"))
            });
            d.settle();
            assert_eq!(d.file_icon_of("main.rs"), Some("rust"));

            // Back to the simple icons, saved in the settings.
            d.app
                .execute_palette_command(PaletteCommand::ToggleMaterialFileIcons);
            d.settle();
            assert!(!d.app.config.material_file_icons);
            assert!(!ctrlgit_core::config::load_config().material_file_icons);
            assert_eq!(d.file_icon_of("main.rs"), None);
            assert!(
                d.icons.iter().all(|icon| icon.file_icon.is_none()),
                "no Material icon is drawn"
            );
            d.app
                .execute_palette_command(PaletteCommand::ToggleMaterialFileIcons);
            d.settle();
            assert_eq!(d.file_icon_of("main.rs"), Some("rust"));
        }
    );
}

/// Review 2026-11-18, A13: the menu of a changed file, opened in the unstaged list, then another
/// program edits a file that sorts above it and the app reads the status: the menu still acts on
/// the file it was opened on. It used to belong to the row's place, and *Stage File* staged the
/// file now there.
#[test]
fn e2e_a_changed_file_menu_acts_on_its_file_when_the_list_changes_under_it() {
    run_isolated!(
        "e2e_a_changed_file_menu_acts_on_its_file_when_the_list_changes_under_it",
        |area| {
            let unstaged = |app: &CtrlGitApp| -> Vec<String> {
                app.repo_state
                    .as_ref()
                    .map(|r| r.working.unstaged.iter().map(|f| f.path.clone()).collect())
                    .unwrap_or_default()
            };
            let staged = |app: &CtrlGitApp| -> Vec<String> {
                app.repo_state
                    .as_ref()
                    .map(|r| r.working.staged.iter().map(|f| f.path.clone()).collect())
                    .unwrap_or_default()
            };
            let repo = fixture_repo(area);
            fs::write(repo.join("m.txt"), "m\n").unwrap();
            fs::write(repo.join("z.txt"), "z\n").unwrap();
            git(&repo, &["add", "m.txt", "z.txt"]);
            git(&repo, &["commit", "-qm", "m and z"]);
            fs::write(repo.join("m.txt"), "m edited\n").unwrap();
            fs::write(repo.join("z.txt"), "z edited\n").unwrap();
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("three unstaged files", |app| unstaged(app).len() == 3);
            d.settle_until_still();
            d.context_click_label("z.txt");
            assert!(d.has("Stage File"), "{:?}", d.visible_labels());

            fs::write(repo.join("a.txt"), "edited by another program\n").unwrap();
            d.app.refresh_state();
            d.run_until("a.txt listed", |app| unstaged(app).len() == 4);
            d.settle_until_still();
            assert!(d.has("Stage File"), "the menu stays open");
            d.click_label("Stage File");
            d.run_until("a staged file", |app| !staged(app).is_empty());
            assert_eq!(
                staged(&d.app),
                ["z.txt"],
                "the menu opened on z.txt staged another file"
            );
        }
    );
}

/// Review 2026-11-18, M36: the commit message box keeps its undo history per repository: Ctrl+Z
/// in repository B's message brought back what was typed in repository A's.
#[test]
fn e2e_undo_in_the_commit_message_stays_in_its_repository() {
    run_isolated!(
        "e2e_undo_in_the_commit_message_stays_in_its_repository",
        |area| {
            let command = Modifiers {
                ctrl: true,
                command: true,
                ..Modifiers::NONE
            };
            let repo = fixture_repo(area);
            let other_area = area.join("b");
            fs::create_dir_all(&other_area).unwrap();
            let other = fixture_repo(&other_area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.settle();
            d.app.inspector_state.focus_message = true;
            d.settle();
            d.type_text("Secret message of repository A");
            for _ in 0..150 {
                d.step(Vec::new());
            }
            assert_eq!(
                d.app.inspector_state.commit_message,
                "Secret message of repository A"
            );
            d.app.open_repository(other.display().to_string());
            let wanted = other.display().to_string();
            d.run_until("the other repository", move |app| {
                app.repo_root == wanted && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
            });
            d.settle_until_still();
            if !d.app.selected_hashes.contains("WORKTREE") {
                d.click_label("Changes");
                d.settle();
            }
            d.app.inspector_state.focus_message = true;
            d.settle();
            d.type_text("B");
            d.settle();
            assert_eq!(d.app.inspector_state.commit_message, "B");
            for _ in 0..2 {
                d.key(Key::Z, command);
                d.settle();
                assert!(
                    !d.app
                        .inspector_state
                        .commit_message
                        .contains("repository A"),
                    "Ctrl+Z brought back repository A's message: {:?}",
                    d.app.inspector_state.commit_message
                );
            }
        }
    );
}

/// Review 2026-11-18, A5: unsaved text in the editor, and another program writes the file: Save
/// asks before writing over that change (it wrote over it without a word), and *Overwrite* writes
/// the text.
#[test]
fn e2e_save_asks_before_writing_over_a_change_made_outside() {
    run_isolated!(
        "e2e_save_asks_before_writing_over_a_change_made_outside",
        |area| {
            let command = Modifiers {
                ctrl: true,
                command: true,
                ..Modifiers::NONE
            };
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("b.txt");
            d.run_until("the file's diff", |app| {
                app.inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|f| f.path == "dir/b.txt")
                    && app.inspector_state.diff_content.is_some()
            });
            d.settle();
            if !d.app.diff_file_mode {
                d.click_label(&crate::toolbar::edit_file_label());
            }
            d.settle_until_still();
            assert!(
                d.app.editors.contains_key("dir/b.txt"),
                "the editor is open"
            );
            // To the end of the text on every platform: ⌘↓ on macOS, Ctrl+Down elsewhere. Not
            // Ctrl+End: on macOS egui reads Control as the Emacs keys, and End did nothing.
            d.key(Key::ArrowDown, Modifiers::COMMAND);
            d.type_text("mine\n");
            fs::write(repo.join("dir/b.txt"), "written by another program\n").unwrap();
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.settle_until_still();
            assert!(
                d.app.editors["dir/b.txt"].text.ends_with("mine\n"),
                "the edit stays"
            );
            d.key(Key::S, command);
            d.settle();
            assert!(
                matches!(
                    d.app.prompt_modal,
                    Some(PromptModal::SaveOverChangedFile { .. })
                ),
                "Save asks"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "written by another program\n",
                "nothing written yet"
            );
            d.click_label("Overwrite");
            d.settle();
            assert!(
                fs::read_to_string(repo.join("dir/b.txt"))
                    .unwrap()
                    .ends_with("mine\n"),
                "Overwrite writes the text"
            );
        }
    );
}

/// Review 2026-11-18, M35: the inspector with 0, 3 and 500 locally ignored files at the window's
/// sizes keeps every section header inside the panel and reachable by scrolling it, and the
/// Locally Ignored Files list draws only the rows in view: a monorepo can mark 100 000 files
/// skip-worktree, and every row was drawn on every frame.
#[test]
fn e2e_locally_ignored_files_fit_the_inspector_and_draw_only_the_rows_in_view() {
    run_isolated!(
        "e2e_locally_ignored_files_fit_the_inspector_and_draw_only_the_rows_in_view",
        |area| {
            let wheel = |d: &mut Driver, over: Pos2, delta: Vec2| {
                d.step(vec![Event::PointerMoved(over)]);
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta,
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                d.settle_until_still();
            };
            let badges = |d: &Driver, badge: &str| {
                let drawn = d.texts.iter().filter(|t| t.text == badge).count();
                let seen = d
                    .texts
                    .iter()
                    .filter(|t| t.text == badge && t.clip.contains(t.center))
                    .count();
                (drawn, seen)
            };
            // A section's title is shortened to what fits beside its buttons, measured: "Staged
            // Files (0)" or "Staged (0)" are the same header.
            let same_title = |text: &str, header: &str| {
                text == header || text.replace(" Files (", " (") == header.replace(" Files (", " (")
            };
            let mut problems = Vec::new();
            for count in [0usize, 3, 500] {
                let repo = area.join(format!("repo{count}"));
                fs::create_dir_all(repo.join("ignored")).unwrap();
                git(&repo, &["init", "-q", "-b", "main"]);
                git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
                git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
                git(&repo, &["config", "core.autocrlf", "false"]);
                let paths: Vec<String> = (0..count)
                    .map(|i| format!("ignored/file_{i:04}.txt"))
                    .collect();
                for p in &paths {
                    fs::write(repo.join(p), "x\n").unwrap();
                }
                fs::write(repo.join("tracked.txt"), "t\n").unwrap();
                git(&repo, &["add", "."]);
                git(&repo, &["commit", "-qm", "initial"]);
                fs::write(repo.join("tracked.txt"), "changed\n").unwrap();
                if count > 0 {
                    ctrlgit_core::ops::set_skip_worktree(&repo.to_string_lossy(), &paths, true)
                        .expect("skip-worktree");
                }
                let repo = canonical_path(&repo).unwrap();
                let mut d = Driver::open(&repo);
                d.run_until("the skipped files", move |app| {
                    app.repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.skip_worktree.len() == count)
                });
                for size in [vec2(1440.0, 900.0), vec2(1280.0, 820.0), vec2(800.0, 500.0)] {
                    d.viewport = size;
                    d.settle_until_still();
                    // As drawn: narrower than chosen in a small window (`panel_widths`).
                    let width = d.app.side_panels.right_drawn();
                    let panel = Rect::from_min_max(
                        pos2(size.x - width - 2.0, 0.0),
                        pos2(size.x + 0.5, size.y),
                    );
                    let mut headers = vec![
                        "Unstaged (1)".to_string(),
                        "Staged Files (0)".to_string(),
                        "Commit Message".to_string(),
                    ];
                    if count > 0 {
                        headers.push(format!("Locally Ignored Files ({count})"));
                    }
                    let (drawn, seen) = badges(&d, "skipped");
                    if count == 500 && drawn > 4 * seen.max(10) {
                        problems.push(format!(
                            "{count} files at {size:?}: {drawn} rows drawn every frame for {seen} in view"
                        ));
                    }
                    // Over the lists of files, above the commit box.
                    let over = d
                        .texts
                        .iter()
                        .find(|t| same_title(&t.text, "Unstaged (1)"))
                        .map(|t| pos2(t.clip.center().x, t.clip.bottom() - 20.0))
                        .expect("the Unstaged header");
                    for header in &headers {
                        let mut found = None;
                        for _ in 0..300 {
                            found = d
                                .texts
                                .iter()
                                .find(|t| same_title(&t.text, header) && t.clip.contains(t.center))
                                .map(|t| t.rect);
                            if found.is_some() {
                                break;
                            }
                            wheel(&mut d, over, vec2(0.0, -50.0));
                        }
                        match found {
                            None => problems
                                .push(format!("{count} files at {size:?}: `{header}` never in view")),
                            Some(r) if !panel.contains_rect(r) => problems.push(format!(
                                "{count} files at {size:?}: `{header}` at {r:?} outside the inspector {panel:?}"
                            )),
                            Some(_) => {}
                        }
                        for _ in 0..80 {
                            wheel(&mut d, over, vec2(0.0, 2000.0));
                            if d.texts.iter().any(|t| {
                                same_title(&t.text, "Unstaged (1)") && t.clip.contains(t.center)
                            }) {
                                break;
                            }
                        }
                    }
                    for p in d.layout_problems() {
                        problems.push(format!("{count} files at {size:?}: {p}"));
                    }
                }
                if count == 500 {
                    // The last row comes into view at the end of the list, where drawing every
                    // row put it: the rows out of view take their place.
                    d.viewport = vec2(1280.0, 820.0);
                    d.settle_until_still();
                    let over = d
                        .texts
                        .iter()
                        .find(|t| same_title(&t.text, "Unstaged (1)"))
                        .map(|t| pos2(t.clip.center().x, t.clip.bottom() - 20.0))
                        .expect("the Unstaged header");
                    let last = "ignored/file_0499.txt";
                    let mut steps = 0;
                    while !d
                        .texts
                        .iter()
                        .any(|t| t.text == last && t.clip.contains(t.center))
                    {
                        steps += 1;
                        assert!(steps < 400, "the last skipped file never came into view");
                        wheel(&mut d, over, vec2(0.0, -200.0));
                    }
                    let (_, seen) = badges(&d, "skipped");
                    assert!(
                        seen > 3,
                        "the rows above the last one are drawn too ({seen})"
                    );
                    for _ in 0..80 {
                        wheel(&mut d, over, vec2(0.0, 2000.0));
                        if d.texts.iter().any(|t| {
                            same_title(&t.text, "Unstaged (1)") && t.clip.contains(t.center)
                        }) {
                            break;
                        }
                    }

                    // A monorepo's 100 000 skipped files (with 2 assumed unchanged): the rows
                    // in view are drawn, not every row.
                    let mut many: Vec<String> = (0..100_000)
                        .map(|i| format!("monorepo/pkg_{:03}/file_{i:06}.rs", i / 1000))
                        .collect();
                    let repo_state = d.app.repo_state.as_mut().expect("the repository");
                    repo_state.working.assume_unchanged =
                        vec!["a/assumed_0.txt".into(), "a/assumed_1.txt".into()];
                    std::mem::swap(&mut repo_state.working.skip_worktree, &mut many);
                    d.step(Vec::new());
                    d.step(Vec::new());
                    let (drawn, seen) = badges(&d, "skipped");
                    let paths = d
                        .texts
                        .iter()
                        .filter(|t| t.text.starts_with("monorepo/"))
                        .count();
                    assert!(
                        d.texts
                            .iter()
                            .any(|t| t.text == "Locally Ignored Files (100002)"),
                        "the header counts every file"
                    );
                    assert!(
                        drawn < 100 && paths < 100,
                        "{drawn} rows and {paths} paths drawn of 100 000 ({seen} in view)"
                    );
                }
            }
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// git's untracked cache out of date with a sparse index, `git status` timed as the faster
/// reader: the file on disk is listed on every refresh and the one that is gone never is
/// (review 2026-11-20, S1 and S2). Before, every refresh but one in twenty read git's view.
#[test]
fn e2e_a_file_the_untracked_cache_missed_stays_listed() {
    run_isolated!(
        "e2e_a_file_the_untracked_cache_missed_stays_listed",
        |area| {
            use ctrlgit_core::git::status_choice::{self, PROBE_EVERY, Reader};
            let repo = stale_untracked_cache_repo(area);
            let mut d = Driver::open(&repo);
            let root = d.app.repo_root.clone();
            for _ in 0..8 {
                status_choice::record(&root, Reader::Git, Duration::from_micros(1));
                status_choice::record(&root, Reader::InProcess, Duration::from_secs(5));
            }
            for refresh in 0..PROBE_EVERY * 2 {
                d.run_until("the refresh before", |app| !app.is_refreshing);
                d.app.refresh_incremental();
                d.run_until("the refresh", |app| !app.is_refreshing);
                assert_eq!(
                    untracked_listed(&d.app),
                    ["dir/new.txt"],
                    "refresh {refresh}"
                );
            }
            d.settle();
            assert!(d.has("new.txt"), "{:?}", d.visible_labels());
            assert!(!d.has("old.txt"), "{:?}", d.visible_labels());
        }
    );
}

/// A repository of its own in the folder (`?? nested/`): Discard of it is refused before git
/// runs, saying why; *Discard all*, of the unstaged list and of the graph, discards the rest and
/// says the repository stayed. It used to say "Discarded" with the folder still there
/// (docs/reviews/GIT_SEMANTICS_AUDIT.md, 40 and 41).
#[test]
fn e2e_a_nested_repository_is_never_said_discarded() {
    run_isolated!("e2e_a_nested_repository_is_never_said_discarded", |area| {
        let repo = fixture_repo(area);
        let nested = repo.join("nested");
        fs::create_dir_all(&nested).expect("create nested");
        git(&nested, &["init", "-q", "-b", "main"]);
        fs::write(nested.join("inner.txt"), "inner\n").expect("write inner");
        let mut d = Driver::open(&repo);
        d.run_until("nested/ listed", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "nested/"))
        });
        d.click_label("Changes");
        d.settle();

        // The question says it before git runs, from the list.
        d.click_label("Discard changes… nested/");
        d.settle();
        assert!(
            d.has_text_starting_with(
                "'nested/' is a Git repository: CtrlGit does not delete repositories, so this \
                 discard can't run. Leave it out, or delete it from the file manager."
            ),
            "{:?}",
            d.visible_labels()
        );
        // The working tree's read refuses it too: the discard button stays off (the
        // restructuring's phase 2), and a click on it does nothing.
        d.click_label("Discard changes");
        d.settle();
        assert!(
            matches!(
                &d.app.prompt_modal,
                Some(PromptModal::DestructiveConfirm {
                    read: GuardRead::Read(Ok(read)),
                    ..
                }) if read.preview.refusal.is_some()
            ),
            "{:?}",
            d.app.prompt_modal
        );
        d.click_label("Cancel");
        d.settle();
        assert!(nested.join(".git").exists() && nested.join("inner.txt").exists());
        assert_eq!(
            fs::read_to_string(repo.join("dir/b.txt")).expect("read"),
            "bee changed\n"
        );

        // Discard all of the unstaged list: the rest goes, the repository stays and is named.
        let files = d
            .app
            .repo_state
            .as_ref()
            .map(|r| r.working.unstaged.clone())
            .unwrap_or_default();
        assert_eq!(files.len(), 2, "{files:?}");
        d.app
            .request_destructive(DestructiveAction::DiscardUnstaged(files));
        d.settle();
        let kept = "'nested/' is a Git repository and will be kept: CtrlGit does not delete \
                    repositories. Delete it from the file manager if you mean to.";
        assert!(d.has_text_starting_with(kept), "{:?}", d.visible_labels());
        d.click_label("Discard unstaged changes");
        d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
        // Said by the discard itself (the clean kept it), not found in the list read after.
        let stayed = "but 'nested/' stayed: it is a Git repository, which CtrlGit does not \
                      delete. Delete it from the file manager if you mean to.";
        let status = status_text(&d.app);
        assert!(
            status.starts_with("Discarded the other changes") && status.ends_with(stayed),
            "{status}"
        );
        assert_eq!(
            fs::read_to_string(repo.join("dir/b.txt")).expect("read"),
            "bee\n"
        );
        assert!(nested.join("inner.txt").exists());

        // The graph's Discard all changes, staged ones too.
        fs::write(repo.join("a.txt"), "staged\n").expect("edit");
        git(&repo, &["add", "a.txt"]);
        d.run_until("a.txt staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.iter().any(|f| f.path == "a.txt"))
        });
        let discard_all = d.app.discard_all_action();
        d.app.request_destructive(discard_all);
        d.settle();
        assert!(d.has_text_starting_with(kept), "{:?}", d.visible_labels());
        d.click_label("Discard all changes");
        d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
        let status = status_text(&d.app);
        assert!(
            status.starts_with("Discarded the other changes") && status.ends_with(stayed),
            "{status}"
        );
        assert_eq!(
            git_stdout(&repo, &["status", "--porcelain"]),
            "?? nested/\n"
        );
    });
}

/// The graph's *Discard all* with a repository deeper in an untracked folder (`tools/vendor/`)
/// and `status.showUntrackedFiles=no`: the list shows no untracked file, so neither the
/// question nor the check of the list read after could name it, and the discard said
/// "Discarded all working tree changes" while `git clean -fd` kept it (code review 2026-11-21).
/// The discard says it stayed and why.
#[test]
fn e2e_discard_all_names_a_repository_the_list_did_not_show() {
    run_isolated!(
        "e2e_discard_all_names_a_repository_the_list_did_not_show",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["config", "status.showUntrackedFiles", "no"]);
            let vendor = repo.join("tools/vendor");
            fs::create_dir_all(&vendor).expect("create tools/vendor");
            git(&vendor, &["init", "-q", "-b", "main"]);
            fs::write(vendor.join("inner.txt"), "inner\n").expect("write inner");
            fs::write(repo.join("tools/loose.txt"), "loose\n").expect("write loose");
            let mut d = Driver::open(&repo);
            d.run_until("dir/b.txt listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "dir/b.txt"))
            });
            assert!(
                d.app.repo_state.as_ref().is_some_and(|r| r
                    .working
                    .unstaged
                    .iter()
                    .all(|f| f.status != "?")),
                "the list hides the untracked files"
            );

            let discard_all = d.app.discard_all_action();
            d.app.request_destructive(discard_all);
            d.settle();
            d.click_label("Discard all changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);

            let status = status_text(&d.app);
            assert!(
                status.starts_with("Discarded the other changes")
                    && status.ends_with(
                        "but 'tools/vendor/' stayed: it is a Git repository, which CtrlGit does \
                         not delete. Delete it from the file manager if you mean to."
                    ),
                "{status}"
            );
            assert!(vendor.join("inner.txt").exists() && vendor.join(".git").exists());
            assert!(!repo.join("tools/loose.txt").exists());
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).expect("read"),
                "bee\n"
            );
        }
    );
}

/// Stage of a file a clean filter makes equal to the index (C1): git adds nothing and the file
/// leaves the list, as `git add` does from a terminal. No warning: the check is about the
/// list, not the index (docs/reviews/REVISIONE_VISTA_GIT_2026-11-20.md, section 2).
#[test]
fn e2e_staging_a_file_a_filter_makes_equal_to_the_index_is_no_alarm() {
    run_isolated!(
        "e2e_staging_a_file_a_filter_makes_equal_to_the_index_is_no_alarm",
        |area| {
            let repo = fixture_repo(area);
            git(
                &repo,
                &["config", "filter.nodebug.clean", "sed -e '/^debug$/d'"],
            );
            git(&repo, &["config", "filter.nodebug.smudge", "cat"]);
            fs::write(repo.join(".gitattributes"), "*.log filter=nodebug\n").expect("write");
            fs::write(repo.join("run.log"), "started\n").expect("write");
            git(&repo, &["add", ".gitattributes", "run.log"]);
            git(&repo, &["commit", "-qm", "log"]);
            fs::write(repo.join("run.log"), "started\ndebug\n").expect("edit");
            let blob = git_stdout(&repo, &["rev-parse", ":run.log"]);
            // The filter runs a command: trusted, or the repository waits for the user.
            let mut d = Driver::open_trusted(&repo);
            d.run_until("run.log listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "run.log"))
            });

            d.app.stage_paths(vec!["run.log".into()]);
            d.run_until("the stage and its refresh", jobs_and_their_refresh_done);
            assert_eq!(status_text(&d.app), "Staged 1 file(s)");
            // As from a terminal: the index is the same, the file is listed nowhere.
            assert_eq!(git_stdout(&repo, &["rev-parse", ":run.log"]), blob);
            assert_eq!(
                git_stdout(&repo, &["status", "--porcelain", "--", "run.log"]),
                ""
            );
        }
    );
}

/// When git's view of the working tree is found out of date, a note says so above the graph,
/// and its *Repair Git's File Status* makes `git status` (in a terminal too) right again.
#[test]
fn e2e_repository_health_refreshes_gits_view() {
    run_isolated!("e2e_repository_health_refreshes_gits_view", |area| {
        let repo = stale_untracked_cache_repo(area);
        let mut d = Driver::open(&repo);
        // The first read times the in-process reader; the next one, a sandwich, judges git.
        d.run_until("the first refresh", |app| !app.is_refreshing);
        d.app.refresh_incremental();
        d.run_until("the note on git's view", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.git_view_out_of_date)
        });
        d.settle();
        assert!(
            d.has("Git's view of the working tree is out of date"),
            "{:?}",
            d.visible_labels()
        );
        assert_eq!(untracked_listed(&d.app), ["dir/new.txt"]);

        d.click_label(crate::app::top_bar::REPAIR_GIT_FILE_STATUS);
        d.run_until("the refresh of git's view", |app| {
            let status = status_text(app);
            status.contains("up to date") || status.contains("Could not")
        });
        let status = status_text(&d.app);
        assert!(status.contains("up to date"), "{status}");
        // git in a terminal, with its untracked cache, sees the file as it is.
        let seen = git_stdout(&repo, &["status", "--porcelain", "--untracked-files=all"]);
        assert!(
            seen.contains("?? dir/new.txt") && !seen.contains("old.txt"),
            "{seen}"
        );
        assert_eq!(
            git_stdout(&repo, &["config", "core.untrackedCache"]).trim(),
            "true",
            "the user's configuration is not touched"
        );
        d.run_until("the note gone", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| !r.working.git_view_out_of_date)
        });
        d.settle();
        assert!(!d.has("Git's view of the working tree is out of date"));
        assert_eq!(untracked_listed(&d.app), ["dir/new.txt"]);
    });
}

/// Stage, Unstage, Stage All, Unstage All and Discard that git did keep their message: the
/// check after them raises no false alarm.
#[test]
fn e2e_actions_git_did_keep_their_message() {
    run_isolated!("e2e_actions_git_did_keep_their_message", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("new.txt"), "new\n").expect("write");
        let mut d = Driver::open(&repo);
        d.run_until("both files listed", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.len() == 2)
        });
        let done = |d: &mut Driver, what: &str, message: &str| {
            d.run_until(what, jobs_and_their_refresh_done);
            assert_eq!(status_text(&d.app), message, "{what}");
        };

        d.app.stage_paths(vec!["dir/b.txt".into()]);
        done(&mut d, "stage", "Staged 1 file(s)");
        assert_eq!(staged_names(&repo), "dir/b.txt");
        d.app.unstage_paths(vec!["dir/b.txt".into()]);
        done(&mut d, "unstage", "Unstaged 1 file(s)");
        assert_eq!(staged_names(&repo), "");
        // Unstaging what is not staged: git does nothing, and nothing was to be done.
        d.app.unstage_paths(vec!["dir/b.txt".into()]);
        done(&mut d, "unstage of nothing", "Unstaged 1 file(s)");

        d.app.stage_all_changes();
        done(&mut d, "stage all", "Staged all changes");
        assert_eq!(staged_names(&repo), "dir/b.txt new.txt");
        d.app.unstage_all_changes();
        done(&mut d, "unstage all", "Unstaged all changes");
        assert_eq!(staged_names(&repo), "");

        // Two jobs in a row, the second undoing the first: no alarm for the first.
        d.app.stage_paths(vec!["new.txt".into()]);
        d.app.unstage_paths(vec!["new.txt".into()]);
        done(&mut d, "stage then unstage", "Unstaged 1 file(s)");

        d.app.queue_destructive(
            DestructiveAction::DiscardFiles(vec!["dir/b.txt".into()]),
            None,
        );
        d.run_until("discard", jobs_and_their_refresh_done);
        assert!(
            status_text(&d.app).starts_with("Discarded 1 file(s)"),
            "{}",
            status_text(&d.app)
        );
        assert_eq!(
            fs::read_to_string(repo.join("dir/b.txt")).expect("read"),
            "bee\n"
        );
    });
}

/// An untracked folder that is a repository of its own (`?? nested/`) is listed as one, not as
/// a plain folder: its row says "Git repository" with the repository icon, its panel says what
/// git does with it and its state inside (read for the panel only), Stage asks before git
/// records it as an embedded repository (or leaves it out, without a repository with no commit
/// failing the whole `git add -A`), *Add as Submodule…* records it with its remote's URL, and
/// *Open Repository* opens it in a tab, from its menu and from the palette.
#[test]
fn e2e_a_nested_repository_is_listed_as_one_and_opened_staged_or_added_as_a_submodule() {
    run_isolated!(
        "e2e_a_nested_repository_is_listed_as_one_and_opened_staged_or_added_as_a_submodule",
        |area| {
            use crate::modals::{PaletteCommand, PaletteMode, PickKind};
            let repo = fixture_repo(area);
            let nested = repo.join("nested");
            fs::create_dir_all(&nested).unwrap();
            git(&nested, &["init", "-q", "-b", "main"]);
            git(&nested, &["config", "user.name", "Nested"]);
            git(&nested, &["config", "user.email", "nested@example.invalid"]);
            fs::write(nested.join("inner.txt"), "inner\n").unwrap();
            git(&nested, &["add", "inner.txt"]);
            git(&nested, &["commit", "-qm", "inner"]);
            git(
                &nested,
                &[
                    "remote",
                    "add",
                    "origin",
                    "https://example.invalid/nested.git",
                ],
            );
            fs::write(nested.join("inner.txt"), "inner changed\n").unwrap();
            let nested_head = git_stdout(&nested, &["rev-parse", "HEAD"])
                .trim()
                .to_string();
            let empty = repo.join("empty");
            fs::create_dir_all(&empty).unwrap();
            git(&empty, &["init", "-q", "-b", "main"]);
            fs::write(empty.join("todo.txt"), "todo\n").unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("the repositories marked", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working.nested_repositories.len() == 2
                        && r.working.is_nested_repository("nested/")
                        && r.working.is_nested_repository("empty/")
                })
            });
            d.click_label("Changes");
            d.settle();
            // Each row says what it is, with the repository icon.
            assert_eq!(
                d.count_text(crate::inspector::NESTED_REPOSITORY_WORDS),
                2,
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("nested"), "{:?}", d.visible_labels());

            // Its panel: what it is, its state inside, the ways on. No diff is read for it.
            d.click_label("nested");
            d.run_until("the repository read", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                d.has_text_starting_with("Git repository 'nested'"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has_text_starting_with(&format!(
                    "On branch main at {} \u{00B7} 1 uncommitted change \u{00B7} origin \
                     https://example.invalid/nested.git",
                    &nested_head[..7]
                )),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has_text_starting_with(
                "A repository of its own inside this one, not a submodule"
            ));
            // No diff asked of git, which has none for it: on the click, nor on a refresh of
            // the working tree while it stays selected.
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").unwrap();
            let before = last_git_command_id();
            d.app.refresh_incremental();
            d.run_until("the edit read", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "a.txt"))
            });
            d.settle();
            let diffs: Vec<String> = git_commands_since(&repo, before)
                .into_iter()
                .filter(|command| command.contains(" diff ") && command.contains("nested"))
                .collect();
            assert!(diffs.is_empty(), "{diffs:?}");
            let status = status_text(&d.app);
            assert!(!status.contains("Could not load the diff"), "{status}");
            assert!(d.app.diff_error.is_none());

            // Stage all asks first; Stage the Rest leaves both repositories untracked, and the
            // one with no commit does not fail the rest (git add -A would).
            d.click_label("Stage all");
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Stage Git Repositories"));
            assert!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"])
                    .trim()
                    .is_empty(),
                "nothing runs before the answer"
            );
            d.click_label("Stage the Rest");
            d.run_until("the stage and its check", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            // The list's Stage all stages what it shows: here a.txt and dir/b.txt.
            assert_eq!(
                status,
                "Staged 2 file(s); 'empty/', 'nested/' left out, untracked"
            );
            assert_eq!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"]).trim(),
                "a.txt\ndir/b.txt"
            );
            git(&repo, &["reset", "-q"]);
            d.app.refresh_state();
            d.run_until("the reset read", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.is_empty())
            });
            d.settle();

            // From the panel, as git does: an embedded repository at its commit.
            d.click_label("Stage as Embedded Repository\u{2026}");
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Stage a Git Repository"));
            assert!(
                d.has_text_starting_with("'nested/' is a Git repository of its own"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("Stage the Rest"), "nothing else was asked");
            d.click_label("Stage as Embedded Repository");
            d.run_until("the stage and its check", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert_eq!(
                status,
                "Staged 'nested/' as an embedded repository (its commit only)"
            );
            assert_eq!(
                git_stdout(&repo, &["ls-files", "-s", "--", "nested"]).trim(),
                format!("160000 {nested_head} 0\tnested")
            );
            git(&repo, &["reset", "-q"]);
            d.app.refresh_state();
            d.run_until("back to untracked", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_nested_repository("nested/"))
            });
            d.settle();

            // The one with no commit says so before git would refuse it.
            d.click_label("empty");
            d.run_until("the repository read", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                d.has_text_starting_with("It has no commit yet"),
                "{:?}",
                d.visible_labels()
            );

            // The menu of its row offers what applies to a repository: the panel's buttons
            // and the header's Open Repository are on screen too.
            d.context_click_label("nested");
            d.settle();
            let open = format!("{} Open Repository", Codicon::Repo.glyph());
            let add = format!("{} Add as Submodule\u{2026}", Codicon::Stack.glyph());
            assert_eq!(d.widget_matches(&open).len(), 3, "{:?}", d.visible_labels());
            assert_eq!(d.widget_matches(&add).len(), 2, "{:?}", d.visible_labels());
            assert!(!d.has("Stash File…"), "no file actions");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // Add as Submodule… from its panel: Add Submodule filled in for it.
            d.click_label("nested");
            d.run_until("the repository read", |app| app.reads_pending == 0);
            d.settle();
            d.click_label(&add);
            d.run_until("the repository read", |app| app.reads_pending == 0);
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Add Submodule"));
            assert!(
                matches!(
                    &d.app.prompt_modal,
                    Some(PromptModal::AddSubmodule { url, path, existing: Some(_), .. })
                        if url == "https://example.invalid/nested.git" && path == "nested"
                ),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Add Submodule");
            d.run_until("the submodule added", |app| {
                app.local_jobs_pending == 0 && repo_has(app, ".gitmodules")
            });
            assert_eq!(
                git_stdout(&repo, &["ls-files", "-s", "--", "nested"]).trim(),
                format!("160000 {nested_head} 0\tnested")
            );
            assert_eq!(
                fs::read_to_string(nested.join("inner.txt")).unwrap(),
                "inner changed\n",
                "its work stays where it was"
            );

            // Open Repository from the header of its panel (above the panel's own button). The
            // list is read again after the submodule was added: clicked while its rows still
            // move, the click can land between them.
            d.run_until("the refresh", |app| {
                !app.is_refreshing && !app.pending_full_refresh
            });
            d.settle_until_still();
            d.click_label("empty");
            d.run_until("the repository read", |app| app.reads_pending == 0);
            // The nested repository's trust check answers on a thread of its own (review
            // 2026-11-25, phase 1), not counted in `reads_pending`: its panel, with the second
            // *Open Repository*, may be drawn a few frames later.
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while d.widget_matches(&open).len() < 2 && std::time::Instant::now() < deadline {
                d.settle();
                std::thread::sleep(Duration::from_millis(5));
            }
            let mut buttons: Vec<Pos2> = d
                .widget_matches(&open)
                .iter()
                .map(|w| w.rect.center())
                .collect();
            buttons.sort_by(|a, b| a.y.total_cmp(&b.y));
            assert_eq!(buttons.len(), 2, "{:?}", d.visible_labels());
            let tabs_before = d.app.open_repo_tabs.len();
            d.click(buttons[0]);
            d.run_until("a tab opened", |app| app.open_repo_tabs.len() > tabs_before);
            let opened = d.app.repo_root.clone();
            assert_eq!(
                canonical_path(Path::new(&opened)).unwrap(),
                canonical_path(&empty).unwrap()
            );
            d.app.close_repo_tab_confirmed(
                d.app
                    .open_repo_tabs
                    .iter()
                    .position(|tab| *tab == opened)
                    .unwrap(),
            );
            d.run_until("back on the repository", |app| {
                canonical_path(Path::new(&app.repo_root)).ok() == Some(repo.clone())
                    && app.repo_state.is_some()
                    && !app.is_refreshing
            });
            d.settle();

            // Open Repository from the palette: the second step lists the one left.
            d.run_until("the submodule no longer nested", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working.nested_repositories == ["empty/"] && !app.is_refreshing
                })
            });
            d.app
                .execute_palette_command(PaletteCommand::OpenNestedRepository);
            d.settle();
            assert_eq!(d.app.command_palette.mode, PaletteMode::Pick);
            assert_eq!(
                d.app.command_palette.pick_kind,
                Some(PickKind::OpenNestedRepository)
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            let empty_root = canonical_path(&empty).unwrap();
            d.run_until("the repository opened in a tab", |app| {
                app.open_repo_tabs
                    .iter()
                    .any(|tab| canonical_path(Path::new(tab)).ok() == Some(empty_root.clone()))
            });
        }
    );
}

/// Whether `name` exists at the top of the repository the app shows.
fn repo_has(app: &CtrlGitApp, name: &str) -> bool {
    Path::new(&app.repo_root).join(name).exists()
}

/// The panel of a nested repository comes back after a read whose answer was dropped (the
/// repository shown changed meanwhile), and shows even when the file view, blame or history
/// was on for the row selected before; Stage from the keyboard leaves the selection where it
/// is until the question is answered, and Cancel stages nothing.
#[test]
fn e2e_the_panel_of_a_nested_repository_survives_a_dropped_read_and_the_file_modes() {
    run_isolated!(
        "e2e_the_panel_of_a_nested_repository_survives_a_dropped_read_and_the_file_modes",
        |area| {
            let repo = fixture_repo(area);
            let nested = repo.join("nested");
            fs::create_dir_all(&nested).unwrap();
            git(&nested, &["init", "-q", "-b", "main"]);
            fs::write(nested.join("inner.txt"), "inner\n").unwrap();
            let mut d = Driver::open(&repo);
            d.run_until("the repository marked", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_nested_repository("nested/"))
            });
            d.click_label("Changes");
            d.settle();

            // The file view left on by the file selected before.
            d.click_label("b.txt");
            d.settle();
            d.app.diff_file_mode = true;
            d.app.diff_history_active = false;
            d.click_label("nested");
            d.run_until("the repository read", |app| app.reads_pending == 0);
            d.settle();
            assert!(!d.app.diff_file_mode, "a folder has no file view");
            assert!(d.has_text_starting_with("Git repository 'nested'"));

            // A read whose answer never came (dropped because another repository was shown
            // when it arrived, or stopped): the panel asks again instead of waiting forever.
            if let Some(panel) = d.app.nested_panel.as_mut() {
                panel.read = None;
                panel.in_flight = Some("nested/".to_string());
            }
            d.settle();
            d.run_until("the repository read again", |app| {
                app.reads_pending == 0
                    && app
                        .nested_panel
                        .as_ref()
                        .is_some_and(|panel| panel.read.is_some())
            });
            d.settle();
            assert!(
                d.has_text_starting_with("Git repository 'nested'"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has_text_starting_with("On branch main, no commit yet"),
                "{:?}",
                d.visible_labels()
            );

            // Space stages the selected row: the question comes, the selection stays, and
            // Cancel stages nothing.
            d.key(Key::Space, Modifiers::NONE);
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Stage a Git Repository"));
            assert_eq!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("nested/")
            );
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"])
                    .trim()
                    .is_empty()
            );
            assert_eq!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("nested/")
            );
        }
    );
}

/// Code review 2026-11-25, C1: a repository that runs nothing of its own opens without *Trust
/// This Repository?*, and holds a nested repository (as an archive or a copied folder brings
/// one) whose own settings run a command on `git status`: a clean filter, on a file whose stat
/// no longer matches its index. Clicking its row read its panel, its status included, running
/// the filter with no question asked. The panel now reads only what runs nothing, names the
/// commands, and leaves *Open Repository* (which asks) as the way on: adding it as a submodule
/// (every refresh then reads its status) or staging it (any `git status` then looks inside it)
/// waits until it is trusted.
#[cfg(unix)]
#[test]
fn e2e_selecting_a_nested_repository_runs_none_of_its_commands() {
    run_isolated!(
        "e2e_selecting_a_nested_repository_runs_none_of_its_commands",
        |area| {
            let repo = fixture_repo(area);
            let nested = repo.join("nested");
            fs::create_dir_all(&nested).unwrap();
            git(&nested, &["init", "-q", "-b", "main"]);
            git(&nested, &["config", "user.name", "Nested"]);
            git(&nested, &["config", "user.email", "nested@example.invalid"]);
            fs::write(nested.join("a.txt"), "a\n").unwrap();
            git(&nested, &["add", "a.txt"]);
            git(&nested, &["commit", "-qm", "a"]);
            let marker = area.join("RAN_BY_NESTED");
            fs::write(nested.join(".gitattributes"), "a.txt filter=evil\n").unwrap();
            git(
                &nested,
                &[
                    "config",
                    "filter.evil.clean",
                    &format!("touch '{}'; cat", marker.display()),
                ],
            );
            std::thread::sleep(std::time::Duration::from_millis(1100));
            fs::write(nested.join("a.txt"), "a\n").unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("nested/ marked", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_nested_repository("nested/"))
            });
            assert!(!marker.exists(), "ran on open");
            d.click_label("Changes");
            d.settle();
            d.click_label("nested");
            d.run_until("the repository read", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                !marker.exists(),
                "selecting the nested repository ran its filter: {:?}",
                d.visible_labels()
            );
            assert!(
                d.has_text_starting_with("On branch main at "),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("changes not read (not trusted)")),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.visible_labels().iter().any(|label| label.contains(
                    "'nested' has settings of its own that run commands when git reads it \
                     (filter.evil.clean)"
                )),
                "{:?}",
                d.visible_labels()
            );

            // Adding it as a submodule, or staging it, would have this repository's reads run
            // its filter: both wait until it is trusted.
            d.click_label("Stage as Embedded Repository\u{2026}");
            d.settle();
            assert_eq!(d.dialog_title(), None);
            d.app.add_nested_as_submodule("nested/".to_string());
            d.run_until("the repository read", |app| app.reads_pending == 0);
            d.settle();
            assert_eq!(d.dialog_title(), None);
            let status = status_text(&d.app);
            assert!(
                status.starts_with("Not added as a submodule: 'nested' has settings"),
                "{status}"
            );
            assert!(!marker.exists(), "ran on Add as Submodule");

            // Read again later: from the answer kept, still no status.
            assert_eq!(d.app.nested_answers.found.len(), 1);
            d.app.nested_panel = None;
            d.settle();
            d.run_until("the repository read again", |app| {
                app.reads_pending == 0
                    && app
                        .nested_panel
                        .as_ref()
                        .is_some_and(|panel| panel.read.is_some())
            });
            d.settle();
            assert!(!marker.exists(), "ran on a read again");
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("changes not read (not trusted)")),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// Code review 2026-11-25, C1, as Matteo chose: only what reading a repository runs keeps a
/// nested one from being read. Hooks of its own (here a `pre-commit`, and `core.hooksPath` as
/// husky sets it), which only a commit runs there, change nothing: its panel counts its changes
/// and staging it is offered, as before.
#[cfg(unix)]
#[test]
fn e2e_a_nested_repository_with_hooks_only_is_read_and_staged_as_before() {
    run_isolated!(
        "e2e_a_nested_repository_with_hooks_only_is_read_and_staged_as_before",
        |area| {
            let repo = fixture_repo(area);
            let nested = repo.join("nested");
            fs::create_dir_all(&nested).unwrap();
            git(&nested, &["init", "-q", "-b", "main"]);
            git(&nested, &["config", "user.name", "Nested"]);
            git(&nested, &["config", "user.email", "nested@example.invalid"]);
            fs::write(nested.join("a.txt"), "a\n").unwrap();
            git(&nested, &["add", "a.txt"]);
            git(&nested, &["commit", "-qm", "a"]);
            let marker = area.join("RAN_BY_HOOK");
            for hooks in [nested.join(".git/hooks"), nested.join(".husky")] {
                fs::create_dir_all(&hooks).unwrap();
                let hook = hooks.join("pre-commit");
                fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
            }
            git(&nested, &["config", "core.hooksPath", ".husky"]);
            fs::write(nested.join("a.txt"), "a changed\n").unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("nested/ marked", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_nested_repository("nested/"))
            });
            d.click_label("Changes");
            d.settle();
            d.click_label("nested");
            d.run_until("the repository read", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                d.visible_labels().iter().any(
                    |label| label.contains("uncommitted change") && !label.contains("not read")
                ),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                !d.visible_labels()
                    .iter()
                    .any(|label| label.contains("run commands when git reads it")),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Stage as Embedded Repository\u{2026}");
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Stage a Git Repository"));
            assert!(!marker.exists());
        }
    );
}

/// Code review 2026-11-25, C1 (second counter-review): a nested folder whose `.git` names a
/// linked worktree of the repository opened, with settings of its own there
/// (`.git/worktrees/<wt>/config.worktree`, an archive carries the whole `.git`). The repository
/// opened runs nothing and opens without a question; its answer is about its main working tree,
/// never this one. The panel does not read it, and *Open Repository* asks before it opens,
/// listing the worktree's own filter.
#[cfg(unix)]
#[test]
fn e2e_a_nested_worktree_with_settings_of_its_own_asks_before_it_opens() {
    run_isolated!(
        "e2e_a_nested_worktree_with_settings_of_its_own_asks_before_it_opens",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join(".gitattributes"), "a.txt filter=evil\n").unwrap();
            git(&repo, &["add", ".gitattributes"]);
            git(&repo, &["commit", "-qm", "attributes"]);
            git(&repo, &["config", "extensions.worktreeConfig", "true"]);
            git(&repo, &["worktree", "add", "-q", "--detach", "nested"]);
            let nested = repo.join("nested");
            let marker = area.join("RAN_BY_WORKTREE");
            git(
                &nested,
                &[
                    "config",
                    "--worktree",
                    "filter.evil.clean",
                    &format!("touch '{}'; cat", marker.display()),
                ],
            );
            std::thread::sleep(std::time::Duration::from_millis(1100));
            fs::write(
                nested.join("a.txt"),
                fs::read(nested.join("a.txt")).unwrap(),
            )
            .unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("nested/ marked", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_nested_repository("nested/"))
            });
            d.click_label("Changes");
            d.settle();
            d.click_label("nested");
            d.run_until("the repository read", |app| app.reads_pending == 0);
            d.settle();
            assert!(!marker.exists(), "the panel ran the worktree's filter");
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("changes not read (not trusted)")),
                "{:?}",
                d.visible_labels()
            );

            let tabs_before = d.app.open_repo_tabs.len();
            d.app.open_nested_repository("nested/");
            d.run_until("the trust question", |app| {
                matches!(&app.prompt_modal, Some(PromptModal::TrustRepository { .. }))
            });
            d.settle();
            assert!(
                matches!(&d.app.prompt_modal, Some(PromptModal::TrustRepository { commands, .. })
                    if commands.iter().any(|c| c.source == "filter.evil.clean")),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(
                d.app.open_repo_tabs.len(),
                tabs_before,
                "opened before asking"
            );
            assert!(!marker.exists(), "ran before the answer");
            d.click_label("Don't Open");
            d.settle();
            assert!(!marker.exists());
        }
    );
}

/// Code review 2026-11-25, B21: a nested repository with no commit yet. Its panel said so and
/// kept its buttons off, but its row's menu and the question of a Stage offered *Add as
/// Submodule…* and *Stage as Embedded Repository*, which git refuses. They are off there too,
/// with why, and the question says it; what else the Stage covers is staged as asked.
#[test]
fn e2e_a_nested_repository_with_no_commit_is_offered_nothing_git_refuses() {
    run_isolated!(
        "e2e_a_nested_repository_with_no_commit_is_offered_nothing_git_refuses",
        |area| {
            let repo = fixture_repo(area);
            let fresh = repo.join("fresh");
            fs::create_dir_all(&fresh).unwrap();
            git(&fresh, &["init", "-q", "-b", "main"]);
            fs::write(fresh.join("todo.txt"), "todo\n").unwrap();
            let mut d = Driver::open(&repo);
            d.run_until("fresh/ marked", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_nested_repository("fresh/"))
            });
            d.click_label("Changes");
            d.settle();
            d.click_label("fresh");
            d.run_until("the repository read", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                d.has_text_starting_with("It has no commit yet"),
                "{:?}",
                d.visible_labels()
            );

            // Its row's menu: the two entries git would refuse are off, as on its panel.
            d.context_click_label("fresh");
            d.settle();
            let stage = "Stage as Embedded Repository\u{2026}".to_string();
            let add = format!("{} Add as Submodule\u{2026}", Codicon::Stack.glyph());
            for label in [&stage, &add] {
                let found = d.widget_matches(label);
                assert!(
                    found.len() >= 2,
                    "the panel's and the menu's {label}: {:?}",
                    d.visible_labels()
                );
                assert!(
                    found.iter().all(|widget| widget.disabled),
                    "{label} is off everywhere"
                );
            }
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // Stage all: the question says it, and its ways that would stage it are off.
            d.click_label("Stage all");
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Stage a Git Repository"));
            assert!(
                d.has_text_starting_with(
                    "'fresh/' has no commit yet: git stages a repository, or adds it as a \
                     submodule, only at a commit."
                ),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.enabled("Stage as Embedded Repository"), Some(false));
            d.click_label("Stage as Embedded Repository");
            d.settle();
            assert_eq!(
                d.dialog_title().as_deref(),
                Some("Stage a Git Repository"),
                "a click on it does nothing"
            );
            assert_eq!(d.enabled("Stage the Rest"), Some(true));
            d.click_label("Stage the Rest");
            d.run_until("the rest staged", jobs_and_their_refresh_done);
            let staged = git_stdout(&repo, &["diff", "--cached", "--name-only"]);
            assert!(
                staged.contains("dir/b.txt") && !staged.contains("fresh"),
                "{staged}"
            );
        }
    );
}

/// Code review 2026-11-25 (phase 1, open point closed in phase 8): *Add Submodule…* with the
/// path of a nested repository typed by hand added it as it was, without the trust check *Add
/// as Submodule…* makes: from then on every status of this repository looked inside it, running
/// its filter. Refused the same way, before git runs.
#[cfg(unix)]
#[test]
fn e2e_add_submodule_typed_on_an_untrusted_nested_repository_is_refused() {
    run_isolated!(
        "e2e_add_submodule_typed_on_an_untrusted_nested_repository_is_refused",
        |area| {
            let repo = fixture_repo(area);
            let nested = repo.join("nested");
            fs::create_dir_all(&nested).unwrap();
            git(&nested, &["init", "-q", "-b", "main"]);
            git(&nested, &["config", "user.name", "Nested"]);
            git(&nested, &["config", "user.email", "nested@example.invalid"]);
            fs::write(nested.join("a.txt"), "a\n").unwrap();
            git(&nested, &["add", "a.txt"]);
            git(&nested, &["commit", "-qm", "a"]);
            let marker = area.join("RAN_BY_NESTED");
            fs::write(nested.join(".gitattributes"), "a.txt filter=evil\n").unwrap();
            git(
                &nested,
                &[
                    "config",
                    "filter.evil.clean",
                    &format!("touch '{}'; cat", marker.display()),
                ],
            );
            std::thread::sleep(std::time::Duration::from_millis(1100));
            fs::write(nested.join("a.txt"), "a\n").unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("nested/ marked", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_nested_repository("nested/"))
            });
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::AddSubmodule,
            );
            d.settle();
            if let Some(PromptModal::AddSubmodule { url, path, .. }) = &mut d.app.prompt_modal {
                *url = "https://example.invalid/nested.git".to_string();
                *path = "nested".to_string();
            } else {
                panic!("no Add Submodule: {:?}", d.dialog_title());
            }
            d.settle();
            d.click_label("Add Submodule");
            d.run_until("the add done", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(
                status.starts_with(
                    "Not added as a submodule: 'nested' has settings of its own that run \
                     commands when git reads it (filter.evil.clean)"
                ),
                "{status}"
            );
            assert!(!repo.join(".gitmodules").exists());
            assert!(
                git_stdout(&repo, &["ls-files", "-s", "--", "nested"])
                    .trim()
                    .is_empty()
            );
            assert!(!marker.exists(), "its filter ran");
        }
    );
}

/// Code review 2026-11-25, M22 and M24 (counter-review of phase 8): an embedded repository (a
/// gitlink with no `.gitmodules`, as *Stage as Embedded Repository* records one) moved to another
/// commit and staged. Its diff is a commit, not text: told from the diff itself, it has no hunk
/// buttons, and a file view left on from the row before does not try to open its folder.
#[test]
fn e2e_an_embedded_repositorys_diff_has_no_hunk_buttons_nor_file_view() {
    run_isolated!(
        "e2e_an_embedded_repositorys_diff_has_no_hunk_buttons_nor_file_view",
        |area| {
            let repo = fixture_repo(area);
            let emb = repo.join("emb");
            fs::create_dir_all(&emb).unwrap();
            git(&emb, &["init", "-q", "-b", "main"]);
            git(&emb, &["config", "user.name", "Emb"]);
            git(&emb, &["config", "user.email", "emb@example.invalid"]);
            fs::write(emb.join("e.txt"), "one\n").unwrap();
            git(&emb, &["add", "e.txt"]);
            git(&emb, &["commit", "-qm", "one"]);
            let first = head_hash(&emb);
            fs::write(emb.join("e.txt"), "two\n").unwrap();
            git(&emb, &["commit", "-qam", "two"]);
            git(&repo, &["add", "emb"]);
            git(&repo, &["commit", "-qm", "embedded"]);
            git(&emb, &["checkout", "-q", &first]);
            git(&repo, &["add", "emb"]);

            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("emb staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.staged.iter().any(|f| f.path == "emb"))
            });
            d.settle();
            // The file view left on from the row before.
            d.click_label("b.txt");
            d.run_until("its diff", |app| !app.diff_loading);
            d.app.diff_file_mode = true;
            d.settle();
            d.click_label("emb");
            d.run_until("its diff", |app| !app.diff_loading);
            d.settle();
            assert!(d.app.inspector_state.is_staged, "the staged diff");
            assert!(!d.app.diff_file_mode, "no file view of a gitlink");
            // While its diff was read (the row before's still shown), it was not known to be a
            // gitlink: one try at opening the folder at most, kept, never one per frame.
            assert!(!d.app.editors.contains_key("emb"));
            assert!(
                d.has_text_starting_with("+Subproject commit")
                    || d.has_text_starting_with("Subproject commit"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("Unstage Hunk"), "{:?}", d.visible_labels());
        }
    );
}

/// Roadmap "Un repository embedded a un altro commit non compare tra le modifiche" (code review
/// 2026-11-25, phase 8): an embedded repository (a gitlink with no `.gitmodules`) whose HEAD is at
/// another commit than the one recorded is ` M emb` in `git status`, and so in the unstaged list,
/// with its diff (`Subproject commit A → B`, no hunk buttons). Discard on its row says it stays,
/// with the commit to check out in it (git's restore leaves it), and Stage on its row stages its
/// commit as `git add` does.
#[test]
fn e2e_an_embedded_repository_at_another_commit_is_listed_staged_and_never_said_discarded() {
    run_isolated!(
        "e2e_an_embedded_repository_at_another_commit_is_listed_staged_and_never_said_discarded",
        |area| {
            let repo = fixture_repo(area);
            let emb = repo.join("emb");
            fs::create_dir_all(&emb).unwrap();
            git(&emb, &["init", "-q", "-b", "main"]);
            git(&emb, &["config", "user.name", "Emb"]);
            git(&emb, &["config", "user.email", "emb@example.invalid"]);
            fs::write(emb.join("e.txt"), "one\n").unwrap();
            git(&emb, &["add", "e.txt"]);
            git(&emb, &["commit", "-qm", "one"]);
            let recorded = head_hash(&emb);
            git(&repo, &["add", "emb"]);
            git(&repo, &["commit", "-qm", "embedded"]);
            fs::write(emb.join("e.txt"), "two\n").unwrap();
            git(&emb, &["commit", "-qam", "two"]);
            let moved = head_hash(&emb);

            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("emb among the unstaged changes", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "emb"))
            });
            d.settle();
            let unstaged: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .map(|r| r.working.unstaged.iter().map(|f| f.path.clone()).collect())
                .unwrap_or_default();
            assert_eq!(unstaged, ["dir/b.txt", "emb"]);
            d.click_label("emb");
            d.run_until("its diff", |app| !app.diff_loading);
            d.settle();
            assert!(!d.app.inspector_state.is_staged, "the unstaged diff");
            assert!(
                d.has_text_starting_with(&format!("-Subproject commit {recorded}"))
                    || d.has_text_starting_with(&format!("Subproject commit {recorded}")),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has("Stage Hunk"), "{:?}", d.visible_labels());
            assert!(!d.has("Discard Hunk"), "{:?}", d.visible_labels());

            // Discard on its row: said to stay, nothing moved inside it.
            d.click_label("Discard changes… emb");
            d.settle();
            d.click_label("Discard changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(
                status.starts_with(
                    "Discard failed: Nothing was discarded: 'emb' is an embedded repository"
                ) && status.contains(&format!("check out {} in it", &recorded[..7])),
                "{status}"
            );
            assert!(super::super::is_failure_status(&status), "{status}");
            assert_eq!(head_hash(&emb), moved);

            // Stage on its row: its commit, as `git add emb`.
            d.click_label("Stage emb");
            d.run_until("emb staged", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working.staged.iter().any(|f| f.path == "emb")
                        && !r.working.unstaged.iter().any(|f| f.path == "emb")
                })
            });
            assert_eq!(
                git_stdout(&repo, &["ls-files", "-s", "--", "emb"]).trim_end(),
                format!("160000 {moved} 0\temb")
            );
        }
    );
}

/// A repository at `dir` with the test identity, its first commit not made.
fn init_repo(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "CtrlGit Changes E2E"]);
    git(dir, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(dir, &["config", "core.autocrlf", "false"]);
}

/// A repository with one commit at `dir`.
fn repository_with_a_commit(dir: &Path, file: &str) -> String {
    init_repo(dir);
    fs::write(dir.join(file), "1\n").unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "-qm", "one"]);
    head_hash(dir)
}

/// The submodules of the repository shown, by path.
fn submodule_state<'a>(
    app: &'a CtrlGitApp,
    path: &str,
) -> Option<&'a ctrlgit_core::types::Submodule> {
    app.repo_state
        .as_ref()?
        .submodules
        .iter()
        .find(|s| s.path == path)
}

fn unstaged_listed(app: &CtrlGitApp, wanted: &[&str]) -> bool {
    app.repo_state.as_ref().is_some_and(|r| {
        wanted
            .iter()
            .all(|p| r.working.unstaged.iter().any(|f| f.path == *p))
    })
}

/// The questions of the three discards with every note at once (a nested repository, a
/// submodule at another commit, one with work inside, long paths), in the smallest window: the
/// dialog stays on screen with its Cancel, its text scrolling; it went past the window's top
/// and bottom (review 2026-11-26, M10).
#[test]
fn e2e_discard_questions_with_every_note_fit_a_small_window() {
    run_isolated!(
        "e2e_discard_questions_with_every_note_fit_a_small_window",
        |area| {
            let parent = super::dialogs::submodule_parent(area);
            let library = area.join("library");
            let second = head_hash(&library);
            git(
                &parent,
                &[
                    "submodule",
                    "add",
                    "-q",
                    library.to_str().unwrap(),
                    "deps/second-library-with-a-rather-long-folder-name",
                ],
            );
            git(&parent, &["commit", "-qm", "second lib"]);
            fs::write(
                parent.join("deps/second-library-with-a-rather-long-folder-name/lib.txt"),
                "work inside\n",
            )
            .unwrap();
            git(&parent.join("deps/lib"), &["checkout", "-q", &second]);
            repository_with_a_commit(
                &parent.join("tools/a-nested-repository-with-a-very-long-name-indeed"),
                "n.txt",
            );
            for i in 0..12 {
                fs::write(
                    parent.join(format!("some-untracked-file-number-{i:02}.txt")),
                    "x\n",
                )
                .unwrap();
            }
            let mut d = Driver::open(&parent);
            d.run_until("the submodules read", |app| {
                submodule_state(app, "deps/lib").is_some_and(|s| s.is_moved())
                    && submodule_state(app, "deps/second-library-with-a-rather-long-folder-name")
                        .is_some_and(|s| s.is_dirty())
            });
            d.settle_until_still();
            let mut problems = Vec::new();
            for size in [
                vec2(860.0, 600.0),
                vec2(800.0, 600.0) / ctrlgit_core::config::UI_ZOOM_BASE,
            ] {
                d.viewport = size;
                d.settle_until_still();
                let repo = d.app.repo_state.clone().unwrap();
                let unstaged = repo.working.unstaged.clone();
                let paths: Vec<String> = unstaged.iter().map(|f| f.path.clone()).collect();
                let actions = [
                    ("Discard Changes", DestructiveAction::DiscardFiles(paths)),
                    (
                        "Discard All Unstaged Changes",
                        DestructiveAction::DiscardUnstaged(unstaged),
                    ),
                    ("Discard All Changes", d.app.discard_all_action()),
                ];
                for (title, action) in actions {
                    let before = d.texts.clone();
                    d.app.request_destructive(action);
                    d.settle_until_still();
                    if d.dialog_title().as_deref() != Some(title) {
                        problems.push(format!("{size:?} {title}: opened {:?}", d.dialog_title()));
                        d.key(Key::Escape, Modifiers::NONE);
                        d.settle();
                        continue;
                    }
                    let (rect, _) = d.window(title).unwrap();
                    let screen = d.ctx.content_rect();
                    if !screen.contains_rect(rect.shrink(0.5)) {
                        problems.push(format!("{size:?} {title}: window {rect:?} past {screen:?}"));
                    }
                    let cancel_shown = d
                        .widget_matches("Cancel")
                        .iter()
                        .any(|w| rect.contains(w.center) && screen.contains(w.center));
                    if !cancel_shown {
                        problems.push(format!("{size:?} {title}: no visible Cancel"));
                    }
                    let overlay = d.overlay_problems(&before);
                    if !overlay.is_empty() {
                        problems.push(format!("{size:?} {title}: {overlay:?}"));
                    }
                    d.key(Key::Escape, Modifiers::NONE);
                    d.settle();
                    assert!(d.app.prompt_modal.is_none());
                }
            }
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// A submodule set to `ignore = dirty`, at another commit with work inside, which the refresh
/// does not read: the questions of *Discard All Unstaged* and of the graph's *Discard all*
/// promised it goes back to the commit recorded; it stays, with its work (review 2026-11-26,
/// B19). Not read is said: it goes back unless it has uncommitted changes.
#[test]
fn e2e_discard_questions_promise_nothing_of_a_submodule_not_read() {
    run_isolated!(
        "e2e_discard_questions_promise_nothing_of_a_submodule_not_read",
        |area| {
            let parent = super::dialogs::submodule_parent(area);
            let second = head_hash(&area.join("library"));
            git(
                &parent,
                &[
                    "config",
                    "-f",
                    ".gitmodules",
                    "submodule.deps/lib.ignore",
                    "dirty",
                ],
            );
            git(&parent, &["commit", "-qam", "ignore dirty"]);
            let sub = parent.join("deps/lib");
            git(&sub, &["checkout", "-q", &second]);
            fs::write(sub.join("lib.txt"), "work inside\n").unwrap();
            let mut d = Driver::open(&parent);
            d.click_label("Changes");
            d.run_until("deps/lib listed", |app| {
                unstaged_listed(app, &["deps/lib", "working.txt"])
            });
            d.settle_until_still();
            let unconditional = |d: &Driver| {
                d.texts.iter().any(|t| {
                    t.text.contains("records; with commits on no branch")
                        || t.text.contains("records (not to the")
                })
            };
            let said_not_read = |d: &Driver| {
                d.texts
                    .iter()
                    .any(|t| t.text.contains("unless it has uncommitted changes"))
            };
            let repo = d.app.repo_state.clone().unwrap();
            for action in [
                DestructiveAction::DiscardUnstaged(repo.working.unstaged.clone()),
                d.app.discard_all_action(),
            ] {
                d.app.request_destructive(action);
                d.settle_until_still();
                let title = d.dialog_title();
                assert!(
                    !unconditional(&d) && said_not_read(&d),
                    "{title:?} promises deps/lib goes back: {:?}",
                    d.texts
                        .iter()
                        .filter(|t| t.text.contains("deps/lib"))
                        .map(|t| t.text.clone())
                        .collect::<Vec<_>>()
                );
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
            assert_eq!(head_hash(&sub), second);
        }
    );
}

/// *Discard Changes* of a selection holding a nested repository and a submodule at another
/// commit: the question said the discard will be refused (the repository) and, below, that
/// the submodule goes back (review 2026-11-26, B24). A refused discard promises nothing else;
/// confirmed, nothing is done, as it says.
#[test]
fn e2e_a_refused_discard_promises_nothing_else() {
    run_isolated!("e2e_a_refused_discard_promises_nothing_else", |area| {
        let parent = super::dialogs::submodule_parent(area);
        let second = head_hash(&area.join("library"));
        git(&parent.join("deps/lib"), &["checkout", "-q", &second]);
        repository_with_a_commit(&parent.join("nested"), "n.txt");
        let mut d = Driver::open(&parent);
        d.run_until("the rows", |app| {
            unstaged_listed(app, &["deps/lib", "nested/", "working.txt"])
                && submodule_state(app, "deps/lib").is_some_and(|s| s.is_moved())
        });
        d.settle();
        d.app
            .request_destructive(DestructiveAction::DiscardFiles(vec![
                "deps/lib".into(),
                "nested/".into(),
                "working.txt".into(),
            ]));
        d.settle_until_still();
        let refused = d.has_text_starting_with(
            "'nested/' is a Git repository: CtrlGit does not delete repositories, so this discard can't run.",
        );
        let promised = d
            .texts
            .iter()
            .any(|t| t.text.contains("Submodule 'deps/lib' goes back"));
        assert!(refused, "the refusal is said");
        assert!(
            !promised,
            "the question says both that the discard is refused and that the submodule goes back"
        );
        // Refused by the working tree's read too: the button is off, a click does nothing.
        d.click_label("Discard changes");
        d.settle();
        assert!(d.app.prompt_modal.is_some(), "the refused discard ran");
        d.click_label("Cancel");
        d.settle();
        assert_eq!(head_hash(&parent.join("deps/lib")), second, "nothing done");
        assert!(parent.join("working.txt").is_file());
    });
}

/// A nested repository whose own settings run a command (a filter), in a repository: *Stage
/// all* asks about it, and offered *Stage as Embedded Repository* on, which the Stage then
/// refused (review 2026-11-26, B20). The question knows: the choice is off, with why, and the
/// rest still stages.
#[test]
fn e2e_stage_alls_question_never_offers_to_embed_an_untrusted_repository() {
    run_isolated!(
        "e2e_stage_alls_question_never_offers_to_embed_an_untrusted_repository",
        |area| {
            let repo = fixture_repo(area);
            let nested = repo.join("nested");
            repository_with_a_commit(&nested, "a.txt");
            fs::write(nested.join(".gitattributes"), "a.txt filter=evil\n").unwrap();
            git(
                &nested,
                &[
                    "config",
                    "filter.evil.clean",
                    "echo ran > ran-by-nested; cat",
                ],
            );
            let mut d = Driver::open(&repo);
            d.run_until("nested/ marked", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.is_nested_repository("nested/"))
            });
            d.click_label("Changes");
            d.settle();
            d.click_label("Stage all");
            d.run_until("the question", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::StageNestedRepositories { .. })
                )
            });
            d.settle_until_still();
            assert_eq!(
                d.enabled("Stage as Embedded Repository"),
                Some(false),
                "offered for a repository that runs commands of its own"
            );
            assert!(
                d.texts
                    .iter()
                    .any(|t| t.text.contains("settings of its own that run commands")),
                "why is said"
            );
            assert_eq!(d.enabled("Stage the Rest"), Some(true));
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(
                git_stdout(&repo, &["ls-files", "-s", "--", "nested"])
                    .trim()
                    .is_empty()
            );
            assert!(!nested.join("ran-by-nested").exists(), "its filter ran");
        }
    );
}

/// The right-click menu of a gitlink's row (an embedded repository at another commit, a
/// submodule at another commit with nothing inside), in the list and in the tree: the file
/// entries were on and failed (*Quick Stash File*: "did not create a stash") or did nothing
/// (review 2026-11-26, B23). They are off, and the row opens as the repository it is.
#[test]
fn e2e_file_entries_are_off_on_gitlink_rows() {
    run_isolated!("e2e_file_entries_are_off_on_gitlink_rows", |area| {
        let parent = super::dialogs::submodule_parent(area);
        let second = head_hash(&area.join("library"));
        git(&parent.join("deps/lib"), &["checkout", "-q", &second]);
        let emb = parent.join("emb");
        repository_with_a_commit(&emb, "e.txt");
        git(&parent, &["add", "emb"]);
        git(&parent, &["commit", "-qm", "embed"]);
        fs::write(emb.join("e.txt"), "2\n").unwrap();
        git(&emb, &["commit", "-qam", "e2"]);
        let mut d = Driver::open(&parent);
        d.click_label("Changes");
        d.run_until("the rows", |app| {
            unstaged_listed(app, &["deps/lib", "emb", "working.txt"])
        });
        d.settle_until_still();
        let file_entries = ["Quick Stash File", "Stash File…", "Edit in CtrlGit"];
        let mut problems = Vec::new();
        for (view, rows) in [
            ("Path View", ["emb", "deps/lib"]),
            ("Tree View", ["emb", "lib"]),
        ] {
            if d.has(view) {
                d.click_label(view);
                d.settle_until_still();
            }
            if view == "Tree View" && !d.has("lib") {
                d.click_label("deps");
                d.settle_until_still();
            }
            for path in rows {
                let pos = d
                    .text_center(path)
                    .unwrap_or_else(|| panic!("{view}: row {path} in {:?}", d.visible_labels()));
                d.click(pos);
                d.run_until("its diff", |app| !app.diff_loading);
                d.settle_until_still();
                d.click_with(pos, PointerButton::Secondary);
                d.settle_until_still();
                for entry in file_entries {
                    if d.enabled(entry) != Some(false) {
                        problems.push(format!("{view} {path}: {entry} {:?}", d.enabled(entry)));
                    }
                }
                let open = format!("{} Open Repository", Codicon::Folder.glyph());
                if !d.has(&open) || !d.has_text_starting_with("A repository's commit") {
                    problems.push(format!(
                        "{view} {path}: not said to be a repository's commit"
                    ));
                }
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
            // A file's row keeps its entries.
            let pos = d.text_center("working.txt").expect("row");
            d.click(pos);
            d.run_until("its diff", |app| !app.diff_loading);
            d.settle_until_still();
            d.click_with(pos, PointerButton::Secondary);
            d.settle_until_still();
            if d.enabled("Quick Stash File") != Some(true) {
                problems.push(format!("{view} working.txt: Quick Stash File off"));
            }
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
        }
        // A selection holding a submodule's row: the file entries of the selection are off too
        // (an embedded repository is told by its diff, of the one row selected).
        if d.has("Path View") {
            d.click_label("Path View");
            d.settle_until_still();
        }
        let sub = d.text_center("deps/lib").expect("deps/lib");
        d.click(sub);
        d.settle_until_still();
        let file = d.text_center("working.txt").expect("working.txt");
        d.ctrl_click(file);
        d.settle_until_still();
        d.click_with(file, PointerButton::Secondary);
        d.settle_until_still();
        if d.enabled("Quick Stash 2 Selected Files") != Some(false) {
            problems.push(format!(
                "a selection with deps/lib: Quick Stash 2 Selected Files {:?}",
                d.enabled("Quick Stash 2 Selected Files")
            ));
        }
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// Opens the Apply Patch dialog on `patch`, with the 3-way fallback as it opens (on), and
/// returns what *Test Patch Cleanliness* said.
fn test_patch_cleanliness(d: &mut Driver, patch: &Path) -> String {
    d.app.open_apply_patch_prompt();
    d.settle();
    if let Some(PromptModal::ApplyPatch { patch_path, .. }) = d.app.prompt_modal.as_mut() {
        *patch_path = patch.to_string_lossy().into_owned();
    }
    d.settle();
    d.click_label("Test Patch Cleanliness (apply --check)");
    d.run_until("the check", |app| {
        matches!(
            &app.prompt_modal,
            Some(PromptModal::ApplyPatch {
                checking: false,
                check_result: Some(_),
                ..
            })
        )
    });
    d.settle();
    match &d.app.prompt_modal {
        Some(PromptModal::ApplyPatch {
            check_result: Some(result),
            ..
        }) => match result {
            Ok(said) => format!("ok: {said}"),
            Err(said) => format!("err: {said}"),
        },
        _ => unreachable!(),
    }
}

/// Code review 2026-11-26, M6: *Apply Patch* (to the working copy, 3-way on as the dialog opens)
/// of a patch whose changes the branch already has, one file and two: `git apply --3way` exits 0
/// and writes "Applied patch to 'x' cleanly." while it changes nothing, and CtrlGit said "Applied
/// patch … cleanly. It is staged"; *Test Patch Cleanliness* said it applies with the 3-way merge.
/// Both say nothing is to apply (it applies in reverse).
#[test]
fn flowb_apply_patch_already_applied_says_nothing_changed() {
    run_isolated!(
        "flowb_apply_patch_already_applied_says_nothing_changed",
        |area| {
            let repo = fixture_repo(area);
            // One file: the change of `dir/b.txt` exported, then committed.
            let one = area.join("one.patch");
            fs::write(&one, git_stdout(&repo, &["diff"])).unwrap();
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").unwrap();
            let two = area.join("two.patch");
            fs::write(&two, git_stdout(&repo, &["diff"])).unwrap();
            git(&repo, &["commit", "-qam", "both"]);
            fs::write(repo.join("notes.txt"), "unrelated\n").unwrap();
            let head = head_hash(&repo);
            let mut d = Driver::open(&repo);
            d.run_until("the repository", super::hooks::idle);

            for patch in [&one, &two] {
                let check = test_patch_cleanliness(&mut d, patch);
                assert!(
                    check.starts_with("ok: Nothing to apply: the files already have"),
                    "{}: {check}",
                    patch.display()
                );
                d.click_label("Apply Patch");
                d.run_until("the patch job", jobs_and_their_refresh_done);
                d.settle();
                let status = status_text(&d.app);
                assert!(
                    status.contains("Nothing was applied from")
                        && !status.contains("cleanly")
                        && !status.contains("staged"),
                    "{}: {status}",
                    patch.display()
                );
                assert_eq!(head_hash(&repo), head);
                assert_eq!(
                    git_stdout(&repo, &["status", "--porcelain"]),
                    "?? notes.txt\n",
                    "nothing changed"
                );
            }
        }
    );
}

/// The confirmation of a discard opens at once with the list on screen, and its destructive
/// button stays off until the working tree's guard has read what the discard would do (the
/// restructuring's phase 2, decided by Matteo on 2026-11-30): a click on it meanwhile does
/// nothing. The read names what the list does not show (a broken repository it keeps, a file
/// marked Assume Unchanged); confirmed, the discard reads again and stops when a file appeared
/// since the question where it deletes, saying so; asked again, it goes, keeping what it named.
#[test]
fn e2e_discard_confirmation_waits_for_the_guard_and_names_what_the_list_does_not_show() {
    run_isolated!(
        "e2e_discard_confirmation_waits_for_the_guard_and_names_what_the_list_does_not_show",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("local.cfg"), "committed\n").unwrap();
            git(&repo, &["add", "local.cfg"]);
            git(&repo, &["commit", "-qm", "local settings"]);
            git(&repo, &["update-index", "--assume-unchanged", "local.cfg"]);
            fs::write(repo.join("local.cfg"), "my local settings\n").unwrap();
            fs::create_dir_all(repo.join("tools/broken/.git/objects/aa")).unwrap();
            fs::create_dir_all(repo.join("tools/broken/.git/refs")).unwrap();
            fs::write(
                repo.join("tools/broken/.git/objects/aa/object"),
                "an object",
            )
            .unwrap();
            fs::write(repo.join("tools/broken/work.txt"), "work\n").unwrap();
            fs::write(repo.join("tools/loose.txt"), "untracked\n").unwrap();
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            let rows = d
                .app
                .repo_state
                .as_ref()
                .map(|repo| repo.working.unstaged.clone())
                .unwrap_or_default();
            assert!(
                rows.iter().any(|row| row.path == "tools/loose.txt"),
                "{rows:?}"
            );

            // While the read is on its way (one whose answer never comes), the button is off.
            d.app.prompt_modal = Some(PromptModal::DestructiveConfirm {
                action: DestructiveAction::DiscardUnstaged(rows.clone()),
                read: GuardRead::Reading(u64::MAX),
            });
            d.settle();
            assert!(
                d.has("Checking what else the discard reaches\u{2026}"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Discard unstaged changes");
            assert!(d.app.prompt_modal.is_some(), "the click went through");
            assert!(repo.join("tools/loose.txt").exists());
            d.click_label("Cancel");
            d.settle();

            // The real read: the note names what the list does not show, the button turns on.
            d.app
                .request_destructive(DestructiveAction::DiscardUnstaged(rows.clone()));
            d.settle();
            let Some(PromptModal::DestructiveConfirm {
                read: GuardRead::Read(Ok(read)),
                ..
            }) = d.app.prompt_modal.clone()
            else {
                panic!("not read: {:?}", d.app.prompt_modal);
            };
            assert!(read.preview.loses("tools/loose.txt"), "{read:?}");
            let note = read.note.unwrap_or_default();
            assert!(
                note.contains("'tools/broken/'") && note.contains("'local.cfg'"),
                "{note}"
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("'tools/broken/'")),
                "{:?}",
                d.visible_labels()
            );

            // A file saved where the discard deletes after the question: it stops, and says so.
            fs::write(repo.join("tools/since.txt"), "saved after the question\n").unwrap();
            d.click_label("Discard unstaged changes");
            d.run_until("the discard to stop", |app| {
                app.status_message
                    .as_ref()
                    .is_some_and(|(message, _)| message.contains("changed since the question"))
            });
            assert!(repo.join("tools/since.txt").exists());
            assert!(repo.join("tools/loose.txt").exists());

            // Asked again, it goes, and keeps what it named.
            d.app
                .request_destructive(DestructiveAction::DiscardUnstaged(rows));
            d.settle();
            d.click_label("Discard unstaged changes");
            // The whole job and its refresh, not the files gone: with the bin on they go to the bin
            // one by one before `git restore` runs, which then writes `.git/index.lock`. The test
            // ended with it still running, and on macOS its lock was left in the area as the area
            // was removed (CI, 0.34 phase 4b).
            d.run_until("the discard and its refresh", |app| {
                jobs_and_their_refresh_done(app)
                    && !repo.join("tools/loose.txt").exists()
                    && !repo.join("tools/since.txt").exists()
            });
            assert!(repo.join("tools/broken/work.txt").is_file());
            assert_eq!(
                fs::read_to_string(repo.join("local.cfg")).unwrap(),
                "my local settings\n"
            );
        },
    );
}

/// Class 9 of the invariant generator, Matteo's answer of 05/12/2026: a committed folder (`out/`)
/// the user replaced with a file the repository ignores. The list shows only `out/x.txt`
/// deleted; its discard, with the bin on, puts the file `out` in the bin to write the folder
/// back. The question names it as an ignored file no list shows, before the button turns on, and
/// the discard does as it said.
#[test]
fn e2e_a_discard_question_names_an_ignored_file_where_git_puts_back_a_folder() {
    run_isolated!(
        "e2e_a_discard_question_names_an_ignored_file_where_git_puts_back_a_folder",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join(".gitignore"), "out\n").unwrap();
            fs::create_dir_all(repo.join("out")).unwrap();
            fs::write(repo.join("out/x.txt"), "x\n").unwrap();
            git(&repo, &["add", "-f", ".gitignore", "out/x.txt"]);
            git(&repo, &["commit", "-qm", "out"]);
            fs::remove_dir_all(repo.join("out")).unwrap();
            fs::write(repo.join("out"), "the user's own file\n").unwrap();
            let mut d = Driver::open(&repo);
            assert!(d.app.config.discard_to_trash, "the bin is on by default");
            d.click_label("Changes");
            d.context_click_label("x.txt");
            d.click_label("Discard Changes...");
            d.run_until("the guard's read", |app| {
                matches!(
                    &app.prompt_modal,
                    Some(PromptModal::DestructiveConfirm {
                        read: GuardRead::Read(_),
                        ..
                    })
                )
            });
            let bin = ctrlgit_core::trash::bin_name();
            let said = format!(
                "'out' is an ignored file where git puts back a folder, and no list of changes \
                 shows it: it goes to the {bin} first."
            );
            assert!(
                d.visible_labels().iter().any(|label| label.contains(&said)),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Discard changes");
            // With its job and refresh: `git restore` writes the index after the file (phase 4b).
            d.run_until("the folder to come back", |app| {
                jobs_and_their_refresh_done(app) && repo.join("out/x.txt").is_file()
            });
            let binned: Vec<String> = fs::read_dir(ctrlgit_core::trash::stand_in_folder())
                .expect("the tests' bin")
                .flatten()
                .flat_map(|operation| fs::read_dir(operation.path()).into_iter().flatten())
                .flatten()
                .map(|item| fs::read_to_string(item.path()).unwrap_or_default())
                .collect();
            assert_eq!(binned, ["the user's own file\n"]);
            let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        },
    );
}

/// Counter-review of `3407cef`: a file saved after the list was read, where a discard deletes,
/// is in the read the confirmation shows; the check after the question compares with that read,
/// so the question names it ("the list does not show it"), and the discard then deletes it as
/// said.
#[test]
fn e2e_a_discard_confirmation_names_what_the_list_does_not_show_yet() {
    run_isolated!(
        "e2e_a_discard_confirmation_names_what_the_list_does_not_show_yet",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("scratch.txt"), "untracked\n").unwrap();
            // A folder the list shows file by file, which git cleans whole: never named as
            // something the list does not show (counter-review of `37e1156`).
            fs::create_dir_all(repo.join("drafts/more")).unwrap();
            fs::write(repo.join("drafts/one.md"), "draft\n").unwrap();
            fs::write(repo.join("drafts/more/two.md"), "draft\n").unwrap();
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("scratch.txt listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "scratch.txt"))
            });
            let rows = d
                .app
                .repo_state
                .as_ref()
                .map(|repo| repo.working.unstaged.clone())
                .unwrap_or_default();
            // Saved after the list was read, before the click.
            fs::write(repo.join("late.txt"), "not in the list yet\n").unwrap();
            d.app
                .request_destructive(DestructiveAction::DiscardUnstaged(rows));
            d.settle();
            let Some(PromptModal::DestructiveConfirm {
                read: GuardRead::Read(Ok(read)),
                ..
            }) = d.app.prompt_modal.clone()
            else {
                panic!("not read: {:?}", d.app.prompt_modal);
            };
            let note = read.note.unwrap_or_default();
            assert!(
                note.contains("the list does not show it: 'late.txt'."),
                "{note}"
            );
            assert!(!note.contains("drafts"), "{note}");
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("'late.txt'")),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Discard unstaged changes");
            // The bin takes them one by one (`late.txt` before `scratch.txt`): waited for all,
            // or a loaded machine sees the first gone and the second not yet (Windows
            // verification of 2026-12-02); and the job with its refresh, as `git restore` runs
            // after the bin and writes `.git/index.lock` (phase 4b).
            d.run_until("the discard and its refresh", |app| {
                jobs_and_their_refresh_done(app)
                    && !repo.join("late.txt").exists()
                    && !repo.join("scratch.txt").exists()
                    && !repo.join("drafts").exists()
            });
        },
    );
}

/// The answer of a guard's read whose dialog was closed before it came is dropped, not kept in
/// egui's memory for the rest of the session (counter-review of `3407cef`).
#[test]
fn e2e_a_guard_read_answered_after_its_dialog_closed_is_dropped() {
    run_isolated!(
        "e2e_a_guard_read_answered_after_its_dialog_closed_is_dropped",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.app
                .request_destructive(DestructiveAction::DiscardFiles(vec!["dir/b.txt".into()]));
            let Some(PromptModal::DestructiveConfirm {
                read: GuardRead::Reading(id),
                ..
            }) = d.app.prompt_modal.clone()
            else {
                panic!("not reading: {:?}", d.app.prompt_modal);
            };
            // Closed before the answer comes.
            d.app.prompt_modal = None;
            d.settle();
            assert_eq!(d.app.reads_pending, 0);
            let kept = d.app.repaint.data(|data| {
                data.get_temp::<Option<prompt_modal::GuardAnswer>>(prompt_modal::guard_read_id(id))
            });
            assert!(kept.is_none(), "the answer is still kept");
        },
    );
}

/// Code review 2026-12-01, M4: a discard whose rows are only files of a bare repository the
/// list shows (`remote.git/HEAD`) loses nothing: its question says why with the button off, as
/// for a nested repository, instead of a button on and then *Discard failed: Nothing was
/// discarded*. A click on the button does nothing.
#[test]
fn e2e_a_discard_of_only_a_kept_repositorys_files_is_refused_in_the_question() {
    run_isolated!(
        "e2e_a_discard_of_only_a_kept_repositorys_files_is_refused_in_the_question",
        |area| {
            let repo = fixture_repo(area);
            git(
                area,
                &[
                    "init",
                    "-q",
                    "--bare",
                    repo.join("remote.git").to_str().unwrap(),
                ],
            );
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("the bare repository's files listed", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working
                        .unstaged
                        .iter()
                        .any(|f| f.path == "remote.git/HEAD")
                })
            });
            d.settle();
            let hooks: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .working
                .unstaged
                .iter()
                .filter(|f| f.path.starts_with("remote.git/hooks/"))
                .map(|f| f.path.clone())
                .collect();
            for action in [
                DestructiveAction::DiscardFiles(vec!["remote.git/HEAD".into()]),
                DestructiveAction::DiscardFiles(hooks),
            ] {
                let label = prompt_modal::destructive_question(&action).1;
                d.app.request_destructive(action.clone());
                d.settle();
                let refusal = match &d.app.prompt_modal {
                    Some(PromptModal::DestructiveConfirm {
                        read: GuardRead::Read(Ok(read)),
                        ..
                    }) => read.preview.refusal.clone(),
                    other => panic!("not read: {other:?}"),
                };
                let refusal = refusal.unwrap_or_else(|| panic!("{action:?}: not refused"));
                assert!(
                    refusal.starts_with(
                        "Nothing was discarded: 'remote.git/' stayed: it is a bare Git repository"
                    ),
                    "{refusal}"
                );
                // Said before the click, in the present (review of the 0.33, minor 19).
                assert!(
                    d.has_text_starting_with("'remote.git/' stays: it is a bare Git repository")
                );
                assert!(d.has_text_starting_with("This discard can't run as things are"));
                assert!(!d.has_text_starting_with("Nothing was discarded"));
                assert_eq!(d.enabled(label), Some(false), "{action:?}");
                d.click_label(label);
                d.settle();
                assert!(d.app.prompt_modal.is_some(), "{action:?}: the button ran");
                d.click_label("Cancel");
                d.settle();
            }
            assert!(repo.join("remote.git/HEAD").is_file());
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );
        }
    );
}

/// Code review 2026-12-01, B4: *Discard all the unstaged changes* counts apart the rows in a
/// repository the discard keeps (a bare repository's files the list shows), once the read is
/// here; the rest goes and the repository stays.
#[test]
fn e2e_discard_all_of_the_list_counts_apart_the_files_of_a_repository_that_stays() {
    run_isolated!(
        "e2e_discard_all_of_the_list_counts_apart_the_files_of_a_repository_that_stays",
        |area| {
            let repo = fixture_repo(area);
            git(
                area,
                &[
                    "init",
                    "-q",
                    "--bare",
                    repo.join("remote.git").to_str().unwrap(),
                ],
            );
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("the bare repository's files listed", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working
                        .unstaged
                        .iter()
                        .any(|f| f.path == "remote.git/HEAD")
                })
            });
            d.settle();
            let files = d.app.repo_state.as_ref().unwrap().working.unstaged.clone();
            let kept = files
                .iter()
                .filter(|f| f.path.starts_with("remote.git/"))
                .count();
            assert!(kept > 1 && kept < files.len(), "{files:?}");
            d.app
                .request_destructive(DestructiveAction::DiscardUnstaged(files.clone()));
            d.settle();
            let counted = format!(
                "Discard all the unstaged changes ({} file(s), {kept} of them in repositories that stay)?",
                files.len()
            );
            assert!(
                d.has_text_starting_with(&counted),
                "{counted}: {:?}",
                d.visible_labels()
            );
            d.click_label("Discard unstaged changes");
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            assert_eq!(fs::read_to_string(repo.join("dir/b.txt")).unwrap(), "bee\n");
            assert!(repo.join("remote.git/HEAD").is_file());
            let status = status_text(&d.app);
            assert!(
                status.starts_with("Discarded the other changes"),
                "{status}"
            );
        }
    );
}

/// `count` files of each kind, committed: `u..` changed, `s..` changed and staged, `i..` marked
/// assume-unchanged (the Locally Ignored Files list).
fn changes_of_each_list(area: &Path, name: &str, count: usize) -> PathBuf {
    let repo = area.join(name);
    fs::create_dir_all(&repo).expect("create the repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    let files = |kind: char| (0..count).map(move |index| format!("{kind}{index:02}.txt"));
    for file in files('u').chain(files('s')).chain(files('i')) {
        fs::write(repo.join(&file), "one\n").expect("write a file");
    }
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    for file in files('u').chain(files('s')) {
        fs::write(repo.join(&file), "two\n").expect("change a file");
    }
    let staged: Vec<String> = files('s').collect();
    let mut add = vec!["add", "--"];
    add.extend(staged.iter().map(String::as_str));
    git(&repo, &add);
    let ignored: Vec<String> = files('i').collect();
    let mut assume = vec!["update-index", "--assume-unchanged", "--"];
    assume.extend(ignored.iter().map(String::as_str));
    git(&repo, &assume);
    canonical_path(&repo).expect("canonicalize the repository")
}

/// One turn of the wheel where the pointer is, `dy` points up (a negative one goes down), and
/// the frames that take the list there: egui scrolls smoothly.
fn wheel_on_list(d: &mut Driver, dy: f32) {
    let delta = d.pixels_for_points(vec2(0.0, dy));
    d.step(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    }]);
    for _ in 0..20 {
        d.step(Vec::new());
    }
}

/// Matteo, 2026-12-01: in a list long enough to scroll, egui's scroll bar comes up over the end
/// of the rows when the pointer nears it, and takes the click meant for + or −. The buttons at
/// the end of the rows of the Unstaged, Staged and Locally Ignored lists are never under the
/// scroll bar, and stay where they are whether the list scrolls or not, in both views.
#[test]
fn e2e_the_row_buttons_of_the_changes_lists_stay_clear_of_the_scroll_bar() {
    run_isolated!(
        "e2e_the_row_buttons_of_the_changes_lists_stay_clear_of_the_scroll_bar",
        |area| {
            // Where each kind of button is, per view: the same with 2 files as with 60.
            let mut places: Vec<(bool, &str, f32)> = Vec::new();
            for (name, count) in [("few", 2), ("many", 60)] {
                let repo = changes_of_each_list(area, name, count);
                let mut d = Driver::open(&repo);
                d.run_until("the three lists", |app| {
                    app.repo_state.as_ref().is_some_and(|r| {
                        r.working.unstaged.len() == count
                            && r.working.staged.len() == count
                            && r.working.assume_unchanged.len() == count
                    })
                });
                let last = format!("{:02}", count - 1);
                let mut list_point = None;
                for tree in [false, true] {
                    d.app.config.files_tree_view = tree;
                    d.app.inspector_state.tree_mode = tree;
                    open_working_changes(&mut d.app);
                    d.settle();
                    let rect = |d: &Driver, label: &str| -> Rect {
                        match d.widget_matches(label).as_slice() {
                            [only] => only.rect,
                            other => panic!(
                                "{} widgets `{label}` (tree: {tree}); visible: {:?}",
                                other.len(),
                                d.visible_labels()
                            ),
                        }
                    };
                    // The pointer on the list, at its top, then by its right edge, where the
                    // bar widens. The point on the list is the one of the first view.
                    let on_list = *list_point.get_or_insert_with(|| {
                        let first = rect(&d, "Stage u00.txt");
                        pos2(first.left() - 120.0, first.center().y)
                    });
                    hover(&mut d, on_list);
                    for _ in 0..10 {
                        wheel_on_list(&mut d, 2000.0);
                    }
                    d.settle_until_still();
                    let first = rect(&d, "Stage u00.txt");
                    let near_edge = pos2(first.right() + 12.0, first.center().y);
                    hover(&mut d, near_edge);
                    if count > 2 {
                        assert!(
                            !d.scroll_bars.is_empty(),
                            "60 files of each kind scroll (tree: {tree})"
                        );
                    }
                    let mut check = |d: &Driver, kind: &'static str, label: &str| {
                        let button = rect(d, label);
                        for bar in &d.scroll_bars {
                            let overlap = button.intersect(*bar);
                            assert!(
                                overlap.width() <= 0.0 || overlap.height() <= 0.0,
                                "`{label}` {button:?} is under a scroll bar {bar:?} (tree: {tree})"
                            );
                        }
                        match places.iter().find(|(t, k, _)| *t == tree && *k == kind) {
                            Some((_, _, x)) => assert!(
                                (button.left() - x).abs() < 0.5,
                                "`{label}` at x {} in the list of {count}, {x} in the short one \
                                 (tree: {tree})",
                                button.left()
                            ),
                            None => places.push((tree, kind, button.left())),
                        }
                    };
                    check(&d, "stage", "Stage u00.txt");
                    check(&d, "discard", "Discard changes… u00.txt");
                    check(&d, "stage all", "Stage all");
                    // The title beside the section's buttons is whole where it fits.
                    let title = format!("Unstaged Files ({count})");
                    assert!(d.has(&title), "{title}: {:?}", d.visible_labels());
                    // Further down: each button brought into view by the wheel.
                    let unstage = format!("Unstage s{last}.txt");
                    let ignored = format!("Restore normal tracking i{last}.txt");
                    let unstage_all = "Unstage all".to_string();
                    for (kind, label) in [
                        ("unstage all", &unstage_all),
                        ("unstage", &unstage),
                        ("ignored", &ignored),
                    ] {
                        hover(&mut d, on_list);
                        for _ in 0..200 {
                            if !d.widget_matches(label).is_empty() {
                                break;
                            }
                            wheel_on_list(&mut d, -150.0);
                        }
                        // Up from the bottom edge of the list, where it came into view.
                        wheel_on_list(&mut d, -120.0);
                        d.settle_until_still();
                        let button = rect(&d, label);
                        hover(&mut d, pos2(button.right() + 12.0, button.center().y));
                        check(&d, kind, label);
                    }
                }
                if count > 2 {
                    // A click on the right end of −, the pointer by the bar, unstages the file.
                    let unstage = format!("Unstage s{last}.txt");
                    hover(&mut d, list_point.expect("a point on the list"));
                    for _ in 0..200 {
                        if !d.widget_matches(&unstage).is_empty() {
                            break;
                        }
                        wheel_on_list(&mut d, 150.0);
                    }
                    wheel_on_list(&mut d, 120.0);
                    d.settle_until_still();
                    let button = match d.widget_matches(&unstage).as_slice() {
                        [only] => only.rect,
                        _ => panic!("`{unstage}`: {:?}", d.visible_labels()),
                    };
                    d.click(pos2(button.right() - 1.0, button.center().y));
                    let path = format!("s{last}.txt");
                    d.run_until("the file unstaged", |app| {
                        app.repo_state
                            .as_ref()
                            .is_some_and(|r| r.working.staged.iter().all(|f| f.path != path))
                    });
                    assert!(!is_staged(&repo, &path));
                }
            }
        }
    );
}

/// Counter-review 2026-12-01: with several files selected, the Unstaged header's buttons, laid
/// out from the right, grew past the left edge of a narrow inspector and pushed its content under
/// the graph. Their labels are chosen by measuring them, and a selection's buttons give way when
/// even the shortest do not fit: the header, the rows and the commit box stay in the inspector.
#[test]
fn e2e_section_buttons_of_a_selection_stay_inside_a_narrow_inspector() {
    run_isolated!(
        "e2e_section_buttons_of_a_selection_stay_inside_a_narrow_inspector",
        |area| {
            let repo = changes_of_each_list(area, "selection", 3);
            let mut d = Driver::open(&repo);
            d.run_until("the lists", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.len() == 3 && r.working.staged.len() == 3)
            });
            let header_labels = [
                "Stage all",
                "Discard all",
                "Discard",
                "\u{E3D4} All",
                "\u{E4F6} All",
                "Stage (3)",
                "Discard (3)",
                "+ (3)",
                "\u{E4F6} (3)",
                "Unstage all",
                "- All",
                "Unstage (3)",
                "Sel (3)",
                "Stage u00.txt",
                "Unstage s00.txt",
                "Commit Message",
            ];
            for width in [312.7, 260.0, 200.0] {
                d.app.config.inspector_width = width;
                open_working_changes(&mut d.app);
                d.app.inspector_state.selected_files =
                    ["u00.txt", "u01.txt", "u02.txt"].map(String::from).into();
                d.app.inspector_state.selected_staged_files =
                    ["s00.txt", "s01.txt", "s02.txt"].map(String::from).into();
                d.settle_until_still();
                let panel = Rect::from_min_max(
                    pos2(d.viewport.x - width - 2.0, 0.0),
                    pos2(d.viewport.x + 0.5, d.viewport.y),
                );
                let mut seen = Vec::new();
                for label in header_labels {
                    for widget in d.widget_matches(label) {
                        seen.push(label);
                        assert!(
                            panel.contains_rect(widget.rect),
                            "inspector {width}: `{label}` {:?} outside the inspector {panel:?}",
                            widget.rect
                        );
                    }
                }
                for label in ["Stage u00.txt", "Unstage s00.txt"] {
                    assert!(
                        seen.contains(&label),
                        "inspector {width}: {:?}",
                        d.visible_labels()
                    );
                }
                if width > 300.0 {
                    assert!(
                        seen.iter().any(|l| ["Stage (3)", "+ (3)"].contains(l))
                            && seen.iter().any(|l| ["Unstage (3)", "Sel (3)"].contains(l)),
                        "inspector {width}: the selections' buttons: {seen:?}"
                    );
                }
                // At 200 the commit box's Sign-off / Sign / Push row is squeezed, with or without
                // a selection: a problem of its own, not of the lists.
                if width > 200.0 {
                    let problems = d.layout_problems();
                    assert!(problems.is_empty(), "inspector {width}: {problems:#?}");
                }
            }
        }
    );
}

/// *Open This Version* in a commit's file menu shows the file as the commit has it, read-only;
/// the editors' entries say they open the working tree's file (interface review 0.33, B3).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn history_file_as_committed__e2e_open_this_version_from_the_file_menu_edits_nothing() {
    run_isolated!(
        "history_file_as_committed__e2e_open_this_version_from_the_file_menu_edits_nothing",
        |area| {
            let repo = fixture_repo(area);
            // The working tree's a.txt says something else than the commit's.
            fs::write(repo.join("a.txt"), "changed since\n").expect("edit a.txt");
            let mut d = Driver::open(&repo);
            d.click_label("second");
            d.run_until("the commit's files", |app| app.commit_detail.is_some());
            d.settle();
            d.context_click_label("a.txt");
            d.settle();
            assert!(d.has("Edit Working-Tree File"), "{:?}", d.visible_labels());
            assert!(!d.has("Edit in CtrlGit"));
            d.click_label("Open This Version");
            d.run_until("the diff", |app| app.inspector_state.diff_content.is_some());
            d.settle();
            assert!(d.app.diff_file_mode, "the file is shown whole");
            assert!(d.has("two"), "{:?}", d.visible_labels());
            assert!(!d.has("changed since"), "not the working tree's file");
            assert!(d.app.editors.is_empty(), "a committed file is not edited");
        }
    );
}

/// The palette's archive export says what it exports: the current branch, or the commit
/// selected in the graph, which it then exports (interface review 0.33, B3).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn patch_export_archive__e2e_the_palette_exports_the_commit_selected() {
    run_isolated!(
        "patch_export_archive__e2e_the_palette_exports_the_commit_selected",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.settle();
            assert_eq!(
                PaletteCommand::ExportArchive.title_in(&d.app.palette_context()),
                "Git: Export Current Branch as Archive (.zip / .tar.gz)…"
            );
            d.click_label("base");
            d.run_until("the commit selected", |app| app.commit_detail.is_some());
            d.settle();
            assert_eq!(
                PaletteCommand::ExportArchive.title_in(&d.app.palette_context()),
                crate::modals::command_palette::EXPORT_SELECTED_COMMIT_ARCHIVE
            );
            d.app.execute_palette_command(PaletteCommand::ExportArchive);
            d.settle();
            match &d.app.prompt_modal {
                Some(PromptModal::ExportArchive { tree_ish, .. }) => assert_eq!(tree_ish, &base),
                _ => panic!("expected Export Archive"),
            }
        }
    );
}

/// *Local Ignore* acts on every file selected, as the menu's title counts them (interface
/// review 0.33, B6: it acted on the file clicked alone).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn changes_mark_locally_ignored__local_ignore_acts_on_the_whole_selection() {
    run_isolated!(
        "changes_mark_locally_ignored__local_ignore_acts_on_the_whole_selection",
        |area| {
            let repo = fixture_repo(area);
            for i in 1..=3 {
                fs::write(repo.join(format!("f{i}.txt")), format!("initial {i}\n")).unwrap();
            }
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "three files"]);
            for i in 1..=3 {
                fs::write(repo.join(format!("f{i}.txt")), format!("modified {i}\n")).unwrap();
            }
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("the three files modified", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.len() >= 3)
            });
            d.settle();
            d.app.inspector_state.selected_files.clear();
            for p in ["f1.txt", "f2.txt"] {
                d.app.inspector_state.selected_files.insert(p.to_string());
            }
            d.settle();
            d.context_click_label("f1.txt");
            d.click_label("Local Ignore: 2 Files");
            d.click_label("Assume Unchanged (--assume-unchanged)");
            d.run_until("both files assumed unchanged", |_| {
                let listed = git_stdout(&repo, &["ls-files", "-v"]);
                listed.lines().any(|l| l == "h f1.txt") && listed.lines().any(|l| l == "h f2.txt")
            });
            assert!(
                git_stdout(&repo, &["ls-files", "-v"])
                    .lines()
                    .any(|l| l == "H f3.txt")
            );
        }
    );
}

/// The targeted review of 0.33, minor 28: with a new file in the selection, *Local Ignore*
/// counts and marks the files the index has (git refused the whole command for the new one,
/// and none was marked); on the new file alone it is not offered.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn changes_mark_locally_ignored__a_new_file_in_the_selection_is_left_out() {
    run_isolated!(
        "changes_mark_locally_ignored__a_new_file_in_the_selection_is_left_out",
        |area| {
            let repo = fixture_repo(area);
            for i in 1..=2 {
                fs::write(repo.join(format!("f{i}.txt")), format!("initial {i}\n")).unwrap();
            }
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "two files"]);
            for i in 1..=2 {
                fs::write(repo.join(format!("f{i}.txt")), format!("modified {i}\n")).unwrap();
            }
            fs::write(repo.join("new.txt"), "new\n").unwrap();
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("the files listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "new.txt"))
            });
            d.settle();
            // The new file alone: nothing to mark.
            d.app.inspector_state.selected_files.clear();
            d.settle();
            d.context_click_label("new.txt");
            assert!(d.has("Copy Relative Path"), "{:?}", d.visible_labels());
            assert!(
                !d.has("Local Ignore (update-index)"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            for p in ["f1.txt", "f2.txt", "new.txt"] {
                d.app.inspector_state.selected_files.insert(p.to_string());
            }
            d.settle();
            d.context_click_label("f1.txt");
            assert!(!d.has("Local Ignore: 3 Files"));
            d.click_label("Local Ignore: 2 Files");
            d.click_label("Assume Unchanged (--assume-unchanged)");
            d.run_until("both files assumed unchanged", |_| {
                let listed = git_stdout(&repo, &["ls-files", "-v"]);
                listed.lines().any(|l| l == "h f1.txt") && listed.lines().any(|l| l == "h f2.txt")
            });
            assert!(git_stdout(&repo, &["ls-files", "--others"]).contains("new.txt"));
        }
    );
}

/// A file's menu copies its relative and its full path, and says so in the status bar, as the
/// Files tab does; *Reveal in File Manager* says what it opened in one way from every place
/// (interface review 0.33, X13 and X14).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_context_menus__a_files_menu_copies_both_paths_and_says_so() {
    run_isolated!(
        "app_context_menus__a_files_menu_copies_both_paths_and_says_so",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.settle();
            let row = d.target("b.txt").expect("the row of b.txt");
            d.click_with(row, PointerButton::Secondary);
            d.click_label("Copy Relative Path");
            d.settle();
            assert_eq!(status_text(&d.app), "Copied the relative path: dir/b.txt");
            d.click_with(row, PointerButton::Secondary);
            d.click_label("Copy Full Path");
            d.settle();
            let said = status_text(&d.app);
            assert!(
                said.starts_with("Copied the full path: ") && said.ends_with("b.txt"),
                "{said}"
            );
            assert!(
                std::path::Path::new(said.trim_start_matches("Copied the full path: "))
                    .is_absolute()
            );
            // One message for the repository's folder, whichever entry reveals it.
            let root = d.app.repo_root.clone();
            d.app.reveal_path_in_folder(&root);
            assert_eq!(
                status_text(&d.app),
                "Opened in the file manager: the repository's folder"
            );
        }
    );
}

/// The targeted review of 0.33, I2: a clone made where a committed file `f` stood is listed
/// ` T f`, and `git add` would record its commit with no `.gitmodules`. Stage of its row and
/// Stage all ask first, as for a nested repository; nothing runs before the answer, and leaving
/// it out stages the rest only.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn changes_stage__a_clone_where_a_committed_file_was_asks_before_staging() {
    run_isolated!(
        "changes_stage__a_clone_where_a_committed_file_was_asks_before_staging",
        |area| {
            let inner = area.join("inner");
            fs::create_dir_all(&inner).unwrap();
            git(&inner, &["init", "-q", "-b", "main"]);
            git(&inner, &["config", "user.name", "Inner"]);
            git(&inner, &["config", "user.email", "inner@example.invalid"]);
            git(&inner, &["commit", "-q", "--allow-empty", "-m", "inner"]);
            let repo = fixture_repo(area);
            fs::write(repo.join("f"), "x\n").unwrap();
            git(&repo, &["add", "f"]);
            git(&repo, &["commit", "-qm", "f"]);
            fs::remove_file(repo.join("f")).unwrap();
            git(
                area,
                &[
                    "clone",
                    "-q",
                    inner.to_str().unwrap(),
                    repo.join("f").to_str().unwrap(),
                ],
            );
            let mut d = Driver::open(&repo);
            d.run_until("f listed as a repository where a file was", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.nested_where_files_were == ["f"])
            });
            d.click_label("Changes");
            d.settle();

            // Its row's Stage.
            d.app.stage_paths(vec!["f".to_string()]);
            d.run_until("the question", |app| {
                app.reads_pending == 0 && super::hooks::idle(app)
            });
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Stage a Git Repository"));
            assert!(
                d.has_text_starting_with("'f' is a Git repository of its own"),
                "{:?}",
                d.visible_labels()
            );
            // The index has its name: `.gitignore` would leave it listed and `git submodule
            // add` refuses it, so neither is offered (the counter-review of 0.33 phase 10b).
            assert!(
                d.has_text_starting_with("Left out, it stays listed as the file it replaced"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.has_text_starting_with("To record where it comes from too"));
            assert!(
                !d.visible_labels()
                    .iter()
                    .any(|l| l.contains("Add as Submodule")),
                "{:?}",
                d.visible_labels()
            );
            d.key(egui::Key::Escape, egui::Modifiers::NONE);
            d.settle();
            assert!(d.dialog_title().is_none());

            // Stage all.
            d.click_label("Stage all");
            d.run_until("the question", |app| {
                app.reads_pending == 0 && super::hooks::idle(app)
            });
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Stage a Git Repository"));
            assert!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"])
                    .trim()
                    .is_empty(),
                "nothing runs before the answer"
            );
            d.click_label("Stage the Rest");
            d.run_until("the stage and its check", jobs_and_their_refresh_done);
            assert_eq!(
                status_text(&d.app),
                "Staged 1 file(s); 'f' left out, not staged"
            );
            assert_eq!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"]).trim(),
                "dir/b.txt"
            );
            assert!(
                git_stdout(&repo, &["ls-files", "-s", "f"]).starts_with("100644"),
                "no gitlink recorded"
            );
        },
    );
}

/// A file replaced by a clone (` T f`) and discarded: the guard refuses before the click, and the
/// question says so in one sentence in the present in place of what the discard would do, with
/// no promise of the bin above the reason (review of the 0.33, minor 19: *The files as they are
/// now go to the Trash* above *Nothing was discarded: 'f/' stayed…*, the button off).
#[test]
fn changes_discard__e2e_a_refusal_known_before_the_click_is_said_in_the_present() {
    run_isolated!(
        "changes_discard__e2e_a_refusal_known_before_the_click_is_said_in_the_present",
        |area| {
            let repo = fixture_repo(area);
            let clone = area.join("clone");
            fs::create_dir_all(&clone).unwrap();
            git(&clone, &["init", "-q", "-b", "main"]);
            git(&clone, &["config", "user.name", "N"]);
            git(&clone, &["config", "user.email", "n@example.invalid"]);
            fs::write(clone.join("x.txt"), "x\n").unwrap();
            git(&clone, &["add", "-A"]);
            git(&clone, &["commit", "-qm", "nested"]);
            fs::remove_file(repo.join("a.txt")).unwrap();
            fs::rename(&clone, repo.join("a.txt")).unwrap();
            let mut d = Driver::open(&repo);
            d.run_until("the type change read", |app| {
                !app.is_refreshing
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.working
                            .unstaged
                            .iter()
                            .any(|f| f.path == "a.txt" && f.status == "T")
                    })
            });
            d.settle();
            let action = DestructiveAction::DiscardFiles(vec!["a.txt".into()]);
            let label = prompt_modal::destructive_question(&action).1;
            d.app.request_destructive(action);
            d.run_until("the guard's read", |app| {
                matches!(
                    &app.prompt_modal,
                    Some(PromptModal::DestructiveConfirm {
                        read: GuardRead::Read(_),
                        ..
                    })
                )
            });
            d.settle();
            let drawn = d.visible_labels().join("\n");
            assert!(
                drawn.contains("This discard can't run as things are, and nothing is changed."),
                "{drawn}"
            );
            assert!(
                drawn.contains("'a.txt/' stays: it is a folder where git has a file"),
                "{drawn}"
            );
            for promise in [
                "go to the",
                "Discard the unstaged changes",
                "will be deleted",
                "Nothing was discarded",
                "stayed",
            ] {
                assert!(!drawn.contains(promise), "{promise}: {drawn}");
            }
            assert_eq!(d.enabled(label), Some(false));
            d.click_label("Cancel");
            d.settle();
            assert!(repo.join("a.txt/.git").is_dir(), "the clone stays");
        }
    );
}

/// With the bin on, the untracked files a discard reaches go there with the rest: the question
/// says they are removed, not deleted beside the bin's promise (review of the 0.33, minor 19:
/// *untracked files among them will be deleted* beside *go to the Recycle Bin*). With the bin off
/// they are deleted, as before.
#[test]
fn changes_discard__untracked_files_are_not_said_deleted_beside_the_bin() {
    let bin = ctrlgit_core::trash::bin_name();
    for action in [
        DestructiveAction::DiscardFiles(vec!["dir/b.txt".into()]),
        DestructiveAction::DiscardUnstaged(Vec::new()),
        DestructiveAction::DiscardAll {
            operation: None,
            repositories: Vec::new(),
        },
        DestructiveAction::DiscardAll {
            operation: Some("merge".into()),
            repositories: Vec::new(),
        },
        DestructiveAction::DiscardAll {
            operation: Some("rebase".into()),
            repositories: Vec::new(),
        },
    ] {
        // The bin on for this thread only, as a discard confirmed after its question runs.
        let question = ctrlgit_core::trash::with_the_bin_as_asked(true, || {
            prompt_modal::destructive_question(&action).0
        });
        assert!(question.contains("untracked files"), "{question}");
        assert!(question.contains("will be removed"), "{question}");
        assert!(!question.contains("will be deleted"), "{question}");
        assert!(question.contains(&format!("go to the {bin}")), "{question}");
    }
}
