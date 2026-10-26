use super::code_view::*;
use crate::theme::*;
use ctrlgit_core::inline_diff::{TO_LINE_END, inline_block_changes};
use egui::{Align2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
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
    /// The selection, `picked_version` and layout `selected_lines` was derived from.
    pub selection_seen: Option<(Option<TextSelection>, u64, u64)>,
}

impl DiffSelectionState {
    /// For another diff: drops the selection (and the caret) and the change stepped to, and
    /// the next diff shown scrolls to its first change. The search stays.
    pub fn clear(&mut self) {
        self.clear_selection();
        self.active_change = None;
        self.change_step = None;
        self.initial_focus = false;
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
    ClearSelection,
}

/// How the diff view shows the diff.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffViewOptions {
    pub word_wrap: bool,
    /// Leave whitespace at the start and end of lines out of the changed-text tint (the diff
    /// itself was already read without those changes).
    pub ignore_trim_whitespace: bool,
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
    if diff_text.trim().is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(
                egui::RichText::new("Binary file or no differences.")
                    .font(font_heading())
                    .color(text_dim()),
            );
        });
        return None;
    }

    let hunks = parse_diff(diff_text);
    render_scrolled_diff(
        ui,
        diff_text,
        &hunks,
        file_path,
        *mode == DiffMode::SideBySide,
        selection_state,
        is_working_tree,
        is_staged,
        options,
    )
}

pub fn render_diff_content(ui: &mut Ui, diff_text: &Arc<str>, file_path: &str, mode: DiffMode) {
    if diff_text.trim().is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Binary file or no differences.")
                    .font(font_body())
                    .color(text_dim()),
            );
        });
        return;
    }

    let hunks = parse_diff(diff_text);
    let mut dummy_sel = DiffSelectionState::default();
    match mode {
        DiffMode::Unified => {
            let _ = render_unified(ui, diff_text, &hunks, &mut dummy_sel, false, false);
        }
        DiffMode::SideBySide => {
            render_side_by_side_embedded(ui, diff_text, &hunks, file_path);
        }
    }
}

/// The height `render_diff_content` gives `diff_text`, without laying it out: (unified, side
/// by side). Side by side leaves out its horizontal slide bar, which depends on the width.
pub fn diff_content_heights(diff_text: &str) -> (f32, f32) {
    if diff_text.trim().is_empty() {
        // "Binary file or no differences." under 10 points of space.
        return (28.0, 28.0);
    }
    let row = editor_row_height();
    let (mut unified, mut split) = (0.0, 0.0);
    for (idx, hunk) in parse_diff(diff_text).iter().enumerate() {
        // Space above the banner, the banner and the space under it, as the renderers add them.
        let banner = if idx > 0 { 10.0 } else { 4.0 } + 24.0 + 2.0;
        unified += banner + hunk.lines.len() as f32 * row;
        split += banner + split_row_count(&hunk.lines) as f32 * row;
    }
    (unified, split)
}

pub struct ParsedHunk<'a> {
    pub header: &'a str,
    pub lines: Vec<DiffLine<'a>>,
}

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

pub fn parse_diff(diff_text: &str) -> Vec<ParsedHunk<'_>> {
    let mut hunks = Vec::new();
    let mut current_hunk: Option<ParsedHunk<'_>> = None;
    let mut old_line = 0;
    let mut new_line = 0;

    for line in diff_text.lines() {
        // A file's header ends the hunk before it; its lines until the next `@@` are skipped
        // below. Inside a hunk every line is the file's, `--- x` (a removed `-- x`) included.
        if line.starts_with("diff ") {
            if let Some(h) = current_hunk.take() {
                hunks.push(h);
            }
            continue;
        }
        if line.starts_with('\\') {
            continue;
        }

        if line.starts_with("@@") {
            if let Some(h) = current_hunk.take() {
                hunks.push(h);
            }
            parse_hunk_numbers(line, &mut old_line, &mut new_line);
            current_hunk = Some(ParsedHunk {
                header: line,
                lines: Vec::new(),
            });
        } else if let Some(ref mut hunk) = current_hunk {
            if line.starts_with('+') {
                new_line += 1;
                hunk.lines.push(DiffLine::Add {
                    new_num: new_line,
                    text: &line[1..],
                });
            } else if line.starts_with('-') {
                old_line += 1;
                hunk.lines.push(DiffLine::Del {
                    old_num: old_line,
                    text: &line[1..],
                });
            } else {
                old_line += 1;
                new_line += 1;
                let text = if line.starts_with(' ') {
                    &line[1..]
                } else {
                    line
                };
                hunk.lines.push(DiffLine::Context {
                    old_num: old_line,
                    new_num: new_line,
                    text,
                });
            }
        }
    }
    if let Some(h) = current_hunk {
        hunks.push(h);
    }
    hunks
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
        DiffLine::Context { text, .. } | DiffLine::Add { text, .. } | DiffLine::Del { text, .. } => {
            text.trim_end_matches(['\r', '\n'])
        }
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
    /// The longest line of the left and of the right side, in characters with tabs expanded.
    widths: (usize, usize),
    banner_tops: Vec<f32>,
    rows: Vec<LayoutRow>,
    /// The position of each hunk's first line among all the lines.
    line_base: Vec<u32>,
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
    /// The changed parts of the lines drawn so far, in their text with tabs expanded; an end
    /// of `TO_LINE_END` fills the rest of the row.
    inline: Mutex<HashMap<u32, Arc<[Range<usize>]>>>,
    /// The last Ctrl+F search and the last occurrences of the selection.
    find: MatchCache,
    occurrences: MatchCache,
}

