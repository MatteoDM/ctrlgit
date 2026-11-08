//! The AI's answers in the output.

use super::*;

#[test]
fn the_ai_gets_only_the_conflicts_still_open_with_the_lines_around_them() {
    let mut state = two_conflicts();
    let request = state.ai_request().expect("two conflicts are open");
    assert_eq!(
        request
            .conflicts
            .iter()
            .map(|conflict| conflict.number)
            .collect::<Vec<_>>(),
        [1, 2]
    );
    let first = &request.conflicts[0];
    assert_eq!(
        first.before, "line 3\nline 4\nline 5\nline 6\nline 7\n",
        "the last lines before it"
    );
    assert_eq!(
        (first.current.as_str(), first.incoming.as_str()),
        ("ours 1\n", "theirs 1\n")
    );
    assert_eq!(first.after, "middle\n");
    assert_eq!(request.conflicts[1].before, "middle\n");

    only(&mut state, 0, Side::Current);
    let request = state.ai_request().expect("one is open");
    assert_eq!(
        request
            .conflicts
            .iter()
            .map(|conflict| conflict.number)
            .collect::<Vec<_>>(),
        [2],
        "a picked one stays private"
    );
    only(&mut state, 1, Side::Current);
    assert_eq!(state.ai_request(), None, "nothing to send");
}

#[test]
fn answers_go_in_the_output_as_text_typed_by_hand_and_reset_takes_them_out() {
    let mut state = two_conflicts();
    state.refresh_layout();
    only(&mut state, 0, Side::Current);
    state.clear_conflict(0);
    let before = state.proposal.clone();
    let _ = state.ai_asked(1, 2);
    assert!(state.ai_running());
    let placed = state
        .apply_ai(vec![answer(2, Some("merged 2\n")), answer(1, None)])
        .expect("applied");
    assert!(!state.ai_running());

    assert_eq!(placed, 1, "the conflict left to the user stays open");
    assert!(
        state.proposal.contains("middle\nmerged 2\nend\n"),
        "{}",
        state.proposal
    );
    assert!(
        state.proposal.contains("<<<<<<< A\nours 1\n"),
        "{}",
        state.proposal
    );
    state.refresh_layout();
    assert!(state.has_manual_edits());
    assert!(state.is_locked(1), "as if typed: its lines are locked");
    assert!(state.is_resolved(1));
    assert!(!state.is_resolved(0));
    assert!(!state.can_save(), "the other one still waits");
    assert!(state.ai_request().is_some_and(
        |request| request.conflicts.len() == 1 && request.conflicts[0].number == 1
    ));

    only(&mut state, 0, Side::Incoming);
    assert!(
        state.proposal.contains("merged 2\n"),
        "a pick elsewhere leaves it"
    );
    assert!(state.can_save());

    state.reset_ai();
    assert!(
        state.proposal.contains("<<<<<<< A\nours 2\n"),
        "{}",
        state.proposal
    );
    assert!(state.is_picked(0), "the pick is the user's, not the AI's");
    assert!(state.proposal.contains("theirs 1\n"), "{}", state.proposal);
    assert!(!state.has_manual_edits());
    assert!(state.ai.notes.is_empty());

    state.clear_conflict(0);
    assert_eq!(state.proposal, before, "nothing of the AI is left");
}

#[test]
fn a_second_request_keeps_the_answers_of_the_first() {
    let mut state = two_conflicts();
    state.refresh_layout();
    let before = state.proposal.clone();
    let _ = state.ai_asked(1, 2);
    assert_eq!(
        state.apply_ai(vec![answer(1, Some("merged 1\n")), answer(2, None)]),
        Ok(1)
    );
    state.refresh_layout();
    assert_eq!(
        state.ai_request().map(|request| request.conflicts.len()),
        Some(1)
    );

    let _ = state.ai_asked(2, 2);
    assert_eq!(
        state.apply_ai(vec![answer(2, None)]),
        Ok(0),
        "it left that one to the user again"
    );
    assert_eq!(
        state
            .ai
            .notes
            .iter()
            .map(|note| note.answer.number)
            .collect::<Vec<_>>(),
        [1, 2]
    );

    let _ = state.ai_asked(3, 2);
    assert_eq!(state.apply_ai(vec![answer(2, Some("merged 2\n"))]), Ok(1));
    assert!(
        state.proposal.contains("merged 1\n") && state.proposal.contains("merged 2\n"),
        "{}",
        state.proposal
    );

    state.reset_ai();
    assert_eq!(
        state.proposal, before,
        "Reset takes out the answers of both requests"
    );
    assert!(!state.has_manual_edits());
}

