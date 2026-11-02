use crate::theme::*;
use egui::{Color32, CornerRadius, FontId, Frame, Margin, Stroke, Ui, Vec2, vec2};
use ctrlgit_core::ops::ConflictVersions;
use ctrlgit_core::text_diff::{LineHunk, line_hunks};
use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictPiece {
    Context(String),
    Conflict {
        current: Vec<String>,
        base: Vec<String>,
        incoming: Vec<String>,
    },
}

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
    pending_pane_y: Option<f32>,
    /// Output lines `(first, count, frames left)` to centre. The request is repeated for a few
    /// frames: on the first one the scroll area does not know the content height yet and would
    /// clamp the scroll to the top.
    pending_output_lines: Option<(usize, usize, u8)>,
    needs_pane_sync: Option<f32>,
    pane_scroll_y: f32,
    needs_pane_sync_x: Option<f32>,
    pane_scroll_x: f32,
    /// Set until the output editor first draws. Every file shares its id, so the cursor and undo
    /// history the previous file left are dropped then; undo would bring back that file's text.
    fresh_output: bool,
    /// What the editor draws, derived once instead of on every frame (a long file has tens of
    /// thousands of lines): the position in `pieces` of each conflict, the rows both panes
    /// share and the length of the longest of their lines.
    conflict_pieces: Vec<usize>,
    rows: Arc<[AlignedRow]>,
    longest_line: usize,
    /// Per conflict and side (A, B), whether each line is picked: `choices` as a lookup.
    chosen: Vec<[Vec<bool>; 2]>,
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
}

impl ConflictEditorState {
    pub fn new(path: String, versions: ConflictVersions) -> Self {
        let mut pieces = versions
            .working
            .as_deref()
            .map(parse_conflict_pieces)
            .unwrap_or_default();
        let has_text_conflict = pieces
            .iter()
            .any(|piece| matches!(piece, ConflictPiece::Conflict { .. }));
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
            pending_pane_y: None,
            pending_output_lines: None,
            needs_pane_sync: None,
            pane_scroll_y: 0.0,
            needs_pane_sync_x: None,
            pane_scroll_x: 0.0,
            fresh_output: true,
            conflict_pieces: Vec::new(),
            rows: Arc::from(Vec::new()),
            longest_line: 0,
            chosen: Vec::new(),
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
        let rows = aligned_rows(&state);
        state.longest_line = rows
            .iter()
            .flat_map(|row| [row.current.as_ref(), row.incoming.as_ref()])
            .flatten()
            .map(|line| line.text.trim_end().chars().count())
            .max()
            .unwrap_or(0);
        state.rows = Arc::from(rows);
        state.rebuild_proposal();
        state.opened_proposal.clone_from(&state.proposal);
        state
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
            || self.choices.get(conflict).is_some_and(|choices| !choices.is_empty())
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
        self.current_layout().edited.get(conflict).copied().unwrap_or(false)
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

    /// An empty side is represented by its placeholder row, selectable as index 0.
    fn side_fully_chosen(&self, conflict: usize, side: Side) -> bool {
        self.chosen
            .get(conflict)
            .is_some_and(|sides| sides[side_slot(side)].iter().all(|picked| *picked))
    }

    fn side_all_chosen(&self, side: Side) -> bool {
        self.conflict_count() > 0
            && (0..self.conflict_count()).all(|conflict| self.side_fully_chosen(conflict, side))
    }

    fn choose_side(&mut self, active: usize, side: Side) {
        if self.is_locked(active) {
            return;
        }
        self.pick_side(active, side);
        self.apply_selections();
    }

    /// [`Self::choose_side`] without rebuilding the output, for picks made many at a time.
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

    /// Picks `side` for every conflict, except those whose lines were edited by hand.
    fn choose_side_everywhere(&mut self, side: Side) {
        let locked = self.current_layout().edited.clone();
        for conflict in 0..self.conflict_count() {
            if !locked.get(conflict).copied().unwrap_or(false) {
                self.pick_side(conflict, side);
            }
        }
        self.apply_selections();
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
        // The same as clicking "Take all" on that side, empty sides included.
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
        self.selections_version += 1;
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
            old_lines[cursor..range.start].iter().for_each(|line| output.push_str(line));
            lines.iter().for_each(|line| output.push_str(line));
            cursor = range.end;
        }
        old_lines[cursor..].iter().for_each(|line| output.push_str(line));
        self.proposal = output;
    }

