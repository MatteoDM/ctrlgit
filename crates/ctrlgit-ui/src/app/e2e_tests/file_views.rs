//! The file view and the blame (0.34 plan, phase 6c; M3): the file, its blame and the Git LFS
//! attributes are read off the window's thread, only the rows on screen are drawn, and what can
//! not be shown says why in its place.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;
use ctrlgit_core::git::exec::{WindowThreadWork, take_window_thread_work};

/// Nothing of git, of the working tree's files or of Git LFS was asked by the window's thread
/// since the last look.
#[track_caller]
fn the_window_asked_nothing(what: &str) {
    let work: WindowThreadWork = take_window_thread_work();
    assert!(
        work.git.is_empty() && work.disk_reads.is_empty(),
        "{what}: {work:?}"
    );
}

fn file_text_is(text: &'static str) -> impl Fn(&CtrlGitApp) -> bool {
    move |app| app.editor_file_content.as_deref() == Some(text)
}

/// A file of the working tree, one missing from the disk (read as `HEAD` has it, with
/// `git show`) and one changed by another program while it is on screen: read on a thread.
#[test]
fn diff_file_view__e2e_a_file_is_read_off_the_window_thread() {
    run_isolated!(
        "diff_file_view__e2e_a_file_is_read_off_the_window_thread",
        |area| {
            let repo = fixture_repo(area);
            fs::remove_file(repo.join("dir/c.txt")).expect("a file missing from the disk");
            let mut d = Driver::open(&repo);
            d.settle();
            take_window_thread_work();

            d.app.open_editor_file("a.txt".into());
            d.run_until("a.txt", file_text_is("one\ntwo\n"));
            d.settle();
            the_window_asked_nothing("a file opened");

            d.app.open_editor_file("dir/c.txt".into());
            d.run_until("c.txt as HEAD has it", file_text_is("cee\n"));
            d.settle();
            the_window_asked_nothing("a file missing from the disk opened");

            d.app.open_editor_file("a.txt".into());
            d.run_until("a.txt", file_text_is("one\ntwo\n"));
            d.settle();
            take_window_thread_work();
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("another program's edit");
            d.app.refresh_state();
            d.run_until(
                "a.txt as changed on the disk",
                file_text_is("one\ntwo\nthree\n"),
            );
            d.settle();
            the_window_asked_nothing("a file changed on the disk, at a refresh");
        }
    );
}

/// A blame of 5 000 lines lays out the rows on screen, at the top and scrolled.
#[test]
fn history_blame__e2e_a_long_file_draws_only_the_rows_on_screen() {
    run_isolated!(
        "history_blame__e2e_a_long_file_draws_only_the_rows_on_screen",
        |area| {
            let repo = fixture_repo(area);
            let text: String = (0..5_000).map(|n| format!("line {n}\n")).collect();
            fs::write(repo.join("long.txt"), text).expect("write long.txt");
            git(&repo, &["add", "long.txt"]);
            git(&repo, &["commit", "-qm", "a long file"]);
            let mut d = Driver::open(&repo);
            d.app.open_editor_file("long.txt".into());
            d.settle();
            take_window_thread_work();
            d.click_label("Toggle Git Blame");
            d.run_until("the blame", |app| app.editor_blame.result.is_some());
            d.settle();
            the_window_asked_nothing("the blame");
            // About 40 rows of five texts each, and the panels around.
            assert!(d.texts.len() < 600, "{} texts", d.texts.len());
            assert!(d.widgets.len() < 600, "{} widgets", d.widgets.len());
            assert!(d.has("line 0"), "{:?}", d.visible_labels());
            let over_text = text_rect(&d, "line 3").center();
            d.step(vec![Event::PointerMoved(over_text)]);
            d.step(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -1.0e6),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }]);
            d.settle_until_still();
            assert!(d.has("line 4999"), "{:?}", d.visible_labels());
            assert!(d.texts.len() < 600, "{} texts", d.texts.len());
        }
    );
}

