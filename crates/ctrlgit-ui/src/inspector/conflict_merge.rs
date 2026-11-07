use super::code_view::{
    CodeDocument, CodeViewState, FindAction, MarkKind, MatchKey, MatchList, RULER_W, RulerContent,
    RulerMark, RulerView, find_all, find_bar, find_match_bg, find_query_id, overview_ruler,
    reveal_offset,
};
use super::word_completion::{Completion, set_caret, show_completion};
use crate::theme::*;
use ctrlgit_core::ai::{AiConfidence, AiConflict, AiConflictRequest, AiDoubt, AiResolution};
pub use ctrlgit_core::conflict_text::{ConflictPiece, parse_conflict_pieces};
use ctrlgit_core::ops::ConflictVersions;
use ctrlgit_core::text_diff::{LineHunk, line_hunks};
use egui::{Color32, CornerRadius, FontId, Frame, Margin, Stroke, Ui, Vec2, vec2};
use std::borrow::Cow;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// The two sides of a conflict and the lines still to resolve.
fn current_color() -> Color32 {
    info()
}

fn incoming_color() -> Color32 {
    warning()
}

fn unresolved_color() -> Color32 {
    mix(danger(), purple(), 0.4)
}

const ACCENT_BAR_WIDTH: f32 = 3.0;
const LINE_NUMBER_WIDTH: f32 = 46.0;
const SELECT_WIDTH: f32 = 22.0;
const ORIGIN_WIDTH: f32 = 22.0;
const CELL_GAP: f32 = 8.0;
const HEADER_HEIGHT: f32 = 30.0;
const FRAME_MARGIN: i8 = 4;
/// Where the text starts in a pane and in the output.
const PANE_TEXT_LEFT: f32 = ACCENT_BAR_WIDTH + 2.0 + LINE_NUMBER_WIDTH + SELECT_WIDTH + 4.0;
const OUTPUT_TEXT_LEFT: f32 = ORIGIN_WIDTH + LINE_NUMBER_WIDTH + 8.0 + 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Current,
    Incoming,
}

/// One line of a conflict side, addressed by its position inside that side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRef {
    pub side: Side,
    pub index: usize,
}