impl DiffLayout {
    fn build(text: &Arc<str>, hunks: &[ParsedHunk], key: LayoutKey, row_h: f32) -> Self {
        static NEXT_SERIAL: AtomicU64 = AtomicU64::new(0);
        let total = hunks.iter().map(|h| h.lines.len()).sum::<usize>();
        let mut layout = DiffLayout {
            key,
            source: Arc::downgrade(text),
            source_len: text.len(),
            serial: NEXT_SERIAL.fetch_add(1, Ordering::Relaxed),
            widths: line_widths(hunks),
            banner_tops: Vec::with_capacity(hunks.len()),
            rows: Vec::with_capacity(total),
            line_base: Vec::with_capacity(hunks.len()),
            line_row: vec![NO_LINE; total],
            block_of: vec![NO_LINE; total],
            blocks: Vec::new(),
            height: 0.0,
            changes: Vec::new(),
            prev_on_side: Vec::new(),
            first_on_side: [NO_LINE; 2],
            inline: Mutex::new(HashMap::new()),
            find: Mutex::new(None),
            occurrences: Mutex::new(None),
        };
        let mut y = 0.0;
        let mut base = 0u32;
        for (h, hunk) in hunks.iter().enumerate() {
            y += if h > 0 { BANNER_GAP } else { FIRST_BANNER_GAP };
            layout.banner_tops.push(y);
            y += BANNER_H + BANNER_BOTTOM_GAP;
            layout.line_base.push(base);
            let rows_of = |line: Option<usize>, cols: usize| {
                line.map_or(1, |i| match cols {
                    0 => 1,
                    cols => wrapped_row_count(&expand_tabs(line_text(&hunk.lines[i])), cols),
                })
            };
            // Each run of removed lines and the added lines right after it is one block, as in
            // VS Code; added lines with no removed ones before them are a block of their own.
            let mut at = 0;
            while at < hunk.lines.len() {
                if matches!(hunk.lines[at], DiffLine::Context { .. }) {
                    at += 1;
                    continue;
                }
                let start = at;
                while at < hunk.lines.len() && matches!(hunk.lines[at], DiffLine::Del { .. }) {
                    at += 1;
                }
                let middle = at;
                while at < hunk.lines.len() && matches!(hunk.lines[at], DiffLine::Add { .. }) {
                    at += 1;
                }
                let index = layout.blocks.len() as u32;
                let flat = |i: usize| base + i as u32;
                layout.blocks.push((flat(start)..flat(middle), flat(middle)..flat(at)));
                layout.block_of[flat(start) as usize..flat(at) as usize].fill(index);
            }
            let mut push_row = |layout: &mut DiffLayout, left: Option<usize>, right: Option<usize>, rows: usize| {
                let height = rows as f32 * row_h;
                let index = layout.rows.len() as u32;
                for line in left.iter().chain(right.iter()) {
                    layout.line_row[base as usize + line] = index;
                }
                let is = |line: Option<usize>, add: bool| {
                    line.is_some_and(|i| match hunk.lines[i] {
                        DiffLine::Add { .. } => add,
                        DiffLine::Del { .. } => !add,
                        DiffLine::Context { .. } => false,
                    })
                };
                let removed = is(left, false) || is(right, false);
                let added = is(left, true) || is(right, true);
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
                walk_split_rows(&hunk.lines, usize::MAX, |_, left, right| {
                    let rows = rows_of(left, key.wrap.0).max(rows_of(right, key.wrap.1));
                    push_row(&mut layout, left, right, rows);
                });
            } else {
                for line in 0..hunk.lines.len() {
                    push_row(&mut layout, Some(line), None, rows_of(Some(line), key.wrap.0));
                }
            }
            base += hunk.lines.len() as u32;
        }
        layout.height = y;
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

    /// The line at position `index` among all the lines.
    fn line_at(&self, index: usize) -> (usize, usize) {
        let hunk = self.line_base.partition_point(|base| *base as usize <= index).saturating_sub(1);
        (hunk, index - self.line_base.get(hunk).map_or(0, |b| *b as usize))
    }

    #[cfg(test)]
    fn position(&self, (hunk, line): (usize, usize)) -> Option<usize> {
        self.line_base.get(hunk).map(|base| *base as usize + line)
    }

    #[cfg(test)]
    fn row_of(&self, line: (usize, usize)) -> Option<&LayoutRow> {
        let row = *self.line_row.get(self.position(line)?)?;
        self.rows.get(row as usize)
    }

    /// The parts of line `index` that changed, found over its whole block of changed lines
    /// the first time one of them is drawn.
    fn inline_ranges(&self, hunks: &[ParsedHunk], index: u32) -> Arc<[Range<usize>]> {
        let mut cache = self.inline.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(found) = cache.get(&index) {
            return found.clone();
        }
        if cache.len() > 50_000 {
            cache.clear();
        }
        let Some((removed, added)) = self.blocks.get(self.block_of[index as usize] as usize).cloned() else {
            return Arc::from([]);
        };
        let texts = |lines: Range<u32>| -> Vec<String> {
            lines
                .map(|at| {
                    let (h, l) = self.line_at(at as usize);
                    expand_tabs(line_text(&hunks[h].lines[l])).into_owned()
                })
                .collect()
        };
        let (old, new) = (texts(removed.clone()), texts(added.clone()));
        let old: Vec<&str> = old.iter().map(String::as_str).collect();
        let new: Vec<&str> = new.iter().map(String::as_str).collect();
        let (old_changes, new_changes) = inline_block_changes(&old, &new, self.key.ignore_trim_whitespace);
        for (at, ranges) in removed.zip(old_changes).chain(added.zip(new_changes)) {
            cache.insert(at, ranges.into());
        }
        cache.get(&index).cloned().unwrap_or_else(|| Arc::from([]))
    }

    /// Where line `index` sits in the content: its row's top and bottom.
    fn line_span(&self, index: u32) -> Option<(f32, f32)> {
        let row = self.rows.get(*self.line_row.get(index as usize)? as usize)?;
        Some((row.top, row.top + row.height))
    }

    /// Where change block `index` sits in the content: its first and last row's top and bottom.
    fn block_span(&self, index: usize) -> Option<(f32, f32)> {
        let (removed, added) = self.blocks.get(index)?;
        let (top, mut bottom) = self.line_span(removed.start)?;
        for last in [removed.end.checked_sub(1), added.end.checked_sub(1)].into_iter().flatten() {
            if last >= removed.start
                && let Some((_, b)) = self.line_span(last)
            {
                bottom = bottom.max(b);
            }
        }
        Some((top, bottom))
    }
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
        let inline = self.inline.lock().map_or(0, |cache| {
            cache.values().map(|ranges| 32 + ranges.len() * size_of::<Range<usize>>()).sum::<usize>()
        });
        let matches = |cache: &MatchCache| {
            cache.lock().ok().and_then(|found| {
                found.as_ref().map(|(_, list)| {
                    list.hits.capacity() * size_of::<(u32, Range<usize>)>() + list.marks.capacity() * size_of::<RulerMark>()
                })
            })
            .unwrap_or(0)
        };
        text + inline
            + matches(&self.find)
            + matches(&self.occurrences)
            + self.rows.capacity() * size_of::<LayoutRow>()
            + (self.line_row.capacity() + self.block_of.capacity() + self.line_base.capacity()) * size_of::<u32>()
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
struct DiffDoc<'a, 'h> {
    hunks: &'a [ParsedHunk<'h>],
    layout: &'a DiffLayout,
    split: bool,
}

impl DiffDoc<'_, '_> {
    fn line(&self, index: u32) -> &DiffLine<'_> {
        let (hunk, line) = self.layout.line_at(index as usize);
        &self.hunks[hunk].lines[line]
    }
}