/// The *Git LFS* submenu of a file: the patterns and the attributes are read on a thread from
/// the moment the menu opens, and the entries come when they are known.
#[test]
fn lfs_lock__e2e_the_attributes_are_read_off_the_window_thread() {
    run_isolated!(
        "lfs_lock__e2e_the_attributes_are_read_off_the_window_thread",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join(".gitattributes"), "*.txt filter=lfs\n").unwrap();
            git(&repo, &["add", ".gitattributes"]);
            git(&repo, &["commit", "-qm", "patterns"]);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.settle();
            take_window_thread_work();
            d.context_click_label("b.txt");
            d.settle_until_still();
            the_window_asked_nothing("the file's menu");
            d.click_label(crate::labels::GIT_LFS_SUBMENU);
            d.settle_until_still();
            the_window_asked_nothing("its Git LFS submenu");
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains(crate::labels::LOCK_LFS_FILE)),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            take_window_thread_work();
            d.key(Key::P, Modifiers::CTRL | Modifiers::SHIFT);
            d.settle_until_still();
            the_window_asked_nothing("the palette");
        }
    );
}

/// A file over the size the diff stops at, without writing 50 MB: text at its start, then zeros.
fn huge_file(path: &Path) {
    let huge = fs::File::create(path).expect("create a huge file");
    std::io::Write::write_all(&mut &huge, &b"a line of a log\n".repeat(600)).expect("write it");
    huge.set_len(ctrlgit_core::ops::DIFF_SIZE_LIMIT + 1)
        .expect("grow it");
}

/// A file too large to read unasked says its size, from the working tree and from a commit, and
/// *Show Anyway* reads it; its blame asks by itself.
#[test]
fn diff_file_view__e2e_a_file_too_large_is_read_only_when_asked() {
    run_isolated!(
        "diff_file_view__e2e_a_file_too_large_is_read_only_when_asked",
        |area| {
            let repo = fixture_repo(area);
            huge_file(&repo.join("huge.log"));
            git(&repo, &["add", "huge.log"]);
            git(&repo, &["commit", "-qm", "a huge file"]);
            let head = head_hash(&repo);
            let mut d = Driver::open(&repo);
            d.settle();
            take_window_thread_work();

            d.app.editor_blame_active = true;
            d.app
                .open_file_at("huge.log".into(), Some(head), false, None, None);
            d.settle();
            let said = "This file is too large to show (50.00 MB).";
            assert!(d.has(said), "its blame: {:?}", d.visible_labels());
            assert!(d.app.editor_blame_active);
            d.app
                .toggle_blame(crate::app::file_reads::BlameTarget::Editor);
            d.settle();
            assert!(d.has(said), "a commit's file: {:?}", d.visible_labels());

            d.app.close_file_view();
            d.app.open_editor_file("huge.log".into());
            d.settle();
            assert!(d.has(said), "{:?}", d.visible_labels());
            assert_eq!(d.app.editor_file_content.as_deref(), Some(""));
            d.click_label("Show Anyway");
            d.run_until("the file", |app| {
                app.editor_file_content
                    .as_deref()
                    .is_some_and(|text| text.starts_with("a line of a log\n"))
            });
            the_window_asked_nothing("a file too large");
        }
    );
}

/// A file no commit has says so where its blame would be, the blame stays on, and the next file
/// has its blame. It turned itself off, and the reason passed in the status bar.
#[test]
fn history_blame__e2e_a_file_not_committed_says_so_and_the_next_has_its_blame() {
    run_isolated!(
        "history_blame__e2e_a_file_not_committed_says_so_and_the_next_has_its_blame",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("new.txt"), "new\n").expect("an untracked file");
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("edit a.txt");
            let mut d = Driver::open(&repo);
            d.app.open_editor_file("new.txt".into());
            d.settle();
            d.click_label("Toggle Git Blame");
            d.settle();
            let said = "This file is not committed yet: it has no blame";
            assert!(d.has(said), "{:?}", d.visible_labels());
            assert!(d.app.editor_blame_active);

            d.app.open_editor_file("a.txt".into());
            d.settle();
            assert!(!d.has(said));
            assert!(d.has("three"), "{:?}", d.visible_labels());
            // The line changed in the working tree is nobody's: nothing to go to.
            assert!(d.has("Not committed"), "{:?}", d.visible_labels());
            let at = text_rect(&d, "Not committed").center();
            d.click(at);
            d.settle();
            assert!(d.app.editor_file_path.is_some(), "still in the blame");
            // A committed line's hash shows its commit.
            let hash = git_stdout(&repo, &["rev-parse", "--short=7", "HEAD"]);
            let at = text_rect(&d, hash.trim()).center();
            d.click(at);
            d.settle();
            assert!(d.app.editor_file_path.is_none(), "the commit in the graph");
            assert_eq!(
                d.app.commit_detail.as_ref().map(|c| c.hash.clone()),
                Some(head_hash(&repo))
            );
        }
    );
}