/// How much of a conflict's side is in the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taken {
    Nothing,
    Partly,
    All,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConflictEditorState {
    pub path: String,
    pub pieces: Vec<ConflictPiece>,
    pub choices: Vec<Vec<LineRef>>,
    pub completed: Vec<bool>,
    pub active_conflict: usize,
    pub last_scrolled_conflict: Option<usize>,
    focus_request: bool,
    pub proposal: String,
    pub generated_proposal: String,
    /// The output as the file was opened (after any automatic picks): anything else is work
    /// the user did and has not saved.
    opened_proposal: String,
    /// The lines of each conflict in `generated_proposal`.
    generated_ranges: Vec<Range<usize>>,
    pub versions: ConflictVersions,
    pub confirm_abort: bool,
    pub synthetic_conflict: bool,
    pub delete_on_resolution: Option<bool>,
    pub current_label: String,
    pub incoming_label: String,
    /// The external merge tool's name, if one is configured or installed.
    pub external_tool: Option<String>,
    /// Set while the external merge tool is open on this file.
    pub external_running: bool,
    /// This file's place among the conflicted ones and how many there are.
    pub file_position: Option<(usize, usize)>,
    pending_pane_y: Option<f32>,
    /// Output lines `(first, count, frames left)` to centre. The request is repeated for a few
    /// frames: on the first one the scroll area does not know the content height yet and would
    /// clamp the scroll to the top.
    pending_output_lines: Option<(usize, usize, u8)>,
    needs_pane_sync: Option<f32>,
    pane_scroll_y: f32,
    needs_pane_sync_x: Option<f32>,
    pane_scroll_x: f32,
    /// The share of the height that goes to the panes, from the settings. The divider changes it
    /// as it is dragged, and `panes_share_dropped` says it is time to save.
    pub panes_share: f32,
    pub panes_share_dropped: bool,
    /// The words offered at the caret of the output.
    completion: Option<Completion>,
    /// What the AI was asked and answered.
    ai: AiMerge,
    /// Why this file is not for an AI at all: it is written by a tool.
    ai_refusal: Option<String>,
    /// How the output follows the panes, and the panes the output.
    output_sync: OutputSync,
    /// The Ctrl+F search.
    find: MergeFind,
    /// Set until the output editor first draws. Every file shares its id, so the cursor and undo
    /// history the previous file left are dropped then; undo would bring back that file's text.
    fresh_output: bool,
    /// What the editor draws, derived once instead of on every frame (a long file has tens of
    /// thousands of lines): the position in `pieces` of each conflict, the rows both panes
    /// share and the length of the longest of their lines.
    conflict_pieces: Vec<usize>,
    rows: Arc<[AlignedRow]>,
    /// Per conflict, its rows in the panes, the row of its ticks included.
    conflict_rows: Vec<Range<usize>>,
    longest_line: usize,
    /// Per conflict, its lines side by side.
    blocks: Vec<Vec<BlockRow>>,
    /// Per conflict and side (A, B), whether each line is picked: `choices` as a lookup.
    chosen: Vec<[Vec<bool>; 2]>,
    /// Per conflict, the one-click resolution its picks amount to.
    combined: Vec<bool>,
    /// Bumped whenever the selections change; with the text it was built from, it tells
    /// whether `layout` is still the output's.
    selections_version: u64,
    layout: OutputLayout,
    layout_key: Option<(u64, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictMergeAction {
    Save,
    OpenExternal,
    Close,
    UseSide(Side),
    /// Keep the version from before either side changed it.
    UseBase,
    /// Ask the AI about the conflicts still open, once the user agrees to send them.
    ResolveWithAi,
    /// Stop waiting for the AI.
    CancelAi,
    /// Ask the AI again about this conflict, with what the user wrote.
    AskAiAgain(usize),
    /// Go to the next conflicted file, or the previous one.
    StepFile(bool),
}

impl ConflictEditorState {
    pub fn new(path: String, versions: ConflictVersions) -> Self {
        let mut pieces = versions
            .whole_conflicts
            .clone()
            .or_else(|| versions.working.as_deref().map(parse_conflict_pieces))
            .unwrap_or_default();
        let has_text_conflict = pieces
            .iter()
            .any(|piece| matches!(piece, ConflictPiece::Conflict { .. }));
        let head: String = match pieces.first() {
            Some(ConflictPiece::Context(text)) => text.split_inclusive('\n').take(5).collect(),
            Some(ConflictPiece::Conflict { current, .. }) => {
                current.iter().take(5).map(String::as_str).collect()
            }
            None => String::new(),
        };
        let ai_refusal = ctrlgit_core::ai::conflict_file_refusal(&path, &head);
        let synthetic_conflict = !has_text_conflict
            && versions.working_error.is_none()
            && (versions.current.is_some() || versions.incoming.is_some());
        if synthetic_conflict {
            pieces = vec![ConflictPiece::Conflict {
                current: split_lines(versions.current.as_deref()),
                base: Vec::new(),
                incoming: split_lines(versions.incoming.as_deref()),
            }];
        }
        let conflict_count = pieces
            .iter()
            .filter(|piece| matches!(piece, ConflictPiece::Conflict { .. }))
            .count();
        let mut choices = vec![Vec::new(); conflict_count];
        if let (true, Some(first)) = (synthetic_conflict, choices.first_mut()) {
            let count = split_lines(versions.current.as_deref()).len();
            *first = (0..count)
                .map(|index| LineRef {
                    side: Side::Current,
                    index,
                })
                .collect();
        }
        let mut state = Self {
            path,
            pieces,
            choices,
            completed: vec![false; conflict_count],
            active_conflict: 0,
            last_scrolled_conflict: None,
            focus_request: false,
            proposal: String::new(),
            generated_proposal: String::new(),
            opened_proposal: String::new(),
            generated_ranges: Vec::new(),
            versions,
            confirm_abort: false,
            synthetic_conflict,
            delete_on_resolution: None,
            current_label: "Current (ours)".to_string(),
            incoming_label: "Incoming (theirs)".to_string(),
            external_tool: None,
            external_running: false,
            file_position: None,
            pending_pane_y: None,
            pending_output_lines: None,
            needs_pane_sync: None,
            pane_scroll_y: 0.0,
            needs_pane_sync_x: None,
            pane_scroll_x: 0.0,
            panes_share: ctrlgit_core::config::default_conflicts_panes_share(),
            panes_share_dropped: false,
            completion: None,
            ai: AiMerge::default(),
            ai_refusal,
            output_sync: OutputSync {
                off_by_stale: true,
                ..OutputSync::default()
            },
            find: MergeFind::default(),
            fresh_output: true,
            conflict_pieces: Vec::new(),
            rows: Arc::from(Vec::new()),
            conflict_rows: Vec::new(),
            longest_line: 0,
            blocks: Vec::new(),
            chosen: Vec::new(),
            combined: Vec::new(),
            selections_version: 0,
            layout: OutputLayout::default(),
            layout_key: None,
        };
        state.conflict_pieces = state
            .pieces
            .iter()
            .enumerate()
            .filter(|(_, piece)| matches!(piece, ConflictPiece::Conflict { .. }))
            .map(|(index, _)| index)
            .collect();
        state.blocks = state
            .pieces
            .iter()
            .filter_map(|piece| match piece {
                ConflictPiece::Conflict {
                    current, incoming, ..
                } => Some(align_block(current, incoming)),
                ConflictPiece::Context(_) => None,
            })
            .collect();
        let rows = aligned_rows(&state);
        state.longest_line = rows
            .iter()
            .flat_map(|row| [row.current.as_ref(), row.incoming.as_ref()])
            .flatten()
            .map(|line| line.text.trim_end().chars().count())
            .max()
            .unwrap_or(0);
        for (index, row) in rows.iter().enumerate() {
            match row.conflict {
                Some(conflict) if conflict < state.conflict_rows.len() => {
                    state.conflict_rows[conflict].end = index + 1
                }
                Some(_) => state.conflict_rows.push(index..index + 1),
                None => {}
            }
        }
        state.rows = Arc::from(rows);
        state.rebuild_proposal();
        state.opened_proposal.clone_from(&state.proposal);
        state
    }

    /// Ctrl+F: the search opens in the zone under the pointer on the next frame.
    pub fn request_find(&mut self) {
        self.find.view.find.request_open();
        self.find.view.find.no_selection = true;
        self.find.opening = true;
    }

    pub fn find_open(&self) -> bool {
        self.find.view.find.open
    }

    /// Whether the text field with the keyboard is the output or the find bar.
    pub fn has_text_focus(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|memory| {
            memory.has_focus(output_text_id())
                || self.find.query_id.is_some_and(|id| memory.has_focus(id))
        })
    }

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
    fn discard_ai(&mut self, conflict: usize) {
        self.restore_ai(&[conflict + 1]);
    }

    /// Takes all the AI's answers out of the output.
    fn reset_ai(&mut self) {
        let numbers: Vec<usize> = self
            .ai
            .notes
            .iter()
            .map(|note| note.answer.number)
            .collect();
        self.restore_ai(&numbers);
    }

    /// The user looked at this answer and keeps it.
    fn accept_ai(&mut self, conflict: usize) {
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
    fn next_ai_review(&mut self) {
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

    /// Closes the list of words offered in the output, and returns whether it was open. egui
    /// takes the keyboard from a text box on Esc: the caret goes back to where it was typing.
    pub fn close_completion(&mut self, ctx: &egui::Context) -> bool {
        let open = self.completion.take().is_some();
        if open {
            ctx.memory_mut(|memory| memory.request_focus(output_text_id()));
        }
        open
    }

    pub fn close_find(&mut self) {
        self.find.view.find.open = false;
    }

    /// Whether the user picked lines or typed since the file was opened, and has not saved:
    /// leaving the editor would lose that work (the file on disk still has its conflict).
    pub fn has_unsaved_work(&self) -> bool {
        self.proposal != self.opened_proposal
    }

    pub fn conflict_count(&self) -> usize {
        self.choices.len()
    }

    /// Moves to the next or previous conflict, wrapping around at either end, and centres it.
    pub fn step_conflict(&mut self, forward: bool) {
        let total = self.conflict_count();
        if total == 0 {
            return;
        }
        let active = self.active_conflict.min(total - 1);
        self.active_conflict = if forward {
            (active + 1) % total
        } else {
            (active + total - 1) % total
        };
        self.focus_request = true;
    }

    /// Whether the output was typed into, rather than built from A/B selections.
    pub fn has_manual_edits(&self) -> bool {
        self.proposal != self.generated_proposal
    }

    /// Whether lines were picked for a conflict (an empty side counts as a pick) or it was marked
    /// as reviewed.
    fn is_picked(&self, conflict: usize) -> bool {
        self.completed.get(conflict).copied().unwrap_or(false)
            || self
                .choices
                .get(conflict)
                .is_some_and(|choices| !choices.is_empty())
    }

    /// The layout of the output as it is now: the cached one, or a fresh one if the text or the
    /// selections changed since it was built.
    fn current_layout(&self) -> Cow<'_, OutputLayout> {
        if self.layout_is_current() {
            Cow::Borrowed(&self.layout)
        } else {
            Cow::Owned(output_layout(self))
        }
    }

    fn layout_is_current(&self) -> bool {
        self.layout_key.as_ref().is_some_and(|(version, text)| {
            *version == self.selections_version && *text == self.proposal
        })
    }

    /// A conflict is resolved once lines were picked for it, or once its lines were edited by
    /// hand and no conflict marker is left in them.
    pub fn is_resolved(&self, conflict: usize) -> bool {
        self.resolved_in(&self.current_layout(), conflict)
    }

    fn resolved_in(&self, layout: &OutputLayout, conflict: usize) -> bool {
        match layout.edited.get(conflict) {
            Some(true) => layout.resolved_by_hand[conflict],
            _ => self.is_picked(conflict),
        }
    }

    pub fn resolved_count(&self) -> usize {
        let layout = self.current_layout();
        (0..self.conflict_count())
            .filter(|conflict| self.resolved_in(&layout, *conflict))
            .count()
    }

    /// Whether text typed in the output changed this conflict's lines. Its A/B selections are
    /// then locked, so they do not overwrite what was typed; the other conflicts stay pickable.
    pub fn is_locked(&self, conflict: usize) -> bool {
        self.current_layout()
            .edited
            .get(conflict)
            .copied()
            .unwrap_or(false)
    }

    /// Saving needs every conflict resolved and no conflict marker typed by hand. An unresolved
    /// conflict keeps its markers in the output, so typing elsewhere never drops its lines from
    /// the saved file.
    pub fn can_save(&self) -> bool {
        self.conflict_count() > 0
            && self.resolved_count() == self.conflict_count()
            && !self.current_layout().typed_markers
    }

    fn conflict_sides(&self, conflict: usize) -> Option<(&[String], &[String])> {
        match self.pieces.get(*self.conflict_pieces.get(conflict)?)? {
            ConflictPiece::Conflict {
                current, incoming, ..
            } => Some((current.as_slice(), incoming.as_slice())),
            ConflictPiece::Context(_) => None,
        }
    }

    fn side_lines(&self, conflict: usize, side: Side) -> &[String] {
        match (self.conflict_sides(conflict), side) {
            (Some((current, _)), Side::Current) => current,
            (Some((_, incoming)), Side::Incoming) => incoming,
            (None, _) => &[],
        }
    }

    fn line_text(&self, conflict: usize, line: LineRef) -> Option<&str> {
        self.side_lines(conflict, line.side)
            .get(line.index)
            .map(String::as_str)
    }

    fn is_selected(&self, conflict: usize, line: LineRef) -> bool {
        self.chosen
            .get(conflict)
            .and_then(|sides| sides[side_slot(line.side)].get(line.index))
            .copied()
            .unwrap_or(false)
    }

    /// How much of `side` is in the output for `conflict`. An empty side counts through its
    /// placeholder row, selectable as index 0.
    fn taken(&self, conflict: usize, side: Side) -> Taken {
        let picked = self
            .chosen
            .get(conflict)
            .map_or(&[][..], |sides| &sides[side_slot(side)]);
        match (
            picked.iter().any(|line| *line),
            picked.iter().all(|line| *line),
        ) {
            (false, _) => Taken::Nothing,
            (true, true) => Taken::All,
            (true, false) => Taken::Partly,
        }
    }

    /// How much of `side` is in the output across the conflicts not `locked`: what the tick in
    /// a pane's title shows.
    fn taken_everywhere(&self, side: Side, locked: &[bool]) -> Taken {
        let (mut any, mut all) = (false, true);
        for conflict in unlocked(self.conflict_count(), locked) {
            let taken = self.taken(conflict, side);
            any |= taken != Taken::Nothing;
            all &= taken == Taken::All;
        }
        match (any, all) {
            (false, _) => Taken::Nothing,
            (true, true) => Taken::All,
            (true, false) => Taken::Partly,
        }
    }

    /// Whether `side` comes first in the output, with both sides in it for `conflict`.
    fn goes_first(&self, conflict: usize, side: Side) -> Option<bool> {
        let choices = self.choices.get(conflict)?;
        let first = choices.first()?.side;
        choices
            .iter()
            .any(|choice| choice.side != first)
            .then_some(first == side)
    }

    /// The lines `conflict` has on both sides alike.
    fn shared_lines(&self, conflict: usize) -> usize {
        self.blocks
            .get(conflict)
            .map_or(0, |rows| rows.iter().filter(|row| row.shared).count())
    }

    /// Whether `side` comes first in every conflict not `locked`, if they all agree.
    fn order_everywhere(&self, side: Side, locked: &[bool]) -> Option<bool> {
        let mut orders =
            unlocked(self.conflict_count(), locked).map(|conflict| self.goes_first(conflict, side));
        let first = orders.next()??;
        orders.all(|order| order == Some(first)).then_some(first)
    }

    /// All of `side` in `conflict`. An empty side counts through its placeholder row.
    fn whole_side(&self, conflict: usize, side: Side) -> Vec<LineRef> {
        let count = self.side_lines(conflict, side).len().max(1);
        (0..count).map(|index| LineRef { side, index }).collect()
    }

    /// A's and B's changes in `conflict`, the lines both sides have only once.
    fn combined_lines(&self, conflict: usize) -> Vec<LineRef> {
        let mut lines = Vec::new();
        let mut incoming_run = Vec::new();
        for row in self.blocks.get(conflict).map_or(&[][..], Vec::as_slice) {
            if row.shared {
                lines.append(&mut incoming_run);
            }
            if let Some(index) = row.current {
                lines.push(LineRef {
                    side: Side::Current,
                    index,
                });
            }
            if let (Some(index), false) = (row.incoming, row.shared) {
                incoming_run.push(LineRef {
                    side: Side::Incoming,
                    index,
                });
            }
        }
        lines.append(&mut incoming_run);
        lines
    }

    /// Resolves `conflict` with [`Self::combined_lines`].
    fn combine(&mut self, conflict: usize) {
        if conflict >= self.conflict_count() || self.is_locked(conflict) {
            return;
        }
        self.choices[conflict] = self.combined_lines(conflict);
        self.completed[conflict] = true;
        self.delete_on_resolution = None;
        self.apply_selections();
    }

    /// Puts all of `side` in the output of `conflict`, after what is there, or takes it out.
    /// Does not rebuild the output, for ticks that change many conflicts at a time.
    fn set_side(&mut self, conflict: usize, side: Side, take: bool) {
        let lines = self.whole_side(conflict, side);
        let choices = &mut self.choices[conflict];
        choices.retain(|choice| choice.side != side);
        if take {
            choices.extend(lines);
        }
        self.completed[conflict] = false;
        self.delete_on_resolution = None;
        // One whole side left of a deleted file decides between keeping it and deleting it.
        let only_side = self.choices[conflict].first().map(|choice| choice.side);
        if let Some(only) = only_side.filter(|only| {
            self.synthetic_conflict
                && self.choices[conflict]
                    .iter()
                    .all(|choice| choice.side == *only)
        }) {
            self.pick_side(conflict, only);
        }
    }

    /// The tick of a whole side of `conflict`: ticking A and then B keeps both, in that order.
    /// Ticked again, the side leaves the output.
    fn toggle_block(&mut self, conflict: usize, side: Side) {
        if conflict >= self.conflict_count() || self.is_locked(conflict) {
            return;
        }
        self.set_side(conflict, side, self.taken(conflict, side) != Taken::All);
        self.apply_selections();
    }

    /// The tick in a pane's title: [`Self::toggle_block`] for every conflict of the file, except
    /// those edited by hand. Conflicts that already have the whole side keep their order.
    fn toggle_side(&mut self, side: Side) {
        let locked = self.current_layout().edited.clone();
        let take = self.taken_everywhere(side, &locked) != Taken::All;
        for conflict in unlocked(self.conflict_count(), &locked) {
            if !take || self.taken(conflict, side) != Taken::All {
                self.set_side(conflict, side, take);
            }
        }
        self.apply_selections();
    }

    /// Resolves `conflict` with `side` alone. Does not rebuild the output.
    fn pick_side(&mut self, active: usize, side: Side) {
        if active >= self.conflict_count() {
            return;
        }
        let count = self.side_lines(active, side).len().max(1);
        self.choices[active] = (0..count).map(|index| LineRef { side, index }).collect();
        self.completed[active] = true;
        self.delete_on_resolution = if self.synthetic_conflict {
            let side_is_missing = match side {
                Side::Current => self.versions.current.is_none(),
                Side::Incoming => self.versions.incoming.is_none(),
            };
            side_is_missing.then_some(side == Side::Current)
        } else {
            None
        };
    }

    fn toggle_line(&mut self, conflict: usize, line: LineRef) {
        if conflict >= self.conflict_count() || self.is_locked(conflict) {
            return;
        }
        let choices = &mut self.choices[conflict];
        if let Some(position) = choices.iter().position(|choice| *choice == line) {
            choices.remove(position);
        } else {
            choices.push(line);
        }
        self.completed[conflict] = false;
        self.delete_on_resolution = None;
        self.apply_selections();
    }

    fn clear_conflict(&mut self, conflict: usize) {
        if conflict >= self.conflict_count() || self.is_locked(conflict) {
            return;
        }
        self.choices[conflict].clear();
        self.completed[conflict] = false;
        self.delete_on_resolution = None;
        self.apply_selections();
    }

    /// Picks a side for every conflict whose answer is not in doubt (the
    /// `ctrlgit.conflicts.autoResolve` setting): both sides made the same change, or, where the
    /// common ancestor is known (diff3 markers), only one side changed it. The picks are only a
    /// proposal, written when the file is saved. Returns how many conflicts were resolved.
    pub fn auto_resolve_trivial(&mut self) -> usize {
        let conflicts = self.pieces.iter().filter_map(|piece| match piece {
            ConflictPiece::Conflict {
                current,
                base,
                incoming,
            } => Some((current, base, incoming)),
            ConflictPiece::Context(_) => None,
        });
        let picks: Vec<(usize, Side)> = conflicts
            .enumerate()
            .filter_map(|(index, (current, base, incoming))| {
                if current == incoming || (!base.is_empty() && incoming == base) {
                    Some((index, Side::Current))
                } else if !base.is_empty() && current == base {
                    Some((index, Side::Incoming))
                } else {
                    None
                }
            })
            .filter(|(index, _)| !self.is_resolved(*index))
            .collect();
        // The same as ticking that side alone, empty sides included.
        for &(index, side) in &picks {
            self.pick_side(index, side);
        }
        if !picks.is_empty() {
            self.apply_selections();
            // Picks made for the user are not work of theirs to lose.
            self.opened_proposal.clone_from(&self.proposal);
        }
        picks.len()
    }

    /// Rebuilds the output from the A/B selections, dropping anything typed by hand.
    pub fn rebuild_proposal(&mut self) {
        self.regenerate();
        self.proposal.clone_from(&self.generated_proposal);
    }

    /// Builds `generated_proposal` from the selections.
    fn regenerate(&mut self) {
        let (rows, ranges) = output_rows(self);
        self.generated_proposal = rows.iter().map(|row| row.text.as_str()).collect();
        self.generated_ranges = ranges;
        self.chosen = (0..self.conflict_count())
            .map(|conflict| {
                let mut sides = [Side::Current, Side::Incoming]
                    .map(|side| vec![false; self.side_lines(conflict, side).len().max(1)]);
                for choice in &self.choices[conflict] {
                    if let Some(picked) = sides[side_slot(choice.side)].get_mut(choice.index) {
                        *picked = true;
                    }
                }
                sides
            })
            .collect();
        self.combined = (0..self.conflict_count())
            .map(|conflict| self.is_combined(conflict))
            .collect();
        self.selections_version += 1;
    }

    /// Whether the picks of `conflict` are what [`Self::combine`] makes of it.
    fn is_combined(&self, conflict: usize) -> bool {
        self.shared_lines(conflict) > 0
            && self
                .choices
                .get(conflict)
                .is_some_and(|choices| *choices == self.combined_lines(conflict))
    }

    /// Brings the output up to date after the selections changed. Text typed by hand stays: the
    /// conflicts it did not touch take their new lines around it.
    fn apply_selections(&mut self) {
        if !self.has_manual_edits() {
            self.rebuild_proposal();
            return;
        }
        let old_ranges = std::mem::take(&mut self.generated_ranges);
        let old_text = std::mem::take(&mut self.generated_proposal);
        let hunks = line_hunks(&old_text, &self.proposal);
        let edited = edited_conflicts(&old_ranges, &hunks);
        self.regenerate();
        let old_lines = split_lines(Some(&old_text));
        let typed = split_lines(Some(&self.proposal));
        let new_lines = split_lines(Some(&self.generated_proposal));
        // Replacements of lines of the old generated output: each typed change, and the new
        // lines of every conflict that changed and was not typed in. None of them overlap.
        let mut edits: Vec<(Range<usize>, &[String])> = hunks
            .iter()
            .map(|hunk| (hunk.before.clone(), &typed[hunk.after.clone()]))
            .collect();
        for (conflict, (old, new)) in old_ranges.iter().zip(&self.generated_ranges).enumerate() {
            if !edited[conflict] && old_lines[old.clone()] != new_lines[new.clone()] {
                edits.push((old.clone(), &new_lines[new.clone()]));
            }
        }
        // Stable, so text typed right where an empty conflict sits stays before its new lines.
        edits.sort_by_key(|(range, _)| (range.start, range.end));
        let mut output = String::with_capacity(self.proposal.len());
        let mut cursor = 0;
        for (range, lines) in edits {
            old_lines[cursor..range.start]
                .iter()
                .for_each(|line| output.push_str(line));
            lines.iter().for_each(|line| output.push_str(line));
            cursor = range.end;
        }
        old_lines[cursor..]
            .iter()
            .for_each(|line| output.push_str(line));
        self.proposal = output;
    }

    /// Brings `layout` up to date with the selections and the output text, which typing changes.
    fn refresh_layout(&mut self) {
        if self.layout_is_current() {
            return;
        }
        self.layout = output_layout(self);
        let mut text = self
            .layout_key
            .take()
            .map(|(_, text)| text)
            .unwrap_or_default();
        text.clone_from(&self.proposal);
        self.layout_key = Some((self.selections_version, text));
    }
}

fn side_slot(side: Side) -> usize {
    match side {
        Side::Current => 0,
        Side::Incoming => 1,
    }
}

fn has_conflict_markers(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("<<<<<<<") || line.starts_with(">>>>>>>") || line == "======="
    })
}

