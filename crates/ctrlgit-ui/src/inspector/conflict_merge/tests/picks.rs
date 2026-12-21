//! Picking sides and lines, and how the two sides are lined up.

use super::*;

#[test]
fn auto_resolve_picks_only_conflicts_without_doubt() {
    let mut editor = ConflictEditorState::new(
        "file.txt".into(),
        versions(concat!(
            "<<<<<<< ours\nsame\n||||||| base\nold\n=======\nsame\n>>>>>>> theirs\n",
            "<<<<<<< ours\nkept\n||||||| base\nkept\n=======\ntheirs only\n>>>>>>> theirs\n",
            "<<<<<<< ours\nours only\n||||||| base\nbase\n=======\nbase\n>>>>>>> theirs\n",
            "<<<<<<< ours\nmine\n||||||| base\nbase\n=======\nyours\n>>>>>>> theirs\n",
            "<<<<<<< ours\nleft\n=======\nright\n>>>>>>> theirs\n",
        )),
    );
    assert_eq!(editor.auto_resolve_trivial(), 3);
    assert!(editor.is_resolved(0) && editor.is_resolved(1) && editor.is_resolved(2));
    assert!(
        !editor.is_resolved(3),
        "both sides changed it: the user decides"
    );
    assert!(!editor.is_resolved(4), "no common ancestor to compare with");
    assert_eq!(editor.choices[1], vec![line(Side::Incoming, 0)]);
    assert_eq!(
        editor.proposal,
        concat!(
            "same\ntheirs only\nours only\n",
            "<<<<<<< A\nmine\n=======\nyours\n>>>>>>> B\n",
            "<<<<<<< A\nleft\n=======\nright\n>>>>>>> B\n",
        )
    );
}

#[test]
fn keeping_both_sides_keeps_the_lines_they_share() {
    let mut state = two_functions();
    state.toggle_side(Side::Current);
    state.toggle_side(Side::Incoming);
    assert_eq!(
        state.proposal,
        "first\n\nfn a() {\n    one();\n}\n\nfn b() {\n    two();\n}\n"
    );
    assert!(state.can_save());

    state.clear_conflict(0);
    state.toggle_side(Side::Incoming);
    state.toggle_side(Side::Current);
    assert_eq!(
        state.proposal,
        "first\n\nfn b() {\n    two();\n}\n\nfn a() {\n    one();\n}\n"
    );
}

#[test]
fn combining_keeps_each_change_and_the_shared_lines_once() {
    let mut state = two_functions();
    state.combine(0);
    assert_eq!(
        state.proposal,
        "first\n\nfn a() {\n    one();\nfn b() {\n    two();\n}\n"
    );
    assert!(state.combined[0]);
    state.toggle_line(0, line(Side::Current, 0));
    assert!(
        !state.combined[0],
        "lines picked by hand are not the combination any more"
    );
}

#[test]
fn ticking_both_sides_cascades_in_the_order_clicked() {
    let mut state = two_functions();
    state.toggle_block(0, Side::Incoming);
    assert_eq!(state.taken(0, Side::Incoming), Taken::All);
    assert_eq!(
        state.goes_first(0, Side::Incoming),
        None,
        "only one side so far"
    );
    state.toggle_block(0, Side::Current);
    assert_eq!(state.goes_first(0, Side::Incoming), Some(true));
    assert_eq!(state.goes_first(0, Side::Current), Some(false));
    assert_eq!(
        state.proposal,
        "first\n\nfn b() {\n    two();\n}\n\nfn a() {\n    one();\n}\n"
    );

    state.toggle_block(0, Side::Incoming);
    assert_eq!(state.proposal, "first\n\nfn a() {\n    one();\n}\n");
    state.toggle_block(0, Side::Current);
    assert!(!state.can_save(), "nothing is ticked any more");
    assert!(state.proposal.contains("<<<<<<< A"));
}

#[test]
fn a_line_unticked_shows_as_a_partly_taken_block() {
    let mut state = two_functions();
    only(&mut state, 0, Side::Current);
    state.toggle_line(0, line(Side::Current, 0));
    assert_eq!(state.taken(0, Side::Current), Taken::Partly);
    state.toggle_block(0, Side::Current);
    assert_eq!(
        state.taken(0, Side::Current),
        Taken::All,
        "the whole side, in its order"
    );
    assert_eq!(state.proposal, "first\n\nfn a() {\n    one();\n}\n");
}

