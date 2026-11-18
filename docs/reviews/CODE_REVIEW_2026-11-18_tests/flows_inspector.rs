//! Review 2026-11-18, inspector: exploratory tests of the file editor (its find bar, its undo
//! history, the edit mode's scroll) and of the selection in the Compare stream. A test that
//! fails here reproduces a finding of the review.

use super::*;
use crate::inspector::code_editor::{CodeEditor, EditTarget, render_code_editor};
use crate::inspector::editor_find::EditorFind;
use std::sync::Arc;

// ---------------------------------------------------------------------------------------------
// The editor's find bar, without the app
// ---------------------------------------------------------------------------------------------

/// How many matches the editor's find bar counts for `query` in `text`.
fn editor_matches(text: &str, query: &str, regex: bool) -> usize {
    let text: Arc<str> = Arc::from(text);
    let mut find = EditorFind::default();
    find.follow_text(&text);
    find.view.find.open = true;
    find.view.find.query = query.into();
    find.view.find.regex = regex;
    find.matches().map_or(0, |list| list.hits.len())
}

#[test]
fn editor_find_counts_no_space_where_the_file_has_a_tab() {
    // Finding: the editor searches its text with the tabs expanded to spaces
    // (editor_find.rs:48): a space finds each column of every tab, matches that select nothing.
    assert_eq!(editor_matches("\tone\n\ttwo\n", " ", false), 0);
}

#[test]
fn editor_find_finds_the_tabs_of_the_file_with_a_regex() {
    // Finding: same cause, the other way: `\t` never matches the tabs the editor shows.
    assert_eq!(editor_matches("\tone\n\ttwo\n", r"\t", true), 2);
}

// ---------------------------------------------------------------------------------------------
// The editor's undo history, without the app
// ---------------------------------------------------------------------------------------------

/// One frame of `editor` alone in `ctx`, at `time`.
fn editor_frame(ctx: &egui::Context, editor: &mut CodeEditor, time: f64, events: Vec<Event>) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0))),
        focused: true,
        events,
        time: Some(time),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let _ = render_code_editor(ui, editor, false);
    });
    output.textures_delta.clear();
}

