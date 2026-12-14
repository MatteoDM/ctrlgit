//! Focus, scrolling the three zones together, the divider and the ruler.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

#[test]
fn navigation_refocuses_even_when_the_index_does_not_change() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions("a\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\nb\n"),
    );
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        render_conflict_merge(ui, &mut state);
    });
    output.textures_delta.clear();

    state.focus_request = true;
    state.pane_scroll_y = 400.0;
    state.needs_pane_sync = Some(120.0);
    let mut output = ctx.run_ui(Default::default(), |ui| {
        render_conflict_merge(ui, &mut state);
    });
    output.textures_delta.clear();
    assert!(!state.focus_request);
    assert!(state.needs_pane_sync.is_none());
    assert_eq!(state.last_scrolled_conflict, Some(0));
}

#[test]
fn conflict_merge_horizontal_scroll_is_synchronized_between_panes() {
    let long_a = "x".repeat(250);
    let long_b = "y".repeat(250);
    let text = format!("a\n<<<<<<< ours\n{long_a}\n=======\n{long_b}\n>>>>>>> theirs\nb\n");
    let mut state = ConflictEditorState::new("file_long.txt".into(), versions(&text));
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input.clone(), |ui| {
        render_conflict_merge(ui, &mut state);
    });
    output.textures_delta.clear();

    // Simulate horizontal scroll on one pane by setting needs_pane_sync_x
    state.pane_scroll_x = 100.0;
    state.needs_pane_sync_x = Some(100.0);

    let mut output = ctx.run_ui(input, |ui| {
        render_conflict_merge(ui, &mut state);
    });
    output.textures_delta.clear();

    // needs_pane_sync_x is consumed and pane_scroll_x is maintained across panes
    assert!(state.needs_pane_sync_x.is_none());
    assert_eq!(state.pane_scroll_x, 100.0);
}

/// Every file shares the panes' scroll state. Opening a long file after a short one jumped
/// past the end the short one had left, and egui's rubber band bounced the panes from there
/// and coasted on, away from the conflict.
#[test]
fn opening_a_file_centres_its_conflict_in_the_panes_and_the_output() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut short =
        ConflictEditorState::new("short".into(), versions(&long_conflict_file("short", 0, 1)));
    for _ in 0..30 {
        draw_frame(&ctx, &mut short, &mut time, Vec::new());
    }
    let mut long =
        ConflictEditorState::new("long".into(), versions(&long_conflict_file("long", 400, 3)));
    let frames: Vec<Drawn> = (0..120)
        .map(|_| draw_frame(&ctx, &mut long, &mut time, Vec::new()))
        .collect();
    let panes: Vec<f32> = frames.iter().map(|frame| frame.pane).collect();
    // The block is centred, with the row of its ticks: the line itself sits half a row low.
    assert!(
        panes.iter().all(|offset| offset.abs() <= 1.0),
        "the panes jump to the conflict and stay there: {panes:?}"
    );
    let output = frames.last().map(|frame| frame.output);
    assert!(
        output.is_some_and(|offset| offset.abs() < 0.5),
        "the output scrolls to it: {output:?}"
    );

    // ▲ on the first conflict goes to the last one, centred the same way.
    long.step_conflict(false);
    assert_eq!(long.active_conflict, 2);
    let frames: Vec<Drawn> = (0..120)
        .map(|_| draw_frame(&ctx, &mut long, &mut time, Vec::new()))
        .collect();
    let last = frames.last().expect("drawn");
    assert!(
        last.pane.abs() <= 1.0 && last.output.abs() < 0.5,
        "the last conflict is centred: pane {}, output {}",
        last.pane,
        last.output
    );
}

