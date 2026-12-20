//! The terminal, the Git Console, the command palette and AI.
#![allow(non_snake_case)] // Tests named after their card (R11.1).

use super::*;

#[test]
fn e2e_an_answer_the_checks_doubt_says_so_and_asks_before_saving() {
    use ctrlgit_core::ai::{AiConfidence, AiResolution};
    run_isolated!(
        "e2e_an_answer_the_checks_doubt_says_so_and_asks_before_saving",
        |area| {
            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Ollama;
                app.config.ai.model = "stub".into();
                app.config.ai.endpoint = "http://127.0.0.1:9".into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            let working = fs::read_to_string(repo.join("conflict.txt")).expect("read file");
            let answer = AiResolution {
                number: 1,
                text: Some("current invented_call(\n".into()),
                summary: "Sure of it".into(),
                confidence: AiConfidence::High,
            };
            let _ = d
                .app
                .inspector_state
                .conflict_editor
                .as_mut()
                .expect("open")
                .ai_asked(7, 1);
            d.app
                .ai_conflicts_tx
                .send((
                    d.app.repo_root.clone(),
                    "conflict.txt".into(),
                    7,
                    Ok(vec![answer]),
                ))
                .expect("send");
            d.settle();
            assert!(
                d.has("Low confidence (the AI said high confidence)"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has("Nothing of what side B changed is in it"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("invented_call")),
                "{:?}",
                d.visible_labels()
            );

            d.click_label("Save and mark resolved");
            d.settle();
            assert!(matches!(
                &d.app.prompt_modal,
                Some(PromptModal::SaveLowConfidence { answers: 1, .. })
            ));
            assert_eq!(
                fs::read_to_string(repo.join("conflict.txt")).expect("read file"),
                working,
                "nothing was saved"
            );
        },
    );
}

#[test]
fn e2e_what_cannot_go_to_the_ai_is_said_before_any_confirmation() {
    run_isolated!(
        "e2e_what_cannot_go_to_the_ai_is_said_before_any_confirmation",
        |area| {
            let key = format!("-----BEGIN RSA {}-----\n", "PRIVATE KEY");
            let repo = merge_conflict_repo_with(
                area,
                "base\n",
                &format!("{key}one\n"),
                &format!("{key}two\n"),
            );
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Custom;
                app.config.ai.endpoint = "https://llm.example.invalid/v1".into();
                app.config.ai.api_key = "key".into();
            });
            d.run_until("the merge to be detected", in_merge_with_conflicts);
            d.settle();
            d.click_label("C conflict.txt");
            d.settle();
            d.click_label("Auto-resolve with AI");
            d.settle();
            assert!(
                d.app.prompt_modal.is_none(),
                "no question about what cannot go"
            );
            assert!(
                status_text(&d.app).contains("Nothing was sent"),
                "{}",
                status_text(&d.app)
            );
            assert!(
                !d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("open")
                    .ai_running()
            );
        },
    );
}

#[cfg(unix)]
#[test]
fn e2e_antigravity_is_named_with_the_tools_it_keeps_before_anything_goes() {
    use std::os::unix::fs::PermissionsExt;
    run_isolated!(
        "e2e_antigravity_is_named_with_the_tools_it_keeps_before_anything_goes",
        |area| {
            // A stand-in, where the isolated app looks for the CLIs: never the real one.
            let agy = cli_folder(area).join("agy");
            fs::write(&agy, "#!/bin/sh\nexit 1\n").expect("write the stand-in");
            fs::set_permissions(&agy, fs::Permissions::from_mode(0o755)).expect("make it run");

            let repo = merge_conflict_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Antigravity;
                app.config.ai.model = "gemini-3.8-flash-medium".into();
                app.config.ai.endpoint = "cli://agy".into();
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
                send.who.starts_with("Antigravity CLI (Google)"),
                "{}",
                send.who
            );
            assert!(!send.local);
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains("keeps web search")),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(
                !d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("open")
                    .ai_running(),
                "Cancel sends nothing"
            );

            // Its note is long, and wraps: it does not widen the page and push the fields away.
            d.key(Key::Comma, Modifiers::CTRL);
            d.settle();
            d.click_label("AI Assistant");
            d.settle();
            let note = d
                .texts
                .iter()
                .find(|hit| hit.text.starts_with("Goes to Antigravity"))
                .expect("the note");
            assert!(
                note.rect.right() <= d.viewport.x,
                "{:?} in {:?}",
                note.rect,
                d.viewport
            );
        },
    );
}

