//! Pieces the diff viewer and the file viewer share: wrapping long lines, painting a line with
//! highlighted ranges, the caret and the text selection, finding text (the Ctrl+F bar and the
//! occurrences of the selection), the overview ruler beside the code and the horizontal slide
//! bar under it.

use crate::theme::*;
use egui::epaint::text::cursor::CCursor;
use egui::{
    Color32, CornerRadius, CursorIcon, Id, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2,
};
use std::borrow::Cow;
use std::ops::Range;
use std::sync::{Arc, Mutex};

/// Width of the overview ruler at the right of a code view: three lanes of seven points.
pub const RULER_W: f32 = 21.0;
/// Height of the horizontal slide bar under a code view.
pub const SLIDE_BAR_H: f32 = 14.0;
/// A file's line numbers, in the view and in the editor alike: the gutter's width, where the
/// numbers end in it, and the room from the gutter to the text.
pub const FILE_GUTTER_W: f32 = 54.0;
pub const FILE_NUMBER_RIGHT: f32 = 42.0;
pub const FILE_TEXT_PAD: f32 = 14.0;

/// Where a file is scrolled, the same way in the view and in the editor, so switching between
/// them keeps the text where it was: the line at the top (from 0), the points from that
/// line's top down to the view's top, and the points the text is scrolled sideways.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollSpot {
    pub line: usize,
    pub into: f32,
    pub x: f32,
}

/// The advance of one character of the editor font, measured: wrapping counts columns, so it
/// must match what is drawn.
pub fn char_width(ui: &Ui) -> f32 {
    let measured = ui
        .ctx()
        .fonts_mut(|fonts| fonts.glyph_width(&font_editor(), 'M'));
    if measured > 0.0 {
        measured
    } else {
        editor_char_width()
    }
}

/// How many columns fit in `width` when lines wrap.
pub fn wrap_columns(width: f32, char_w: f32) -> usize {
    ((width / char_w.max(1.0)).floor() as usize).max(8)
}

/// Calls `row` with the byte range of each row `text` (tabs expanded) wraps into at `cols`
/// columns: after the last space or punctuation that fits, else in the middle of the word.
pub fn for_each_wrapped_row(text: &str, cols: usize, mut row: impl FnMut(Range<usize>)) {
    if cols == 0 || text.len() <= cols {
        row(0..text.len());
        return;
    }
    let (mut start, mut column, mut last_break) = (0, 0, None);
    for (at, c) in text.char_indices() {
        if column == cols {
            let end = last_break.filter(|&end| end > start).unwrap_or(at);
            row(start..end);
            column = text[end..at].chars().count();
            start = end;
            last_break = None;
        }
        column += 1;
        if c == ' ' || matches!(c, ',' | ';' | ')' | ']' | '}' | '-' | '/' | '.' | ':') {
            last_break = Some(at + c.len_utf8());
        }
    }
    row(start..text.len());
}

/// How many rows `text` (tabs expanded) takes at `cols` columns; 1 when `cols` is 0 (no wrap).
pub fn wrapped_row_count(text: &str, cols: usize) -> usize {
    let mut count = 0;
    for_each_wrapped_row(text, cols, |_| count += 1);
    count
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The word (letters, digits and `_`) at byte `at` of `text`, or the one just before it.
pub fn word_at(text: &str, at: usize) -> Option<Range<usize>> {
    let at = at.min(text.len());
    let after = text[at..].chars().next().filter(|c| is_word_char(*c));
    let before = text[..at].chars().next_back().filter(|c| is_word_char(*c));
    if after.is_none() && before.is_none() {
        return None;
    }
    let start = text[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_word_char(*c))
        .last()
        .map_or(at, |(i, _)| i);
    let end = text[at..]
        .char_indices()
        .find(|(_, c)| !is_word_char(*c))
        .map_or(text.len(), |(i, _)| at + i);
    Some(start..end)
}

/// Where `word` occurs in `text` as a whole word.
#[cfg(test)]
fn word_occurrences<'a>(text: &'a str, word: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
    text.match_indices(word).filter_map(move |(at, _)| {
        let end = at + word.len();
        let clear_before = !text[..at].chars().next_back().is_some_and(is_word_char);
        let clear_after = !text[end..].chars().next().is_some_and(is_word_char);
        (clear_before && clear_after).then_some(at..end)
    })
}

/// Whether `word` occurs in `text` as a whole word.
#[cfg(test)]
fn contains_word(text: &str, word: &str) -> bool {
    !word.is_empty() && word_occurrences(text, word).next().is_some()
}

/// Background of the other occurrences of the selected text (VS Code's
/// `editor.selectionHighlightBackground`).
pub fn occurrence_bg() -> Color32 {
    let c = info();
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 52)
}

/// Background of the selected text.
pub fn text_selection_bg() -> Color32 {
    let c = selection_bg();
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 200)
}

/// Background of the matches of the Ctrl+F search, and of the current one.
pub fn find_match_bg(current: bool) -> Color32 {
    Color32::from_rgba_unmultiplied(0xea, 0x5c, 0x00, if current { 150 } else { 70 })
}

/// A part of a line painted with a background: a changed word, an occurrence.
#[derive(Debug, Clone, PartialEq)]
pub struct Highlight {
    pub range: Range<usize>,
    pub color: Color32,
}

/// One line of code to paint. `text` has its tabs expanded; `highlights` are byte ranges of
/// it (an end past the text fills the rest of the row). `x` is where the text starts (already moved by the horizontal scroll), `top` where its
/// first row starts.
pub struct CodeLine<'a> {
    pub text: &'a str,
    pub color: Color32,
    pub highlights: &'a [Highlight],
    pub x: f32,
    pub top: f32,
    /// Columns per row when the line wraps; 0 keeps it on one row.
    pub wrap: usize,
    /// Where the caret is in this line, if it is.
    pub caret: Option<usize>,
    /// Syntax colours: byte ranges of `text` and their colour (`color` elsewhere).
    pub tokens: &'a [(Range<usize>, Color32)],
}

/// The galley of `range` of `line.text`, in its syntax colours when it has some.
fn row_galley(painter: &Painter, line: &CodeLine, range: Range<usize>) -> Arc<egui::Galley> {
    let row_text = &line.text[range.clone()];
    if line.tokens.is_empty() {
        return painter.layout_no_wrap(row_text.to_string(), font_editor(), line.color);
    }
    let mut job = egui::text::LayoutJob::default();
    let format = |color| egui::TextFormat::simple(font_editor(), color);
    let mut at = range.start;
    for (token, color) in line.tokens {
        let (start, end) = (token.start.max(at), token.end.min(range.end));
        if start >= end || !line.text.is_char_boundary(start) || !line.text.is_char_boundary(end) {
            continue;
        }
        if at < start {
            job.append(&line.text[at..start], 0.0, format(line.color));
        }
        job.append(&line.text[start..end], 0.0, format(*color));
        at = end;
    }
    if at < range.end {
        job.append(&line.text[at..range.end], 0.0, format(line.color));
    }
    painter.layout_job(job)
}

/// Fills `rect`, snapped to whole pixels and without the soft edge egui gives shapes, so rows
/// and highlights that touch leave no lighter seam between them (VS Code paints them the same
/// way: one block of colour for consecutive changed lines).
pub fn fill_crisp(painter: &Painter, rect: Rect, color: Color32) {
    use egui::emath::GuiRounding;
    let rect = rect.round_to_pixels(painter.pixels_per_point());
    if !rect.is_positive() || color == Color32::TRANSPARENT {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.add_colored_rect(rect, color);
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints `line` inside `clip`, a row of `row_h` per wrapped row.
pub fn paint_code_line(painter: &Painter, clip: Rect, row_h: f32, line: &CodeLine) {
    if !clip.is_positive() {
        return;
    }
    let painter = painter.with_clip_rect(clip);
    let mut index = 0;
    for_each_wrapped_row(line.text, line.wrap, |range| {
        let top = line.top + index as f32 * row_h;
        index += 1;
        if top > clip.bottom() || top + row_h < clip.top() {
            return;
        }
        let row_text = &line.text[range.clone()];
        let galley = row_galley(&painter, line, range.clone());
        let x_at = |byte: usize| {
            let chars = row_text[..byte - range.start].chars().count();
            line.x + galley.pos_from_cursor(CCursor::new(chars)).min.x
        };
        let last_row = range.end == line.text.len();
        for highlight in line.highlights {
            // A highlight past the end of the text runs on through the line break: it fills
            // the rest of the line's last row.
            let fill = last_row && highlight.range.end > line.text.len();
            let start = highlight.range.start.max(range.start);
            let end = highlight.range.end.min(range.end);
            if start > end || (start == end && !fill) {
                continue;
            }
            if !line.text.is_char_boundary(start) || !line.text.is_char_boundary(end) {
                continue;
            }
            // The whole height of the row, square, so the highlights of consecutive lines
            // join like VS Code's.
            let right = if fill { clip.right() } else { x_at(end) };
            let rect = Rect::from_min_max(pos2(x_at(start), top), pos2(right, top + row_h));
            fill_crisp(&painter, rect, highlight.color);
        }
        // The caret sits on the row that holds its byte; at the end of a wrapped row, the next.
        if let Some(caret) = line.caret
            && caret >= range.start
            && (caret < range.end || last_row)
            && line.text.is_char_boundary(caret)
        {
            let x = x_at(caret.min(range.end));
            painter.rect_filled(
                Rect::from_min_max(pos2(x - 0.5, top + 2.0), pos2(x + 1.5, top + row_h - 2.0)),
                CornerRadius::ZERO,
                text_bright(),
            );
        }
        let y = top + (row_h - galley.size().y) * 0.5;
        painter.galley(pos2(line.x, y), galley, line.color);
    });
}

/// The byte of `line.text` nearest to `pos`: a position above the line is its start, below
/// its end, left or right of a row that row's start or end.
pub fn nearest_byte(painter: &Painter, row_h: f32, line: &CodeLine, pos: Pos2) -> usize {
    if pos.y < line.top {
        return 0;
    }
    let wanted = ((pos.y - line.top) / row_h).floor() as usize;
    let (mut index, mut found) = (0, 0..line.text.len());
    for_each_wrapped_row(line.text, line.wrap, |range| {
        if index <= wanted {
            found = range;
        }
        index += 1;
    });
    if wanted >= index {
        return line.text.len();
    }
    let row_text = &line.text[found.clone()];
    let galley = painter.layout_no_wrap(row_text.to_string(), font_editor(), line.color);
    let chars = galley
        .cursor_from_pos(vec2((pos.x - line.x).max(0.0), galley.size().y * 0.5))
        .index
        .0;
    found.start
        + row_text
            .char_indices()
            .nth(chars)
            .map_or(row_text.len(), |(i, _)| i)
}

/// What a mark in the overview ruler stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
    Added,
    Removed,
    /// A side-by-side row with a removed line next to an added one.
    Modified,
    /// An occurrence of the selected text.
    Occurrence,
    /// A match of the Ctrl+F search.
    FindMatch,
}

/// A stretch of the content, in content coordinates, to mark in the overview ruler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RulerMark {
    pub top: f32,
    pub bottom: f32,
    pub kind: MarkKind,
}