#[test]
fn the_panes_and_the_output_meet_at_both_ends_and_around_a_conflict() {
    let mut state = sync_file(50, 20);
    only(&mut state, 0, Side::Incoming);
    state.refresh_layout();
    let layout = state.layout.clone();
    state.output_sync.pane_range = 1000.0;
    state.output_sync.output_range = 500.0;
    let rows = state.rows.len() as f32;
    assert_eq!(output_y_for(&state, &layout, 0.0), 0.0);
    assert_eq!(output_y_for(&state, &layout, 1000.0), 500.0);
    assert_eq!(pane_y_for(&state, &layout, 0.0), 0.0);
    assert_eq!(pane_y_for(&state, &layout, 500.0), 1000.0);

    // The line after the conflict, one in the output for the block of rows in the panes.
    let conflict = state.conflict_rows[0].clone();
    let lines = layout.origins.len() as f32;
    let at_row = |row: usize| row as f32 / rows * 1000.0;
    let line_at = |y: f32| y / 500.0 * lines;
    let after = line_at(output_y_for(&state, &layout, at_row(conflict.end)));
    assert!(
        (after - layout.conflict_lines[0].end as f32).abs() < 0.01,
        "{after}"
    );
    let before = line_at(output_y_for(&state, &layout, at_row(conflict.start)));
    assert!(
        (before - layout.conflict_lines[0].start as f32).abs() < 0.01,
        "{before}"
    );

    // And back: a line of context finds its row.
    let line = layout.conflict_lines[0].end as f32 + 10.0;
    let row = pane_y_for(&state, &layout, line / lines * 500.0) / 1000.0 * rows;
    assert!((row - (conflict.end as f32 + 10.0)).abs() < 0.01, "{row}");
}

#[test]
fn a_conflict_that_takes_no_room_in_the_output_is_jumped_over() {
    let anchors = [(0.0, 0.0), (10.0, 10.0), (30.0, 10.0), (40.0, 20.0)];
    assert_eq!(
        along(&anchors, 20.0),
        10.0,
        "the block passes with the output still"
    );
    let back = anchors.map(|(row, line)| (line, row));
    assert_eq!(along(&back, 10.0), 10.0, "before the block");
    assert!(
        (along(&back, 10.1) - 30.1).abs() < 0.001,
        "and just past it"
    );
}

#[test]
fn scrolling_any_of_the_three_moves_the_other_two() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = sync_file(150, 60);
    settle(&ctx, &mut state, &mut time);
    only(&mut state, 0, Side::Current);
    settle(&ctx, &mut state, &mut time);

    for (name, position) in [
        ("A", egui::pos2(300.0, 300.0)),
        ("B", egui::pos2(1000.0, 300.0)),
        ("output", egui::pos2(500.0, 750.0)),
    ] {
        let before = (state.pane_scroll_y, state.output_sync.output_y);
        for _ in 0..4 {
            draw_frame(&ctx, &mut state, &mut time, wheel(position, 3.0));
        }
        settle(&ctx, &mut state, &mut time);
        let after = (state.pane_scroll_y, state.output_sync.output_y);
        assert!(
            after.0 > before.0 + 10.0,
            "{name}: the panes moved {before:?} -> {after:?}"
        );
        assert!(
            after.1 > before.1 + 10.0,
            "{name}: the output moved {before:?} -> {after:?}"
        );
        assert_eq!(state.needs_pane_sync, None, "{name}: A and B agree");
    }

    // All the way down, then up: the three reach both ends together, as they left them.
    draw_frame(
        &ctx,
        &mut state,
        &mut time,
        wheel(egui::pos2(300.0, 300.0), 2000.0),
    );
    settle(&ctx, &mut state, &mut time);
    let sync = state.output_sync.clone();
    assert!(
        (state.pane_scroll_y - sync.pane_range).abs() < 1.0,
        "{} of {}",
        state.pane_scroll_y,
        sync.pane_range
    );
    assert!(
        (sync.output_y - sync.output_range).abs() < 1.0,
        "{} of {}",
        sync.output_y,
        sync.output_range
    );
    draw_frame(
        &ctx,
        &mut state,
        &mut time,
        wheel(egui::pos2(500.0, 750.0), -2000.0),
    );
    settle(&ctx, &mut state, &mut time);
    assert!(
        state.pane_scroll_y < 1.0 && state.output_sync.output_y < 1.0,
        "{:?}",
        lines_on_top(&state)
    );
}

