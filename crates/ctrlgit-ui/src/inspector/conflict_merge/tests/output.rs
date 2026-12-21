//! The output: where its lines come from, typing in it, and drawing every pick.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

use super::*;

#[test]
fn an_unresolved_conflict_keeps_both_sides_between_markers() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions("a\n<<<<<<< ours\nleft\n=======\nright\n>>>>>>> theirs\nz\n"),
    );
    assert_eq!(
        state.proposal,
        "a\n<<<<<<< A\nleft\n=======\nright\n>>>>>>> B\nz\n"
    );
    assert!(!state.has_manual_edits());
    assert_eq!(output_layout(&state).unresolved, vec![(1, 0)]);
    state.toggle_line(0, line(Side::Current, 0));
    assert_eq!(state.proposal, "a\nleft\nz\n");
    state.toggle_line(0, line(Side::Current, 0));
    assert_eq!(
        state.proposal,
        "a\n<<<<<<< A\nleft\n=======\nright\n>>>>>>> B\nz\n"
    );
}

#[test]
fn hand_edits_keep_the_origin_of_untouched_lines() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions(
            "a\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\nb\n<<<<<<< ours\nz\n=======\nw\n>>>>>>> theirs\nc\n",
        ),
    );
    only(&mut state, 0, Side::Current);
    let layout = output_layout(&state);
    let unresolved = Origin::Unresolved(1);
    assert_eq!(
        layout.origins,
        vec![
            Origin::Common,
            Origin::Side(Side::Current),
            Origin::Common,
            unresolved,
            unresolved,
            unresolved,
            unresolved,
            unresolved,
            Origin::Common,
        ]
    );
    assert_eq!(layout.unresolved, vec![(3, 1)]);
    assert_eq!(layout.conflict_lines, vec![1..2, 3..8]);

    // Typing two lines in place of "x": only they become hand-written, the other lines keep
    // their origin and the unresolved conflict moves down by one line.
    state.proposal = state.proposal.replacen("x\n", "x1\nx2\n", 1);
    assert!(state.has_manual_edits());
    let layout = output_layout(&state);
    assert_eq!(
        &layout.origins[..4],
        &[
            Origin::Common,
            Origin::Manual,
            Origin::Manual,
            Origin::Common
        ]
    );
    assert_eq!(layout.unresolved, vec![(4, 1)]);
    assert_eq!(layout.edited, vec![true, false]);
    assert!(!state.can_save(), "the second conflict is still unresolved");
}

/// Typing in one conflict used to pause the A/B selections of every other one, and made the
/// output savable with every conflict not picked yet left out of the file.
#[test]
fn typing_in_one_conflict_leaves_the_others_pickable_and_unsaved() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions(concat!(
            "a\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\n",
            "b\n<<<<<<< ours\nz\n=======\nw\n>>>>>>> theirs\n",
            "c\n<<<<<<< ours\nm\n=======\nn\n>>>>>>> theirs\nd\n",
        )),
    );
    state.toggle_line(0, line(Side::Current, 0));
    // A stray line typed right after the first conflict's pick is outside every conflict.
    state.proposal = state.proposal.replacen("x\n", "x\njjjj\n", 1);
    assert!(state.has_manual_edits());
    assert!(!state.can_save(), "two conflicts are still unresolved");
    assert_eq!(state.resolved_count(), 1);
    assert!((0..3).all(|conflict| !state.is_locked(conflict)));

    // The second conflict is still pickable, and the typed line stays.
    state.toggle_line(1, line(Side::Incoming, 0));
    assert!(
        state
            .proposal
            .starts_with("a\nx\njjjj\nb\nw\nc\n<<<<<<< A\n"),
        "{:?}",
        state.proposal
    );
    assert!(!state.can_save());
    only(&mut state, 2, Side::Current);
    assert_eq!(state.proposal, "a\nx\njjjj\nb\nw\nc\nm\nd\n");
    assert!(state.can_save());

    // Changing a picked line locks that conflict: picks there are ignored, the tick in a
    // pane's title skips it and the others still follow.
    state.proposal = state.proposal.replacen("x\n", "x edited\n", 1);
    assert!(state.is_locked(0) && !state.is_locked(1) && !state.is_locked(2));
    state.toggle_line(0, line(Side::Incoming, 0));
    assert_eq!(state.choices[0], vec![line(Side::Current, 0)]);
    state.toggle_side(Side::Incoming);
    assert_eq!(state.proposal, "a\nx edited\njjjj\nb\nw\nc\nm\nn\nd\n");
    assert_eq!(
        state.taken_everywhere(Side::Incoming, &[true, false, false]),
        Taken::All
    );
    assert!(state.is_locked(0) && state.can_save());

    // Discarding the edits unlocks it.
    state.rebuild_proposal();
    assert!(!state.has_manual_edits() && !state.is_locked(0));
}

