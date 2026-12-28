//! Diffs, blame and the file view: text, images, Git LFS, whitespace.

use super::*;

#[test]
fn e2e_blame_loads_in_the_background() {
    run_isolated!("e2e_blame_loads_in_the_background", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        ctrlgit_core::git::exec::take_window_thread_work();
        d.app.editor_blame_active = true;
        d.app.open_editor_file("a.txt".into());
        d.run_until("the blame of a.txt", |app| {
            app.editor_blame.result.is_some()
        });
        let work = ctrlgit_core::git::exec::take_window_thread_work();
        assert!(
            work.git.is_empty() && work.disk_reads.is_empty(),
            "git blame must not run on the window's thread: {work:?}"
        );
        let blame = d.app.editor_blame.result.as_ref().expect("blame");
        assert_eq!(blame.lines.len(), 2);
        assert!(d.app.editor_blame_active);
    });
}

#[test]
fn e2e_diff_style_setting_applies_now_and_after_a_restart() {
    run_isolated!(
        "e2e_diff_style_setting_applies_now_and_after_a_restart",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert_eq!(d.app.inspector_state.diff_mode, DiffMode::Unified);

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Diff, Blame & Merge");
            d.click_label("Side-by-Side (Split)");
            assert_eq!(d.app.config.diff_style, "side-by-side");
            d.settle();
            assert_eq!(d.app.inspector_state.diff_mode, DiffMode::SideBySide);

            // A restart reads the saved file.
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(saved.diff_style, "side-by-side");
            let mut restarted = Driver::open_with_config(&repo, saved);
            restarted.settle();
            assert_eq!(
                restarted.app.inspector_state.diff_mode,
                DiffMode::SideBySide
            );

            // The diff toolbar's toggle is the same setting.
            restarted.app.set_diff_mode(DiffMode::Unified);
            assert_eq!(ctrlgit_core::config::load_config().diff_style, "unified");
        },
    );
}

#[test]
fn e2e_blame_settings_hide_and_reread_blame() {
    run_isolated!("e2e_blame_settings_hide_and_reread_blame", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        d.app.editor_blame_active = true;
        d.app.open_editor_file("a.txt".into());
        d.run_until("the blame of a.txt", |app| {
            app.editor_blame.result.is_some()
        });

        // -w -M changed: the blame is read again.
        d.app.config.blame_ignore_whitespace_and_moves = true;
        d.settle();
        assert!(d.app.editor_blame_active);
        d.run_until("the blame read again", |app| {
            app.editor_blame.result.is_some()
        });

        // Blame turned off: the blame closes and its button is gone.
        d.app.config.blame_enabled = false;
        d.settle();
        assert!(!d.app.editor_blame_active);
        assert!(d.app.editor_blame.result.is_none());
        assert!(!d.has("Toggle Git Blame"));
    });
}

#[test]
fn e2e_diff_stays_where_it_is_scrolled_after_esc_and_staging() {
    run_isolated!(
        "e2e_diff_stays_where_it_is_scrolled_after_esc_and_staging",
        |area| {
            let repo = fixture_repo(area);
            let body: String = (0..400).map(|n| format!("line {n}\n")).collect();
            fs::write(repo.join("long.txt"), &body).expect("write long.txt");
            git(&repo, &["add", "long.txt"]);
            git(&repo, &["commit", "-qm", "long"]);
            let edited: String = (0..400)
                .map(|n| {
                    if n % 40 == 0 {
                        format!("CHANGED {n}\n")
                    } else {
                        format!("line {n}\n")
                    }
                })
                .collect();
            fs::write(repo.join("long.txt"), edited).expect("edit long.txt");
            let mut d = Driver::open(&repo);
            let file = FileChange {
                status: "M".into(),
                path: "long.txt".into(),
                old_path: None,
            };
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.inspector_state.is_working_tree = true;
            d.app.request_file_diff(DiffSource::Unstaged, &file, true);
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|diff| diff.contains("+CHANGED 360"))
            });
            d.settle();
            assert!(d.has("CHANGED 0"), "the first change is in view on open");
            d.click_label(&crate::keys::Shortcut::PreviousChange.hint("Previous Change"));
            d.settle();
            assert!(
                d.has("CHANGED 360") && !d.has("CHANGED 0"),
                "at the last change"
            );

            // A click places the caret; Esc drops it and the diff stays where it is.
            d.click_label("CHANGED 360");
            d.settle();
            assert!(
                d.app
                    .inspector_state
                    .diff_selection
                    .view
                    .selection
                    .is_some()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(
                d.app
                    .inspector_state
                    .diff_selection
                    .view
                    .selection
                    .is_none()
            );
            assert!(
                d.app.inspector_state.selected_file.is_some(),
                "the first Esc keeps the diff open"
            );
            assert!(
                d.has("CHANGED 360") && !d.has("CHANGED 0"),
                "Esc keeps the diff where it is"
            );

            // Staging the line under the caret reads the diff again, still at the same place.
            d.click_label("CHANGED 360");
            d.settle();
            d.context_click_label("CHANGED 360");
            d.click_label("Stage Selected Lines (1)");
            let index = repo.clone();
            d.run_until("the line to be staged", move |_| {
                git_stdout(&index, &["show", ":long.txt"]).contains("CHANGED 360")
            });
            d.run_until("the diff read again", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|diff| !diff.contains("+CHANGED 360"))
            });
            d.settle();
            assert!(!d.has("CHANGED 0"), "staging keeps the diff where it is");

            // Closing the diff frees its layout.
            assert!(crate::inspector::diff_view::diff_layouts_kept(&d.ctx) > 0);
            d.key(Key::Escape, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(
                d.app.inspector_state.diff_content.is_none(),
                "Esc closed the diff"
            );
            assert_eq!(crate::inspector::diff_view::diff_layouts_kept(&d.ctx), 0);
        },
    );
}

#[test]
fn e2e_collapse_unchanged_off_shows_the_whole_file() {
    run_isolated!("e2e_collapse_unchanged_off_shows_the_whole_file", |area| {
        let repo = fixture_repo(area);
        let body: String = (1..=40).map(|n| format!("line {n}\n")).collect();
        fs::write(repo.join("long.txt"), &body).expect("write long.txt");
        git(&repo, &["add", "long.txt"]);
        git(&repo, &["commit", "-qm", "long"]);
        fs::write(
            repo.join("long.txt"),
            body.replace("line 20\n", "line twenty\n")
                .replace("line 35\n", "line thirty-five\n"),
        )
        .expect("edit long.txt");
        let mut d = Driver::open(&repo);
        let file = FileChange {
            status: "M".into(),
            path: "long.txt".into(),
            old_path: None,
        };
        d.app.inspector_state.selected_file = Some(file.clone());
        d.app.inspector_state.is_working_tree = true;
        d.app.request_file_diff(DiffSource::Unstaged, &file, true);
        d.run_until("the collapsed diff", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| diff.contains("+line twenty"))
        });
        let collapsed = d.app.inspector_state.diff_content.clone().unwrap();
        assert!(
            !collapsed.contains(" line 1\n"),
            "5 lines of context only:\n{collapsed}"
        );

        d.app.config.flow_diff_collapse_unchanged = false;
        d.run_until("the whole file", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| diff.contains(" line 1\n"))
        });
        assert!(
            d.app
                .inspector_state
                .diff_content
                .as_deref()
                .unwrap()
                .contains(" line 40\n")
        );
        d.app.config.flow_diff_collapse_unchanged = true;
        d.run_until("the changes only", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| !diff.contains(" line 1\n"))
        });
        d.settle();

        // The diff header's button switches between the changes and the whole file, the first
        // change is focused automatically on open, and the arrows step through the changes
        // with wrap-around.
        d.click_label("Show Full File");
        assert!(!d.app.config.flow_diff_collapse_unchanged);
        d.run_until("the whole file from the button", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| diff.contains(" line 1\n"))
        });
        d.settle();
        assert_eq!(
            d.app.inspector_state.diff_selection.active_change,
            Some(0),
            "first diff is focused automatically on open"
        );
        d.click_label("Next Change (F7)");
        d.settle();
        assert_eq!(d.app.inspector_state.diff_selection.active_change, Some(1));
        d.click_label("Next Change (F7)");
        d.settle();
        assert_eq!(
            d.app.inspector_state.diff_selection.active_change,
            Some(0),
            "wraps around to the first change"
        );
        d.click_label(&crate::keys::Shortcut::PreviousChange.hint("Previous Change"));
        d.settle();
        assert_eq!(
            d.app.inspector_state.diff_selection.active_change,
            Some(1),
            "wraps around to the last change"
        );
        d.click_label("Show Changes Only");
        assert!(d.app.config.flow_diff_collapse_unchanged);
        d.run_until("the changes only again", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| !diff.contains(" line 1\n"))
        });
    });
}

#[test]
fn e2e_settings_editor_sets_autocrlf_for_the_repository() {
    run_isolated!(
        "e2e_settings_editor_sets_autocrlf_for_the_repository",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Editor & Line Endings");
            // The card's values come from a read on a thread.
            d.run_until("core.autocrlf read for the card", |app| {
                app.settings_state.git_config.is_some()
            });
            d.settle();
            assert_eq!(d.app.config.editor_font_size, 14.0);
            assert_eq!(d.app.config.editor_tab_size, 4);
            // "input" is offered for this repository (first row) and globally (second row).
            let this_repository = d
                .widget_matches("input")
                .into_iter()
                .map(|w| w.center)
                .min_by(|a, b| a.y.total_cmp(&b.y))
                .expect("autocrlf choices are shown");
            d.click(this_repository);
            let root = repo.to_str().unwrap().to_string();
            d.run_until("core.autocrlf written by its job", |_| {
                ctrlgit_core::ops::get_autocrlf(&root, false).as_deref() == Some("input")
            });
            d.run_until("the page says what git answered", |app| {
                app.settings_state
                    .feedback_message
                    .as_ref()
                    .is_some_and(|(said, _)| {
                        said == "core.autocrlf in this repository set to input"
                    })
            });
            d.settle();
            d.click_label("CRLF");
            assert_eq!(d.app.config.editor_line_ending, "crlf");
        },
    );
}

#[test]
fn e2e_clicking_a_changed_file_loads_its_diff_in_the_background() {
    run_isolated!(
        "e2e_clicking_a_changed_file_loads_its_diff_in_the_background",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            d.click_label("b.txt");
            assert_eq!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("dir/b.txt"),
                "the file is selected on the click itself"
            );
            d.run_until("the diff to arrive", |app| {
                !app.diff_loading
                    && app
                        .inspector_state
                        .diff_content
                        .as_deref()
                        .is_some_and(|diff| diff.contains("+bee changed"))
            });
        },
    );
}

#[test]
fn e2e_alt_left_while_editing_a_file_moves_the_caret_and_keeps_it_open() {
    run_isolated!(
        "e2e_alt_left_while_editing_a_file_moves_the_caret_and_keeps_it_open",
        |area| {
            // Alt+← is a word back in a text field (Option+← on macOS); it closed the file being
            // edited (docs/reviews/CODE_REVIEW_2026-11.md, 5.7).
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.open_file_in_editor("a.txt".into());
            d.settle_until_still();
            let text = d
                .texts
                .iter()
                .find(|hit| hit.text.contains("two"))
                .map(|hit| hit.rect.center())
                .expect("the file's text is shown");
            d.click(text);
            d.settle();
            assert!(
                d.ctx.egui_wants_keyboard_input(),
                "the editor has the keyboard"
            );
            d.key(Key::ArrowLeft, Modifiers::ALT);
            assert_eq!(d.app.editor_file_path.as_deref(), Some("a.txt"));

            // Outside the text it still goes back.
            d.ctx.memory_mut(|memory| memory.stop_text_input());
            d.settle();
            d.key(Key::ArrowLeft, Modifiers::ALT);
            assert_eq!(d.app.editor_file_path, None);
        },
    );
}

#[test]
fn e2e_what_may_be_a_secret_goes_to_the_ai_only_once_agreed_to() {
    run_isolated!(
        "e2e_what_may_be_a_secret_goes_to_the_ai_only_once_agreed_to",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("settings.py"), "api_key = \"abcdefgh12345\"\n").unwrap();
            git(&repo, &["add", "settings.py"]);
            // An endpoint that holds a request until `release`, then fails it.
            let (address, release) = held_ai_endpoint();
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::OpenAi;
                app.config.ai.api_key = "key".into();
                app.config.ai.endpoint = format!("http://{address}/v1");
                app.config.ai.model = "stub-model".into();
            });
            d.settle();
            let asked = |app: &CtrlGitApp| {
                matches!(app.prompt_modal, Some(PromptModal::SendCommitToAi { .. }))
            };

            // Cancelled, nothing goes.
            d.click_label("\u{E6A2} AI Generate");
            d.run_until("the question", asked);
            d.settle();
            assert!(!d.app.ai_generating, "nothing is on its way");
            assert!(
                status_text(&d.app).contains("Nothing sent yet"),
                "the status no longer says it is sending: {}",
                status_text(&d.app)
            );
            assert!(
                d.has_text_starting_with("The changes to 'settings.py' may hold a password"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Show exactly what is sent");
            d.settle();
            let Some(PromptModal::SendCommitToAi {
                text, show_text, ..
            }) = &d.app.prompt_modal
            else {
                panic!("still asked");
            };
            assert!(*show_text && text.iter().any(|line| line.contains("abcdefgh12345")));
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert!(
                status_text(&d.app).contains("nothing was sent"),
                "{}",
                status_text(&d.app)
            );

            // Agreed to, it goes to the endpoint named.
            d.click_label("\u{E6A2} AI Generate");
            d.run_until("the question", asked);
            d.settle();
            d.click_label("Send to AI");
            d.settle();
            assert!(d.app.ai_generating);
            assert!(
                status_text(&d.app).contains(&address),
                "{}",
                status_text(&d.app)
            );
            release.store(true, std::sync::atomic::Ordering::SeqCst);
            d.run_until("the request to fail", |app| !app.ai_generating);
            d.settle();
            assert!(
                status_text(&d.app).contains("AI generation failed"),
                "{}",
                status_text(&d.app)
            );
        }
    );
}

#[test]
fn e2e_a_commit_message_names_who_gets_the_diff() {
    run_isolated!("e2e_a_commit_message_names_who_gets_the_diff", |area| {
        let repo = fixture_repo(area);
        // Held until the status was seen: who gets the diff is named once the thread that
        // looks for the recipient answers (phase 6a of the 0.34 plan), before the request ends.
        let (address, release) = held_ai_endpoint();
        let named = format!("Ollama (llama3) at {address}");
        let endpoint = format!("http://{address}");
        let mut d = Driver::open_with(&repo, |app| {
            app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
            app.config.ai.model = "llama3".into();
            app.config.ai.endpoint = endpoint;
            // Straight to the request: the question before it is another test's.
            app.config.ai.ask_before_sending = false;
        });
        d.settle();
        d.click_label("\u{E6A2} AI Generate");
        d.run_until("the recipient named", |app| {
            status_text(app).contains(&named)
        });
        release.store(true, std::sync::atomic::Ordering::SeqCst);
        d.run_until("the request to fail", |app| !app.ai_generating);
        d.settle();
        assert!(
            status_text(&d.app).contains("AI generation failed"),
            "{}",
            status_text(&d.app)
        );
        assert!(
            d.app.inspector_state.commit_message.is_empty(),
            "nothing came back"
        );

        // Settings says the same before anything goes, and so does its test.
        d.key(Key::Comma, Modifiers::CTRL);
        d.settle();
        d.click_label("AI Assistant");
        d.settle();
        assert!(
            d.has(&format!("Goes to {named}, and to nobody else")),
            "{:?}",
            d.visible_labels()
        );
        d.click_label("\u{E2DE} Test Connection");
        d.run_until("the test to end", |app| {
            app.settings_state.ai_test_status.is_some()
        });
        let tested = d
            .app
            .settings_state
            .ai_test_status
            .clone()
            .expect("a result")
            .expect_err("nothing listens there");
        assert!(tested.starts_with(&format!("{named}: ")), "{tested}");
    });
}

#[test]
fn e2e_rebase_editor_rewords_several_selected_commits() {
    run_isolated!(
        "e2e_rebase_editor_rewords_several_selected_commits",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let commits: HashSet<String> = ["HEAD", "HEAD~1"]
                .iter()
                .map(|rev| git_stdout(&repo, &["rev-parse", rev]).trim().to_string())
                .collect();
            d.app.selected_hashes = commits;

            d.context_click_label("second");
            d.click_label("\u{E3B4} Edit messages of 2 commits...");
            assert!(
                d.app.rebase_editor.is_some(),
                "the editor replaces the graph"
            );
            d.target("Start Rebase").expect("the editor is shown");

            // The newest reworded commit's message is focused: replace it.
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("second, reworded");
            d.click_label("Start Rebase");
            d.run_until("the rebase to finish", |app| {
                app.rebase_editor.is_none()
                    && !app.git_action_running()
                    && app.local_jobs_pending == 0
            });

            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s"]).trim(),
                "second, reworded\nbase"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n",
                "uncommitted changes are kept"
            );
        },
    );
}

#[test]
fn e2e_rebase_editor_stops_at_a_commit_to_edit() {
    run_isolated!("e2e_rebase_editor_stops_at_a_commit_to_edit", |area| {
        // `edit` stops the rebase without an error, as git does; the status bar says so
        // instead of "completed" (docs/reviews/GIT_SEMANTICS_AUDIT.md, 24).
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        d.app.selected_hashes = [head].into_iter().collect();
        d.context_click_label("second");
        d.click_label("\u{E026} Interactive rebase from here...");
        d.target("Start Rebase").expect("the editor is shown");
        d.key(Key::E, Modifiers::NONE);
        d.settle();
        assert_eq!(
            d.app.rebase_editor.as_ref().unwrap().steps()[0].action,
            ctrlgit_core::RebaseAction::Edit
        );
        d.click_label("Start Rebase");
        d.run_until("the rebase to stop", |app| {
            app.rebase_editor.is_none() && app.local_jobs_pending == 0
        });
        let status = d
            .app
            .status_message
            .as_ref()
            .map(|(text, _)| text.clone())
            .unwrap_or_default();
        assert!(status.starts_with("Stopped at"), "{status}");
        assert_eq!(
            ctrlgit_core::git::gitdir::detect_operation(&repo).as_deref(),
            Some("rebase")
        );
    });
}

#[test]
fn e2e_rebase_editor_cherry_picks_selected_commits_dropping_one() {
    run_isolated!(
        "e2e_rebase_editor_cherry_picks_selected_commits_dropping_one",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-qb", "topic", "HEAD~1"]);
            fs::write(repo.join("one.txt"), "one\n").unwrap();
            git(&repo, &["add", "one.txt"]);
            git(&repo, &["commit", "-qm", "topic one"]);
            fs::write(repo.join("two.txt"), "two\n").unwrap();
            git(&repo, &["add", "two.txt"]);
            git(&repo, &["commit", "-qm", "topic two"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["stash", "pop", "-q"]);
            let mut d = Driver::open(&repo);
            d.app.selected_hashes = ["topic", "topic~1"]
                .iter()
                .map(|rev| git_stdout(&repo, &["rev-parse", rev]).trim().to_string())
                .collect();

            d.context_click_label("topic two");
            d.click_label("\u{E830} Cherry-Pick 2 commit(s)...");
            d.target("Start Cherry-Pick").expect("the editor is shown");
            // The newest row is selected: drop it.
            d.key(Key::D, Modifiers::NONE);
            assert_eq!(
                d.app
                    .rebase_editor
                    .as_ref()
                    .map(|editor| editor.rows[0].action),
                Some(ctrlgit_core::RebaseAction::Drop)
            );
            d.click_label("Start Cherry-Pick");
            d.run_until("the cherry-pick to finish", |app| {
                app.rebase_editor.is_none()
                    && !app.git_action_running()
                    && app.local_jobs_pending == 0
            });

            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s", "main"]).trim(),
                "topic one\nsecond\nbase"
            );
            assert_eq!(
                git_stdout(&repo, &["symbolic-ref", "--short", "HEAD"]).trim(),
                "main"
            );
        },
    );
}

