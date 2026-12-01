//! Review 2026-12-01, flows: the discard confirmation that reads the working tree's guard on a
//! thread (`GuardRead`), *Discard Submodule Changes…* and *Restore*, used as a user would:
//! clicks and keys while the read is in flight, tab switches, files written between the question
//! and the click, thousands of files, nested, broken and bare repositories. Built only with
//! `--cfg flows_discard1201`.

use super::*;
use crate::app::prompt_modal::GuardRead;

/// A `git` that waits while `hold` exists, then runs the real one: the guard's read can be kept
/// in flight for as long as a test needs it.
struct Hold {
    file: PathBuf,
}

impl Hold {
    fn new(area: &Path) -> (Self, PathBuf) {
        let real = String::from_utf8(
            Command::new("sh")
                .args(["-c", "command -v git"])
                .output()
                .expect("look up git")
                .stdout,
        )
        .expect("utf-8")
        .trim()
        .to_string();
        let file = area.join("hold");
        let script = area.join("slow-git");
        fs::write(
            &script,
            format!(
                "#!/bin/sh\nwhile [ -e '{}' ]; do sleep 0.01; done\nexec '{}' \"$@\"\n",
                file.display(),
                real
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        (Self { file }, script)
    }
    fn on(&self) {
        fs::write(&self.file, "").unwrap();
    }
    fn off(&self) {
        let _ = fs::remove_file(&self.file);
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.off();
    }
}

fn config_with_git(script: &Path) -> CtrlGitConfig {
    CtrlGitConfig {
        git_use_custom_executable: true,
        git_executable_path: script.to_string_lossy().into_owned(),
        ..test_config()
    }
}

/// A frame or a few, without waiting for the reads (`settle` waits for them).
fn frames(d: &mut Driver, n: usize) {
    for _ in 0..n {
        d.step(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A click that does not wait for the reads it starts.
fn tap(d: &mut Driver, pos: Pos2) {
    d.clock += 1.0;
    d.step(vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        d.step(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }
    frames(d, 2);
}

fn tap_label(d: &mut Driver, label: &str) {
    let pos = d
        .target(label)
        .unwrap_or_else(|| panic!("no `{label}`: {:?}", d.visible_labels()));
    tap(d, pos);
}

/// A key that does not wait for the reads it starts.
fn press(d: &mut Driver, key: Key, modifiers: Modifiers) {
    d.step(vec![Event::ModifiersChanged(modifiers)]);
    for pressed in [true, false] {
        d.step(vec![Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }]);
    }
    d.step(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    frames(d, 2);
}

fn reading(app: &CtrlGitApp) -> Option<u64> {
    match &app.prompt_modal {
        Some(PromptModal::DestructiveConfirm {
            read: GuardRead::Reading(id),
            ..
        }) => Some(*id),
        _ => None,
    }
}

fn read_done(app: &CtrlGitApp) -> bool {
    matches!(
        &app.prompt_modal,
        Some(PromptModal::DestructiveConfirm {
            read: GuardRead::Read(_),
            ..
        })
    )
}

fn shown_preview(app: &CtrlGitApp) -> ctrlgit_core::ops::WorkingTreePreview {
    match &app.prompt_modal {
        Some(PromptModal::DestructiveConfirm {
            read: GuardRead::Read(Ok(read)),
            ..
        }) => read.preview.clone(),
        other => panic!("no read preview: {other:?}"),
    }
}

fn note_of(app: &CtrlGitApp) -> String {
    match &app.prompt_modal {
        Some(PromptModal::DestructiveConfirm {
            read: GuardRead::Read(Ok(read)),
            ..
        }) => read.note.clone().unwrap_or_default(),
        other => panic!("no read: {other:?}"),
    }
}

const SPINNER: &str = "Checking what else the discard reaches\u{2026}";

/// The fixture, a second changed file in it, opened with the git that can be held.
fn held_repo(area: &Path) -> (PathBuf, Hold, Driver) {
    let repo = fixture_repo(area);
    fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").unwrap();
    let (hold, script) = Hold::new(area);
    let d = Driver::open_with_config(&repo, config_with_git(&script));
    (repo, hold, d)
}

/// While the read is in flight: the spinner line is there, the destructive button is off and a
/// click on it does nothing, Enter on the focused Cancel closes it, Tab then Enter does not
/// discard, Esc closes it at once; nothing on disk changes. Once read, Tab reaches the button
/// and Enter discards.
#[test]
fn flows1201_keys_and_clicks_while_the_read_is_in_flight() {
    run_isolated!(
        "flows1201_keys_and_clicks_while_the_read_is_in_flight",
        |area| {
            let (repo, hold, mut d) = held_repo(area);
            d.click_label("Changes");
            d.settle();

            // Esc while reading.
            hold.on();
            tap_label(&mut d, "Discard changes\u{2026} dir/b.txt");
            frames(&mut d, 5);
            assert!(reading(&d.app).is_some(), "{:?}", d.app.prompt_modal);
            assert!(d.has(SPINNER), "{:?}", d.visible_labels());
            assert_eq!(d.enabled("Discard changes"), Some(false));
            d.assert_window_on_screen("Discard Changes", "while reading");
            tap_label(&mut d, "Discard changes");
            assert!(
                reading(&d.app).is_some(),
                "the click on the disabled button closed it"
            );
            press(&mut d, Key::Escape, Modifiers::NONE);
            assert!(d.app.prompt_modal.is_none(), "Esc did not close it");
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );

            // Enter while reading: the focused safe button.
            hold.off();
            d.settle();
            hold.on();
            tap_label(&mut d, "Discard changes\u{2026} dir/b.txt");
            frames(&mut d, 3);
            assert!(reading(&d.app).is_some());
            press(&mut d, Key::Enter, Modifiers::NONE);
            frames(&mut d, 3);
            eprintln!(
                "after Enter while reading: {:?}",
                d.app.prompt_modal.is_some()
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );

            // Tab, then Enter, while reading.
            if d.app.prompt_modal.is_none() {
                hold.off();
                d.settle();
                hold.on();
                tap_label(&mut d, "Discard changes\u{2026} dir/b.txt");
                frames(&mut d, 3);
            }
            press(&mut d, Key::Tab, Modifiers::NONE);
            eprintln!(
                "after Tab while reading: dialog {:?}, focus {:?}, status {:?}",
                d.app.prompt_modal.is_some(),
                d.ctx.memory(|m| m.focused()),
                status_text(&d.app)
            );
            press(&mut d, Key::Enter, Modifiers::NONE);
            frames(&mut d, 3);
            eprintln!(
                "git status after Tab+Enter: {:?}, status bar {:?}",
                git_stdout(&repo, &["status", "--porcelain"]),
                status_text(&d.app)
            );
            eprintln!(
                "after Tab+Enter while reading: dialog {:?}, focus {:?}",
                d.app.prompt_modal.is_some(),
                d.ctx.memory(|m| m.focused())
            );
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );
            assert!(d.app.local_jobs_pending == 0, "a job started while reading");

            // The read arrives: the button turns on; Tab reaches it from Cancel, Enter discards.
            if d.app.prompt_modal.is_none() {
                tap_label(&mut d, "Discard changes\u{2026} dir/b.txt");
            }
            hold.off();
            d.run_until("the read", read_done);
            d.settle();
            assert!(!d.has(SPINNER));
            assert_eq!(d.enabled("Discard changes"), Some(true));
            press(&mut d, Key::Tab, Modifiers::NONE);
            press(&mut d, Key::Enter, Modifiers::NONE);
            d.run_until("the discard", |_| {
                fs::read_to_string(repo.join("dir/b.txt")).unwrap_or_default() == "bee\n"
            });
            assert_eq!(
                fs::read_to_string(repo.join("a.txt")).unwrap(),
                "one\ntwo\nthree\n"
            );
        }
    );
}

/// Closed while its read is in flight, a question asked again about another file: the first
/// read's answer, arriving later, never lands on the second dialog; the second one shows its own
/// and discards only its file.
#[test]
fn flows1201_a_late_read_never_lands_on_the_next_dialog() {
    run_isolated!(
        "flows1201_a_late_read_never_lands_on_the_next_dialog",
        |area| {
            let (repo, hold, mut d) = held_repo(area);
            d.click_label("Changes");
            d.settle();
            hold.on();
            tap_label(&mut d, "Discard changes\u{2026} dir/b.txt");
            let first = reading(&d.app).expect("reading");
            press(&mut d, Key::Escape, Modifiers::NONE);
            assert!(d.app.prompt_modal.is_none());
            // The other file, while the first read still waits.
            d.app
                .request_destructive(DestructiveAction::DiscardFiles(vec!["a.txt".into()]));
            frames(&mut d, 2);
            let second = reading(&d.app).expect("reading again");
            assert_ne!(first, second);
            hold.off();
            d.run_until("the second read", read_done);
            d.settle();
            let preview = shown_preview(&d.app);
            assert!(preview.loses("a.txt"), "{preview:?}");
            assert!(
                !preview.loses("dir/b.txt"),
                "the first read landed: {preview:?}"
            );
            assert_eq!(d.app.reads_pending, 0);
            for id in [first, second] {
                let kept = d.app.repaint.data(|data| {
                    data.get_temp::<Option<prompt_modal::GuardAnswer>>(prompt_modal::guard_read_id(
                        id,
                    ))
                });
                assert!(kept.is_none(), "answer {id} still in egui's memory");
            }
            d.click_label("Discard changes");
            d.run_until("a.txt discarded", |_| {
                fs::read_to_string(repo.join("a.txt")).unwrap() == "one\ntwo\n"
            });
            d.run_until("jobs done", jobs_and_their_refresh_done);
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );
        }
    );
}

/// The read in flight, the user goes to another repository tab (Ctrl+Tab, or *Open*): the
/// dialog closes and the status bar names it; the late answer lands nowhere, neither on a
/// discard asked in the other repository nor on one asked again on coming back.
#[test]
fn flows1201_a_tab_switch_while_reading_closes_the_question_and_drops_its_answer() {
    run_isolated!(
        "flows1201_a_tab_switch_while_reading_closes_the_question_and_drops_its_answer",
        |area| {
            let other_area = area.join("other");
            fs::create_dir_all(&other_area).unwrap();
            let second = fixture_repo(&other_area);
            fs::write(second.join("only-second.txt"), "untracked in the second\n").unwrap();
            let (first, hold, mut d) = held_repo(area);
            d.app.open_repository(second.to_string_lossy().into_owned());
            d.run_until("the second repository", |app| {
                app.repo_root == second.to_string_lossy()
                    && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
            });
            d.app.open_repository(first.to_string_lossy().into_owned());
            d.run_until("back on the first", |app| {
                app.repo_root == first.to_string_lossy()
                    && app.repo_state.as_ref().is_some_and(|r| r.changes > 0)
            });
            d.settle();
            assert_eq!(d.app.open_repo_tabs.len(), 2);
            d.click_label("Changes");
            d.settle();

            // Ctrl+Tab while reading.
            hold.on();
            let all = d.app.discard_all_action();
            d.app.request_destructive(all);
            frames(&mut d, 3);
            assert!(reading(&d.app).is_some());
            press(&mut d, Key::Tab, Modifiers::CTRL);
            frames(&mut d, 3);
            let switched = d.app.repo_root == second.to_string_lossy();
            eprintln!(
                "Ctrl+Tab with the dialog open: switched {switched}, dialog {:?}, status {:?}",
                d.app.prompt_modal.is_some(),
                d.app.status_message
            );
            if !switched {
                // Ctrl+Tab is held back while a dialog is up: the way out that is left is Open.
                d.app.open_repository(second.to_string_lossy().into_owned());
                frames(&mut d, 3);
            }
            assert_eq!(d.app.repo_root, second.to_string_lossy());
            assert!(reading(&d.app).is_none(), "the dialog followed the switch");
            let status = status_text(&d.app);
            eprintln!("status after the switch: {status}");
            // In the second repository, a discard asked while the first read still waits.
            d.app
                .request_destructive(DestructiveAction::DiscardFiles(vec![
                    "only-second.txt".into(),
                ]));
            frames(&mut d, 2);
            let in_second = reading(&d.app).expect("reading in the second");
            hold.off();
            d.run_until("the second's read", read_done);
            d.settle();
            let preview = shown_preview(&d.app);
            assert!(preview.loses("only-second.txt"), "{preview:?}");
            assert!(
                !preview.loses("a.txt"),
                "the first repository's read landed: {preview:?}"
            );
            assert!(in_second > 0);
            d.click_label("Cancel");
            d.settle();

            // Back on the first: nothing asked, nothing discarded; asked again it reads anew.
            d.app.open_repository(first.to_string_lossy().into_owned());
            d.run_until("back on the first", |app| {
                app.repo_root == first.to_string_lossy()
            });
            d.settle();
            assert!(d.app.prompt_modal.is_none(), "{:?}", d.app.prompt_modal);
            assert_eq!(
                fs::read_to_string(first.join("dir/b.txt")).unwrap(),
                "bee changed\n"
            );
            assert!(second.join("only-second.txt").exists());
            let all = d.app.discard_all_action();
            d.app.request_destructive(all);
            d.run_until("the read", read_done);
            assert!(shown_preview(&d.app).loses("a.txt"));

            // Back and forth before the answer comes: the late answer never lands on the
            // question asked after coming back.
            d.click_label("Cancel");
            d.settle();
            hold.on();
            let all = d.app.discard_all_action();
            d.app.request_destructive(all);
            frames(&mut d, 2);
            let old = reading(&d.app).expect("reading");
            d.app.open_repository(second.to_string_lossy().into_owned());
            frames(&mut d, 3);
            d.app.open_repository(first.to_string_lossy().into_owned());
            frames(&mut d, 3);
            assert_eq!(d.app.repo_root, first.to_string_lossy());
            d.app
                .request_destructive(DestructiveAction::DiscardFiles(vec!["dir/b.txt".into()]));
            frames(&mut d, 2);
            let new = reading(&d.app).expect("reading again");
            assert_ne!(old, new);
            hold.off();
            d.run_until("the new read", read_done);
            d.settle();
            let preview = shown_preview(&d.app);
            assert!(
                !preview.loses("a.txt"),
                "the Discard All read landed on the Discard of one file: {preview:?}"
            );
            d.click_label("Cancel");
            d.settle();
            assert_eq!(
                fs::read_to_string(first.join("a.txt")).unwrap(),
                "one\ntwo\nthree\n"
            );
        }
    );
}

/// *Discard all changes*: a file written after the question (a new untracked file, an edit of
/// a file that had none) stops the discard with nothing changed and says so; an edit of a file
/// the question named does not stop it.
#[test]
fn flows1201_a_change_written_between_question_and_click() {
    run_isolated!(
        "flows1201_a_change_written_between_question_and_click",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("scratch.txt"), "untracked\n").unwrap();
            let mut d = Driver::open(&repo);
            d.settle();

            for (step, write) in [
                ("a new untracked file", ("fresh.txt", "new\n")),
                (
                    "an edit of a clean tracked file",
                    ("dir/c.txt", "edited later\n"),
                ),
            ] {
                let all = d.app.discard_all_action();
                d.app.request_destructive(all);
                d.run_until("the read", read_done);
                d.settle();
                fs::write(repo.join(write.0), write.1).unwrap();
                d.click_label("Discard all changes");
                d.run_until(step, |app| {
                    status_text(app).contains("changed since the question")
                });
                let status = status_text(&d.app);
                assert!(status.contains(write.0), "{step}: {status}");
                assert_eq!(
                    fs::read_to_string(repo.join(write.0)).unwrap(),
                    write.1,
                    "{step}"
                );
                assert!(repo.join("scratch.txt").exists(), "{step}: something went");
                assert_eq!(
                    fs::read_to_string(repo.join("dir/b.txt")).unwrap(),
                    "bee changed\n",
                    "{step}"
                );
                d.run_until("jobs done", jobs_and_their_refresh_done);
                d.settle();
            }
            // Now asked again, and a named file edited again: it goes as said.
            fs::remove_file(repo.join("fresh.txt")).unwrap();
            let all = d.app.discard_all_action();
            d.app.request_destructive(all);
            d.run_until("the read", read_done);
            d.settle();
            fs::write(repo.join("dir/b.txt"), "edited once more\n").unwrap();
            d.click_label("Discard all changes");
            d.run_until("the discard", jobs_and_their_refresh_done);
            d.settle();
            let status = status_text(&d.app);
            assert!(status.starts_with("Discarded all"), "{status}");
            assert_eq!(git_stdout(&repo, &["status", "--porcelain"]), "");
        }
    );
}

/// Thousands of changed files: the dialog opens at once, stays drawn in a few ms a frame while
/// the read runs and once it is there, its notes are bounded, and it fits the screen.
#[test]
fn flows1201_thousands_of_files() {
    run_isolated!("flows1201_thousands_of_files", |area| {
        let repo = fixture_repo(area);
        fs::create_dir_all(repo.join("many")).unwrap();
        for i in 0..4000 {
            fs::write(repo.join(format!("many/f{i:05}.txt")), "base\n").unwrap();
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "many"]);
        for i in 0..4000 {
            fs::write(repo.join(format!("many/f{i:05}.txt")), "changed\n").unwrap();
        }
        for d in 0..40 {
            fs::create_dir_all(repo.join(format!("new/d{d:02}"))).unwrap();
            for i in 0..50 {
                fs::write(repo.join(format!("new/d{d:02}/u{i:03}.txt")), "u\n").unwrap();
            }
        }
        let (hold, script) = Hold::new(area);
        let mut d = Driver::open_with_config(&repo, config_with_git(&script));
        d.click_label("Changes");
        d.run_until("everything listed", |app| {
            app.repo_state
                .as_ref()
                .is_some_and(|r| r.working.unstaged.len() >= 6000)
        });
        d.settle();
        let before = d.texts.clone();
        hold.on();
        let started = std::time::Instant::now();
        tap_label(&mut d, "Discard");
        eprintln!("click to dialog: {:?}", started.elapsed());
        assert!(
            reading(&d.app).is_some(),
            "{:?}",
            d.app.prompt_modal.is_some()
        );
        let mut worst = Duration::ZERO;
        for _ in 0..20 {
            let t = std::time::Instant::now();
            d.step(Vec::new());
            worst = worst.max(t.elapsed());
        }
        eprintln!("worst frame while reading: {worst:?}");
        d.assert_window_on_screen("Discard All Unstaged Changes", "while reading");
        let t = std::time::Instant::now();
        hold.off();
        d.run_until("the read", read_done);
        eprintln!("read after release: {:?}", t.elapsed());
        d.settle();
        let mut worst = Duration::ZERO;
        for _ in 0..20 {
            let t = std::time::Instant::now();
            d.step(Vec::new());
            worst = worst.max(t.elapsed());
        }
        eprintln!("worst frame once read: {worst:?}");
        eprintln!("note: {}", note_of(&d.app));
        assert!(note_of(&d.app).len() < 2000, "{}", note_of(&d.app));
        d.assert_window_on_screen("Discard All Unstaged Changes", "once read");
        let problems = d.overlay_problems(&before);
        eprintln!("overlay problems: {problems:?}");
        for size in [vec2(800.0, 500.0), vec2(1024.0, 640.0)] {
            d.viewport = size;
            d.settle();
            d.assert_window_on_screen("Discard All Unstaged Changes", &format!("at {size:?}"));
            assert!(
                d.has("Cancel") && d.has("Discard unstaged changes"),
                "{size:?}: {:?}",
                d.visible_labels()
            );
        }
        d.viewport = VIEWPORT;
        d.settle();
        let t = std::time::Instant::now();
        d.click_label("Discard unstaged changes");
        d.run_until("the discard", jobs_and_their_refresh_done);
        eprintln!("confirmed discard: {:?}", t.elapsed());
        assert!(!repo.join("new").exists());
        assert_eq!(
            fs::read_to_string(repo.join("many/f00000.txt")).unwrap(),
            "base\n"
        );
        eprintln!("status: {}", status_text(&d.app));
    });
}