/// Appends a mark, joining it to the last one when it continues it.
pub fn push_mark(marks: &mut Vec<RulerMark>, top: f32, bottom: f32, kind: MarkKind) {
    if let Some(last) = marks.last_mut()
        && last.kind == kind
        && (top - last.bottom).abs() < 0.5
    {
        last.bottom = bottom;
        return;
    }
    marks.push(RulerMark { top, bottom, kind });
}

/// The scroll state the ruler shows and moves.
pub struct RulerView {
    pub content_h: f32,
    pub view_h: f32,
    pub offset: f32,
}

/// What the ruler marks over the whole content.
pub struct RulerContent<'a> {
    /// The removed and added lines, for a diff: they get the two lanes on the right, under
    /// the view's slider. `None` for a file, whose slider takes the whole width.
    pub changes: Option<&'a [RulerMark]>,
    /// Occurrences of the selection and Ctrl+F matches, as short lines in the left lane.
    pub matches: &'a [&'a [RulerMark]],
    /// The middle of the caret's line, a green line in the left lane.
    pub cursor: Option<f32>,
}

/// Paints the overview ruler in `rect`, as VS Code's diff editor does: on the left the
/// occurrences of the selection, the Ctrl+F matches and the caret line; on the right one lane
/// of removed lines and one of added lines, with the part in view as a light box over both.
/// Clicking moves the view there, dragging the box scrolls. Returns the offset to scroll to.
pub fn overview_ruler(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    view: &RulerView,
    content: &RulerContent,
) -> Option<f32> {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::ZERO, diff_gutter_bg());
    painter.line_segment(
        [rect.left_top(), rect.left_bottom()],
        Stroke::new(1.0, diff_gutter_sep()),
    );
    let scale = rect.height() / view.content_h.max(view.view_h).max(1.0);
    let to_y = |y: f32| rect.top() + y * scale;
    let max_offset = (view.content_h - view.view_h).max(0.0);

    let lane = (rect.width() - 1.0) / 3.0;
    let x0 = rect.left() + 1.0;
    let left_lane = (x0 + 1.0, x0 + lane - 1.0);
    let removed_lane = (x0 + lane, x0 + 2.0 * lane);
    let added_lane = (x0 + 2.0 * lane, rect.right());
    let match_lane = if content.changes.is_some() {
        left_lane
    } else {
        (x0 + 1.0, rect.right() - 1.0)
    };
    let slider_x = if content.changes.is_some() {
        removed_lane.0
    } else {
        x0
    };

    // Thousands of marks fall on a few hundred pixels: draw each pixel row once per lane. Each
    // lane joins its own marks, so kinds that alternate (a removed line, then an added one, all
    // through a unified diff) still make a few rectangles, not one per line.
    let paint_marks = |marks: &[RulerMark]| {
        const REMOVED: usize = 0;
        const ADDED: usize = 1;
        const MATCHES: usize = 2;
        let mut pending: [Option<(f32, f32, MarkKind)>; 3] = [None; 3];
        let flush = |(top, bottom, kind): (f32, f32, MarkKind)| {
            let fill = |(left, right): (f32, f32), top: f32, bottom: f32, color| {
                painter.rect_filled(
                    Rect::from_min_max(pos2(left, top), pos2(right, bottom)),
                    CornerRadius::ZERO,
                    color,
                );
            };
            let bottom = bottom.max(top + 2.0);
            match kind {
                MarkKind::Added => fill(added_lane, top, bottom, diff_add()),
                // A modified row is split into its removed and added lanes above.
                MarkKind::Removed | MarkKind::Modified => {
                    fill(removed_lane, top, bottom, diff_del())
                }
                // Short lines, not proportional blocks.
                MarkKind::Occurrence => fill(
                    match_lane,
                    top,
                    top + 2.0,
                    Color32::from_rgba_unmultiplied(0xa0, 0xa0, 0xa0, 0xcc),
                ),
                MarkKind::FindMatch => fill(
                    match_lane,
                    top,
                    top + 2.0,
                    Color32::from_rgb(0xd1, 0x86, 0x16),
                ),
            }
        };
        for mark in marks {
            let (top, bottom) = (to_y(mark.top).floor(), to_y(mark.bottom));
            let lanes: &[(usize, MarkKind)] = match mark.kind {
                MarkKind::Removed => &[(REMOVED, MarkKind::Removed)],
                MarkKind::Added => &[(ADDED, MarkKind::Added)],
                MarkKind::Modified => &[(REMOVED, MarkKind::Removed), (ADDED, MarkKind::Added)],
                MarkKind::Occurrence => &[(MATCHES, MarkKind::Occurrence)],
                MarkKind::FindMatch => &[(MATCHES, MarkKind::FindMatch)],
            };
            for &(lane, kind) in lanes {
                match pending[lane] {
                    Some((p_top, p_bottom, p_kind))
                        if p_kind == kind && top <= p_bottom.max(p_top + 2.0) =>
                    {
                        pending[lane] = Some((p_top, p_bottom.max(bottom), kind));
                    }
                    _ => {
                        if let Some(done) = pending[lane].take() {
                            flush(done);
                        }
                        pending[lane] = Some((top, bottom, kind));
                    }
                }
            }
        }
        for done in pending.into_iter().flatten() {
            flush(done);
        }
    };
    if let Some(changes) = content.changes {
        paint_marks(changes);
    }
    for marks in content.matches {
        paint_marks(marks);
    }
    if let Some(cursor) = content.cursor {
        let y = to_y(cursor).round();
        painter.rect_filled(
            Rect::from_min_max(pos2(match_lane.0, y - 1.0), pos2(match_lane.1, y + 1.0)),
            CornerRadius::ZERO,
            success(),
        );
    }

    let response = ui.interact(rect, id, Sense::click_and_drag());
    let slider = Rect::from_min_max(
        pos2(slider_x, to_y(view.offset)),
        pos2(
            rect.right(),
            to_y(view.offset + view.view_h).max(to_y(view.offset) + 8.0),
        ),
    );
    let drag_id = id.with("drag_from_slider");
    let mut new_offset = None;
    let slider_rows = |p: Pos2| p.y >= slider.top() && p.y <= slider.bottom();
    if response.drag_started() || response.clicked() {
        let on_slider = response.interact_pointer_pos().is_some_and(slider_rows);
        ui.data_mut(|d| d.insert_temp(drag_id, on_slider));
        if !on_slider && let Some(pos) = response.interact_pointer_pos() {
            new_offset = Some((pos.y - rect.top()) / scale - view.view_h * 0.5);
        }
    }
    if response.dragged() {
        let from_slider = ui.data(|d| d.get_temp::<bool>(drag_id)).unwrap_or(false);
        if from_slider {
            new_offset = Some(view.offset + response.drag_delta().y / scale);
        } else if let Some(pos) = response.interact_pointer_pos() {
            new_offset = Some((pos.y - rect.top()) / scale - view.view_h * 0.5);
        }
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Default);
    }
    if max_offset > 0.0 {
        let alpha = if response.dragged() {
            70
        } else if response.hovered() {
            50
        } else {
            34
        };
        painter.rect_filled(slider, CornerRadius::ZERO, overlay(alpha));
    }
    new_offset.map(|offset| offset.clamp(0.0, max_offset))
}

