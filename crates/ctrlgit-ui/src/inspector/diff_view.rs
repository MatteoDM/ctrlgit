use super::code_view::*;
use crate::inspector::panel_kit;
use crate::syntax::{Highlights, SyntaxLine, colored_ranges, highlights};
use crate::theme::*;
#[cfg(test)]
use ctrlgit_core::inline_diff::inline_block_changes;
use ctrlgit_core::inline_diff::{MAX_BLOCK_CHARS, TO_LINE_END, inline_block_diff};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2,
};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffMode {
    Unified,
    SideBySide,
}

#[derive(Debug, Clone, Default)]
pub struct DiffSelectionState {
    /// The lines (hunk, line) the text selection or Ctrl+click multi-selection touches, which
    /// the stage, unstage and discard actions take; only in a working-tree diff.
    pub selected_lines: HashSet<(usize, usize)>,
    /// Lines toggled individually with Ctrl+click in a working-tree diff.
    pub picked_lines: HashSet<(usize, usize)>,
    /// How many of them are added or removed lines (what the actions change).
    pub selected_changes: usize,
    /// One of them is in a hunk that shows a character put for bytes that are not UTF-8
    /// ([`LinesOff`]).
    pub selected_other_bytes: bool,
    /// The caret, the selected text and the Ctrl+F search.
    pub view: CodeViewState,
    /// The change block (`0..blocks.len()`) the Previous/Next Change buttons stepped to,
    /// or the first change focused on open.
    pub active_change: Option<usize>,
    /// A pending Previous (`false`) or Next (`true`) Change step from the diff header.
    pub change_step: Option<bool>,
    /// Whether the diff has focused its first change block on first display.
    pub initial_focus: bool,
    /// Counts the changes of `picked_lines`.
    pub picked_version: u64,
    /// The selection, its gap rows, `picked_version` and layout `selected_lines` was derived
    /// from.
    selection_seen: Option<(Option<TextSelection>, Option<SelectionGaps>, u64, u64)>,
    /// Side by side, the rows with no line on the selection's side that its ends were dragged
    /// to, while the selection is still the one they were dragged with.
    gaps: Option<SelectionGaps>,
    /// The line at the top of the view, kept so that a new layout (another width with word
    /// wrap, wrap toggled, the other mode, the whole file, whitespace shown) opens on it.
    anchor: Option<ScrollAnchor>,
    /// The line in the new file corresponding to the active selection/caret or top visible line.
    pub active_file_line: Option<usize>,
    /// The lines of the file the selection covers, numbered on the old side and on the new
    /// one (1-based, inclusive): what a line history reads.
    pub file_lines: (Option<(u32, u32)>, Option<(u32, u32)>),
    /// The selection and layout `file_lines` was derived from.
    file_lines_seen: Option<(Option<TextSelection>, u64)>,
    /// Where the caret was placed on `active_file_line`, when that line is in the new file:
    /// the edit mode puts its caret on the same column.
    active_file_caret: Option<TextPos>,
    /// How far the text is scrolled sideways (the new side's, side by side).
    scroll_x: f32,
    /// A sideways offset to show on the next frame: where the editor left the file.
    restore_x: Option<f32>,
}

/// Side by side, where the ends of a selection are when the pointer left them on a row with no
/// line on its side (beside lines added or removed on the other): the row itself, which the
/// selection takes, rather than the line above it its caret is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SelectionGaps {
    selection: TextSelection,
    anchor: Option<usize>,
    caret: Option<usize>,
}

/// Where the view is scrolled, by line rather than by pixel: the line of the first row in view
/// (by its numbers, which stay the same in another diff of the file) and how far into it.
#[derive(Debug, Clone, Copy)]
struct ScrollAnchor {
    /// The layout it was taken from: a different one restores it.
    serial: u64,
    kind: LineKind,
    old_num: u32,
    new_num: u32,
    /// Points from the row's top to the view's top (negative over the banner above it), and
    /// the row's height then, to scale the part inside a row that now wraps differently.
    into: f32,
    row_h: f32,
    at_top: bool,
    /// How many lines the diff had: another count is another diff of the file (the whole file
    /// or the changes only, whitespace shown or not), not only another layout of the same one.
    lines: usize,
    /// The change block in view nearest its middle, by the numbers of its first line (which
    /// stay the same in another diff of the file): what another diff brings to the middle.
    focus: Option<(LineKind, u32, u32)>,
}

impl DiffSelectionState {
    /// For another diff: drops the selection (and the caret) and the change stepped to, and
    /// the next diff shown scrolls to its first change. The search stays.
    pub fn clear(&mut self) {
        self.clear_selection();
        self.active_change = None;
        self.change_step = None;
        self.initial_focus = false;
        self.anchor = None;
        // The line clicked was in the other diff, maybe of another file.
        self.active_file_line = None;
        self.active_file_caret = None;
        self.file_lines = (None, None);
        self.file_lines_seen = None;
    }

    /// Drops the selection (and the caret) of the diff on screen, which stays where it is
    /// scrolled: Esc, or the same diff read again after its lines were staged.
    pub fn clear_selection(&mut self) {
        self.selected_lines.clear();
        self.picked_lines.clear();
        self.selected_changes = 0;
        self.view.selection = None;
        self.view.dragging = None;
        self.selection_seen = None;
        self.gaps = None;
    }

    /// The gap rows of the selection on screen, unless it changed since (a key, a click).
    fn gaps(&self) -> Option<SelectionGaps> {
        self.gaps
            .filter(|g| Some(g.selection) == self.view.selection)
    }

    /// The line at the top of the view: its number in the new file (in the old one for a
    /// removed line).
    pub fn top_line(&self) -> Option<u32> {
        self.anchor.map(|a| {
            if a.kind == LineKind::Del {
                a.old_num
            } else {
                a.new_num
            }
        })
    }

    /// Returns the target line in the new/working file for seamless edit mode transition.
    pub fn target_file_line(&self) -> Option<usize> {
        self.active_file_line
            .or_else(|| self.top_line().map(|l| l as usize))
    }

    /// Where the edit mode puts its caret: [`Self::target_file_line`], on the column of the
    /// caret clicked there while it is still where it was clicked.
    pub fn edit_target(&self) -> Option<crate::inspector::code_editor::EditTarget> {
        let line = self.target_file_line()?;
        // Set only with `active_file_line`, which is then the line.
        let column = self
            .active_file_caret
            .filter(|at| self.view.selection.is_some_and(|s| s.caret == *at))
            .map(|at| at.col);
        Some(crate::inspector::code_editor::EditTarget { line, column })
    }

    /// Where the diff is scrolled, as the file editor counts it in the new file: the line at
    /// the top (a removed line counts as the new line after it), how far into it, and
    /// sideways. The edit mode opens there.
    pub fn file_spot(&self) -> Option<ScrollSpot> {
        let anchor = self.anchor?;
        let (line, into) = match anchor.kind {
            LineKind::Del => (anchor.new_num as usize, 0.0),
            _ => (
                anchor.new_num.saturating_sub(1) as usize,
                anchor.into.max(0.0),
            ),
        };
        Some(ScrollSpot {
            line,
            into,
            x: self.scroll_x,
        })
    }

    /// Scrolls the diff on its next frame to `spot`'s line of the new file (or the first one
    /// after it the diff shows) and sideways as `spot`: where the edit mode left the file.
    pub fn show_file_spot(&mut self, spot: ScrollSpot) {
        self.anchor = Some(ScrollAnchor {
            // No layout has this serial: the next one scrolls to the line.
            serial: u64::MAX,
            kind: LineKind::Context,
            old_num: 0,
            new_num: spot.line as u32 + 1,
            into: spot.into,
            row_h: editor_row_height(),
            at_top: false,
            lines: 0,
            focus: None,
        });
        self.restore_x = Some(spot.x);
    }

    /// Steps to the next (`forward = true`) or previous (`forward = false`) change block,
    /// wrapping around at the ends of the file.
    pub fn step_change(&mut self, forward: bool) {
        self.change_step = Some(forward);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffAction {
    StageSelectedLines,
    DiscardSelectedLines,
    UnstageSelectedLines,
    StageHunk(usize),
    DiscardHunk(usize),
    UnstageHunk(usize),
    ClearSelection,
    /// Show the history of the lines selected (`git log -L`).
    ShowLineHistory,
    /// Show the changes of whitespace at the start and end of lines again.
    ShowWhitespaceChanges,
}

/// How the diff view shows the diff.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffViewOptions {
    pub word_wrap: bool,
    /// Leave whitespace at the start and end of lines out of the changed-text tint (the diff
    /// itself was already read without those changes).
    pub ignore_trim_whitespace: bool,
    /// The diff is empty only because its changes of whitespace at the start and end of lines
    /// are hidden.
    pub whitespace_only_hidden: bool,
    /// The lines and hunks of this working-tree diff that are not staged, unstaged nor
    /// discarded: the buttons are drawn off and say why on hover.
    pub lines_off: Option<LinesOff>,
}

/// Why single lines and hunks of a file that is not UTF-8 are not staged, unstaged nor discarded:
/// the patch would write the text shown, which is not the file's bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinesOff {
    pub why: &'static str,
    /// In every hunk (the text shown is converted from another encoding), or only in those that
    /// show a character put for bytes that are not UTF-8: the others are the file's own.
    pub everywhere: bool,
}

impl LinesOff {
    /// Why the hunk is off, `other_bytes` being whether it shows such a character.
    fn why(self, other_bytes: bool) -> Option<&'static str> {
        (self.everywhere || other_bytes).then_some(self.why)
    }
}

/// What an empty diff shows instead of its lines.
fn empty_diff_message(options: DiffViewOptions) -> &'static str {
    if options.whitespace_only_hidden {
        "Only whitespace changes at the start or end of lines (hidden)."
    } else {
        "Binary file or no differences."
    }
}

/// What a diff with headers but no lines changed says instead: a file renamed or copied as it
/// was, its mode alone changed, or a binary file. `None` when it has lines to show.
pub fn header_only_message(diff_text: &str) -> Option<String> {
    if diff_text.lines().any(|line| line.starts_with("@@")) {
        return None;
    }
    let value = |prefix: &str| {
        diff_text
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .map(str::trim)
    };
    let mut said = Vec::new();
    if let (Some(from), Some(to)) = (value("rename from "), value("rename to ")) {
        said.push(format!("Renamed from '{from}' to '{to}'"));
    } else if let (Some(from), Some(to)) = (value("copy from "), value("copy to ")) {
        said.push(format!("Copied from '{from}' to '{to}'"));
    }
    if let (Some(old), Some(new)) = (value("old mode "), value("new mode ")) {
        said.push(format!("mode changed from {old} to {new}"));
    }
    if diff_text
        .lines()
        .any(|line| line.starts_with("Binary files "))
    {
        said.push("binary content changed".to_string());
    } else if !said.is_empty() {
        said.push("the content is unchanged".to_string());
    }
    if said.is_empty() {
        return None;
    }
    let mut text = said.join("; ");
    text[..1].make_ascii_uppercase();
    text.push('.');
    Some(text)
}

#[allow(clippy::too_many_arguments)]
pub fn render_diff_viewer(
    ui: &mut Ui,
    diff_text: &Arc<str>,
    file_path: &str,
    mode: &mut DiffMode,
    selection_state: &mut DiffSelectionState,
    is_working_tree: bool,
    is_staged: bool,
    options: DiffViewOptions,
) -> Option<DiffAction> {
    let header_only = header_only_message(diff_text);
    if diff_text.trim().is_empty() || header_only.is_some() {
        let mut show_whitespace = false;
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(
                egui::RichText::new(
                    header_only
                        .as_deref()
                        .unwrap_or(empty_diff_message(options)),
                )
                .font(font_heading())
                .color(text_dim()),
            );
            if options.whitespace_only_hidden {
                ui.add_space(8.0);
                show_whitespace = ui.button("Show Whitespace Changes").clicked();
            }
        });
        return show_whitespace.then_some(DiffAction::ShowWhitespaceChanges);
    }

    render_scrolled_diff(
        ui,
        diff_text,
        file_path,
        *mode == DiffMode::SideBySide,
        selection_state,
        is_working_tree,
        is_staged,
        options,
    )
}

/// What the Compare stream keeps of a diff it drew, for its overview ruler and to step through
/// its changes: the layout's serial (a new one means new marks), the rows of changed lines and
/// where each change block starts and ends, all from the diff's top.
pub struct DrawnChanges {
    pub serial: u64,
    pub marks: Box<[RulerMark]>,
    pub blocks: Box<[(f32, f32)]>,
}

/// The sideways scrolling the Compare stream shares between its side-by-side diffs, so one
/// slide bar fixed under the view moves them all, wherever the view is in a long file:
/// `offset`, which its slide bar and the wheel set, and how far the widest diff drawn this
/// frame can go (`max`), which the diffs raise as they are drawn.
#[derive(Debug, Clone, Copy, Default)]
pub struct SharedScrollX {
    pub offset: f32,
    pub max: f32,
}

/// The text selection of a diff drawn in the Compare stream, as the diff view has it (a drag,
/// a double or triple click, Shift+click, the line numbers, the right-click menu), kept inside
/// one diff at a time: `state` is the stream's selection when this
/// diff holds it, else a blank one the stream takes over once something is selected here.
pub struct EmbeddedSelection<'a> {
    pub state: &'a mut DiffSelectionState,
    /// Select all of this diff (Ctrl+A over it, or with its selection).
    pub select_all: bool,
    /// Ctrl+C copies the selection of this diff here; the Compare stream copies its own once a
    /// frame instead ([`embedded_copy`]), drawn or not.
    pub copy: bool,
}

/// A diff drawn into the surrounding layout (the Compare tab's stream), which scrolls it, with
/// `options` as in the diff view. Returns its change marks when its layout is not `known`.
/// Side by side and unwrapped, it scrolls sideways with `shared` when given one, else with a
/// slide bar of its own under it. With `selection`, its text is selected and copied as in the
/// diff view; only what is drawn costs anything.
#[allow(clippy::too_many_arguments)]
pub fn render_diff_content(
    ui: &mut Ui,
    diff_text: &Arc<str>,
    file_path: &str,
    mode: DiffMode,
    options: DiffViewOptions,
    known: Option<u64>,
    shared: Option<&mut SharedScrollX>,
    selection: Option<EmbeddedSelection>,
) -> Option<DrawnChanges> {
    let header_only = header_only_message(diff_text);
    if diff_text.trim().is_empty() || header_only.is_some() {
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(
                    header_only
                        .as_deref()
                        .unwrap_or(empty_diff_message(options)),
                )
                .font(font_body())
                .color(text_dim()),
            );
        });
        return None;
    }
    let layout = match mode {
        DiffMode::Unified => render_unified_embedded(ui, diff_text, file_path, options, selection),
        DiffMode::SideBySide => {
            render_side_by_side_embedded(ui, diff_text, file_path, options, shared, selection)
        }
    };
    (known != Some(layout.serial)).then(|| DrawnChanges {
        serial: layout.serial,
        marks: layout.changes.as_slice().into(),
        blocks: (0..layout.blocks.len())
            .filter_map(|block| layout.block_span(block))
            .collect(),
    })
}

/// The height `render_diff_content` gives `diff_text`, without laying it out: (unified, side
/// by side). Side by side leaves out its horizontal slide bar, which depends on the width.
pub fn diff_content_heights(diff_text: &str) -> (f32, f32) {
    if diff_text.trim().is_empty() || header_only_message(diff_text).is_some() {
        // The empty diff's message under 10 points of space.
        return (28.0, 28.0);
    }
    let row = editor_row_height();
    let (mut unified, mut split) = (0.0, 0.0);
    let parsed = ParsedDiff::parse(diff_text);
    for idx in 0..parsed.hunks.len() {
        // Space above the banner, the banner and the space under it, as the renderers add them.
        let banner = if idx > 0 { 10.0 } else { 4.0 } + 24.0 + 2.0;
        let lines = parsed.hunk_lines(idx);
        unified += banner + lines.len() as f32 * row;
        split += banner + split_row_count(lines) as f32 * row;
    }
    (unified, split)
}

pub struct ParsedHunk<'a> {
    pub header: &'a str,
    pub lines: Vec<DiffLine<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLine<'a> {
    Context {
        old_num: usize,
        new_num: usize,
        text: &'a str,
    },
    Add {
        new_num: usize,
        text: &'a str,
    },
    Del {
        old_num: usize,
        text: &'a str,
    },
}

/// The hunks of `diff_text` and their lines, borrowing the text.
pub fn parse_diff(diff_text: &str) -> Vec<ParsedHunk<'_>> {
    let parsed = ParsedDiff::parse(diff_text);
    (0..parsed.hunks.len())
        .map(|hunk| ParsedHunk {
            header: parsed.header(diff_text, hunk),
            lines: parsed
                .hunk_lines(hunk)
                .iter()
                .map(|span| span.line(diff_text))
                .collect(),
        })
        .collect()
}

/// What a line of a hunk is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Context,
    Add,
    Del,
}

/// A line of a parsed diff: its kind, its numbers and where its text (after the `+`, `-` or
/// ` `) is in the diff.
#[derive(Debug, Clone, Copy)]
struct LineSpan {
    kind: LineKind,
    old_num: u32,
    new_num: u32,
    start: u32,
    end: u32,
}

impl LineSpan {
    fn line(self, text: &str) -> DiffLine<'_> {
        let line = &text[self.start as usize..self.end as usize];
        let (old_num, new_num) = (self.old_num as usize, self.new_num as usize);
        match self.kind {
            LineKind::Context => DiffLine::Context {
                old_num,
                new_num,
                text: line,
            },
            LineKind::Add => DiffLine::Add {
                new_num,
                text: line,
            },
            LineKind::Del => DiffLine::Del {
                old_num,
                text: line,
            },
        }
    }

    /// Its text without the line break, as drawn.
    fn text(self, text: &str) -> &str {
        text[self.start as usize..self.end as usize].trim_end_matches(['\r', '\n'])
    }
}

/// A hunk of a parsed diff: where its `@@` line is in the diff, and its lines among all the
/// lines.
#[derive(Debug, Clone)]
struct HunkSpan {
    header: Range<u32>,
    lines: Range<u32>,
    /// A line of it shows the character put for bytes that are not UTF-8 (U+FFFD): a patch of
    /// the hunk would write that character ([`LinesOff`]).
    other_bytes: bool,
}

/// A diff's hunks and lines as positions in its text instead of borrowed strings, so it is
/// parsed once per text and kept with its layout rather than parsed again every frame. Parsing
/// stops at 4 GiB of text.
#[derive(Debug, Default)]
struct ParsedDiff {
    hunks: Vec<HunkSpan>,
    lines: Vec<LineSpan>,
}

impl ParsedDiff {
    fn parse(diff_text: &str) -> Self {
        let mut parsed = ParsedDiff::default();
        let mut in_hunk = false;
        // Once for the whole text: nearly every diff has none.
        let other_bytes = diff_text.contains(char::REPLACEMENT_CHARACTER);
        let mut old_line = 0usize;
        let mut new_line = 0usize;
        let number = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let mut at = 0usize;
        for piece in diff_text.split_inclusive('\n') {
            let start = at;
            at += piece.len();
            if at > u32::MAX as usize {
                break;
            }
            // As `str::lines`: without the `\n`, or the `\r\n`.
            let line = piece
                .strip_suffix('\n')
                .map_or(piece, |l| l.strip_suffix('\r').unwrap_or(l));
            let span = |from: usize| (start + from) as u32..(start + line.len()) as u32;
            // A file's header ends the hunk before it; its lines until the next `@@` are skipped
            // below. Inside a hunk every line is the file's, `--- x` (a removed `-- x`) included.
            if line.starts_with("diff ") {
                in_hunk = false;
                continue;
            }
            if line.starts_with('\\') {
                continue;
            }
            if line.starts_with("@@") {
                parse_hunk_numbers(line, &mut old_line, &mut new_line);
                let first = parsed.lines.len() as u32;
                parsed.hunks.push(HunkSpan {
                    header: span(0),
                    lines: first..first,
                    other_bytes: false,
                });
                in_hunk = true;
                continue;
            }
            if !in_hunk {
                continue;
            }
            let (kind, from) = if line.starts_with('+') {
                new_line += 1;
                (LineKind::Add, 1)
            } else if line.starts_with('-') {
                old_line += 1;
                (LineKind::Del, 1)
            } else {
                old_line += 1;
                new_line += 1;
                (LineKind::Context, usize::from(line.starts_with(' ')))
            };
            let text = span(from);
            parsed.lines.push(LineSpan {
                kind,
                old_num: number(old_line),
                new_num: number(new_line),
                start: text.start,
                end: text.end,
            });
            if let Some(hunk) = parsed.hunks.last_mut() {
                hunk.lines.end = parsed.lines.len() as u32;
                hunk.other_bytes |= other_bytes && line.contains(char::REPLACEMENT_CHARACTER);
            }
        }
        // Kept as long as the layout: without the room a growing vector leaves (up to half).
        parsed.lines.shrink_to_fit();
        parsed.hunks.shrink_to_fit();
        parsed
    }

    fn header<'t>(&self, text: &'t str, hunk: usize) -> &'t str {
        let range = &self.hunks[hunk].header;
        &text[range.start as usize..range.end as usize]
    }

    fn hunk_lines(&self, hunk: usize) -> &[LineSpan] {
        let range = &self.hunks[hunk].lines;
        &self.lines[range.start as usize..range.end as usize]
    }

    fn heap_bytes(&self) -> usize {
        self.hunks.capacity() * std::mem::size_of::<HunkSpan>()
            + self.lines.capacity() * std::mem::size_of::<LineSpan>()
    }
}

