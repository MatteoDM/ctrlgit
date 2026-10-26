use super::code_view::*;
use crate::theme::*;
use ctrlgit_core::inline_diff::{TO_LINE_END, inline_block_changes};
use egui::{Align2, Color32, CornerRadius, CursorIcon, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffMode {
    Unified,
    SideBySide,
}

#[derive(Debug, Clone, Default)]
pub struct DiffSelectionState {
    pub selected_lines: HashSet<(usize, usize)>, // (hunk_idx, line_idx)
    pub drag_start: Option<(usize, usize)>,
    pub is_dragging: bool,
    pub last_clicked: Option<(usize, usize)>,
    /// The line last clicked, marked in the overview ruler.
    pub cursor: Option<(usize, usize)>,
    /// The double-clicked word, highlighted wherever it occurs.
    pub word: Option<String>,
}

impl DiffSelectionState {
    pub fn clear(&mut self) {
        self.selected_lines.clear();
        self.drag_start = None;
        self.is_dragging = false;
        self.last_clicked = None;
        self.cursor = None;
        self.word = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffAction {
    StageSelectedLines,
    DiscardSelectedLines,
    UnstageSelectedLines,
    ClearSelection,
}

#[allow(clippy::too_many_arguments)]
pub fn render_diff_viewer(
    ui: &mut Ui,
    diff_text: &str,
    file_path: &str,
    mode: &mut DiffMode,
    selection_state: &mut DiffSelectionState,
    is_working_tree: bool,
    is_staged: bool,
    word_wrap: bool,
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

    if !ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary)) {
        selection_state.is_dragging = false;
        selection_state.drag_start = None;
    }

    let hunks = parse_diff(diff_text);
    render_scrolled_diff(
        ui,
        &hunks,
        file_path,
        *mode == DiffMode::SideBySide,
        selection_state,
        is_working_tree,
        is_staged,
        word_wrap,
    )
}

pub fn render_diff_content(ui: &mut Ui, diff_text: &str, file_path: &str, mode: DiffMode) {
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
            let _ = render_unified(ui, &hunks, &mut dummy_sel, false, false);
        }
        DiffMode::SideBySide => {
            render_side_by_side_embedded(ui, &hunks, file_path);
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
        if line.starts_with("diff --git")
            || line.starts_with("index ")
            || line.starts_with("--- ")
            || line.starts_with("+++ ")
            || line.starts_with('\\')
        {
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

/// What a layout was built from; any change builds it again.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LayoutKey {
    /// Where the diff's text is, how long it is and a hash of its ends: the same while the
    /// view is given the same diff.
    identity: (usize, usize, usize, u64),
    split: bool,
    /// Columns per row of the left (or only) and the right side; 0 when lines don't wrap.
    wrap: (usize, usize),
    row_h: u32,
    tab: usize,
}

fn hunks_identity(hunks: &[ParsedHunk]) -> (usize, usize, usize, u64) {
    use std::hash::{Hash, Hasher};
    let lines = hunks.iter().map(|h| h.lines.len()).sum::<usize>();
    let first = hunks.first().map_or(0, |h| h.header.as_ptr() as usize);
    let last_line = hunks.last().and_then(|h| h.lines.last()).map_or("", line_text);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    hunks.len().hash(&mut hasher);
    hunks.first().map(|h| h.header).hash(&mut hasher);
    last_line.hash(&mut hasher);
    (first, last_line.as_ptr() as usize, lines, hasher.finish())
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
    /// The changed parts of the lines drawn so far, in their text with tabs expanded; an end
    /// of `TO_LINE_END` fills the rest of the row.
    inline: Mutex<HashMap<u32, Arc<[Range<usize>]>>>,
    occurrences: Mutex<Option<(String, Arc<[RulerMark]>)>>,
}

impl DiffLayout {
    fn build(hunks: &[ParsedHunk], key: LayoutKey, row_h: f32) -> Self {
        let total = hunks.iter().map(|h| h.lines.len()).sum::<usize>();
        let mut layout = DiffLayout {
            key,
            banner_tops: Vec::with_capacity(hunks.len()),
            rows: Vec::with_capacity(total),
            line_base: Vec::with_capacity(hunks.len()),
            line_row: vec![NO_LINE; total],
            block_of: vec![NO_LINE; total],
            blocks: Vec::new(),
            height: 0.0,
            changes: Vec::new(),
            inline: Mutex::new(HashMap::new()),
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
        layout
    }

    /// The line at position `index` among all the lines.
    fn line_at(&self, index: usize) -> (usize, usize) {
        let hunk = self.line_base.partition_point(|base| *base as usize <= index).saturating_sub(1);
        (hunk, index - self.line_base.get(hunk).map_or(0, |b| *b as usize))
    }

    fn position(&self, (hunk, line): (usize, usize)) -> Option<usize> {
        self.line_base.get(hunk).map(|base| *base as usize + line)
    }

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
        let (old_changes, new_changes) = inline_block_changes(&old, &new);
        for (at, ranges) in removed.zip(old_changes).chain(added.zip(new_changes)) {
            cache.insert(at, ranges.into());
        }
        cache.get(&index).cloned().unwrap_or_else(|| Arc::from([]))
    }

    /// The rows where `word` occurs, for the overview ruler.
    fn occurrence_marks(&self, hunks: &[ParsedHunk], word: &str) -> Arc<[RulerMark]> {
        let mut cache = self.occurrences.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_word, marks)) = cache.as_ref()
            && cached_word == word
        {
            return marks.clone();
        }
        let mut marks: Vec<RulerMark> = Vec::new();
        for (h, hunk) in hunks.iter().enumerate() {
            for (l, line) in hunk.lines.iter().enumerate() {
                if !contains_word(line_text(line), word) {
                    continue;
                }
                if let Some(row) = self.row_of((h, l))
                    && marks.last().is_none_or(|last| last.bottom <= row.top + 0.1)
                {
                    push_mark(&mut marks, row.top, row.top + row.height, MarkKind::Occurrence);
                }
            }
        }
        let marks: Arc<[RulerMark]> = marks.into();
        *cache = Some((word.to_string(), marks.clone()));
        marks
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    Unified,
    Left,
    Right,
}

/// What `paint_rows` draws: the diff, its layout, where its content starts on screen and its
/// columns.
struct RowsView<'a, 'h> {
    hunks: &'a [ParsedHunk<'h>],
    layout: &'a DiffLayout,
    top: f32,
    left: f32,
    width: f32,
    columns: &'a [Column],
    selectable: bool,
    is_staged: bool,
    word: Option<String>,
}