    /// Brings `layout` up to date with the selections and the output text, which typing changes.
    fn refresh_layout(&mut self) {
        if self.layout_is_current() {
            return;
        }
        self.layout = output_layout(self);
        let mut text = self.layout_key.take().map(|(_, text)| text).unwrap_or_default();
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

pub fn parse_conflict_pieces(text: &str) -> Vec<ConflictPiece> {
    let mut pieces = Vec::new();
    let mut context = String::new();
    let mut current = Vec::new();
    let mut base = Vec::new();
    let mut incoming = Vec::new();
    let mut side = None;
    let mut has_base = false;

    for line in text.split_inclusive('\n') {
        let marker = line.trim_end_matches(['\r', '\n']);
        if side.is_none() && marker.starts_with("<<<<<<<") {
            if !context.is_empty() {
                pieces.push(ConflictPiece::Context(std::mem::take(&mut context)));
            }
            side = Some(0_u8);
            has_base = false;
        } else if side == Some(0) && marker.starts_with("|||||||") {
            side = Some(1);
            has_base = true;
        } else if side.is_some() && marker == "=======" {
            side = Some(2);
        } else if side == Some(2) && marker.starts_with(">>>>>>>") {
            pieces.push(ConflictPiece::Conflict {
                current: std::mem::take(&mut current),
                base: if has_base {
                    std::mem::take(&mut base)
                } else {
                    Vec::new()
                },
                incoming: std::mem::take(&mut incoming),
            });
            side = None;
            has_base = false;
        } else if let Some(active_side) = side {
            match active_side {
                0 => current.push(line.to_string()),
                1 => base.push(line.to_string()),
                _ => incoming.push(line.to_string()),
            }
        } else {
            context.push_str(line);
        }
    }

    if side.is_some() {
        context.push_str("<<<<<<< ");
        for line in current {
            context.push_str(&line);
        }
        if has_base {
            context.push_str("||||||| \n");
            for line in base {
                context.push_str(&line);
            }
        }
        context.push_str("=======\n");
        for line in incoming {
            context.push_str(&line);
        }
        if !context.is_empty() {
            pieces.push(ConflictPiece::Context(context));
        }
    } else if !context.is_empty() {
        pieces.push(ConflictPiece::Context(context));
    }

    pieces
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
    block_start: bool,
    placeholder: bool,
}

/// One row shared by both panes. Inside a conflict the shorter side gets empty
/// rows, so the same conflict starts at the same height in A and B.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AlignedRow {
    conflict: Option<usize>,
    current: Option<PaneLine>,
    incoming: Option<PaneLine>,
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
                    rows.push(AlignedRow {
                        conflict: None,
                        current: Some(PaneLine {
                            text: line.to_string(),
                            number: current_number,
                            index_in_conflict: 0,
                            block_start: false,
                            placeholder: false,
                        }),
                        incoming: Some(PaneLine {
                            text: line.to_string(),
                            number: incoming_number,
                            index_in_conflict: 0,
                            block_start: false,
                            placeholder: false,
                        }),
                    });
                }
            }
            ConflictPiece::Conflict {
                current, incoming, ..
            } => {
                let height = current.len().max(incoming.len()).max(1);
                for index in 0..height {
                    let block_start = index == 0;
                    let current_line = match current.get(index) {
                        Some(text) => {
                            current_number += 1;
                            Some(PaneLine {
                                text: text.clone(),
                                number: current_number,
                                index_in_conflict: index,
                                block_start,
                                placeholder: false,
                            })
                        }
                        None if block_start => Some(PaneLine {
                            text: String::new(),
                            number: 0,
                            index_in_conflict: 0,
                            block_start,
                            placeholder: true,
                        }),
                        None => None,
                    };
                    let incoming_line = match incoming.get(index) {
                        Some(text) => {
                            incoming_number += 1;
                            Some(PaneLine {
                                text: text.clone(),
                                number: incoming_number,
                                index_in_conflict: index,
                                block_start,
                                placeholder: false,
                            })
                        }
                        None if block_start => Some(PaneLine {
                            text: String::new(),
                            number: 0,
                            index_in_conflict: 0,
                            block_start,
                            placeholder: true,
                        }),
                        None => None,
                    };
                    rows.push(AlignedRow {
                        conflict: Some(conflict_index),
                        current: current_line,
                        incoming: incoming_line,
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
                    for choice in state.choices.get(conflict_index).map(Vec::as_slice).unwrap_or_default() {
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
                return if end { hunk.after.end } else { hunk.after.start };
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
    OutputLayout {
        origins,
        unresolved,
        conflict_lines,
        edited,
        resolved_by_hand,
        typed_markers,
    }
}

#[derive(Default)]
struct PaneEvents {
    toggle_line: Option<(usize, LineRef)>,
    take_all: Option<Side>,
}

struct PaneSpec<'a> {
    side: Side,
    label: &'a str,
    color: Color32,
    width: f32,
    height: f32,
    row_height: f32,
    content_width: f32,
    /// Per conflict, whether its lines cannot be picked.
    locked: &'a [bool],
    active: usize,
    apply_y: Option<f32>,
    apply_x: Option<f32>,
}

/// A filled button in the style of the merge tool's toolbar ("Take all", "A only", ...).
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
fn side_letter(ui: &mut Ui, letter: &str, color: Color32) {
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
        let panes_height = ((ui.available_height() - 40.0) * 0.5).clamp(160.0, 560.0);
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
        if let Some(side) = events.take_all {
            state.choose_side_everywhere(side);
        }

        ui.add_space(6.0);
        state.refresh_layout();
        let active_locked = state.layout.edited.get(state.active_conflict).copied().unwrap_or(false);
        render_output_toolbar(ui, state, !active_locked);
        if state.has_manual_edits() {
            ui.horizontal(|ui| {
                ui.colored_label(
                    incoming_color(),
                    if active_locked {
                        "✎ This conflict was edited by hand: its A/B lines are locked so they do not overwrite your text."
                    } else {
                        "✎ Output edited by hand: the conflicts you typed in keep your text, the others can still be picked."
                    },
                );
                if ui.small_button("Discard edits").clicked() {
                    state.rebuild_proposal();
                }
            });
        }
        state.refresh_layout();
        let layout = std::mem::take(&mut state.layout);
        let output_height = ui.available_height().max(140.0);
        let focus_lines = state.pending_output_lines.take();
        if let Some((first, count, frames)) = focus_lines {
            if frames > 1 {
                state.pending_output_lines = Some((first, count, frames - 1));
                ui.ctx().request_repaint();
            }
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
    });

    action
}

/// File name, conflict count and the file-level actions, like the merge tool's title bar.
fn render_header(ui: &mut Ui, state: &ConflictEditorState, action: &mut Option<ConflictMergeAction>) {
    let count = state.conflict_count();
    crate::fit::row_with_trailing(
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
                    format!("Resolve this file in {tool}; when it closes, the file is marked resolved if no conflict markers are left"),
                ),
                (None, _) => (
                    "Open in merge tool".to_string(),
                    "No merge tool found: choose one in Settings → General → Merge Tool".to_string(),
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
            let (badge, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
            crate::icons::paint_file_status(ui.painter(), badge, "C");
            let count_text = (count > 0).then(|| {
                format!("({} conflict{})", count, if count == 1 { "" } else { "s" })
            });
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
                    ui.add(egui::Label::new(egui::RichText::new(&state.path).strong().size(15.0)).truncate())
                        .on_hover_text(&state.path);
                },
            );
            if let Some(text) = count_text {
                ui.label(egui::RichText::new(text).color(conflict()));
            }
        },
    );
}