#[test]
fn a_conflict_typed_by_hand_is_resolved_once_its_markers_are_gone() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions(
            "a\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\nb\n<<<<<<< ours\nz\n=======\nw\n>>>>>>> theirs\nc\n",
        ),
    );
    only(&mut state, 1, Side::Current);
    // Writing inside the markers is not a resolution yet.
    state.proposal = state.proposal.replacen("x\n", "x\nmerged\n", 1);
    assert!(state.is_locked(0));
    assert!(!state.is_resolved(0) && !state.can_save());
    // Removing them is.
    state.proposal = "a\nx\nmerged\ny\nb\nz\nc\n".into();
    assert!(state.is_resolved(0) && state.can_save());
    let layout = output_layout(&state);
    assert_eq!(layout.conflict_lines[0], 1..4);
    assert!(layout.unresolved.is_empty());

    // Deleting a conflict's lines entirely resolves it with nothing.
    state.proposal = "a\nb\nz\nc\n".into();
    assert!(state.is_resolved(0) && state.can_save());

    // Editing only the line next to an unresolved conflict does not resolve it.
    state.rebuild_proposal();
    state.proposal = state.proposal.replacen("a\n", "A\n", 1);
    assert!(!state.is_locked(0) && !state.is_resolved(0) && !state.can_save());
}

#[test]
fn the_cached_layout_and_picks_follow_selections_and_typing() {
    let mut state = ConflictEditorState::new(
        "file.txt".to_string(),
        versions(
            "a
<<<<<<< ours
x
=======
y
>>>>>>> theirs
b
<<<<<<< ours
m
=======
n
>>>>>>> theirs
",
        ),
    );
    state.refresh_layout();
    assert_eq!(state.layout, output_layout(&state));
    only(&mut state, 0, Side::Incoming);
    state.refresh_layout();
    assert_eq!(state.layout, output_layout(&state));
    assert!(state.is_selected(0, line(Side::Incoming, 0)));
    assert!(
        !state.is_selected(0, line(Side::Current, 0))
            && !state.is_selected(1, line(Side::Incoming, 0))
    );
    assert_eq!(state.taken(0, Side::Incoming), Taken::All);
    assert_eq!(
        state.taken_everywhere(Side::Incoming, &[false, false]),
        Taken::Partly
    );

    state.clear_conflict(0);
    state.toggle_side(Side::Current);
    let mut one_by_one = state.clone();
    for conflict in 0..2 {
        only(&mut one_by_one, conflict, Side::Current);
    }
    assert_eq!(state.proposal, one_by_one.proposal);
    assert_eq!(
        state.taken_everywhere(Side::Current, &[false, false]),
        Taken::All
    );

    // Typing changes the text without going through the selections.
    state.proposal.push_str(
        "typed
",
    );
    state.refresh_layout();
    assert_eq!(state.layout, output_layout(&state));
    assert_eq!(state.layout.origins.last(), Some(&Origin::Manual));
}

