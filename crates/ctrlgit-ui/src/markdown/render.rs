//! Drawing a read Markdown document: only the blocks in view are laid out and painted. Each
//! block has a height, estimated from its text until it is laid out once, and the view keeps the
//! block at its top in place while the estimates above it turn into real heights.

use super::images::{ImageCache, ImageState};
use super::links::{LinkTarget, classify};
use super::parse::*;
use crate::theme::*;
use egui::text::LayoutJob;
use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontId, Galley, Pos2, Rect, Sense, Stroke,
    TextFormat, Ui, pos2, vec2,
};
use std::collections::HashMap;
use std::sync::{Arc, Weak};

// The type is set as GitHub's Markdown stylesheet (github-markdown-css) sets it; lengths in
// `em` are multiples of the body text's size, so they follow the interface's text size and
// zoom.

/// Running text's line height, a multiple of its size: GitHub's is 1.5 (at 16 px);
/// WCAG 1.4.8 asks for at least 1.5. Before, the font's own
/// (about 1.25) crowded the lines.
const LINE_HEIGHT: f32 = 1.6;
/// Headings' line height: GitHub's.
const HEADING_LINE_HEIGHT: f32 = 1.25;
/// Code blocks' line height: GitHub's.
const CODE_LINE_HEIGHT: f32 = 1.45;
/// The widest the column gets, at the design's text size (13 px, body text 14): about 56 em, as
/// GitHub's (890 px at 16 px), whatever the text size, about 120 characters of our font. Running
/// text takes the whole column, as on GitHub, and so do code, tables, images and diagrams. It
/// was 920 (66 em, about 140 characters) with running text stopped at 80 characters on its
/// left, short and off the column's centre on a wide window.
const MAX_COLUMN_WIDTH: f32 = 780.0;
/// Between blocks (paragraphs, lists, code, quotes, tables): GitHub's 16 px at 16 px.
const BLOCK_GAP: f32 = 1.0;
/// Above a heading, 24 px at 16 px; below it, the next block's [`BLOCK_GAP`] (GitHub's 16 px).
const HEADING_GAP: f32 = 1.5;
/// Between the items of a list: GitHub's `li + li`.
const ITEM_GAP: f32 = 0.25;
/// Above and below a rule: GitHub's 24 px.
const RULE_GAP: f32 = 1.5;
/// A rule's thickness: GitHub's.
const RULE_HEIGHT: f32 = 0.25;
/// Under a level 1 or 2 heading, before its line, in its own size: GitHub's.
const HEADING_RULE_PAD: f32 = 0.3;
/// The room a list level takes on the left: GitHub's `padding-left: 2em`.
const LIST_INDENT: f32 = 2.0;
/// A quote's bar and the room after it: GitHub's `.25em` border and `1em` padding.
const QUOTE_BAR: f32 = 0.25;
const QUOTE_INDENT: f32 = 1.25;
/// Around the code of a code block: GitHub's 16 px.
const CODE_PAD: f32 = 16.0;
/// Around a table cell's text: GitHub's 6 px by 13 px.
const CELL_PAD_X: f32 = 13.0;
const CELL_PAD_Y: f32 = 6.0;
/// Laid-out blocks kept beyond those on screen, to scroll back without laying them out again.
const KEPT_LAYOUTS: usize = 400;

fn body_size() -> f32 {
    14.0 * ui_font_scale()
}

/// `n` em: `n` times the body text's size.
fn em(n: f32) -> f32 {
    n * body_size()
}

fn code_size() -> f32 {
    12.5 * ui_font_scale()
}

// Lengths are whole points: a row or a scroll area that starts between two pixels blurs.

fn code_pad() -> f32 {
    (CODE_PAD * ui_font_scale()).round()
}

fn cell_pad() -> egui::Vec2 {
    (vec2(CELL_PAD_X, CELL_PAD_Y) * ui_font_scale()).round()
}

/// GitHub's sizes, but for levels 4 to 6: without a bold face in the interface's font, a
/// heading the size of the text would not read as one.
fn heading_size(level: u8) -> f32 {
    body_size()
        * match level {
            1 => 2.0,
            2 => 1.5,
            3 => 1.25,
            4 => 1.1,
            5 => 1.0,
            _ => 0.95,
        }
}

/// The room under a level 1 or 2 heading for its line.
fn heading_rule_room(level: u8) -> f32 {
    if level <= 2 {
        (HEADING_RULE_PAD * heading_size(level)).round() + 1.0
    } else {
        0.0
    }
}

/// The colour of a link's text.
pub fn link_color() -> Color32 {
    info()
}

/// What the preview asks of the app after a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewAction {
    /// A link was clicked: where it leads (anchors of this document are followed here).
    Open(LinkTarget),
    /// Copy this text (a code block's *Copy*).
    Copy(String),
}

/// Where the document comes from, for the links and images in it.
pub struct Source<'a> {
    pub root: &'a str,
    /// The commit it is read at; `None` for the working tree.
    pub rev: Option<&'a str>,
    /// Its path in the repository.
    pub path: &'a str,
}

/// A block laid out at a width.
enum Laid {
    /// A paragraph, heading, list item or block of HTML: one text.
    Text {
        galley: Arc<Galley>,
        /// Where the text starts, from the block's left and top.
        at: egui::Vec2,
        marker: Option<Arc<Galley>>,
        backgrounds: Vec<TextBackground>,
    },
    Code {
        galley: Arc<Galley>,
        box_h: f32,
        /// Why a diagram is shown as its code.
        note: Option<Arc<Galley>>,
    },
    /// A Mermaid diagram, drawn.
    Diagram {
        size: egui::Vec2,
    },
    Row {
        cells: Vec<Cell>,
        height: f32,
    },
    Rule,
    Image {
        size: egui::Vec2,
    },
}

/// A run of a text with a background (inline code, an image's alt text), painted by the
/// preview: epaint paints a background as tall as the row, which touched the rows above and
/// below once the rows were spaced out.
#[derive(Clone, Debug, PartialEq)]
struct TextBackground {
    /// Its characters in the text.
    chars: std::ops::Range<usize>,
    color: Color32,
    /// Its letters' height, centered in the row.
    height: f32,
}

/// A table cell laid out: its text, its left from the row's and its width.
struct Cell {
    galley: Arc<Galley>,
    x: f32,
    w: f32,
    backgrounds: Vec<TextBackground>,
}

/// Lays `job` out without the backgrounds of its runs, and says where they go.
fn layout_text(painter: &egui::Painter, mut job: LayoutJob) -> (Arc<Galley>, Vec<TextBackground>) {
    let mut backgrounds = Vec::new();
    if job
        .sections
        .iter()
        .any(|s| s.format.background != Color32::TRANSPARENT)
    {
        let mut heights: Vec<(FontId, f32)> = Vec::new();
        for section in &mut job.sections {
            let color = std::mem::replace(&mut section.format.background, Color32::TRANSPARENT);
            if color == Color32::TRANSPARENT {
                continue;
            }
            let font = section.format.font_id.clone();
            let height = match heights.iter().find(|(f, _)| *f == font) {
                Some((_, h)) => *h,
                None => {
                    let h = painter
                        .layout_no_wrap("x".to_string(), font.clone(), Color32::WHITE)
                        .size()
                        .y;
                    heights.push((font, h));
                    h
                }
            };
            let (from, to) = (section.byte_range.start.0, section.byte_range.end.0);
            let start = job.text[..from].chars().count();
            let len = job.text[from..to].chars().count();
            backgrounds.push(TextBackground {
                chars: start..start + len,
                color,
                height,
            });
        }
    }
    (painter.layout_job(job), backgrounds)
}

/// Paints the backgrounds of a text drawn at `pos`, under it, row by row.
fn paint_backgrounds(ui: &Ui, galley: &Galley, pos: Pos2, backgrounds: &[TextBackground]) {
    if backgrounds.is_empty() {
        return;
    }
    let painter = ui.painter();
    let mut row_start = 0;
    for placed in &galley.rows {
        let row_end = row_start + placed.row.char_count_excluding_newline().0;
        let center = pos.y + placed.pos.y + placed.row.height() / 2.0;
        for bg in backgrounds {
            let (start, end) = (bg.chars.start.max(row_start), bg.chars.end.min(row_end));
            if start >= end {
                continue;
            }
            let x0 = placed
                .row
                .x_offset(egui::text::CharIndex(start - row_start));
            let x1 = placed.row.x_offset(egui::text::CharIndex(end - row_start));
            let rect = Rect::from_min_max(
                pos2(pos.x + placed.pos.x + x0, center - bg.height / 2.0),
                pos2(pos.x + placed.pos.x + x1, center + bg.height / 2.0),
            )
            .expand(1.0);
            painter.rect_filled(rect, CornerRadius::same(3), bg.color);
        }
        row_start += placed.char_count_including_newline().0;
    }
}

/// What a block was laid out for: with anything else it is laid out again.
#[derive(Clone, Copy, PartialEq, Eq)]
struct LayoutKey {
    /// The text column's width, in points.
    width: u32,
    /// The text size ([`ui_font_scale`], in hundredths).
    scale: u32,
    /// Its image's or diagram's state ([`block_ready`]).
    ready: u8,
    /// The colours its text was laid out in ([`theme_generation`]): a theme switched since
    /// left the old theme's colours on screen (review 2026-11-18, M15).
    theme: u32,
    /// The zoom its glyphs were drawn at (`pixels_per_point`, as bits): a zoom step with the
    /// column at its widest kept the old zoom's glyphs, blurred (review 2026-11-18, B23).
    pixels_per_point: u32,
}