/// `git blame` commands run since the log entry `after`.
fn blames_since(repo: &Path, after: u64) -> Vec<String> {
    git_commands_since(repo, after)
        .into_iter()
        .filter(|command| command.contains("blame"))
        .collect()
}

/// The blame of a working-tree file follows the file and `HEAD`: read again at the refresh that
/// finds one of them changed, and only then.
#[test]
fn history_blame__e2e_the_blame_follows_the_file_and_head() {
    run_isolated!(
        "history_blame__e2e_the_blame_follows_the_file_and_head",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.open_editor_file("a.txt".into());
            d.app.editor_blame_active = true;
            let lines = |n: usize, committed: bool| {
                move |app: &CtrlGitApp| {
                    app.editor_blame.result.as_ref().is_some_and(|blame| {
                        blame.lines.len() == n
                            && blame.lines.iter().all(|l| l.committed) == committed
                    })
                }
            };
            d.run_until("the blame", lines(2, true));
            d.settle();

            let after = last_git_command_id();
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.settle_until_still();
            assert_eq!(blames_since(&repo, after), Vec::<String>::new());

            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("another program's edit");
            d.app.refresh_state();
            d.run_until("the blame of the file as changed", lines(3, false));
            d.settle();

            // The same file, in a commit made in a terminal: its line has an author now.
            take_window_thread_work();
            git(&repo, &["commit", "-qam", "three"]);
            d.app.refresh_state();
            d.run_until("the blame at the new HEAD", lines(3, true));
            d.settle();
            the_window_asked_nothing("the blame read again");
        }
    );
}

/// *Ignore whitespace and moves* changed while a commit's file is blamed: read again at that
/// commit. It read the working tree's.
#[test]
fn history_blame__e2e_the_whitespace_setting_keeps_the_commit_s_file() {
    run_isolated!(
        "history_blame__e2e_the_whitespace_setting_keeps_the_commit_s_file",
        |area| {
            let repo = fixture_repo(area);
            let base = git_stdout(&repo, &["rev-parse", "HEAD~1"])
                .trim()
                .to_string();
            let mut d = Driver::open(&repo);
            d.app.editor_blame_active = true;
            d.app
                .open_file_at("a.txt".into(), Some(base.clone()), false, None, None);
            let at_base = |app: &CtrlGitApp| {
                app.editor_blame
                    .result
                    .as_ref()
                    .is_some_and(|b| b.content == ["one"])
            };
            d.run_until("the blame at the commit", at_base);
            let after = last_git_command_id();
            d.app.config.blame_ignore_whitespace_and_moves = true;
            d.settle();
            d.run_until("the blame with -w -M", at_base);
            let read = blames_since(&repo, after);
            assert!(
                read.iter()
                    .all(|c| c.contains("-w -M") && c.contains(&base))
                    && !read.is_empty(),
                "{read:?}"
            );
        }
    );
}