#[test]
fn lines_both_sides_have_sit_on_one_row() {
    let state = two_functions();
    let shared: Vec<_> = state.blocks[0].iter().map(|row| row.shared).collect();
    assert_eq!(shared, vec![true, false, false, true]);
    assert_eq!(state.shared_lines(0), 2);
    let rows = aligned_rows(&state);
    let closing = rows
        .iter()
        .rfind(|row| row.conflict == Some(0))
        .expect("the conflict's rows");
    let number = |line: &Option<PaneLine>| line.as_ref().map(|line| line.number);
    assert_eq!(number(&closing.current), Some(5));
    assert_eq!(number(&closing.incoming), Some(5));
}

#[test]
fn lines_only_one_side_has_leave_a_gap_on_the_other() {
    let rows = align_block(
        &["x\n", "y\n", "z\n"].map(String::from),
        &["x\n", "z\n"].map(String::from),
    );
    assert_eq!(
        rows,
        vec![
            BlockRow {
                current: Some(0),
                incoming: Some(0),
                shared: true
            },
            BlockRow {
                current: Some(1),
                incoming: None,
                shared: false
            },
            BlockRow {
                current: Some(2),
                incoming: Some(1),
                shared: true
            },
        ]
    );
}

#[test]
fn both_sides_ending_the_file_without_a_newline_stay_on_their_own_lines() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions("top\n<<<<<<< a\none\n=======\ntwo\n>>>>>>> b\n"),
    );
    state.pieces = vec![
        ConflictPiece::Context("top\n".to_string()),
        ConflictPiece::Conflict {
            current: vec!["one".to_string()],
            base: Vec::new(),
            incoming: vec!["two".to_string()],
        },
    ];
    state.toggle_block(0, Side::Current);
    state.toggle_block(0, Side::Incoming);
    assert_eq!(state.proposal, "top\none\ntwo");
}

#[test]
fn the_tick_of_a_pane_title_goes_through_every_conflict_in_the_order_ticked() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions("<<<<<<< a\n1\n=======\n2\n>>>>>>> b\nmid\n<<<<<<< a\n3\n=======\n4\n>>>>>>> b\n"),
    );
    let open = [false, false];
    state.toggle_side(Side::Current);
    assert_eq!(state.proposal, "1\nmid\n3\n");
    assert_eq!(state.taken_everywhere(Side::Current, &open), Taken::All);
    assert_eq!(
        state.order_everywhere(Side::Current, &open),
        None,
        "one side only"
    );
    assert!(state.can_save(), "one tick is what Take all was");

    state.toggle_side(Side::Incoming);
    assert_eq!(state.proposal, "1\n2\nmid\n3\n4\n");
    assert_eq!(state.order_everywhere(Side::Current, &open), Some(true));
    assert_eq!(state.order_everywhere(Side::Incoming, &open), Some(false));

    // Unticked and ticked again, A goes after B.
    state.toggle_side(Side::Current);
    assert_eq!(state.proposal, "2\nmid\n4\n");
    state.toggle_side(Side::Current);
    assert_eq!(state.proposal, "2\n1\nmid\n4\n3\n");
    assert_eq!(state.order_everywhere(Side::Incoming, &open), Some(true));

    // A conflict set apart leaves the title with no order to tell, and a dash if partly taken.
    state.toggle_block(1, Side::Incoming);
    assert_eq!(state.taken_everywhere(Side::Incoming, &open), Taken::Partly);
    assert_eq!(state.order_everywhere(Side::Current, &open), None);

    // The title's tick fills in what is missing and leaves the rest in its order.
    state.toggle_side(Side::Incoming);
    assert_eq!(state.proposal, "2\n1\nmid\n3\n4\n");
    assert_eq!(
        state.order_everywhere(Side::Current, &open),
        None,
        "the conflicts disagree"
    );
}

#[test]
fn parses_multiple_conflicts_and_keeps_context() {
    let pieces = parse_conflict_pieces(
        "before\n<<<<<<< ours\ncurrent\n||||||| base\nbase\n=======\nincoming\n>>>>>>> theirs\nafter\n",
    );
    assert_eq!(
        pieces,
        vec![
            ConflictPiece::Context("before\n".into()),
            ConflictPiece::Conflict {
                current: vec!["current\n".into()],
                base: vec!["base\n".into()],
                incoming: vec!["incoming\n".into()],
            },
            ConflictPiece::Context("after\n".into()),
        ]
    );
}

#[test]
fn selected_lines_are_assembled_in_click_order_around_context() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions("keep\n<<<<<<< ours\nleft\n=======\nright\n>>>>>>> theirs\ntail\n"),
    );
    assert!(!state.can_save(), "nothing picked yet");
    state.toggle_line(0, line(Side::Incoming, 0));
    state.toggle_line(0, line(Side::Current, 0));
    assert_eq!(state.proposal, "keep\nright\nleft\ntail\n");
    assert!(state.can_save(), "picking lines resolves the conflict");
}

