//! Answers of the AI to the conflicts still open: asking, placing them in the output, reviewing,
//! discarding.

use super::*;

impl ConflictEditorState {
    /// The conflicts to send to the AI: the ones nobody resolved or typed in, with the lines
    /// around them. `None` when there is none.
    pub fn ai_request(&self) -> Option<AiConflictRequest> {
        let conflicts: Vec<AiConflict> = (0..self.conflict_count())
            .filter(|conflict| !self.is_resolved(*conflict) && !self.is_locked(*conflict))
            .filter_map(|conflict| self.ai_conflict(conflict))
            .collect();
        (!conflicts.is_empty()).then(|| self.ai_request_of(conflicts))
    }

    /// The same conflict again, with the AI's answer and what the user wants done differently.
    /// What they typed is not sent: only the two sides, as for any conflict, and that answer.
    pub fn ai_request_again(&self, conflict: usize) -> Option<AiConflictRequest> {
        let hint = self.ai.hint.trim();
        if hint.is_empty() {
            return None;
        }
        let mut again = self.ai_conflict(conflict)?;
        let note = self
            .ai
            .notes
            .iter()
            .find(|note| note.answer.number == conflict + 1);
        again.previous = note
            .and_then(|note| note.answer.text.clone())
            .unwrap_or_default();
        let mut request = self.ai_request_of(vec![again]);
        request.hint = hint.to_string();
        Some(request)
    }

    fn ai_request_of(&self, conflicts: Vec<AiConflict>) -> AiConflictRequest {
        AiConflictRequest {
            path: self.path.clone(),
            current_label: self.current_label.clone(),
            incoming_label: self.incoming_label.clone(),
            conflicts,
            instructions: String::new(),
            hint: String::new(),
        }
    }

    /// A conflict as the AI reads it: its sides, and the lines around it.
    fn ai_conflict(&self, conflict: usize) -> Option<AiConflict> {
        const LINES_AROUND: usize = 5;
        let index = *self.conflict_pieces.get(conflict)?;
        let ConflictPiece::Conflict {
            current,
            base,
            incoming,
        } = self.pieces.get(index)?
        else {
            return None;
        };
        let around = |piece: Option<&ConflictPiece>, last: bool| match piece {
            Some(ConflictPiece::Context(text)) => {
                let lines: Vec<&str> = text.split_inclusive('\n').collect();
                let kept = lines.len().min(LINES_AROUND);
                (if last {
                    &lines[lines.len() - kept..]
                } else {
                    &lines[..kept]
                })
                .concat()
            }
            _ => String::new(),
        };
        Some(AiConflict {
            number: conflict + 1,
            before: around(
                index
                    .checked_sub(1)
                    .and_then(|before| self.pieces.get(before)),
                true,
            ),
            current: current.concat(),
            base: base.concat(),
            incoming: incoming.concat(),
            after: around(self.pieces.get(index + 1), false),
            previous: String::new(),
        })
    }

    #[cfg(test)]
    pub fn set_ai_hint_for_test(&mut self, hint: &str) {
        self.ai.hint = hint.to_string();
    }

    /// What the user wrote to ask again is on its way: the box closes.
    pub fn ai_hint_taken(&mut self) {
        self.ai.last_hint = std::mem::take(&mut self.ai.hint);
        self.ai.hint_open = None;
    }

    /// Why this file is not for an AI, if it is not.
    pub fn ai_refusal(&self) -> Option<&str> {
        self.ai_refusal.as_deref()
    }

    /// Request `id` is on its way, for `conflicts` conflicts: an answer counts only for the output
    /// as it is now. The flag it returns goes up when the request is no longer wanted: on Cancel,
    /// or when this file is closed. The counter is for how many have an answer so far.
    pub fn ai_asked(&mut self, id: u64, conflicts: usize) -> (Arc<AtomicBool>, Arc<AtomicUsize>) {
        let cancel = Arc::new(AtomicBool::new(false));
        let answered = Arc::new(AtomicUsize::new(0));
        self.ai.asked = Some(AiAsked {
            id,
            output: self.proposal.clone(),
            cancel: Arc::new(StopOnDrop(cancel.clone())),
            answered: answered.clone(),
            conflicts,
        });
        (cancel, answered)
    }

    /// The AI gave no answer.
    pub fn ai_failed(&mut self) {
        self.ai.asked = None;
    }

    /// The user stopped waiting. Returns whether anybody was waiting.
    pub fn ai_cancel(&mut self) -> bool {
        self.ai.asked.take().is_some()
    }