#[test]
fn each_answer_can_be_discarded_on_its_own() {
    let mut state = two_conflicts();
    state.refresh_layout();
    let before = state.proposal.clone();
    let _ = state.ai_asked(1, 2);
    state
        .apply_ai(vec![answer(1, Some("merged 1\nmore\n")), low(2, "guess\n")])
        .expect("applied");
    state.refresh_layout();

    state.discard_ai(1);
    state.refresh_layout();
    assert!(
        state.proposal.contains("merged 1\nmore\n"),
        "{}",
        state.proposal
    );
    assert!(
        state.proposal.contains("<<<<<<< A\nours 2\n"),
        "{}",
        state.proposal
    );
    assert!(
        !state.is_resolved(1) && !state.is_locked(1),
        "it is a conflict again"
    );
    assert!(state.is_resolved(0), "the other answer stays");

    state.discard_ai(0);
    assert_eq!(state.proposal, before);
}

#[test]
fn an_answer_that_deletes_the_conflict_can_be_discarded() {
    let mut state = two_conflicts();
    state.refresh_layout();
    let before = state.proposal.clone();
    let _ = state.ai_asked(1, 2);
    state.apply_ai(vec![answer(2, Some(""))]).expect("applied");
    state.refresh_layout();
    assert!(
        state.proposal.contains("middle\nend\n"),
        "{}",
        state.proposal
    );
    assert_eq!(state.layout.ai_review, [1]);
    state.discard_ai(1);
    assert_eq!(state.proposal, before);
}

#[test]
fn an_answer_that_repeats_the_lines_around_it_is_still_found() {
    let text = "start\n<<<<<<< a\nours\n=======\ntheirs\n>>>>>>> b\nend\n";
    for answer_text in ["start\nkept\n", "kept\nend\n", "start\nend\n"] {
        let mut state = ConflictEditorState::new("repeats".into(), versions(text));
        state.refresh_layout();
        let before = state.proposal.clone();
        let _ = state.ai_asked(1, 2);
        state.apply_ai(vec![low(1, answer_text)]).expect("applied");
        state.refresh_layout();
        assert_eq!(
            state.ai_low_to_review(),
            1,
            "{answer_text:?} in {:?}",
            state.proposal
        );
        let marked = state
            .layout
            .origins
            .iter()
            .filter(|origin| matches!(origin, Origin::Ai(_)))
            .count();
        assert_eq!(marked, 2, "{answer_text:?}");
        state.discard_ai(0);
        assert_eq!(state.proposal, before, "{answer_text:?}");
    }
}

#[test]
fn the_lines_of_an_answer_are_marked_until_it_is_reviewed() {
    let mut state = two_conflicts();
    state.refresh_layout();
    let _ = state.ai_asked(1, 2);
    state
        .apply_ai(vec![
            low(1, "guess 1\n"),
            answer(2, Some("ours 2 theirs 2\n")),
        ])
        .expect("applied");
    state.refresh_layout();
    let marks = |state: &ConflictEditorState| {
        state
            .layout
            .origins
            .iter()
            .filter(|origin| matches!(origin, Origin::Ai(_)))
            .count()
    };
    assert_eq!(marks(&state), 2);
    assert!(
        state
            .layout
            .origins
            .contains(&Origin::Ai(AiConfidence::Low))
    );
    assert_eq!(state.ai_low_to_review(), 1);
    assert!(
        state.can_save(),
        "only a warning: saving stays the user's call"
    );

    state.next_ai_review();
    assert_eq!(state.active_conflict, 1, "after the conflict in view");
    state.next_ai_review();
    assert_eq!(state.active_conflict, 0, "and round again");

    assert!(!state.layout.typed, "the AI's lines are not typed by hand");
    state.accept_ai(0);
    state.refresh_layout();
    assert!(state.layout.typed, "an answer the user keeps is their text");
    assert_eq!(state.ai_low_to_review(), 0);
    assert_eq!(state.layout.ai_review, [1]);
    assert_eq!(marks(&state), 1);

    // Changing an answer is reviewing it.
    state.proposal = state
        .proposal
        .replace("ours 2 theirs 2\n", "ours 2 theirs 2 by hand\n");
    state.refresh_layout();
    assert!(state.layout.ai_review.is_empty());
    assert_eq!(marks(&state), 0);

    state.discard_ai(1);
    assert!(
        state.proposal.contains("<<<<<<< A\nours 2\n"),
        "Discard works on what was changed too"
    );
}