/// *View: Toggle Git Blame* in the palette: the file view's and the diff's button, with why not
/// when there is none.
#[test]
fn history_blame__e2e_the_palette_toggles_the_blame_or_says_why_not() {
    run_isolated!(
        "history_blame__e2e_the_palette_toggles_the_blame_or_says_why_not",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("picture.png"), b"\x89PNG").expect("an image");
            let mut d = Driver::open(&repo);
            let command = PaletteCommand::ToggleBlame;
            let why = |d: &Driver| command.unavailable(&d.app.palette_context());
            assert_eq!(command.title(), "View: Toggle Git Blame");
            assert_eq!(why(&d), Some("Open a file or its diff first"));

            d.app.open_editor_file("picture.png".into());
            d.settle();
            assert_eq!(why(&d), Some("An image has no lines to blame"));

            d.app.open_editor_file("a.txt".into());
            d.settle();
            assert_eq!(why(&d), None);
            assert_eq!(command.state(&d.app.palette_context()), Some(false));
            d.app.execute_palette_command(command);
            d.settle();
            assert_eq!(command.state(&d.app.palette_context()), Some(true));
            assert!(d.app.editor_blame.result.is_some());
            d.app.execute_palette_command(command);
            assert!(!d.app.editor_blame_active);

            d.app.close_file_view();
            d.click_label("Changes");
            d.settle();
            d.click_label("b.txt");
            d.settle();
            assert_eq!(why(&d), None);
            d.app.execute_palette_command(command);
            d.run_until("the diff's blame", |app| app.diff_blame.result.is_some());
            assert_eq!(command.state(&d.app.palette_context()), Some(true));

            // The bisect, shown in the place of any file.
            git(&repo, &["bisect", "start"]);
            git(&repo, &["bisect", "good", "HEAD~1"]);
            d.app.refresh_state();
            d.run_until("the bisect", |app| {
                app.repo_state.as_ref().is_some_and(|r| r.bisect.is_some())
            });
            d.app.bisect_open = true;
            assert_eq!(why(&d), Some("Open a file or its diff first"));
            d.app.bisect_open = false;

            d.app.config.blame_enabled = false;
            d.settle();
            assert_eq!(
                why(&d),
                Some("Blame is turned off in Settings → Diff, Blame & Merge")
            );
        }
    );
}

/// Settings says what the row does: it shows or hides the button, CtrlGit has no inline blame.
#[test]
fn history_blame__e2e_settings_promises_the_button_only() {
    run_isolated!(
        "history_blame__e2e_settings_promises_the_button_only",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            d.key(Key::Comma, Modifiers::CTRL);
            d.app.settings_state.search_query = "blame".into();
            d.settle_until_still();
            assert!(d.app.config.blame_enabled);
            let labels = d.visible_labels();
            assert!(
                !labels.iter().any(|l| l.to_lowercase().contains("inline")),
                "{labels:?}"
            );
            d.click_label("Show the blame button");
            assert!(!d.app.config.blame_enabled);
        }
    );
}

/// The *AI Assistant* page: the programs that could answer are looked for on a thread, and the
/// page says who answers once they were.
#[test]
fn settings_ai__e2e_the_programs_are_looked_for_off_the_window_thread() {
    run_isolated!(
        "settings_ai__e2e_the_programs_are_looked_for_off_the_window_thread",
        |area| {
            let mut config = test_config();
            config.ai.provider = ctrlgit_core::AiProvider::Copilot;
            let mut d = Driver::open_with_config(&fixture_repo(area), config);
            d.settle();
            take_window_thread_work();
            d.key(Key::Comma, Modifiers::CTRL);
            d.click_label("AI Assistant");
            crate::tool_probe::settle();
            d.settle();
            the_window_asked_nothing("the AI page");
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|l| l.contains("is not installed")),
                "{:?}",
                d.visible_labels()
            );
        }
    );
}

/// The text of a file, up to 50 MB and more when asked, goes when its view closes.
#[test]
fn diff_file_view__e2e_a_file_closed_frees_its_text() {
    run_isolated!("diff_file_view__e2e_a_file_closed_frees_its_text", |area| {
        let mut d = Driver::open(&fixture_repo(area));
        d.app.open_editor_file("a.txt".into());
        d.settle();
        let text = std::sync::Arc::downgrade(d.app.editor_file_content.as_ref().unwrap());
        assert!(text.upgrade().is_some_and(|text| text.contains("one")));
        d.app.close_file_view();
        d.settle();
        // The syntax colouring's thread holds the text while its job waits or runs, and lets it
        // go when it sees no view wants it (`syntax::run_job`): on a loaded runner after the
        // frames of `settle` (review of the 0.34, minor 35).
        d.run_until("the text freed", |_| text.strong_count() == 0);

        // The other ways out: the graph, the working changes, the reflog, its own tab.
        for way in ["Graph", "Changes", "reflog", "a.txt"] {
            d.app.open_editor_file("a.txt".into());
            d.settle();
            let text = std::sync::Arc::downgrade(d.app.editor_file_content.as_ref().unwrap());
            match way {
                "reflog" => d.app.execute_palette_command(PaletteCommand::OpenReflog),
                tab => {
                    // The topmost whose label starts so: the file's tab closes it.
                    let hits = d.texts.iter().filter(|hit| hit.text.starts_with(tab));
                    let top = hits.min_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
                    let at = top.expect("its tab").rect.center();
                    d.click(at);
                }
            }
            d.settle();
            assert_eq!(d.app.editor_file_path, None, "{way}");
            d.run_until(&format!("the text freed by {way}"), |_| {
                text.strong_count() == 0
            });
            d.app.active_tab = AppTab::Graph;
        }
    });
}