struct Layout {
    key: LayoutKey,
    laid: Laid,
    height: f32,
}

/// The preview's place in its document and the layouts of the blocks seen.
#[derive(Default)]
pub struct PreviewState {
    doc: Weak<Doc>,
    /// Each block's height: estimated, or measured if `measured`.
    heights: Vec<f32>,
    measured: Vec<bool>,
    tops: Vec<f32>,
    tops_dirty: bool,
    /// The width (in steps of 16 points), text size and zoom the estimates are for.
    estimated_for: (u32, u32, u32),
    layouts: HashMap<usize, Layout>,
    /// How full the font atlas was after the last layout: less now means egui emptied it, and
    /// the glyphs the kept layouts point to are gone.
    atlas_fill: f32,
    /// Each table's column widths for a width.
    columns: HashMap<(u32, u32), Vec<f32>>,
    /// How far each table wider than the text column is scrolled sideways: its rows are
    /// blocks of their own, each in a scroll area that follows this one.
    table_x: HashMap<u32, f32>,
    /// Where each wide table row's scroll area was last frame, to tell a row the user
    /// scrolled from one that follows its table.
    row_x: HashMap<usize, f32>,
    /// The last click was in the preview: it has the keys (with the pointer over it).
    focused: bool,
    /// The pointer was over the preview, or it had the focus, last frame.
    has_keys: bool,
    /// The block at the top of the view and how far above the view's top it starts.
    anchor: Option<(usize, f32)>,
    /// A block to bring to the top on the next frame.
    jump: Option<usize>,
    /// An anchor (`#section`) to go to once the document is read.
    pending_anchor: Option<String>,
    offset: f32,
    view_height: f32,
    /// The blocks drawn last frame.
    pub shown: std::ops::Range<usize>,
}

impl PreviewState {
    /// Shows the heading `anchor` leads to, now or when the document arrives.
    pub fn go_to_anchor(&mut self, anchor: Option<String>) {
        self.pending_anchor = anchor;
        if self.pending_anchor.is_none() {
            self.jump = Some(0);
        }
    }

    /// Forgets the document: the next one starts at its top (or at its pending anchor).
    pub fn reset(&mut self) {
        let pending = self.pending_anchor.take();
        *self = PreviewState::default();
        self.pending_anchor = pending;
    }

    /// The block at the top of the view, for tests and for coming back to the same place.
    pub fn top_block(&self) -> Option<usize> {
        self.anchor.map(|(block, _)| block)
    }

    /// How far down the document is scrolled, in points.
    pub fn scroll_offset(&self) -> f32 {
        self.offset
    }

    /// Whether the scrolling keys are the preview's: the pointer was over it last frame, or
    /// the last click was in it. The app's own arrow keys leave them to it then.
    pub fn has_keys(&self) -> bool {
        self.has_keys
    }

    /// Roughly how much memory the laid-out blocks hold.
    pub fn heap_bytes(&self) -> usize {
        self.heights.capacity() * 9 + self.tops.capacity() * 4 + self.layouts.len() * 512
    }

    fn adopt(&mut self, doc: &Arc<Doc>) {
        if self.doc.upgrade().is_some_and(|d| Arc::ptr_eq(&d, doc)) {
            return;
        }
        let pending = self.pending_anchor.take();
        let jump = self.jump.take();
        *self = PreviewState {
            doc: Arc::downgrade(doc),
            pending_anchor: pending,
            jump,
            ..PreviewState::default()
        };
    }
}

/// Text sizes the estimates use, measured once a frame.
struct Metrics {
    row_h: f32,
    char_w: f32,
    code_row_h: f32,
}

impl Metrics {
    fn new(ui: &Ui) -> Self {
        let painter = ui.painter();
        let body = painter.layout_no_wrap(
            "The quick brown fox jumps over the lazy dog".to_string(),
            FontId::proportional(body_size()),
            Color32::WHITE,
        );
        Metrics {
            row_h: (body_size() * LINE_HEIGHT).round(),
            char_w: body.size().x / 43.0,
            code_row_h: (code_size() * CODE_LINE_HEIGHT).round(),
        }
    }
}

/// The space above a block, as CSS's margins between GitHub's blocks collapse: the larger of
/// the one below the block above and the one above this one.
fn margin_above(block: &Block, previous: Option<&Block>) -> f32 {
    let Some(previous) = previous else {
        // The first block starts 1em down.
        return em(BLOCK_GAP).round();
    };
    let after_item = matches!(previous.kind, Kind::Item { .. });
    let gap = match &block.kind {
        Kind::Heading { .. } => HEADING_GAP,
        // The next item of the list, or a nested list's first under its item's text; a list of
        // its own after another is a block away.
        Kind::Item { .. } if block.tight || (after_item && block.indent > previous.indent) => {
            ITEM_GAP
        }
        Kind::Item { .. } if block.indent == 1 => BLOCK_GAP,
        Kind::TableRow { table, .. } => match &previous.kind {
            Kind::TableRow { table: other, .. } if other == table => 0.0,
            _ => BLOCK_GAP,
        },
        _ if block.indent > 0 && block.tight => ITEM_GAP,
        // The code or the next paragraph of a list item, under its text: half a gap, as a
        // tight item's blocks are in GitHub's.
        _ if block.indent > 0 && after_item => BLOCK_GAP / 2.0,
        Kind::Rule => RULE_GAP,
        _ => BLOCK_GAP,
    };
    let gap = if matches!(previous.kind, Kind::Rule) {
        gap.max(RULE_GAP)
    } else {
        gap
    };
    em(gap).round()
}

/// Where a block's content starts, from the text column's left.
fn block_left(block: &Block) -> f32 {
    (block.indent as f32 * em(LIST_INDENT) + block.quote as f32 * em(QUOTE_INDENT)).round()
}

fn lines_for(chars: usize, hard_lines: usize, width: f32, char_w: f32) -> f32 {
    let per_line = (width / char_w.max(1.0)).max(8.0);
    ((chars as f32 / per_line).ceil()).max(hard_lines.max(1) as f32)
}

fn inline_estimate(text: &Inline, width: f32, m: &Metrics, size_factor: f32) -> f32 {
    let chars = text.text.len();
    let hard = text.text.bytes().filter(|b| *b == b'\n').count() + 1;
    lines_for(chars, hard, width, m.char_w * size_factor) * m.row_h * size_factor
}

/// A block's height before it is laid out: close enough that the slide bar doesn't jump much.
fn estimate(block: &Block, previous: Option<&Block>, width: f32, m: &Metrics) -> f32 {
    let avail = (width - block_left(block)).max(40.0);
    let content = match &block.kind {
        Kind::Heading { level, text, .. } => {
            let factor = heading_size(*level) / body_size();
            let lines = inline_estimate(text, avail, m, factor) / (m.row_h * factor).max(1.0);
            lines * heading_size(*level) * HEADING_LINE_HEIGHT + heading_rule_room(*level)
        }
        Kind::Paragraph(text) | Kind::Item { text, .. } => inline_estimate(text, avail, m, 1.0),
        Kind::Code { text, .. } => {
            text.lines().count().max(1) as f32 * m.code_row_h + 2.0 * code_pad()
        }
        Kind::Html(text) => text.lines().count().max(1) as f32 * m.code_row_h,
        Kind::TableRow { cells, .. } => {
            let cell_w =
                (avail / cells.len().max(1) as f32).max(column_width(READABLE_COLUMN_CHARS, m));
            cells
                .iter()
                .map(|cell| inline_estimate(cell, (cell_w - 2.0 * cell_pad().x).max(20.0), m, 1.0))
                .fold(m.row_h, f32::max)
                + 2.0 * cell_pad().y
        }
        Kind::Rule => rule_height(),
        Kind::Image { width, height, .. } => image_size(None, *width, *height, avail, m.row_h).y,
    };
    margin_above(block, previous) + content
}

/// A rule's thickness.
fn rule_height() -> f32 {
    em(RULE_HEIGHT).round().max(2.0)
}

/// A text's rows `line_height` times its `size` apart, the extra split above and below its
/// letters as CSS does: every run of a text gets the same, so a run in code or in small
/// letters doesn't move its row.
fn spaced(mut fmt: TextFormat, size: f32, line_height: f32) -> TextFormat {
    fmt.line_height = Some((size * line_height).round());
    fmt
}

/// The text format of a run in a text `size` big, its rows `line_height` times that apart.
fn format(style: Style, size: f32, line_height: f32, base: Color32) -> TextFormat {
    let mut fmt = spaced(
        TextFormat::simple(FontId::proportional(size), base),
        size,
        line_height,
    );
    if style.has(Style::CODE) || style.has(Style::HTML) {
        // GitHub's inline code: 85 % of the text.
        fmt.font_id = FontId::monospace(size * 0.85);
        fmt.background = bg_tertiary();
    }
    if style.has(Style::BOLD) {
        fmt.color = text_bright();
        // No bold face in the interface's font: a stronger colour and a hair of extra spacing.
        fmt.extra_letter_spacing = 0.2;
    }
    if style.has(Style::ITALIC) {
        fmt.italics = true;
    }
    if style.has(Style::HTML) {
        fmt.color = text_muted();
    }
    if style.has(Style::LINK) {
        fmt.color = link_color();
    }
    if style.has(Style::IMAGE) {
        fmt.color = text_muted();
        fmt.italics = true;
        fmt.background = bg_tertiary();
    }
    if style.has(Style::SMALL) {
        fmt.font_id.size *= 0.75;
        fmt.valign = Align::TOP;
        // Its own height, at the top of the row: raised, as `<sup>` is.
        fmt.line_height = None;
    }
    if style.has(Style::STRIKE) {
        fmt.strikethrough = Stroke::new(1.0, fmt.color);
    }
    fmt
}

