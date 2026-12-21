use super::*;

mod ai;
mod find;
mod output;
mod picks;
mod scroll;
mod sideways;

fn versions(working: &str) -> ConflictVersions {
    ConflictVersions {
        base: None,
        current: None,
        incoming: None,
        working: Some(working.into()),
        working_error: None,
        whole_conflicts: None,
        symbolic_link: false,
        marker_size: 7,
        stages: Default::default(),
    }
}

fn line(side: Side, index: usize) -> LineRef {
    LineRef { side, index }
}

/// `side` alone in the output of `conflict`.
fn only(state: &mut ConflictEditorState, conflict: usize, side: Side) {
    state.clear_conflict(conflict);
    state.toggle_block(conflict, side);
}

/// Two sides adding a function each, as `git merge-file --diff3` leaves them.
fn two_functions() -> ConflictEditorState {
    let whole = vec![
        ConflictPiece::Context("first\n".to_string()),
        ConflictPiece::Conflict {
            current: ["\n", "fn a() {\n", "    one();\n", "}\n"]
                .map(String::from)
                .to_vec(),
            base: Vec::new(),
            incoming: ["\n", "fn b() {\n", "    two();\n", "}\n"]
                .map(String::from)
                .to_vec(),
        },
    ];
    let mut versions = versions(
        "first\n\n<<<<<<< a\nfn a() {\n    one();\n=======\nfn b() {\n    two();\n>>>>>>> b\n}\n",
    );
    versions.whole_conflicts = Some(whole);
    ConflictEditorState::new("file.rs".into(), versions)
}

/// `top` lines of context, then `conflicts` one-line conflicts, each after 20 lines of
/// context, then 20 more. Every line is named after `name`, so two files never share one.
fn long_conflict_file(name: &str, top: usize, conflicts: usize) -> String {
    let mut text: String = (0..top)
        .map(|line| format!("{name} top {line}\n"))
        .collect();
    for index in 0..conflicts {
        for line in 0..20 {
            text += &format!("{name} context {index}.{line}\n");
        }
        text +=
            &format!("<<<<<<< ours\n{name} a{index}\n=======\n{name} b{index}\n>>>>>>> theirs\n");
    }
    text + &(0..20)
        .map(|line| format!("{name} bottom {line}\n"))
        .collect::<String>()
}

/// What one frame of the editor showed.
struct Drawn {
    /// How far the active conflict sits from the middle of the A pane, in rows.
    pane: f32,
    /// The same in the output.
    output: f32,
}

/// Draws one frame, 1/60 s after the last one, with `events` as its input.
fn draw_frame(
    ctx: &egui::Context,
    state: &mut ConflictEditorState,
    time: &mut f64,
    events: Vec<egui::Event>,
) -> Drawn {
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
    let mut row_height = 0.0;
    let mut output = ctx.run_ui(input, |ui| {
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Monospace, crate::theme::font_editor());
        row_height = monospace_row_height(ui);
        render_conflict_merge(ui, state);
    });
    output.textures_delta.clear();
    let active = format!("{} a{}", state.path, state.active_conflict);
    let line = output_layout(state).conflict_lines[state.active_conflict].clone();
    let mut drawn = Drawn {
        pane: f32::INFINITY,
        output: f32::INFINITY,
    };
    for clipped in &output.shapes {
        let egui::Shape::Text(shape) = &clipped.shape else {
            continue;
        };
        let middle = clipped.clip_rect.center().y;
        if shape.galley.job.text == active && drawn.pane.is_infinite() {
            drawn.pane = (shape.pos.y + shape.galley.size().y / 2.0 - middle) / row_height;
        } else if shape.galley.job.text == state.proposal {
            // The middle of the conflict's lines (all of an unresolved one's markers).
            let last = line.end.max(line.start + 1) - 1;
            if let (Some(first), Some(last)) = (
                shape.galley.rows.get(line.start),
                shape.galley.rows.get(last),
            ) {
                let centre = (first.rect().min.y + last.rect().max.y) / 2.0;
                drawn.output = (shape.pos.y + centre - middle) / row_height;
            }
        }
    }
    drawn
}