#[test]
fn e2e_diffs_and_refreshes_start_no_git_process() {
    run_isolated!("e2e_diffs_and_refreshes_start_no_git_process", |area| {
        // On Windows a git process can cost a second; clicks and refreshes read in process.
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);

        let before = last_git_command_id();
        d.click_label("b.txt");
        d.run_until("the diff of b.txt", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| diff.contains("+bee changed"))
        });
        assert_eq!(
            git_commands_since(&repo, before),
            Vec::<String>::new(),
            "a working-tree diff"
        );
        d.key(Key::Escape, Modifiers::NONE);

        d.context_click_label("second");
        d.click_label("\u{E478} Create Tag Here…");
        match d.app.prompt_modal.as_mut() {
            Some(PromptModal::CreateTag { name, .. }) => *name = "v1".into(),
            _ => panic!("expected the tag dialog"),
        }
        // The commit's menu asked which diff tool its *Open in Diff Tool* runs: one
        // `git config` on the tool thread, which can end after the click. It is the menu's.
        crate::tool_probe::settle();
        let before = last_git_command_id();
        d.click_label("Create Tag");
        d.run_until("the tag and the refresh after it", |app| {
            app.local_jobs_pending == 0
                && !app.is_refreshing
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.tags.iter().any(|t| t.name == "v1"))
        });
        let commands = git_commands_since(&repo, before);
        assert_eq!(
            commands.len(),
            1,
            "only the tag itself runs git: {commands:?}"
        );
        assert!(commands[0].starts_with("git tag"), "{commands:?}");
    });
}

/// The Git LFS buttons of Settings run on the app's job queue, never on the UI thread (most go
/// to the server): the page waits for the answer and then says how it went. Without git-lfs
/// they are off, the page saying to install it.
#[test]
fn e2e_settings_lfs_actions_run_on_the_job_queue() {
    run_isolated!("e2e_settings_lfs_actions_run_on_the_job_queue", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.app.active_tab = AppTab::Settings;
        d.app.settings_state.active_category = crate::settings::SettingsCategory::GitLfs;
        d.settle();

        if !ctrlgit_core::ops::is_lfs_installed() {
            d.click_label("\u{EC54} Prune LFS Cache Now");
            assert_eq!(
                d.app.settings_state.lfs_actions_pending, 0,
                "nothing to run without git-lfs"
            );
            assert!(d.has("\u{E4E0} git-lfs binary was not found on PATH. Install Git LFS (https://git-lfs.com) to track files."));
            return;
        }
        // What the page reads on its thread adds rows above the button: a click aimed before
        // would land beside it (the Linux runner, which has git-lfs).
        d.run_until("the page has read the repository's Git LFS state", |app| {
            app.settings_state.cached_lfs_state.is_some()
                && app.settings_state.lfs_state_rx.is_none()
        });
        d.settle();
        ctrlgit_core::git::exec::take_window_thread_work();
        d.click_label("\u{EC54} Prune LFS Cache Now");
        // The answer may be here already: with no remote the prune is refused in a moment.
        let work = ctrlgit_core::git::exec::take_window_thread_work();
        assert!(
            work.git.is_empty(),
            "queued, not run in the click's frame: {work:?}"
        );
        d.run_until("the prune answers", |app| {
            app.settings_state.lfs_actions_pending == 0
                && app.settings_state.feedback_message.is_some()
        });
        let (message, _) = d
            .app
            .settings_state
            .feedback_message
            .clone()
            .expect("the page says how it went");
        // The repository has no remote: nobody to ask what may go.
        assert!(
            message.starts_with("Nothing was pruned: ") && message.contains("LFS"),
            "{message}"
        );
    });
}

/// The LFS locks dialog releases your own locks and takes someone else's only after asking:
/// `git lfs unlock` without force fails on them.
#[test]
fn e2e_lfs_locks_dialog_unlocks_yours_and_asks_before_forcing_theirs() {
    run_isolated!(
        "e2e_lfs_locks_dialog_unlocks_yours_and_asks_before_forcing_theirs",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let lock = |path: &str, owner: &str, ours: Option<bool>| ctrlgit_core::ops::LfsLock {
                id: path.len().to_string(),
                path: path.to_string(),
                owner: owner.to_string(),
                locked_at: "2026-11-01T10:00:00Z".to_string(),
                ours,
            };
            d.app.prompt_modal = Some(PromptModal::LfsLocks {
                locks: vec![
                    lock("art/hero.psd", "Alice", Some(false)),
                    lock("data.bin", "Me", Some(true)),
                ],
            });
            d.settle();
            assert!(d.has("locked by Alice, since 2026-11-01"));
            assert!(d.has("locked by Me (you), since 2026-11-01"));
            assert_eq!(
                d.count_text("\u{E306} Unlock"),
                1,
                "only your own lock is released plainly"
            );
            assert_eq!(
                d.count_text("Force Unlock…"),
                1,
                "only someone else's lock is forced"
            );

            d.click_label("Force Unlock…");
            match &d.app.prompt_modal {
                Some(PromptModal::DestructiveConfirm {
                    action: DestructiveAction::ForceUnlockLfs { path, owner },
                    ..
                }) => {
                    assert_eq!((path.as_str(), owner.as_str()), ("art/hero.psd", "Alice"));
                }
                other => panic!("the force unlock asks first, got {other:?}"),
            }
            assert!(d.has("Take Alice's Git LFS lock on 'art/hero.psd' away? Changes Alice is making to it can then conflict with yours."));
            d.click_label("Cancel");
            assert!(d.app.prompt_modal.is_none(), "nothing is forced on Cancel");
        },
    );
}

#[test]
fn e2e_diff_view_rereads_another_encoding_wraps_and_highlights_a_word() {
    run_isolated!(
        "e2e_diff_view_rereads_another_encoding_wraps_and_highlights_a_word",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("latin.txt"), b"caf\xe9 au lait\n").expect("write latin.txt");
            git(&repo, &["add", "latin.txt"]);
            git(&repo, &["commit", "-qm", "latin"]);
            fs::write(repo.join("latin.txt"), b"caf\xe9 cr\xe8me au lait\n")
                .expect("edit latin.txt");
            let mut d = Driver::open(&repo);
            let file = FileChange {
                status: "M".into(),
                path: "latin.txt".into(),
                old_path: None,
            };
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.inspector_state.is_working_tree = true;
            d.app.request_file_diff(DiffSource::Unstaged, &file, true);
            d.run_until("the diff read as UTF-8", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|diff| diff.contains("+caf"))
            });
            d.settle();
            assert!(d.app.diff_has_invalid_utf8, "Latin-1 bytes aren't UTF-8");
            assert_eq!(d.app.diff_encoding, None);

            // Read it again in Windows 1252 from the encoding button.
            d.click_label("UTF-8");
            d.click_label("Western (Windows 1252, ISO 8859-1)    windows-1252");
            d.run_until("the diff read in Windows 1252", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|diff| diff.contains("+café crème au lait"))
            });
            d.settle();
            assert_eq!(d.app.diff_encoding, Some("windows-1252"));
            assert!(!d.app.diff_has_invalid_utf8);
            assert!(d.has("café crème au lait"), "the line is drawn decoded");

            // Back to UTF-8, then guessed: the guess finds Windows 1252 again.
            d.click_label("windows-1252");
            d.click_label("Unicode (UTF-8)    UTF-8");
            d.run_until("the diff read as UTF-8 again", |app| {
                app.diff_encoding.is_none() && app.diff_has_invalid_utf8
            });
            assert!(!d.app.file_encodings.contains_key("latin.txt"));
            d.settle();
            d.click_label("UTF-8");
            d.click_label("Guess encoding");
            d.run_until("the guessed encoding", |app| {
                app.diff_encoding == Some("windows-1252")
            });
            assert_eq!(
                d.app.file_encodings.get("latin.txt").map(String::as_str),
                Some(ctrlgit_core::encoding::GUESS)
            );
            d.settle();

            // Alt+Z wraps long lines, and again unwraps them.
            assert!(!d.app.config.diff_word_wrap);
            d.key(Key::Z, Modifiers::ALT);
            assert!(d.app.config.diff_word_wrap);
            d.key(Key::Z, Modifiers::ALT);
            assert!(!d.app.config.diff_word_wrap);

            // A double click on a word selects it; Esc drops the selection before closing the diff.
            let line = d
                .texts
                .iter()
                .rev()
                .find(|hit| hit.text == "café crème au lait")
                .map(|hit| hit.rect)
                .expect("the added line");
            let char_w = line.width() / "café crème au lait".chars().count() as f32;
            d.double_click(pos2(line.left() + char_w * 7.5, line.center().y));
            let selection = d
                .app
                .inspector_state
                .diff_selection
                .view
                .selection
                .expect("the word is selected");
            // "café " is 6 bytes, "crème" 6 more.
            assert_eq!((selection.start().col, selection.end().col), (6, 12));
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.inspector_state.diff_selection.view.selection, None);
            assert!(
                d.app.inspector_state.selected_file.is_some(),
                "the first Esc only drops the selection"
            );
        },
    );
}

#[test]
fn e2e_file_view_reads_a_file_in_the_guessed_encoding() {
    run_isolated!(
        "e2e_file_view_reads_a_file_in_the_guessed_encoding",
        |area| {
            let repo = fixture_repo(area);
            let text = "Perché è così difficile? Più caffè, già pronto, però è là.\n";
            // Latin-1, which these letters share with Windows 1252.
            let latin: Vec<u8> = text.chars().map(|c| c as u32 as u8).collect();
            fs::write(repo.join("latin.txt"), &latin).expect("write latin.txt");
            let mut d = Driver::open(&repo);
            d.app.open_editor_file("latin.txt".into());
            d.settle();
            assert_eq!(d.app.editor_encoding, "UTF-8");
            assert!(d.app.editor_has_invalid_text);

            d.click_label("UTF-8");
            d.click_label("Guess encoding");
            assert_eq!(d.app.editor_encoding, "windows-1252");
            assert!(!d.app.editor_has_invalid_text);
            assert_eq!(d.app.editor_file_content.as_deref(), Some(text));
            d.settle();
            assert!(d.has(text.trim_end()));
        },
    );
}

#[test]
fn e2e_diff_view_selects_text_searches_it_and_stages_the_selected_lines() {
    run_isolated!(
        "e2e_diff_view_selects_text_searches_it_and_stages_the_selected_lines",
        |area| {
            let repo = fixture_repo(area);
            fs::write(
                repo.join("notes.txt"),
                "alpha one\nbeta two\ngamma three\nalpha four\n",
            )
            .expect("write notes.txt");
            git(&repo, &["add", "notes.txt"]);
            git(&repo, &["commit", "-qm", "notes"]);
            fs::write(
                repo.join("notes.txt"),
                "alpha one\nbeta 2\ngamma three\nalpha four\nalpha five\n",
            )
            .expect("edit notes.txt");
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "notes.txt", "+alpha five");
            let selection = |d: &Driver| d.app.inspector_state.diff_selection.view.selection;

            // A click places the caret; a double click selects a word, whose other occurrences
            // are highlighted and marked in the ruler.
            let gamma = text_rect(&d, "gamma three");
            d.click(pos2(gamma.left() + 20.0, gamma.center().y));
            let caret = selection(&d).expect("a caret");
            assert!(caret.is_empty());
            assert_eq!(
                d.app.inspector_state.diff_selection.selected_changes, 0,
                "a context line changes nothing"
            );
            assert!(!d.has("Stage (1)"));
            pause_clicks(&mut d);
            let alpha = text_rect(&d, "alpha four");
            d.double_click(pos2(alpha.left() + 10.0, alpha.center().y));
            let word = selection(&d).expect("the word");
            assert_eq!((word.start().col, word.end().col), (0, 5));

            // Dragging from "beta 2" to the end of "alpha five" selects the lines between: the
            // header and the right-click menu act on the changed ones.
            pause_clicks(&mut d);
            let beta = text_rect(&d, "beta 2");
            let five = text_rect(&d, "alpha five");
            d.drag(
                pos2(beta.left() + 1.0, beta.center().y),
                pos2(five.right() + 30.0, five.center().y),
            );
            let dragged = selection(&d).expect("the dragged selection");
            assert!(dragged.end().line > dragged.start().line, "{dragged:?}");
            assert_eq!(
                d.app.inspector_state.diff_selection.selected_changes, 2,
                "+beta 2 and +alpha five"
            );
            assert!(d.has("Stage (2)"));

            // Ctrl+F searches the diff from the caret on: the selection starts
            // at "beta 2", so the first match it goes to is "alpha four", the second of three.
            d.key(Key::F, Modifiers::CTRL);
            assert!(d.app.inspector_state.diff_selection.view.find.open);
            d.type_text("alpha");
            d.settle();
            assert!(d.has("2 of 3"));
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.has("3 of 3"));
            assert_eq!(
                selection(&d).map(|s| (s.start().col, s.end().col)),
                Some((0, 5))
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.has("1 of 3"), "after the last match comes the first");
            // Esc closes the search, then drops the selection; the diff stays open.
            d.key(Key::Escape, Modifiers::NONE);
            assert!(!d.app.inspector_state.diff_selection.view.find.open);
            assert!(selection(&d).is_some());
            d.key(Key::Escape, Modifiers::NONE);
            assert!(selection(&d).is_none());
            assert!(d.app.inspector_state.selected_file.is_some());

            // Ctrl+click toggles non-contiguous lines for staging/discarding.
            pause_clicks(&mut d);
            let beta = text_rect(&d, "beta 2");
            let five = text_rect(&d, "alpha five");
            d.ctrl_click(pos2(beta.left() + 4.0, beta.center().y));
            assert_eq!(d.app.inspector_state.diff_selection.selected_changes, 1);
            d.ctrl_click(pos2(five.left() + 4.0, five.center().y));
            assert_eq!(
                d.app.inspector_state.diff_selection.selected_changes, 2,
                "both non-contiguous lines selected"
            );
            d.ctrl_click(pos2(five.left() + 4.0, five.center().y));
            assert_eq!(
                d.app.inspector_state.diff_selection.selected_changes, 1,
                "Ctrl+click again deselects the line"
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert_eq!(d.app.inspector_state.diff_selection.selected_changes, 0);

            // Shift+Down extends a selection line by line; the right-click menu stages it.
            pause_clicks(&mut d);
            let beta = text_rect(&d, "beta 2");
            d.click(pos2(beta.left() + 1.0, beta.center().y));
            d.key(Key::ArrowDown, Modifiers::SHIFT);
            let extended = selection(&d).expect("extended");
            assert_eq!(extended.caret.line, extended.anchor.line + 1);
            d.click_with(
                pos2(beta.left() + 4.0, beta.center().y),
                PointerButton::Secondary,
            );
            assert!(d.has("Copy"), "{:?}", d.visible_labels());
            d.click_label("Stage Selected Lines (1)");
            d.run_until("the line staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.working.staged.iter().any(|f| f.path == "notes.txt"))
            });
            let staged = git_stdout(&repo, &["diff", "--cached", "--", "notes.txt"]);
            assert!(
                staged.contains("+beta 2") && !staged.contains("+alpha five"),
                "{staged}"
            );
        },
    );
}

#[test]
fn e2e_whitespace_toggle_hides_changes_at_line_ends() {
    run_isolated!("e2e_whitespace_toggle_hides_changes_at_line_ends", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("ws.txt"), "one\n  two\nthree\n").expect("write ws.txt");
        git(&repo, &["add", "ws.txt"]);
        git(&repo, &["commit", "-qm", "ws"]);
        fs::write(repo.join("ws.txt"), "one\n    two  \nthree changed\nfour\n")
            .expect("edit ws.txt");
        let mut d = Driver::open(&repo);
        open_unstaged_diff(&mut d, "ws.txt", "+three changed");
        assert!(
            d.app
                .inspector_state
                .diff_content
                .as_deref()
                .unwrap()
                .contains("-  two")
        );
        assert!(!d.app.config.diff_ignore_trim_whitespace);

        d.click_label("Show Leading/Trailing Whitespace Differences");
        assert!(d.app.config.diff_ignore_trim_whitespace);
        d.run_until("the diff without whitespace changes", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|t| !t.contains("-  two") && t.contains("+three changed"))
        });
        d.settle();

        // Lines can still be staged: the patch is made from the real diff, without the hidden
        // whitespace change.
        let changed = text_rect(&d, "three changed");
        // Past the first of its 13 characters, at any font size.
        d.click(pos2(
            changed.left() + changed.width() * 1.5 / 13.0,
            changed.center().y,
        ));
        d.key(Key::ArrowUp, Modifiers::SHIFT);
        assert_eq!(
            d.app.inspector_state.diff_selection.selected_changes, 2,
            "-three and +three changed"
        );
        assert!(d.has("Stage (2)"), "{:?}", d.visible_labels());
        d.click_label("Stage (2)");
        d.run_until("the lines staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|repo| repo.working.staged.iter().any(|f| f.path == "ws.txt"))
        });
        let staged = git_stdout(&repo, &["diff", "--cached", "--", "ws.txt"]);
        assert!(
            staged.contains("+three changed")
                && !staged.contains("-  two")
                && !staged.contains("+four"),
            "{staged}"
        );
        d.run_until("the rest of the diff", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|t| !t.contains("+three changed") && t.contains("+four"))
        });
        d.settle();

        d.click_label("Show Leading/Trailing Whitespace Differences");
        assert!(!d.app.config.diff_ignore_trim_whitespace);
        d.run_until("the whitespace changes back", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|t| t.contains("-  two"))
        });
    });
}

#[test]
fn e2e_a_caret_in_a_diff_that_gets_shorter_on_disk_is_dropped() {
    run_isolated!(
        "e2e_a_caret_in_a_diff_that_gets_shorter_on_disk_is_dropped",
        |area| {
            let repo = fixture_repo(area);
            let base: String = (1..=30).map(|i| format!("line {i}\n")).collect();
            fs::write(repo.join("notes.txt"), &base).expect("write notes.txt");
            git(&repo, &["add", "notes.txt"]);
            git(&repo, &["commit", "-qm", "notes"]);
            let edited = base
                .replace("line 1\n", "first changed\n")
                .replace("line 30\n", "last line changed here\n");
            fs::write(repo.join("notes.txt"), edited).expect("edit notes.txt");
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "notes.txt", "+last line changed here");
            let last = text_rect(&d, "last line changed here");
            d.click(pos2(last.right() - 2.0, last.center().y));
            let caret = d.app.inspector_state.diff_selection.view.selection;
            assert!(caret.is_some_and(|c| c.caret.line > 8), "{caret:?}");

            // An editor saves the file with one change left: the diff the refresh reads is
            // shorter than the line the caret was on.
            fs::write(
                repo.join("notes.txt"),
                base.replace("line 1\n", "first changed\n"),
            )
            .expect("edit notes.txt again");
            d.app.refresh_state();
            d.run_until("the shorter diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| !t.contains("last line changed here"))
            });
            d.settle();
            assert!(
                d.app
                    .inspector_state
                    .diff_selection
                    .view
                    .selection
                    .is_none()
            );
            // The keys find no caret to move, and the diff stays open.
            d.key(Key::ArrowUp, Modifiers::NONE);
            d.settle();
            assert!(d.app.inspector_state.selected_file.is_some());
        },
    );
}

#[test]
fn e2e_a_caret_on_a_line_that_changed_on_disk_is_dropped() {
    run_isolated!(
        "e2e_a_caret_on_a_line_that_changed_on_disk_is_dropped",
        |area| {
            let repo = fixture_repo(area);
            let base: String = (1..=10).map(|i| format!("line {i}\n")).collect();
            fs::write(repo.join("notes.txt"), &base).expect("write notes.txt");
            git(&repo, &["add", "notes.txt"]);
            git(&repo, &["commit", "-qm", "notes"]);
            fs::write(
                repo.join("notes.txt"),
                base.replace("line 5\n", "abcdefghijklmnop\n"),
            )
            .expect("edit notes.txt");
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "notes.txt", "+abcdefghijklmnop");
            let changed = text_rect(&d, "abcdefghijklmnop");
            d.click(pos2(
                changed.left() + changed.width() * 7.0 / 16.0,
                changed.center().y,
            ));
            assert!(
                d.app
                    .inspector_state
                    .diff_selection
                    .view
                    .selection
                    .is_some()
            );

            // The same line, as many letters, now two bytes each: the caret's byte would be
            // inside one.
            fs::write(
                repo.join("notes.txt"),
                base.replace("line 5\n", "èèèèèèèèèèèèèèèè\n"),
            )
            .expect("edit notes.txt again");
            d.app.refresh_state();
            d.run_until("the new diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("èèèè"))
            });
            d.settle();
            assert!(
                d.app
                    .inspector_state
                    .diff_selection
                    .view
                    .selection
                    .is_none()
            );
            d.key(Key::ArrowLeft, Modifiers::NONE);
            d.settle();
            assert!(d.app.inspector_state.selected_file.is_some());
        },
    );
}