fn split_lines(text: Option<&str>) -> Vec<String> {
    text.unwrap_or_default()
        .split_inclusive('\n')
        .map(str::to_string)
        .collect()
}

/// A displayed line of one side. Each side keeps its real file numbering.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PaneLine {
    text: String,
    number: usize,
    index_in_conflict: usize,
    placeholder: bool,
    /// The other side has this line too, on the same row.
    shared: bool,
}

/// One row shared by both panes. Inside a conflict the shorter side gets empty
/// rows, so the same conflict starts at the same height in A and B.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AlignedRow {
    conflict: Option<usize>,
    /// The row above a conflict's lines, with the tick of the whole side.
    header: bool,
    current: Option<PaneLine>,
    incoming: Option<PaneLine>,
}

/// One row of a conflict: a line of each side, by its position in that side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BlockRow {
    current: Option<usize>,
    incoming: Option<usize>,
    /// Both lines are the same.
    shared: bool,
}

/// The lines of a conflict's two sides, side by side: the lines they have alike on one row, so
/// what differs stands out.
fn align_block(current: &[String], incoming: &[String]) -> Vec<BlockRow> {
    let shared = |a, b| BlockRow {
        current: Some(a),
        incoming: Some(b),
        shared: true,
    };
    let mut rows = Vec::new();
    let (mut a, mut b) = (0, 0);
    for hunk in line_hunks(&current.concat(), &incoming.concat()) {
        while a < hunk.before.start {
            rows.push(shared(a, b));
            a += 1;
            b += 1;
        }
        for offset in 0..hunk.before.len().max(hunk.after.len()) {
            rows.push(BlockRow {
                current: (offset < hunk.before.len()).then(|| hunk.before.start + offset),
                incoming: (offset < hunk.after.len()).then(|| hunk.after.start + offset),
                shared: false,
            });
        }
        a = hunk.before.end;
        b = hunk.after.end;
    }
    while a < current.len() {
        rows.push(shared(a, b));
        a += 1;
        b += 1;
    }
    rows
}

