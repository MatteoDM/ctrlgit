//! The merge tool fills the window (`ctrlgit.conflicts.fillWindow`, on by default): opening a
//! conflicted file hides the left sidebar and the inspector; the operation's bar with *Abort*
//! stays above it, and every way out brings the panels back: ✕, `Esc`, the last file resolved,
//! *Abort*, and the panels' own buttons for this time. A file one side deleted asks with buttons
//! that say who deleted it (decisions of Matteo of 13/12/2026, plan of the 0.32, phase 5b).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

/// The merge tool open on the first conflicted file, both panels out of its way.
fn merge_tool_filling_the_window(d: &mut Driver) {
    d.run_until("the merge tool", |app| {
        app.inspector_state.conflict_editor.is_some() && !app.is_refreshing
    });
    d.settle();
    assert!(
        !d.app.is_sidebar_visible() && !d.app.is_inspector_visible(),
        "the merge tool fills the window"
    );
    assert!(
        !d.has("Conflicted Files (2)") && !d.has("Conflicted Files (1)"),
        "the conflicts panel steps aside: {:?}",
        d.visible_labels()
    );
    assert!(d.has("Abort"), "the operation's bar keeps its way out");
}

/// What the row of the side whose label ends with ` on <branch>` (or `from`) says the side did.
fn said_of(d: &Driver, branch: &str) -> Option<&'static str> {
    let side = d
        .texts
        .iter()
        .find(|hit| hit.text.starts_with("Commit ") && hit.text.ends_with(&format!(" {branch}")))?;
    ["deleted it", "changed it", "added it", "does not have it"]
        .into_iter()
        .find(|what| {
            d.texts
                .iter()
                .any(|hit| hit.text == *what && (hit.center.y - side.center.y).abs() < 4.0)
        })
}

fn panels_back(d: &Driver) -> bool {
    d.app.is_sidebar_visible() && d.app.is_inspector_visible()
}

#[test]
fn conflict_resolve__e2e_the_merge_tool_fills_the_window_and_esc_brings_the_panels_back() {
    run_isolated!(
        "conflict_resolve__e2e_the_merge_tool_fills_the_window_and_esc_brings_the_panels_back",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_filling_the_window(&mut d);

            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.inspector_state.conflict_editor.is_none());
            assert!(panels_back(&d), "Esc brings both panels back");
            assert!(d.has("Conflicted Files (2)"), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn conflict_resolve__e2e_the_close_button_brings_the_panels_back() {
    run_isolated!(
        "conflict_resolve__e2e_the_close_button_brings_the_panels_back",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_filling_the_window(&mut d);

            d.click_label("\u{E4F6}");
            d.settle();
            assert!(d.app.inspector_state.conflict_editor.is_none());
            assert!(panels_back(&d));

            // Opened again from the panel: the window is the tool's again.
            d.click_label("C a.txt");
            d.settle();
            assert!(d.app.inspector_state.conflict_editor.is_some());
            assert!(!d.app.is_sidebar_visible() && !d.app.is_inspector_visible());
        },
    );
}

#[test]
fn conflict_resolve__e2e_the_panel_buttons_bring_them_back_for_this_time() {
    run_isolated!(
        "conflict_resolve__e2e_the_panel_buttons_bring_them_back_for_this_time",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_filling_the_window(&mut d);
            let saved = (d.app.config.show_inspector, d.app.config.show_sidebar);

            d.click_label(&crate::keys::Shortcut::ToggleInspector.hint("Show Inspector Panel"));
            d.settle();
            assert!(d.app.is_inspector_visible(), "the inspector is back");
            assert!(d.has("Conflicted Files (2)"), "{:?}", d.visible_labels());
            d.key(Key::B, Modifiers::COMMAND | Modifiers::SHIFT);
            d.settle();
            assert!(
                d.app.is_sidebar_visible(),
                "Ctrl+Shift+B brings the sidebar back"
            );
            assert_eq!(
                (d.app.config.show_inspector, d.app.config.show_sidebar),
                saved,
                "for this time: the settings stay"
            );

            // The next file keeps them; once the tool is closed and opened again, it fills
            // the window again.
            d.key(Key::ArrowDown, Modifiers::ALT);
            d.settle();
            assert_eq!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .map(|editor| editor.path.as_str()),
                Some("b.txt")
            );
            assert!(panels_back(&d), "the next file keeps the panels shown");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            d.click_label("C b.txt");
            d.settle();
            assert!(!d.app.is_sidebar_visible() && !d.app.is_inspector_visible());
        },
    );
}