#[test]
fn toggling_a_line_twice_removes_it_and_reopens_review() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions("before\n<<<<<<< ours\nours\n=======\ntheirs\n>>>>>>> theirs\nafter\n"),
    );
    let theirs = line(Side::Incoming, 0);
    state.toggle_line(0, theirs);
    assert_eq!(state.proposal, "before\ntheirs\nafter\n");
    state.completed[0] = true;
    state.toggle_line(0, theirs);
    assert_eq!(
        state.proposal,
        "before\n<<<<<<< A\nours\n=======\ntheirs\n>>>>>>> B\nafter\n"
    );
    assert!(!state.completed[0]);
}

#[test]
fn uses_index_versions_for_conflicts_without_text_markers() {
    let versions = ConflictVersions {
        base: Some("base\n".into()),
        current: Some("ours\n".into()),
        incoming: Some("theirs\n".into()),
        working: Some("ours\n".into()),
        working_error: None,
        whole_conflicts: None,
        symbolic_link: false,
        marker_size: 7,
        stages: Default::default(),
    };
    let state = ConflictEditorState::new("file.txt".into(), versions);
    assert_eq!(state.conflict_count(), 1);
    assert_eq!(state.choices[0], vec![line(Side::Current, 0)]);
    assert!(!state.completed[0]);
    assert_eq!(state.proposal, "ours\n");
}

#[test]
fn each_side_keeps_its_own_numbering_around_a_shared_block() {
    let state = ConflictEditorState::new(
        "file.txt".into(),
        versions("before\n<<<<<<< ours\nours\n=======\ntheirs\n>>>>>>> theirs\nunchanged\nafter\n"),
    );
    let rows = aligned_rows(&state);
    let current: Vec<_> = rows
        .iter()
        .filter_map(|row| row.current.as_ref())
        .map(|line| (line.number, line.text.as_str()))
        .collect();
    assert_eq!(
        current,
        vec![
            (1, "before\n"),
            (2, "ours\n"),
            (3, "unchanged\n"),
            (4, "after\n"),
        ]
    );
    assert_eq!(rows[1].conflict, Some(0));
    assert!(rows[1].header, "the row with the tick of the whole side");
    assert_eq!(rows[2].conflict, Some(0));
    assert_eq!(rows[2].incoming.as_ref().map(|line| line.number), Some(2));
}

#[test]
fn shorter_side_gets_empty_rows_so_blocks_start_at_the_same_row() {
    let state = ConflictEditorState::new(
        "file.txt".into(),
        versions("<<<<<<< ours\na\nb\n=======\nc\n>>>>>>> theirs\nend\n"),
    );
    let rows = aligned_rows(&state);

    assert_eq!(rows.len(), 4);
    assert_eq!(
        rows[1].current.as_ref().map(|l| l.text.as_str()),
        Some("a\n")
    );
    assert_eq!(
        rows[1].incoming.as_ref().map(|l| l.text.as_str()),
        Some("c\n")
    );
    assert_eq!(
        rows[2].current.as_ref().map(|l| l.text.as_str()),
        Some("b\n")
    );
    assert!(rows[2].incoming.is_none());
    assert_eq!(rows[3].conflict, None);
}

/// Each side is highlighted as the file it is: its lines in order, the rows it has none on
/// (a tick's row, the shorter side's empty rows) left out.
#[test]
fn each_side_is_one_text_for_its_syntax_colours() {
    let state = ConflictEditorState::new(
        "file.rs".into(),
        versions("<<<<<<< ours\na\nb\n=======\nc\n>>>>>>> theirs\nend\n"),
    );
    let [current, incoming] = &state.pane_texts;
    assert_eq!(&*current.text, "a\nb\nend\n");
    assert_eq!(current.line_of_row, vec![None, Some(0), Some(1), Some(2)]);
    assert_eq!(&*incoming.text, "c\nend\n");
    assert_eq!(incoming.line_of_row, vec![None, Some(0), None, Some(1)]);
}

#[test]
fn empty_side_shows_a_placeholder_on_the_block_start_row() {
    let state = ConflictEditorState::new(
        "file.txt".into(),
        versions("<<<<<<< ours\n=======\nc\n>>>>>>> theirs\n"),
    );
    let rows = aligned_rows(&state);

    assert!(rows[0].header);
    assert!(
        rows[1]
            .current
            .as_ref()
            .is_some_and(|line| line.placeholder)
    );
    assert!(
        rows[1]
            .incoming
            .as_ref()
            .is_some_and(|line| !line.placeholder)
    );
}