/// The most text one block shows, in bytes: egui lays a block out whole on the frame that shows
/// it, and a paragraph of 2 MB took 0.8 s and 340 MB there (review 2026-11-18, M20). The rest
/// is said, and shown by the file's source.
const MAX_BLOCK_BYTES: usize = 64 << 10;

/// `text` up to [`MAX_BLOCK_BYTES`] in all with `used` already laid out, cut at a character.
fn within_block(text: &str, used: usize) -> &str {
    let room = MAX_BLOCK_BYTES.saturating_sub(used);
    if text.len() <= room {
        return text;
    }
    let mut end = room;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// What ends a block cut at [`MAX_BLOCK_BYTES`]: how much is left out, and where it is.
fn cut_note(left_out: usize, size: f32, line_height: f32) -> (String, TextFormat) {
    (
        format!(
            " … ({} KB more: the source, with the preview off, shows it all)",
            left_out.div_ceil(1024)
        ),
        spaced(
            TextFormat::simple(FontId::proportional(size), warning()),
            size,
            line_height,
        ),
    )
}

fn inline_job(text: &Inline, size: f32, line_height: f32, base: Color32, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap;
    for (range, style) in text.styled() {
        let part = &text.text[range.clone()];
        let shown = within_block(part, job.text.len());
        job.append(shown, 0.0, format(style, size, line_height, base));
        if shown.len() < part.len() {
            let (note, format) = cut_note(
                text.text.len() - (range.start + shown.len()),
                size,
                line_height,
            );
            job.append(&note, 0.0, format);
            break;
        }
    }
    if job.text.is_empty() {
        job.append(" ", 0.0, format(Style::default(), size, line_height, base));
    }
    job
}

fn code_job(text: &str, tokens: &[crate::syntax::LineTokens]) -> LayoutJob {
    let font = FontId::monospace(code_size());
    let plain = spaced(
        TextFormat::simple(font.clone(), text_primary()),
        code_size(),
        CODE_LINE_HEIGHT,
    );
    let mut job = LayoutJob::default();
    let text = text.strip_suffix('\n').unwrap_or(text);
    let mut offset = 0;
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            job.append("\n", 0.0, plain.clone());
        }
        let start = offset;
        offset += line.len() + 1;
        if job.text.len() + line.len() > MAX_BLOCK_BYTES {
            let shown = within_block(line, job.text.len());
            job.append(shown, 0.0, plain.clone());
            let (note, format) = cut_note(
                text.len().saturating_sub(start + shown.len()),
                code_size(),
                CODE_LINE_HEIGHT,
            );
            job.append(&note, 0.0, format);
            break;
        }
        let line = line.strip_suffix('\r').unwrap_or(line);
        match tokens.get(index) {
            Some(line_tokens) if !line_tokens.is_empty() => {
                let part =
                    crate::syntax::line_job(line, line_tokens, font.clone(), text_primary(), 1.0);
                for section in &part.sections {
                    job.append(
                        &part.text[section.byte_range.start.0..section.byte_range.end.0],
                        0.0,
                        spaced(section.format.clone(), code_size(), CODE_LINE_HEIGHT),
                    );
                }
            }
            _ => job.append(line, 0.0, plain.clone()),
        }
    }
    job.wrap.max_width = f32::INFINITY;
    job
}

fn marker_text(marker: &Marker) -> String {
    match marker {
        Marker::Bullet(depth) => match depth % 3 {
            0 => "•",
            1 => "◦",
            _ => "▪",
        }
        .to_string(),
        Marker::Number(n) => format!("{n}."),
        Marker::Task(_) => String::new(),
        Marker::Footnote(label) => format!("[{label}]"),
    }
}

/// A column as wide as `chars` characters of text.
fn column_width(chars: f32, m: &Metrics) -> f32 {
    (chars * m.char_w * 1.3 + 2.0 * cell_pad().x + 6.0)
        .max(36.0)
        .round()
}

/// The narrowest a column is squeezed to, in characters: a dozen keeps a word a word. Before,
/// 24 columns in 900 points were 38 points each, a few letters a line (review 2026-11-18, M16).
const READABLE_COLUMN_CHARS: f32 = 12.0;

/// The widths of a table's columns at `width`: each its text's natural width, shrunk in
/// proportion when they don't fit, but not below a readable width; a table still wider than
/// `width` scrolls sideways.
fn column_widths(table: &Table, width: f32, m: &Metrics) -> Vec<f32> {
    let natural: Vec<f32> = table
        .chars
        .iter()
        .map(|chars| column_width(*chars as f32, m))
        .collect();
    let total: f32 = natural.iter().sum();
    if total <= width || total <= 0.0 {
        return natural;
    }
    // A column that would shrink below its floor keeps the floor, and the others share what is
    // left: shrinking all in proportion and then raising the narrow ones made the table wider
    // than the column, and it scrolled for a few points.
    let floors: Vec<f32> = natural
        .iter()
        .map(|w| w.min(column_width(READABLE_COLUMN_CHARS, m)))
        .collect();
    let mut floored = vec![false; natural.len()];
    loop {
        let fixed: f32 = floors
            .iter()
            .zip(&floored)
            .filter(|(_, f)| **f)
            .map(|(w, _)| w)
            .sum();
        let free: f32 = natural
            .iter()
            .zip(&floored)
            .filter(|(_, f)| !**f)
            .map(|(w, _)| w)
            .sum();
        let ratio = if free > 0.0 {
            ((width - fixed) / free).max(0.0)
        } else {
            0.0
        };
        let mut changed = false;
        for (i, w) in natural.iter().enumerate() {
            if !floored[i] && w * ratio < floors[i] {
                floored[i] = true;
                changed = true;
            }
        }
        if !changed {
            return natural
                .iter()
                .zip(floors.iter().zip(&floored))
                .map(|(w, (floor, f))| if *f { *floor } else { (w * ratio).floor() })
                .collect();
        }
    }
}