/// "Output", the conflict navigator and the per-conflict shortcuts.
fn render_output_toolbar(ui: &mut Ui, state: &mut ConflictEditorState, selections_enabled: bool) {
    let total = state.conflict_count();
    let active = state.active_conflict;
    let resolved = state.resolved_count();
    crate::fit::row_with_trailing(
        ui,
        "merge_tool_output_toolbar",
        170.0,
        |ui| {
            if ui
                .add_enabled(selections_enabled, egui::Button::new("Clear Selections"))
                .on_hover_text("Remove the lines picked for this conflict")
                .clicked()
            {
                state.clear_conflict(active);
            }
            if tool_button(ui, "B only", incoming_color(), selections_enabled)
                .on_hover_text("Resolve this conflict with B's lines")
                .clicked()
            {
                state.choose_side(active, Side::Incoming);
            }
            if tool_button(ui, "A only", current_color(), selections_enabled)
                .on_hover_text("Resolve this conflict with A's lines")
                .clicked()
            {
                state.choose_side(active, Side::Current);
            }
            ui.add_space(24.0);
            if ui
                .add_enabled(total > 1, egui::Button::new("▼"))
                .on_hover_text("Next conflict (after the last, the first)")
                .clicked()
            {
                state.step_conflict(true);
                ui.ctx().request_repaint();
            }
            if ui
                .add_enabled(total > 1, egui::Button::new("▲"))
                .on_hover_text("Previous conflict (before the first, the last)")
                .clicked()
            {
                state.step_conflict(false);
                ui.ctx().request_repaint();
            }
            ui.label(
                egui::RichText::new(format!("conflict {} of {}", active + 1, total))
                    .color(conflict()),
            );
        },
        |ui| {
            ui.label(egui::RichText::new("Output").size(17.0).color(text_primary()));
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("{resolved} of {total} resolved")).color(Color32::GRAY),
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

/// Allocates a cell of exactly `width` x `height`. `allocate_ui_with_layout` alone
/// only reserves the width its content uses, which breaks column alignment.
fn fixed_cell<R>(
    ui: &mut Ui,
    width: f32,
    height: f32,
    layout: egui::Layout,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.allocate_ui_with_layout(vec2(width, height), layout, |ui| {
        ui.set_min_width(width);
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
    let width = ((ui.available_width() - CELL_GAP) / 2.0).max(0.0);
    let inner_width = (width - 2.0 * f32::from(FRAME_MARGIN) - 2.0).max(0.0);
    let content_width = inner_width.max(longest * char_width + fixed_width);
    let apply_y = match state.pending_pane_y.take() {
        Some(y) => {
            // A pending focus supersedes any stale sync, which would otherwise scroll back.
            state.needs_pane_sync = None;
            Some(y)
        }
        None => state.needs_pane_sync.take(),
    };
    let apply_x = state.needs_pane_sync_x.take();
    let active = state.active_conflict;
    let labels = (state.current_label.clone(), state.incoming_label.clone());

    let mut offsets = (Vec2::ZERO, Vec2::ZERO);
    ui.horizontal_top(|ui| {
        let left = PaneSpec {
            side: Side::Current,
            label: &labels.0,
            color: current_color(),
            width,
            height,
            row_height,
            content_width,
            locked,
            active,
            apply_y,
            apply_x,
        };
        offsets.0 = render_pane(ui, state, rows, &left, events);
        ui.add_space(CELL_GAP);
        let right = PaneSpec {
            side: Side::Incoming,
            label: &labels.1,
            color: incoming_color(),
            ..left
        };
        offsets.1 = render_pane(ui, state, rows, &right, events);
    });

    // Both panes scroll together: whichever moved last drives the other one.
    let (left, right) = offsets;
    let previous = state.pane_scroll_y;
    let left_moved = (left.y - previous).abs() > 0.5;
    let driver = if left_moved { left.y } else { right.y };
    if (left.y - right.y).abs() > 0.5 {
        state.needs_pane_sync = Some(driver);
    }
    state.pane_scroll_y = driver;

    let previous_x = state.pane_scroll_x;
    let left_moved_x = (left.x - previous_x).abs() > 0.5;
    let driver_x = if left_moved_x { left.x } else { right.x };
    if (left.x - right.x).abs() > 0.5 {
        state.needs_pane_sync_x = Some(driver_x);
    }
    state.pane_scroll_x = driver_x;
}

fn render_pane(
    ui: &mut Ui,
    state: &ConflictEditorState,
    rows: &[AlignedRow],
    spec: &PaneSpec<'_>,
    events: &mut PaneEvents,
) -> Vec2 {
    let mut offset = Vec2::ZERO;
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
                            |ui| pane_cell(ui, state, spec, row.conflict, line, events),
                        );
                    }
                });
                offset = output.state.clamped_offset();
            });
        },
    );
    offset
}