/// A horizontal slide bar in `track`, for code `content_w` wide shown in `view_w`. Dragging
/// it or clicking the track moves `scroll_x`; returns whether it changed.
pub fn slide_bar(
    ui: &mut Ui,
    id: Id,
    track: Rect,
    view_w: f32,
    content_w: f32,
    scroll_x: &mut f32,
) -> bool {
    let max_scroll = (content_w - view_w).max(0.0);
    if max_scroll <= 0.0 || track.width() < 4.0 {
        return false;
    }
    let track_w = track.width();
    let view_ratio = (view_w / content_w).clamp(0.08, 0.95);
    let thumb_w = (track_w * view_ratio).clamp(24.0, track_w);
    let travel = (track_w - thumb_w).max(1.0);
    let response = ui.interact(track, id, Sense::click_and_drag());
    let before = *scroll_x;
    if response.dragged() {
        *scroll_x =
            (*scroll_x + response.drag_delta().x * (max_scroll / travel)).clamp(0.0, max_scroll);
    }
    if response.clicked()
        && let Some(pos) = response.interact_pointer_pos()
    {
        let target = (pos.x - track.left() - thumb_w * 0.5).clamp(0.0, travel);
        *scroll_x = (target / travel * max_scroll).clamp(0.0, max_scroll);
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let thumb = Rect::from_min_size(
        pos2(
            track.left() + (*scroll_x / max_scroll) * travel,
            track.top() + 2.5,
        ),
        vec2(thumb_w, track.height() - 5.0),
    );
    let t = if response.dragged() {
        0.95
    } else if response.hovered() {
        0.6
    } else {
        0.3
    };
    ui.painter().rect_filled(
        thumb,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        mix(diff_code_bg(), text_muted(), t),
    );
    *scroll_x != before
}

/// Sideways scrolling from the wheel or the trackpad (Shift + wheel too) while the pointer is
/// in `area`.
pub fn wheel_scroll_x(ui: &Ui, area: Rect) -> f32 {
    let (delta, shift, pos) = ui.input(|i| {
        (
            i.smooth_scroll_delta,
            i.modifiers.shift,
            i.pointer.hover_pos(),
        )
    });
    if !pos.is_some_and(|p| area.contains(p)) {
        return 0.0;
    }
    if delta.x.abs() > 0.001 {
        delta.x
    } else if shift && delta.y.abs() > 0.001 {
        delta.y
    } else {
        0.0
    }
}

/// The encoding button of a code view's toolbar: shows the encoding the text was read in
/// (`current`, an `encoding_rs` name; `guessed` when it was guessed) and opens the list of
/// common encodings to read it again in, with "Guess encoding" first. `suspicious` marks text
/// read as UTF-8 that has bytes UTF-8 can't read. Returns the choice: an encoding name or
/// [`ctrlgit_core::encoding::GUESS`].
pub fn encoding_picker(
    ui: &mut Ui,
    current: &str,
    guessed: bool,
    for_diff: bool,
    suspicious: bool,
) -> Option<String> {
    use ctrlgit_core::encoding::{COMMON_ENCODINGS, GUESS, is_utf16, label_of};
    let mut chosen = None;
    let color = if suspicious {
        warning()
    } else {
        text_secondary()
    };
    let text = egui::RichText::new(current).font(font_small()).color(color);
    let response = ui
        .menu_button(text, |ui| {
            ui.set_min_width(240.0);
            ui.label(
                egui::RichText::new("Reopen with Encoding")
                    .font(font_small())
                    .strong()
                    .color(text_dim()),
            );
            if ui
                .button("Guess encoding")
                .on_hover_text("Detect the encoding from the file's bytes")
                .clicked()
            {
                chosen = Some(GUESS.to_string());
                crate::popup::close(ui);
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    // Git treats UTF-16 files as binary, so their diffs can't be read in it.
                    for encoding in COMMON_ENCODINGS
                        .iter()
                        .filter(|e| !(for_diff && is_utf16(e.name)))
                    {
                        let selected = encoding.name.eq_ignore_ascii_case(current);
                        let row = ui.selectable_label(
                            selected,
                            format!("{}    {}", encoding.label, encoding.name),
                        );
                        if row.clicked() {
                            chosen = Some(encoding.name.to_string());
                            crate::popup::close(ui);
                        }
                    }
                });
        })
        .response;
    let mut hover = format!(
        "Encoding: {}{}",
        label_of(current),
        if guessed { " (guessed)" } else { "" }
    );
    if suspicious {
        hover.push_str(
            "\nSome bytes aren't valid UTF-8: pick the file's encoding or Guess encoding",
        );
    }
    if for_diff && !current.eq_ignore_ascii_case(ctrlgit_core::encoding::UTF8) {
        hover.push_str("\nStaging single lines needs UTF-8");
    }
    response.on_hover_text(hover);
    chosen
}

/// What a value kept by [`cached`] holds in memory, for the cache's bound.
pub trait CacheSize {
    fn heap_bytes(&self) -> usize;
}

type CacheEntries<T> = Arc<Mutex<Vec<(Id, Arc<T>)>>>;

fn cache_slot(slot: &'static str) -> Id {
    Id::unique(("code_view_cache", slot))
}

/// A few derived views of the documents on screen, kept between frames in `slot` (one per
/// kind of view, so each view frees its own): at most `CAPACITY` of them and `MAX_BYTES`
/// together, the least recently used one dropped first, so a long comparison doesn't keep one
/// per file. The view's owner frees its slot with [`release_cached`] when the view closes.
pub fn cached<T: CacheSize + Send + Sync + 'static>(
    ui: &Ui,
    slot: &'static str,
    id: Id,
    valid: impl Fn(&T) -> bool,
    build: impl FnOnce() -> T,
) -> Arc<T> {
    const CAPACITY: usize = 16;
    const MAX_BYTES: usize = 64 << 20;
    let entries: CacheEntries<T> = ui.data_mut(|d| {
        d.get_temp_mut_or_default::<CacheEntries<T>>(cache_slot(slot))
            .clone()
    });
    let mut entries = entries.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(at) = entries
        .iter()
        .position(|(key, value)| *key == id && valid(value))
    {
        let entry = entries.remove(at);
        let value = entry.1.clone();
        entries.push(entry);
        return value;
    }
    entries.retain(|(key, _)| *key != id);
    let value = Arc::new(build());
    entries.push((id, value.clone()));
    if entries.len() > CAPACITY {
        entries.remove(0);
    }
    // Only on a miss: the sizes grow a little while a view is drawn (its changed-text cache).
    let mut bytes: usize = entries.iter().map(|(_, value)| value.heap_bytes()).sum();
    while bytes > MAX_BYTES && entries.len() > 1 {
        bytes -= entries.remove(0).1.heap_bytes();
    }
    value
}

/// The value [`cached`] keeps in `slot` under `id`, valid or not: what a rebuild can reuse.
pub fn peek_cached<T: Send + Sync + 'static>(
    ctx: &egui::Context,
    slot: &'static str,
    id: Id,
) -> Option<Arc<T>> {
    let entries = ctx.data_mut(|d| d.get_temp::<CacheEntries<T>>(cache_slot(slot)))?;
    let entries = entries.lock().unwrap_or_else(|e| e.into_inner());
    entries
        .iter()
        .find(|(key, _)| *key == id)
        .map(|(_, value)| value.clone())
}

/// How many values of type `T` [`cached`] keeps in `slot`, for tests.
#[cfg(test)]
pub fn cached_len<T: Send + Sync + 'static>(ctx: &egui::Context, slot: &'static str) -> usize {
    ctx.data_mut(|d| d.get_temp::<CacheEntries<T>>(cache_slot(slot)))
        .map_or(0, |entries| {
            entries.lock().map_or(0, |entries| entries.len())
        })
}

/// Drops the value [`cached`] keeps in `slot` under `id`, if any.
pub fn forget_cached<T: Send + Sync + 'static>(ctx: &egui::Context, slot: &'static str, id: Id) {
    if let Some(entries) = ctx.data_mut(|d| d.get_temp::<CacheEntries<T>>(cache_slot(slot))) {
        entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(key, _)| *key != id);
    }
}

/// Frees what [`cached`] keeps in `slot` for values of type `T`.
pub fn release_cached<T: Send + Sync + 'static>(ctx: &egui::Context, slot: &'static str) {
    ctx.data_mut(|d| d.remove_temp::<CacheEntries<T>>(cache_slot(slot)));
}

/// A place in a document: a line (its index in the document) and a byte of its text with
/// tabs expanded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextPos {
    pub line: u32,
    pub col: usize,
}

impl TextPos {
    pub fn new(line: u32, col: usize) -> Self {
        TextPos { line, col }
    }
}

/// Selected text, from where it was started (`anchor`) to the caret, on one side of the
/// document (side by side, a diff's left and right are separate texts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextSelection {
    pub side: u8,
    pub anchor: TextPos,
    pub caret: TextPos,
}

impl TextSelection {
    /// Just a caret, nothing selected.
    pub fn caret(side: u8, at: TextPos) -> Self {
        TextSelection {
            side,
            anchor: at,
            caret: at,
        }
    }

    pub fn start(&self) -> TextPos {
        self.anchor.min(self.caret)
    }

    pub fn end(&self) -> TextPos {
        self.anchor.max(self.caret)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.caret
    }