/// A side of a row with no line.
const NO_LINE: u32 = u32::MAX;
const UNIFIED_GUTTER: f32 = 96.0;
const SPLIT_GUTTER: f32 = 58.0;
const DIVIDER_W: f32 = 6.0;
/// Space above a hunk's banner (the first one, the others), the banner and the space under it.
const FIRST_BANNER_GAP: f32 = 4.0;
const BANNER_GAP: f32 = 10.0;
const BANNER_H: f32 = 24.0;
const BANNER_BOTTOM_GAP: f32 = 2.0;

fn line_text<'a>(line: &DiffLine<'a>) -> &'a str {
    match line {
        DiffLine::Context { text, .. }
        | DiffLine::Add { text, .. }
        | DiffLine::Del { text, .. } => text.trim_end_matches(['\r', '\n']),
    }
}

/// Background of the words that changed inside an added line.
pub fn diff_add_word_bg() -> Color32 {
    mix(diff_add_code_bg(), diff_add(), 0.34)
}

/// Background of the words that changed inside a removed line.
pub fn diff_del_word_bg() -> Color32 {
    mix(diff_del_code_bg(), diff_del(), 0.34)
}

/// How a layout was built, besides the text it was built from; any change builds it again.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LayoutKey {
    split: bool,
    /// Columns per row of the left (or only) and the right side; 0 when lines don't wrap.
    wrap: (usize, usize),
    row_h: u32,
    tab: usize,
    ignore_trim_whitespace: bool,
}

/// A row of the diff as drawn: one line (unified), or the lines side by side.
struct LayoutRow {
    hunk: u32,
    /// The line (unified), or the line on the left; `NO_LINE` for none.
    left: u32,
    right: u32,
    top: f32,
    height: f32,
}

/// Bytes the changed parts of a layout's blocks may take before they are found again.
const INLINE_CACHE_BYTES: usize = 8 << 20;

/// Characters of changed blocks a side-by-side layout compares to line them up
/// (`inline_block_diff`): the comparisons run once per diff (a new width reuses them), and
/// past this the remaining blocks go side by side in order, so a huge diff still opens at once.
const ALIGN_BUDGET_CHARS: usize = 400_000;

/// Characters a layout may compare while it is built, on the UI thread: a few milliseconds at
/// worst. A diff with more to compare opens with its blocks in order, and lines them up when
/// [`AlignWorker`] has compared them in the background (the line in view stays in view).
const SYNC_ALIGN_CHARS: usize = 12_000;

/// How a block's sides line up: where each group of lines that start on the same row ends,
/// relative to the block (`BlockDiff::alignment`).
type Alignment = Arc<[(usize, usize)]>;

/// The blocks of a diff compared in the background: how each lines up (`None`: in order) and
/// the changed parts found, within [`INLINE_CACHE_BYTES`].
struct Aligned {
    alignments: Vec<Option<Alignment>>,
    changes: Vec<(u32, Arc<BlockChanges>)>,
    bytes: usize,
}

/// A diff whose blocks are being, or were, compared in the background, by its text (held
/// weakly: while it lives the same address is the same text) and what the comparison depends on.
struct AlignEntry {
    source: Weak<str>,
    tab: usize,
    trim: bool,
    found: Option<Arc<Aligned>>,
}

impl AlignEntry {
    fn is_for(&self, text: &Arc<str>, key: &LayoutKey) -> bool {
        std::ptr::addr_eq(self.source.as_ptr(), Arc::as_ptr(text))
            && self.tab == key.tab
            && self.trim == key.ignore_trim_whitespace
    }
}

/// What the background comparison needs: the text, its lines and blocks.
struct AlignJob {
    text: Arc<str>,
    lines: Vec<LineSpan>,
    blocks: Vec<(Range<u32>, Range<u32>)>,
    key: LayoutKey,
    ctx: egui::Context,
}

/// Diffs compared in the background that are kept, and asked for at once: the oldest are
/// dropped first (their layouts ask again when drawn again).
const ALIGN_KEPT: usize = 16;

static ALIGNED: Mutex<Vec<AlignEntry>> = Mutex::new(Vec::new());
static ALIGN_QUEUE: Mutex<Vec<AlignJob>> = Mutex::new(Vec::new());
static ALIGN_WAKE: std::sync::Condvar = std::sync::Condvar::new();

/// One thread compares the blocks of the diffs too long to compare while their layout is
/// built, the most recently asked first; a diff no view holds any more is given up.
struct AlignWorker;

impl AlignWorker {
    /// What the background comparison of `text`'s blocks found: `Some(None)` while it runs,
    /// `None` when it was never asked.
    fn found(text: &Arc<str>, key: &LayoutKey) -> Option<Option<Arc<Aligned>>> {
        let entries = ALIGNED.lock().unwrap_or_else(|e| e.into_inner());
        entries
            .iter()
            .find(|e| e.is_for(text, key))
            .map(|e| e.found.clone())
    }

    /// Asks for the blocks of `layout` (of `text`) to be compared, once.
    fn request(ctx: &egui::Context, text: &Arc<str>, layout: &DiffLayout) {
        let key = layout.key;
        {
            let mut entries = ALIGNED.lock().unwrap_or_else(|e| e.into_inner());
            if entries.iter().any(|e| e.is_for(text, &key)) {
                return;
            }
            entries.retain(|e| e.source.strong_count() > 0);
            entries.push(AlignEntry {
                source: Arc::downgrade(text),
                tab: key.tab,
                trim: key.ignore_trim_whitespace,
                found: None,
            });
            while entries.len() > ALIGN_KEPT {
                entries.remove(0);
            }
        }
        let job = AlignJob {
            text: text.clone(),
            lines: layout.parsed.lines.clone(),
            blocks: layout.blocks.clone(),
            key,
            ctx: ctx.clone(),
        };
        let mut queue = ALIGN_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        queue.push(job);
        if queue.len() > ALIGN_KEPT {
            let dropped = queue.remove(0);
            let mut entries = ALIGNED.lock().unwrap_or_else(|e| e.into_inner());
            entries.retain(|e| !e.is_for(&dropped.text, &dropped.key));
        }
        drop(queue);
        ALIGN_WAKE.notify_one();
        static STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        STARTED.get_or_init(|| {
            let started = std::thread::Builder::new()
                .name("ctrlgit-diff-align".into())
                .spawn(|| {
                    loop {
                        let job = {
                            let mut queue = ALIGN_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
                            loop {
                                if let Some(job) = queue.pop() {
                                    break job;
                                }
                                queue = ALIGN_WAKE.wait(queue).unwrap_or_else(|e| e.into_inner());
                            }
                        };
                        Self::run(job);
                    }
                });
            if started.is_err() {
                log::warn!("could not start the diff alignment thread");
            }
        });
    }

    fn run(job: AlignJob) {
        let AlignJob {
            text,
            lines,
            blocks,
            key,
            ctx,
        } = job;
        // Given up when only this job holds the text (the view moved on), or when it was
        // dropped from the entries meanwhile.
        let wanted = || {
            Arc::strong_count(&text) > 1
                && ALIGNED
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .any(|e| e.is_for(&text, &key) && e.found.is_none())
        };
        let mut found = Aligned {
            alignments: vec![None; blocks.len()],
            changes: Vec::new(),
            bytes: 0,
        };
        let mut budget = ALIGN_BUDGET_CHARS;
        for (index, (removed, added)) in blocks.iter().enumerate() {
            if index % 32 == 0 && !wanted() {
                return;
            }
            let Some(chars) =
                block_chars(&text, &lines, removed, added).filter(|&chars| chars <= budget)
            else {
                continue;
            };
            budget -= chars;
            let (changes, alignment) =
                compare_block(&text, &lines, removed.clone(), added.clone(), &key);
            let changes = Arc::new(changes);
            let bytes = changes.heap_bytes();
            if found.bytes + bytes <= INLINE_CACHE_BYTES {
                found.bytes += bytes;
                found.changes.push((index as u32, changes));
            }
            found.alignments[index] = alignment.map(Into::into);
        }
        let mut entries = ALIGNED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = entries.iter_mut().find(|e| e.is_for(&text, &key)) {
            entry.found = Some(Arc::new(found));
            drop(entries);
            ctx.request_repaint();
        }
    }
}

/// The characters comparing a block counts against an alignment budget; `None` for a block
/// that is not compared (nothing on one side, or too long).
fn block_chars(
    text: &str,
    lines: &[LineSpan],
    removed: &Range<u32>,
    added: &Range<u32>,
) -> Option<usize> {
    if removed.is_empty() || added.is_empty() {
        return None;
    }
    let chars: usize = removed
        .clone()
        .chain(added.clone())
        .map(|i| lines[i as usize].text(text).len() + 1)
        .sum();
    (chars <= MAX_BLOCK_CHARS * 4).then_some(chars)
}

/// The changed parts of a block's lines, in their text with tabs expanded; an end of
/// `TO_LINE_END` fills the rest of the row.
enum BlockChanges {
    /// Every line changed as a whole: a block with nothing on one side, or too long to compare.
    Whole,
    /// Per removed line, and per added line.
    Lines(Box<[Box<[Range<usize>]>]>, Box<[Box<[Range<usize>]>]>),
}

impl BlockChanges {
    fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        let side = |lines: &[Box<[Range<usize>]>]| {
            lines
                .iter()
                .map(|ranges| {
                    size_of::<Box<[Range<usize>]>>() + ranges.len() * size_of::<Range<usize>>()
                })
                .sum::<usize>()
        };
        match self {
            BlockChanges::Whole => 0,
            BlockChanges::Lines(old, new) => side(old) + side(new),
        }
    }
}

/// What [`DiffLayout::inline_ranges`] keeps: the blocks found so far, and their bytes.
#[derive(Default)]
struct InlineCache {
    blocks: HashMap<u32, Arc<BlockChanges>>,
    bytes: usize,
}

/// The changed parts of one line (removed: side 0, added: side 1, `at` within its block).
#[derive(Default)]
struct InlineRanges {
    block: Option<Arc<BlockChanges>>,
    side: u8,
    at: usize,
}

impl std::ops::Deref for InlineRanges {
    type Target = [Range<usize>];
    fn deref(&self) -> &[Range<usize>] {
        #[allow(clippy::single_range_in_vec_init)]
        const WHOLE: &[Range<usize>] = &[0..TO_LINE_END];
        match self.block.as_deref() {
            None => &[],
            Some(BlockChanges::Whole) => WHOLE,
            Some(BlockChanges::Lines(old, new)) => {
                let lines = if self.side == 0 { old } else { new };
                lines.get(self.at).map_or(&[], |ranges| ranges)
            }
        }
    }
}

/// Where every row of a diff sits once long lines wrap, and what the overview ruler shows.
/// Built once per diff, width and mode, so a frame costs what is on screen.
struct DiffLayout {
    key: LayoutKey,
    /// The text it was built from. Holding it keeps the text's memory from being reused by
    /// another diff, so the same address means the same text.
    source: Weak<str>,
    source_len: usize,
    /// Unique among the layouts built, for what is derived from one (the selected lines).
    serial: u64,
    /// The hunks and lines of the text, parsed once with the layout.
    parsed: ParsedDiff,
    /// The longest line of the left and of the right side, in characters with tabs expanded.
    widths: (usize, usize),
    banner_tops: Vec<f32>,
    rows: Vec<LayoutRow>,
    /// The row of each line, by its position among all the lines.
    line_row: Vec<u32>,
    /// The block of changed lines each line belongs to (`NO_LINE` for context lines): the
    /// removed lines and the added lines after them, by their positions among all the lines.
    block_of: Vec<u32>,
    blocks: Vec<(Range<u32>, Range<u32>)>,
    height: f32,
    changes: Vec<RulerMark>,
    /// Side by side, for each row the nearest row at or before it with a line on the left
    /// and on the right (`NO_LINE` for none), and the first such rows: where the pointer is
    /// over a side with no line. Empty in a unified layout, whose rows all have a line.
    prev_on_side: Vec<[u32; 2]>,
    first_on_side: [u32; 2],
    /// The changed parts of the lines of the blocks drawn so far, by block.
    inline: Mutex<InlineCache>,
    /// Side by side, how the sides of each block line up, by block (`None`: not compared,
    /// in order).
    alignments: Vec<Option<Alignment>>,
    /// Side by side, blocks were left in order because comparing them would have taken too long
    /// on the UI thread: [`AlignWorker`] compares them and the layout is built again.
    align_pending: bool,
    /// The last Ctrl+F search and the last occurrences of the selection.
    find: MatchCache,
    occurrences: MatchCache,
}

impl DiffLayout {
    fn build(text: &Arc<str>, key: LayoutKey, row_h: f32) -> Self {
        Self::build_from(text, key, row_h, None)
    }

    /// Builds the layout, reusing what `previous` found by comparing the same text (the
    /// changed parts of blocks, how they line up), or what the background comparison found: a
    /// new width or mode costs no comparison.
    fn build_from(
        text: &Arc<str>,
        key: LayoutKey,
        row_h: f32,
        previous: Option<&DiffLayout>,
    ) -> Self {
        let found = if key.split {
            AlignWorker::found(text, &key).flatten()
        } else {
            None
        };
        Self::build_with(text, key, row_h, previous, found.as_deref())
    }

    fn build_with(
        text: &Arc<str>,
        key: LayoutKey,
        row_h: f32,
        previous: Option<&DiffLayout>,
        found: Option<&Aligned>,
    ) -> Self {
        static NEXT_SERIAL: AtomicU64 = AtomicU64::new(0);
        let parsed = ParsedDiff::parse(text);
        let total = parsed.lines.len();
        let mut layout = DiffLayout {
            key,
            source: Arc::downgrade(text),
            source_len: text.len(),
            serial: NEXT_SERIAL.fetch_add(1, Ordering::Relaxed),
            widths: line_widths(text, &parsed.lines),
            banner_tops: Vec::with_capacity(parsed.hunks.len()),
            rows: Vec::with_capacity(total),
            line_row: vec![NO_LINE; total],
            block_of: vec![NO_LINE; total],
            blocks: Vec::new(),
            height: 0.0,
            changes: Vec::new(),
            prev_on_side: Vec::new(),
            first_on_side: [NO_LINE; 2],
            inline: Mutex::new(InlineCache::default()),
            alignments: Vec::new(),
            align_pending: false,
            find: Mutex::new(None),
            occurrences: Mutex::new(None),
            parsed: ParsedDiff::default(),
        };
        if let Some(previous) = previous.filter(|p| p.compares_like(text, &key)) {
            // The blocks are the same: the changed parts found so far stay valid.
            let found = previous.inline.lock().unwrap_or_else(|e| e.into_inner());
            *layout.inline.lock().unwrap_or_else(|e| e.into_inner()) = InlineCache {
                blocks: found.blocks.clone(),
                bytes: found.bytes,
            };
        }
        if let Some(found) = found {
            let mut cache = layout.inline.lock().unwrap_or_else(|e| e.into_inner());
            if cache.bytes + found.bytes <= INLINE_CACHE_BYTES {
                for (block, changes) in &found.changes {
                    cache
                        .blocks
                        .entry(*block)
                        .or_insert_with(|| changes.clone());
                }
                cache.bytes += found.bytes;
            }
        }
        let mut align_budget = SYNC_ALIGN_CHARS;
        let mut y = 0.0;
        for (h, hunk) in parsed.hunks.iter().enumerate() {
            y += if h > 0 { BANNER_GAP } else { FIRST_BANNER_GAP };
            layout.banner_tops.push(y);
            y += BANNER_H + BANNER_BOTTOM_GAP;
            let base = hunk.lines.start;
            let lines = parsed.hunk_lines(h);
            let rows_of = |line: Option<usize>, cols: usize| {
                line.map_or(1, |i| match cols {
                    0 => 1,
                    cols => wrapped_row_count(&expand_tabs(lines[i].text(text)), cols),
                })
            };
            // Each run of removed lines and the added lines right after it is one block; added
            // lines with no removed ones before them are a block of their own.
            let mut at = 0;
            while at < lines.len() {
                if lines[at].kind == LineKind::Context {
                    at += 1;
                    continue;
                }
                let start = at;
                while at < lines.len() && lines[at].kind == LineKind::Del {
                    at += 1;
                }
                let middle = at;
                while at < lines.len() && lines[at].kind == LineKind::Add {
                    at += 1;
                }
                let index = layout.blocks.len() as u32;
                let flat = |i: usize| base + i as u32;
                layout
                    .blocks
                    .push((flat(start)..flat(middle), flat(middle)..flat(at)));
                layout.block_of[flat(start) as usize..flat(at) as usize].fill(index);
            }
            let mut push_row = |layout: &mut DiffLayout,
                                left: Option<usize>,
                                right: Option<usize>,
                                rows: usize| {
                let height = rows as f32 * row_h;
                let index = layout.rows.len() as u32;
                for line in left.iter().chain(right.iter()) {
                    layout.line_row[base as usize + line] = index;
                }
                let is = |line: Option<usize>, kind: LineKind| {
                    line.is_some_and(|i| lines[i].kind == kind)
                };
                let removed = is(left, LineKind::Del) || is(right, LineKind::Del);
                let added = is(left, LineKind::Add) || is(right, LineKind::Add);
                let kind = match (removed, added) {
                    (true, true) => Some(MarkKind::Modified),
                    (true, false) => Some(MarkKind::Removed),
                    (false, true) => Some(MarkKind::Added),
                    (false, false) => None,
                };
                if let Some(kind) = kind {
                    push_mark(&mut layout.changes, y, y + height, kind);
                }
                layout.rows.push(LayoutRow {
                    hunk: h as u32,
                    left: left.map_or(NO_LINE, |i| i as u32),
                    right: right.map_or(NO_LINE, |i| i as u32),
                    top: y,
                    height,
                });
                y += height;
            };
            if key.split {
                // As walk_split_rows, but a block of removed lines and the added lines after it
                // goes side by side, lined up by `inline_block_diff`.
                let mut at = 0;
                while at < lines.len() {
                    if lines[at].kind != LineKind::Del {
                        let (left, right) = if lines[at].kind == LineKind::Add {
                            (None, Some(at))
                        } else {
                            (Some(at), Some(at))
                        };
                        let rows = rows_of(left, key.wrap.0).max(rows_of(right, key.wrap.1));
                        push_row(&mut layout, left, right, rows);
                        at += 1;
                        continue;
                    }
                    let dels = at;
                    while at < lines.len() && lines[at].kind == LineKind::Del {
                        at += 1;
                    }
                    let adds = at;
                    while at < lines.len() && lines[at].kind == LineKind::Add {
                        at += 1;
                    }
                    let block = layout.block_of[base as usize + dels];
                    let groups = layout.alignment(
                        text,
                        &parsed.lines,
                        block,
                        previous,
                        found,
                        &mut align_budget,
                    );
                    let whole = [(adds - dels, at - adds)];
                    let mut from = (0, 0);
                    for &(old_end, new_end) in groups.as_deref().unwrap_or(&whole) {
                        for k in 0..(old_end - from.0).max(new_end - from.1) {
                            let left = (from.0 + k < old_end).then_some(dels + from.0 + k);
                            let right = (from.1 + k < new_end).then_some(adds + from.1 + k);
                            let rows = rows_of(left, key.wrap.0).max(rows_of(right, key.wrap.1));
                            push_row(&mut layout, left, right, rows);
                        }
                        from = (old_end, new_end);
                    }
                }
            } else {
                for line in 0..lines.len() {
                    push_row(
                        &mut layout,
                        Some(line),
                        None,
                        rows_of(Some(line), key.wrap.0),
                    );
                }
            }
        }
        layout.height = y;
        layout.parsed = parsed;
        layout.rows.shrink_to_fit();
        layout.blocks.shrink_to_fit();
        layout.changes.shrink_to_fit();
        if key.split {
            let mut last = [NO_LINE; 2];
            layout.prev_on_side = Vec::with_capacity(layout.rows.len());
            for (index, row) in layout.rows.iter().enumerate() {
                for (side, line) in [row.left, row.right].into_iter().enumerate() {
                    if line != NO_LINE {
                        last[side] = index as u32;
                        if layout.first_on_side[side] == NO_LINE {
                            layout.first_on_side[side] = index as u32;
                        }
                    }
                }
                layout.prev_on_side.push(last);
            }
        }
        layout
    }

    /// Whether it is the layout of `text` built as `key` asks.
    fn is_for(&self, text: &Arc<str>, key: &LayoutKey) -> bool {
        self.key == *key && std::ptr::addr_eq(self.source.as_ptr(), Arc::as_ptr(text))
    }

    /// Whether it is a layout of `text`, in whichever mode and width.
    fn is_for_text(&self, text: &Arc<str>) -> bool {
        std::ptr::addr_eq(self.source.as_ptr(), Arc::as_ptr(text))
    }

    /// [`Self::is_for`], and not waiting for blocks the background comparison has lined up.
    fn current(&self, text: &Arc<str>, key: &LayoutKey) -> bool {
        self.is_for(text, key)
            && !(self.align_pending && matches!(AlignWorker::found(text, key), Some(Some(_))))
    }

    /// Asks the background comparison for the blocks it left in order, when it did.
    fn request_alignment(&self, ctx: &egui::Context, text: &Arc<str>) {
        if self.align_pending {
            AlignWorker::request(ctx, text, self);
        }
    }

