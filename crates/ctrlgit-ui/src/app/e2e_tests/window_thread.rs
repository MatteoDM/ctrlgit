//! The window never waits (0.34 plan, phase 6a; M3): what a page, a tab or a click needs of git or
//! of the disk is read on a thread. The thread that drives the app is the window's
//! (`git::exec::mark_window_thread`), and what it asked is counted
//! (`git::exec::take_window_thread_work`): the git processes it started and the reads of the disk
//! that count (`WindowThreadWork`).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;
use ctrlgit_core::git::exec::{WindowThreadWork, take_window_thread_work};

/// What the window's thread asked since the last look, said whole when a test fails.
fn window_work() -> WindowThreadWork {
    take_window_thread_work()
}

/// The pages of Settings that show git's configuration, each drawn for the repository, then the
/// search that draws every page: no git on the window's thread, and the values come.
#[test]
fn settings_open__e2e_every_page_and_the_search_run_no_git_on_the_window_thread() {
    run_isolated!(
        "settings_open__e2e_every_page_and_the_search_run_no_git_on_the_window_thread",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["config", "core.autocrlf", "input"]);
            git(&repo, &["config", "rebase.updateRefs", "false"]);
            let mut d = Driver::open(&repo);
            d.settle();
            window_work();

            d.key(Key::Comma, Modifiers::CTRL);
            d.settle();
            for &page in crate::settings::SettingsCategory::all() {
                d.app.settings_state.active_category = page;
                d.settle();
                let work = window_work();
                assert!(work.git.is_empty(), "{page:?}: {work:?}");
            }
            d.run_until("git's configuration read for the page", |app| {
                app.settings_state
                    .git_config
                    .as_ref()
                    .is_some_and(|shown| shown.root == app.repo_root)
            });
            let shown = d.app.settings_state.git_config.clone().unwrap();
            assert_eq!(shown.autocrlf.0.as_deref(), Some("input"));
            assert_eq!(shown.update_refs.0, Some(false));
            assert!(shown.git_version.is_some());

            // The search draws every page once, invisibly.
            d.app.settings_state.git_config = None;
            d.app.settings_state.search_query = "autocrlf".into();
            d.settle();
            let work = window_work();
            assert!(work.git.is_empty(), "the search: {work:?}");
            d.run_until("the values read again", |app| {
                app.settings_state.git_config.is_some()
            });
            d.settle();
            assert!(
                d.has("Git Line Ending Conversion (core.autocrlf)"),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// A choice on the *core.autocrlf* card is written by a job, not in the frame of the click, and
/// the card reads it back.
#[test]
fn settings_autocrlf__e2e_a_choice_is_written_off_the_window_thread() {
    run_isolated!(
        "settings_autocrlf__e2e_a_choice_is_written_off_the_window_thread",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Editor & Line Endings");
            d.run_until("core.autocrlf read for the card", |app| {
                app.settings_state.git_config.is_some()
            });
            d.settle();
            window_work();
            let this_repository = d
                .widget_matches("input")
                .into_iter()
                .filter(|widget| widget.role == Role::RadioButton)
                .min_by(|a, b| a.center.y.total_cmp(&b.center.y))
                .expect("the repository's input")
                .center;
            d.click(this_repository);
            let work = window_work();
            assert!(work.git.is_empty(), "the click: {work:?}");
            // The app's own words first, the file after: on Windows a git that reads the
            // configuration while another replaces it can be refused (Permission denied).
            d.run_until("written, and read again after the write", |app| {
                app.settings_state
                    .git_config
                    .as_ref()
                    .is_some_and(|shown| shown.autocrlf.0.as_deref() == Some("input"))
                    && app.settings_state.feedback_message.is_some()
            });
            let work = window_work();
            assert!(work.git.is_empty(), "after the click: {work:?}");
            assert_eq!(
                git_stdout(&repo, &["config", "--local", "--default=", "core.autocrlf"]).trim(),
                "input"
            );
        }
    );
}

/// A read of the git settings that started before a write ended and lands after it is not
/// shown: the card reads again and shows what was written (counter-review of phase 6a: the
/// read in flight held back the new one, and its old value stayed).
#[test]
fn settings_autocrlf__e2e_a_read_from_before_a_write_is_not_shown_after_it() {
    run_isolated!(
        "settings_autocrlf__e2e_a_read_from_before_a_write_is_not_shown_after_it",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["config", "core.autocrlf", "input"]);
            let mut d = Driver::open(&repo);
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("Editor & Line Endings");
            d.run_until("core.autocrlf read for the card", |app| {
                app.settings_state.git_config.is_some()
            });
            d.app.settings_state.git_config = None;
            d.run_until("a read in flight", |app| app.reads_pending > 0);
            // The read ends before the write starts, but its answer is held back here, as a busy
            // window would take it a few frames later.
            let held = d
                .app
                .read_answers_rx
                .recv_timeout(std::time::Duration::from_secs(60))
                .expect("the read's answer");
            assert_eq!(held.1, "git configuration shown in Settings");
            d.app.settings_state.request_git_config_write =
                Some(crate::settings::GitConfigWrite::Autocrlf {
                    global: false,
                    value: Some("true".into()),
                });
            d.run_until("core.autocrlf written", |app| {
                app.settings_state
                    .feedback_message
                    .as_ref()
                    .is_some_and(|(message, _)| {
                        message == "core.autocrlf in this repository set to true"
                    })
            });
            d.app.read_answers_tx.send(held).expect("the answer back");
            d.run_until("the values shown again", |app| {
                app.reads_pending == 0 && app.settings_state.git_config.is_some()
            });
            let shown = d.app.settings_state.git_config.clone().unwrap();
            assert_eq!(shown.autocrlf.0.as_deref(), Some("true"));
        }
    );
}