    /// The selected bytes of `line` (`len` bytes long) on `side`; an end of `usize::MAX`
    /// means the selection runs on past the line's end.
    pub fn on_line(&self, side: u8, line: u32, len: usize) -> Option<Range<usize>> {
        let (start, end) = (self.start(), self.end());
        if self.is_empty() || side != self.side || line < start.line || line > end.line {
            return None;
        }
        let from = if line == start.line {
            start.col.min(len)
        } else {
            0
        };
        let to = if line == end.line {
            end.col.min(len)
        } else {
            usize::MAX
        };
        (from < to).then_some(from..to)
    }

    /// Whether `at` (on `side`) is inside the selected text.
    pub fn contains(&self, side: u8, at: TextPos) -> bool {
        side == self.side && !self.is_empty() && self.start() <= at && at < self.end()
    }
}

/// How the pointer is selecting while its button is down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragMode {
    /// From where it was pressed, character by character.
    Text,
    /// Whole lines from this one (pressed in the line numbers).
    Lines(u32),
}

/// The Ctrl+F search of a code view.
#[derive(Debug, Clone, Default)]
pub struct FindState {
    pub open: bool,
    pub query: String,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    /// Search only inside this selection ("Find in Selection").
    pub in_selection: Option<TextSelection>,
    /// The match the caret was moved to, an index into the matches.
    pub current: Option<usize>,
    /// The matches `current` counts in, to notice when they change.
    pub seen: Option<MatchKey>,
    /// Give the search field the keyboard on the next frame.
    pub focus: bool,
    /// Start the search from the selected text on the next frame (Ctrl+F).
    pub prefill: bool,
    /// The view has no selection of its own, so the bar offers no "Find in Selection".
    pub no_selection: bool,
}

impl FindState {
    /// Opens the search with the keyboard in its field (Ctrl+F); the view fills it with the
    /// selected text.
    pub fn request_open(&mut self) {
        self.open = true;
        self.focus = true;
        self.prefill = true;
    }

    pub fn key(&self) -> Option<MatchKey> {
        (self.open && !self.query.is_empty()).then(|| MatchKey {
            query: self.query.clone(),
            match_case: self.match_case,
            whole_word: self.whole_word,
            regex: self.regex,
            scope: self.in_selection,
        })
    }
}

/// The caret, the selection and the search of a diff or file view.
#[derive(Debug, Clone, Default)]
pub struct CodeViewState {
    pub selection: Option<TextSelection>,
    pub dragging: Option<DragMode>,
    /// Scroll the caret into view on the next frame.
    pub reveal: bool,
    pub find: FindState,
    /// The view offers *Show History of Selected Lines* in its menu (a committed file).
    pub offer_line_history: bool,
    /// It was chosen: the app reads the history of the selection.
    pub line_history_asked: bool,
    /// Where the view was scrolled on its last frame (the file view).
    pub scrolled: Option<ScrollSpot>,
    /// Where it scrolls on its next frame: where the editor left the file.
    pub scroll_to: Option<ScrollSpot>,
}

impl CodeViewState {
    /// Keeps the selection and the search scope inside `doc`, before anything uses them: a
    /// document read again (a refresh, a file saved by an editor) can be shorter, or have other
    /// characters where the caret was. A place past the last line drops the selection; a byte
    /// inside a character moves back to its start.
    pub fn fit_to(&mut self, doc: &dyn CodeDocument) {
        let fit = |selection: TextSelection| {
            Some(TextSelection {
                anchor: fit_pos(doc, selection.anchor)?,
                caret: fit_pos(doc, selection.caret)?,
                ..selection
            })
        };
        self.selection = self.selection.and_then(fit);
        self.find.in_selection = self.find.in_selection.and_then(fit);
    }
}

/// `at` in `doc`: `None` past its last line, else on a character boundary of its line.
fn fit_pos(doc: &dyn CodeDocument, at: TextPos) -> Option<TextPos> {
    if at.line >= doc.line_count() {
        return None;
    }
    let text = doc.text(at.line);
    let mut col = at.col.min(text.len());
    while !text.is_char_boundary(col) {
        col -= 1;
    }
    Some(TextPos::new(at.line, col))
}

/// A document a code view shows, as the selection and the search see it.
pub trait CodeDocument {
    fn line_count(&self) -> u32;
    /// The text of `line` with its tabs expanded, as drawn.
    fn text(&self, line: u32) -> Cow<'_, str>;
    /// The text of `line` as it is, for copying.
    fn raw(&self, line: u32) -> &str;
    /// Whether `line` shows on `side` (side by side, removed lines are only on the left).
    fn on_side(&self, side: u8, line: u32) -> bool;
    /// The side a line found by searching is selected on.
    fn home_side(&self, line: u32) -> u8;
    /// The text the lines (`raw`) are slices of, in order, when they are and each line's
    /// `text` is `expand_tabs` of it: a search then scans it once rather than line by line.
    fn source(&self) -> Option<&str> {
        None
    }
    /// Where `line` is in [`CodeDocument::source`].
    fn line_range(&self, _line: u32) -> Range<usize> {
        0..0
    }
    /// Whether a search looks in the lines as written (`raw`) rather than as drawn: the file
    /// editor, where a space never matches a tab and `\t` finds the tabs (review 2026-11-18,
    /// M23). The matches are still placed in the lines as drawn.
    fn searches_as_written(&self) -> bool {
        false
    }
}

/// `query` as a line as written holds it when the line with its tabs expanded does: each run
/// of spaces and tabs may be any run of them.
fn written_form(query: &str, match_case: bool) -> Option<regex::Regex> {
    let mut pattern = String::new();
    let mut in_run = false;
    for c in query.chars() {
        if c == ' ' || c == '\t' {
            if !in_run {
                pattern.push_str("[ \t]+");
            }
            in_run = true;
        } else {
            pattern.push_str(&regex::escape(c.encode_utf8(&mut [0; 4])));
            in_run = false;
        }
    }
    regex::RegexBuilder::new(&pattern)
        .case_insensitive(!match_case)
        .build()
        .ok()
}