#[test]
fn conflict_resolve__e2e_resolve_conflicts_in_the_bar_shows_the_panel_it_names() {
    run_isolated!(
        "conflict_resolve__e2e_resolve_conflicts_in_the_bar_shows_the_panel_it_names",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_filling_the_window(&mut d);

            d.click_label("Resolve Conflicts (2)");
            d.settle();
            assert!(d.app.inspector_state.conflict_editor.is_some());
            assert!(d.app.is_inspector_visible(), "the conflicts panel is shown");
            assert!(d.has("Conflicted Files (2)"), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn conflict_resolve__e2e_the_last_file_resolved_brings_the_panels_back() {
    run_isolated!(
        "conflict_resolve__e2e_the_last_file_resolved_brings_the_panels_back",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_filling_the_window(&mut d);

            for file in ["a.txt", "b.txt"] {
                d.run_until("the file in the merge tool", |app| {
                    app.inspector_state
                        .conflict_editor
                        .as_ref()
                        .is_some_and(|editor| editor.path == file)
                        && app.local_jobs_pending == 0
                });
                d.settle();
                assert!(
                    !d.app.is_inspector_visible(),
                    "the next file still fills the window"
                );
                d.click_label("Take all of B");
                d.click_label("Save and mark resolved");
            }
            d.run_until("the last conflict to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.working.conflicts.is_empty())
                    && !app.is_refreshing
                    && app.inspector_state.conflict_editor.is_none()
            });
            d.settle();
            assert!(panels_back(&d), "the panels come back after the last file");
            assert!(d.has("Commit and Merge"), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn conflict_resolve__e2e_abort_brings_the_panels_back() {
    run_isolated!(
        "conflict_resolve__e2e_abort_brings_the_panels_back",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_filling_the_window(&mut d);

            d.click_label("Abort");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::AbortOperationConfirm { .. })
            ));
            d.click_label("Abort merge");
            d.run_until("the merge to be aborted", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.operation.is_none())
                    && !app.is_refreshing
                    && app.inspector_state.conflict_editor.is_none()
            });
            d.settle();
            assert!(panels_back(&d));
        },
    );
}

#[test]
fn conflict_resolve__e2e_with_the_setting_off_the_panels_stay() {
    run_isolated!(
        "conflict_resolve__e2e_with_the_setting_off_the_panels_stay",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, test_config());
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some() && !app.is_refreshing
            });
            d.settle();
            assert!(panels_back(&d));
            assert!(d.has("Conflicted Files (2)"), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn conflict_resolve__e2e_the_setting_is_on_the_diff_blame_and_merge_page() {
    run_isolated!(
        "conflict_resolve__e2e_the_setting_is_on_the_diff_blame_and_merge_page",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_filling_the_window(&mut d);
            d.key(Key::Comma, Modifiers::COMMAND);
            d.settle();
            d.click_label("\u{E30C} Filter settings...");
            d.type_text("fills the window");
            d.settle();
            assert!(d.app.config.conflicts_fill_window);
            d.click_label("Merge Tool Fills the Window");
            d.settle();
            assert!(!d.app.config.conflicts_fill_window);
            d.click_label("Graph");
            d.settle();
            assert!(d.app.inspector_state.conflict_editor.is_some());
            assert!(panels_back(&d), "turned off, the panels come back at once");
        },
    );
}

/// The header of the merge tool, from the widest window to the narrowest, with the panels
/// beside it: the conflict count is never drawn over the buttons, nor the path squeezed to "…"
/// alone (the research of phase 5, defect 2).
#[test]
fn conflict_resolve__e2e_a_narrow_header_never_draws_the_count_over_the_buttons() {
    run_isolated!(
        "conflict_resolve__e2e_a_narrow_header_never_draws_the_count_over_the_buttons",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, test_config());
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some() && !app.is_refreshing
            });
            for width in (900..=1500).rev().step_by(15) {
                d.viewport = vec2(width as f32, 800.0);
                d.settle();
                let header: Vec<_> = d
                    .layout_problems()
                    .into_iter()
                    .filter(|problem| {
                        problem.contains("conflict)")
                            || problem.contains("Open in External Merge Tool")
                            || problem.contains("file 1 of 2")
                    })
                    .collect();
                assert!(header.is_empty(), "at {width} points: {header:?}");
                assert!(
                    d.has("(1 conflict)") && d.has("Open in External Merge Tool"),
                    "at {width} points: {:?}",
                    d.visible_labels()
                );
            }
        },
    );
}