/// Switching to a tab reads no `commit.gpgSign` on the window's thread (it was a `git config`
/// with the in-process reads off, at every open and switch): *Sign* follows what the
/// repository's read brings.
#[test]
fn repo_open__e2e_switching_tabs_reads_no_git_setting_on_the_window_thread() {
    run_isolated!(
        "repo_open__e2e_switching_tabs_reads_no_git_setting_on_the_window_thread",
        |area| {
            let first = fixture_repo(area);
            let second = area.join("second");
            fs::create_dir_all(&second).unwrap();
            git(&second, &["init", "-q", "-b", "main"]);
            git(&second, &["config", "user.name", "Test"]);
            git(&second, &["config", "user.email", "test@example.invalid"]);
            git(&second, &["config", "core.autocrlf", "false"]);
            git(&second, &["config", "commit.gpgSign", "true"]);
            fs::write(second.join("a.txt"), "a\n").unwrap();
            git(&second, &["add", "a.txt"]);
            git(
                &second,
                &["-c", "commit.gpgSign=false", "commit", "-q", "-m", "first"],
            );
            let config = CtrlGitConfig {
                git_in_process_reads: false,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&first, config);
            d.settle();
            assert!(!d.app.inspector_state.gpg_sign);
            d.app.open_repository(second.to_string_lossy().into_owned());
            let work = window_work();
            assert!(
                !work
                    .git
                    .iter()
                    .any(|command| command.contains("gpgsign") || command.contains("gpgSign")),
                "the open: {work:?}"
            );
            d.run_until("Sign follows commit.gpgSign of the second", |app| {
                app.inspector_state.gpg_sign
            });
            d.settle();
            window_work();

            d.app.switch_to_repo_tab(0);
            let work = window_work();
            assert!(work.git.is_empty(), "the switch back: {work:?}");
            d.run_until("Sign follows the first again", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.root == app.repo_root)
                    && !app.inspector_state.gpg_sign
            });
        }
    );
}

/// Selecting a commit past the loaded rows counts the commits before it on a thread (`git
/// rev-list --count`, a walk of the history), then reads the pages up to it.
#[test]
fn graph_load_more__e2e_selecting_a_commit_not_loaded_counts_on_a_thread() {
    run_isolated!(
        "graph_load_more__e2e_selecting_a_commit_not_loaded_counts_on_a_thread",
        |area| {
            let repo = long_history_repo(area);
            let far = git_stdout(&repo, &["rev-parse", "main~701"])
                .trim()
                .to_string();
            let config = CtrlGitConfig {
                initial_load_commits: 50,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.settle();
            window_work();
            d.app.select_commit(far.clone());
            let work = window_work();
            assert!(
                !work.git.iter().any(|command| command.contains("rev-list")),
                "the selection: {work:?}"
            );
            d.run_until("the commit's page", |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows.iter().any(|row| row.hash == far))
            });
            let work = window_work();
            assert!(
                !work.git.iter().any(|command| command.contains("rev-list")),
                "the pages: {work:?}"
            );
            assert!(d.app.selected_hashes.contains(&far));
        }
    );
}

/// *AI Generate* looks for the CLI that gets the changes (a probe per PATH folder) on its
/// thread: the click's frame reads nothing, and a CLI not installed is said once the look ends.
#[test]
fn ai_commit_message__e2e_the_cli_is_looked_up_off_the_window_thread() {
    run_isolated!(
        "ai_commit_message__e2e_the_cli_is_looked_up_off_the_window_thread",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open_with(&repo, |app| {
                // No key: Claude's own CLI, which `cli_folder` does not have.
                app.config.ai.provider = ctrlgit_core::ai::AiProvider::Claude;
                app.config.ai.api_key = String::new();
                app.config.ai.ask_before_sending = false;
            });
            d.settle();
            window_work();
            d.click_label("\u{E6A2} AI Generate");
            let work = window_work();
            assert!(work.is_empty(), "the click: {work:?}");
            d.run_until("the look to end", |app| !app.ai_generating);
            d.settle();
            assert!(
                status_text(&d.app).starts_with("AI generation not started: "),
                "{}",
                status_text(&d.app)
            );
            let work = window_work();
            assert!(work.disk_reads.is_empty(), "after the click: {work:?}");
        }
    );
}

/// The file open in the merge tool.
fn in_merge_tool(app: &CtrlGitApp) -> Option<&str> {
    app.inspector_state
        .conflict_editor
        .as_ref()
        .map(|editor| editor.path.as_str())
}

/// `repo` stopped at conflicts, its first file open in the merge tool and everything read.
fn at_the_first_conflict(repo: &Path) -> Driver {
    let mut d = Driver::open(repo);
    d.run_until("the merge tool", |app| {
        in_merge_tool(app).is_some() && !app.is_refreshing
    });
    d.settle();
    window_work();
    d
}