impl CodeDocument for DiffDoc<'_, '_> {
    fn line_count(&self) -> u32 {
        self.layout.line_row.len() as u32
    }
    fn text(&self, line: u32) -> Cow<'_, str> {
        expand_tabs(line_text(self.line(line)))
    }
    fn raw(&self, line: u32) -> &str {
        line_text(self.line(line))
    }
    fn on_side(&self, side: u8, line: u32) -> bool {
        match (self.split, side, self.line(line)) {
            (false, ..) => true,
            (true, 0, DiffLine::Add { .. }) | (true, 1, DiffLine::Del { .. }) => false,
            _ => true,
        }
    }
    fn home_side(&self, line: u32) -> u8 {
        u8::from(self.split && matches!(self.line(line), DiffLine::Add { .. }))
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

/// What `paint_rows` draws: the diff, its layout, where its content starts on screen and its
/// columns.
struct RowsView<'a, 'h> {
    doc: &'a DiffDoc<'a, 'h>,
    top: f32,
    left: f32,
    width: f32,
    columns: &'a [Column],
    /// Clicks place the caret and select text (not in the Compare tab's stream).
    interactive: bool,
    /// Lines can be staged, unstaged or discarded.
    selectable: bool,
    is_staged: bool,
    find: Option<&'a MatchList>,
    occurrences: Option<&'a MatchList>,
}

/// Where the pointer is in the diff: a side, a place in a line, and whether it is over the
/// line numbers.
struct Hit {
    side: u8,
    at: TextPos,
    in_gutter: bool,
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
    let index = layout.rows.partition_point(|r| r.top + r.height <= y).min(layout.rows.len() - 1);
    let line_of = |row: &LayoutRow| {
        let line = if side == 1 { row.right } else { row.left };
        (line != NO_LINE).then(|| layout.line_base[row.hunk as usize] + line)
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
        };
        let col = nearest_byte(ui.painter(), editor_row_height(), &code, pos);
        return Some(Hit { side, at: TextPos::new(line, col), in_gutter });
    }
    // No line on this side here (an addition seen from the left): the end of the line above,
    // else the start of the line below. Side by side the layout knows those rows; a run of
    // thousands of added lines is not walked on every frame the pointer is over it.
    let side_rows = layout.prev_on_side.get(index).map(|prev| (prev[side as usize], layout.first_on_side[side as usize]));
    let (above, below) = match side_rows {
        Some((above, below)) => (
            (above != NO_LINE).then(|| line_of(&layout.rows[above as usize])).flatten(),
            (below != NO_LINE).then(|| line_of(&layout.rows[below as usize])).flatten(),
        ),
        None => (
            layout.rows[..index].iter().rev().find_map(line_of),
            layout.rows[index..].iter().find_map(line_of),
        ),
    };
    if let Some(line) = above {
        return Some(Hit { side, at: TextPos::new(line, view.doc.text(line).len()), in_gutter });
    }
    Some(Hit { side, at: TextPos::new(below?, 0), in_gutter })
}

