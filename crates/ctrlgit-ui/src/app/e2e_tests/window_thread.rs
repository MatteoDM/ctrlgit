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
            d.run_until("core.autocrlf written", |_| {
                git_stdout(&repo, &["config", "--local", "--default=", "core.autocrlf"]).trim()
                    == "input"
            });
            d.run_until("read again after the write", |app| {
                app.settings_state
                    .git_config
                    .as_ref()
                    .is_some_and(|shown| shown.autocrlf.0.as_deref() == Some("input"))
                    && app.settings_state.feedback_message.is_some()
            });
            let work = window_work();
            assert!(work.git.is_empty(), "after the click: {work:?}");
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