    pub fn ai_running(&self) -> bool {
        self.ai.asked.is_some()
    }

    /// Whether `id` is the request being waited for: one that was cancelled can still answer.
    pub fn ai_waits_for(&self, id: u64) -> bool {
        self.ai.asked.as_ref().is_some_and(|asked| asked.id == id)
    }

    /// Puts the AI's answers in the output, in place of their conflicts, which from then on
    /// behave as if typed by hand: nothing is saved, and A and B stay locked until the text is
    /// discarded. Answers of an earlier request stay. Returns how many were put there, or why
    /// none was.
    pub fn apply_ai(&mut self, answers: Vec<AiResolution>) -> Result<usize, String> {
        let asked = self.ai.asked.take();
        if asked.map(|asked| asked.output).as_ref() != Some(&self.proposal) {
            return Err(
                "The output changed while the AI was working: its answer was left out.".to_string(),
            );
        }
        // A new answer takes the place of the one it follows; no answer leaves that one there.
        let replaced: Vec<usize> = answers
            .iter()
            .filter(|answer| answer.text.is_some())
            .map(|answer| answer.number)
            .filter(|number| {
                self.ai
                    .notes
                    .iter()
                    .any(|note| note.answer.number == *number && note.answer.text.is_some())
            })
            .collect();
        self.restore_ai(&replaced);
        self.refresh_layout();
        let lines = line_spans(&self.proposal);
        let mut placed: Vec<(Range<usize>, String, usize)> = Vec::new();
        for (index, answer) in answers.iter().enumerate() {
            let Some(text) = &answer.text else { continue };
            let Some(range) = answer
                .number
                .checked_sub(1)
                .and_then(|conflict| self.conflict_bytes(conflict, &lines))
            else {
                continue;
            };
            let block = &self.proposal[range.clone()];
            let lines_end = if block.contains("\r\n") { "\r\n" } else { "\n" };
            let keeps_lines = !text.is_empty();
            let mut text = text
                .replace("\r\n", "\n")
                .trim_end_matches('\n')
                .replace('\n', lines_end);
            // An empty answer takes the conflict out: it does not leave an empty line behind.
            if keeps_lines && block.ends_with('\n') {
                text.push_str(lines_end);
            }
            placed.push((range, text, index));
        }
        placed.sort_by_key(|(range, ..)| std::cmp::Reverse(range.start));
        let count = placed.len();
        let file_words = self.ai_file_words();
        let mut notes: Vec<AiNote> = answers.into_iter().map(AiNote::new).collect();
        for (range, text, index) in placed {
            notes[index].before = self.proposal[range.clone()].to_string();
            self.proposal.replace_range(range, &text);
            notes[index].placed = text;
            let note = &mut notes[index];
            if let Some(conflict) = self.ai_conflict(note.answer.number - 1) {
                note.doubts =
                    ctrlgit_core::ai::check_resolution(&conflict, &note.placed, &file_words);
                note.answer.confidence =
                    ctrlgit_core::ai::checked_confidence(note.reported, &note.doubts);
            }
        }
        notes.retain(|new| {
            new.answer.text.is_some()
                || !self.ai.notes.iter().any(|note| {
                    note.answer.number == new.answer.number && note.answer.text.is_some()
                })
        });
        self.ai.notes.retain(|note| {
            !notes
                .iter()
                .any(|new| new.answer.number == note.answer.number)
        });
        self.ai.notes.extend(notes);
        self.ai.notes.sort_by_key(|note| note.answer.number);
        self.ai_changed();
        Ok(count)
    }

    /// The words of the file, whichever side has them, and of what the user wrote to the AI: an
    /// answer that uses them made nothing up.
    fn ai_file_words(&self) -> HashSet<String> {
        let mut words = HashSet::new();
        let mut add =
            |text: &str| words.extend(ctrlgit_core::ai::checked_words(text).map(String::from));
        for piece in &self.pieces {
            match piece {
                ConflictPiece::Context(text) => add(text),
                ConflictPiece::Conflict {
                    current,
                    base,
                    incoming,
                } => {
                    current
                        .iter()
                        .chain(base)
                        .chain(incoming)
                        .for_each(|line| add(line));
                }
            }
        }
        add(&self.ai.last_hint);
        words
    }