/// The lines whose text as written holds `needle` (no line break in what it matches, so no
/// match spans lines), in order: found in one pass over the document's text when it has one, else line
/// by line.
fn lines_holding(doc: &dyn CodeDocument, needle: &regex::Regex) -> Vec<u32> {
    let count = doc.line_count();
    let Some(text) = doc.source() else {
        return (0..count)
            .filter(|line| needle.is_match(doc.raw(*line)))
            .collect();
    };
    let mut lines = Vec::new();
    let mut at = 0;
    while at <= text.len()
        && let Some(hit) = needle.find_at(text, at)
    {
        // The last line starting at or before the match.
        let (mut low, mut high) = (0, count);
        while low < high {
            let mid = low + (high - low) / 2;
            if doc.line_range(mid).start <= hit.start() {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        let range = low.checked_sub(1).map(|line| (line, doc.line_range(line)));
        match range {
            Some((line, range)) if hit.end() <= range.end => {
                lines.push(line);
                at = range.end.max(hit.end()).max(at + 1);
            }
            // Outside every line (a diff's header, a line's `+`): look on from the next
            // character, which may start a match inside a line.
            _ => at = hit.start() + text[hit.start()..].chars().next().map_or(1, char::len_utf8),
        }
    }
    lines
}

/// The line before or after `line` on `side`.
pub fn step_line(doc: &dyn CodeDocument, side: u8, line: u32, forward: bool) -> Option<u32> {
    let mut at = line;
    loop {
        at = if forward {
            at.checked_add(1).filter(|a| *a < doc.line_count())?
        } else {
            at.checked_sub(1)?
        };
        if doc.on_side(side, at) {
            return Some(at);
        }
    }
}

/// Where byte `at` of a line's text as it is falls in the text with tabs expanded: the
/// inverse of [`raw_offset`] (`git grep --column` counts bytes of the text as it is).
pub fn expanded_offset(raw: &str, at: usize) -> usize {
    if !raw.contains('\t') {
        return at;
    }
    let tab = editor_tab_size().max(1);
    let (mut expanded, mut column) = (0, 0);
    for (index, c) in raw.char_indices() {
        if index >= at {
            break;
        }
        if c == '\t' {
            let spaces = tab - column % tab;
            expanded += spaces;
            column += spaces;
        } else {
            expanded += c.len_utf8();
            column += 1;
        }
    }
    expanded
}

/// Where byte `col` of a line's text with tabs expanded is in the text as it is.
pub fn raw_offset(raw: &str, col: usize) -> usize {
    if !raw.contains('\t') {
        return col.min(raw.len());
    }
    let tab = editor_tab_size().max(1);
    let (mut expanded, mut column) = (0, 0);
    for (at, c) in raw.char_indices() {
        if expanded >= col {
            return at;
        }
        if c == '\t' {
            let spaces = tab - column % tab;
            expanded += spaces;
            column += spaces;
        } else {
            expanded += c.len_utf8();
            column += 1;
        }
    }
    raw.len()
}

/// The selected text, as it is in the document (tabs kept), lines joined by `\n`.
pub fn selected_text(doc: &dyn CodeDocument, selection: &TextSelection) -> String {
    let (start, end) = (selection.start(), selection.end());
    let mut out = String::new();
    let mut line = Some(start.line);
    while let Some(at) = line.filter(|l| *l <= end.line) {
        let raw = doc.raw(at);
        let from = if at == start.line {
            raw_offset(raw, start.col)
        } else {
            0
        };
        let to = if at == end.line {
            raw_offset(raw, end.col)
        } else {
            raw.len()
        };
        if at != start.line {
            out.push('\n');
        }
        out.push_str(&raw[from.min(to)..to]);
        line = step_line(doc, selection.side, at, true);
    }
    out
}

impl CodeViewState {
    /// A press of the primary button at `at` on `side`: in the code it places the caret (Shift
    /// extends the selection), in the line numbers it selects the line.
    pub fn press(
        &mut self,
        doc: &dyn CodeDocument,
        side: u8,
        at: TextPos,
        in_gutter: bool,
        shift: bool,
    ) {
        let extend = shift && self.selection.is_some_and(|s| s.side == side);
        if in_gutter {
            let anchor_line = if extend {
                self.selection.map_or(at.line, |s| s.anchor.line)
            } else {
                at.line
            };
            self.dragging = Some(DragMode::Lines(anchor_line));
            self.drag_lines(doc, side, anchor_line, at.line);
        } else {
            self.dragging = Some(DragMode::Text);
            self.selection = Some(match self.selection {
                Some(s) if extend => TextSelection { caret: at, ..s },
                _ => TextSelection::caret(side, at),
            });
        }
        self.reveal = false;
    }

    /// The pointer moved to `at` with the button down.
    pub fn drag_to(&mut self, doc: &dyn CodeDocument, at: TextPos) {
        match (self.dragging, self.selection) {
            (Some(DragMode::Text), Some(selection)) => {
                self.selection = Some(TextSelection {
                    caret: at,
                    ..selection
                });
            }
            (Some(DragMode::Lines(anchor)), Some(selection)) => {
                self.drag_lines(doc, selection.side, anchor, at.line);
            }
            _ => {}
        }
    }

    /// Selects the whole lines from `anchor` to `line`, line breaks included.
    fn drag_lines(&mut self, doc: &dyn CodeDocument, side: u8, anchor: u32, line: u32) {
        let after = |l: u32| {
            step_line(doc, side, l, true).map_or_else(
                || TextPos::new(l, doc.text(l).len()),
                |next| TextPos::new(next, 0),
            )
        };
        let (anchor, caret) = if line >= anchor {
            (TextPos::new(anchor, 0), after(line))
        } else {
            (after(anchor), TextPos::new(line, 0))
        };
        self.selection = Some(TextSelection {
            side,
            anchor,
            caret,
        });
    }

    /// Selects the word at `at` (a double click).
    pub fn select_word(&mut self, doc: &dyn CodeDocument, side: u8, at: TextPos) {
        let text = doc.text(at.line);
        if let Some(word) = word_at(&text, at.col) {
            self.selection = Some(TextSelection {
                side,
                anchor: TextPos::new(at.line, word.start),
                caret: TextPos::new(at.line, word.end),
            });
        }
        self.dragging = None;
    }

    /// Selects the line at `at` (a triple click).
    pub fn select_line(&mut self, doc: &dyn CodeDocument, side: u8, at: TextPos) {
        self.drag_lines(doc, side, at.line, at.line);
        self.dragging = None;
    }

    /// Selects everything on the selection's side.
    pub fn select_all(&mut self, doc: &dyn CodeDocument) {
        let side = self.selection.map_or(0, |s| s.side);
        let first = (0..doc.line_count()).find(|l| doc.on_side(side, *l));
        let last = (0..doc.line_count()).rev().find(|l| doc.on_side(side, *l));
        if let (Some(first), Some(last)) = (first, last) {
            self.selection = Some(TextSelection {
                side,
                anchor: TextPos::new(first, 0),
                caret: TextPos::new(last, doc.text(last).len()),
            });
        }
    }

    /// The selected text, when something is selected.
    pub fn selected(&self, doc: &dyn CodeDocument) -> Option<String> {
        self.selection
            .filter(|s| !s.is_empty())
            .map(|s| selected_text(doc, &s))
    }

    /// The arrow keys, Home and End move the caret (Shift extends the selection), Ctrl+A
    /// selects all and Ctrl+C copies, while the view has a caret and no text field has the
    /// keyboard. Returns the text to copy.
    pub fn handle_keys(&mut self, ui: &Ui, doc: &dyn CodeDocument) -> Option<String> {
        let selection = self.selection?;
        if ui.ctx().egui_wants_keyboard_input() {
            return None;
        }
        let (events, shift, command) = ui.input(|i| {
            (
                i.events.clone(),
                i.modifiers.shift,
                i.modifiers.command || i.modifiers.ctrl,
            )
        });
        let mut copied = None;
        for event in events {
            let key = match event {
                egui::Event::Copy => {
                    copied = self.selected(doc);
                    continue;
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if !modifiers.alt => key,
                _ => continue,
            };
            let Some(current) = self.selection else {
                break;
            };
            let caret = current.caret;
            let text = doc.text(caret.line);
            let moved = match key {
                egui::Key::A if command => {
                    self.select_all(doc);
                    continue;
                }
                egui::Key::ArrowLeft if !shift && !current.is_empty() => current.start(),
                egui::Key::ArrowRight if !shift && !current.is_empty() => current.end(),
                egui::Key::ArrowLeft => {
                    match text[..caret.col.min(text.len())].char_indices().next_back() {
                        Some((at, _)) => TextPos::new(caret.line, at),
                        None => step_line(doc, selection.side, caret.line, false)
                            .map_or(caret, |l| TextPos::new(l, doc.text(l).len())),
                    }
                }
                egui::Key::ArrowRight => {
                    match text.get(caret.col..).and_then(|rest| rest.chars().next()) {
                        Some(c) => TextPos::new(caret.line, caret.col + c.len_utf8()),
                        None => step_line(doc, selection.side, caret.line, true)
                            .map_or(caret, |l| TextPos::new(l, 0)),
                    }
                }
                egui::Key::ArrowUp | egui::Key::ArrowDown => {
                    let forward = key == egui::Key::ArrowDown;
                    let column = text[..caret.col.min(text.len())].chars().count();
                    match step_line(doc, selection.side, caret.line, forward) {
                        Some(line) => {
                            let target = doc.text(line);
                            let col = target
                                .char_indices()
                                .nth(column)
                                .map_or(target.len(), |(i, _)| i);
                            TextPos::new(line, col)
                        }
                        None if forward => TextPos::new(caret.line, text.len()),
                        None => TextPos::new(caret.line, 0),
                    }
                }
                egui::Key::Home => {
                    // To the first non-blank character, or the very start from there.
                    let indent = text.len() - text.trim_start().len();
                    TextPos::new(caret.line, if caret.col == indent { 0 } else { indent })
                }
                egui::Key::End => TextPos::new(caret.line, text.len()),
                _ => continue,
            };
            self.selection = Some(if shift {
                TextSelection {
                    caret: moved,
                    ..current
                }
            } else {
                TextSelection::caret(current.side, moved)
            });
            self.reveal = true;
        }
        copied
    }

    /// Ctrl+C alone, for a view whose other keys do something else (the Compare stream, where
    /// the arrows step through the files): the selected text, while no text field has the
    /// keyboard.
    pub fn copy_keys(&self, ui: &Ui, doc: &dyn CodeDocument) -> Option<String> {
        if self.selection.is_none() || ui.ctx().egui_wants_keyboard_input() {
            return None;
        }
        let copy = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
        copy.then(|| self.selected(doc)).flatten()
    }

    /// Fills a search just opened with the selected text, when it is part of one line.
    pub fn prefill_find(&mut self, doc: &dyn CodeDocument) {
        if std::mem::take(&mut self.find.prefill)
            && let Some(text) = self.selected(doc).filter(|t| !t.contains('\n'))
        {
            self.find.query = text;
        }
    }

    /// The text whose other occurrences are highlighted: the selection, when it is part of
    /// one line and not only whitespace. A selected whole word matches whole words only.
    /// Not while the mouse is still dragging it: each move would search the whole document
    /// again; the occurrences show when the button is released.
    pub fn occurrence_query(&self, doc: &dyn CodeDocument) -> Option<MatchKey> {
        if self.dragging.is_some() {
            return None;
        }
        let selection = self
            .selection
            .filter(|s| !s.is_empty() && s.anchor.line == s.caret.line)?;
        // The text a search of this document looks in: as written, or as drawn.
        let (text, range) = if doc.searches_as_written() {
            let raw = doc.raw(selection.caret.line);
            let range =
                raw_offset(raw, selection.start().col)..raw_offset(raw, selection.end().col);
            (Cow::Borrowed(raw), range)
        } else {
            let text = doc.text(selection.caret.line);
            let range = selection.start().col.min(text.len())..selection.end().col.min(text.len());
            (text, range)
        };
        let needle = text.get(range.clone())?;
        if needle.trim().is_empty() || needle.len() > 300 {
            return None;
        }
        Some(MatchKey {
            query: needle.to_string(),
            match_case: true,
            whole_word: word_at(&text, range.start) == Some(range),
            regex: false,
            scope: None,
        })
    }

    /// Moves the caret to match `index` of `matches` and keeps it in view.
    pub fn go_to_match(&mut self, doc: &dyn CodeDocument, matches: &MatchList, index: usize) {
        if let Some((line, range)) = matches.hits.get(index) {
            self.selection = Some(TextSelection {
                side: doc.home_side(*line),
                anchor: TextPos::new(*line, range.start),
                caret: TextPos::new(*line, range.end),
            });
            self.find.current = Some(index);
            self.reveal = true;
        }
    }

    /// Follows the matches of the search: when they change, the caret moves to the first one
    /// at or after it (as VS Code does while typing); `step` moves to the next or previous.
    pub fn follow_matches(
        &mut self,
        doc: &dyn CodeDocument,
        matches: &MatchList,
        key: &MatchKey,
        step: Option<bool>,
    ) {
        if matches.hits.is_empty() {
            self.find.current = None;
            self.find.seen = Some(key.clone());
            return;
        }
        let changed = self.find.seen.as_ref() != Some(key);
        if changed {
            self.find.seen = Some(key.clone());
            let from = self.selection.map(|s| s.start()).unwrap_or_default();
            let first = matches
                .hits
                .partition_point(|(line, range)| TextPos::new(*line, range.start) < from)
                % matches.hits.len();
            self.go_to_match(doc, matches, first);
        }
        if let Some(forward) = step {
            let count = matches.hits.len();
            let next = match self.find.current {
                Some(current) if forward => (current + 1) % count,
                Some(current) => (current + count - 1) % count,
                None => 0,
            };
            self.go_to_match(doc, matches, next);
        }
    }
}

/// What a search looks for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MatchKey {
    pub query: String,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub scope: Option<TextSelection>,
}

impl MatchKey {
    /// The regular expression it searches with, `None` when the query isn't a valid one.
    pub fn compile(&self) -> Option<regex::Regex> {
        let pattern = if self.regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        regex::RegexBuilder::new(&pattern)
            .case_insensitive(!self.match_case)
            .build()
            .ok()
    }
}

/// The most matches a search lists, as VS Code caps them.
pub const MAX_MATCHES: usize = 19_999;

/// Where a search matched, in document order, and its marks for the ruler.
#[derive(Debug, Default)]
pub struct MatchList {
    pub hits: Vec<(u32, Range<usize>)>,
    pub marks: Vec<RulerMark>,
    /// More matched than `MAX_MATCHES`.
    pub capped: bool,
    /// The query isn't a valid regular expression.
    pub invalid: bool,
}

impl MatchList {
    /// The matches on `line`.
    pub fn on_line(&self, line: u32) -> &[(u32, Range<usize>)] {
        let start = self.hits.partition_point(|(l, _)| *l < line);
        let end = self.hits.partition_point(|(l, _)| *l <= line);
        &self.hits[start..end]
    }
}

/// The matches of `key` in `doc`; `span` gives each line's place in the content, for the
/// ruler marks of `kind`.
pub fn find_all(
    doc: &dyn CodeDocument,
    key: &MatchKey,
    span: &dyn Fn(u32) -> Option<(f32, f32)>,
    kind: MarkKind,
) -> MatchList {
    let mut list = MatchList::default();
    let Some(pattern) = key.compile() else {
        list.invalid = true;
        return list;
    };
    // A plain query is in a line with its tabs expanded only where the line as written has
    // it with each run of spaces as spaces or tabs (a tab only turns into spaces): only the
    // lines with that are searched, so the others aren't copied to expand their tabs.
    let as_written = doc.searches_as_written();
    let needle = (!as_written && !key.regex && !key.query.is_empty())
        .then(|| written_form(&key.query, key.match_case))
        .flatten();
    let whole_query = needle.is_some() && !key.query.contains(char::is_whitespace);
    // As written, a plain query (one line, typed) is the same in the source as in its lines.
    let plain_as_written = as_written && !key.regex && !key.query.is_empty();
    if (whole_query || plain_as_written)
        && let Some(text) = doc.source()
    {
        find_in_source(doc, text, key, &pattern, span, kind, &mut list);
        return list;
    }
    let candidates: Box<dyn Iterator<Item = u32>> = match &needle {
        Some(needle) => Box::new(lines_holding(doc, needle).into_iter()),
        None => Box::new(0..doc.line_count()),
    };
    for line in candidates {
        if let Some(scope) = key.scope
            && (line < scope.start().line
                || line > scope.end().line
                || !doc.on_side(scope.side, line))
        {
            continue;
        }
        let text = if as_written {
            Cow::Borrowed(doc.raw(line))
        } else {
            doc.text(line)
        };
        let mut found = false;
        for hit in pattern.find_iter(&text) {
            let range = hit.range();
            if range.is_empty() {
                continue;
            }
            if key.whole_word
                && (text[..range.start]
                    .chars()
                    .next_back()
                    .is_some_and(is_word_char)
                    || text[range.end..].chars().next().is_some_and(is_word_char))
            {
                continue;
            }
            // Placed in the line as drawn, where the views and the ruler count.
            let range = if as_written {
                expanded_offset(&text, range.start)..expanded_offset(&text, range.end)
            } else {
                range
            };
            if let Some(scope) = key.scope
                && !(scope.start() <= TextPos::new(line, range.start)
                    && TextPos::new(line, range.end) <= scope.end())
            {
                continue;
            }
            if list.hits.len() == MAX_MATCHES {
                list.capped = true;
                break;
            }
            list.hits.push((line, range));
            found = true;
        }
        if found && let Some((top, bottom)) = span(line) {
            // Side by side, two lines share a row: mark it once.
            if list
                .marks
                .last()
                .is_none_or(|last| last.bottom <= top + 0.1)
            {
                push_mark(&mut list.marks, top, bottom, kind);
            }
        }
        if list.capped {
            break;
        }
    }
    list
}

/// [`find_all`] for a plain query without whitespace in a document with a source: one search
/// over its text. A match is the same in a line as written and with its tabs expanded (the
/// query has no space a tab could become, and a tab next to it is no word character either
/// way); only its place is converted.
fn find_in_source(
    doc: &dyn CodeDocument,
    text: &str,
    key: &MatchKey,
    pattern: &regex::Regex,
    span: &dyn Fn(u32) -> Option<(f32, f32)>,
    kind: MarkKind,
    list: &mut MatchList,
) {
    let count = doc.line_count();
    let mut line = 0u32;
    let mut at = 0;
    let mut marked = None;
    while at <= text.len()
        && let Some(hit) = pattern.find_at(text, at)
    {
        let next_char = hit.start() + text[hit.start()..].chars().next().map_or(1, char::len_utf8);
        // The line the match starts in: matches come in order, so the lines are walked once.
        while line + 1 < count && doc.line_range(line + 1).start <= hit.start() {
            line += 1;
        }
        let range = doc.line_range(line);
        if count == 0
            || hit.start() < range.start
            || hit.end() > range.end
            || hit.range().is_empty()
        {
            // Outside every line (a diff's header, a line's `+`), or across one's start: a
            // match may still start at the next character, inside the line.
            at = next_char;
            continue;
        }
        at = hit.end();
        let raw = &text[range.clone()];
        let (start, end) = (hit.start() - range.start, hit.end() - range.start);
        if key.whole_word
            && (raw[..start].chars().next_back().is_some_and(is_word_char)
                || raw[end..].chars().next().is_some_and(is_word_char))
        {
            continue;
        }
        let expanded = expanded_len(&raw[..start])..expanded_len(&raw[..end]);
        if let Some(scope) = key.scope
            && (!doc.on_side(scope.side, line)
                || !(scope.start() <= TextPos::new(line, expanded.start)
                    && TextPos::new(line, expanded.end) <= scope.end()))
        {
            continue;
        }
        if list.hits.len() == MAX_MATCHES {
            list.capped = true;
            break;
        }
        list.hits.push((line, expanded));
        if marked != Some(line) {
            marked = Some(line);
            if let Some((top, bottom)) = span(line)
                && list
                    .marks
                    .last()
                    .is_none_or(|last| last.bottom <= top + 0.1)
            {
                push_mark(&mut list.marks, top, bottom, kind);
            }
        }
    }
}

/// The last search of a kind and what it found, kept with a document's layout.
pub type MatchCache = Mutex<Option<(MatchKey, Arc<MatchList>)>>;

/// The matches of `key`, from `cache` when it was the last search.
pub fn cached_matches(
    cache: &MatchCache,
    key: &MatchKey,
    build: impl FnOnce() -> MatchList,
) -> Arc<MatchList> {
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((cached_key, list)) = cache.as_ref()
        && cached_key == key
    {
        return list.clone();
    }
    let list = Arc::new(build());
    *cache = Some((key.clone(), list.clone()));
    list
}

/// The highlights of one line: the matches of the search (the current one stronger), the
/// occurrences of the selection, and the selection itself on top.
pub fn line_highlights(
    out: &mut Vec<Highlight>,
    state: &CodeViewState,
    side: u8,
    line: u32,
    len: usize,
    find: Option<&MatchList>,
    occurrences: Option<&MatchList>,
) {
    if let Some(occurrences) = occurrences {
        out.extend(
            occurrences
                .on_line(line)
                .iter()
                .map(|(_, range)| Highlight {
                    range: range.clone(),
                    color: occurrence_bg(),
                }),
        );
    }
    if let Some(find) = find {
        let first = find.hits.partition_point(|(l, _)| *l < line);
        for (index, (_, range)) in find.on_line(line).iter().enumerate() {
            let current = state.find.current == Some(first + index);
            out.push(Highlight {
                range: range.clone(),
                color: find_match_bg(current),
            });
        }
    }
    if let Some(range) = state.selection.and_then(|s| s.on_line(side, line, len)) {
        out.push(Highlight {
            range,
            color: text_selection_bg(),
        });
    }
}

/// What the search bar asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindAction {
    Next,
    Previous,
    Close,
}

pub(crate) fn find_toggle(ui: &mut Ui, label: egui::RichText, active: bool, tooltip: &str) -> bool {
    let fill = if active {
        bg_selected()
    } else {
        Color32::TRANSPARENT
    };
    let color = if active { info() } else { text_secondary() };
    ui.add(
        egui::Button::new(label.font(font_small()).color(color))
            .fill(fill)
            .stroke(if active {
                Stroke::new(1.0, info())
            } else {
                Stroke::NONE
            })
            .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW))
            .min_size(vec2(22.0, 20.0)),
    )
    .on_hover_text(tooltip)
    .clicked()
}