/// "[A] Commit abc on main ........ Take all"
fn render_pane_header(
    ui: &mut Ui,
    state: &ConflictEditorState,
    spec: &PaneSpec<'_>,
    events: &mut PaneEvents,
) {
    let (letter, name) = match spec.side {
        Side::Current => ("A", "A"),
        Side::Incoming => ("B", "B"),
    };
    fixed_cell(
        ui,
        ui.available_width(),
        HEADER_HEIGHT,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            // "Take all" first, so the commit and branch get what is left and truncate.
            let taken = state.side_all_chosen(spec.side);
            let button = tool_button(
                ui,
                if taken { "✓ Taken" } else { "Take all" },
                diff_add(),
                !taken && spec.locked.iter().any(|locked| !locked),
            )
            .on_hover_text(format!("Resolve every conflict with {name}'s lines"));
            if button.clicked() {
                events.take_all = Some(spec.side);
            }
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                side_letter(ui, letter, spec.color);
                ui.add_space(6.0);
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
                    ui.add(egui::Label::new(egui::RichText::new(commit).color(text_primary())).truncate())
                        .on_hover_text(spec.label);
                } else {
                    ui.label(egui::RichText::new(commit).color(text_primary())).on_hover_text(spec.label);
                    if let Some(place) = place {
                        let joiner_width = crate::fit::text_width(ui, joiner, body.clone()) + spacing;
                        let room = ui.available_width() - joiner_width;
                        if room >= 40.0 {
                            ui.label(egui::RichText::new(joiner).color(Color32::GRAY));
                            crate::fit::chip_within(ui, None, place, spec.color, body, ui.available_width());
                        }
                    }
                }
            });
        },
    );
}