#[test]
fn e2e_console_resize_handle_stays_reachable_at_minimum_height() {
    run_isolated!(
        "e2e_console_resize_handle_stays_reachable_at_minimum_height",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            // A failed fetch fills the details pane with its badge, cwd/cmd card and stderr.
            ctrlgit_core::log_git_command(
                &repo,
                &["fetch", "--all", "--prune"],
                1067,
                false,
                Some(1),
                "",
                "fatal: unable to access remote",
            );
            d.key(Key::J, Modifiers::CTRL);
            d.settle_until_still();
            assert!(d.app.console_state.is_open);
            // The resize handle is the first thing at the top of the drawer.
            let drawer_top = |d: &Driver| {
                d.texts
                    .iter()
                    .find(|hit| hit.text == "Git Console")
                    .map(|hit| hit.clip.min.y)
                    .expect("console title")
            };
            let x = VIEWPORT.x / 2.0;

            // Shrink to the minimum: the contents are taller than that and used to push the
            // panel's top edge, with the handle, under the graph.
            let handle_y = drawer_top(&d) + 3.0;
            d.drag(pos2(x, handle_y), pos2(x, VIEWPORT.y));
            let min_height = d.app.console_state.height;
            assert_eq!(min_height, 140.0);

            // The panels above stop where the drawer starts instead of covering its top edge.
            let top = drawer_top(&d);
            for hit in d.texts.iter().filter(|hit| hit.clip.min.y < top) {
                assert!(
                    hit.clip.max.y <= top + 1.0,
                    "{:?} is drawn down to {} over the drawer starting at {top}",
                    hit.text,
                    hit.clip.max.y
                );
            }

            // The handle is still where the drawer's top edge is, so it can be grown back.
            let handle_y = top + 3.0;
            d.drag(pos2(x, handle_y), pos2(x, handle_y - 100.0));
            assert!(
                (d.app.console_state.height - (min_height + 100.0)).abs() < 2.0,
                "grew to {}",
                d.app.console_state.height
            );
        },
    );
}

/// A failure in the status bar stays readable: hovered, it shows the whole message, and a click
/// opens the Git Console with the command's output.
#[test]
fn e2e_a_failure_in_the_status_bar_opens_the_git_console() {
    run_isolated!(
        "e2e_a_failure_in_the_status_bar_opens_the_git_console",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.console_state.is_open = false;
            d.app.set_status("Push failed: Git error: Unable to push locked files:\n* a.psd - Alice (refs: main)");
            d.settle();
            let shown = "Push failed: Git error: Unable to push locked files: · * a.psd - Alice (refs: main)";
            assert!(
                d.has(shown),
                "the lines of the message are joined in the badge"
            );
            d.click_label(shown);
            assert!(
                d.app.console_state.is_open,
                "a click on a failure opens the console"
            );

            d.app.console_state.is_open = false;
            d.app.set_status("Push completed");
            d.settle();
            d.click_label("Push completed");
            assert!(!d.app.console_state.is_open, "other news is only news");
        },
    );
}

/// Every copy says what it copied: the console's four buttons and *Copy Commit Hash* of a file's
/// history copied in silence (the targeted review of 0.33, minor 23).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_context_menus__e2e_the_console_and_a_file_s_history_say_what_they_copied() {
    run_isolated!(
        "app_context_menus__e2e_the_console_and_a_file_s_history_say_what_they_copied",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            let root = d.app.repo_root.clone();
            ctrlgit_core::git::exec::git_exec(&root, &["rev-parse", "--verify", "no-such-ref"])
                .expect_err("a command with an error output");
            ctrlgit_core::git::exec::git_exec(&root, &["rev-parse", "HEAD"])
                .expect("one with output");
            d.app.console_state.is_open = true;
            d.app.console_state.height = 500.0;
            d.settle();
            for (command, button, copied, said) in [
                (
                    "git rev-parse HEAD",
                    "Copy Command",
                    "rev-parse HEAD",
                    "Copied the command",
                ),
                (
                    "git rev-parse HEAD",
                    "Copy STDOUT",
                    "",
                    "Copied the command's STDOUT",
                ),
                (
                    "git rev-parse --verify no-such-ref",
                    "Copy STDERR",
                    "fatal:",
                    "Copied the command's STDERR",
                ),
                (
                    "git rev-parse HEAD",
                    "Copy Log",
                    "no-such-ref",
                    "Copied the log",
                ),
            ] {
                d.click_label(command);
                d.settle();
                d.copied = None;
                d.click_label(button);
                d.settle();
                assert!(
                    d.copied
                        .as_deref()
                        .is_some_and(|text| text.contains(copied)),
                    "{button}: {:?}",
                    d.copied
                );
                assert_eq!(status_text(&d.app), said);
            }

            d.app.console_state.is_open = false;
            d.settle();
            d.click_label("b.txt");
            d.run_until("the diff", |app| app.inspector_state.diff_content.is_some());
            d.click_label("File History");
            d.run_until("the history", |app| {
                app.file_history
                    .as_ref()
                    .is_some_and(|h| matches!(&h.entries, Some(Ok(_))) && h.diff.is_some())
            });
            d.settle();
            let hash = d
                .app
                .file_history
                .as_ref()
                .unwrap()
                .selected_entry()
                .unwrap()
                .hash
                .clone();
            let subject = git_stdout(&repo, &["log", "-1", "--format=%s", &hash]);
            d.context_click_label(subject.trim());
            d.settle();
            d.click_label("Copy Commit Hash");
            d.settle();
            assert_eq!(d.copied.as_deref(), Some(hash.as_str()));
            assert_eq!(
                status_text(&d.app),
                format!("Copied the commit hash: {hash}")
            );
        },
    );
}

/// The button of two commits compared copies a range, and says so.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_context_menus__e2e_the_range_of_two_commits_says_it_is_one() {
    run_isolated!(
        "app_context_menus__e2e_the_range_of_two_commits_says_it_is_one",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            super::rewrite::select_rows(&mut d, &repo, &[("HEAD", "second"), ("HEAD~1", "base")]);
            d.run_until("the comparison", |app| app.multi_commit_detail.is_some());
            d.settle();
            let rev = |name| super::rewrite::rev(&repo, name);
            let (base, target) = (rev("HEAD~1"), rev("HEAD"));
            d.click_label(&format!("{}..{}", &base[..6], &target[..6]));
            d.settle();
            let range = format!("{base}..{target}");
            assert_eq!(d.copied.as_deref(), Some(range.as_str()));
            assert_eq!(
                status_text(&d.app),
                format!("Copied the commit range: {range}")
            );
        }
    );
}

