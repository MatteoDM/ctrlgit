//! The three-way merge tool: both sides of each conflict, picked line by line, and the
//! output they make, which can also be typed in. One module per part.

use super::code_editor::SyntaxColours;
use super::code_view::{
    CodeDocument, CodeViewState, FindAction, MarkKind, MatchKey, MatchList, RULER_W, RulerContent,
    RulerMark, RulerView, find_all, find_bar, find_bar_strip, find_match_bg, find_query_id,
    overview_ruler, reveal_offset,
};
use super::word_completion::{Completion, set_caret, show_completion};
use crate::theme::*;
use ctrlgit_core::ai::{AiConfidence, AiConflict, AiConflictRequest, AiDoubt, AiResolution};
use ctrlgit_core::ops::ConflictVersions;
use ctrlgit_core::text_diff::{LineHunk, line_hunks};
use egui::{Color32, CornerRadius, FontId, Frame, Margin, Stroke, Ui, Vec2, vec2};
use std::borrow::Cow;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

mod ai;
mod find;
mod layout;
mod render;
mod state;
#[cfg(test)]
mod tests;

use ai::*;
use find::*;
use layout::*;
pub use render::*;
use state::*;

pub use ctrlgit_core::conflict_text::{
    ConflictPiece, parse_conflict_pieces, parse_conflict_pieces_of_size,
};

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

/// Between the output's line numbers and its text, with a line halfway (review of the 0.32,
/// minor 5).
const OUTPUT_NUMBER_GAP: f32 = 12.0;

const OUTPUT_TEXT_LEFT: f32 = ORIGIN_WIDTH + LINE_NUMBER_WIDTH + OUTPUT_NUMBER_GAP + 4.0;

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
    /// The picks and the conflicts marked done as the file was opened (after any automatic
    /// picks): what *Reset Output* brings back.
    opened_picks: (Vec<Vec<LineRef>>, Vec<bool>),
    /// The lines of each conflict in `generated_proposal`.
    generated_ranges: Vec<Range<usize>>,
    pub versions: ConflictVersions,
    pub confirm_abort: bool,
    pub synthetic_conflict: bool,
    /// The file on disk had no conflict marker and was not side A when opened: resolved since
    /// git wrote it. The Output started from that text, with no side picked.
    disk_text: bool,
    pub delete_on_resolution: Option<bool>,
    pub current_label: String,
    pub incoming_label: String,
    /// The external merge tool's name, if one is configured or installed.
    pub external_tool: Option<String>,
    /// Set while the external merge tool is open on this file.
    pub external_running: bool,
    /// A conflict of this repository is being saved, a version of one kept, conflicts
    /// restarted, or this one marked resolved or replaced by the next
    /// (`CtrlGitApp::conflict_locked`): the buttons that keep a version, and Save, wait for it.
    /// Set by the app before each frame.
    pub version_running: bool,
    /// What runs writes or replaces this very conflict (`CtrlGitApp::conflict_being_written`):
    /// its picks and its Output stay as they are, since nothing done to them now would be
    /// written. Set by the app before each frame.
    pub being_written: bool,
    /// What this file's Saves wrote or write, the newest last: a Save after one whose `git add`
    /// git refused finds its own text on disk, never "another program's" (counter-review of
    /// the 0.34 phase 9b).
    pub saved_outputs: Vec<String>,
    /// Settings → AI Assistant turned Auto-resolve with AI off (or all of the AI): no button
    /// asks the AI. Set by the app before each frame.
    pub ai_off: bool,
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
    /// A's and B's lines as one text each, for their syntax colours.
    pane_texts: [PaneText; 2],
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
    /// *Reset Output*: ask, then put the file's Output back as it was when opened.
    ResetOutput,
}