/// *Save and mark resolved* writes the file and stages it in the repository's queue: nothing on
/// the window's thread, nothing can be picked or typed until it ends, and then the next
/// conflict opens.
#[test]
fn conflict_save__e2e_the_write_and_the_next_conflict_leave_the_window_thread_alone() {
    run_isolated!(
        "conflict_save__e2e_the_write_and_the_next_conflict_leave_the_window_thread_alone",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = at_the_first_conflict(&repo);
            assert_eq!(in_merge_tool(&d.app), Some("a.txt"));
            d.click_label("Take all of B");
            d.settle();
            let root = d.app.repo_root.clone();
            let lock = d.app.repo_work.locks.of(&root);
            let writing = lock.lock().expect("the write lock");
            window_work();

            d.click_label("Save and mark resolved");
            d.settle();
            assert_eq!(status_text(&d.app), "Saving 'a.txt'…");
            assert_eq!(in_merge_tool(&d.app), Some("a.txt"), "until it is written");
            let output = |d: &Driver| {
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .expect("the merge tool")
                    .proposal
                    .clone()
            };
            let saved = output(&d);
            // Neither a pick nor a key changes what is being written.
            d.click_label("Take all of A");
            d.click_label("Merge output");
            d.type_text("typed too late");
            d.settle();
            assert_eq!(output(&d), saved);
            assert_eq!(d.enabled("Save and mark resolved"), Some(false));
            // A second Save says what it waits for.
            d.key(Key::S, Modifiers::COMMAND);
            d.settle();
            assert!(has_unmerged_files(&repo));
            drop(writing);

            d.run_until("the next conflict", |app| {
                in_merge_tool(app) == Some("b.txt") && jobs_and_their_refresh_done(app)
            });
            d.settle();
            let work = window_work();
            assert!(work.is_empty(), "{work:?}");
            assert_eq!(status_text(&d.app), "Resolved 'a.txt'");
            assert_eq!(git_stdout(&repo, &["show", ":a.txt"]), saved);
            assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), saved);

            // The last one closes the merge tool.
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.run_until("no conflict left", |app| {
                in_merge_tool(app).is_none() && jobs_and_their_refresh_done(app)
            });
            d.settle();
            let work = window_work();
            assert!(work.is_empty(), "{work:?}");
            assert!(!has_unmerged_files(&repo));
        }
    );
}

/// git refusing the `git add` of a Save: said, and the file stays open with its picks, to be
/// saved again.
#[test]
fn conflict_save__e2e_a_save_git_refuses_keeps_the_picks() {
    run_isolated!(
        "conflict_save__e2e_a_save_git_refuses_keeps_the_picks",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = at_the_first_conflict(&repo);
            d.click_label("Take all of B");
            d.settle();
            fs::write(repo.join(".git/index.lock"), "").expect("another git's lock");
            d.click_label("Save and mark resolved");
            d.run_until("the refusal", |app| {
                status_text(app).starts_with("Could not save conflict resolution")
                    && jobs_and_their_refresh_done(app)
            });
            d.settle();
            let editor = d.app.inspector_state.conflict_editor.as_ref();
            assert!(
                editor.is_some_and(|editor| editor.path == "a.txt" && editor.has_unsaved_work()),
                "the picks stay"
            );
            assert!(has_unmerged_files(&repo));
            fs::remove_file(repo.join(".git/index.lock")).expect("the lock goes");
            d.app.prompt_modal = None;
            d.settle();
            d.click_label("Save and mark resolved");
            d.run_until("the next conflict", |app| {
                in_merge_tool(app) == Some("b.txt")
            });
        }
    );
}

/// *Mark resolved* is queued as Stage is: two files clicked in a row are both staged, the same
/// one clicked twice once, with nothing on the window's thread; while a Save runs it waits.
#[test]
fn conflict_mark_resolved__e2e_files_marked_in_a_row_are_queued_off_the_window_thread() {
    run_isolated!(
        "conflict_mark_resolved__e2e_files_marked_in_a_row_are_queued_off_the_window_thread",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = at_the_first_conflict(&repo);
            fs::write(repo.join("a.txt"), "by hand\n").unwrap();
            fs::write(repo.join("b.txt"), "by hand too\n").unwrap();
            let root = d.app.repo_root.clone();
            let lock = d.app.repo_work.locks.of(&root);
            let writing = lock.lock().expect("the write lock");
            let before = last_git_command_id();
            window_work();

            d.app.mark_conflicts_resolved(vec!["a.txt".into()], false);
            assert_eq!(status_text(&d.app), "Marking 'a.txt' as resolved…");
            d.app.mark_conflicts_resolved(vec!["a.txt".into()], false);
            d.app.mark_conflicts_resolved(vec!["b.txt".into()], false);
            d.settle();
            assert_eq!(d.app.local_jobs_pending, 2, "a.txt is queued once");
            drop(writing);
            d.run_until("both staged", |app| {
                jobs_and_their_refresh_done(app) && in_merge_tool(app).is_none()
            });
            d.settle();
            let work = window_work();
            assert!(work.is_empty(), "{work:?}");
            assert!(!has_unmerged_files(&repo));
            assert_eq!(git_stdout(&repo, &["show", ":b.txt"]), "by hand too\n");
            let adds = git_commands_since(&repo, before)
                .iter()
                .filter(|command| command.contains(" add "))
                .count();
            assert_eq!(adds, 2, "{:?}", git_commands_since(&repo, before));
        }
    );
}