fn aligned_rows(state: &ConflictEditorState) -> Vec<AlignedRow> {
    let mut rows = Vec::new();
    let mut conflict_index = 0;
    let mut current_number = 0;
    let mut incoming_number = 0;
    for piece in &state.pieces {
        match piece {
            ConflictPiece::Context(text) => {
                for line in text.split_inclusive('\n') {
                    current_number += 1;
                    incoming_number += 1;
                    let pane_line = |number| PaneLine {
                        text: line.to_string(),
                        number,
                        index_in_conflict: 0,
                        placeholder: false,
                        shared: false,
                    };
                    rows.push(AlignedRow {
                        conflict: None,
                        header: false,
                        current: Some(pane_line(current_number)),
                        incoming: Some(pane_line(incoming_number)),
                    });
                }
            }
            ConflictPiece::Conflict {
                current, incoming, ..
            } => {
                let conflict = Some(conflict_index);
                rows.push(AlignedRow {
                    conflict,
                    header: true,
                    current: None,
                    incoming: None,
                });
                let side_line =
                    |lines: &[String], index: Option<usize>, number: &mut usize, shared: bool| {
                        index.map(|index| {
                            *number += 1;
                            PaneLine {
                                text: lines[index].clone(),
                                number: *number,
                                index_in_conflict: index,
                                placeholder: false,
                                shared,
                            }
                        })
                    };
                // A side with no lines at all still gets a row to pick it by.
                let placeholder = |lines: &[String], first: bool| {
                    (lines.is_empty() && first).then(|| PaneLine {
                        text: String::new(),
                        number: 0,
                        index_in_conflict: 0,
                        placeholder: true,
                        shared: false,
                    })
                };
                for (row, block) in state.blocks[conflict_index].iter().enumerate() {
                    rows.push(AlignedRow {
                        conflict,
                        header: false,
                        current: side_line(
                            current,
                            block.current,
                            &mut current_number,
                            block.shared,
                        )
                        .or_else(|| placeholder(current, row == 0)),
                        incoming: side_line(
                            incoming,
                            block.incoming,
                            &mut incoming_number,
                            block.shared,
                        )
                        .or_else(|| placeholder(incoming, row == 0)),
                    });
                }
                if state.blocks[conflict_index].is_empty() {
                    rows.push(AlignedRow {
                        conflict,
                        header: false,
                        current: placeholder(current, true),
                        incoming: placeholder(incoming, true),
                    });
                }
                conflict_index += 1;
            }
        }
    }
    rows
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Common,
    Side(Side),
    Unresolved(usize),
    Manual,
    /// An answer of the AI nobody reviewed yet.
    Ai(AiConfidence),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OutputRow {
    origin: Origin,
    text: String,
}

/// Marker lines around an unresolved conflict in the output, as git writes them.
const MARKER_CURRENT: &str = "<<<<<<< A\n";
const MARKER_SEPARATOR: &str = "=======\n";
const MARKER_INCOMING: &str = ">>>>>>> B\n";

/// Output rows built from the A/B selections, plus the rows of every conflict. A conflict with
/// nothing picked keeps both sides between conflict markers: until it is resolved it is in the
/// text, so the file cannot be saved with it silently left out.
fn output_rows(state: &ConflictEditorState) -> (Vec<OutputRow>, Vec<Range<usize>>) {
    let mut rows = Vec::new();
    let mut ranges = Vec::new();
    let mut conflict_index = 0;
    for piece in &state.pieces {
        match piece {
            ConflictPiece::Context(text) => {
                for line in text.split_inclusive('\n') {
                    rows.push(OutputRow {
                        origin: Origin::Common,
                        text: line.to_string(),
                    });
                }
            }
            ConflictPiece::Conflict {
                current, incoming, ..
            } => {
                let start = rows.len();
                if state.is_picked(conflict_index) {
                    for choice in state
                        .choices
                        .get(conflict_index)
                        .map(Vec::as_slice)
                        .unwrap_or_default()
                    {
                        if let Some(text) = state.line_text(conflict_index, *choice) {
                            rows.push(OutputRow {
                                origin: Origin::Side(choice.side),
                                text: text.to_string(),
                            });
                        }
                    }
                } else {
                    let origin = Origin::Unresolved(conflict_index);
                    let mut push = |text: &str| {
                        let mut text = text.to_string();
                        if !text.ends_with('\n') {
                            text.push('\n');
                        }
                        rows.push(OutputRow { origin, text });
                    };
                    push(MARKER_CURRENT);
                    current.iter().for_each(|line| push(line));
                    push(MARKER_SEPARATOR);
                    incoming.iter().for_each(|line| push(line));
                    push(MARKER_INCOMING);
                }
                ranges.push(start..rows.len());
                conflict_index += 1;
            }
        }
    }
    // A side ending the file may have no final newline; another line after it would join it.
    let eol = if rows.iter().any(|row| row.text.ends_with("\r\n")) {
        "\r\n"
    } else {
        "\n"
    };
    let last = rows.len().saturating_sub(1);
    for row in &mut rows[..last] {
        if !row.text.ends_with('\n') {
            row.text.push_str(eol);
        }
    }
    (rows, ranges)
}

/// Whether a change to the lines `changed` reaches into the lines `range`. A change right before
/// or right after it does not.
fn touches(range: &Range<usize>, changed: &Range<usize>) -> bool {
    if changed.is_empty() {
        range.start < changed.start && changed.start < range.end
    } else if range.is_empty() {
        changed.start < range.start && range.start < changed.end
    } else {
        changed.start < range.end && range.start < changed.end
    }
}

/// Per conflict (by its lines in the generated output), whether a typed change reaches into it.
fn edited_conflicts(ranges: &[Range<usize>], hunks: &[LineHunk]) -> Vec<bool> {
    ranges
        .iter()
        .map(|range| hunks.iter().any(|hunk| touches(range, &hunk.before)))
        .collect()
}

/// How the editable output lines map back to A, B or the common text.
#[derive(Debug, Clone, PartialEq, Default)]
struct OutputLayout {
    /// The origin of every line of `proposal`.
    origins: Vec<Origin>,
    /// `(line, conflict)`: the first line of each conflict still waiting for a resolution.
    unresolved: Vec<(usize, usize)>,
    /// The lines of each conflict in the output, for navigation.
    conflict_lines: Vec<Range<usize>>,
    /// Per conflict, whether text typed by hand changed its lines.
    edited: Vec<bool>,
    /// Per conflict, whether it was edited by hand and has no conflict marker left.
    resolved_by_hand: Vec<bool>,
    /// Whether a conflict marker was typed by hand, anywhere in the output.
    typed_markers: bool,
    /// The conflicts whose answer of the AI is still there as it came and was not accepted.
    ai_review: Vec<usize>,
    /// Whether the output differs from the selections by anything else than those answers.
    typed: bool,
    /// The conflicts in the overview ruler, in rows of the panes: the lane of what was removed
    /// while one waits for a resolution, the lane of what was added once it has one.
    ruler_marks: Vec<RulerMark>,
}

/// Matches the edited output against the one built from the selections, line by line: lines
/// kept keep their origin, the changed ones are marked as typed by hand, and each conflict is
/// found again around them.
fn output_layout(state: &ConflictEditorState) -> OutputLayout {
    let (rows, ranges) = output_rows(state);
    let lines = split_lines(Some(&state.proposal));
    let hunks = if state.has_manual_edits() {
        line_hunks(&state.generated_proposal, &state.proposal)
    } else {
        Vec::new()
    };
    let origin_of = |row: usize| rows.get(row).map_or(Origin::Manual, |row| row.origin);
    let mut origins = Vec::with_capacity(lines.len());
    let mut kept = 0;
    for hunk in &hunks {
        let unchanged = hunk.after.start - origins.len();
        origins.extend((0..unchanged).map(|offset| origin_of(kept + offset)));
        origins.extend(hunk.after.clone().map(|_| Origin::Manual));
        kept = hunk.before.end;
    }
    let unchanged = lines.len().saturating_sub(origins.len());
    origins.extend((0..unchanged).map(|offset| origin_of(kept + offset)));

    // Where a generated line position lands in the output. A conflict's first line skips text
    // typed right before it, its end stops before text typed right after it.
    let position = |line: usize, end: bool| -> usize {
        let mut moved = line as isize;
        for hunk in &hunks {
            if hunk.before.start < line && line < hunk.before.end {
                return if end {
                    hunk.after.end
                } else {
                    hunk.after.start
                };
            }
            let before = if end {
                hunk.before.end < line || (hunk.before.end == line && !hunk.before.is_empty())
            } else {
                hunk.before.end <= line
            };
            if !before {
                break;
            }
            moved += hunk.after.len() as isize - hunk.before.len() as isize;
        }
        moved.max(0) as usize
    };
    let edited = edited_conflicts(&ranges, &hunks);
    let conflict_lines: Vec<Range<usize>> = ranges
        .iter()
        .map(|range| {
            let start = position(range.start, false).min(lines.len());
            start..position(range.end, true).clamp(start, lines.len())
        })
        .collect();
    let resolved_by_hand = conflict_lines
        .iter()
        .zip(&edited)
        .map(|(range, edited)| *edited && !has_conflict_markers(&lines[range.clone()].concat()))
        .collect();
    let typed_markers = hunks
        .iter()
        .any(|hunk| has_conflict_markers(&lines[hunk.after.clone()].concat()));
    let unresolved = (0..ranges.len())
        .filter(|conflict| !edited[*conflict] && !state.is_picked(*conflict))
        .map(|conflict| (conflict_lines[conflict].start, conflict))
        .collect();
    let mut ai_review = Vec::new();
    for note in state
        .ai
        .notes
        .iter()
        .filter(|note| note.answer.text.is_some() && !note.accepted)
    {
        let conflict = note.answer.number - 1;
        let Some(range) = conflict_lines
            .get(conflict)
            .filter(|_| edited.get(conflict) == Some(&true))
        else {
            continue;
        };
        if let Some(found) = placed_lines(&lines, range, &note.placed) {
            origins[found].fill(Origin::Ai(note.answer.confidence));
            ai_review.push(conflict);
        }
    }
    let typed = origins.contains(&Origin::Manual)
        || edited
            .iter()
            .enumerate()
            .any(|(conflict, edited)| *edited && !ai_review.contains(&conflict))
        || (ai_review.is_empty() && state.has_manual_edits());
    let mut layout = OutputLayout {
        origins,
        unresolved,
        conflict_lines,
        edited,
        resolved_by_hand,
        typed_markers,
        ai_review,
        typed,
        ruler_marks: Vec::with_capacity(state.conflict_rows.len()),
    };
    for (conflict, rows) in state.conflict_rows.iter().enumerate() {
        let kind = if state.resolved_in(&layout, conflict) {
            MarkKind::Added
        } else {
            MarkKind::Removed
        };
        layout.ruler_marks.push(RulerMark {
            top: rows.start as f32,
            bottom: rows.end as f32,
            kind,
        });
    }
    layout
}

/// The panes and the output scroll as one. The line in view in one is the line in view in the
/// others: the context lines they share stay together, and a conflict, which can be longer in
/// one than in the other, passes in both at once.
#[derive(Debug, Clone, PartialEq, Default)]
struct OutputSync {
    /// How far the panes can scroll, and the output.
    pane_range: f32,
    output_range: f32,
    /// Where the output wants the panes.
    pane_target: Option<f32>,
    /// How far the panes were scrolled by hand in this frame.
    panes_moved: f32,
    /// The height of a line of the output, once it has been laid out.
    line_height: f32,
    /// What the panes and the output show of their content, and the output's sideways scroll.
    pane_view: Vec2,
    output_view: Vec2,
    output_x: f32,
    /// Where the overview ruler is on screen.
    ruler: Option<egui::Rect>,
    /// How tall the panes and the output were: a new size moves them with nobody scrolling.
    pane_height: f32,
    output_height: f32,
    /// How far the output can scroll sideways.
    output_range_x: f32,
    /// Where the output wants the panes sideways.
    pane_target_x: Option<f32>,
    /// The panes were scrolled sideways by hand in this frame.
    panes_moved_x: bool,
    /// Where a search match wants the output, down and sideways.
    output_reveal: (Option<f32>, Option<f32>),
    /// Where the output was last, and how many lines it had.
    output_y: f32,
    output_lines: usize,
    /// How far the output is from where the panes would put it. A conflict is centred in each on
    /// its own and a pick changes the output's length: this keeps the next scroll from jumping,
    /// and fades as it goes on.
    off_by: f32,
    /// `off_by` has to be measured again.
    off_by_stale: bool,
}

/// A pane row and the output line that goes with it, at both ends of the file and of each
/// conflict. Between two of them the text runs alike or, within a conflict, evenly.
fn scroll_anchors(
    conflict_rows: &[Range<usize>],
    rows: usize,
    lines: &OutputLayout,
) -> Vec<(f32, f32)> {
    let mut anchors = Vec::with_capacity(2 * conflict_rows.len() + 2);
    anchors.push((0.0, 0.0));
    for (rows, lines) in conflict_rows.iter().zip(&lines.conflict_lines) {
        anchors.push((rows.start as f32, lines.start as f32));
        anchors.push((rows.end as f32, lines.end as f32));
    }
    anchors.push((rows as f32, lines.origins.len() as f32));
    anchors
}

/// The value at `at` of the line through `points`, sorted by their first number. Where it jumps,
/// the value before the jump.
fn along(points: &[(f32, f32)], at: f32) -> f32 {
    let next = points.partition_point(|point| point.0 < at);
    let before = next
        .checked_sub(1)
        .map_or((0.0, 0.0), |index| points[index]);
    let Some(point) = points.get(next) else {
        return before.1;
    };
    let run = point.0 - before.0;
    if run > 0.0 {
        before.1 + (at - before.0) / run * (point.1 - before.1)
    } else {
        before.1
    }
}

/// `scroll_anchors` the other way round, to look an output line up in with `along`.
fn output_anchors(
    conflict_rows: &[Range<usize>],
    rows: usize,
    lines: &OutputLayout,
) -> Vec<(f32, f32)> {
    scroll_anchors(conflict_rows, rows, lines)
        .into_iter()
        .map(|(row, line)| (line, row))
        .collect()
}

/// What the AI was asked about this file, and what it answered.
#[derive(Debug, Clone, PartialEq, Default)]
struct AiMerge {
    /// The request being waited for.
    asked: Option<AiAsked>,
    /// Its answers, by conflict, shown for the conflict they are about.
    notes: Vec<AiNote>,
    /// Whether the list of the answers is open.
    list_open: bool,
    /// The conflict whose box to ask again is open, and what is written in it.
    hint_open: Option<usize>,
    hint: String,
    /// What went with the last request.
    last_hint: String,
    /// The user read what is wrong with the file and saves it all the same.
    save_anyway: bool,
}

/// A request on its way.
#[derive(Debug, Clone)]
struct AiAsked {
    id: u64,
    /// The output when it left.
    output: String,
    cancel: Arc<StopOnDrop>,
    /// How many of its conflicts have an answer so far, of how many.
    answered: Arc<AtomicUsize>,
    conflicts: usize,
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
struct AiNote {
    answer: AiResolution,
    /// The lines of the conflict before the answer, and the answer as it went in the output.
    before: String,
    placed: String,
    /// The user looked at it and keeps it.
    accepted: bool,
    /// How sure the model said it was, before the checks, and what they found.
    reported: AiConfidence,
    doubts: Vec<AiDoubt>,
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
fn placed_lines(lines: &[String], range: &Range<usize>, placed: &str) -> Option<Range<usize>> {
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

fn ai_color(confidence: AiConfidence) -> Color32 {
    match confidence {
        AiConfidence::High => success(),
        AiConfidence::Medium => purple(),
        AiConfidence::Low => warning(),
    }
}

/// How the AI's answers stand in this file: how many there are, how many wait for a review, the
/// way to the next one and the way to take them all out; the list of them, when it is open.
fn render_ai_summary(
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
        let arrow = if open { "▾" } else { "▸" };
        open ^= ui.small_button(format!("{arrow} AI: {answered} of {total} answered")).clicked();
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
fn render_ai_note(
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

/// Where the output goes sideways for the panes at `pane_x`: the same column of the text at the
/// left edge, past a line number column of another width. At the start both show their numbers.
fn output_x_for(pane_x: f32) -> f32 {
    if pane_x > 0.5 {
        pane_x + OUTPUT_TEXT_LEFT - PANE_TEXT_LEFT
    } else {
        0.0
    }
}

/// Where the panes go sideways for the output at `output_x`.
fn pane_x_for(output_x: f32) -> f32 {
    (output_x + PANE_TEXT_LEFT - OUTPUT_TEXT_LEFT).max(0.0)
}

/// How far through its range a scroll offset is.
fn scrolled(offset: f32, range: f32) -> f32 {
    if range > 0.0 {
        (offset / range).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Where the output goes for the panes at `pane_y`. A view shows a stretch of its text and has
/// no single line to line up, so the line that counts moves with the scroll, from the top of the
/// view to its bottom: both ends of the file meet, and files alike scroll in proportion.
fn output_y_for(state: &ConflictEditorState, layout: &OutputLayout, pane_y: f32) -> f32 {
    let (rows, lines) = (state.rows.len() as f32, layout.origins.len() as f32);
    let anchors = scroll_anchors(&state.conflict_rows, state.rows.len(), layout);
    let line = along(
        &anchors,
        scrolled(pane_y, state.output_sync.pane_range) * rows,
    );
    scrolled(line, lines) * state.output_sync.output_range
}

/// Where the panes go for the output at `output_y`.
fn pane_y_for(state: &ConflictEditorState, layout: &OutputLayout, output_y: f32) -> f32 {
    let (rows, lines) = (state.rows.len() as f32, layout.origins.len() as f32);
    let anchors = output_anchors(&state.conflict_rows, state.rows.len(), layout);
    let row = along(
        &anchors,
        scrolled(output_y, state.output_sync.output_range) * lines,
    );
    scrolled(row, rows) * state.output_sync.pane_range
}

/// The three places Ctrl+F searches, each on its own: A and B their side of the file with their
/// row in the panes as a line, the output its text as it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum FindZone {
    Pane(Side),
    #[default]
    Output,
}

/// The Ctrl+F search. A match found in one zone scrolls it, and the others follow.
#[derive(Debug, Clone, Default)]
struct MergeFind {
    view: CodeViewState,
    zone: FindZone,
    /// Ctrl+F was pressed and the zone is still to be chosen.
    opening: bool,
    /// Where A, B and the output are on screen.
    zones: [Option<egui::Rect>; 3],
    /// The find bar's text field, once it was drawn.
    query_id: Option<egui::Id>,
    /// What was searched in which zone, and what it found.
    searched: Option<(FindZone, MatchKey)>,
    found: Option<Arc<MatchList>>,
    /// The output as it was searched, and its lines.
    text: String,
    lines: Vec<Range<usize>>,
}

/// The matches are derived from the rest of the editor, and only a view of it.
impl PartialEq for MergeFind {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl MergeFind {
    /// The matches to mark in `zone`, with the index of the current one.
    fn shown(&self, zone: FindZone) -> Option<(&MatchList, Option<usize>)> {
        let open = self.view.find.open && self.zone == zone;
        open.then(|| {
            self.found
                .as_deref()
                .map(|list| (list, self.view.find.current))
        })
        .flatten()
    }
}

/// The text of `line` in columns, as the editor draws a tab.
fn drawn_line(line: &str) -> Cow<'_, str> {
    if line.contains('\t') {
        Cow::Owned(line.replace('\t', "    "))
    } else {
        Cow::Borrowed(line)
    }
}

/// One side of the panes, as the search sees it: a line per row, empty where the side has none.
struct PaneDocument<'a> {
    rows: &'a [AlignedRow],
    side: Side,
}

impl CodeDocument for PaneDocument<'_> {
    fn line_count(&self) -> u32 {
        self.rows.len() as u32
    }

    fn text(&self, line: u32) -> Cow<'_, str> {
        drawn_line(self.raw(line))
    }

    fn raw(&self, line: u32) -> &str {
        let row = &self.rows[line as usize];
        let shown = match self.side {
            Side::Current => row.current.as_ref(),
            Side::Incoming => row.incoming.as_ref(),
        };
        shown
            .filter(|line| !line.placeholder)
            .map_or("", |line| line.text.trim_end_matches(['\r', '\n']))
    }

    fn on_side(&self, _side: u8, _line: u32) -> bool {
        true
    }

    fn home_side(&self, _line: u32) -> u8 {
        0
    }
}

/// The output, as the search sees it.
struct OutputDocument<'a> {
    text: &'a str,
    lines: &'a [Range<usize>],
}

impl CodeDocument for OutputDocument<'_> {
    fn line_count(&self) -> u32 {
        self.lines.len() as u32
    }

    fn text(&self, line: u32) -> Cow<'_, str> {
        drawn_line(self.raw(line))
    }

    fn raw(&self, line: u32) -> &str {
        self.text[self.lines[line as usize].clone()].trim_end_matches(['\r', '\n'])
    }

    fn on_side(&self, _side: u8, _line: u32) -> bool {
        true
    }

    fn home_side(&self, _line: u32) -> u8 {
        0
    }
}

/// Searches again when the query, the zone or the output changed. The rows of the panes never do.
fn search_merge(state: &mut ConflictEditorState, ctx: &egui::Context) {
    let find = &mut state.find;
    let Some(key) = find.view.find.key() else {
        find.searched = None;
        find.found = None;
        return;
    };
    if find.zone == FindZone::Output && find.text != state.proposal {
        find.text.clone_from(&state.proposal);
        find.lines.clear();
        let mut start = 0;
        for line in find.text.split_inclusive('\n') {
            find.lines.push(start..start + line.len());
            start += line.len();
        }
        find.searched = None;
    }
    if find
        .searched
        .as_ref()
        .is_some_and(|(zone, searched)| *zone == find.zone && *searched == key)
    {
        return;
    }
    // The ruler beside the panes counts in their rows.
    let list = match find.zone {
        FindZone::Pane(side) => {
            let span = |row: u32| Some((row as f32, row as f32 + 1.0));
            find_all(
                &PaneDocument {
                    rows: &state.rows,
                    side,
                },
                &key,
                &span,
                MarkKind::FindMatch,
            )
        }
        FindZone::Output => {
            let anchors = output_anchors(&state.conflict_rows, state.rows.len(), &state.layout);
            let span = |line: u32| {
                let row = along(&anchors, line as f32);
                Some((row, row + 1.0))
            };
            find_all(
                &OutputDocument {
                    text: &find.text,
                    lines: &find.lines,
                },
                &key,
                &span,
                MarkKind::FindMatch,
            )
        }
    };
    find.found = Some(Arc::new(list));
    find.searched = Some((find.zone, key));
    // The marks are drawn before the bar that changed the query.
    ctx.request_repaint();
}

/// The Ctrl+F bar of the merge tool, over the zone it searches.
fn render_find(ui: &mut Ui, state: &mut ConflictEditorState) {
    if std::mem::take(&mut state.find.opening) {
        let pointer = ui.input(|input| input.pointer.hover_pos());
        let zones = [
            FindZone::Pane(Side::Current),
            FindZone::Pane(Side::Incoming),
            FindZone::Output,
        ];
        let under_pointer = pointer
            .and_then(|at| {
                state
                    .find
                    .zones
                    .iter()
                    .position(|zone| zone.is_some_and(|zone| zone.contains(at)))
            })
            .map(|index| zones[index]);
        let typing = ui.ctx().memory(|memory| memory.has_focus(output_text_id()));
        let zone = under_pointer.unwrap_or(if typing {
            FindZone::Output
        } else {
            state.find.zone
        });
        if zone != state.find.zone {
            state.find.zone = zone;
            state.find.view.selection = None;
            state.find.view.find.seen = None;
        }
    }
    if !state.find.view.find.open {
        return;
    }
    search_merge(state, ui.ctx());
    let found = state.find.found.clone();
    let zone = match state.find.zone {
        FindZone::Pane(Side::Current) => 0,
        FindZone::Pane(Side::Incoming) => 1,
        FindZone::Output => 2,
    };
    let Some(area) = state.find.zones[zone] else {
        return;
    };
    let id = ui.make_persistent_id("merge-find");
    state.find.query_id = Some(find_query_id(id));
    let step = match find_bar(ui, id, area, &mut state.find.view, found.as_deref()) {
        Some(FindAction::Next) => Some(true),
        Some(FindAction::Previous) => Some(false),
        Some(FindAction::Close) | None => None,
    };
    search_merge(state, ui.ctx());
    let (Some(key), Some(found)) = (state.find.view.find.key(), state.find.found.clone()) else {
        return;
    };
    let find = &mut state.find;
    match find.zone {
        FindZone::Pane(side) => {
            find.view.follow_matches(
                &PaneDocument {
                    rows: &state.rows,
                    side,
                },
                &found,
                &key,
                step,
            );
        }
        FindZone::Output => {
            let doc = OutputDocument {
                text: &find.text,
                lines: &find.lines,
            };
            find.view.follow_matches(&doc, &found, &key, step);
        }
    }
    if !std::mem::take(&mut find.view.reveal) {
        return;
    }
    let Some((line, range)) = find
        .view
        .find
        .current
        .and_then(|current| found.hits.get(current))
    else {
        return;
    };
    let line_text = match find.zone {
        FindZone::Pane(side) => PaneDocument {
            rows: &state.rows,
            side,
        }
        .text(*line)
        .into_owned(),
        FindZone::Output => OutputDocument {
            text: &find.text,
            lines: &find.lines,
        }
        .text(*line)
        .into_owned(),
    };
    let char_width = monospace_char_width(ui);
    let column =
        |at: usize| line_text.get(..at).map_or(0, |text| text.chars().count()) as f32 * char_width;
    let (from, to) = (column(range.start), column(range.end));
    let sideways = |offset: f32, view: f32, left: f32| {
        if left + from < offset {
            Some((left + from - 40.0).max(0.0))
        } else if left + to > offset + view - 20.0 {
            Some(left + to - view + 60.0)
        } else {
            None
        }
    };
    let top = |row_height: f32| *line as f32 * row_height;
    let sync = &mut state.output_sync;
    match state.find.zone {
        FindZone::Pane(_) => {
            let row_height = pane_row_height(ui);
            let y = reveal_offset(
                top(row_height),
                top(row_height) + row_height,
                state.pane_scroll_y,
                sync.pane_view.y,
            );
            state.needs_pane_sync = y.or(state.needs_pane_sync);
            state.needs_pane_sync_x =
                sideways(state.pane_scroll_x, sync.pane_view.x, PANE_TEXT_LEFT);
        }
        FindZone::Output => {
            let height = sync.line_height;
            let y = reveal_offset(
                top(height),
                top(height) + height,
                sync.output_y,
                sync.output_view.y,
            );
            sync.output_reveal = (
                y,
                sideways(sync.output_x, sync.output_view.x, OUTPUT_TEXT_LEFT),
            );
        }
    }
    ui.ctx().request_repaint();
}

/// The highlights of the matches on `line`, in a row of a monospace text starting at `left`.
fn match_rects(
    (list, current): (&MatchList, Option<usize>),
    line: usize,
    text: &str,
    left: f32,
    rows: egui::Rangef,
    char_width: f32,
    mut add: impl FnMut(egui::Rect, Color32),
) {
    let hits = list.on_line(line as u32);
    let first = list
        .hits
        .partition_point(|(other, _)| (*other as usize) < line);
    let column =
        |at: usize| text.get(..at).map_or(0, |text| text.chars().count()) as f32 * char_width;
    for (index, (_, range)) in hits.iter().enumerate() {
        let x = egui::Rangef::new(left + column(range.start), left + column(range.end));
        add(
            egui::Rect::from_x_y_ranges(x, rows),
            find_match_bg(current == Some(first + index)),
        );
    }
}

#[derive(Default)]
struct PaneEvents {
    toggle_line: Option<(usize, LineRef)>,
    toggle_block: Option<(usize, Side)>,
    toggle_side: Option<Side>,
}

struct PaneSpec<'a> {
    side: Side,
    label: &'a str,
    color: Color32,
    width: f32,
    height: f32,
    row_height: f32,
    char_width: f32,
    content_width: f32,
    /// Per conflict, whether its lines cannot be picked.
    locked: &'a [bool],
    active: usize,
    apply_y: Option<f32>,
    apply_x: Option<f32>,
}