/// A repository with a nested one, a broken one, a bare one, a Skip Worktree file and an
/// Assume Unchanged file with local changes, and an ignored file in an untracked folder: the
/// confirmation of each discard names what the list does not show, fits the screen at three
/// sizes, and what is on disk afterwards is what it said.
#[test]
fn flows1201_nested_broken_bare_and_marked_files() {
    run_isolated!("flows1201_nested_broken_bare_and_marked_files", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join(".gitignore"), "*.log\n").unwrap();
        fs::write(repo.join("sw.cfg"), "committed\n").unwrap();
        fs::write(repo.join("au.cfg"), "committed\n").unwrap();
        git(&repo, &["add", ".gitignore", "sw.cfg", "au.cfg"]);
        git(&repo, &["commit", "-qm", "marked files"]);
        git(&repo, &["update-index", "--skip-worktree", "sw.cfg"]);
        git(&repo, &["update-index", "--assume-unchanged", "au.cfg"]);
        fs::write(repo.join("sw.cfg"), "mine (skip)\n").unwrap();
        fs::write(repo.join("au.cfg"), "mine (assume)\n").unwrap();
        // A nested repository.
        let nested = repo.join("nested");
        fs::create_dir_all(&nested).unwrap();
        git(&nested, &["init", "-q", "-b", "main"]);
        fs::write(nested.join("inner.txt"), "inner\n").unwrap();
        // A broken one.
        fs::create_dir_all(repo.join("tools/broken/.git/objects/aa")).unwrap();
        fs::create_dir_all(repo.join("tools/broken/.git/refs")).unwrap();
        fs::write(repo.join("tools/broken/.git/objects/aa/object"), "obj").unwrap();
        fs::write(repo.join("tools/broken/work.txt"), "work\n").unwrap();
        fs::write(repo.join("tools/loose.txt"), "loose\n").unwrap();
        // A bare one.
        git(
            area,
            &[
                "init",
                "-q",
                "--bare",
                repo.join("remote.git").to_str().unwrap(),
            ],
        );
        // An ignored file in an untracked folder.
        fs::create_dir_all(repo.join("build")).unwrap();
        fs::write(repo.join("build/out.log"), "log\n").unwrap();
        fs::write(repo.join("build/keep.txt"), "untracked\n").unwrap();

        let mut d = Driver::open(&repo);
        d.click_label("Changes");
        d.settle();
        let before = d.texts.clone();
        let all = d.app.discard_all_action();
        d.app.request_destructive(all);
        d.run_until("the read", read_done);
        d.settle();
        let note = note_of(&d.app);
        eprintln!("Discard All note: {note}");
        let drawn = d.visible_labels().join("\n");
        eprintln!("drawn: {drawn}");
        for name in ["tools/broken", "remote.git", "sw.cfg", "au.cfg", "out.log"] {
            assert!(drawn.contains(name), "`{name}` not named: {drawn}");
        }
        let problems = d.overlay_problems(&before);
        assert!(problems.is_empty(), "{problems:?}");
        for size in [vec2(800.0, 500.0), vec2(1024.0, 640.0), VIEWPORT] {
            d.viewport = size;
            d.settle();
            d.assert_window_on_screen("Discard All Changes", &format!("at {size:?}"));
            assert!(
                d.has("Cancel") && d.has("Discard all changes"),
                "{size:?}: {:?}",
                d.visible_labels()
            );
        }
        assert_eq!(d.enabled("Discard all changes"), Some(true));
        d.click_label("Discard all changes");
        d.run_until("the discard", jobs_and_their_refresh_done);
        d.settle();
        let status = status_text(&d.app);
        eprintln!("status: {status}");
        assert!(nested.join("inner.txt").exists());
        assert!(repo.join("tools/broken/work.txt").exists());
        assert!(repo.join("tools/broken/.git/objects/aa/object").exists());
        assert!(repo.join("remote.git/HEAD").exists());
        assert!(repo.join("build/out.log").exists());
        assert!(!repo.join("build/keep.txt").exists());
        assert!(!repo.join("tools/loose.txt").exists());
        assert_eq!(
            fs::read_to_string(repo.join("sw.cfg")).unwrap(),
            "mine (skip)\n"
        );
        assert_eq!(
            fs::read_to_string(repo.join("au.cfg")).unwrap(),
            "mine (assume)\n"
        );
        assert_eq!(fs::read_to_string(repo.join("dir/b.txt")).unwrap(), "bee\n");
    });
}