#[test]
fn e2e_a_diff_too_large_is_read_only_when_asked() {
    run_isolated!("e2e_a_diff_too_large_is_read_only_when_asked", |area| {
        let repo = fixture_repo(area);
        // Text at its start, sparse after: over the limit without writing 50 MB.
        let huge = fs::File::create(repo.join("huge.log")).expect("create huge.log");
        std::io::Write::write_all(&mut &huge, &b"a line of a log\n".repeat(600))
            .expect("write huge.log");
        huge.set_len(ctrlgit_core::ops::DIFF_SIZE_LIMIT + 1)
            .expect("grow huge.log");
        drop(huge);
        let mut d = Driver::open(&repo);
        let file = FileChange {
            status: "?".into(),
            path: "huge.log".into(),
            old_path: None,
        };
        d.app.inspector_state.selected_file = Some(file.clone());
        d.app.inspector_state.is_working_tree = true;
        d.app.inspector_state.is_staged = false;
        d.app.request_file_diff(DiffSource::Unstaged, &file, true);
        d.run_until("the size said", |app| app.diff_too_large.is_some());
        d.settle();
        assert!(
            d.has("This diff is too large to show (50.00 MB)."),
            "{:?}",
            d.visible_labels()
        );
        assert!(d.app.diff_error.is_none(), "not a failure of git");
        assert!(
            d.app
                .status_message
                .as_ref()
                .is_none_or(|(message, _)| !message.contains("Could not load")),
            "{:?}",
            d.app.status_message
        );

        let asked = d.app.diff_request_id;
        d.click_label("Show Anyway");
        assert!(d.app.diff_too_large.is_none());
        assert!(d.app.diff_request_id > asked, "read again");
        assert!(
            d.app
                .large_files_shown
                .contains(&(d.app.repo_root.clone(), "huge.log".to_string()))
        );
    });
}

#[test]
fn e2e_a_diff_of_only_hidden_whitespace_changes_says_so() {
    run_isolated!(
        "e2e_a_diff_of_only_hidden_whitespace_changes_says_so",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("ind.txt"), "a\n  b\nc\n").expect("write ind.txt");
            git(&repo, &["add", "ind.txt"]);
            git(&repo, &["commit", "-qm", "ind"]);
            fs::write(repo.join("ind.txt"), "a\n    b\nc\n").expect("indent ind.txt");
            git(&repo, &["commit", "-qam", "indent"]);
            fs::write(repo.join("ind.txt"), "a\n\tb\nc\n").expect("indent ind.txt again");
            let hidden = "Only whitespace changes at the start or end of lines (hidden).";
            let mut d = Driver::open(&repo);
            d.app.config.diff_ignore_trim_whitespace = true;

            // The diff view: not "no differences", and a button to show them.
            let file = FileChange {
                status: "M".into(),
                path: "ind.txt".into(),
                old_path: None,
            };
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.inspector_state.is_working_tree = true;
            d.app.inspector_state.is_staged = false;
            d.app.request_file_diff(DiffSource::Unstaged, &file, true);
            d.run_until("the diff", |app| {
                !app.diff_loading && app.diff_whitespace_hidden.is_some()
            });
            d.settle();
            assert_eq!(d.app.inspector_state.diff_content.as_deref(), Some(""));
            assert!(d.has(hidden), "{:?}", d.visible_labels());
            assert!(!d.has("Binary file or no differences."));
            d.click_label("Show Whitespace Changes");
            assert!(!d.app.config.diff_ignore_trim_whitespace);
            d.run_until("the whitespace change", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("+\tb"))
            });
            d.settle();
            assert!(!d.has(hidden));

            // The Compare stream, for the commit that only indented the file.
            d.app.config.diff_ignore_trim_whitespace = true;
            d.app.inspector_state.selected_file = None;
            d.settle();
            open_compare(&mut d);
            assert_eq!(
                d.app
                    .compare_diff_cache
                    .get("ind.txt")
                    .map(|diff| diff.len()),
                Some(0)
            );
            assert!(d.has(hidden), "{:?}", d.visible_labels());
            d.click_label("Show Leading/Trailing Whitespace Differences");
            wait_for_compare(&mut d);
            assert!(!d.has(hidden), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn e2e_diff_banner_stage_and_unstage_hunk_buttons() {
    run_isolated!("e2e_diff_banner_stage_and_unstage_hunk_buttons", |area| {
        let repo = fixture_repo(area);
        let mut initial = String::from("header\nblock1_a\nblock1_b\n");
        for i in 0..15 {
            initial.push_str(&format!("context_line_{i}\n"));
        }
        initial.push_str("block2_a\nblock2_b\nfooter\n");
        fs::write(repo.join("hunk.txt"), &initial).expect("write initial");
        git(&repo, &["add", "hunk.txt"]);
        git(&repo, &["commit", "-qm", "initial"]);

        let mut modified = String::from("header\nBLOCK1_A\nBLOCK1_B\n");
        for i in 0..15 {
            modified.push_str(&format!("context_line_{i}\n"));
        }
        modified.push_str("BLOCK2_A\nBLOCK2_B\nfooter\n");
        fs::write(repo.join("hunk.txt"), modified).expect("write modified");

        let mut d = Driver::open(&repo);
        open_unstaged_diff(&mut d, "hunk.txt", "+BLOCK1_A");

        // Check buttons exist on the hunk banners (both hunks have stage & discard buttons)
        let mut stage_buttons = d.widget_matches("\u{E3D4} Stage Hunk");
        assert_eq!(stage_buttons.len(), 2, "each hunk has a stage button");
        stage_buttons.sort_by(|a, b| a.center.y.partial_cmp(&b.center.y).unwrap());

        // Click + Stage Hunk on the first hunk (topmost on screen)
        d.click(stage_buttons[0].center);
        d.run_until("the hunk is staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|repo| repo.working.staged.iter().any(|f| f.path == "hunk.txt"))
        });

        let staged = git_stdout(&repo, &["diff", "--cached", "--", "hunk.txt"]);
        assert!(
            staged.contains("+BLOCK1_A") && !staged.contains("+BLOCK2_A"),
            "{staged}"
        );

        // Now select the staged version of the file
        let file = FileChange {
            status: "M".into(),
            path: "hunk.txt".into(),
            old_path: None,
        };
        d.app.inspector_state.selected_file = Some(file.clone());
        d.app.inspector_state.is_working_tree = true;
        d.app.inspector_state.is_staged = true;
        d.app.request_file_diff(DiffSource::Staged, &file, true);
        d.run_until("the staged diff loaded", |app| {
            !app.diff_loading && app.inspector_state.diff_content.is_some()
        });
        d.settle();

        let unstage_buttons = d.widget_matches("- Unstage Hunk");
        assert_eq!(unstage_buttons.len(), 1, "staged diff has 1 hunk");
        d.click(unstage_buttons[0].center);
        d.run_until("the hunk is unstaged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|repo| !repo.working.staged.iter().any(|f| f.path == "hunk.txt"))
        });

        let staged_after = git_stdout(&repo, &["diff", "--cached", "--", "hunk.txt"]);
        assert!(!staged_after.contains("+BLOCK1_A"), "{staged_after}");

        // Now reopen the unstaged diff to test Discard Hunk
        open_unstaged_diff(&mut d, "hunk.txt", "+BLOCK1_A");

        let mut discard_buttons = d.widget_matches("Discard Hunk");
        assert_eq!(discard_buttons.len(), 2);
        discard_buttons.sort_by(|a, b| a.center.y.partial_cmp(&b.center.y).unwrap());

        // Click Discard Hunk on the first hunk (topmost)
        d.click(discard_buttons[0].center);
        d.settle();

        // Confirmation modal appears: click "Discard hunk"
        assert!(d.has("Discard hunk"), "{:?}", d.visible_labels());
        d.click_label("Discard hunk");
        d.run_until("hunk 0 is discarded", |app| {
            app.inspector_state
                .diff_content
                .as_deref()
                .is_some_and(|diff| !diff.contains("+BLOCK1_A") && diff.contains("+BLOCK2_A"))
        });

        let content_after = fs::read_to_string(repo.join("hunk.txt")).expect("read hunk.txt");
        assert!(
            content_after.contains("block1_a"),
            "hunk 0 was discarded back to original"
        );
        assert!(
            content_after.contains("BLOCK2_A"),
            "hunk 1 is still modified"
        );
    });
}

#[test]
fn e2e_file_view_selects_and_searches_text() {
    run_isolated!("e2e_file_view_selects_and_searches_text", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("list.txt"), "apple\nbanana apple\ncherry\n").expect("write list.txt");
        let mut d = Driver::open(&repo);
        d.app.open_editor_file("list.txt".into());
        d.settle();
        let cherry = text_rect(&d, "cherry");
        d.double_click(pos2(cherry.left() + 5.0, cherry.center().y));
        assert_eq!(
            d.app
                .editor_view
                .selection
                .map(|s| (s.start().col, s.end().col)),
            Some((0, 6))
        );

        d.key(Key::F, Modifiers::CTRL);
        assert!(d.app.editor_view.find.open);
        assert_eq!(
            d.app.editor_view.find.query, "cherry",
            "the search starts from the selection"
        );
        d.app.editor_view.find.query = "apple".into();
        d.settle();
        assert!(d.has("1 of 2"), "{:?}", d.visible_labels());
        // Esc closes the search, then drops the selection, then closes the file.
        d.key(Key::Escape, Modifiers::NONE);
        assert!(!d.app.editor_view.find.open);
        d.key(Key::Escape, Modifiers::NONE);
        assert!(d.app.editor_view.selection.is_none());
        assert!(d.app.editor_file_path.is_some());
        d.key(Key::Escape, Modifiers::NONE);
        assert!(d.app.editor_file_path.is_none());
    });
}

#[test]
fn e2e_a_diff_git_cannot_give_is_shown_as_an_error() {
    // docs/reviews/GIT_SEMANTICS_AUDIT.md, 20: it used to read "Binary file or no differences.".
    run_isolated!("e2e_a_diff_git_cannot_give_is_shown_as_an_error", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.settle();
        let file = FileChange {
            status: "M".to_string(),
            path: "a.txt".to_string(),
            old_path: None,
        };
        d.app.inspector_state.selected_file = Some(file.clone());
        let source = DiffSource::Compare {
            from: "no-such-revision".to_string(),
            to: "HEAD".to_string(),
        };
        d.app.request_file_diff(source, &file, true);
        d.run_until("the diff to fail", |app| app.diff_error.is_some());
        d.settle();
        assert!(
            d.has("Git could not show the changes of this file."),
            "{:?}",
            d.visible_labels()
        );
        assert!(!d.has("Binary file or no differences."));
    });
}

#[test]
fn e2e_the_sidebar_steps_aside_while_a_diff_is_open() {
    run_isolated!("e2e_the_sidebar_steps_aside_while_a_diff_is_open", |area| {
        // The left panel hides while a file fills the centre and comes back with the graph
        // (docs/reviews/UX_AUDIT.md, 1).
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        assert!(d.app.is_sidebar_visible() && d.has("LOCAL"));
        d.click_label("b.txt");
        d.run_until("the diff of b.txt", |app| {
            app.inspector_state.diff_content.is_some()
        });
        d.settle();
        assert!(!d.app.is_sidebar_visible());
        assert!(!d.has("LOCAL"), "the sidebar is not drawn");

        // Shown by hand, it stays for this diff only.
        d.key(Key::B, Modifiers::COMMAND | Modifiers::SHIFT);
        d.settle();
        assert!(d.app.is_sidebar_visible() && d.has("LOCAL"));
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert!(d.app.inspector_state.selected_file.is_none());
        assert!(d.app.is_sidebar_visible());
        d.click_label("b.txt");
        d.run_until("the diff again", |app| {
            app.inspector_state.diff_content.is_some()
        });
        assert!(
            !d.app.is_sidebar_visible(),
            "hidden again for the next diff"
        );
        assert!(
            d.app.config.show_sidebar,
            "the sidebar setting itself is untouched"
        );

        // Off in Settings: the sidebar stays.
        d.key(Key::Escape, Modifiers::NONE);
        d.app.config.diff_hide_sidebar = false;
        d.click_label("b.txt");
        d.run_until("the diff with the setting off", |app| {
            app.inspector_state.diff_content.is_some()
        });
        assert!(d.app.is_sidebar_visible());
    });
}

/// Show Full File on the change stepped to: it comes to the middle of the whole file. With the
/// changes only all three hunks fit in the view, scrolled to the top: the line kept at the top
/// was the first hunk's, so the first change was brought to the middle instead, and from Show
/// Changes Only the view kept a line far from any change.
#[test]
fn e2e_the_whole_file_opens_on_the_change_that_was_in_view() {
    run_isolated!(
        "e2e_the_whole_file_opens_on_the_change_that_was_in_view",
        |area| {
            let repo = fixture_repo(area);
            let original: String = (1..=1000).map(|i| format!("line {i}\n")).collect();
            fs::write(repo.join("big.txt"), &original).expect("write");
            git(&repo, &["add", "big.txt"]);
            git(&repo, &["commit", "-qm", "big file"]);
            let changed_lines = [300u32, 500, 700];
            let changed: String = (1..=1000u32)
                .map(|i| {
                    if changed_lines.contains(&i) {
                        format!("line {i} changed\n")
                    } else {
                        format!("line {i}\n")
                    }
                })
                .collect();
            fs::write(repo.join("big.txt"), changed).expect("write");
            let mut d = Driver::open(&repo);
            d.click_label("big.txt");
            d.run_until("the changes only", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("changed") && !t.contains(" line 1\n"))
            });
            d.settle();
            let in_middle = |d: &Driver, line: u32| {
                let top = d
                    .app
                    .inspector_state
                    .diff_selection
                    .top_line()
                    .expect("a line at the top");
                // Half a view (some 15 to 30 lines) above it, not at the top nor out of view.
                assert!(
                    top + 5 < line && line < top + 30,
                    "line {line} in the middle of the view from line {top}"
                );
            };
            for (step, line) in changed_lines.into_iter().enumerate().skip(1) {
                d.click_label("Next Change (F7)");
                d.settle();
                assert_eq!(
                    d.app.inspector_state.diff_selection.active_change,
                    Some(step)
                );
                d.click_label("Show Full File");
                d.run_until("the whole file", |app| {
                    app.inspector_state
                        .diff_content
                        .as_deref()
                        .is_some_and(|t| t.contains(" line 1\n"))
                });
                d.settle();
                assert_eq!(
                    d.app.inspector_state.diff_selection.active_change,
                    Some(step),
                    "the change stepped to stays the one in view"
                );
                in_middle(&d, line);
                // And back: the changes only open on it too.
                d.click_label("Show Changes Only");
                d.run_until("the changes only again", |app| {
                    app.inspector_state
                        .diff_content
                        .as_deref()
                        .is_some_and(|t| !t.contains(" line 1\n"))
                });
                d.settle();
                assert_eq!(
                    d.app.inspector_state.diff_selection.active_change,
                    Some(step)
                );
            }
        }
    );
}

#[test]
fn e2e_the_diff_keeps_its_line_through_resizes_wrap_and_the_whole_file() {
    run_isolated!(
        "e2e_the_diff_keeps_its_line_through_resizes_wrap_and_the_whole_file",
        |area| {
            // The diff keeps the line you are reading; it used to keep the offset in points, so a new
            // width with word wrap, wrap itself or the whole file showed another part of the file
            // (docs/reviews/UX_AUDIT.md, 3).
            let repo = fixture_repo(area);
            let long = "lorem ipsum dolor sit amet ".repeat(8);
            let original: String = (1..=300).map(|i| format!("line {i} {long}\n")).collect();
            fs::write(repo.join("long.txt"), &original).expect("write");
            git(&repo, &["add", "long.txt"]);
            git(&repo, &["commit", "-qm", "long file"]);
            let changed: String = original
                .lines()
                .enumerate()
                .map(|(i, line)| {
                    if i % 40 == 5 {
                        format!("{line} changed\n")
                    } else {
                        format!("{line}\n")
                    }
                })
                .collect();
            fs::write(repo.join("long.txt"), changed).expect("write");
            let mut d = Driver::open(&repo);
            d.click_label("long.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("changed"))
            });
            d.settle();
            d.step(vec![Event::PointerMoved(pos2(500.0, 500.0))]);
            for _ in 0..8 {
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -120.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
            }
            // The wheel scrolls smoothly over the next frames: wait until it stops.
            for _ in 0..120 {
                d.step(Vec::new());
            }
            let top = d
                .app
                .inspector_state
                .diff_selection
                .top_line()
                .expect("a line at the top");
            assert!(top > 20, "scrolled into the file: {top}");

            let check = |d: &mut Driver, what: &str| {
                d.settle();
                assert_eq!(
                    d.app.inspector_state.diff_selection.top_line(),
                    Some(top),
                    "after {what}"
                );
            };
            d.key(Key::Z, Modifiers::ALT);
            check(&mut d, "turning word wrap on");
            d.viewport = vec2(1100.0, 900.0);
            check(&mut d, "a narrower window with word wrap");
            // The whole file is another diff: the change in view comes to its middle (the line at
            // the top of the changes only may be far from it in the whole file).
            d.click_label("Show Full File");
            d.run_until("the whole file", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains(" line 1 "))
            });
            d.settle();
            let selection = &d.app.inspector_state.diff_selection;
            let block = selection.active_change.expect("the change in view");
            // Changed lines: 6, 46, 86, ... (`i % 40 == 5`).
            let changed_line = 6 + 40 * block as u32;
            let top = selection.top_line().expect("a line at the top");
            assert!(
                top <= changed_line && changed_line < top + 30,
                "line {changed_line} in view from line {top}"
            );
            let check = |d: &mut Driver, what: &str| {
                d.settle();
                assert_eq!(
                    d.app.inspector_state.diff_selection.top_line(),
                    Some(top),
                    "after {what}"
                );
            };
            d.key(Key::Z, Modifiers::ALT);
            check(&mut d, "turning word wrap off");
            d.viewport = VIEWPORT;
        },
    );
}

/// The edit mode puts its caret where the caret was in the view left, on the same column: what
/// is typed next goes there, from the diff and from the file's own view alike.
#[test]
fn e2e_the_edit_mode_starts_at_the_caret_of_the_view() {
    run_isolated!(
        "e2e_the_edit_mode_starts_at_the_caret_of_the_view",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("dir/b.txt"), "bee changed\nbumblebee\n").expect("write");
            let mut d = Driver::open(&repo);

            // From the diff: a click inside `bumblebee`, after its fourth letter.
            d.click_label("b.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("bumblebee"))
            });
            d.settle();
            let hit = d
                .texts
                .iter()
                .find(|hit| hit.text == "bumblebee")
                .cloned()
                .expect("the added line");
            let char_width = hit.rect.width() / 9.0;
            d.click(pos2(
                hit.rect.left() + char_width * 4.2,
                hit.rect.center().y,
            ));
            d.settle();
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle();
            assert!(
                d.ctx.egui_wants_keyboard_input(),
                "the editor has the keyboard"
            );
            d.type_text("X");
            assert_eq!(d.app.editors["dir/b.txt"].text, "bee changed\nbumbXlebee\n");
            // The arrows are the text's, but Alt+↓ still goes to the next changed file.
            d.key(Key::ArrowDown, Modifiers::NONE);
            assert_eq!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("dir/b.txt")
            );
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("write");
            d.app.refresh_state();
            d.run_until("a.txt among the changes", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "a.txt"))
            });
            assert!(
                d.app.editors["dir/b.txt"].has_focus(&d.ctx),
                "still typing in the file"
            );
            d.key(Key::ArrowDown, Modifiers::ALT);
            assert_ne!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|f| f.path.as_str()),
                Some("dir/b.txt"),
                "another file"
            );

            // From the file's view: its caret on the second line, third column.
            d.key(Key::Escape, Modifiers::NONE);
            d.app.open_editor_file("a.txt".into());
            d.settle_until_still();
            d.app.editor_view.selection = Some(crate::inspector::code_view::TextSelection::caret(
                0,
                crate::inspector::code_view::TextPos::new(1, 2),
            ));
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle();
            d.type_text("Y");
            assert_eq!(d.app.editors["a.txt"].text, "one\ntwYo\nthree\n");
        }
    );
}