/// A filled button in the style of the merge tool's toolbar ("Combine", "Save and mark resolved").
fn tool_button(ui: &mut Ui, text: &str, fill: Color32, enabled: bool) -> egui::Response {
    let text_color = text_on(fill);
    ui.add_enabled(
        enabled,
        egui::Button::new(egui::RichText::new(text).strong().color(text_color))
            .fill(fill)
            .corner_radius(CornerRadius::same(3)),
    )
}

/// The boxed side letter of the pane headers and the output gutter.
fn side_letter(ui: &mut Ui, letter: &str, color: Color32) -> egui::Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.5, color),
        egui::epaint::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        letter,
        FontId::proportional(15.0),
        color,
    );
    rect
}

pub fn render_conflict_merge(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
) -> Option<ConflictMergeAction> {
    let mut action = None;
    ui.vertical(|ui| {
        // Panes, output and line numbers follow the editor font size setting.
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Monospace, crate::theme::font_editor());
        state.refresh_layout();
        render_header(ui, state, &mut action);
        ui.separator();
        if state.conflict_count() == 0 {
            if let Some(error) = state.versions.working_error.as_deref() {
                ui.colored_label(Color32::YELLOW, error);
                ui.label("Choose which version to keep; this stages and resolves the conflict immediately:");
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(format!("Use current version ({})", state.current_label))
                        .clicked()
                    {
                        action = Some(ConflictMergeAction::UseSide(Side::Current));
                    }
                    if ui
                        .button(format!("Use incoming version ({})", state.incoming_label))
                        .clicked()
                    {
                        action = Some(ConflictMergeAction::UseSide(Side::Incoming));
                    }
                });
            } else {
                ui.label("No conflict markers detected in this file.");
            }
            return;
        }

        if state.has_manual_edits() {
            state.delete_on_resolution = None;
        }

        let rows = Arc::clone(&state.rows);
        let pane_pitch = pane_row_height(ui);
        let panes_top = ui.cursor().top();
        let room = (ui.available_height() - 40.0).max(1.0);
        let panes_height = panes_height_for(room, state.panes_share);
        let active = state.active_conflict;
        if state.focus_request || state.last_scrolled_conflict != Some(active) {
            state.focus_request = false;
            state.last_scrolled_conflict = Some(active);
            // Centre the conflict block in the panes' visible rows.
            let block_rows = rows.iter().filter(|row| row.conflict == Some(active)).count() as f32;
            let visible = (panes_height - HEADER_HEIGHT - 2.0 * f32::from(FRAME_MARGIN) - 8.0).max(60.0);
            state.pending_pane_y = rows
                .iter()
                .position(|row| row.conflict == Some(active))
                .map(|row| (row as f32 * pane_pitch - ((visible - block_rows * pane_pitch) / 2.0).max(0.0)).max(0.0));
            // The output is centred on its real rows once the editor has laid them out.
            state.pending_output_lines = state
                .layout
                .conflict_lines
                .get(active)
                .map(|lines| (lines.start, lines.len().max(1), 3));
        }

        let mut events = PaneEvents::default();
        // Conflicts typed in by hand keep that text: their lines cannot be picked.
        let locked = state.layout.edited.clone();
        render_panes(ui, state, &rows, panes_height, &locked, &mut events);
        if let Some((conflict, line)) = events.toggle_line {
            state.active_conflict = conflict;
            state.last_scrolled_conflict = Some(conflict);
            state.toggle_line(conflict, line);
        }
        if let Some((conflict, side)) = events.toggle_block {
            state.active_conflict = conflict;
            state.last_scrolled_conflict = Some(conflict);
            state.toggle_block(conflict, side);
        }
        if let Some(side) = events.toggle_side {
            state.toggle_side(side);
        }

        render_divider(ui, state, panes_top, room);
        state.refresh_layout();
        let active_locked = state.layout.edited.get(state.active_conflict).copied().unwrap_or(false);
        render_output_toolbar(ui, state, !active_locked, &mut action);
        render_ai_summary(ui, state, &mut action);
        render_ai_note(ui, state, &mut action);
        let (typed, ai_in_view) = {
            let layout = state.current_layout();
            (layout.typed, layout.ai_review.contains(&state.active_conflict))
        };
        if typed {
            ui.horizontal(|ui| {
                ui.colored_label(
                    incoming_color(),
                    if active_locked && !ai_in_view {
                        "✎ This conflict was edited by hand: its A/B lines are locked so they do not overwrite your text."
                    } else {
                        "✎ Output edited by hand: the conflicts you typed in keep your text, the others can still be picked."
                    },
                );
                if ui.small_button("Discard edits").clicked() {
                    state.rebuild_proposal();
                    state.ai = AiMerge::default();
                }
            });
        }
        state.refresh_layout();
        let layout = std::mem::take(&mut state.layout);
        let output_height = ui.available_height().max(140.0);
        let focus_lines = state.pending_output_lines.take();
        if let Some((first, count, frames)) = focus_lines
            && frames > 1 {
                state.pending_output_lines = Some((first, count, frames - 1));
                ui.ctx().request_repaint();
            }
        Frame::new()
            .fill(diff_code_bg())
            .stroke(Stroke::new(1.0, border()))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(FRAME_MARGIN))
            .show(ui, |ui| {
                let inner_height = (output_height - 2.0 * f32::from(FRAME_MARGIN) - 2.0).max(100.0);
                render_output_editor(ui, state, &layout, inner_height, focus_lines);
            });
        state.layout = layout;
        render_find(ui, state);
    });

    action
}

/// The height of the panes out of the `room` they share with the output. Both keep enough to
/// work in, and the panes come first in a small window.
fn panes_height_for(room: f32, share: f32) -> f32 {
    const LEAST_PANES: f32 = 160.0;
    const LEAST_OUTPUT: f32 = 140.0;
    (room * share).clamp(LEAST_PANES, (room - LEAST_OUTPUT).max(LEAST_PANES))
}

/// The grip between the panes and the output. A double click puts it back in the middle.
fn render_divider(ui: &mut Ui, state: &mut ConflictEditorState, panes_top: f32, room: f32) {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 6.0),
        egui::Sense::click_and_drag(),
    );
    let active = response.hovered() || response.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    let stroke = if active {
        Stroke::new(2.5, accent())
    } else {
        Stroke::new(1.0, border())
    };
    ui.painter().hline(rect.x_range(), rect.center().y, stroke);
    let response =
        crate::icons::accessible(response, egui::Role::Splitter, None, "Resize the panes")
            .on_hover_text(
                "Drag to share the height between the panes and the output; double-click to reset",
            );
    if response.dragged()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        state.panes_share = panes_height_for(room, (pointer.y - panes_top) / room) / room;
        ui.ctx().request_repaint();
    }
    if response.double_clicked() {
        state.panes_share = ctrlgit_core::config::default_conflicts_panes_share();
    }
    state.panes_share_dropped |= response.drag_stopped() || response.double_clicked();
}