/// A discard the read refuses (a file of a broken repository's folder given among the paths,
/// a nested repository given): the button stays off, and the note says why; one whose read
/// fails says so and stays off; Esc closes either.
#[test]
fn flows1201_refusals_and_a_failed_read_keep_the_button_off() {
    run_isolated!(
        "flows1201_refusals_and_a_failed_read_keep_the_button_off",
        |area| {
            let repo = fixture_repo(area);
            let nested = repo.join("nested");
            fs::create_dir_all(&nested).unwrap();
            git(&nested, &["init", "-q", "-b", "main"]);
            fs::write(nested.join("inner.txt"), "inner\n").unwrap();
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.settle();
            let rows: Vec<String> = d
                .app
                .repo_state
                .as_ref()
                .unwrap()
                .working
                .unstaged
                .iter()
                .map(|f| f.path.clone())
                .collect();
            eprintln!("rows: {rows:?}");
            d.app
                .request_destructive(DestructiveAction::DiscardFiles(vec![
                    "nested/".into(),
                    "dir/b.txt".into(),
                ]));
            d.run_until("the read", read_done);
            d.settle();
            let drawn = d.visible_labels().join("\n");
            eprintln!("drawn (nested): {drawn}");
            assert_eq!(d.enabled("Discard changes"), Some(false), "{drawn}");
            press(&mut d, Key::Escape, Modifiers::NONE);
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            assert!(nested.join("inner.txt").exists());

            // A file of a bare repository the list shows as untracked, discarded from its row.
            git(area, &["init", "-q", "--bare", repo.join("remote.git").to_str().unwrap()]);
            d.app.refresh_state();
            d.run_until("the bare repository's files listed", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working.unstaged.iter().any(|f| f.path == "remote.git/HEAD")
                })
            });
            d.settle();
            d.app.request_destructive(DestructiveAction::DiscardFiles(vec![
                "remote.git/HEAD".into(),
            ]));
            d.run_until("the read", read_done);
            d.settle();
            let drawn = d.visible_labels().join("\n");
            eprintln!("drawn (bare file): {drawn}");
            let enabled = d.enabled("Discard changes");
            eprintln!("bare file discard enabled: {enabled:?}");
            if enabled == Some(true) {
                d.click_label("Discard changes");
                d.run_until("jobs done", jobs_and_their_refresh_done);
                eprintln!("bare file discard status: {}", status_text(&d.app));
            } else {
                d.click_label("Cancel");
                d.settle();
            }
            assert!(repo.join("remote.git/HEAD").exists(), "the bare repository lost HEAD");

            // A read that fails: the folder taken away under the app.
            let moved = area.join("moved-away");
            fs::rename(&repo, &moved).unwrap();
            d.app
                .request_destructive(DestructiveAction::DiscardFiles(vec!["dir/b.txt".into()]));
            d.run_until("the read", read_done);
            d.settle();
            let drawn = d.visible_labels().join("\n");
            eprintln!("drawn (failed read): {drawn}");
            assert!(
                drawn.contains("Could not check what the discard would do"),
                "{drawn}"
            );
            assert_eq!(d.enabled("Discard changes"), Some(false));
            d.click_label("Cancel");
            d.settle();
            assert!(d.app.prompt_modal.is_none());
            fs::rename(&moved, &repo).unwrap();
        }
    );
}

