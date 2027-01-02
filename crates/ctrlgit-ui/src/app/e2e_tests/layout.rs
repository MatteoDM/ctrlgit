//! Layout, menus and dialogs, long names.

use super::*;

/// The View menu lists what had only a key, each with its key, and does what the key does; on
/// a narrow window it is at the end of the File menu. Undo and Redo are in the Repository menu.
#[test]
fn e2e_the_view_menu_does_what_its_keys_do() {
    run_isolated!("e2e_the_view_menu_does_what_its_keys_do", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);

        d.click_label("View");
        // The keys as this platform names them: `Ctrl+Shift+P`, or `⇧⌘P` on macOS.
        use crate::keys::Shortcut;
        for (entry, keys) in [
            ("Command Palette…", Shortcut::CommandPalette),
            ("Go to File…", Shortcut::GoToFile),
            ("Find in Graph", Shortcut::Find),
            ("Left Sidebar", Shortcut::ToggleSidebar),
            ("Inspector Panel", Shortcut::ToggleInspector),
            ("Git Console", Shortcut::ToggleConsole),
            ("Word Wrap", Shortcut::WordWrap),
            ("Zoom In", Shortcut::ZoomIn),
            ("Actual Size", Shortcut::ActualSize),
        ] {
            let keys = keys.label();
            assert!(d.has(entry), "{entry}: {:?}", d.visible_labels());
            assert!(
                d.has(&keys),
                "{entry} shows {keys}: {:?}",
                d.visible_labels()
            );
        }
        let inspector = d.app.is_inspector_visible();
        d.click_label("Inspector Panel");
        assert_eq!(d.app.is_inspector_visible(), !inspector);

        d.click_label("View");
        d.click_label("Command Palette…");
        assert!(d.app.command_palette.is_open);
        d.key(Key::Escape, Modifiers::NONE);
        assert!(!d.app.command_palette.is_open);

        // In Help alone (interface review 0.33, A2).
        d.click_label("View");
        assert!(!d.has("Keyboard Shortcuts"), "{:?}", d.visible_labels());
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        d.click_label("Help");
        d.click_label("Keyboard Shortcuts");
        assert_eq!(d.app.active_tab, AppTab::Settings);
        assert_eq!(
            d.app.settings_state.active_category,
            crate::settings::SettingsCategory::Shortcuts
        );
        d.key(Key::Escape, Modifiers::NONE);

        d.click_label("Repository");
        assert!(
            d.has("Undo") && d.has(&Shortcut::Undo.label()),
            "{:?}",
            d.visible_labels()
        );
        assert!(
            d.has("Redo") && d.has(&Shortcut::Redo.label()),
            "{:?}",
            d.visible_labels()
        );
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();

        // Narrow, the branch keeps its place on the bar and View moves into File.
        d.viewport = vec2(640.0, 800.0);
        d.settle();
        assert!(!d.has("View"), "{:?}", d.visible_labels());
        d.click_label("File");
        d.click_label("View");
        assert!(d.has("Word Wrap"), "{:?}", d.visible_labels());
        d.viewport = VIEWPORT;
    });
}

/// Matteo, 08/12/2026: the File menu had *New Repository Tab…* and *Open Repository…*, one
/// action with two keys, and *Check for Updates* sat in File, not in Help. One entry opens a
/// repository (in a tab of its own), with the key of the git clients; Help looks for updates,
/// in a narrow window too, where Help is at the end of File.
#[test]
fn e2e_file_opens_a_repository_once_and_help_checks_for_updates() {
    run_isolated!(
        "e2e_file_opens_a_repository_once_and_help_checks_for_updates",
        |area| {
            use crate::keys::Shortcut;
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.click_label("File");
            assert_eq!(
                d.count_text("Open Repository…"),
                1,
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has(&Shortcut::OpenRepository.label()));
            assert!(!d.has("New Repository Tab…"), "{:?}", d.visible_labels());
            // Ctrl+T is the first screen's new tab, apart from the folder dialog (0.33, C4).
            assert!(d.has("New Tab"), "{:?}", d.visible_labels());
            assert!(d.has(&Shortcut::NewTab.label()));
            assert!(d.has(&Shortcut::Quit.label()), "{:?}", d.visible_labels());
            assert!(!d.has("Check for Updates"), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            d.click_label("Help");
            assert!(d.has("Check for Updates"), "{:?}", d.visible_labels());
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            d.viewport = vec2(640.0, 800.0);
            d.settle();
            assert!(!d.has("Help"), "{:?}", d.visible_labels());
            d.click_label("File");
            assert!(!d.has("Check for Updates"), "{:?}", d.visible_labels());
            d.click_label("Help");
            assert!(d.has("Check for Updates"), "{:?}", d.visible_labels());
            d.viewport = VIEWPORT;
        }
    );
}

/// Seen in the real window on 2026-12-05: a full HD laptop at 150 % (1280 × 820 points of the
/// system's) with CtrlGit's zoom at 180 % is about 646 points wide, and the sidebar and the
/// inspector at their default widths left the graph nothing; the toolbar stood as a column. Both
/// are drawn narrower now (`panel_widths`), and the widths chosen come back in a wider window.
#[test]
fn e2e_the_graph_keeps_its_room_beside_both_panels_in_a_narrow_window() {
    run_isolated!(
        "e2e_the_graph_keeps_its_room_beside_both_panels_in_a_narrow_window",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let chosen = (d.app.config.sidebar_width, d.app.config.inspector_width);
            let graph_width = |d: &Driver| {
                text_rect(d, "Commit Message").left() - text_rect(d, "BRANCH / TAG").left()
            };
            let wide = graph_width(&d);

            d.viewport = vec2(1280.0, 820.0) / (1.8 * ctrlgit_core::config::UI_ZOOM_BASE);
            d.settle_until_still();
            let narrow = graph_width(&d);
            assert!(
                narrow >= panel_widths::MIDDLE_MIN - 40.0,
                "the graph is {narrow} points wide at {:?}",
                d.viewport
            );
            assert!(d.has("second"), "{:?}", d.visible_labels());
            assert_eq!(
                (d.app.config.sidebar_width, d.app.config.inspector_width),
                chosen,
                "the widths chosen are kept"
            );

            d.viewport = VIEWPORT;
            d.settle_until_still();
            assert_eq!(graph_width(&d), wide, "and drawn again in a wide window");
        },
    );
}

#[test]
fn e2e_dragged_sidebar_width_is_saved() {
    run_isolated!("e2e_dragged_sidebar_width_is_saved", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let before = d.app.config.sidebar_width;
        let y = VIEWPORT.y / 2.0;
        d.drag(Pos2::new(before, y), Pos2::new(before + 60.0, y));
        let after = d.app.config.sidebar_width;
        assert!(
            after > before + 30.0,
            "the drag widened the sidebar: {before} -> {after}"
        );
        assert_eq!(ctrlgit_core::config::load_config().sidebar_width, after);

        // Anything not saved yet is saved on the way out.
        d.app.config.inspector_width = 512.0;
        eframe::App::on_exit(&mut d.app);
        assert_eq!(ctrlgit_core::config::load_config().inspector_width, 512.0);
    });
}

#[test]
fn e2e_drop_menu_is_dismissed_with_escape() {
    run_isolated!("e2e_drop_menu_is_dismissed_with_escape", |area| {
        let repo = fixture_repo(area);
        let topic = commit_on_branch(&repo, "topic", "topic.txt");
        let mut d = Driver::open(&repo);
        d.drag_label_onto("Local branch topic", "Local branch main");
        assert!(d.app.branch_drop_menu.is_some());
        d.key(Key::Escape, Modifiers::NONE);
        assert!(d.app.branch_drop_menu.is_none());
        assert_ne!(
            git_stdout(&repo, &["rev-parse", "main"]).trim(),
            topic,
            "nothing ran"
        );
    });
}