/// While a Save runs, *Mark resolved* says to wait: it would stage a file being written.
#[test]
fn conflict_mark_resolved__e2e_it_waits_for_a_save() {
    run_isolated!("conflict_mark_resolved__e2e_it_waits_for_a_save", |area| {
        let repo = two_file_merge_conflict_repo(area);
        let mut d = at_the_first_conflict(&repo);
        fs::write(repo.join("b.txt"), "by hand\n").unwrap();
        d.click_label("Take all of B");
        d.settle();
        let root = d.app.repo_root.clone();
        let lock = d.app.repo_work.locks.of(&root);
        let writing = lock.lock().expect("the write lock");
        d.click_label("Save and mark resolved");
        d.app.mark_conflicts_resolved(vec!["b.txt".into()], false);
        assert_eq!(
            status_text(&d.app),
            "Mark resolved: wait until 'Saving 'a.txt'' finishes"
        );
        assert_eq!(d.app.local_jobs_pending, 1);
        drop(writing);
        d.run_until("the Save", |app| in_merge_tool(app) == Some("b.txt"));
    });
}

/// A file whose markers remain, among others marked resolved: the others are staged, and the
/// question about it comes when the job ends.
#[test]
fn conflict_mark_resolved__e2e_a_file_with_markers_is_asked_about_after_the_job() {
    run_isolated!(
        "conflict_mark_resolved__e2e_a_file_with_markers_is_asked_about_after_the_job",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = at_the_first_conflict(&repo);
            fs::write(repo.join("b.txt"), "by hand\n").unwrap();
            d.app
                .mark_conflicts_resolved(vec!["a.txt".into(), "b.txt".into()], false);
            assert!(d.app.prompt_modal.is_none(), "nothing read in the click");
            d.run_until("the question", |app| {
                matches!(&app.prompt_modal, Some(PromptModal::MarkResolvedWithMarkers { paths })
                    if paths == &["a.txt".to_string()])
            });
            let work = window_work();
            assert!(work.is_empty(), "{work:?}");
            assert_eq!(
                git_stdout(&repo, &["diff", "--name-only", "--diff-filter=U"]).trim(),
                "a.txt"
            );
            d.run_until("the repository read", jobs_and_their_refresh_done);
            d.click_label("Mark resolved anyway");
            d.run_until("a.txt staged with its markers", |_| {
                !has_unmerged_files(&repo)
            });
            let work = window_work();
            assert!(work.is_empty(), "{work:?}");
        }
    );
}

/// An external merge tool closed on a resolved file: staged in the queue of its repository, and
/// the next conflict opens, with nothing on the window's thread.
#[test]
fn conflict_open_in_merge_tool__e2e_the_tool_closing_stages_off_the_window_thread() {
    run_isolated!(
        "conflict_open_in_merge_tool__e2e_the_tool_closing_stages_off_the_window_thread",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = at_the_first_conflict(&repo);
            // A tool on every system that writes the file: closed without writing it, it
            // resolves nothing.
            d.app.config.merge_tool_command =
                "git log -1 --format=tformat:in_the_tool --output=$MERGED".into();
            d.app.launch_merge_tool("a.txt".into());
            d.run_until("the next conflict", |app| {
                in_merge_tool(app) == Some("b.txt") && jobs_and_their_refresh_done(app)
            });
            d.settle();
            let work = window_work();
            assert!(work.is_empty(), "{work:?}");
            assert_eq!(git_stdout(&repo, &["show", ":a.txt"]), "in_the_tool\n");
            assert!(
                status_text(&d.app).starts_with("Resolved 'a.txt' in "),
                "{}",
                status_text(&d.app)
            );
        }
    );
}

/// A conflict opens on a thread: what the window shows stays until it is read, the last one
/// asked opens, and the arrows step from the one being read.
#[test]
fn conflict_resolve__e2e_a_conflict_is_read_off_the_window_thread_and_the_last_asked_opens() {
    run_isolated!(
        "conflict_resolve__e2e_a_conflict_is_read_off_the_window_thread_and_the_last_asked_opens",
        |area| {
            let repo = conflicts::many_conflicts_repo(area, 5);
            let mut d = at_the_first_conflict(&repo);
            let files: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .expect("loaded")
                .working
                .conflicts
                .iter()
                .map(|file| file.path.clone())
                .collect();
            assert_eq!(files.len(), 4);
            assert_eq!(in_merge_tool(&d.app), Some(files[0].as_str()));
            let open = |d: &mut Driver, path: &str| {
                d.app.open_conflict_file(ctrlgit_core::FileChange {
                    status: "C".to_string(),
                    path: path.to_string(),
                    old_path: None,
                });
            };

            open(&mut d, &files[1]);
            assert_eq!(
                in_merge_tool(&d.app),
                Some(files[0].as_str()),
                "the one shown stays until the next is read"
            );
            d.app.step_inspector_file(true);
            d.app.step_inspector_file(true);
            d.settle();
            assert_eq!(in_merge_tool(&d.app), Some(files[3].as_str()));
            let work = window_work();
            assert!(work.is_empty(), "{work:?}");
            assert!(d.app.conflict_opening.is_none() && d.app.conflict_read.is_none());
        }
    );
}