/// File name, conflict count and the file-level actions, like the merge tool's title bar.
fn render_header(
    ui: &mut Ui,
    state: &ConflictEditorState,
    action: &mut Option<ConflictMergeAction>,
) {
    let count = state.conflict_count();
    let step = crate::fit::row_with_trailing(
        ui,
        "merge_tool_header",
        180.0,
        |ui| {
            if ui
                .add(egui::Button::new("✕").frame(false))
                .on_hover_text("Close the merge tool (Esc)")
                .clicked()
            {
                *action = Some(ConflictMergeAction::Close);
            }
            if state.synthetic_conflict
                && state.versions.base.is_some()
                && ui
                    .button("Keep base version")
                    .on_hover_text(
                        "Keep the file as it was before either side changed it, and stage it",
                    )
                    .clicked()
            {
                *action = Some(ConflictMergeAction::UseBase);
            }
            if count > 0 {
                let save = tool_button(ui, "Save and mark resolved", diff_add(), state.can_save())
                    .on_hover_text("Write the output to the file and stage it as resolved")
                    .on_disabled_hover_text(
                        "Resolve every conflict first: pick lines from A or B, or edit its lines in the output and remove its conflict markers",
                    );
                if save.clicked() {
                    *action = Some(ConflictMergeAction::Save);
                }
            }
            let (label, hover) = match (&state.external_tool, state.external_running) {
                (Some(tool), true) => (
                    format!("Waiting for {tool}…"),
                    format!("Save and close {tool} to come back here"),
                ),
                (Some(tool), false) => (
                    format!("Open in {tool}"),
                    format!(
                        "Resolve this file in {tool}; when it closes, the file is marked resolved if no conflict markers are left"
                    ),
                ),
                (None, _) => (
                    "Open in merge tool".to_string(),
                    "No merge tool found: choose one in Settings → General → Merge Tool"
                        .to_string(),
                ),
            };
            if ui
                .add_enabled(!state.external_running, egui::Button::new(label))
                .on_hover_text(hover)
                .clicked()
            {
                *action = Some(ConflictMergeAction::OpenExternal);
            }
        },
        |ui| {
            let mut step = None;
            if let Some((position, files)) = state.file_position.filter(|(_, files)| *files > 1) {
                step = crate::toolbar::conflict_file_steps(ui, !state.has_unsaved_work());
                ui.label(
                    egui::RichText::new(format!("file {} of {files}", position + 1))
                        .color(conflict()),
                )
                .on_hover_text(if state.has_unsaved_work() {
                    "Save this file before going to another one: your picks are not saved"
                } else {
                    "The conflicted files"
                });
                ui.add_space(8.0);
            }
            let (badge, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
            crate::icons::paint_file_status(ui.painter(), badge, "C");
            let count_text = (count > 0)
                .then(|| format!("({} conflict{})", count, if count == 1 { "" } else { "s" }));
            // The path is shortened with "…" to leave room for the conflict count.
            let body = egui::TextStyle::Body.resolve(ui.style());
            let count_width = count_text.as_deref().map_or(0.0, |text| {
                crate::fit::text_width(ui, text, body.clone()) + ui.spacing().item_spacing.x
            });
            let path_width = (ui.available_width() - count_width).max(0.0);
            ui.allocate_ui_with_layout(
                vec2(path_width, ui.available_height()),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(&state.path).strong().size(15.0))
                            .truncate(),
                    )
                    .on_hover_text(&state.path);
                },
            );
            if let Some(text) = count_text {
                ui.label(egui::RichText::new(text).color(conflict()));
            }
            step
        },
    );
    if let Some(forward) = step {
        *action = Some(ConflictMergeAction::StepFile(forward));
    }
}

/// "Output" and the conflict navigator, with what ticks alone do not do.
fn render_output_toolbar(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    selections_enabled: bool,
    action: &mut Option<ConflictMergeAction>,
) {
    let total = state.conflict_count();
    let active = state.active_conflict;
    let resolved = state.resolved_count();
    crate::fit::row_with_trailing(
        ui,
        "merge_tool_output_toolbar",
        200.0,
        |ui| {
            if crate::toolbar::find_button(ui, true) {
                state.request_find();
            }
            if !state.synthetic_conflict {
                let label = if state.ai_running() {
                    "Asking the AI…"
                } else {
                    "Auto-resolve with AI"
                };
                let open = (0..state.conflict_count()).any(|conflict| !state.is_resolved(conflict));
                let why_not = if state.ai_running() {
                    "Waiting for the answer"
                } else {
                    state
                        .ai_refusal()
                        .unwrap_or("No conflict is left to resolve")
                };
                if ui
                    .add_enabled(open && !state.ai_running() && state.ai_refusal().is_none(), egui::Button::new(label))
                    .on_hover_text("Ask the AI for the conflicts still open. You confirm what is sent, and the answer goes in the Output for you to review")
                    .on_disabled_hover_text(why_not)
                    .clicked()
                {
                    *action = Some(ConflictMergeAction::ResolveWithAi);
                }
            }
            if ui
                .add_enabled(selections_enabled, egui::Button::new("Clear Selections"))
                .on_hover_text("Remove the lines picked for this conflict")
                .clicked()
            {
                state.clear_conflict(active);
            }
            if state.shared_lines(active) > 0 {
                let label = if state.combined.get(active).copied().unwrap_or(false) {
                    "✓ Combine"
                } else {
                    "Combine"
                };
                if tool_button(ui, label, purple(), selections_enabled)
                    .on_hover_text(
                        "Keep the changes of both sides, with the lines they have alike only once",
                    )
                    .clicked()
                {
                    state.combine(active);
                }
            }
            ui.add_space(24.0);
            if let Some(forward) = crate::toolbar::arrow_steps(
                ui,
                14.0,
                total > 1,
                "Previous conflict, before the first the last (Shift+F7)",
                "Next conflict, after the last the first (F7)",
            ) {
                state.step_conflict(forward);
                ui.ctx().request_repaint();
            }
            ui.label(
                egui::RichText::new(format!("conflict {} of {}", active + 1, total))
                    .color(conflict()),
            );
        },
        |ui| {
            ui.label(
                egui::RichText::new("Output")
                    .size(17.0)
                    .color(text_primary()),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("{resolved} of {total} resolved"))
                        .color(Color32::GRAY),
                )
                .truncate(),
            );
        },
    );
}

fn monospace_char_width(ui: &Ui) -> f32 {
    let font: FontId = egui::TextStyle::Monospace.resolve(ui.style());
    ui.painter()
        .layout_no_wrap("M".to_string(), font, Color32::WHITE)
        .size()
        .x
}

fn monospace_row_height(ui: &Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Monospace) + 4.0
}

/// Pane rows are tall enough for the line checkbox, so all rows keep the same pitch.
fn pane_row_height(ui: &Ui) -> f32 {
    monospace_row_height(ui).max(SELECT_WIDTH - 4.0)
}

/// Allocates a cell of exactly `width` x `height`. `allocate_ui_with_layout` alone only reserves
/// what its content uses: columns would lose their alignment, and an empty row half its height.
fn fixed_cell<R>(
    ui: &mut Ui,
    width: f32,
    height: f32,
    layout: egui::Layout,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.allocate_ui_with_layout(vec2(width, height), layout, |ui| {
        ui.set_min_size(vec2(width, height));
        add_contents(ui)
    })
    .inner
}

fn render_panes(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    rows: &[AlignedRow],
    height: f32,
    locked: &[bool],
    events: &mut PaneEvents,
) {
    let row_height = pane_row_height(ui);
    let char_width = monospace_char_width(ui);
    let longest = state.longest_line as f32;
    let fixed_width = ACCENT_BAR_WIDTH + LINE_NUMBER_WIDTH + SELECT_WIDTH + 16.0;
    let gap = CELL_GAP + ui.spacing().item_spacing.x;
    let width = ((ui.available_width() - 2.0 * gap - RULER_W) / 2.0).max(0.0);
    let inner_width = (width - 2.0 * f32::from(FRAME_MARGIN) - 2.0).max(0.0);
    let content_width = inner_width.max(longest * char_width + fixed_width);
    let resized =
        (height - std::mem::replace(&mut state.output_sync.pane_height, height)).abs() > 0.5;
    let led = resized || state.pending_pane_y.is_some() || state.output_sync.pane_target.is_some();
    let apply_y = match state.pending_pane_y.take() {
        Some(y) => {
            // A pending focus supersedes any stale sync, which would otherwise scroll back.
            state.needs_pane_sync = None;
            state.output_sync.pane_target = None;
            Some(y)
        }
        None => state
            .output_sync
            .pane_target
            .take()
            .or(state.needs_pane_sync.take()),
    };
    let led_x = state.output_sync.pane_target_x.is_some();
    let apply_x = state
        .output_sync
        .pane_target_x
        .take()
        .or(state.needs_pane_sync_x.take());
    let active = state.active_conflict;
    let labels = (state.current_label.clone(), state.incoming_label.clone());

    let previous = state.pane_scroll_y;
    let previous_x = state.pane_scroll_x;
    let mut offsets = (Vec2::ZERO, Vec2::ZERO);
    let mut range = 0.0;
    let mut views = (egui::Rect::NOTHING, egui::Rect::NOTHING);
    let mut ruler_y = None;
    ui.horizontal_top(|ui| {
        let left = PaneSpec {
            side: Side::Current,
            label: &labels.0,
            color: current_color(),
            width,
            height,
            row_height,
            char_width,
            content_width,
            locked,
            active,
            apply_y,
            apply_x,
        };
        (offsets.0, range, views.0) = render_pane(ui, state, rows, &left, events);
        ui.add_space(CELL_GAP);
        // What moved A moves B in the same frame, or the two would wobble apart.
        let left_moved = (offsets.0.y - previous).abs() > 0.5;
        let left_moved_x = (offsets.0.x - previous_x).abs() > 0.5;
        let right = PaneSpec {
            side: Side::Incoming,
            label: &labels.1,
            color: incoming_color(),
            apply_y: if left_moved {
                Some(offsets.0.y)
            } else {
                apply_y
            },
            apply_x: if left_moved_x {
                Some(offsets.0.x)
            } else {
                apply_x
            },
            ..left
        };
        (offsets.1, _, views.1) = render_pane(ui, state, rows, &right, events);
        ui.add_space(CELL_GAP);
        ruler_y = render_ruler(ui, state, height, row_height);
    });

    // Both panes scroll together: whichever moved last drives the other one.
    let (left, right) = offsets;
    let left_moved = (left.y - previous).abs() > 0.5;
    let driver = if left_moved { left.y } else { right.y };
    if (left.y - right.y).abs() > 0.5 {
        state.needs_pane_sync = Some(driver);
        ui.ctx().request_repaint();
    }
    state.pane_scroll_y = driver;
    state.output_sync.pane_range = range;
    state.output_sync.pane_view = views.0.size();
    state.find.zones[0] = Some(views.0);
    state.find.zones[1] = Some(views.1);
    // Only a scroll by hand leads: panes that followed the output must not push it back.
    let moved = (driver - previous).abs();
    state.output_sync.panes_moved = if led || moved <= 0.5 { 0.0 } else { moved };

    let left_moved_x = (left.x - previous_x).abs() > 0.5;
    let driver_x = if left_moved_x { left.x } else { right.x };
    if (left.x - right.x).abs() > 0.5 {
        state.needs_pane_sync_x = Some(driver_x);
    }
    state.pane_scroll_x = driver_x;
    state.output_sync.panes_moved_x = !led_x && (driver_x - previous_x).abs() > 0.5;
    if let Some(y) = ruler_y {
        // As a scroll by hand: the output and A and B follow.
        state.needs_pane_sync = Some(y);
        ui.ctx().request_repaint();
    }
}

/// The conflicts and the matches of the search over the whole file, in rows of the panes, which
/// is what they are kept in: a change of font doesn't have to find them again. Returns where a
/// click sends the panes.
fn render_ruler(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    height: f32,
    row_height: f32,
) -> Option<f32> {
    let (rect, _) = ui.allocate_exact_size(vec2(RULER_W, height), egui::Sense::hover());
    state.output_sync.ruler = Some(rect);
    let view = RulerView {
        content_h: state.rows.len() as f32,
        view_h: state.output_sync.pane_view.y / row_height,
        offset: state.pane_scroll_y / row_height,
    };
    let matches = state
        .find
        .found
        .as_deref()
        .filter(|_| state.find.view.find.open);
    let matches: &[&[RulerMark]] = &[matches.map_or(&[], |found| found.marks.as_slice())];
    let content = RulerContent {
        changes: Some(&state.layout.ruler_marks),
        matches,
        cursor: None,
    };
    overview_ruler(
        ui,
        ui.make_persistent_id("merge-ruler"),
        rect,
        &view,
        &content,
    )
    .map(|row| row * row_height)
}