    /// What a format can say against the whole output, when the AI had a hand in it and nobody
    /// said to save anyway. It reads the output, so it runs on a save and not on every frame.
    pub fn ai_file_doubt(&self) -> Option<String> {
        if self.ai.save_anyway || !self.ai.notes.iter().any(|note| note.answer.text.is_some()) {
            return None;
        }
        ctrlgit_core::ai::check_whole_file(
            &self.path,
            &self.proposal,
            self.versions.current.as_deref(),
            self.versions.incoming.as_deref(),
        )
    }

    /// The bytes of the output a conflict takes up, given where its lines start and end.
    fn conflict_bytes(&self, conflict: usize, lines: &[Range<usize>]) -> Option<Range<usize>> {
        let range = self.layout.conflict_lines.get(conflict)?;
        Some(bytes_of_lines(range, lines, self.proposal.len()))
    }

    /// The output and the notes changed: what is drawn from them has to be worked out again.
    fn ai_changed(&mut self) {
        self.selections_version += 1;
        self.fresh_output = true;
        self.ai.save_anyway = false;
    }

    /// Brings back the conflicts of these notes as they were before the AI answered. What was
    /// picked or typed anywhere else stays.
    fn restore_ai(&mut self, numbers: &[usize]) {
        if self.being_written {
            return;
        }
        self.refresh_layout();
        let lines = line_spans(&self.proposal);
        let text_lines = split_lines(Some(&self.proposal));
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        for note in self
            .ai
            .notes
            .iter()
            .filter(|note| numbers.contains(&note.answer.number) && note.answer.text.is_some())
        {
            let Some(range) = self.layout.conflict_lines.get(note.answer.number - 1) else {
                continue;
            };
            let range =
                placed_lines(&text_lines, range, &note.placed).unwrap_or_else(|| range.clone());
            edits.push((
                bytes_of_lines(&range, &lines, self.proposal.len()),
                note.before.clone(),
            ));
        }
        edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
        for (range, before) in edits {
            self.proposal.replace_range(range, &before);
        }
        self.ai
            .notes
            .retain(|note| !numbers.contains(&note.answer.number));
        self.ai_changed();
    }

    /// Takes the AI's answer on this conflict out of the output.
    pub(super) fn discard_ai(&mut self, conflict: usize) {
        self.restore_ai(&[conflict + 1]);
    }

    /// Takes all the AI's answers out of the output.
    pub(super) fn reset_ai(&mut self) {
        let numbers: Vec<usize> = self
            .ai
            .notes
            .iter()
            .map(|note| note.answer.number)
            .collect();
        self.restore_ai(&numbers);
    }

    /// The user looked at this answer and keeps it.
    pub(super) fn accept_ai(&mut self, conflict: usize) {
        if let Some(note) = self
            .ai
            .notes
            .iter_mut()
            .find(|note| note.answer.number == conflict + 1)
        {
            note.accepted = true;
            self.selections_version += 1;
        }
    }

    /// The user keeps all the answers as they are.
    pub fn accept_all_ai(&mut self) {
        self.ai
            .notes
            .iter_mut()
            .for_each(|note| note.accepted = true);
        self.ai.save_anyway = true;
        self.selections_version += 1;
    }

    /// Goes to the next answer nobody reviewed, after the conflict in view.
    pub(super) fn next_ai_review(&mut self) {
        let waiting = self.current_layout().ai_review.clone();
        let next = waiting
            .iter()
            .find(|conflict| **conflict > self.active_conflict)
            .or(waiting.first());
        if let Some(next) = next {
            self.active_conflict = *next;
            self.focus_request = true;
        }
    }

    /// The answers of low confidence the user has not reviewed: saving asks about these.
    pub fn ai_low_to_review(&self) -> usize {
        let layout = self.current_layout();
        self.ai
            .notes
            .iter()
            .filter(|note| {
                note.answer.confidence == AiConfidence::Low
                    && layout.ai_review.contains(&(note.answer.number - 1))
            })
            .count()
    }
}

/// What the AI was asked about this file, and what it answered.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct AiMerge {
    /// The request being waited for.
    pub(super) asked: Option<AiAsked>,
    /// Its answers, by conflict, shown for the conflict they are about.
    pub(super) notes: Vec<AiNote>,
    /// Whether the list of the answers is open.
    list_open: bool,
    /// The conflict whose box to ask again is open, and what is written in it.
    pub(super) hint_open: Option<usize>,
    pub(super) hint: String,
    /// What went with the last request.
    last_hint: String,
    /// The user read what is wrong with the file and saves it all the same.
    save_anyway: bool,
}