#[test]
fn an_editor_opened_on_the_same_path_of_another_repository_does_not_undo_into_the_first_text() {
    // Finding: the editor's id is its path alone (`Id::unique(("code_editor", path))`,
    // code_editor.rs:291), and egui keeps the text box's undo history under it: after a switch of
    // repository (`editors.clear()`, repo_tabs.rs:670) the same path's editor in the other
    // repository undoes into the first repository's text.
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut first = CodeEditor::from_text("README.md", "repository A\n");
    first.go_to(Some(EditTarget::line(1)));
    for _ in 0..4 {
        editor_frame(&ctx, &mut first, time, Vec::new());
        time += 0.1;
    }
    assert!(first.has_focus(&ctx), "the editor takes the keyboard");
    editor_frame(
        &ctx,
        &mut first,
        time,
        vec![Event::Text("typed in A ".into())],
    );
    for _ in 0..30 {
        time += 0.1;
        editor_frame(&ctx, &mut first, time, Vec::new());
    }
    assert_eq!(first.text, "typed in A repository A\n");
    drop(first);

    // Another repository: the app drops its editors and opens the same path there.
    let mut second = CodeEditor::from_text("README.md", "repository B\n");
    second.go_to(Some(EditTarget::line(1)));
    for _ in 0..4 {
        time += 0.1;
        editor_frame(&ctx, &mut second, time, Vec::new());
    }
    assert!(second.has_focus(&ctx));
    time += 0.1;
    editor_frame(
        &ctx,
        &mut second,
        time,
        vec![Event::Key {
            key: Key::Z,
            physical_key: Some(Key::Z),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
    );
    assert_eq!(
        second.text, "repository B\n",
        "Ctrl+Z with nothing typed here leaves this repository's file as it is"
    );
}

// ---------------------------------------------------------------------------------------------
// The editor's find bar in the app
// ---------------------------------------------------------------------------------------------

#[test]
fn e2e_inspector_find_count_follows_an_edit_made_while_the_bar_is_open() {
    run_isolated!(
        "e2e_inspector_find_count_follows_an_edit_made_while_the_bar_is_open",
        |area| {
            // Finding: the match stepped to is an index (`find.current`) kept when the text
            // changes under the open bar (code_view.rs:1363 only notices a new query): one
            // line deleted, the bar says "2 of 1".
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
            assert!(d.has("2 of 2"), "{:?}", d.visible_labels());
            // The first line deleted in the text, the bar still open.
            d.app.editors.get_mut("dir/b.txt").expect("the editor").text = "bee\n".into();
            d.settle();
            assert!(
                !d.has("2 of 1"),
                "the count names a match that is not there: {:?}",
                d.visible_labels()
            );
        }
    );
}

// ---------------------------------------------------------------------------------------------
// The edit mode's scroll with word wrap
// ---------------------------------------------------------------------------------------------

#[test]
fn e2e_inspector_wrapped_edit_mode_keeps_the_line_at_the_top() {
    run_isolated!(
        "e2e_inspector_wrapped_edit_mode_keeps_the_line_at_the_top",
        |area| {
            let repo = fixture_repo(area);
            let text: String = (1..=300)
                .map(|l| format!("line {l:04} {}\n", "wide text ".repeat(30)))
                .collect();
            fs::write(repo.join("long.txt"), &text).expect("write long.txt");
            git(&repo, &["add", "long.txt"]);
            git(&repo, &["commit", "-qm", "long"]);
            let mut d = Driver::open(&repo);
            d.app.config.diff_word_wrap = true;
            let wheel = |d: &mut Driver, over: Pos2, delta: Vec2| {
                d.step(vec![Event::PointerMoved(over)]);
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta,
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                d.settle_until_still();
            };
            d.app.open_editor_file("long.txt".into());
            d.settle_until_still();
            let over = d
                .texts
                .iter()
                .find(|hit| hit.text.starts_with("line 0002"))
                .map(|hit| hit.rect.center())
                .expect("the file's view");
            let row_h = crate::theme::file_row_height();
            for (what, delta) in [("in the middle", -1500.0), ("at the end", -200_000.0)] {
                wheel(&mut d, over, vec2(0.0, delta));
                let viewed = d.app.editor_view.scrolled.expect("the view's scroll");
                d.click_label(&crate::toolbar::edit_file_label());
                d.settle_until_still();
                assert!(d.app.editor_edit_mode);
                let editing = d.app.editors["long.txt"]
                    .spot()
                    .expect("the editor's scroll");
                assert!(
                    editing.line == viewed.line && (editing.into - viewed.into).abs() < row_h,
                    "{what}: the editor at {editing:?}, the view was at {viewed:?}"
                );
                d.click_label(&crate::toolbar::edit_file_label());
                d.settle_until_still();
                assert!(!d.app.editor_edit_mode);
                let back = d.app.editor_view.scrolled.expect("the view's scroll");
                assert!(
                    back.line == editing.line,
                    "{what}: back in the view at {back:?}, the editor was at {editing:?}"
                );
            }
        }
    );
}

// ---------------------------------------------------------------------------------------------
// Compare: the selection of a diff scrolled out of view
// ---------------------------------------------------------------------------------------------

#[test]
fn e2e_inspector_compare_copies_a_selection_scrolled_out_of_view() {
    run_isolated!(
        "e2e_inspector_compare_copies_a_selection_scrolled_out_of_view",
        |area| {
            // Finding: Ctrl+C is taken only while the diff holding the selection is drawn
            // (`copy` in `paint_embedded_rows`, diff_view.rs:307): scrolled out of view, the
            // selection stays (Esc still drops it) but Ctrl+C copies nothing, and the
            // clipboard keeps what it had.
            let repo = fixture_repo(area);
            let big: String = (1..=400).map(|l| format!("row {l}\n")).collect();
            fs::write(repo.join("a.txt"), "one\ntwo\n").expect("write a.txt");
            fs::write(repo.join("big.txt"), &big).expect("write big.txt");
            git(&repo, &["add", "a.txt", "big.txt"]);
            git(&repo, &["commit", "-qm", "base"]);
            fs::write(repo.join("a.txt"), "one\nTWO\n").expect("edit a.txt");
            fs::write(repo.join("big.txt"), big.replace("row", "ROW")).expect("edit big.txt");
            git(&repo, &["add", "a.txt", "big.txt"]);
            git(&repo, &["commit", "-qm", "edits"]);

            let mut d = Driver::open(&repo);
            d.app.config.diff_style = diff_style_of(DiffMode::Unified).into();
            d.app.compare_base = "HEAD~1".into();
            d.app.compare_target = "HEAD".into();
            open_compare(&mut d);
            let two = d
                .texts
                .iter()
                .find(|hit| hit.text == "TWO")
                .map(|hit| hit.rect)
                .unwrap_or_else(|| panic!("no TWO drawn: {:?}", d.visible_labels()));
            d.double_click(two.center());
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(d.copied.as_deref(), Some("TWO"), "copied while in view");

            // The stream scrolled down to big.txt's rows: a.txt is no longer drawn.
            d.step(vec![Event::PointerMoved(two.center())]);
            d.step(vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -3000.0),
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
                source: egui::MouseWheelSource::Wheel,
            }]);
            d.settle_until_still();
            let a = d
                .app
                .compare_files
                .iter()
                .position(|f| f.path == "a.txt")
                .expect("a.txt compared");
            assert!(
                !d.app.compare_stream.shown.contains(&a),
                "a.txt scrolled out of view: {:?}",
                d.app.compare_stream.shown
            );
            assert_eq!(
                d.app
                    .compare_stream
                    .selection
                    .as_ref()
                    .map(|(path, _)| path.as_str()),
                Some("a.txt"),
                "the selection is kept"
            );
            d.copied = None;
            d.step(vec![Event::Copy]);
            d.settle();
            assert_eq!(
                d.copied.as_deref(),
                Some("TWO"),
                "Ctrl+C copies the selection kept, wherever the view is"
            );
        }
    );
}
