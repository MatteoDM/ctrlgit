//! Merge conflicts: the conflicts panel, the editor, the external merge tool.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

#[test]
fn e2e_ctrl_z_in_the_conflict_output_keeps_the_merge() {
    run_isolated!(
        "e2e_ctrl_z_in_the_conflict_output_keeps_the_merge",
        |area| {
            let repo = merge_conflict_repo(area);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            assert!(d.app.inspector_state.conflict_editor.is_some());
            d.click_label("Merge output");
            assert!(d.ctx.text_edit_focused(), "the click focused the output");
            d.type_text("x");
            d.key(Key::Z, Modifiers::COMMAND);
            d.settle();
            d.run_until("no Git job to be left", |app| app.local_jobs_pending == 0);
            assert_eq!(
                git_stdout(&repo, &["rev-parse", "HEAD"]).trim(),
                head,
                "HEAD did not move"
            );
            assert!(
                repo.join(".git/MERGE_HEAD").exists(),
                "the merge is still in progress"
            );
        },
    );
}

#[test]
fn e2e_merge_conflict_is_resolved_and_committed_from_the_conflicts_panel() {
    run_isolated!(
        "e2e_merge_conflict_is_resolved_and_committed_from_the_conflicts_panel",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            // The right panel replaces the working-tree view while the merge is in progress.
            for label in [
                "Merge Conflicts",
                "Merging incoming into main",
                "Conflicted Files (1)",
                "Commit and Merge",
                "Abort Merge",
            ] {
                assert!(d.has(label), "missing `{label}`: {:?}", d.visible_labels());
            }
            assert!(
                !d.has("Continue merge"),
                "the status bar no longer carries the operation buttons"
            );
            assert_eq!(
                d.app.inspector_state.operation_summary, "Merge branch 'incoming'",
                "the summary starts from git's prepared message"
            );

            // Open the file in the merge tool, take B and save.
            d.click_label("C conflict.txt");
            assert!(d.app.inspector_state.conflict_editor.is_some());
            let labels = d.visible_labels();
            assert!(
                labels
                    .iter()
                    .filter(|label| label.starts_with("Commit "))
                    .count()
                    >= 2
                    && d.has("main")
                    && d.has("incoming")
                    && d.widget_matches("Take all of B").len() == 1,
                "each pane names its commit and branch: {labels:?}"
            );
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("the conflict to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            assert!(d.has("Resolved Files (1)"), "{:?}", d.visible_labels());

            d.app.inspector_state.operation_summary = "Merge incoming, keeping its line".into();
            d.app.inspector_state.operation_description = "B's line was kept.".into();
            d.click_label("Commit and Merge");
            d.run_until("the merge commit", |app| {
                !app.git_action_running()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                git_stdout(&repo, &["log", "-1", "--format=%B"]).trim(),
                "Merge incoming, keeping its line\n\nB's line was kept."
            );
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read merged file"),
                "before\nincoming\nafter\n"
            );
            d.settle();
            assert!(
                !d.has("Merge Conflicts"),
                "the panel goes away once the merge is done"
            );
        },
    );
}

#[test]
fn e2e_opening_and_saving_a_conflict_runs_only_git_add() {
    run_isolated!(
        "e2e_opening_and_saving_a_conflict_runs_only_git_add",
        |area| {
            // On Windows a git process can cost a second: clicks on conflicts read in process.
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            let before = last_git_command_id();
            d.click_label("C conflict.txt");
            assert!(d.app.inspector_state.conflict_editor.is_some());
            assert_eq!(
                d.widget_matches("Take all of B").len(),
                1,
                "the editor shows both sides"
            );
            assert_eq!(
                git_commands_since(&repo, before),
                Vec::<String>::new(),
                "opening reads in process"
            );

            d.click_label("Take all of B");
            let before = last_git_command_id();
            d.click_label("Save and mark resolved");
            d.run_until("the refresh after saving", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            let commands = git_commands_since(&repo, before);
            assert_eq!(
                commands.len(),
                1,
                "only staging the file runs git: {commands:?}"
            );
            assert!(commands[0].starts_with("git add"), "{commands:?}");
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read"),
                "before
incoming
after
"
            );
        },
    );
}

#[test]
fn e2e_merge_can_be_aborted_from_the_conflicts_panel() {
    run_isolated!(
        "e2e_merge_can_be_aborted_from_the_conflicts_panel",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            d.click_label("Abort Merge");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::AbortOperationConfirm { .. })
            ));
            d.click_label("Abort merge");
            d.run_until("the merge to be aborted", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "before\ncurrent\nafter\n"
            );
        },
    );
}

/// Left open by M25 (review 2026-11-18, phase 10): a match on the first line of the merge tool's
/// A (or B) is not under the find bar; while the bar is open over them, both start below it.
#[test]
fn e2e_a_match_on_the_first_line_of_a_merge_pane_is_not_under_the_find_bar() {
    run_isolated!(
        "e2e_a_match_on_the_first_line_of_a_merge_pane_is_not_under_the_find_bar",
        |area| {
            let first = format!("{} zebra\n", "a".repeat(40));
            let repo = merge_conflict_repo_with(
                area,
                &format!("{first}base\nafter\n"),
                &format!("{first}current\nafter\n"),
                &format!("{first}incoming\nafter\n"),
            );
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle_until_still();
            // The pointer over A: Ctrl+F searches the zone under it.
            let in_a = d
                .texts
                .iter()
                // A's line alone: the output's text is one galley, with the conflict in it.
                .filter(|t| t.text.contains("zebra") && !t.text.contains('\n'))
                .map(|t| t.rect.center())
                .min_by(|a, b| a.x.total_cmp(&b.x))
                .expect("the first line in A");
            hover(&mut d, in_a);
            d.key(Key::F, Modifiers::CTRL);
            d.type_text("zebra");
            d.settle_until_still();
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| editor.find_open())
            );
            if let Some(problem) = line_under_the_find_bar(&d, "zebra") {
                panic!("{problem}");
            }
        }
    );
}

/// Ctrl+F in the merge tool searches it, not the graph behind it, and Esc takes the search away
/// before the merge tool: it used to close the file.
#[test]
fn e2e_ctrl_f_searches_the_merge_tool_and_esc_closes_the_search_first() {
    run_isolated!(
        "e2e_ctrl_f_searches_the_merge_tool_and_esc_closes_the_search_first",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();

            d.key(Key::F, Modifiers::CTRL);
            d.settle();
            assert!(!d.app.graph_search_open, "the graph behind stays as it was");
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .expect("the merge tool stays open");
            assert!(editor.find_open());

            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .expect("the merge tool stays open");
            assert!(!editor.find_open());

            d.click_label(&crate::keys::Shortcut::Find.hint("Find"));
            d.settle();
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .expect("the merge tool stays open");
            assert!(editor.find_open(), "the toolbar's button opens it too");
        },
    );
}

#[test]
fn e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal() {
    use ctrlgit_core::ai::{AiConfidence, AiResolution};
    run_isolated!(
        "e2e_conflicts_go_to_the_ai_only_after_confirming_and_come_back_as_a_proposal",
        |area| {
            let repo = merge_conflict_repo(area);
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
            let working = fs::read_to_string(repo.join("conflict.txt")).expect("read file");
            // A request that left is held there until `release`, then comes back as an error.
            let (address, release) = held_ai_endpoint();
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
                app.config.ai.model = "llama3".into();
                app.config.ai.endpoint = format!("http://{address}");
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let editor = |d: &Driver| {
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("the merge tool stays open")
                    .clone()
            };

            d.click_label("Auto-resolve with AI");
            d.settle();
            let Some(PromptModal::ResolveWithAi { send, .. }) = &d.app.prompt_modal else {
                panic!("a confirmation")
            };
            assert_eq!(
                (
                    send.path.as_str(),
                    send.asked.as_slice(),
                    send.lines,
                    send.local
                ),
                ("conflict.txt", [1].as_slice(), 2, true)
            );
            let who = format!("Ollama (llama3) at {address}");
            assert_eq!(send.who, who);
            assert!(
                d.visible_labels().iter().any(|label| label.contains(&who)),
                "{:?}",
                d.visible_labels()
            );
            let sent = send.batches[0].user.clone();
            assert!(sent.contains("side A"), "{sent}");
            d.click_label("Show exactly what is sent");
            d.settle();
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.ends_with(" file: conflict.txt")),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                !editor(&d).ai_running(),
                "nothing leaves before the answer to the question"
            );
            d.key(Key::Escape, Modifiers::NONE);
            assert!(d.app.prompt_modal.is_none());
            assert!(!editor(&d).ai_running(), "Cancel sends nothing");

            d.click_label("Auto-resolve with AI");
            d.settle();
            d.click_label("Send to AI");
            d.settle();
            assert!(editor(&d).ai_running());
            assert!(d.has("Asking the AI…"), "{:?}", d.visible_labels());
            assert!(d.has("Cancel request"), "{:?}", d.visible_labels());
            release.store(true, std::sync::atomic::Ordering::SeqCst);
            d.run_until("the refused request to come back", |app| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| !editor.ai_running())
            });
            assert!(
                status_text(&d.app).starts_with("AI resolution failed"),
                "{}",
                status_text(&d.app)
            );
            assert!(d.has("Auto-resolve with AI"), "it can be asked again");

            let answer = |confidence| AiResolution {
                number: 1,
                text: Some("current incoming\n".into()),
                summary: "Kept the new line".into(),
                confidence,
            };
            let send_answer = |d: &mut Driver, id: u64, confidence| {
                let _ = d
                    .app
                    .inspector_state
                    .conflict_editor
                    .as_mut()
                    .expect("open")
                    .ai_asked(id, 1);
                d.app
                    .ai_conflicts_tx
                    .send((
                        d.app.repo_root.clone(),
                        "conflict.txt".into(),
                        id,
                        Ok(vec![answer(confidence)]),
                    ))
                    .expect("send");
                d.settle();
            };
            send_answer(&mut d, 100, AiConfidence::Medium);
            assert_eq!(editor(&d).proposal, "before\ncurrent incoming\nafter\n");
            for label in [
                "Medium confidence",
                "Kept the new line",
                "Accept",
                "Discard",
                "Ask again…",
                "Reset",
                "Next to review",
            ] {
                assert!(d.has(label), "`{label}`: {:?}", d.visible_labels());
            }
            assert!(editor(&d).can_save(), "it counts as resolved by hand");
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                working,
                "nothing was saved"
            );
            assert_eq!(
                git_stdout(&repo, &["ls-files", "--unmerged"])
                    .lines()
                    .count(),
                3,
                "nothing was staged"
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), head);

            // Asking again goes through the confirmation too, with what the user wrote.
            d.click_label("Ask again…");
            d.settle();
            d.app
                .inspector_state
                .conflict_editor
                .as_mut()
                .expect("open")
                .set_ai_hint_for_test("Keep the old line");
            d.settle();
            d.click_label("Ask");
            d.settle();
            let Some(PromptModal::ResolveWithAi { send, .. }) = &d.app.prompt_modal else {
                panic!("a confirmation")
            };
            assert!(send.system.contains("Keep the old line"), "{}", send.system);
            assert!(
                send.batches[0]
                    .user
                    .contains("your previous answer\ncurrent incoming\n"),
                "{}",
                send.batches[0].user
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(
                editor(&d).proposal,
                "before\ncurrent incoming\nafter\n",
                "Cancel changes nothing"
            );

            d.click_label("Reset");
            d.settle();
            assert!(
                editor(&d).proposal.contains("<<<<<<< A"),
                "{}",
                editor(&d).proposal
            );
            assert!(!d.has("Kept the new line"));

            // An answer that comes after Cancel, or for another request, goes nowhere.
            let open = editor(&d).proposal;
            let _ = d
                .app
                .inspector_state
                .conflict_editor
                .as_mut()
                .expect("open")
                .ai_asked(101, 1);
            d.settle();
            d.click_label("Cancel request");
            d.settle();
            assert_eq!(status_text(&d.app), "The request to the AI was cancelled");
            d.app
                .ai_conflicts_tx
                .send((
                    d.app.repo_root.clone(),
                    "conflict.txt".into(),
                    101,
                    Ok(vec![answer(AiConfidence::High)]),
                ))
                .expect("send");
            d.settle();
            assert_eq!(editor(&d).proposal, open, "a cancelled request has no say");
            let _ = d
                .app
                .inspector_state
                .conflict_editor
                .as_mut()
                .expect("open")
                .ai_asked(102, 1);
            d.app
                .ai_conflicts_tx
                .send((
                    d.app.repo_root.clone(),
                    "conflict.txt".into(),
                    101,
                    Ok(vec![answer(AiConfidence::High)]),
                ))
                .expect("send");
            d.settle();
            assert_eq!(editor(&d).proposal, open, "nor does it answer the next one");
            d.click_label("Cancel request");
            d.settle();

            // An answer of low confidence nobody looked at stops the save once.
            send_answer(&mut d, 103, AiConfidence::Low);
            d.click_label("Save and mark resolved");
            d.settle();
            assert!(matches!(
                &d.app.prompt_modal,
                Some(PromptModal::SaveLowConfidence {
                    answers: 1,
                    doubt: None,
                    ..
                })
            ));
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                working,
                "nothing was saved yet"
            );
            d.click_label("Keep reviewing");
            d.settle();
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                working,
                "keeps reviewing"
            );
            d.click_label("Save and mark resolved");
            d.settle();
            d.click_label("Save anyway");
            d.run_until("the file to be staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|state| state.working.conflicts.is_empty())
            });
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "before\ncurrent incoming\nafter\n"
            );
            assert_eq!(
                git_stdout(&repo, &["ls-files", "--unmerged"])
                    .lines()
                    .count(),
                0
            );
        },
    );
}

#[test]
fn e2e_conflict_instructions_of_the_settings_reach_the_ai_for_their_repository() {
    run_isolated!(
        "e2e_conflict_instructions_of_the_settings_reach_the_ai_for_their_repository",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
                app.config.ai.model = "stub".into();
                app.config.ai.endpoint = "http://127.0.0.1:9".into();
                app.config.ai.conflict_instructions = "Rule for all.".into();
                let root = app.repo_root.clone();
                app.config
                    .ai_repository_instructions
                    .insert(root, "Rule for this one.".into());
                app.config
                    .ai_repository_instructions
                    .insert("/another/repository".into(), "Rule for another.".into());
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            d.click_label("Auto-resolve with AI");
            d.settle();
            let Some(PromptModal::ResolveWithAi { send, .. }) = &d.app.prompt_modal else {
                panic!("a confirmation")
            };
            assert!(
                send.system.contains("Rule for all.") && send.system.contains("Rule for this one."),
                "{}",
                send.system
            );
            assert!(
                !send.system.contains("Rule for another."),
                "{}",
                send.system
            );
        },
    );
}

#[test]
fn e2e_the_output_of_the_merge_tool_completes_the_words_of_the_file() {
    run_isolated!(
        "e2e_the_output_of_the_merge_tool_completes_the_words_of_the_file",
        |area| {
            let repo = merge_conflict_repo_with(
                area,
                "alpha_value\nalpha_other\nbase\n",
                "alpha_value\nalpha_other\ncurrent\n",
                "alpha_value\nalpha_other\nincoming\n",
            );
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.click_label("Merge output");
            assert!(d.ctx.text_edit_focused(), "the click focused the output");
            let text = |d: &Driver| {
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("the merge tool stays open")
                    .proposal
                    .clone()
            };

            let list = "↑↓ choose · Enter/Tab insert · Esc close";
            d.type_text("a");
            assert!(!d.has(list), "not from a single letter");
            d.type_text("l");
            assert!(d.has(list), "{:?}", d.visible_labels());

            d.key(Key::Escape, Modifiers::NONE);
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "Esc closes the list before the merge tool"
            );
            assert!(!d.has(list));
            assert!(d.ctx.text_edit_focused(), "the caret stays in the output");

            d.type_text("p");
            assert!(d.has(list), "the next letter offers the words again");
            d.key(Key::ArrowDown, Modifiers::NONE);
            d.key(Key::Tab, Modifiers::NONE);
            assert!(!d.has(list));
            let inserted = text(&d);
            assert!(inserted.contains("alpha_other"), "{inserted}");
            assert!(
                !inserted.contains("alp\t"),
                "Tab inserted the word, not a tab: {inserted}"
            );
            d.type_text("Z");
            assert!(text(&d).contains("Z"), "the caret stays in the text");

            d.key(Key::Enter, Modifiers::NONE);
            assert!(
                text(&d).contains("Z\n"),
                "with the list closed Enter is a new line"
            );
        },
    );
}

#[test]
fn e2e_a_file_one_side_deleted_keeps_its_base_version() {
    run_isolated!(
        "e2e_a_file_one_side_deleted_keeps_its_base_version",
        |area| {
            let repo = deleted_file_merge_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let base = git_stdout(&repo, &["rev-parse", ":1:conflict.txt"]);

            d.click_label("Keep base version");
            d.settle();
            d.run_until("no Git job to be left", |app| {
                app.local_jobs_pending == 0 && !app.is_refreshing
            });
            d.settle();

            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "base\n"
            );
            assert_eq!(
                git_stdout(&repo, &["rev-parse", ":0:conflict.txt"]),
                base,
                "stage 1 in the index"
            );
            assert_eq!(
                git_stdout(&repo, &["ls-files", "--unmerged"]),
                "",
                "nothing left to resolve"
            );
            assert!(
                d.app.inspector_state.conflict_editor.is_none(),
                "the merge tool closed with the last conflict"
            );
        },
    );
}

#[test]
fn e2e_a_conflict_with_both_sides_offers_no_base_version() {
    run_isolated!(
        "e2e_a_conflict_with_both_sides_offers_no_base_version",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            assert!(d.app.inspector_state.conflict_editor.is_some());
            assert!(!d.has("Keep base version"));
        },
    );
}