/// The read in flight, another question is shown over the discard's (*Quit CtrlGit?* while a
/// command runs, the dialog set aside): the answer that arrives meanwhile is there when *Stay*
/// gives the question back, whose button then works.
#[test]
fn flows1201_a_question_over_the_reading_dialog_gives_it_back_read() {
    run_isolated!(
        "flows1201_a_question_over_the_reading_dialog_gives_it_back_read",
        |area| {
            let (repo, hold, mut d) = held_repo(area);
            d.click_label("Changes");
            d.settle();
            hold.on();
            tap_label(&mut d, "Discard changes\u{2026} dir/b.txt");
            assert!(reading(&d.app).is_some());
            d.app.show_dialog_over(PromptModal::LeaveConfirm {
                target: LeaveTarget::Quit,
                reasons: vec!["A Git command is still running.".into()],
                running: false,
            });
            frames(&mut d, 3);
            assert!(d.has("Stay (Esc)"), "{:?}", d.visible_labels());
            hold.off();
            d.run_until("the read applied", |app| app.reads_pending == 0);
            frames(&mut d, 3);
            d.click_label("Stay (Esc)");
            d.run_until("the discard question back, read", read_done);
            d.settle();
            assert_eq!(d.enabled("Discard changes"), Some(true));
            assert!(!d.has(SPINNER));
            d.click_label("Discard changes");
            d.run_until("the discard", |_| {
                fs::read_to_string(repo.join("dir/b.txt")).unwrap_or_default() == "bee\n"
            });
        }
    );
}