/// The question of a forced deletion says what would be left with no name and how to bring the
/// branch back, or that only the name goes: it said git *permanently discards* the commits,
/// which stay until git cleans up, also for a branch whose commits are all in `main` (0.34 plan,
/// phase 8).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn branch_delete__e2e_the_forced_question_says_which_commits_nothing_else_names() {
    run_isolated!(
        "branch_delete__e2e_the_forced_question_says_which_commits_nothing_else_names",
        |area| {
            let repo = fixture_repo(area);
            commit_on_branch(&repo, "topic", "topic.txt");
            git(&repo, &["branch", "old", "main~1"]);
            let tip = git_stdout(&repo, &["rev-parse", "topic"]);
            let short = &tip[..10];
            let mut d = Driver::open(&repo);
            let ask = |d: &mut Driver, name: &str| {
                d.context_click_label(&format!("Local branch {name}"));
                d.click_label("\u{E4A6} Force Delete (-D)...");
                assert!(
                    matches!(
                        d.app.prompt_modal,
                        Some(PromptModal::DeleteBranchConfirm { .. })
                    ),
                    "the question"
                );
                let deadline = std::time::Instant::now() + Duration::from_secs(30);
                while d.has_text_starting_with("Looking for the commits") {
                    assert!(std::time::Instant::now() < deadline, "the read");
                    std::thread::sleep(Duration::from_millis(5));
                    d.settle();
                }
                d.settle();
            };
            ask(&mut d, "old");
            assert!(
                d.has("The commits of 'old' are also in 'main': the branch's name goes, with its upstream, its description and its reflog."),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Cancel (Esc)");
            d.settle();
            // A tag is not looked for (a large history with no commit-graph took minutes):
            // said with the others.
            git(&repo, &["tag", "topic", "topic"]);
            ask(&mut d, "topic");
            assert!(
                d.has("The commits of 'topic' are also in other branches or tags: the branch's name goes, with its upstream, its description and its reflog."),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Cancel (Esc)");
            d.settle();
            git(&repo, &["tag", "-d", "topic"]);
            // A detached `HEAD` has them too: no branch nor tag.
            git(&repo, &["checkout", "-q", "--detach", "topic"]);
            d.app.refresh_state();
            d.run_until("the detached HEAD", |app| {
                !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.branch.is_none())
            });
            d.settle();
            ask(&mut d, "topic");
            for said in [
                "'topic' has 1 commit in no other branch or tag.",
                &format!("git branch topic {short}"),
            ] {
                assert!(
                    d.visible_labels().iter().any(|l| l.contains(said)),
                    "{said}: {:?}",
                    d.visible_labels()
                );
            }
            d.click_label("Cancel (Esc)");
            d.settle();
            git(&repo, &["checkout", "-q", "main"]);
            d.app.refresh_state();
            d.run_until("main", |app| {
                !app.is_refreshing && app.repo_state.as_ref().is_some_and(|r| r.branch.is_some())
            });
            d.settle();

            ask(&mut d, "topic");
            assert!(
                d.has("'topic' has 1 commit in no other branch or tag."),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|l| l.contains(&format!("git branch topic {short}"))),
                "{:?}",
                d.visible_labels()
            );
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:#?}");
            d.click_label("Force Delete (-D)");
            d.run_until("the branch to be deleted", |app| {
                app.prompt_modal.is_none()
                    && app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.branches.len() == 2)
            });
            d.settle();
            assert_eq!(
                d.app.status_message.as_ref().map(|(said, _)| said.as_str()),
                Some(format!("Force-deleted branch 'topic' (it was at {})", &short[..7]).as_str())
            );
        }
    );
}

/// The answer makes the forced question taller: from the frame that shows it, the button is where
/// it stays, or a click there would be lost.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn branch_delete__e2e_the_button_of_the_forced_question_does_not_move_once_it_is_on() {
    run_isolated!(
        "branch_delete__e2e_the_button_of_the_forced_question_does_not_move_once_it_is_on",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let (answer, read) = crossbeam_channel::bounded(1);
            d.app.prompt_modal = Some(PromptModal::DeleteBranchConfirm {
                name: "topic".into(),
                commits: crate::app::question_read::BranchCommitsRead::answered_by(read),
            });
            d.settle();
            let button = |d: &Driver| d.target("Force Delete (-D)").expect("the button");
            let off = button(&d);
            answer
                .send(Ok(ctrlgit_core::ops::BranchCommits {
                    tip: "0123456789abcdef".into(),
                    alone: 1,
                    also_in: None,
                }))
                .expect("the read waits");
            d.step(Vec::new());
            assert!(d.has("'topic' has 1 commit in no other branch or tag."));
            let first = button(&d);
            assert_ne!(first, off, "the question is taller");
            d.settle();
            assert_eq!(first, button(&d), "moved after its first frame");
        }
    );
}

#[test]
fn e2e_force_delete_dialog_keeps_its_buttons_apart_for_long_names() {
    run_isolated!(
        "e2e_force_delete_dialog_keeps_its_buttons_apart_for_long_names",
        |area| {
            let repo = fixture_repo(area);
            let long = "feature/GEN-4066_CDD_r42205_integration_with_a_much_longer_suffix";
            commit_on_branch(&repo, long, "long.txt");
            let mut d = Driver::open(&repo);

            d.context_click_label(&format!("Local branch {long}"));
            d.click_label("\u{E4A6} Delete Branch...");
            d.click_label("Delete branch");
            // `git branch -d` runs in the background and refuses; the dialog then offers -D.
            d.run_until("the unmerged branch to offer -D", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::DeleteBranchConfirm { .. })
                )
            });
            // The button is off until the dialog has read what goes.
            let read = format!("'{long}' has 1 commit in no other branch or tag.");
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while !d.has(&read) && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
                d.settle();
            }
            assert!(d.has(&read), "{:?}", d.visible_labels());
            let cancel = d.target("Cancel (Esc)").expect("cancel button");
            let force = d.target("Force Delete (-D)").expect("force delete button");
            assert!((force.y - cancel.y).abs() < 4.0, "buttons share a row");
            assert!(
                force.x - cancel.x > 120.0,
                "buttons do not overlap: {cancel:?} {force:?}"
            );
            assert!(force.x < VIEWPORT.x, "button stays on screen");

            d.click_label("Force Delete (-D)");
            d.run_until("the branch to be deleted", |app| {
                app.prompt_modal.is_none() && app.local_jobs_pending == 0
            });
            assert!(
                git_stdout(&repo, &["branch", "--list", long])
                    .trim()
                    .is_empty()
            );
        },
    );
}

/// Opens *Interactive Rebase 'a' onto 'b'…* of the long names' repository, with no git (the
/// console's rows are counted later): a short subject, a long one reworded (its message box), one squashed, and one with its command box
/// open.
fn show_interactive_rebase(d: &mut Driver, repo: &Path) {
    let hashes = git_stdout(repo, &["rev-list", "-3", "--all"]);
    let commits: Vec<_> = hashes
        .lines()
        .zip([
            "Fix sin/cos FuSa diagnostic",
            "GEN-5908: keep the sensor fusion diagnostic of the sin/cos channel within its fault tolerant time interval on every derivative",
            "fixup! Fix sin/cos FuSa diagnostic",
        ])
        .map(|(hash, message)| ctrlgit_core::interactive_rebase::PlanCommit {
            hash: hash.to_string(),
            author: "Thibault, Vincent Alexandre Maximilian".to_string(),
            email: "vincent.alexandre.maximilian.thibault@an-example-company.invalid".to_string(),
            date: 0,
            message: message.to_string(),
        })
        .collect();
    assert_eq!(commits.len(), 3, "{hashes}");
    let reworded = HashSet::from([commits[1].hash.clone()]);
    let mut editor = crate::rebase_editor::RebaseEditorState::new(
        crate::rebase_editor::RebaseEditorKind::Onto {
            branch: LONG_BRANCH.to_string(),
            onto: format!("origin/{LONG_RELEASE}"),
            tip: String::new(),
            published: true,
            checkout: true,
        },
        commits,
        &reworded,
    );
    // The newest row (the first) melds into the one below it.
    editor.set_action(0, ctrlgit_core::interactive_rebase::RebaseAction::Squash);
    assert_eq!(
        editor.rows[0].action,
        ctrlgit_core::interactive_rebase::RebaseAction::Squash
    );
    editor.toggle_exec(2);
    d.app.rebase_editor = Some(editor);
    d.app.active_tab = AppTab::Graph;
    d.settle();
}