/// Draws the hunk banners and the rows of the diff that are inside the clip rect, and turns
/// clicks, drags and the right-click menu into the caret, the selection and actions.
fn paint_rows(ui: &mut Ui, view: &RowsView, state: &mut DiffSelectionState) -> Option<DiffAction> {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let clip = ui.clip_rect();
    let layout = view.doc.layout;
    let mut requested_action = None;

    for (hunk, top) in view.doc.hunks.iter().zip(&layout.banner_tops) {
        let rect = Rect::from_min_size(pos2(view.left, view.top + top), vec2(view.width, BANNER_H));
        if !rect.intersects(clip) {
            continue;
        }
        ui.painter().rect_filled(rect, CornerRadius::same(3), hunk_bg());
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0, hunk_border()),
            egui::epaint::StrokeKind::Inside,
        );
        ui.painter().with_clip_rect(rect.intersect(clip)).text(
            pos2(rect.left() + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            hunk.header,
            font_editor(),
            hunk_text(),
        );
    }

    if view.interactive {
        let content = Rect::from_min_size(pos2(view.left, view.top), vec2(view.width, layout.height));
        let response = ui.interact(content.intersect(clip), ui.make_persistent_id("diff_text"), Sense::click_and_drag());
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
            if pressed && response.hovered() {
                if let Some(hit) = hit_test(ui, view, pos, None) {
                    if view.selectable && ctrl {
                        if state.picked_lines.is_empty()
                            && let Some(sel) = state.view.selection
                        {
                            state.picked_lines = touched_lines(doc, &sel);
                        }
                        let key = layout.line_at(hit.at.line as usize);
                        if !state.picked_lines.remove(&key) {
                            state.picked_lines.insert(key);
                            state.view.selection = Some(TextSelection::caret(hit.side, hit.at));
                        } else if state.picked_lines.is_empty() {
                            state.view.selection = None;
                        }
                        state.view.dragging = None;
                        state.picked_version = state.picked_version.wrapping_add(1);
                    } else {
                        if !shift && !state.picked_lines.is_empty() {
                            state.picked_lines.clear();
                            state.picked_version = state.picked_version.wrapping_add(1);
                        }
                        state.view.press(doc, hit.side, hit.at, hit.in_gutter, shift);
                    }
                    let block = layout.block_of.get(hit.at.line as usize).copied().unwrap_or(NO_LINE);
                    state.active_change = (block != NO_LINE).then_some(block as usize);
                }
            } else if down
                && let Some(selection) = state.view.selection.filter(|_| state.view.dragging.is_some())
                && let Some(hit) = hit_test(ui, view, pos, Some(selection.side))
            {
                state.view.drag_to(doc, hit.at);
            }
            if let Some(hit) = hit_test(ui, view, pos, None).filter(|_| response.hovered()) {
                if !ctrl {
                    if response.triple_clicked() {
                        state.view.select_line(doc, hit.side, hit.at);
                    } else if response.double_clicked() && !hit.in_gutter {
                        state.view.select_word(doc, hit.side, hit.at);
                    }
                }
                if response.secondary_clicked()
                    && state.picked_lines.is_empty()
                    && !state.view.selection.is_some_and(|s| s.contains(hit.side, hit.at))
                {
                    state.view.selection = Some(TextSelection::caret(hit.side, hit.at));
                }
                if state.view.dragging.is_none() {
                    ui.ctx().set_cursor_icon(if hit.in_gutter || (view.selectable && ctrl) {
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
        let seen = (state.view.selection, state.picked_version, layout.serial);
        if view.selectable && state.selection_seen != Some(seen) {
            state.selection_seen = Some(seen);
            if state.picked_lines.is_empty() {
                state.selected_lines = state.view.selection.map(|s| touched_lines(doc, &s)).unwrap_or_default();
            } else {
                state.selected_lines = state.picked_lines.clone();
                if let Some(sel) = state.view.selection.filter(|s| !s.is_empty()) {
                    state.selected_lines.extend(touched_lines(doc, &sel));
                }
            }
            state.selected_changes = state
                .selected_lines
                .iter()
                .filter(|&&(h, l)| matches!(doc.hunks[h].lines[l], DiffLine::Add { .. } | DiffLine::Del { .. }))
                .count();
        }
        selection_menu(&response, view, state, &mut requested_action);
    }

    let rows = &layout.rows;
    let first = rows.partition_point(|r| view.top + r.top + r.height < clip.top());
    for row in rows[first..].iter().take_while(|r| view.top + r.top <= clip.bottom()) {
        let (top, bottom) = (view.top + row.top, view.top + row.top + row.height);
        let cell = |column: &Column| {
            Rect::from_min_max(pos2(column.left, top), pos2(column.left + column.width, bottom))
        };
        match view.columns {
            [left, right] => {
                diff_cell(ui, view, state, cell(left), left, Side::Left, row.hunk, row.left);
                let divider = Rect::from_min_max(
                    pos2(left.left + left.width, top),
                    pos2(right.left, bottom + 0.5),
                );
                ui.painter().rect_filled(divider, CornerRadius::ZERO, diff_empty_bg());
                ui.painter().line_segment(
                    [pos2(divider.center().x, top), pos2(divider.center().x, bottom + 0.5)],
                    Stroke::new(1.0, diff_gutter_sep()),
                );
                diff_cell(ui, view, state, cell(right), right, Side::Right, row.hunk, row.right);
            }
            [only, ..] => {
                diff_cell(ui, view, state, cell(only), only, Side::Unified, row.hunk, row.left);
            }
            [] => {}
        }
    }
    requested_action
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
) {
    let row_h = editor_row_height();
    let paint_rect = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() + 0.5));
    let gutter_rect = Rect::from_min_max(paint_rect.min, pos2(rect.left() + column.gutter, paint_rect.bottom()));
    let separator = [
        pos2(gutter_rect.right(), paint_rect.top()),
        pos2(gutter_rect.right(), paint_rect.bottom()),
    ];
    if line == NO_LINE {
        ui.painter().rect_filled(paint_rect, CornerRadius::ZERO, diff_empty_bg());
        ui.painter().line_segment(separator, Stroke::new(1.0, diff_gutter_sep()));
        return;
    }
    let key = (hunk as usize, line as usize);
    let layout = view.doc.layout;
    let index = layout.line_base[key.0] + line;
    let diff_line = &view.doc.hunks[key.0].lines[key.1];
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
        DiffLine::Context { .. } => (diff_gutter_bg(), diff_code_bg(), None, text_primary(), Color32::TRANSPARENT),
    };

    let text = expand_tabs(line_text(diff_line));
    let mut highlights = Vec::new();
    let mut code_bg = code_bg;
    if !matches!(diff_line, DiffLine::Context { .. }) {
        let ranges = layout.inline_ranges(view.doc.hunks, index);
        if ranges.first().is_some_and(|r| r.start == 0 && r.end == TO_LINE_END) {
            // Changed as a whole (no line on the other side): the whole row takes the tint.
            code_bg = word_bg;
        } else {
            highlights.extend(ranges.iter().map(|range| Highlight { range: range.clone(), color: word_bg }));
        }
    }
    let side_index = side.index();
    line_highlights(&mut highlights, &state.view, side_index, index, text.len(), view.find, view.occurrences);
    let selection = state.view.selection.filter(|s| s.side == side_index);
    let caret = selection.filter(|s| s.caret.line == index).map(|s| s.caret.col);
    let code = CodeLine {
        text: &text,
        color: text_color,
        highlights: &highlights,
        x: column.text_x(),
        top: rect.top(),
        wrap: column.wrap,
        caret,
    };

    ui.painter().rect_filled(paint_rect, CornerRadius::ZERO, code_bg);
    if view.selectable && state.picked_lines.contains(&key) {
        ui.painter().rect_filled(paint_rect, CornerRadius::ZERO, selection_bg().linear_multiply(0.45));
        ui.painter().rect_stroke(
            paint_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, selection_border()),
            egui::epaint::StrokeKind::Inside,
        );
    }
    let hovered = view.interactive
        && state.view.dragging.is_none()
        && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| rect.contains(p) && ui.clip_rect().contains(p));
    if hovered {
        ui.painter().rect_filled(paint_rect, CornerRadius::ZERO, overlay(6));
    }
    // The caret's line, when nothing is selected, gets a frame (VS Code's line highlight).
    if caret.is_some() && selection.is_some_and(|s| s.is_empty()) && !state.picked_lines.contains(&key) {
        ui.painter().rect_stroke(
            paint_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, overlay(40)),
            egui::epaint::StrokeKind::Inside,
        );
    }
    let code_clip = Rect::from_min_max(pos2(gutter_rect.right(), paint_rect.top()), paint_rect.max)
        .intersect(ui.clip_rect());
    paint_code_line(ui.painter(), code_clip, row_h, &code);

    // The gutter stays put: its background, the change stripe, line numbers and sign. The
    // lines the actions take are marked here.
    if is_selected {
        ui.painter().rect_filled(gutter_rect, CornerRadius::ZERO, selection_bg().linear_multiply(0.85));
    } else {
        ui.painter().rect_filled(gutter_rect, CornerRadius::ZERO, gutter_bg);
    }
    let stripe_color = if is_selected { Some(selection_stripe()) } else { stripe };
    if let Some(color) = stripe_color {
        let stripe_rect = Rect::from_min_max(paint_rect.min, pos2(paint_rect.left() + 3.0, paint_rect.bottom()));
        ui.painter().rect_filled(stripe_rect, CornerRadius::ZERO, color);
    }
    let first_row_y = rect.top() + row_h * 0.5;
    let number_color = if is_selected { mix(info(), text_bright(), 0.6) } else { diff_linenum() };
    let number = |ui: &Ui, x: f32, n: usize| {
        ui.painter().text(pos2(rect.left() + x, first_row_y), Align2::RIGHT_CENTER, n.to_string(), font_editor(), number_color);
    };
    let (sign, sign_x) = match (diff_line, side) {
        (DiffLine::Add { new_num, .. }, Side::Unified) => {
            number(ui, 80.0, *new_num);
            ("+", 88.0)
        }
        (DiffLine::Del { old_num, .. }, Side::Unified) => {
            number(ui, 38.0, *old_num);
            ("-", 88.0)
        }
        (DiffLine::Context { old_num, new_num, .. }, Side::Unified) => {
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
        ui.painter().text(pos2(rect.left() + sign_x, first_row_y), Align2::CENTER_CENTER, sign, font_editor(), sign_color);
    }
    ui.painter().line_segment(separator, Stroke::new(1.0, diff_gutter_sep()));
}