/// Ctrl+P listed the repository's files with git on the interface's thread at its first
/// opening (37 ms with 80 000 files here, seconds under an antivirus) and never again, so a
/// file added later could not be found. The files are listed on a thread at every opening now.
#[test]
fn e2e_the_file_palette_lists_files_on_a_thread_at_every_opening() {
    run_isolated!(
        "e2e_the_file_palette_lists_files_on_a_thread_at_every_opening",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let root = d.app.repo_root.clone();
            let search = |d: &mut Driver, query: &str| {
                d.app.command_palette.query = query.into();
                d.settle();
                d.app.command_palette.matching_files.clone()
            };

            d.app.command_palette.open(PaletteMode::Files, &root);
            assert!(
                d.app.command_palette.cached_files.is_empty()
                    && d.app.command_palette.files_loading(),
                "the opening does not wait for git"
            );
            d.step(Vec::new());
            d.run_until("the files", |app| !app.command_palette.files_loading());
            assert_eq!(search(&mut d, "c.txt"), vec!["dir/c.txt".to_string()]);
            d.app.command_palette.close();

            fs::write(repo.join("added_later.txt"), "new\n").expect("write file");
            git(&repo, &["add", "added_later.txt"]);
            d.app.command_palette.open(PaletteMode::Files, &root);
            assert!(
                !d.app.command_palette.cached_files.is_empty(),
                "the last list is searched meanwhile"
            );
            d.run_until("the files again", |app| {
                !app.command_palette.files_loading()
            });
            assert_eq!(
                search(&mut d, "added_later"),
                vec!["added_later.txt".to_string()]
            );
        },
    );
}

/// Ctrl+Shift+P with its `>` taken away searches the files, but only Ctrl+P listed them: the
/// list of the last Ctrl+P was searched (a file added since was not found), and in a repository
/// where Ctrl+P never opened the palette said *No matching results*. The files are listed then,
/// on a thread, once for the opening.
#[test]
fn e2e_the_command_palette_without_its_prompt_lists_the_files() {
    run_isolated!(
        "e2e_the_command_palette_without_its_prompt_lists_the_files",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            let to_files = |d: &mut Driver, name: &str| {
                super::palette::palette_with(d, "");
                assert_eq!(d.app.command_palette.query, "> ");
                d.key(Key::Backspace, Modifiers::NONE);
                d.key(Key::Backspace, Modifiers::NONE);
                d.type_text(name);
                d.settle();
                assert_eq!(d.app.command_palette.query, name);
            };

            // Never opened with Ctrl+P.
            to_files(&mut d, "c.txt");
            d.run_until("the files", |app| !app.command_palette.files_loading());
            d.settle();
            assert_eq!(
                d.app.command_palette.matching_files,
                vec!["dir/c.txt".to_string()]
            );
            assert!(!d.has("No matching results"), "{:?}", d.visible_labels());
            // Once for the opening: the prompt back and away again lists nothing more.
            d.app.command_palette.query = "> stage".into();
            d.settle();
            d.app.command_palette.query = "c.txt".into();
            d.settle();
            assert!(!d.app.command_palette.files_loading());
            d.key(Key::Escape, Modifiers::NONE);
            assert!(!d.app.command_palette.is_open);

            // A file added after that opening is found at the next one.
            fs::write(repo.join("added_later.txt"), "new\n").expect("write file");
            git(&repo, &["add", "added_later.txt"]);
            to_files(&mut d, "added_later");
            d.run_until("the files again", |app| {
                !app.command_palette.files_loading()
            });
            d.settle();
            assert_eq!(
                d.app.command_palette.matching_files,
                vec!["added_later.txt".to_string()]
            );
        },
    );
}

#[test]
fn e2e_the_status_bar_terminal_runs_a_shell_in_the_repository_over_the_graph() {
    run_isolated!(
        "e2e_the_status_bar_terminal_runs_a_shell_in_the_repository_over_the_graph",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.console_state.is_open = true;
            d.settle();

            // The status bar's Terminal, not the toolbar's one that opens the system terminal.
            let status_bar_terminal = d
                .widget_matches("Terminal")
                .into_iter()
                .map(|w| w.center)
                .find(|c| c.y > VIEWPORT.y - 60.0)
                .expect("a Terminal button in the status bar");
            d.click(status_bar_terminal);
            d.run_until("the shell to start", |app| {
                app.terminal_state.screen_text().is_some()
            });
            assert!(
                !d.app.console_state.is_open,
                "the terminal takes the console's place"
            );
            let root = d.app.repo_root.clone();
            assert_eq!(
                d.app.terminal_state.session_cwd(),
                Some(root.as_str()),
                "in the repository root"
            );
            assert!(
                d.ctx.memory(|m| m.has_focus(TerminalDrawerState::id())),
                "the terminal has the keyboard as soon as it opens"
            );

            // Keys go to the shell, not to CtrlGit's shortcuts.
            d.type_text("echo ctrlgit-terminal-ok");
            d.key(Key::Enter, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            d.run_until("the shell to echo", |app| {
                app.terminal_state
                    .screen_text()
                    .is_some_and(|t| t.matches("ctrlgit-terminal-ok").count() >= 2)
            });
            assert!(
                d.app.terminal_state.is_open,
                "Escape reaches the shell and leaves the terminal open"
            );

            d.click_label("Hide the terminal");
            assert!(!d.app.terminal_state.is_open, "the X hides it");
            assert_eq!(
                d.app.terminal_state.shell_count(),
                (1, 1),
                "the shell goes on running"
            );
            d.settle_until_still();
            assert!(!d.has("Hide the terminal"), "it slid away");
        },
    );
}