/// *Discard Submodule Changes…* with the bin on, the submodule at a commit where `cfg` is
/// ignored and the recorded one has a `cfg`: going back writes over the user's ignored `cfg`.
/// The CHANGELOG promises the question names it as going to the bin, and the status bar says it
/// went there. Also: Esc while its read runs, and a broken repository among its untracked files
/// is named, not listed.
fn discard_submodule_case(area: &Path, bin: bool, broken: bool) {
    {
        {
            git(area, &["config", "--global", "protocol.file.allow", "always"]);
            git(area, &["config", "--global", "user.name", "Flows"]);
            git(area, &["config", "--global", "user.email", "flows@example.invalid"]);
            git(area, &["config", "--global", "core.autocrlf", "false"]);
            let library = area.join("library");
            fs::create_dir_all(&library).unwrap();
            git(&library, &["init", "-q", "-b", "main"]);
            fs::write(library.join("lib.txt"), "v1\n").unwrap();
            fs::write(library.join("cfg"), "cfg of v1\n").unwrap();
            git(&library, &["add", "-A"]);
            git(&library, &["commit", "-qm", "v1"]);
            let first = head_hash(&library);
            git(&library, &["rm", "-q", "cfg"]);
            fs::write(library.join(".gitignore"), "cfg\n").unwrap();
            fs::write(library.join("lib.txt"), "v2\n").unwrap();
            git(&library, &["add", "-A"]);
            git(&library, &["commit", "-qm", "v2: cfg is local"]);
            let parent = area.join("parent");
            fs::create_dir_all(&parent).unwrap();
            git(&parent, &["init", "-q", "-b", "main"]);
            fs::write(parent.join("README.md"), "# parent\n").unwrap();
            git(&parent, &["add", "README.md"]);
            git(&parent, &["commit", "-qm", "parent"]);
            git(
                &parent,
                &["submodule", "add", "-q", library.to_str().unwrap(), "deps/lib"],
            );
            let sub = parent.join("deps/lib");
            git(&sub, &["checkout", "-q", &first]);
            git(&parent, &["add", "deps/lib"]);
            git(&parent, &["commit", "-qm", "lib at v1"]);
            // Moved on to v2 by hand, with a local cfg of the user's, ignored there.
            git(&sub, &["checkout", "-q", "main"]);
            fs::write(sub.join("cfg"), "MY LOCAL SECRET\n").unwrap();
            // And a broken repository among its untracked files.
            if broken {
                fs::create_dir_all(sub.join("vendor/broken/.git/refs")).unwrap();
                fs::write(sub.join("vendor/broken/work.txt"), "work\n").unwrap();
            }
            fs::write(parent.join("working.txt"), "a change\n").unwrap();
            let canon = canonical_path(&parent).unwrap();

            let config = CtrlGitConfig {
                discard_to_trash: bin,
                ..test_config()
            };
            let mut d = Driver::open_with_config(&canon, config);
            d.settle();
            // Esc while its read runs (it may already be there: then the Close/Cancel path).
            d.app.open_discard_submodule("deps/lib");
            frames(&mut d, 1);
            press(&mut d, Key::Escape, Modifiers::NONE);
            assert!(d.app.prompt_modal.is_none(), "Esc did not close it");
            d.settle();

            d.app.open_discard_submodule("deps/lib");
            d.run_until("what would be discarded", |app| {
                matches!(
                    &app.prompt_modal,
                    Some(PromptModal::DiscardSubmodule(form)) if form.preview.is_some()
                )
            });
            d.settle();
            let drawn = d.visible_labels().join("\n");
            eprintln!("Discard Submodule dialog:\n{drawn}");
            d.assert_window_on_screen("Discard Submodule Changes", "once read");
            if broken {
                assert!(
                    drawn.contains("vendor/broken"),
                    "the broken repository is not named: {drawn}"
                );
                assert!(
                    !drawn.contains("work.txt"),
                    "the broken repository's files are listed: {drawn}"
                );
            }
            let names_cfg = drawn.lines().any(|line| line.contains("cfg"));
            eprintln!("the dialog names cfg: {names_cfg}");
            d.click_label("Discard Submodule Changes");
            d.run_until("the discard", jobs_and_their_refresh_done);
            d.settle();
            let status = status_text(&d.app);
            eprintln!("status: {status}");
            eprintln!(
                "cfg now: {:?}",
                fs::read_to_string(sub.join("cfg")).unwrap_or_default()
            );
            let trash = area.join("trash");
            let mut in_bin = Vec::new();
            let mut stack = vec![trash.clone()];
            while let Some(dir) = stack.pop() {
                for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if fs::read_to_string(&p).unwrap_or_default() == "MY LOCAL SECRET\n" {
                        in_bin.push(p);
                    }
                }
            }
            eprintln!("the user's cfg in the bin: {in_bin:?}");
            eprintln!("head now: {} (recorded {first})", head_hash(&sub));
            if broken {
                assert!(sub.join("vendor/broken/work.txt").exists());
            }
            if !bin {
                assert!(
                    names_cfg,
                    "bin off: the user's ignored cfg was written over ({:?} now), never named: {drawn}",
                    fs::read_to_string(sub.join("cfg")).unwrap_or_default()
                );
                return;
            }
            assert!(!in_bin.is_empty(), "the user's cfg is gone, not in the bin");
            assert!(
                names_cfg,
                "the question never named 'cfg', which went to the bin: {drawn}"
            );
            assert!(status.contains("cfg"), "the status bar does not say: {status}");
        }
    }
}