    /// Whether it compared the blocks of `text` as a layout built as `key` would: what it
    /// found can be reused whatever the width or the mode.
    fn compares_like(&self, text: &Arc<str>, key: &LayoutKey) -> bool {
        std::ptr::addr_eq(self.source.as_ptr(), Arc::as_ptr(text))
            && self.key.tab == key.tab
            && self.key.ignore_trim_whitespace == key.ignore_trim_whitespace
    }

    /// How the sides of `block` line up side by side, found with its changed parts (kept for
    /// drawing) while `budget` characters remain, or reused from `previous`; `None` puts them
    /// side by side in order. Called while the layout is built, before `parsed` is stored.
    fn alignment(
        &mut self,
        text: &str,
        lines: &[LineSpan],
        block: u32,
        previous: Option<&DiffLayout>,
        found: Option<&Aligned>,
        budget: &mut usize,
    ) -> Option<Alignment> {
        let index = block as usize;
        if self.alignments.len() <= index {
            self.alignments.resize(index + 1, None);
        }
        let reused = previous
            .filter(|p| {
                p.source_len == self.source_len
                    && std::ptr::addr_eq(p.source.as_ptr(), self.source.as_ptr())
            })
            .filter(|p| {
                p.key.tab == self.key.tab
                    && p.key.ignore_trim_whitespace == self.key.ignore_trim_whitespace
            })
            .and_then(|p| p.alignments.get(index).cloned().flatten());
        if let Some(reused) = reused {
            self.alignments[index] = Some(reused.clone());
            return Some(reused);
        }
        if let Some(found) = found {
            let alignment = found.alignments.get(index).cloned().flatten();
            self.alignments[index] = alignment.clone();
            return alignment;
        }
        let (removed, added) = self.blocks.get(index).cloned()?;
        let chars = block_chars(text, lines, &removed, &added)?;
        if self.align_pending || chars > *budget {
            // Too long to compare here: the worker compares every block.
            self.align_pending = true;
            return None;
        }
        *budget -= chars;
        let (changes, alignment) = compare_block(text, lines, removed, added, &self.key);
        let mut cache = self.inline.lock().unwrap_or_else(|e| e.into_inner());
        let changes = Arc::new(changes);
        let bytes = changes.heap_bytes();
        if cache.bytes + bytes <= INLINE_CACHE_BYTES {
            cache.bytes += bytes;
            cache.blocks.insert(block, changes);
        }
        let alignment: Option<Alignment> = alignment.map(Into::into);
        self.alignments[index] = alignment.clone();
        alignment
    }

    /// The line at position `index` among all the lines.
    fn line_at(&self, index: usize) -> (usize, usize) {
        let hunks = &self.parsed.hunks;
        let hunk = hunks
            .partition_point(|h| h.lines.start as usize <= index)
            .saturating_sub(1);
        (
            hunk,
            index - hunks.get(hunk).map_or(0, |h| h.lines.start as usize),
        )
    }

    /// The lines of the row `line` is on: side by side, a removed line and the added line
    /// beside it, which are staged, unstaged and discarded together; unified,
    /// the line alone.
    fn row_lines(&self, line: (usize, usize)) -> Vec<(usize, usize)> {
        let row = self
            .parsed
            .hunks
            .get(line.0)
            .and_then(|h| self.line_row.get(h.lines.start as usize + line.1));
        match row {
            Some(&row) if self.key.split => self.lines_of_row(row as usize).collect(),
            _ => vec![line],
        }
    }

    /// The lines (hunk, line) on the row at `index`: one or, side by side, two.
    fn lines_of_row(&self, index: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.rows
            .get(index)
            .into_iter()
            .flat_map(|row| [row.left, row.right].map(|l| (row.hunk as usize, l)))
            .filter(|&(_, l)| l != NO_LINE)
            .map(|(hunk, l)| (hunk, l as usize))
    }

    /// The position among all the lines of the first line of `hunk`.
    fn hunk_base(&self, hunk: usize) -> u32 {
        self.parsed.hunks[hunk].lines.start
    }

    /// The line at position `index` among all the lines.
    fn span(&self, index: u32) -> LineSpan {
        self.parsed.lines[index as usize]
    }

    #[cfg(test)]
    fn position(&self, (hunk, line): (usize, usize)) -> Option<usize> {
        self.parsed
            .hunks
            .get(hunk)
            .map(|h| h.lines.start as usize + line)
    }

    #[cfg(test)]
    fn row_of(&self, line: (usize, usize)) -> Option<&LayoutRow> {
        let row = *self.line_row.get(self.position(line)?)?;
        self.rows.get(row as usize)
    }

    /// The parts of line `index` of `text` that changed, found over its whole block of changed
    /// lines the first time one of them is drawn.
    fn inline_ranges(&self, text: &str, index: u32) -> InlineRanges {
        let block = self.block_of[index as usize];
        let Some((removed, added)) = self.blocks.get(block as usize).cloned() else {
            return InlineRanges::default();
        };
        let (side, at) = if removed.contains(&index) {
            (0, (index - removed.start) as usize)
        } else {
            (1, (index - added.start) as usize)
        };
        let mut cache = self.inline.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(found) = cache.blocks.get(&block) {
            return InlineRanges {
                block: Some(found.clone()),
                side,
                at,
            };
        }
        let changes = Arc::new(self.block_changes(text, removed, added));
        let bytes = changes.heap_bytes();
        if cache.bytes + bytes > INLINE_CACHE_BYTES {
            *cache = InlineCache::default();
        }
        cache.bytes += bytes;
        cache.blocks.insert(block, changes.clone());
        InlineRanges {
            block: Some(changes),
            side,
            at,
        }
    }

    /// The changed parts of the removed and the added lines of a block. A block with nothing
    /// on one side, or too long to compare, is changed as a whole: known before any of its
    /// lines is copied.
    fn block_changes(&self, text: &str, removed: Range<u32>, added: Range<u32>) -> BlockChanges {
        compare_block(text, &self.parsed.lines, removed, added, &self.key).0
    }

    /// The lines to highlight: the old side (removed and context lines) and the new side
    /// (added and context lines) as two streams, each starting over at every hunk; a context
    /// line's colours are its new side's.
    fn syntax_lines(&self) -> Vec<SyntaxLine> {
        let mut out = Vec::with_capacity(self.parsed.lines.len() * 3 / 2);
        for hunk in &self.parsed.hunks {
            let mut started = [false; 2];
            for span in &self.parsed.lines[hunk.lines.start as usize..hunk.lines.end as usize] {
                let mut push = |stream: u8, keep: bool| {
                    let restart = !std::mem::replace(&mut started[stream as usize], true);
                    out.push(SyntaxLine {
                        range: span.start..span.end,
                        stream,
                        restart,
                        keep,
                    });
                };
                match span.kind {
                    LineKind::Del => push(0, true),
                    LineKind::Add => push(1, true),
                    LineKind::Context => {
                        push(0, false);
                        push(1, true);
                    }
                }
            }
        }
        out
    }

    /// What keeps the view on the line at `offset` when the layout changes, and on the change
    /// block in the `view_h` points in view when the diff changes: `active` (the change stepped
    /// to, or opened on) while it is in view, else the one nearest the view's middle.
    fn anchor_at(&self, offset: f32, view_h: f32, active: Option<usize>) -> Option<ScrollAnchor> {
        let first = self.rows.partition_point(|r| r.top + r.height <= offset);
        let row = self.rows.get(first)?;
        let line = if row.left != NO_LINE {
            row.left
        } else {
            row.right
        };
        let span = self.span(self.hunk_base(row.hunk as usize) + line);
        Some(ScrollAnchor {
            serial: self.serial,
            kind: span.kind,
            old_num: span.old_num,
            new_num: span.new_num,
            into: offset - row.top,
            row_h: row.height,
            at_top: offset <= 0.5,
            lines: self.parsed.lines.len(),
            focus: self.block_in_view(offset, view_h, active).map(|block| {
                let first = self.block_first_line(block);
                (first.kind, first.old_num, first.new_num)
            }),
        })
    }

    /// The change block seen in the `view_h` points from `offset`: `active` when it is, else the
    /// one whose middle is nearest the view's middle.
    fn block_in_view(&self, offset: f32, view_h: f32, active: Option<usize>) -> Option<usize> {
        let seen = |block: usize| {
            self.block_span(block)
                .filter(|&(top, bottom)| bottom > offset && top < offset + view_h)
        };
        if let Some(active) = active.filter(|&block| seen(block).is_some()) {
            return Some(active);
        }
        let middle = offset + view_h / 2.0;
        // The blocks go down the diff in order: the first one ending below the view's top is
        // found by halves, and only those in view are looked at, as this runs every frame.
        let (mut first, mut past) = (0, self.blocks.len());
        while first < past {
            let mid = first + (past - first) / 2;
            if self
                .block_span(mid)
                .is_some_and(|(_, bottom)| bottom <= offset)
            {
                first = mid + 1;
            } else {
                past = mid;
            }
        }
        (first..self.blocks.len())
            .map_while(|block| {
                let (top, bottom) = self.block_span(block)?;
                (top < offset + view_h).then_some((block, top, bottom))
            })
            .map(|(block, top, bottom)| (block, ((top + bottom) / 2.0 - middle).abs()))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(block, _)| block)
    }

    /// The first line of change block `block`: its first removed line, or its first added one.
    fn block_first_line(&self, block: usize) -> LineSpan {
        let (removed, added) = &self.blocks[block];
        let first = if removed.is_empty() {
            added.start
        } else {
            removed.start
        };
        self.span(first)
    }

    /// The change block of this diff that `anchor` saw nearest the middle of the view in
    /// another diff of the file: the one starting at the same line.
    fn focused_block(&self, anchor: &ScrollAnchor) -> Option<usize> {
        let (kind, old_num, new_num) = anchor.focus?;
        (0..self.blocks.len()).find(|&block| {
            let first = self.block_first_line(block);
            first.kind == kind
                && match kind {
                    LineKind::Del => first.old_num == old_num,
                    _ => first.new_num == new_num,
                }
        })
    }

    /// The offset that puts `anchor`'s line where it was in the view: the line itself, or the
    /// first one after it in the file when this diff does not show it.
    fn offset_of(&self, anchor: &ScrollAnchor) -> Option<f32> {
        if anchor.at_top {
            return Some(0.0);
        }
        let removed = anchor.kind == LineKind::Del;
        let index = self.parsed.lines.iter().position(|line| {
            if removed {
                line.kind != LineKind::Add && line.old_num >= anchor.old_num
            } else {
                line.kind != LineKind::Del && line.new_num >= anchor.new_num
            }
        })?;
        let row = self.rows.get(*self.line_row.get(index)? as usize)?;
        let into = if anchor.into < 0.0 || anchor.row_h <= 0.0 {
            anchor.into
        } else {
            (anchor.into / anchor.row_h * row.height).min(row.height - 1.0)
        };
        Some((row.top + into).max(0.0))
    }

    /// The change block to bring into view when `anchor`, taken at the very top of another
    /// layout, was the start of a hunk in the middle of the file (the changes only): the first
    /// block from that line on. `None` when the view was at the file's start, or elsewhere.
    fn hunk_start_block(&self, anchor: &ScrollAnchor) -> Option<usize> {
        if !anchor.at_top || (anchor.old_num <= 1 && anchor.new_num <= 1) {
            return None;
        }
        let line_top = self.offset_of(&ScrollAnchor {
            at_top: false,
            into: 0.0,
            ..*anchor
        })?;
        // Already in view from the top: the line at the top stays where it is.
        if line_top <= 0.5 {
            return None;
        }
        (0..self.blocks.len()).find(|&block| {
            self.block_span(block)
                .is_some_and(|(top, _)| top >= line_top - 0.5)
        })
    }

    /// Where line `index` sits in the content: its row's top and bottom.
    fn line_span(&self, index: u32) -> Option<(f32, f32)> {
        let row = self
            .rows
            .get(*self.line_row.get(index as usize)? as usize)?;
        Some((row.top, row.top + row.height))
    }

    /// Where change block `index` sits in the content: its first and last row's top and bottom.
    fn block_span(&self, index: usize) -> Option<(f32, f32)> {
        let (removed, added) = self.blocks.get(index)?;
        let (top, mut bottom) = self.line_span(removed.start)?;
        for last in [removed.end.checked_sub(1), added.end.checked_sub(1)]
            .into_iter()
            .flatten()
        {
            if last >= removed.start
                && let Some((_, b)) = self.line_span(last)
            {
                bottom = bottom.max(b);
            }
        }
        Some((top, bottom))
    }
}

/// The changed parts of the removed and the added lines of a block, and how its sides line
/// up side by side (`None` when it was not compared). A block with nothing on one side, or too
/// long to compare, is changed as a whole: known before any of its lines is copied.
fn compare_block(
    text: &str,
    lines: &[LineSpan],
    removed: Range<u32>,
    added: Range<u32>,
    key: &LayoutKey,
) -> (BlockChanges, Option<Vec<(usize, usize)>>) {
    let trim = key.ignore_trim_whitespace;
    if removed.is_empty() || added.is_empty() {
        return (BlockChanges::Whole, None);
    }
    // The characters the comparison counts, so a block over the limit is never copied.
    let mut chars = 0;
    for index in removed.clone().chain(added.clone()) {
        let line = lines[index as usize].text(text);
        chars += if trim { line.trim() } else { line }.chars().count() + 1;
        if chars > MAX_BLOCK_CHARS {
            return (BlockChanges::Whole, None);
        }
    }
    // The lines are compared as written, tabs included; the changed
    // parts are then placed in the lines as shown, tabs expanded.
    let texts = |range: Range<u32>| -> Vec<&str> {
        range
            .map(|index| lines[index as usize].text(text))
            .collect()
    };
    let (old, new) = (texts(removed), texts(added));
    let diff = inline_block_diff(&old, &new, trim);
    let ranges = |lines: &[&str], changes: Vec<Vec<Range<usize>>>| {
        lines
            .iter()
            .zip(changes)
            .map(|(line, ranges)| expanded_ranges(line, ranges))
            .collect()
    };
    (
        BlockChanges::Lines(ranges(&old, diff.removed), ranges(&new, diff.added)),
        Some(diff.alignment),
    )
}

/// The byte ranges `ranges` of `line` as written, in the line with its tabs expanded; an end of
/// `TO_LINE_END` stays one.
fn expanded_ranges(line: &str, mut ranges: Vec<Range<usize>>) -> Box<[Range<usize>]> {
    if line.contains('\t') {
        let at = |offset: usize| expanded_len(&line[..offset.min(line.len())]);
        for range in &mut ranges {
            *range = at(range.start)..if range.end == TO_LINE_END {
                TO_LINE_END
            } else {
                at(range.end)
            };
        }
    }
    ranges.into_boxed_slice()
}

/// The cache slots of the diff view's layouts and of the Compare stream's.
const DIFF_SLOT: &str = "diff_layouts";
const EMBEDDED_SLOT: &str = "embedded_diff_layouts";

/// Frees the layouts of the diff view (and the texts they hold); call it when it closes.
pub fn release_diff_layouts(ctx: &egui::Context) {
    release_cached::<DiffLayout>(ctx, DIFF_SLOT);
}

/// Frees the layouts of the diffs drawn in the Compare stream; call it when the tab is left.
pub fn release_embedded_diff_layouts(ctx: &egui::Context) {
    release_cached::<DiffLayout>(ctx, EMBEDDED_SLOT);
}

/// How many layouts of the diff view are kept, for tests.
#[cfg(test)]
pub fn diff_layouts_kept(ctx: &egui::Context) -> usize {
    cached_len::<DiffLayout>(ctx, DIFF_SLOT)
}

impl CacheSize for DiffLayout {
    fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        // The text counts: holding `source` keeps its memory once the view has let it go.
        let text = self.source_len;
        let inline = self
            .inline
            .lock()
            .map_or(0, |cache| cache.bytes + cache.blocks.capacity() * 16);
        let matches = |cache: &MatchCache| {
            cache
                .lock()
                .ok()
                .and_then(|found| {
                    found.as_ref().map(|(_, list)| {
                        list.hits.capacity() * size_of::<(u32, Range<usize>)>()
                            + list.marks.capacity() * size_of::<RulerMark>()
                    })
                })
                .unwrap_or(0)
        };
        text + inline
            + self.parsed.heap_bytes()
            + matches(&self.find)
            + matches(&self.occurrences)
            + self.rows.capacity() * size_of::<LayoutRow>()
            + (self.line_row.capacity() + self.block_of.capacity()) * size_of::<u32>()
            + self.banner_tops.capacity() * size_of::<f32>()
            + self.blocks.capacity() * size_of::<(Range<u32>, Range<u32>)>()
            + self.changes.capacity() * size_of::<RulerMark>()
            + self.prev_on_side.capacity() * size_of::<[u32; 2]>()
    }
}

/// One column of code: where it is on screen, its gutter, and how its text scrolls or wraps.
#[derive(Clone, Copy)]
struct Column {
    left: f32,
    width: f32,
    gutter: f32,
    /// From the gutter to the text.
    pad: f32,
    scroll_x: f32,
    /// Columns per row when lines wrap, else 0.
    wrap: usize,
    /// Width of the longest line and of the part in view, for the slide bar.
    content_w: f32,
    view_w: f32,
}

impl Column {
    fn new(left: f32, width: f32, gutter: f32, pad: f32) -> Self {
        Column {
            left,
            width,
            gutter,
            pad,
            scroll_x: 0.0,
            wrap: 0,
            content_w: 0.0,
            view_w: (width - gutter - pad - 6.0).max(10.0),
        }
    }

    fn text_x(&self) -> f32 {
        self.left + self.gutter + self.pad - self.scroll_x
    }
}

/// The diff as the caret, the selection and the search see it: every line in order, the
/// removed ones only on the left side and the added ones only on the right, side by side.
struct DiffDoc<'a> {
    text: &'a str,
    layout: &'a DiffLayout,
    split: bool,
}

impl DiffDoc<'_> {
    fn kind(&self, index: u32) -> LineKind {
        self.layout.span(index).kind
    }
}

impl CodeDocument for DiffDoc<'_> {
    fn line_count(&self) -> u32 {
        self.layout.line_row.len() as u32
    }
    fn text(&self, line: u32) -> Cow<'_, str> {
        expand_tabs(self.raw(line))
    }
    fn raw(&self, line: u32) -> &str {
        self.layout.span(line).text(self.text)
    }
    fn on_side(&self, side: u8, line: u32) -> bool {
        match (self.split, side, self.kind(line)) {
            (false, ..) => true,
            (true, 0, LineKind::Add) | (true, 1, LineKind::Del) => false,
            _ => true,
        }
    }
    fn home_side(&self, line: u32) -> u8 {
        u8::from(self.split && self.kind(line) == LineKind::Add)
    }
    fn source(&self) -> Option<&str> {
        Some(self.text)
    }
    fn line_range(&self, line: u32) -> Range<usize> {
        let span = self.layout.span(line);
        span.start as usize..span.end as usize
    }
}

/// The lines a selection touches, for staging: each line it covers, the caret's line when
/// nothing is selected, not the line it ends at the very start of.
fn touched_lines(doc: &DiffDoc, selection: &TextSelection) -> HashSet<(usize, usize)> {
    let (start, end) = (selection.start(), selection.end());
    let mut lines = HashSet::new();
    let mut at = Some(start.line);
    while let Some(line) = at.filter(|l| *l <= end.line) {
        if line == start.line || line < end.line || end.col > 0 {
            lines.insert(doc.layout.line_at(line as usize));
        }
        at = step_line(doc, selection.side, line, true);
    }
    lines
}

/// The lines of the file `selection` covers, on the old side and on the new one: the first and
/// the last line that side has among the diff's lines it spans (not the line it ends at the
/// very start of). A side with none of them has none.
fn selected_file_lines(
    doc: &DiffDoc,
    selection: &TextSelection,
) -> (Option<(u32, u32)>, Option<(u32, u32)>) {
    let (start, end) = (selection.start(), selection.end());
    let last = if end.line > start.line && end.col == 0 {
        end.line - 1
    } else {
        end.line
    };
    let count = doc.line_count();
    let (mut old, mut new): (Option<(u32, u32)>, Option<(u32, u32)>) = (None, None);
    let widen = |range: &mut Option<(u32, u32)>, n: u32| {
        *range = Some(range.map_or((n, n), |(a, b)| (a.min(n), b.max(n))));
    };
    for line in start.line..=last.min(count.saturating_sub(1)) {
        let span = doc.layout.span(line);
        if span.kind != LineKind::Add && span.old_num > 0 {
            widen(&mut old, span.old_num);
        }
        if span.kind != LineKind::Del && span.new_num > 0 {
            widen(&mut new, span.new_num);
        }
    }
    (old, new)
}

/// The lines the stage actions take for `selection`: side by side, every line of the rows it
/// covers, those with no line on its side included; unified, the lines it touches.
fn selection_lines(
    doc: &DiffDoc,
    selection: &TextSelection,
    gaps: Option<SelectionGaps>,
) -> HashSet<(usize, usize)> {
    match selection_rows(doc.layout, selection, gaps).filter(|_| doc.split) {
        Some((rows, _)) => rows
            .flat_map(|index| doc.layout.lines_of_row(index))
            .collect(),
        None => touched_lines(doc, selection),
    }
}