fn lay_out(
    ui: &Ui,
    doc: &Doc,
    index: usize,
    width: f32,
    m: &Metrics,
    columns: &mut HashMap<(u32, u32), Vec<f32>>,
    images: &ImageCache,
    mermaid: &mut super::mermaid::MermaidCache,
    diagrams: bool,
    source: &Source,
    key: LayoutKey,
) -> Layout {
    let block = &doc.blocks[index];
    let previous = index.checked_sub(1).map(|i| &doc.blocks[i]);
    let margin = margin_above(block, previous);
    let left = block_left(block);
    let avail = (width - left).max(40.0);
    let painter = ui.painter();
    let text_color = text_primary();
    // A quote's text a step quieter than the text around it, as GitHub's; an alert's as the
    // text, as GitHub's.
    let quiet = block.quote > 0 && block.alert.is_none();
    let (laid, content_h) = match &block.kind {
        Kind::Heading { level, text, .. } => {
            let color = if *level == 6 {
                text_muted()
            } else {
                text_bright()
            };
            let (galley, backgrounds) = layout_text(
                painter,
                inline_job(
                    text,
                    heading_size(*level),
                    HEADING_LINE_HEIGHT,
                    color,
                    avail,
                ),
            );
            let h = galley.size().y + heading_rule_room(*level);
            (
                Laid::Text {
                    at: vec2(centered(block, left, avail, galley.size().x), 0.0),
                    galley,
                    marker: None,
                    backgrounds,
                },
                h,
            )
        }
        Kind::Paragraph(text) => {
            let color = if block.alert.is_some() && block.quote > 0 && is_alert_title(doc, index) {
                alert_color(block.alert)
            } else if quiet {
                text_secondary()
            } else {
                text_color
            };
            let (galley, backgrounds) = layout_text(
                painter,
                inline_job(text, body_size(), LINE_HEIGHT, color, avail),
            );
            let h = galley.size().y;
            (
                Laid::Text {
                    at: vec2(centered(block, left, avail, galley.size().x), 0.0),
                    galley,
                    marker: None,
                    backgrounds,
                },
                h,
            )
        }
        Kind::Item { marker, text } => {
            // The marker on the first row of its text, spaced as it is.
            let marker = (!matches!(marker, Marker::Task(_))).then(|| {
                let mut job = LayoutJob::default();
                job.append(
                    &marker_text(marker),
                    0.0,
                    format(Style::default(), body_size(), LINE_HEIGHT, text_muted()),
                );
                job.wrap.max_width = f32::INFINITY;
                painter.layout_job(job)
            });
            let task_room = if matches!(block_marker(block), Some(Marker::Task(_))) {
                (body_size() + 6.0).round()
            } else {
                0.0
            };
            let color = if quiet { text_secondary() } else { text_color };
            let (galley, backgrounds) = layout_text(
                painter,
                inline_job(text, body_size(), LINE_HEIGHT, color, avail - task_room),
            );
            let h = galley.size().y;
            (
                Laid::Text {
                    galley,
                    at: vec2(left + task_room, 0.0),
                    marker,
                    backgrounds,
                },
                h,
            )
        }
        Kind::Code { text, tokens, lang } => {
            let mut note = None;
            if super::mermaid::is_mermaid(lang) && diagrams {
                match mermaid.request(ui.ctx(), text) {
                    super::mermaid::DiagramState::Ready { size, .. } => {
                        let fit = (avail - 8.0).max(40.0) / size.x;
                        let size = size * fit.min(1.0);
                        return Layout {
                            key,
                            laid: Laid::Diagram { size },
                            height: margin + size.y + 8.0,
                        };
                    }
                    super::mermaid::DiagramState::Failed(reason) => {
                        note = Some(painter.layout_job(LayoutJob::simple(
                            format!("Diagram not drawn: {reason}"),
                            FontId::proportional(body_size() * 0.85),
                            warning(),
                            avail,
                        )));
                    }
                    super::mermaid::DiagramState::Drawing => {}
                }
            }
            let galley = if super::mermaid::is_mermaid(lang) {
                painter.layout_job(code_job(text, &[]))
            } else {
                painter.layout_job(code_job(text, tokens))
            };
            let box_h = galley.size().y + 2.0 * code_pad();
            let note_h = note.as_ref().map_or(0.0, |n| n.size().y + 4.0);
            (
                Laid::Code {
                    galley,
                    box_h,
                    note,
                },
                box_h + note_h,
            )
        }
        Kind::Html(text) => {
            let mut job = LayoutJob::default();
            job.wrap.max_width = avail;
            job.append(
                within_block(text, 0),
                0.0,
                spaced(
                    TextFormat::simple(FontId::monospace(code_size()), text_muted()),
                    code_size(),
                    CODE_LINE_HEIGHT,
                ),
            );
            if job.text.len() < text.len() {
                let (note, format) =
                    cut_note(text.len() - job.text.len(), code_size(), CODE_LINE_HEIGHT);
                job.append(&note, 0.0, format);
            }
            job.wrap.break_anywhere = true;
            let galley = painter.layout_job(job);
            let h = galley.size().y;
            (
                Laid::Text {
                    galley,
                    at: vec2(left, 0.0),
                    marker: None,
                    backgrounds: Vec::new(),
                },
                h,
            )
        }
        Kind::TableRow {
            table,
            header,
            cells,
            ..
        } => {
            // One width per table: resizing the window added an entry per pixel.
            columns.retain(|(t, w), _| *t != *table || *w == avail as u32);
            let widths = columns
                .entry((*table, avail as u32))
                .or_insert_with(|| {
                    doc.tables
                        .get(*table as usize)
                        .map(|t| column_widths(t, avail, m))
                        .unwrap_or_default()
                })
                .clone();
            let mut x = left;
            let mut laid_cells = Vec::with_capacity(cells.len());
            let mut height: f32 = 0.0;
            for (column, cell) in cells.iter().enumerate() {
                let w = widths.get(column).copied().unwrap_or(80.0);
                let color = if *header { text_bright() } else { text_color };
                let job = inline_job(
                    cell,
                    body_size(),
                    LINE_HEIGHT,
                    color,
                    (w - 2.0 * cell_pad().x).max(10.0),
                );
                let (galley, backgrounds) = layout_text(painter, job);
                height = height.max(galley.size().y);
                laid_cells.push(Cell {
                    galley,
                    x,
                    w,
                    backgrounds,
                });
                x += w;
            }
            let height = height + 2.0 * cell_pad().y;
            (
                Laid::Row {
                    cells: laid_cells,
                    height,
                },
                height,
            )
        }
        Kind::Rule => (Laid::Rule, rule_height()),
        Kind::Image {
            url, width, height, ..
        } => {
            let own = match images.state(source, url) {
                Some(ImageState::Ready { size, .. }) => Some(*size),
                _ => None,
            };
            let size = image_size(own, *width, *height, avail, m.row_h);
            (Laid::Image { size }, size.y)
        }
    };
    Layout {
        key,
        laid,
        height: margin + content_h,
    }
}

/// A table row laid out, to paint at a place: in the text column, or in its scroll area when
/// the table is wider.
struct Row<'a> {
    cells: &'a [Cell],
    texts: &'a [Inline],
    height: f32,
    header: bool,
    /// Shaded, every second body row.
    stripe: bool,
    align: Option<&'a [pulldown_cmark::Alignment]>,
}

impl Row<'_> {
    /// Paints the row with its left edge at `at.x` and its top at `at.y`; the cells out of
    /// view cost nothing. Returns what a click on a link asked.
    fn paint(&self, ui: &mut Ui, at: Pos2, source: &Source) -> Option<PreviewAction> {
        let mut action = None;
        let first_x = self.cells.first().map_or(0.0, |cell| cell.x);
        if self.header || self.stripe {
            let row_w: f32 = self.cells.iter().map(|cell| cell.w).sum();
            let row_rect = Rect::from_min_size(at, vec2(row_w, self.height));
            let fill = if self.header {
                bg_tertiary()
            } else {
                // GitHub's shaded rows: a hint of the header's colour.
                bg_tertiary().gamma_multiply(0.6)
            };
            ui.painter().rect_filled(row_rect, CornerRadius::ZERO, fill);
        }
        for (column, cell) in self.cells.iter().enumerate() {
            let (galley, w) = (&cell.galley, cell.w);
            let cell_rect =
                Rect::from_min_size(pos2(at.x + cell.x - first_x, at.y), vec2(w, self.height));
            // Cells out of view cost nothing: 3 000 columns made each frame 0.5 s
            // (review 2026-11-18, B10).
            if !ui.clip_rect().intersects(cell_rect) {
                continue;
            }
            ui.painter().rect_stroke(
                cell_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0, border()),
                egui::StrokeKind::Inside,
            );
            let pad = cell_pad();
            let inner_w = w - 2.0 * pad.x;
            let room = (inner_w - galley.size().x).max(0.0);
            let x_in = cell_rect.left()
                + pad.x
                + match self.align.and_then(|align| align.get(column)) {
                    Some(pulldown_cmark::Alignment::Center) => room / 2.0,
                    Some(pulldown_cmark::Alignment::Right) => room,
                    _ => 0.0,
                };
            let pos = pos2(x_in, at.y + pad.y);
            paint_backgrounds(ui, galley, pos, &cell.backgrounds);
            if let Some(found) = text_label(ui, galley, pos, self.texts.get(column), source) {
                action = Some(found);
            }
        }
        action
    }
}

fn block_marker(block: &Block) -> Option<&Marker> {
    match &block.kind {
        Kind::Item { marker, .. } => Some(marker),
        _ => None,
    }
}

/// Whether the paragraph at `index` is the title line of an alert (`> [!NOTE]`).
fn is_alert_title(doc: &Doc, index: usize) -> bool {
    let block = &doc.blocks[index];
    let Some(alert) = block.alert else {
        return false;
    };
    let Kind::Paragraph(text) = &block.kind else {
        return false;
    };
    text.text == alert.title()
        && index
            .checked_sub(1)
            .and_then(|i| doc.blocks.get(i))
            .is_none_or(|prev| prev.quote < block.quote || prev.alert != block.alert)
}

fn alert_color(alert: Option<Alert>) -> Color32 {
    match alert {
        Some(Alert::Note) => info(),
        Some(Alert::Tip) => success(),
        Some(Alert::Important) => purple(),
        Some(Alert::Warning) => warning(),
        Some(Alert::Caution) => danger(),
        None => border(),
    }
}