#[test]
fn flows1201_discard_submodule_bin_on_names_the_ignored_file_it_writes_over() {
    run_isolated!(
        "flows1201_discard_submodule_bin_on_names_the_ignored_file_it_writes_over",
        |area| discard_submodule_case(area, true, false)
    );
}

#[test]
fn flows1201_discard_submodule_bin_off_names_the_ignored_file_it_writes_over() {
    run_isolated!(
        "flows1201_discard_submodule_bin_off_names_the_ignored_file_it_writes_over",
        |area| discard_submodule_case(area, false, false)
    );
}

#[test]
fn flows1201_discard_submodule_with_a_broken_repository_says_what_it_did() {
    run_isolated!(
        "flows1201_discard_submodule_with_a_broken_repository_says_what_it_did",
        |area| discard_submodule_case(area, true, true)
    );
}

/// *Restore* of a file marked Skip Worktree with local changes, bin on: the changes go to the
/// bin before the file is written over (CHANGELOG, Fixed); what the status bar says.
#[test]
fn flows1201_restore_of_a_skip_worktree_file() {
    run_isolated!("flows1201_restore_of_a_skip_worktree_file", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("sw.cfg"), "v1\n").unwrap();
        git(&repo, &["add", "sw.cfg"]);
        git(&repo, &["commit", "-qm", "sw v1"]);
        let old = head_hash(&repo);
        fs::write(repo.join("sw.cfg"), "v2\n").unwrap();
        git(&repo, &["commit", "-qam", "sw v2"]);
        git(&repo, &["update-index", "--skip-worktree", "sw.cfg"]);
        fs::write(repo.join("sw.cfg"), "MINE\n").unwrap();
        fs::write(repo.join("other.txt"), "untracked\n").unwrap();
        let mut d = Driver::open(&repo);
        d.settle();
        d.app
            .restore_file_version(old, "sw.cfg".to_string(), false);
        d.settle();
        let asked = d.app.prompt_modal.is_some();
        eprintln!(
            "asked: {asked}; drawn: {:?}",
            d.visible_labels()
                .iter()
                .filter(|l| l.contains("sw.cfg") || l.contains("Restore"))
                .collect::<Vec<_>>()
        );
        if asked {
            d.click_label("Restore file");
        }
        d.run_until("the restore", jobs_and_their_refresh_done);
        d.settle();
        let status = status_text(&d.app);
        eprintln!("status: {status}");
        assert_eq!(fs::read_to_string(repo.join("sw.cfg")).unwrap(), "v1\n");
        let trash = area.join("trash");
        let mut found = false;
        let mut stack = vec![trash];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                } else if fs::read_to_string(&p).unwrap_or_default() == "MINE\n" {
                    found = true;
                }
            }
        }
        assert!(found, "the local changes of sw.cfg are not in the bin");
    });
}