#[cfg(unix)]
#[test]
fn e2e_terminals_keep_running_across_repositories_until_killed() {
    run_isolated!(
        "e2e_terminals_keep_running_across_repositories_until_killed",
        |area| {
            let repo = fixture_repo(area);
            let other = fixture_repo(&area.join("other"));
            let mut d = Driver::open(&repo);
            let root = d.app.repo_root.clone();

            open_terminal_drawer(&mut d);
            run_in_terminal(&mut d, "x=first-shell; echo mark-$((1+1))", "mark-2");

            // A second shell, beside the first one.
            d.click_label("New terminal");
            d.run_until("the second shell", |app| {
                app.terminal_state.shell_count() == (2, 2)
            });
            run_in_terminal(&mut d, "x=second-shell; echo mark-$((2+1))", "mark-3");

            // Another repository: its own shell, with the others still running behind it.
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root != root)
            });
            d.run_until("a shell for it", |app| {
                app.terminal_state.shell_count() == (1, 3)
            });
            let other_root = d.app.repo_root.clone();
            assert_eq!(
                d.app.terminal_state.session_cwd(),
                Some(other_root.as_str())
            );
            run_in_terminal(&mut d, "echo mark-$((3+1))", "mark-4");

            // Back: the shell last used, with what it remembers.
            d.app.open_repository(root.clone());
            d.run_until("the repository again", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root == root)
            });
            d.run_until("its shells", |app| {
                app.terminal_state.shell_count() == (2, 3)
            });
            assert_eq!(d.app.terminal_state.session_cwd(), Some(root.as_str()));
            run_in_terminal(&mut d, "echo $x-$((4+1))", "second-shell-5");

            // Hiding kills nothing, and the first shell is one click away.
            d.click_label("Hide the terminal");
            assert_eq!(d.app.terminal_state.shell_count(), (2, 3));
            open_terminal_drawer(&mut d);
            d.click_label("Terminal 1");
            d.settle();
            run_in_terminal(&mut d, "echo $x-$((5+1))", "first-shell-6");

            // Kill ends the shell in view and shows the one used before it.
            d.click_label("Kill the terminal");
            d.run_until("the first shell to go", |app| {
                app.terminal_state.shell_count() == (1, 2)
            });
            run_in_terminal(&mut d, "echo $x-$((6+1))", "second-shell-7");

            // Each tab kills its own shell, the one in view or not.
            d.click_label("New terminal");
            d.run_until("the third shell", |app| {
                app.terminal_state.shell_count() == (2, 3)
            });
            d.settle();
            assert!(
                d.has("Terminal 2") && d.has("Terminal 3"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(d.layout_problems(), Vec::<String>::new());
            d.click_label("Kill Terminal 2");
            d.run_until("the second shell to go", |app| {
                app.terminal_state.shell_count() == (1, 2)
            });
            d.settle();
            assert!(
                !d.has("Terminal 2") && d.has("Terminal 3"),
                "{:?}",
                d.visible_labels()
            );

            // The last one of a repository takes the drawer with it, and no new shell starts.
            d.click_label("Kill the terminal");
            d.run_until("the last shell to go", |app| {
                app.terminal_state.shell_count() == (0, 1)
            });
            assert!(!d.app.terminal_state.is_open);
            d.settle_until_still();
            assert_eq!(
                d.app.terminal_state.shell_count(),
                (0, 1),
                "the other repository's shell lives on"
            );
        },
    );
}

#[cfg(unix)]
#[test]
fn e2e_closing_ctrlgit_ends_the_terminals_of_every_repository() {
    run_isolated!(
        "e2e_closing_ctrlgit_ends_the_terminals_of_every_repository",
        |area| {
            let repo = fixture_repo(area);
            let other = fixture_repo(&area.join("other"));
            let pid_file = area.join("shells");
            let write_pid = format!("echo $$ >> '{}'; echo mark-$((1+1))", pid_file.display());
            let mut d = Driver::open(&repo);
            let root = d.app.repo_root.clone();

            open_terminal_drawer(&mut d);
            run_in_terminal(&mut d, &write_pid, "mark-2");
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.root != root)
            });
            d.run_until("a shell for it", |app| {
                app.terminal_state.shell_count() == (1, 2)
            });
            run_in_terminal(&mut d, &write_pid, "mark-2");

            let pids = fs::read_to_string(&pid_file).expect("the shells' process ids");
            let pids: Vec<&str> = pids.lines().collect();
            assert_eq!(pids.len(), 2);
            let alive = |pid: &str| std::path::Path::new("/proc").join(pid).exists();
            if cfg!(target_os = "linux") {
                assert!(pids.iter().all(|pid| alive(pid)));
            }

            drop(d);

            if cfg!(target_os = "linux") {
                for pid in pids {
                    assert!(!alive(pid), "shell {pid} ended with the window");
                }
            }
        },
    );
}