/// What `paint_rows` draws: the diff, its layout, where its content starts on screen and its
/// columns.
struct RowsView<'a> {
    doc: &'a DiffDoc<'a>,
    top: f32,
    left: f32,
    width: f32,
    columns: &'a [Column],
    /// Clicks place the caret and select text (not in the Compare tab's stream).
    interactive: bool,
    /// Lines can be staged, unstaged or discarded.
    selectable: bool,
    /// Which can't, in a diff where they otherwise could: the buttons are off and say why.
    lines_off: Option<LinesOff>,
    /// The right-click menu offers the history of the selected lines (not in the Compare
    /// stream, which has no place to show it).
    line_history: bool,
    is_staged: bool,
    find: Option<&'a MatchList>,
    occurrences: Option<&'a MatchList>,
    /// Syntax colours of each line, by its position among all the lines, once highlighted.
    syntax: Option<&'a Highlights>,
}

/// Where the pointer is in the diff: a side, a place in a line, and whether it is over the
/// line numbers.
struct Hit {
    side: u8,
    at: TextPos,
    in_gutter: bool,
    /// Side by side, the row under the pointer when it has no line on `side`.
    gap: Option<usize>,
}

/// The place in the diff under `pos`; with `side`, on that side whatever the column (a drag
/// keeps to the side it started on).
fn hit_test(ui: &Ui, view: &RowsView, pos: Pos2, side: Option<u8>) -> Option<Hit> {
    let layout = view.doc.layout;
    if layout.rows.is_empty() {
        return None;
    }
    let side = side.unwrap_or(match view.columns {
        [_, right] if pos.x >= right.left - DIVIDER_W * 0.5 => 1,
        _ => 0,
    });
    let column = &view.columns[(side as usize).min(view.columns.len() - 1)];
    let y = pos.y - view.top;
    let index = layout
        .rows
        .partition_point(|r| r.top + r.height <= y)
        .min(layout.rows.len() - 1);
    let line_of = |row: &LayoutRow| {
        let line = if side == 1 { row.right } else { row.left };
        (line != NO_LINE).then(|| layout.hunk_base(row.hunk as usize) + line)
    };
    let in_gutter = pos.x < column.left + column.gutter;
    let row = &layout.rows[index];
    if let Some(line) = line_of(row) {
        let text = view.doc.text(line);
        let code = CodeLine {
            text: &text,
            color: text_primary(),
            highlights: &[],
            x: column.text_x(),
            top: view.top + row.top,
            wrap: column.wrap,
            caret: None,
            tokens: &[],
        };
        let col = nearest_byte(ui.painter(), editor_row_height(), &code, pos);
        return Some(Hit {
            side,
            at: TextPos::new(line, col),
            in_gutter,
            gap: None,
        });
    }
    // No line on this side here (an addition seen from the left): the end of the line above,
    // else the start of the line below. Side by side the layout knows those rows; a run of
    // thousands of added lines is not walked on every frame the pointer is over it.
    let side_rows = layout
        .prev_on_side
        .get(index)
        .map(|prev| (prev[side as usize], layout.first_on_side[side as usize]));
    let (above, below) = match side_rows {
        Some((above, below)) => (
            (above != NO_LINE)
                .then(|| line_of(&layout.rows[above as usize]))
                .flatten(),
            (below != NO_LINE)
                .then(|| line_of(&layout.rows[below as usize]))
                .flatten(),
        ),
        None => (
            layout.rows[..index].iter().rev().find_map(line_of),
            layout.rows[index..].iter().find_map(line_of),
        ),
    };
    let gap = Some(index);
    if let Some(line) = above {
        return Some(Hit {
            side,
            at: TextPos::new(line, view.doc.text(line).len()),
            in_gutter,
            gap,
        });
    }
    Some(Hit {
        side,
        at: TextPos::new(below?, 0),
        in_gutter,
        gap,
    })
}

/// Draws the hunk banners and the rows of the diff that are inside the clip rect, and turns
/// clicks, drags and the right-click menu into the caret, the selection and actions.
fn paint_rows(ui: &mut Ui, view: &RowsView, state: &mut DiffSelectionState) -> Option<DiffAction> {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let clip = ui.clip_rect();
    let layout = view.doc.layout;
    let mut requested_action = None;
    let mut on_hunk_btn = false;

    // Register text content interaction first, so hunk buttons registered later take click precedence
    let content_response = view.interactive.then(|| {
        let content =
            Rect::from_min_size(pos2(view.left, view.top), vec2(view.width, layout.height));
        ui.interact(
            content.intersect(clip),
            ui.make_persistent_id("diff_text"),
            Sense::click_and_drag(),
        )
    });

    for (hunk, top) in layout.banner_tops.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(view.left, view.top + top), vec2(view.width, BANNER_H));
        if !rect.intersects(clip) {
            continue;
        }
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(crate::theme::RADIUS_ROW),
            hunk_bg(),
        );
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(crate::theme::RADIUS_ROW),
            Stroke::new(1.0, hunk_border()),
            egui::epaint::StrokeKind::Inside,
        );

        let mut right_cursor = rect.right() - 8.0;
        if (view.selectable || view.lines_off.is_some()) && view.interactive {
            let btn_h = 18.0;
            let btn_y = rect.top() + (BANNER_H - btn_h) * 0.5;
            let off = view
                .lines_off
                .and_then(|off| off.why(view.doc.layout.parsed.hunks[hunk].other_bytes));

            let mut draw_btn = |right: f32,
                                w: f32,
                                label: &'static str,
                                color: Color32,
                                id_tag: &str|
             -> (Rect, bool) {
                let btn_rect = Rect::from_min_size(pos2(right - w, btn_y), vec2(w, btn_h));
                let btn_id = ui.make_persistent_id(("hunk_btn", hunk, id_tag));
                let on = off.is_none();
                // Off too it takes the click, which the lines under it would take for a selection.
                let resp = ui.interact(btn_rect.intersect(clip), btn_id, Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, label));
                let resp = match off {
                    Some(why) => resp.on_hover_text(why),
                    None => resp,
                };
                let color = if on { color } else { text_muted() };
                let hovered = on && resp.hovered();
                if hovered {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    on_hunk_btn = true;
                }
                let fill = color.gamma_multiply(if resp.is_pointer_button_down_on() {
                    0.30
                } else if hovered {
                    0.20
                } else {
                    0.10
                });
                let stroke =
                    Stroke::new(1.0, color.gamma_multiply(if hovered { 0.90 } else { 0.60 }));
                let text_col = if hovered { text_bright() } else { color };
                ui.painter().rect_filled(
                    btn_rect,
                    CornerRadius::same(crate::theme::RADIUS_ROW),
                    fill,
                );
                ui.painter().rect_stroke(
                    btn_rect,
                    CornerRadius::same(crate::theme::RADIUS_ROW),
                    stroke,
                    egui::epaint::StrokeKind::Inside,
                );
                ui.painter().text(
                    btn_rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    font_small(),
                    text_col,
                );
                (btn_rect, on && resp.clicked())
            };

            if view.is_staged {
                let (_, clicked) =
                    draw_btn(right_cursor, 96.0, "- Unstage Hunk", warning(), "unstage");
                right_cursor -= 96.0 + 8.0;
                if clicked {
                    requested_action = Some(DiffAction::UnstageHunk(hunk));
                }
            } else {
                let (_, clicked_stage) = draw_btn(
                    right_cursor,
                    86.0,
                    "\u{E3D4} Stage Hunk",
                    success(),
                    "stage",
                );
                right_cursor -= 86.0 + 6.0;
                if clicked_stage {
                    requested_action = Some(DiffAction::StageHunk(hunk));
                }

                let (_, clicked_discard) =
                    draw_btn(right_cursor, 80.0, "Discard Hunk", danger(), "discard");
                right_cursor -= 80.0 + 8.0;
                if clicked_discard {
                    requested_action = Some(DiffAction::DiscardHunk(hunk));
                }
            }
        }

        let header_clip =
            Rect::from_min_max(rect.min, pos2(right_cursor.max(rect.left()), rect.bottom()));
        ui.painter()
            .with_clip_rect(header_clip.intersect(clip))
            .text(
                pos2(rect.left() + 10.0, rect.center().y),
                Align2::LEFT_CENTER,
                layout.parsed.header(view.doc.text, hunk),
                font_editor(),
                hunk_text(),
            );
    }

    if let Some(response) = content_response {
        let (pointer, pressed, down, shift, ctrl) = ui.input(|i| {
            let ev_mods = i.raw.events.iter().find_map(|e| match e {
                egui::Event::PointerButton { modifiers, .. } => Some(*modifiers),
                _ => None,
            });
            let mods = ev_mods.unwrap_or(i.modifiers);
            (
                i.pointer.interact_pos().or(i.pointer.hover_pos()),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                mods.shift || i.modifiers.shift,
                mods.command || mods.ctrl || i.modifiers.command || i.modifiers.ctrl,
            )
        });
        let doc = view.doc;
        if let Some(pos) = pointer {
            // Where the pointer is, found once a frame (each lookup lays out the line under
            // it); a drag keeps to its side, which is found again only when it is the other.
            let hovered = response
                .hovered()
                .then(|| hit_test(ui, view, pos, None))
                .flatten();
            if pressed && response.hovered() && !on_hunk_btn && requested_action.is_none() {
                if let Some(hit) = &hovered {
                    if view.selectable && ctrl {
                        if state.picked_lines.is_empty()
                            && let Some(sel) = state.view.selection
                        {
                            state.picked_lines = selection_lines(doc, &sel, state.gaps());
                        }
                        // On a row with no line on this side, the row itself, not the one above.
                        let row: Vec<_> = match hit.gap {
                            Some(index) => layout.lines_of_row(index).collect(),
                            None => layout.row_lines(layout.line_at(hit.at.line as usize)),
                        };
                        if !row.iter().any(|key| state.picked_lines.contains(key)) {
                            state.picked_lines.extend(row);
                            let caret = TextSelection::caret(hit.side, hit.at);
                            state.view.selection = Some(caret);
                            state.gaps = Some(SelectionGaps {
                                selection: caret,
                                anchor: hit.gap,
                                caret: hit.gap,
                            });
                        } else {
                            for key in &row {
                                state.picked_lines.remove(key);
                            }
                            if state.picked_lines.is_empty() {
                                state.view.selection = None;
                            }
                        }
                        state.view.dragging = None;
                        state.picked_version = state.picked_version.wrapping_add(1);
                    } else {
                        if !shift && !state.picked_lines.is_empty() {
                            state.picked_lines.clear();
                            state.picked_version = state.picked_version.wrapping_add(1);
                        }
                        // Shift extends the selection from where it was started, gap row and all.
                        let anchor = match state.gaps() {
                            Some(gaps) if shift && gaps.selection.side == hit.side => gaps.anchor,
                            _ => hit.gap,
                        };
                        state
                            .view
                            .press(doc, hit.side, hit.at, hit.in_gutter, shift);
                        state.gaps = state.view.selection.map(|selection| SelectionGaps {
                            selection,
                            anchor,
                            caret: hit.gap,
                        });
                        let span = layout.span(hit.at.line);
                        state.active_file_caret = None;
                        if span.kind != LineKind::Del && span.new_num > 0 {
                            state.active_file_line = Some(span.new_num as usize);
                            state.active_file_caret = Some(hit.at);
                        } else if span.old_num > 0 {
                            state.active_file_line = Some(span.old_num as usize);
                        }
                    }
                    let block = layout
                        .block_of
                        .get(hit.at.line as usize)
                        .copied()
                        .unwrap_or(NO_LINE);
                    state.active_change = (block != NO_LINE).then_some(block as usize);
                }
            } else if down
                && let Some(selection) = state
                    .view
                    .selection
                    .filter(|_| state.view.dragging.is_some())
                && let Some((at, gap)) = match &hovered {
                    Some(hit) if hit.side == selection.side => Some((hit.at, hit.gap)),
                    _ => hit_test(ui, view, pos, Some(selection.side)).map(|hit| (hit.at, hit.gap)),
                }
            {
                let anchor = state.gaps().and_then(|gaps| gaps.anchor);
                state.view.drag_to(doc, at);
                state.gaps = state.view.selection.map(|selection| SelectionGaps {
                    selection,
                    anchor,
                    caret: gap,
                });
            }
            if let Some(hit) = hovered {
                if !ctrl {
                    if response.triple_clicked() {
                        state.view.select_line(doc, hit.side, hit.at);
                    } else if response.double_clicked() && !hit.in_gutter {
                        state.view.select_word(doc, hit.side, hit.at);
                    }
                }
                if response.secondary_clicked()
                    && state.picked_lines.is_empty()
                    && !state
                        .view
                        .selection
                        .is_some_and(|s| s.contains(hit.side, hit.at))
                {
                    state.view.selection = Some(TextSelection::caret(hit.side, hit.at));
                }
                if state.view.dragging.is_none() && !on_hunk_btn {
                    ui.ctx()
                        .set_cursor_icon(if hit.in_gutter || (view.selectable && ctrl) {
                            CursorIcon::Default
                        } else {
                            CursorIcon::Text
                        });
                }
            }
        }
        if !down {
            state.view.dragging = None;
        }
        // What the actions take, derived again only when the selection, the picked lines or
        // the diff change: a whole-file selection touches every line.
        let gaps = state.gaps();
        let seen = (
            state.view.selection,
            gaps,
            state.picked_version,
            layout.serial,
        );
        if view.selectable && state.selection_seen != Some(seen) {
            state.selection_seen = Some(seen);
            if state.picked_lines.is_empty() {
                state.selected_lines = state
                    .view
                    .selection
                    .map(|s| selection_lines(doc, &s, gaps))
                    .unwrap_or_default();
            } else {
                state.selected_lines = state.picked_lines.clone();
                if let Some(sel) = state.view.selection.filter(|s| !s.is_empty()) {
                    state
                        .selected_lines
                        .extend(selection_lines(doc, &sel, gaps));
                }
            }
            // Side by side, a selection on one side takes the whole rows it touches.
            let touched: Vec<_> = state.selected_lines.iter().copied().collect();
            state
                .selected_lines
                .extend(touched.into_iter().flat_map(|key| layout.row_lines(key)));
            state.selected_changes = state
                .selected_lines
                .iter()
                .filter(|&&(h, l)| doc.kind(layout.hunk_base(h) + l as u32) != LineKind::Context)
                .count();
            state.selected_other_bytes = state
                .selected_lines
                .iter()
                .any(|&(hunk, _)| layout.parsed.hunks[hunk].other_bytes);
        }
        let lines_seen = (state.view.selection, layout.serial);
        if state.file_lines_seen != Some(lines_seen) {
            state.file_lines_seen = Some(lines_seen);
            state.file_lines = state
                .view
                .selection
                .map_or((None, None), |s| selected_file_lines(doc, &s));
        }
        selection_menu(&response, view, state, &mut requested_action);
    }

    // Side by side, the rows a selection on one side covers are marked on the other side too,
    // and on its own side where it has no line.
    let mirror = match view.columns {
        [_, _] => state
            .view
            .selection
            .and_then(|selection| mirrored_rows(layout, &selection, state.gaps())),
        _ => None,
    };
    let mirrored = |side: Side, index: usize, line: u32| {
        mirror
            .as_ref()
            .filter(|m| (m.side == side.index() || line == NO_LINE) && m.rows.contains(&index))
            .map(|m| m.caret_only)
    };
    let rows = &layout.rows;
    let first = rows.partition_point(|r| view.top + r.top + r.height < clip.top());
    for (index, row) in rows
        .iter()
        .enumerate()
        .skip(first)
        .take_while(|(_, r)| view.top + r.top <= clip.bottom())
    {
        let (top, bottom) = (view.top + row.top, view.top + row.top + row.height);
        let cell = |column: &Column| {
            Rect::from_min_max(
                pos2(column.left, top),
                pos2(column.left + column.width, bottom),
            )
        };
        match view.columns {
            [left, right] => {
                diff_cell(
                    ui,
                    view,
                    state,
                    cell(left),
                    left,
                    Side::Left,
                    row.hunk,
                    row.left,
                    mirrored(Side::Left, index, row.left),
                );
                let divider =
                    Rect::from_min_max(pos2(left.left + left.width, top), pos2(right.left, bottom));
                fill_crisp(ui.painter(), divider, diff_empty_bg());
                ui.painter().line_segment(
                    [
                        pos2(divider.center().x, top),
                        pos2(divider.center().x, bottom),
                    ],
                    Stroke::new(1.0, diff_gutter_sep()),
                );
                diff_cell(
                    ui,
                    view,
                    state,
                    cell(right),
                    right,
                    Side::Right,
                    row.hunk,
                    row.right,
                    mirrored(Side::Right, index, row.right),
                );
            }
            [only, ..] => {
                diff_cell(
                    ui,
                    view,
                    state,
                    cell(only),
                    only,
                    Side::Unified,
                    row.hunk,
                    row.left,
                    None,
                );
            }
            [] => {}
        }
    }
    requested_action
}

/// Side by side, the rows a selection on one side covers, which the other side marks too.
struct Mirror {
    /// The side that marks them: not the selection's.
    side: u8,
    rows: std::ops::RangeInclusive<usize>,
    /// Only a caret: its row is framed, as the caret's own line is.
    caret_only: bool,
}

/// The rows `selection` covers, which the other side marks.
fn mirrored_rows(
    layout: &DiffLayout,
    selection: &TextSelection,
    gaps: Option<SelectionGaps>,
) -> Option<Mirror> {
    let (rows, caret_only) = selection_rows(layout, selection, gaps)?;
    Some(Mirror {
        side: 1 - selection.side.min(1),
        rows,
        caret_only,
    })
}