#[test]
fn empty_side_can_be_chosen_as_a_resolution() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions("before\n<<<<<<< ours\nours\n=======\n>>>>>>> theirs\nafter\n"),
    );
    assert_eq!(state.taken(0, Side::Incoming), Taken::Nothing);

    only(&mut state, 0, Side::Incoming);
    assert_eq!(state.taken(0, Side::Incoming), Taken::All);
    assert!(state.is_picked(0));
    assert_eq!(state.proposal, "before\nafter\n");
    let (rows, _) = output_rows(&state);
    assert!(
        rows.iter()
            .all(|row| !matches!(row.origin, Origin::Unresolved(_)))
    );

    state.toggle_line(0, line(Side::Incoming, 0));
    assert_eq!(state.taken(0, Side::Incoming), Taken::Nothing);
    assert!(!state.is_picked(0));
    let (rows, _) = output_rows(&state);
    assert_eq!(rows[1].origin, Origin::Unresolved(0));
}

#[test]
fn a_long_path_leaves_room_for_the_conflict_count_beside_the_buttons() {
    let text = "<<<<<<< ours\na\n=======\nb\n>>>>>>> theirs\nmid\n<<<<<<< ours\nc\n=======\nd\n>>>>>>> theirs\n";
    let path =
        "code/TC_5781002/TC_5781002_very_long_folder_name/sub/dir/with/a/really/long/path/file.c";
    let mut state = ConflictEditorState::new(path.into(), versions(text));
    state.external_tool = Some("VS Code".into());
    let ctx = egui::Context::default();
    let mut output = None;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(620.0, 600.0),
            )),
            ..Default::default()
        };
        let mut rendered = ctx.run_ui(input, |ui| {
            render_conflict_merge(ui, &mut state);
        });
        rendered.textures_delta.clear();
        output = Some(rendered);
    }
    let output = output.expect("rendered");
    let text_rect = |wanted: &str| {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) if shape.galley.job.text == wanted => {
                    Some(egui::Rect::from_min_size(shape.pos, shape.galley.size()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("`{wanted}` not rendered"))
    };
    let count = text_rect("(2 conflicts)");
    let button = text_rect("Open in VS Code");
    assert!(
        count.right() <= button.left(),
        "the conflict count {count:?} overlaps the button {button:?}"
    );
}