#[test]
fn e2e_the_divider_of_the_merge_tool_keeps_its_place_after_a_restart() {
    run_isolated!(
        "e2e_the_divider_of_the_merge_tool_keeps_its_place_after_a_restart",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let before = d.app.config.conflicts_panes_share;
            let from = d.target("Resize the panes").expect("the divider is there");
            d.drag(from, from + egui::vec2(0.0, 80.0));
            let after = d.app.config.conflicts_panes_share;
            assert!(after > before + 0.05, "{before} -> {after}");
            assert_eq!(
                ctrlgit_core::config::load_config().conflicts_panes_share,
                after,
                "saved when let go"
            );
            drop(d);

            let mut d = Driver::open_with_config(&repo, ctrlgit_core::config::load_config());
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            assert_eq!(d.app.config.conflicts_panes_share, after, "after a restart");
            d.click_label("C conflict.txt");
            d.settle();
            let at = d.target("Resize the panes").expect("the divider is there");
            assert!((at.y - from.y - 80.0).abs() < 10.0, "{from:?} -> {at:?}");

            // Time for the click that opened the file not to count as the first of these.
            for _ in 0..30 {
                d.step(Vec::new());
            }
            d.double_click(at);
            d.settle();
            assert_eq!(
                d.app.config.conflicts_panes_share, before,
                "a double click puts it back"
            );
            assert_eq!(
                ctrlgit_core::config::load_config().conflicts_panes_share,
                before
            );
        },
    );
}

#[test]
fn e2e_f7_goes_through_the_conflicts_from_the_output_and_the_find_bar() {
    run_isolated!(
        "e2e_f7_goes_through_the_conflicts_from_the_output_and_the_find_bar",
        |area| {
            let repo = merge_conflict_repo_with(
                area,
                "a\n1\n2\n3\n4\n5\nb\n",
                "a mine\n1\n2\n3\n4\n5\nb mine\n",
                "a theirs\n1\n2\n3\n4\n5\nb theirs\n",
            );
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let active = |d: &Driver| {
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("the merge tool stays open")
                    .active_conflict
            };
            let text = |d: &Driver| {
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("the merge tool stays open")
                    .proposal
                    .clone()
            };
            assert_eq!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .map(|editor| editor.conflict_count()),
                Some(2)
            );
            assert_eq!(active(&d), 0);

            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(active(&d), 1, "with nothing focused");

            d.click_label("Merge output");
            assert!(d.ctx.text_edit_focused(), "the click focused the output");
            let before = text(&d);
            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(active(&d), 0, "F7 goes around the end, from the output");
            d.key(Key::F7, Modifiers::SHIFT);
            assert_eq!(active(&d), 1, "Shift+F7 goes around the start");
            assert_eq!(text(&d), before, "the text stays as it was");
            assert!(d.ctx.text_edit_focused(), "the caret stays in the output");

            d.key(Key::F, Modifiers::CTRL);
            d.settle();
            assert!(d.ctx.text_edit_focused(), "the find bar has the keyboard");
            let before = text(&d);
            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(active(&d), 0, "from the find bar");
            assert_eq!(text(&d), before, "the text stays as it was");

            // What is not the merge tool's keeps the key: the palette on top, the message of the merge.
            d.app
                .command_palette
                .open(PaletteMode::Commands, &repo.to_string_lossy());
            d.settle();
            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(active(&d), 0, "the palette is on top");
            d.app.command_palette.close();
            d.settle();
            d.click_label("Merge branch 'incoming'");
            assert!(d.ctx.text_edit_focused(), "the click focused the message");
            d.key(Key::F7, Modifiers::NONE);
            assert_eq!(active(&d), 0, "the message of the merge has the keyboard");
        },
    );
}

/// `Ctrl+S` is the merge tool's *Save and mark resolved*, from the Output too, and with a
/// conflict still open it says why and writes nothing, as the button's tooltip does (0.34 plan,
/// phase 5: the Keyboard Shortcuts page promised it, and nothing took the key).
#[test]
fn conflict_resolve__ctrl_s_saves_the_output_and_marks_it_resolved() {
    run_isolated!(
        "conflict_resolve__ctrl_s_saves_the_output_and_marks_it_resolved",
        |area| {
            let repo = merge_conflict_repo_with(area, "base\n", "mine\n", "theirs\n");
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let on_disk = fs::read_to_string(repo.join("conflict.txt")).expect("read file");

            // A conflict still open: nothing written, and the status says why.
            d.key(Key::S, Modifiers::COMMAND);
            d.settle();
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|m| m.0.clone())
                .unwrap_or_default();
            assert!(
                status.starts_with("Resolve every conflict first"),
                "{status}"
            );
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                on_disk
            );
            assert!(
                !git_stdout(&repo, &["ls-files", "-u"]).is_empty(),
                "still in conflict"
            );

            // Resolved, but the palette on top, or the rebase editor in the merge tool's place:
            // the key is not the merge tool's.
            d.click_label("Take all of B");
            let unchanged = || {
                assert_eq!(
                    fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                    on_disk
                );
                assert!(!git_stdout(&repo, &["ls-files", "-u"]).is_empty());
            };
            d.key(Key::P, Modifiers::COMMAND | Modifiers::SHIFT);
            d.settle();
            assert!(d.app.command_palette.is_open, "the palette is open");
            d.key(Key::S, Modifiers::COMMAND);
            d.settle();
            unchanged();
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            d.app.rebase_editor = Some(crate::rebase_editor::RebaseEditorState::new(
                crate::rebase_editor::RebaseEditorKind::Onto {
                    branch: "main".to_string(),
                    onto: "feature".to_string(),
                    tip: String::new(),
                    published: false,
                    checkout: false,
                },
                Vec::new(),
                &std::collections::HashSet::new(),
            ));
            d.settle();
            d.key(Key::S, Modifiers::COMMAND);
            d.settle();
            unchanged();
            d.app.rebase_editor = None;
            d.settle();

            // Resolved, from the Output: written and staged.
            d.click_label("Merge output");
            assert!(d.ctx.text_edit_focused(), "the click focused the output");
            d.key(Key::S, Modifiers::COMMAND);
            d.run_until("the conflict to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "theirs\n"
            );
            assert_eq!(git_stdout(&repo, &["ls-files", "-u"]), "");
            assert_eq!(
                git_stdout(&repo, &["diff", "--cached", "--name-only"]).trim(),
                "conflict.txt"
            );
        },
    );
}

#[test]
fn e2e_aborting_closes_the_open_conflict_editor() {
    run_isolated!("e2e_aborting_closes_the_open_conflict_editor", |area| {
        let repo = merge_conflict_repo(area);
        let mut d = Driver::open(&repo);
        d.run_until("the merge to be detected", in_merge_with_conflicts);
        d.settle();

        d.click_label("C conflict.txt");
        assert!(d.app.inspector_state.conflict_editor.is_some());
        d.click_label("Abort");
        assert!(matches!(
            d.app.prompt_modal,
            Some(PromptModal::AbortOperationConfirm { .. })
        ));
        d.click_label("Abort merge");
        d.run_until("the editor to close after the abort", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.operation.is_none())
                && !app.is_refreshing
                && app.inspector_state.conflict_editor.is_none()
                && app.inspector_state.selected_file.is_none()
        });
        d.settle();
        assert!(!d.has("Save and mark resolved"), "{:?}", d.visible_labels());
    });
}

#[test]
fn e2e_aborting_from_a_terminal_closes_the_open_conflict_editor() {
    run_isolated!(
        "e2e_aborting_from_a_terminal_closes_the_open_conflict_editor",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            d.click_label("C conflict.txt");
            assert!(d.app.inspector_state.conflict_editor.is_some());
            git(&repo, &["merge", "--abort"]);
            d.app.refresh_state();
            d.run_until("the editor to close after the refresh", |app| {
                !app.is_refreshing && app.inspector_state.conflict_editor.is_none()
            });
        },
    );
}

#[test]
fn e2e_conflicts_panel_buttons_stay_above_the_status_bar() {
    run_isolated!(
        "e2e_conflicts_panel_buttons_stay_above_the_status_bar",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            let status_bar_top = d
                .texts
                .iter()
                .find(|hit| hit.text.starts_with("Git Console"))
                .map(|hit| hit.clip.min.y)
                .expect("status bar rendered");
            for label in ["Commit and Merge", "Abort Merge"] {
                let center = d.target(label).unwrap_or_else(|| panic!("no {label}"));
                // Action buttons are 32px tall.
                assert!(
                    center.y + 16.0 <= status_bar_top,
                    "{label} ends at {} but the status bar starts at {status_bar_top}",
                    center.y + 16.0
                );
            }
        },
    );
}

#[test]
fn e2e_settings_choose_a_merge_tool_preset() {
    run_isolated!("e2e_settings_choose_a_merge_tool_preset", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.key(Key::Comma, Modifiers::CTRL);
        d.click_label("\u{E30C} Filter settings...");
        d.type_text("merge tool");
        assert!(d.has("External Merge Tool"), "{:?}", d.visible_labels());
        // The label gains a ✓ when the tool is installed, so match its start.
        let preset = d
            .texts
            .iter()
            .find(|hit| hit.text.starts_with("P4Merge") && hit.clip.contains(hit.center))
            .map(|hit| hit.center)
            .expect("P4Merge preset");
        d.click(preset);
        assert_eq!(
            d.app.config.merge_tool_command,
            "p4merge $BASE $LOCAL $REMOTE $MERGED"
        );
    });
}

#[cfg(unix)]
#[test]
fn e2e_external_merge_tool_resolves_the_file_when_it_closes() {
    run_isolated!(
        "e2e_external_merge_tool_resolves_the_file_when_it_closes",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                // A "tool" that keeps the incoming version, like picking B in a real merge tool.
                app.config.merge_tool_command =
                    r#"sh -c 'cp "$1" "$2"' tool $REMOTE $MERGED"#.into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            assert!(
                d.has("Open in sh"),
                "the button names the tool: {:?}",
                d.visible_labels()
            );
            d.click_label("Open in sh");
            d.run_until("the tool to close and the file to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && app.inspector_state.conflict_editor.is_none()
            });
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                "before\nincoming\nafter\n"
            );
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|m| m.0.clone())
                .unwrap_or_default();
            assert!(status.contains("Resolved 'conflict.txt' in sh"), "{status}");
        },
    );
}

/// *View: Show Working Changes* with picks of the merge tool not saved: the merge tool stays
/// with its picks, and the status says how to keep or drop them, as the back keys do (it used to
/// close the merge tool and drop them). With a commit selected it selects the WIP row alone.
#[test]
fn app_show_working_changes__keeps_the_merge_tool_while_its_picks_are_not_saved() {
    run_isolated!(
        "app_show_working_changes__keeps_the_merge_tool_while_its_picks_are_not_saved",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            // A commit selected: the command selects the WIP row alone.
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]).trim().to_string();
            d.app.selected_hashes.clear();
            d.app.selected_hashes.insert(head);
            d.app
                .execute_palette_command(crate::modals::PaletteCommand::ShowWorkingChanges);
            d.settle();
            assert_eq!(
                d.app.selected_hashes.iter().collect::<Vec<_>>(),
                vec!["WORKTREE"]
            );

            d.click_label("C conflict.txt");
            d.click_label("Take all of B");
            let unsaved = |app: &CtrlGitApp| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| editor.has_unsaved_work())
            };
            assert!(unsaved(&d.app));

            // From another tab: the command brings the graph and its merge tool back on screen.
            d.app.active_tab = AppTab::Reflog;
            d.settle();
            d.app
                .execute_palette_command(crate::modals::PaletteCommand::ShowWorkingChanges);
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Graph, "the graph is on screen");
            assert!(unsaved(&d.app), "the merge tool and its picks stay");
            assert_eq!(
                d.app
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .map(|file| file.path.as_str()),
                Some("conflict.txt")
            );
            assert!(
                status_text(&d.app).contains(
                    "Your picks for 'conflict.txt' are not saved: save them, or close the merge tool to drop them"
                ),
                "{}",
                status_text(&d.app)
            );
        }
    );
}

#[test]
fn e2e_leaving_a_repository_with_unsaved_merge_tool_picks_asks_first() {
    run_isolated!(
        "e2e_leaving_a_repository_with_unsaved_merge_tool_picks_asks_first",
        |area| {
            let (first, second) = two_merge_conflict_repos(area);
            let mut d = Driver::open(&first);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.click_label("Take all of B");
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| e.has_unsaved_work())
            );

            // Stay: nothing changes, the picks are still there.
            d.app.open_repository(second.to_string_lossy().into_owned());
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::LeaveConfirm {
                    target: LeaveTarget::OpenRepository(_),
                    ..
                })
            ));
            d.settle();
            assert!(d.has("Leave This Repository?"), "{:?}", d.visible_labels());
            d.click_label("Stay (Esc)");
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(d.app.repo_root, first.to_string_lossy());
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| e.has_unsaved_work())
            );

            // Leave anyway: the second repository opens; the first keeps its conflict on disk.
            d.app.open_repository(second.to_string_lossy().into_owned());
            d.settle();
            d.click_label("Leave anyway");
            d.run_until("the second repository", |app| {
                app.repo_root == second.to_string_lossy() && in_merge_with_conflicts(app)
            });
            d.settle();
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| !e.has_unsaved_work()),
                "the second repository auto-opens its merge tool with no unsaved edits"
            );
            assert!(
                has_unmerged_files(&first),
                "nothing was written to the first repository"
            );

            // Without unsaved work there is nothing to ask.
            d.app.open_repository(first.to_string_lossy().into_owned());
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(d.app.repo_root, first.to_string_lossy());
        },
    );
}

#[test]
fn e2e_a_merge_tool_closed_after_switching_resolves_its_own_repository() {
    run_isolated!(
        "e2e_a_merge_tool_closed_after_switching_resolves_its_own_repository",
        |area| {
            let (first, second) = two_merge_conflict_repos(area);
            let gate = area.join("gate");
            let mut d = Driver::open_with(&first, |app| {
                // Keeps the incoming version once the test lets it close.
                app.config.merge_tool_command = format!(
                    r#"sh -c 'while [ ! -e {} ]; do sleep 0.05; done; cp "$1" "$2"' tool $REMOTE $MERGED"#,
                    gate.to_string_lossy().replace('\\', "/")
                );
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.click_label("Open in sh");
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| e.external_running)
            );

            d.app.open_repository(second.to_string_lossy().into_owned());
            d.run_until("the second repository", |app| {
                app.repo_root == second.to_string_lossy() && in_merge_with_conflicts(app)
            });
            fs::write(&gate, "").expect("let the tool close");
            d.run_until("the tool's result", |app| {
                status_text(app).contains("Resolved 'conflict.txt' in merge")
            });
            assert!(!has_unmerged_files(&first), "resolved where the tool ran");
            assert!(
                has_unmerged_files(&second),
                "the repository on screen is untouched"
            );
        },
    );
}

#[test]
fn e2e_conflict_resolution_auto_opens_counts_commits_and_restarts() {
    run_isolated!(
        "e2e_conflict_resolution_auto_opens_counts_commits_and_restarts",
        |area| {
            let repo = area.join("rebase-multi");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("f1.txt"), "base 1\n").unwrap();
            fs::write(repo.join("f2.txt"), "base 2\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);

            git(&repo, &["checkout", "-q", "-b", "feature"]);
            fs::write(repo.join("f1.txt"), "feature 1\n").unwrap();
            git(&repo, &["commit", "-qam", "feature commit 1"]);
            fs::write(repo.join("f2.txt"), "feature 2\n").unwrap();
            git(&repo, &["commit", "-qam", "feature commit 2"]);

            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("f1.txt"), "main 1\n").unwrap();
            fs::write(repo.join("f2.txt"), "main 2\n").unwrap();
            git(&repo, &["commit", "-qam", "main change"]);
            git(&repo, &["checkout", "-q", "feature"]);

            let rebase = Command::new("git")
                .args(["rebase", "main"])
                .current_dir(&repo)
                .output()
                .unwrap();
            assert!(!rebase.status.success(), "the rebase stops at commit 1");
            let repo = canonical_path(&repo).expect("canonicalize");

            let mut d = Driver::open(&repo);
            d.run_until("the rebase to be detected", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.operation.as_deref() == Some("rebase") && r.operation_detail.is_some()
                })
            });
            d.settle();

            // 1. Conflict editor opens immediately without clicking "Resolve Conflicts (1)".
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "merge tool auto-opened immediately"
            );
            // 2. With `ctrlgit.conflicts.fillWindow` off the left sidebar stays beside it (on,
            // the default, it steps aside: `merge_tool_window.rs`).
            assert!(
                d.app.is_sidebar_visible(),
                "left sidebar stays during conflict resolution"
            );
            // 3. Step counter shows "Commit 1 of 2".
            assert!(
                d.has("Commit 1 of 2"),
                "missing Commit 1 of 2 in {:?}",
                d.visible_labels()
            );

            // Resolve commit 1, then test "Restart Conflicts" before continuing.
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("commit 1 conflict resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            assert!(
                d.app.is_sidebar_visible(),
                "left sidebar returns when merge tool closes"
            );
            assert!(
                d.has("Restart Conflicts") && d.has("Restart conflicts"),
                "restart buttons shown in banner and Resolved Files: {:?}",
                d.visible_labels()
            );

            // Restart conflicts on commit 1 asks first: the resolution would be lost
            // (docs/reviews/CODE_REVIEW_2026-11.md, 5.4). Keeping it changes nothing.
            let resolved = d
                .app
                .repo_state
                .as_ref()
                .map(|r| r.working.clone().staged)
                .unwrap_or_default();
            d.click_label("Restart Conflicts");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::RestartConflictsConfirm { paths: None, .. })
            ));
            d.click_label("Keep resolutions");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty() && r.working.staged == resolved)
            );
            // Confirmed: restores conflict markers and reopens merge tool.
            d.click_label("Restart Conflicts");
            restart_question_read(&mut d);
            d.click_label("Put markers back");
            d.run_until("conflict restored on commit 1", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "merge tool reopened after Restart Conflicts"
            );
            assert!(
                d.app.is_sidebar_visible(),
                "fillWindow off: the sidebar stays"
            );

            // Resolve commit 1 again and continue to commit 2 using the top banner button.
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("commit 1 conflict resolved again", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            d.click_label("Continue Rebase…");
            d.run_until("rebase advances to commit 2", |app| {
                !app.git_action_running()
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .and_then(|r| r.operation_detail.as_ref())
                        .and_then(|det| det.current_step)
                        == Some(2)
            });
            d.settle();

            // Commit 2 auto-opens its merge tool and shows "Commit 2 of 2".
            assert!(d.has("Commit 2 of 2"), "{:?}", d.visible_labels());
            assert!(d.app.inspector_state.conflict_editor.is_some());

            // Simulate closing and reopening the application mid-rebase on commit 2.
            let mut reopened = Driver::open(&repo);
            reopened.run_until("reopened repo detects rebase step 2", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .and_then(|r| r.operation_detail.as_ref())
                        .and_then(|det| det.current_step)
                        == Some(2)
            });
            reopened.settle();
            assert!(reopened.has("Commit 2 of 2"));
            assert!(reopened.app.inspector_state.conflict_editor.is_some());
        },
    );
}