#[test]
fn conflict_use_side__e2e_a_file_one_side_deleted_says_who_and_keeps_the_modified_version() {
    run_isolated!(
        "conflict_use_side__e2e_a_file_one_side_deleted_says_who_and_keeps_the_modified_version",
        |area| {
            let repo = deleted_file_merge_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            if d.app.inspector_state.conflict_editor.is_none() {
                d.click_label("C conflict.txt");
                d.settle();
            }
            assert!(
                d.has("This file was deleted on one side and changed on the other"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(
                said_of(&d, "main"),
                Some("deleted it"),
                "A, main, deleted it"
            );
            assert_eq!(said_of(&d, "incoming"), Some("changed it"));
            assert!(
                !d.has("(no lines on this side)") && !d.has("Save and mark resolved"),
                "no empty side to tick: {:?}",
                d.visible_labels()
            );
            assert!(d.has("Delete the file") && d.has("Keep base version"));
            assert!(d.has("incoming"), "the modified version is shown");

            d.click_label("Keep modified version");
            d.run_until("the conflict to be resolved", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.working.conflicts.is_empty())
            });
            d.settle();
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "incoming\n"
            );
            assert_eq!(git_stdout(&repo, &["ls-files", "--unmerged"]), "");
            assert_eq!(
                git_stdout(&repo, &["ls-files", "conflict.txt"]).trim(),
                "conflict.txt"
            );
            assert!(d.app.inspector_state.conflict_editor.is_none());
            assert!(panels_back(&d), "the last file brings the panels back");
        },
    );
}

#[test]
fn conflict_use_side__e2e_delete_the_file_deletes_it_as_the_side_that_did() {
    run_isolated!(
        "conflict_use_side__e2e_delete_the_file_deletes_it_as_the_side_that_did",
        |area| {
            let repo = deleted_file_merge_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            if d.app.inspector_state.conflict_editor.is_none() {
                d.click_label("C conflict.txt");
                d.settle();
            }
            d.click_label("Delete the file");
            d.run_until("the conflict to be resolved", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.working.conflicts.is_empty())
            });
            assert!(!repo.join("conflict.txt").exists());
            let said = d.app.status_message.as_ref().map(|(text, _)| text.clone());
            assert!(
                said.as_deref()
                    .is_some_and(|text| text.starts_with("Deleted 'conflict.txt'")),
                "{said:?}"
            );
            assert_eq!(git_stdout(&repo, &["ls-files", "--unmerged"]), "");
            assert_eq!(git_stdout(&repo, &["ls-files", "conflict.txt"]), "");
        },
    );
}

#[test]
fn conflict_use_side__e2e_a_file_the_incoming_side_deleted_is_kept_as_changed_here() {
    run_isolated!(
        "conflict_use_side__e2e_a_file_the_incoming_side_deleted_is_kept_as_changed_here",
        |area| {
            let repo = area.join("deleted-by-them");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("conflict.txt"), "base\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["checkout", "-q", "-b", "incoming"]);
            git(&repo, &["rm", "-q", "conflict.txt"]);
            git(&repo, &["commit", "-qm", "delete the file"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("conflict.txt"), "current\n").unwrap();
            git(&repo, &["commit", "-qam", "current change"]);
            assert!(!git_output_ok(&repo, &["merge", "incoming"]));
            let repo = canonical_path(&repo).expect("canonicalize");

            let mut d = Driver::open_with_config(&repo, fill_window_config());
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some() && !app.is_refreshing
            });
            d.settle();
            assert_eq!(
                said_of(&d, "main"),
                Some("changed it"),
                "A, main, changed it"
            );
            assert_eq!(said_of(&d, "incoming"), Some("deleted it"));
            assert!(d.has("current"), "the modified version, A's, is shown");
            d.click_label("Keep modified version");
            d.run_until("the conflict to be resolved", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.working.conflicts.is_empty())
            });
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "current\n"
            );
            assert_eq!(git_stdout(&repo, &["ls-files", "--unmerged"]), "");
        },
    );
}

/// A stash applied in a terminal stops on conflicts with no operation to abort: the bar says
/// so, and `Esc` and the last file are the ways back.
#[test]
fn conflict_resolve__e2e_a_stash_in_conflict_fills_the_window_and_esc_brings_the_panels_back() {
    run_isolated!(
        "conflict_resolve__e2e_a_stash_in_conflict_fills_the_window_and_esc_brings_the_panels_back",
        |area| {
            let repo = area.join("stash");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("f.txt"), "base\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            fs::write(repo.join("f.txt"), "stashed\n").unwrap();
            git(&repo, &["stash", "-q"]);
            fs::write(repo.join("f.txt"), "committed\n").unwrap();
            git(&repo, &["commit", "-qam", "after the stash"]);
            assert!(!git_output_ok(&repo, &["stash", "apply"]));
            let repo = canonical_path(&repo).expect("canonicalize");

            let mut d = Driver::open_with_config(&repo, fill_window_config());
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some() && !app.is_refreshing
            });
            d.settle();
            assert!(!d.app.is_sidebar_visible() && !d.app.is_inspector_visible());
            assert!(
                d.has("Conflicts in the working tree") && d.has("Resolve Conflicts (1)"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.inspector_state.conflict_editor.is_none());
            assert!(panels_back(&d));
        },
    );
}