#[test]
fn e2e_the_file_of_a_diff_is_edited_completed_and_saved() {
    run_isolated!(
        "e2e_the_file_of_a_diff_is_edited_completed_and_saved",
        |area| {
            // A diff's file is shown whole and can be edited; before, there was only the diff
            // (docs/reviews/UX_AUDIT.md, 5).
            let repo = fixture_repo(area);
            fs::write(repo.join("dir/b.txt"), "bee changed\nbumblebee\n").expect("write");
            let mut d = Driver::open(&repo);
            d.click_label("b.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("bumblebee"))
            });
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle();
            assert!(d.app.diff_file_mode);
            // The editor draws the file as one text.
            // Inside the second line: the middle of the text is the border between the two lines,
            // on one side or the other depending on the window's scale.
            let text = d
                .texts
                .iter()
                .find(|hit| hit.text.contains("bumblebee"))
                .map(|hit| pos2(hit.rect.center().x, hit.rect.bottom() - 4.0))
                .expect("the file's text is shown");
            d.click(text);
            d.key(Key::End, Modifiers::COMMAND);
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.type_text("bum");
            // The words of the file are offered: Enter takes the first.
            assert!(
                d.has("bumblebee") && d.has("↑↓ choose · Enter/Tab insert · Esc close"),
                "{:?}",
                d.app.editors.get("dir/b.txt").map(|e| e.text.clone())
            );
            d.key(Key::Enter, Modifiers::NONE);
            assert_eq!(
                d.app.editors["dir/b.txt"].text,
                "bee changed\nbumblebee\nbumblebee"
            );
            // Enter keeps the indentation; Tab indents.
            d.key(Key::Enter, Modifiers::NONE);
            d.key(Key::Tab, Modifiers::NONE);
            d.type_text("x");
            assert_eq!(
                d.app.editors["dir/b.txt"].text,
                "bee changed\nbumblebee\nbumblebee\n    x"
            );
            // Ctrl+Z is the text's undo (egui groups the typing of a moment), never the app's Undo.
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
            d.key(Key::Z, Modifiers::COMMAND);
            let undone = d.app.editors["dir/b.txt"].text.clone();
            assert!(
                !undone.ends_with("    x") && undone.starts_with("bee changed\nbumblebee"),
                "{undone:?}"
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head);
            d.app.editors.get_mut("dir/b.txt").unwrap().text =
                "bee changed\nbumblebee\nbumblebee".into();
            assert!(
                d.app
                    .unsaved_work(false)
                    .iter()
                    .any(|r| r.contains("dir/b.txt")),
                "leaving would lose it"
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\nbumblebee\n",
                "not saved yet"
            );

            d.key(Key::S, Modifiers::COMMAND);
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\nbumblebee\nbumblebee"
            );
            assert!(d.app.unsaved_work(false).is_empty());
            d.run_until("the diff to follow the saved file", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| {
                        t.matches("+bumblebee").count() == 2 && t.contains("No newline")
                    })
            });
            // Esc leaves the text first, then closes the diff.
            d.key(Key::Escape, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.inspector_state.selected_file.is_none());
        },
    );
}

/// The file editor keeps each file's own line endings whatever *Line Endings of Saved Files*
/// says: that setting is the merge tool's Output's, as other editors keep a file's endings and
/// apply theirs to new files only (0.34 plan, phase 5: Settings said it applied to every file
/// CtrlGit writes).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn diff_edit_file__a_save_keeps_the_file_s_line_endings_whatever_the_setting() {
    run_isolated!(
        "diff_edit_file__a_save_keeps_the_file_s_line_endings_whatever_the_setting",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("dir/b.txt"), "bee\nchanged\n").expect("write b.txt");
            fs::write(repo.join("a.txt"), "one\r\ntwo\r\n").expect("write a.txt");
            let mut d = Driver::open(&repo);
            for (setting, file, path, saved) in [
                ("crlf", "b.txt", "dir/b.txt", "bee\nchanged\nend"),
                ("lf", "a.txt", "a.txt", "one\r\ntwo\r\nend"),
            ] {
                d.app.config.editor_line_ending = setting.into();
                d.click_label(file);
                d.run_until("the diff", |app| {
                    app.inspector_state
                        .selected_file
                        .as_ref()
                        .is_some_and(|f| f.path == path)
                        && app.inspector_state.diff_content.is_some()
                });
                // The file mode stays from one file to the next.
                if !d.app.diff_file_mode {
                    d.click_label(&crate::toolbar::edit_file_label());
                    d.settle();
                }
                assert!(d.app.diff_file_mode, "{path} in the file mode");
                // The caret on the first line (a click there): the last one is empty.
                let first = saved.split('\n').next().unwrap_or_default().trim_end();
                let at = d
                    .texts
                    .iter()
                    .find(|hit| hit.text.starts_with(first))
                    .map(|hit| pos2(hit.rect.left() + 2.0, hit.rect.top() + 4.0))
                    .unwrap_or_else(|| panic!("{first} drawn: {:?}", d.visible_labels()));
                d.click(at);
                d.key(Key::ArrowDown, Modifiers::NONE);
                d.key(Key::ArrowDown, Modifiers::NONE);
                d.type_text("end");
                d.key(Key::S, Modifiers::COMMAND);
                d.settle();
                assert_eq!(
                    fs::read_to_string(repo.join(path)).unwrap(),
                    saved,
                    "{path} saved with ctrlgit.editor.lineEnding {setting}"
                );
                // Leave the text, then the diff.
                d.key(Key::Escape, Modifiers::NONE);
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
        },
    );
}

#[test]
fn e2e_the_history_of_a_file_lists_its_commits_and_their_diffs() {
    run_isolated!(
        "e2e_the_history_of_a_file_lists_its_commits_and_their_diffs",
        |area| {
            // Next to Blame, the file's History (docs/reviews/UX_AUDIT.md, 6).
            let repo = fixture_repo(area);
            git(&repo, &["mv", "a.txt", "renamed.txt"]);
            git(&repo, &["commit", "-qm", "rename a"]);
            fs::write(repo.join("renamed.txt"), "one\ntwo\nthree\n").expect("write");
            git(&repo, &["commit", "-qam", "add three"]);
            fs::write(repo.join("renamed.txt"), "one\ntwo\nthree\nfour\n").expect("write");
            let mut d = Driver::open(&repo);
            d.click_label("renamed.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("+four"))
            });
            d.click_label("File History");
            d.run_until("the history and the first commit's diff", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    matches!(&h.entries, Some(Ok(e)) if e.len() == 4)
                        && h.diff
                            .as_ref()
                            .is_some_and(|(_, d)| d.as_deref().is_ok_and(|d| d.contains("+three")))
                })
            });
            d.settle();
            assert!(
                d.has("add three") && d.has("rename a") && d.has("second") && d.has("base"),
                "{:?}",
                d.visible_labels()
            );
            assert!(!d.app.is_sidebar_visible());

            // ↓ goes to the next commit; the older ones know the file by its old name.
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.run_until("the diff of 'second'", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.diff
                        .as_ref()
                        .is_some_and(|(_, d)| d.as_deref().is_ok_and(|d| d.contains("+two")))
                })
            });
            assert_eq!(
                d.app
                    .file_history
                    .as_ref()
                    .unwrap()
                    .selected_entry()
                    .unwrap()
                    .path,
                "a.txt"
            );

            // A double click shows the commit in the graph.
            let base = git_stdout(&repo, &["rev-parse", "HEAD~3"])
                .trim()
                .to_string();
            let row = d.target("base").expect("the oldest commit");
            d.step(vec![Event::PointerMoved(row)]);
            for _ in 0..2 {
                for pressed in [true, false] {
                    d.step(vec![Event::PointerButton {
                        pos: row,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }]);
                }
            }
            d.settle();
            assert!(d.app.inspector_state.selected_file.is_none() && !d.app.diff_history_active);
            assert_eq!(
                d.app.selected_hashes.iter().collect::<Vec<_>>(),
                [&base],
                "the double-clicked commit is selected"
            );
        },
    );
}

#[test]
fn e2e_the_history_on_screen_follows_the_diff_that_is_open() {
    run_isolated!(
        "e2e_the_history_on_screen_follows_the_diff_that_is_open",
        |area| {
            let (repo, commits) = repo_with_a_file_on_another_branch(area);
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &commits[2], "new.txt");
            d.click_label("File History");
            d.run_until("the history of new.txt", |app| {
                history_subjects(app).len() == 3
            });

            // Another file of the commit: its history, not the one of the file before.
            d.app.step_inspector_file(true);
            d.run_until("the history of other.txt", |app| {
                app.file_history
                    .as_ref()
                    .is_some_and(|h| h.path == "other.txt")
                    && history_subjects(app) == ["feature 3"]
            });
            assert!(d.app.diff_history_active);

            // The same file in another commit: that commit is the one selected.
            d.app.step_inspector_file(false);
            d.run_until("the history of new.txt again", |app| {
                history_subjects(app).len() == 3
            });
            d.app.select_commit_in_graph(commits[0].clone());
            d.run_until("the older commit's files", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|c| c.hash == commits[0])
            });
            d.settle();
            let file = d.app.commit_detail.as_ref().unwrap().files[0].clone();
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.request_file_diff(
                d.app.commit_detail.as_ref().unwrap().diff_source_for(&file),
                &file,
                true,
            );
            d.run_until("the older commit selected in its history", |app| {
                app.file_history.as_ref().is_some_and(|h| {
                    h.at.as_deref() == Some(commits[0].as_str()) && h.selected == 2
                })
            });
        },
    );
}

#[test]
fn e2e_blame_from_a_commit_is_of_the_file_that_commit_has() {
    run_isolated!(
        "e2e_blame_from_a_commit_is_of_the_file_that_commit_has",
        |area| {
            // The file isn't in HEAD: blaming the working tree failed.
            let (repo, commits) = repo_with_a_file_on_another_branch(area);
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &commits[1], "new.txt");
            d.click_label("Toggle Git Blame");
            d.run_until("the blame of the commit", |app| {
                app.diff_blame.result.as_ref().is_some_and(|b| {
                    b.content == ["alpha", "beta"]
                        && b.revision.as_deref() == Some(commits[1].as_str())
                })
            });
            assert!(d.app.diff_blame_active);

            // Another commit's version of the file, then another file: its blame, not the last one.
            d.app.select_commit_in_graph(commits[2].clone());
            d.run_until("the newer commit", |app| {
                app.commit_detail
                    .as_ref()
                    .is_some_and(|c| c.hash == commits[2])
            });
            d.settle();
            let file = d.app.commit_detail.as_ref().unwrap().files[0].clone();
            assert_eq!(file.path, "new.txt");
            d.app.inspector_state.selected_file = Some(file.clone());
            d.app.request_file_diff(
                d.app.commit_detail.as_ref().unwrap().diff_source_for(&file),
                &file,
                true,
            );
            d.run_until("the newer version", |app| {
                app.diff_blame
                    .result
                    .as_ref()
                    .is_some_and(|b| b.content.len() == 3)
            });

            d.app.step_inspector_file(true);
            d.run_until("the other file's blame", |app| {
                app.diff_blame_active
                    && app
                        .diff_blame
                        .result
                        .as_ref()
                        .is_some_and(|b| b.path == "other.txt" && b.content == ["other"])
            });
        },
    );
}

#[test]
fn e2e_blame_of_a_deleted_file_is_of_the_version_that_went() {
    run_isolated!(
        "e2e_blame_of_a_deleted_file_is_of_the_version_that_went",
        |area| {
            let repo = fixture_repo(area);
            fs::remove_file(repo.join("a.txt")).expect("delete");
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "delete a"]);
            let deleted = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            fs::remove_file(repo.join("dir/c.txt")).expect("delete in the working tree");

            let mut d = Driver::open(&repo);
            // In a commit: the file as it was before it.
            open_diff_in_commit(&mut d, &deleted, "a.txt");
            d.click_label("Toggle Git Blame");
            d.run_until("the blame of the parent's file", |app| {
                app.diff_blame
                    .result
                    .as_ref()
                    .is_some_and(|b| b.content == ["one", "two"])
            });
            d.click_label("Toggle Git Blame");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // In the working tree: `git blame` can't find it there, `HEAD` has it.
            d.app.show_working_changes();
            d.settle();
            d.click_label("c.txt");
            d.run_until("the working tree's diff", |app| {
                app.inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|f| f.path == "dir/c.txt")
            });
            d.settle();
            d.click_label("Toggle Git Blame");
            d.run_until("the blame of HEAD's file", |app| {
                app.diff_blame
                    .result
                    .as_ref()
                    .is_some_and(|b| b.content == ["cee"])
            });
        },
    );
}

#[test]
fn e2e_the_file_view_has_the_history_too() {
    run_isolated!("e2e_the_file_view_has_the_history_too", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.app.open_editor_file("a.txt".into());
        d.settle();
        d.click_label("File History");
        d.run_until("the history", |app| {
            app.file_history
                .as_ref()
                .is_some_and(|h| matches!(&h.entries, Some(Ok(e)) if e.len() == 2))
        });
        d.settle();
        assert!(d.has("second") && d.has("base"), "{:?}", d.visible_labels());
        d.click_label("File History");
        d.settle();
        assert!(
            !d.app.editor_history_active && d.has("two"),
            "back to the file: {} {:?}",
            d.app.editor_history_active,
            d.visible_labels()
        );
    });
}

#[test]
fn e2e_an_image_opened_as_a_file_shows_as_one_and_its_history_as_image_diffs() {
    run_isolated!(
        "e2e_an_image_opened_as_a_file_shows_as_one_and_its_history_as_image_diffs",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("pic.png"), png((40, 20), [200, 30, 30])).expect("write pic.png");
            git(&repo, &["add", "pic.png"]);
            git(&repo, &["commit", "-qm", "add pic"]);
            fs::write(repo.join("pic.png"), png((80, 40), [30, 30, 200])).expect("write pic.png");
            git(&repo, &["commit", "-qam", "bigger pic"]);
            fs::write(repo.join("change.txt"), "a change\n").expect("write change.txt");

            let mut d = Driver::open(&repo);
            d.run_until("the repository", |app| app.repo_state.is_some());

            // The file: the image, alone, and not its bytes as text.
            d.app.open_editor_file("pic.png".into());
            d.run_until("the image of the file", |app| {
                image_widths(app) == (None, Some(80))
            });
            d.settle();
            assert_eq!(d.app.editor_file_content.as_deref(), Some(""));
            assert!(d.has("Fit"), "the image can be shown at 1:1");
            assert!(
                d.has("80×40 px · ") || d.has_text_starting_with("80×40 px"),
                "its size is shown"
            );
            assert!(!d.has("2-Up"), "there is nothing to compare it with");

            // Its history: each commit's image diff, with no text diff to read.
            d.app.editor_history_active = true;
            d.app.open_file_history("pic.png", None);
            d.run_until("the newest commit's two images", |app| {
                image_widths(app) == (Some(40), Some(80))
            });
            d.settle();
            assert!(
                d.has("2-Up") && d.has("Swipe") && d.has("Onion Skin"),
                "the whole image diff"
            );
            assert!(d.app.file_history.as_ref().unwrap().diff.is_none());
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.run_until("the first commit, with nothing before it", |app| {
                image_widths(app) == (None, Some(40))
            });

            // Back to the file, which is read again when opened again.
            d.app.editor_history_active = false;
            d.run_until("the image of the file again", |app| {
                image_widths(app) == (None, Some(80))
                    && app
                        .image_diff_state
                        .current_key
                        .as_deref()
                        .is_some_and(|k| k.starts_with("file:"))
            });
            fs::write(repo.join("pic.png"), png((60, 30), [30, 200, 30])).expect("write pic.png");
            d.app.open_editor_file("pic.png".into());
            d.run_until("the file as it is now", |app| {
                image_widths(app) == (None, Some(60))
            });

            // Not on disk, it is the committed one.
            fs::remove_file(repo.join("pic.png")).expect("remove pic.png");
            d.app.open_editor_file("pic.png".into());
            d.run_until("the file as committed", |app| {
                image_widths(app) == (None, Some(80))
            });

            // Closed, its textures go.
            d.app.editor_file_path = None;
            d.app.editor_file_content = None;
            d.run_until("the textures freed", |app| {
                app.image_diff_state.new_image.is_none()
            });
        },
    );
}

#[test]
fn e2e_only_an_image_with_text_can_be_edited_or_blamed() {
    run_isolated!(
        "e2e_only_an_image_with_text_can_be_edited_or_blamed",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="red"/></svg>"#;
            fs::write(repo.join("icon.svg"), svg).expect("write icon.svg");
            fs::write(repo.join("pic.png"), png((20, 20), [200, 30, 30])).expect("write pic.png");
            fs::write(repo.join("a.txt"), "text\n").expect("write a.txt");
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "files"]);
            fs::write(repo.join("change.txt"), "a change\n").expect("write change.txt");

            let mut d = Driver::open(&repo);
            d.run_until("the repository", |app| app.repo_state.is_some());

            // An SVG shows as an image until it is edited, and keeps its text for that.
            d.app.open_editor_file("icon.svg".into());
            // Its image and its text are two reads, which end in any order.
            d.run_until("the image and the text of the SVG", |app| {
                image_widths(app).1.is_some()
                    && (app.editor_file_content.as_deref())
                        .is_some_and(|text| text.contains("<svg"))
            });
            d.settle();
            assert!(d.has("Fit"));
            d.app.editor_edit_mode = true;
            d.settle();
            assert!(!d.has("Fit"), "the editor takes the image's place");
            assert!(d.app.editors.contains_key("icon.svg"));

            // Another image has no text to edit, and blame on doesn't stay on for it.
            d.app.editor_edit_mode = false;
            d.app.open_file_in_editor("pic.png".into());
            assert!(!d.app.editor_edit_mode);
            d.run_until("the image of the PNG", |app| {
                image_widths(app).1 == Some(20)
            });
            d.app.open_editor_file("a.txt".into());
            d.app.editor_blame_active = true;
            d.app.open_editor_file("pic.png".into());
            assert!(!d.app.editor_blame_active);
            d.run_until("the image of the PNG again", |app| {
                image_widths(app).1 == Some(20)
            });
        },
    );
}

/// At 1:1 a changed image larger than the view moves with a drag in the whole app, in each mode,
/// by as much as the pointer went, and the layout stays whole; Fit puts it back in the center.
/// The image of a file opened from Files starts in the center and moves too.
#[test]
fn e2e_an_image_larger_than_the_view_moves_with_a_drag_at_one_to_one() {
    run_isolated!(
        "e2e_an_image_larger_than_the_view_moves_with_a_drag_at_one_to_one",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("big.png"), png((2000, 1500), [200, 30, 30])).expect("write");
            git(&repo, &["add", "big.png"]);
            git(&repo, &["commit", "-qm", "add big.png"]);
            fs::write(repo.join("big.png"), png((2000, 1500), [30, 30, 200])).expect("modify");

            let mut d = Driver::open(&repo);
            d.click_label("big.png");
            d.run_until("the two images", |app| {
                image_widths(app) == (Some(2000), Some(2000))
            });
            d.settle();
            assert!(!d.has("1:1"));
            d.click_label("Fit");
            assert!(!d.app.image_diff_state.fit_to_view && d.has("1:1"));

            // A place on the images, below the BEFORE label in the view's top left corner,
            // away from the Swipe divider in the middle.
            let on_image = d.target("BEFORE").expect("the BEFORE label") + vec2(80.0, 120.0);
            for (mode, by) in [
                ("2-Up", vec2(-60.0, -40.0)),
                ("Swipe", vec2(45.0, -25.0)),
                ("Onion Skin", vec2(-30.0, 50.0)),
            ] {
                d.click_label(mode);
                let (before, divider) = (
                    d.app.image_diff_state.pan,
                    d.app.image_diff_state.swipe_position,
                );
                d.drag(on_image, on_image + by);
                let moved = d.app.image_diff_state.pan - before;
                assert!(
                    (moved - by).length() < 0.01,
                    "{mode}: moved {moved:?}, not {by:?}"
                );
                if mode == "Swipe" {
                    assert_eq!(
                        d.app.image_diff_state.swipe_position, divider,
                        "the divider stays"
                    );
                }
                assert_eq!(d.layout_problems(), Vec::<String>::new(), "{mode}");
            }

            d.click_label("1:1");
            assert!(d.app.image_diff_state.fit_to_view);
            assert_eq!(d.app.image_diff_state.pan, Vec2::ZERO, "Fit centers it");

            // The image of the file, from Files.
            d.click_label("Fit");
            d.drag(on_image, on_image + vec2(-50.0, -50.0));
            assert_ne!(d.app.image_diff_state.pan, Vec2::ZERO);
            d.app.open_editor_file("big.png".into());
            d.run_until("the image of the file", |app| {
                image_widths(app) == (None, Some(2000))
            });
            d.settle();
            assert_eq!(
                d.app.image_diff_state.pan,
                Vec2::ZERO,
                "another image, centered"
            );
            let on_file = d.target("1:1").expect("the 1:1 button") + vec2(150.0, 200.0);
            d.drag(on_file, on_file + vec2(-70.0, -20.0));
            let moved = d.app.image_diff_state.pan;
            assert!((moved - vec2(-70.0, -20.0)).length() < 0.01, "{moved:?}");
            assert_eq!(d.layout_problems(), Vec::<String>::new(), "the file view");
        }
    );
}