/// The height of the strip a view that only shows text (a diff, a file's view, the merge tool's
/// A and B) keeps above its text while its find bar with this `id` is `open`: the bar and the
/// room around it, so that no line, the first one included, is ever under the bar (review
/// 2026-11-18, left open by M25). The bar as last drawn, a usual height before; 0 when closed.
pub fn find_bar_strip(ctx: &egui::Context, id: Id, open: bool) -> f32 {
    if !open {
        return 0.0;
    }
    ctx.memory(|m| m.area_rect(id))
        .map_or(38.0, |bar| bar.height() + 8.0)
}

/// `area` less the strip above its text while its find bar is open ([`find_bar_strip`]), which
/// is painted as the text's background: where the text of a view that only shows text goes.
pub fn below_find_bar(ui: &Ui, id: Id, area: Rect, open: bool) -> Rect {
    let strip = find_bar_strip(ui.ctx(), id, open)
        .min(area.height() - 20.0)
        .max(0.0);
    if strip > 0.0 {
        let above = Rect::from_min_max(area.min, pos2(area.right(), area.top() + strip));
        ui.painter()
            .rect_filled(above, 0.0, crate::theme::diff_code_bg());
    }
    Rect::from_min_max(pos2(area.left(), area.top() + strip), area.max)
}