/// Side by side, the rows `selection` covers, and whether it is only a caret: from the row of
/// one end to the row of the other, each end on the row with no line it was dragged to if it
/// was, else on its line's row; a selection ending at the very start of a line leaves that line
/// out, with the rows above it that have no line on its side.
fn selection_rows(
    layout: &DiffLayout,
    selection: &TextSelection,
    gaps: Option<SelectionGaps>,
) -> Option<(std::ops::RangeInclusive<usize>, bool)> {
    let row = |line: u32| layout.line_row.get(line as usize).map(|&r| r as usize);
    let gaps = gaps.filter(|g| g.selection == *selection);
    let (anchor_gap, caret_gap) = gaps.map_or((None, None), |g| (g.anchor, g.caret));
    let ((start, start_gap), (end, end_gap)) = if selection.caret >= selection.anchor {
        ((selection.anchor, anchor_gap), (selection.caret, caret_gap))
    } else {
        ((selection.caret, caret_gap), (selection.anchor, anchor_gap))
    };
    let first = start_gap.map_or_else(|| row(start.line), Some)?;
    let mut last = end_gap.map_or_else(|| row(end.line), Some)?;
    if end_gap.is_none() && end.line > start.line && end.col == 0 {
        // The nearest row above with a line on the selection's side.
        last = last
            .checked_sub(1)
            .and_then(|above| layout.prev_on_side.get(above))
            .map(|prev| prev[selection.side.min(1) as usize])
            .filter(|&r| r != NO_LINE)
            .map_or(first, |r| r as usize)
            .max(first);
    }
    Some((
        first.min(last)..=first.max(last),
        selection.is_empty() && first == last,
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    Unified,
    Left,
    Right,
}

impl Side {
    /// The side a selection on this column is on.
    fn index(self) -> u8 {
        u8::from(self == Side::Right)
    }
}

/// One line of the diff in `rect`: its background, the changed-text tint, the search
/// matches, the selection and the caret, the text, and the gutter.
#[allow(clippy::too_many_arguments)]
fn diff_cell(
    ui: &mut Ui,
    view: &RowsView,
    state: &DiffSelectionState,
    rect: Rect,
    column: &Column,
    side: Side,
    hunk: u32,
    line: u32,
    mirrored: Option<bool>,
) {
    let row_h = editor_row_height();
    let paint_rect = rect;
    let gutter_rect = Rect::from_min_max(
        paint_rect.min,
        pos2(rect.left() + column.gutter, paint_rect.bottom()),
    );
    let separator = [
        pos2(gutter_rect.right(), paint_rect.top()),
        pos2(gutter_rect.right(), paint_rect.bottom()),
    ];
    let code_rect = Rect::from_min_max(pos2(gutter_rect.right(), paint_rect.top()), paint_rect.max);
    if line == NO_LINE {
        fill_crisp(ui.painter(), paint_rect, diff_empty_bg());
        if mirrored == Some(false) {
            fill_crisp(
                ui.painter(),
                code_rect,
                text_selection_bg().linear_multiply(0.5),
            );
        }
        ui.painter()
            .line_segment(separator, Stroke::new(1.0, diff_gutter_sep()));
        return;
    }
    let key = (hunk as usize, line as usize);
    let layout = view.doc.layout;
    let index = layout.hunk_base(key.0) + line;
    let diff_line = layout.span(index).line(view.doc.text);
    let is_selected = view.selectable && state.selected_lines.contains(&key);

    let (gutter_bg, code_bg, stripe, text_color, word_bg) = match diff_line {
        DiffLine::Add { .. } => (
            diff_add_gutter_bg(),
            diff_add_code_bg(),
            Some(diff_add()),
            diff_add_text(),
            diff_add_word_bg(),
        ),
        DiffLine::Del { .. } => (
            diff_del_gutter_bg(),
            diff_del_code_bg(),
            Some(diff_del()),
            diff_del_text(),
            diff_del_word_bg(),
        ),
        DiffLine::Context { .. } => (
            diff_gutter_bg(),
            diff_code_bg(),
            None,
            text_primary(),
            Color32::TRANSPARENT,
        ),
    };

    let raw = line_text(&diff_line);
    let text = expand_tabs(raw);
    let tokens = view
        .syntax
        .and_then(|found| found.lines.get(index as usize))
        .map(|tokens| colored_ranges(raw, tokens))
        .unwrap_or_default();
    let mut highlights = Vec::new();
    let mut code_bg = code_bg;
    if !matches!(diff_line, DiffLine::Context { .. }) {
        let ranges = layout.inline_ranges(view.doc.text, index);
        if ranges
            .first()
            .is_some_and(|r| r.start == 0 && r.end == TO_LINE_END)
        {
            // Changed as a whole (no line on the other side): the whole row takes the tint.
            code_bg = word_bg;
        } else {
            highlights.extend(ranges.iter().map(|range| Highlight {
                range: range.clone(),
                color: word_bg,
            }));
        }
    }
    let side_index = side.index();
    line_highlights(
        &mut highlights,
        &state.view,
        side_index,
        index,
        text.len(),
        view.find,
        view.occurrences,
    );
    let selection = state.view.selection.filter(|s| s.side == side_index);
    let caret = selection
        .filter(|s| s.caret.line == index)
        .map(|s| s.caret.col);
    let code = CodeLine {
        text: &text,
        color: text_color,
        highlights: &highlights,
        x: column.text_x(),
        top: rect.top(),
        wrap: column.wrap,
        caret,
        tokens: &tokens,
    };

    fill_crisp(ui.painter(), paint_rect, code_bg);
    if view.selectable && state.picked_lines.contains(&key) {
        fill_crisp(
            ui.painter(),
            paint_rect,
            selection_bg().linear_multiply(0.45),
        );
        ui.painter().rect_stroke(
            paint_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, selection_border()),
            egui::epaint::StrokeKind::Inside,
        );
    }
    // The rows selected on the other side, marked beside them.
    match mirrored {
        Some(false) => fill_crisp(ui.painter(), code_rect, text_selection_bg()),
        Some(true) if !state.picked_lines.contains(&key) => {
            ui.painter().rect_stroke(
                paint_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0, overlay(40)),
                egui::epaint::StrokeKind::Inside,
            );
        }
        _ => {}
    }
    let hovered = view.interactive
        && state.view.dragging.is_none()
        && ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| rect.contains(p) && ui.clip_rect().contains(p));
    if hovered {
        fill_crisp(ui.painter(), paint_rect, overlay(6));
    }
    // The caret's line, when nothing is selected, gets a frame.
    if caret.is_some()
        && selection.is_some_and(|s| s.is_empty())
        && !state.picked_lines.contains(&key)
    {
        ui.painter().rect_stroke(
            paint_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, overlay(40)),
            egui::epaint::StrokeKind::Inside,
        );
    }
    let code_clip = code_rect.intersect(ui.clip_rect());
    paint_code_line(ui.painter(), code_clip, row_h, &code);

    // The gutter stays put: its background, the change stripe, line numbers and sign. The
    // lines the actions take are marked here.
    if is_selected {
        fill_crisp(
            ui.painter(),
            gutter_rect,
            selection_bg().linear_multiply(0.85),
        );
    } else {
        fill_crisp(ui.painter(), gutter_rect, gutter_bg);
    }
    let stripe_color = if is_selected {
        Some(selection_stripe())
    } else {
        stripe
    };
    if let Some(color) = stripe_color {
        let stripe_rect = Rect::from_min_max(
            paint_rect.min,
            pos2(paint_rect.left() + 3.0, paint_rect.bottom()),
        );
        fill_crisp(ui.painter(), stripe_rect, color);
    }
    let first_row_y = rect.top() + row_h * 0.5;
    let number_color = if is_selected {
        mix(info(), text_bright(), 0.6)
    } else {
        diff_linenum()
    };
    let number = |ui: &Ui, x: f32, n: usize| {
        ui.painter().text(
            pos2(rect.left() + x, first_row_y),
            Align2::RIGHT_CENTER,
            n.to_string(),
            font_editor(),
            number_color,
        );
    };
    let (sign, sign_x) = match (&diff_line, side) {
        (DiffLine::Add { new_num, .. }, Side::Unified) => {
            number(ui, 80.0, *new_num);
            ("+", 88.0)
        }
        (DiffLine::Del { old_num, .. }, Side::Unified) => {
            number(ui, 38.0, *old_num);
            ("-", 88.0)
        }
        (
            DiffLine::Context {
                old_num, new_num, ..
            },
            Side::Unified,
        ) => {
            number(ui, 38.0, *old_num);
            number(ui, 80.0, *new_num);
            ("", 0.0)
        }
        (DiffLine::Context { old_num, .. }, Side::Left) => {
            number(ui, 38.0, *old_num);
            ("", 0.0)
        }
        (DiffLine::Context { new_num: num, .. } | DiffLine::Add { new_num: num, .. }, _) => {
            number(ui, 38.0, *num);
            ("+", 48.0)
        }
        (DiffLine::Del { old_num, .. }, _) => {
            number(ui, 38.0, *old_num);
            ("-", 48.0)
        }
    };
    if !sign.is_empty() && !matches!(diff_line, DiffLine::Context { .. }) {
        let sign_color = if is_selected {
            text_bright()
        } else if sign == "+" {
            diff_add()
        } else {
            diff_del()
        };
        ui.painter().text(
            pos2(rect.left() + sign_x, first_row_y),
            Align2::CENTER_CENTER,
            sign,
            font_editor(),
            sign_color,
        );
    }
    ui.painter()
        .line_segment(separator, Stroke::new(1.0, diff_gutter_sep()));
}

/// The right-click menu: stage, unstage or discard the selected lines (in a working-tree
/// diff), copy the selected text, select all.
fn selection_menu(
    response: &egui::Response,
    view: &RowsView,
    state: &mut DiffSelectionState,
    requested_action: &mut Option<DiffAction>,
) {
    crate::popup::context_menu(response, response.id, |ui| {
        if view.selectable || view.lines_off.is_some() {
            let changes = state.selected_changes;
            let label = |action: &str, dots: &str| {
                if changes > 0 {
                    format!("{action} Selected Lines ({changes}){dots}")
                } else {
                    format!("{action} Selected Lines{dots}")
                }
            };
            let mut item = |ui: &mut Ui, text: String, action: DiffAction| {
                let why = view
                    .lines_off
                    .and_then(|off| off.why(state.selected_other_bytes))
                    .or((changes == 0).then_some("Select lines of the diff first"));
                if crate::buttons::add_or_why(ui, why, egui::Button::new(text)).clicked() {
                    *requested_action = Some(action);
                    crate::popup::close(ui);
                }
            };
            if view.is_staged {
                item(ui, label("Unstage", ""), DiffAction::UnstageSelectedLines);
            } else {
                item(ui, label("Stage", ""), DiffAction::StageSelectedLines);
                item(
                    ui,
                    label("Discard", "..."),
                    DiffAction::DiscardSelectedLines,
                );
            }
            ui.separator();
        }
        let (old, new) = state.file_lines;
        if view.line_history {
            if ui
                .add_enabled(
                    old.is_some() || new.is_some(),
                    egui::Button::new("Show History of Selected Lines"),
                )
                .on_hover_text("The commits that changed these lines (git log -L)")
                .on_disabled_hover_text("Select lines first")
                .clicked()
            {
                *requested_action = Some(DiffAction::ShowLineHistory);
                crate::popup::close(ui);
            }
            ui.separator();
        }
        let selected = state.view.selected(view.doc);
        if crate::buttons::add_or_why(
            ui,
            selected.is_none().then_some("Select text first"),
            egui::Button::new("Copy").shortcut_text(crate::keys::Shortcut::Copy.label()),
        )
        .clicked()
        {
            if let Some(text) = selected {
                ui.ctx().copy_text(text);
            }
            crate::popup::close(ui);
        }
        if ui
            .add(
                egui::Button::new("Select All")
                    .shortcut_text(crate::keys::Shortcut::SelectAll.label()),
            )
            .clicked()
        {
            state.view.select_all(view.doc);
            crate::popup::close(ui);
        }
        if state.view.selection.is_some_and(|s| !s.is_empty()) || !state.picked_lines.is_empty() {
            ui.separator();
            if ui
                .button(crate::keys::Shortcut::Escape.hint("Deselect"))
                .clicked()
            {
                *requested_action = Some(DiffAction::ClearSelection);
                crate::popup::close(ui);
            }
        }
    });
}

/// The diff in its own vertical scroll area, with the overview ruler at its right, sideways
/// scrolling per column (or wrapped lines), the Ctrl+F bar and, side by side, the divider
/// that resizes the sides.
#[allow(clippy::too_many_arguments)]
fn render_scrolled_diff(
    ui: &mut Ui,
    text: &Arc<str>,
    file_path: &str,
    split: bool,
    state: &mut DiffSelectionState,
    is_working_tree: bool,
    is_staged: bool,
    options: DiffViewOptions,
) -> Option<DiffAction> {
    let available = ui.available_rect_before_wrap();
    let full = Rect::from_min_size(
        available.min,
        vec2(available.width().max(300.0), available.height().max(100.0)),
    );
    let row_h = editor_row_height();
    let char_w = char_width(ui);
    let code_w = full.width() - RULER_W;
    let mode = if split { "split" } else { "unified" };

    let split_id = ui.make_persistent_id(("diff_split_ratio", file_path));
    let mut columns: Vec<Column> = if split {
        let ratio: f32 = ui.data(|d| d.get_temp(split_id)).unwrap_or(0.5);
        let content_w = (code_w - DIVIDER_W).max(200.0);
        let left_w = (content_w * ratio).round().clamp(80.0, content_w - 80.0);
        let right_w = (content_w - left_w).max(80.0);
        vec![
            Column::new(full.left(), left_w, SPLIT_GUTTER, 10.0),
            Column::new(
                full.left() + left_w + DIVIDER_W,
                right_w,
                SPLIT_GUTTER,
                10.0,
            ),
        ]
    } else {
        vec![Column::new(full.left(), code_w, UNIFIED_GUTTER, 14.0)]
    };

    if options.word_wrap {
        for column in &mut columns {
            column.wrap = wrap_columns(column.view_w, char_w);
        }
    }
    let key = LayoutKey {
        split,
        wrap: (columns[0].wrap, columns[columns.len() - 1].wrap),
        row_h: row_h.to_bits(),
        tab: editor_tab_size(),
        ignore_trim_whitespace: options.ignore_trim_whitespace,
    };
    let mut built = false;
    let layout_id = ui.make_persistent_id(("diff_layout", mode, file_path));
    let previous = peek_cached::<DiffLayout>(ui.ctx(), DIFF_SLOT, layout_id)
        .filter(|p| !p.current(text, &key));
    let layout = cached(
        ui,
        DIFF_SLOT,
        layout_id,
        |layout: &DiffLayout| layout.current(text, &key),
        || {
            built = true;
            DiffLayout::build_from(text, key, row_h, previous.as_deref())
        },
    );
    drop(previous);
    layout.request_alignment(ui.ctx(), text);
    if built {
        // Switching modes builds the other layout again (a few ms on 100k lines) rather than
        // keeping both of a long diff.
        let other = if split { "unified" } else { "split" };
        forget_cached::<DiffLayout>(
            ui.ctx(),
            DIFF_SLOT,
            ui.make_persistent_id(("diff_layout", other, file_path)),
        );
    }
    let doc = DiffDoc {
        text,
        layout: &layout,
        split,
    };
    let syntax = highlights(
        ui.ctx(),
        ui.make_persistent_id(("diff_syntax", file_path)),
        text,
        file_path,
        || layout.syntax_lines(),
    );

    // The keyboard moves the caret before anything is drawn.
    state.view.fit_to(&doc);
    if let Some(text) = state.view.handle_keys(ui, &doc) {
        ui.ctx().copy_text(text);
    }
    if !split && state.view.selection.is_some_and(|s| s.side == 1) {
        state.view.selection = None;
    }

    if !options.word_wrap {
        let (left_len, right_len) = layout.widths;
        let caret = state
            .view
            .selection
            .filter(|_| state.view.reveal)
            .map(|s| (s.side as usize, s.caret));
        if split && columns.len() >= 2 {
            let max_len = left_len.max(right_len);
            for column in &mut columns {
                column.content_w = max_len as f32 * char_w + 20.0;
            }
            let max_scroll = columns
                .iter()
                .map(|c| (c.content_w - c.view_w).max(0.0))
                .fold(0.0, f32::max);
            let shared_id = ui.make_persistent_id(("diff_scroll_x_shared", mode, file_path));
            let mut scroll_x: f32 = ui
                .data(|d| d.get_temp(shared_id))
                .or_else(|| {
                    ui.data(|d| {
                        d.get_temp(ui.make_persistent_id((
                            "diff_scroll_x",
                            mode,
                            0usize,
                            file_path,
                        )))
                    })
                })
                .unwrap_or(0.0);
            let total_area = Rect::from_x_y_ranges(
                columns[0].left..=columns[1].left + columns[1].width,
                full.y_range(),
            );
            scroll_x -= wheel_scroll_x(ui, total_area);
            if let Some(x) = state.restore_x.take() {
                scroll_x = x;
            }
            // Keep a caret moved by the keyboard or the search in view sideways too.
            if let Some((side, at)) = caret {
                let text = doc.text(at.line);
                let x = text[..at.col.min(text.len())].chars().count() as f32 * char_w;
                let view_w = columns[side.min(columns.len() - 1)].view_w;
                if x < scroll_x {
                    scroll_x = (x - 40.0).max(0.0);
                } else if x > scroll_x + view_w - 20.0 {
                    scroll_x = x - view_w + 60.0;
                }
            }
            let clamped = scroll_x.clamp(0.0, max_scroll);
            state.scroll_x = clamped;
            ui.data_mut(|d| d.insert_temp(shared_id, clamped));
            for (index, column) in columns.iter_mut().enumerate() {
                column.scroll_x = clamped;
                let id = ui.make_persistent_id(("diff_scroll_x", mode, index, file_path));
                ui.data_mut(|d| d.insert_temp(id, clamped));
            }
        } else {
            let lengths = [left_len.max(right_len); 2];
            let restore_x = state.restore_x.take();
            for (index, column) in columns.iter_mut().enumerate() {
                column.content_w = lengths[index.min(lengths.len() - 1)] as f32 * char_w + 20.0;
                let max_scroll = (column.content_w - column.view_w).max(0.0);
                let id = ui.make_persistent_id(("diff_scroll_x", mode, index, file_path));
                let area =
                    Rect::from_x_y_ranges(column.left..=column.left + column.width, full.y_range());
                let mut scroll_x: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
                scroll_x -= wheel_scroll_x(ui, area);
                if let Some(x) = restore_x {
                    scroll_x = x;
                }
                // Keep a caret moved by the keyboard or the search in view sideways too.
                if let Some((_, at)) = caret.filter(|(side, _)| *side == index) {
                    let text = doc.text(at.line);
                    let x = text[..at.col.min(text.len())].chars().count() as f32 * char_w;
                    if x < scroll_x {
                        scroll_x = (x - 40.0).max(0.0);
                    } else if x > scroll_x + column.view_w - 20.0 {
                        scroll_x = x - column.view_w + 60.0;
                    }
                }
                column.scroll_x = scroll_x.clamp(0.0, max_scroll);
                ui.data_mut(|d| d.insert_temp(id, column.scroll_x));
                state.scroll_x = column.scroll_x;
            }
        }
    }
    let show_slides = columns.iter().any(|c| c.content_w > c.view_w);
    let scroll_rect = Rect::from_min_size(
        full.min,
        vec2(
            code_w,
            full.height() - if show_slides { SLIDE_BAR_H } else { 0.0 },
        ),
    );

    // The Ctrl+F bar and its matches, and the occurrences of the selection.
    let span = |line: u32| layout.line_span(line);
    let search = |key: &MatchKey| {
        cached_matches(&layout.find, key, || {
            find_all(&doc, key, &span, MarkKind::FindMatch)
        })
    };
    state.view.prefill_find(&doc);
    let shown = state.view.find.key().map(|key| search(&key));
    let mut find_step = None;
    if state.view.find.open
        && let Some(action) = find_bar(
            ui,
            ui.make_persistent_id(("diff_find", file_path)),
            scroll_rect,
            &mut state.view,
            shown.as_deref(),
        )
    {
        match action {
            FindAction::Next => find_step = Some(true),
            FindAction::Previous => find_step = Some(false),
            FindAction::Close => {}
        }
    }
    let find = state.view.find.key().map(|key| {
        let list = search(&key);
        state.view.follow_matches(&doc, &list, &key, find_step);
        list
    });
    let occurrences = state.view.occurrence_query(&doc).map(|key| {
        cached_matches(&layout.occurrences, &key, || {
            find_all(&doc, &key, &span, MarkKind::Occurrence)
        })
    });

    // While the bar is open the text starts below it.
    let text_rect = below_find_bar(
        ui,
        ui.make_persistent_id(("diff_find", file_path)),
        scroll_rect,
        state.view.find.open,
    );
    let offset_id = ui.make_persistent_id(("diff_ruler_offset", mode, file_path));
    let mut area = egui::ScrollArea::vertical()
        .id_salt(("diff_v_scroll", mode, file_path))
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden);
    // A change block brought to the middle of the view (from its top when taller than it).
    let focus_offset = |block: usize, view_h: f32| {
        layout.block_span(block).map_or(0.0, |(top, bottom)| {
            panel_kit::centred_offset(top, bottom, view_h, 2.0 * row_h)
        })
    };
    let relaid = state.anchor.filter(|anchor| anchor.serial != layout.serial);
    // Another diff of the file (the whole file or the changes only, whitespace shown or not):
    // the change that was in view comes to the middle. The line at the top would not do: with
    // the changes only, several hunks share the view, and the line at its top may be hundreds
    // of lines from that change in the whole file.
    let refocused = relaid
        .filter(|anchor| anchor.lines != layout.parsed.lines.len())
        .and_then(|anchor| layout.focused_block(&anchor));
    if let Some(offset) = ui.data_mut(|d| d.remove_temp::<f32>(offset_id)) {
        area = area.vertical_scroll_offset(offset);
    } else if let Some(block) = refocused {
        state.initial_focus = true;
        state.active_change = Some(block);
        area = area.vertical_scroll_offset(focus_offset(block, scroll_rect.height()));
    } else if let Some(block) = relaid.and_then(|anchor| layout.hunk_start_block(&anchor)) {
        // The changes only, shown from their first hunk, became the whole file, where that
        // hunk is far down: its change comes to the middle rather than the file's first line.
        state.initial_focus = true;
        state.active_change = Some(block);
        area = area.vertical_scroll_offset(focus_offset(block, scroll_rect.height()));
    } else if let Some(offset) = relaid.and_then(|anchor| layout.offset_of(&anchor)) {
        // A new layout of the diff on screen: the same line stays at the top.
        state.initial_focus = true;
        area = area.vertical_scroll_offset(offset);
    } else if !state.initial_focus && !layout.blocks.is_empty() {
        state.initial_focus = true;
        state.active_change = Some(0);
        area = area.vertical_scroll_offset(focus_offset(0, scroll_rect.height()));
    }
    let mut requested_action = None;
    let output = ui
        .scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
            // An offset set past last frame's end (the line kept at the top of a taller
            // layout) must not spring back towards it.
            ui.spacing_mut().scroll.kinetic.rubber_band = false;
            area.show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(code_w, layout.height), Sense::hover());
                let view = RowsView {
                    doc: &doc,
                    top: rect.top(),
                    left: rect.left(),
                    width: code_w,
                    columns: &columns,
                    interactive: true,
                    selectable: is_working_tree
                        && !options.lines_off.is_some_and(|off| off.everywhere),
                    lines_off: options.lines_off.filter(|_| is_working_tree),
                    line_history: true,
                    is_staged,
                    find: find.as_deref(),
                    occurrences: occurrences.as_deref(),
                    syntax: syntax.as_deref(),
                };
                requested_action = paint_rows(ui, &view, state);
            })
        })
        .inner;
    let offset = output.state.clamped_offset().y;
    let view_h = output.inner_rect.height();
    state.anchor = layout.anchor_at(offset, view_h, state.active_change);

    // Keep the caret in view after the keyboard or the search moved it, step between change
    // blocks from the header arrows (wrapping around), and scroll while a selection is dragged
    // past the top or the bottom.
    let mut scroll_to = None;
    if state
        .active_change
        .is_some_and(|i| i >= layout.blocks.len())
    {
        state.active_change = None;
    }
    if let Some(forward) = state.change_step.take()
        && !layout.blocks.is_empty()
    {
        let count = layout.blocks.len();
        let desired_offset = |index: usize| focus_offset(index, view_h);
        let next = if let Some(current) = state.active_change {
            if forward {
                (current + 1) % count
            } else {
                (current + count - 1) % count
            }
        } else if let Some(sel) = state.view.selection {
            let line = if forward {
                sel.end().line
            } else {
                sel.start().line
            };
            let block = layout
                .block_of
                .get(line as usize)
                .copied()
                .unwrap_or(NO_LINE);
            if block != NO_LINE {
                let b = block as usize;
                if forward {
                    (b + 1) % count
                } else {
                    (b + count - 1) % count
                }
            } else {
                let after = layout.blocks.partition_point(|(rem, _)| rem.start <= line);
                if forward {
                    after % count
                } else {
                    (after + count - 1) % count
                }
            }
        } else if forward {
            (0..count)
                .find(|&i| desired_offset(i) > offset + 1.0)
                .unwrap_or(0)
        } else {
            (0..count)
                .rev()
                .find(|&i| desired_offset(i) + 1.0 < offset)
                .unwrap_or(count - 1)
        };
        state.active_change = Some(next);
        scroll_to = Some(desired_offset(next));
    }
    if std::mem::take(&mut state.view.reveal)
        && let Some((top, bottom)) = state
            .view
            .selection
            .and_then(|s| layout.line_span(s.caret.line))
    {
        let cover = crate::inspector::code_view::find_bar_cover(
            ui.ctx(),
            ui.make_persistent_id(("diff_find", file_path)),
            text_rect,
            state.view.find.open,
        );
        scroll_to = reveal_offset(top, bottom, offset, view_h, cover);
    }
    if state.view.dragging.is_some()
        && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
    {
        let inner = output.inner_rect;
        if pos.y < inner.top() {
            scroll_to = Some((offset - (inner.top() - pos.y).min(60.0)).max(0.0));
        } else if pos.y > inner.bottom() {
            scroll_to = Some(offset + (pos.y - inner.bottom()).min(60.0));
        }
    }

    let ruler_rect = Rect::from_min_max(
        pos2(scroll_rect.right(), full.top()),
        pos2(full.right(), scroll_rect.bottom()),
    );
    let cursor = state
        .view
        .selection
        .and_then(|s| layout.line_span(s.caret.line))
        .or_else(|| state.active_change.and_then(|b| layout.block_span(b)))
        .map(|(top, bottom)| (top + bottom) * 0.5);
    let empty = MatchList::default();
    let matches = [
        occurrences.as_deref().unwrap_or(&empty).marks.as_slice(),
        find.as_deref().unwrap_or(&empty).marks.as_slice(),
    ];
    let view = RulerView {
        content_h: output.content_size.y,
        view_h,
        offset,
    };
    let ruler_id = ui.make_persistent_id(("diff_ruler", mode, file_path));
    let content = RulerContent {
        changes: Some(&layout.changes),
        matches: &matches,
        cursor,
    };
    if let Some(offset) = overview_ruler(ui, ruler_id, ruler_rect, &view, &content) {
        scroll_to = Some(offset);
    }
    if let Some(offset) = scroll_to {
        ui.data_mut(|d| d.insert_temp(offset_id, offset));
        ui.ctx().request_repaint();
    }

    if show_slides {
        let bar = Rect::from_min_max(
            pos2(full.left(), scroll_rect.bottom()),
            pos2(scroll_rect.right(), full.bottom()),
        );
        paint_slide_bars(ui, bar, &mut columns, file_path, mode);
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(scroll_rect.right(), scroll_rect.bottom()), full.max),
            CornerRadius::ZERO,
            diff_gutter_bg(),
        );
    }

    if split {
        // The divider between the sides resizes them; a double click splits them evenly.
        let x = columns[0].left + columns[0].width + DIVIDER_W * 0.5;
        let handle = Rect::from_min_max(pos2(x - 3.0, full.top()), pos2(x + 3.0, full.bottom()));
        let response = ui.interact(handle, split_id, Sense::click_and_drag());
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeColumn);
            ui.painter().line_segment(
                [pos2(x, full.top()), pos2(x, full.bottom())],
                Stroke::new(2.0, accent()),
            );
        }
        let content_w = (code_w - DIVIDER_W).max(200.0);
        if response.dragged() {
            let ratio =
                ((columns[0].width + response.drag_delta().x) / content_w).clamp(0.15, 0.85);
            ui.data_mut(|d| d.insert_temp(split_id, ratio));
            ui.ctx().request_repaint();
        }
        if response.double_clicked() {
            ui.data_mut(|d| d.insert_temp(split_id, 0.5_f32));
            ui.ctx().request_repaint();
        }
    }

    ui.advance_cursor_after_rect(full);
    requested_action
}