fn render_pane(
    ui: &mut Ui,
    state: &ConflictEditorState,
    rows: &[AlignedRow],
    spec: &PaneSpec<'_>,
    events: &mut PaneEvents,
) -> (Vec2, f32, egui::Rect) {
    let mut offset = Vec2::ZERO;
    let mut range = 0.0;
    let mut view = egui::Rect::NOTHING;
    let frame = Frame::new()
        .fill(diff_code_bg())
        .stroke(Stroke::new(1.0, border()))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(FRAME_MARGIN));
    ui.allocate_ui_with_layout(
        vec2(spec.width, spec.height),
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            frame.show(ui, |ui| {
                ui.set_width(spec.width - 2.0 * f32::from(FRAME_MARGIN) - 2.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                render_pane_header(ui, state, spec, events);
                ui.add_space(4.0);
                let scroll_height =
                    (spec.height - HEADER_HEIGHT - 2.0 * f32::from(FRAME_MARGIN) - 8.0).max(60.0);
                // Without rubber-banding a jump past the edge the scroll area remembers from the
                // last file (every file shares these ids) is clamped. With it, egui springs back
                // from there and coasts on, drifting away from the conflict.
                ui.spacing_mut().scroll.kinetic.rubber_band = false;
                let mut scroll = egui::ScrollArea::both()
                    .id_salt(("merge-pane", spec.label))
                    .auto_shrink([false, false])
                    .max_height(scroll_height);
                if let Some(y) = spec.apply_y {
                    scroll = scroll.vertical_scroll_offset(y);
                }
                if let Some(x) = spec.apply_x {
                    scroll = scroll.horizontal_scroll_offset(x);
                }
                let output = scroll.show_rows(ui, spec.row_height, rows.len(), |ui, range| {
                    ui.set_min_width(spec.content_width);
                    for index in range {
                        let row = &rows[index];
                        let line = match spec.side {
                            Side::Current => row.current.as_ref(),
                            Side::Incoming => row.incoming.as_ref(),
                        };
                        fixed_cell(
                            ui,
                            spec.content_width,
                            spec.row_height,
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| match row.conflict {
                                Some(conflict) if row.header => {
                                    block_header_cell(ui, state, spec, conflict, events)
                                }
                                _ => pane_cell(ui, state, spec, index, row.conflict, line, events),
                            },
                        );
                    }
                });
                offset = output.state.clamped_offset();
                range = (output.content_size.y - output.inner_rect.height()).max(0.0);
                view = output.inner_rect;
            });
        },
    );
    (offset, range, view)
}

/// "[✓] [A] 1st  Commit abc on main": the tick takes the whole side, as GitKraken has beside A and
/// B. Tick one and then the other to keep both: the output follows the order of the ticks.
fn render_pane_header(
    ui: &mut Ui,
    state: &ConflictEditorState,
    spec: &PaneSpec<'_>,
    events: &mut PaneEvents,
) {
    let letter = side_name(spec.side);
    fixed_cell(
        ui,
        ui.available_width(),
        HEADER_HEIGHT,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (cell, _) =
                ui.allocate_exact_size(vec2(SELECT_WIDTH, HEADER_HEIGHT), egui::Sense::hover());
            ui.add_space(2.0);
            let letter_rect = side_letter(ui, letter, spec.color);
            let enabled = spec.locked.iter().any(|locked| !locked);
            let taken = state.taken_everywhere(spec.side, spec.locked);
            let response = ui.interact(
                cell.union(letter_rect),
                egui::Id::unique(("merge-side", side_slot(spec.side))),
                if enabled {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            );
            paint_check(ui, cell, taken, spec.color, enabled && response.hovered());
            if enabled && response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let response = crate::icons::accessible(
                response,
                egui::Role::CheckBox,
                Some(taken == Taken::All),
                &format!("Take all of {letter}"),
            )
            .on_hover_text(if !enabled {
                "Every conflict was edited by hand in the output; discard the edits to pick lines again".to_string()
            } else if taken == Taken::All {
                format!("Remove all of {letter} from the output")
            } else {
                format!("Add all of {letter} to the output, after what is there. Tick A and B to keep both, in the order you tick them")
            });
            if response.clicked() {
                events.toggle_side = Some(spec.side);
            }
            ui.add_space(6.0);
            if taken == Taken::All
                && let Some(first) = state.order_everywhere(spec.side, spec.locked)
            {
                ui.label(
                    egui::RichText::new(if first { "1st" } else { "2nd" })
                        .size(12.0)
                        .color(text_primary()),
                );
                ui.add_space(2.0);
            }
            // "Commit abc on main": the branch gets the side's colour, like a ref label.
            let (commit, joiner, place) = match spec.label.rsplit_once(" on ") {
                Some((commit, place)) => (commit, "on", Some(place)),
                None => match spec.label.rsplit_once(" from ") {
                    Some((commit, place)) => (commit, "from", Some(place)),
                    None => (spec.label, "", None),
                },
            };
            // The commit keeps its full width if it can; the branch takes what is left,
            // shortened, and is left out when not even a few characters would fit.
            let body = egui::TextStyle::Body.resolve(ui.style());
            let spacing = ui.spacing().item_spacing.x;
            let commit_width = crate::fit::text_width(ui, commit, body.clone());
            if commit_width > ui.available_width() {
                ui.add(
                    egui::Label::new(egui::RichText::new(commit).color(text_primary())).truncate(),
                )
                .on_hover_text(spec.label);
            } else {
                ui.label(egui::RichText::new(commit).color(text_primary()))
                    .on_hover_text(spec.label);
                if let Some(place) = place {
                    let joiner_width = crate::fit::text_width(ui, joiner, body.clone()) + spacing;
                    let room = ui.available_width() - joiner_width;
                    if room >= 40.0 {
                        ui.label(egui::RichText::new(joiner).color(Color32::GRAY));
                        crate::fit::chip_within(
                            ui,
                            None,
                            place,
                            spec.color,
                            body,
                            ui.available_width(),
                        );
                    }
                }
            }
        },
    );
}

/// A tick: an outline, filled green with a tick once taken, a dash when only some lines are.
fn paint_check(ui: &Ui, cell: egui::Rect, taken: Taken, color: Color32, hovered: bool) {
    let check = egui::Rect::from_center_size(cell.center(), vec2(14.0, 14.0));
    if taken == Taken::Nothing {
        ui.painter().rect_stroke(
            check,
            CornerRadius::same(3),
            Stroke::new(
                1.2,
                if hovered {
                    text_bright()
                } else {
                    color.linear_multiply(0.9)
                },
            ),
            egui::epaint::StrokeKind::Inside,
        );
        return;
    }
    ui.painter()
        .rect_filled(check, CornerRadius::same(3), diff_add());
    ui.painter().text(
        check.center(),
        egui::Align2::CENTER_CENTER,
        if taken == Taken::All { "✓" } else { "–" },
        FontId::proportional(12.0),
        text_on(diff_add()),
    );
}

/// The band behind a conflict's rows and the side's colour along its left edge.
fn paint_block_row(ui: &Ui, rect: egui::Rect, color: Color32, strength: f32) {
    ui.painter()
        .rect_filled(rect, CornerRadius::same(0), color.linear_multiply(strength));
    let bar = egui::Rect::from_min_size(rect.min, vec2(ACCENT_BAR_WIDTH, rect.height()));
    ui.painter().rect_filled(bar, CornerRadius::same(0), color);
}

/// The row above a conflict's lines: the tick of the whole side for this conflict alone. Ticking
/// both sides keeps both, in the order they were ticked.
fn block_header_cell(
    ui: &mut Ui,
    state: &ConflictEditorState,
    spec: &PaneSpec<'_>,
    conflict: usize,
    events: &mut PaneEvents,
) {
    ui.spacing_mut().item_spacing.x = 0.0;
    let row_rect = ui.max_rect();
    paint_block_row(
        ui,
        row_rect,
        spec.color,
        if conflict == spec.active { 0.34 } else { 0.18 },
    );
    let locked = spec.locked.get(conflict).copied().unwrap_or(false);
    let response = ui.interact(
        row_rect,
        egui::Id::unique(("merge-block", side_slot(spec.side), conflict)),
        if locked {
            egui::Sense::hover()
        } else {
            egui::Sense::click()
        },
    );
    ui.add_space(ACCENT_BAR_WIDTH + 2.0 + LINE_NUMBER_WIDTH);
    let (cell, _) =
        ui.allocate_exact_size(vec2(SELECT_WIDTH, spec.row_height), egui::Sense::hover());
    let taken = state.taken(conflict, spec.side);
    paint_check(ui, cell, taken, spec.color, response.hovered());
    ui.add_space(4.0);

    let letter = side_name(spec.side);
    let lines = state.side_lines(conflict, spec.side).len();
    let mut text = format!(
        "Conflict {}: {}",
        conflict + 1,
        match lines {
            0 => "no lines".to_string(),
            1 => "1 line".to_string(),
            lines => format!("{lines} lines"),
        }
    );
    let shared = state.shared_lines(conflict);
    if shared > 0 {
        text.push_str(&format!(", {shared} alike"));
    }
    match state.goes_first(conflict, spec.side) {
        Some(true) => text.push_str("  ·  1st in the output"),
        Some(false) => text.push_str("  ·  2nd in the output"),
        None => {}
    }
    ui.add(
        egui::Label::new(egui::RichText::new(text).size(12.0).color(text_primary()))
            .selectable(false)
            .extend(),
    );

    if response.hovered() && !locked {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let response = crate::icons::accessible(
        response,
        egui::Role::CheckBox,
        Some(taken == Taken::All),
        &format!("{letter} conflict {}", conflict + 1),
    )
    .on_hover_text(if locked {
        "This conflict was edited by hand in the output; discard the edits to pick its lines again"
    } else if taken == Taken::All {
        "Remove all of this side from the output"
    } else {
        "Add all of this side to the output, after what is already there"
    });
    if response.clicked() {
        events.toggle_block = Some((conflict, spec.side));
    }
}

/// The conflicts out of `count` that `locked` leaves pickable.
fn unlocked(count: usize, locked: &[bool]) -> impl Iterator<Item = usize> + '_ {
    (0..count).filter(|conflict| !locked.get(*conflict).copied().unwrap_or(false))
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Current => "A",
        Side::Incoming => "B",
    }
}

fn pane_cell(
    ui: &mut Ui,
    state: &ConflictEditorState,
    spec: &PaneSpec<'_>,
    row: usize,
    conflict: Option<usize>,
    line: Option<&PaneLine>,
    events: &mut PaneEvents,
) {
    // Every column has an exact width, so the default gap would shift text sideways.
    ui.spacing_mut().item_spacing.x = 0.0;
    let row_rect = ui.max_rect();
    if let Some(conflict) = conflict {
        let strength = match (
            conflict == spec.active,
            line.is_some_and(|line| line.shared),
        ) {
            (true, false) => 0.20,
            (false, false) => 0.09,
            (true, true) => 0.08,
            (false, true) => 0.04,
        };
        paint_block_row(ui, row_rect, spec.color, strength);
    }
    ui.add_space(ACCENT_BAR_WIDTH + 2.0);
    let Some(line) = line else {
        return;
    };

    let line_ref = LineRef {
        side: spec.side,
        index: line.index_in_conflict,
    };
    let selected = conflict.is_some_and(|conflict| state.is_selected(conflict, line_ref));

    fixed_cell(
        ui,
        LINE_NUMBER_WIDTH,
        spec.row_height,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let number = if line.placeholder {
                String::new()
            } else {
                format!("{:>4}", line.number)
            };
            ui.label(egui::RichText::new(number).monospace().color(Color32::GRAY));
        },
    );

    // The tick: the whole row of a conflict's line answers, not only the box.
    let locked =
        conflict.is_some_and(|conflict| spec.locked.get(conflict).copied().unwrap_or(false));
    let (cell, _) =
        ui.allocate_exact_size(vec2(SELECT_WIDTH, spec.row_height), egui::Sense::hover());
    ui.add_space(4.0);

    if line.placeholder {
        ui.label(
            egui::RichText::new("(no lines on this side)")
                .italics()
                .color(Color32::GRAY),
        );
    } else {
        let text = line.text.trim_end_matches(['\r', '\n']);
        if let Some(found) = state.find.shown(FindZone::Pane(spec.side)) {
            let (left, rows) = (ui.cursor().left(), row_rect.y_range());
            match_rects(
                found,
                row,
                &drawn_line(text),
                left,
                rows,
                spec.char_width,
                |rect, fill| {
                    ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
                },
            );
        }
        let color = match (selected, line.shared) {
            (true, _) => text_bright(),
            (false, true) => text_muted(),
            (false, false) => text_primary(),
        };
        ui.add(egui::Label::new(egui::RichText::new(text).monospace().color(color)).extend());
    }

    if let Some(conflict) = conflict {
        let response = ui.interact(
            row_rect,
            egui::Id::unique((
                "merge-line",
                side_slot(spec.side),
                conflict,
                line.index_in_conflict,
            )),
            if locked {
                egui::Sense::hover()
            } else {
                egui::Sense::click()
            },
        );
        let hovered = response.hovered();
        paint_check(
            ui,
            cell,
            if selected { Taken::All } else { Taken::Nothing },
            spec.color,
            hovered,
        );
        if hovered && !locked {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let response = crate::icons::accessible(
            response,
            egui::Role::CheckBox,
            Some(selected),
            &format!(
                "{} line {}",
                side_name(spec.side),
                if line.placeholder {
                    "(empty)".to_string()
                } else {
                    line.number.to_string()
                }
            ),
        );
        let response = if locked {
            response.on_hover_text("This conflict was edited by hand in the output; discard the edits to pick its lines again")
        } else {
            response
        };
        if response.clicked() {
            events.toggle_line = Some((conflict, line_ref));
        }
    }
}

fn output_text_id() -> egui::Id {
    egui::Id::unique("merge-output-text")
}