#[test]
fn block_checkbox_rows_keep_the_pane_row_pitch_and_column() {
    let mut text = String::from("top\n");
    for index in 0..4 {
        text += &format!("<<<<<<< ours\na{index}\n=======\nb{index}\n>>>>>>> theirs\nmid{index}\n");
    }
    text += "end\n";
    let mut state = ConflictEditorState::new("file.txt".into(), versions(&text));
    let ctx = egui::Context::default();
    let mut output = None;
    let mut row_height = 0.0;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(1440.0, 900.0),
            )),
            ..Default::default()
        };
        let mut rendered = ctx.run_ui(input, |ui| {
            // The editor renders with the editor font size; measure with the same font.
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Monospace, crate::theme::font_editor());
            row_height = pane_row_height(ui);
            render_conflict_merge(ui, &mut state);
        });
        rendered.textures_delta.clear();
        output = Some(rendered);
    }
    let output = output.expect("rendered at least once");
    let texts = |predicate: &dyn Fn(&str) -> bool| {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(shape) if predicate(&shape.galley.job.text) => {
                    Some((shape.pos, shape.galley.rect.center()))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let output_heading_y = texts(&|text| text.starts_with("Output"))
        .first()
        .map(|(pos, _)| pos.y)
        .expect("output heading rendered");
    // Top-left corner of a text in the left pane.
    let left_pos = |label: &str| {
        texts(&|text| text == label)
            .into_iter()
            .find(|(pos, center)| center.x < 720.0 && pos.y < output_heading_y)
            .unwrap_or_else(|| panic!("left pane row not rendered: {label}"))
            .0
    };
    // Rows: top, then four conflicts each followed by one context row, then end.
    let labels = [
        "top", "a0", "mid0", "a1", "mid1", "a2", "mid2", "a3", "mid3", "end",
    ];
    let positions: Vec<egui::Pos2> = labels.iter().map(|label| left_pos(label)).collect();
    let pitches: Vec<f32> = positions
        .windows(2)
        .map(|pair| pair[1].y - pair[0].y)
        .collect();
    // A conflict's first line has its block's row above it; the context lines after it do
    // not. Text is positioned on whole pixels, so allow rounding; a row gap would add ~3px
    // per row.
    for (index, pitch) in pitches.iter().enumerate() {
        let rows = if index % 2 == 0 { 2.0 } else { 1.0 };
        let expected = if index == pitches.len() - 1 {
            row_height
        } else {
            rows * row_height
        };
        assert!(
            (pitch - expected).abs() < 0.75 * rows,
            "pane rows must be stacked without gaps: pitches={pitches:?}, row height={row_height}"
        );
    }

    // A block checkbox must not push its row's text sideways.
    let top_x = positions[0].x;
    for (label, position) in labels.iter().zip(&positions) {
        assert!(
            (position.x - top_x).abs() < 0.5,
            "text in {label} must start in the same column: x={} expected {top_x}",
            position.x
        );
    }
}

/// The gaps of the shorter side are rows too: without their full height the lines below them
/// slide up, out of line with the other pane, and the bands of the gaps pile up on each other.
#[test]
fn the_empty_rows_of_the_shorter_side_keep_the_row_height() {
    let longer: String = (0..8).map(|index| format!("a{index}\n")).collect();
    let text = format!("top\n<<<<<<< ours\n{longer}=======\nb0\n>>>>>>> theirs\nafter\n");
    let mut state = ConflictEditorState::new("file.txt".into(), versions(&text));
    let ctx = egui::Context::default();
    let mut output = None;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(1440.0, 900.0),
            )),
            ..Default::default()
        };
        let mut rendered = ctx.run_ui(input, |ui| {
            render_conflict_merge(ui, &mut state);
        });
        rendered.textures_delta.clear();
        output = Some(rendered);
    }
    let output = output.expect("rendered at least once");
    let lines: Vec<egui::Pos2> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == "after" => Some(shape.pos),
            _ => None,
        })
        .collect();
    // The output below the panes has the line too, further down.
    let highest = |pane: &dyn Fn(&egui::Pos2) -> bool| {
        lines
            .iter()
            .filter(|pos| pane(pos))
            .map(|pos| pos.y)
            .fold(f32::INFINITY, f32::min)
    };
    let left = highest(&|pos| pos.x < 720.0);
    let right = highest(&|pos| pos.x >= 720.0);
    assert!(
        left.is_finite() && right.is_finite(),
        "both panes show the line: {lines:?}"
    );
    assert!(
        (left - right).abs() < 0.5,
        "a line both panes have must sit at one height: A at {left}, B at {right}"
    );
}

#[test]
fn output_marks_origin_and_reports_conflict_rows() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions("a\n<<<<<<< ours\nleft\n=======\nright\n>>>>>>> theirs\nz\n"),
    );
    let (rows, ranges) = output_rows(&state);
    assert_eq!(rows[1].origin, Origin::Unresolved(0));
    assert_eq!(ranges, vec![1..6]);

    only(&mut state, 0, Side::Incoming);
    let (rows, ranges) = output_rows(&state);
    assert_eq!(
        rows.iter().map(|row| row.origin).collect::<Vec<_>>(),
        vec![Origin::Common, Origin::Side(Side::Incoming), Origin::Common]
    );
    assert_eq!(ranges, vec![1..2]);
}

/// *Reset Output* puts back the picks made when the file was opened
/// (`ctrlgit.conflicts.autoResolve`), not an empty Output, and drops what was picked and typed
/// since (decision of Matteo of 14/12/2026).
#[test]
#[allow(non_snake_case)]
fn conflict_resolve__reset_output_keeps_the_picks_made_when_opened() {
    let mut editor = ConflictEditorState::new(
        "file.txt".into(),
        versions(concat!(
            "<<<<<<< ours\nkept\n||||||| base\nkept\n=======\ntheirs only\n>>>>>>> theirs\n",
            "<<<<<<< ours\nmine\n||||||| base\nbase\n=======\nyours\n>>>>>>> theirs\n",
        )),
    );
    assert!(
        !editor.can_reset_output(),
        "nothing to put back when opened"
    );
    assert_eq!(editor.auto_resolve_trivial(), 1);
    assert!(
        !editor.can_reset_output(),
        "the picks made on opening are how it was opened"
    );
    let opened = editor.proposal.clone();

    only(&mut editor, 1, Side::Current);
    editor.clear_conflict(0);
    editor.proposal.push_str("typed\n");
    assert!(editor.can_reset_output());

    editor.reset_output();
    assert_eq!(editor.proposal, opened);
    assert!(editor.is_resolved(0) && !editor.is_resolved(1));
    assert_eq!(editor.choices[0], vec![line(Side::Incoming, 0)]);
    assert!(
        editor.fresh_output,
        "the Output's text and undo history start again"
    );
    assert!(!editor.can_reset_output());
}