/// The right-click menu: stage, unstage or discard the selected lines (in a working-tree
/// diff), copy the selected text, select all.
fn selection_menu(
    response: &egui::Response,
    view: &RowsView,
    state: &mut DiffSelectionState,
    requested_action: &mut Option<DiffAction>,
) {
    response.context_menu(|ui| {
        if view.selectable {
            let changes = state.selected_changes;
            let label = |action: &str, dots: &str| {
                if changes > 0 {
                    format!("{action} Selected Lines ({changes}){dots}")
                } else {
                    format!("{action} Selected Lines{dots}")
                }
            };
            let mut item = |ui: &mut Ui, text: String, action: DiffAction| {
                if ui.add_enabled(changes > 0, egui::Button::new(text)).clicked() {
                    *requested_action = Some(action);
                    ui.close();
                }
            };
            if view.is_staged {
                item(ui, label("Unstage", ""), DiffAction::UnstageSelectedLines);
            } else {
                item(ui, label("Stage", ""), DiffAction::StageSelectedLines);
                item(ui, label("Discard", "..."), DiffAction::DiscardSelectedLines);
            }
            ui.separator();
        }
        let selected = state.view.selected(view.doc);
        if ui
            .add_enabled(selected.is_some(), egui::Button::new("Copy").shortcut_text("Ctrl+C"))
            .clicked()
        {
            if let Some(text) = selected {
                ui.ctx().copy_text(text);
            }
            ui.close();
        }
        if ui.add(egui::Button::new("Select All").shortcut_text("Ctrl+A")).clicked() {
            state.view.select_all(view.doc);
            ui.close();
        }
        if state.view.selection.is_some_and(|s| !s.is_empty()) || !state.picked_lines.is_empty() {
            ui.separator();
            if ui.button("Deselect (Esc)").clicked() {
                *requested_action = Some(DiffAction::ClearSelection);
                ui.close();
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
    hunks: &[ParsedHunk],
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
            Column::new(full.left() + left_w + DIVIDER_W, right_w, SPLIT_GUTTER, 10.0),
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
    let layout = cached(
        ui,
        DIFF_SLOT,
        ui.make_persistent_id(("diff_layout", mode, file_path)),
        |layout: &DiffLayout| layout.is_for(text, &key),
        || DiffLayout::build(text, hunks, key, row_h),
    );
    let doc = DiffDoc { hunks, layout: &layout, split };

    // The keyboard moves the caret before anything is drawn.
    if let Some(text) = state.view.handle_keys(ui, &doc) {
        ui.ctx().copy_text(text);
    }
    if !split && state.view.selection.is_some_and(|s| s.side == 1) {
        state.view.selection = None;
    }

    if !options.word_wrap {
        let (left_len, right_len) = layout.widths;
        let lengths = if split { [left_len, right_len] } else { [left_len.max(right_len); 2] };
        let caret = state.view.selection.filter(|_| state.view.reveal).map(|s| (s.side as usize, s.caret));
        for (index, column) in columns.iter_mut().enumerate() {
            column.content_w = lengths[index] as f32 * char_w + 20.0;
            let max_scroll = (column.content_w - column.view_w).max(0.0);
            let id = ui.make_persistent_id(("diff_scroll_x", mode, index, file_path));
            let area = Rect::from_x_y_ranges(column.left..=column.left + column.width, full.y_range());
            let mut scroll_x: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
            scroll_x -= wheel_scroll_x(ui, area);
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
        }
    }
    let show_slides = columns.iter().any(|c| c.content_w > c.view_w);
    let scroll_rect = Rect::from_min_size(
        full.min,
        vec2(code_w, full.height() - if show_slides { SLIDE_BAR_H } else { 0.0 }),
    );

    // The Ctrl+F bar and its matches, and the occurrences of the selection.
    let span = |line: u32| layout.line_span(line);
    let search = |key: &MatchKey| cached_matches(&layout.find, key, || find_all(&doc, key, &span, MarkKind::FindMatch));
    state.view.prefill_find(&doc);
    let shown = state.view.find.key().map(|key| search(&key));
    let mut find_step = None;
    if state.view.find.open
        && let Some(action) = find_bar(ui, ui.make_persistent_id(("diff_find", file_path)), scroll_rect, &mut state.view, shown.as_deref())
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
    let occurrences = state
        .view
        .occurrence_query(&doc)
        .map(|key| cached_matches(&layout.occurrences, &key, || find_all(&doc, &key, &span, MarkKind::Occurrence)));

    let offset_id = ui.make_persistent_id(("diff_ruler_offset", mode, file_path));
    let mut area = egui::ScrollArea::vertical()
        .id_salt(("diff_v_scroll", mode, file_path))
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if let Some(offset) = ui.data_mut(|d| d.remove_temp::<f32>(offset_id)) {
        area = area.vertical_scroll_offset(offset);
    } else if !state.initial_focus && !layout.blocks.is_empty() {
        state.initial_focus = true;
        state.active_change = Some(0);
        let margin = (scroll_rect.height() * 0.25).max(2.0 * row_h);
        let target = layout
            .block_span(0)
            .map_or(0.0, |(top, _)| (top - margin).max(0.0));
        area = area.vertical_scroll_offset(target);
    }
    let mut requested_action = None;
    let output = ui
        .scope_builder(egui::UiBuilder::new().max_rect(scroll_rect), |ui| {
            area.show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(code_w, layout.height), Sense::hover());
                let view = RowsView {
                    doc: &doc,
                    top: rect.top(),
                    left: rect.left(),
                    width: code_w,
                    columns: &columns,
                    interactive: true,
                    selectable: is_working_tree,
                    is_staged,
                    find: find.as_deref(),
                    occurrences: occurrences.as_deref(),
                };
                requested_action = paint_rows(ui, &view, state);
            })
        })
        .inner;
    let offset = output.state.clamped_offset().y;
    let view_h = output.inner_rect.height();

    // Keep the caret in view after the keyboard or the search moved it, step between change
    // blocks from the header arrows (wrapping around), and scroll while a selection is dragged
    // past the top or the bottom.
    let mut scroll_to = None;
    if state.active_change.is_some_and(|i| i >= layout.blocks.len()) {
        state.active_change = None;
    }
    if let Some(forward) = state.change_step.take()
        && !layout.blocks.is_empty()
    {
        let count = layout.blocks.len();
        let margin = (view_h * 0.25).max(2.0 * row_h);
        let desired_offset = |index: usize| {
            layout
                .block_span(index)
                .map_or(0.0, |(top, _)| (top - margin).max(0.0))
        };
        let next = if let Some(current) = state.active_change {
            if forward {
                (current + 1) % count
            } else {
                (current + count - 1) % count
            }
        } else if let Some(sel) = state.view.selection {
            let line = if forward { sel.end().line } else { sel.start().line };
            let block = layout.block_of.get(line as usize).copied().unwrap_or(NO_LINE);
            if block != NO_LINE {
                let b = block as usize;
                if forward { (b + 1) % count } else { (b + count - 1) % count }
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
        && let Some((top, bottom)) = state.view.selection.and_then(|s| layout.line_span(s.caret.line))
    {
        scroll_to = reveal_offset(top, bottom, offset, view_h);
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

    let ruler_rect = Rect::from_min_max(pos2(scroll_rect.right(), full.top()), pos2(full.right(), scroll_rect.bottom()));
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
    let view = RulerView { content_h: output.content_size.y, view_h, offset };
    let ruler_id = ui.make_persistent_id(("diff_ruler", mode, file_path));
    let content = RulerContent { changes: Some(&layout.changes), matches: &matches, cursor };
    if let Some(offset) = overview_ruler(ui, ruler_id, ruler_rect, &view, &content) {
        scroll_to = Some(offset);
    }
    if let Some(offset) = scroll_to {
        ui.data_mut(|d| d.insert_temp(offset_id, offset));
        ui.ctx().request_repaint();
    }

    if show_slides {
        let bar = Rect::from_min_max(pos2(full.left(), scroll_rect.bottom()), pos2(scroll_rect.right(), full.bottom()));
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
            let ratio = ((columns[0].width + response.drag_delta().x) / content_w).clamp(0.15, 0.85);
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
    ui.painter().rect_filled(bar, CornerRadius::ZERO, diff_empty_bg());
    ui.painter().line_segment(
        [bar.left_top(), bar.right_top()],
        Stroke::new(1.0, diff_gutter_sep()),
    );
    for (index, column) in columns.iter_mut().enumerate() {
        let gutter = Rect::from_min_max(pos2(column.left, bar.top()), pos2(column.left + column.gutter, bar.bottom()));
        ui.painter().rect_filled(gutter, CornerRadius::ZERO, diff_gutter_bg());
        ui.painter().line_segment(
            [gutter.right_top(), gutter.right_bottom()],
            Stroke::new(1.0, diff_gutter_sep()),
        );
        if index > 0 {
            let x = column.left - DIVIDER_W * 0.5;
            ui.painter().line_segment([pos2(x, bar.top()), pos2(x, bar.bottom())], Stroke::new(1.0, diff_gutter_sep()));
        }
        let track = Rect::from_min_max(pos2(gutter.right(), bar.top()), pos2(column.left + column.width, bar.bottom()));
        let id = ui.make_persistent_id(("diff_slide", mode, index, file_path));
        if slide_bar(ui, id, track, column.view_w, column.content_w, &mut column.scroll_x) {
            let scroll_id = ui.make_persistent_id(("diff_scroll_x", mode, index, file_path));
            ui.data_mut(|d| d.insert_temp(scroll_id, column.scroll_x));
        }
    }
}


/// A unified diff drawn into the surrounding layout (the Compare tab's stream), which scrolls
/// it: rows as wide as the longest line, the gutter pinned to the left of the view.
pub fn render_unified(
    ui: &mut Ui,
    text: &Arc<str>,
    hunks: &[ParsedHunk],
    selection_state: &mut DiffSelectionState,
    is_working_tree: bool,
    is_staged: bool,
) -> Option<DiffAction> {
    let row_h = editor_row_height();
    let char_w = char_width(ui);
    let key = LayoutKey {
        split: false,
        wrap: (0, 0),
        row_h: row_h.to_bits(),
        tab: editor_tab_size(),
        ignore_trim_whitespace: false,
    };
    let layout = cached(
        ui,
        EMBEDDED_SLOT,
        Id::unique(("embedded_diff_layout", Arc::as_ptr(text) as *const u8 as usize)),
        |layout: &DiffLayout| layout.is_for(text, &key),
        || DiffLayout::build(text, hunks, key, row_h),
    );
    let (left_len, right_len) = layout.widths;
    let view = ui.clip_rect();
    let start = ui.cursor().min;
    let width = (left_len.max(right_len) as f32 * char_w + UNIFIED_GUTTER + 60.0).max(ui.available_width());
    let (rect, _) = ui.allocate_exact_size(vec2(width, layout.height), Sense::hover());
    let mut column = Column::new(view.left(), view.width(), UNIFIED_GUTTER, 14.0);
    column.scroll_x = view.left() - start.x;
    let columns = [column];
    let doc = DiffDoc { hunks, layout: &layout, split: false };
    let rows = RowsView {
        doc: &doc,
        top: rect.top(),
        left: view.left(),
        width: view.width(),
        columns: &columns,
        interactive: false,
        selectable: is_working_tree,
        is_staged,
        find: None,
        occurrences: None,
    };
    paint_rows(ui, &rows, selection_state)
}

/// A side-by-side diff drawn into the surrounding layout (the Compare tab's stream), with a
/// slide bar under it when a side is wider than its column.
fn render_side_by_side_embedded(ui: &mut Ui, text: &Arc<str>, hunks: &[ParsedHunk], file_path: &str) {
    let avail_w = ui.available_width().max(300.0);
    let row_h = editor_row_height();
    let char_w = char_width(ui);
    let key = LayoutKey {
        split: true,
        wrap: (0, 0),
        row_h: row_h.to_bits(),
        tab: editor_tab_size(),
        ignore_trim_whitespace: false,
    };
    let layout = cached(
        ui,
        EMBEDDED_SLOT,
        Id::unique(("embedded_diff_layout", Arc::as_ptr(text) as *const u8 as usize, true)),
        |layout: &DiffLayout| layout.is_for(text, &key),
        || DiffLayout::build(text, hunks, key, row_h),
    );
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
    let (left_len, right_len) = layout.widths;
    for (index, (column, len)) in columns.iter_mut().zip([left_len, right_len]).enumerate() {
        column.content_w = len as f32 * char_w + 20.0;
        let max_scroll = (column.content_w - column.view_w).max(0.0);
        let id = ui.make_persistent_id(("diff_scroll_x", "embedded", index, file_path));
        let area = Rect::from_x_y_ranges(column.left..=column.left + column.width, ui.clip_rect().y_range());
        let scroll_x: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
        column.scroll_x = (scroll_x - wheel_scroll_x(ui, area)).clamp(0.0, max_scroll);
        ui.data_mut(|d| d.insert_temp(id, column.scroll_x));
    }

    let (rect, _) = ui.allocate_exact_size(vec2(avail_w, layout.height), Sense::hover());
    let mut dummy_sel = DiffSelectionState::default();
    let doc = DiffDoc { hunks, layout: &layout, split: true };
    let rows = RowsView {
        doc: &doc,
        top: rect.top(),
        left: rect.left(),
        width: avail_w,
        columns: &columns,
        interactive: false,
        selectable: false,
        is_staged: false,
        find: None,
        occurrences: None,
    };
    let _ = paint_rows(ui, &rows, &mut dummy_sel);

    if columns.iter().any(|c| c.content_w > c.view_w) {
        let (bar, _) = ui.allocate_exact_size(vec2(avail_w, SLIDE_BAR_H), Sense::hover());
        paint_slide_bars(ui, bar, &mut columns, file_path, "embedded");
    }
}

pub struct SplitSide<'a> {
    pub num: usize,
    pub text: &'a str,
    pub is_change: bool,
    pub hunk_idx: usize,
    pub line_idx: usize,
}

pub struct SplitRow<'a> {
    pub left: Option<SplitSide<'a>>,
    pub right: Option<SplitSide<'a>>,
}

pub fn build_split_rows<'a>(hunk_idx: usize, lines: &[DiffLine<'a>]) -> Vec<SplitRow<'a>> {
    split_rows_in(hunk_idx, lines, 0..usize::MAX)
}

/// The rows `rows` of what `build_split_rows` gives for a hunk, without building the others:
/// a hunk of a hundred thousand lines costs what is on screen.
pub fn split_rows_in<'a>(
    hunk_idx: usize,
    lines: &[DiffLine<'a>],
    rows: std::ops::Range<usize>,
) -> Vec<SplitRow<'a>> {
    let side = |line_idx: usize| -> SplitSide<'a> {
        let (num, text, is_change) = match lines[line_idx] {
            DiffLine::Context { new_num, text, .. } => (new_num, text, false),
            DiffLine::Add { new_num, text } => (new_num, text, true),
            DiffLine::Del { old_num, text } => (old_num, text, true),
        };
        SplitSide {
            num,
            text,
            is_change,
            hunk_idx,
            line_idx,
        }
    };
    let mut out = Vec::new();
    walk_split_rows(lines, rows.end, |row, left, right| {
        if rows.contains(&row) {
            let left = left.map(|idx| match lines[idx] {
                DiffLine::Context { old_num, .. } => SplitSide {
                    num: old_num,
                    ..side(idx)
                },
                _ => side(idx),
            });
            out.push(SplitRow {
                left,
                right: right.map(side),
            });
        }
    });
    out
}

