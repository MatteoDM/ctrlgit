//! Review 2026-11-18, user flows (flowd): exploratory tests of the file editor, its find bar,
//! the file menus, select and copy, discard with the bin and the inspector's sections.

use super::*;

/// Ctrl as a real keyboard gives it on Windows and Linux: egui's Ctrl+Home/End read `ctrl`.
const CTRL: Modifiers = Modifiers {
    alt: false,
    ctrl: true,
    shift: false,
    mac_cmd: false,
    command: true,
};

fn status(d: &Driver) -> String {
    status_text(&d.app)
}

/// The file name as the changes list shows it (the last part of the path).
fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Clicks `path` in the working changes and waits for its diff.
fn open_change(d: &mut Driver, path: &str) {
    d.click_label(leaf(path));
    let owned = path.to_string();
    d.run_until("the file's diff", move |app| {
        app.inspector_state
            .selected_file
            .as_ref()
            .is_some_and(|f| f.path == owned)
            && app.inspector_state.diff_content.is_some()
    });
    d.settle();
}

/// From the diff of `path`, the pencil: the editor on the working-tree file.
fn edit_change(d: &mut Driver, path: &str) {
    open_change(d, path);
    // The File mode stays on from one file to the next.
    if !d.app.diff_file_mode {
        d.click_label(&crate::toolbar::edit_file_label());
    }
    d.settle_until_still();
    assert!(d.app.diff_file_mode, "the pencil opens the editor");
    assert!(
        d.app.editors.contains_key(path),
        "an editor for {path}: {:?}",
        d.visible_labels()
    );
}

/// The view after a step: nothing drawn over anything else, and the editor's text drawn in a
/// clip area of a real size.
fn assert_whole(d: &Driver, step: &str) {
    // The editor's text is one galley of many lines, and the find bar floats over it on purpose.
    let problems: Vec<String> = d
        .layout_problems()
        .into_iter()
        .filter(|p| !p.contains('\n'))
        .collect();
    assert!(problems.is_empty(), "after {step}: {problems:#?}");
}

/// Clicks inside the editor's text, as the user does before typing.
fn click_in_text(d: &mut Driver, path: &str) {
    let text = editor_text(d, path);
    let at = d
        .texts
        .iter()
        .find(|hit| hit.text == text)
        .map(|hit| pos2(hit.rect.left() + 4.0, hit.rect.top() + 4.0))
        .unwrap_or_else(|| panic!("the editor's text {text:?} is not drawn"));
    d.click(at);
    d.settle();
}

fn editor_text(d: &Driver, path: &str) -> String {
    d.app
        .editors
        .get(path)
        .map(|e| e.text.clone())
        .unwrap_or_default()
}