/// Saved from its diff, a file does not take the place of the one in the file view behind it.
#[test]
fn diff_file_view__e2e_a_save_from_a_diff_leaves_the_file_view_s_read_alone() {
    run_isolated!(
        "diff_file_view__e2e_a_save_from_a_diff_leaves_the_file_view_s_read_alone",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            let editor = CodeEditor::open(&d.app.repo_root, "dir/b.txt").expect("its editor");
            d.app.editors.insert("dir/b.txt".into(), editor);
            // Both in the same frame: the read of a.txt is under way.
            d.app.open_editor_file("a.txt".into());
            d.app.write_editor_file("dir/b.txt");
            d.settle();
            let text = d.app.editor_file_content.as_deref().unwrap_or_default();
            assert_eq!(text, "one\ntwo\n");
        }
    );
}

/// A blame git refused is asked for again by the button, and one of a file not committed when
/// the file is staged: neither changes the file nor `HEAD`.
#[test]
fn history_blame__e2e_a_blame_that_failed_is_tried_again() {
    run_isolated!(
        "history_blame__e2e_a_blame_that_failed_is_tried_again",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["config", "blame.ignoreRevsFile", "missing-revs"]);
            let mut d = Driver::open(&repo);
            d.app.open_editor_file("a.txt".into());
            d.settle();
            d.click_label("Toggle Git Blame");
            d.settle();
            let failed = |d: &Driver| {
                d.visible_labels()
                    .iter()
                    .any(|label| label.starts_with("Blame failed:"))
            };
            assert!(failed(&d), "{:?}", d.visible_labels());
            git(&repo, &["config", "--unset", "blame.ignoreRevsFile"]);
            d.click_label("Toggle Git Blame");
            d.settle();
            d.click_label("Toggle Git Blame");
            d.settle();
            assert!(!failed(&d), "{:?}", d.visible_labels());
            assert!(d.app.editor_blame.result.is_some());

            fs::write(repo.join("new.txt"), "new\n").expect("an untracked file");
            d.app.open_editor_file("new.txt".into());
            d.settle();
            assert!(d.has("This file is not committed yet: it has no blame"));
            d.app.stage_paths(vec!["new.txt".into()]);
            d.run_until("the blame of the file staged", |app| {
                app.editor_blame.result.is_some()
            });
            d.settle();
            assert!(d.has("Not committed"), "{:?}", d.visible_labels());
        }
    );
}

/// A blame off the screen (another tab, a diff over it) is not read again at a refresh: on a long history it is
/// seconds of git for nobody. It is when it is shown again.
#[test]
fn history_blame__e2e_a_blame_off_the_screen_is_not_read_again() {
    run_isolated!(
        "history_blame__e2e_a_blame_off_the_screen_is_not_read_again",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            d.app.open_editor_file("a.txt".into());
            d.app.editor_blame_active = true;
            d.settle();
            assert!(d.app.editor_blame.result.is_some());
            d.app.active_tab = AppTab::Compare;
            d.settle();
            let after = last_git_command_id();
            git(&repo, &["commit", "-q", "--allow-empty", "-m", "elsewhere"]);
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.settle_until_still();
            assert_eq!(blames_since(&repo, after), Vec::<String>::new());
            d.app.active_tab = AppTab::Graph;
            d.settle();
            assert!(d.app.editor_blame.result.is_some(), "shown again, read");
            assert_eq!(blames_since(&repo, after).len(), 1);
        }
    );
}