/// A request on its way.
#[derive(Debug, Clone)]
pub(super) struct AiAsked {
    id: u64,
    /// The output when it left.
    output: String,
    cancel: Arc<StopOnDrop>,
    /// How many of its conflicts have an answer so far, of how many.
    pub(super) answered: Arc<AtomicUsize>,
    pub(super) conflicts: usize,
}

/// Stops a request when the last one who wants it lets go: closing a file stops its request too.
#[derive(Debug)]
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl PartialEq for AiAsked {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.output == other.output && self.cancel == other.cancel
    }
}

impl PartialEq for StopOnDrop {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// The AI's answer on a conflict, and what it took the place of.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct AiNote {
    pub(super) answer: AiResolution,
    /// The lines of the conflict before the answer, and the answer as it went in the output.
    before: String,
    pub(super) placed: String,
    /// The user looked at it and keeps it.
    pub(super) accepted: bool,
    /// How sure the model said it was, before the checks, and what they found.
    pub(super) reported: AiConfidence,
    pub(super) doubts: Vec<AiDoubt>,
}

impl AiNote {
    fn new(answer: AiResolution) -> Self {
        let reported = answer.confidence;
        Self {
            answer,
            before: String::new(),
            placed: String::new(),
            accepted: false,
            reported,
            doubts: Vec::new(),
        }
    }
}

/// Where each line of `text` starts and ends.
fn line_spans(text: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    text.split_inclusive('\n')
        .map(|line| {
            start += line.len();
            start - line.len()..start
        })
        .collect()
}

/// The bytes of a range of lines, among the `spans` of a text of `length` bytes.
fn bytes_of_lines(range: &Range<usize>, spans: &[Range<usize>], length: usize) -> Range<usize> {
    let start = spans.get(range.start).map_or(length, |span| span.start);
    let end = range
        .end
        .checked_sub(1)
        .filter(|last| *last >= range.start)
        .and_then(|last| spans.get(last))
        .map_or(start, |span| span.end);
    start..end
}

/// Where the text of an answer is among the `lines` of the output, around the conflict's `range`:
/// a line it shares with what comes before or after it can make the conflict look a line off.
/// `None` when it is no longer there as it came.
pub(super) fn placed_lines(
    lines: &[String],
    range: &Range<usize>,
    placed: &str,
) -> Option<Range<usize>> {
    let wanted = split_lines(Some(placed));
    let matches = |start: usize| {
        lines
            .get(start..start + wanted.len())
            .is_some_and(|found| found == wanted)
    };
    let reach = wanted.len() + 1;
    (0..=reach)
        .flat_map(|off| [range.start.checked_add(off), range.start.checked_sub(off)])
        .flatten()
        .find(|start| matches(*start))
        .map(|start| start..start + wanted.len())
}

pub(super) fn ai_color(confidence: AiConfidence) -> Color32 {
    match confidence {
        AiConfidence::High => success(),
        AiConfidence::Medium => purple(),
        AiConfidence::Low => warning(),
    }
}

/// How the AI's answers stand in this file: how many there are, how many wait for a review, the
/// way to the next one and the way to take them all out; the list of them, when it is open.
pub(super) fn render_ai_summary(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    action: &mut Option<ConflictMergeAction>,
) {
    if let Some(asked) = &state.ai.asked {
        let answered = asked.answered.load(Ordering::Relaxed);
        let waiting = if answered == 0 {
            "Waiting for the AI's answer".to_string()
        } else {
            format!(
                "Waiting for the AI's answers: {answered} of {} so far",
                asked.conflicts
            )
        };
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(text_dim(), waiting);
            if ui.small_button("Cancel request").clicked() {
                *action = Some(ConflictMergeAction::CancelAi);
            }
        });
    }
    if state.ai.notes.is_empty() {
        return;
    }
    let waiting = state.current_layout().ai_review.len();
    let low = state.ai_low_to_review();
    let answered = state
        .ai
        .notes
        .iter()
        .filter(|note| note.answer.text.is_some())
        .count();
    let total = state.ai.notes.len();
    let (mut next, mut reset, mut open) = (false, false, state.ai.list_open);
    ui.horizontal_wrapped(|ui| {
        // Opened and closed as the sidebar's sections are: the arrow and the title.
        crate::disclosure::toggle_title(
            ui,
            ui.make_persistent_id("merge-ai-answers-toggle"),
            egui::RichText::new(format!("AI: {answered} of {total} answered")),
            text_primary(),
            &mut open,
            false,
        );
        if waiting == 0 {
            ui.colored_label(text_dim(), "all reviewed");
        } else {
            ui.colored_label(if low > 0 { warning() } else { text_primary() }, format!("{waiting} to review, {low} of low confidence"));
            next = ui.small_button("Next to review").on_hover_text("Go to the next answer you have not looked at").clicked();
        }
        reset = !state.ai_running()
            && ui
                .small_button("Reset")
                .on_hover_text("Take all the AI's answers out of the output. What you picked or typed elsewhere stays")
                .clicked();
    });
    state.ai.list_open = open;
    if open {
        let mut go_to = None;
        egui::ScrollArea::vertical()
            .id_salt("merge-ai-answers")
            .max_height(96.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for note in &state.ai.notes {
                    let what = if note.answer.text.is_some() {
                        note.answer.confidence.label()
                    } else {
                        "Left to you"
                    };
                    let checks = match note.doubts.len() {
                        0 => String::new(),
                        count => format!(" ({count} to check)"),
                    };
                    let line = egui::RichText::new(format!(
                        "Conflict {}: {what}{checks}. {}",
                        note.answer.number, note.answer.summary
                    ))
                    .color(text_dim());
                    if ui
                        .add(
                            egui::Label::new(line)
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .clicked()
                    {
                        go_to = Some(note.answer.number - 1);
                    }
                }
            });
        if let Some(conflict) = go_to {
            state.active_conflict = conflict;
            state.focus_request = true;
        }
    }
    if next {
        state.next_ai_review();
    }
    if reset {
        state.reset_ai();
    }
}