/// No text drawn over other text, nor squeezed one character per row, with very long names, at
/// several window sizes: graph, commit card, working changes, sidebar, Compare, the Hard Reset's
/// question, the conflicts panel, the merge tool and the interactive rebase editor (also in a laptop's window at the
/// largest zoom, and narrower).
#[test]
fn e2e_layout_survives_very_long_names() {
    run_isolated!("e2e_layout_survives_very_long_names", |area| {
        let repo = long_names_repo(area);
        let head_short = git_stdout(&repo, &["rev-parse", "--short=7", "HEAD"])
            .trim()
            .to_string();
        let head_subject = git_stdout(&repo, &["log", "-1", "--format=%s", "HEAD"])
            .trim()
            .to_string();
        let mut problems = Vec::new();
        // The default fonts at three window sizes, and the smaller interface font of earlier
        // versions (13 / 12) once: rows and columns follow the font both ways.
        let default_fonts = (
            CtrlGitConfig::default().ui_font_size,
            CtrlGitConfig::default().editor_font_size,
        );
        for (size, (ui_font, editor_font)) in [
            (vec2(1440.0, 900.0), default_fonts),
            (vec2(1100.0, 760.0), default_fonts),
            (vec2(860.0, 600.0), default_fonts),
            (vec2(1100.0, 760.0), (13.0, 12.0)),
        ] {
            let mut d = Driver::open_with(&repo, |app| {
                app.sidebar_state.branches_open = true;
                app.sidebar_state.remotes_open = true;
                app.sidebar_state.tags_open = true;
                app.config.ui_font_size = ui_font;
                app.config.editor_font_size = editor_font;
            });
            d.viewport = size;
            // A status message narrows the status bar's repository zone; keep one showing so
            // the long path and branch are checked in that state on every machine.
            d.app.set_status("Repository refreshed");
            d.settle();
            let check = |d: &Driver, screen: &str, problems: &mut Vec<String>| {
                for problem in d.layout_problems() {
                    problems.push(format!(
                        "[{}x{} font {ui_font} {screen}] {problem}",
                        size.x, size.y
                    ));
                }
            };
            check(&d, "graph", &mut problems);
            // *Interactive Rebase 'a' onto 'b'…*: both names in the editor's header, and the
            // branch it checks out first, at every size: at 860 points the sidebar and the
            // inspector leave the editor about 250, where its rows drew over each other.
            show_interactive_rebase(&mut d, &repo);
            check(&d, "interactive rebase onto a branch", &mut problems);
            d.app.rebase_editor = None;
            d.settle();
            // The status bar keeps room for the current branch next to a long repository path.
            let branch_shown = d.texts.iter().any(|t| {
                // The status bar grows with the interface font.
                t.rect.center().y > size.y - crate::theme::ui_px(20.0) - 12.0
                    && t.text.starts_with("release/")
                    && t.rect.intersect(t.clip).width() > 60.0
            });
            if !branch_shown {
                problems.push(format!(
                    "[{}x{}] the status bar has no room left for the branch",
                    size.x, size.y
                ));
            }
            if let Some(pos) = d.commit_row(&head_short, &head_subject) {
                d.click(pos);
                d.run_until("the commit detail to load", |app| {
                    app.commit_detail.is_some()
                });
                d.settle();
                check(&d, "commit card", &mut problems);
            } else {
                problems.push(format!(
                    "[{}x{}] commit {head_short} not visible",
                    size.x, size.y
                ));
            }
            // *Search Code*: the line of the file with the long path, and that file shown.
            if let Some(commit) = d.app.code_search_target() {
                d.settle_until_still();
                let before = d.texts.clone();
                d.app.open_code_search(commit);
                d.settle();
                if let Some(search) = d.app.code_search.as_mut() {
                    search.modal.query.clear();
                }
                d.type_text("int a");
                d.key(Key::Enter, Modifiers::NONE);
                d.run_until("the line found in the long path", |app| {
                    app.code_search
                        .as_ref()
                        .is_some_and(|s| s.modal.preview.is_some())
                });
                d.settle();
                for problem in d.overlay_problems(&before) {
                    problems.push(format!(
                        "[{}x{} font {ui_font} search code] {problem}",
                        size.x, size.y
                    ));
                }
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
            // *Range-Diff*: the long subject of the last commit, compared with the one before.
            {
                d.settle_until_still();
                let before = d.texts.clone();
                d.app
                    .open_range_diff("HEAD~1".to_string(), "HEAD".to_string(), String::new());
                d.run_until("the comparison", |app| {
                    app.range_diff
                        .as_ref()
                        .is_some_and(|r| r.window.pairs.is_some())
                });
                d.settle();
                for problem in d.overlay_problems(&before) {
                    problems.push(format!(
                        "[{}x{} font {ui_font} range-diff] {problem}",
                        size.x, size.y
                    ));
                }
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
            d.click_label("Changes");
            d.settle();
            check(&d, "changes", &mut problems);
            d.app.config.files_tree_view = false;
            d.settle();
            check(&d, "changes, path view", &mut problems);
            d.app.config.files_tree_view = true;
            d.click_label("Compare");
            d.settle();
            check(&d, "compare", &mut problems);
            // The console's time, duration and command columns, with a slow failed command.
            ctrlgit_core::log_git_command(
                &repo,
                &["push", "--force-with-lease", "origin", LONG_BRANCH],
                12_345,
                false,
                Some(128),
                "",
                "fatal: unable to access remote",
            );
            d.key(Key::J, Modifiers::CTRL);
            d.settle_until_still();
            assert!(d.app.console_state.is_open, "the console opens");
            d.click_label("12345ms");
            d.settle();
            check(&d, "console", &mut problems);
            d.key(Key::J, Modifiers::CTRL);
            d.settle();
            // *Hard Reset*: its question names the deep file the reset throws away, one per line.
            // After the console: its read adds git commands to the console's list.
            {
                d.settle_until_still();
                let before = d.texts.clone();
                let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
                d.app
                    .request_destructive(DestructiveAction::HardReset { hash: head });
                d.settle();
                d.settle_until_still();
                if !d
                    .visible_labels()
                    .iter()
                    .any(|label| label.contains(&format!("\n    {LONG_PATH}")))
                {
                    problems.push(format!(
                        "[{}x{}] the Hard Reset's question does not name the long path",
                        size.x, size.y
                    ));
                }
                for problem in d.overlay_problems(&before) {
                    problems.push(format!(
                        "[{}x{} font {ui_font} hard reset] {problem}",
                        size.x, size.y
                    ));
                }
                d.click_label("Cancel");
                d.settle();
            }
        }
        // A laptop at 1280 × 820 points (full HD, Windows' scale at 150 %) at CtrlGit's largest
        // zoom (1.8 × `UI_ZOOM_BASE`): about 646 × 414 points, where the side panels narrow to
        // give the editor `panel_widths::MIDDLE_MIN`. Then 470 points, where both panels are at their
        // narrowest and the editor gets about 130 (a window of about 930 pixels at that zoom):
        // its rows take three lines, Reset and Autosquash go in a menu, and the first commit and
        // the buttons stay in the window. The other views are not checked there
        // (`docs/ROADMAP.md`).
        let laptop = vec2(1280.0, 820.0) / (1.8 * ctrlgit_core::config::UI_ZOOM_BASE);
        for size in [laptop, vec2(470.0, 400.0), vec2(470.0, 600.0)] {
            let mut d = Driver::open_with(&repo, |app| app.sidebar_state.branches_open = true);
            d.viewport = size;
            d.settle();
            // What the editor draws, and its texts over the bars' and the panels' (whose own
            // problems at these widths are in `docs/ROADMAP.md`, *Le viste principali in una
            // finestra stretta*).
            let before = d.texts.clone();
            show_interactive_rebase(&mut d, &repo);
            for problem in d.problems_of_what_appeared(&before) {
                problems.push(format!(
                    "[{}x{} interactive rebase onto a branch] {problem}",
                    size.x, size.y
                ));
            }
            let window = egui::Rect::from_min_size(Pos2::ZERO, size);
            // The first row's action and subject (shortened), and the buttons.
            for label in ["Start Rebase", "Cancel", "Squash", "\u{21B3} fixup!"] {
                let shown = d.texts.iter().any(|t| {
                    t.text.starts_with(label)
                        && window.contains(t.rect.center())
                        && t.clip.contains(t.rect.center())
                });
                if !shown {
                    problems.push(format!(
                        "[{}x{}] `{label}` is not in the window",
                        size.x, size.y
                    ));
                }
            }
            if size == laptop {
                continue;
            }
            // Reset and Autosquash, in the menu beside Cancel.
            d.click_label("\u{E1FE}");
            assert!(d.has("\u{E2DE} Autosquash"), "{:?}", d.visible_labels());
            d.click_label("Reset");
            let editor = d.app.rebase_editor.as_ref().expect("the editor stays open");
            assert_ne!(
                editor.rows[0].action,
                ctrlgit_core::interactive_rebase::RebaseAction::Squash,
                "Reset puts the plan back"
            );
        }
        let conflict = long_names_conflict_repo(area);
        for size in [vec2(1440.0, 900.0), vec2(1100.0, 760.0), vec2(860.0, 600.0)] {
            let mut d = Driver::open_with(&conflict, |app| app.sidebar_state.branches_open = true);
            d.viewport = size;
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            for problem in d.layout_problems() {
                problems.push(format!("[{}x{} conflicts panel] {problem}", size.x, size.y));
            }
            // The branch stays readable in the top bar, shortened; the merge is in its own bar.
            let branch_in_top_bar = d.texts.iter().any(|t| {
                t.rect.center().y < 30.0
                    && t.text.starts_with("release/")
                    && t.rect.intersect(t.clip).width() > 60.0
            });
            if !branch_in_top_bar {
                problems.push(format!(
                    "[{}x{}] the top bar has no room for the branch",
                    size.x, size.y
                ));
            }
            for label in ["Merge in progress", "Resolve Conflicts (1)", "Abort"] {
                if !d.has(label) {
                    problems.push(format!(
                        "[{}x{}] `{label}` not visible in the operation bar",
                        size.x, size.y
                    ));
                }
            }
            d.click_label(&format!("C {LONG_PATH}"));
            d.settle();
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "the merge tool opens"
            );
            for problem in d.layout_problems() {
                problems.push(format!("[{}x{} merge tool] {problem}", size.x, size.y));
            }
        }
        // The Repositories window: a namespace, a repository, its description and
        // URL, and the recent repositories, all longer than their columns.
        {
            use super::repo_management::{FakeApi, github_repo, github_through_gcm};
            const OWNER: &str =
                "an-organization-with-a-name-far-longer-than-any-column-could-ever-show-whole";
            const NAME: &str =
                "sensor-fusion-diagnostics-with-an-extremely-long-repository-name-for-the-audit";
            let api = FakeApi::start(|path, _| {
                if path == "/user/orgs" {
                    return (200, format!(r#"[{{"login":"{OWNER}"}}]"#));
                }
                if path == "/user/repos" || path == format!("/orgs/{OWNER}/repos") {
                    let url = format!("https://git.example.invalid/{OWNER}/{NAME}/{LONG_PATH}.git");
                    let repo = github_repo(OWNER, NAME, &url, "private archived");
                    return (200, format!("[{repo}]"));
                }
                (404, "{}".to_string())
            });
            let config = github_through_gcm(area, &api.base);
            for size in [vec2(1440.0, 900.0), vec2(1100.0, 760.0), vec2(860.0, 600.0)] {
                let mut d = Driver::open_with_config(&repo, config.clone());
                d.viewport = size;
                d.settle();
                let before = d.texts.clone();
                d.key(Key::O, Modifiers::CTRL | Modifiers::SHIFT);
                d.click_label("GitHub.com");
                super::repo_management::wait_for_listings(&mut d);
                d.click_label(OWNER);
                super::repo_management::wait_for_listings(&mut d);
                d.click_label(NAME);
                for problem in d.overlay_problems(&before) {
                    problems.push(format!(
                        "[{}x{} repository management] {problem}",
                        size.x, size.y
                    ));
                }
                d.click_label("Open");
                for problem in d.overlay_problems(&before) {
                    problems.push(format!("[{}x{} open tab] {problem}", size.x, size.y));
                }
            }
        }
        problems.dedup();
        assert!(
            problems.is_empty(),
            "{} layout problems:\n{}",
            problems.len(),
            problems.join("\n")
        );
    });
}

/// The rebase editor's buttons and the Settings sidebar's last button at common laptop sizes
/// (docs/reviews/CODE_REVIEW_2026-11.md, notes of phase 5): the buttons covered the shortcut line, and
/// *Reset Defaults* was cut under *Import Settings…*. In a shorter window the categories come
/// first, whole, and the footer follows them in the scrolling list.
#[test]
fn e2e_the_rebase_editor_and_the_settings_fit_a_laptop_window() {
    run_isolated!(
        "e2e_the_rebase_editor_and_the_settings_fit_a_laptop_window",
        |area| {
            let repo = fixture_repo(area);
            let mut problems = Vec::new();
            for size in [
                vec2(1280.0, 820.0),
                vec2(1366.0, 768.0),
                vec2(1100.0, 700.0),
            ] {
                let mut d = Driver::open(&repo);
                d.viewport = size;
                d.settle();
                let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
                d.app
                    .open_branch_rebase_editor(std::slice::from_ref(&head), false);
                d.settle();
                assert!(d.app.rebase_editor.is_some(), "the rebase editor opens");
                for problem in d.layout_problems() {
                    problems.push(format!("[{}x{} rebase editor] {problem}", size.x, size.y));
                }
                for label in [
                    "Start Rebase",
                    "\u{E2DE} Autosquash",
                    "Drag a row to reorder",
                ] {
                    if !d
                        .texts
                        .iter()
                        .any(|t| t.text.contains(label) && t.rect.intersect(t.clip).width() > 20.0)
                    {
                        problems.push(format!("[{}x{}] `{label}` not visible", size.x, size.y));
                    }
                }
                d.app.rebase_editor = None;
                d.key(Key::Comma, Modifiers::CTRL);
                assert_eq!(d.app.active_tab, AppTab::Settings);
                d.settle();
                let whole = |d: &Driver, label: &str| {
                    d.texts.iter().any(|t| {
                        t.text == label
                            && (t.rect.intersect(t.clip).height() - t.rect.height()).abs() < 0.5
                    })
                };
                let mut wanted = vec!["Keyboard Shortcuts"];
                if size.y >= 760.0 {
                    wanted.extend(["\u{E010} Import…", "\u{E038} Reset Defaults"]);
                }
                for label in wanted {
                    if !whole(&d, label) {
                        problems.push(format!(
                            "[{}x{}] `{label}` not whole in the Settings sidebar",
                            size.x, size.y
                        ));
                    }
                }
            }
            assert!(
                problems.is_empty(),
                "{} layout problems:\n{}",
                problems.len(),
                problems.join("\n")
            );
        }
    );
}

/// At the largest interface text the icons grow with it (`theme::icon_px`), and nothing is drawn
/// over anything else: the graph with its sidebar, the commit box, Settings.
#[test]
fn e2e_icons_grow_with_the_interface_text_and_nothing_overlaps() {
    run_isolated!(
        "e2e_icons_grow_with_the_interface_text_and_nothing_overlaps",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let largest = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
            d.app.config.ui_font_size = largest;
            crate::theme::set_ui_font_size(&d.app.repaint, largest);
            d.settle_until_still();
            assert!(
                crate::theme::icon_px() > 14.0,
                "{}",
                crate::theme::icon_px()
            );
            assert!(crate::theme::list_row_h() > 22.0);
            assert_eq!(d.layout_problems(), Vec::<String>::new(), "the graph");

            open_working_changes(&mut d.app);
            d.settle_until_still();
            assert_eq!(d.layout_problems(), Vec::<String>::new(), "the commit box");

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Git & Identity");
            d.settle_until_still();
            assert_eq!(d.layout_problems(), Vec::<String>::new(), "Settings");
            crate::theme::set_ui_font_size(&d.app.repaint, 16.0);
        },
    );
}

/// While the background fetch runs, the toolbar ends with a spinner, `Background fetch…` and
/// Cancel. When the buttons leave too little room on their row, the three move to the next row
/// together: the label wrapped around the row before drew there and its box spanned both rows,
/// over every toolbar button (a loaded machine whose fetch was still running when a test
/// measured the layout).
#[test]
fn e2e_a_running_background_fetch_keeps_to_its_own_place_on_the_toolbar() {
    run_isolated!(
        "e2e_a_running_background_fetch_keeps_to_its_own_place_on_the_toolbar",
        |area| {
            let (_origin, me) = origin_and_clone(area, "me");
            fs::write(me.join("new.txt"), "new\n").expect("write new.txt");
            let mut d = Driver::open(&me);
            d.run_until("the repository to load", |app| !app.is_refreshing);

            // A write of CtrlGit's holds the repository: the fetch starts and waits for it,
            // running for as long as the test needs.
            let lock = d.app.repo_work.locks.of(&d.app.repo_root);
            let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
            let (held_tx, held_rx) = std::sync::mpsc::channel::<()>();
            let holder = std::thread::spawn(move || {
                let _writing = repo_work::hold(&lock);
                held_tx.send(()).unwrap();
                let _ = release_rx.recv();
            });
            held_rx.recv().unwrap();
            d.app.next_auto_fetch = std::time::Instant::now();
            d.run_until("the background fetch to start", |app| {
                app.auto_fetch_running.is_some()
            });

            // Every width puts the end of the button row somewhere else, down to the narrowest
            // window of the layout audit; some leave room for the spinner and not for the label.
            let mut problems = Vec::new();
            for width in (860..=1440).step_by(8) {
                d.viewport = vec2(width as f32, 900.0);
                d.settle();
                let label = d
                    .texts
                    .iter()
                    .find(|t| t.text == "Background fetch…")
                    .cloned();
                match label {
                    Some(label) if label.rows.len() == 1 => {}
                    Some(label) => problems.push(format!(
                        "[{width}] `Background fetch…` laid out on {} rows at {:?}",
                        label.rows.len(),
                        label.rect
                    )),
                    None => problems.push(format!("[{width}] no `Background fetch…`")),
                }
                if !d.has("Cancel") {
                    problems.push(format!("[{width}] no Cancel"));
                }
                for problem in d.layout_problems() {
                    problems.push(format!("[{width}] {problem}"));
                }
            }
            d.viewport = VIEWPORT;

            release_tx.send(()).unwrap();
            holder.join().unwrap();
            d.run_until("the background fetch to finish", |app| {
                app.auto_fetch_running.is_none()
            });
            assert!(
                problems.is_empty(),
                "{} layout problems:\n{}",
                problems.len(),
                problems.join("\n")
            );
        },
    );
}

/// The dialogs named after a branch, a remote or a tag, with names longer than the fork's of
/// the CHANGELOG, at the narrowest window (800×600) and the largest font: each opens inside the
/// screen and its buttons are inside it: a body taller than the window scrolls (review
/// 2026-11-25, M21: *Conflict Preview* and *Delete Remote Tag* had their title bar and buttons
/// off screen).
#[test]
fn fd_long_name_dialogs_at_the_narrowest_window() {
    run_isolated!("fd_long_name_dialogs_at_the_narrowest_window", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        d.settle();
        let long = "feature/PLATFORM-98765-replace-the-legacy-authentication-flow-with-oauth2-device-code-and-refresh-tokens";
        let pull = (PullMode::Merge, PullOptions::default());
        let left = || {
            crate::app::question_read::LeftRead::read(ctrlgit_core::ops::CommitsLeft {
                count: 10_000,
                commits: vec![("0123456789abcdef".into(), format!("0123456 {long}"))],
                tips: Vec::new(),
            })
        };
        let dialogs = [
            (
                "Conflict Preview",
                PromptModal::ConflictPreview(Box::new(
                    crate::app::conflict_preview::ConflictPreviewForm {
                        branch: "origin/fix".into(),
                        current: "main".into(),
                        merge: Ok(ctrlgit_core::ops::MergePreview {
                            conflicts: vec!["src/file.rs".into()],
                        }),
                        rebase: Ok(ctrlgit_core::ops::RebasePreview {
                            commits: 3,
                            checked: 1,
                            stop: None,
                            not_replayed: false,
                        }),
                        in_progress: None,
                    },
                )),
            ),
            (
                "Conflict Preview",
                PromptModal::ConflictPreview(Box::new(
                    crate::app::conflict_preview::ConflictPreviewForm {
                        branch: format!("origin/{long}"),
                        current: long.into(),
                        merge: Ok(ctrlgit_core::ops::MergePreview {
                            conflicts: vec![format!("{long}/very/deep/path/file.rs")],
                        }),
                        rebase: Ok(ctrlgit_core::ops::RebasePreview {
                            commits: 3,
                            checked: 1,
                            stop: None,
                            not_replayed: false,
                        }),
                        in_progress: None,
                    },
                )),
            ),
            (
                "Push To",
                PromptModal::PushTo {
                    branch: long.into(),
                    remotes: vec!["upstream-of-the-platform-team-fork".into(), "origin".into()],
                    remote: "upstream-of-the-platform-team-fork".into(),
                    target: long.into(),
                    set_upstream: false,
                    upstream: None,
                },
            ),
            (
                "Pull From",
                PromptModal::PullFrom {
                    remotes: vec!["upstream-of-the-platform-team-fork".into()],
                    branches: vec![long.into()],
                    remote: "upstream-of-the-platform-team-fork".into(),
                    branch: long.into(),
                    pull,
                },
            ),
            (
                "Delete Remote Branch",
                PromptModal::DestructiveConfirm {
                    action: DestructiveAction::DeleteRemoteBranches {
                        names: vec![format!("origin/{long}")],
                    },
                    read: crate::app::prompt_modal::GuardRead::NotAsked,
                },
            ),
            (
                "Confirm Delete Remote Tag",
                PromptModal::DeleteRemoteTagConfirm {
                    tag: format!("release-candidate-{long}"),
                    remote: "upstream-of-the-platform-team-fork".into(),
                },
            ),
            (
                "Remove Remote",
                PromptModal::RemoveRemoteConfirm {
                    name: "github-mycompany-platform-team-fork-of-the-authentication-service"
                        .into(),
                    left: left(),
                },
            ),
            (
                "Delete All Branches on Commit",
                PromptModal::DeleteAllBranchesConfirm {
                    commit_hash: "0123456789abcdef".into(),
                    branches: (0..9).map(|n| format!("{long}-{n}")).collect(),
                    force: false,
                    left: left(),
                },
            ),
            (
                "Delete All Tags on Commit",
                PromptModal::DeleteAllTagsConfirm {
                    remotes_said: format!("'{long}' is on the remote too: it stays there."),
                    commit_hash: "0123456789abcdef".into(),
                    tags: (0..9).map(|n| format!("{long}-{n}")).collect(),
                    left: left(),
                },
            ),
        ];
        let largest = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
        let mut problems = Vec::new();
        // A real 800×600 window at 100% zoom, in points.
        let base = ctrlgit_core::config::UI_ZOOM_BASE;
        for (size, (title, modal)) in [16.0, largest]
            .into_iter()
            .flat_map(|size| dialogs.clone().map(|dialog| (size, dialog)))
        {
            d.viewport = vec2(800.0, 600.0) / base;
            d.app.config.ui_font_size = size;
            crate::theme::set_ui_font_size(&d.ctx, size);
            d.app.prompt_modal = None;
            // *Repository refreshed* goes after 5 seconds: under a dialog, the branch beside it
            // moved and was taken for the dialog's.
            d.app.status_message = None;
            d.settle();
            let before = d.texts.clone();
            d.app.prompt_modal = Some(modal);
            d.settle_until_still();
            let step = format!(
                "{title} at {size} px ({})",
                if format!("{:?}", d.app.prompt_modal).contains("origin/fix") {
                    "short names"
                } else {
                    "long names"
                }
            );
            let Some((rect, _inside)) = d.window(title) else {
                problems.push(format!("{step}: no window; {:?}", d.visible_labels()));
                continue;
            };
            let screen = d.ctx.content_rect();
            if !screen.expand(0.5).contains_rect(rect) {
                problems.push(format!(
                    "{step}: window {rect:?} past the screen {screen:?}"
                ));
            }
            // Its buttons, drawn after its body, inside the window and on screen.
            let buttons: Vec<String> = _inside
                .iter()
                .filter(|w| w.role == Role::Button && !screen.expand(0.5).contains_rect(w.rect))
                .map(|w| format!("{} {:?}", w.label, w.rect))
                .collect();
            if !buttons.is_empty() {
                problems.push(format!("{step}: buttons off screen: {buttons:?}"));
            }
            let overlay = d.overlay_problems(&before);
            if !overlay.is_empty() {
                problems.push(format!("{step}: {overlay:#?}"));
            }
            // (`exercise_window` is not used: at this size it takes the main window's controls
            // under the dialog for its own, docs/ROADMAP.md.)
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// The Settings gear of the title bar is drawn whole at every window width from the minimum
/// (800 px at 100% zoom), in the graph and in Settings, at the default and the largest font: its
/// icon is not clipped by its zone (review 2026-11-25, M20: cut in half up to 900 px).
#[test]
fn fd_the_settings_gear_is_whole_in_a_narrow_window() {
    run_isolated!("fd_the_settings_gear_is_whole_in_a_narrow_window", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        // The gear's text shapes in the title bar: their rect and the clip they are drawn in.
        fn gears(shape: &Shape, clip: Rect, out: &mut Vec<(Rect, Rect)>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|s| gears(s, clip, out)),
                Shape::Text(text) if text.galley.text().contains('\u{E272}') => {
                    let rect = text.visual_bounding_rect();
                    if rect.top() < 40.0 {
                        out.push((rect, clip));
                    }
                }
                _ => {}
            }
        }
        let mut problems = Vec::new();
        let largest = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
        for (size, in_settings) in [
            (16.0, false),
            (16.0, true),
            (largest, false),
            (largest, true),
        ] {
            d.app.config.ui_font_size = size;
            crate::theme::set_ui_font_size(&d.ctx, size);
            d.app.active_tab = if in_settings {
                AppTab::Settings
            } else {
                AppTab::Graph
            };
            for px in [800.0, 850.0, 900.0, 1000.0, 1100.0, 1440.0] {
                d.viewport = vec2(px / ctrlgit_core::config::UI_ZOOM_BASE, 700.0);
                d.settle();
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, d.viewport)),
                    focused: true,
                    time: Some(d.clock),
                    ..Default::default()
                };
                d.clock += 1.0 / 60.0;
                let app = &mut d.app;
                let frame = &mut d.frame;
                let mut output = d.ctx.run_ui(input, |ui| {
                    eframe::App::logic(app, ui.ctx(), frame);
                    eframe::App::ui(app, ui, frame);
                });
                // No renderer here: a glyph drawn for the first time in this frame (Windows'
                // fonts) leaves a texture delta, which egui refuses to see dropped unapplied.
                output.textures_delta.clear();
                let mut found = Vec::new();
                for clipped in &output.shapes {
                    gears(&clipped.shape, clipped.clip_rect, &mut found);
                }
                let at = format!(
                    "{} at {px} px, font {size}",
                    if in_settings { "Settings" } else { "Graph" }
                );
                match found.as_slice() {
                    [] => problems.push(format!("{at}: no gear drawn")),
                    shapes => {
                        for (rect, clip) in shapes {
                            let seen = rect.intersect(*clip);
                            if seen.width() < rect.width() - 0.5 {
                                problems.push(format!(
                                    "{at}: the gear {:?} is clipped to {:?} ({:.0} of {:.0} pt shown)",
                                    rect.x_range(),
                                    clip.x_range(),
                                    seen.width().max(0.0),
                                    rect.width()
                                ));
                            }
                        }
                    }
                }
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// The zoom of the status bar at every interface font size and zoom: its percentage stays in
/// its slot between − and +, never over them (review 2026-11-25, B17).
#[test]
fn fd_status_bar_zoom_percent_fits_its_slot_at_every_font_size() {
    run_isolated!(
        "fd_status_bar_zoom_percent_fits_its_slot_at_every_font_size",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            use crate::keys::Shortcut;
            let low = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.start();
            let high = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
            let mut problems = Vec::new();
            // A wide window at three zooms, and the narrowest one (800 px at 100%), where the
            // zoom shares the bar with the console and the terminal.
            let windows = [(1.0, 1440.0), (1.2, 1440.0), (1.5, 1440.0), (1.0, 800.0)];
            for (size, (zoom, width)) in [low, 16.0, 19.0, high]
                .into_iter()
                .flat_map(|size| windows.map(|window| (size, window)))
            {
                d.app.config.ui_font_size = size;
                crate::theme::set_ui_font_size(&d.ctx, size);
                let ctx = d.ctx.clone();
                d.app.set_zoom_factor(&ctx, zoom);
                let points = if width < 1000.0 {
                    width / ctrlgit_core::config::UI_ZOOM_BASE
                } else {
                    width / zoom
                };
                d.viewport = vec2(points, 900.0 / zoom);
                d.settle_until_still();
                let at = format!("font {size} zoom {zoom} at {width} px");
                let pct = format!("{}%", (zoom * 100.0).round() as i32);
                let Some(text) = d.texts.iter().rev().find(|t| t.text == pct).map(|t| t.rect)
                else {
                    problems.push(format!("{at}: no `{pct}`"));
                    continue;
                };
                let screen = d.ctx.content_rect();
                for (label, glyph) in [
                    (Shortcut::ZoomIn.hint("Zoom In"), '\u{E3D4}'),
                    (Shortcut::ZoomOut.hint("Zoom Out"), '\u{E32A}'),
                ] {
                    let button = d.widget_matches(&label).first().map(|w| w.rect);
                    match button {
                        Some(button)
                            if screen.contains_rect(button) && d.icon_in(glyph, button) =>
                        {
                            if button.intersects(text.shrink(0.5)) {
                                problems.push(format!(
                                    "{at}: `{pct}` {:?} runs over `{label}` {:?}",
                                    text.x_range(),
                                    button.x_range()
                                ));
                            }
                        }
                        _ => problems.push(format!("{at}: `{label}` not drawn: {button:?}")),
                    }
                }
                let bar_problems: Vec<String> = d
                    .layout_problems()
                    .into_iter()
                    .filter(|p| p.contains(&pct))
                    .collect();
                if !bar_problems.is_empty() {
                    problems.push(format!("{at}: {bar_problems:?}"));
                }
            }
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// *Submodule Commits Not Pushed* with many submodules, at the narrowest window and the largest
/// font: the list scrolls and the choices stay on screen (code review 2026-11-25, merge of
/// phases 7–9: the list had no limit, and phase 8 added the line with the link to Settings).
#[test]
fn e2e_the_submodule_push_question_with_many_submodules_fits_the_narrowest_window() {
    run_isolated!(
        "e2e_the_submodule_push_question_with_many_submodules_fits_the_narrowest_window",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            d.settle();
            let submodules: Vec<_> = (0..40)
                .map(|i| ctrlgit_core::types::UnpushedSubmodule {
                    path: format!("deps/library-number-{i}"),
                    commits: vec!["0123456789abcdef0123456789abcdef01234567".into()],
                    branch: Some("main".into()),
                    remote: Some("origin".into()),
                    unchecked: None,
                })
                .collect();
            let largest = *ctrlgit_core::config::UI_FONT_SIZE_RANGE.end();
            let base = ctrlgit_core::config::UI_ZOOM_BASE;
            let mut problems = Vec::new();
            for size in [16.0, largest] {
                d.viewport = vec2(800.0, 600.0) / base;
                d.app.config.ui_font_size = size;
                crate::theme::set_ui_font_size(&d.ctx, size);
                d.app.prompt_modal = Some(PromptModal::SubmodulesNotPushed {
                    root: d.app.repo_root.clone(),
                    request: PushRequest::To {
                        remote: "origin".into(),
                        target: "main".into(),
                        set_upstream: false,
                    },
                    submodules: submodules.clone(),
                    on_branch: Some("main".into()),
                });
                d.settle_until_still();
                let Some((rect, inside)) = d.window("Submodule Commits Not Pushed") else {
                    problems.push(format!("{size} px: no window"));
                    continue;
                };
                let screen = d.ctx.content_rect();
                if !screen.expand(0.5).contains_rect(rect) {
                    problems.push(format!(
                        "{size} px: window {rect:?} past the screen {screen:?}"
                    ));
                }
                for choice in ["Cancel (Esc)", "Push Submodules First"] {
                    match inside.iter().find(|w| w.label == choice) {
                        Some(w) if screen.expand(0.5).contains_rect(w.rect) => {}
                        Some(w) => {
                            problems.push(format!("{size} px: {choice} off screen at {:?}", w.rect))
                        }
                        None => problems.push(format!("{size} px: no {choice}")),
                    }
                }
            }
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// The count on the *Changes* tab of the title bar fits its pill whatever its digits: the pill was
/// 20 points wide and the tab kept 24 for it, so from four digits the number came out of the pill
/// and touched the label ("Changes1600", seen in the real window on 2026-12-01). Up to 9 999 the
/// number is said whole; beyond, "9999+" (the list's title says it whole).
#[test]
fn e2e_the_changes_count_keeps_clear_of_its_label_with_many_digits() {
    run_isolated!(
        "e2e_the_changes_count_keeps_clear_of_its_label_with_many_digits",
        |area| {
            let repo = fixture_repo(area);
            for n in 0..1599 {
                fs::write(repo.join(format!("new-{n:04}.txt")), "new\n").expect("write");
            }
            let mut d = Driver::open(&repo);
            d.run_until("1600 changes", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.changes == 1600)
            });
            d.step(Vec::new());
            let label = text_rect(&d, "Changes");
            let count = text_rect(&d, "1600");
            assert!(
                count.left() >= label.right() + 4.0,
                "the count {count:?} runs into the label {label:?}"
            );
            assert!(
                (count.center().y - label.center().y).abs() < 2.0,
                "on the label's line"
            );
        }
    );
}

/// The widgets drawn under a scroll bar shown by the pointer at `near`, among those `inside`.
fn under_a_scroll_bar(d: &mut Driver, near: Pos2, inside: Rect) -> Vec<String> {
    hover(d, near);
    d.settle();
    assert!(!d.scroll_bars.is_empty(), "no scroll bar shows");
    d.widgets
        .iter()
        .filter(|w| inside.contains_rect(w.rect))
        .filter(|w| {
            // Not what holds the list (a dialog's window).
            d.scroll_bars.iter().any(|bar| {
                let overlap = w.rect.intersect(*bar);
                overlap.width() > 0.0 && overlap.height() > 0.0 && !w.rect.contains_rect(*bar)
            })
        })
        .map(|w| format!("`{}` {:?} under {:?}", w.label, w.rect, d.scroll_bars))
        .collect()
}

/// Review 2026-12-01b, B13 and its counter-review: the scroll bar's lane was kept in the changes
/// list only, and where it was added, a scroll area that shrinks sideways to its content took
/// the lane with it and drew its bar over the rows again. The eyes and menus at the end of the
/// sidebar's rows and the *Track File* buttons of *Locally Ignored Files* stay clear of the bar.
#[test]
fn e2e_the_sidebar_and_the_ignored_files_dialog_keep_their_buttons_clear_of_the_scroll_bar() {
    run_isolated!(
        "e2e_the_sidebar_and_the_ignored_files_dialog_keep_their_buttons_clear_of_the_scroll_bar",
        |area| {
            let repo = fixture_repo(area);
            for index in 0..60 {
                git(&repo, &["branch", &format!("feature-{index:02}")]);
            }
            let mut d = Driver::open(&repo);
            d.viewport = vec2(1280.0, 720.0);
            d.settle_until_still();

            // The sidebar: a row under the pointer shows its eye, the bar widens by the edge.
            let sidebar = d.app.config.sidebar_width;
            let row = text_rect(&d, "feature-03");
            hover(&mut d, row.center());
            d.settle();
            let inside = Rect::from_min_max(Pos2::ZERO, pos2(sidebar, d.viewport.y));
            let under = under_a_scroll_bar(&mut d, pos2(sidebar - 6.0, row.center().y), inside);
            assert_eq!(under, Vec::<String>::new(), "in the sidebar");

            // The dialog of the files marked Assume Unchanged, long enough to scroll.
            let files = (0..40)
                .map(|index| ctrlgit_core::types::LocalIgnoredFile {
                    path: format!("some/folder/file-{index:02}.txt"),
                    kind: ctrlgit_core::types::LocalIgnoreKind::AssumeUnchanged,
                })
                .collect();
            d.app.prompt_modal = Some(PromptModal::LocallyIgnoredFiles {
                filter: String::new(),
                files,
            });
            d.settle_until_still();
            let first = d.widget_matches("Track File")[0].rect;
            hover(&mut d, pos2(first.left() - 100.0, first.center().y));
            d.settle();
            let screen = Rect::from_min_size(Pos2::ZERO, d.viewport);
            let under =
                under_a_scroll_bar(&mut d, pos2(first.right() + 3.0, first.center().y), screen);
            assert_eq!(under, Vec::<String>::new(), "in Locally Ignored Files");
        }
    );
}

/// eframe saves the window's place and size (the app's `persistence` feature, corrected by
/// `window_state`), and nothing of egui's memory: that changes with every frame and would rewrite
/// the file every 30 seconds.
#[test]
fn e2e_eframe_keeps_only_the_window() {
    run_isolated!("e2e_eframe_keeps_only_the_window", |area| {
        let repo = fixture_repo(area);
        let d = Driver::open(&repo);
        assert!(!eframe::App::persist_egui_memory(&d.app));
    });
}

/// A message that says what the bin took ends with it: on a window 1440 or 1920 points wide the
/// status bar shows it whole, the bin's part included (the release review of 2026-12-07, minor
/// 22: *Used incoming version for 'logo.p…*, the rest only in the Git Console).
#[test]
fn e2e_the_status_bar_shows_whole_what_the_bin_took() {
    run_isolated!("e2e_the_status_bar_shows_whole_what_the_bin_took", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.run_until("the repository to load", |app| !app.is_refreshing);
        let bin = ctrlgit_core::trash::bin_name();
        let said = format!(
            "Used incoming version for 'assets/logo.png'; 'assets/logo.png' as it was is in the \
             {bin}"
        );
        for width in [1440.0, 1920.0] {
            d.viewport = vec2(width, 1000.0);
            d.app.set_status(said.clone());
            d.settle();
            let shown = d
                .texts
                .iter()
                .find(|hit| hit.text == said)
                .unwrap_or_else(|| panic!("[{width}] not on the bar: {:?}", d.visible_labels()));
            assert_eq!(
                shown.rows.iter().sum::<usize>(),
                said.chars().count(),
                "[{width}] cut short on the bar"
            );
        }
        d.viewport = VIEWPORT;
    });
}

/// The four menus stay on the bar while their titles fit: *View* and *Help* went into *File*
/// under 1550 px with the bar half empty. *View* starts with the tabs, the Reflog by its one
/// name and key, and ticks what is on; *Keyboard Shortcuts* is in *Help* alone (interface review
/// 0.33, A1, A2, A4, X11).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_menu_bar__e2e_the_four_menus_stay_while_they_fit_and_view_ticks_what_is_on() {
    run_isolated!(
        "app_menu_bar__e2e_the_four_menus_stay_while_they_fit_and_view_ticks_what_is_on",
        |area| {
            use crate::keys::Shortcut;
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            for width in [1280.0, 1024.0] {
                d.viewport = vec2(width, 800.0);
                d.settle_until_still();
                for title in ["File", "Repository", "View", "Help"] {
                    let on_bar = d
                        .texts
                        .iter()
                        .any(|hit| hit.text == title && hit.rect.top() < 40.0);
                    assert!(
                        on_bar,
                        "{title} on the bar at {width} px: {:?}",
                        d.visible_labels()
                    );
                }
            }
            d.viewport = VIEWPORT;
            d.settle_until_still();

            d.click_label("View");
            assert_eq!(d.toggled("Graph"), Some(true), "{:?}", d.visible_labels());
            assert_eq!(d.toggled("Compare"), Some(false));
            assert_eq!(d.toggled("Reflog Explorer"), Some(false));
            assert!(d.has(&Shortcut::Reflog.label()));
            assert_eq!(d.toggled("Left Sidebar"), Some(d.app.is_sidebar_visible()));
            assert_eq!(
                d.toggled("Inspector Panel"),
                Some(d.app.is_inspector_visible())
            );
            assert_eq!(d.toggled("Git Console"), Some(false));
            assert_eq!(d.toggled("Terminal Drawer"), Some(false));
            assert_eq!(d.toggled("Word Wrap"), Some(d.app.config.diff_word_wrap));
            assert!(!d.has("Keyboard Shortcuts"));
            d.click_label("Reflog Explorer");
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Reflog);

            d.click_label("View");
            assert_eq!(d.toggled("Reflog Explorer"), Some(true));
            assert_eq!(d.toggled("Graph"), Some(false));
            d.click_label("Git Console");
            d.settle();
            assert!(d.app.console_state.is_open);
            d.click_label("View");
            assert_eq!(d.toggled("Git Console"), Some(true), "ticked while open");
            d.click_label("Graph");
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Graph);
        }
    );
}

/// Under a dialog the keys of the window wait for it, one rule for all: Ctrl+B, Ctrl+Shift+B,
/// Ctrl+J, Ctrl+` and the zoom moved the window behind a question (interface review 0.33, C7).
/// Once the dialog is answered they work again.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_menu_bar__e2e_the_window_keys_wait_under_a_dialog() {
    run_isolated!(
        "app_menu_bar__e2e_the_window_keys_wait_under_a_dialog",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.click_label("Create branch...");
            assert!(d.app.prompt_modal.is_some(), "a dialog is open");
            let inspector = d.app.is_inspector_visible();
            let sidebar = d.app.is_sidebar_visible();
            let zoom = d.app.config.ui_zoom_factor;
            let ctrl = Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            };
            d.key(Key::B, ctrl);
            d.key(
                Key::B,
                Modifiers {
                    shift: true,
                    ..ctrl
                },
            );
            d.key(Key::J, ctrl);
            d.key(Key::Backtick, Modifiers::CTRL);
            d.key(Key::Equals, ctrl);
            assert!(d.app.prompt_modal.is_some(), "the dialog stays");
            assert_eq!(d.app.is_inspector_visible(), inspector, "Ctrl+B waits");
            assert_eq!(d.app.is_sidebar_visible(), sidebar, "Ctrl+Shift+B waits");
            assert!(!d.app.console_state.is_open, "Ctrl+J waits");
            assert!(!d.app.terminal_state.is_open, "Ctrl+` waits");
            assert_eq!(d.app.config.ui_zoom_factor, zoom, "the zoom waits");

            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.prompt_modal.is_none());
            d.key(Key::J, ctrl);
            assert!(
                d.app.console_state.is_open,
                "Ctrl+J once the dialog is gone"
            );
            d.key(Key::B, ctrl);
            assert_ne!(d.app.is_inspector_visible(), inspector, "Ctrl+B too");
        }
    );
}