#[test]
fn e2e_visual_image_diffing_modes_and_interactions() {
    run_isolated!("e2e_visual_image_diffing_modes_and_interactions", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        let svg_v1 = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="red"/></svg>"#;
        fs::write(repo.join("icon.svg"), svg_v1).expect("write icon.svg");
        git(&repo, &["add", "icon.svg"]);
        git(&repo, &["commit", "-qm", "add icon"]);

        let svg_v2 = r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><rect width="80" height="80" fill="blue"/></svg>"#;
        fs::write(repo.join("icon.svg"), svg_v2).expect("modify icon.svg");

        let mut d = Driver::open(&repo);
        d.run_until("unstaged icon.svg is visible", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "icon.svg"))
        });

        d.click_label("icon.svg");
        d.run_until("image diff is active", |app| {
            app.inspector_state
                .selected_file
                .as_ref()
                .is_some_and(|f| f.path == "icon.svg")
        });
        d.settle();

        // Check header and mode selector
        assert!(d.has("Image Diff"), "expected Image Diff header label");
        assert!(d.has("2-Up"), "expected 2-Up mode button");
        assert!(d.has("Swipe"), "expected Swipe mode button");
        assert!(d.has("Onion Skin"), "expected Onion Skin mode button");

        // Click Swipe mode
        d.click_label("Swipe");
        d.settle();
        assert_eq!(
            d.app.image_diff_state.mode,
            crate::inspector::ImageDiffMode::Swipe
        );

        // Click Onion Skin mode
        d.click_label("Onion Skin");
        d.settle();
        assert_eq!(
            d.app.image_diff_state.mode,
            crate::inspector::ImageDiffMode::OnionSkin
        );

        // Check Stage Image button in toolbar
        assert!(d.has("Stage Image"), "expected Stage Image button");
        d.click_label("Stage Image");
        d.run_until("icon.svg is staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.iter().any(|f| f.path == "icon.svg"))
        });
    });
}

/// Text files open as text. A Doxygen configuration has "…whose names only differ" at the end of
/// a line, which was taken for git's "Binary files a/x and b/x differ": it opened in Hex. And
/// Hex chosen for one file is that file's: the next file opens as what it is.
#[test]
fn e2e_a_text_file_opens_as_text_and_hex_stays_with_the_file_it_was_chosen_for() {
    run_isolated!(
        "e2e_a_text_file_opens_as_text_and_hex_stays_with_the_file_it_was_chosen_for",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            let doxygen = "# allowed. This is useful if you have classes or files whose names only differ\n# in case and if your file system supports case sensitive file names.\nCASE_SENSE_NAMES = NO\n";
            fs::write(repo.join("doxy.conf.template"), doxygen).expect("write doxy");
            fs::write(repo.join("notes.txt"), "one\n").expect("write notes");
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            fs::write(
                repo.join("doxy.conf.template"),
                doxygen.replace("= NO", "= YES"),
            )
            .expect("modify doxy");
            fs::write(repo.join("notes.txt"), "one\ntwo\n").expect("modify notes");

            let mut d = Driver::open(&repo);
            d.run_until("both changes are listed", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.len() == 2)
            });
            let open = |d: &mut Driver, path: &str| {
                d.click_label(path);
                d.run_until("its diff is loaded", |app| {
                    app.inspector_state
                        .selected_file
                        .as_ref()
                        .is_some_and(|f| f.path == path)
                        && app
                            .inspector_state
                            .diff_content
                            .as_ref()
                            .is_some_and(|diff| diff.contains(path))
                });
                d.settle();
            };
            let hex_shown = |d: &Driver, path: &str| {
                let diff = d
                    .app
                    .inspector_state
                    .diff_content
                    .clone()
                    .unwrap_or_default();
                d.app.is_hex_diff_active(&diff, path)
            };

            open(&mut d, "doxy.conf.template");
            assert!(
                !hex_shown(&d, "doxy.conf.template"),
                "a Doxygen configuration is text"
            );
            assert!(d.has("Switch to Hex Diff"), "{:?}", d.visible_labels());

            // Hex for this file...
            d.click_label("Switch to Hex Diff");
            d.settle();
            assert!(hex_shown(&d, "doxy.conf.template"));
            // ...not for the next one,
            open(&mut d, "notes.txt");
            assert!(!hex_shown(&d, "notes.txt"), "Hex was for the other file");
            // and still for it when it is back.
            open(&mut d, "doxy.conf.template");
            assert!(hex_shown(&d, "doxy.conf.template"));
        }
    );
}

/// An image has its own view and no hex one: the palette's command says so instead of *Hex diff
/// viewer enabled* over the image (0.34 plan, phase 8; the bar has no *Hex* there).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn diff_hex_diff__e2e_over_an_image_the_palette_says_there_is_no_hex_view() {
    run_isolated!(
        "diff_hex_diff__e2e_over_an_image_the_palette_says_there_is_no_hex_view",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("logo.png"), b"\x89PNG\r\n\x1a\n\x00").expect("write logo.png");
            let mut d = Driver::open(&repo);
            d.click_label("logo.png");
            d.run_until("the image's diff", |app| {
                app.inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|f| f.path == "logo.png")
                    && app.inspector_state.diff_content.is_some()
            });
            d.settle();
            d.key(Key::P, Modifiers::CTRL | Modifiers::SHIFT);
            d.type_text("hex diff");
            d.settle();
            assert!(
                d.has("An image has no hex view"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.app.hex_diff_override.is_none());
        }
    );
}

#[test]
fn e2e_hex_and_binary_diff_viewer() {
    run_isolated!("e2e_hex_and_binary_diff_viewer", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create repo");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);

        let bin_v1 = b"CtrlGitBinaryData\x00\x01\x02\x03\x04";
        fs::write(repo.join("test.bin"), bin_v1).expect("write test.bin");
        git(&repo, &["add", "test.bin"]);
        git(&repo, &["commit", "-qm", "add binary test.bin"]);

        let bin_v2 = b"CtrlGitBinaryData\x00\x09\x02\x03\x04";
        fs::write(repo.join("test.bin"), bin_v2).expect("modify test.bin");

        let mut d = Driver::open(&repo);
        d.run_until("unstaged test.bin is visible", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "test.bin"))
        });

        d.click_label("test.bin");
        d.run_until("diff of test.bin is loaded", |app| {
            app.inspector_state
                .selected_file
                .as_ref()
                .is_some_and(|f| f.path == "test.bin")
                && app.inspector_state.diff_content.is_some()
        });
        d.settle();
        d.run_until("the hex diff is read", |app| {
            !app.hex_diff_state.is_loading()
        });
        d.settle();
        // Verify that the useless static message is NOT shown
        assert!(!d.has("Binary file or no differences."));

        // Verify Hex Diff headers and elements
        assert!(d.has("OFFSET"), "expected OFFSET header in hex dump");
        assert!(
            d.has("ASCII / TEXT"),
            "expected ASCII / TEXT header in hex dump"
        );
        assert!(d.has("~1 Modified B"), "expected ~1 Modified B badge");

        // Verify Stage Binary button is present
        assert!(d.has("Stage Binary"), "expected Stage Binary button");

        // Stage the binary file
        d.click_label("Stage Binary");
        d.run_until("test.bin is staged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.staged.iter().any(|f| f.path == "test.bin"))
        });
        d.settle();

        // Now in staged: verify Unstage Binary button appears
        assert!(
            d.has("Unstage Binary"),
            "expected Unstage Binary button when staged"
        );

        // Toggle to Unified Diff mode
        d.click_label("Unified Diff");
        d.run_until("the staged hex diff is read", |app| {
            !app.hex_diff_state.is_loading()
        });
        d.settle();
        assert!(d.has("[DIFF]"), "expected [DIFF] title in unified hex view");

        // Switch back to text diff mode using the Code toggle button
        d.click_label("Switch to Text Diff");
        d.settle();
        let shown = d
            .app
            .inspector_state
            .diff_content
            .clone()
            .unwrap_or_default();
        assert!(!d.app.is_hex_diff_active(&shown, "test.bin"));

        // Switch back to hex diff mode
        d.click_label("Switch to Hex Diff");
        d.settle();
        // Both versions are read again on a thread.
        d.run_until("the hex diff is read", |app| {
            !app.hex_diff_state.is_loading()
        });
        d.settle();
        assert!(!d.has("Binary file or no differences."));
        assert!(d.has("OFFSET"));

        // Unstage binary file
        d.click_label("Unstage Binary");
        d.run_until("test.bin is unstaged", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "test.bin"))
        });
        d.settle();
        assert!(
            d.has("Stage Binary"),
            "expected Stage Binary button back when unstaged"
        );
    });
}

/// A file shown as a whole, its blame or its history has no changes to step through and no diff
/// style: those controls stay where they are, dimmed, and F7 leaves the hidden diff alone.
#[test]
fn e2e_the_diff_controls_stay_in_place_and_rest_while_the_file_is_shown() {
    run_isolated!(
        "e2e_the_diff_controls_stay_in_place_and_rest_while_the_file_is_shown",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "dir/b.txt", "+");
            let find = crate::keys::Shortcut::Find.hint("Find");
            let controls = [
                "Unified Diff",
                "Next Change (F7)",
                "Show Full File",
                find.as_str(),
            ];
            let x_of = |d: &Driver| controls.map(|label| d.widget_matches(label)[0].center.x);
            let before = x_of(&d);

            d.click_label(&crate::toolbar::edit_file_label());
            d.settle();
            assert!(d.app.diff_file_mode);
            assert!(d.has("Editing"), "{:?}", d.visible_labels());
            assert_eq!(x_of(&d), before);

            let mode = d.app.inspector_state.diff_mode;
            let step = d.app.inspector_state.diff_selection.active_change;
            d.click_label("Unified Diff");
            d.click_label("Next Change (F7)");
            d.click_label(&crate::keys::Shortcut::Find.hint("Find"));
            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(d.app.inspector_state.diff_mode, mode);
            assert_eq!(d.app.inspector_state.diff_selection.change_step, None);
            assert_eq!(d.app.inspector_state.diff_selection.active_change, step);
            assert!(!d.app.inspector_state.diff_selection.view.find.open);

            // Editing saves from the bar too.
            d.app.editors.get_mut("dir/b.txt").expect("the editor").text =
                "from the bar\n".to_string();
            d.settle();
            assert!(d.has("Editing ●"), "{:?}", d.visible_labels());
            d.click_label(&crate::keys::Shortcut::Save.hint("Save"));
            d.settle();
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "from the bar\n"
            );
        },
    );
}

#[test]
fn e2e_the_whole_file_shows_its_change_in_the_middle() {
    run_isolated!(
        "e2e_the_whole_file_shows_its_change_in_the_middle",
        |area| {
            // Showing the whole file from the changes only went to its first line, the change
            // 200 lines below out of view; and a diff opened on the whole file had its change a
            // quarter down the view rather than in the middle.
            let repo = fixture_repo(area);
            let original: String = (1..=300).map(|i| format!("long line {i}\n")).collect();
            fs::write(repo.join("long.txt"), &original).expect("write");
            git(&repo, &["add", "long.txt"]);
            git(&repo, &["commit", "-qm", "long file"]);
            fs::write(
                repo.join("long.txt"),
                original.replace("long line 200\n", "long line 200 edited\n"),
            )
            .expect("edit");
            let mut d = Driver::open(&repo);
            assert!(d.app.config.flow_diff_collapse_unchanged);
            d.click_label("long.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("edited"))
            });
            d.settle();
            assert!(
                place_in_view(&d, "200 edited").is_some(),
                "the change shows"
            );

            d.click_label("Show Full File");
            d.run_until("the whole file", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains(" long line 1\n"))
            });
            d.settle();
            let place = place_in_view(&d, "200 edited").expect("the change is still in view");
            assert!(
                (0.35..=0.65).contains(&place),
                "in the middle of the view: {place}"
            );

            // Opened again on the whole file: in the middle too.
            d.click_label("b.txt");
            d.settle();
            d.click_label("long.txt");
            d.run_until("the whole file again", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains(" long line 1\n") && t.contains("edited"))
            });
            d.settle();
            let place = place_in_view(&d, "200 edited").expect("the change is in view");
            assert!(
                (0.35..=0.65).contains(&place),
                "in the middle of the view: {place}"
            );

            // Back to the changes only: the change still shows.
            d.click_label("Show Changes Only");
            d.run_until("the changes only", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| !t.contains(" long line 1\n"))
            });
            d.settle();
            assert!(
                place_in_view(&d, "200 edited").is_some(),
                "the change shows"
            );
        },
    );
}

/// The history of the lines selected (`git log -L`): from a commit's diff through the palette,
/// from the file as the commit has it through its menu, and from a line of the blame; each
/// commit with its diff of just those lines.
#[test]
fn e2e_the_history_of_selected_lines_from_the_diff_the_file_and_the_blame() {
    run_isolated!(
        "e2e_the_history_of_selected_lines_from_the_diff_the_file_and_the_blame",
        |area| {
            use crate::inspector::code_view::{TextPos, TextSelection};
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\nTWO\nthree\n").expect("write a.txt");
            git(&repo, &["add", "a.txt"]);
            git(&repo, &["commit", "-qm", "change two"]);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let expected = |range: &str| -> Vec<String> {
                git_stdout(&repo, &["log", range, "--format=%s", "-s", "HEAD"])
                    .lines()
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect()
            };
            let line_history_of = |app: &CtrlGitApp, lines: (u32, u32)| {
                app.diff_history_active
                    && app.file_history.as_ref().is_some_and(|h| {
                        h.lines == Some(lines)
                            && !h.loading
                            && h.diff.as_ref().is_some_and(|(_, d)| d.is_ok())
                    })
            };
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &head, "a.txt");
            d.run_until("the diff's text", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("+TWO"))
            });
            d.settle();

            // Nothing selected: the palette says why before anything runs.
            assert_eq!(
                d.app.line_history_target().err(),
                Some(super::super::line_history::SELECT_LINES)
            );
            // The removed `two` and the added `TWO`: line 2 of the commit's file.
            d.app.inspector_state.diff_selection.view.selection = Some(TextSelection {
                side: 0,
                anchor: TextPos::new(1, 0),
                caret: TextPos::new(2, 3),
            });
            d.settle();
            assert_eq!(
                d.app.inspector_state.diff_selection.file_lines.1,
                Some((2, 2))
            );
            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            d.type_text("history of selected lines");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the history of line 2", |app| line_history_of(app, (2, 2)));
            assert_eq!(history_subjects(&d.app), expected("-L2,2:a.txt"));
            assert_eq!(history_subjects(&d.app), vec!["change two", "second"]);
            let history = d.app.file_history.as_ref().unwrap();
            let diff = history.diff.as_ref().unwrap().1.as_deref().unwrap();
            assert!(diff.contains("-two\n+TWO"), "{diff}");
            assert!(!diff.contains("three"), "only the lines asked: {diff}");
            d.settle();
            assert!(d.has("2 commits of line 2"), "{:?}", d.visible_labels());

            // The file as the commit has it: its lines 2 to 3, from its menu.
            d.click_label("File History");
            d.click_label("Show the File as Committed");
            d.run_until("the committed file", |app| app.diff_file_mode);
            d.settle();
            d.app.diff_file_view.selection = Some(TextSelection {
                side: 0,
                anchor: TextPos::new(1, 0),
                caret: TextPos::new(2, 5),
            });
            d.settle();
            d.context_click_label("three");
            d.click_label("Show History of Selected Lines");
            d.run_until("the history of lines 2 to 3", |app| {
                line_history_of(app, (2, 3))
            });
            assert_eq!(history_subjects(&d.app), expected("-L2,3:a.txt"));

            // A line of the blame of the commit.
            d.click_label("File History");
            d.click_label("Toggle Git Blame");
            d.run_until("the blame", |app| app.diff_blame.result.is_some());
            d.settle();
            d.context_click_label("one");
            d.click_label("Show History of Line 1");
            d.run_until("the history of line 1", |app| line_history_of(app, (1, 1)));
            assert_eq!(history_subjects(&d.app), vec!["base"]);
        }
    );
}

/// The file view of a commit's file (a Markdown link, *Previous/Next File* there over a
/// commit's files) offers the history of the lines selected in it, and its blame the history of a line,
/// numbered as that commit has them; the working tree's copy says why it has none (0.34 plan,
/// phase 5: the guide promised it, the entry was never offered and the blame's always off).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn history_line_history__lines_selected_in_a_commit_s_file_view_list_their_commits() {
    run_isolated!(
        "history_line_history__lines_selected_in_a_commit_s_file_view_list_their_commits",
        |area| {
            use crate::inspector::code_view::{TextPos, TextSelection};
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\nTWO\nthree\n").expect("write a.txt");
            git(&repo, &["add", "a.txt"]);
            git(&repo, &["commit", "-qm", "change two"]);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            // A later change in the working tree: the commit's lines are the ones read.
            fs::write(repo.join("a.txt"), "zero\none\nTWO\nthree\n").expect("edit a.txt");
            let expected = |range: &str| -> Vec<String> {
                git_stdout(&repo, &["log", range, "--format=%s", "-s", &head])
                    .lines()
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect()
            };
            let line_history_of = |lines: (u32, u32)| {
                move |app: &CtrlGitApp| {
                    app.editor_history_active
                        && app.file_history.as_ref().is_some_and(|h| {
                            h.lines == Some(lines)
                                && !h.loading
                                && h.diff.as_ref().is_some_and(|(_, d)| d.is_ok())
                        })
                }
            };
            let mut d = Driver::open(&repo);
            d.app
                .open_file_at("a.txt".into(), Some(head.clone()), false, None, None);
            d.run_until("a.txt as the commit has it", |app| {
                app.editor_revision.as_deref() == Some(head.as_str())
                    && app
                        .editor_file_content
                        .as_deref()
                        .is_some_and(|text| text.starts_with("one"))
            });
            d.settle();
            assert_eq!(
                d.app.line_history_target().err(),
                Some(super::super::line_history::SELECT_LINES)
            );

            // Lines 2 to 3 selected, from the text's menu.
            d.app.editor_view.selection = Some(TextSelection {
                side: 0,
                anchor: TextPos::new(1, 0),
                caret: TextPos::new(2, 5),
            });
            d.settle();
            d.context_click_label("three");
            d.click_label("Show History of Selected Lines");
            d.run_until("the history of lines 2 to 3", line_history_of((2, 3)));
            assert_eq!(history_subjects(&d.app), expected("-L2,3:a.txt"));
            assert_eq!(history_subjects(&d.app), vec!["change two", "second"]);
            assert_eq!(d.app.editor_file_path.as_deref(), Some("a.txt"));

            // A line of the blame of the commit's file.
            d.click_label("File History");
            d.click_label("Toggle Git Blame");
            d.run_until("the blame", |app| app.editor_blame.result.is_some());
            d.settle();
            d.context_click_label("one");
            d.click_label("Show History of Line 1");
            d.run_until("the history of line 1", line_history_of((1, 1)));
            assert_eq!(history_subjects(&d.app), vec!["base"]);

            // The working tree's copy: its lines are not a commit's.
            d.click_label("File History");
            d.app.open_file_at("a.txt".into(), None, false, None, None);
            d.run_until("a.txt as the working tree has it", |app| {
                app.editor_revision.is_none()
                    && app
                        .editor_file_content
                        .as_deref()
                        .is_some_and(|text| text.starts_with("zero"))
            });
            d.app.editor_view.selection = Some(TextSelection {
                side: 0,
                anchor: TextPos::new(1, 0),
                caret: TextPos::new(1, 3),
            });
            assert_eq!(
                d.app.line_history_target().err(),
                Some("These lines are not committed yet: they have no history")
            );
        }
    );
}