/// The status bar's words once a version of the file `deleted_file_merge_repo` left in conflict
/// (deleted on `main`, changed on `incoming`) is kept by `keep`, in a repository of its own
/// under `area`; and whether the file is still there.
fn kept_and_said(area: &Path, name: &str, keep: impl FnOnce(&mut Driver)) -> (String, bool) {
    let repo = deleted_file_merge_repo(&area.join(name));
    let mut d = Driver::open_with_config(&repo, fill_window_config());
    d.run_until("the merge tool", |app| {
        app.inspector_state.conflict_editor.is_some() && !app.is_refreshing
    });
    d.settle();
    keep(&mut d);
    d.run_until("the conflict to be resolved", |app| {
        app.local_jobs_pending == 0
            && !app.is_refreshing
            && app
                .repo_state
                .as_ref()
                .is_some_and(|repo| repo.working.conflicts.is_empty())
    });
    assert_eq!(git_stdout(&repo, &["ls-files", "--unmerged"]), "");
    (
        d.app
            .status_message
            .as_ref()
            .map(|(text, _)| text.clone())
            .unwrap_or_default(),
        repo.join("conflict.txt").exists(),
    )
}

/// A file one side deleted: *Keep modified version* and the palette's command that keeps the
/// same side say "Kept the modified version", never "Used current version"; the palette's
/// command for the side that deleted it says "Deleted", as *Delete the file* does (review
/// before 0.32.0, minor 7).
#[test]
fn conflict_use_side__the_button_and_the_palette_say_what_was_kept_of_a_deleted_file() {
    run_isolated!(
        "conflict_use_side__the_button_and_the_palette_say_what_was_kept_of_a_deleted_file",
        |area| {
            let kept = "Kept the modified version of 'conflict.txt'";
            let (said, there) =
                kept_and_said(area, "button", |d| d.click_label("Keep modified version"));
            assert!(said.starts_with(kept) && there, "the button: {said:?}");
            let (said, there) = kept_and_said(area, "palette-kept", |d| {
                d.app
                    .execute_palette_command(PaletteCommand::UseIncomingVersionOfConflict)
            });
            assert!(said.starts_with(kept) && there, "the palette: {said:?}");
            let (said, there) = kept_and_said(area, "palette-deleted", |d| {
                d.app
                    .execute_palette_command(PaletteCommand::UseCurrentVersionOfConflict)
            });
            assert!(
                said.starts_with("Deleted 'conflict.txt'") && !there,
                "the palette, on the side that deleted it: {said:?}"
            );
        },
    );
}