fn wheel(position: egui::Pos2, lines: f32) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(position),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0.0, -lines),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        },
    ]
}

/// `first` lines of context, a conflict with `longer` lines in A and one in B, 400 lines.
fn sync_file(first: usize, longer: usize) -> ConflictEditorState {
    let context = |from: usize, count: usize| {
        (from..from + count)
            .map(|index| format!("line {index}\n"))
            .collect::<String>()
    };
    let ours: String = (0..longer).map(|index| format!("ours {index}\n")).collect();
    let text = format!(
        "{}<<<<<<< a\n{ours}=======\ntheirs\n>>>>>>> b\n{}",
        context(0, first),
        context(first, 400)
    );
    ConflictEditorState::new("sync".into(), versions(&text))
}

/// Draws until scrolling and following are over.
fn settle(ctx: &egui::Context, state: &mut ConflictEditorState, time: &mut f64) {
    for _ in 0..90 {
        draw_frame(ctx, state, time, Vec::new());
    }
}

/// The context line at the top of a pane and of the output.
fn lines_on_top(state: &ConflictEditorState) -> (f32, f32) {
    let sync = &state.output_sync;
    let share = |offset: f32, range: f32, count: usize| scrolled(offset, range) * count as f32;
    (
        share(state.pane_scroll_y, sync.pane_range, state.rows.len()),
        share(sync.output_y, sync.output_range, sync.output_lines),
    )
}

fn wheel_sideways(position: egui::Pos2, lines: f32) -> Vec<egui::Event> {
    let mut events = wheel(position, 0.0);
    if let Some(egui::Event::MouseWheel { delta, .. }) = events.last_mut() {
        *delta = vec2(-lines, 0.0);
    }
    events
}

/// A conflict with a line of `width` characters in A and a short one in B.
fn wide_file(width: usize) -> ConflictEditorState {
    let ours = "ours ".repeat(width / 5);
    ConflictEditorState::new(
        "wide".into(),
        versions(&format!(
            "top\n<<<<<<< a\n{ours}\n=======\ntheirs\n>>>>>>> b\nend\n"
        )),
    )
}

fn answer(number: usize, text: Option<&str>) -> AiResolution {
    AiResolution {
        number,
        text: text.map(String::from),
        summary: "Kept both".into(),
        confidence: AiConfidence::High,
    }
}

fn two_conflicts() -> ConflictEditorState {
    let lines: String = (0..8).map(|line| format!("line {line}\n")).collect();
    let text = format!(
        "{lines}<<<<<<< a\nours 1\n=======\ntheirs 1\n>>>>>>> b\nmiddle\n<<<<<<< a\nours 2\n=======\ntheirs 2\n>>>>>>> b\nend\n"
    );
    ConflictEditorState::new("two".into(), versions(&text))
}

fn low(number: usize, text: &str) -> AiResolution {
    AiResolution {
        number,
        text: Some(text.into()),
        summary: "A guess".into(),
        confidence: AiConfidence::Low,
    }
}

/// Opens the search over what is at `pointer` and types `query`.
fn search(
    ctx: &egui::Context,
    state: &mut ConflictEditorState,
    time: &mut f64,
    pointer: egui::Pos2,
    query: &str,
) {
    draw_frame(ctx, state, time, vec![egui::Event::PointerMoved(pointer)]);
    state.request_find();
    draw_frame(ctx, state, time, Vec::new());
    state.find.view.find.query = query.into();
    settle(ctx, state, time);
}

/// Row height as the tests draw it.
fn pane_pitch(ctx: &egui::Context) -> f32 {
    let mut pitch = 0.0;
    let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Monospace, crate::theme::font_editor());
        pitch = pane_row_height(ui);
    });
    pitch
}