/// The user who shows something else while a conflict is read is not brought back to it.
#[test]
fn conflict_resolve__e2e_a_conflict_read_after_the_user_left_does_not_open() {
    run_isolated!(
        "conflict_resolve__e2e_a_conflict_read_after_the_user_left_does_not_open",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = at_the_first_conflict(&repo);
            let head = head_hash(&repo);
            let b = || ctrlgit_core::FileChange {
                status: "C".to_string(),
                path: "b.txt".to_string(),
                old_path: None,
            };
            d.app.open_conflict_file(b());
            d.app.select_commit(head.clone());
            d.settle();
            assert_eq!(in_merge_tool(&d.app), None, "{}", status_text(&d.app));
            assert!(d.app.selected_hashes.contains(&head), "the commit stays");

            // Another tab of the window in front: the conflict opens behind it.
            d.app.open_conflict_file(b());
            d.app.active_tab = AppTab::Compare;
            d.settle();
            assert_eq!(in_merge_tool(&d.app), Some("b.txt"));
            assert_eq!(d.app.active_tab, AppTab::Compare);
        }
    );
}

/// The merge tool closed while its Save runs: the job ends and nothing opens.
#[test]
fn conflict_save__e2e_the_merge_tool_closed_meanwhile_stays_closed() {
    run_isolated!(
        "conflict_save__e2e_the_merge_tool_closed_meanwhile_stays_closed",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = at_the_first_conflict(&repo);
            d.click_label("Take all of B");
            d.settle();
            let root = d.app.repo_root.clone();
            let lock = d.app.repo_work.locks.of(&root);
            let writing = lock.lock().expect("the write lock");
            d.click_label("Save and mark resolved");
            d.settle();
            d.app.close_conflict_editor();
            d.settle();
            drop(writing);
            d.run_until("the Save", jobs_and_their_refresh_done);
            d.settle();
            assert_eq!(in_merge_tool(&d.app), None);
            assert_eq!(
                git_stdout(&repo, &["diff", "--name-only", "--diff-filter=U"]).trim(),
                "b.txt"
            );
        }
    );
}

/// The operation panel's rerere line is read on a thread, and again after *Toggle Reuse of
/// Recorded Resolutions*.
#[test]
fn operation_panel__e2e_the_rerere_line_is_read_off_the_window_thread() {
    run_isolated!(
        "operation_panel__e2e_the_rerere_line_is_read_off_the_window_thread",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            git(&repo, &["config", "rerere.enabled", "true"]);
            for n in 0..3 {
                fs::create_dir_all(repo.join(format!(".git/rr-cache/{n:040}"))).unwrap();
            }
            let mut d = Driver::open(&repo);
            d.app.config.conflicts_fill_window = false;
            window_work();
            d.run_until("the merge", in_merge_with_conflicts);
            d.settle();
            assert!(
                d.has("rerere: active (3 cached)"),
                "{:?}",
                d.visible_labels()
            );
            fs::write(repo.join("a.txt"), "by hand\n").unwrap();
            d.app.mark_conflicts_resolved(vec!["a.txt".into()], false);
            d.run_until("a.txt resolved", jobs_and_their_refresh_done);
            d.settle();
            assert!(d.has("rerere: active (3 cached)"));
            let work = window_work();
            assert!(work.is_empty(), "{work:?}");

            // Nothing left to say once it is off and the cache empty.
            fs::remove_dir_all(repo.join(".git/rr-cache")).unwrap();
            d.app
                .execute_palette_command(crate::modals::PaletteCommand::RerereToggle);
            d.run_until("rerere off", jobs_and_their_refresh_done);
            d.settle();
            assert!(
                !d.has_text_starting_with("rerere: "),
                "{:?}",
                d.visible_labels()
            );
            let work = window_work();
            assert!(work.is_empty(), "{work:?}");
        }
    );
}

/// A file in conflict, as the lists hand it to the merge tool.
fn conflicted(path: &str) -> ctrlgit_core::FileChange {
    ctrlgit_core::FileChange {
        status: "C".to_string(),
        path: path.to_string(),
        old_path: None,
    }
}