/// The blame of a commit's file view is that commit's: a file reached with the blame on (a
/// Markdown link, *Previous/Next File* from the working tree's file view) is blamed at the
/// commit, and so it stays when the blame's settings change. The view asked for no blame
/// and said *Loading* for good; a change of the settings blamed the working tree's copy, whose
/// line numbers *Show History of Line N* then read at the commit.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn history_line_history__a_commit_s_file_reached_with_the_blame_on_is_blamed_at_that_commit() {
    run_isolated!(
        "history_line_history__a_commit_s_file_reached_with_the_blame_on_is_blamed_at_that_commit",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\nTWO\nthree\n").expect("write a.txt");
            git(&repo, &["add", "a.txt"]);
            git(&repo, &["commit", "-qm", "change two"]);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            // The working tree's copy has a line more at the top.
            fs::write(repo.join("a.txt"), "zero\none\nTWO\nthree\n").expect("edit a.txt");
            let blamed_at_head = |app: &CtrlGitApp| {
                app.editor_blame.result.as_ref().is_some_and(|blame| {
                    blame.revision.as_deref() == Some(head.as_str()) && blame.lines.len() == 3
                })
            };
            let mut d = Driver::open(&repo);
            d.app.open_editor_file("a.txt".into());
            d.run_until("the working tree's a.txt", |app| {
                app.editor_file_content
                    .as_deref()
                    .is_some_and(|text| text.starts_with("zero"))
            });
            d.click_label("Toggle Git Blame");
            d.run_until("the working tree's blame", |app| {
                app.editor_blame
                    .result
                    .as_ref()
                    .is_some_and(|blame| blame.revision.is_none() && blame.lines.len() == 4)
            });

            // To the commit's copy, the blame still on.
            d.app
                .open_file_at("a.txt".into(), Some(head.clone()), false, None, None);
            d.run_until("the blame of a.txt at the commit", blamed_at_head);

            // The blame's settings changed: blamed again, at the commit.
            d.app.config.blame_ignore_whitespace_and_moves =
                !d.app.config.blame_ignore_whitespace_and_moves;
            d.app.apply_blame_settings();
            assert!(d.app.editor_blame.result.is_none());
            d.run_until("the blame of a.txt at the commit, again", blamed_at_head);
            d.settle();
            d.context_click_label("one");
            d.click_label("Show History of Line 1");
            d.run_until("the history of line 1", |app| {
                app.editor_history_active
                    && app
                        .file_history
                        .as_ref()
                        .is_some_and(|h| h.lines == Some((1, 1)) && !h.loading)
            });
            assert_eq!(history_subjects(&d.app), vec!["base"]);
        }
    );
}

/// Review 2026-11-18, M38: *Show History of Selected Lines* in the diff a file's History shows,
/// from the diff's menu and from the palette: the history of those lines in the commit selected
/// there; for a commit that deleted the file, of its old lines in the commit's parent. The
/// entry was offered and its click did nothing; the palette said "Select lines…".
#[test]
fn e2e_the_history_of_lines_selected_in_a_file_history_s_diff() {
    run_isolated!(
        "e2e_the_history_of_lines_selected_in_a_file_history_s_diff",
        |area| {
            use crate::inspector::code_view::{TextPos, TextSelection};
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\nTWO\nthree\n").expect("write a.txt");
            git(&repo, &["add", "a.txt"]);
            git(&repo, &["commit", "-qm", "change two"]);
            let changed = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            git(&repo, &["rm", "-q", "a.txt"]);
            git(&repo, &["commit", "-qm", "delete a"]);
            let deleted = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let subjects = |range: &str, rev: &str| -> Vec<String> {
                git_stdout(&repo, &["log", range, "--format=%s", "-s", rev])
                    .lines()
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect()
            };
            let history_of = |marker: &'static str| {
                move |app: &CtrlGitApp| {
                    app.diff_history_active
                        && app.file_history.as_ref().is_some_and(|h| {
                            h.lines.is_none()
                                && matches!(&h.entries, Some(Ok(_)))
                                && h.diff.as_ref().is_some_and(|(hash, d)| {
                                    h.selected_entry().is_some_and(|e| e.hash == *hash)
                                        && d.as_deref().is_ok_and(|d| d.contains(marker))
                                })
                        })
                }
            };
            let lines_read = |app: &CtrlGitApp| {
                app.file_history
                    .as_ref()
                    .is_some_and(|h| h.lines.is_some() && !h.loading)
            };
            let select_rows = |d: &mut Driver, from: u32, to: u32| {
                d.app
                    .file_history
                    .as_mut()
                    .unwrap()
                    .diff_selection
                    .view
                    .selection = Some(TextSelection {
                    side: 0,
                    anchor: TextPos::new(from, 0),
                    caret: TextPos::new(to, 3),
                });
                d.settle();
            };

            // The diff's menu, in the commit that changed line 2.
            let mut d = Driver::open(&repo);
            open_diff_in_commit(&mut d, &changed, "a.txt");
            d.click_label("File History");
            d.run_until("the history and the diff of the commit", history_of("+TWO"));
            d.settle();
            select_rows(&mut d, 1, 2);
            d.context_click_label("TWO");
            assert!(
                d.has("Show History of Selected Lines"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Show History of Selected Lines");
            d.run_until("the history of line 2", lines_read);
            assert_eq!(
                d.app.file_history.as_ref().unwrap().lines,
                Some((2, 2)),
                "status: {}",
                status_text(&d.app)
            );
            assert_eq!(history_subjects(&d.app), subjects("-L2,2:a.txt", &changed));
            assert_eq!(history_subjects(&d.app), vec!["change two", "second"]);

            // The palette, in the commit that deleted the file: its old line 2, in the parent.
            open_diff_in_commit(&mut d, &deleted, "a.txt");
            // The history stays open over the diff of another commit: read from that one.
            assert!(d.app.diff_history_active);
            d.run_until("the history and the diff of the delete", history_of("-TWO"));
            d.settle();
            select_rows(&mut d, 1, 1);
            assert_eq!(
                d.app.line_history_target(),
                Ok(super::super::line_history::LineHistoryTarget {
                    rev: changed.clone(),
                    path: "a.txt".to_string(),
                    start: 2,
                    end: 2,
                })
            );
            d.key(
                Key::P,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Default::default()
                },
            );
            d.type_text("history of selected lines");
            d.settle();
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("the history of the deleted line 2", lines_read);
            assert_eq!(d.app.file_history.as_ref().unwrap().lines, Some((2, 2)));
            assert_eq!(history_subjects(&d.app), subjects("-L2,2:a.txt", &changed));
        }
    );
}

/// Where the caret and selection of the editor of `path` are, as characters.
fn editor_selection(d: &Driver, path: &str) -> Option<std::ops::Range<usize>> {
    let id = d.app.editors.get(path)?.text_id();
    egui::TextEdit::load_state(&d.ctx, id)
        .and_then(|state| state.cursor.char_range())
        .map(|range| {
            let sorted = range.as_sorted_char_range();
            sorted.start.0..sorted.end.0
        })
}

/// Ctrl+F in the editor shows the find bar: typing finds, Enter and the arrows select the next
/// match in the text, Esc closes it (docs/reviews/PIANO_UI_2026-11-17.md, point 9).
fn find_in_the_editor(d: &mut Driver, path: &str) {
    let text = d.app.editors[path].text.clone();
    let caret = d
        .texts
        .iter()
        .find(|hit| hit.text == text)
        .map(|hit| pos2(hit.rect.left() + 4.0, hit.rect.top() + 4.0))
        .expect("the editor's text is shown");
    d.click(caret);
    d.settle();
    d.key(Key::F, Modifiers::COMMAND);
    d.settle();
    assert!(
        d.has("Close (Esc)") && d.has("Aa"),
        "Ctrl+F shows the find bar: {:?}",
        d.visible_labels()
    );
    d.type_text("bee");
    d.settle();
    let first = text.find("bee").expect("a match");
    let second = text[first + 1..].find("bee").expect("two matches") + first + 1;
    let chars = |byte: usize| text[..byte].chars().count();
    let current = |d: &Driver| d.app.editors[path].find.current_match();
    assert!(d.has("1 of 2"), "{:?}", d.visible_labels());
    assert_eq!(
        current(d),
        Some(chars(first)..chars(first + 3)),
        "the first match is the current one"
    );
    // The text box keeps only its caret while the bar has the keyboard: at the match.
    assert_eq!(editor_selection(d, path), Some(chars(first)..chars(first)));
    d.key(Key::Enter, Modifiers::NONE);
    d.settle();
    assert!(d.has("2 of 2"), "{:?}", d.visible_labels());
    assert_eq!(current(d), Some(chars(second)..chars(second + 3)));
    assert_eq!(
        editor_selection(d, path),
        Some(chars(second)..chars(second))
    );
    d.key(Key::Enter, Modifiers::SHIFT);
    d.settle();
    assert!(d.has("1 of 2"), "{:?}", d.visible_labels());
    d.key(Key::Enter, Modifiers::NONE);
    d.settle();
    d.key(Key::Escape, Modifiers::NONE);
    d.settle();
    assert!(!d.has("Close (Esc)"), "Esc closes it");
    // Closed, the match stepped to is selected in the text, which has the keyboard back.
    assert_eq!(
        editor_selection(d, path),
        Some(chars(second)..chars(second + 3))
    );
    assert!(
        d.app.editors[path].has_focus(&d.ctx),
        "the keyboard is back in the text"
    );
    assert_eq!(
        d.app.editors[path].text, text,
        "nothing typed went into the file"
    );
    assert!(
        d.app.editor_file_path.is_some() || d.app.diff_file_mode || d.app.compare_editing.is_some(),
        "Esc closed the search, not the editor"
    );
}

/// Review 2026-11-18, B7: an edit made while the find bar is open (a line with a match deleted)
/// gives the count of what is in the text, never "2 of 1", and does not move the caret.
#[test]
fn e2e_inspector_find_count_follows_an_edit_made_while_the_bar_is_open() {
    run_isolated!(
        "e2e_inspector_find_count_follows_an_edit_made_while_the_bar_is_open",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("dir/b.txt"), "bee\nbee\n").expect("write");
            let mut d = Driver::open(&repo);
            d.app.open_file_in_editor("dir/b.txt".into());
            d.settle_until_still();
            d.key(Key::F, Modifiers::COMMAND);
            d.settle();
            assert!(d.has("Aa"), "the find bar: {:?}", d.visible_labels());
            d.type_text("bee");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(d.has("2 of 2"), "{:?}", d.visible_labels());
            // The first line deleted in the text, the bar still open.
            d.app.editors.get_mut("dir/b.txt").expect("the editor").text = "bee\n".into();
            d.settle();
            assert!(
                d.has("1 of 1"),
                "the count names what is in the text: {:?}",
                d.visible_labels()
            );
            assert!(!d.has("2 of 1"));
        }
    );
}

/// Review 2026-11-18, M25: the find bar floats over the editor's text, and at every window size
/// (800x500 is the smallest, `apps/ctrlgit/src/main.rs`) the match it stepped to, on the first
/// line, is drawn below it: the text starts below the bar.
#[test]
fn flowd_the_find_bar_fits_small_windows() {
    run_isolated!("flowd_the_find_bar_fits_small_windows", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("dir/b.txt"), "bee changed\nbumblebee\n").expect("write");
        let mut d = Driver::open(&repo);
        d.app.open_file_in_editor("dir/b.txt".into());
        d.settle_until_still();
        let text = d.app.editors["dir/b.txt"].text.clone();
        let at = d
            .texts
            .iter()
            .find(|hit| hit.text == text)
            .map(|hit| pos2(hit.rect.left() + 4.0, hit.rect.top() + 4.0))
            .expect("the editor's text");
        d.click(at);
        d.settle();
        d.key(Key::F, Modifiers::COMMAND);
        d.type_text("bee");
        let mut problems = Vec::new();
        for size in [vec2(1280.0, 820.0), vec2(800.0, 500.0)] {
            d.viewport = size;
            d.settle_until_still();
            let window = Rect::from_min_size(Pos2::ZERO, size);
            for label in [
                "Close (Esc)".to_string(),
                "Next Match (Enter)".to_string(),
                crate::keys::Shortcut::PreviousMatch.hint("Previous Match"),
            ] {
                match d.widgets.iter().find(|w| w.label == label) {
                    Some(w) if window.contains_rect(w.rect) => {}
                    Some(w) => {
                        problems.push(format!("{size:?}: `{label}` at {:?} outside", w.rect))
                    }
                    None => problems.push(format!("{size:?}: no `{label}`")),
                }
            }
            let galley = d
                .texts
                .iter()
                .find(|hit| hit.text == text)
                .map(|hit| hit.rect)
                .expect("the editor's text");
            let row = crate::theme::file_row_height();
            let matched = Rect::from_min_size(galley.min, vec2(galley.width().min(30.0), row));
            let close = d
                .widgets
                .iter()
                .find(|w| w.label == "Close (Esc)")
                .map(|w| w.rect);
            let query = d
                .texts
                .iter()
                .find(|t| t.text == "bee" && t.rect.min != galley.min)
                .map(|t| t.rect);
            match (close, query) {
                (Some(close), Some(query)) => {
                    let bar = Rect::from_min_max(
                        pos2(query.left() - 6.0, close.top() - 4.0),
                        pos2(close.right() + 6.0, close.bottom() + 4.0),
                    );
                    if bar.intersects(matched) {
                        problems.push(format!(
                            "{size:?}: the match stepped to ({matched:?}) is under the find bar ({bar:?})"
                        ));
                    }
                }
                _ => problems.push(format!("{size:?}: no find bar")),
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
        // Closed, the text goes back to the top of the view.
        d.key(Key::Escape, Modifiers::NONE);
        d.settle_until_still();
        let galley = d
            .texts
            .iter()
            .find(|hit| hit.text == text)
            .map(|hit| hit.rect)
            .expect("the editor's text");
        let row = crate::theme::file_row_height();
        assert!(
            d.texts
                .iter()
                .any(|t| t.text == "1" && (t.rect.center().y - galley.top()).abs() < row),
            "line 1's number beside the first line"
        );
    });
}

/// Left open by M25 (review 2026-11-18, phase 10): in the views that only show text, a diff and
/// a file's view, a match on the first line of a narrow view is not under the find bar. While
/// the bar is open the text starts below it.
#[test]
fn e2e_a_match_on_the_first_line_of_a_diff_or_a_file_is_not_under_the_find_bar() {
    run_isolated!(
        "e2e_a_match_on_the_first_line_of_a_diff_or_a_file_is_not_under_the_find_bar",
        |area| {
            let repo = fixture_repo(area);
            let first = format!("{} zebra\n", "a".repeat(40));
            fs::write(repo.join("first.txt"), format!("{first}one\n")).unwrap();
            git(&repo, &["add", "first.txt"]);
            git(&repo, &["commit", "-qm", "first"]);
            fs::write(repo.join("first.txt"), format!("{first}two\n")).unwrap();
            let mut d = Driver::open(&repo);
            d.viewport = vec2(800.0, 500.0);
            d.run_until("the change of first.txt", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.iter().any(|f| f.path == "first.txt"))
            });
            let file = d
                .app
                .repo_state
                .as_ref()
                .and_then(|r| {
                    r.working
                        .unstaged
                        .iter()
                        .find(|f| f.path == "first.txt")
                        .cloned()
                })
                .expect("first.txt changed");
            let mut problems = Vec::new();

            d.app.select_working_file(file, false);
            d.run_until("the diff", |app| app.inspector_state.diff_content.is_some());
            d.settle_until_still();
            d.key(Key::F, Modifiers::CTRL);
            d.type_text("zebra");
            d.settle_until_still();
            assert!(d.app.inspector_state.diff_selection.view.find.open);
            problems.extend(line_under_the_find_bar(&d, "zebra").map(|p| format!("diff: {p}")));
            d.key(Key::Escape, Modifiers::NONE);

            d.app.open_editor_file("first.txt".into());
            d.settle_until_still();
            d.key(Key::F, Modifiers::CTRL);
            d.type_text("zebra");
            d.settle_until_still();
            assert!(d.app.editor_view.find.open);
            problems
                .extend(line_under_the_find_bar(&d, "zebra").map(|p| format!("file view: {p}")));
            assert!(problems.is_empty(), "{problems:#?}");

            // Closed, the text goes back to the top of the view.
            let shown = |d: &Driver| {
                d.texts
                    .iter()
                    .find(|t| t.text.contains("zebra"))
                    .map(|t| t.rect.top())
            };
            let open_top = shown(&d).expect("the line");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle_until_still();
            assert!(shown(&d).expect("the line") < open_top);
        }
    );
}

#[test]
fn e2e_ctrl_f_finds_in_the_file_being_edited() {
    run_isolated!("e2e_ctrl_f_finds_in_the_file_being_edited", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("dir/b.txt"), "bee changed\nbumblebee\n").expect("write");
        let mut d = Driver::open(&repo);
        d.app.open_file_in_editor("dir/b.txt".into());
        d.settle_until_still();
        find_in_the_editor(&mut d, "dir/b.txt");
    });
}

#[test]
fn e2e_ctrl_f_finds_in_the_file_of_a_diff_being_edited() {
    run_isolated!(
        "e2e_ctrl_f_finds_in_the_file_of_a_diff_being_edited",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("dir/b.txt"), "bee changed\nbumblebee\n").expect("write");
            let mut d = Driver::open(&repo);
            d.click_label("b.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("bumblebee"))
            });
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle_until_still();
            assert!(d.app.diff_file_mode);
            find_in_the_editor(&mut d, "dir/b.txt");
        }
    );
}

#[test]
fn e2e_ctrl_f_finds_in_the_file_edited_in_compare() {
    run_isolated!("e2e_ctrl_f_finds_in_the_file_edited_in_compare", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("a.txt"), "one bee\ntwo bee\n").expect("write");
        let mut d = Driver::open(&repo);
        open_compare(&mut d);
        d.click_label("a.txt");
        d.click_label(&crate::toolbar::edit_file_label());
        d.settle_until_still();
        assert_eq!(d.app.compare_editing.as_deref(), Some("a.txt"));
        find_in_the_editor(&mut d, "a.txt");
    });
}