#[test]
fn e2e_files_with_leftover_markers_are_marked_resolved_only_when_confirmed() {
    // docs/reviews/GIT_SEMANTICS_AUDIT.md, 17.
    run_isolated!(
        "e2e_files_with_leftover_markers_are_marked_resolved_only_when_confirmed",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();

            d.click_label("Mark all resolved");
            d.run_until("the question", |app| {
                matches!(
                    app.prompt_modal,
                    Some(PromptModal::MarkResolvedWithMarkers { .. })
                )
            });
            d.settle();
            assert!(
                git_stdout(&repo, &["ls-files", "-u"]).contains("conflict.txt"),
                "nothing staged yet"
            );
            d.click_label("Mark resolved anyway");
            d.run_until("the file to be staged", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.is_empty())
            });
            assert!(
                git_stdout(&repo, &["show", ":conflict.txt"]).contains("<<<<<<<"),
                "staged as it is, like git add"
            );
            // The outcome stays once the refresh lands, not "Repository refreshed".
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.settle();
            assert_eq!(status_text(&d.app), "Marked 1 file(s) as resolved");
        },
    );
}

#[test]
fn e2e_apply_patch_conflict_shows_patch_operation_and_aborts_cleanly() {
    run_isolated!(
        "e2e_apply_patch_conflict_shows_patch_operation_and_aborts_cleanly",
        |area| {
            let repo = area.join("repo");
            fs::create_dir_all(&repo).expect("create repo");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit Patch E2E"]);
            git(
                &repo,
                &["config", "user.email", "patch-e2e@example.invalid"],
            );
            git(&repo, &["config", "commit.gpgsign", "false"]);

            fs::write(
                repo.join("file1.txt"),
                "original line
",
            )
            .unwrap();
            git(&repo, &["add", "file1.txt"]);
            git(&repo, &["commit", "-qm", "initial commit"]);

            fs::write(
                repo.join("file1.txt"),
                "feature line
",
            )
            .unwrap();
            git(&repo, &["commit", "-qam", "feature patch"]);

            let patch_text = Command::new("git")
                .args(["format-patch", "-1", "HEAD", "--stdout"])
                .current_dir(&repo)
                .output()
                .unwrap()
                .stdout;
            let patch_path_str = area.join("test.patch").to_string_lossy().to_string();
            fs::write(&patch_path_str, patch_text).unwrap();

            // Reset to initial commit and introduce conflict
            git(&repo, &["reset", "--hard", "HEAD~1"]);
            fs::write(
                repo.join("file1.txt"),
                "conflicting line
",
            )
            .unwrap();
            git(&repo, &["commit", "-qam", "conflict on main"]);

            // Apply patch via git am --3way to produce conflict state
            let am = Command::new("git")
                .args(["am", "--3way", &patch_path_str])
                .current_dir(&repo)
                .output()
                .unwrap();
            assert!(!am.status.success(), "git am stops at conflict");
            let repo = canonical_path(&repo).expect("canonicalize");

            // Open UI
            let mut d = Driver::open(&repo);
            d.run_until("the am patch operation to be detected", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.operation.as_deref() == Some("am") && r.operation_detail.is_some()
                })
            });
            d.settle();

            // Verify operation is am
            assert_eq!(
                d.app.repo_state.as_ref().and_then(|r| r.operation.clone()),
                Some("am".to_string()),
                "repository operation should be am"
            );

            // Verify UI texts
            assert!(
                d.has("Patch Conflicts (am)"),
                "expected Patch Conflicts heading in inspector: {:?}",
                d.visible_labels()
            );
            assert!(d.has("Abort Patch"), "expected Abort Patch button");

            // Click Abort Patch button
            d.click_label("Abort Patch");
            d.settle();

            // Confirm modal opens
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::AbortOperationConfirm { ref operation, .. }) if operation == "am"
            ));
            d.click_label("Abort patch");
            d.run_until("the am patch operation to abort", |app| {
                !app.git_action_running()
                    && !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            d.settle();

            // Verify am is aborted and repository is clean
            assert_eq!(
                d.app.repo_state.as_ref().and_then(|r| r.operation.clone()),
                None,
                "operation must be None after aborting patch"
            );
            assert!(
                !repo.join(".git/rebase-apply").exists(),
                ".git/rebase-apply must be removed"
            );
        },
    );
}

/// Wherever the window is when a merge stops on a conflict, it ends up in the merge tool with
/// the conflicts panel beside it.
#[test]
fn e2e_a_conflict_from_a_terminal_opens_the_merge_tool_from_any_view() {
    run_isolated!(
        "e2e_a_conflict_from_a_terminal_opens_the_merge_tool_from_any_view",
        |area| {
            type Prepare = fn(&mut CtrlGitApp);
            let views: [(&str, Prepare); 5] = [
                ("the graph", |_| {}),
                ("Compare", |app| app.active_tab = AppTab::Compare),
                ("Reflog", |app| app.active_tab = AppTab::Reflog),
                ("a file", |app| {
                    app.editor_file_path = Some("conflict.txt".to_string())
                }),
                ("no right panel", |app| app.config.show_inspector = false),
            ];
            for (index, (name, prepare)) in views.into_iter().enumerate() {
                let place = area.join(index.to_string());
                fs::create_dir_all(&place).expect("create folder");
                let repo = merge_conflict_repo(&place);
                git(&repo, &["merge", "--abort"]);
                fs::write(
                    repo.join("untracked.txt"),
                    "a change for the driver to wait for\n",
                )
                .expect("write");
                let mut d = Driver::open(&repo);
                d.run_until("the repository to load", |app| !app.is_refreshing);
                prepare(&mut d.app);
                d.settle();
                assert!(
                    !git_output_ok(&repo, &["merge", "incoming"]),
                    "the merge stops at a conflict"
                );
                d.app.refresh_state();
                d.run_until("the merge tool", |app| {
                    app.inspector_state.conflict_editor.is_some()
                });
                d.settle();
                assert_eq!(d.app.active_tab, AppTab::Graph, "from {name}");
                assert!(d.app.config.show_inspector, "from {name}");
                assert!(
                    d.has("Merge Conflicts"),
                    "the conflicts panel, from {name}: {:?}",
                    d.visible_labels()
                );
            }
        },
    );
}

/// The merge tool does not wait for the repository to be read again.
#[test]
fn e2e_a_merge_stopped_on_a_conflict_opens_the_merge_tool_before_any_refresh() {
    run_isolated!(
        "e2e_a_merge_stopped_on_a_conflict_opens_the_merge_tool_before_any_refresh",
        |area| {
            let repo = merge_conflict_repo(area);
            git(&repo, &["merge", "--abort"]);
            fs::write(
                repo.join("untracked.txt"),
                "a change for the driver to wait for\n",
            )
            .expect("write");
            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| !app.is_refreshing);
            d.app
                .git_actions
                .insert(d.app.repo_root.clone(), "Merge".into());
            let merge = git_output_ok(&repo, &["merge", "incoming"]);
            assert!(!merge, "the merge stops at a conflict");
            d.app
                .git_action_tx
                .send((
                    repo.to_string_lossy().into_owned(),
                    "Merge".to_string(),
                    Err("CONFLICT (content): Merge conflict in conflict.txt".to_string()),
                    Some(vec!["conflict.txt".to_string()]),
                ))
                .expect("send the outcome");
            // The repository is read, and not shown, until the file opened.
            let held = stop_view::hold_refreshes(&mut d);
            d.run_until("the merge tool, the repository not read yet", |app| {
                app.inspector_state.conflict_editor.is_some()
            });
            d.app.refresh_rx = held;
            d.run_until("the panel around it", in_merge_with_conflicts);
            d.settle();
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "the refresh leaves it open"
            );
            assert!(d.has("Merge Conflicts"));
        },
    );
}

/// A refresh read before the rebase stopped lists no conflict: landing after the merge tool
/// opened, it must not close it for the next refresh to open it again.
#[test]
fn e2e_a_refresh_read_before_a_rebase_stopped_leaves_the_merge_tool_open() {
    run_isolated!(
        "e2e_a_refresh_read_before_a_rebase_stopped_leaves_the_merge_tool_open",
        |area| {
            let repo = area.join("rebase");
            fs::create_dir_all(&repo).expect("create repository");
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(repo.join("f.txt"), "base\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["checkout", "-q", "-b", "feature"]);
            fs::write(repo.join("f.txt"), "feature\n").unwrap();
            git(&repo, &["commit", "-qam", "feature change"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("f.txt"), "main\n").unwrap();
            git(&repo, &["commit", "-qam", "main change"]);
            git(&repo, &["checkout", "-q", "feature"]);
            fs::write(
                repo.join("untracked.txt"),
                "a change for the driver to wait for\n",
            )
            .unwrap();
            let repo = canonical_path(&repo).expect("canonicalize");

            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| {
                !app.is_refreshing && app.repo_state.is_some()
            });
            d.settle();

            // The refresh in flight when the rebase runs: its answer is held back until after.
            let root = d.app.repo_root.clone();
            let (limit, config) = (d.app.commit_limit, d.app.config.clone());
            let stale =
                ctrlgit_core::repo::refresh_repo_state(&root, limit, None, None, &config, None)
                    .expect("refresh");
            d.app.is_refreshing = true;
            let epoch = d.app.refresh_epoch;

            d.app.queue_local_job("Rebasing onto 'main'", None, |root| {
                rebase(root, "main", None)
                    .map(|_| "Rebased".to_string())
                    .map_err(|e| format!("Rebase failed: {e}"))
            });
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some()
            });

            d.app
                .refresh_tx
                .send((epoch, root, Some(stale), false, Default::default()))
                .expect("send the refresh");
            d.step(Vec::new());
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "the old refresh leaves it open"
            );

            d.run_until("the panel around it", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.operation.as_deref() == Some("rebase"))
            });
            d.settle();
            assert!(
                d.app.inspector_state.conflict_editor.is_some(),
                "the new refresh leaves it open"
            );
            assert!(d.has("Rebase Conflicts"), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn e2e_the_merge_tool_steps_through_the_conflicted_files() {
    run_isolated!(
        "e2e_the_merge_tool_steps_through_the_conflicted_files",
        |area| {
            let repo = two_file_merge_conflict_repo(area);

            let mut d = Driver::open(&repo);
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some()
            });
            d.settle();
            assert!(d.has("file 1 of 2"), "{:?}", d.visible_labels());
            d.click_label(&crate::keys::Shortcut::NextFile.hint("Next conflicted file"));
            d.settle();
            assert_eq!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .map(|e| e.path.as_str()),
                Some("b.txt")
            );
            assert!(d.has("file 2 of 2"), "{:?}", d.visible_labels());
        },
    );
}

#[test]
fn e2e_resolving_a_file_opens_the_next_conflict_even_before_a_refresh() {
    run_isolated!(
        "e2e_resolving_a_file_opens_the_next_conflict_even_before_a_refresh",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some()
            });
            d.settle();
            let open = |app: &CtrlGitApp| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .map(|editor| editor.path.clone())
            };
            assert_eq!(open(&d.app).as_deref(), Some("a.txt"));

            // A list older than the files git stopped at (as before the refresh after the merge
            // lands): the index says what is left, and the next file opens.
            d.app
                .repo_state
                .as_mut()
                .expect("loaded")
                .working
                .conflicts
                .clear();
            fs::write(repo.join("a.txt"), "current\n").unwrap();
            d.app
                .mark_conflicts_resolved(vec!["a.txt".to_string()], false);
            d.run_until("the next conflict", |app| {
                open(app).as_deref() == Some("b.txt")
            });
            d.run_until("the refresh", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.working.conflicts.len() == 1)
            });

            // The list of the last refresh is up to date: what is left comes from it, here
            // nothing, and the merge tool closes.
            fs::write(repo.join("b.txt"), "current\n").unwrap();
            d.app
                .mark_conflicts_resolved(vec!["b.txt".to_string()], false);
            d.run_until("no conflict left", |app| open(app).is_none());
            assert!(!has_unmerged_files(&repo));
        },
    );
}

#[test]
fn e2e_a_merge_that_stops_on_conflicts_is_no_error_in_the_git_console() {
    run_isolated!(
        "e2e_a_merge_that_stops_on_conflicts_is_no_error_in_the_git_console",
        |area| {
            // `dir/b.txt` stays changed in the working tree; the merge doesn't touch it.
            let repo = fixture_repo(area);
            git(&repo, &["checkout", "-q", "-b", "feat"]);
            fs::write(repo.join("a.txt"), "one\nfeat\n").expect("write feat side");
            git(&repo, &["commit", "-qm", "feat side", "--", "a.txt"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("a.txt"), "one\nmain\n").expect("write main side");
            git(&repo, &["commit", "-qm", "main side", "--", "a.txt"]);
            let mut d = Driver::open(&repo);

            d.context_click_label("Local branch feat");
            d.click_label("\u{E280} Merge 'feat' into 'main'");
            d.run_until("the merge to stop on its conflict", |app| {
                !app.git_action_running() && in_merge_with_conflicts(app)
            });
            d.settle();

            let merge = ctrlgit_core::get_git_command_log()
                .into_iter()
                .find(|entry| entry.command == "git merge feat")
                .expect("the merge is logged");
            assert!(
                !merge.success && merge.exit_code == Some(1),
                "git still reports the stop: {merge:?}"
            );
            assert!(
                merge.stopped_on_conflicts() && !merge.needs_attention(),
                "but it is no error: {merge:?}"
            );
            let (_, attention) = ctrlgit_core::get_git_command_log_summary();
            assert_eq!(
                attention, 0,
                "the status bar's console button is not flagged"
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.starts_with("Git Console (") && !label.contains('\u{E4E0}')),
                "{:?}",
                d.visible_labels()
            );
        },
    );
}

/// git refusing a merge because files are still in conflict is said as that, not as a new stop
/// on conflicts; the conflict preview's buttons wait for the operation in progress (review
/// 2026-11-16, M33).
#[test]
fn e2e_a_merge_refused_for_files_in_conflict_is_not_a_new_stop() {
    run_isolated!(
        "e2e_a_merge_refused_for_files_in_conflict_is_not_a_new_stop",
        |area| {
            let repo = merge_conflict_repo(area);
            let d = Driver::open(&repo);
            let said = d.app.conflict_stop_message(
                "error: Merging is not possible because you have unmerged files.\nhint: Fix them up in the work tree, and then use 'git add/rm <file>'",
                Some(&["a.txt".to_string()]),
            );
            assert!(
                said.as_deref()
                    .is_some_and(|m| m.starts_with("Files are still in conflict")),
                "{said:?}"
            );
            let stop = d.app.conflict_stop_message(
                "CONFLICT (content): Merge conflict in a.txt",
                Some(&["a.txt".to_string()]),
            );
            assert!(
                stop.as_deref()
                    .is_some_and(|m| m.starts_with("Stopped on 1 conflicted file"))
            );
        }
    );
}

/// Plan after review 2026-11-25, phase 7 (roadmap "Un messaggio di discard preso per uno stop
/// sui conflitti"): a discard refused for a folder named `conflict-dir/` while a merge has a
/// file in conflict was said "Stopped on 1 conflicted file" (the word "conflict" in its text),
/// and opened the conflict. A discard stops on no conflict: its own words are said.
#[test]
fn e2e_a_discard_error_naming_a_conflict_is_no_conflict_stop() {
    run_isolated!(
        "e2e_a_discard_error_naming_a_conflict_is_no_conflict_stop",
        |area| {
            let repo = merge_conflict_repo(area);
            let nested = repo.join("conflict-dir");
            fs::create_dir_all(&nested).unwrap();
            git(&nested, &["init", "-q", "-b", "main"]);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.app.config.confirm_discard_files = false;
            d.app
                .request_destructive(DestructiveAction::DiscardFiles(vec![
                    "conflict-dir/".into(),
                ]));
            d.run_until("the discard and its refresh", jobs_and_their_refresh_done);
            let status = status_text(&d.app);
            assert!(
                status.starts_with(
                    "Discard failed: 'conflict-dir/' is a Git repository: CtrlGit does not \
                     delete repositories."
                ),
                "{status}"
            );
            assert!(nested.join(".git").is_dir());
        }
    );
}

/// Review 2026-11-18, A4: *Discard All Changes* during a merge ends the merge too (`git reset`
/// removes MERGE_HEAD). The question says so, its button too, and it is asked even with the
/// discard questions turned off in Settings.
#[test]
fn e2e_discard_all_during_a_merge_says_it_ends_the_merge() {
    run_isolated!(
        "e2e_discard_all_during_a_merge_says_it_ends_the_merge",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.app.config.confirm_discard_all = false;

            d.app.execute_palette_command(PaletteCommand::DiscardAll);
            d.settle();
            let Some(PromptModal::DestructiveConfirm { action, .. }) = &d.app.prompt_modal else {
                panic!("asked although the discard questions are off");
            };
            let (question, button) = crate::app::prompt_modal::destructive_question(action);
            assert!(question.contains("end the merge in progress"), "{question}");
            assert_eq!(button, "Discard all and end the merge");
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert!(
                git_output_ok(&repo, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]),
                "Esc changed nothing"
            );

            d.app.execute_palette_command(PaletteCommand::DiscardAll);
            d.settle();
            d.click_label("Discard all and end the merge");
            d.run_until("the discard", |app| {
                app.prompt_modal.is_none()
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.operation.is_none())
            });
            assert!(!git_output_ok(
                &repo,
                &["rev-parse", "-q", "--verify", "MERGE_HEAD"]
            ));
        },
    );
}