fn pane_cell(
    ui: &mut Ui,
    state: &ConflictEditorState,
    spec: &PaneSpec<'_>,
    conflict: Option<usize>,
    line: Option<&PaneLine>,
    events: &mut PaneEvents,
) {
    // Every column has an exact width, so the default gap would shift text sideways.
    ui.spacing_mut().item_spacing.x = 0.0;
    let row_rect = ui.max_rect();
    if let Some(conflict) = conflict {
        let strength = if conflict == spec.active { 0.20 } else { 0.09 };
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(0), spec.color.linear_multiply(strength));
        let bar = egui::Rect::from_min_size(row_rect.min, vec2(ACCENT_BAR_WIDTH, row_rect.height()));
        ui.painter().rect_filled(bar, CornerRadius::same(0), spec.color);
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

    // The line's checkbox: an outline, filled green with a tick once picked.
    let locked = conflict.is_some_and(|conflict| spec.locked.get(conflict).copied().unwrap_or(false));
    let (cell, response) = ui.allocate_exact_size(
        vec2(SELECT_WIDTH, spec.row_height),
        if conflict.is_some() && !locked {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    if let Some(conflict) = conflict {
        let check = egui::Rect::from_center_size(cell.center(), vec2(14.0, 14.0));
        let hovered = response.hovered();
        if selected {
            ui.painter().rect_filled(check, CornerRadius::same(3), diff_add());
            ui.painter().text(
                check.center(),
                egui::Align2::CENTER_CENTER,
                "✓",
                FontId::proportional(12.0),
                text_on(diff_add()),
            );
        } else {
            let stroke_color = if hovered { text_bright() } else { spec.color.linear_multiply(0.9) };
            ui.painter().rect_stroke(
                check,
                CornerRadius::same(3),
                Stroke::new(1.2, stroke_color),
                egui::epaint::StrokeKind::Inside,
            );
        }
        let response = crate::icons::accessible(
            response,
            egui::Role::CheckBox,
            Some(selected),
            &format!(
                "{} line {}",
                match spec.side {
                    Side::Current => "A",
                    Side::Incoming => "B",
                },
                if line.placeholder { "(empty)".to_string() } else { line.number.to_string() }
            ),
        )
        .on_hover_text(if locked {
            "This conflict was edited by hand in the output; discard the edits to pick its lines again"
        } else if selected {
            "Remove this line from the output"
        } else {
            "Add this line to the output"
        });
        if response.clicked() {
            events.toggle_line = Some((conflict, line_ref));
        }
    }
    ui.add_space(4.0);

    if line.placeholder {
        ui.label(
            egui::RichText::new("(no lines on this side)")
                .italics()
                .color(Color32::GRAY),
        );
        return;
    }

    let text = line.text.trim_end_matches(['\r', '\n']);
    let color = if selected { text_bright() } else { text_primary() };
    ui.add(egui::Label::new(egui::RichText::new(text).monospace().color(color)).extend());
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
    let scroll = egui::ScrollArea::both()
        .id_salt("merge-output-editor")
        .auto_shrink([false, false])
        .max_height(height);
    scroll.show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let backgrounds = ui.painter().add(egui::Shape::Noop);
        let available = ui.available_width();
        ui.horizontal_top(|ui| {
            let line_count = layout.origins.len().max(1);
            let (gutter, _) = ui.allocate_exact_size(
                vec2(gutter_width, line_count as f32 * monospace_row_height(ui)),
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
            let text_id = ui.make_persistent_id("merge-output-text");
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

            // Gutter and per-line tint from the rows the editor laid out.
            let galley = &output.galley;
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

            // Centre the active conflict's lines (or where an unresolved one would go).
            if let Some((first, count, _)) = focus_lines {
                let last_row = galley.rows.len().saturating_sub(1);
                let row_rect = |index: usize| {
                    galley.rows[index.min(last_row)].rect().translate(output.galley_pos.to_vec2())
                };
                if !galley.rows.is_empty() {
                    let block = row_rect(first).union(row_rect(first + count.saturating_sub(1)));
                    let block = egui::Rect::from_x_y_ranges(gutter.left()..=gutter.right(), block.y_range());
                    ui.scroll_to_rect(block, Some(egui::Align::Center));
                }
            }
        });
    });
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
        }
    }

    fn line(side: Side, index: usize) -> LineRef {
        LineRef { side, index }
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
        assert!(!editor.is_resolved(3), "both sides changed it: the user decides");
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
        assert_eq!(state.proposal, "before\n<<<<<<< A\nours\n=======\ntheirs\n>>>>>>> B\nafter\n");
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
        assert!(
            rows[1]
                .current
                .as_ref()
                .is_some_and(|line| line.block_start)
        );
        assert_eq!(rows[1].incoming.as_ref().map(|line| line.number), Some(2));
    }

    #[test]
    fn shorter_side_gets_empty_rows_so_blocks_start_at_the_same_row() {
        let state = ConflictEditorState::new(
            "file.txt".into(),
            versions("<<<<<<< ours\na\nb\n=======\nc\n>>>>>>> theirs\nend\n"),
        );
        let rows = aligned_rows(&state);

        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[0].current.as_ref().map(|l| l.text.as_str()),
            Some("a\n")
        );
        assert_eq!(
            rows[0].incoming.as_ref().map(|l| l.text.as_str()),
            Some("c\n")
        );
        assert_eq!(
            rows[1].current.as_ref().map(|l| l.text.as_str()),
            Some("b\n")
        );
        assert!(rows[1].incoming.is_none());
        assert_eq!(rows[2].conflict, None);
    }

    #[test]
    fn empty_side_shows_a_placeholder_on_the_block_start_row() {
        let state = ConflictEditorState::new(
            "file.txt".into(),
            versions("<<<<<<< ours\n=======\nc\n>>>>>>> theirs\n"),
        );
        let rows = aligned_rows(&state);

        assert!(
            rows[0]
                .current
                .as_ref()
                .is_some_and(|line| line.placeholder)
        );
        assert!(
            rows[0]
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
        assert!(!state.side_fully_chosen(0, Side::Incoming));

        state.choose_side(0, Side::Incoming);
        assert!(state.side_fully_chosen(0, Side::Incoming));
        assert!(state.completed[0]);
        assert_eq!(state.proposal, "before\nafter\n");
        let (rows, _) = output_rows(&state);
        assert!(
            rows.iter()
                .all(|row| !matches!(row.origin, Origin::Unresolved(_)))
        );

        state.toggle_line(0, line(Side::Incoming, 0));
        assert!(!state.side_fully_chosen(0, Side::Incoming));
        assert!(!state.completed[0]);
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
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(620.0, 600.0))),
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
        let (min, max) = pitches
            .iter()
            .fold((f32::MAX, f32::MIN), |(min, max), pitch| {
                (min.min(*pitch), max.max(*pitch))
            });
        // Text is positioned on whole pixels, so allow rounding; a row gap would add ~3px per row.
        assert!(
            max - min < 0.75,
            "block checkbox rows must share the pane row pitch: {pitches:?}"
        );
        assert!(
            pitches
                .iter()
                .all(|pitch| (pitch - row_height).abs() < 0.75),
            "pane rows must be stacked without gaps: pitches={pitches:?}, row height={row_height}"
        );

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

    #[test]
    fn output_marks_origin_and_reports_conflict_rows() {
        let mut state = ConflictEditorState::new(
            "file.txt".into(),
            versions("a\n<<<<<<< ours\nleft\n=======\nright\n>>>>>>> theirs\nz\n"),
        );
        let (rows, ranges) = output_rows(&state);
        assert_eq!(rows[1].origin, Origin::Unresolved(0));
        assert_eq!(ranges, vec![1..6]);

        state.choose_side(0, Side::Incoming);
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
        assert_eq!(state.proposal, "a\n<<<<<<< A\nleft\n=======\nright\n>>>>>>> B\nz\n");
        assert!(!state.has_manual_edits());
        assert_eq!(output_layout(&state).unresolved, vec![(1, 0)]);
        state.toggle_line(0, line(Side::Current, 0));
        assert_eq!(state.proposal, "a\nleft\nz\n");
        state.toggle_line(0, line(Side::Current, 0));
        assert_eq!(state.proposal, "a\n<<<<<<< A\nleft\n=======\nright\n>>>>>>> B\nz\n");
    }

    #[test]
    fn hand_edits_keep_the_origin_of_untouched_lines() {
        let mut state = ConflictEditorState::new(
            "file.txt".into(),
            versions("a\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\nb\n<<<<<<< ours\nz\n=======\nw\n>>>>>>> theirs\nc\n"),
        );
        state.choose_side(0, Side::Current);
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
        assert_eq!(&layout.origins[..4], &[Origin::Common, Origin::Manual, Origin::Manual, Origin::Common]);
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
        assert!(state.proposal.starts_with("a\nx\njjjj\nb\nw\nc\n<<<<<<< A\n"), "{:?}", state.proposal);
        assert!(!state.can_save());
        state.choose_side(2, Side::Current);
        assert_eq!(state.proposal, "a\nx\njjjj\nb\nw\nc\nm\nd\n");
        assert!(state.can_save());

        // Changing a picked line locks that conflict: picks there are ignored, "Take all"
        // skips it and the others still follow.
        state.proposal = state.proposal.replacen("x\n", "x edited\n", 1);
        assert!(state.is_locked(0) && !state.is_locked(1) && !state.is_locked(2));
        state.toggle_line(0, line(Side::Incoming, 0));
        assert_eq!(state.choices[0], vec![line(Side::Current, 0)]);
        state.choose_side_everywhere(Side::Incoming);
        assert_eq!(state.proposal, "a\nx edited\njjjj\nb\nw\nc\nn\nd\n");
        assert!(state.is_locked(0) && state.can_save());

        // Discarding the edits unlocks it.
        state.rebuild_proposal();
        assert!(!state.has_manual_edits() && !state.is_locked(0));
    }

    #[test]
    fn a_conflict_typed_by_hand_is_resolved_once_its_markers_are_gone() {
        let mut state = ConflictEditorState::new(
            "file.txt".into(),
            versions("a\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\nb\n<<<<<<< ours\nz\n=======\nw\n>>>>>>> theirs\nc\n"),
        );
        state.choose_side(1, Side::Current);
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
            versions("a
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
"),
        );
        state.refresh_layout();
        assert_eq!(state.layout, output_layout(&state));
        state.choose_side(0, Side::Incoming);
        state.refresh_layout();
        assert_eq!(state.layout, output_layout(&state));
        assert!(state.is_selected(0, line(Side::Incoming, 0)));
        assert!(!state.is_selected(0, line(Side::Current, 0)) && !state.is_selected(1, line(Side::Incoming, 0)));
        assert!(state.side_fully_chosen(0, Side::Incoming) && !state.side_all_chosen(Side::Incoming));

        state.choose_side_everywhere(Side::Current);
        let mut one_by_one = state.clone();
        for conflict in 0..2 {
            one_by_one.choose_side(conflict, Side::Current);
        }
        assert_eq!(state.proposal, one_by_one.proposal);
        assert!(state.side_all_chosen(Side::Current));

        // Typing changes the text without going through the selections.
        state.proposal.push_str("typed
");
        state.refresh_layout();
        assert_eq!(state.layout, output_layout(&state));
        assert_eq!(state.layout.origins.last(), Some(&Origin::Manual));
    }

    #[test]
    fn take_all_and_clear_update_every_conflict() {
        let mut state = ConflictEditorState::new(
            "file.txt".into(),
            versions(
                "<<<<<<< ours\none\n=======\nuno\n>>>>>>> theirs\nmid\n<<<<<<< ours\ntwo\n=======\ndos\n>>>>>>> theirs\n",
            ),
        );
        state.choose_side_everywhere(Side::Current);
        assert_eq!(state.proposal, "one\nmid\ntwo\n");
        assert!(state.completed.iter().all(|done| *done));
        assert!(state.side_all_chosen(Side::Current));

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
        state.choose_side(0, Side::Current);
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

        state.choose_side(0, Side::Incoming);
        assert_eq!(state.proposal, "");
        assert_eq!(state.delete_on_resolution, Some(false));
        draw(&mut state);

        state.choose_side_everywhere(Side::Incoming);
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
            });
        }

        type Action = fn(&mut ConflictEditorState);
        let actions: [Action; 10] = [
            |s| s.toggle_line(0, LineRef { side: Side::Current, index: 0 }),
            |s| s.toggle_line(0, LineRef { side: Side::Current, index: 1 }),
            |s| s.toggle_line(0, LineRef { side: Side::Incoming, index: 0 }),
            |s| s.toggle_line(0, LineRef { side: Side::Incoming, index: 1 }),
            |s| s.choose_side(0, Side::Current),
            |s| s.choose_side(0, Side::Incoming),
            |s| s.choose_side_everywhere(Side::Incoming),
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
            state.pending_output_lines.is_some_and(|(first, count, _)| (first, count) == (7, 5)),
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
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))),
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
        let mut text: String = (0..top).map(|line| format!("{name} top {line}\n")).collect();
        for index in 0..conflicts {
            for line in 0..20 {
                text += &format!("{name} context {index}.{line}\n");
            }
            text += &format!("<<<<<<< ours\n{name} a{index}\n=======\n{name} b{index}\n>>>>>>> theirs\n");
        }
        text + &(0..20).map(|line| format!("{name} bottom {line}\n")).collect::<String>()
    }

    /// What one frame of the editor showed.
    struct Drawn {
        /// How far the active conflict sits from the middle of the A pane, in rows.
        pane: f32,
        /// The same in the output.
        output: f32,
        /// Where the output's text starts on screen.
        output_text: egui::Pos2,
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
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1440.0, 900.0))),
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
            output_text: egui::Pos2::ZERO,
        };
        for clipped in &output.shapes {
            let egui::Shape::Text(shape) = &clipped.shape else { continue };
            let middle = clipped.clip_rect.center().y;
            if shape.galley.job.text == active && drawn.pane.is_infinite() {
                drawn.pane = (shape.pos.y + shape.galley.size().y / 2.0 - middle) / row_height;
            } else if shape.galley.job.text == state.proposal {
                drawn.output_text = shape.pos;
                // The middle of the conflict's lines (all of an unresolved one's markers).
                let last = line.end.max(line.start + 1) - 1;
                if let (Some(first), Some(last)) = (shape.galley.rows.get(line.start), shape.galley.rows.get(last)) {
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
        let mut short = ConflictEditorState::new("short".into(), versions(&long_conflict_file("short", 0, 1)));
        for _ in 0..30 {
            draw_frame(&ctx, &mut short, &mut time, Vec::new());
        }
        let mut long = ConflictEditorState::new("long".into(), versions(&long_conflict_file("long", 400, 3)));
        let frames: Vec<Drawn> =
            (0..120).map(|_| draw_frame(&ctx, &mut long, &mut time, Vec::new())).collect();
        let panes: Vec<f32> = frames.iter().map(|frame| frame.pane).collect();
        assert!(
            panes.iter().all(|offset| offset.abs() < 0.5),
            "the panes jump to the conflict and stay there: {panes:?}"
        );
        let output = frames.last().map(|frame| frame.output);
        assert!(output.is_some_and(|offset| offset.abs() < 0.5), "the output scrolls to it: {output:?}");

        // ▲ on the first conflict goes to the last one, centred the same way.
        long.step_conflict(false);
        assert_eq!(long.active_conflict, 2);
        let frames: Vec<Drawn> =
            (0..120).map(|_| draw_frame(&ctx, &mut long, &mut time, Vec::new())).collect();
        let last = frames.last().expect("drawn");
        assert!(
            last.pane.abs() < 0.5 && last.output.abs() < 0.5,
            "the last conflict is centred: pane {}, output {}",
            last.pane,
            last.output
        );
    }

    /// Every file shares the output editor's state, so undo in a newly opened file went back
    /// into the previous file's text, which saving would then have written.
    #[test]
    fn undo_in_the_output_stays_within_the_open_file() {
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let click = |state: &mut ConflictEditorState, time: &mut f64| {
            let at = draw_frame(&ctx, state, time, Vec::new()).output_text + vec2(4.0, 4.0);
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
        let mut first = ConflictEditorState::new("first".into(), versions(&long_conflict_file("first", 0, 1)));
        click(&mut first, &mut time);
        for _ in 0..3 {
            draw_frame(&ctx, &mut first, &mut time, vec![egui::Event::Text("typed ".into())]);
            for _ in 0..90 {
                draw_frame(&ctx, &mut first, &mut time, Vec::new());
            }
        }
        assert!(first.proposal.contains("typed typed typed"), "the click focused the output");

        let mut second = ConflictEditorState::new("second".into(), versions(&long_conflict_file("second", 0, 1)));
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
            assert!(!second.proposal.contains("first"), "undo brought back the other file: {}", second.proposal);
        }
    }

    #[test]
    fn conflict_arrows_wrap_around() {
        let mut state = ConflictEditorState::new("file.txt".into(), versions(&long_conflict_file("file", 0, 3)));
        state.step_conflict(false);
        assert_eq!(state.active_conflict, 2, "▲ on the first goes to the last");
        assert!(state.focus_request);
        state.step_conflict(true);
        assert_eq!(state.active_conflict, 0, "▼ on the last goes to the first");
        state.step_conflict(true);
        assert_eq!(state.active_conflict, 1);

        let mut single = ConflictEditorState::new("file.txt".into(), versions(&long_conflict_file("file", 0, 1)));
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
        };
        let mut state = ConflictEditorState::new("image.png".into(), versions);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            assert!(render_conflict_merge(ui, &mut state).is_none());
        });
        output.textures_delta.clear();
    }
}