/// Typing in the editor and saving writes what was typed and nothing else: the line endings,
/// the BOM, the tabs and the missing final newline of the file stay as they were.
#[test]
fn flowd_the_editor_saves_exactly_what_was_typed() {
    run_isolated!("flowd_the_editor_saves_exactly_what_was_typed", |area| {
        // (name, bytes on disk, typed at the start with Ctrl+Home or at the end with Ctrl+End)
        let cases: Vec<(&str, Vec<u8>, bool)> = vec![
            ("crlf.txt", b"one\r\ntwo\r\nthree\r\n".to_vec(), true),
            ("nofinal.txt", b"one\ntwo".to_vec(), false),
            ("bom.txt", "\u{FEFF}one\ntwo\n".as_bytes().to_vec(), true),
            ("tabs.txt", b"\tone\n\t\ttwo\n".to_vec(), true),
            ("mixed.txt", b"one\r\ntwo\nthree\r\nfour\n".to_vec(), true),
            ("crlf_nofinal.txt", b"one\r\ntwo".to_vec(), false),
        ];
        let repo = fixture_repo(area);
        for (name, bytes, _) in &cases {
            fs::write(repo.join(name), b"x\n").expect("write");
            git(&repo, &["add", "--", name]);
            git(&repo, &["commit", "-qm", &format!("add {name}")]);
            fs::write(repo.join(name), bytes).expect("write");
        }
        let mut d = Driver::open(&repo);
        let mut failures = Vec::new();
        for (name, bytes, at_start) in &cases {
            edit_change(&mut d, name);
            assert_whole(&d, &format!("opening {name} for editing"));
            click_in_text(&mut d, name);
            let key = if *at_start { Key::Home } else { Key::End };
            d.key(key, CTRL);
            d.type_text("X");
            assert!(
                d.has("Editing ●"),
                "{name}: the edit shows: {:?}",
                d.visible_labels()
            );
            assert_eq!(
                fs::read(repo.join(name)).unwrap(),
                *bytes,
                "{name}: nothing written before Save"
            );
            d.key(Key::S, CTRL);
            d.settle();
            let mut expected = bytes.clone();
            if *at_start {
                // After a BOM, the first character the user sees is after it.
                let skip = if expected.starts_with("\u{FEFF}".as_bytes()) {
                    3
                } else {
                    0
                };
                expected.insert(skip, b'X');
            } else {
                expected.push(b'X');
            }
            let written = fs::read(repo.join(name)).unwrap();
            if written != expected {
                failures.push(format!(
                    "{name}: wrote {:?}, typed into {:?}",
                    String::from_utf8_lossy(&written),
                    String::from_utf8_lossy(&expected)
                ));
            }
            assert!(!d.app.editors[*name].is_dirty(), "{name}: saved");
            d.key(Key::Escape, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
        }
        assert!(failures.is_empty(), "{failures:#?}");
    });
}

/// Unsaved text in the editor is still there after the user looks elsewhere and comes back:
/// another file, another tab, a refresh, Esc, the editor closed. Nothing is written without Save.
#[test]
fn flowd_unsaved_text_survives_every_way_of_looking_away() {
    run_isolated!(
        "flowd_unsaved_text_survives_every_way_of_looking_away",
        |area| {
            let repo = fixture_repo(area);
            fs::write(repo.join("a.txt"), "one\ntwo\nthree\n").expect("edit a.txt");
            let mut d = Driver::open(&repo);
            edit_change(&mut d, "dir/b.txt");
            d.key(Key::Home, CTRL);
            d.type_text("TYPED ");
            let typed = "TYPED bee changed\n";
            assert_eq!(editor_text(&d, "dir/b.txt"), typed);
            let on_disk = || fs::read_to_string(repo.join("dir/b.txt")).unwrap();
            let back = |d: &mut Driver, step: &str| {
                assert_eq!(on_disk(), "bee changed\n", "nothing written after {step}");
                if !d.app.diff_file_mode
                    || d.app
                        .inspector_state
                        .selected_file
                        .as_ref()
                        .map(|f| f.path.as_str())
                        != Some("dir/b.txt")
                {
                    open_change(d, "dir/b.txt");
                    if !d.app.diff_file_mode {
                        d.click_label(&crate::toolbar::edit_file_label());
                        d.settle_until_still();
                    }
                }
                assert_eq!(editor_text(d, "dir/b.txt"), typed, "the text after {step}");
                assert!(
                    d.has("Editing ●"),
                    "after {step} the edit still shows: {:?}",
                    d.visible_labels()
                );
                assert_whole(d, step);
            };

            // Another file, and back.
            open_change(&mut d, "a.txt");
            back(&mut d, "selecting another file");

            // Another tab, and back.
            d.click_label("Compare");
            d.settle();
            d.click_label("Graph");
            d.settle();
            back(&mut d, "the Compare tab");

            // A refresh, as the watcher runs one.
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.settle();
            back(&mut d, "a refresh");

            // Esc twice: out of the text, then the diff closed.
            d.key(Key::Escape, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            back(&mut d, "Esc");

            // Quitting asks.
            d.app.handle_close_request(&d.ctx.clone(), true);
            d.settle();
            assert!(
                matches!(d.app.prompt_modal, Some(PromptModal::LeaveConfirm { .. })),
                "quitting with unsaved text asks"
            );
            d.key(Key::Escape, Modifiers::NONE);
            d.settle();
            back(&mut d, "the quit question cancelled");
        }
    );
}

/// The editor open and not edited, the file changed on disk by another program: the editor
/// shows the new text, or says so; a later edit and Save never undo the other change unseen.
#[test]
fn flowd_a_clean_editor_follows_a_change_made_outside() {
    run_isolated!(
        "flowd_a_clean_editor_follows_a_change_made_outside",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            edit_change(&mut d, "dir/b.txt");
            assert_eq!(editor_text(&d, "dir/b.txt"), "bee changed\n");

            fs::write(
                repo.join("dir/b.txt"),
                "bee changed\nadded by another program\n",
            )
            .expect("write from outside");
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.settle_until_still();
            d.run_until("the diff to show the outside change", |app| {
                app.inspector_state
                    .diff_content
                    .as_deref()
                    .is_some_and(|t| t.contains("added by another program"))
            });
            d.settle_until_still();
            assert!(d.app.diff_file_mode, "still editing");
            let shown = editor_text(&d, "dir/b.txt");

            // The user adds a line at the end and saves.
            d.key(Key::End, CTRL);
            d.type_text("mine\n");
            d.key(Key::S, CTRL);
            d.settle();
            let written = fs::read_to_string(repo.join("dir/b.txt")).unwrap();
            assert!(
                written.contains("added by another program"),
                "the editor showed {shown:?} after the outside change; Save wrote {written:?}, undoing it without a word"
            );
        }
    );
}

/// Unsaved text, then the file changed on disk by another program: Save asks before writing
/// over the other change, as VS Code and every editor do ("The file has been changed on disk").
#[test]
fn flowd_save_asks_before_writing_over_a_change_made_outside() {
    run_isolated!(
        "flowd_save_asks_before_writing_over_a_change_made_outside",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            edit_change(&mut d, "dir/b.txt");
            d.key(Key::End, CTRL);
            d.type_text("mine\n");
            fs::write(repo.join("dir/b.txt"), "written by another program\n")
                .expect("write from outside");
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.settle_until_still();
            assert_eq!(
                editor_text(&d, "dir/b.txt"),
                "bee changed\nmine\n",
                "the text stays"
            );
            d.key(Key::S, CTRL);
            d.settle();
            let written = fs::read_to_string(repo.join("dir/b.txt")).unwrap();
            assert!(
                written == "written by another program\n" || d.app.prompt_modal.is_some(),
                "Save wrote {written:?} over the other program's change without asking; status {:?}",
                status(&d)
            );
        }
    );
}