#[test]
fn the_side_tick_and_clear_update_every_conflict() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions(
            "<<<<<<< ours\none\n=======\nuno\n>>>>>>> theirs\nmid\n<<<<<<< ours\ntwo\n=======\ndos\n>>>>>>> theirs\n",
        ),
    );
    state.toggle_side(Side::Current);
    assert_eq!(state.proposal, "one\nmid\ntwo\n");
    assert!((0..2).all(|conflict| state.is_picked(conflict)));
    assert_eq!(
        state.taken_everywhere(Side::Current, &[false, false]),
        Taken::All
    );

    state.clear_conflict(0);
    state.clear_conflict(1);
    assert_eq!(
        state.proposal,
        "<<<<<<< A\none\n=======\nuno\n>>>>>>> B\nmid\n<<<<<<< A\ntwo\n=======\ndos\n>>>>>>> B\n"
    );
    assert!(state.completed.iter().all(|done| !*done));
}

#[test]
fn synthesizes_conflict_when_one_side_deleted_the_file() {
    let versions = ConflictVersions {
        base: Some("base\n".into()),
        current: None,
        incoming: Some("theirs\n".into()),
        working: None,
        working_error: None,
        whole_conflicts: None,
        symbolic_link: false,
        marker_size: 7,
        stages: Default::default(),
    };
    let mut state = ConflictEditorState::new("file.txt".into(), versions);

    assert!(state.synthetic_conflict);
    assert_eq!(state.conflict_count(), 1);
    assert!(state.choices[0].is_empty());
    assert_eq!(
        state.side_lines(0, Side::Incoming),
        &["theirs\n".to_string()]
    );
    assert!(state.side_lines(0, Side::Current).is_empty());
    only(&mut state, 0, Side::Current);
    assert_eq!(state.delete_on_resolution, Some(true));
    assert!(state.completed[0]);
}

/// A file deleted on one side, edited on the other (modify/delete): picking the empty
/// side leaves an output with no line at all, which drew without panicking.
#[test]
fn picking_the_empty_side_of_a_whole_file_conflict_draws() {
    let versions = ConflictVersions {
        base: Some("one\n".into()),
        current: Some("one\ntwo\n".into()),
        incoming: None,
        working: Some("one\ntwo\n".into()),
        working_error: None,
        whole_conflicts: None,
        symbolic_link: false,
        marker_size: 7,
        stages: Default::default(),
    };
    let mut state = ConflictEditorState::new("file.txt".into(), versions);
    assert!(state.synthetic_conflict);
    let draw = |state: &mut ConflictEditorState| {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            render_conflict_merge(ui, state);
        });
        output.textures_delta.clear();
    };
    draw(&mut state);

    // A preselected, then B's "(no lines on this side)" added.
    state.toggle_line(0, line(Side::Incoming, 0));
    assert_eq!(state.proposal, "one\ntwo\n");
    draw(&mut state);

    // A's lines taken away: only the empty side is left.
    state.toggle_line(0, line(Side::Current, 0));
    state.toggle_line(0, line(Side::Current, 1));
    assert_eq!(state.proposal, "");
    let layout = output_layout(&state);
    assert_eq!(layout.conflict_lines, vec![0..0]);
    draw(&mut state);

    only(&mut state, 0, Side::Incoming);
    assert_eq!(state.proposal, "");
    assert_eq!(state.delete_on_resolution, Some(false));
    draw(&mut state);

    state.toggle_side(Side::Incoming);
    draw(&mut state);
}