/// Review 2026-11-18, B8: the merge tool of one file closing does not tell the merge tool of
/// another file, whose own tool is still open, that it may edit again.
#[test]
fn e2e_a_merge_tool_closing_frees_only_its_own_file() {
    run_isolated!("e2e_a_merge_tool_closing_frees_only_its_own_file", |area| {
        let repo = two_file_merge_conflict_repo(area);
        let mut d = Driver::open(&repo);
        d.run_until("the merge tool", |app| {
            app.inspector_state.conflict_editor.is_some()
        });
        d.settle();
        d.click_label(&crate::keys::Shortcut::NextFile.hint("Next conflicted file"));
        d.settle();
        let editor = d
            .app
            .inspector_state
            .conflict_editor
            .as_mut()
            .expect("the editor");
        assert_eq!(editor.path, "b.txt");
        // b.txt's own tool runs; a.txt's, started before, closes.
        editor.external_running = true;
        let root = d.app.repo_root.clone();
        d.app
            .finish_merge_tool(root, "a.txt".into(), Err("sh exited with 1".into()));
        assert!(
            d.app
                .inspector_state
                .conflict_editor
                .as_ref()
                .is_some_and(|editor| editor.path == "b.txt" && editor.external_running),
            "b.txt's editor still waits for its own tool"
        );
        let root = d.app.repo_root.clone();
        d.app
            .finish_merge_tool(root, "b.txt".into(), Err("sh exited with 1".into()));
        assert!(
            d.app
                .inspector_state
                .conflict_editor
                .as_ref()
                .is_some_and(|editor| !editor.external_running)
        );
    });
}

/// A slow stand-in for Ollama: counts the requests and answers each after `delay`.
fn slow_ollama_stub(delay: Duration) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = asked.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let counter = counter.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().expect("stream"));
                let mut length = 0usize;
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap_or(0);
                    }
                    line.clear();
                }
                let mut body = vec![0; length];
                let _ = reader.read_exact(&mut body);
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                std::thread::sleep(delay);
                let answer = r#"{"response":"not an answer"}"#;
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            });
        }
    });
    (base, asked)
}

/// Review 2026-11-18, M8: AI turned off in Settings while the conflicts of a file go out in
/// several requests stops them: the one under way is let go, and the ones left are never sent.
#[test]
fn e2e_turning_the_ai_off_stops_a_conflict_resolution_under_way() {
    run_isolated!(
        "e2e_turning_the_ai_off_stops_a_conflict_resolution_under_way",
        |area| {
            use std::sync::atomic::Ordering;
            // Three conflicts of some 14 KB each: one request each (20 KB a request).
            let section = |tag: &str, n: usize| -> String {
                (0..200)
                    .map(|l| format!("{tag} {n} line {l:03} {}\n", "x".repeat(24)))
                    .collect()
            };
            let version = |tag: &str| -> String {
                (0..3)
                    .map(|n| format!("separator {n}\n{}", section(tag, n)))
                    .collect::<String>()
                    + "end\n"
            };
            let repo = merge_conflict_repo_with(
                area,
                &version("base"),
                &version("ours"),
                &version("theirs"),
            );
            let (endpoint, asked) = slow_ollama_stub(Duration::from_millis(1500));
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
                app.config.ai.model = "stub-model".into();
                app.config.ai.endpoint = endpoint.clone();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            d.click_label("Auto-resolve with AI");
            d.settle();
            let Some(PromptModal::ResolveWithAi { send, .. }) = &d.app.prompt_modal else {
                panic!("a confirmation: {:?}", d.visible_labels())
            };
            assert!(send.batches.len() >= 3, "{} requests", send.batches.len());
            d.click_label("Send to AI");
            d.run_until("the first request to arrive", |_| {
                asked.load(Ordering::SeqCst) == 1
            });

            d.app.config.ai.enabled = false;
            d.settle();
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| !editor.ai_running()),
                "the merge tool no longer waits"
            );
            let status = d
                .app
                .status_message
                .as_ref()
                .map(|(m, _)| m.clone())
                .unwrap_or_default();
            assert!(status.contains("AI resolution stopped"), "{status}");
            // The first answer comes and goes; nothing more leaves.
            let until = std::time::Instant::now() + Duration::from_millis(3500);
            while std::time::Instant::now() < until {
                d.step(Vec::new());
                std::thread::sleep(Duration::from_millis(50));
            }
            assert_eq!(
                asked.load(Ordering::SeqCst),
                1,
                "no request after the AI was turned off"
            );
        }
    );
}

/// Makes the repository open look like a submodule of a parent (an empty repository), so the
/// back keys would open that parent.
fn fake_parent_of(d: &mut Driver, area: &Path) -> String {
    let parent = area.join("parent-repo");
    fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    let parent = canonical_path(&parent)
        .unwrap()
        .to_string_lossy()
        .to_string();
    d.app.repo_state.as_mut().unwrap().parent_repo = Some(ctrlgit_core::types::RepoInfo {
        root: parent.clone(),
        name: "parent-repo".into(),
    });
    parent
}

fn drop_focus(d: &mut Driver) {
    if let Some(id) = d.ctx.memory(|m| m.focused()) {
        d.ctx.memory_mut(|m| m.surrender_focus(id));
    }
}

/// In a submodule (a parent to go back to), the merge tool open on a conflict: the mouse's back
/// button and Alt+← close the merge tool first, as they close a diff, and go to the parent
/// only from there; with picks not saved they close nothing and say how to keep or drop them
/// (review 2026-11-26, B13: they went straight to the parent, the merge tool open).
#[test]
fn e2e_the_back_keys_close_a_submodules_merge_tool_before_going_to_the_parent() {
    run_isolated!(
        "e2e_the_back_keys_close_a_submodules_merge_tool_before_going_to_the_parent",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            let root = d.app.repo_root.clone();
            fake_parent_of(&mut d, area);
            let back: [&dyn Fn(&mut Driver); 2] = [
                &|d: &mut Driver| {
                    let at = d.viewport.to_pos2() * 0.5;
                    d.click_with(at, PointerButton::Extra1);
                },
                &|d: &mut Driver| d.key(Key::ArrowLeft, Modifiers::ALT),
            ];
            for (which, press) in ["the back button", "Alt+←"].into_iter().zip(back) {
                d.click_label("C conflict.txt");
                assert!(d.app.inspector_state.conflict_editor.is_some(), "{which}");
                d.settle_until_still();
                // Picks not saved: nothing closes, nothing is left.
                d.click_label("Take all of A");
                d.settle();
                drop_focus(&mut d);
                press(&mut d);
                d.settle_until_still();
                assert_eq!(d.app.repo_root, root, "{which}: left with picks not saved");
                assert!(
                    d.app.inspector_state.conflict_editor.is_some(),
                    "{which}: the merge tool with picks not saved stays"
                );
                assert!(
                    status_text(&d.app).contains("are not saved"),
                    "{which}: {}",
                    status_text(&d.app)
                );
                // Nothing picked: it closes, and the repository stays.
                d.app.inspector_state.conflict_editor = None;
                d.app.inspector_state.selected_file = None;
                d.settle();
                d.click_label("C conflict.txt");
                d.settle_until_still();
                drop_focus(&mut d);
                press(&mut d);
                for _ in 0..10 {
                    d.settle();
                }
                d.settle_until_still();
                assert_eq!(
                    d.app.repo_root, root,
                    "{which} left the submodule with its merge tool open"
                );
                assert!(
                    d.app.inspector_state.conflict_editor.is_none(),
                    "{which}: the merge tool closes first"
                );
            }
        }
    );
}

/// Matteo, 2026-12-01: Combine shows only for a conflict whose sides have lines alike, and stood
/// between the conflict arrows and the other buttons, so going from one conflict to the next
/// moved the arrows under the pointer. Combine is on the left of the arrows, which stay put.
#[test]
fn e2e_the_conflict_arrows_keep_their_place_with_and_without_combine() {
    run_isolated!(
        "e2e_the_conflict_arrows_keep_their_place_with_and_without_combine",
        |area| {
            // The first conflict: two functions added in one place, both ending in "}" (Combine).
            // The second: one line each, nothing alike.
            let repo = merge_conflict_repo_with(
                area,
                "first\n\nmid 1\nmid 2\nmid 3\nmid 4\nold\nlast\n",
                "first\n\nfn a() {\n    one();\n}\nmid 1\nmid 2\nmid 3\nmid 4\nmine\nlast\n",
                "first\n\nfn b() {\n    two();\n}\nmid 1\nmid 2\nmid 3\nmid 4\ntheirs\nlast\n",
            );
            // The widths below are the merge tool's own, filling the window as by default.
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some() && !app.is_refreshing
            });
            d.settle();
            let editor = |d: &Driver| {
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .map(|editor| (editor.conflict_count(), editor.active_conflict))
            };
            assert_eq!(editor(&d), Some((2, 0)));
            let previous = &crate::keys::Shortcut::PreviousChange
                .hint("Previous conflict, before the first the last");
            let next =
                &crate::keys::Shortcut::NextChange.hint("Next conflict, after the last the first");
            let rect = |d: &Driver, label: &str| -> Rect {
                match d.widget_matches(label).as_slice() {
                    [only] => only.rect,
                    other => panic!(
                        "{} widgets `{label}`; visible: {:?}",
                        other.len(),
                        d.visible_labels()
                    ),
                }
            };
            let arrows = |d: &Driver| (rect(d, previous), rect(d, next));

            // Wide, the toolbar is one line with Combine; narrower, Combine took it to two
            // lines and its going joined them back: the arrows moved up.
            for size in [VIEWPORT, vec2(1280.0, 820.0), vec2(1100.0, 760.0)] {
                d.viewport = size;
                d.settle_until_still();
                assert_eq!(editor(&d), Some((2, 0)));
                assert!(d.has("Combine"), "{size:?}: {:?}", d.visible_labels());
                let (up, down) = arrows(&d);
                let combine = rect(&d, "Combine");
                assert!(
                    combine.right() <= up.left(),
                    "{size:?}: Combine {combine:?} is on the left of the arrows {up:?}"
                );

                d.click(down.center());
                d.settle_until_still();
                assert_eq!(editor(&d), Some((2, 1)));
                assert!(!d.has("Combine"), "nothing alike in the second conflict");
                assert_eq!(
                    arrows(&d),
                    (up, down),
                    "{size:?}: the arrows without Combine"
                );

                d.click(up.center());
                d.settle_until_still();
                assert_eq!(
                    editor(&d),
                    Some((2, 0)),
                    "{size:?}: the arrow was still under the pointer"
                );
                assert_eq!(
                    arrows(&d),
                    (up, down),
                    "{size:?}: the arrows with Combine again"
                );
            }
            let (up, down) = arrows(&d);
            d.click_label("Combine");
            d.settle_until_still();
            assert!(d.has("\u{E182} Combine"), "{:?}", d.visible_labels());
            assert_eq!(arrows(&d), (up, down), "the arrows with Combine ticked");
        }
    );
}

/// A merge stopped at `count` conflicts (`cNN.txt`), one of them resolved (staged), and a change
/// to `other.txt` left unstaged: the conflicts panel's three sections, each with its button.
pub(super) fn many_conflicts_repo(area: &Path, count: usize) -> PathBuf {
    let repo = area.join("many-conflicts");
    fs::create_dir_all(&repo).expect("create the repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    let write_all = |text: &str| {
        for index in 0..count {
            fs::write(repo.join(format!("c{index:02}.txt")), text).expect("write a file");
        }
    };
    write_all("base\n");
    fs::write(repo.join("other.txt"), "other\n").expect("write other.txt");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "incoming"]);
    write_all("incoming\n");
    git(&repo, &["commit", "-qam", "incoming change"]);
    git(&repo, &["checkout", "-q", "main"]);
    write_all("current\n");
    git(&repo, &["commit", "-qam", "current change"]);
    let merge = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(&repo)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at the conflicts");
    git(&repo, &["add", "c00.txt"]);
    fs::write(repo.join("other.txt"), "changed\n").expect("edit other.txt");
    canonical_path(&repo).expect("canonicalize the repository")
}

/// Review 2026-12-01b, B13: the scroll bar's lane (`panel_kit::keep_clear_of_scroll_bar`) was
/// kept in the working changes only. In the conflicts panel, with lists long enough to scroll,
/// the last 10 points of *Mark all resolved*, *Restart conflicts* and *Stage all* were the
/// floating scroll bar's, which comes up over them when the pointer nears it and takes their
/// clicks. They stay clear of it, and each still acts.
#[test]
fn e2e_the_conflicts_panels_buttons_stay_clear_of_the_scroll_bar() {
    run_isolated!(
        "e2e_the_conflicts_panels_buttons_stay_clear_of_the_scroll_bar",
        |area| {
            let repo = many_conflicts_repo(area, 60);
            let mut d = Driver::open(&repo);
            d.viewport = vec2(1280.0, 720.0);
            d.run_until("the merge with its three lists", |app| {
                in_merge_with_conflicts(app)
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.working.conflicts.len() == 59
                            && r.working.staged.len() == 1
                            && r.working.unstaged.len() == 1
                    })
            });
            d.settle_until_still();
            // On a row of the list (the merge tool's title names the file too).
            let on_list = d.widget_matches("C c01.txt")[0].center;
            let wheel = |d: &mut Driver, dy: f32| {
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, dy),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                for _ in 0..20 {
                    d.step(Vec::new());
                }
            };
            for label in ["Mark all resolved", "Restart conflicts", "Stage all"] {
                // In view: its label drawn whole inside the list, not under the actions below.
                let in_view = |d: &Driver| {
                    d.texts
                        .iter()
                        .any(|hit| hit.text == label && hit.clip.contains_rect(hit.rect))
                };
                hover(&mut d, on_list);
                for _ in 0..100 {
                    if in_view(&d) {
                        break;
                    }
                    wheel(&mut d, -150.0);
                }
                d.settle_until_still();
                assert!(in_view(&d), "`{label}` brought into view");
                let button = match d.widget_matches(label).as_slice() {
                    [only] => only.rect,
                    other => panic!(
                        "{} widgets `{label}`: {:?}",
                        other.len(),
                        d.visible_labels()
                    ),
                };
                // The pointer by the list's right edge, where the bar widens.
                hover(&mut d, pos2(button.right() + 12.0, button.center().y));
                d.settle();
                assert!(!d.scroll_bars.is_empty(), "60 conflicts scroll");
                for bar in &d.scroll_bars {
                    let overlap = button.intersect(*bar);
                    assert!(
                        overlap.width() <= 0.0 || overlap.height() <= 0.0,
                        "`{label}` {button:?} is under a scroll bar {bar:?}"
                    );
                }
            }

            // Their clicks are theirs: Stage all, in view, stages other.txt.
            d.click_label("Stage all");
            d.run_until("other.txt staged", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.unstaged.is_empty())
            });
            assert!(is_staged(&repo, "other.txt"));
        }
    );
}

/// `feature`: commit A tracks `gen/f1` and `gen/f2`, B changes `b.txt`, C ignores `gen/` and
/// stops tracking it; `main` changes `b.txt` too, so the rebase stops at B. Checked out:
/// `feature`, with the build's output still in `gen/`.
fn folder_tracked_then_ignored_repo(area: &Path) -> PathBuf {
    let repo = area.join("ignored-output");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(
        &repo,
        &["config", "user.email", "ctrlgit-test@example.invalid"],
    );
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("b.txt"), "base\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "feature"]);
    fs::create_dir_all(repo.join("gen")).unwrap();
    fs::write(repo.join("gen/f1"), "generated 1\n").unwrap();
    fs::write(repo.join("gen/f2"), "generated 2\n").unwrap();
    git(&repo, &["add", "gen"]);
    git(&repo, &["commit", "-qm", "A: add gen"]);
    fs::write(repo.join("b.txt"), "feature\n").unwrap();
    git(&repo, &["commit", "-qam", "B"]);
    fs::write(repo.join(".gitignore"), "gen/\n").unwrap();
    git(&repo, &["rm", "-r", "-q", "--cached", "gen"]);
    git(&repo, &["add", ".gitignore"]);
    git(&repo, &["commit", "-qm", "C: ignore gen"]);
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("b.txt"), "main\n").unwrap();
    git(&repo, &["commit", "-qam", "main's b"]);
    git(&repo, &["checkout", "-q", "feature"]);
    fs::write(repo.join("gen/f1"), "MY BUILD OUTPUT\n").unwrap();
    fs::write(repo.join("gen/f2"), "MY BUILD OUTPUT 2\n").unwrap();
    fs::write(
        repo.join("README.md"),
        "a change for the driver to wait for\n",
    )
    .unwrap();
    canonical_path(&repo).expect("canonicalize")
}

fn rebase_onto_main(d: &mut Driver) {
    d.app.queue_local_job("Rebasing onto 'main'", None, |root| {
        rebase(root, "main", None)
            .map(|_| "Rebased".to_string())
            .map_err(crate::app::branch_tools::rebase_failed)
    });
    d.run_until("the rebase to stop at B", |app| {
        app.repo_state
            .as_ref()
            .is_some_and(|r| r.operation.as_deref() == Some("rebase"))
            && jobs_and_their_refresh_done(app)
    });
}

#[test]
fn e2e_files_set_aside_come_back_when_the_rebase_is_aborted_in_a_terminal() {
    run_isolated!(
        "e2e_files_set_aside_come_back_when_the_rebase_is_aborted_in_a_terminal",
        |area| {
            let repo = folder_tracked_then_ignored_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| {
                !app.is_refreshing && app.repo_state.is_some()
            });
            d.settle();
            rebase_onto_main(&mut d);
            // Stopped at B, after A: the folder holds A's files, the build's output is aside.
            assert_eq!(
                fs::read_to_string(repo.join("gen/f1")).unwrap(),
                "generated 1\n"
            );
            assert!(ctrlgit_core::has_set_aside(repo.to_str().unwrap()));

            // Aborted in a terminal: the next read sees the rebase gone.
            git(&repo, &["rebase", "--abort"]);
            d.app.refresh_incremental();
            d.run_until("the files to be put back", |app| {
                jobs_and_their_refresh_done(app)
                    && status_text(app).starts_with("Put back 2 untracked file(s)")
            });
            assert_eq!(
                fs::read_to_string(repo.join("gen/f1")).unwrap(),
                "MY BUILD OUTPUT\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("gen/f2")).unwrap(),
                "MY BUILD OUTPUT 2\n"
            );
            assert!(!ctrlgit_core::has_set_aside(repo.to_str().unwrap()));

            // Read again: nothing more is queued, and the status stays.
            let status = status_text(&d.app);
            d.app.refresh_incremental();
            d.run_until("the read after it", |app| !app.is_refreshing);
            d.settle();
            assert_eq!(d.app.local_jobs_pending, 0);
            assert_eq!(status_text(&d.app), status);
        },
    );
}