#[test]
fn e2e_command_palette_and_quick_file_open() {
    run_isolated!("e2e_command_palette_and_quick_file_open", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        d.settle();

        // 1. Press Ctrl+P to open quick file search
        d.key(Key::P, Modifiers::CTRL);
        assert!(
            d.app.command_palette.is_open,
            "Command palette should open on Ctrl+P"
        );
        assert_eq!(d.app.command_palette.mode, PaletteMode::Files);
        // The files come from a thread: on Windows git takes longer than the frames of a key.
        d.run_until("the files", |app| !app.command_palette.files_loading());
        d.settle();
        assert!(
            d.has("a.txt"),
            "Should show tracked file a.txt: {:?}",
            d.visible_labels()
        );

        // Filter files for 'b.txt'
        d.type_text("b.txt");
        d.settle();

        // Press Enter to open the selected file
        d.key(Key::Enter, Modifiers::NONE);

        assert!(
            !d.app.command_palette.is_open,
            "Command palette should close after selection"
        );
        assert_eq!(
            d.app.editor_file_path.as_deref(),
            Some("dir/b.txt"),
            "Editor should open dir/b.txt"
        );

        // 2. Press Ctrl+Shift+P to open Command Palette
        d.key(
            Key::P,
            Modifiers {
                ctrl: true,
                shift: true,
                ..Default::default()
            },
        );

        assert!(
            d.app.command_palette.is_open,
            "Command palette should open on Ctrl+Shift+P"
        );
        assert_eq!(d.app.command_palette.mode, PaletteMode::Commands);
        assert!(
            d.has("Git: Stage All Changes"),
            "Should list commands: {:?}",
            d.visible_labels()
        );
        // The fixture has no remote: with nothing typed, what can't run is listed after what can
        // (interface review of 0.33, C5)...
        let rows = &d.app.command_palette.matching_commands;
        let fetch = rows
            .iter()
            .position(|row| row.command == PaletteCommand::Fetch)
            .expect("Fetch is listed with nothing typed");
        assert_eq!(
            rows[fetch].unavailable,
            Some("This repository has no remote")
        );
        assert!(rows[fetch..].iter().all(|row| row.unavailable.is_some()));
        // ...a search finds it, dimmed with the reason, and choosing it only says why.
        d.type_text("fetch all");
        d.settle();
        assert!(d.has("Git: Fetch All Remotes"), "{:?}", d.visible_labels());
        assert!(d.has("This repository has no remote"));
        let fetch = d
            .app
            .command_palette
            .matching_commands
            .iter()
            .position(|row| row.command == PaletteCommand::Fetch)
            .expect("Fetch is found");
        let first_dimmed = d
            .app
            .command_palette
            .matching_commands
            .iter()
            .position(|row| row.unavailable.is_some());
        assert_eq!(first_dimmed, Some(fetch), "what can run comes first");
        d.app.command_palette.selected_index = fetch;
        d.key(Key::Enter, Modifiers::NONE);
        assert!(
            d.app.command_palette.is_open,
            "a command that can't run keeps the palette"
        );
        assert_eq!(
            d.app.command_palette.notice,
            Some("This repository has no remote")
        );

        // Filter for terminal
        d.app.command_palette.query = "> toggle terminal".into();
        d.settle();

        // Press Enter to toggle terminal drawer
        assert!(!d.app.terminal_state.is_open);
        d.key(Key::Enter, Modifiers::NONE);

        assert!(
            !d.app.command_palette.is_open,
            "Command palette should close after execution"
        );
        assert!(
            d.app.terminal_state.is_open,
            "Terminal drawer should be opened by command"
        );

        // 3. Test Escape closes palette without executing. The terminal has the keys (its
        // Ctrl+P is the shell's): Ctrl+` closes it first.
        d.key(Key::Backtick, Modifiers::CTRL);
        d.settle();
        assert!(!d.app.terminal_state.is_open);
        d.key(Key::P, Modifiers::CTRL);
        assert!(d.app.command_palette.is_open);

        d.key(Key::Escape, Modifiers::NONE);
        assert!(
            !d.app.command_palette.is_open,
            "Escape should close palette"
        );
    });
}