/// The edit mode opens where the view of the file was, and the view comes back where the
/// editor left it: the same line at the top, as far into it, the same sideways scroll, and the
/// text at the same place on the screen (the same gutter, margins and row height). The same
/// from the diff (its pencil) and back.
#[test]
fn e2e_the_edit_mode_keeps_the_line_at_the_top_and_the_sideways_scroll() {
    run_isolated!(
        "e2e_the_edit_mode_keeps_the_line_at_the_top_and_the_sideways_scroll",
        |area| {
            use crate::inspector::code_view::ScrollSpot;
            let repo = fixture_repo(area);
            let text: String = (1..=300)
                .map(|l| {
                    if l % 10 == 0 {
                        format!("line {l:04} {}\n", "wide text ".repeat(40))
                    } else {
                        format!("line {l:04}\n")
                    }
                })
                .collect();
            fs::write(repo.join("long.txt"), &text).expect("write long.txt");
            git(&repo, &["add", "long.txt"]);
            git(&repo, &["commit", "-qm", "long"]);
            fs::write(
                repo.join("long.txt"),
                text.replace("line 0151\n", "line 0151 changed\n"),
            )
            .expect("edit long.txt");

            let mut d = Driver::open(&repo);
            let wheel = |d: &mut Driver, over: Pos2, delta: Vec2| {
                d.step(vec![Event::PointerMoved(over)]);
                let delta = d.pixels_for_points(delta);
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta,
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                d.settle_until_still();
            };
            let row_h = crate::theme::file_row_height();
            // Where line `n` is drawn: the middle of its row, and where its text starts.
            let in_view = |d: &Driver, n: usize| {
                let start = format!("line {n:04}");
                d.texts
                    .iter()
                    .find(|hit| hit.text.starts_with(&start) && !hit.text.contains('\n'))
                    .map(|hit| (hit.center.y, hit.rect.left()))
                    .unwrap_or_else(|| panic!("line {n} not drawn in the view"))
            };
            let in_editor = |d: &Driver, n: usize| {
                let hit = d
                    .texts
                    .iter()
                    .find(|hit| hit.text.starts_with("line 0001\nline 0002"))
                    .expect("the editor's text");
                (
                    hit.rect.top() + (n - 1) as f32 * row_h + row_h * 0.5,
                    hit.rect.left(),
                )
            };
            let same = |a: (f32, f32), b: (f32, f32), what: &str| {
                assert!(
                    (a.0 - b.0).abs() < 1.0 && (a.1 - b.1).abs() < 1.0,
                    "{what}: {a:?} against {b:?}"
                );
            };
            let close = |a: ScrollSpot, b: ScrollSpot, what: &str| {
                assert!(
                    a.line == b.line && (a.into - b.into).abs() < 1.0 && (a.x - b.x).abs() < 1.0,
                    "{what}: {a:?} against {b:?}"
                );
            };

            // The file's view, scrolled down and sideways.
            d.app.open_editor_file("long.txt".into());
            d.settle_until_still();
            let over = in_view(&d, 3);
            let over = pos2(over.1 + 200.0, over.0);
            wheel(&mut d, over, vec2(0.0, -1500.0));
            wheel(&mut d, over, vec2(-120.0, 0.0));
            let viewed = d.app.editor_view.scrolled.expect("the view's scroll");
            assert!(viewed.line > 30 && viewed.x > 50.0, "{viewed:?}");
            let probe = viewed.line + 4;
            let drawn = in_view(&d, probe);

            // The editor: the same line at the top, the same text at the same place.
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle_until_still();
            assert!(d.app.editor_edit_mode);
            let editing = d.app.editors["long.txt"]
                .spot()
                .expect("the editor's scroll");
            close(editing, viewed, "the editor opens where the view was");
            same(
                in_editor(&d, probe),
                drawn,
                "the line drawn where the view drew it",
            );

            // Scrolled in the editor, back to the view: where the editor left it.
            wheel(&mut d, over, vec2(0.0, -700.0));
            wheel(&mut d, over, vec2(-60.0, 0.0));
            let left = d.app.editors["long.txt"]
                .spot()
                .expect("the editor's scroll");
            assert!(left.line > viewed.line && left.x > viewed.x, "{left:?}");
            let probe = left.line + 4;
            let drawn = in_editor(&d, probe);
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle_until_still();
            assert!(!d.app.editor_edit_mode);
            let back = d.app.editor_view.scrolled.expect("the view's scroll");
            close(
                back,
                left,
                "the view comes back where the editor left the file",
            );
            same(
                in_view(&d, probe),
                drawn,
                "the line drawn where the editor drew it",
            );

            // The diff's pencil: the editor opens at the diff's line, and back.
            d.click_label("Close Editor (Esc)");
            d.settle_until_still();
            assert!(d.app.editor_file_path.is_none(), "{:?}", d.visible_labels());
            d.app.config.flow_diff_collapse_unchanged = false;
            d.click_label("long.txt");
            d.run_until("the diff", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("changed"))
            });
            d.settle_until_still();
            wheel(&mut d, over, vec2(0.0, -2400.0));
            let at = d
                .app
                .inspector_state
                .diff_selection
                .file_spot()
                .expect("the diff's line at the top");
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle_until_still();
            assert!(d.app.diff_file_mode);
            let editing = d.app.editors["long.txt"]
                .spot()
                .expect("the editor's scroll");
            assert_eq!(
                editing.line, at.line,
                "{editing:?} against the diff's {at:?}"
            );
            wheel(&mut d, over, vec2(0.0, 900.0));
            let left = d.app.editors["long.txt"]
                .spot()
                .expect("the editor's scroll");
            assert!(left.line < at.line, "{left:?}");
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle_until_still();
            assert!(!d.app.diff_file_mode);
            let back = d
                .app
                .inspector_state
                .diff_selection
                .file_spot()
                .expect("the diff's line at the top");
            assert_eq!(
                back.line, left.line,
                "{back:?} against the editor's {left:?}"
            );
        }
    );
}

/// A repository whose `README.md`, `notes.txt` and `logo.png` are committed as symbolic links to
/// files inside it (`a.md`, `a.txt`, `brand/logo.png`), as git stores them (mode `120000`).
#[cfg(unix)]
fn linked_files_repo(area: &Path) -> PathBuf {
    let repo = image_repo(area);
    fs::create_dir_all(repo.join("brand")).unwrap();
    fs::write(repo.join("a.md"), "# Alpha Notes\n").unwrap();
    fs::write(repo.join("a.txt"), "alpha text\n").unwrap();
    fs::write(repo.join("b.md"), "# Bee Notes\n").unwrap();
    fs::write(repo.join("brand/logo.png"), png((4, 2), [40, 120, 220])).unwrap();
    fs::write(repo.join("brand/other.png"), png((8, 4), [10, 200, 10])).unwrap();
    std::os::unix::fs::symlink("a.md", repo.join("README.md")).unwrap();
    std::os::unix::fs::symlink("a.txt", repo.join("notes.txt")).unwrap();
    std::os::unix::fs::symlink("brand/logo.png", repo.join("logo.png")).unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "links"]);
    canonical_path(&repo).unwrap()
}

/// `name` of the working tree made a symbolic link to `target`.
#[cfg(unix)]
fn relink(repo: &Path, name: &str, target: &Path) {
    fs::remove_file(repo.join(name)).unwrap();
    std::os::unix::fs::symlink(target, repo.join(name)).unwrap();
}

/// The image diff of the working tree's `path`, once read: what its new side shows.
#[cfg(unix)]
fn working_image_diff(d: &mut Driver, path: &str, marker: &str) -> Option<usize> {
    d.app.diff_file_mode = false;
    open_unstaged_diff(d, path, marker);
    d.run_until("the image diff read", |app| {
        app.image_diff_state.current_key.is_some() && !app.image_diff_state.is_loading()
    });
    image_widths(&d.app).1
}

/// A tracked `README.md` made a symbolic link to `/dev/zero` (counter-review of the merge of
/// phases 7–9 of the review 2026-11-25, High): its size is 0, so the size check passed, and the
/// File (Edit) view of its diff read it on the UI thread until memory ran out; the image diff of
/// a `logo.png` linked the same way read it on its thread. Both now answer at once, the file view
/// with a sentence. The child's address space is limited, so a read that never ends aborts it
/// instead of filling the machine's memory.
#[cfg(target_os = "linux")]
#[test]
fn e2e_a_diffs_file_view_refuses_a_file_linked_to_a_device() {
    run_isolated!(
        "e2e_a_diffs_file_view_refuses_a_file_linked_to_a_device",
        |area| {
            // 3 GiB: the read stops at 2 GiB of zeros, not the machine's memory.
            let limit = libc::rlimit {
                rlim_cur: 3 << 30,
                rlim_max: 3 << 30,
            };
            // SAFETY: a valid `rlimit` for this process.
            assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_AS, &limit) }, 0);
            let repo = linked_files_repo(area);
            let zero = Path::new("/dev/zero");
            relink(&repo, "README.md", zero);
            relink(&repo, "logo.png", zero);
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "README.md", "/dev/zero");
            let started = std::time::Instant::now();
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle();
            assert!(d.app.diff_file_mode);
            assert!(!d.app.editors.contains_key("README.md"));
            let error = d
                .app
                .editor_open_error
                .clone()
                .map(|(_, error)| error)
                .expect("the file view says why it shows nothing");
            assert!(error.contains("out of the repository"), "{error}");
            assert!(d.has(&error), "{:?}", d.visible_labels());
            assert!(
                started.elapsed() < std::time::Duration::from_secs(20),
                "{:?}",
                started.elapsed()
            );
            assert_eq!(working_image_diff(&mut d, "logo.png", "/dev/zero"), None);
        }
    );
}

/// Files of the working tree that are symbolic links out of the repository are not shown by the
/// File (Edit) view of their diff, by the file view, nor by the image diff, and an editor is
/// never saved through a link that leads out since it was opened; links to files inside are
/// read, as the Markdown preview reads them (Matteo's choice in phase 9 of the review
/// 2026-11-25).
#[cfg(unix)]
#[test]
fn e2e_files_linked_out_of_the_repository_are_not_shown_by_a_diff_or_the_file_view() {
    run_isolated!(
        "e2e_files_linked_out_of_the_repository_are_not_shown_by_a_diff_or_the_file_view",
        |area| {
            let outside = area.join("outside");
            fs::create_dir_all(&outside).unwrap();
            fs::write(outside.join("secret.md"), "# Private Notes\n").unwrap();
            fs::write(outside.join("secret.txt"), "private text\n").unwrap();
            fs::write(outside.join("private.png"), png((6, 3), [200, 10, 10])).unwrap();
            let repo = linked_files_repo(area);
            relink(&repo, "README.md", &outside.join("secret.md"));
            relink(&repo, "notes.txt", Path::new("../outside/secret.txt"));
            relink(&repo, "logo.png", &outside.join("private.png"));
            let mut d = Driver::open(&repo);

            // The File (Edit) view of the diff.
            open_unstaged_diff(&mut d, "README.md", "secret.md");
            d.click_label(&crate::toolbar::edit_file_label());
            d.settle();
            assert!(d.app.diff_file_mode);
            assert!(!d.app.editors.contains_key("README.md"));
            assert!(
                d.app
                    .editor_open_error
                    .as_ref()
                    .is_some_and(|(_, error)| error.contains("out of the repository")),
                "{:?}",
                d.app.editor_open_error
            );
            assert!(!d.has("Private Notes"));

            // The image diff.
            assert_eq!(working_image_diff(&mut d, "logo.png", "private.png"), None);

            // The file view of a file that is not Markdown.
            d.app.open_editor_file("notes.txt".into());
            d.settle();
            let shown = d.app.editor_file_content.clone().unwrap_or_default();
            assert!(!shown.contains("private text"), "{shown}");
            assert!(shown.contains("out of the repository"), "{shown}");

            // Links to files inside are read.
            relink(&repo, "README.md", Path::new("b.md"));
            relink(&repo, "logo.png", Path::new("brand/other.png"));
            relink(&repo, "notes.txt", Path::new("a.txt"));
            d.app.editor_open_error = None;
            open_unstaged_diff(&mut d, "README.md", "b.md");
            d.app.diff_file_mode = true;
            d.settle();
            assert_eq!(
                d.app.editors.get("README.md").map(|e| e.text.as_str()),
                Some("# Bee Notes\n"),
                "{:?}",
                d.app.editor_open_error
            );
            assert_eq!(working_image_diff(&mut d, "logo.png", "other.png"), Some(8));
            d.app.open_editor_file("notes.txt".into());
            d.settle();
            assert_eq!(d.app.editor_file_content.as_deref(), Some("alpha text\n"));

            // The editor open on the link inside is not saved through the link once it leads
            // out: the file outside keeps its text.
            relink(&repo, "README.md", &outside.join("secret.md"));
            d.app.editors.get_mut("README.md").unwrap().text = "# Overwritten\n".into();
            d.app.write_editor_file("README.md");
            assert_eq!(
                fs::read_to_string(outside.join("secret.md")).unwrap(),
                "# Private Notes\n"
            );
            assert!(
                status_text(&d.app).contains("out of the repository"),
                "{:?}",
                status_text(&d.app)
            );
            // Nor through a link to a file that is not there: Windows reads its `..` by text.
            relink(&repo, "README.md", Path::new("gone/../../outside/new.md"));
            d.app.write_editor_file("README.md");
            assert!(!outside.join("new.md").exists());
            assert!(
                status_text(&d.app).contains("not saved"),
                "{:?}",
                status_text(&d.app)
            );
        }
    );
}

/// After an interactive cherry-pick the graph selects the commits it made, not those it
/// picked, and the status says how many and onto which branch (interface review 0.33, F3).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn pick_cherry_pick__e2e_the_commits_made_are_selected_and_counted() {
    run_isolated!(
        "pick_cherry_pick__e2e_the_commits_made_are_selected_and_counted",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-qb", "topic", "HEAD~1"]);
            fs::write(repo.join("one.txt"), "one\n").unwrap();
            git(&repo, &["add", "one.txt"]);
            git(&repo, &["commit", "-qm", "topic one"]);
            fs::write(repo.join("two.txt"), "two\n").unwrap();
            git(&repo, &["add", "two.txt"]);
            git(&repo, &["commit", "-qm", "topic two"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["stash", "pop", "-q"]);
            let picked: HashSet<String> = ["topic", "topic~1"]
                .iter()
                .map(|rev| git_stdout(&repo, &["rev-parse", rev]).trim().to_string())
                .collect();
            let mut d = Driver::open(&repo);
            d.app.selected_hashes = picked.clone();
            d.context_click_label("topic two");
            d.click_label("\u{E830} Cherry-Pick 2 commit(s)...");
            d.target("Start Cherry-Pick").expect("the editor is shown");
            d.click_label("Start Cherry-Pick");
            d.run_until("the cherry-pick to finish", |app| {
                app.rebase_editor.is_none()
                    && !app.git_action_running()
                    && app.local_jobs_pending == 0
            });
            d.settle();

            let made: HashSet<String> = ["main", "main~1"]
                .iter()
                .map(|rev| git_stdout(&repo, &["rev-parse", rev]).trim().to_string())
                .collect();
            assert_eq!(
                git_stdout(&repo, &["log", "--format=%s", "-2", "main"]).trim(),
                "topic two\ntopic one"
            );
            assert_eq!(
                d.app.selected_hashes, made,
                "the new commits, not {picked:?}"
            );
            assert_eq!(status_text(&d.app), "Cherry-picked 2 commits onto main.");
        },
    );
}

/// The targeted review of 0.33, I4: with `*.fbx filter=lfs` in `game/.gitattributes` only, the
/// *Git LFS* submenu of `game/assets/hero.fbx` in Changes offers *Lock LFS File*, as git's
/// attributes say, and no *Track '*.fbx'* for a file LFS tracks already. A file no attribute
/// tracks has no lock entry. Needs `git-lfs` (a stand-in on Unix: only its presence is read).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn lfs_lock__a_file_a_folders_gitattributes_tracks_can_be_locked_from_changes() {
    run_isolated!(
        "lfs_lock__a_file_a_folders_gitattributes_tracks_can_be_locked_from_changes",
        |area| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let bin = area.join("lfs-bin");
                fs::create_dir_all(&bin).unwrap();
                let stub = bin.join("git-lfs");
                fs::write(&stub, "#!/bin/sh\nexit 0\n").unwrap();
                fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).unwrap();
                let path = format!(
                    "{}:{}",
                    bin.display(),
                    std::env::var("PATH").unwrap_or_default()
                );
                // SAFETY: the child test process, before the app and its threads start.
                unsafe { std::env::set_var("PATH", &path) };
            }
            if !ctrlgit_core::ops::is_lfs_installed() {
                return;
            }
            let shows =
                |d: &Driver, label: &str| d.visible_labels().iter().any(|l| l.contains(label));
            let repo = fixture_repo(area);
            fs::create_dir_all(repo.join("game/assets")).unwrap();
            fs::write(
                repo.join("game/.gitattributes"),
                "*.fbx filter=lfs diff=lfs merge=lfs -text\n",
            )
            .unwrap();
            fs::write(repo.join("game/assets/hero.fbx"), "v1\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "lfs in a folder"]);
            fs::write(repo.join("game/assets/hero.fbx"), "v2\n").unwrap();
            fs::write(repo.join("a.txt"), "changed\n").unwrap();
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("hero.fbx modified", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working
                        .unstaged
                        .iter()
                        .any(|f| f.path == "game/assets/hero.fbx")
                })
            });
            d.settle();
            d.context_click_label("hero.fbx");
            d.click_label(crate::labels::GIT_LFS_SUBMENU);
            d.settle();
            assert!(
                shows(&d, crate::labels::MANAGE_LFS_LOCKS),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                shows(&d, crate::labels::LOCK_LFS_FILE),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                !shows(&d, "Track '*.fbx' with Git LFS"),
                "LFS tracks it already"
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();

            // A file no attribute tracks.
            d.context_click_label("a.txt");
            d.click_label(crate::labels::GIT_LFS_SUBMENU);
            d.settle();
            assert!(
                shows(&d, crate::labels::MANAGE_LFS_LOCKS),
                "{:?}",
                d.visible_labels()
            );
            assert!(!shows(&d, crate::labels::LOCK_LFS_FILE));
            assert!(shows(&d, "Track '*.txt' with Git LFS"));
        }
    );
}

/// A repository whose `topic` has two commits, the first in conflict with `main`, with the
/// cherry-pick of both started in the window and stopped at the first.
fn stopped_cherry_pick_of_two(area: &Path) -> (PathBuf, Driver) {
    let repo = fixture_repo(area);
    git(&repo, &["stash", "-q"]);
    git(&repo, &["checkout", "-qb", "topic", "HEAD~1"]);
    fs::write(repo.join("a.txt"), "one\ntopic\n").unwrap();
    git(&repo, &["commit", "-qam", "topic clash"]);
    fs::write(repo.join("two.txt"), "two\n").unwrap();
    git(&repo, &["add", "two.txt"]);
    git(&repo, &["commit", "-qm", "topic two"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["stash", "pop", "-q"]);
    let mut d = Driver::open(&repo);
    d.app.selected_hashes = ["topic", "topic~1"]
        .iter()
        .map(|rev| git_stdout(&repo, &["rev-parse", rev]).trim().to_string())
        .collect();
    d.context_click_label("topic two");
    d.click_label("\u{E830} Cherry-Pick 2 commit(s)...");
    d.target("Start Cherry-Pick").expect("the editor is shown");
    d.click_label("Start Cherry-Pick");
    d.run_until("the cherry-pick to stop", |app| {
        app.rebase_editor.is_none()
            && jobs_and_their_refresh_done(app)
            && app
                .repo_state
                .as_ref()
                .is_some_and(|repo| repo.operation.is_some() && !repo.working.conflicts.is_empty())
    });
    d.settle();
    d.key(Key::Escape, Modifiers::NONE);
    d.settle();
    (repo, d)
}

/// A cherry-pick that stops and is continued to its end selects the commits made and says how
/// many, as one that never stopped (the targeted review of 0.33, minor 26).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn pick_cherry_pick__e2e_one_continued_after_a_conflict_selects_and_counts_the_commits_made() {
    run_isolated!(
        "pick_cherry_pick__e2e_one_continued_after_a_conflict_selects_and_counts_the_commits_made",
        |area| {
            let (repo, mut d) = stopped_cherry_pick_of_two(area);
            fs::write(repo.join("a.txt"), "both\n").unwrap();
            git(&repo, &["add", "a.txt"]);
            d.app.refresh_state();
            d.run_until("the conflict to be resolved", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.is_empty())
            });
            d.settle();
            d.click_label("Continue Cherry-pick");
            d.run_until("the cherry-pick to finish", |app| {
                !app.git_action_running()
                    && jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            d.settle();
            let made: HashSet<String> = ["main", "main~1"]
                .iter()
                .map(|rev| git_stdout(&repo, &["rev-parse", rev]).trim().to_string())
                .collect();
            assert_eq!(status_text(&d.app), "Cherry-picked 2 commits onto main.");
            assert_eq!(d.app.selected_hashes, made);
        },
    );
}

/// The same when the commit it stopped at is skipped: the other one is selected and counted;
/// and nothing when it is aborted.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn pick_cherry_pick__e2e_one_that_skips_a_commit_selects_and_counts_the_others() {
    run_isolated!(
        "pick_cherry_pick__e2e_one_that_skips_a_commit_selects_and_counts_the_others",
        |area| {
            let (repo, mut d) = stopped_cherry_pick_of_two(area);
            let clash = git_stdout(&repo, &["rev-parse", "--short", "topic~1"]);
            d.click_label(&format!("Skip commit {}", clash.trim()));
            d.settle();
            d.click_label("Skip commit");
            d.run_until("the cherry-pick to finish", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            d.settle();
            let made = git_stdout(&repo, &["rev-parse", "main"]).trim().to_string();
            assert_eq!(
                status_text(&d.app),
                format!(
                    "Skipped commit {}. Cherry-picked 1 commit onto main.",
                    clash.trim()
                )
            );
            assert_eq!(d.app.selected_hashes, HashSet::from([made]));
        },
    );
}