/// A rebase stopped on `f.txt`, whose next commit stops on `f.txt` again and on `g.txt`.
fn two_steps_on_one_file(area: &Path) -> PathBuf {
    let repo = area.join("steps");
    fs::create_dir_all(&repo).unwrap();
    let commit = |message: &str, files: &[(&str, &str)]| {
        for (name, content) in files {
            fs::write(repo.join(name), content).unwrap();
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", message]);
    };
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    git(&repo, &["config", "rerere.enabled", "false"]);
    commit("base", &[("f.txt", "one\ntwo\n"), ("g.txt", "g\n")]);
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    commit("first", &[("f.txt", "ONE\ntwo\n")]);
    commit("second", &[("f.txt", "ONE\nTWO\n"), ("g.txt", "G\n")]);
    git(&repo, &["checkout", "-q", "main"]);
    commit(
        "main",
        &[("f.txt", "one main\ntwo main\n"), ("g.txt", "g main\n")],
    );
    git(&repo, &["checkout", "-q", "topic"]);
    assert!(!git_output_ok(&repo, &["rebase", "main"]));
    canonical_path(&repo).unwrap()
}

/// A Save clicked while a Skip runs, which stops on the same file again, never resolves the
/// conflict of the next step, that nobody has seen; the file opens again as it is now.
#[test]
fn conflict_save__e2e_a_save_behind_a_skip_leaves_the_next_step_in_conflict() {
    run_isolated!(
        "conflict_save__e2e_a_save_behind_a_skip_leaves_the_next_step_in_conflict",
        |area| {
            let repo = two_steps_on_one_file(area);
            let mut d = at_the_first_conflict(&repo);
            d.click_label("Take all of B");
            d.settle();
            let lock = d.app.repo_work.locks.of(&d.app.repo_root.clone());
            let writing = lock.lock().unwrap();
            let skip = d
                .texts
                .iter()
                .map(|text| text.text.clone())
                .find(|text| text.starts_with("Skip commit"))
                .expect("the banner's Skip");
            d.click_label(&skip);
            d.settle();
            d.click_label("Skip commit");
            d.settle();
            d.click_label("Save and mark resolved");
            d.settle();
            assert_eq!(status_text(&d.app), "Saving 'f.txt'…");
            drop(writing);
            d.run_until(
                "the skip, the save and their read",
                jobs_and_their_refresh_done,
            );
            d.settle();

            assert_ne!(
                git_stdout(&repo, &["ls-files", "--unmerged", "--", "f.txt"]).trim(),
                "",
                "the next step's conflict was resolved unseen: {}",
                status_text(&d.app)
            );
            assert!(
                fs::read_to_string(repo.join("f.txt"))
                    .unwrap()
                    .contains("<<<<<<<"),
                "the next step's file is as git left it"
            );
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .expect("the merge tool");
            assert_eq!(editor.path, "f.txt");
            assert!(
                editor
                    .versions
                    .incoming
                    .as_deref()
                    .is_some_and(|text| text.contains("TWO"))
            );
        }
    );
}

/// *Mark resolved* behind a Skip: the files are the next step's conflicts then.
#[test]
fn conflict_mark_resolved__e2e_behind_a_skip_nothing_is_marked() {
    run_isolated!(
        "conflict_mark_resolved__e2e_behind_a_skip_nothing_is_marked",
        |area| {
            let repo = two_steps_on_one_file(area);
            let mut d = at_the_first_conflict(&repo);
            let lock = d.app.repo_work.locks.of(&d.app.repo_root.clone());
            let writing = lock.lock().unwrap();
            let next_step = repo.clone();
            d.app
                .queue_local_job("Skipping commit x of the rebase", None, move |_| {
                    assert!(!git_output_ok(&next_step, &["rebase", "--skip"]));
                    // A conflict with no markers, which no check would stop.
                    fs::write(next_step.join("f.txt"), "not seen\n").unwrap();
                    Ok("Skipped".into())
                });
            d.app.mark_conflicts_resolved(vec!["f.txt".into()], false);
            drop(writing);
            d.run_until(
                "the skip, the mark and their read",
                jobs_and_their_refresh_done,
            );
            d.settle();
            assert_ne!(
                git_stdout(&repo, &["ls-files", "--unmerged", "--", "f.txt"]).trim(),
                "",
                "{}",
                status_text(&d.app)
            );
        }
    );
}

/// The step changed in a terminal and, while its file is read again, the user clicks one that
/// can't be opened any more: the step before's conflict does not stay open, to be saved over
/// this one's.
#[test]
fn conflict_resolve__e2e_the_step_before_does_not_stay_open_after_a_click_that_fails() {
    run_isolated!(
        "conflict_resolve__e2e_the_step_before_does_not_stay_open_after_a_click_that_fails",
        |area| {
            let repo = two_steps_on_one_file(area);
            let mut d = at_the_first_conflict(&repo);
            d.click_label("Take all of B");
            d.settle();
            let _held = stop_view::hold_refreshes(&mut d);
            assert!(!git_output_ok(&repo, &["rebase", "--skip"]));
            git(&repo, &["add", "g.txt"]);
            // The refresh that sees the new step asks for f.txt again.
            let mut now = d.app.repo_state.clone().unwrap();
            let detail = now.operation_detail.as_mut().unwrap();
            detail.commit = Some("2222222".into());
            detail.current_step = Some(2);
            d.app.refresh_selected_working_diff(&now);
            d.app.repo_state = Some(now);
            assert!(d.app.conflict_being_replaced());
            d.app.open_conflict_file(conflicted("g.txt"));
            assert!(d.app.conflict_being_replaced(), "still locked");
            d.run_until("the reads", |app| app.reads_pending == 0);
            d.settle();
            let editor = d.app.inspector_state.conflict_editor.as_ref();
            assert!(
                editor.is_none_or(|editor| {
                    editor
                        .versions
                        .incoming
                        .as_deref()
                        .is_some_and(|text| text.contains("TWO"))
                }),
                "the first step's conflict stays open"
            );
        }
    );
}

/// Another conflict clicked as the job about the one on screen ends: the one clicked opens.
#[test]
fn conflict_resolve__e2e_a_conflict_clicked_as_a_job_ends_is_the_one_that_opens() {
    run_isolated!(
        "conflict_resolve__e2e_a_conflict_clicked_as_a_job_ends_is_the_one_that_opens",
        |area| {
            let repo = conflicts::many_conflicts_repo(area, 5);
            let mut d = at_the_first_conflict(&repo);
            let files: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .working
                .conflicts
                .iter()
                .map(|file| file.path.clone())
                .collect();
            // Being read when the job's end is taken in, with no frame in between.
            d.app.open_conflict_file(conflicted(&files[3]));
            d.app.open_conflict_after(vec![files[0].clone()]);
            assert!(d.app.conflict_being_replaced());
            d.run_until("the reads", |app| app.reads_pending == 0);
            d.settle();
            assert_eq!(in_merge_tool(&d.app), Some(files[3].as_str()));

            // Clicked and then resolved by its own job: the one after it.
            d.app.open_conflict_file(conflicted(&files[1]));
            d.app.open_conflict_after(vec![files[1].clone()]);
            d.run_until("the reads", |app| app.reads_pending == 0);
            d.settle();
            assert_eq!(in_merge_tool(&d.app), Some(files[2].as_str()));
        }
    );
}

/// The read of a conflict lands after the refresh that saw it resolved in a terminal.
#[test]
fn conflict_resolve__e2e_a_conflict_resolved_while_it_was_read_does_not_stay_open() {
    run_isolated!(
        "conflict_resolve__e2e_a_conflict_resolved_while_it_was_read_does_not_stay_open",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = at_the_first_conflict(&repo);
            let held =
                std::mem::replace(&mut d.app.read_answers_rx, crossbeam_channel::unbounded().1);
            d.app.open_conflict_file(conflicted("b.txt"));
            for _ in 0..2_000 {
                if !held.is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(!held.is_empty(), "b.txt was never read");
            fs::write(repo.join("b.txt"), "x\n").unwrap();
            git(&repo, &["add", "b.txt"]);
            d.app.refresh_incremental();
            d.run_until("the refresh", |app| {
                !app.is_refreshing && app.repo_state.as_ref().unwrap().working.conflicts.len() == 1
            });
            d.app.set_status("Said by the refresh");
            d.app.read_answers_rx = held;
            d.run_until("the reads", |app| app.reads_pending == 0);
            d.settle();
            assert_eq!(
                in_merge_tool(&d.app),
                Some("a.txt"),
                "{}",
                status_text(&d.app)
            );
            // Resolved elsewhere is no failure to open it.
            assert_eq!(status_text(&d.app), "Said by the refresh");
        }
    );
}

/// A file being marked resolved takes no picks, also while another file's Save waits: they
/// would be lost when the mark ends.
#[test]
fn conflict_mark_resolved__e2e_the_file_takes_no_picks_beside_another_save() {
    run_isolated!(
        "conflict_mark_resolved__e2e_the_file_takes_no_picks_beside_another_save",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = at_the_first_conflict(&repo);
            fs::write(repo.join("a.txt"), "by hand\n").unwrap();
            let lock = d.app.repo_work.locks.of(&d.app.repo_root.clone());
            let writing = lock.lock().unwrap();
            d.app.mark_conflicts_resolved(vec!["a.txt".into()], false);
            d.app.open_conflict_file(conflicted("b.txt"));
            d.run_until("b.txt to open", |app| in_merge_tool(app) == Some("b.txt"));
            d.click_label("Take all of B");
            d.click_label("Save and mark resolved");
            d.settle();
            assert_eq!(status_text(&d.app), "Saving 'b.txt'…");
            d.app.open_conflict_file(conflicted("a.txt"));
            d.run_until("a.txt to open", |app| in_merge_tool(app) == Some("a.txt"));
            assert!(d.app.conflict_being_written("a.txt"));
            let before = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .unwrap()
                .proposal
                .clone();
            d.click_label("Take all of A");
            d.settle();
            assert_eq!(
                d.app
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .unwrap()
                    .proposal,
                before
            );
            drop(writing);
            d.run_until("the jobs", jobs_and_their_refresh_done);
        }
    );
}