/// The git of *Settings → General*: looked for on `PATH` on a thread, the first time included,
/// and said once found.
#[test]
fn settings_git_executable__e2e_the_git_on_path_is_looked_up_off_the_window_thread() {
    run_isolated!(
        "settings_git_executable__e2e_the_git_on_path_is_looked_up_off_the_window_thread",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            d.settle();
            take_window_thread_work();
            d.app.settings_state.active_category = crate::settings::SettingsCategory::General;
            d.app.active_tab = AppTab::Settings;
            d.step(Vec::new());
            crate::tool_probe::settle();
            d.settle();
            the_window_asked_nothing("the General page");
            let found = match ctrlgit_core::git::exec::find_system_git() {
                Ok(path) => format!("Will run {}", path.display()),
                Err(_) => "git was not found on PATH".to_string(),
            };
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|label| label.contains(&found)),
                "{found}: {:?}",
                d.visible_labels()
            );
        }
    );
}

/// *Settings → Git LFS* of a repository does not wait for the server of the one left.
#[test]
fn lfs_status__e2e_a_read_of_another_repository_is_not_waited_for() {
    run_isolated!(
        "lfs_status__e2e_a_read_of_another_repository_is_not_waited_for",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join(".gitattributes"), "*.psd filter=lfs\n").unwrap();
            let mut d = Driver::open(&repo);
            let (_server_that_never_answers, rx) = crossbeam_channel::bounded(1);
            d.app.settings_state.lfs_state_rx = Some(("/another/repository".into(), rx));
            d.app.settings_state.active_category = crate::settings::SettingsCategory::GitLfs;
            d.app.active_tab = AppTab::Settings;
            d.run_until("this repository's patterns", |app| {
                app.settings_state
                    .cached_lfs_state
                    .as_ref()
                    .is_some_and(|(root, lfs)| {
                        *root == app.repo_root && lfs.tracked_patterns == ["*.psd"]
                    })
            });
            // Git LFS, where it is installed, writes in the repository as it is asked for its files: the
            // test's folder could not be removed under it (the Linux runner, 01/01/2027).
            d.run_until("Git LFS to have answered", |app| {
                app.settings_state.lfs_state_rx.is_none()
            });
        }
    );
}

/// *Show Anyway* on a commit's file, then another row clicked while it is read: the click wins,
/// and the file is read once its view is back. It stayed on *Reading the file…* for ever.
#[test]
fn diff_file_view__e2e_a_large_file_left_while_it_is_read_comes_when_shown_again() {
    run_isolated!(
        "diff_file_view__e2e_a_large_file_left_while_it_is_read_comes_when_shown_again",
        |area| {
            let repo = fixture_repo(area);
            huge_file(&repo.join("huge.log"));
            git(&repo, &["add", "huge.log"]);
            git(&repo, &["commit", "-qm", "a huge file"]);
            let mut d = Driver::open(&repo);
            let head = head_hash(&repo);
            d.app
                .open_file_at("huge.log".into(), Some(head), false, None, None);
            d.settle();
            d.app.show_large_editor_file("huge.log");
            d.app.inspector_state.selected_file = Some(ctrlgit_core::FileChange {
                path: "a.txt".into(),
                status: "M".into(),
                old_path: None,
            });
            d.app.inspector_state.diff_content = Some("".into());
            d.run_until("the read to give way", |app| {
                app.editor_revision_read.is_none()
            });
            d.app.inspector_state.selected_file = None;
            d.app.inspector_state.diff_content = None;
            d.run_until("the file", |app| {
                app.editor_file_content
                    .as_deref()
                    .is_some_and(|text| text.starts_with("a line of a log\n"))
            });
        }
    );
}

/// The blame left on from the file before goes at an image and at a file shown in hex, whose
/// bars have no button to turn it off: it drew itself there and was read at every refresh.
#[test]
fn history_blame__e2e_an_image_and_a_hex_file_have_none() {
    run_isolated!(
        "history_blame__e2e_an_image_and_a_hex_file_have_none",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("pic.svg"), "<svg></svg>\n").expect("an image");
            fs::write(repo.join("raw.bin"), b"\0\x01\x02\0").expect("a binary file");
            git(&repo, &["add", "pic.svg", "raw.bin"]);
            git(&repo, &["commit", "-qm", "no text"]);
            fs::write(repo.join("pic.svg"), "<svg> </svg>\n").expect("the image changed");
            fs::write(repo.join("raw.bin"), b"\0\x01\x03\0").expect("the file changed");
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.settle();
            for file in ["pic.svg", "raw.bin"] {
                d.click_label("b.txt");
                d.settle();
                d.click_label("Toggle Git Blame");
                d.run_until("the blame", |app| app.diff_blame.result.is_some());
                d.click_label(file);
                d.settle();
                assert!(!d.app.diff_blame_active, "{file}");
                let after = last_git_command_id();
                d.app.refresh_state();
                d.run_until("the refresh", |app| !app.is_refreshing);
                d.settle();
                assert_eq!(blames_since(&repo, after), Vec::<String>::new(), "{file}");
            }
        }
    );
}