#[test]
fn scrolling_any_of_the_three_sideways_moves_the_text_of_the_other_two() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = wide_file(800);
    only(&mut state, 0, Side::Current);
    settle(&ctx, &mut state, &mut time);

    for (name, position) in [
        ("A", egui::pos2(300.0, 300.0)),
        ("B", egui::pos2(1000.0, 300.0)),
        ("output", egui::pos2(500.0, 750.0)),
    ] {
        let before = state.pane_scroll_x;
        for _ in 0..4 {
            draw_frame(&ctx, &mut state, &mut time, wheel_sideways(position, 3.0));
        }
        settle(&ctx, &mut state, &mut time);
        assert!(
            state.pane_scroll_x > before + 10.0,
            "{name}: {before} -> {}",
            state.pane_scroll_x
        );
        // The gutters stay put: the same offset shows the same columns in all three.
        let sync = &state.output_sync;
        assert!(
            (sync.output_x - state.pane_scroll_x).abs() < 1.0,
            "{name}: panes {}, output {}",
            state.pane_scroll_x,
            sync.output_x
        );
        assert_eq!(state.needs_pane_sync_x, None, "{name}: A and B agree");
    }

    draw_frame(
        &ctx,
        &mut state,
        &mut time,
        wheel_sideways(egui::pos2(500.0, 750.0), -2000.0),
    );
    settle(&ctx, &mut state, &mut time);
    assert!(
        state.pane_scroll_x < 1.0 && state.output_sync.output_x < 1.0,
        "the three go back to the start"
    );
}

#[test]
fn an_output_narrower_than_the_panes_follows_them_and_never_pushes_them_back() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = wide_file(800);
    only(&mut state, 0, Side::Incoming);
    settle(&ctx, &mut state, &mut time);

    for _ in 0..4 {
        draw_frame(
            &ctx,
            &mut state,
            &mut time,
            wheel_sideways(egui::pos2(300.0, 300.0), 3.0),
        );
    }
    settle(&ctx, &mut state, &mut time);
    let reached = state.pane_scroll_x;
    assert!(reached > 10.0, "{reached}");
    assert_eq!(
        state.output_sync.output_x, reached,
        "it has room to show the columns A and B show"
    );
    settle(&ctx, &mut state, &mut time);
    assert_eq!(state.pane_scroll_x, reached, "the panes stay");
}

#[test]
fn a_pick_that_narrows_the_output_leaves_the_panes_where_they_are() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = wide_file(800);
    only(&mut state, 0, Side::Current);
    settle(&ctx, &mut state, &mut time);
    for _ in 0..4 {
        draw_frame(
            &ctx,
            &mut state,
            &mut time,
            wheel_sideways(egui::pos2(300.0, 300.0), 3.0),
        );
    }
    settle(&ctx, &mut state, &mut time);
    let reached = state.pane_scroll_x;
    assert!(state.output_sync.output_x > 10.0, "the output followed");

    only(&mut state, 0, Side::Incoming);
    settle(&ctx, &mut state, &mut time);
    assert_eq!(
        state.output_sync.output_x, reached,
        "the wide line is gone, the output keeps the panes' columns"
    );
    assert_eq!(state.pane_scroll_x, reached, "the panes stay");
}

#[test]
fn the_panes_keep_their_share_while_both_zones_have_room() {
    assert_eq!(panes_height_for(800.0, 0.5), 400.0);
    assert_eq!(
        panes_height_for(800.0, 0.1),
        160.0,
        "the panes keep a few rows"
    );
    assert_eq!(panes_height_for(800.0, 0.9), 660.0, "the output too");
    assert_eq!(
        panes_height_for(200.0, 0.9),
        160.0,
        "a small window: the panes come first"
    );
}