/// D27 (M1, plan 0.34 phase 2): a cherry-pick of the graph is a `git rebase -i HEAD`, and its
/// stop on a conflict is called a cherry-pick: the bar, the panel, its buttons and the question
/// of Abort, which puts the branch back.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn pick_cherry_pick__e2e_a_stop_on_a_conflict_is_called_a_cherry_pick() {
    run_isolated!(
        "pick_cherry_pick__e2e_a_stop_on_a_conflict_is_called_a_cherry_pick",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["stash", "-q"]);
            git(&repo, &["checkout", "-qb", "topic", "HEAD~1"]);
            fs::write(repo.join("a.txt"), "one\ntopic\n").unwrap();
            git(&repo, &["commit", "-qam", "topic clash"]);
            git(&repo, &["checkout", "-q", "main"]);
            git(&repo, &["stash", "pop", "-q"]);
            let main_before = git_stdout(&repo, &["rev-parse", "main"]).trim().to_string();
            let picked = git_stdout(&repo, &["rev-parse", "topic"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.app.selected_hashes = [picked.clone()].into_iter().collect();
            d.context_click_label("topic clash");
            d.click_label("\u{E830} Cherry-Pick 1 commit(s)...");
            d.target("Start Cherry-Pick").expect("the editor is shown");
            d.click_label("Start Cherry-Pick");
            d.run_until("the cherry-pick to stop", |app| {
                app.rebase_editor.is_none()
                    && !app.git_action_running()
                    && app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.operation.is_some())
            });
            d.run_until("the repository read", jobs_and_their_refresh_done);
            d.settle();
            assert!(has_unmerged_files(&repo), "git stopped at the conflict");
            let short = &picked[..7];
            assert!(d.has("Cherry-pick in progress"), "{:?}", d.visible_labels());
            // The branch stays the rebase's `source`, as the drop menu and the merge tool read it.
            assert_eq!(
                d.app
                    .repo_state
                    .as_ref()
                    .and_then(|r| r.operation_detail.as_ref())
                    .map(|detail| detail.source.as_str()),
                Some("main")
            );
            assert!(!d.has("Rebase in progress"), "{:?}", d.visible_labels());

            // The panel, the merge tool closed.
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.has("Cherry-pick Conflicts"), "{:?}", d.visible_labels());
            assert!(
                d.has(&format!("Picking commit {short} onto main")),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("Continue Cherry-pick"), "{:?}", d.visible_labels());
            for rebase in ["Rebase Conflicts", "Continue Rebase", "Abort Rebase"] {
                assert!(!d.has(rebase), "{rebase}: {:?}", d.visible_labels());
            }

            // Abort asks about the cherry-pick, and puts the branch back.
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::AbortOperation,
            );
            d.settle();
            assert!(d.has("Abort Cherry-pick"), "{:?}", d.visible_labels());
            d.click_label("Abort cherry-pick");
            d.run_until("the abort", |app| {
                app.local_jobs_pending == 0
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.operation.is_none())
            });
            assert_eq!(status_text(&d.app), "cherry-pick aborted");
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "main"]).trim(),
                main_before
            );
        },
    );
}

/// Edited (`NEW` typed in a.txt), then another file shown and a.txt again: by clicks, or with
/// `keys`, Alt+↓ and Alt+↑ (review of the 0.34, I4).
fn edited_then_back(area: &Path, keys: bool) -> (PathBuf, Driver) {
    let repo = fixture_repo(area);
    fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").unwrap();
    let mut d = Driver::open(&repo);
    let settled = |d: &mut Driver| {
        d.run_until("the reads", |app| {
            !app.is_refreshing && app.reads_pending == 0 && jobs_and_their_refresh_done(app)
        });
        d.settle();
    };
    d.click_label("a.txt");
    settled(&mut d);
    d.click_label(&crate::toolbar::edit_file_label());
    settled(&mut d);
    d.type_text("NEW");
    assert!(d.app.editors["a.txt"].is_dirty());
    if keys {
        d.key(Key::ArrowDown, Modifiers::ALT);
        settled(&mut d);
        d.key(Key::ArrowUp, Modifiers::ALT);
    } else {
        d.click_label("b.txt");
        settled(&mut d);
        d.click_label("a.txt");
    }
    settled(&mut d);
    assert_eq!(
        d.app
            .inspector_state
            .selected_file
            .as_ref()
            .map(|file| file.path.as_str()),
        Some("a.txt")
    );
    (repo, d)
}

#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
#[test]
fn diff_edit_file__e2e_a_file_come_back_to_takes_the_keyboard_and_ctrl_s_saves() {
    run_isolated!(
        "diff_edit_file__e2e_a_file_come_back_to_takes_the_keyboard_and_ctrl_s_saves",
        |area| {
            let (repo, mut d) = edited_then_back(area, false);
            assert!(
                d.app.editors["a.txt"].has_focus(&d.ctx),
                "the keyboard is back in the editor"
            );
            d.key(Key::S, Modifiers::COMMAND);
            d.run_until("the save", |app| !app.editors["a.txt"].is_dirty());
            assert!(
                fs::read_to_string(repo.join("a.txt"))
                    .unwrap()
                    .contains("NEW")
            );

            // The keyboard taken out of the text (a click on the toolbar): Ctrl+S still saves.
            d.type_text("MORE");
            if let Some(id) = d.ctx.memory(|m| m.focused()) {
                d.ctx.memory_mut(|m| m.surrender_focus(id));
            }
            d.settle();
            assert!(!d.ctx.text_edit_focused());
            d.key(Key::S, Modifiers::COMMAND);
            d.run_until("the save", |app| !app.editors["a.txt"].is_dirty());
            assert!(
                fs::read_to_string(repo.join("a.txt"))
                    .unwrap()
                    .contains("MORE")
            );
        }
    );
}

#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
#[test]
fn diff_edit_file__e2e_typing_on_a_file_come_back_to_never_stages_it() {
    run_isolated!(
        "diff_edit_file__e2e_typing_on_a_file_come_back_to_never_stages_it",
        |area| {
            let (repo, mut d) = edited_then_back(area, true);
            d.type_text("more");
            d.key(Key::Space, Modifiers::NONE);
            d.run_until("the jobs", jobs_and_their_refresh_done);
            d.settle();
            assert!(
                d.app.editors["a.txt"].text.contains("more"),
                "typed in the text: {:?}",
                d.app.editors["a.txt"].text
            );
            assert_eq!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"]).trim(),
                "",
                "nothing staged"
            );

            // Space with the keyboard out of the text: still not the stage of the file.
            if let Some(id) = d.ctx.memory(|m| m.focused()) {
                d.ctx.memory_mut(|m| m.surrender_focus(id));
            }
            d.settle();
            d.key(Key::Space, Modifiers::NONE);
            d.run_until("the jobs", jobs_and_their_refresh_done);
            d.settle();
            assert_eq!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"]).trim(),
                "",
                "nothing staged"
            );
        }
    );
}

/// `topic` from `HEAD~1` with one, x, two, y, three (a file each); `clash` makes "topic two"
/// conflict with `main`.
fn topic_of_five(area: &Path, clash: bool) -> PathBuf {
    let repo = fixture_repo(area);
    git(&repo, &["stash", "-q"]);
    git(&repo, &["checkout", "-qb", "topic", "HEAD~1"]);
    for n in ["one", "x", "two", "y", "three"] {
        fs::write(repo.join(format!("{n}.txt")), n).unwrap();
        if clash && n == "two" {
            fs::write(repo.join("a.txt"), "one\ntopic\n").unwrap();
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", &format!("topic {n}")]);
    }
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["stash", "pop", "-q"]);
    repo
}

/// One, two and three of `topic` selected with clicks and cherry-picked from the menu.
fn pick_three(d: &mut Driver, repo: &Path) {
    super::rewrite::select_rows(
        d,
        repo,
        &[
            ("topic~4", "topic one"),
            ("topic~2", "topic two"),
            ("topic", "topic three"),
        ],
    );
    d.context_click_label("topic three");
    d.click_label("\u{E830} Cherry-Pick 3 commit(s)...");
    d.target("Start Cherry-Pick").expect("the editor is shown");
    d.click_label("Start Cherry-Pick");
}

/// The panel compares the three commits made, from the parent of the oldest to the newest,
/// with their files (and the resolution of a conflict), and one more refresh leaves it so.
fn compares_the_three_made(d: &mut Driver, repo: &Path) {
    let rev = |revision: &str| super::rewrite::rev(repo, revision);
    let made: HashSet<String> = ["main", "main~1", "main~2"]
        .iter()
        .map(|r| rev(r))
        .collect();
    for when in ["at the end", "after one more refresh"] {
        d.settle_until_still();
        assert_eq!(d.app.selected_hashes, made, "{when}");
        let detail = d
            .app
            .multi_commit_detail
            .as_ref()
            .expect("the details of the three");
        assert_eq!(
            (detail.count, detail.base.clone(), detail.target.clone()),
            (3, rev("main~3"), rev("main")),
            "{when}"
        );
        let files: Vec<&str> = detail.files.iter().map(|file| file.path.as_str()).collect();
        assert!(
            ["one.txt", "two.txt", "three.txt"]
                .iter()
                .all(|file| files.contains(file)),
            "{when}: {files:?}"
        );
        d.app.refresh_state();
        d.run_until("a refresh", |app| !app.is_refreshing);
    }
}

/// After a cherry-pick of three commits, straight or stopped by a conflict and continued, the
/// panel compares the commits it made, which are selected, and not those it picked or only the
/// first made (review of the 0.34, I12).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn pick_cherry_pick__e2e_the_panel_compares_the_commits_made() {
    run_isolated!(
        "pick_cherry_pick__e2e_the_panel_compares_the_commits_made",
        |area| {
            let repo = topic_of_five(&area.join("straight"), false);
            let mut d = Driver::open(&repo);
            pick_three(&mut d, &repo);
            d.run_until("the cherry-pick to finish", |app| {
                app.rebase_editor.is_none()
                    && !app.git_action_running()
                    && jobs_and_their_refresh_done(app)
            });
            compares_the_three_made(&mut d, &repo);
            drop(d);

            let repo = topic_of_five(&area.join("stopped"), true);
            let mut d = Driver::open(&repo);
            pick_three(&mut d, &repo);
            d.run_until("the stop", |app| {
                app.rebase_editor.is_none()
                    && jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_some() && !r.working.conflicts.is_empty())
            });
            d.settle();
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            fs::write(repo.join("a.txt"), "both\n").unwrap();
            git(&repo, &["add", "a.txt"]);
            d.app.refresh_state();
            d.run_until("the conflict resolved", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.is_empty())
            });
            d.settle();
            d.click_label("Continue Cherry-pick");
            d.run_until("the cherry-pick to finish", |app| {
                !app.git_action_running()
                    && jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            compares_the_three_made(&mut d, &repo);
        }
    );
}

/// The pencil on for a text file, then an image clicked in the list: the image shows, not
/// *This file is not UTF-8 text.* with no pencil to leave it by (review of the 0.34, minor 9).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn diff_edit_file__e2e_an_image_clicked_after_the_pencil_shows_as_one() {
    run_isolated!(
        "diff_edit_file__e2e_an_image_clicked_after_the_pencil_shows_as_one",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("pic.png"), png((40, 20), [200, 30, 30])).expect("write pic.png");
            fs::write(repo.join("a.txt"), "a text\n").expect("write a.txt");
            let mut d = Driver::open(&repo);
            let settled = |d: &mut Driver| {
                d.run_until("the reads", |app| {
                    !app.is_refreshing && app.reads_pending == 0 && jobs_and_their_refresh_done(app)
                });
                d.settle();
            };
            d.click_label("a.txt");
            settled(&mut d);
            d.click_label(&crate::toolbar::edit_file_label());
            settled(&mut d);
            assert!(d.app.diff_file_mode, "the pencil on");
            d.click_label("pic.png");
            d.run_until("the image", |app| image_widths(app).1 == Some(40));
            d.settle();
            assert!(!d.app.diff_file_mode);
            assert!(
                !d.has("This file is not UTF-8 text."),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

fn has_staged(app: &CtrlGitApp) -> bool {
    jobs_and_their_refresh_done(app)
        && app
            .repo_state
            .as_ref()
            .is_some_and(|repo| !repo.working.staged.is_empty())
}

/// What git has in the index for `path`, as it is.
fn staged_bytes(repo: &Path, path: &str) -> Vec<u8> {
    let shown = std::process::Command::new("git")
        .args(["show", &format!(":{path}")])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(shown.status.success(), "{shown:?}");
    shown.stdout
}

/// A file that is not UTF-8 shows other letters than its own: its hunks and lines are staged and
/// discarded all the same, in its own bytes, read as UTF-8, in the encoding picked for it, and with the
/// whitespace changes hidden.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn changes_stage_lines__e2e_a_file_not_utf8_keeps_its_bytes() {
    run_isolated!(
        "changes_stage_lines__e2e_a_file_not_utf8_keeps_its_bytes",
        |area| {
            let repo = fixture_repo(area);
            let far: String = (0..20).map(|line| format!("line {line}\n")).collect();
            let latin =
                |first: &[u8], last: &[u8]| [first, b"\n", far.as_bytes(), last, b"\n"].concat();
            let file = repo.join("latin.txt");
            fs::write(&file, latin(b"caf\xe9", b"perch\xe9")).unwrap();
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "latin"]);
            let edited = latin(b"caff\xe8", b"per\xf2");
            fs::write(&file, &edited).unwrap();
            let mut d = Driver::open(&repo);
            let stage = "\u{E3D4} Stage Hunk";
            let unstaged = |d: &mut Driver| {
                git(&repo, &["reset", "-q"]);
                d.app.refresh_state();
                d.run_until("the read", jobs_and_their_refresh_done);
            };

            open_unstaged_diff(&mut d, "latin.txt", "+caff");
            assert!(d.app.diff_has_invalid_utf8);
            let first = |d: &Driver, label: &str| {
                let mut buttons = d.widget_matches(label);
                buttons.sort_by(|a, b| a.center.y.total_cmp(&b.center.y));
                buttons[0].center
            };
            let at = first(&d, stage);
            d.click(at);
            d.run_until("the first hunk staged", has_staged);
            assert_eq!(
                staged_bytes(&repo, "latin.txt"),
                latin(b"caff\xe8", b"perch\xe9")
            );

            // Every line selected, in the encoding of the file.
            unstaged(&mut d);
            d.app
                .set_file_encoding("latin.txt", "windows-1252".to_string());
            d.run_until("the letters", |app| {
                let diff = app.inspector_state.diff_content.as_deref();
                diff.is_some_and(|diff| diff.contains("+caff\u{e8}"))
            });
            d.settle();
            let line = d.texts.iter().find(|hit| hit.text.contains("caff\u{e8}"));
            let line = line.expect("the line").rect.center();
            d.click(line);
            d.key(Key::A, Modifiers::COMMAND);
            d.settle();
            d.click_label("Stage (4)");
            d.run_until("the lines staged", has_staged);
            assert_eq!(staged_bytes(&repo, "latin.txt"), edited);

            // Discarded, with the whitespace changes hidden: the hunk shown is mapped to the file's.
            unstaged(&mut d);
            d.app.config.confirm_discard_selected_lines = false;
            d.app.config.diff_ignore_trim_whitespace = true;
            open_unstaged_diff(&mut d, "latin.txt", "+caff\u{e8}");
            let at = first(&d, "Discard Hunk");
            d.click(at);
            let left = latin(b"caf\xe9", b"per\xf2");
            d.run_until("the hunk discarded", |app| {
                jobs_and_their_refresh_done(app) && fs::read(&file).unwrap() == left
            });
        }
    );
}

/// A diff that shows what a program makes of the file (`textconv`) shows no line of the file: the
/// buttons are off and say why.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn changes_stage_lines__e2e_off_with_the_reason_when_the_diff_is_converted() {
    run_isolated!(
        "changes_stage_lines__e2e_off_with_the_reason_when_the_diff_is_converted",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join(".gitattributes"), "*.enc diff=enc\n").unwrap();
            fs::write(repo.join("a.enc"), "one\nsecret\n").unwrap();
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "a"]);
            git(
                &repo,
                &["config", "diff.enc.textconv", "sed s/secret/readable/"],
            );
            fs::write(repo.join("a.enc"), "one\nsecret\nsecret two\n").unwrap();
            // It names a program: opened only once trusted.
            let mut d = Driver::open_trusted(&repo);
            let stage = "\u{E3D4} Stage Hunk";
            open_unstaged_diff(&mut d, "a.enc", "+readable two");
            assert_eq!(d.enabled(stage), Some(false));
            assert_eq!(d.enabled("Discard Hunk"), Some(false));
            let at = d.target(stage).expect("the button, off");
            hover_for_the_tooltip(&mut d, at);
            let labels = d.visible_labels();
            let says = |hit: &str| hit.contains("textconv program makes of it");
            assert!(d.texts.iter().any(|hit| says(&hit.text)), "{labels:?}");
            d.click(at);
            d.key(Key::A, Modifiers::COMMAND);
            d.settle();
            d.run_until("nothing", jobs_and_their_refresh_done);
            assert_eq!(git_stdout(&repo, &["diff", "--cached", "--name-only"]), "");
            assert!(
                !d.has_text_starting_with("Stage ("),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// The file written while the question was open: nothing goes, and the diff is read again.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn changes_discard_lines__e2e_a_file_changed_since_is_refused_and_shown_again() {
    run_isolated!(
        "changes_discard_lines__e2e_a_file_changed_since_is_refused_and_shown_again",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "a"]);
            fs::write(repo.join("a.txt"), "one\nshown\ntwo\n").unwrap();
            let mut d = Driver::open(&repo);
            open_unstaged_diff(&mut d, "a.txt", "+shown");
            d.click_label("Discard Hunk");
            d.settle();
            assert!(d.has("Discard hunk"), "{:?}", d.visible_labels());
            let since = "one\nwritten since\ntwo\n";
            fs::write(repo.join("a.txt"), since).unwrap();
            d.click_label("Discard hunk");
            d.run_until("the diff read again", |app| {
                let diff = app.inspector_state.diff_content.as_deref();
                jobs_and_their_refresh_done(app)
                    && diff.is_some_and(|diff| diff.contains("+written since"))
            });
            assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), since);
        }
    );
}

/// Side by side, a changed line is beside the one it was, below the row of a line added above them: it is
/// staged and discarded where it is seen, not below the next one.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn changes_stage_lines__e2e_side_by_side_a_line_goes_in_its_row() {
    run_isolated!(
        "changes_stage_lines__e2e_side_by_side_a_line_goes_in_its_row",
        |area| {
            let repo = fixture_repo(area);
            let file = repo.join("a.rs");
            fs::write(&file, "fn one() {}\nfn two() {}\n").unwrap();
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "a"]);
            let new = "// a comment, long enough\nfn one(a: u8) {}\nfn two(b: u8) {}\n";
            fs::write(&file, new).unwrap();
            let mut d = Driver::open(&repo);
            d.app.set_diff_mode(DiffMode::SideBySide);
            for discard in [false, true] {
                open_unstaged_diff(&mut d, "a.rs", "+fn one(a");
                d.app.set_diff_mode(DiffMode::SideBySide);
                d.settle();
                let line = text_rect(&d, "fn one(a: u8) {}");
                d.ctrl_click(line.center());
                d.settle();
                assert!(d.has("Stage (2)"), "{:?}", d.visible_labels());
                if discard {
                    d.app.config.confirm_discard_selected_lines = false;
                    d.click_label("Discard (2)");
                    let left = "// a comment, long enough\nfn one() {}\nfn two(b: u8) {}\n";
                    d.run_until("the row discarded", |app| {
                        jobs_and_their_refresh_done(app)
                            && fs::read_to_string(&file).unwrap() == left
                    });
                } else {
                    d.click_label("Stage (2)");
                    d.run_until("the row staged", has_staged);
                    let staged = b"fn one(a: u8) {}\nfn two() {}\n";
                    assert_eq!(staged_bytes(&repo, "a.rs"), staged);
                    git(&repo, &["reset", "-q"]);
                    d.app.refresh_state();
                    d.run_until("the read", jobs_and_their_refresh_done);
                }
            }
        }
    );
}