#[test]
fn e2e_ai_commit_assistant_config_and_actions() {
    run_isolated!("e2e_ai_commit_assistant_config_and_actions", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);

        // 1. Verify the AI Assistant settings category exists
        d.key(Key::Comma, Modifiers::CTRL);
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Settings);

        d.click_label("AI Assistant");
        d.settle();
        assert!(
            d.has("AI Provider & Model"),
            "AI settings page must show provider header: {:?}",
            d.visible_labels()
        );
        assert!(d.has("Ollama (Local Offline)"), "must show Ollama option");
        assert!(d.has("OpenAI / Codex"), "must show OpenAI option");
        assert!(d.has("GitHub Copilot"), "must show Copilot option");
        assert!(d.has("Anthropic Claude"), "must show Claude option");
        assert!(d.has("Google Gemini"), "must show Gemini option");
        assert!(d.has("Custom Endpoint / BYOK"), "must show BYOK option");
        // The whole page in the window: what scrolled away is not drawn.
        let window = d.viewport;
        d.viewport.y = 2400.0;
        d.settle();
        let on_the_page = |d: &Driver, label: &str| d.texts.iter().any(|hit| hit.text == label);
        for label in [
            "Text Sent, at Most",
            "Wait for Each Request",
            "Diff Sent, at Most",
            "Wait for an Answer",
        ] {
            assert!(on_the_page(&d, label), "{label}");
        }

        // What a request is told shows only where a request goes: Ollama takes all of it, the
        // API of Anthropic no temperature, and a CLI none of that.
        d.click_label("Ollama (Local Offline)");
        d.settle();
        for label in ["API Endpoint URL", "Max Response Tokens", "Temperature"] {
            assert!(on_the_page(&d, label), "{label}");
        }
        d.app.config.ai.provider = ctrlgit_core::AiProvider::Claude;
        d.app.config.ai.api_key = "sk-test".into();
        d.settle();
        assert!(on_the_page(&d, "Max Response Tokens") && !on_the_page(&d, "Temperature"));
        d.app.config.ai.api_key = String::new();
        d.app.config.ai.provider = ctrlgit_core::AiProvider::Copilot;
        d.settle();
        for label in ["API Endpoint URL", "Max Response Tokens", "Temperature"] {
            assert!(!on_the_page(&d, label), "{label}");
        }
        d.app.config.ai.provider = ctrlgit_core::AiProvider::Ollama;
        d.viewport = window;
        d.settle();

        // 2. Select Claude provider
        d.click_label("Anthropic Claude");
        d.settle();
        assert_eq!(d.app.config.ai.provider, ctrlgit_core::AiProvider::Claude);
        assert_eq!(
            d.app.config.ai.model, "",
            "the CLI's own, or one of its list"
        );
        assert_eq!(d.app.config.ai.endpoint, "https://api.anthropic.com/v1");

        // 3. Return to graph and verify Inspector button
        d.key(Key::Escape, Modifiers::NONE);
        d.settle();
        assert_eq!(d.app.active_tab, AppTab::Graph);

        // Stage a file change
        fs::write(
            repo.join("ai_feature.txt"),
            "new content for AI commit message\n",
        )
        .unwrap();
        git(&repo, &["add", "ai_feature.txt"]);
        d.app.refresh_state();
        d.settle();

        // Verify Inspector button ✨ AI Generate
        assert!(
            d.has("\u{E6A2} AI Generate"),
            "WIP commit box must show \u{E6A2} AI Generate button: {:?}",
            d.visible_labels()
        );

        // Test prompt formatting & message splitting
        let staged_diff = "diff --git a/ai_feature.txt b/ai_feature.txt\n+new content\n";
        let (sys, user) =
            ctrlgit_core::ai::build_commit_prompt(d.app.config.ai.prompt_style, staged_diff);
        assert!(sys.contains("Conventional Commits"));
        assert!(user.contains("ai_feature.txt"));

        // Simulate incoming response on channel
        let mock_summary = "feat(ai): integrate multi-provider AI commit assistant";
        let mock_desc = "- Support Ollama, OpenAI, Claude, Gemini, BYOK\n- Add Settings menu";
        d.app
            .ai_commit_tx
            .send((
                d.app.repo_root.clone(),
                crate::app::AiCommitAnswer::Message(Ok((
                    mock_summary.to_string(),
                    mock_desc.to_string(),
                ))),
            ))
            .unwrap();
        d.settle();

        assert_eq!(d.app.inspector_state.commit_message, mock_summary);
        assert_eq!(d.app.inspector_state.commit_description, mock_desc);
        assert!(!d.app.ai_generating);
    });
}

/// A stand-in for Ollama on this computer: answers every request with a commit message, and
/// counts them.
fn ollama_stub() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = asked.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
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
            let answer =
                r#"{"response":"feat: answer of the stub\n\nWritten by the test's Ollama."}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    (base, asked)
}

/// The switches of Settings → AI Assistant: off, no AI button shows and the palette says why;
/// on, a commit message asks first what goes and to whom (nothing leaves before), and with
/// *Ask before sending* off it goes at once.
#[test]
fn e2e_ai_switches_hide_the_buttons_and_every_send_is_confirmed_first() {
    run_isolated!(
        "e2e_ai_switches_hide_the_buttons_and_every_send_is_confirmed_first",
        |area| {
            use crate::modals::command_palette::PaletteCommand;
            use std::sync::atomic::Ordering;
            let (endpoint, asked) = ollama_stub();
            let repo = fixture_repo(area);
            git(&repo, &["add", "dir/b.txt"]);
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::AiProvider::Ollama;
                app.config.ai.endpoint = endpoint.clone();
                app.config.ai.model = "stub-model".into();
            });
            d.settle();
            assert!(d.has("\u{E6A2} AI Generate"), "{:?}", d.visible_labels());

            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("AI Assistant");
            d.settle();
            for row in [
                "Use AI",
                "AI commit messages",
                "Auto-resolve conflicts with AI",
                "Ask before sending",
            ] {
                assert!(d.has(row), "{row}: {:?}", d.visible_labels());
            }
            d.click_label("Use AI");
            assert!(!d.app.config.ai.enabled);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(!d.has("\u{E6A2} AI Generate"), "no AI button with AI off");
            assert!(
                PaletteCommand::AiGenerateCommitMessage
                    .unavailable(&d.app.palette_context())
                    .is_some_and(|why| why.starts_with("AI is off"))
            );
            d.app.trigger_ai_commit_generation();
            assert!(!d.app.ai_generating);

            // Commit messages alone off: the same.
            d.app.config.ai.enabled = true;
            d.app.config.ai.commit_messages = false;
            d.settle();
            assert!(!d.has("\u{E6A2} AI Generate"));
            d.app.config.ai.commit_messages = true;
            d.settle();

            // On, asking first: what goes is shown, and nothing went yet.
            d.click_label("\u{E6A2} AI Generate");
            d.run_until("the question", |app| {
                matches!(app.prompt_modal, Some(PromptModal::SendCommitToAi { .. }))
            });
            d.settle();
            assert!(
                d.has("Show exactly what is sent"),
                "{:?}",
                d.visible_labels()
            );
            assert_eq!(asked.load(Ordering::SeqCst), 0, "nothing before the answer");
            d.click_label("Cancel");
            d.settle();
            assert_eq!(asked.load(Ordering::SeqCst), 0, "nothing after Cancel");

            // Without asking: it goes at once, and the message comes back.
            d.app
                .execute_palette_command(PaletteCommand::ToggleAiAskBeforeSending);
            assert!(!d.app.config.ai.ask_before_sending);
            d.click_label("\u{E6A2} AI Generate");
            d.run_until("the message of the stub", |app| {
                app.inspector_state
                    .commit_message
                    .contains("answer of the stub")
            });
            assert!(d.app.prompt_modal.is_none());
            assert_eq!(asked.load(Ordering::SeqCst), 1);
        }
    );
}

