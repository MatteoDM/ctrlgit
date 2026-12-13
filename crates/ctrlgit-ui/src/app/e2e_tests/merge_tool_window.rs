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
    ["deleted it", "changed it"].into_iter().find(|what| {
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
fn conflict_resolve__e2e_the_setting_is_on_the_appearance_page() {
    run_isolated!(
        "conflict_resolve__e2e_the_setting_is_on_the_appearance_page",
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