/// A file in the rebase's way that cannot be set aside (another program holds it open on
/// Windows, a read-only folder elsewhere): the rebase from the branch menu does not start, the
/// status says so as a failure naming the file, and the build's output stays where it is.
#[test]
fn e2e_a_file_in_the_way_that_cannot_be_set_aside_stops_the_rebase_and_is_named() {
    run_isolated!(
        "e2e_a_file_in_the_way_that_cannot_be_set_aside_stops_the_rebase_and_is_named",
        |area| {
            let repo = folder_tracked_then_ignored_repo(area);
            let tip = git_stdout(&repo, &["rev-parse", "HEAD"]);
            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| {
                !app.is_refreshing && app.repo_state.is_some()
            });
            d.settle();

            #[cfg(windows)]
            let in_use = {
                use std::os::windows::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1) // FILE_SHARE_READ: no deleting or moving it
                    .open(repo.join("gen/f2"))
                    .expect("open gen/f2 without sharing its deletion")
            };
            #[cfg(not(windows))]
            struct ReadOnly(std::path::PathBuf);
            #[cfg(not(windows))]
            impl Drop for ReadOnly {
                fn drop(&mut self) {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
                }
            }
            #[cfg(not(windows))]
            let in_use = {
                use std::os::unix::fs::PermissionsExt;
                let folder = repo.join("gen");
                fs::set_permissions(&folder, fs::Permissions::from_mode(0o555))
                    .expect("make gen read-only");
                let in_use = ReadOnly(folder.clone());
                if fs::write(folder.join(".probe"), "").is_ok() {
                    eprintln!("skipped: a read-only folder does not stop this user (root)");
                    let _ = fs::remove_file(folder.join(".probe"));
                    return;
                }
                in_use
            };

            d.app.handle_branch_action(
                &d.ctx.clone(),
                BranchAction::RebaseCurrentOnto("main".into()),
            );
            d.run_until("the rebase to be refused", |app| {
                jobs_and_their_refresh_done(app) && status_text(app).contains("Nothing was rebased")
            });
            drop(in_use);
            let status = status_text(&d.app);
            // The file first: the status bar shows the start of the line (gen/f1 too where the
            // whole folder is read-only).
            assert!(
                status.starts_with("Rebase failed: Nothing was rebased: 'gen/f"),
                "{status}"
            );
            assert!(status.contains("'gen/f2'"), "{status}");
            assert!(
                status.contains("in the rebase's way and could not be set aside"),
                "{status}"
            );
            assert!(status.contains("then rebase again ('gen/f"), "{status}");
            assert!(
                !crate::app::is_warning_status(&status),
                "a failure, not a warning: {status}"
            );
            assert_eq!(
                d.app.repo_state.as_ref().and_then(|r| r.operation.clone()),
                None,
                "no rebase in progress"
            );
            assert_eq!(git_stdout(&repo, &["rev-parse", "HEAD"]), tip);
            assert_eq!(
                fs::read_to_string(repo.join("gen/f1")).unwrap(),
                "MY BUILD OUTPUT\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("gen/f2")).unwrap(),
                "MY BUILD OUTPUT 2\n"
            );
            assert!(!repo.join(".git/ctrlgit-set-aside").exists());
        },
    );
}

#[test]
fn e2e_a_file_set_aside_whose_place_is_taken_is_said_as_a_warning() {
    run_isolated!(
        "e2e_a_file_set_aside_whose_place_is_taken_is_said_as_a_warning",
        |area| {
            let repo = folder_tracked_then_ignored_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the repository to load", |app| {
                !app.is_refreshing && app.repo_state.is_some()
            });
            d.settle();
            rebase_onto_main(&mut d);
            git(&repo, &["rebase", "--abort"]);
            // A build writes the folder again before CtrlGit looks.
            fs::create_dir_all(repo.join("gen")).unwrap();
            fs::write(repo.join("gen/f1"), "NEW BUILD\n").unwrap();
            d.app.refresh_incremental();
            d.run_until("the restore to say what it kept", |app| {
                jobs_and_their_refresh_done(app) && status_text(app).contains("'gen/f1'")
            });
            let status = status_text(&d.app);
            assert!(
                status.starts_with("1 untracked file(s) set aside for the rebase were not put back (another file is in their place now)"),
                "{status}"
            );
            assert!(crate::app::is_warning_status(&status), "{status}");
            assert_eq!(
                fs::read_to_string(repo.join("gen/f1")).unwrap(),
                "NEW BUILD\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("gen/f2")).unwrap(),
                "MY BUILD OUTPUT 2\n"
            );
            let kept = repo.join(".git/ctrlgit-set-aside/1/files/gen/f1");
            assert_eq!(fs::read_to_string(kept).unwrap(), "MY BUILD OUTPUT\n");
        },
    );
}

/// What the tests' bin holds: the bytes of each file moved there, sorted.
fn binned_bytes() -> Vec<Vec<u8>> {
    let mut found: Vec<Vec<u8>> = fs::read_dir(ctrlgit_core::trash::stand_in_folder())
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|operation| fs::read_dir(operation.path()).into_iter().flatten())
        .flatten()
        .map(|item| fs::read(item.path()).unwrap_or_default())
        .collect();
    found.sort();
    found
}

/// Phase 3 of the restructuring's residues: *Use incoming version* of a binary conflict whose
/// file was changed since git left it. git writes over it (`checkout --theirs`); the file as it
/// was goes to the bin first, and the status bar says so.
#[test]
fn e2e_a_side_kept_over_a_changed_file_says_the_file_is_in_the_bin() {
    run_isolated!(
        "e2e_a_side_kept_over_a_changed_file_says_the_file_is_in_the_bin",
        |area| {
            let repo = merge_conflict_repo_with(area, "\0base\n", "\0current\n", "\0incoming\n");
            fs::write(repo.join("conflict.txt"), b"\0my own edit\n").expect("edit the file");
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let incoming = d
                .visible_labels()
                .into_iter()
                .find(|label| label.starts_with("Use incoming version"))
                .unwrap_or_else(|| panic!("no side to use: {:?}", d.visible_labels()));
            d.click_label(&incoming);
            d.run_until("the conflict to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            assert_eq!(
                fs::read(repo.join("conflict.txt")).expect("read the file"),
                b"\0incoming\n"
            );
            assert_eq!(binned_bytes(), vec![b"\0my own edit\n".to_vec()]);
            let bin = ctrlgit_core::trash::bin_name();
            let status = status_text(&d.app);
            assert_eq!(
                status,
                format!(
                    "Used incoming version for 'conflict.txt'; 'conflict.txt' as it was is in \
                     the {bin}"
                )
            );
        },
    );
}

/// Phase 3 of the restructuring's residues: *Restart Conflict Resolution* says where what was
/// written to resolve the conflict goes, as the bin is: to the bin first, or lost with it off;
/// confirmed with the bin on, the resolution (both sides, none of the conflict's versions) is
/// in the bin and the status bar says so.
#[test]
fn e2e_restart_conflicts_says_where_the_resolution_goes_and_bins_it() {
    run_isolated!(
        "e2e_restart_conflicts_says_where_the_resolution_goes_and_bins_it",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            if d.app.inspector_state.conflict_editor.is_none() {
                d.click_label("C conflict.txt");
                d.settle();
            }
            d.click_label("Take all of A");
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("the conflict to be resolved", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            let resolved = fs::read(repo.join("conflict.txt")).expect("the resolution");
            assert_eq!(resolved, b"before\ncurrent\nincoming\nafter\n");
            let bin = ctrlgit_core::trash::bin_name();

            // With the bin off, the question says the resolution is lost; Keep changes nothing.
            d.key(Key::Comma, Modifiers::CTRL);
            // On General, Discarded Files (interface review 0.33, D2): found by the search.
            d.click_label("\u{E30C} Filter settings...");
            d.type_text("discarded files");
            d.settle();
            d.click_label(&format!("Move discarded files to the {bin}"));
            assert!(!d.app.config.discard_to_trash);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            d.click_label("Restart conflicts");
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::RestartConflictsConfirm { paths: None, .. })
            ));
            let lost = format!(
                "saved or marked resolved, is lost: Move discarded files to the {bin} is off"
            );
            assert!(
                d.visible_labels().iter().any(|l| l.contains(&lost)),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Keep resolutions");
            d.settle();
            assert!(d.app.prompt_modal.is_none());

            // With it on, the question says the bin; confirmed, the resolution is there.
            d.key(Key::Comma, Modifiers::CTRL);
            d.settle();
            // The search typed before is still there.
            d.click_label(&format!("Move discarded files to the {bin}"));
            assert!(d.app.config.discard_to_trash);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            // From the palette: the same question.
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::RestartConflicts,
            );
            d.settle();
            let to_the_bin = format!("each file as it is on disk now goes to the {bin} first");
            assert!(
                d.visible_labels().iter().any(|l| l.contains(&to_the_bin)),
                "{:?}",
                d.visible_labels()
            );
            d.assert_window_on_screen("Restart Conflicts", "with its question");
            restart_question_read(&mut d);
            d.click_label("Put markers back");
            d.run_until("the conflict to come back", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            assert_eq!(binned_bytes(), vec![resolved]);
            let status = status_text(&d.app);
            assert!(
                status.starts_with("Restarted conflict resolution for 1 file(s)")
                    && status.ends_with(&format!("'conflict.txt' as it was is in the {bin}")),
                "{status}"
            );
            let back = fs::read_to_string(repo.join("conflict.txt")).expect("the markers");
            assert!(back.contains("<<<<<<<"), "{back}");
        },
    );
}

/// A merge stopped at a conflict on each binary file of `files`, which the merge tool offers
/// *Use current/incoming version* for; each file then rewritten by hand (`<name> by hand`), so
/// that keeping a side puts it in the bin first.
fn binary_conflicts_repo(area: &Path, files: &[&str]) -> PathBuf {
    binary_conflicts_repo_named(area, "binary-merge", files)
}

/// [`binary_conflicts_repo`] in the folder `name`.
fn binary_conflicts_repo_named(area: &Path, name: &str, files: &[&str]) -> PathBuf {
    let repo = area.join(name);
    fs::create_dir_all(&repo).expect("create the repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    let write = |what: &str| {
        for file in files {
            fs::write(repo.join(file), format!("\0{file} {what}\n")).expect("write a file");
        }
    };
    write("base");
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "incoming"]);
    write("incoming");
    git(&repo, &["commit", "-qam", "incoming change"]);
    git(&repo, &["checkout", "-q", "main"]);
    write("current");
    git(&repo, &["commit", "-qam", "current change"]);
    let merge = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(&repo)
        .output()
        .expect("start the merge");
    assert!(!merge.status.success(), "the merge stops at conflicts");
    write("by hand");
    canonical_path(&repo).expect("canonicalize the repository")
}

/// Opens `path`'s conflict in the merge tool, unless it is open already, and returns the label
/// of its *Use incoming version* button.
fn open_binary_conflict(d: &mut Driver, path: &str) -> String {
    let open = |d: &Driver| {
        d.app
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| editor.path == path)
    };
    if !open(d) {
        d.click_label(&format!("C {path}"));
        d.settle();
    }
    assert!(open(d), "{path} is open: {:?}", d.visible_labels());
    d.visible_labels()
        .into_iter()
        .find(|label| label.starts_with("Use incoming version"))
        .unwrap_or_else(|| panic!("no side to use: {:?}", d.visible_labels()))
}

/// The conflicts' sides run in the repository's queue, off the window's thread (roadmap,
/// "I lati di un conflitto e *Restart* girano sul thread della finestra"): while git works the
/// window goes on with the buttons off, a second click says to wait instead of running again,
/// and then the next conflict opens with the bin's note. The palette's command for the file
/// open does the same on the last one, and the merge tool closes.
#[test]
fn e2e_a_side_runs_once_in_the_queue_and_opens_the_next_conflict() {
    run_isolated!(
        "e2e_a_side_runs_once_in_the_queue_and_opens_the_next_conflict",
        |area| {
            use crate::modals::command_palette::PaletteCommand;
            let repo = binary_conflicts_repo(area, &["a.bin", "b.bin"]);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            let incoming = open_binary_conflict(&mut d, "a.bin");
            let context = d.app.palette_context();
            assert_eq!(
                PaletteCommand::UseIncomingVersionOfConflict.unavailable(&context),
                None
            );
            assert!(
                PaletteCommand::KeepBaseVersionOfConflict
                    .unavailable(&context)
                    .is_some_and(|why| why.contains("one side deleted")),
                "no base to keep for a file both sides changed"
            );
            // Behind another tab the merge tool is not on screen: the palette keeps no side of it.
            d.app.active_tab = AppTab::Compare;
            assert!(
                PaletteCommand::UseIncomingVersionOfConflict
                    .unavailable(&d.app.palette_context())
                    .is_some_and(|why| why.contains("open one first")),
                "a side kept only of the file on screen"
            );
            d.app.active_tab = AppTab::Graph;
            let root = d.app.repo_root.clone();
            let before = last_git_command_id();

            // The repository's writes held: the job waits in the queue, the window goes on.
            let lock = d.app.repo_work.locks.of(&root);
            let writing = lock.lock().expect("the write lock");
            d.click_label(&incoming);
            d.settle();
            let running = "Using the incoming version of 'a.bin'";
            assert_eq!(d.app.conflict_job_running(), Some(running));
            assert!(
                status_text(&d.app).starts_with(running),
                "{}",
                status_text(&d.app)
            );
            assert_eq!(d.enabled(&incoming), Some(false), "the side waits");
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| e.path == "a.bin"),
                "nothing moves before git is done"
            );
            // A second click: the button is off, and the same call says to wait.
            d.click_label(&incoming);
            d.app
                .keep_conflict_version("a.bin".into(), KeptVersion::Incoming);
            assert_eq!(
                status_text(&d.app),
                format!("Use this version: wait until '{running}' finishes")
            );
            assert_eq!(
                PaletteCommand::UseIncomingVersionOfConflict.unavailable(&d.app.palette_context()),
                Some("A conflict is being resolved or restarted: wait until it is written")
            );
            assert_eq!(d.app.local_jobs_pending, 1, "queued once");
            drop(writing);

            d.run_until("the next conflict to open, read again", |app| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| e.path == "b.bin")
                    && jobs_and_their_refresh_done(app)
            });
            let bin = ctrlgit_core::trash::bin_name();
            assert_eq!(
                status_text(&d.app),
                format!("Used incoming version for 'a.bin'; 'a.bin' as it was is in the {bin}")
            );
            assert_eq!(
                fs::read(repo.join("a.bin")).expect("a.bin"),
                b"\0a.bin incoming\n"
            );
            assert_eq!(binned_bytes(), vec![b"\0a.bin by hand\n".to_vec()]);
            let theirs = git_commands_since(&repo, before)
                .into_iter()
                .filter(|command| command.contains("checkout --theirs"))
                .count();
            assert_eq!(theirs, 1, "one checkout for two clicks");
            assert_eq!(d.app.conflict_job_running(), None);

            // The palette, on the last conflict: the same, and the merge tool closes.
            d.app
                .execute_palette_command(PaletteCommand::UseIncomingVersionOfConflict);
            d.run_until("the last conflict to be resolved", |app| {
                app.inspector_state.conflict_editor.is_none()
                    && jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.is_empty())
            });
            assert_eq!(
                status_text(&d.app),
                format!("Used incoming version for 'b.bin'; 'b.bin' as it was is in the {bin}")
            );
            assert_eq!(
                fs::read(repo.join("b.bin")).expect("b.bin"),
                b"\0b.bin incoming\n"
            );
            assert_eq!(binned_bytes().len(), 2);
            assert!(
                PaletteCommand::UseCurrentVersionOfConflict
                    .unavailable(&d.app.palette_context())
                    .is_some_and(|why| why.contains("open one first")),
                "with the merge tool closed the palette says why"
            );
        },
    );
}

/// A side clicked, then another repository opened before git ran: the side is kept in its own
/// repository, and nothing is opened or resolved in the one shown, whose conflict has the same
/// name; the status bar says what was kept, and where.
#[test]
fn e2e_a_side_kept_after_switching_repository_stays_in_its_own() {
    run_isolated!(
        "e2e_a_side_kept_after_switching_repository_stays_in_its_own",
        |area| {
            let first = binary_conflicts_repo_named(area, "first-merge", &["a.bin"]);
            let second = binary_conflicts_repo_named(area, "second-merge", &["a.bin"]);
            let mut d = Driver::open(&first);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            let incoming = open_binary_conflict(&mut d, "a.bin");
            let lock = d.app.repo_work.locks.of(&d.app.repo_root);
            let writing = lock.lock().expect("the write lock");
            d.click_label(&incoming);
            d.settle();
            assert_eq!(d.app.local_jobs_pending, 1);

            let second_root = second.to_string_lossy().into_owned();
            d.app.open_repository(second_root.clone());
            d.run_until("the second repository", |app| {
                app.repo_root == second_root && in_merge_with_conflicts(app) && !app.is_refreshing
            });
            d.settle();
            let theirs = open_binary_conflict(&mut d, "a.bin");
            assert_eq!(
                d.enabled(&theirs),
                Some(true),
                "the job of the first repository holds no button here"
            );
            drop(writing);
            d.run_until("the first repository's job", |app| {
                app.local_jobs_pending == 0
            });
            d.settle();

            assert_eq!(d.app.repo_root, second_root);
            assert!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| e.path == "a.bin"),
                "the second repository's conflict stays open"
            );
            assert!(
                has_unmerged_files(&second),
                "nothing resolved in the second"
            );
            assert_eq!(
                fs::read(second.join("a.bin")).expect("a.bin"),
                b"\0a.bin by hand\n"
            );
            assert!(!has_unmerged_files(&first), "the side kept in the first");
            assert_eq!(
                fs::read(first.join("a.bin")).expect("a.bin"),
                b"\0a.bin incoming\n"
            );
            let bin = ctrlgit_core::trash::bin_name();
            assert_eq!(
                status_text(&d.app),
                format!(
                    "Used incoming version for 'a.bin'; 'a.bin' as it was is in the {bin} (in first-merge)"
                ),
                "said with the repository it was kept in"
            );

            // Every conflict of the first restarted while the second is shown: the commit
            // message written for it stays, as the restart leaves it there.
            let first_root = first.to_string_lossy().into_owned();
            let edited = crate::inspector::message_box::OperationMessage::edited(
                d.app.repo_state.as_ref().expect("a repository"),
                "edited",
            );
            d.app.operation_messages.insert(first_root.clone(), edited);
            d.app.restart_conflicts(&first_root, None);
            d.run_until("the first repository's restart", |app| {
                app.local_jobs_pending == 0
            });
            assert!(has_unmerged_files(&first), "the first's conflict is back");
            assert!(
                d.app.operation_messages.contains_key(&first_root),
                "the edited message waits for the return"
            );
            assert!(
                has_unmerged_files(&second),
                "nothing restarted in the second"
            );
        },
    );
}

