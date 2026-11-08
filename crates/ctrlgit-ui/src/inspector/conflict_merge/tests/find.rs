//! Find in the three zones, and undo in the output.

use super::*;

#[test]
fn a_match_found_in_one_zone_brings_the_other_two_along() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = sync_file(150, 60);
    only(&mut state, 0, Side::Current);
    settle(&ctx, &mut state, &mut time);
    let before = (state.pane_scroll_y, state.output_sync.output_y);

    search(
        &ctx,
        &mut state,
        &mut time,
        egui::pos2(1000.0, 300.0),
        "line 500",
    );
    assert_eq!(
        state.find.zone,
        FindZone::Pane(Side::Incoming),
        "the zone under the pointer"
    );
    let found = state.find.found.clone().expect("searched");
    assert_eq!(found.hits.len(), 1);
    assert_eq!(state.find.view.find.current, Some(0));
    let row = found.hits[0].0 as usize;
    assert!(
        state.rows[row]
            .incoming
            .as_ref()
            .is_some_and(|line| line.text == "line 500\n")
    );
    let view = state.find.zones[0].expect("drawn").height();
    let top = state.pane_scroll_y / pane_pitch(&ctx);
    assert!(
        top < row as f32 && (row as f32) < top + view / pane_pitch(&ctx),
        "row {row} from {top}"
    );
    assert!(
        state.output_sync.output_y > before.1 + 100.0,
        "the output followed: {before:?}"
    );
}

#[test]
fn each_zone_is_searched_on_its_own_and_empty_rows_have_nothing() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = sync_file(5, 4);
    settle(&ctx, &mut state, &mut time);
    search(
        &ctx,
        &mut state,
        &mut time,
        egui::pos2(300.0, 300.0),
        "ours",
    );
    assert_eq!(state.find.zone, FindZone::Pane(Side::Current));
    assert_eq!(
        state.find.found.as_ref().map(|found| found.hits.len()),
        Some(4)
    );

    draw_frame(
        &ctx,
        &mut state,
        &mut time,
        vec![egui::Event::PointerMoved(egui::pos2(1000.0, 300.0))],
    );
    state.request_find();
    settle(&ctx, &mut state, &mut time);
    assert_eq!(state.find.zone, FindZone::Pane(Side::Incoming));
    assert_eq!(
        state.find.found.as_ref().map(|found| found.hits.len()),
        Some(0),
        "B has no such line"
    );
    assert_eq!(state.find.view.find.query, "ours", "the query stays");
}

/// The search keeps its result while the query and the text stay the same: typing changes
/// the text.
#[test]
fn the_search_of_the_output_follows_what_is_typed() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = sync_file(5, 4);
    only(&mut state, 0, Side::Current);
    settle(&ctx, &mut state, &mut time);
    search(
        &ctx,
        &mut state,
        &mut time,
        egui::pos2(500.0, 750.0),
        "ours",
    );
    assert_eq!(state.find.zone, FindZone::Output);
    assert_eq!(
        state.find.found.as_ref().map(|found| found.hits.len()),
        Some(4)
    );

    state.proposal.push_str("ours again\n");
    settle(&ctx, &mut state, &mut time);
    assert_eq!(
        state.find.found.as_ref().map(|found| found.hits.len()),
        Some(5)
    );
    state.proposal = state.proposal.replace("ours", "mine");
    settle(&ctx, &mut state, &mut time);
    assert_eq!(
        state.find.found.as_ref().map(|found| found.hits.len()),
        Some(0)
    );
    assert_eq!(state.find.view.find.current, None);
}

#[test]
fn matches_are_marked_under_their_text_and_only_in_the_zone_searched() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = ConflictEditorState::new(
        "tabs".into(),
        versions("top\n<<<<<<< a\n\tneedle\n=======\nneedle\n>>>>>>> b\nend\n"),
    );
    settle(&ctx, &mut state, &mut time);
    search(
        &ctx,
        &mut state,
        &mut time,
        egui::pos2(300.0, 300.0),
        "needle",
    );
    let (mut left, mut right) = (0, 0);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            vec2(1440.0, 900.0),
        )),
        ..Default::default()
    };
    let output = ctx.run_ui(input, |ui| {
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Monospace, crate::theme::font_editor());
        render_conflict_merge(ui, &mut state);
    });
    let fill = find_match_bg(true);
    for clipped in &output.shapes {
        if let egui::Shape::Rect(shape) = &clipped.shape
            && shape.fill == fill
        {
            if shape.rect.center().x < 720.0 {
                left += 1
            } else {
                right += 1
            }
        }
    }
    assert_eq!((left, right), (1, 0), "marked in A, not in B");
}

/// Every file shares the output editor's state, so undo in a newly opened file went back
/// into the previous file's text, which saving would then have written.
#[test]
fn undo_in_the_output_stays_within_the_open_file() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let click = |state: &mut ConflictEditorState, time: &mut f64| {
        // The output is scrolled to the conflict from the first frames on.
        for _ in 0..4 {
            draw_frame(&ctx, state, time, Vec::new());
        }
        let at = egui::pos2(500.0, 750.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for event in [egui::Event::PointerMoved(at), button(true), button(false)] {
            draw_frame(&ctx, state, time, vec![event]);
        }
    };
    let mut first =
        ConflictEditorState::new("first".into(), versions(&long_conflict_file("first", 0, 1)));
    click(&mut first, &mut time);
    for _ in 0..3 {
        draw_frame(
            &ctx,
            &mut first,
            &mut time,
            vec![egui::Event::Text("typed ".into())],
        );
        for _ in 0..90 {
            draw_frame(&ctx, &mut first, &mut time, Vec::new());
        }
    }
    assert!(
        first.proposal.contains("typed typed typed"),
        "the click focused the output"
    );

    let mut second = ConflictEditorState::new(
        "second".into(),
        versions(&long_conflict_file("second", 0, 1)),
    );
    click(&mut second, &mut time);
    let undo = egui::Event::Key {
        key: egui::Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    };
    for _ in 0..6 {
        draw_frame(&ctx, &mut second, &mut time, vec![undo.clone()]);
        for _ in 0..90 {
            draw_frame(&ctx, &mut second, &mut time, Vec::new());
        }
        assert!(
            !second.proposal.contains("first"),
            "undo brought back the other file: {}",
            second.proposal
        );
    }
}

#[test]
fn conflict_arrows_wrap_around() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions(&long_conflict_file("file", 0, 3)),
    );
    state.step_conflict(false);
    assert_eq!(state.active_conflict, 2, "▲ on the first goes to the last");
    assert!(state.focus_request);
    state.step_conflict(true);
    assert_eq!(state.active_conflict, 0, "▼ on the last goes to the first");
    state.step_conflict(true);
    assert_eq!(state.active_conflict, 1);

    let mut single = ConflictEditorState::new(
        "file.txt".into(),
        versions(&long_conflict_file("file", 0, 1)),
    );
    single.step_conflict(true);
    single.step_conflict(false);
    assert_eq!(single.active_conflict, 0);
    let mut none = ConflictEditorState::new("file.txt".into(), versions("no conflict\n"));
    none.step_conflict(false);
    assert_eq!(none.active_conflict, 0);
}