/// During a merge the bar kept 210 px for a button it no longer has: a failure was cut short
/// with the room beside it empty (review of the 0.34, minor 22).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_status_message__e2e_a_failure_during_a_merge_has_the_bars_room() {
    run_isolated!(
        "app_status_message__e2e_a_failure_during_a_merge_has_the_bars_room",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| !app.is_refreshing);
            let said = "Could not discard 'reports/q4-summary.xlsx': it is in use";
            d.viewport = vec2(1100.0, 800.0);
            d.app.set_status(said.to_string());
            d.settle();
            let shown = d
                .texts
                .iter()
                .find(|hit| hit.text == said)
                .unwrap_or_else(|| panic!("not on the bar: {:?}", d.visible_labels()));
            assert_eq!(
                shown.rows.iter().sum::<usize>(),
                said.chars().count(),
                "cut short on the bar"
            );
            d.viewport = VIEWPORT;
        }
    );
}

/// The merge tool's warning of picks not saved is read whole on the bar: as a passing note it
/// had 260 px, and in the real window it read *Your picks in the merge tool for 'a…* (the retry
/// of B1 on Windows, phase 9b of the 0.34).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_status_message__e2e_the_warning_of_picks_not_saved_is_shown_whole() {
    run_isolated!(
        "app_status_message__e2e_the_warning_of_picks_not_saved_is_shown_whole",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| !app.is_refreshing);
            let said = format!(
                "Your picks for 'src/conflict.txt' {}",
                crate::app::shortcuts::PICKS_NOT_SAVED
            );
            d.app.set_status(said.clone());
            d.settle();
            assert!(crate::app::is_warning_status(&said));
            let shown = d
                .texts
                .iter()
                .find(|hit| hit.text == said)
                .unwrap_or_else(|| panic!("not on the bar: {:?}", d.visible_labels()));
            assert_eq!(
                shown.rows.iter().sum::<usize>(),
                said.chars().count(),
                "cut short on the bar"
            );
        }
    );
}