/// How many rows `build_split_rows` gives for a hunk, without building them.
pub fn split_row_count(lines: &[DiffLine]) -> usize {
    let mut count = 0;
    walk_split_rows(lines, usize::MAX, |_, _, _| count += 1);
    count
}

/// Pairs a hunk's lines into side-by-side rows: a context line on both sides, a run of
/// deletions next to the run of additions after it. Calls `row(index, left line, right line)`
/// for each row before `stop`.
fn walk_split_rows(
    lines: &[DiffLine],
    stop: usize,
    mut row: impl FnMut(usize, Option<usize>, Option<usize>),
) {
    let (mut idx, mut next) = (0, 0);
    while idx < lines.len() && next < stop {
        match lines[idx] {
            DiffLine::Context { .. } => {
                row(next, Some(idx), Some(idx));
                next += 1;
                idx += 1;
            }
            DiffLine::Add { .. } => {
                row(next, None, Some(idx));
                next += 1;
                idx += 1;
            }
            DiffLine::Del { .. } => {
                let dels = idx;
                while idx < lines.len() && matches!(lines[idx], DiffLine::Del { .. }) {
                    idx += 1;
                }
                let adds = idx;
                while idx < lines.len() && matches!(lines[idx], DiffLine::Add { .. }) {
                    idx += 1;
                }
                let (del_count, add_count) = (adds - dels, idx - adds);
                for k in 0..del_count.max(add_count) {
                    if next >= stop {
                        break;
                    }
                    row(
                        next,
                        (k < del_count).then_some(dels + k),
                        (k < add_count).then_some(adds + k),
                    );
                    next += 1;
                }
            }
        }
    }
}