/// A discard whose only paths are files of a bare (or broken) repository the list shows as
/// untracked: the question says the repository "stays" and its button is on, but confirmed the
/// discard fails ("Nothing was discarded"). A discard that will do nothing is said as refused,
/// its button off, as one naming a nested repository is.
#[test]
fn flows1201_a_discard_of_only_a_kept_repositorys_files_is_refused_in_the_question() {
    run_isolated!(
        "flows1201_a_discard_of_only_a_kept_repositorys_files_is_refused_in_the_question",
        |area| {
            let repo = fixture_repo(area);
            git(area, &["init", "-q", "--bare", repo.join("remote.git").to_str().unwrap()]);
            let mut d = Driver::open(&repo);
            d.click_label("Changes");
            d.run_until("the bare repository's files listed", |app| {
                app.repo_state.as_ref().is_some_and(|r| {
                    r.working.unstaged.iter().any(|f| f.path == "remote.git/HEAD")
                })
            });
            d.settle();
            d.app.request_destructive(DestructiveAction::DiscardFiles(vec![
                "remote.git/HEAD".into(),
            ]));
            d.run_until("the read", read_done);
            d.settle();
            let enabled = d.enabled("Discard changes");
            if enabled == Some(true) {
                d.click_label("Discard changes");
                d.run_until("jobs done", jobs_and_their_refresh_done);
                let said = status_text(&d.app);
                panic!(
                    "the question let it run (note: {:?}), and it said: {said}",
                    note_of_any(&d.app)
                );
            }
        }
    );
}