/// The file being saved clicked again in the list: git then refuses the Save, and its picks
/// are still there.
#[test]
fn conflict_save__e2e_a_click_on_the_file_being_saved_keeps_its_picks() {
    run_isolated!(
        "conflict_save__e2e_a_click_on_the_file_being_saved_keeps_its_picks",
        |area| {
            let repo = two_file_merge_conflict_repo(area);
            let mut d = at_the_first_conflict(&repo);
            d.click_label("Take all of B");
            d.settle();
            let lock = d.app.repo_work.locks.of(&d.app.repo_root.clone());
            let writing = lock.lock().unwrap();
            d.click_label("Save and mark resolved");
            d.settle();
            fs::write(repo.join(".git/index.lock"), "").unwrap();
            d.app.open_conflict_file(conflicted("a.txt"));
            d.run_until("no read", |app| app.reads_pending == 0);
            drop(writing);
            d.run_until("the save", jobs_and_their_refresh_done);
            d.settle();
            let editor = d
                .app
                .inspector_state
                .conflict_editor
                .as_ref()
                .expect("the merge tool");
            assert_eq!(editor.path, "a.txt");
            assert!(editor.has_unsaved_work(), "{}", status_text(&d.app));
        }
    );
}

/// *Mark resolved* behind *Skip this patch*: two patches of a `git am` are two steps, as two
/// commits of a rebase are.
#[test]
fn conflict_mark_resolved__e2e_behind_a_skipped_patch_nothing_is_marked() {
    run_isolated!(
        "conflict_mark_resolved__e2e_behind_a_skipped_patch_nothing_is_marked",
        |area| {
            let repo = two_steps_on_one_file(area);
            git(&repo, &["rebase", "--abort"]);
            let patches = area.join("patches");
            git(
                &repo,
                &[
                    "format-patch",
                    "-q",
                    "-o",
                    patches.to_str().unwrap(),
                    "main..topic",
                ],
            );
            git(&repo, &["checkout", "-q", "main"]);
            let mut files: Vec<PathBuf> = fs::read_dir(&patches)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect();
            files.sort();
            let mut am = vec!["am", "-3"];
            am.extend(files.iter().map(|file| file.to_str().unwrap()));
            assert!(!git_output_ok(&repo, &am));
            let mut d = at_the_first_conflict(&repo);
            assert!(d.has("Patch 1 of 2"), "{:?}", d.visible_labels());
            let next = repo.clone();
            d.app.queue_local_job("Skipping the patch", None, move |_| {
                assert!(!git_output_ok(&next, &["am", "--skip"]));
                // No markers: only the step says this is another conflict.
                fs::write(next.join("f.txt"), "not seen\n").unwrap();
                Ok("Skipped".into())
            });
            d.app.mark_conflicts_resolved(vec!["f.txt".into()], false);
            d.run_until("the skip and the mark", jobs_and_their_refresh_done);
            assert_ne!(
                git_stdout(&repo, &["ls-files", "--unmerged", "--", "f.txt"]).trim(),
                "",
                "the next patch's conflict was marked unseen: {}",
                status_text(&d.app)
            );
        }
    );
}