/// Draws the hunk banners and the rows of the diff that are inside the clip rect.
fn paint_rows(ui: &mut Ui, view: &RowsView, selection_state: &mut DiffSelectionState) -> Option<DiffAction> {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let clip = ui.clip_rect();
    let mut requested_action = None;

    for (hunk, top) in view.hunks.iter().zip(&view.layout.banner_tops) {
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

    let rows = &view.layout.rows;
    let first = rows.partition_point(|r| view.top + r.top + r.height < clip.top());
    for row in rows[first..].iter().take_while(|r| view.top + r.top <= clip.bottom()) {
        let (top, bottom) = (view.top + row.top, view.top + row.top + row.height);
        let cell = |column: &Column| {
            Rect::from_min_max(pos2(column.left, top), pos2(column.left + column.width, bottom))
        };
        match view.columns {
            [left, right] => {
                diff_cell(ui, view, selection_state, &mut requested_action, cell(left), left, Side::Left, row.hunk, row.left);
                let divider = Rect::from_min_max(
                    pos2(left.left + left.width, top),
                    pos2(right.left, bottom + 0.5),
                );
                ui.painter().rect_filled(divider, CornerRadius::ZERO, diff_empty_bg());
                ui.painter().line_segment(
                    [pos2(divider.center().x, top), pos2(divider.center().x, bottom + 0.5)],
                    Stroke::new(1.0, diff_gutter_sep()),
                );
                diff_cell(ui, view, selection_state, &mut requested_action, cell(right), right, Side::Right, row.hunk, row.right);
            }
            [only, ..] => {
                diff_cell(ui, view, selection_state, &mut requested_action, cell(only), only, Side::Unified, row.hunk, row.left);
            }
            [] => {}
        }
    }
    requested_action
}

/// One line of the diff in `rect`: its background, text, gutter, and the clicks on it.
#[allow(clippy::too_many_arguments)]
fn diff_cell(
    ui: &mut Ui,
    view: &RowsView,
    selection_state: &mut DiffSelectionState,
    requested_action: &mut Option<DiffAction>,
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
    let diff_line = &view.hunks[key.0].lines[key.1];

    let id = ui.make_persistent_id(("diff_cell", side, key.0, key.1));
    let response = ui.interact(
        rect,
        id,
        if view.selectable { Sense::click_and_drag() } else { Sense::click() },
    );
    let is_selected = view.selectable && selection_state.selected_lines.contains(&key);
    if view.selectable {
        line_selection(ui, &response, key, rect, view.layout, selection_state, is_selected);
        selection_menu(&response, view, selection_state, requested_action);
    }
    if response.clicked() || response.drag_started() {
        selection_state.cursor = Some(key);
    }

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
    if !matches!(diff_line, DiffLine::Context { .. })
        && let Some(index) = view.layout.position(key)
    {
        let ranges = view.layout.inline_ranges(view.hunks, index as u32);
        if ranges.first().is_some_and(|r| r.start == 0 && r.end == TO_LINE_END) {
            // Changed as a whole (no line on the other side): the whole row takes the tint.
            code_bg = word_bg;
        } else {
            highlights.extend(ranges.iter().map(|range| Highlight { range: range.clone(), color: word_bg }));
        }
    }
    if let Some(word) = &view.word {
        highlights.extend(word_occurrences(&text, word).map(|range| Highlight { range, color: occurrence_bg() }));
    }
    let code = CodeLine {
        text: &text,
        color: if is_selected { text_bright() } else { text_color },
        highlights: &highlights,
        x: column.text_x(),
        top: rect.top(),
        wrap: column.wrap,
    };
    if response.double_clicked()
        && let Some(pos) = response.interact_pointer_pos()
    {
        selection_state.word = byte_at_pos(ui.painter(), row_h, &code, pos)
            .and_then(|at| word_at(&text, at))
            .map(|range| text[range].to_string());
        ui.ctx().request_repaint();
    }

    // Background, then the text scrolled and clipped right of the gutter.
    if is_selected {
        paint_azzurrino_selection(ui.painter(), paint_rect);
    } else {
        ui.painter().rect_filled(paint_rect, CornerRadius::ZERO, code_bg);
        if response.hovered() {
            let alpha = if view.selectable { 10 } else { 7 };
            ui.painter().rect_filled(paint_rect, CornerRadius::ZERO, overlay(alpha));
        }
    }
    let code_clip = Rect::from_min_max(pos2(gutter_rect.right(), paint_rect.top()), paint_rect.max)
        .intersect(ui.clip_rect());
    paint_code_line(ui.painter(), code_clip, row_h, &code);
    if selection_state.cursor == Some(key) && !is_selected {
        ui.painter().rect_stroke(
            paint_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, overlay(36)),
            egui::epaint::StrokeKind::Inside,
        );
    }

    // The gutter stays put: its background, the change stripe, line numbers and sign.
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

/// Clicks and drags that select lines of a working-tree diff, to stage, unstage or discard.
fn line_selection(
    ui: &Ui,
    response: &egui::Response,
    key: (usize, usize),
    rect: Rect,
    layout: &DiffLayout,
    selection_state: &mut DiffSelectionState,
    is_selected: bool,
) {
    let select_range = |selection_state: &mut DiffSelectionState, anchor: (usize, usize)| {
        if let (Some(a), Some(b)) = (layout.position(anchor), layout.position(key)) {
            for index in a.min(b)..=a.max(b) {
                selection_state.selected_lines.insert(layout.line_at(index));
            }
        }
    };
    if response.hovered() && !is_selected {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let (ctrl, shift) = ui.input(|i| (i.modifiers.command || i.modifiers.ctrl, i.modifiers.shift));
    if response.clicked() {
        if shift && let Some(anchor) = selection_state.last_clicked {
            select_range(selection_state, anchor);
        } else if ctrl {
            if !selection_state.selected_lines.remove(&key) {
                selection_state.selected_lines.insert(key);
                selection_state.last_clicked = Some(key);
            }
        } else {
            selection_state.selected_lines.clear();
            selection_state.selected_lines.insert(key);
            selection_state.last_clicked = Some(key);
        }
    }
    if response.drag_started() {
        if !ctrl && !selection_state.selected_lines.contains(&key) {
            selection_state.selected_lines.clear();
        }
        selection_state.selected_lines.insert(key);
        selection_state.drag_start = Some(key);
        selection_state.last_clicked = Some(key);
        selection_state.is_dragging = true;
    }
    if selection_state.is_dragging
        && ui.input(|i| i.pointer.hover_pos()).is_some_and(|pos| rect.contains(pos))
        && let Some(anchor) = selection_state.drag_start
    {
        select_range(selection_state, anchor);
    }
    if response.secondary_clicked() && !selection_state.selected_lines.contains(&key) {
        selection_state.selected_lines.clear();
        selection_state.selected_lines.insert(key);
        selection_state.last_clicked = Some(key);
    }
}

/// The right-click menu of a working-tree diff's lines.
fn selection_menu(
    response: &egui::Response,
    view: &RowsView,
    selection_state: &DiffSelectionState,
    requested_action: &mut Option<DiffAction>,
) {
    response.context_menu(|ui| {
        let changes = selection_state
            .selected_lines
            .iter()
            .filter(|&&(h, l)| {
                view.hunks
                    .get(h)
                    .and_then(|hunk| hunk.lines.get(l))
                    .is_some_and(|line| matches!(line, DiffLine::Add { .. } | DiffLine::Del { .. }))
            })
            .count();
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
        if !selection_state.selected_lines.is_empty() {
            ui.separator();
            if ui.button("Deselect All (Esc)").clicked() {
                *requested_action = Some(DiffAction::ClearSelection);
                ui.close();
            }
        }
    });
}

/// The diff in its own vertical scroll area, with the overview ruler at its right, sideways
/// scrolling per column (or wrapped lines) and, side by side, the divider that resizes them.
#[allow(clippy::too_many_arguments)]
fn render_scrolled_diff(
    ui: &mut Ui,
    hunks: &[ParsedHunk],
    file_path: &str,
    split: bool,
    selection_state: &mut DiffSelectionState,
    is_working_tree: bool,
    is_staged: bool,
    word_wrap: bool,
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

    if word_wrap {
        for column in &mut columns {
            column.wrap = wrap_columns(column.view_w, char_w);
        }
    } else {
        let (left_len, right_len) = split_widths(ui, hunks);
        let lengths = if split { [left_len, right_len] } else { [left_len.max(right_len); 2] };
        for (index, column) in columns.iter_mut().enumerate() {
            column.content_w = lengths[index] as f32 * char_w + 20.0;
            let max_scroll = (column.content_w - column.view_w).max(0.0);
            let id = ui.make_persistent_id(("diff_scroll_x", mode, index, file_path));
            let area = Rect::from_x_y_ranges(column.left..=column.left + column.width, full.y_range());
            let scroll_x: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
            column.scroll_x = (scroll_x - wheel_scroll_x(ui, area)).clamp(0.0, max_scroll);
            ui.data_mut(|d| d.insert_temp(id, column.scroll_x));
        }
    }
    let show_slides = columns.iter().any(|c| c.content_w > c.view_w);
    let scroll_rect = Rect::from_min_size(
        full.min,
        vec2(code_w, full.height() - if show_slides { SLIDE_BAR_H } else { 0.0 }),
    );

    let key = LayoutKey {
        identity: hunks_identity(hunks),
        split,
        wrap: (columns[0].wrap, columns[columns.len() - 1].wrap),
        row_h: row_h.to_bits(),
        tab: editor_tab_size(),
    };
    let layout = cached(
        ui,
        ui.make_persistent_id(("diff_layout", mode, file_path)),
        |layout: &DiffLayout| layout.key == key,
        || DiffLayout::build(hunks, key, row_h),
    );

    let offset_id = ui.make_persistent_id(("diff_ruler_offset", mode, file_path));
    let mut area = egui::ScrollArea::vertical()
        .id_salt(("diff_v_scroll", mode, file_path))
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if let Some(offset) = ui.data_mut(|d| d.remove_temp::<f32>(offset_id)) {
        area = area.vertical_scroll_offset(offset);
    }
    let word = selection_state.word.clone();
    let mut requested_action = None;
    let output = ui
        .scope_builder(egui::UiBuilder::new().max_rect(scroll_rect), |ui| {
            area.show(ui, |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(code_w, layout.height), Sense::hover());
                let view = RowsView {
                    hunks,
                    layout: &layout,
                    top: rect.top(),
                    left: rect.left(),
                    width: code_w,
                    columns: &columns,
                    selectable: is_working_tree,
                    is_staged,
                    word: word.clone(),
                };
                requested_action = paint_rows(ui, &view, selection_state);
            })
        })
        .inner;

    let ruler_rect = Rect::from_min_max(pos2(scroll_rect.right(), full.top()), pos2(full.right(), scroll_rect.bottom()));
    let occurrences = word.as_deref().map(|word| layout.occurrence_marks(hunks, word));
    let cursor = selection_state
        .cursor
        .and_then(|line| layout.row_of(line))
        .map(|row| row.top..row.top + row.height);
    let view = RulerView {
        content_h: output.content_size.y,
        view_h: output.inner_rect.height(),
        offset: output.state.clamped_offset().y,
    };
    let ruler_id = ui.make_persistent_id(("diff_ruler", mode, file_path));
    if let Some(offset) = overview_ruler(
        ui,
        ruler_id,
        ruler_rect,
        &view,
        &layout.changes,
        occurrences.as_deref().unwrap_or(&[]),
        cursor,
    ) {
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
        let handle = Rect::from_min_max(pos2(x - 5.0, full.top()), pos2(x + 5.0, full.bottom()));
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

/// The slide bars under the columns, each between the column's gutter and its right edge.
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
    hunks: &[ParsedHunk],
    selection_state: &mut DiffSelectionState,
    is_working_tree: bool,
    is_staged: bool,
) -> Option<DiffAction> {
    let row_h = editor_row_height();
    let char_w = char_width(ui);
    let (left_len, right_len) = split_widths(ui, hunks);
    let view = ui.clip_rect();
    let start = ui.cursor().min;
    let width = (left_len.max(right_len) as f32 * char_w + UNIFIED_GUTTER + 60.0).max(ui.available_width());
    let key = LayoutKey {
        identity: hunks_identity(hunks),
        split: false,
        wrap: (0, 0),
        row_h: row_h.to_bits(),
        tab: editor_tab_size(),
    };
    let layout = cached(
        ui,
        Id::unique(("embedded_diff_layout", key.identity)),
        |layout: &DiffLayout| layout.key == key,
        || DiffLayout::build(hunks, key, row_h),
    );
    let (rect, _) = ui.allocate_exact_size(vec2(width, layout.height), Sense::hover());
    let mut column = Column::new(view.left(), view.width(), UNIFIED_GUTTER, 14.0);
    column.scroll_x = view.left() - start.x;
    let columns = [column];
    let rows = RowsView {
        hunks,
        layout: &layout,
        top: rect.top(),
        left: view.left(),
        width: view.width(),
        columns: &columns,
        selectable: is_working_tree,
        is_staged,
        word: None,
    };
    paint_rows(ui, &rows, selection_state)
}

/// A side-by-side diff drawn into the surrounding layout (the Compare tab's stream), with a
/// slide bar under it when a side is wider than its column.
fn render_side_by_side_embedded(ui: &mut Ui, hunks: &[ParsedHunk], file_path: &str) {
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
    let (left_len, right_len) = split_widths(ui, hunks);
    for (index, (column, len)) in columns.iter_mut().zip([left_len, right_len]).enumerate() {
        column.content_w = len as f32 * char_w + 20.0;
        let max_scroll = (column.content_w - column.view_w).max(0.0);
        let id = ui.make_persistent_id(("diff_scroll_x", "embedded", index, file_path));
        let area = Rect::from_x_y_ranges(column.left..=column.left + column.width, ui.clip_rect().y_range());
        let scroll_x: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
        column.scroll_x = (scroll_x - wheel_scroll_x(ui, area)).clamp(0.0, max_scroll);
        ui.data_mut(|d| d.insert_temp(id, column.scroll_x));
    }

    let key = LayoutKey {
        identity: hunks_identity(hunks),
        split: true,
        wrap: (0, 0),
        row_h: row_h.to_bits(),
        tab: editor_tab_size(),
    };
    let layout = cached(
        ui,
        Id::unique(("embedded_diff_layout", key.identity, true)),
        |layout: &DiffLayout| layout.key == key,
        || DiffLayout::build(hunks, key, row_h),
    );
    let (rect, _) = ui.allocate_exact_size(vec2(avail_w, layout.height), Sense::hover());
    let mut dummy_sel = DiffSelectionState::default();
    let rows = RowsView {
        hunks,
        layout: &layout,
        top: rect.top(),
        left: rect.left(),
        width: avail_w,
        columns: &columns,
        selectable: false,
        is_staged: false,
        word: None,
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
/// Measuring every line is the costliest part of drawing a long diff, so the answer is kept
/// for as long as the same diff is shown.
fn split_widths(ui: &Ui, hunks: &[ParsedHunk]) -> (usize, usize) {
    let lines = hunks.iter().map(|h| h.lines.len()).sum::<usize>();
    let first = hunks.first().map_or(0, |h| h.header.as_ptr() as usize);
    let last = hunks.last().and_then(|h| h.lines.last()).map_or(0, |line| match line {
        DiffLine::Context { text, .. } | DiffLine::Add { text, .. } | DiffLine::Del { text, .. } => {
            text.as_ptr() as usize + text.len()
        }
    });
    let headers: Vec<&str> = hunks.iter().take(4).map(|h| h.header).collect();
    let id = egui::Id::unique(("diff_split_widths", first, last, lines, headers, editor_tab_size()));
    if let Some(widths) = ui.data(|d| d.get_temp::<(usize, usize)>(id)) {
        return widths;
    }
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
    ui.data_mut(|d| d.insert_temp(id, (left, right)));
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
        let ctx = egui::Context::default();
        let mut selection = DiffSelectionState::default();
        let mut mode = DiffMode::Unified;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            render_diff_viewer(ui, &diff, "f.rs", &mut mode, &mut selection, true, false, false);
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
                render_diff_viewer(ui, diff, "f.rs", &mut mode, selection, false, false, wrap);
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
        let mut selection = DiffSelectionState {
            word: Some("value".into()),
            ..Default::default()
        };
        let fills = rect_fills(&render(diff, DiffMode::Unified, false, &mut selection));
        assert!(fills.iter().filter(|fill| **fill == occurrence_bg()).count() >= 3);
    }

    #[test]
    fn a_click_on_the_overview_ruler_scrolls_there() {
        let mut diff = String::from("@@ -1,300 +1,300 @@\n");
        for i in 0..300 {
            diff.push_str(&format!(" row {i}\n"));
        }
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
                render_diff_viewer(ui, &diff, "f.rs", &mut mode, &mut selection, false, false, false);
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
    fn wrapped_lines_take_more_rows_and_the_ruler_follows_them() {
        let long = "word ".repeat(60);
        let diff = format!("@@ -1,2 +1,2 @@\n-{long}\n+{long}x\n same\n");
        let hunks = parse_diff(&diff);
        let key = |split, wrap| LayoutKey {
            identity: hunks_identity(&hunks),
            split,
            wrap,
            row_h: 22.0f32.to_bits(),
            tab: 4,
        };
        let flat = DiffLayout::build(&hunks, key(false, (0, 0)), 22.0);
        assert_eq!(flat.height, 4.0 + 26.0 + 3.0 * 22.0);
        let wrapped = DiffLayout::build(&hunks, key(false, (40, 40)), 22.0);
        // 300 characters at 40 a row: 8 rows each for the two long lines.
        assert_eq!(wrapped.rows[0].height, 8.0 * 22.0);
        assert_eq!(wrapped.rows[2].height, 22.0);
        assert_eq!(wrapped.rows[2].top, 30.0 + 16.0 * 22.0);
        assert_eq!(
            wrapped.changes.iter().map(|m| (m.top, m.bottom, m.kind)).collect::<Vec<_>>(),
            [(30.0, 30.0 + 8.0 * 22.0, MarkKind::Removed), (30.0 + 8.0 * 22.0, 30.0 + 16.0 * 22.0, MarkKind::Added)]
        );

        // Side by side, the two lines share a row as tall as the taller one.
        let split = DiffLayout::build(&hunks, key(true, (40, 20)), 22.0);
        assert_eq!(split.rows.len(), 2);
        assert_eq!(split.rows[0].height, 16.0 * 22.0);
        assert_eq!(split.changes[0].kind, MarkKind::Modified);
        assert_eq!(split.row_of((0, 1)).map(|row| row.top), Some(30.0), "the added line is on the first row");
        let occurrences = split.occurrence_marks(&hunks, "same");
        assert_eq!(occurrences.len(), 1);
        assert_eq!(occurrences[0].top, 30.0 + 16.0 * 22.0);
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