/// git refuses a side (the file was resolved outside CtrlGit while the click waited): the status
/// bar says why with `failed`, never a stop at conflicts, nothing opens after it, and the next
/// click runs. A second *Restart* while one waits says to wait, and the bin turned off while it
/// waits does not lose what its question said goes to the bin.
#[test]
fn e2e_a_side_git_refuses_is_said_and_restart_runs_once() {
    run_isolated!(
        "e2e_a_side_git_refuses_is_said_and_restart_runs_once",
        |area| {
            let repo = binary_conflicts_repo(area, &["a.bin", "b.bin"]);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            let incoming = open_binary_conflict(&mut d, "a.bin");
            let root = d.app.repo_root.clone();
            let lock = d.app.repo_work.locks.of(&root);
            let writing = lock.lock().expect("the write lock");
            d.click_label(&incoming);
            d.settle();
            git(&repo, &["add", "a.bin"]);
            drop(writing);
            d.run_until("the side's answer", |app| {
                app.local_jobs_pending == 0 && app.conflict_job_running().is_none()
            });
            d.settle();
            let status = status_text(&d.app);
            assert!(
                status.starts_with("Could not use selected conflict version: ")
                    && status.contains("'a.bin' is not an unresolved conflict"),
                "{status}"
            );
            // No follow-up after a failure: the next conflict is not opened (the merge tool
            // closes by itself, as a.bin is no longer in conflict), and the next click runs.
            assert!(
                !d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|e| e.path == "b.bin"),
                "nothing opened after a refusal"
            );
            assert!(
                crate::modals::command_palette::PaletteCommand::RestartConflicts
                    .unavailable(&d.app.palette_context())
                    .is_none_or(|why| !why.contains("being resolved or restarted")),
                "nothing waits any more"
            );
            assert_eq!(
                fs::read(repo.join("a.bin")).expect("a.bin"),
                b"\0a.bin by hand\n",
                "nothing written"
            );

            // Restart, twice while the first waits: once.
            d.app.refresh_state();
            d.run_until("a.bin read as resolved", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| !r.working.staged.is_empty())
            });
            d.settle();
            let writing = lock.lock().expect("the write lock");
            d.app.restart_conflicts(&root, None);
            d.app.restart_conflicts(&root, None);
            assert_eq!(
                status_text(&d.app),
                "Restart conflict resolution: wait until 'Restarting conflict resolution' finishes"
            );
            assert_eq!(d.app.local_jobs_pending, 1, "queued once");
            // The banner's button and the Resolved Files' one say to wait before their question.
            for button in ["Restart Conflicts", "Restart conflicts"] {
                d.app.status_message = None;
                d.settle();
                d.click_label(button);
                d.settle();
                assert!(
                    d.app.prompt_modal.is_none(),
                    "{button}: no question while one waits"
                );
                assert_eq!(
                    status_text(&d.app),
                    "Restart conflict resolution: wait until 'Restarting conflict resolution' finishes",
                    "{button}"
                );
            }
            assert_eq!(d.app.local_jobs_pending, 1, "still queued once");
            // The bin turned off while the restart waits: it keeps the bin its question said.
            d.app.config.discard_to_trash = false;
            d.step(Vec::new());
            assert!(!ctrlgit_core::trash::discards_go_to_trash());
            drop(writing);
            d.run_until("the conflicts to come back", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.len() == 2)
                    && app.inspector_state.conflict_editor.is_some()
            });
            assert!(
                status_text(&d.app).starts_with("Restarted conflict resolution for 2 file(s)"),
                "{}",
                status_text(&d.app)
            );
            assert_eq!(
                binned_bytes(),
                vec![b"\0a.bin by hand\n".to_vec(), b"\0b.bin by hand\n".to_vec()],
                "both files as they were, in the bin as asked"
            );
        },
    );
}

/// A side kept while the user went to another tab (*Compare*): when it lands and the next
/// conflict opens, the tab shown stays (the release review of 2026-12-07, minor 16: the window
/// went back to the Graph).
#[test]
fn e2e_a_side_that_lands_keeps_the_tab_the_user_went_to() {
    run_isolated!(
        "e2e_a_side_that_lands_keeps_the_tab_the_user_went_to",
        |area| {
            let repo = binary_conflicts_repo(area, &["a.bin", "b.bin"]);
            let mut d = Driver::open(&repo);
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            open_binary_conflict(&mut d, "a.bin");
            let root = d.app.repo_root.clone();
            let lock = d.app.repo_work.locks.of(&root);
            let writing = lock.lock().expect("the write lock");
            d.app
                .keep_conflict_version("a.bin".into(), KeptVersion::Incoming);
            d.settle();
            d.app.active_tab = AppTab::Compare;
            d.settle();
            drop(writing);
            d.run_until("the side and the next conflict", |app| {
                app.conflict_job_running().is_none()
                    && jobs_and_their_refresh_done(app)
                    && app
                        .inspector_state
                        .conflict_editor
                        .as_ref()
                        .is_some_and(|editor| editor.path == "b.bin")
            });
            assert_eq!(d.app.active_tab, AppTab::Compare, "{}", status_text(&d.app));
        },
    );
}

/// *Restart* of one file queued, and meanwhile another file opened in the merge tool with a
/// pick not saved: when the restart lands, the other file stays open with its pick (the release
/// review of 2026-12-07, minor 15: the merge tool was closed and the pick lost).
#[test]
fn e2e_a_restart_of_one_file_keeps_the_picks_of_another_file_opened_meanwhile() {
    run_isolated!(
        "e2e_a_restart_of_one_file_keeps_the_picks_of_another_file_opened_meanwhile",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open(&repo);
            d.run_until("the merge tool", |app| {
                app.inspector_state.conflict_editor.is_some() && !app.is_refreshing
            });
            d.settle();
            // `a.txt` resolved with the incoming side, by hand.
            git(&repo, &["checkout", "--theirs", "--", "a.txt"]);
            git(&repo, &["add", "a.txt"]);
            d.app.refresh_state();
            d.run_until("a.txt resolved", |app| {
                !app.is_refreshing
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.len() == 1)
            });
            d.settle();
            let root = d.app.repo_root.clone();
            let lock = d.app.repo_work.locks.of(&root);
            let writing = lock.lock().expect("the write lock");
            d.app
                .restart_conflicts(&root, Some(vec!["a.txt".to_string()]));
            d.settle();
            let shows_b = |app: &CtrlGitApp| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| editor.path == "b.txt")
            };
            if !shows_b(&d.app) {
                d.click_label("C b.txt");
                d.settle();
            }
            d.click_label("Take all of A");
            d.settle();
            let unsaved = |app: &CtrlGitApp| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| editor.path == "b.txt" && editor.has_unsaved_work())
            };
            assert!(unsaved(&d.app), "{:?}", d.visible_labels());
            drop(writing);
            d.run_until("the restart", |app| {
                app.conflict_job_running().is_none()
                    && jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.working.conflicts.len() == 2)
            });
            d.settle();
            assert!(
                unsaved(&d.app),
                "the picks of b.txt went: {:?} ({})",
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .map(|editor| editor.path.clone()),
                status_text(&d.app)
            );
        },
    );
}

/// The release review of 2026-12-07, I3: a merge resolved and committed leaves git's record of
/// its resolution behind, and *Apply file from stash* (`git apply --3way`) does not clear it.
/// After that apply's conflict, *Restart Conflict Resolution* from the palette restarts the
/// apply's file alone: the merge's file keeps its committed resolution and stays out of the bin.
#[test]
fn e2e_restart_after_an_apply_from_a_stash_leaves_a_merge_already_committed_alone() {
    run_isolated!(
        "e2e_restart_after_an_apply_from_a_stash_leaves_a_merge_already_committed_alone",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["reset", "-q", "--hard"]);
            fs::write(repo.join("f.txt"), "base\n").expect("write f.txt");
            fs::write(repo.join("g.txt"), "g base\n").expect("write g.txt");
            git(&repo, &["add", "f.txt", "g.txt"]);
            git(&repo, &["commit", "-qm", "f and g"]);
            // The stash first: a stash clears git's records of resolutions.
            fs::write(repo.join("g.txt"), "g stashed\n").expect("stash g.txt");
            git(&repo, &["stash", "push", "-q"]);
            let stash = git_stdout(&repo, &["rev-parse", "stash@{0}"])
                .trim()
                .to_string();
            fs::write(repo.join("g.txt"), "g head\n").expect("write g.txt");
            git(&repo, &["commit", "-qam", "g on main"]);
            git(&repo, &["checkout", "-q", "-b", "other", "HEAD~1"]);
            fs::write(repo.join("f.txt"), "theirs\n").expect("write theirs");
            git(&repo, &["commit", "-qam", "theirs"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("f.txt"), "ours\n").expect("write ours");
            git(&repo, &["commit", "-qam", "ours"]);
            let merged = std::process::Command::new("git")
                .args(["merge", "-q", "other"])
                .current_dir(&repo)
                .output()
                .expect("run git merge");
            assert!(!merged.status.success(), "the merge stops at a conflict");
            fs::write(repo.join("f.txt"), "merged\n").expect("resolve f.txt");
            git(&repo, &["add", "f.txt"]);
            git(&repo, &["commit", "-qm", "merge"]);
            let change = ctrlgit_core::types::FileChange {
                status: "M".to_string(),
                path: "g.txt".to_string(),
                old_path: None,
            };
            let conflicted = ctrlgit_core::ops::stash_apply_file(
                repo.to_str().expect("UTF-8"),
                &stash,
                &change,
                false,
            )
            .expect("applied with a conflict");
            assert!(conflicted);
            fs::write(repo.join("h.txt"), "new\n").expect("write h.txt");
            git(&repo, &["add", "h.txt"]);

            let mut d = Driver::open(&repo);
            d.run_until("the conflict", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| !r.working.conflicts.is_empty())
                    && !app.is_refreshing
            });
            d.settle();
            d.app.execute_palette_command(
                crate::modals::command_palette::PaletteCommand::RestartConflicts,
            );
            d.settle();
            assert!(matches!(
                d.app.prompt_modal,
                Some(PromptModal::RestartConflictsConfirm { paths: None, .. })
            ));
            restart_question_read(&mut d);
            d.click_label("Put markers back");
            d.run_until("the restart and its refresh", |app| {
                app.local_jobs_pending == 0
                    && !app.is_refreshing
                    && status_text(app).starts_with("Restarted")
            });
            let status = status_text(&d.app);
            assert!(
                status.starts_with("Restarted conflict resolution for 1 file(s)")
                    && !status.contains("f.txt"),
                "{status}"
            );
            let unmerged = git_stdout(&repo, &["diff", "--name-only", "--diff-filter=U"]);
            assert_eq!(unmerged.trim(), "g.txt");
            assert_eq!(
                fs::read_to_string(repo.join("f.txt")).ok().as_deref(),
                Some("merged\n")
            );
            assert!(
                !binned_bytes().contains(&b"merged\n".to_vec()),
                "the merge's file is not in the bin"
            );
        },
    );
}

/// Waits for *Restart Conflicts*' question to have read what the bin would make of its files:
/// *Put markers back* is off until then (review of the 0.33, minor 15).
fn restart_question_read(d: &mut Driver) {
    d.run_until("the restart question's bin read", |app| {
        matches!(
            &app.prompt_modal,
            Some(PromptModal::RestartConflictsConfirm { bin: Some(_), .. })
        )
    });
    d.settle();
}

/// *Restart Conflicts* with a bin that would not keep the file it throws away (a resolution of
/// one's own): the question reads the bin when it opens, says why the restart can't run instead
/// of promising the bin, and *Put markers back* stays off; nothing is touched (review of the
/// 0.33, minor 15: the question promised the bin, the click was then refused).
#[test]
fn conflict_restart__e2e_a_bin_that_would_not_keep_the_files_is_said_before_the_click() {
    run_isolated!(
        "conflict_restart__e2e_a_bin_that_would_not_keep_the_files_is_said_before_the_click",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            // a.txt resolved by hand, its own text: what Restart throws away.
            fs::write(repo.join("a.txt"), "my own resolution\n").unwrap();
            git(&repo, &["add", "a.txt"]);
            ctrlgit_core::trash::refuse_under_for_tests(&repo);
            let mut d = Driver::open(&repo);
            d.run_until("read", |app| !app.is_refreshing && app.repo_state.is_some());
            d.settle();
            if d.app.merge_tool_open() {
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
            d.app.ask_restart_conflicts(Some(vec!["a.txt".to_string()]));
            d.settle();
            restart_question_read(&mut d);
            let drawn = d.visible_labels().join("\n");
            let bin = ctrlgit_core::trash::bin_name();
            assert!(
                drawn.contains(&format!("This can't run with the {bin}")),
                "{drawn}"
            );
            assert!(!drawn.contains(&format!("goes to the {bin}")), "{drawn}");
            assert_eq!(d.enabled("Put markers back"), Some(false));
            d.click_label("Put markers back");
            d.settle();
            assert!(d.app.prompt_modal.is_some(), "the button is off");
            d.click_label("Keep resolutions");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "my own resolution\n",
                "nothing touched"
            );
        }
    );
}

/// The thread that reads the bin for *Restart Conflicts*' question does not start: the question
/// says it could not check, instead of waiting for an answer until it is closed (the
/// counter-review of 0.33 phase 10c).
#[test]
fn conflict_restart__e2e_a_read_that_cannot_start_is_said_in_the_question() {
    run_isolated!(
        "conflict_restart__e2e_a_read_that_cannot_start_is_said_in_the_question",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            fs::write(repo.join("a.txt"), "my own resolution\n").unwrap();
            git(&repo, &["add", "a.txt"]);
            ctrlgit_core::trash::refuse_under_for_tests(&repo);
            let mut d = Driver::open(&repo);
            d.run_until("read", |app| {
                !app.is_refreshing && app.repo_state.is_some() && app.reads_pending == 0
            });
            d.settle();
            if d.app.merge_tool_open() {
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
            let no_thread = &crate::app::click_reads::NO_THREAD;
            no_thread.store(true, std::sync::atomic::Ordering::Relaxed);
            d.app.ask_restart_conflicts(Some(vec!["a.txt".to_string()]));
            no_thread.store(false, std::sync::atomic::Ordering::Relaxed);
            d.settle();
            let drawn = d.visible_labels().join("\n");
            assert!(drawn.contains("Could not check what the"), "{drawn}");
            assert_eq!(d.enabled("Put markers back"), Some(false));
        }
    );
}

/// The conflicts are prepared on a thread: what was prepared for one provider goes to that one,
/// whatever Settings says when it is ready (another would get it with no look for secrets), and
/// a conflict changed meanwhile is not sent, the status bar saying so.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn conflict_resolve_with_ai__e2e_what_was_prepared_goes_to_the_one_it_was_prepared_for() {
    run_isolated!(
        "conflict_resolve_with_ai__e2e_what_was_prepared_goes_to_the_one_it_was_prepared_for",
        |area| {
            use std::sync::atomic::Ordering;
            let repo = merge_conflict_repo(area);
            let (chosen, asked) = slow_ollama_stub(Duration::ZERO);
            let (later, asked_later) = slow_ollama_stub(Duration::ZERO);
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
                app.config.ai.model = "stub-model".into();
                app.config.ai.endpoint = chosen.clone();
                app.config.ai.ask_before_sending = false;
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();

            // Turned off while it is prepared: nothing goes, and it is said.
            d.app.confirm_conflicts_for_ai(None);
            d.app.config.ai.enabled = false;
            d.settle();
            let said = |d: &Driver| d.app.status_message.as_ref().map(|(m, _)| m.clone());
            assert!(
                said(&d).is_some_and(|m| m.starts_with("Nothing was sent: ")),
                "{:?}",
                said(&d)
            );
            d.app.config.ai.enabled = true;

            d.app.confirm_conflicts_for_ai(None);
            d.app.config.ai.provider = ctrlgit_core::ai::AiProvider::Custom;
            d.app.config.ai.endpoint = later;
            d.run_until("the request to arrive", |_| {
                asked.load(Ordering::SeqCst) + asked_later.load(Ordering::SeqCst) > 0
            });
            assert_eq!(asked.load(Ordering::SeqCst), 1, "who it was prepared for");
            assert_eq!(asked_later.load(Ordering::SeqCst), 0);
        }
    );
}

/// Asked for a file while another's conflicts, left, are still prepared: this one's are asked
/// for too. It was told to wait for an answer that was then dropped.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn conflict_resolve_with_ai__e2e_another_file_is_asked_for_while_one_is_prepared() {
    run_isolated!(
        "conflict_resolve_with_ai__e2e_another_file_is_asked_for_while_one_is_prepared",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
                app.config.ai.model = "stub-model".into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            d.app.confirm_conflicts_for_ai(None);
            let editor = d.app.inspector_state.conflict_editor.as_mut().unwrap();
            editor.path = "another.txt".into();
            d.app.confirm_conflicts_for_ai(None);
            d.settle();
            assert!(
                matches!(d.app.prompt_modal, Some(PromptModal::ResolveWithAi { .. })),
                "{:?}",
                d.app.status_message.as_ref().map(|(m, _)| m)
            );
        }
    );
}

/// `conflict.txt` of `merge_conflict_repo` resolved in another editor, its markers gone.
const RESOLVED_BY_HAND: &str = "before\ncurrent AND incoming, by hand\nafter\n";

/// The merge tool open by itself on `path`, nothing running.
pub(super) fn merge_tool_on(d: &mut Driver, path: &str) {
    d.run_until("the merge tool", |app| {
        jobs_and_their_refresh_done(app)
            && app
                .inspector_state
                .conflict_editor
                .as_ref()
                .is_some_and(|editor| editor.path == path)
    });
    d.settle();
}

/// The merge tool shows `text`, from disk, with no side picked and nothing to lose, and says so.
fn shows_the_disk_text(d: &Driver, path: &str, text: &str) {
    let editor = d
        .app
        .inspector_state
        .conflict_editor
        .as_ref()
        .expect("the merge tool");
    assert_eq!(editor.path, path);
    assert_eq!(
        editor.proposal, text,
        "the Output is the file as it is on disk"
    );
    assert!(editor.choices.iter().all(Vec::is_empty), "no side picked");
    assert!(
        !editor.has_unsaved_work(),
        "nothing of the user's to lose yet"
    );
    assert!(editor.shows_disk_text());
    let note = format!(
        "'{path}' was changed after git wrote its conflict: the Output shows it as it is on disk. Save keeps it; tick A or B to replace it."
    );
    assert!(
        d.texts.iter().any(|hit| hit.text.ends_with(&note)),
        "the merge tool says where the Output comes from: {:?}",
        d.visible_labels()
    );
    assert_eq!(
        d.enabled("Save and mark resolved"),
        Some(true),
        "Save keeps it"
    );
}