/// A stand-in for Ollama on this computer that lists two models and answers a commit message,
/// writing down the path and body of each request.
fn ollama_listing_stub() -> (
    String,
    std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>,
) {
    use std::io::{BufRead, BufReader, Read, Write};
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = asked.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().expect("stream"));
            let mut length = 0usize;
            let mut line = String::new();
            reader.read_line(&mut line).unwrap_or(0);
            let path = line
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_string();
            line.clear();
            while reader.read_line(&mut line).unwrap_or(0) > 0 && !line.trim().is_empty() {
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
                line.clear();
            }
            let mut body = vec![0; length];
            let _ = reader.read_exact(&mut body);
            let answer = if path == "/api/tags" {
                r#"{"models":[{"name":"qwen3:8b","model":"qwen3:8b"},{"name":"gemma4:e2b","model":"gemma4:e2b"}]}"#
            } else {
                r#"{"response":"feat: answer of the stub\n\nWritten by the test's Ollama."}"#
            };
            log.lock()
                .expect("the log")
                .push((path, String::from_utf8_lossy(&body).into_owned()));
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
        }
    });
    (base, asked)
}

/// No model for an API that wants one is said before anything goes; the list of the models is
/// asked of the provider when it is opened, not when the page is, and kept for the session; a
/// model chosen from it or typed goes to the provider as it is.
#[test]
fn ai_models__e2e_the_list_comes_from_the_provider_and_the_name_goes_as_it_is() {
    run_isolated!(
        "ai_models__e2e_the_list_comes_from_the_provider_and_the_name_goes_as_it_is",
        |area| {
            use crate::modals::command_palette::PaletteCommand;
            let (endpoint, asked) = ollama_listing_stub();
            let paths = || {
                asked
                    .lock()
                    .expect("the log")
                    .iter()
                    .map(|(path, _)| path.clone())
                    .collect::<Vec<_>>()
            };
            let repo = fixture_repo(area);
            git(&repo, &["add", "dir/b.txt"]);
            let mut d = Driver::open_with(&repo, |app| {
                app.config.ai.provider = ctrlgit_core::AiProvider::Ollama;
                app.config.ai.endpoint = endpoint.clone();
                app.config.ai.model = String::new();
                app.config.ai.ask_before_sending = false;
            });
            d.settle();

            // No model: said on the button and in the palette, and nothing goes.
            assert_eq!(d.enabled("\u{E6A2} AI Generate"), Some(false));
            assert!(
                PaletteCommand::AiGenerateCommitMessage
                    .unavailable(&d.app.palette_context())
                    .is_some_and(|why| why.starts_with("No model is chosen for Ollama")),
            );

            // Opening the page asks nobody. The whole page in the window: what scrolled away is
            // not drawn.
            d.viewport.y = 2400.0;
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("AI Assistant");
            d.settle();
            assert!(
                d.has_text_starting_with("No model is chosen for Ollama"),
                "{:?}",
                d.visible_labels()
            );
            assert!(paths().is_empty(), "{:?}", paths());

            // Opening the list asks the provider, once for the session.
            d.click_label("Models for Model Identifier");
            d.run_until("the stub's list", |app| {
                app.settings_state
                    .ai_models
                    .values()
                    .any(|list| list.is_ok())
            });
            d.settle();
            assert_eq!(paths(), ["/api/tags"]);
            assert!(d.has("qwen3:8b"), "{:?}", d.visible_labels());
            d.click_label("gemma4:e2b");
            d.settle();
            assert_eq!(d.app.config.ai.model, "gemma4:e2b");
            assert!(!d.has("qwen3:8b"), "a choice closes the list");
            assert!(
                d.has_text_starting_with("2 models listed"),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has_text_starting_with("Goes to Ollama (gemma4:e2b)"),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Models for Model for Conflicts");
            d.settle();
            assert!(d.has("qwen3:8b"), "the same list, kept");
            d.click_label("qwen3:8b");
            d.settle();
            assert_eq!(d.app.config.ai.conflict_model, "qwen3:8b");
            assert_eq!(paths(), ["/api/tags"], "kept for the session");

            // Refresh Models asks again.
            d.click_label("\u{E094} Refresh Models");
            d.run_until("the list asked again", |app| {
                app.settings_state.ai_models_rx.is_none()
            });
            assert_eq!(paths(), ["/api/tags", "/api/tags"]);

            // A name typed by hand goes as it is.
            d.click_label("Model Identifier");
            d.key(Key::A, Modifiers::COMMAND);
            d.type_text("My-Own Model:7b");
            assert_eq!(d.app.config.ai.model, "My-Own Model:7b");
            for _ in 0..3 {
                if d.app.active_tab == AppTab::Graph {
                    break;
                }
                d.key(Key::Escape, Modifiers::NONE);
                d.settle();
            }
            assert_eq!(d.app.active_tab, AppTab::Graph);
            assert_eq!(d.enabled("\u{E6A2} AI Generate"), Some(true));
            d.click_label("\u{E6A2} AI Generate");
            d.run_until("the message of the stub", |app| {
                app.inspector_state
                    .commit_message
                    .contains("answer of the stub")
            });
            let (path, body) = asked
                .lock()
                .expect("the log")
                .last()
                .cloned()
                .expect("a request");
            assert_eq!(path, "/api/generate");
            let body: serde_json::Value = serde_json::from_str(&body).expect("JSON");
            assert_eq!(body["model"], "My-Own Model:7b");
        }
    );
}

/// The targeted review of 0.33, I3: `` Ctrl+` `` is the key left of 1 on every layout. On an
/// Italian keyboard egui gets `\\` for it (physical key `Backtick`): it opens the drawer, and
/// closes it from the shell, which never gets `Ctrl+\\` (SIGQUIT) from it (decision D2). On a
/// Hungarian one it is `0`: the drawer opens and the zoom stays as it is.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_terminal_drawer__the_key_left_of_1_opens_and_closes_it_on_any_layout() {
    run_isolated!(
        "app_terminal_drawer__the_key_left_of_1_opens_and_closes_it_on_any_layout",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            d.key_with_layout(Key::Backslash, Key::Backtick, Modifiers::CTRL);
            d.run_until("the shell to start", |app| {
                app.terminal_state.screen_text().is_some()
            });
            assert!(
                d.app.terminal_state.is_open,
                "opened on an Italian keyboard"
            );
            assert!(
                d.ctx.memory(|m| m.has_focus(TerminalDrawerState::id())),
                "the shell has the keyboard"
            );
            d.key_with_layout(Key::Backslash, Key::Backtick, Modifiers::CTRL);
            d.settle();
            assert!(
                !d.app.terminal_state.is_open,
                "closed from the shell, the key kept by the window"
            );

            // Hungarian: the key writes 0, and Ctrl+0 is the zoom's reset.
            d.key(Key::Plus, Modifiers::CTRL);
            d.settle();
            let zoom = d.app.config.ui_zoom_factor;
            assert!(zoom > 1.0, "zoomed in first: {zoom}");
            d.key_with_layout(Key::Num0, Key::Backtick, Modifiers::CTRL);
            d.settle();
            assert!(
                d.app.terminal_state.is_open,
                "opened on a Hungarian keyboard"
            );
            assert_eq!(d.app.config.ui_zoom_factor, zoom, "the zoom stays");
            d.key_with_layout(Key::Num0, Key::Backtick, Modifiers::CTRL);
            d.settle();
            assert!(
                !d.app.terminal_state.is_open,
                "closed on a Hungarian keyboard"
            );
            assert_eq!(d.app.config.ui_zoom_factor, zoom, "the zoom stays");
            // Ctrl+0 itself still resets it.
            d.key(Key::Num0, Modifiers::CTRL);
            d.settle();
            assert!(d.app.config.ui_zoom_factor < zoom);
        }
    );
}

