//! Scrolling A, B and the Output sideways: the gutters stay, the bands fill the view, and the
//! Output keeps the columns A and B show without jumping back (Matteo's video of 12/12/2026).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

/// One frame, as `draw_frame`, with everything it drew.
fn frame_shapes(
    ctx: &egui::Context,
    state: &mut ConflictEditorState,
    time: &mut f64,
    events: Vec<egui::Event>,
) -> Vec<egui::epaint::ClippedShape> {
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
    output.shapes
}

/// Where the texts `text` were drawn, left to right.
fn drawn_at(shapes: &[egui::epaint::ClippedShape], text: &str) -> Vec<f32> {
    let mut at: Vec<f32> = shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == text => Some(shape.pos.x.round()),
            _ => None,
        })
        .collect();
    at.sort_by(f32::total_cmp);
    at
}

/// Scrolls the zone at `position` sideways by `notches`, and lets it settle.
fn scroll_sideways(
    ctx: &egui::Context,
    state: &mut ConflictEditorState,
    time: &mut f64,
    position: egui::Pos2,
    notches: usize,
) {
    for _ in 0..notches {
        draw_frame(ctx, state, time, wheel_sideways(position, 3.0));
    }
    settle(ctx, state, time);
}

#[test]
fn conflict_resolve__line_numbers_stay_while_the_text_scrolls_sideways() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = wide_file(800);
    settle(&ctx, &mut state, &mut time);
    // The first line, "top", is line 1 in A, in B and in the Output.
    let before = drawn_at(&frame_shapes(&ctx, &mut state, &mut time, Vec::new()), "1");
    assert_eq!(before.len(), 3, "line 1 in A, B and the Output: {before:?}");

    for (zone, position) in [
        ("A", egui::pos2(300.0, 300.0)),
        ("the Output", egui::pos2(500.0, 750.0)),
    ] {
        scroll_sideways(&ctx, &mut state, &mut time, position, 4);
        assert!(
            state.pane_scroll_x > 50.0,
            "{zone}: {}",
            state.pane_scroll_x
        );
        let after = drawn_at(&frame_shapes(&ctx, &mut state, &mut time, Vec::new()), "1");
        assert_eq!(after, before, "scrolled from {zone}, the numbers stay");
    }
}

#[test]
fn conflict_resolve__bands_reach_the_right_edge_when_scrolled_sideways() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = wide_file(800);
    only(&mut state, 0, Side::Current);
    settle(&ctx, &mut state, &mut time);
    scroll_sideways(&ctx, &mut state, &mut time, egui::pos2(500.0, 750.0), 4);
    assert!(
        state.output_sync.output_x > 100.0,
        "{}",
        state.output_sync.output_x
    );

    let shapes = frame_shapes(&ctx, &mut state, &mut time, Vec::new());
    // The Output's view: where its text is clipped.
    let view = shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == state.proposal => {
                Some(clipped.clip_rect)
            }
            _ => None,
        })
        .expect("the Output's text");
    let band = current_color().linear_multiply(0.16);
    let mut rects = Vec::new();
    for clipped in &shapes {
        let mut add = |shape: &egui::Shape| {
            if let egui::Shape::Rect(rect) = shape
                && rect.fill == band
                && view.y_range().contains(rect.rect.center().y)
            {
                rects.push(rect.rect.right().min(clipped.clip_rect.right()));
            }
        };
        match &clipped.shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(&mut add),
            shape => add(shape),
        }
    }
    let right = rects.into_iter().fold(f32::NEG_INFINITY, f32::max);
    assert!(
        right >= view.right() - 0.5,
        "the band of A's line ends at {right}, the view at {}",
        view.right()
    );
}

#[test]
fn conflict_resolve__output_keeps_the_columns_of_a_and_b_without_jumping_back() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = wide_file(800);
    // B's short line in the Output: everything there fits its view.
    only(&mut state, 0, Side::Incoming);
    settle(&ctx, &mut state, &mut time);

    let mut drawn = Vec::new();
    for frame in 0..60 {
        let events = if frame % 3 == 0 && frame < 30 {
            wheel_sideways(egui::pos2(300.0, 300.0), 2.0)
        } else {
            Vec::new()
        };
        let shapes = frame_shapes(&ctx, &mut state, &mut time, events);
        assert!(
            (state.output_sync.output_x - state.pane_scroll_x).abs() < 1.0,
            "frame {frame}: A and B at {}, the Output at {}",
            state.pane_scroll_x,
            state.output_sync.output_x
        );
        // Where the Output's text was drawn; nothing once it is all left of the view.
        let at = drawn_at(&shapes, &state.proposal).first().copied();
        drawn.push(at.unwrap_or(f32::NEG_INFINITY));
    }
    assert!(state.pane_scroll_x > 300.0, "{}", state.pane_scroll_x);
    assert!(
        drawn.windows(2).all(|pair| pair[1] <= pair[0]),
        "scrolling right, the Output's text only goes left: {drawn:?}"
    );
}

#[test]
fn conflict_resolve__pane_bands_reach_the_right_edge_past_wide_letters() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    // Tabs and wide letters draw wider than their count of characters.
    let wide = "\t\u{1F600}".repeat(120);
    let mut state = ConflictEditorState::new(
        "wide-letters".into(),
        versions(&format!(
            "top\n<<<<<<< a\n{wide}\n=======\ntheirs\n>>>>>>> b\nend\n"
        )),
    );
    settle(&ctx, &mut state, &mut time);
    scroll_sideways(&ctx, &mut state, &mut time, egui::pos2(300.0, 300.0), 60);

    let shapes = frame_shapes(&ctx, &mut state, &mut time, Vec::new());
    // The band of A's line, in A's view (where it is clipped).
    let band = current_color().linear_multiply(0.20);
    let bands: Vec<(egui::Rect, f32)> = shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) if rect.fill == band => {
                Some((clipped.clip_rect, rect.rect.right()))
            }
            _ => None,
        })
        .collect();
    assert!(!bands.is_empty(), "A's line has its band");
    let view = bands[0].0;
    let right = bands
        .iter()
        .filter(|(clip, _)| *clip == view)
        .map(|(_, right)| *right)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        right >= view.right() - 0.5,
        "A's band ends at {right}, its view at {} (scrolled {})",
        view.right(),
        state.pane_scroll_x
    );
}

/// The Output scrolled sideways, its caret moved to a line's start (`Home`, the left arrow):
/// the start of the line comes into view, never under the fixed line numbers.
#[test]
fn conflict_resolve__the_caret_moved_home_is_not_hidden_under_the_line_numbers() {
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut state = wide_file(800);
    settle(&ctx, &mut state, &mut time);
    let at = egui::pos2(500.0, 750.0);
    for pressed in [true, false] {
        draw_frame(
            &ctx,
            &mut state,
            &mut time,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    scroll_sideways(&ctx, &mut state, &mut time, at, 4);
    assert!(
        state.output_sync.output_x > 50.0,
        "{}",
        state.output_sync.output_x
    );
    // Where egui puts it on `Home` on the wide line (A's): its first column.
    let start = state.proposal.find("ours ours").expect("the wide line");
    let id = output_text_id();
    let mut edit = egui::TextEdit::load_state(&ctx, id).expect("the Output's state");
    edit.cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(start),
        )));
    edit.store(&ctx, id);
    settle(&ctx, &mut state, &mut time);
    assert!(
        state.output_sync.output_x < 1.0,
        "the line's start in view: {}",
        state.output_sync.output_x
    );
}