#[test]
fn dragging_the_divider_saves_when_let_go_and_the_three_still_scroll_as_one() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = sync_file(150, 60);
    only(&mut state, 0, Side::Current);
    settle(&ctx, &mut state, &mut time);
    let panes = state.find.zones[0].expect("drawn");
    let output = state.find.zones[2].expect("drawn");

    // In the middle of the file: nothing is pushed by the ends while the sizes change.
    for _ in 0..3 {
        draw_frame(
            &ctx,
            &mut state,
            &mut time,
            wheel(egui::pos2(300.0, 300.0), 3.0),
        );
    }
    settle(&ctx, &mut state, &mut time);
    let at = (state.pane_scroll_y, state.output_sync.output_y);
    assert!(at.0 > 10.0 && at.1 > 10.0, "{at:?}");

    let from = egui::pos2(300.0, panes.bottom() + 8.0);
    draw_frame(
        &ctx,
        &mut state,
        &mut time,
        vec![egui::Event::PointerMoved(from)],
    );
    draw_frame(
        &ctx,
        &mut state,
        &mut time,
        vec![egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let to = from + vec2(0.0, 90.0);
    for step in 1..=9 {
        let pointer = from + vec2(0.0, 10.0 * step as f32);
        draw_frame(
            &ctx,
            &mut state,
            &mut time,
            vec![egui::Event::PointerMoved(pointer)],
        );
        assert!(!state.panes_share_dropped, "saved only when let go");
        assert!(
            (state.pane_scroll_y - at.0).abs() < 1.0,
            "the panes stay: {at:?} -> {}",
            state.pane_scroll_y
        );
        assert!(
            (state.output_sync.output_y - at.1).abs() < 1.0,
            "the output stays: {at:?} -> {}",
            state.output_sync.output_y
        );
    }
    draw_frame(
        &ctx,
        &mut state,
        &mut time,
        vec![egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    settle(&ctx, &mut state, &mut time);
    assert!(std::mem::take(&mut state.panes_share_dropped));
    let (panes_after, output_after) = (
        state.find.zones[0].expect("drawn"),
        state.find.zones[2].expect("drawn"),
    );
    assert!(
        (panes_after.height() - panes.height() - 90.0).abs() < 8.0,
        "{} -> {}",
        panes.height(),
        panes_after.height()
    );
    assert!(
        output_after.height() < output.height() - 60.0,
        "{} -> {}",
        output.height(),
        output_after.height()
    );

    // The next scroll carries on from where they are, without a jump, and moves all of them.
    let before = (state.pane_scroll_y, state.output_sync.output_y);
    let mut most = 0.0f32;
    let mut last = before.1;
    for _ in 0..3 {
        draw_frame(
            &ctx,
            &mut state,
            &mut time,
            wheel(egui::pos2(300.0, 300.0), 1.0),
        );
        most = most.max((state.output_sync.output_y - last).abs());
        last = state.output_sync.output_y;
    }
    assert!(most < 100.0, "the output moved {most} in a frame");
    settle(&ctx, &mut state, &mut time);
    assert!(state.pane_scroll_y > before.0 + 5.0 && state.output_sync.output_y > before.1 + 5.0);
}

#[test]
fn the_ruler_marks_the_conflicts_and_the_matches_by_row() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = sync_file(150, 60);
    settle(&ctx, &mut state, &mut time);
    let rows = state.conflict_rows[0].clone();
    let mark = |state: &ConflictEditorState| state.layout.ruler_marks[0];
    assert_eq!(state.layout.ruler_marks.len(), 1);
    assert_eq!(
        (mark(&state).top, mark(&state).bottom),
        (rows.start as f32, rows.end as f32)
    );
    assert_eq!(
        mark(&state).kind,
        MarkKind::Removed,
        "red until it is resolved"
    );
    only(&mut state, 0, Side::Current);
    settle(&ctx, &mut state, &mut time);
    assert_eq!(mark(&state).kind, MarkKind::Added, "green once it is");

    // A match of B, and of the output: the same line of context, at its row in the panes.
    search(
        &ctx,
        &mut state,
        &mut time,
        egui::pos2(1000.0, 300.0),
        "line 500",
    );
    let found = state.find.found.clone().expect("searched");
    let row = found.hits[0].0 as f32;
    assert_eq!(
        (found.marks[0].top, found.marks[0].kind),
        (row, MarkKind::FindMatch)
    );
    state.close_find();
    search(
        &ctx,
        &mut state,
        &mut time,
        egui::pos2(500.0, 750.0),
        "line 500",
    );
    assert_eq!(state.find.zone, FindZone::Output);
    let found = state.find.found.clone().expect("searched");
    assert!(
        (found.marks[0].top - row).abs() < 0.01,
        "{} and {row}",
        found.marks[0].top
    );
}

#[test]
fn a_click_on_the_ruler_brings_the_three_zones_there() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = sync_file(150, 60);
    only(&mut state, 0, Side::Current);
    settle(&ctx, &mut state, &mut time);
    assert!(state.pane_scroll_y < state.output_sync.pane_range * 0.5);

    let ruler = state.output_sync.ruler.expect("drawn");
    let at = egui::pos2(ruler.center().x, ruler.top() + ruler.height() * 0.75);
    assert!(
        ruler.right() <= 1440.5,
        "the ruler fits in the window: {ruler:?}"
    );
    draw_frame(
        &ctx,
        &mut state,
        &mut time,
        vec![egui::Event::PointerMoved(at)],
    );
    for pressed in [true, false] {
        draw_frame(
            &ctx,
            &mut state,
            &mut time,
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    settle(&ctx, &mut state, &mut time);
    let pitch = pane_pitch(&ctx);
    let view = state.output_sync.pane_view.y;
    let middle = (state.pane_scroll_y + view / 2.0) / pitch / state.rows.len() as f32;
    assert!(
        (middle - 0.75).abs() < 0.02,
        "the middle of the panes at {middle}"
    );
    let (panes, output) = lines_on_top(&state);
    assert!(
        (panes - output).abs() < 3.0,
        "the output came too: {panes} and {output}"
    );
}

#[test]
fn the_ruler_costs_its_pixels_however_many_matches() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let text: String = (0..15_000)
        .map(|index| format!("hit {index}\nother {index}\n"))
        .collect();
    let mut state = ConflictEditorState::new(
        "many".into(),
        versions(&format!(
            "{text}<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n{text}"
        )),
    );
    settle(&ctx, &mut state, &mut time);
    search(&ctx, &mut state, &mut time, egui::pos2(300.0, 300.0), "hit");
    assert!(
        state
            .find
            .found
            .as_ref()
            .is_some_and(|found| found.marks.len() > 10_000)
    );
    let rects = ctx
        .run_ui(egui::RawInput::default(), |ui| {
            let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), vec2(RULER_W, 400.0));
            let view = RulerView {
                content_h: state.rows.len() as f32,
                view_h: 20.0,
                offset: 0.0,
            };
            let marks = &state.find.found.as_ref().expect("searched").marks;
            let content = RulerContent {
                changes: Some(&state.layout.ruler_marks),
                matches: &[marks],
                cursor: None,
            };
            overview_ruler(ui, egui::Id::unique("ruler-test"), rect, &view, &content);
        })
        .shapes
        .iter()
        .filter(|clipped| matches!(clipped.shape, egui::Shape::Rect(_)))
        .count();
    assert!(rects < 450, "{rects} rectangles on a ruler of 400 pixels");
}