/// `` Ctrl+` `` opens the terminal drawer, as in the editors professionals use, and closes it
/// from the shell that has the keyboard; `Ctrl+J` is the Git Console's alone. *View* shows the
/// drawer's key (interface review 0.33, X6, C7).
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn app_terminal_drawer__e2e_ctrl_backtick_opens_the_drawer_and_ctrl_j_the_console() {
    run_isolated!(
        "app_terminal_drawer__e2e_ctrl_backtick_opens_the_drawer_and_ctrl_j_the_console",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.settle();
            d.key(Key::Backtick, Modifiers::CTRL);
            d.run_until("the shell to start", |app| {
                app.terminal_state.screen_text().is_some()
            });
            assert!(
                !d.app.console_state.is_open,
                "the terminal, not the console"
            );
            assert!(
                d.ctx.memory(|m| m.has_focus(TerminalDrawerState::id())),
                "the shell has the keyboard"
            );
            // From the shell: the drawer's own key still reaches the window.
            d.key(Key::Backtick, Modifiers::CTRL);
            d.settle();
            assert!(!d.app.terminal_state.is_open, "closed from the shell");

            d.key(Key::J, Modifiers::CTRL);
            d.settle();
            assert!(d.app.console_state.is_open, "Ctrl+J is the console's");
            assert!(!d.app.terminal_state.is_open);
            d.key(Key::Backtick, Modifiers::CTRL);
            d.settle();
            assert!(d.app.terminal_state.is_open);
            assert!(!d.app.console_state.is_open, "one drawer at a time");

            d.click_label("View");
            d.settle();
            assert!(d.has("Terminal Drawer"), "{:?}", d.visible_labels());
            assert!(d.has(&crate::keys::Shortcut::ToggleTerminal.label()));
        }
    );
}