/// A save from a diff's editor drops the pictures shown, kept by path: an SVG's are then read
/// again.
#[test]
fn diff_file_view__e2e_a_save_from_a_diff_drops_the_pictures_kept() {
    run_isolated!(
        "diff_file_view__e2e_a_save_from_a_diff_drops_the_pictures_kept",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            let editor = CodeEditor::open(&d.app.repo_root, "dir/b.txt").expect("its editor");
            d.app.editors.insert("dir/b.txt".into(), editor);
            d.app.image_diff_state.current_key = Some("the picture before".into());
            d.app.write_editor_file("dir/b.txt");
            assert_eq!(d.app.image_diff_state.current_key, None);
        }
    );
}

/// EDITOR-3: a save with no room left cut the file, did not say so, and the next one laid it to
/// another program. No room is the largest file this process may write (it is the test's own).
#[cfg(unix)]
#[test]
fn diff_edit_file__e2e_a_save_with_no_room_keeps_the_file_and_the_text() {
    run_isolated!(
        "diff_edit_file__e2e_a_save_with_no_room_keeps_the_file_and_the_text",
        |area| {
            fn largest_file(bytes: libc::rlim_t) {
                // SAFETY: plain values; the signal is ignored so that the write fails instead.
                unsafe {
                    libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
                    let limit = libc::rlimit {
                        rlim_cur: bytes,
                        rlim_max: libc::RLIM_INFINITY,
                    };
                    assert_eq!(libc::setrlimit(libc::RLIMIT_FSIZE, &limit), 0);
                }
            }
            let save = |d: &mut Driver| {
                d.key(Key::S, Modifiers::COMMAND);
                d.settle_until_still();
            };
            let repo = fixture_repo(area);
            let work = "the work of the day\n".repeat(100);
            fs::write(repo.join("dir/b.txt"), &work).unwrap();
            let mut d = Driver::open(&repo);
            d.app.open_file_in_editor("dir/b.txt".to_string());
            d.settle_until_still();
            let editor = d.app.editors.get_mut("dir/b.txt").expect("the editor");
            editor.text.push_str(&"more\n".repeat(4000));

            largest_file(8192);
            save(&mut d);
            largest_file(libc::RLIM_INFINITY);

            let said = status_text(&d.app);
            assert!(
                said.starts_with("Could not save 'dir/b.txt': ")
                    && said.ends_with("The file is as it was."),
                "{said}"
            );
            assert_eq!(fs::read_to_string(repo.join("dir/b.txt")).unwrap(), work);
            assert!(d.app.editors["dir/b.txt"].is_dirty(), "the text is kept");

            save(&mut d);
            assert!(
                d.app.prompt_modal.is_none(),
                "never another program's: {:?}",
                d.visible_labels()
            );
            let saved = fs::read_to_string(repo.join("dir/b.txt")).unwrap();
            assert!(saved.starts_with(&work) && saved.ends_with("more\n"));
        }
    );
}

#[test]
fn diff_edit_file__e2e_the_copy_of_a_save_cut_by_a_crash_is_said_on_opening() {
    run_isolated!(
        "diff_edit_file__e2e_the_copy_of_a_save_cut_by_a_crash_is_said_on_opening",
        |area| {
            let repo = fixture_repo(area);
            fs::create_dir_all(repo.join(".git/ctrlgit-saving")).unwrap();
            fs::write(repo.join(".git/ctrlgit-saving/1-0-b.txt"), "whole\n").unwrap();
            let mut d = Driver::open(&repo);
            d.run_until("the message", |app| {
                status_text(app).starts_with("CtrlGit was closed while it was writing a file")
            });
            assert!(status_text(&d.app).contains("1-0-b.txt"));
        }
    );
}