/// While the list of words is open it has the keys it uses, before the text box sees them.
fn take_completion_keys(ui: &Ui, state: &mut ConflictEditorState, text_id: egui::Id) {
    if state.completion.is_none() {
        return;
    }
    let caret = ui.input_mut(|input| {
        let mut caret = None;
        input.events.retain(|event| match event {
            egui::Event::Key {
                key, pressed: true, ..
            } if Completion::uses_key(*key) => {
                caret = Completion::take_key(&mut state.completion, *key, &mut state.proposal)
                    .or(caret);
                false
            }
            _ => true,
        });
        caret
    });
    if let Some(at) = caret {
        set_caret(ui.ctx(), text_id, at);
    }
}

/// The output as an editable code editor. Each line keeps the colour and letter of where it came
/// from (A, B, common, or typed by hand) and unresolved conflicts are marked in the gutter.
fn render_output_editor(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    layout: &OutputLayout,
    height: f32,
    focus_lines: Option<(usize, usize, u8)>,
) {
    let gutter_width = ORIGIN_WIDTH + LINE_NUMBER_WIDTH + 8.0;
    let font: FontId = egui::TextStyle::Monospace.resolve(ui.style());
    // What the editor measured; the font's own height can be a fraction off, too much over a
    // long file.
    let char_width = monospace_char_width(ui);
    let mut line_height = state.output_sync.line_height;
    if line_height <= 0.0 {
        line_height = ui.fonts_mut(|fonts| fonts.row_height(&font));
    }
    // As in the panes: offsets are set here, and the rubber band would spring back from them.
    ui.spacing_mut().scroll.kinetic.rubber_band = false;
    let mut scroll = egui::ScrollArea::both()
        .id_salt("merge-output-editor")
        .auto_shrink([false, false])
        .max_height(height);
    let panes_moved = state.output_sync.panes_moved;
    let followed_x = std::mem::take(&mut state.output_sync.panes_moved_x);
    if followed_x {
        scroll = scroll.horizontal_scroll_offset(output_x_for(state.pane_scroll_x));
    }
    if let Some((first, count, _)) = focus_lines {
        // The active conflict's lines (or where an unresolved one would go) in the middle.
        let middle = (first as f32 + count as f32 / 2.0) * line_height;
        scroll = scroll.vertical_scroll_offset((middle - height / 2.0).max(0.0));
    } else if state.output_sync.output_reveal != (None, None) {
        let (y, x) = std::mem::take(&mut state.output_sync.output_reveal);
        if let Some(y) = y {
            scroll = scroll.vertical_scroll_offset(y);
        }
        if let Some(x) = x {
            scroll = scroll.horizontal_scroll_offset(x);
        }
    } else if panes_moved > 0.0 {
        let sync = &mut state.output_sync;
        sync.off_by *= (-panes_moved / height.max(1.0)).exp();
        let at_an_end = state.pane_scroll_y <= 0.5 || state.pane_scroll_y >= sync.pane_range - 0.5;
        if at_an_end {
            sync.off_by = 0.0;
        }
        let off_by = sync.off_by;
        scroll = scroll
            .vertical_scroll_offset(output_y_for(state, layout, state.pane_scroll_y) + off_by);
    }
    let shown = scroll.show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let backgrounds = ui.painter().add(egui::Shape::Noop);
        let available = ui.available_width();
        ui.horizontal_top(|ui| {
            let line_count = layout.origins.len().max(1);
            let (gutter, _) = ui.allocate_exact_size(
                vec2(gutter_width, line_count as f32 * line_height),
                egui::Sense::hover(),
            );
            let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                let job = egui::text::LayoutJob::simple(
                    text.as_str().to_owned(),
                    font.clone(),
                    text_primary(),
                    f32::INFINITY,
                );
                ui.fonts_mut(|fonts| fonts.layout_job(job))
            };
            let text_id = output_text_id();
            take_completion_keys(ui, state, text_id);
            if std::mem::take(&mut state.fresh_output) {
                ui.data_mut(|data| data.remove::<egui::text_edit::TextEditState>(text_id));
            }
            let output = egui::TextEdit::multiline(&mut state.proposal)
                .id(text_id)
                .code_editor()
                .frame(Frame::NONE)
                .desired_width(f32::INFINITY)
                .min_size(vec2((available - gutter_width).max(100.0), height - 4.0))
                .layouter(&mut layouter)
                .show(ui);
            let _ = crate::icons::accessible(
                output.response.response.clone(),
                egui::Role::MultilineTextInput,
                None,
                "Merge output",
            );
            if output.response.changed() {
                // Typing invalidates where unresolved conflicts sat; the layout is rebuilt next frame.
                ui.ctx().request_repaint();
            }
            show_completion(ui, &mut state.completion, &mut state.proposal, &output, text_id.with("completion"), text_id);

            // Ctrl+F starts from the text selected here, when it is part of a line.
            if std::mem::take(&mut state.find.view.find.prefill)
                && let Some(range) = output.cursor_range.map(|range| range.as_sorted_char_range())
                && !range.is_empty()
            {
                let selected: String =
                    state.proposal.chars().skip(range.start.0).take(range.end.0 - range.start.0).collect();
                if !selected.contains('\n') {
                    state.find.view.find.query = selected;
                }
            }

            // Gutter and per-line tint from the rows the editor laid out.
            let galley = &output.galley;
            if !galley.rows.is_empty() {
                state.output_sync.line_height = galley.rect.height() / galley.rows.len() as f32;
            }
            let mut shapes = Vec::new();
            let full_right = output.text_clip_rect.right().max(ui.max_rect().right());
            let row_y = |index: usize| -> Option<(f32, f32)> {
                galley.rows.get(index).map(|row| {
                    let rect = row.rect();
                    (output.galley_pos.y + rect.min.y, output.galley_pos.y + rect.max.y)
                })
            };
            // Only the rows in view: a long output has tens of thousands.
            let visible = ui.clip_rect();
            let first = galley
                .rows
                .partition_point(|row| output.galley_pos.y + row.rect().max.y < visible.top());
            for (index, origin) in layout.origins.iter().enumerate().skip(first) {
                let Some((top, bottom)) = row_y(index) else { break };
                if top > visible.bottom() {
                    break;
                }
                let (fill, letter, color) = match origin {
                    Origin::Side(Side::Current) => (Some(current_color()), "A", current_color()),
                    Origin::Side(Side::Incoming) => (Some(incoming_color()), "B", incoming_color()),
                    Origin::Manual => (None, "✎", Color32::GRAY),
                    Origin::Ai(confidence) => (Some(ai_color(*confidence)), "AI", ai_color(*confidence)),
                    Origin::Unresolved(_) => (Some(unresolved_color()), "", Color32::GRAY),
                    Origin::Common => (None, "", Color32::GRAY),
                };
                if let Some(fill) = fill {
                    shapes.push(egui::Shape::rect_filled(
                        egui::Rect::from_min_max(egui::pos2(gutter.left(), top), egui::pos2(full_right, bottom)),
                        CornerRadius::same(0),
                        fill.linear_multiply(0.16),
                    ));
                }
                if let Some(found) = state.find.shown(FindZone::Output)
                    && let Some(line) = state.find.lines.get(index).and_then(|line| state.find.text.get(line.clone()))
                {
                    let text = drawn_line(line);
                    let rows = egui::Rangef::new(top, bottom);
                    match_rects(found, index, &text, output.galley_pos.x, rows, char_width, |rect, fill| {
                        shapes.push(egui::Shape::rect_filled(rect, CornerRadius::ZERO, fill));
                    });
                }
                let mid = (top + bottom) / 2.0;
                if !letter.is_empty() {
                    ui.painter().text(
                        egui::pos2(gutter.left() + ORIGIN_WIDTH / 2.0, mid),
                        egui::Align2::CENTER_CENTER,
                        letter,
                        FontId::monospace(12.0),
                        color,
                    );
                }
                ui.painter().text(
                    egui::pos2(gutter.left() + ORIGIN_WIDTH + LINE_NUMBER_WIDTH, mid),
                    egui::Align2::RIGHT_CENTER,
                    format!("{}", index + 1),
                    font.clone(),
                    Color32::GRAY,
                );
            }
            for (line, conflict) in &layout.unresolved {
                let Some((top, bottom)) = row_y(*line) else { continue };
                if bottom < visible.top() || top > visible.bottom() {
                    continue;
                }
                let badge = ui.painter().text(
                    egui::pos2(gutter.left() + ORIGIN_WIDTH / 2.0, (top + bottom) / 2.0),
                    egui::Align2::CENTER_CENTER,
                    "!",
                    FontId::monospace(12.0),
                    unresolved_color(),
                );
                let hint = egui::Rect::from_min_size(
                    egui::pos2(gutter.left(), top),
                    vec2(gutter_width, (bottom - top).max(badge.height())),
                );
                ui.interact(hint, ui.scope_id().with(("unresolved", conflict)), egui::Sense::hover())
                    .on_hover_text(format!(
                        "Conflict {} is unresolved: pick lines from A or B, or edit its lines here and remove the conflict markers",
                        conflict + 1
                    ));
            }
            ui.painter().set(backgrounds, egui::Shape::Vec(shapes));
        });
    });

    let output_y = shown.state.clamped_offset().y;
    state.find.zones[2] = Some(shown.inner_rect);
    let sync = &mut state.output_sync;
    sync.output_view = shown.inner_rect.size();
    sync.output_range = (shown.content_size.y - shown.inner_rect.height()).max(0.0);
    let output_x = shown.state.clamped_offset().x;
    let range_x = (shown.content_size.x - shown.inner_rect.width()).max(0.0);
    // Pushed back by a shorter text: nobody scrolled, and the panes stay where they are.
    let narrowed = range_x < sync.output_range_x - 0.5 && output_x >= range_x - 0.5;
    if !followed_x && !narrowed && (output_x - sync.output_x).abs() > 0.5 {
        sync.pane_target_x = Some(pane_x_for(output_x));
        ui.ctx().request_repaint();
    }
    sync.output_x = output_x;
    sync.output_range_x = range_x;
    let moved = (output_y - sync.output_y).abs();
    let same_text = sync.output_lines == layout.origins.len();
    let resized = (height - std::mem::replace(&mut sync.output_height, height)).abs() > 0.5;
    sync.output_y = output_y;
    sync.output_lines = layout.origins.len();
    if focus_lines.is_some() || !same_text || resized {
        // A jump to a conflict, a pick or a new size: nobody scrolled, but the two no longer agree.
        sync.off_by_stale = true;
    } else if panes_moved > 0.0 {
        // The output followed.
    } else if moved > 0.5 {
        sync.off_by *= (-moved / height.max(1.0)).exp();
        let at_an_end = output_y <= 0.5 || output_y >= sync.output_range - 0.5;
        if at_an_end {
            sync.off_by = 0.0;
        }
        let off_by = sync.off_by;
        state.output_sync.pane_target = Some(pane_y_for(state, layout, output_y - off_by));
        ui.ctx().request_repaint();
    } else if sync.off_by_stale {
        sync.off_by_stale = false;
        let pane_y = state.pane_scroll_y;
        let off_by = output_y - output_y_for(state, layout, pane_y);
        state.output_sync.off_by = off_by;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versions(working: &str) -> ConflictVersions {
        ConflictVersions {
            base: None,
            current: None,
            incoming: None,
            working: Some(working.into()),
            working_error: None,
            whole_conflicts: None,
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
            versions(
                "<<<<<<< a\n1\n=======\n2\n>>>>>>> b\nmid\n<<<<<<< a\n3\n=======\n4\n>>>>>>> b\n",
            ),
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
            versions(
                "before\n<<<<<<< ours\nours\n=======\ntheirs\n>>>>>>> theirs\nunchanged\nafter\n",
            ),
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
        let path = "code/TC_5781002/TC_5781002_very_long_folder_name/sub/dir/with/a/really/long/path/file.c";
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
            text +=
                &format!("<<<<<<< ours\na{index}\n=======\nb{index}\n>>>>>>> theirs\nmid{index}\n");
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
            text += &format!(
                "<<<<<<< ours\n{name} a{index}\n=======\n{name} b{index}\n>>>>>>> theirs\n"
            );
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
            let shift = OUTPUT_TEXT_LEFT - PANE_TEXT_LEFT;
            let sync = &state.output_sync;
            assert!(
                (sync.output_x - state.pane_scroll_x - shift).abs() < 1.0,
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
    fn an_output_narrower_than_the_panes_never_pushes_them_back() {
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
        assert_eq!(state.output_sync.output_x, 0.0, "nothing to scroll there");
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
        assert_eq!(state.output_sync.output_x, 0.0, "the wide line is gone");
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
        assert!(
            state.pane_scroll_y > before.0 + 5.0 && state.output_sync.output_y > before.1 + 5.0
        );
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

    fn low(number: usize, text: &str) -> AiResolution {
        AiResolution {
            number,
            text: Some(text.into()),
            summary: "A guess".into(),
            confidence: AiConfidence::Low,
        }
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

    #[test]
    fn renders_binary_conflict_without_text_markers() {
        let versions = ConflictVersions {
            base: None,
            current: None,
            incoming: None,
            working: None,
            working_error: Some("Binary file".into()),
            whole_conflicts: None,
        };
        let mut state = ConflictEditorState::new("image.png".into(), versions);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            assert!(render_conflict_merge(ui, &mut state).is_none());
        });
        output.textures_delta.clear();
    }
}