/// A conflict centred by the arrows, a line away from where scrolling would put the others,
/// must not make the first scroll jump.
#[test]
fn the_first_scroll_after_a_jump_to_a_conflict_does_not_jump() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state =
        ConflictEditorState::new("long".into(), versions(&long_conflict_file("long", 60, 3)));
    settle(&ctx, &mut state, &mut time);
    state.step_conflict(true);
    settle(&ctx, &mut state, &mut time);
    let before = state.output_sync.output_y;
    let mut most = 0.0f32;
    let mut last = before;
    for _ in 0..3 {
        draw_frame(
            &ctx,
            &mut state,
            &mut time,
            wheel(egui::pos2(300.0, 300.0), 1.0),
        );
        most = most.max((state.output_sync.output_y - last).abs());
        last = state.output_sync.output_y;
    }
    assert!(most < 100.0, "the output moved {most} in a frame");
    assert!(last != before, "it moved");
}

/// Where each zone drew its text this frame: the top of the first of `lines` (context lines
/// both panes have) in A, in B and in the Output, from the shapes drawn. `None` for a zone that
/// drew none of them.
fn tops_drawn(
    ctx: &egui::Context,
    state: &mut ConflictEditorState,
    time: &mut f64,
    events: Vec<egui::Event>,
    lines: &[String],
) -> [Option<(usize, f32)>; 3] {
    *time += 1.0 / 60.0;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            vec2(1440.0, 900.0),
        )),
        time: Some(*time),
        predicted_dt: 1.0 / 60.0,
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        render_conflict_merge(ui, state);
    });
    output.textures_delta.clear();
    let mut tops: [Option<(usize, f32)>; 3] = [None; 3];
    for clipped in &output.shapes {
        let egui::Shape::Text(shape) = &clipped.shape else {
            continue;
        };
        let text = &shape.galley.job.text;
        // A's pane is left of B's; the Output is the one galley of the whole proposal.
        let zone = if *text == state.proposal {
            2
        } else if clipped.clip_rect.center().x < 720.0 {
            0
        } else {
            1
        };
        let found = if zone == 2 {
            lines.iter().enumerate().find_map(|(index, line)| {
                let at = state.proposal.find(&format!("{line}\n"))?;
                let row = state.proposal[..at].matches('\n').count();
                let rect = shape.galley.rows.get(row)?.rect();
                Some((index, shape.pos.y + rect.min.y))
            })
        } else {
            lines
                .iter()
                .position(|line| line == text)
                .map(|index| (index, shape.pos.y))
        };
        if let Some(found) = found
            && tops[zone].is_none_or(|(known, _)| found.0 < known)
        {
            tops[zone] = Some(found);
        }
    }
    tops
}