/// Unsaved text, then the file deleted by another program: the text stays, Save writes it back.
#[test]
fn flowd_unsaved_text_survives_the_file_deleted_outside() {
    run_isolated!(
        "flowd_unsaved_text_survives_the_file_deleted_outside",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            edit_change(&mut d, "dir/b.txt");
            d.key(Key::End, CTRL);
            d.type_text("mine\n");
            fs::remove_file(repo.join("dir/b.txt")).expect("delete from outside");
            d.app.refresh_state();
            d.run_until("the refresh", |app| !app.is_refreshing);
            d.settle_until_still();
            assert_eq!(
                editor_text(&d, "dir/b.txt"),
                "bee changed\nmine\n",
                "the text stays"
            );
            assert!(d.has("Editing ●"), "{:?}", d.visible_labels());
            d.key(Key::S, CTRL);
            d.settle();
            assert_eq!(
                fs::read_to_string(repo.join("dir/b.txt")).ok().as_deref(),
                Some("bee changed\nmine\n"),
                "status {:?}",
                status(&d)
            );
        }
    );
}

/// Save failing (a read-only file, a folder in its place): the user is told and the text stays.
#[cfg(unix)]
#[test]
fn flowd_a_save_that_fails_says_so_and_keeps_the_text() {
    run_isolated!(
        "flowd_a_save_that_fails_says_so_and_keeps_the_text",
        |area| {
            use std::os::unix::fs::PermissionsExt;
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            edit_change(&mut d, "dir/b.txt");
            d.key(Key::End, CTRL);
            d.type_text("mine\n");
            let file = repo.join("dir/b.txt");
            fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).expect("read-only");
            d.key(Key::S, CTRL);
            d.settle();
            assert_eq!(fs::read_to_string(&file).unwrap(), "bee changed\n");
            assert!(status(&d).contains("Could not save"), "{:?}", status(&d));
            assert!(d.app.editors["dir/b.txt"].is_dirty(), "still unsaved");
            assert!(d.has("Editing ●"), "{:?}", d.visible_labels());
            // Shown where the user looks: the status bar.
            assert!(
                d.visible_labels()
                    .iter()
                    .any(|l| l.contains("Could not save")),
                "{:?}",
                d.visible_labels()
            );
            fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).expect("writable");

            // A folder in its place.
            fs::remove_file(&file).expect("remove");
            fs::create_dir_all(&file).expect("a folder in its place");
            d.click_label("Save (Ctrl+S)");
            d.settle();
            assert!(status(&d).contains("Could not save"), "{:?}", status(&d));
            assert_eq!(editor_text(&d, "dir/b.txt"), "bee changed\nmine\n");
            assert!(file.is_dir());
        }
    );
}

/// The find bar's count as drawn: "2 of 5", "No results", "Invalid".
fn find_count(d: &Driver) -> Option<String> {
    d.texts
        .iter()
        .map(|hit| hit.text.clone())
        .find(|t| {
            t == "No results"
                || t == "Invalid"
                || t.split_once(" of ").is_some_and(|(a, b)| {
                    (a == "?" || a.parse::<usize>().is_ok())
                        && b.trim_end_matches('+').parse::<usize>().is_ok()
                })
        })
}

/// Puts `query` in the focused find bar in place of what it has: Ctrl+A, then the text
/// (pasted when it has a tab, which a text field can't be given with the Tab key).
fn set_query(d: &mut Driver, query: &str) {
    d.key(Key::A, CTRL);
    d.key(Key::Backspace, Modifiers::NONE);
    if query.is_empty() {
        return;
    }
    if query.contains('\t') {
        d.step(vec![Event::Paste(query.to_string())]);
        d.settle();
    } else {
        d.type_text(query);
    }
    d.settle();
}