/// `a.txt` renamed to `b.txt` on `main` and to `c.txt` on `incoming`, merged: git leaves
/// `b.txt` added by us (`AU`, no base) and `c.txt` added by them (`UA`).
fn renamed_twice_merge_repo(area: &Path) -> PathBuf {
    let repo = area.join("renamed");
    fs::create_dir_all(&repo).expect("create merge repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("write base");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "incoming"]);
    git(&repo, &["mv", "a.txt", "c.txt"]);
    git(&repo, &["commit", "-qm", "to c"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["mv", "a.txt", "b.txt"]);
    git(&repo, &["commit", "-qm", "to b"]);
    let merge = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(&repo)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at a conflict");
    canonical_path(&repo).expect("canonicalize merge repository")
}

/// A file one side added alone (`AU`): the merge tool says so, with *Keep the file* and
/// *Delete the file*, and *Keep the file* stages it and says "Kept" (review before 0.32.0,
/// minor 2); the conflicted file after it opens next, not the first one left (0.32's phase 5b).
#[test]
fn conflict_use_side__e2e_a_file_added_on_one_side_is_kept_as_the_file() {
    run_isolated!(
        "conflict_use_side__e2e_a_file_added_on_one_side_is_kept_as_the_file",
        |area| {
            let repo = renamed_twice_merge_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .map(|e| e.path.clone());
            let row = d.app.repo_state.as_ref().and_then(|repo| {
                repo.working
                    .conflicts
                    .iter()
                    .find(|file| file.path == "b.txt")
                    .cloned()
            });
            if editor.as_deref() != Some("b.txt") {
                d.app.open_conflict_file(row.expect("b.txt is in conflict"));
                d.settle();
            }
            assert!(
                d.has("This file was added on one side only"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(said_of(&d, "main"), Some("added it"), "A, main, added it");
            assert!(d.has("Keep the file") && d.has("Delete the file"));
            assert!(!d.has("Keep base version"), "no base to keep");

            d.click_label("Keep the file");
            d.run_until("b.txt to be resolved", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && app.repo_state.as_ref().is_some_and(|repo| {
                        !repo
                            .working
                            .conflicts
                            .iter()
                            .any(|file| file.path == "b.txt")
                    })
            });
            d.settle();
            let said = d
                .app
                .status_message
                .as_ref()
                .map(|(text, _)| text.clone())
                .unwrap_or_default();
            assert!(said.starts_with("Kept 'b.txt'"), "{said:?}");
            assert_eq!(
                fs::read_to_string(repo.join("b.txt")).expect("read b.txt"),
                "one\ntwo\nthree\n"
            );
            assert_eq!(
                git_stdout(&repo, &["ls-files", "--stage", "b.txt"])
                    .lines()
                    .count(),
                1
            );
            // The file after it opens, not the first one left (`a.txt`).
            assert_eq!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .map(|e| e.path.as_str()),
                Some("c.txt")
            );
        },
    );
}

/// A stash CtrlGit applied that git left in conflict: the merge tool names it as B, "Stash
/// 'On main: clashes'", not "Incoming (theirs)" (0.32's phase 5).
#[test]
fn conflict_resolve__e2e_b_names_the_stash_applied_in_conflict() {
    run_isolated!(
        "conflict_resolve__e2e_b_names_the_stash_applied_in_conflict",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "push", "-q", "-m", "clashes"]);
            fs::write(repo.join("dir/b.txt"), "bee committed\n").expect("write");
            git(&repo, &["commit", "-qam", "clash"]);
            // A change for the driver to wait for.
            fs::write(repo.join("notes.txt"), "unrelated\n").expect("write");
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            d.app.run_git_action_async("Apply stash", |root| {
                ctrlgit_core::stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
            });
            d.run_until("the merge tool on the stash's conflict", |app| {
                app.git_actions.is_empty()
                    && !app.is_refreshing
                    && app.undoable_stash_apply().is_some()
                    && app.inspector_state.conflict_editor.is_some()
            });
            d.settle();
            let label = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .map(|editor| editor.incoming_label.clone());
            assert_eq!(label.as_deref(), Some("Stash 'On main: clashes'"));
            assert!(
                d.has("Stash 'On main: clashes'"),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

fn output_of(d: &Driver) -> String {
    d.app
        .inspector_state
        .conflict_editor
        .as_ref()
        .map(|editor| editor.proposal.clone())
        .unwrap_or_default()
}

/// *Reset Output* (decision of Matteo of 14/12/2026): unavailable while nothing is picked; its
/// button and the palette's command ask first, *Keep* changes nothing, *Reset* puts the Output
/// back as it was when the file was opened, and the file on disk is not touched.
#[test]
fn conflict_resolve__e2e_reset_output_asks_and_puts_the_output_back() {
    run_isolated!(
        "conflict_resolve__e2e_reset_output_asks_and_puts_the_output_back",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_filling_the_window(&mut d);
            let path = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .unwrap()
                .path
                .clone();
            let on_disk = fs::read_to_string(repo.join(&path)).unwrap();
            let opened = output_of(&d);
            assert_eq!(
                PaletteCommand::ResetMergeToolOutput.unavailable(&d.app.palette_context()),
                Some("Nothing picked or typed in the Output since the file was opened")
            );

            d.click_label("Take all of B");
            d.settle();
            let picked = output_of(&d);
            assert_ne!(picked, opened, "B is in the Output");
            assert_eq!(
                PaletteCommand::ResetMergeToolOutput.unavailable(&d.app.palette_context()),
                None
            );

            d.click_label("Reset Output");
            d.settle();
            assert!(matches!(
                &d.app.prompt_modal,
                Some(PromptModal::ResetMergeOutputConfirm { path: asked }) if *asked == path
            ));
            d.click_label("Keep");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(output_of(&d), picked, "Keep changes nothing");

            d.app
                .execute_palette_command(PaletteCommand::ResetMergeToolOutput);
            d.settle();
            assert!(
                matches!(
                    &d.app.prompt_modal,
                    Some(PromptModal::ResetMergeOutputConfirm { path: asked }) if *asked == path
                ),
                "the palette asks the same question"
            );
            d.click_label("Reset");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(output_of(&d), opened, "the Output as it was opened");
            assert_eq!(
                d.app.status_message.as_ref().map(|(text, _)| text.clone()),
                Some(format!("Reset the Output of '{path}'"))
            );
            assert_eq!(fs::read_to_string(repo.join(&path)).unwrap(), on_disk);
            assert!(
                !d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .unwrap()
                    .can_reset_output()
            );
        },
    );
}

fn back_to(d: &mut Driver, repo: &Path) {
    d.app.open_repository(repo.to_string_lossy().into_owned());
    d.run_until("the repository shown and read", |app| {
        app.repo_root == repo.to_string_lossy()
            && !app.is_refreshing
            && app.repo_state.is_some()
            && app.local_jobs_pending == 0
    });
    d.settle();
}

fn merge_tool_file(d: &Driver) -> Option<String> {
    d.app
        .inspector_state
        .conflict_editor
        .as_ref()
        .map(|editor| editor.path.clone())
}

/// Another tab shown at a stop, then this one again (decision D3 of Matteo of 14/12/2026): a
/// merge tool open comes back on the file it showed, not on the first conflict; one closed
/// stays closed; closing the tab forgets it, and the stop is shown again when it is opened.
#[test]
fn conflict_resolve__e2e_a_tab_left_at_a_stop_comes_back_as_it_was_left() {
    run_isolated!(
        "conflict_resolve__e2e_a_tab_left_at_a_stop_comes_back_as_it_was_left",
        |area| {
            let first = two_file_merge_conflict_repo(area);
            let second = fixture_repo(&area.join("other"));
            let mut d = Driver::open_with_config(&first, fill_window_config());
            merge_tool_filling_the_window(&mut d);
            assert_eq!(merge_tool_file(&d).as_deref(), Some("a.txt"));
            d.app.open_conflict_file(FileChange {
                status: "C".to_string(),
                path: "b.txt".to_string(),
                old_path: None,
            });
            d.settle();

            back_to(&mut d, &second);
            assert_eq!(merge_tool_file(&d), None);
            back_to(&mut d, &first);
            assert_eq!(
                merge_tool_file(&d).as_deref(),
                Some("b.txt"),
                "open, it comes back on the file it showed"
            );

            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(merge_tool_file(&d), None);
            back_to(&mut d, &second);
            back_to(&mut d, &first);
            for _ in 0..5 {
                d.settle();
            }
            assert_eq!(merge_tool_file(&d), None, "closed, it stays closed");

            back_to(&mut d, &second);
            let index = d
                .app
                .open_repo_tabs
                .iter()
                .position(|tab| *tab == first.to_string_lossy())
                .expect("the first tab");
            d.app.close_repo_tab(index);
            back_to(&mut d, &first);
            assert_eq!(
                merge_tool_file(&d).as_deref(),
                Some("a.txt"),
                "a tab closed forgets it: the stop is shown again"
            );

            // The tab shown closed, with the merge tool closed: forgotten too.
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(merge_tool_file(&d), None);
            let index = d
                .app
                .open_repo_tabs
                .iter()
                .position(|tab| *tab == first.to_string_lossy())
                .expect("the first tab");
            d.app.close_repo_tab(index);
            d.run_until("the second repository shown", |app| {
                app.repo_root == second.to_string_lossy() && !app.is_refreshing
            });
            back_to(&mut d, &first);
            assert_eq!(
                merge_tool_file(&d).as_deref(),
                Some("a.txt"),
                "the active tab closed forgets it too"
            );
        },
    );
}

/// D3 when the file the merge tool showed was resolved elsewhere (a terminal) while another tab
/// was shown, with another file still in conflict: the merge tool comes back on that one, as
/// when a file is resolved in it, not closed (review of the 0.33, minor 17; the 0.32 showed the
/// stop).
#[test]
fn conflict_resolve__e2e_a_tab_left_at_a_stop_comes_back_on_the_next_conflict_if_its_file_was_resolved()
 {
    run_isolated!(
        "conflict_resolve__e2e_a_tab_left_at_a_stop_comes_back_on_the_next_conflict_if_its_file_was_resolved",
        |area| {
            let first = two_file_merge_conflict_repo(area);
            let second = fixture_repo(&area.join("other"));
            let mut d = Driver::open_with_config(&first, fill_window_config());
            merge_tool_filling_the_window(&mut d);
            d.app.open_conflict_file(FileChange {
                status: "C".to_string(),
                path: "b.txt".to_string(),
                old_path: None,
            });
            d.settle();
            assert_eq!(merge_tool_file(&d).as_deref(), Some("b.txt"));

            back_to(&mut d, &second);
            fs::write(first.join("b.txt"), "resolved in a terminal\n").unwrap();
            git(&first, &["add", "b.txt"]);
            back_to(&mut d, &first);
            for _ in 0..5 {
                d.settle();
            }
            assert_eq!(
                merge_tool_file(&d).as_deref(),
                Some("a.txt"),
                "the conflict left is shown"
            );
            assert!(
                d.app.repo_root == first.to_string_lossy(),
                "the tab stays in front"
            );
        },
    );
}

/// The Output's header at 1000x700 and around it, with the panels shown and filling the
/// window: at most two rows, and no empty band between them and the text (review of the 0.32,
/// minor 6: a row holding only Combine's empty place).
#[test]
fn conflict_resolve__e2e_the_output_header_leaves_no_empty_band() {
    run_isolated!(
        "conflict_resolve__e2e_the_output_header_leaves_no_empty_band",
        |area| {
            for (name, config) in [
                ("panels", test_config()),
                ("fill", fill_window_config()),
                ("inspector", fill_window_config()),
            ] {
                let repo = two_file_merge_conflict_repo(&area.join(name));
                let mut d = Driver::open_with_config(&repo, config);
                d.run_until("the merge tool", |app| {
                    app.inspector_state.conflict_editor.is_some() && !app.is_refreshing
                });
                if name == "inspector" {
                    // The right panel brought back, as in the review.
                    d.settle();
                    d.click_label(
                        &crate::keys::Shortcut::ToggleInspector.hint("Show Inspector Panel"),
                    );
                    d.settle();
                    assert!(d.app.is_inspector_visible() && !d.app.is_sidebar_visible());
                }
                for width in (900..=1500).step_by(50).chain([1000]) {
                    d.viewport = vec2(width as f32, 700.0);
                    for _ in 0..3 {
                        d.settle();
                    }
                    let text = d
                        .widget_matches("Merge output")
                        .first()
                        .map(|widget| widget.rect)
                        .unwrap_or_else(|| panic!("{name} at {width}: no Output"));
                    let mut header: Vec<Rect> =
                        ["Reset Output", "Clear Selections", "Auto-resolve with AI"]
                            .into_iter()
                            .filter_map(|label| d.widget_matches(label).first().map(|w| w.rect))
                            .collect();
                    header.extend(
                        d.texts
                            .iter()
                            .filter(|hit| {
                                (hit.text == "Output" || hit.text.starts_with("conflict 1 of"))
                                    && hit.rect.bottom() <= text.top()
                                    && hit.rect.top() > text.top() - 150.0
                            })
                            .map(|hit| hit.rect),
                    );
                    assert!(
                        header.len() >= 4,
                        "{name} at {width}: {:?}",
                        d.visible_labels()
                    );
                    // Rows of controls one under the other, never a band without any.
                    let mut spans: Vec<egui::Rangef> =
                        header.iter().map(|rect| rect.y_range()).collect();
                    spans.sort_by(|a, b| a.min.total_cmp(&b.min));
                    let mut reach = spans[0].max;
                    for span in &spans[1..] {
                        assert!(
                            span.min - reach < 12.0,
                            "{name} at {width}: an empty band from {reach} to {}: {header:?}",
                            span.min
                        );
                        reach = reach.max(span.max);
                    }
                    // The case of the review: one row of controls under "Output", or none.
                    if width >= 1000 && name != "panels" {
                        let mut rows: Vec<f32> =
                            header.iter().map(|rect| rect.center().y).collect();
                        rows.sort_by(f32::total_cmp);
                        rows.dedup_by(|a, b| (*a - *b).abs() < 8.0);
                        assert!(rows.len() <= 2, "{name} at {width}: rows at {rows:?}");
                    }
                    let bottom = header.iter().map(|rect| rect.bottom()).fold(0.0, f32::max);
                    assert!(
                        text.top() - bottom < 16.0,
                        "{name} at {width}: {} points between the header and the text",
                        text.top() - bottom
                    );
                }
            }
        },
    );
}

/// The merge tool open on its first file with every side B taken and not saved (review of the
/// 0.34, B1).
fn with_picks_not_saved(repo: &Path) -> Driver {
    let mut d = Driver::open_with_config(repo, fill_window_config());
    merge_tool_filling_the_window(&mut d);
    d.click_label("Take all of B");
    d.settle();
    assert!(picks_kept(&d).is_some(), "the picks are made");
    d
}

/// The file the merge tool shows, while it still holds picks not saved.
fn picks_kept(d: &Driver) -> Option<String> {
    d.app
        .inspector_state
        .conflict_editor
        .as_ref()
        .filter(|editor| editor.has_unsaved_work())
        .map(|editor| editor.path.clone())
}

/// The gesture's work done, if it started any: a read, a refresh.
fn after_the_gesture(d: &mut Driver) {
    d.settle();
    d.run_until("the reads to end", |app| {
        !app.is_refreshing && app.reads_pending == 0
    });
    d.settle();
}

fn says_to_save_first(d: &Driver, path: &str) {
    assert_eq!(
        picks_kept(d).as_deref(),
        Some(path),
        "the picks stay, on the same file"
    );
    assert!(
        status_text(&d.app).contains(&format!("Your picks for '{path}' are not saved")),
        "the status says to save them first: {:?}",
        status_text(&d.app)
    );
}

#[test]
fn conflict_resolve__e2e_the_arrow_keys_keep_picks_not_saved() {
    run_isolated!(
        "conflict_resolve__e2e_the_arrow_keys_keep_picks_not_saved",
        |area| {
            // One file: the "next" one is the same file, which was read again without its picks.
            let one = merge_conflict_repo(&area.join("one"));
            let mut d = with_picks_not_saved(&one);
            for (key, modifiers) in [
                (Key::ArrowDown, Modifiers::NONE),
                (Key::ArrowUp, Modifiers::NONE),
            ] {
                d.key(key, modifiers);
                after_the_gesture(&mut d);
                says_to_save_first(&d, "conflict.txt");
            }
            drop(d);

            let two = two_file_merge_conflict_repo(&area.join("two"));
            let mut d = with_picks_not_saved(&two);
            for (key, modifiers) in [
                (Key::ArrowDown, Modifiers::NONE),
                (Key::ArrowUp, Modifiers::NONE),
                (Key::ArrowDown, Modifiers::ALT),
                (Key::ArrowUp, Modifiers::ALT),
            ] {
                d.key(key, modifiers);
                after_the_gesture(&mut d);
                says_to_save_first(&d, "a.txt");
            }
            assert!(
                fs::read_to_string(two.join("a.txt"))
                    .unwrap()
                    .contains("<<<<<<<"),
                "nothing written"
            );
        }
    );
}

#[test]
fn conflict_resolve__e2e_clicks_elsewhere_keep_picks_not_saved() {
    run_isolated!(
        "conflict_resolve__e2e_clicks_elsewhere_keep_picks_not_saved",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            fs::write(repo.join("notes.txt"), "new\n").unwrap();
            let mut d = with_picks_not_saved(&repo);
            d.click_label("Resolve Conflicts (2)");
            d.settle_until_still();
            for file in ["C a.txt", "C b.txt"] {
                d.click_label(file);
                after_the_gesture(&mut d);
                says_to_save_first(&d, "a.txt");
            }
            let changed = if d.has("? notes.txt") {
                "? notes.txt"
            } else {
                "notes.txt"
            };
            d.click_label(changed);
            after_the_gesture(&mut d);
            says_to_save_first(&d, "a.txt");

            // A branch in the sidebar (Ctrl+Shift+B shows it).
            d.key(Key::B, Modifiers::COMMAND | Modifiers::SHIFT);
            d.settle_until_still();
            let right = d.app.config.sidebar_width.clamp(140.0, 600.0);
            let branch = d
                .texts
                .iter()
                .filter(|hit| {
                    hit.text == "incoming" && hit.center.x < right && hit.center.y > TOOLBAR_HEIGHT
                })
                .map(|hit| hit.center)
                .next_back()
                .unwrap_or_else(|| panic!("the branch's row: {:?}", d.visible_labels()));
            d.click(branch);
            after_the_gesture(&mut d);
            says_to_save_first(&d, "a.txt");

            // An entry of the Reflog tab: the graph and the merge tool come back on screen.
            d.click_label("Reflog");
            after_the_gesture(&mut d);
            d.settle_until_still();
            let entry = d
                .texts
                .iter()
                .find(|hit| hit.text.contains("base") && hit.center.y > 120.0)
                .unwrap_or_else(|| panic!("a reflog entry: {:?}", d.visible_labels()))
                .center;
            d.click(entry);
            after_the_gesture(&mut d);
            says_to_save_first(&d, "a.txt");
            assert_eq!(
                d.app.active_tab,
                AppTab::Graph,
                "the merge tool is on screen"
            );
        }
    );
}

/// With the graph's filter on, every refresh selects the first commit found: with picks not
/// saved it neither takes the user back to the graph nor says to save them, a gesture of
/// nobody's (counter-review of the 0.34 phase 9b).
#[test]
fn conflict_resolve__e2e_a_refresh_with_the_graph_filter_on_leaves_the_picks_alone() {
    run_isolated!(
        "conflict_resolve__e2e_a_refresh_with_the_graph_filter_on_leaves_the_picks_alone",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = with_picks_not_saved(&repo);
            d.app.graph_search_filter = true;
            d.app.search_query = "incoming".to_string();
            d.app.active_tab = AppTab::Reflog;
            d.app.set_status("Something else");
            d.app.refresh_state();
            after_the_gesture(&mut d);
            assert_eq!(
                d.app.active_tab,
                AppTab::Reflog,
                "not taken back to the graph"
            );
            assert_eq!(picks_kept(&d).as_deref(), Some("a.txt"));
            assert!(
                !status_text(&d.app).contains("are not saved"),
                "{}",
                status_text(&d.app)
            );
        }
    );
}

/// The pencil of a file (or *Edit File* of a menu) with picks not saved: nothing opens, and no
/// editor is read or turned on behind the merge tool for a file not shown (counter-review of
/// the 0.34 phase 9b).
#[test]
fn conflict_resolve__e2e_an_editor_asked_for_with_picks_not_saved_is_not_opened() {
    run_isolated!(
        "conflict_resolve__e2e_an_editor_asked_for_with_picks_not_saved_is_not_opened",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            fs::write(repo.join("notes.txt"), "new\n").unwrap();
            let mut d = with_picks_not_saved(&repo);
            d.app.open_file_in_editor("notes.txt".into());
            after_the_gesture(&mut d);
            says_to_save_first(&d, "a.txt");
            assert!(!d.app.editor_edit_mode);
            assert!(!d.app.editors.contains_key("notes.txt"));
        }
    );
}