/// Draws `doc` filling `ui`, with only the blocks in view laid out. Returns what a click asked.
pub fn show(
    ui: &mut Ui,
    doc: &Arc<Doc>,
    state: &mut PreviewState,
    images: &mut ImageCache,
    mermaid: &mut super::mermaid::MermaidCache,
    diagrams: bool,
    source: &Source,
) -> Option<PreviewAction> {
    state.adopt(doc);
    let mut action = None;
    let rect = ui.available_rect_before_wrap();
    let m = Metrics::new(ui);
    let side_pad = 24.0 * ui_font_scale();
    let width = (rect.width() - 2.0 * side_pad - 12.0)
        .clamp(80.0, MAX_COLUMN_WIDTH * ui_font_scale())
        .round();
    let scale_key = (ui_font_scale() * 100.0) as u32;
    let pixels_per_point = ui.ctx().pixels_per_point().to_bits();
    let theme = theme_generation();

    // A kept layout points into the font atlas: egui empties it when it fills up (the only
    // time its fill goes down), and nothing laid out before can be drawn then.
    let atlas_fill = ui.fonts(|f| f.font_atlas_fill_ratio());
    if atlas_fill < state.atlas_fill {
        state.layouts.clear();
    }

    // Estimates for every block, again only when the width, the text size or the zoom change.
    let estimate_key = (width as u32 / 16, scale_key, pixels_per_point);
    let count = doc.blocks.len();
    if state.heights.len() != count || state.estimated_for != estimate_key {
        state.columns.clear();
        state.heights = (0..count)
            .map(|i| {
                estimate(
                    &doc.blocks[i],
                    i.checked_sub(1).map(|p| &doc.blocks[p]),
                    width,
                    &m,
                )
            })
            .collect();
        state.measured = vec![false; count];
        state.estimated_for = estimate_key;
        state.tops_dirty = true;
    }
    let layout_key = |ready: u8| LayoutKey {
        width: width as u32,
        scale: scale_key,
        ready,
        theme,
        pixels_per_point,
    };

    // The heading an anchor leads to, once the document is here.
    if let Some(anchor) = state.pending_anchor.take() {
        match doc.anchor(&anchor) {
            Some(block) => state.jump = Some(block),
            None => {
                state.jump = Some(0);
                action = Some(PreviewAction::Open(LinkTarget::Refused(format!(
                    "No heading #{anchor} in this document"
                ))));
            }
        }
    }

    // The keys that scroll: the preview's when the pointer is over it or it was clicked last,
    // and no field or menu wants them (review 2026-11-18, M17).
    let view_h = rect.height();
    if let Some(pressed) = ui.input(|i| {
        i.pointer
            .any_pressed()
            .then(|| i.pointer.interact_pos())
            .flatten()
    }) {
        state.focused = rect.contains(pressed) && ui.rect_contains_pointer(rect);
    }
    state.has_keys = state.focused || ui.rect_contains_pointer(rect);
    if state.has_keys
        && !ui.ctx().egui_wants_keyboard_input()
        && !egui::Popup::is_any_open(ui.ctx())
        && let Some(target) = scroll_keys(ui, state.offset, view_h, m.row_h * 2.0)
    {
        if state.tops_dirty {
            recompute_tops(state);
        }
        let total = state.tops.last().copied().unwrap_or(0.0) + 24.0 * ui_font_scale();
        let target = target.clamp(0.0, (total - view_h).max(0.0));
        state.jump = None;
        state.anchor = anchor_at(&state.tops, target);
    }

    // Lay out what will be on screen first, so it is placed with real heights.
    for _ in 0..2 {
        if state.tops_dirty {
            recompute_tops(state);
        }
        let top = match (state.jump, state.anchor) {
            (Some(block), _) => state.tops.get(block).copied().unwrap_or(0.0),
            (None, Some((block, below))) => state.tops.get(block).copied().unwrap_or(0.0) - below,
            (None, None) => state.offset,
        };
        let range = blocks_in(&state.tops, top - 200.0, top + view_h + 200.0);
        let mut changed = false;
        for index in range {
            let ready = block_ready(
                ui.ctx(),
                &doc.blocks[index],
                images,
                mermaid,
                diagrams,
                source,
            );
            let fresh = state
                .layouts
                .get(&index)
                .is_some_and(|l| l.key == layout_key(ready));
            if !fresh {
                let layout = lay_out(
                    ui,
                    doc,
                    index,
                    width,
                    &m,
                    &mut state.columns,
                    images,
                    mermaid,
                    diagrams,
                    source,
                    layout_key(ready),
                );
                if (state.heights[index] - layout.height).abs() > 0.1 || !state.measured[index] {
                    state.heights[index] = layout.height;
                    state.measured[index] = true;
                    changed = true;
                }
                state.layouts.insert(index, layout);
            }
        }
        if !changed {
            break;
        }
        state.tops_dirty = true;
    }
    if state.tops_dirty {
        recompute_tops(state);
    }
    let total = state.tops.last().copied().unwrap_or(0.0) + 24.0 * ui_font_scale();
    let max_offset = (total - view_h).max(0.0);
    let forced = if let Some(block) = state.jump.take() {
        Some(
            state
                .tops
                .get(block)
                .copied()
                .unwrap_or(0.0)
                .min(max_offset),
        )
    } else if let Some((block, below)) = state.anchor {
        let want = (state.tops.get(block).copied().unwrap_or(0.0) - below).clamp(0.0, max_offset);
        ((want - state.offset).abs() > 0.5).then_some(want)
    } else {
        None
    };

    let mut area = egui::ScrollArea::vertical()
        .id_salt("markdown_preview")
        .auto_shrink([false, false]);
    if let Some(offset) = forced {
        area = area.vertical_scroll_offset(offset);
    }
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    inner.spacing_mut().scroll.kinetic.rubber_band = false;
    let mut shown = 0..0;
    let output = area.show_viewport(&mut inner, |ui, viewport| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let origin = ui.min_rect().min;
        let content_left = origin.x
            + ((rect.width() - width) / 2.0)
                .max(side_pad)
                .min(rect.width())
                .round();
        ui.set_min_size(vec2(rect.width() - 12.0, total));
        let range = blocks_in(&state.tops, viewport.top(), viewport.bottom());
        shown = range.clone();
        let preview_id = ui.scope_id();
        // The document, so that its blocks' state (a code block's scroll, a selection) is never
        // another document's block at the same place.
        let document = std::sync::Weak::as_ptr(&state.doc) as usize;
        for index in range {
            // Each block's widgets under an id of their own: egui gives a label the frame's
            // next number, so when the first block in view changed, a selection in a paragraph
            // went to the one now at that number, and Ctrl+C copied its text (review
            // 2026-11-18, M14).
            let mut block_ui = ui.new_child(
                egui::UiBuilder::new()
                    .scope_id(preview_id.with(("markdown-block", document, index)))
                    .max_rect(ui.max_rect()),
            );
            let ui = &mut block_ui;
            let top = origin.y + state.tops[index];
            let block = &doc.blocks[index];
            let previous = index.checked_sub(1).map(|i| &doc.blocks[i]);
            let block_top = top + margin_above(block, previous);
            let height = state.heights[index];
            let Some(layout) = state.layouts.get(&index) else {
                continue;
            };
            // Quote bars, beside everything inside the quote.
            if block.quote > 0 {
                let indent_left = content_left + (block.indent as f32 * em(LIST_INDENT)).round();
                let bar_w = em(QUOTE_BAR).round().max(3.0);
                for level in 0..block.quote {
                    let x = indent_left + (level as f32 * em(QUOTE_INDENT)).round();
                    let next_same = doc.blocks.get(index + 1).is_some_and(|n| n.quote > level);
                    let bar_top = if previous.is_some_and(|p| p.quote > level) {
                        top
                    } else {
                        block_top
                    };
                    let bar_bottom = top + height + if next_same { 0.0 } else { 2.0 };
                    let color = if level + 1 == block.quote {
                        alert_color(block.alert)
                    } else {
                        border()
                    };
                    ui.painter().rect_filled(
                        Rect::from_min_max(pos2(x, bar_top), pos2(x + bar_w, bar_bottom)),
                        CornerRadius::ZERO,
                        color,
                    );
                }
            }
            let left = content_left + block_left(block);
            match &layout.laid {
                Laid::Text {
                    galley,
                    at,
                    marker,
                    backgrounds,
                } => {
                    let pos = pos2(content_left + at.x, block_top + at.y);
                    if let Some(marker) = marker {
                        let marker_pos = pos2(left - marker.size().x - 6.0, block_top);
                        ui.painter()
                            .galley(marker_pos, marker.clone(), text_muted());
                    }
                    if let Some(Marker::Task(done)) = block_marker(block) {
                        paint_task_box(ui, pos2(left, block_top), *done, &m);
                    }
                    if let Kind::Heading { level, .. } = &block.kind
                        && *level <= 2
                    {
                        let y = block_top + galley.size().y + heading_rule_room(*level) - 0.5;
                        ui.painter().hline(
                            content_left..=content_left + width,
                            y,
                            Stroke::new(1.0, border()),
                        );
                    }
                    paint_backgrounds(ui, galley, pos, backgrounds);
                    if let Some(found) = text_label(ui, galley, pos, inline_of(block), source) {
                        action = Some(found);
                    }
                }
                Laid::Code {
                    galley,
                    box_h,
                    note,
                } => {
                    let box_rect = Rect::from_min_size(
                        pos2(left, block_top),
                        vec2(width - block_left(block), *box_h),
                    );
                    if let Some(found) = code_box(ui, index, galley, box_rect, block) {
                        action = Some(found);
                    }
                    if let Some(note) = note {
                        ui.painter().galley(
                            pos2(left, box_rect.bottom() + 4.0),
                            note.clone(),
                            warning(),
                        );
                    }
                }
                Laid::Diagram { size } => {
                    let rect = Rect::from_min_size(pos2(left + 4.0, block_top + 4.0), *size);
                    if let Kind::Code { text, .. } = &block.kind
                        && let super::mermaid::DiagramState::Ready { texture, .. } =
                            mermaid.request(ui.ctx(), text)
                    {
                        let texture = texture.clone();
                        if let Some(found) = super::mermaid::paint(ui, &texture, rect, text) {
                            action = Some(found);
                        }
                    }
                }
                Laid::Row {
                    cells,
                    height: row_h,
                } => {
                    let Kind::TableRow {
                        table,
                        header,
                        stripe,
                        cells: texts,
                    } = &block.kind
                    else {
                        continue;
                    };
                    let row_w: f32 = cells.iter().map(|cell| cell.w).sum();
                    let avail = width - block_left(block);
                    let row = Row {
                        cells,
                        texts,
                        height: *row_h,
                        header: *header,
                        stripe: *stripe,
                        align: doc.tables.get(*table as usize).map(|t| &t.align[..]),
                    };
                    if row_w <= avail + 0.5 {
                        if let Some(found) = row.paint(ui, pos2(left, block_top), source) {
                            action = Some(found);
                        }
                        continue;
                    }
                    // Wider than the column: the row scrolls sideways, as a code block does, and
                    // its table's other rows with it. The last row shows the bar (review
                    // 2026-11-18, M16: the last columns could not be reached).
                    let last_row = !doc.blocks.get(index + 1).is_some_and(
                        |next| matches!(&next.kind, Kind::TableRow { table: t, .. } if t == table),
                    );
                    let shared = state.table_x.get(table).copied().unwrap_or(0.0);
                    let mut area = egui::ScrollArea::horizontal()
                        .id_salt(("markdown_table_row", index))
                        .auto_shrink([false, true])
                        .scroll_bar_visibility(if last_row {
                            egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                        } else {
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
                        });
                    if state
                        .row_x
                        .get(&index)
                        .is_none_or(|x| (x - shared).abs() > 0.5)
                    {
                        area = area.horizontal_scroll_offset(shared);
                    }
                    let row_rect = Rect::from_min_size(pos2(left, block_top), vec2(avail, *row_h));
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row_rect));
                    let output = area.show(&mut child, |ui| {
                        let origin = ui.min_rect().min;
                        let found = row.paint(ui, origin, source);
                        ui.expand_to_include_rect(Rect::from_min_size(origin, vec2(row_w, *row_h)));
                        found
                    });
                    if let Some(found) = output.inner {
                        action = Some(found);
                    }
                    let x = output.state.clamped_offset().x;
                    if (x - shared).abs() > 0.5 {
                        state.table_x.insert(*table, x);
                    }
                    state.row_x.insert(index, x);
                }
                Laid::Rule => {
                    ui.painter().rect_filled(
                        Rect::from_min_max(
                            pos2(left, block_top),
                            pos2(content_left + width, block_top + rule_height()),
                        ),
                        CornerRadius::ZERO,
                        border(),
                    );
                }
                Laid::Image { size } => {
                    if let Kind::Image { url, alt, link, .. } = &block.kind {
                        let avail = width - block_left(block);
                        let x = content_left + centered(block, block_left(block), avail, size.x);
                        let rect = Rect::from_min_size(pos2(x, block_top), *size);
                        if let Some(found) =
                            image_block(ui, images, source, url, alt, link.as_deref(), rect)
                        {
                            action = Some(found);
                        }
                    }
                }
            }
        }
    });
    // Keep the layouts near the view; drop the rest beyond a bound.
    if state.layouts.len() > KEPT_LAYOUTS {
        let keep = shown.start.saturating_sub(KEPT_LAYOUTS / 2)..shown.end + KEPT_LAYOUTS / 2;
        state.layouts.retain(|index, _| keep.contains(index));
    }
    state
        .row_x
        .retain(|index, _| state.layouts.contains_key(index));
    state.atlas_fill = ui.fonts(|f| f.font_atlas_fill_ratio());
    finish(state, output.state.clamped_offset().y, view_h, shown);
    action
}