/// Every combination of empty and non-empty sides, with and without the common ancestor
/// and text around the conflict, through every editor action, one at a time and in a row:
/// the editor never panics while laying out or drawing the result.
#[test]
fn every_pick_on_every_small_conflict_draws() {
    let side = |count: usize, name: &str| -> String {
        (0..count).map(|n| format!("{name}{n}\n")).collect()
    };
    let mut files: Vec<ConflictVersions> = Vec::new();
    for (before, after) in [("", ""), ("top\n", ""), ("", "end\n"), ("top\n", "end\n")] {
        for current in 0..3 {
            for incoming in 0..3 {
                for base in [None, Some(0), Some(1)] {
                    let base_text = base.map_or(String::new(), |count| {
                        format!("||||||| base\n{}", side(count, "b"))
                    });
                    files.push(versions(&format!(
                        "{before}<<<<<<< ours\n{}{base_text}=======\n{}>>>>>>> theirs\n{after}",
                        side(current, "c"),
                        side(incoming, "i"),
                    )));
                }
            }
        }
    }
    // Deleted on one side (modify/delete), and added on both sides.
    for (current, incoming) in [
        (None, Some("i0\ni1\n")),
        (Some("c0\n"), None),
        (Some("c0\n"), Some("i0\n")),
    ] {
        files.push(ConflictVersions {
            base: Some("b0\n".into()),
            current: current.map(Into::into),
            incoming: incoming.map(Into::into),
            working: current.map(Into::into),
            working_error: None,
            whole_conflicts: None,
            symbolic_link: false,
            marker_size: 7,
            stages: Default::default(),
        });
    }

    type Action = fn(&mut ConflictEditorState);
    let actions: [Action; 10] = [
        |s| {
            s.toggle_line(
                0,
                LineRef {
                    side: Side::Current,
                    index: 0,
                },
            )
        },
        |s| {
            s.toggle_line(
                0,
                LineRef {
                    side: Side::Current,
                    index: 1,
                },
            )
        },
        |s| {
            s.toggle_line(
                0,
                LineRef {
                    side: Side::Incoming,
                    index: 0,
                },
            )
        },
        |s| {
            s.toggle_line(
                0,
                LineRef {
                    side: Side::Incoming,
                    index: 1,
                },
            )
        },
        |s| only(s, 0, Side::Current),
        |s| only(s, 0, Side::Incoming),
        |s| s.toggle_side(Side::Incoming),
        |s| s.clear_conflict(0),
        |s| {
            s.auto_resolve_trivial();
        },
        |s| s.proposal.clear(),
    ];
    let ctx = egui::Context::default();
    let check = |state: &mut ConflictEditorState| {
        let _ = output_layout(state);
        let _ = state.can_save();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            render_conflict_merge(ui, state);
        });
        output.textures_delta.clear();
    };
    for versions in files {
        let fresh = ConflictEditorState::new("file.txt".into(), versions);
        let mut in_a_row = fresh.clone();
        check(&mut in_a_row.clone());
        for action in actions {
            let mut alone = fresh.clone();
            action(&mut alone);
            check(&mut alone);
            action(&mut in_a_row);
            check(&mut in_a_row);
        }
    }
}

#[test]
fn focus_follows_the_active_conflict() {
    let mut state = ConflictEditorState::new(
        "file.txt".into(),
        versions(
            "a\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\nb\n<<<<<<< ours\nz\n=======\nw\n>>>>>>> theirs\nc\n",
        ),
    );
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        render_conflict_merge(ui, &mut state);
    });
    output.textures_delta.clear();
    assert_eq!(state.last_scrolled_conflict, Some(0));

    state.active_conflict = 1;
    let mut output = ctx.run_ui(Default::default(), |ui| {
        render_conflict_merge(ui, &mut state);
    });
    output.textures_delta.clear();
    assert_eq!(state.last_scrolled_conflict, Some(1));
    assert!(state.pending_pane_y.is_none());
    assert!(
        state
            .pending_output_lines
            .is_some_and(|(first, count, _)| (first, count) == (7, 5)),
        "the output keeps centring the second conflict for a few frames"
    );
}

#[test]
fn renders_binary_conflict_without_text_markers() {
    let versions = ConflictVersions {
        base: None,
        current: None,
        incoming: None,
        working: None,
        working_error: Some("Binary file".into()),
        whole_conflicts: None,
        symbolic_link: false,
        marker_size: 7,
        stages: Default::default(),
    };
    let mut state = ConflictEditorState::new("image.png".into(), versions);
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        assert!(render_conflict_merge(ui, &mut state).is_none());
    });
    output.textures_delta.clear();
}

/// With every conflict resolved, a frame compared the whole output once per conflict to know
/// whether one was still open: 5.6 ms a frame on a 20 000-line file with 500 conflicts.
#[test]
fn a_frame_compares_the_whole_output_a_few_times_however_many_conflicts_are_resolved() {
    let mut state = ConflictEditorState::new(
        "many.txt".into(),
        versions(&long_conflict_file("many", 0, 300)),
    );
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut checks_of_a_frame = |state: &mut ConflictEditorState| {
        draw_frame(&ctx, state, &mut time, Vec::new());
        let before = WHOLE_TEXT_CHECKS.with(std::cell::Cell::get);
        draw_frame(&ctx, state, &mut time, Vec::new());
        WHOLE_TEXT_CHECKS.with(std::cell::Cell::get) - before
    };
    let open = checks_of_a_frame(&mut state);
    state.toggle_side(Side::Incoming);
    assert_eq!(state.resolved_count(), 300);
    let resolved = checks_of_a_frame(&mut state);
    assert!(open < 20, "{open} checks with the conflicts open");
    assert!(resolved < 20, "{resolved} checks with all of them resolved");
}