fn saved(d: &mut Driver) {
    d.run_until("the save", |app| {
        jobs_and_their_refresh_done(app) && app.inspector_state.conflict_editor.is_none()
    });
    d.settle();
}

#[test]
fn conflict_save__e2e_a_file_resolved_on_disk_before_it_opens_is_kept() {
    run_isolated!(
        "conflict_save__e2e_a_file_resolved_on_disk_before_it_opens_is_kept",
        |area| {
            let repo = merge_conflict_repo(area);
            fs::write(repo.join("conflict.txt"), RESOLVED_BY_HAND).unwrap();
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "conflict.txt");
            shows_the_disk_text(&d, "conflict.txt", RESOLVED_BY_HAND);
            d.key(Key::S, Modifiers::COMMAND);
            saved(&mut d);
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).unwrap(),
                RESOLVED_BY_HAND
            );
            assert_eq!(
                git_stdout(&repo, &["show", ":conflict.txt"]),
                RESOLVED_BY_HAND,
                "staged as it was resolved"
            );
        }
    );
}

#[test]
fn conflict_save__e2e_the_next_file_resolved_in_another_editor_is_kept() {
    run_isolated!(
        "conflict_save__e2e_the_next_file_resolved_in_another_editor_is_kept",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "a.txt");
            // Resolved elsewhere while the merge tool is on a.txt.
            fs::write(repo.join("b.txt"), "b by hand\n").unwrap();
            d.click_label("Take all of B");
            d.settle();
            d.key(Key::S, Modifiers::COMMAND);
            merge_tool_on(&mut d, "b.txt");
            shows_the_disk_text(&d, "b.txt", "b by hand\n");
            d.key(Key::S, Modifiers::COMMAND);
            saved(&mut d);
            assert_eq!(
                fs::read_to_string(repo.join("b.txt")).unwrap(),
                "b by hand\n"
            );
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "incoming\n"
            );
        }
    );
}

#[test]
fn conflict_save__e2e_a_resolution_rerere_wrote_is_kept() {
    run_isolated!(
        "conflict_save__e2e_a_resolution_rerere_wrote_is_kept",
        |area| {
            // Resolved by hand once with rerere on, then the merge undone: the same merge again
            // has git write that resolution, and leave the file unmerged.
            let repo = merge_conflict_repo(area);
            git(&repo, &["merge", "--abort"]);
            git(&repo, &["config", "rerere.enabled", "true"]);
            git(&repo, &["config", "rerere.autoUpdate", "false"]);
            assert!(!git_output_ok(&repo, &["merge", "incoming"]));
            fs::write(repo.join("conflict.txt"), RESOLVED_BY_HAND).unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "merged by hand"]);
            git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
            assert!(!git_output_ok(&repo, &["merge", "incoming"]));
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).unwrap(),
                RESOLVED_BY_HAND,
                "git wrote the recorded resolution"
            );
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "conflict.txt");
            shows_the_disk_text(&d, "conflict.txt", RESOLVED_BY_HAND);
            d.key(Key::S, Modifiers::COMMAND);
            saved(&mut d);
            assert_eq!(
                git_stdout(&repo, &["show", ":conflict.txt"]),
                RESOLVED_BY_HAND
            );
        }
    );
}

#[test]
fn conflict_save__e2e_a_tick_replaces_the_text_from_disk_and_reset_brings_it_back() {
    run_isolated!(
        "conflict_save__e2e_a_tick_replaces_the_text_from_disk_and_reset_brings_it_back",
        |area| {
            let repo = merge_conflict_repo(area);
            fs::write(repo.join("conflict.txt"), RESOLVED_BY_HAND).unwrap();
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "conflict.txt");
            d.click_label("Take all of B");
            d.settle();
            let editor = d.app.inspector_state.conflict_editor.as_ref().unwrap();
            assert_eq!(
                editor.proposal, "before\nincoming\nafter\n",
                "B replaces it"
            );
            assert!(editor.has_unsaved_work() && !editor.shows_disk_text());
            assert!(
                !d.texts.iter().any(|hit| hit.text.contains("Save keeps it")),
                "the note goes with the text from disk"
            );
            d.app
                .inspector_state
                .conflict_editor
                .as_mut()
                .unwrap()
                .reset_output();
            d.settle();
            shows_the_disk_text(&d, "conflict.txt", RESOLVED_BY_HAND);
        }
    );
}

/// `-merge` in the attributes: git leaves side A on disk with no markers, and side A stays
/// picked for the user.
#[test]
fn conflict_resolve__e2e_a_file_git_left_as_side_a_opens_with_a_picked() {
    run_isolated!(
        "conflict_resolve__e2e_a_file_git_left_as_side_a_opens_with_a_picked",
        |area| {
            let repo = merge_conflict_repo(area);
            git(&repo, &["merge", "--abort"]);
            fs::write(repo.join(".git/info/attributes"), "conflict.txt -merge\n").unwrap();
            assert!(!git_output_ok(&repo, &["merge", "incoming"]));
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "conflict.txt");
            let editor = d.app.inspector_state.conflict_editor.as_ref().unwrap();
            assert!(!editor.shows_disk_text());
            assert_eq!(editor.proposal, "before\ncurrent\nafter\n");
            assert!(
                editor.choices[0]
                    .iter()
                    .all(|pick| pick.side == crate::inspector::conflict_merge::Side::Current)
            );
        }
    );
}

#[test]
fn conflict_save__e2e_a_file_changed_by_another_program_is_asked_about() {
    run_isolated!(
        "conflict_save__e2e_a_file_changed_by_another_program_is_asked_about",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "conflict.txt");
            let changed = |d: &mut Driver| {
                fs::write(repo.join("conflict.txt"), RESOLVED_BY_HAND).unwrap();
                d.click_label("Take all of B");
                d.settle();
                d.click_label("Save and mark resolved");
                d.run_until("the question", |app| {
                    jobs_and_their_refresh_done(app) && app.prompt_modal.is_some()
                });
                d.settle();
                assert_eq!(d.dialog_title().as_deref(), Some("File Changed on Disk"));
                assert_eq!(
                    fs::read_to_string(repo.join("conflict.txt")).unwrap(),
                    RESOLVED_BY_HAND,
                    "nothing written"
                );
                assert!(has_unmerged_files(&repo));
            };

            // Cancel: the picks stay, nothing written.
            changed(&mut d);
            d.click_label("Cancel");
            d.settle();
            let editor = d.app.inspector_state.conflict_editor.as_ref().unwrap();
            assert!(editor.has_unsaved_work(), "the picks stay");

            // Reload from Disk: the file opens again as it is on disk.
            d.click_label("Save and mark resolved");
            d.run_until("the question", |app| {
                jobs_and_their_refresh_done(app) && app.prompt_modal.is_some()
            });
            d.settle();
            d.click_label("Reload from Disk");
            merge_tool_on(&mut d, "conflict.txt");
            d.run_until("the file read again", |app| {
                app.inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| editor.shows_disk_text())
            });
            d.settle();
            shows_the_disk_text(&d, "conflict.txt", RESOLVED_BY_HAND);

            // Overwrite: the file changed goes to the bin, and the Output is written.
            fs::write(repo.join("conflict.txt"), "changed again\n").unwrap();
            d.click_label("Take all of B");
            d.settle();
            d.click_label("Save and mark resolved");
            d.run_until("the question", |app| {
                jobs_and_their_refresh_done(app) && app.prompt_modal.is_some()
            });
            d.settle();
            d.click_label("Overwrite");
            saved(&mut d);
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).unwrap(),
                "before\nincoming\nafter\n"
            );
            assert!(!has_unmerged_files(&repo));
            let binned = files_left(&area.join("trash"))
                .into_iter()
                .find(|left| left.ends_with("conflict.txt"))
                .expect("the file changed is in the bin");
            assert_eq!(
                fs::read_to_string(area.join("trash").join(binned)).unwrap(),
                "changed again\n"
            );
        }
    );
}

/// A Save whose `git add` git refused wrote the Output already: the next Save, with other
/// picks, finds that text on disk and writes, with no *File Changed on Disk* about the merge
/// tool's own write (counter-review of the 0.34 phase 9b).
#[test]
fn conflict_save__e2e_a_save_after_one_git_refused_is_not_asked_about() {
    run_isolated!(
        "conflict_save__e2e_a_save_after_one_git_refused_is_not_asked_about",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "conflict.txt");
            d.click_label("Take all of B");
            d.settle();
            let lock = repo.join(".git/index.lock");
            fs::write(&lock, "").unwrap();
            d.click_label("Save and mark resolved");
            d.run_until("the refusal", jobs_and_their_refresh_done);
            d.settle();
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).unwrap(),
                "before\nincoming\nafter\n",
                "the Output was written, its `git add` refused"
            );
            assert!(d.app.prompt_modal.is_none());
            assert!(has_unmerged_files(&repo));
            fs::remove_file(&lock).unwrap();

            d.click_label("Take all of A");
            d.settle();
            d.click_label("Save and mark resolved");
            saved(&mut d);
            assert!(
                d.app.prompt_modal.is_none(),
                "not asked about its own write"
            );
            assert!(!has_unmerged_files(&repo));
            assert_ne!(
                fs::read_to_string(repo.join("conflict.txt")).unwrap(),
                "before\nincoming\nafter\n",
                "the new picks written"
            );
        }
    );
}

/// A file whose `conflict-marker-size` attribute is 10: git's markers in it are ten long, and
/// the file is still in conflict, not resolved on disk. The merge tool never offers it as "the
/// file as it is on disk", which a Save would stage with its markers (counter-review of the
/// 0.34 phase 9b).
#[test]
fn conflict_resolve__e2e_markers_of_the_files_own_size_are_not_a_resolution() {
    run_isolated!(
        "conflict_resolve__e2e_markers_of_the_files_own_size_are_not_a_resolution",
        |area| {
            let repo = area.join("merge");
            fs::create_dir_all(&repo).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            fs::write(
                repo.join(".gitattributes"),
                "*.txt conflict-marker-size=10\n",
            )
            .unwrap();
            fs::write(repo.join("conflict.txt"), "before\nbase\nafter\n").unwrap();
            git(&repo, &["add", "-A"]);
            git(&repo, &["commit", "-qm", "base"]);
            git(&repo, &["checkout", "-q", "-b", "incoming"]);
            fs::write(repo.join("conflict.txt"), "before\nincoming\nafter\n").unwrap();
            git(&repo, &["commit", "-qam", "incoming change"]);
            git(&repo, &["checkout", "-q", "main"]);
            fs::write(repo.join("conflict.txt"), "before\ncurrent\nafter\n").unwrap();
            git(&repo, &["commit", "-qam", "current change"]);
            let merge = Command::new("git")
                .args(["merge", "incoming"])
                .current_dir(&repo)
                .output()
                .unwrap();
            assert!(!merge.status.success(), "the merge stops at a conflict");
            let written = fs::read_to_string(repo.join("conflict.txt")).unwrap();
            assert!(written.contains("<<<<<<<<<< HEAD"), "ten long: {written}");
            let repo = canonical_path(&repo).unwrap();

            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "conflict.txt");
            let editor = d.app.inspector_state.conflict_editor.as_ref().unwrap();
            assert!(!editor.shows_disk_text(), "still in conflict");
            assert!(
                !editor.proposal.contains("<<<<<<<<<<"),
                "the markers are never offered as the Output: {}",
                editor.proposal
            );
        }
    );
}

/// **File Changed on Disk** answered with the Reflog tab in front (the Save waited in the
/// queue while the user went there): *Overwrite* writes and stages at once, not when the graph
/// comes back (review of the 0.34 phase 9b).
#[test]
fn conflict_save__e2e_overwrite_answered_on_another_tab_writes_at_once() {
    run_isolated!(
        "conflict_save__e2e_overwrite_answered_on_another_tab_writes_at_once",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "conflict.txt");
            fs::write(repo.join("conflict.txt"), RESOLVED_BY_HAND).unwrap();
            d.click_label("Take all of B");
            d.settle();
            d.click_label("Save and mark resolved");
            d.app.active_tab = AppTab::Reflog;
            d.run_until("the question", |app| {
                jobs_and_their_refresh_done(app) && app.prompt_modal.is_some()
            });
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("File Changed on Disk"));
            d.click_label("Overwrite");
            d.run_until("the save", |app| {
                jobs_and_their_refresh_done(app) && app.inspector_state.conflict_editor.is_none()
            });
            assert_eq!(d.app.active_tab, AppTab::Reflog, "still on the Reflog");
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).unwrap(),
                "before\nincoming\nafter\n"
            );
            assert!(!has_unmerged_files(&repo));
        }
    );
}

/// A file merged by hand in another editor with one of git's markers forgotten in it.
const MARKER_FORGOTTEN: &str = "before\nmerged by hand\n>>>>>>> incoming\nafter\n";

/// The merge tool starts from the file on disk, never from side A, whatever is left in it: with
/// a marker forgotten *Save* waits, the line said, and goes on once it is taken out.
#[test]
fn conflict_resolve__e2e_a_marker_forgotten_by_hand_keeps_the_text_and_holds_save() {
    run_isolated!(
        "conflict_resolve__e2e_a_marker_forgotten_by_hand_keeps_the_text_and_holds_save",
        |area| {
            let repo = merge_conflict_repo(area);
            fs::write(repo.join("conflict.txt"), MARKER_FORGOTTEN).unwrap();
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "conflict.txt");
            let editor = d.app.inspector_state.conflict_editor.as_ref().unwrap();
            assert_eq!(editor.proposal, MARKER_FORGOTTEN);
            assert!(editor.shows_disk_text() && !editor.has_unsaved_work());
            assert_eq!(
                editor.marker_left(),
                Some((3, ">>>>>>> incoming".to_string()))
            );
            assert_eq!(d.enabled("Save and mark resolved"), Some(false));
            assert!(
                d.texts.iter().any(|hit| hit.text.contains(
                    "A conflict marker is left at line 3 (>>>>>>> incoming): remove it to save"
                )),
                "{:?}",
                d.visible_labels()
            );
            // The key does not get around the button.
            d.key(Key::S, Modifiers::COMMAND);
            d.run_until("nothing", jobs_and_their_refresh_done);
            assert!(
                status_text(&d.app).starts_with("A conflict marker is left in the Output"),
                "{}",
                status_text(&d.app)
            );
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).unwrap(),
                MARKER_FORGOTTEN
            );
            // Taken out, the rest is saved as it was written.
            let editor = d.app.inspector_state.conflict_editor.as_mut().unwrap();
            editor.proposal = editor.proposal.replace(">>>>>>> incoming\n", "");
            d.settle();
            d.click_label("Save and mark resolved");
            saved(&mut d);
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).unwrap(),
                "before\nmerged by hand\nafter\n"
            );
        }
    );
}

/// The same on **Reload from Disk**, with the merge tool already open: the Output is the file as
/// it was reloaded, not side A.
#[test]
fn conflict_save__e2e_reload_from_disk_shows_the_file_also_with_a_marker_left() {
    run_isolated!(
        "conflict_save__e2e_reload_from_disk_shows_the_file_also_with_a_marker_left",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "conflict.txt");
            fs::write(repo.join("conflict.txt"), MARKER_FORGOTTEN).unwrap();
            d.click_label("Take all of B");
            d.settle();
            d.click_label("Save and mark resolved");
            d.run_until("the question", |app| {
                jobs_and_their_refresh_done(app) && app.prompt_modal.is_some()
            });
            d.settle();
            d.click_label("Reload from Disk");
            d.run_until("the file read again", |app| {
                jobs_and_their_refresh_done(app)
                    && app.prompt_modal.is_none()
                    && app
                        .inspector_state
                        .conflict_editor
                        .as_ref()
                        .is_some_and(|editor| editor.proposal == MARKER_FORGOTTEN)
            });
            d.settle();
            assert_eq!(d.enabled("Save and mark resolved"), Some(false));
        }
    );
}

/// `merge_conflict_repo` with a line picked and one typed in the merge tool, not saved.
fn with_picks_not_saved(area: &Path, tool: &str) -> (PathBuf, Driver, String) {
    let repo = merge_conflict_repo(area);
    let mut config = fill_window_config();
    config.merge_tool_command = tool.into();
    let mut d = Driver::open_with_config(&repo, config);
    merge_tool_on(&mut d, "conflict.txt");
    d.click_label("Take all of B");
    d.settle();
    let editor = d.app.inspector_state.conflict_editor.as_mut().unwrap();
    editor.proposal.push_str("typed by me\n");
    let output = editor.proposal.clone();
    d.settle();
    (repo, d, output)
}

pub(super) fn output(d: &Driver) -> Option<String> {
    let editor = d.app.inspector_state.conflict_editor.as_ref()?;
    Some(editor.proposal.clone())
}

fn tool_closed(d: &mut Driver) {
    d.run_until("the tool to close", |app| {
        jobs_and_their_refresh_done(app)
            && app.prompt_modal.is_none()
            && !status_text(app).starts_with("Waiting for")
            && app
                .inspector_state
                .conflict_editor
                .as_ref()
                .is_none_or(|editor| !editor.external_running)
    });
    d.settle();
}

/// Picks and text not saved: asked about before the external tool opens; *Cancel* and a tool
/// closed without saving leave them as they were, and the file in conflict.
#[test]
fn conflict_open_in_merge_tool__e2e_picks_not_saved_are_asked_about_and_stay() {
    run_isolated!(
        "conflict_open_in_merge_tool__e2e_picks_not_saved_are_asked_about_and_stay",
        |area| {
            let (repo, mut d, mine) = with_picks_not_saved(area, "git --version");
            d.click_label("Open in git");
            d.settle();
            assert_eq!(d.dialog_title().as_deref(), Some("Picks Not Saved"));
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(output(&d).as_ref(), Some(&mine));

            let on_disk = fs::read(repo.join("conflict.txt")).unwrap();
            d.click_label("Open in git");
            d.settle();
            d.click_label("Open the Tool");
            tool_closed(&mut d);
            assert_eq!(output(&d).as_ref(), Some(&mine));
            assert!(has_unmerged_files(&repo), "nothing was resolved");
            assert_eq!(fs::read(repo.join("conflict.txt")).unwrap(), on_disk);
            assert_eq!(
                status_text(&d.app),
                "git closed without saving; 'conflict.txt' is still in conflict"
            );
        }
    );
}