/// The state of a block's image or diagram, part of its layout's key: 1 drawn, 2 failed, 0
/// neither (or still being read).
fn block_ready(
    ctx: &egui::Context,
    block: &Block,
    images: &ImageCache,
    mermaid: &mut super::mermaid::MermaidCache,
    diagrams: bool,
    source: &Source,
) -> u8 {
    match &block.kind {
        Kind::Image { url, .. } => match images.state(source, url) {
            Some(ImageState::Ready { .. }) => 1,
            Some(ImageState::Failed(_)) => 2,
            _ => 0,
        },
        Kind::Code { lang, text, .. } if diagrams && super::mermaid::is_mermaid(lang) => {
            match mermaid.request(ctx, text) {
                super::mermaid::DiagramState::Ready { .. } => 1,
                super::mermaid::DiagramState::Failed(_) => 2,
                super::mermaid::DiagramState::Drawing => 0,
            }
        }
        _ => 0,
    }
}

fn inline_of(block: &Block) -> Option<&Inline> {
    match &block.kind {
        Kind::Heading { text, .. } | Kind::Paragraph(text) | Kind::Item { text, .. } => Some(text),
        _ => None,
    }
}

fn recompute_tops(state: &mut PreviewState) {
    state.tops.clear();
    state.tops.reserve(state.heights.len() + 1);
    let mut y = 0.0;
    state.tops.push(0.0);
    for h in &state.heights {
        y += h;
        state.tops.push(y);
    }
    state.tops_dirty = false;
}

fn blocks_in(tops: &[f32], top: f32, bottom: f32) -> std::ops::Range<usize> {
    let count = tops.len().saturating_sub(1);
    let first = tops
        .partition_point(|&t| t <= top)
        .saturating_sub(1)
        .min(count);
    let end = tops.partition_point(|&t| t < bottom).min(count);
    first..end.max(first)
}

fn finish(state: &mut PreviewState, offset: f32, view_height: f32, shown: std::ops::Range<usize>) {
    state.view_height = view_height;
    state.offset = offset;
    state.shown = shown;
    state.anchor = anchor_at(&state.tops, offset);
}

/// The block at `offset` and how far above it that block starts.
fn anchor_at(tops: &[f32], offset: f32) -> Option<(usize, f32)> {
    let count = tops.len().saturating_sub(1);
    (count > 0).then(|| {
        let top = tops
            .partition_point(|&t| t <= offset)
            .saturating_sub(1)
            .min(count - 1);
        (top, tops[top] - offset)
    })
}

/// Where the scrolling keys pressed this frame take the view from `offset`: ↑/↓ a `line`,
/// Page Up/Down a screen less a line, Home/End (or Ctrl+Home/End) the top and the end. The
/// keys are taken, so nothing under the preview moves too. `None` without such a key.
fn scroll_keys(ui: &Ui, offset: f32, view_h: f32, line: f32) -> Option<f32> {
    use egui::{Key, Modifiers};
    let page = (view_h - line).max(line);
    ui.input_mut(|i| {
        let steps = |i: &mut egui::InputState, key| i.count_and_consume_key(Modifiers::NONE, key);
        let lines = steps(i, Key::ArrowDown) as f32 - steps(i, Key::ArrowUp) as f32;
        let pages = steps(i, Key::PageDown) as f32 - steps(i, Key::PageUp) as f32;
        let home = i.consume_key(Modifiers::NONE, Key::Home)
            || i.consume_key(Modifiers::COMMAND, Key::Home);
        let end =
            i.consume_key(Modifiers::NONE, Key::End) || i.consume_key(Modifiers::COMMAND, Key::End);
        if home {
            Some(0.0)
        } else if end {
            Some(f32::MAX)
        } else if lines != 0.0 || pages != 0.0 {
            Some(offset + lines * line + pages * page)
        } else {
            None
        }
    })
}

fn paint_task_box(ui: &Ui, at: Pos2, done: bool, m: &Metrics) {
    let side = (body_size() * 0.9).round();
    let rect = Rect::from_min_size(pos2(at.x, at.y + (m.row_h - side) / 2.0), vec2(side, side));
    let painter = ui.painter();
    if done {
        painter.rect_filled(rect, CornerRadius::same(3), accent());
        let a = pos2(rect.left() + side * 0.22, rect.center().y);
        let b = pos2(rect.left() + side * 0.42, rect.bottom() - side * 0.25);
        let c = pos2(rect.right() - side * 0.2, rect.top() + side * 0.25);
        painter.line_segment([a, b], Stroke::new(1.6, on_accent()));
        painter.line_segment([b, c], Stroke::new(1.6, on_accent()));
    } else {
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.2, text_muted()),
            egui::StrokeKind::Inside,
        );
    }
}

/// A text the user can select and copy, with its links: a hovered link shows where it goes
/// (or why it won't open), a click follows it.
fn text_label(
    ui: &mut Ui,
    galley: &Arc<Galley>,
    pos: Pos2,
    inline: Option<&Inline>,
    source: &Source,
) -> Option<PreviewAction> {
    let rect = Rect::from_min_size(pos, galley.size());
    let response = ui.put(rect, egui::Label::new(galley.clone()).selectable(true));
    let inline = inline?;
    if inline.links.is_empty() && inline.images.is_empty() {
        return None;
    }
    let pointer = response.hover_pos()?;
    let local = pointer - pos;
    // Only over the text itself, not the empty end of a line.
    if !galley
        .rows
        .iter()
        .any(|row| row.rect().contains(pos2(local.x, local.y)))
    {
        return None;
    }
    let cursor = galley.cursor_from_pos(local);
    let byte = char_to_byte(&inline.text, cursor.index.0);
    let link = inline
        .links
        .iter()
        .find(|link| (link.range.start as usize..link.range.end as usize).contains(&byte));
    let image = inline
        .images
        .iter()
        .find(|image| (image.range.start as usize..image.range.end as usize).contains(&byte));
    if let Some(image) = image {
        let tip = format!("Remote image not loaded: {}", image.url);
        if link.is_none() {
            response.clone().on_hover_text(tip);
            return None;
        }
    }
    let link = link?;
    let target = classify(&link.url, source.path);
    ui.ctx().set_cursor_icon(match target {
        LinkTarget::Refused(_) => CursorIcon::NotAllowed,
        _ => CursorIcon::PointingHand,
    });
    underline(
        ui,
        galley,
        pos,
        inline,
        link.range.start as usize..link.range.end as usize,
    );
    let tip = link_tip(&target, &link.url, source);
    let response = response.on_hover_text(tip);
    response.clicked().then_some(PreviewAction::Open(target))
}

/// What a link's tooltip says: where it goes, or why it won't.
pub fn link_tip(target: &LinkTarget, url: &str, source: &Source) -> String {
    match target {
        LinkTarget::Anchor(anchor) => format!("Go to #{anchor}"),
        LinkTarget::File { path, anchor } => {
            let at = source.rev.map_or("in the working tree".to_string(), |rev| {
                format!("at {}", short(rev))
            });
            let anchor = anchor.as_ref().map_or(String::new(), |a| format!("#{a}"));
            format!("Open {path}{anchor} {at}")
        }
        LinkTarget::Web(_) => format!("Open {} in the browser", within_block(url, 0)),
        LinkTarget::Refused(reason) => reason.clone(),
    }
}

fn short(rev: &str) -> &str {
    if rev.len() == 40 && rev.bytes().all(|b| b.is_ascii_hexdigit()) {
        &rev[..7]
    } else {
        rev
    }
}

fn char_to_byte(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(byte, _)| byte)
}