/// The texts one frame of the merge tool draws for `state`.
fn texts_drawn(state: &mut ConflictEditorState) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut texts = Vec::new();
    for _ in 0..2 {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render_conflict_merge(ui, state);
        });
        output.textures_delta.clear();
        texts = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                _ => None,
            })
            .collect();
    }
    texts
}

/// A file one side added and the other does not have, with no base (git's `AU`, as a rename to
/// two names leaves it): "added on one side only", *Keep the file* and *Delete the file*, never
/// "deleted" nor "changed" (review before 0.32.0, minor 2).
#[test]
fn conflict_use_side__a_file_added_on_one_side_says_so_with_keep_the_file() {
    for (current, incoming) in [(Some("ours\n"), None), (None, Some("theirs\n"))] {
        let mut state = ConflictEditorState::new(
            "b.txt".into(),
            ConflictVersions {
                base: None,
                current: current.map(Into::into),
                incoming: incoming.map(Into::into),
                working: current.or(incoming).map(Into::into),
                working_error: None,
                whole_conflicts: None,
                symbolic_link: false,
                marker_size: 7,
                stages: Default::default(),
            },
        );
        assert!(state.added_on_one_side());
        assert!(!state.offers_base(), "no base to keep");
        let texts = texts_drawn(&mut state);
        let has = |text: &str| texts.iter().any(|drawn| drawn == text);
        assert!(has("This file was added on one side only"), "{texts:?}");
        assert!(has("(added on one side)") && has("added it") && has("does not have it"));
        assert!(has("Keep the file") && has("Delete the file"), "{texts:?}");
        assert!(
            !texts
                .iter()
                .any(|text| text.contains("deleted") || text.contains("changed it")),
            "{texts:?}"
        );
    }
}

/// A binary file one side deleted: who deleted it, *Delete the file* and *Keep modified
/// version*, not *Use current/incoming version* that would delete it without saying so (review
/// before 0.32.0, minor 3). Both sides changed, it keeps the side buttons.
#[test]
fn conflict_use_side__a_binary_file_one_side_deleted_says_who_and_offers_delete_the_file() {
    let binary = |current: Option<&str>, incoming: Option<&str>| {
        ConflictEditorState::new(
            "logo.png".into(),
            ConflictVersions {
                base: Some("\u{0}base".into()),
                current: current.map(Into::into),
                incoming: incoming.map(Into::into),
                working: None,
                working_error: Some(
                    "The working file is binary or not UTF-8; use a side or external editor."
                        .into(),
                ),
                whole_conflicts: None,
                symbolic_link: false,
                marker_size: 7,
                stages: Default::default(),
            },
        )
    };
    let mut deleted = binary(None, Some("\u{0}theirs"));
    assert_eq!(deleted.deleted_side(), Some(Side::Current));
    assert!(deleted.offers_sides() && deleted.offers_base());
    let texts = texts_drawn(&mut deleted);
    let has = |text: &str| texts.iter().any(|drawn| drawn == text);
    assert!(
        has("This file was deleted on one side and changed on the other") && has("deleted it"),
        "{texts:?}"
    );
    assert!(has("Delete the file") && has("Keep modified version") && has("Keep base version"));
    assert!(
        !texts
            .iter()
            .any(|text| text.starts_with("Use current version"))
    );

    let mut both = binary(Some("\u{0}ours"), Some("\u{0}theirs"));
    assert_eq!(both.deleted_side(), None);
    let texts = texts_drawn(&mut both);
    assert!(
        texts
            .iter()
            .any(|text| text.starts_with("Use current version")),
        "{texts:?}"
    );
}