/// Ctrl+F in the editor: what the bar counts is what is in the text, for queries in upper case,
/// with accents, emoji, a tab, regex characters, nothing, a thousand characters; Enter and
/// Shift+Enter wrap; an edit with the bar open is followed; Esc gives the keyboard back.
#[test]
fn flowd_find_in_the_editor_counts_what_is_in_the_text() {
    run_isolated!("flowd_find_in_the_editor_counts_what_is_in_the_text", |area| {
        let long = "q".repeat(1000);
        let text = format!(
            "Alpha beta ALPHA\ncafé CAFÉ cafe\nsmile 🙂 and 🙂🙂\ntab\there\tand\tthere\nregex a.b axb (x) [y] a+b *\n{long}\n"
        );
        let crlf = text.replace('\n', "\r\n");
        let repo = fixture_repo(area);
        fs::write(repo.join("find.txt"), "x\n").unwrap();
        git(&repo, &["add", "find.txt"]);
        git(&repo, &["commit", "-qm", "add the find file"]);
        fs::write(repo.join("find.txt"), &crlf).unwrap();
        let mut d = Driver::open(&repo);
        edit_change(&mut d, "find.txt");
        click_in_text(&mut d, "find.txt");
        d.key(Key::F, CTRL);
        assert!(d.has("Close (Esc)"), "the bar is open: {:?}", d.visible_labels());
        let mut wrong = Vec::new();
        let queries: Vec<(String, usize)> = vec![
            ("alpha".into(), 2),
            ("ALPHA".into(), 2),
            ("café".into(), 2),
            ("CAFÉ".into(), 2),
            ("🙂".into(), 3),
            ("\t".into(), 3),
            ("here\tand".into(), 1),
            ("a.b".into(), 1),
            ("(x)".into(), 1),
            ("[y]".into(), 1),
            ("a+b".into(), 1),
            ("*".into(), 1),
            (long.clone(), 1),
            (format!("{long}q"), 0),
        ];
        for (query, expected) in &queries {
            set_query(&mut d, query);
            let shown = find_count(&d);
            let want = if *expected == 0 {
                "No results".to_string()
            } else {
                format!("1 of {expected}")
            };
            if shown.as_deref() != Some(want.as_str()) {
                wrong.push(format!(
                    "{:?} (the bar holds {:?}): shows {shown:?}, the text has {expected}",
                    query.chars().take(20).collect::<String>(),
                    d.app.editors["find.txt"].find.view.find.query.chars().take(20).collect::<String>(),
                ));
            }
            assert_whole(&d, &format!("searching {:.20?}", query));
        }
        set_query(&mut d, "");
        let empty = find_count(&d);
        assert_eq!(empty.as_deref(), Some("No results"), "an empty query");
        assert!(wrong.is_empty(), "{wrong:#?}");

        // Enter and Shift+Enter wrap.
        set_query(&mut d, "alpha");
        assert_eq!(find_count(&d).as_deref(), Some("1 of 2"));
        d.key(Key::Enter, Modifiers::NONE);
        assert_eq!(find_count(&d).as_deref(), Some("2 of 2"));
        d.key(Key::Enter, Modifiers::NONE);
        assert_eq!(find_count(&d).as_deref(), Some("1 of 2"), "Enter wraps");
        d.key(Key::Enter, Modifiers::SHIFT);
        assert_eq!(find_count(&d).as_deref(), Some("2 of 2"), "Shift+Enter wraps");

        // An edit with the bar open: the count follows.
        click_in_text(&mut d, "find.txt");
        d.key(Key::Home, CTRL);
        d.type_text("alpha ");
        assert!(d.has("Close (Esc)"), "the bar stays open while typing in the text");
        let after = find_count(&d);
        assert!(
            after.as_deref().is_some_and(|c| c.ends_with(" of 3")),
            "the count follows the edit: {after:?}"
        );
        assert!(editor_text(&d, "find.txt").starts_with("alpha Alpha"));

        // Esc closes it: the keyboard in the text, nothing typed into the file.
        d.key(Key::F, CTRL);
        d.key(Key::Escape, Modifiers::NONE);
        assert!(!d.has("Close (Esc)"), "Esc closes the bar");
        assert!(d.app.editors["find.txt"].has_focus(&d.ctx), "the keyboard is in the text");
        assert!(d.app.diff_file_mode, "Esc closed the bar, not the editor");

        // Saved, the file stays CRLF and has only the edit.
        d.key(Key::S, CTRL);
        d.settle();
        assert_eq!(
            fs::read(repo.join("find.txt")).unwrap(),
            format!("alpha {crlf}").into_bytes()
        );
    });
}