/// How far down the view of `area` the find bar with this `id` reaches, when it is `open`: 0
/// before its first frame and when closed.
pub fn find_bar_cover(ctx: &egui::Context, id: Id, area: Rect, open: bool) -> f32 {
    if !open {
        return 0.0;
    }
    ctx.memory(|m| m.area_rect(id))
        .map_or(0.0, |bar| (bar.bottom() - area.top() + 2.0).max(0.0))
}

/// The query's text field in the find bar with this `id`.
pub fn find_query_id(id: Id) -> Id {
    id.with("query")
}

/// The Ctrl+F bar, at the top right of `area`: the query, match case, whole word and regular
/// expression toggles, "N of M", previous and next, find in selection, close.
pub fn find_bar(
    ui: &mut Ui,
    id: Id,
    area: Rect,
    state: &mut CodeViewState,
    matches: Option<&MatchList>,
) -> Option<FindAction> {
    let mut action = None;
    let width = 430.0_f32.min(area.width() - 8.0);
    let pos = pos2(area.right() - width - 6.0, area.top() + 4.0);
    egui::Area::new(id)
        .fixed_pos(pos)
        .order(egui::Order::Foreground)
        .constrain_to(area)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(chrome())
                .stroke(Stroke::new(1.0, border()))
                .corner_radius(CornerRadius::same(4))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 2],
                    blur: 8,
                    spread: 0,
                    color: Color32::from_black_alpha(90),
                })
                .inner_margin(egui::Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.set_width(width - 12.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let invalid = matches.is_some_and(|m| m.invalid);
                        let edit = egui::TextEdit::singleline(&mut state.find.query)
                            .hint_text("Find")
                            .desired_width((width - 260.0).max(60.0))
                            .text_color(if invalid { danger() } else { text_primary() })
                            .id(find_query_id(id));
                        let response = ui.add(edit);
                        if state.find.focus {
                            response.request_focus();
                            state.find.focus = false;
                        }
                        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            let back = ui.input(|i| i.modifiers.shift);
                            action = Some(if back {
                                FindAction::Previous
                            } else {
                                FindAction::Next
                            });
                            response.request_focus();
                        }
                        if find_toggle(
                            ui,
                            egui::RichText::new("Aa"),
                            state.find.match_case,
                            "Match Case",
                        ) {
                            state.find.match_case = !state.find.match_case;
                        }
                        if find_toggle(
                            ui,
                            egui::RichText::new("ab").underline(),
                            state.find.whole_word,
                            "Match Whole Word",
                        ) {
                            state.find.whole_word = !state.find.whole_word;
                        }
                        if find_toggle(
                            ui,
                            egui::RichText::new(".*"),
                            state.find.regex,
                            "Use Regular Expression",
                        ) {
                            state.find.regex = !state.find.regex;
                        }
                        let count = match matches {
                            _ if state.find.query.is_empty() => "No results".to_string(),
                            None => String::new(),
                            Some(m) if m.invalid => "Invalid".to_string(),
                            Some(m) if m.hits.is_empty() => "No results".to_string(),
                            Some(m) => {
                                let total = if m.capped {
                                    format!("{}+", m.hits.len())
                                } else {
                                    m.hits.len().to_string()
                                };
                                match state.find.current {
                                    Some(current) => format!("{} of {}", current + 1, total),
                                    None => format!("? of {total}"),
                                }
                            }
                        };
                        let no_results = matches.is_none_or(|m| m.hits.is_empty())
                            && !state.find.query.is_empty();
                        ui.add_sized(
                            vec2(72.0, 20.0),
                            egui::Label::new(
                                egui::RichText::new(count)
                                    .font(font_small())
                                    .color(if no_results { danger() } else { text_dim() }),
                            ),
                        );
                        match crate::toolbar::arrow_steps(
                            ui,
                            12.0,
                            true,
                            "Previous Match (Shift+Enter)",
                            "Next Match (Enter)",
                        ) {
                            Some(true) => action = Some(FindAction::Next),
                            Some(false) => action = Some(FindAction::Previous),
                            None => {}
                        }
                        let scoped = state.find.in_selection.is_some();
                        if !state.find.no_selection
                            && crate::icons::codicon_icon_toggle_button(
                                ui,
                                crate::icons::Codicon::Selection,
                                12.0,
                                scoped,
                                "Find in Selection",
                            )
                            .clicked()
                        {
                            state.find.in_selection = if scoped {
                                None
                            } else {
                                state.selection.filter(|s| !s.is_empty())
                            };
                        }
                        if crate::icons::codicon_icon_button(
                            ui,
                            crate::icons::Codicon::Close,
                            12.0,
                            "Close (Esc)",
                        )
                        .clicked()
                        {
                            action = Some(FindAction::Close);
                        }
                    });
                });
        });
    if action == Some(FindAction::Close) {
        state.find.open = false;
        state.find.in_selection = None;
    }
    action
}