fn paint_slide_bars(ui: &mut Ui, bar: Rect, columns: &mut [Column], file_path: &str, mode: &str) {
    ui.painter()
        .rect_filled(bar, CornerRadius::ZERO, diff_empty_bg());
    ui.painter().line_segment(
        [bar.left_top(), bar.right_top()],
        Stroke::new(1.0, diff_gutter_sep()),
    );
    let is_split = columns.len() >= 2;
    let mut updated_scroll = None;
    for (index, column) in columns.iter_mut().enumerate() {
        let gutter = Rect::from_min_max(
            pos2(column.left, bar.top()),
            pos2(column.left + column.gutter, bar.bottom()),
        );
        ui.painter()
            .rect_filled(gutter, CornerRadius::ZERO, diff_gutter_bg());
        ui.painter().line_segment(
            [gutter.right_top(), gutter.right_bottom()],
            Stroke::new(1.0, diff_gutter_sep()),
        );
        if index > 0 {
            let x = column.left - DIVIDER_W * 0.5;
            ui.painter().line_segment(
                [pos2(x, bar.top()), pos2(x, bar.bottom())],
                Stroke::new(1.0, diff_gutter_sep()),
            );
        }
        let track = Rect::from_min_max(
            pos2(gutter.right(), bar.top()),
            pos2(column.left + column.width, bar.bottom()),
        );
        let id = ui.make_persistent_id(("diff_slide", mode, index, file_path));
        if slide_bar(
            ui,
            id,
            track,
            column.view_w,
            column.content_w,
            &mut column.scroll_x,
        ) {
            updated_scroll = Some(column.scroll_x);
            let scroll_id = ui.make_persistent_id(("diff_scroll_x", mode, index, file_path));
            ui.data_mut(|d| d.insert_temp(scroll_id, column.scroll_x));
        }
    }
    if let Some(new_scroll) = updated_scroll
        && is_split
    {
        let shared_id = ui.make_persistent_id(("diff_scroll_x_shared", mode, file_path));
        ui.data_mut(|d| d.insert_temp(shared_id, new_scroll));
        for (index, col) in columns.iter_mut().enumerate() {
            col.scroll_x = new_scroll;
            let scroll_id = ui.make_persistent_id(("diff_scroll_x", mode, index, file_path));
            ui.data_mut(|d| d.insert_temp(scroll_id, new_scroll));
        }
    }
}

/// A unified diff drawn into the surrounding layout (the Compare tab's stream), which scrolls
/// it: rows as wide as the longest line, the gutter pinned to the left of the view; with word
/// wrap, rows as wide as the view.
fn render_unified_embedded(
    ui: &mut Ui,
    text: &Arc<str>,
    file_path: &str,
    options: DiffViewOptions,
    selection: Option<EmbeddedSelection>,
) -> Arc<DiffLayout> {
    let row_h = editor_row_height();
    let char_w = char_width(ui);
    let view = ui.clip_rect();
    let start = ui.cursor().min;
    let mut column = Column::new(view.left(), view.width(), UNIFIED_GUTTER, 14.0);
    if options.word_wrap {
        column = Column::new(start.x, ui.available_width(), UNIFIED_GUTTER, 14.0);
        column.wrap = wrap_columns(column.view_w, char_w);
    }
    let key = LayoutKey {
        split: false,
        wrap: (column.wrap, column.wrap),
        row_h: row_h.to_bits(),
        tab: editor_tab_size(),
        ignore_trim_whitespace: options.ignore_trim_whitespace,
    };
    let mut built = false;
    let layout = cached(
        ui,
        EMBEDDED_SLOT,
        embedded_layout_id(text, false),
        |layout: &DiffLayout| layout.is_for(text, &key),
        || {
            built = true;
            DiffLayout::build(text, key, row_h)
        },
    );
    if built {
        forget_cached::<DiffLayout>(ui.ctx(), EMBEDDED_SLOT, embedded_layout_id(text, true));
    }
    let (left_len, right_len) = layout.widths;
    let width = if options.word_wrap {
        ui.available_width()
    } else {
        (left_len.max(right_len) as f32 * char_w + UNIFIED_GUTTER + 60.0).max(ui.available_width())
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, layout.height), Sense::hover());
    if !options.word_wrap {
        column.scroll_x = view.left() - start.x;
    }
    let columns = [column];
    let doc = DiffDoc {
        text,
        layout: &layout,
        split: false,
    };
    let syntax = highlights(
        ui.ctx(),
        embedded_layout_id(text, false).with("syntax"),
        text,
        file_path,
        || layout.syntax_lines(),
    );
    let rows = RowsView {
        doc: &doc,
        top: rect.top(),
        left: columns[0].left,
        width: columns[0].width,
        columns: &columns,
        interactive: selection.is_some(),
        selectable: false,
        lines_off: None,
        line_history: false,
        is_staged: false,
        find: None,
        occurrences: None,
        syntax: syntax.as_deref(),
    };
    paint_embedded_rows(ui, &rows, rect, selection);
    layout
}

/// Draws the rows of a diff of the Compare stream in view and, with `selection`, takes the
/// keys and the pointer to select and copy its text.
fn paint_embedded_rows(
    ui: &mut Ui,
    rows: &RowsView,
    rect: Rect,
    selection: Option<EmbeddedSelection>,
) {
    let Some(selection) = selection else {
        let _ = paint_rows(ui, rows, &mut DiffSelectionState::default());
        return;
    };
    let state = selection.state;
    let doc = rows.doc;
    state.view.fit_to(doc);
    // Unified has one side: a selection made side by side on the right is dropped.
    if rows.columns.len() < 2 && state.view.selection.is_some_and(|s| s.side == 1) {
        state.view.selection = None;
    }
    if selection.select_all {
        // On the side under the pointer, side by side, when nothing here is selected yet.
        if state.view.selection.is_none() {
            let side = match rows.columns {
                [_, right] => ui
                    .input(|i| i.pointer.hover_pos())
                    .is_some_and(|pos| pos.x >= right.left - DIVIDER_W * 0.5),
                _ => false,
            };
            let first = TextPos::new(0, 0);
            state.view.selection = Some(TextSelection::caret(u8::from(side), first));
        }
        state.view.select_all(doc);
    }
    if selection.copy
        && let Some(text) = state.view.copy_keys(ui, doc)
    {
        ui.ctx().copy_text(text);
    }
    if paint_rows(ui, rows, state) == Some(DiffAction::ClearSelection) {
        state.clear_selection();
    }
    // Dragged past the diff's ends, the selection still follows the pointer.
    if state.view.dragging.is_some()
        && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
        && !rect.contains(pos)
    {
        let pos = pos2(pos.x, pos.y.clamp(rect.top(), rect.bottom() - 1.0));
        let side = state.view.selection.map(|s| s.side);
        if let Some(hit) = hit_test(ui, rows, pos, side) {
            state.view.drag_to(doc, hit.at);
        }
    }
}

/// The line of the new file a diff of the Compare stream shows `y` points below its top, and
/// how far into that line: where its file's editor opens. `None` until it was drawn.
pub fn embedded_file_line_at(
    ctx: &egui::Context,
    text: &Arc<str>,
    split: bool,
    y: f32,
) -> Option<(usize, f32)> {
    let layout = peek_cached::<DiffLayout>(ctx, EMBEDDED_SLOT, embedded_layout_id(text, split))
        .filter(|layout| layout.is_for_text(text))?;
    let anchor = layout.anchor_at(y.max(0.0), 0.0, None)?;
    Some(match anchor.kind {
        LineKind::Del => (anchor.new_num as usize, 0.0),
        _ => (
            anchor.new_num.saturating_sub(1) as usize,
            anchor.into.max(0.0),
        ),
    })
}

/// Where line `line` (from 0) of the new file is in a diff of the Compare stream, from its
/// top: the line itself, or the first one after it the diff shows. `None` until it was drawn.
pub fn embedded_file_line_top(
    ctx: &egui::Context,
    text: &Arc<str>,
    split: bool,
    line: usize,
) -> Option<f32> {
    let layout = peek_cached::<DiffLayout>(ctx, EMBEDDED_SLOT, embedded_layout_id(text, split))
        .filter(|layout| layout.is_for_text(text))?;
    layout.offset_of(&ScrollAnchor {
        serial: u64::MAX,
        kind: LineKind::Context,
        old_num: 0,
        new_num: line as u32 + 1,
        into: 0.0,
        row_h: editor_row_height(),
        at_top: false,
        lines: 0,
        focus: None,
    })
}

/// The cache id of the Compare stream's layout of `text`, unified or side by side.
/// Ctrl+C in the Compare stream, once a frame whatever is drawn: the text selected in `state`,
/// a diff of the stream, from the layout it was drawn with (kept in the cache, or laid out
/// again for this copy when the cache let it go). The diff holding the selection may be
/// scrolled out of view (review 2026-11-18, M22: Ctrl+C then copied nothing).
pub fn embedded_copy(
    ui: &Ui,
    text: &Arc<str>,
    mode: DiffMode,
    options: DiffViewOptions,
    state: &DiffSelectionState,
) -> Option<String> {
    // Nothing looked up, let alone laid out, on the frames without a Ctrl+C.
    let copy = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
    if !copy || state.view.selection.is_none() {
        return None;
    }
    let split = mode == DiffMode::SideBySide;
    let layout =
        peek_cached::<DiffLayout>(ui.ctx(), EMBEDDED_SLOT, embedded_layout_id(text, split))
            .filter(|layout| layout.is_for_text(text))
            .unwrap_or_else(|| {
                let row_h = editor_row_height();
                let key = LayoutKey {
                    split,
                    wrap: (0, 0),
                    row_h: row_h.to_bits(),
                    tab: editor_tab_size(),
                    ignore_trim_whitespace: options.ignore_trim_whitespace,
                };
                Arc::new(DiffLayout::build(text, key, row_h))
            });
    let doc = DiffDoc {
        text,
        layout: &layout,
        split,
    };
    state.view.copy_keys(ui, &doc)
}

fn embedded_layout_id(text: &Arc<str>, split: bool) -> Id {
    Id::unique((
        "embedded_diff_layout",
        Arc::as_ptr(text) as *const u8 as usize,
        split,
    ))
}

/// A side-by-side diff drawn into the surrounding layout (the Compare tab's stream), with a
/// slide bar under it when a side is wider than its column, or scrolled with the stream's
/// `shared` offset; with word wrap, lines wrap at their column's width instead.
fn render_side_by_side_embedded(
    ui: &mut Ui,
    text: &Arc<str>,
    file_path: &str,
    options: DiffViewOptions,
    mut shared: Option<&mut SharedScrollX>,
    selection: Option<EmbeddedSelection>,
) -> Arc<DiffLayout> {
    let avail_w = ui.available_width().max(300.0);
    let row_h = editor_row_height();
    let char_w = char_width(ui);
    let split_id = ui.make_persistent_id(("embedded_split_ratio", file_path));
    let ratio: f32 = ui.data(|d| d.get_temp(split_id)).unwrap_or(0.5);
    let start = ui.cursor().min;
    let content_w = (avail_w - DIVIDER_W).max(200.0);
    let left_w = (content_w * ratio).round().clamp(80.0, content_w - 80.0);
    let right_w = (content_w - left_w).max(80.0);
    let mut columns = [
        Column::new(start.x, left_w, SPLIT_GUTTER, 10.0),
        Column::new(start.x + left_w + DIVIDER_W, right_w, SPLIT_GUTTER, 10.0),
    ];
    if options.word_wrap {
        for column in &mut columns {
            column.wrap = wrap_columns(column.view_w, char_w);
        }
    }
    let key = LayoutKey {
        split: true,
        wrap: (columns[0].wrap, columns[1].wrap),
        row_h: row_h.to_bits(),
        tab: editor_tab_size(),
        ignore_trim_whitespace: options.ignore_trim_whitespace,
    };
    let mut built = false;
    let layout = cached(
        ui,
        EMBEDDED_SLOT,
        embedded_layout_id(text, true),
        |layout: &DiffLayout| layout.current(text, &key),
        || {
            built = true;
            DiffLayout::build(text, key, row_h)
        },
    );
    layout.request_alignment(ui.ctx(), text);
    if built {
        forget_cached::<DiffLayout>(ui.ctx(), EMBEDDED_SLOT, embedded_layout_id(text, false));
    }
    let (left_len, right_len) = layout.widths;
    if !options.word_wrap && columns.len() >= 2 {
        let max_len = left_len.max(right_len);
        let content_w = max_len as f32 * char_w + 20.0;
        for column in columns.iter_mut() {
            column.content_w = content_w;
        }
        let total_area = Rect::from_x_y_ranges(
            columns[0].left..=columns[1].left + columns[1].width,
            ui.clip_rect().y_range(),
        );
        let max_scroll = columns
            .iter()
            .map(|c| (c.content_w - c.view_w).max(0.0))
            .fold(0.0, f32::max);
        if let Some(shared) = shared.as_deref_mut() {
            shared.max = shared.max.max(max_scroll);
            for column in columns.iter_mut() {
                column.scroll_x = shared.offset.clamp(0.0, max_scroll);
            }
        } else {
            let shared_id = ui.make_persistent_id(("diff_scroll_x_shared", "embedded", file_path));
            let mut scroll_x: f32 = ui
                .data(|d| d.get_temp(shared_id))
                .or_else(|| {
                    ui.data(|d| {
                        d.get_temp(ui.make_persistent_id((
                            "diff_scroll_x",
                            "embedded",
                            0usize,
                            file_path,
                        )))
                    })
                })
                .unwrap_or(0.0);
            scroll_x = (scroll_x - wheel_scroll_x(ui, total_area)).clamp(0.0, max_scroll);
            ui.data_mut(|d| d.insert_temp(shared_id, scroll_x));
            for (index, column) in columns.iter_mut().enumerate() {
                column.scroll_x = scroll_x;
                let id = ui.make_persistent_id(("diff_scroll_x", "embedded", index, file_path));
                ui.data_mut(|d| d.insert_temp(id, scroll_x));
            }
        }
    }

    let (rect, _) = ui.allocate_exact_size(vec2(avail_w, layout.height), Sense::hover());
    let doc = DiffDoc {
        text,
        layout: &layout,
        split: true,
    };
    let syntax = highlights(
        ui.ctx(),
        embedded_layout_id(text, true).with("syntax"),
        text,
        file_path,
        || layout.syntax_lines(),
    );
    let rows = RowsView {
        doc: &doc,
        top: rect.top(),
        left: rect.left(),
        width: avail_w,
        columns: &columns,
        interactive: selection.is_some(),
        selectable: false,
        lines_off: None,
        line_history: false,
        is_staged: false,
        find: None,
        occurrences: None,
        syntax: syntax.as_deref(),
    };
    paint_embedded_rows(ui, &rows, rect, selection);

    if shared.is_none() && columns.iter().any(|c| c.content_w > c.view_w) {
        let (bar, _) = ui.allocate_exact_size(vec2(avail_w, SLIDE_BAR_H), Sense::hover());
        paint_slide_bars(ui, bar, &mut columns, file_path, "embedded");
    }
    layout
}

/// How many side-by-side rows a hunk's lines take.
fn split_row_count(lines: &[LineSpan]) -> usize {
    let mut count = 0;
    walk_split_rows(lines, |_, _| count += 1);
    count
}

/// Pairs a hunk's lines into side-by-side rows: a context line on both sides, a run of
/// deletions next to the run of additions after it. Calls `row(left line, right line)` for
/// each row.
fn walk_split_rows(lines: &[LineSpan], mut row: impl FnMut(Option<usize>, Option<usize>)) {
    let mut idx = 0;
    while idx < lines.len() {
        match lines[idx].kind {
            LineKind::Context => {
                row(Some(idx), Some(idx));
                idx += 1;
            }
            LineKind::Add => {
                row(None, Some(idx));
                idx += 1;
            }
            LineKind::Del => {
                let dels = idx;
                while idx < lines.len() && lines[idx].kind == LineKind::Del {
                    idx += 1;
                }
                let adds = idx;
                while idx < lines.len() && lines[idx].kind == LineKind::Add {
                    idx += 1;
                }
                let (del_count, add_count) = (adds - dels, idx - adds);
                for k in 0..del_count.max(add_count) {
                    row(
                        (k < del_count).then_some(dels + k),
                        (k < add_count).then_some(adds + k),
                    );
                }
            }
        }
    }
}

/// The longest line on each side of a side-by-side diff, in characters with tabs expanded.
/// Measuring every line is the costliest part of laying out a long diff, so it is done once,
/// with the layout.
fn line_widths(text: &str, lines: &[LineSpan]) -> (usize, usize) {
    let (mut left, mut right) = (20, 20);
    for line in lines {
        let len = expanded_len(&text[line.start as usize..line.end as usize]);
        match line.kind {
            LineKind::Context => {
                left = left.max(len);
                right = right.max(len);
            }
            LineKind::Del => left = left.max(len),
            LineKind::Add => right = right.max(len),
        }
    }
    (left, right)
}