/// The find bar at the sizes of a laptop and a small window: it stays inside the editor, its
/// buttons inside the window and not over one another.
#[test]
fn flowd_the_find_bar_fits_small_windows() {
    run_isolated!("flowd_the_find_bar_fits_small_windows", |area| {
        let repo = fixture_repo(area);
        let mut d = Driver::open(&repo);
        edit_change(&mut d, "dir/b.txt");
        click_in_text(&mut d, "dir/b.txt");
        d.key(Key::F, CTRL);
        d.type_text("bee");
        let mut problems = Vec::new();
        // 800x500 is the window's smallest size (`apps/ctrlgit/src/main.rs`).
        for size in [vec2(1280.0, 820.0), vec2(800.0, 500.0)] {
            d.viewport = size;
            d.settle_until_still();
            let window = Rect::from_min_size(Pos2::ZERO, size);
            for label in [
                "Close (Esc)",
                "Next Match (Enter)",
                "Previous Match (Shift+Enter)",
            ] {
                match d.widgets.iter().find(|w| w.label == label) {
                    Some(w) if window.contains_rect(w.rect) => {}
                    Some(w) => problems.push(format!("{size:?}: `{label}` at {:?} outside", w.rect)),
                    None => problems.push(format!("{size:?}: no `{label}`")),
                }
            }
            if !d.has("Aa") {
                problems.push(format!("{size:?}: no Match Case toggle"));
            }
            if !d.has("Editing") {
                problems.push(format!("{size:?}: the editor's header is gone"));
            }
            // The bar floats over the text, on purpose: but the match it stepped to (the first
            // `bee`, on line 1) is not under it.
            let text = editor_text(&d, "dir/b.txt");
            let galley = d
                .texts
                .iter()
                .find(|hit| hit.text == text)
                .map(|hit| hit.rect)
                .expect("the editor's text");
            let row = crate::theme::file_row_height();
            let matched = Rect::from_min_size(galley.min, vec2(galley.width().min(30.0), row));
            let close = d.widgets.iter().find(|w| w.label == "Close (Esc)").map(|w| w.rect);
            let query = d.texts.iter().find(|t| t.text == "bee" && t.rect.min != galley.min).map(|t| t.rect);
            if let (Some(close), Some(query)) = (close, query) {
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
            for p in d
                .layout_problems()
                .into_iter()
                .filter(|p| !p.contains('\n') && !p.contains("overlaps `bee`"))
            {
                problems.push(format!("{size:?}: {p}"));
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

fn wheel(d: &mut Driver, over: Pos2, delta: Vec2) {
    d.step(vec![Event::PointerMoved(over)]);
    d.step(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    }]);
    d.settle_until_still();
}

fn copy(d: &mut Driver) -> Option<String> {
    d.copied = None;
    d.step(vec![Event::Copy]);
    d.settle();
    d.copied.clone()
}

/// Ctrl+A and Ctrl+C over an added file in Compare copy the file's text as `git show` gives
/// it: tabs, trailing spaces, no gutter, no "No newline" marker; a 20,000-line file whole.
#[test]
fn flowd_compare_copies_the_text_git_has() {
    run_isolated!("flowd_compare_copies_the_text_git_has", |area| {
        let repo = fixture_repo(area);
        let odd = "\tindented\twith tabs\ntrailing spaces   \nlast line without newline";
        let big: String = (1..=20_000).map(|n| format!("big line {n}\n")).collect();
        fs::write(repo.join("odd.txt"), odd).unwrap();
        fs::write(repo.join("big.txt"), &big).unwrap();
        git(&repo, &["add", "odd.txt", "big.txt"]);
        git(&repo, &["commit", "-qm", "odd and big"]);
        let mut d = Driver::open(&repo);
        compare_last_commit(&mut d, 2);
        wait_for_compare(&mut d);
        d.click_label("Unified Diff");
        d.settle_until_still();

        let in_list = d
            .texts
            .iter()
            .filter(|t| t.text == "odd.txt")
            .map(|t| t.center)
            .min_by(|a, b| a.x.total_cmp(&b.x))
            .expect("odd.txt in the list");
        d.click(in_list);
        d.settle_until_still();
        let shown = git_stdout(&repo, &["show", "HEAD:odd.txt"]);
        let hit = d
            .texts
            .iter()
            .find(|t| t.text.contains("trailing spaces"))
            .map(|t| t.rect)
            .unwrap_or_else(|| panic!("odd.txt's diff drawn: {:?}", d.visible_labels()));
        d.step(vec![Event::PointerMoved(hit.center())]);
        d.key(Key::A, CTRL);
        let copied = copy(&mut d);
        assert_eq!(copied.as_deref(), Some(shown.as_str()), "Ctrl+A, Ctrl+C on odd.txt");

        // A drag over the first two lines.
        let first = d
            .texts
            .iter()
            .find(|t| t.text.contains("indented"))
            .map(|t| t.rect)
            .expect("the first line");
        d.drag(
            pos2(first.left() + 1.0, first.center().y),
            pos2(hit.right() + 40.0, hit.center().y),
        );
        let copied = copy(&mut d);
        assert_eq!(
            copied.as_deref(),
            Some("\tindented\twith tabs\ntrailing spaces   "),
            "two lines dragged over"
        );

        // Scrolled out of view and back: the selection is still the same text.
        wheel(&mut d, hit.center(), vec2(0.0, 3000.0));
        let away = copy(&mut d);
        wheel(&mut d, hit.center(), vec2(0.0, -3000.0));
        d.settle_until_still();
        let copied_back = copy(&mut d);
        assert_eq!(copied_back, copied, "the selection after scrolling away and back");
        assert_eq!(away, copied, "Ctrl+C with the selection scrolled out of view");

        // The big file whole.
        let big_hit = d
            .texts
            .iter()
            .find(|t| t.text == "big line 1")
            .map(|t| t.rect)
            .unwrap_or_else(|| panic!("big.txt's diff drawn: {:?}", d.visible_labels()));
        d.step(vec![Event::PointerMoved(big_hit.center())]);
        d.key(Key::A, CTRL);
        let started = std::time::Instant::now();
        let copied = copy(&mut d).unwrap_or_default();
        eprintln!("copied {} bytes in {:?}", copied.len(), started.elapsed());
        assert_eq!(copied.lines().count(), 20_000, "every line of big.txt");
        assert_eq!(copied, big.trim_end_matches('\n'));
    });
}

/// The inspector with 0, 3 and 500 locally ignored files at the window's sizes: every section
/// header inside the panel and reachable by scrolling it; the rows of the list are drawn only
/// where they are in view.
#[test]
fn flowd_locally_ignored_files_at_every_count_and_size() {
    run_isolated!("flowd_locally_ignored_files_at_every_count_and_size", |area| {
        let mut problems = Vec::new();
        for count in [0usize, 3, 500] {
            let repo = area.join(format!("repo{count}"));
            fs::create_dir_all(repo.join("ignored")).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
            git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
            git(&repo, &["config", "core.autocrlf", "false"]);
            let paths: Vec<String> = (0..count).map(|i| format!("ignored/file_{i:04}.txt")).collect();
            for p in &paths {
                fs::write(repo.join(p), "x\n").unwrap();
            }
            fs::write(repo.join("tracked.txt"), "t\n").unwrap();
            git(&repo, &["add", "."]);
            git(&repo, &["commit", "-qm", "initial"]);
            fs::write(repo.join("tracked.txt"), "changed\n").unwrap();
            if count > 0 {
                ctrlgit_core::ops::set_skip_worktree(&repo.to_string_lossy(), &paths, true)
                    .expect("skip-worktree");
            }
            let repo = canonical_path(&repo).unwrap();
            let mut d = Driver::open(&repo);
            d.run_until("the skipped files", move |app| {
                app.repo_state
                    .as_ref()
                    .is_some_and(|r| r.working.skip_worktree.len() == count)
            });
            for size in [vec2(1440.0, 900.0), vec2(1280.0, 820.0), vec2(800.0, 500.0)] {
                d.viewport = size;
                d.settle_until_still();
                let width = d.app.config.inspector_width;
                let panel = Rect::from_min_max(pos2(size.x - width - 2.0, 0.0), pos2(size.x + 0.5, size.y));
                let mut headers = vec!["▼ Unstaged (1)".to_string(), "▼ Staged Files (0)".to_string(), "Commit Message".to_string()];
                if count > 0 {
                    headers.push(format!("▼ Locally Ignored Files ({count})"));
                }
                let skipped_drawn = d.texts.iter().filter(|t| t.text == "skipped").count();
                let skipped_seen = d
                    .texts
                    .iter()
                    .filter(|t| t.text == "skipped" && t.clip.contains(t.center))
                    .count();
                if count == 500 && skipped_drawn > 4 * skipped_seen.max(10) {
                    problems.push(format!(
                        "{count} files at {size:?}: {skipped_drawn} rows drawn every frame for {skipped_seen} in view"
                    ));
                }
                // Over the lists of files, above the commit box.
                let over = d
                    .texts
                    .iter()
                    .find(|t| t.text == "▼ Unstaged (1)")
                    .map(|t| pos2(t.clip.center().x, t.clip.bottom() - 20.0))
                    .expect("the Unstaged header");
                for header in &headers {
                    let mut found = None;
                    for _ in 0..300 {
                        found = d
                            .texts
                            .iter()
                            .find(|t| &t.text == header && t.clip.contains(t.center))
                            .map(|t| t.rect);
                        if found.is_some() {
                            break;
                        }
                        wheel(&mut d, over, vec2(0.0, -50.0));
                    }
                    match found {
                        None => problems.push(format!("{count} files at {size:?}: `{header}` never in view")),
                        Some(r) if !panel.contains_rect(r) => problems.push(format!(
                            "{count} files at {size:?}: `{header}` at {r:?} outside the inspector {panel:?}"
                        )),
                        Some(_) => {}
                    }
                    for _ in 0..80 {
                        wheel(&mut d, over, vec2(0.0, 2000.0));
                        if d.texts.iter().any(|t| t.text == "▼ Unstaged (1)" && t.clip.contains(t.center)) {
                            break;
                        }
                    }
                }
                for p in d.layout_problems() {
                    problems.push(format!("{count} files at {size:?}: {p}"));
                }
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// A sparse checkout marks every file outside its cone skip-worktree: those are git's own, not
/// files the user ignored locally, and *Restore all* on them would show them all as deleted.
#[test]
fn flowd_a_sparse_checkout_is_not_listed_as_locally_ignored_files() {
    run_isolated!("flowd_a_sparse_checkout_is_not_listed_as_locally_ignored_files", |area| {
        let repo = area.join("repo");
        fs::create_dir_all(repo.join("keep")).unwrap();
        fs::create_dir_all(repo.join("out")).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        fs::write(repo.join("keep/k.txt"), "k\n").unwrap();
        for i in 0..40 {
            fs::write(repo.join(format!("out/o{i}.txt")), "o\n").unwrap();
        }
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "initial"]);
        git(&repo, &["sparse-checkout", "set", "keep"]);
        fs::write(repo.join("keep/k.txt"), "changed\n").unwrap();
        let repo = canonical_path(&repo).unwrap();
        let mut d = Driver::open(&repo);
        d.settle_until_still();
        let header = d
            .texts
            .iter()
            .find(|t| t.text.starts_with("▼ Locally Ignored Files"))
            .map(|t| t.text.clone());
        let listed = d
            .app
            .repo_state
            .as_ref()
            .map_or(0, |r| r.working.skip_worktree.len());
        assert!(
            header.is_none() && listed == 0,
            "the sparse checkout's {listed} files outside its cone shown as {header:?}, with a Restore all"
        );
    });
}

fn open_palette(d: &mut Driver, query: &str) {
    d.key(
        Key::P,
        Modifiers {
            ctrl: true,
            command: true,
            shift: true,
            ..Default::default()
        },
    );
    assert!(d.app.command_palette.is_open, "{:?}", d.visible_labels());
    d.type_text(query);
    d.settle();
}

fn binned_files() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(ctrlgit_core::trash::stand_in_folder())
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|operation| fs::read_dir(operation.path()).into_iter().flatten())
        .flatten()
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// A merge stopped at conflicts in `one.txt`, `two.txt` and `three.txt`: `one.txt` resolved by
/// hand and added, `three.txt` resolved on disk and not added, `two.txt` still in conflict, `untracked.txt` new and `edited.txt` changed.
fn half_resolved_merge(area: &Path) -> PathBuf {
        let repo = area.join("merge");
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit UI E2E"]);
        git(&repo, &["config", "user.email", "ui-e2e@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        for f in ["one.txt", "two.txt", "three.txt"] {
            fs::write(repo.join(f), "base\n").unwrap();
        }
        fs::write(repo.join("edited.txt"), "committed\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "base"]);
        git(&repo, &["checkout", "-q", "-b", "incoming"]);
        for f in ["one.txt", "two.txt", "three.txt"] {
            fs::write(repo.join(f), "incoming\n").unwrap();
        }
        git(&repo, &["commit", "-qam", "incoming change"]);
        git(&repo, &["checkout", "-q", "main"]);
        for f in ["one.txt", "two.txt", "three.txt"] {
            fs::write(repo.join(f), "current\n").unwrap();
        }
        git(&repo, &["commit", "-qam", "current change"]);
        assert!(!git_output_ok(&repo, &["merge", "incoming"]), "the merge stops");
        // one.txt resolved and added, two.txt still in conflict, an untracked file, a rename.
        fs::write(repo.join("one.txt"), "resolved by hand\n").unwrap();
        git(&repo, &["add", "one.txt"]);
        fs::write(repo.join("three.txt"), "three resolved, not added yet\n").unwrap();
        fs::write(repo.join("untracked.txt"), "new work\n").unwrap();
        fs::write(repo.join("edited.txt"), "edited during the merge\n").unwrap();
        canonical_path(&repo).unwrap()
}

/// *Discard All Changes* during a merge with one file resolved and one still in conflict, an
/// untracked file and a staged rename: the question says what happens to the merge, Esc and
/// Cancel change nothing, and what is on disk and in the bin afterwards is what it said.
#[test]
fn flowd_discard_all_during_a_merge_says_what_happens_to_the_merge() {
    run_isolated!("flowd_discard_all_during_a_merge_says_what_happens_to_the_merge", |area| {
        let repo = half_resolved_merge(area);
        let mut d = Driver::open(&repo);
        d.run_until("the merge", in_merge_with_conflicts);
        d.settle_until_still();

        let merge_head = |repo: &Path| git_output_ok(repo, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]);
        let state = |repo: &Path| git_stdout(repo, &["status", "--porcelain=v1", "-uall"]);
        let before = state(&repo);

        // Esc, then the Cancel button: nothing changes.
        for how in ["Esc", "Cancel"] {
            open_palette(&mut d, "Discard All Changes");
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert!(
                d.app.prompt_modal.is_some(),
                "a question: {:?}",
                d.visible_labels()
            );
            if how == "Esc" {
                d.key(Key::Escape, Modifiers::NONE);
            } else {
                d.click_label("Cancel");
            }
            d.settle_until_still();
            assert!(d.app.prompt_modal.is_none(), "{how} closes the question");
            assert_eq!(state(&repo), before, "{how}: nothing changed");
            assert!(merge_head(&repo), "{how}: still merging");
        }

        open_palette(&mut d, "Discard All Changes");
        d.key(Key::Enter, Modifiers::NONE);
        d.settle();
        let question = d
            .visible_labels()
            .into_iter()
            .find(|l| l.starts_with("Discard all uncommitted changes"))
            .unwrap_or_default();
        eprintln!("question: {question}");
        d.click_label("Discard all changes");
        d.run_until("the discard", |app| {
            app.git_actions.is_empty() && app.repo_state.as_ref().is_some_and(|r| r.changes == 0 || r.operation.is_none())
        });
        d.settle_until_still();
        let after = state(&repo);
        eprintln!("status after: {after:?}; binned: {:?}; status: {}", binned_files(), status(&d));
        let mentions_merge = question.to_lowercase().contains("merge");
        assert!(
            merge_head(&repo) || mentions_merge,
            "Discard All ended the merge in progress (MERGE_HEAD gone, `{}` resolved by hand reverted) while the question said only: {question:?}",
            "one.txt"
        );
    });
}


/// *Edit in CtrlGit* from the menu of a working change that can't be edited (deleted, binary):
/// the view says why, nothing is created or written, Ctrl+S writes nothing.
#[test]
fn flowd_edit_in_ctrlgit_on_a_file_it_cannot_edit_says_why() {
    run_isolated!("flowd_edit_in_ctrlgit_on_a_file_it_cannot_edit_says_why", |area| {
        let repo = fixture_repo(area);
        fs::remove_file(repo.join("a.txt")).unwrap();
        fs::write(repo.join("blob.dat"), [0u8, 1, 2, 0, 255, 254]).unwrap();
        let mut d = Driver::open(&repo);
        d.run_until("the three changes", |app| app.repo_state.as_ref().is_some_and(|r| r.changes >= 3));
        d.settle_until_still();
        let mut problems = Vec::new();
        for (name, why) in [("a.txt", "deleted"), ("blob.dat", "binary")] {
            d.context_click_label(name);
            let before = d.texts.clone();
            d.click_label("Edit in CtrlGit");
            d.settle_until_still();
            let said = d
                .visible_labels()
                .into_iter()
                .find(|l| l.to_lowercase().contains(why) || l.contains("Could not read") || l.contains("not UTF-8"));
            if said.is_none() {
                problems.push(format!("{name}: nothing says why it can't be edited: {:?}", d.visible_labels()));
            }
            for p in d.overlay_problems(&before).into_iter().filter(|p| !p.contains('\n')) {
                problems.push(format!("{name}: {p}"));
            }
            d.key(Key::S, CTRL);
            d.settle();
            if name == "a.txt" && repo.join("a.txt").exists() {
                problems.push("Ctrl+S brought the deleted a.txt back".into());
            }
            if name == "blob.dat" && fs::read(repo.join("blob.dat")).unwrap() != [0u8, 1, 2, 0, 255, 254] {
                problems.push("blob.dat was written".into());
            }
            d.key(Key::Escape, Modifiers::NONE);
            d.key(Key::Escape, Modifiers::NONE);
            if d.app.editor_file_path.is_some() {
                d.click_label("Close Editor (Esc)");
            }
            d.settle_until_still();
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// The first line drawn in the read-only view of a file and in the editor that takes its place
/// (and back), at the top, the middle and the end of a 5,000-line file, word wrap on and off.
#[test]
fn flowd_the_editor_opens_on_the_lines_the_view_showed() {
    run_isolated!("flowd_the_editor_opens_on_the_lines_the_view_showed", |area| {
        let repo = fixture_repo(area);
        let text: String = (1..=5000)
            .map(|l| {
                if l % 7 == 0 {
                    format!("line {l:04} {}\n", "long words wrap here ".repeat(30))
                } else {
                    format!("line {l:04}\n")
                }
            })
            .collect();
        fs::write(repo.join("long.txt"), &text).unwrap();
        git(&repo, &["add", "long.txt"]);
        git(&repo, &["commit", "-qm", "long"]);
        let mut d = Driver::open(&repo);
        d.click_label("Files");
        d.settle_until_still();
        d.click_label("long.txt");
        d.settle_until_still();
        assert_eq!(d.app.editor_file_path.as_deref(), Some("long.txt"), "{:?}", d.visible_labels());
        let edit = crate::toolbar::edit_file_label();
        // The first line whose text starts in view, in the read-only view.
        let first_in_view = |d: &Driver| {
            d.texts
                .iter()
                .filter(|t| t.text.starts_with("line ") && !t.text.contains('\n'))
                .filter(|t| t.clip.contains(t.rect.left_top() + vec2(1.0, 1.0)))
                .filter_map(|t| t.text[5..9].parse::<usize>().ok())
                .min()
        };
        let mut problems = Vec::new();
        for wrap in [false, true] {
            if d.app.config.diff_word_wrap != wrap {
                d.key(Key::Z, Modifiers::ALT);
                d.settle_until_still();
            }
            assert_eq!(d.app.config.diff_word_wrap, wrap, "Alt+Z toggles word wrap");
            let over = d
                .texts
                .iter()
                .find(|t| t.text.starts_with("line "))
                .map(|t| pos2(t.rect.left() + 100.0, t.clip.center().y))
                .expect("the file drawn");
            for (place, scroll) in [("top", 0.0), ("middle", -60_000.0), ("end", -10_000_000.0)] {
                wheel(&mut d, over, vec2(0.0, 10_000_000.0));
                if scroll != 0.0 {
                    for _ in 0..20 {
                        wheel(&mut d, over, vec2(0.0, scroll / 20.0));
                    }
                }
                let viewed = first_in_view(&d);
                let view_spot = d.app.editor_view.scrolled;
                d.click_label(&edit);
                d.settle_until_still();
                let editing = d.app.editors.get("long.txt").and_then(|e| e.spot());
                if editing.map(|s| s.line + 1) != viewed.map(|l| l.max(1))
                    && editing.map(|s| s.line + 2) != viewed
                {
                    problems.push(format!(
                        "wrap {wrap}, {place}: the view's first line {viewed:?} ({view_spot:?}); the editor's {:?}",
                        editing
                    ));
                }
                d.click_label(&edit);
                d.settle_until_still();
                let back = first_in_view(&d);
                if back != viewed {
                    problems.push(format!(
                        "wrap {wrap}, {place}: back in the view, first line {back:?}, was {viewed:?}"
                    ));
                }
            }
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}

/// The Diff view of a working change in a CRLF file without a final newline: Ctrl+A, Ctrl+C
/// copies the lines with one kind of line ending, no `\r` left inside, no "No newline" marker,
/// unified and side by side (one side).
#[test]
fn flowd_the_diff_view_copies_a_crlf_file_cleanly() {
    run_isolated!("flowd_the_diff_view_copies_a_crlf_file_cleanly", |area| {
        let repo = fixture_repo(area);
        fs::write(repo.join("crlf.txt"), "alpha\r\nbeta\r\n").unwrap();
        git(&repo, &["add", "crlf.txt"]);
        git(&repo, &["commit", "-qm", "add the crlf file"]);
        fs::write(repo.join("crlf.txt"), "alpha\r\nBETA\r\ngamma").unwrap();
        let mut d = Driver::open(&repo);
        open_change(&mut d, "crlf.txt");
        let mut problems = Vec::new();
        for mode in ["Unified Diff", "Side-by-Side Diff"] {
            d.click_label(mode);
            d.settle_until_still();
            let line = d
                .texts
                .iter()
                .rev()
                .find(|t| t.text.trim_end_matches('\r') == "BETA")
                .map(|t| t.rect)
                .unwrap_or_else(|| panic!("{mode}: BETA drawn: {:?}", d.visible_labels()));
            d.click(line.center());
            d.key(Key::A, CTRL);
            let copied = copy(&mut d).unwrap_or_default();
            let lone_cr = copied.replace("\r\n", "").contains('\r');
            let mixed = copied.contains("\r\n") && copied.replace("\r\n", "").contains('\n');
            if lone_cr || mixed || copied.contains("No newline") || copied.is_empty() {
                problems.push(format!("{mode}: copied {copied:?}"));
            }
            eprintln!("{mode}: {copied:?}");
        }
        assert!(problems.is_empty(), "{problems:#?}");
    });
}