/// The file in conflict again with nothing that says another step (a stash applied over
/// another in a terminal): the Save is refused, and the conflict of now opens, so the next one
/// can be saved.
#[test]
fn conflict_save__e2e_refused_over_another_conflict_the_file_opens_as_it_is_now() {
    run_isolated!(
        "conflict_save__e2e_refused_over_another_conflict_the_file_opens_as_it_is_now",
        |area| {
            let repo = two_steps_on_one_file(area);
            git(&repo, &["rebase", "--abort"]);
            for text in ["older\n", "newer\n"] {
                fs::write(repo.join("f.txt"), text).unwrap();
                git(&repo, &["stash", "push", "-q"]);
            }
            fs::write(repo.join("f.txt"), "here\n").unwrap();
            git(&repo, &["commit", "-qam", "here"]);
            assert!(!git_output_ok(&repo, &["stash", "apply", "stash@{0}"]));
            let mut d = at_the_first_conflict(&repo);
            d.click_label("Take all of B");
            d.settle();
            let again = repo.clone();
            d.app.queue_local_job("A terminal", None, move |_| {
                git(&again, &["reset", "-q", "--hard"]);
                assert!(!git_output_ok(&again, &["stash", "apply", "stash@{1}"]));
                Ok("Applied".into())
            });
            d.app.save_conflict_output("f.txt".into());
            d.run_until("the refused save", jobs_and_their_refresh_done);
            d.settle();
            assert!(
                status_text(&d.app).contains("in conflict over another change"),
                "{}",
                status_text(&d.app)
            );
            let editor = d.app.inspector_state.conflict_editor.as_ref().unwrap();
            assert_eq!(editor.versions.incoming.as_deref(), Some("older\n"));

            d.click_label("Take all of B");
            d.settle();
            d.click_label("Save and mark resolved");
            d.run_until("the save", |app| {
                jobs_and_their_refresh_done(app) && in_merge_tool(app).is_none()
            });
            assert_eq!(
                git_stdout(&repo, &["ls-files", "--unmerged"]).trim(),
                "",
                "{}",
                status_text(&d.app)
            );
            assert_eq!(fs::read_to_string(repo.join("f.txt")).unwrap(), "older\n");
        }
    );
}

/// A conflict clicked, then a commit selected before it is read: the end of the job that
/// resolves that file does not bring the merge tool over the commit.
#[test]
fn conflict_resolve__e2e_a_job_s_end_does_not_bring_back_a_conflict_left() {
    run_isolated!(
        "conflict_resolve__e2e_a_job_s_end_does_not_bring_back_a_conflict_left",
        |area| {
            let repo = conflicts::many_conflicts_repo(area, 3);
            let mut d = at_the_first_conflict(&repo);
            let second = d.app.repo_state.as_ref().unwrap().working.conflicts[1]
                .path
                .clone();
            let head = head_hash(&repo);
            d.app.open_conflict_file(conflicted(&second));
            d.app.select_commit(head.clone());
            d.app.open_conflict_after(vec![second]);
            d.settle();
            assert_eq!(in_merge_tool(&d.app), None);
            assert!(d.app.selected_hashes.contains(&head));
        }
    );
}

/// The file just resolved clicked again in a list not read since: the next conflict, on its
/// way, opens all the same.
#[test]
fn conflict_resolve__e2e_a_click_on_the_file_just_resolved_keeps_the_next_one_coming() {
    run_isolated!(
        "conflict_resolve__e2e_a_click_on_the_file_just_resolved_keeps_the_next_one_coming",
        |area| {
            let repo = conflicts::many_conflicts_repo(area, 3);
            let mut d = at_the_first_conflict(&repo);
            let conflicts = &d.app.repo_state.as_ref().unwrap().working.conflicts;
            let (first, second) = (conflicts[0].path.clone(), conflicts[1].path.clone());
            git(&repo, &["add", "--", &first]);
            d.app.open_conflict_after(vec![first.clone()]);
            d.app.open_conflict_file(conflicted(&first));
            d.settle();
            assert_eq!(in_merge_tool(&d.app), Some(second.as_str()));
        }
    );
}