fn parse_hunk_numbers(line: &str, old_num: &mut usize, new_num: &mut usize) {
    if let Some(start) = line.find('-')
        && let Some(space) = line[start + 1..].find(' ')
    {
        let old_part = &line[start + 1..start + 1 + space];
        let num = old_part.split(',').next().unwrap_or("0");
        *old_num = num.parse::<usize>().unwrap_or(1).saturating_sub(1);
    }
    if let Some(start) = line.find('+')
        && let Some(space) = line[start + 1..].find(' ')
    {
        let new_part = &line[start + 1..start + 1 + space];
        let num = new_part.split(',').next().unwrap_or("0");
        *new_num = num.parse::<usize>().unwrap_or(1).saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_view_draws_only_the_rows_in_view() {
        let mut diff =
            String::from("diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,6000 +1,6000 @@\n");
        for i in 0..6000 {
            diff.push_str(&format!("-old line {i}\n+new line {i}\n"));
        }
        let diff: Arc<str> = diff.into();
        let ctx = egui::Context::default();
        let mut selection = DiffSelectionState::default();
        let mut mode = DiffMode::Unified;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            render_diff_viewer(
                ui,
                &diff,
                "f.rs",
                &mut mode,
                &mut selection,
                true,
                false,
                DiffViewOptions::default(),
            );
        });
        output.textures_delta.clear();
        let texts = output
            .shapes
            .iter()
            .filter(|clipped| matches!(clipped.shape, egui::Shape::Text(_)))
            .count();
        // 800px of 22px rows is ~36 rows with a few texts each; 12,000 rows would be thousands.
        assert!(texts < 400, "{texts} text shapes for a 12,000-line diff");
    }

    #[test]
    fn the_ruler_draws_a_few_rectangles_per_lane_however_long_the_diff() {
        // A removed line, an added one and a context line, over and over: in a unified diff
        // the ruler's marks alternate between its lanes, and must still be joined per pixel.
        let mut diff = String::from("@@ -1,12000 +1,12000 @@\n");
        for i in 0..6000 {
            diff.push_str(&format!("-old line {i}\n+new line {i}\n same line {i}\n"));
        }
        for mode in [DiffMode::Unified, DiffMode::SideBySide] {
            let rects = render(&diff, mode, false, &mut DiffSelectionState::default())
                .iter()
                .filter(|clipped| {
                    matches!(clipped.shape, egui::Shape::Rect(_) | egui::Shape::Mesh(_))
                })
                .count();
            // ~30 rows on screen with a few rectangles each, and a 600px ruler.
            assert!(
                rects < 1500,
                "{mode:?}: {rects} rectangles for 18,000 lines"
            );
        }
    }

    /// The filled rectangles painted, with their colour: egui's and the crisp ones
    /// (`fill_crisp`, a mesh of one colour).
    fn filled_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<(Rect, Color32)> {
        shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) => Some((rect.rect, rect.fill)),
                egui::Shape::Mesh(mesh) => {
                    mesh.vertices.first().map(|v| (mesh.calc_bounds(), v.color))
                }
                _ => None,
            })
            .collect()
    }

    fn rect_fills(shapes: &[egui::epaint::ClippedShape]) -> Vec<Color32> {
        filled_rects(shapes)
            .into_iter()
            .map(|(_, fill)| fill)
            .collect()
    }

    fn render(
        diff: &str,
        mode: DiffMode,
        wrap: bool,
        selection: &mut DiffSelectionState,
    ) -> Vec<egui::epaint::ClippedShape> {
        let diff: Arc<str> = diff.into();
        let ctx = egui::Context::default();
        let mut mode = mode;
        let mut shapes = Vec::new();
        // Twice: the first frame measures, the second draws what it measured.
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                render_diff_viewer(
                    ui,
                    &diff,
                    "f.rs",
                    &mut mode,
                    selection,
                    false,
                    false,
                    DiffViewOptions {
                        word_wrap: wrap,
                        ..Default::default()
                    },
                );
            });
            output.textures_delta.clear();
            shapes = output.shapes;
        }
        shapes
    }

    #[test]
    fn the_words_that_changed_get_a_darker_tint_in_both_modes() {
        let diff = "@@ -1,2 +1,2 @@\n-let total = price * quantity;\n+let total = price * amount;\n keep\n";
        for mode in [DiffMode::Unified, DiffMode::SideBySide] {
            let fills = rect_fills(&render(
                diff,
                mode,
                false,
                &mut DiffSelectionState::default(),
            ));
            assert!(
                fills.contains(&diff_del_word_bg()),
                "{mode:?}: the removed word is tinted"
            );
            assert!(
                fills.contains(&diff_add_word_bg()),
                "{mode:?}: the added word is tinted"
            );
        }
        // Lines with nothing in common are tinted as a whole, and so are added lines that
        // replace nothing: the whole row.
        let diff = "@@ -1 +1,2 @@\n-alpha beta gamma\n+one two three\n";
        let fills = rect_fills(&render(
            diff,
            DiffMode::Unified,
            false,
            &mut DiffSelectionState::default(),
        ));
        assert!(fills.contains(&diff_add_word_bg()) && fills.contains(&diff_del_word_bg()));
        let diff = "@@ -1 +1,2 @@\n keep\n+brand new line\n";
        let fills = rect_fills(&render(
            diff,
            DiffMode::SideBySide,
            false,
            &mut DiffSelectionState::default(),
        ));
        assert!(
            fills.contains(&diff_add_word_bg()),
            "a pure addition takes the darker tint"
        );
        assert!(!fills.contains(&diff_add_code_bg()), "on the whole row");
    }

    #[test]
    fn the_compare_stream_leaves_whitespace_at_the_ends_out_of_the_tint_when_asked() {
        // The indentation changed and a word: with whitespace at the ends ignored, only the
        // word is tinted, as in the diff view.
        let diff: Arc<str> = "@@ -1 +1 @@\n-    let x = old;\n+        let x = new;\n".into();
        let leftmost_tint = |mode, ignore_trim_whitespace| {
            let ctx = egui::Context::default();
            let options = DiffViewOptions {
                ignore_trim_whitespace,
                ..Default::default()
            };
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                render_diff_content(ui, &diff, "f.rs", mode, options, None, None, None);
            });
            output.textures_delta.clear();
            filled_rects(&output.shapes)
                .into_iter()
                .filter(|(_, fill)| *fill == diff_add_word_bg())
                .map(|(rect, _)| rect.left())
                .fold(f32::INFINITY, f32::min)
        };
        for mode in [DiffMode::Unified, DiffMode::SideBySide] {
            let (counted, ignored) = (leftmost_tint(mode, false), leftmost_tint(mode, true));
            assert!(
                counted.is_finite() && ignored.is_finite(),
                "{mode:?}: the change is tinted"
            );
            assert!(
                ignored > counted + 20.0,
                "{mode:?}: the indentation is not tinted ({ignored} vs {counted})"
            );
        }
    }

    #[test]
    fn switching_modes_keeps_one_layout_of_the_diff() {
        let diff: Arc<str> = "@@ -1,2 +1,2 @@\n-old\n+new\n same\n".into();
        let ctx = egui::Context::default();
        let mut selection = DiffSelectionState::default();
        for mut mode in [DiffMode::Unified, DiffMode::SideBySide, DiffMode::Unified] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                render_diff_viewer(
                    ui,
                    &diff,
                    "f.rs",
                    &mut mode,
                    &mut selection,
                    false,
                    false,
                    DiffViewOptions::default(),
                );
            });
            output.textures_delta.clear();
            assert_eq!(diff_layouts_kept(&ctx), 1, "{mode:?}");
        }
    }

    #[test]
    fn side_by_side_a_selection_on_one_side_takes_the_whole_rows() {
        // Rows side by side: ` a`, `-b | +B`, `-c | +C`, ` d`.
        let diff: Arc<str> = "@@ -1,4 +1,4 @@\n a\n-b\n-c\n+B\n+C\n d\n".into();
        let selected = |mode: DiffMode, side: u8, line: u32| {
            let ctx = egui::Context::default();
            let mut selection = DiffSelectionState::default();
            selection.view.selection = Some(TextSelection {
                side,
                anchor: TextPos::new(line, 0),
                caret: TextPos::new(line, 1),
            });
            let mut mode = mode;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                render_diff_viewer(
                    ui,
                    &diff,
                    "f.rs",
                    &mut mode,
                    &mut selection,
                    true,
                    false,
                    DiffViewOptions::default(),
                );
            });
            output.textures_delta.clear();
            let mut lines: Vec<_> = selection.selected_lines.into_iter().collect();
            lines.sort();
            (lines, selection.selected_changes)
        };
        // `-b` on the left, or `+C` on the right: the line beside it comes too.
        assert_eq!(
            selected(DiffMode::SideBySide, 0, 1),
            (vec![(0, 1), (0, 3)], 2)
        );
        assert_eq!(
            selected(DiffMode::SideBySide, 1, 4),
            (vec![(0, 2), (0, 4)], 2)
        );
        // Unified, each line is its own row.
        assert_eq!(selected(DiffMode::Unified, 0, 1), (vec![(0, 1)], 1));
    }

    #[test]
    fn side_by_side_a_drag_takes_the_rows_with_no_line_on_its_side() {
        // Rows side by side: ` top`, `-a | +a2`, `   | +x`, `   | +y`, ` end`.
        let diff: Arc<str> = "@@ -1,3 +1,5 @@\n top\n-a\n+a2\n+x\n+y\n end\n".into();
        let rows = split_sides(&diff);
        assert_eq!(rows.len(), 5);
        assert!(rows[2][0].is_none() && rows[3][0].is_none(), "{rows:?}");
        let ctx = egui::Context::default();
        let mut mode = DiffMode::SideBySide;
        let mut selection = DiffSelectionState::default();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                render_diff_viewer(
                    ui,
                    &diff,
                    "f.txt",
                    &mut mode,
                    &mut selection,
                    true,
                    false,
                    DiffViewOptions::default(),
                );
            });
            output.textures_delta.clear();
            let mut lines: Vec<_> = selection
                .selected_lines
                .iter()
                .map(|&(_, line)| line)
                .collect();
            lines.sort();
            let texts = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) => Some((
                        text.galley.text().to_string(),
                        text.visual_bounding_rect().center().y,
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>();
            (texts, lines)
        };
        let (texts, _) = frame(Vec::new());
        let row_y = |text: &str| {
            texts
                .iter()
                .find(|(t, _)| t == text)
                .map(|(_, y)| *y)
                .unwrap()
        };
        let (top, a, x, y) = (row_y("top"), row_y("a"), row_y("x"), row_y("y"));
        // A drag on the left side from `from` to `to` (rows, by the text on them).
        let mut drag = |from: f32, to: f32| {
            let (from, to) = (pos2(200.0, from), pos2(200.0, to));
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(from)]);
            frame(vec![button(from, true)]);
            frame(vec![egui::Event::PointerMoved(to)]);
            frame(vec![button(to, false)]);
            frame(Vec::new()).1
        };
        // Over `+x` and `+y`, which have no line on the left: they come with `-a | +a2`.
        assert_eq!(drag(a, y), vec![1, 2, 3, 4]);
        // Up from a row with no line on the left: that row and those above, not ` top`.
        assert_eq!(drag(x, a), vec![1, 2, 3]);
        // Across them: every row, not only the left side's lines and those beside them.
        let end = y + (y - x);
        assert_eq!(drag(top, end), vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn side_by_side_the_rows_selected_on_one_side_are_marked_on_the_other() {
        // Rows side by side: ` a`, `-b | +B`, `-c | +C`, ` d`.
        let diff = "@@ -1,4 +1,4 @@\n a\n-b\n-c\n+B\n+C\n d\n";
        let marked_beside = |side: u8, anchor: u32, caret: TextPos, mode: DiffMode| {
            let mut selection = DiffSelectionState::default();
            selection.view.selection = Some(TextSelection {
                side,
                anchor: TextPos::new(anchor, 0),
                caret,
            });
            let shapes = render(diff, mode, false, &mut selection);
            let middle = 450.0;
            let mut tops: Vec<i32> = filled_rects(&shapes)
                .into_iter()
                .filter(|(rect, color)| {
                    *color == text_selection_bg()
                        && (if side == 0 {
                            rect.left() > middle
                        } else {
                            rect.right() < middle
                        })
                })
                .map(|(rect, _)| rect.top().round() as i32)
                .collect();
            tops.dedup();
            tops.len()
        };
        // `-b` and `-c` selected on the left, by mouse or keyboard: `+B` and `+C` beside them.
        assert_eq!(
            marked_beside(0, 1, TextPos::new(2, 1), DiffMode::SideBySide),
            2
        );
        // `+B` on the right: `-b` beside it.
        assert_eq!(
            marked_beside(1, 3, TextPos::new(3, 1), DiffMode::SideBySide),
            1
        );
        // A selection ending at the start of `-c` leaves its row out, as staging does.
        assert_eq!(
            marked_beside(0, 1, TextPos::new(2, 0), DiffMode::SideBySide),
            1
        );
        // Unified has no other side.
        assert_eq!(
            marked_beside(0, 1, TextPos::new(2, 1), DiffMode::Unified),
            0
        );
    }

    #[test]
    fn occurrences_of_the_chosen_word_are_highlighted() {
        let diff = "@@ -1,3 +1,3 @@\n value = 1\n-other = value\n+other = value + 1\n";
        // "value" selected on the first line: its other occurrences are highlighted.
        let mut selection = DiffSelectionState::default();
        selection.view.selection = Some(TextSelection {
            side: 0,
            anchor: TextPos::new(0, 0),
            caret: TextPos::new(0, 5),
        });
        let fills = rect_fills(&render(diff, DiffMode::Unified, false, &mut selection));
        assert!(
            fills
                .iter()
                .filter(|fill| **fill == occurrence_bg())
                .count()
                >= 3
        );
    }

    #[test]
    fn a_click_on_the_overview_ruler_scrolls_there() {
        let mut diff = String::from("@@ -1,300 +1,300 @@\n");
        for i in 0..300 {
            diff.push_str(&format!(" row {i}\n"));
        }
        let diff: Arc<str> = diff.into();
        let ctx = egui::Context::default();
        let mut mode = DiffMode::Unified;
        let mut selection = DiffSelectionState::default();
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 600.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                render_diff_viewer(
                    ui,
                    &diff,
                    "f.rs",
                    &mut mode,
                    &mut selection,
                    false,
                    false,
                    DiffViewOptions::default(),
                );
            });
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text)
                        if clipped
                            .clip_rect
                            .contains(text.visual_bounding_rect().center()) =>
                    {
                        Some(text.galley.text().to_string())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert!(frame(Vec::new()).contains(&"row 0".to_string()));
        let at = pos2(900.0 - RULER_W / 2.0, 598.0);
        frame(vec![egui::Event::PointerMoved(at)]);
        for pressed in [true, false] {
            frame(vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        let texts = frame(Vec::new());
        assert!(
            texts.contains(&"row 299".to_string()),
            "scrolled to the end: {texts:?}"
        );
        assert!(!texts.contains(&"row 0".to_string()));
    }

    #[test]
    fn a_layout_belongs_to_its_text_and_keeps_its_address() {
        let diff = "@@ -1,2 +1,2 @@\n-old\n+new\n same\n";
        let key = LayoutKey {
            split: false,
            wrap: (0, 0),
            row_h: 22.0f32.to_bits(),
            tab: 4,
            ignore_trim_whitespace: false,
        };
        let a: Arc<str> = diff.into();
        let layout = DiffLayout::build(&a, key, 22.0);
        assert!(layout.is_for(&a, &key));
        assert!(!layout.is_for(&a, &LayoutKey { split: true, ..key }));
        let b: Arc<str> = diff.into();
        assert!(
            !layout.is_for(&b, &key),
            "the same text read again is another diff"
        );
        // While the layout is kept, the memory of `a` can't be given to another text: an
        // address it was built for is never another diff's.
        assert_eq!(Arc::weak_count(&a), 1);
    }

    #[test]
    fn side_by_side_knows_the_nearest_line_of_each_side() {
        // Two added lines first (nothing on the left), a context line, three more added.
        let diff = "@@ -1,1 +1,6 @@\n+a\n+b\n same\n+c\n+d\n+e\n";
        let text: Arc<str> = diff.into();
        let key = LayoutKey {
            split: true,
            wrap: (0, 0),
            row_h: 22.0f32.to_bits(),
            tab: 4,
            ignore_trim_whitespace: false,
        };
        let layout = DiffLayout::build(&text, key, 22.0);
        assert_eq!(layout.first_on_side, [2, 0]);
        let left: Vec<u32> = layout.prev_on_side.iter().map(|prev| prev[0]).collect();
        assert_eq!(left, [NO_LINE, NO_LINE, 2, 2, 2, 2]);
        let right: Vec<u32> = layout.prev_on_side.iter().map(|prev| prev[1]).collect();
        assert_eq!(right, [0, 1, 2, 3, 4, 5]);
        let unified = DiffLayout::build(
            &text,
            LayoutKey {
                split: false,
                ..key
            },
            22.0,
        );
        assert!(
            unified.prev_on_side.is_empty(),
            "every unified row has a line"
        );
    }

    #[test]
    fn wrapped_lines_take_more_rows_and_the_ruler_follows_them() {
        let long = "word ".repeat(60);
        let diff = format!("@@ -1,2 +1,2 @@\n-{long}\n+{long}x\n same\n");
        let text: Arc<str> = diff.as_str().into();
        let key = |split, wrap| LayoutKey {
            split,
            wrap,
            row_h: 22.0f32.to_bits(),
            tab: 4,
            ignore_trim_whitespace: false,
        };
        let flat = DiffLayout::build(&text, key(false, (0, 0)), 22.0);
        assert_eq!(flat.height, 4.0 + 26.0 + 3.0 * 22.0);
        let wrapped = DiffLayout::build(&text, key(false, (40, 40)), 22.0);
        // 300 characters at 40 a row: 8 rows each for the two long lines.
        assert_eq!(wrapped.rows[0].height, 8.0 * 22.0);
        assert_eq!(wrapped.rows[2].height, 22.0);
        assert_eq!(wrapped.rows[2].top, 30.0 + 16.0 * 22.0);
        assert_eq!(
            wrapped
                .changes
                .iter()
                .map(|m| (m.top, m.bottom, m.kind))
                .collect::<Vec<_>>(),
            [
                (30.0, 30.0 + 8.0 * 22.0, MarkKind::Removed),
                (30.0 + 8.0 * 22.0, 30.0 + 16.0 * 22.0, MarkKind::Added)
            ]
        );

        // Side by side, the two lines share a row as tall as the taller one.
        let split = DiffLayout::build(&text, key(true, (40, 20)), 22.0);
        assert_eq!(split.rows.len(), 2);
        assert_eq!(split.rows[0].height, 16.0 * 22.0);
        assert_eq!(split.changes[0].kind, MarkKind::Modified);
        assert_eq!(
            split.row_of((0, 1)).map(|row| row.top),
            Some(30.0),
            "the added line is on the first row"
        );
        let doc = DiffDoc {
            text: &text,
            layout: &split,
            split: true,
        };
        let key = MatchKey {
            query: "same".into(),
            match_case: true,
            whole_word: false,
            regex: false,
            scope: None,
        };
        let found = find_all(
            &doc,
            &key,
            &|line| split.line_span(line),
            MarkKind::Occurrence,
        );
        assert_eq!(found.hits, vec![(2, 0..4)]);
        assert_eq!(found.marks.len(), 1);
        assert_eq!(found.marks[0].top, 30.0 + 16.0 * 22.0);
    }

    #[test]
    fn lines_that_look_like_file_headers_are_lines_of_the_hunk() {
        // Removing `-- old` and adding `++ new` print as `--- old` and `+++ new`; the next
        // file's header still ends the hunk.
        let diff = "diff --git a/q.sql b/q.sql\n--- a/q.sql\n+++ b/q.sql\n@@ -1,3 +1,3 @@\n a\n--- old\n+++ new\n b\n\
                    diff --git a/r.txt b/r.txt\nnew file mode 100644\n--- /dev/null\n+++ b/r.txt\n@@ -0,0 +1 @@\n+r\n";
        let hunks = parse_diff(diff);
        assert_eq!(hunks.len(), 2);
        let texts: Vec<&str> = hunks[0].lines.iter().map(line_text).collect();
        assert_eq!(texts, ["a", "-- old", "++ new", "b"]);
        assert!(matches!(
            hunks[0].lines[1],
            DiffLine::Del { old_num: 2, .. }
        ));
        assert!(matches!(
            hunks[0].lines[2],
            DiffLine::Add { new_num: 2, .. }
        ));
        assert_eq!(
            hunks[1].lines.len(),
            1,
            "the header of r.txt is not part of q.sql's hunk"
        );
    }

    /// The lines (as `(text, old or new number)`) on the left and the right of each row of a
    /// side-by-side layout.
    fn split_sides(text: &Arc<str>) -> Vec<[Option<(String, usize)>; 2]> {
        let key = LayoutKey {
            split: true,
            wrap: (0, 0),
            row_h: 22.0f32.to_bits(),
            tab: 4,
            ignore_trim_whitespace: false,
        };
        let layout = DiffLayout::build(text, key, 22.0);
        let side = |row: &LayoutRow, line: u32, left: bool| {
            (line != NO_LINE).then(|| {
                let line = layout
                    .span(layout.hunk_base(row.hunk as usize) + line)
                    .line(text);
                let number = match line {
                    DiffLine::Context { old_num, .. } if left => old_num,
                    DiffLine::Context { new_num, .. } | DiffLine::Add { new_num, .. } => new_num,
                    DiffLine::Del { old_num, .. } => old_num,
                };
                (line_text(&line).to_string(), number)
            })
        };
        layout
            .rows
            .iter()
            .map(|row| [side(row, row.left, true), side(row, row.right, false)])
            .collect()
    }

    #[test]
    fn side_by_side_lines_up_the_lines_of_a_modified_block() {
        // A parameter added and a comment inserted: paired by position, the `let` lines ended
        // up on different rows (docs/reviews/UX_AUDIT.md, 2).
        let text: Arc<str> = "@@ -1,3 +1,4 @@\n-fn foo(a: i32) {\n-    let x = a + 1;\n+fn foo(a: i32, b: i32) {\n+    // add b\n+    let x = a + b;\n     x\n".into();
        let rows: Vec<[Option<String>; 2]> = split_sides(&text)
            .into_iter()
            .map(|sides| sides.map(|side| side.map(|(text, _)| text)))
            .collect();
        let s = |t: &str| Some(t.to_string());
        assert_eq!(
            rows,
            [
                [s("fn foo(a: i32) {"), s("fn foo(a: i32, b: i32) {")],
                [None, s("    // add b")],
                [s("    let x = a + 1;"), s("    let x = a + b;")],
                [s("    x"), s("    x")],
            ]
        );
        // A new width reuses the comparison instead of running it again.
        let key = |wrap| LayoutKey {
            split: true,
            wrap,
            row_h: 22.0f32.to_bits(),
            tab: 4,
            ignore_trim_whitespace: false,
        };
        let first = DiffLayout::build(&text, key((0, 0)), 22.0);
        assert!(first.alignments[0].is_some());
        let second = DiffLayout::build_from(&text, key((30, 30)), 22.0, Some(&first));
        assert!(Arc::ptr_eq(
            first.alignments[0].as_ref().unwrap(),
            second.alignments[0].as_ref().unwrap()
        ));
    }

    #[test]
    fn a_diff_too_long_to_line_up_at_once_is_lined_up_in_the_background() {
        // Many blocks like the one above, more than the UI thread compares while it builds.
        let mut diff = String::new();
        let blocks = SYNC_ALIGN_CHARS / 100 + 20;
        for k in 0..blocks {
            let n = k * 10 + 1;
            diff.push_str(&format!(
                "@@ -{n},3 +{n},4 @@\n-fn foo{k}(a: i32) {{\n-    let x = a + 1;\n+fn foo{k}(a: i32, b: i32) {{\n+    // add b\n+    let x = a + b;\n     x\n"
            ));
        }
        let text: Arc<str> = diff.into();
        let ctx = egui::Context::default();
        let key = LayoutKey {
            split: true,
            wrap: (0, 0),
            row_h: 22.0f32.to_bits(),
            tab: 4,
            ignore_trim_whitespace: false,
        };
        // The last comment's row: beside the old `let` while in order, alone once lined up. The
        // first blocks are lined up at once, within what the UI thread compares.
        let comment_row_left = |layout: &DiffLayout| layout.rows[layout.rows.len() - 3].left;
        let started = std::time::Instant::now();
        let layout = DiffLayout::build(&text, key, 22.0);
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "opened at once"
        );
        assert!(layout.align_pending, "more than the UI thread compares");
        assert_ne!(comment_row_left(&layout), NO_LINE, "in order meanwhile");
        layout.request_alignment(&ctx, &text);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !matches!(AlignWorker::found(&text, &key), Some(Some(_))) {
            assert!(
                std::time::Instant::now() < deadline,
                "the worker lines it up"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!layout.current(&text, &key), "the layout is built again");
        let aligned = DiffLayout::build_from(&text, key, 22.0, Some(&layout));
        assert!(!aligned.align_pending && aligned.current(&text, &key));
        assert_eq!(
            comment_row_left(&aligned),
            NO_LINE,
            "the inserted comment faces no line"
        );
        assert_eq!(aligned.rows[1].left, NO_LINE);
        assert_eq!(aligned.rows.len(), blocks * 4);
    }

    #[test]
    fn the_line_at_the_top_stays_there_when_the_layout_changes() {
        // Resizing with word wrap, toggling wrap or the whole file moved the view to another
        // line: the offset was kept in points (docs/reviews/UX_AUDIT.md, 3).
        let long = "word ".repeat(30);
        let mut changes = String::from("@@ -1,400 +1,400 @@\n");
        let mut whole = String::from("@@ -1,600 +1,600 @@\n");
        for i in 1..=600 {
            if i <= 400 {
                changes.push_str(&format!(" {i} {long}\n"));
            }
            whole.push_str(&format!(" {i} {long}\n"));
        }
        let changes: Arc<str> = changes.into();
        let whole: Arc<str> = whole.into();
        let key = |split, wrap| LayoutKey {
            split,
            wrap,
            row_h: 22.0f32.to_bits(),
            tab: 4,
            ignore_trim_whitespace: false,
        };
        let flat = DiffLayout::build(&changes, key(false, (0, 0)), 22.0);
        let (top, _) = flat.line_span(249).unwrap();
        let anchor = flat.anchor_at(top + 11.0, 600.0, None).unwrap();
        assert_eq!(anchor.new_num, 250);
        for (text, key) in [
            (&changes, key(false, (40, 40))),
            (&changes, key(true, (20, 20))),
            (&whole, key(false, (0, 0))),
        ] {
            let other = DiffLayout::build(text, key, 22.0);
            let offset = other.offset_of(&anchor).unwrap();
            let back = other.anchor_at(offset, 600.0, None).unwrap();
            assert_eq!(back.new_num, 250, "{key:?}");
            // Half way into the row it was, whatever the row's height now.
            let (row_top, row_bottom) = other
                .line_span(
                    other
                        .parsed
                        .lines
                        .iter()
                        .position(|l| l.new_num == 250)
                        .unwrap() as u32,
                )
                .unwrap();
            assert!(
                (offset - (row_top + (row_bottom - row_top) * 0.5)).abs() < 1.0,
                "{key:?}: {offset} in {row_top}..{row_bottom}"
            );
        }
        // Past the last line of the other diff: nothing to go back to.
        let gone = ScrollAnchor {
            new_num: 1000,
            ..anchor
        };
        assert_eq!(flat.offset_of(&gone), None);
    }

    #[test]
    fn the_code_of_a_diff_takes_its_syntax_colours_once_highlighted() {
        // Plain text until the worker has highlighted the diff, then the syntax colours.
        let diff: Arc<str> =
            "@@ -1,2 +1,2 @@\n-fn old() {}\n+fn new() { let s = \"text\"; }\n // done\n".into();
        let ctx = egui::Context::default();
        let mut mode = DiffMode::Unified;
        let mut selection = DiffSelectionState::default();
        let keyword = crate::syntax::Token::Keyword.color().unwrap();
        let string = crate::syntax::Token::String.color().unwrap();
        let colours = |shapes: &[egui::epaint::ClippedShape]| -> Vec<Color32> {
            shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) => Some(
                        text.galley
                            .job
                            .sections
                            .iter()
                            .map(|s| s.format.color)
                            .collect::<Vec<_>>(),
                    ),
                    _ => None,
                })
                .flatten()
                .collect()
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        loop {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                render_diff_viewer(
                    ui,
                    &diff,
                    "src/lib.rs",
                    &mut mode,
                    &mut selection,
                    false,
                    false,
                    DiffViewOptions::default(),
                );
            });
            output.textures_delta.clear();
            let found = colours(&output.shapes);
            if found.contains(&keyword) && found.contains(&string) {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no syntax colours: {found:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn changed_rows_and_their_highlights_join_without_a_gap() {
        // Highlights were drawn a pixel short at the top and the bottom, with round corners,
        // and rows with a soft edge: a lighter line showed between consecutive changed lines.
        let diff = "@@ -1,3 +1,3 @@\n-let a = 1;\n-let b = 2;\n-let c = 3;\n+let a = 10;\n+let b = 20;\n+let c = 30;\n";
        for mode in [DiffMode::Unified, DiffMode::SideBySide] {
            let rects = filled_rects(&render(
                diff,
                mode,
                false,
                &mut DiffSelectionState::default(),
            ));
            let row_h = editor_row_height();
            // "1" became "10": the added "0" is the changed text.
            let words: Vec<Rect> = rects
                .iter()
                .filter(|(_, c)| *c == diff_add_word_bg())
                .map(|(r, _)| *r)
                .collect();
            assert_eq!(words.len(), 3, "{mode:?}");
            for word in &words {
                assert!(
                    (word.height() - row_h).abs() < 0.01,
                    "{mode:?}: a highlight takes the whole row: {word:?}"
                );
            }
            let mut rows: Vec<Rect> = rects
                .iter()
                .filter(|(_, c)| *c == diff_del_code_bg())
                .map(|(r, _)| *r)
                .collect();
            rows.sort_by(|a, b| a.top().total_cmp(&b.top()));
            assert_eq!(rows.len(), 3, "{mode:?}");
            for pair in rows.windows(2) {
                assert_eq!(pair[0].bottom(), pair[1].top(), "{mode:?}: rows touch");
            }
        }
    }

    #[test]
    fn test_parse_diff_and_split_rows() {
        let diff = r#"diff --git a/src/main.rs b/src/main.rs
index 1234567..89abcdef 100644
--- a/src/main.rs
+++ b/src/main.rs
@@ -1,4 +1,5 @@
 fn main() {
-    let old_var = 42;
+    let new_var = 100;
+    let extra_line = "this is a very long line of code that requires horizontal scrolling to be fully readable";
 }
"#;

        let hunks = parse_diff(diff);
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].lines.len(), 5);
        assert_eq!(hunks[0].header, "@@ -1,4 +1,5 @@");

        let rows = split_sides(&Arc::from(diff));
        assert_eq!(rows.len(), 4);
        let line = |text: &str, number: usize| Some((text.to_string(), number));
        // A context line on both sides, with its old and new numbers.
        assert_eq!(rows[0], [line("fn main() {", 1), line("fn main() {", 1)]);
        // The removed line next to the added one that replaces it.
        assert_eq!(
            rows[1],
            [
                line("    let old_var = 42;", 2),
                line("    let new_var = 100;", 2)
            ]
        );
        // An addition with nothing on the left.
        assert!(rows[2][0].is_none());
        assert!(
            rows[2][1]
                .as_ref()
                .is_some_and(|(text, n)| text.contains("horizontal scrolling") && *n == 3)
        );
        assert_eq!(rows[3], [line("}", 3), line("}", 4)]);
    }

    #[test]
    fn test_side_by_side_metrics_and_column_bounds() {
        let diff = "@@ -1,2 +1,2 @@\n-short\n+\tlet very_long_line_with_tabs = \"this is a long string that definitely overflows regular column bounds and needs horizontal scrolling!\";\n";
        let text: Arc<str> = diff.into();
        assert_eq!(split_sides(&text).len(), 1);
        let key = LayoutKey {
            split: true,
            wrap: (0, 0),
            row_h: 22.0f32.to_bits(),
            tab: 4,
            ignore_trim_whitespace: false,
        };
        let (left, right) = DiffLayout::build(&text, key, 22.0).widths;
        // At least 20 characters, and the tab expanded on the right.
        assert_eq!(left, 20);
        assert_eq!(right, 4 + "let very_long_line_with_tabs = \"this is a long string that definitely overflows regular column bounds and needs horizontal scrolling!\";".len());
    }

    #[test]
    fn the_parse_keeps_line_breaks_numbers_and_the_last_line() {
        // CRLF line breaks, a "no newline" marker, a context line with no leading space, and a
        // last line with no line break.
        let diff = "@@ -10,3 +20,3 @@\r\n ctx\r\n-old\r\n\\ No newline at end of file\r\n\r\n+new";
        let hunks = parse_diff(diff);
        assert_eq!(hunks[0].header, "@@ -10,3 +20,3 @@");
        assert_eq!(
            hunks[0].lines,
            [
                DiffLine::Context {
                    old_num: 10,
                    new_num: 20,
                    text: "ctx"
                },
                DiffLine::Del {
                    old_num: 11,
                    text: "old"
                },
                DiffLine::Context {
                    old_num: 12,
                    new_num: 21,
                    text: ""
                },
                DiffLine::Add {
                    new_num: 22,
                    text: "new"
                },
            ]
        );
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn a_block_too_long_to_compare_is_changed_as_a_whole_without_copying_its_lines() {
        // 30 000 characters replaced: past the comparison's limit, so each line is changed
        // as a whole, as `inline_block_changes` would answer; the block keeps no ranges.
        let mut diff = String::from("@@ -1,600 +1,600 @@\n");
        for i in 0..300 {
            diff.push_str(&format!("-{}{i}\n", "a".repeat(49)));
        }
        for i in 0..300 {
            diff.push_str(&format!("+{}{i}\n", "b".repeat(49)));
        }
        let text: Arc<str> = diff.into();
        let key = LayoutKey {
            split: false,
            wrap: (0, 0),
            row_h: 22.0f32.to_bits(),
            tab: 4,
            ignore_trim_whitespace: false,
        };
        let layout = DiffLayout::build(&text, key, 22.0);
        assert_eq!(&*layout.inline_ranges(&text, 5), &[0..TO_LINE_END]);
        assert_eq!(&*layout.inline_ranges(&text, 450), &[0..TO_LINE_END]);
        let cache = layout.inline.lock().unwrap();
        assert!(matches!(
            cache.blocks.get(&0).map(|b| &**b),
            Some(BlockChanges::Whole)
        ));
        assert_eq!(cache.bytes, 0);
        drop(cache);

        // A short block is compared, once for all of its lines.
        let text: Arc<str> =
            "@@ -1,2 +1,2 @@\n-let a = 1;\n-let b = 2;\n+let a = 1;\n+let b = 3;\n".into();
        let layout = DiffLayout::build(&text, key, 22.0);
        let old = ["let a = 1;", "let b = 2;"];
        let new = ["let a = 1;", "let b = 3;"];
        let (removed, added) = inline_block_changes(&old, &new, false);
        for (index, expected) in removed.iter().chain(&added).enumerate() {
            assert_eq!(
                &*layout.inline_ranges(&text, index as u32),
                expected.as_slice(),
                "line {index}"
            );
        }
        assert_eq!(layout.inline.lock().unwrap().blocks.len(), 1);

        // A tab is compared as written: replaced by four spaces it is a change, marked over
        // its width once expanded (tabs of 4 columns).
        let text: Arc<str> = "@@ -1 +1 @@\n-\tlet a = 1;\n+    let a = 2;\n".into();
        let layout = DiffLayout::build(&text, key, 22.0);
        assert_eq!(&*layout.inline_ranges(&text, 0), &[0..4, 12..13]);
        assert_eq!(&*layout.inline_ranges(&text, 1), &[0..4, 12..13]);
    }

    #[test]
    fn the_size_check_agrees_with_the_comparison_near_the_limit() {
        // Blocks just under and just over the limit, with tabs (compared as written, shown
        // expanded) and with whitespace at the ends (not counted when ignored): the same answer
        // as comparing them.
        let key = |trim| LayoutKey {
            split: false,
            wrap: (0, 0),
            row_h: 22.0f32.to_bits(),
            tab: 4,
            ignore_trim_whitespace: trim,
        };
        // A pair of "x\ty" lines is 9 characters with their line breaks: over the limit from
        // 2 223 pairs.
        let cases = [
            ("x\ty", 2_200),
            ("x\ty", 2_300),
            ("  word  ", 1_000),
            ("  word  ", 1_600),
            ("ab", 2_800),
            ("ab", 2_900),
        ];
        for (line, count) in cases {
            for trim in [false, true] {
                let mut diff = format!("@@ -1,{count} +1,{count} @@\n");
                for _ in 0..count {
                    diff.push_str(&format!("-{line}\n"));
                }
                for _ in 0..count {
                    diff.push_str(&format!("+{line}z\n"));
                }
                let text: Arc<str> = diff.into();
                let layout = DiffLayout::build(&text, key(trim), 22.0);
                let changed = format!("{line}z");
                let old = vec![line; count];
                let new = vec![changed.as_str(); count];
                let (removed, added) = inline_block_changes(&old, &new, trim);
                let (removed, added) = (
                    expanded_ranges(line, removed[0].clone()),
                    expanded_ranges(&changed, added[0].clone()),
                );
                assert_eq!(
                    &*layout.inline_ranges(&text, 0),
                    &*removed,
                    "{line:?} x{count}, trim {trim}"
                );
                assert_eq!(
                    &*layout.inline_ranges(&text, count as u32),
                    &*added,
                    "{line:?} x{count}, trim {trim}"
                );
            }
        }
    }

    #[test]
    fn side_by_side_horizontal_scrolling_is_synchronized_across_columns() {
        let diff: Arc<str> = ("@@ -1,2 +1,2 @@\n-short\n+let very_long_line_for_testing = \""
            .to_string()
            + &"x".repeat(300)
            + "\";\n")
            .into();
        let ctx = egui::Context::default();
        let mut mode = DiffMode::SideBySide;
        let mut selection = DiffSelectionState::default();
        let file_path = "src/long.rs";
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            ..Default::default()
        };

        let mut shared_id = egui::Id::NULL;
        let mut left_id = egui::Id::NULL;
        let mut right_id = egui::Id::NULL;

        // Frame 1: Initial layout and scroll state (0.0)
        let mut output = ctx.run_ui(input.clone(), |ui| {
            shared_id = ui.make_persistent_id(("diff_scroll_x_shared", "split", file_path));
            left_id = ui.make_persistent_id(("diff_scroll_x", "split", 0usize, file_path));
            right_id = ui.make_persistent_id(("diff_scroll_x", "split", 1usize, file_path));
            render_diff_viewer(
                ui,
                &diff,
                file_path,
                &mut mode,
                &mut selection,
                false,
                false,
                DiffViewOptions::default(),
            );
        });
        output.textures_delta.clear();

        let left_scroll: f32 = ctx.data(|d| d.get_temp(left_id)).unwrap_or(0.0);
        let right_scroll: f32 = ctx.data(|d| d.get_temp(right_id)).unwrap_or(0.0);
        assert_eq!(left_scroll, right_scroll);

        // Simulate scrolling horizontally: update shared_id
        let target_scroll = 150.0;
        ctx.data_mut(|d| d.insert_temp(shared_id, target_scroll));

        // Frame 2: Render with updated scroll offset
        let mut output = ctx.run_ui(input, |ui| {
            render_diff_viewer(
                ui,
                &diff,
                file_path,
                &mut mode,
                &mut selection,
                false,
                false,
                DiffViewOptions::default(),
            );
        });
        output.textures_delta.clear();

        let left_after: f32 = ctx.data(|d| d.get_temp(left_id)).unwrap_or(0.0);
        let right_after: f32 = ctx.data(|d| d.get_temp(right_id)).unwrap_or(0.0);
        assert_eq!(
            left_after, target_scroll,
            "left column must synchronize to target scroll"
        );
        assert_eq!(
            right_after, target_scroll,
            "right column must synchronize to target scroll"
        );
        assert_eq!(
            left_after, right_after,
            "left and right columns must have identical scroll offset"
        );
    }

    #[test]
    fn side_by_side_embedded_horizontal_scrolling_is_synchronized() {
        let diff: Arc<str> = ("@@ -1,2 +1,2 @@\n-short\n+let very_long_line_for_embedded = \""
            .to_string()
            + &"y".repeat(300)
            + "\";\n")
            .into();
        let ctx = egui::Context::default();
        let file_path = "src/embedded.rs";
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            ..Default::default()
        };

        let mut shared_id = egui::Id::NULL;
        let mut left_id = egui::Id::NULL;
        let mut right_id = egui::Id::NULL;

        let mut output = ctx.run_ui(input.clone(), |ui| {
            shared_id = ui.make_persistent_id(("diff_scroll_x_shared", "embedded", file_path));
            left_id = ui.make_persistent_id(("diff_scroll_x", "embedded", 0usize, file_path));
            right_id = ui.make_persistent_id(("diff_scroll_x", "embedded", 1usize, file_path));
            render_diff_content(
                ui,
                &diff,
                file_path,
                DiffMode::SideBySide,
                DiffViewOptions::default(),
                None,
                None,
                None,
            );
        });
        output.textures_delta.clear();

        let target_scroll = 120.0;
        ctx.data_mut(|d| d.insert_temp(shared_id, target_scroll));

        let mut output = ctx.run_ui(input, |ui| {
            render_diff_content(
                ui,
                &diff,
                file_path,
                DiffMode::SideBySide,
                DiffViewOptions::default(),
                None,
                None,
                None,
            );
        });
        output.textures_delta.clear();

        let left_after: f32 = ctx.data(|d| d.get_temp(left_id)).unwrap_or(0.0);
        let right_after: f32 = ctx.data(|d| d.get_temp(right_id)).unwrap_or(0.0);
        assert_eq!(
            left_after, target_scroll,
            "embedded left column must synchronize"
        );
        assert_eq!(
            right_after, target_scroll,
            "embedded right column must synchronize"
        );
        assert_eq!(
            left_after, right_after,
            "embedded columns must match exactly"
        );
    }
}

#[cfg(test)]
mod header_only_tests {
    use super::header_only_message;

    #[test]
    fn a_diff_without_lines_says_what_changed() {
        let renamed = "diff --git a/old.txt b/new.txt\nsimilarity index 100%\nrename from old.txt\nrename to new.txt\n";
        assert_eq!(
            header_only_message(renamed).as_deref(),
            Some("Renamed from 'old.txt' to 'new.txt'; the content is unchanged.")
        );
        let mode = "diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n";
        assert_eq!(
            header_only_message(mode).as_deref(),
            Some("Mode changed from 100644 to 100755; the content is unchanged.")
        );
        assert_eq!(
            header_only_message("diff --git a/x b/x\n@@ -1 +1 @@\n-a\n+b\n"),
            None
        );
    }
}