/// Scrolling down a pane longer than the Output, past either end too: each frame, the text of
/// A, B and the Output moves up or stays, never back down (a scroll asked past the end that egui
/// draws for a frame before it brings it back, as the Output's sideways jump was).
#[test]
fn conflict_resolve__scrolling_down_past_the_end_never_draws_the_text_back() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    // A has 60 lines in the conflict, the Output only B's one: A and B are longer.
    let mut state = sync_file(150, 60);
    only(&mut state, 0, Side::Incoming);
    settle(&ctx, &mut state, &mut time);
    let lines: Vec<String> = (0..550).map(|index| format!("line {index}")).collect();

    for (zone, position) in [
        ("A", egui::pos2(300.0, 300.0)),
        ("B", egui::pos2(1000.0, 300.0)),
        ("the Output", egui::pos2(500.0, 750.0)),
    ] {
        // Back to the top, then down in small steps, then far past the end, then idle.
        draw_frame(&ctx, &mut state, &mut time, wheel(position, -5000.0));
        settle(&ctx, &mut state, &mut time);
        let mut last: [Option<(usize, f32)>; 3] = [None; 3];
        let mut first: [Option<(usize, f32)>; 3] = [None; 3];
        for frame in 0..140 {
            let events = match frame {
                0..60 if frame % 2 == 0 => wheel(position, 4.0),
                60..80 => wheel(position, 400.0),
                _ => Vec::new(),
            };
            let tops = tops_drawn(&ctx, &mut state, &mut time, events, &lines);
            for (slot, name) in ["A", "B", "the Output"].iter().enumerate() {
                if let (Some((was_line, was_y)), Some((line, y))) = (last[slot], tops[slot]) {
                    // The same line drawn lower, or an earlier line on top: drawn back.
                    assert!(
                        line > was_line || (line == was_line && y <= was_y + 0.5),
                        "scrolling {zone}, frame {frame}: {name}'s top went from line {was_line} \
                         at {was_y} to line {line} at {y}"
                    );
                }
                if tops[slot].is_some() {
                    last[slot] = tops[slot];
                    first[slot] = first[slot].or(tops[slot]);
                }
            }
        }
        // Each zone was seen, and moved down its text.
        for (slot, name) in ["A", "B", "the Output"].iter().enumerate() {
            let (Some(from), Some(to)) = (first[slot], last[slot]) else {
                panic!("scrolling {zone}: {name} drew none of the context lines");
            };
            // A and B draw a label per row in view; the Output one text, measured from its top.
            assert!(
                to.0 > from.0 + 100 || to.1 < from.1 - 1000.0,
                "scrolling {zone}: {name} went from {from:?} to {to:?}"
            );
        }
        let sync = &state.output_sync;
        assert!(
            (state.pane_scroll_y - sync.pane_range).abs() < 1.0
                && (sync.output_y - sync.output_range).abs() < 1.0,
            "scrolling {zone}: all three at the end ({} of {}, {} of {})",
            state.pane_scroll_y,
            sync.pane_range,
            sync.output_y,
            sync.output_range
        );
    }
}