#[test]
fn asking_again_replaces_the_answer_and_keeps_it_when_the_ai_gives_up() {
    let mut state = two_conflicts();
    state.refresh_layout();
    let before = state.proposal.clone();
    let _ = state.ai_asked(1, 2);
    state
        .apply_ai(vec![
            answer(1, Some("first try\n")),
            answer(2, Some("other\n")),
        ])
        .expect("applied");
    state.refresh_layout();

    assert_eq!(
        state.ai_request_again(0),
        None,
        "nothing written, nothing to ask"
    );
    state.ai.hint = "  Keep side B  ".into();
    let request = state.ai_request_again(0).expect("a request");
    assert_eq!(request.hint, "Keep side B");
    assert_eq!(request.conflicts.len(), 1);
    assert_eq!(request.conflicts[0].number, 1);
    assert_eq!(request.conflicts[0].previous, "first try\n");
    assert_eq!(
        request.conflicts[0].current, "ours 1\n",
        "the sides, as for any conflict"
    );

    state.ai_hint_taken();
    assert!(state.ai.hint.is_empty() && state.ai.hint_open.is_none());
    let _ = state.ai_asked(2, 1);
    assert_eq!(state.apply_ai(vec![answer(1, None)]), Ok(0));
    assert!(
        state.proposal.contains("first try\n"),
        "no new answer: the old one stays"
    );
    assert!(
        state
            .ai
            .notes
            .iter()
            .any(|note| note.answer.number == 1 && note.answer.text.is_some())
    );

    state.refresh_layout();
    let _ = state.ai_asked(3, 1);
    assert_eq!(
        state.apply_ai(vec![answer(1, Some("second try\nmore\n"))]),
        Ok(1)
    );
    assert!(!state.proposal.contains("first try"), "{}", state.proposal);
    assert!(
        state.proposal.contains("second try\nmore\nmiddle\n"),
        "{}",
        state.proposal
    );
    assert!(
        state.proposal.contains("other\n"),
        "the other answer is not touched"
    );

    state.reset_ai();
    assert_eq!(
        state.proposal, before,
        "Reset goes back to before the first answer"
    );
}

#[test]
fn a_request_says_how_many_answers_came() {
    let mut state = two_conflicts();
    let (_, answered) = state.ai_asked(1, 2);
    answered.store(1, Ordering::Relaxed);
    let asked = state.ai.asked.as_ref().expect("waiting");
    assert_eq!(
        (asked.answered.load(Ordering::Relaxed), asked.conflicts),
        (1, 2)
    );
}

#[test]
fn the_checks_lower_what_the_ai_says_and_keep_what_it_said() {
    let mut state = two_conflicts();
    state.refresh_layout();
    let _ = state.ai_asked(1, 2);
    state
        .apply_ai(vec![
            answer(1, Some("ours 1 theirs 1\n")),
            answer(2, Some("ours 2 made_up_call(\n")),
        ])
        .expect("applied");
    state.refresh_layout();

    let fine = &state.ai.notes[0];
    assert_eq!(
        (fine.reported, fine.answer.confidence),
        (AiConfidence::High, AiConfidence::High)
    );
    assert!(fine.doubts.is_empty(), "{:?}", fine.doubts);

    let doubted = &state.ai.notes[1];
    assert_eq!(doubted.reported, AiConfidence::High);
    assert_eq!(
        doubted.answer.confidence,
        AiConfidence::Low,
        "made up, and brackets that do not add up: {:?}",
        doubted.doubts
    );
    assert!(
        doubted.doubts.contains(&AiDoubt::LostSide("B")),
        "{:?}",
        doubted.doubts
    );
    assert!(
        matches!(&doubted.doubts[0], AiDoubt::NewWords(words) if words.iter().any(|word| word == "made_up_call")),
        "{:?}",
        doubted.doubts
    );
    assert_eq!(state.ai_low_to_review(), 1, "what saving asks about");
    assert!(
        state
            .layout
            .origins
            .contains(&Origin::Ai(AiConfidence::Low))
    );
}