/// The tool that saves a resolution after the question: it takes the place of the picks.
#[test]
fn conflict_open_in_merge_tool__e2e_what_the_tool_saves_after_the_question_is_staged() {
    run_isolated!(
        "conflict_open_in_merge_tool__e2e_what_the_tool_saves_after_the_question_is_staged",
        |area| {
            let tool = "git log -1 --format=tformat:in_the_tool --output=$MERGED";
            let (repo, mut d, _) = with_picks_not_saved(area, tool);
            d.click_label("Open in git");
            d.settle();
            d.click_label("Open the Tool");
            d.run_until("the file staged", |app| {
                jobs_and_their_refresh_done(app) && app.inspector_state.conflict_editor.is_none()
            });
            assert!(!has_unmerged_files(&repo));
            assert_eq!(
                git_stdout(&repo, &["show", ":conflict.txt"]),
                "in_the_tool\n"
            );
        }
    );
}

/// Nothing to lose, nothing asked: no picks, picks in another file's merge tool, or no tool.
#[test]
fn conflict_open_in_merge_tool__e2e_asks_nothing_without_picks_to_lose() {
    run_isolated!(
        "conflict_open_in_merge_tool__e2e_asks_nothing_without_picks_to_lose",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut config = fill_window_config();
            config.merge_tool_command = "git --version".into();
            let mut d = Driver::open_with_config(&repo, config);
            merge_tool_on(&mut d, "a.txt");
            d.click_label("Open in git");
            assert!(d.app.prompt_modal.is_none(), "{:?}", d.dialog_title());
            tool_closed(&mut d);
            assert!(status_text(&d.app).starts_with("git closed without saving"));
            d.click_label("Take all of B");
            d.settle();
            let mine = output(&d);
            d.app.launch_merge_tool("b.txt".into());
            assert!(d.app.prompt_modal.is_none(), "{:?}", d.dialog_title());
            tool_closed(&mut d);
            assert_eq!(output(&d), mine);
            // Nor with no tool to open: the settings, where one is chosen, and the picks stay.
            d.app.launch_merge_tool_with(None, "a.txt".into());
            assert!(d.app.prompt_modal.is_none(), "{:?}", d.dialog_title());
            assert!(status_text(&d.app).starts_with("No merge tool found"));
            assert_eq!(output(&d), mine);
        }
    );
}

/// A revert stopped at a conflict in `conflict.txt`, with `mine.txt` changed; `staged` stages it.
fn revert_stopped_with_other_work(area: &Path, staged: bool) -> PathBuf {
    let repo = area.join("revert");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join("mine.txt"), "committed\n").unwrap();
    for text in ["one\n", "two\n", "three\n"] {
        fs::write(repo.join("conflict.txt"), text).unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", text.trim()]);
    }
    fs::write(repo.join("mine.txt"), "an afternoon of work\n").unwrap();
    assert!(!git_output_ok(&repo, &["revert", "--no-edit", "HEAD~1"]));
    if staged {
        git(&repo, &["add", "mine.txt"]);
    }
    canonical_path(&repo).unwrap()
}

/// *Abort* and *Skip* name what is staged and is not the operation's, move it to the bin, and say
/// so; with nothing of the user's staged they ask as before.
#[test]
fn operation_abort__e2e_names_the_staged_work_and_moves_it_to_the_bin() {
    run_isolated!(
        "operation_abort__e2e_names_the_staged_work_and_moves_it_to_the_bin",
        |area| {
            for skip in [false, true] {
                let area = area.join(format!("{skip}"));
                fs::create_dir_all(&area).unwrap();
                let repo = revert_stopped_with_other_work(&area, true);
                let mut d = Driver::open_with_config(&repo, fill_window_config());
                d.run_until("the revert", |app| {
                    jobs_and_their_refresh_done(app)
                        && app
                            .repo_state
                            .as_ref()
                            .is_some_and(|repo| repo.operation.is_some())
                });
                d.app.ask_leaving_operation("revert".into(), skip);
                let button = if skip { "Skip commit" } else { "Abort revert" };
                d.step(Vec::new());
                d.run_until("the read", |app| {
                    app.reads_pending == 0 && app.prompt_modal.is_some()
                });
                d.settle();
                assert!(
                    d.texts.iter().any(|hit| {
                        hit.text
                            .contains("Thrown away too, as no commit holds it (1 file)")
                            && hit.text.contains("mine.txt")
                    }),
                    "{:?}",
                    d.visible_labels()
                );
                assert_eq!(d.enabled(button), Some(true));
                d.click_label(button);
                d.run_until("the revert to end", |app| {
                    jobs_and_their_refresh_done(app)
                        && app
                            .repo_state
                            .as_ref()
                            .is_some_and(|repo| repo.operation.is_none())
                });
                let bin = ctrlgit_core::trash::bin_name();
                let said = status_text(&d.app);
                assert!(
                    said.contains(&format!(
                        "the changes that were not its own are in the {bin}"
                    )),
                    "{said}"
                );
                assert_eq!(
                    fs::read_to_string(repo.join("mine.txt")).unwrap(),
                    "committed\n"
                );
                let folder = ctrlgit_core::trash::stand_in_folder();
                assert!(
                    files_left(&folder).iter().any(|file| {
                        fs::read_to_string(folder.join(file))
                            .is_ok_and(|text| text == "an afternoon of work\n")
                    }),
                    "in the bin: {:?}",
                    files_left(&folder)
                );
            }

            let area = area.join("nothing");
            fs::create_dir_all(&area).unwrap();
            let repo = revert_stopped_with_other_work(&area, false);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            d.app.ask_leaving_operation("revert".into(), false);
            d.run_until("the read", |app| app.reads_pending == 0);
            d.settle();
            assert!(
                !d.texts.iter().any(|hit| hit.text.contains("Thrown away")),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Abort revert");
            d.run_until("the revert to end", |app| {
                jobs_and_their_refresh_done(app) && status_text(app) == "revert aborted"
            });
            assert_eq!(
                fs::read_to_string(repo.join("mine.txt")).unwrap(),
                "an afternoon of work\n",
                "what is not staged stays"
            );
        }
    );
}

/// The merge tool on `a.txt` of [`two_file_merge_conflict_repo`], with a tag beside; with `picked`
/// all of B is taken and not saved.
pub(super) fn merge_tool_with_picks(area: &Path, picked: bool) -> (PathBuf, Driver) {
    let repo = two_file_merge_conflict_repo(area);
    git(&repo, &["tag", "v1"]);
    let mut d = Driver::open_with_config(&repo, fill_window_config());
    merge_tool_on(&mut d, "a.txt");
    if picked {
        d.click_label("Take all of B");
        d.settle();
    }
    assert_eq!(d.app.merge_picks_unsaved(), picked);
    (repo, d)
}

const PICKS_STAY: &str =
    "Your picks for 'a.txt' are not saved: save them, or close the merge tool to drop them";

/// The merge tool is on screen with what was picked, and the bar says so when `said`.
pub(super) fn assert_picks_on_screen(d: &mut Driver, mine: &Option<String>, way: &str, said: bool) {
    d.settle();
    d.run_until("the reads", jobs_and_their_refresh_done);
    d.settle();
    assert!(
        d.has("Save and mark resolved"),
        "{way}: {:?}",
        d.visible_labels()
    );
    assert_eq!(&output(d), mine, "{way}");
    if said {
        assert_eq!(status_text(&d.app), PICKS_STAY, "{way}");
    }
}

fn click_view_graph(d: &mut Driver) {
    d.click_label("View");
    d.settle();
    let entries = d.widget_matches("Graph");
    let entry = entries
        .iter()
        .map(|widget| widget.center)
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .expect("View > Graph");
    d.click(entry);
}

/// The **Graph** tab, *View → Graph* and the way back from another tab leave the merge tool with
/// picks not saved on screen, and say how to keep or drop them.
#[test]
fn conflict_resolve__e2e_the_graph_tab_keeps_picks_not_saved_on_screen() {
    run_isolated!(
        "conflict_resolve__e2e_the_graph_tab_keeps_picks_not_saved_on_screen",
        |area| {
            let (_, mut d) = merge_tool_with_picks(area, true);
            let mine = output(&d);
            d.click_label("Graph");
            assert_picks_on_screen(&mut d, &mine, "Graph", true);
            click_view_graph(&mut d);
            assert_picks_on_screen(&mut d, &mine, "View, Graph", true);
            for tab in ["Compare", "Reflog"] {
                d.click_label(tab);
                d.settle();
                assert!(!d.has("Save and mark resolved"), "{tab}");
                d.click_label("Graph");
                assert_picks_on_screen(&mut d, &mine, tab, true);
            }
            d.key(Key::Comma, Modifiers::COMMAND);
            d.settle();
            assert!(d.app.active_tab == AppTab::Settings);
            d.click_label("Graph");
            assert_picks_on_screen(&mut d, &mine, "Settings", true);
            d.key(Key::Comma, Modifiers::COMMAND);
            d.settle();
            d.key(Key::Comma, Modifiers::COMMAND);
            assert_picks_on_screen(&mut d, &mine, "Settings and its key", false);
            d.app.execute_palette_command(PaletteCommand::ShowGraph);
            assert_picks_on_screen(&mut d, &mine, "the palette", true);
            // Esc under another view is not said to them, nor is a file opened from one.
            d.click_label("Reflog");
            d.settle();
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert_eq!(output(&d), mine, "Esc in the Reflog");
            d.app
                .open_file_at("a.txt".into(), Some("HEAD".into()), true, None, None);
            assert_picks_on_screen(&mut d, &mine, "a file of a commit", true);
            // Closing it is the way to drop them, as ever.
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.inspector_state.conflict_editor.is_none());
        }
    );
}

/// The merge tool off the screen with its picks (the graph shown by a way of its own): no choice of
/// a commit drops them, and any of them brings it back.
#[test]
fn conflict_resolve__e2e_a_commit_chosen_in_the_graph_keeps_picks_not_saved() {
    run_isolated!(
        "conflict_resolve__e2e_a_commit_chosen_in_the_graph_keeps_picks_not_saved",
        |area| {
            let (repo, mut d) = merge_tool_with_picks(area, true);
            let mine = output(&d);
            let subject = git_stdout(&repo, &["log", "-1", "--format=%s"]);
            let ways = [
                "click",
                "double click",
                "ctrl",
                "shift",
                "down",
                "changes",
                "resolve",
            ];
            for way in ways {
                d.app.inspector_state.selected_file = None;
                d.settle();
                assert!(
                    !d.has("Save and mark resolved"),
                    "{way}: the graph is shown"
                );
                let row = text_rect(&d, subject.trim()).center();
                match way {
                    "click" => d.click(row),
                    "double click" => {
                        pause_clicks(&mut d);
                        d.double_click(row);
                    }
                    "ctrl" => d.modified_click(row, Modifiers::COMMAND),
                    "shift" => d.modified_click(row, Modifiers::SHIFT),
                    "down" => d.key(Key::ArrowDown, Modifiers::NONE),
                    "changes" => d
                        .app
                        .execute_palette_command(PaletteCommand::ShowWorkingChanges),
                    _ => d.click_label("Resolve Conflicts (2)"),
                }
                let said = way != "resolve";
                assert_picks_on_screen(&mut d, &mine, way, said);
                assert_eq!(
                    d.app.selected_hashes.iter().collect::<Vec<_>>(),
                    ["WORKTREE"],
                    "{way}"
                );
            }
        }
    );
}

/// A question about something else, answered: the merge tool stays as it was.
#[test]
fn conflict_resolve__e2e_an_answer_about_something_else_keeps_picks_not_saved() {
    run_isolated!(
        "conflict_resolve__e2e_an_answer_about_something_else_keeps_picks_not_saved",
        |area| {
            let (repo, mut d) = merge_tool_with_picks(area, true);
            let mine = output(&d);
            let root = d.app.repo_root.clone();
            d.app.queue_destructive_in(
                &root,
                DestructiveAction::DeleteTags {
                    names: vec!["v1".into()],
                    remotes_said: String::new(),
                },
                None,
            );
            assert_picks_on_screen(&mut d, &mine, "Delete Tag", false);
            assert_eq!(git_stdout(&repo, &["tag"]), "");
        }
    );
}

/// With nothing to lose the graph shows, a commit is selected and the merge tool goes, as before.
#[test]
fn conflict_resolve__e2e_without_picks_the_graph_shows_as_ever() {
    run_isolated!(
        "conflict_resolve__e2e_without_picks_the_graph_shows_as_ever",
        |area| {
            let (repo, mut d) = merge_tool_with_picks(area, false);
            d.click_label("Graph");
            d.settle();
            assert!(!d.has("Save and mark resolved"), "{:?}", d.visible_labels());
            assert!(!status_text(&d.app).contains("are not saved"));
            let subject = git_stdout(&repo, &["log", "-1", "--format=%s"]);
            let row = text_rect(&d, subject.trim()).center();
            d.click(row);
            d.settle();
            assert!(d.app.inspector_state.conflict_editor.is_none());
            let head = git_stdout(&repo, &["rev-parse", "HEAD"]);
            assert!(d.app.selected_hashes.contains(head.trim()));
        }
    );
}

/// A rebase git was stopped in before it began (*Cancel* at its start): the panel says that only
/// *Abort* ends it, the question what that does, and the changes git had set aside are in the stash.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn operation_abort__e2e_a_rebase_stopped_before_it_began_is_ended() {
    run_isolated!(
        "operation_abort__e2e_a_rebase_stopped_before_it_began_is_ended",
        |area| {
            let repo = fixture_repo(area);
            // As git leaves it: the autostash made, nothing else written yet.
            let stash = git_stdout(&repo, &["stash", "create"]);
            git(&repo, &["reset", "-q", "--hard"]);
            let folder = repo.join(".git/rebase-merge");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("autostash"), stash.trim_end()).unwrap();
            fs::write(repo.join("scratch.txt"), "untracked\n").unwrap();

            let mut d = Driver::open(&repo);
            d.run_until("the rebase", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.operation.is_some())
            });
            d.settle();
            let says = |d: &Driver, words: &str| d.texts.iter().any(|hit| hit.text.contains(words));
            assert!(
                says(
                    &d,
                    "Git has written down only a part of this rebase. Abort ends it. If a terminal is still running it, let it finish."
                ),
                "{:?}",
                d.visible_labels()
            );
            assert!(!says(&d, "ll conflicts resolved"));
            for button in ["Continue Rebase", "Continue Rebase…"] {
                assert_eq!(d.enabled(button), Some(false), "{button}");
            }
            d.click_label("Abort Rebase");
            d.run_until("the read", |app| {
                app.reads_pending == 0 && app.prompt_modal.is_some()
            });
            d.settle();
            assert!(says(&d, "changes Git had set aside go to the stash"));
            assert!(says(&d, "If a terminal is still running this rebase"));
            d.click_label("Abort rebase");
            d.run_until("the rebase to end", |app| {
                jobs_and_their_refresh_done(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.operation.is_none())
            });
            let said = status_text(&d.app);
            assert!(
                said.starts_with(
                    "The rebase was ended, and your uncommitted changes are in the stash"
                ),
                "{said}"
            );
            assert!(crate::app::is_warning_status(&said));
            assert_eq!(git_stdout(&repo, &["stash", "list"]).lines().count(), 1);
        }
    );
}

/// A repository stopped on a merge both sides of `side.txt` changed, git told not to merge it (`-merge`).
fn unmerged_side(area: &Path, theirs: &[u8]) -> std::path::PathBuf {
    let repo = area.join("sides");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
    git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    fs::write(repo.join(".gitattributes"), "side.txt -merge\n").unwrap();
    let commit = |text: &[u8]| {
        fs::write(repo.join("side.txt"), text).unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "side"]);
    };
    commit(b"base\n");
    git(&repo, &["checkout", "-q", "-b", "incoming"]);
    commit(theirs);
    git(&repo, &["checkout", "-q", "main"]);
    commit(b"ours\n");
    assert!(!git_output_ok(&repo, &["merge", "incoming"]));
    canonical_path(&repo).unwrap()
}

/// CONFLICT-2: a side that is not UTF-8 has no lines to tick, whose letters were saved in place of its
/// bytes: it is taken whole, with the button that has git write it.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn conflict_resolve__e2e_a_side_not_utf8_is_taken_with_its_bytes() {
    run_isolated!(
        "conflict_resolve__e2e_a_side_not_utf8_is_taken_with_its_bytes",
        |area| {
            let theirs = b"citt\xe0, perch\xe9\n";
            let repo = unmerged_side(area, theirs);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "side.txt");
            let labels = d.visible_labels();
            let says = |hit: &str| hit.contains("The incoming version is binary or not UTF-8");
            assert!(d.texts.iter().any(|hit| says(&hit.text)), "{labels:?}");
            assert!(!d.has("Take all of B"), "{labels:?}");
            let take = d
                .widgets
                .iter()
                .find(|widget| widget.label.starts_with("Use incoming version"))
                .expect("the button of the whole side")
                .center;
            d.click(take);
            d.run_until("resolved", |app| {
                jobs_and_their_refresh_done(app) && !has_unmerged_files(&repo)
            });
            assert_eq!(fs::read(repo.join("side.txt")).unwrap(), theirs);
        }
    );
}

/// *Take all of B* of a side with `\r\n`, over a file with `\n`: saved with its own.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn conflict_save__e2e_a_side_taken_whole_keeps_its_line_breaks() {
    run_isolated!(
        "conflict_save__e2e_a_side_taken_whole_keeps_its_line_breaks",
        |area| {
            let theirs = b"theirs\r\nmore\r\n";
            let repo = unmerged_side(area, theirs);
            let mut d = Driver::open_with_config(&repo, fill_window_config());
            merge_tool_on(&mut d, "side.txt");
            // Side A is ticked, as the file on disk is it.
            d.click_label("Take all of A");
            d.settle();
            d.click_label("Take all of B");
            d.settle();
            d.click_label("Save and mark resolved");
            saved(&mut d);
            assert_eq!(fs::read(repo.join("side.txt")).unwrap(), theirs);
        }
    );
}