/// The AI's words on the conflict in view: what it did, how sure it is, and what to do with it.
pub(super) fn render_ai_note(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    action: &mut Option<ConflictMergeAction>,
) {
    let conflict = state.active_conflict;
    let Some(note) = state
        .ai
        .notes
        .iter()
        .find(|note| note.answer.number == conflict + 1)
    else {
        return;
    };
    let (what, confidence) = match (&note.answer.text, note.answer.summary.is_empty()) {
        (Some(_), true) => (
            "Resolved by the AI.".to_string(),
            Some(note.answer.confidence),
        ),
        (Some(_), false) => (note.answer.summary.clone(), Some(note.answer.confidence)),
        (None, true) => ("The AI left this conflict to you.".to_string(), None),
        (None, false) => (
            format!("The AI left this conflict to you: {}", note.answer.summary),
            None,
        ),
    };
    let waiting = state.current_layout().ai_review.contains(&conflict);
    let answered = note.answer.text.is_some();
    let running = state.ai.asked.is_some();
    let (mut accept, mut discard, mut again) = (false, false, false);
    ui.horizontal_wrapped(|ui| {
        if let Some(confidence) = confidence {
            let label = if confidence == note.reported {
                confidence.label().to_string()
            } else {
                format!(
                    "{} (the AI said {})",
                    confidence.label(),
                    note.reported.label().to_lowercase()
                )
            };
            ui.colored_label(ai_color(confidence), label);
        }
        ui.label(egui::RichText::new(what).color(text_dim()));
        accept = waiting
            && ui
                .small_button("Accept")
                .on_hover_text("You looked at this answer and keep it")
                .clicked();
        discard = answered
            && ui
                .small_button("Discard")
                .on_hover_text("Bring this conflict back as it was before the AI answered")
                .clicked();
        again = ui
            .add_enabled(!running, egui::Button::new("Ask again…").small())
            .on_hover_text("Tell the AI what to do differently on this conflict")
            .clicked();
    });
    for doubt in &note.doubts {
        ui.colored_label(
            if doubt.lowers_confidence() {
                warning()
            } else {
                text_dim()
            },
            doubt.describe(),
        );
    }
    if accept {
        state.accept_ai(conflict);
    }
    if discard {
        state.discard_ai(conflict);
    }
    if again {
        state.ai.hint_open = if state.ai.hint_open == Some(conflict) {
            None
        } else {
            Some(conflict)
        };
    }
    if state.ai.hint_open != Some(conflict) {
        return;
    }
    let mut send = false;
    ui.horizontal(|ui| {
        let edit = egui::TextEdit::singleline(&mut state.ai.hint)
            .hint_text("What should it do differently?")
            .desired_width((ui.available_width() - 80.0).max(120.0))
            .show(ui);
        let entered =
            edit.response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let written = !state.ai.hint.trim().is_empty() && !running;
        send = ui
            .add_enabled(written, egui::Button::new("Ask").small())
            .clicked()
            || (entered && written);
    });
    if send {
        *action = Some(ConflictMergeAction::AskAiAgain(conflict));
    }
}