#[test]
fn what_the_user_wrote_to_the_ai_is_not_made_up() {
    let mut state = two_conflicts();
    state.refresh_layout();
    state.ai.hint = "use the_new_name please".into();
    state.ai_hint_taken();
    let _ = state.ai_asked(1, 2);
    state
        .apply_ai(vec![answer(1, Some("ours 1 theirs 1 the_new_name\n"))])
        .expect("applied");
    assert!(
        state.ai.notes[0].doubts.is_empty(),
        "{:?}",
        state.ai.notes[0].doubts
    );
}

#[test]
fn a_json_file_the_ai_broke_is_told_once_before_saving() {
    let text = "{\n<<<<<<< a\n  \"a\": 1\n=======\n  \"a\": 2\n>>>>>>> b\n}\n";
    let mut parts = versions(text);
    parts.current = Some("{\n  \"a\": 1\n}\n".into());
    parts.incoming = Some("{\n  \"a\": 2\n}\n".into());
    let mut state = ConflictEditorState::new("package.json".into(), parts);
    state.refresh_layout();
    assert_eq!(state.ai_file_doubt(), None, "nothing of the AI's yet");
    let _ = state.ai_asked(1, 1);
    state
        .apply_ai(vec![answer(1, Some("  \"a\": 1,\n  \"a\": 2,\n"))])
        .expect("applied");
    state.refresh_layout();
    assert!(
        state
            .ai_file_doubt()
            .is_some_and(|doubt| doubt.contains("valid JSON"))
    );
    state.accept_all_ai();
    assert_eq!(state.ai_file_doubt(), None, "the user read it and saves");
    state.discard_ai(0);
    assert_eq!(state.ai_file_doubt(), None, "no answer left");
}

#[test]
fn a_request_can_be_cancelled_and_stops_when_its_file_closes() {
    let mut state = two_conflicts();
    state.refresh_layout();
    let (cancel, _) = state.ai_asked(1, 2);
    assert!(!cancel.load(Ordering::Relaxed));
    assert!(state.ai_waits_for(1) && !state.ai_waits_for(2));
    assert!(state.ai_cancel());
    assert!(cancel.load(Ordering::Relaxed));
    assert!(!state.ai_running() && !state.ai_cancel());

    let (cancel, _) = state.ai_asked(2, 2);
    let copy = state.clone();
    drop(state);
    assert!(
        !cancel.load(Ordering::Relaxed),
        "a copy of the state still wants it"
    );
    drop(copy);
    assert!(
        cancel.load(Ordering::Relaxed),
        "closing the file stops the request"
    );
}

#[test]
fn a_file_written_by_a_tool_is_not_for_the_ai() {
    let text = "<<<<<<< a\nours\n=======\ntheirs\n>>>>>>> b\n";
    assert!(
        ConflictEditorState::new("Cargo.lock".into(), versions(text))
            .ai_refusal()
            .is_some()
    );
    assert!(
        ConflictEditorState::new("src/main.rs".into(), versions(text))
            .ai_refusal()
            .is_none()
    );
    let marked = format!("// @generated\n{text}");
    assert!(
        ConflictEditorState::new("src/api.rs".into(), versions(&marked))
            .ai_refusal()
            .is_some()
    );
}

#[test]
fn an_answer_to_an_output_that_changed_is_left_out() {
    let mut state = two_conflicts();
    state.refresh_layout();
    let _ = state.ai_asked(1, 2);
    state.proposal.push_str("typed meanwhile\n");
    let typed = state.proposal.clone();
    let error = state
        .apply_ai(vec![answer(1, Some("merged\n"))])
        .expect_err("the text moved on");
    assert!(error.contains("left out"), "{error}");
    assert_eq!(state.proposal, typed, "what was typed stays");
    assert!(!state.ai_running());
}

#[test]
fn answers_take_the_line_endings_of_the_conflict() {
    let text = "a\r\n<<<<<<< x\r\nours\r\n=======\r\ntheirs\r\n>>>>>>> y\r\nb\r\n";
    let mut state = ConflictEditorState::new("crlf".into(), versions(text));
    state.refresh_layout();
    let _ = state.ai_asked(1, 2);
    state
        .apply_ai(vec![answer(1, Some("one\ntwo"))])
        .expect("applied");
    assert!(
        state.proposal.contains("one\r\ntwo\r\n"),
        "{:?}",
        state.proposal
    );
}