/// Scrolls `pending` so that the content from `top` to `bottom` is in a view `view_h` tall
/// scrolled to `offset`.
///
/// `cover` is the height the find bar takes at the top of the view ([`find_bar_cover`]): a
/// match is shown below it, never under it (review 2026-11-18, M25).
pub fn reveal_offset(top: f32, bottom: f32, offset: f32, view_h: f32, cover: f32) -> Option<f32> {
    let margin = 2.0 * editor_row_height();
    if top < offset + cover {
        Some((top - cover - margin).max(0.0))
    } else if bottom > offset + view_h {
        Some(bottom - view_h + margin)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str, cols: usize) -> Vec<&str> {
        let mut out = Vec::new();
        for_each_wrapped_row(text, cols, |r| out.push(&text[r]));
        out
    }

    #[test]
    fn wraps_after_spaces_and_cuts_long_words() {
        assert_eq!(rows("short", 10), ["short"]);
        assert_eq!(rows("short", 0), ["short"]);
        assert_eq!(rows("", 10), [""]);
        assert_eq!(
            rows("let value = compute(a, b);", 12),
            ["let value = ", "compute(a, ", "b);"]
        );
        assert_eq!(rows("abcdefghijklmnop", 6), ["abcdef", "ghijkl", "mnop"]);
        assert_eq!(wrapped_row_count("abcdefghijklmnop", 6), 3);
        // Columns are characters, not bytes.
        assert_eq!(rows("àèìòù àèìòù", 6), ["àèìòù ", "àèìòù"]);
        for text in [
            "a b c d e f g h i j k",
            "xxxxxxxxxxxxxxxxxxxxxxxxx yy",
            "    indented line here",
        ] {
            let joined: String = rows(text, 7).concat();
            assert_eq!(joined, text, "rows cover the text");
            assert!(rows(text, 7).iter().all(|r| r.chars().count() <= 7));
        }
    }

    struct Lines(Vec<&'static str>);

    impl CodeDocument for Lines {
        fn line_count(&self) -> u32 {
            self.0.len() as u32
        }
        fn text(&self, line: u32) -> Cow<'_, str> {
            Cow::Borrowed(self.0[line as usize])
        }
        fn raw(&self, line: u32) -> &str {
            self.0[line as usize]
        }
        fn on_side(&self, _side: u8, _line: u32) -> bool {
            true
        }
        fn home_side(&self, _line: u32) -> u8 {
            0
        }
    }

    /// Lines whose tabs are expanded as the views expand them.
    struct Tabbed(Vec<&'static str>);

    impl CodeDocument for Tabbed {
        fn line_count(&self) -> u32 {
            self.0.len() as u32
        }
        fn text(&self, line: u32) -> Cow<'_, str> {
            expand_tabs(self.0[line as usize])
        }
        fn raw(&self, line: u32) -> &str {
            self.0[line as usize]
        }
        fn on_side(&self, _side: u8, _line: u32) -> bool {
            true
        }
        fn home_side(&self, _line: u32) -> u8 {
            0
        }
    }

    #[test]
    fn a_selection_left_from_another_text_is_fitted_to_this_one() {
        let doc = Lines(vec!["èèèè", "ascii"]);
        let mut view = CodeViewState {
            selection: Some(TextSelection {
                side: 0,
                anchor: TextPos::new(0, 3),
                caret: TextPos::new(1, 40),
            }),
            ..Default::default()
        };
        view.fit_to(&doc);
        let fitted = view.selection.expect("still inside");
        assert_eq!(
            fitted.anchor,
            TextPos::new(0, 2),
            "back to the start of 'è'"
        );
        assert_eq!(fitted.caret, TextPos::new(1, 5), "the end of the line");

        view.selection = Some(TextSelection::caret(0, TextPos::new(2, 0)));
        view.find.in_selection = Some(TextSelection::caret(0, TextPos::new(9, 1)));
        view.fit_to(&doc);
        assert_eq!(view.selection, None, "past the last line");
        assert_eq!(view.find.in_selection, None);
    }

    #[test]
    fn a_search_finds_what_the_expanded_lines_hold_however_it_skips_lines() {
        let doc = Tabbed(vec![
            "\tlet Total = 1;",
            "a\tb",
            "a    b",
            "total\tsum",
            "nothing here",
            "x total y",
        ]);
        let span = |line: u32| Some((line as f32 * 20.0, line as f32 * 20.0 + 20.0));
        // Each line searched in full, the way a search worked before skipping lines.
        let every_line = |key: &MatchKey| {
            let pattern = key.compile().unwrap();
            let mut hits = Vec::new();
            for line in 0..doc.line_count() {
                let text = doc.text(line);
                for hit in pattern.find_iter(&text) {
                    let range = hit.range();
                    let word = |c: Option<char>| c.is_some_and(is_word_char);
                    if !key.whole_word
                        || (!word(text[..range.start].chars().next_back())
                            && !word(text[range.end..].chars().next()))
                    {
                        hits.push((line, range));
                    }
                }
            }
            hits
        };
        for (query, match_case, whole_word, regex) in [
            ("total", false, false, false),
            ("Total", true, false, false),
            ("total", false, true, false),
            ("a    b", true, false, false),
            ("    let", true, false, false),
            ("total    sum", false, false, false),
            ("  ", true, false, false),
            ("t.t", false, false, true),
        ] {
            let key = MatchKey {
                query: query.into(),
                match_case,
                whole_word,
                regex,
                scope: None,
            };
            let found = find_all(&doc, &key, &span, MarkKind::FindMatch);
            assert_eq!(found.hits, every_line(&key), "{query:?}");
        }
        // A tab expands into what a query with spaces finds.
        let key = MatchKey {
            query: "a   b".into(),
            match_case: true,
            whole_word: false,
            regex: false,
            scope: None,
        };
        assert_eq!(
            find_all(&doc, &key, &span, MarkKind::FindMatch).hits,
            [(1, 0..5)]
        );
    }

    /// Lines as slices of one text, each after a one-character prefix that is not part of
    /// it (as a diff's `+`), with a header line of the text that is no line at all.
    struct Prefixed {
        text: String,
        ranges: Vec<Range<usize>>,
    }

    impl Prefixed {
        fn new(header: &str, lines: &[&str]) -> Self {
            let mut text = format!("{header}\n");
            let mut ranges = Vec::new();
            for line in lines {
                text.push('+');
                ranges.push(text.len()..text.len() + line.len());
                text.push_str(line);
                text.push('\n');
            }
            Prefixed { text, ranges }
        }
    }

    impl CodeDocument for Prefixed {
        fn line_count(&self) -> u32 {
            self.ranges.len() as u32
        }
        fn text(&self, line: u32) -> Cow<'_, str> {
            expand_tabs(self.raw(line))
        }
        fn raw(&self, line: u32) -> &str {
            &self.text[self.ranges[line as usize].clone()]
        }
        fn on_side(&self, _side: u8, _line: u32) -> bool {
            true
        }
        fn home_side(&self, _line: u32) -> u8 {
            0
        }
        fn source(&self) -> Option<&str> {
            Some(&self.text)
        }
        fn line_range(&self, line: u32) -> Range<usize> {
            self.ranges[line as usize].clone()
        }
    }

    #[test]
    fn a_search_over_the_whole_text_finds_what_a_search_line_by_line_finds() {
        let lines = [
            "+x total",
            "",
            "Totalé\ttotal",
            "nothing",
            "+x",
            "àtotal",
            "total",
            "x-x-",
            "\tx\ttotal x",
        ];
        let with_text = Prefixed::new("total header +x", &lines);
        // The same lines, searched one by one.
        let one_by_one = Tabbed(lines.to_vec());
        let span = |line: u32| Some((line as f32 * 20.0, line as f32 * 20.0 + 20.0));
        for (query, match_case, whole_word) in [
            ("total", false, false),
            ("total", true, true),
            ("+x", true, false),
            ("x", true, true),
            ("É  total", false, false),
            ("é\ttotal", false, false),
            ("-x-", true, false),
            ("zzz", false, false),
        ] {
            let key = MatchKey {
                query: query.into(),
                match_case,
                whole_word,
                regex: false,
                scope: None,
            };
            let found = find_all(&with_text, &key, &span, MarkKind::FindMatch);
            let expected = find_all(&one_by_one, &key, &span, MarkKind::FindMatch);
            assert_eq!(found.hits, expected.hits, "{query:?}");
            assert!(
                !found.hits.is_empty() || ["zzz", "é\ttotal"].contains(&query),
                "{query:?} is found"
            );
        }
        // Find in selection: from inside line 2 to inside line 8.
        let scope = Some(TextSelection {
            side: 0,
            anchor: TextPos::new(2, 3),
            caret: TextPos::new(8, 9),
        });
        let key = MatchKey {
            query: "total".into(),
            match_case: false,
            whole_word: false,
            regex: false,
            scope,
        };
        let found = find_all(&with_text, &key, &span, MarkKind::FindMatch);
        assert_eq!(
            found.hits,
            find_all(&one_by_one, &key, &span, MarkKind::FindMatch).hits
        );
        assert_eq!(
            found.hits.first(),
            Some(&(2, 9..14)),
            "the first one, before the scope, is left out"
        );
    }

    #[test]
    fn occurrences_are_looked_for_once_the_drag_ends() {
        let doc = Lines(vec!["value = 1", "other = value"]);
        let mut state = CodeViewState {
            selection: Some(TextSelection {
                side: 0,
                anchor: TextPos::new(0, 0),
                caret: TextPos::new(0, 5),
            }),
            dragging: Some(DragMode::Text),
            ..Default::default()
        };
        assert_eq!(
            state.occurrence_query(&doc),
            None,
            "not on every move of a drag"
        );
        state.dragging = None;
        let key = state.occurrence_query(&doc).expect("a query once released");
        assert_eq!(key.query, "value");
        assert!(key.whole_word);
    }

    #[test]
    fn finds_the_word_under_a_position_and_its_whole_word_occurrences() {
        let text = "let total = sub_total + total2 + total;";
        assert_eq!(word_at(text, 6), Some(4..9));
        assert_eq!(word_at(text, 9), Some(4..9), "just after the word");
        assert_eq!(word_at(text, 10), None);
        assert_eq!(&text[word_at(text, 14).unwrap()], "sub_total");
        let found: Vec<_> = word_occurrences(text, "total").collect();
        assert_eq!(found, vec![4..9, 33..38]);
        assert!(contains_word(text, "total2"));
        assert!(!contains_word(text, "tota"));
        assert!(!contains_word(text, ""));
    }

    #[test]
    fn ruler_marks_join_when_they_continue() {
        let mut marks = Vec::new();
        push_mark(&mut marks, 0.0, 22.0, MarkKind::Added);
        push_mark(&mut marks, 22.0, 44.0, MarkKind::Added);
        push_mark(&mut marks, 44.0, 66.0, MarkKind::Removed);
        push_mark(&mut marks, 100.0, 122.0, MarkKind::Removed);
        assert_eq!(
            marks,
            vec![
                RulerMark {
                    top: 0.0,
                    bottom: 44.0,
                    kind: MarkKind::Added
                },
                RulerMark {
                    top: 44.0,
                    bottom: 66.0,
                    kind: MarkKind::Removed
                },
                RulerMark {
                    top: 100.0,
                    bottom: 122.0,
                    kind: MarkKind::Removed
                },
            ]
        );
    }
}