fn note_of_any(app: &CtrlGitApp) -> Option<String> {
    match &app.prompt_modal {
        Some(PromptModal::DestructiveConfirm {
            read: GuardRead::Read(Ok(read)),
            ..
        }) => read.note.clone(),
        _ => None,
    }
}

/// `status.showUntrackedFiles=no`: the list shows no untracked file, *Discard all changes*
/// deletes them all the same, and its question names them (a few, then how many more).
#[test]
fn flows1201_discard_all_names_untracked_files_the_list_hides() {
    run_isolated!(
        "flows1201_discard_all_names_untracked_files_the_list_hides",
        |area| {
            let repo = fixture_repo(area);
            git(&repo, &["config", "status.showUntrackedFiles", "no"]);
            for i in 0..10 {
                fs::write(repo.join(format!("hidden{i}.txt")), "untracked\n").unwrap();
            }
            let mut d = Driver::open(&repo);
            d.settle();
            assert!(
                d.app
                    .repo_state
                    .as_ref()
                    .unwrap()
                    .working
                    .unstaged
                    .iter()
                    .all(|f| f.status != "?"),
                "the list shows untracked files"
            );
            let all = d.app.discard_all_action();
            d.app.request_destructive(all);
            d.run_until("the read", read_done);
            d.settle();
            let note = note_of(&d.app);
            eprintln!("note: {note}");
            assert!(note.contains("hidden0.txt") && note.contains("4 more"), "{note}");
            d.assert_window_on_screen("Discard All Changes", "once read");
            d.click_label("Discard all changes");
            d.run_until("the discard", jobs_and_their_refresh_done);
            eprintln!("status: {}", status_text(&d.app));
            assert!(!repo.join("hidden0.txt").exists());
        }
    );
}