/// The longest line on each side of a side-by-side diff, in characters with tabs expanded.
/// Measuring every line is the costliest part of laying out a long diff, so it is done once,
/// with the layout.
fn line_widths(hunks: &[ParsedHunk]) -> (usize, usize) {
    let (mut left, mut right) = (20, 20);
    for line in hunks.iter().flat_map(|h| &h.lines) {
        match line {
            DiffLine::Context { text, .. } => {
                let len = expanded_len(text);
                left = left.max(len);
                right = right.max(len);
            }
            DiffLine::Del { text, .. } => left = left.max(expanded_len(text)),
            DiffLine::Add { text, .. } => right = right.max(expanded_len(text)),
        }
    }
    (left, right)
}

fn parse_hunk_numbers(line: &str, old_num: &mut usize, new_num: &mut usize) {
    if let Some(start) = line.find('-') {
        if let Some(space) = line[start + 1..].find(' ') {
            let old_part = &line[start + 1..start + 1 + space];
            let num = old_part.split(',').next().unwrap_or("0");
            *old_num = num.parse::<usize>().unwrap_or(1).saturating_sub(1);
        }
    }
    if let Some(start) = line.find('+') {
        if let Some(space) = line[start + 1..].find(' ') {
            let new_part = &line[start + 1..start + 1 + space];
            let num = new_part.split(',').next().unwrap_or("0");
            *new_num = num.parse::<usize>().unwrap_or(1).saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_view_draws_only_the_rows_in_view() {
        let mut diff = String::from("diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,6000 +1,6000 @@\n");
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
            render_diff_viewer(ui, &diff, "f.rs", &mut mode, &mut selection, true, false, DiffViewOptions::default());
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
                .filter(|clipped| matches!(clipped.shape, egui::Shape::Rect(_)))
                .count();
            // ~30 rows on screen with a few rectangles each, and a 600px ruler.
            assert!(rects < 1500, "{mode:?}: {rects} rectangles for 18,000 lines");
        }
    }

    fn rect_fills(shapes: &[egui::epaint::ClippedShape]) -> Vec<Color32> {
        shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) => Some(rect.fill),
                _ => None,
            })
            .collect()
    }

    fn render(diff: &str, mode: DiffMode, wrap: bool, selection: &mut DiffSelectionState) -> Vec<egui::epaint::ClippedShape> {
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
                render_diff_viewer(ui, &diff, "f.rs", &mut mode, selection, false, false, DiffViewOptions { word_wrap: wrap, ..Default::default() });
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
            let fills = rect_fills(&render(diff, mode, false, &mut DiffSelectionState::default()));
            assert!(fills.contains(&diff_del_word_bg()), "{mode:?}: the removed word is tinted");
            assert!(fills.contains(&diff_add_word_bg()), "{mode:?}: the added word is tinted");
        }
        // As in VS Code, lines with nothing in common are tinted as a whole, and so are added
        // lines that replace nothing: the whole row.
        let diff = "@@ -1 +1,2 @@\n-alpha beta gamma\n+one two three\n";
        let fills = rect_fills(&render(diff, DiffMode::Unified, false, &mut DiffSelectionState::default()));
        assert!(fills.contains(&diff_add_word_bg()) && fills.contains(&diff_del_word_bg()));
        let diff = "@@ -1 +1,2 @@\n keep\n+brand new line\n";
        let fills = rect_fills(&render(diff, DiffMode::SideBySide, false, &mut DiffSelectionState::default()));
        assert!(fills.contains(&diff_add_word_bg()), "a pure addition takes the darker tint");
        assert!(!fills.contains(&diff_add_code_bg()), "on the whole row");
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
        assert!(fills.iter().filter(|fill| **fill == occurrence_bg()).count() >= 3);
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
                render_diff_viewer(ui, &diff, "f.rs", &mut mode, &mut selection, false, false, DiffViewOptions::default());
            });
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if clipped.clip_rect.contains(text.visual_bounding_rect().center()) => {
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
        assert!(texts.contains(&"row 299".to_string()), "scrolled to the end: {texts:?}");
        assert!(!texts.contains(&"row 0".to_string()));
    }

    #[test]
    fn a_layout_belongs_to_its_text_and_keeps_its_address() {
        let diff = "@@ -1,2 +1,2 @@\n-old\n+new\n same\n";
        let key = LayoutKey { split: false, wrap: (0, 0), row_h: 22.0f32.to_bits(), tab: 4, ignore_trim_whitespace: false };
        let a: Arc<str> = diff.into();
        let layout = DiffLayout::build(&a, &parse_diff(&a), key, 22.0);
        assert!(layout.is_for(&a, &key));
        assert!(!layout.is_for(&a, &LayoutKey { split: true, ..key }));
        let b: Arc<str> = diff.into();
        assert!(!layout.is_for(&b, &key), "the same text read again is another diff");
        // While the layout is kept, the memory of `a` can't be given to another text: an
        // address it was built for is never another diff's.
        assert_eq!(Arc::weak_count(&a), 1);
    }

    #[test]
    fn side_by_side_knows_the_nearest_line_of_each_side() {
        // Two added lines first (nothing on the left), a context line, three more added.
        let diff = "@@ -1,1 +1,6 @@\n+a\n+b\n same\n+c\n+d\n+e\n";
        let text: Arc<str> = diff.into();
        let key = LayoutKey { split: true, wrap: (0, 0), row_h: 22.0f32.to_bits(), tab: 4, ignore_trim_whitespace: false };
        let layout = DiffLayout::build(&text, &parse_diff(&text), key, 22.0);
        assert_eq!(layout.first_on_side, [2, 0]);
        let left: Vec<u32> = layout.prev_on_side.iter().map(|prev| prev[0]).collect();
        assert_eq!(left, [NO_LINE, NO_LINE, 2, 2, 2, 2]);
        let right: Vec<u32> = layout.prev_on_side.iter().map(|prev| prev[1]).collect();
        assert_eq!(right, [0, 1, 2, 3, 4, 5]);
        let unified = DiffLayout::build(&text, &parse_diff(&text), LayoutKey { split: false, ..key }, 22.0);
        assert!(unified.prev_on_side.is_empty(), "every unified row has a line");
    }

    #[test]
    fn wrapped_lines_take_more_rows_and_the_ruler_follows_them() {
        let long = "word ".repeat(60);
        let diff = format!("@@ -1,2 +1,2 @@\n-{long}\n+{long}x\n same\n");
        let text: Arc<str> = diff.as_str().into();
        let hunks = parse_diff(&text);
        let key = |split, wrap| LayoutKey {
            split,
            wrap,
            row_h: 22.0f32.to_bits(),
            tab: 4,
            ignore_trim_whitespace: false,
        };
        let flat = DiffLayout::build(&text, &hunks, key(false, (0, 0)), 22.0);
        assert_eq!(flat.height, 4.0 + 26.0 + 3.0 * 22.0);
        let wrapped = DiffLayout::build(&text, &hunks, key(false, (40, 40)), 22.0);
        // 300 characters at 40 a row: 8 rows each for the two long lines.
        assert_eq!(wrapped.rows[0].height, 8.0 * 22.0);
        assert_eq!(wrapped.rows[2].height, 22.0);
        assert_eq!(wrapped.rows[2].top, 30.0 + 16.0 * 22.0);
        assert_eq!(
            wrapped.changes.iter().map(|m| (m.top, m.bottom, m.kind)).collect::<Vec<_>>(),
            [(30.0, 30.0 + 8.0 * 22.0, MarkKind::Removed), (30.0 + 8.0 * 22.0, 30.0 + 16.0 * 22.0, MarkKind::Added)]
        );

        // Side by side, the two lines share a row as tall as the taller one.
        let split = DiffLayout::build(&text, &hunks, key(true, (40, 20)), 22.0);
        assert_eq!(split.rows.len(), 2);
        assert_eq!(split.rows[0].height, 16.0 * 22.0);
        assert_eq!(split.changes[0].kind, MarkKind::Modified);
        assert_eq!(split.row_of((0, 1)).map(|row| row.top), Some(30.0), "the added line is on the first row");
        let doc = DiffDoc { hunks: &hunks, layout: &split, split: true };
        let key = MatchKey { query: "same".into(), match_case: true, whole_word: false, regex: false, scope: None };
        let found = find_all(&doc, &key, &|line| split.line_span(line), MarkKind::Occurrence);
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
        assert!(matches!(hunks[0].lines[1], DiffLine::Del { old_num: 2, .. }));
        assert!(matches!(hunks[0].lines[2], DiffLine::Add { new_num: 2, .. }));
        assert_eq!(hunks[1].lines.len(), 1, "the header of r.txt is not part of q.sql's hunk");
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

        let split_rows = build_split_rows(0, &hunks[0].lines);
        assert_eq!(split_rows.len(), 4);

        // Row 0: Context `fn main() {`
        assert!(split_rows[0].left.is_some());
        assert!(split_rows[0].right.is_some());
        assert_eq!(split_rows[0].left.as_ref().unwrap().is_change, false);

        // Row 1: Modified line (old_var on left, new_var on right)
        assert!(split_rows[1].left.is_some());
        assert!(split_rows[1].right.is_some());
        assert_eq!(split_rows[1].left.as_ref().unwrap().is_change, true);
        assert_eq!(split_rows[1].right.as_ref().unwrap().is_change, true);
        assert_eq!(
            split_rows[1].left.as_ref().unwrap().text,
            "    let old_var = 42;"
        );
        assert_eq!(
            split_rows[1].right.as_ref().unwrap().text,
            "    let new_var = 100;"
        );

        // Row 2: Addition (extra_line on right, empty on left)
        assert!(split_rows[2].left.is_none());
        assert!(split_rows[2].right.is_some());
        assert_eq!(split_rows[2].right.as_ref().unwrap().is_change, true);
        assert!(
            split_rows[2]
                .right
                .as_ref()
                .unwrap()
                .text
                .contains("horizontal scrolling")
        );

        // Row 3: Context `}`
        assert!(split_rows[3].left.is_some());
        assert!(split_rows[3].right.is_some());
        assert_eq!(split_rows[3].left.as_ref().unwrap().is_change, false);
    }

    #[test]
    fn test_side_by_side_metrics_and_column_bounds() {
        let diff = r#"@@ -1,2 +1,2 @@
-short
+	let very_long_line_with_tabs = "this is a long string that definitely overflows regular column bounds and needs horizontal scrolling!";
"#;
        let hunks = parse_diff(diff);
        let split_rows = build_split_rows(0, &hunks[0].lines);
        assert_eq!(split_rows.len(), 1);

        let left_max_len = split_rows
            .iter()
            .filter_map(|r| r.left.as_ref().map(|l| l.text.replace('\t', "    ").len()))
            .max()
            .unwrap_or(0);
        let right_max_len = split_rows
            .iter()
            .filter_map(|r| r.right.as_ref().map(|l| l.text.replace('\t', "    ").len()))
            .max()
            .unwrap_or(0);

        assert_eq!(left_max_len, 5); // "short"
        assert!(right_max_len > 100); // Expanded tab + long string

        let gutter_w: f32 = 58.0;
        let col_w: f32 = 300.0;
        let left_code_avail_w = (col_w - gutter_w - 16.0).max(10.0);
        let right_code_avail_w = (col_w - gutter_w - 16.0).max(10.0);

        let left_max_code_w = left_max_len as f32 * 7.8 + 20.0;
        let right_max_code_w = right_max_len as f32 * 7.8 + 20.0;

        let left_max_scroll = (left_max_code_w - left_code_avail_w).max(0.0);
        let right_max_scroll = (right_max_code_w - right_code_avail_w).max(0.0);

        assert_eq!(left_max_scroll, 0.0); // Left doesn't overflow
        assert!(right_max_scroll > 500.0); // Right overflows and needs slide
    }
}