/// Underlines the glyphs of `range` (bytes of the text) in the galley.
fn underline(ui: &Ui, galley: &Galley, pos: Pos2, inline: &Inline, range: std::ops::Range<usize>) {
    let first = inline.text[..range.start.min(inline.text.len())]
        .chars()
        .count();
    let count = inline.text[range.start.min(inline.text.len())..range.end.min(inline.text.len())]
        .chars()
        .count();
    let mut index = 0usize;
    for row in &galley.rows {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        for glyph in &row.glyphs {
            if index >= first && index < first + count {
                min_x = min_x.min(glyph.pos.x);
                max_x = max_x.max(glyph.pos.x + glyph.advance_width);
            }
            index += 1;
        }
        if row.ends_with_newline {
            index += 1;
        }
        if min_x.is_finite() {
            let y = pos.y + row.pos.y + row.size.y - 2.0;
            ui.painter().hline(
                pos.x + min_x..=pos.x + max_x,
                y,
                Stroke::new(1.0, link_color()),
            );
        }
    }
}

/// A code block: its box, the code (scrolled sideways when long) and *Copy* while hovered.
fn code_box(
    ui: &mut Ui,
    index: usize,
    galley: &Arc<Galley>,
    rect: Rect,
    block: &Block,
) -> Option<PreviewAction> {
    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS), diff_code_bg());
    let inner = rect.shrink(code_pad());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    egui::ScrollArea::horizontal()
        .id_salt(("markdown_code", index))
        .auto_shrink([false, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(&mut child, |ui| {
            ui.add(
                egui::Label::new(galley.clone())
                    .selectable(true)
                    .wrap_mode(egui::TextWrapMode::Extend),
            );
        });
    let hovered = ui.rect_contains_pointer(rect);
    if !hovered {
        return None;
    }
    let Kind::Code { text, .. } = &block.kind else {
        return None;
    };
    copy_button(ui, rect.right_top() + vec2(-4.0, 4.0), "Copy the code")
        .clicked()
        .then(|| PreviewAction::Copy(text.clone()))
}

/// The *Copy* of a code block or a diagram, its top right corner at `top_right`: as wide as
/// the button itself needs, its text and the theme's padding. A width of its own (the text and
/// 14 points) was narrower than that, and the label broke in two, "Cop / y" (review
/// 2026-11-18, B19).
pub(super) fn copy_button(ui: &mut Ui, top_right: Pos2, tip: &str) -> egui::Response {
    let size = copy_button_size(ui);
    let rect = Rect::from_min_size(top_right - vec2(size.x, 0.0), size);
    ui.put(
        rect,
        egui::Button::new(egui::RichText::new("Copy").font(font_small()))
            .wrap_mode(egui::TextWrapMode::Extend),
    )
    .on_hover_text(tip)
}

/// The size [`copy_button`] takes.
pub(super) fn copy_button_size(ui: &Ui) -> egui::Vec2 {
    let text = ui
        .painter()
        .layout_no_wrap("Copy".to_string(), font_small(), Color32::WHITE)
        .size();
    let padding = ui.spacing().button_padding;
    vec2(
        (text.x + 2.0 * padding.x).ceil(),
        (text.y + 2.0 * padding.y)
            .max(ui.spacing().interact_size.y)
            .ceil(),
    )
}

/// Where a block `content_w` wide starts, from the column's left: in the middle of the room
/// when HTML centers it. A text of several lines keeps its lines to the left of its box.
fn centered(block: &Block, left: f32, avail: f32, content_w: f32) -> f32 {
    if block.center {
        left + ((avail - content_w) / 2.0).max(0.0)
    } else {
        left
    }
}

/// The size an image is drawn at, as a browser draws an `<img>`: the size its `width` and
/// `height` ask for (one of them keeps its proportions), else its own; never wider than the
/// column, and only as tall as that width makes it, however tall. A box for its alt text while
/// it is read, or when it can't be.
fn image_size(
    own: Option<egui::Vec2>,
    width: Option<Dim>,
    height: Option<Dim>,
    avail: f32,
    row_h: f32,
) -> egui::Vec2 {
    let width = width.map(|w| w.resolve(avail));
    // A height in % of a column that grows with its content means nothing (as in a browser).
    let height = height.and_then(|h| match h {
        Dim::Points(points) => Some(points as f32),
        Dim::Percent(_) => None,
    });
    let own = own.map(super::images::bounded_size);
    let ratio = own
        .filter(|own| own.x >= 1.0 && own.y >= 1.0)
        .map(|own| own.y / own.x);
    let size = match (width, height, ratio) {
        (Some(w), Some(h), _) => vec2(w, h),
        (Some(w), None, Some(ratio)) => vec2(w, w * ratio),
        (None, Some(h), Some(ratio)) => vec2(h / ratio, h),
        (None, None, Some(_)) => own.unwrap_or_default(),
        (Some(w), None, None) => vec2(w, row_h * 2.0),
        (None, Some(h), None) => vec2(avail.min(320.0), h),
        (None, None, None) => vec2(avail.min(320.0), row_h * 2.0),
    };
    // Finite and within a bound, whatever an image declares: a height of 3e38 made the view's
    // positions infinite (review 2026-11-25, M16).
    let size = super::images::bounded_size(size);
    size * (avail / size.x).min(1.0)
}

/// An image of the repository: drawn once read, its alt text until then or if it can't be.
fn image_block(
    ui: &mut Ui,
    images: &mut ImageCache,
    source: &Source,
    url: &str,
    alt: &str,
    link: Option<&str>,
    rect: Rect,
) -> Option<PreviewAction> {
    let response = ui.allocate_rect(
        rect,
        if link.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    match images.request(ui.ctx(), source, url) {
        ImageState::Ready { texture, .. } => {
            ui.painter().image(
                texture.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        ImageState::Loading => {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(RADIUS), bg_tertiary());
            ui.painter().text(
                rect.left_center() + vec2(8.0, 0.0),
                egui::Align2::LEFT_CENTER,
                format!("Loading {alt}…"),
                FontId::proportional(body_size() * 0.9),
                text_muted(),
            );
        }
        ImageState::Failed(reason) => {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(RADIUS),
                Stroke::new(1.0, border()),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.left_center() + vec2(8.0, 0.0),
                egui::Align2::LEFT_CENTER,
                if alt.is_empty() {
                    url.to_string()
                } else {
                    alt.to_string()
                },
                FontId::proportional(body_size() * 0.9),
                text_muted(),
            );
            // An address as long as a block is cut as one (review 2026-11-25, M17).
            let response = response
                .clone()
                .on_hover_text(format!("{}: {reason}", within_block(url, 0)));
            let _ = response;
        }
    }
    let link = link?;
    let target = classify(link, source.path);
    let response = response.on_hover_text(link_tip(&target, link, source));
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.clicked().then_some(PreviewAction::Open(target))
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;

    /// Lays `markdown` out in a column `width` points wide and hands each block's layout over.
    fn laid(markdown: &str, width: f32, check: impl FnOnce(&Doc, Vec<Layout>)) {
        let doc = super::super::parse::parse(markdown);
        let ctx = egui::Context::default();
        let mut check = Some(check);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let m = Metrics::new(ui);
            let mut columns = HashMap::new();
            let images = ImageCache::default();
            let mut mermaid = super::super::mermaid::MermaidCache::default();
            let source = Source {
                root: "",
                rev: None,
                path: "README.md",
            };
            let key = LayoutKey {
                width: width as u32,
                scale: 100,
                ready: 0,
                theme: 0,
                pixels_per_point: 0,
            };
            let layouts = (0..doc.blocks.len())
                .map(|i| {
                    lay_out(
                        ui,
                        &doc,
                        i,
                        width,
                        &m,
                        &mut columns,
                        &images,
                        &mut mermaid,
                        false,
                        &source,
                        key,
                    )
                })
                .collect();
            if let Some(check) = check.take() {
                check(&doc, layouts);
            }
        });
        output.textures_delta.clear();
    }

    fn text_galley(layout: &Layout) -> &Arc<Galley> {
        match &layout.laid {
            Laid::Text { galley, .. } => galley,
            _ => panic!("not a text"),
        }
    }

    /// Matteo, 2026-11-23: the lines of a paragraph were crowded, the font's own row height
    /// (about 1.25 its size). They are 1.6 apart (GitHub's are 1.5).
    #[test]
    fn a_paragraphs_lines_are_spaced_as_githubs() {
        let words = "Words that wrap over several rows of the narrow column. ".repeat(8);
        let markdown = format!("{words}\n\n- {words}\n\n> {words}\n");
        laid(&markdown, 300.0, |_, layouts| {
            let row = (body_size() * LINE_HEIGHT).round();
            for layout in &layouts {
                let galley = text_galley(layout);
                assert!(galley.rows.len() > 3, "the text wraps");
                assert_eq!(
                    galley.size().y,
                    galley.rows.len() as f32 * row,
                    "{} rows {row} points apart",
                    galley.rows.len()
                );
            }
        });
    }

    /// Inline code keeps the rows' spacing, alone on a row too (an item `--force`, a long code
    /// span wrapped over several rows), and its background is the preview's, its letters'
    /// height: epaint's is as tall as the row and touched the rows above and below.
    #[test]
    fn inline_code_keeps_the_rows_height_and_its_background_its_own() {
        let long = "`cargo test --workspace --locked --no-fail-fast --all-targets --release`";
        let markdown = format!("- `--force`\n- some `code` here\n- {long}\n");
        laid(&markdown, 160.0, |_, layouts| {
            let row = (body_size() * LINE_HEIGHT).round();
            for (index, layout) in layouts.iter().enumerate() {
                let galley = text_galley(layout);
                assert_eq!(
                    galley.size().y,
                    galley.rows.len() as f32 * row,
                    "item {index}: every row {row} points"
                );
                assert!(
                    galley
                        .job
                        .sections
                        .iter()
                        .all(|s| s.format.background == Color32::TRANSPARENT),
                    "epaint paints no background"
                );
                let Laid::Text { backgrounds, .. } = &layout.laid else {
                    panic!("a text");
                };
                assert_eq!(backgrounds.len(), 1, "item {index}: the code's background");
                assert!(backgrounds[0].height > 0.0 && backgrounds[0].height < row * 0.8);
            }
            assert!(
                text_galley(&layouts[2]).rows.len() > 2,
                "the long span wraps"
            );
        });
    }

    /// More room above a heading than between paragraphs, more between paragraphs than between
    /// a list's items, as in GitHub's stylesheet; rules have room on both sides.
    #[test]
    fn the_space_between_blocks_follows_githubs_margins() {
        let doc = super::super::parse::parse(
            "First.\n\nSecond.\n\n## Heading\n\nUnder it.\n\n- one\n- two\n\n---\n\nAfter.\n",
        );
        let gap = |i: usize| margin_above(&doc.blocks[i], Some(&doc.blocks[i - 1]));
        let kinds: Vec<_> = doc.blocks.iter().map(|b| &b.kind).collect();
        assert!(matches!(kinds[2], Kind::Heading { .. }), "{kinds:?}");
        assert_eq!(gap(1), em(BLOCK_GAP).round(), "between paragraphs");
        assert_eq!(gap(2), em(HEADING_GAP).round(), "above a heading");
        assert_eq!(gap(3), em(BLOCK_GAP).round(), "below a heading");
        assert_eq!(gap(5), em(ITEM_GAP).round(), "between items");
        assert_eq!(gap(6), em(RULE_GAP).round(), "above a rule");
        assert_eq!(gap(7), em(RULE_GAP).round(), "below a rule");
        assert!(gap(2) > gap(1) && gap(1) > gap(5));
    }

    /// A list right after a quote, or after another list, is a block away, as in GitHub: it
    /// used to start a list item's quarter of an em under the quote. Inside a list the items
    /// after a quote or a nested list stay close.
    #[test]
    fn a_list_after_a_quote_or_another_list_is_a_block_away() {
        let doc = super::super::parse::parse(
            "> A quote.\n\n1. First\n2. Second\n\n<!-- -->\n\n- Other list\n\n\
             - Item\n\n  > Its quote.\n- Next item\n",
        );
        let gap = |i: usize| margin_above(&doc.blocks[i], Some(&doc.blocks[i - 1]));
        let at = |text: &str| {
            doc.blocks
                .iter()
                .position(|b| format!("{:?}", b.kind).contains(text))
                .unwrap_or_else(|| panic!("{text} in {:?}", doc.blocks))
        };
        assert_eq!(gap(at("First")), em(BLOCK_GAP).round(), "after the quote");
        assert_eq!(gap(at("Second")), em(ITEM_GAP).round(), "between its items");
        assert_eq!(gap(at("Other list")), em(BLOCK_GAP).round(), "after a list");
        assert_eq!(
            gap(at("Next item")),
            em(ITEM_GAP).round(),
            "after a quote inside the list"
        );
    }

    /// Running text takes the whole column, about 56 em as GitHub's, centered in a wide window:
    /// it stopped at about 80 characters, on the left of a 66 em column, short and off center.
    #[test]
    fn diff_markdown_preview__running_text_takes_the_whole_column() {
        let doc = Arc::new(super::super::parse::parse(
            &"A long paragraph that would run across the whole window. ".repeat(20),
        ));
        let ctx = egui::Context::default();
        let screen_w = 2400.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(screen_w, 800.0))),
            ..Default::default()
        };
        let mut state = PreviewState::default();
        let mut images = ImageCache::default();
        let mut mermaid = super::super::mermaid::MermaidCache::default();
        let source = Source {
            root: "",
            rev: None,
            path: "README.md",
        };
        let (mut char_w, mut column, mut body) = (0.0, 0.0, 0.0);
        let mut texts = Vec::new();
        for _ in 0..3 {
            let mut output = ctx.run_ui(input.clone(), |ui| {
                char_w = Metrics::new(ui).char_w;
                column = (MAX_COLUMN_WIDTH * ui_font_scale()).round();
                body = body_size();
                let _ = show(
                    ui,
                    &doc,
                    &mut state,
                    &mut images,
                    &mut mermaid,
                    false,
                    &source,
                );
            });
            output.textures_delta.clear();
            texts = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.job.text.starts_with("A long") => {
                        Some((
                            text.galley.job.wrap.max_width,
                            text.pos.x,
                            text.galley.size().x,
                        ))
                    }
                    _ => None,
                })
                .collect();
        }
        assert_eq!(texts.len(), 1, "the paragraph drawn");
        let (wrap, left, drawn_w) = texts[0];
        assert!(
            (wrap - column).abs() <= 0.5,
            "wraps at {wrap}, the column is {column}"
        );
        assert!(
            (54.0..58.0).contains(&(column / body)),
            "GitHub's 890 px at 16 px is 55.6 em: {} em",
            column / body
        );
        assert!(
            (100.0..140.0).contains(&(column / char_w)),
            "about 120 characters a line: {}",
            column / char_w
        );
        // The lines fill the column, so the text sits in its centre: as much room on the left
        // as on the right of the column.
        let column_left = ((screen_w - column) / 2.0).round();
        assert!(
            (left - column_left).abs() <= 1.0,
            "left at {left}, column at {column_left}"
        );
        assert!(
            drawn_w > column - 20.0 * char_w,
            "lines {drawn_w} of a {column} column"
        );
    }

    /// A table's columns share the column out without spilling over when their floors fit:
    /// shrinking all and then raising the narrow ones to their floor left it wider than the
    /// column, and it scrolled for a few points.
    #[test]
    fn a_tables_columns_fit_the_column_when_they_can() {
        let m = Metrics {
            row_h: 22.0,
            char_w: 8.0,
            code_row_h: 18.0,
        };
        let table = Table {
            align: vec![pulldown_cmark::Alignment::None; 3],
            chars: vec![16, 7, 61],
            rows: 3,
        };
        for width in [697.0, 560.0, 460.0] {
            let widths = column_widths(&table, width, &m);
            let floor = column_width(READABLE_COLUMN_CHARS, &m);
            assert!(widths.iter().sum::<f32>() <= width, "{widths:?} in {width}");
            assert!(
                widths
                    .iter()
                    .all(|w| *w >= floor.min(column_width(7.0, &m))),
                "{widths:?}"
            );
        }
        // Wide enough: each its natural width.
        let natural: Vec<f32> = table
            .chars
            .iter()
            .map(|c| column_width(*c as f32, &m))
            .collect();
        assert_eq!(column_widths(&table, 2000.0, &m), natural);
        // Too narrow for the floors: the floors, and the table scrolls.
        let narrow = column_widths(&table, 100.0, &m);
        assert!(narrow.iter().sum::<f32>() > 100.0);
    }

    #[test]
    fn an_image_is_sized_as_a_browser_sizes_an_img() {
        let own = Some(vec2(1149.0, 1344.0));
        // Its own size when it fits; narrowed to the column, never cut to a height.
        assert_eq!(
            image_size(Some(vec2(200.0, 100.0)), None, None, 800.0, 20.0),
            vec2(200.0, 100.0)
        );
        let fitted = image_size(own, None, None, 800.0, 20.0);
        assert_eq!(fitted.x, 800.0);
        assert!(
            (fitted.y - 1344.0 * 800.0 / 1149.0).abs() < 0.01,
            "{fitted:?}"
        );
        // One length keeps the proportions; both are taken as given.
        assert_eq!(
            image_size(own, Some(Dim::Points(383)), None, 800.0, 20.0).round(),
            vec2(383.0, 448.0)
        );
        assert_eq!(
            image_size(own, None, Some(Dim::Points(448)), 800.0, 20.0).round(),
            vec2(383.0, 448.0)
        );
        assert_eq!(
            image_size(
                own,
                Some(Dim::Points(100)),
                Some(Dim::Points(50)),
                800.0,
                20.0
            ),
            vec2(100.0, 50.0)
        );
        assert_eq!(
            image_size(own, Some(Dim::Percent(50)), None, 800.0, 20.0).x,
            400.0
        );
        // Larger than the column even when asked for: narrowed, proportions kept.
        assert_eq!(
            image_size(
                own,
                Some(Dim::Points(1600)),
                Some(Dim::Points(400)),
                800.0,
                20.0
            ),
            vec2(800.0, 200.0)
        );
        // While it is read, the box takes the size asked for, so nothing jumps once it is.
        assert_eq!(
            image_size(
                None,
                Some(Dim::Points(100)),
                Some(Dim::Points(50)),
                800.0,
                20.0
            ),
            vec2(100.0, 50.0)
        );
        assert_eq!(image_size(None, None, None, 800.0, 20.0), vec2(320.0, 40.0));
        // An image of a huge declared height, asked for at a width: finite, within the bound
        // (review 2026-11-25, M16).
        for own in [
            vec2(1.0, 3e38),
            vec2(1.0, f32::INFINITY),
            vec2(f32::NAN, 5.0),
        ] {
            for width in [None, Some(Dim::Points(400))] {
                let size = image_size(Some(own), width, None, 800.0, 20.0);
                assert!(
                    size.x.is_finite()
                        && size.y.is_finite()
                        && size.y <= super::super::images::MAX_OWN_SIDE,
                    "{own:?} at {width:?}: {size:?}"
                );
            }
        }
    }
}
