//! Pieces the diff viewer and the file viewer share: wrapping long lines, painting a line with
//! highlighted ranges, finding the word under the pointer and its occurrences, the overview
//! ruler beside the code and the horizontal slide bar under it.

use crate::theme::*;
use egui::epaint::text::cursor::CCursor;
use egui::{
    Color32, CornerRadius, CursorIcon, Id, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2,
};
use std::ops::Range;
use std::sync::Arc;

/// Width of the overview ruler at the right of a code view.
pub const RULER_W: f32 = 14.0;
/// Height of the horizontal slide bar under a code view.
pub const SLIDE_BAR_H: f32 = 14.0;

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
pub fn word_occurrences<'a>(
    text: &'a str,
    word: &'a str,
) -> impl Iterator<Item = Range<usize>> + 'a {
    text.match_indices(word).filter_map(move |(at, _)| {
        let end = at + word.len();
        let clear_before = !text[..at].chars().next_back().is_some_and(is_word_char);
        let clear_after = !text[end..].chars().next().is_some_and(is_word_char);
        (clear_before && clear_after).then_some(at..end)
    })
}

/// Whether `word` occurs in `text` as a whole word.
pub fn contains_word(text: &str, word: &str) -> bool {
    !word.is_empty() && word_occurrences(text, word).next().is_some()
}

/// Background of the occurrences of the double-clicked word.
pub fn occurrence_bg() -> Color32 {
    let c = warning();
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 56)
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
        let galley = painter.layout_no_wrap(row_text.to_string(), font_editor(), line.color);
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
            let right = if fill { clip.right() } else { x_at(end) };
            let rect =
                Rect::from_min_max(pos2(x_at(start), top + 1.0), pos2(right, top + row_h - 1.0));
            painter.rect_filled(rect, CornerRadius::same(2), highlight.color);
        }
        let y = top + (row_h - galley.size().y) * 0.5;
        painter.galley(pos2(line.x, y), galley, line.color);
    });
}

/// The byte of `line.text` under `pos`, if `pos` is on its text.
pub fn byte_at_pos(painter: &Painter, row_h: f32, line: &CodeLine, pos: Pos2) -> Option<usize> {
    let wanted = ((pos.y - line.top) / row_h).floor();
    if wanted < 0.0 {
        return None;
    }
    let (mut index, mut found) = (0, None);
    for_each_wrapped_row(line.text, line.wrap, |range| {
        if index == wanted as usize {
            found = Some(range);
        }
        index += 1;
    });
    let range = found?;
    let row_text = &line.text[range.clone()];
    let galley = painter.layout_no_wrap(row_text.to_string(), font_editor(), line.color);
    if pos.x < line.x || pos.x > line.x + galley.size().x {
        return None;
    }
    let chars = galley
        .cursor_from_pos(vec2(pos.x - line.x, galley.size().y * 0.5))
        .index
        .0;
    Some(
        range.start
            + row_text
                .char_indices()
                .nth(chars)
                .map_or(row_text.len(), |(i, _)| i),
    )
}

/// What a mark in the overview ruler stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
    Added,
    Removed,
    /// A side-by-side row with a removed line next to an added one.
    Modified,
    Occurrence,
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

/// Paints the overview ruler in `rect`: the changes and the occurrences of the double-clicked
/// word over the whole content, the line of the cursor and the part in view. Clicking moves
/// the view there, dragging the view's slider scrolls. Returns the offset to scroll to.
pub fn overview_ruler(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    view: &RulerView,
    marks: &[RulerMark],
    occurrences: &[RulerMark],
    cursor: Option<Range<f32>>,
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

    let changes_lane = (rect.left() + 2.0, rect.left() + 8.0);
    let occurrence_lane = (rect.left() + 8.0, rect.right() - 1.0);
    // Thousands of marks fall on a few hundred pixels: draw each pixel row once per kind.
    let paint_marks = |marks: &[RulerMark]| {
        let mut pending: Option<(f32, f32, MarkKind)> = None;
        let flush = |(top, bottom, kind): (f32, f32, MarkKind)| {
            let bottom = bottom.max(top + 2.0);
            let fill = |(left, right): (f32, f32), color| {
                painter.rect_filled(
                    Rect::from_min_max(pos2(left, top), pos2(right, bottom)),
                    CornerRadius::ZERO,
                    color,
                );
            };
            match kind {
                MarkKind::Added => fill(changes_lane, diff_add()),
                MarkKind::Removed => fill(changes_lane, diff_del()),
                MarkKind::Modified => {
                    let middle = (changes_lane.0 + changes_lane.1) * 0.5;
                    fill((changes_lane.0, middle), diff_del());
                    fill((middle, changes_lane.1), diff_add());
                }
                MarkKind::Occurrence => fill(occurrence_lane, warning()),
            }
        };
        for mark in marks {
            let (top, bottom) = (to_y(mark.top).floor(), to_y(mark.bottom));
            match pending {
                Some((p_top, p_bottom, kind))
                    if kind == mark.kind && top <= p_bottom.max(p_top + 2.0) =>
                {
                    pending = Some((p_top, p_bottom.max(bottom), kind));
                }
                _ => {
                    if let Some(done) = pending.take() {
                        flush(done);
                    }
                    pending = Some((top, bottom, mark.kind));
                }
            }
        }
        if let Some(done) = pending {
            flush(done);
        }
    };
    paint_marks(marks);
    paint_marks(occurrences);

    if let Some(cursor) = cursor {
        let y = to_y((cursor.start + cursor.end) * 0.5);
        painter.line_segment(
            [pos2(rect.left() + 1.0, y), pos2(rect.right(), y)],
            Stroke::new(2.0, text_bright()),
        );
    }

    let response = ui.interact(rect, id, Sense::click_and_drag());
    let slider = Rect::from_min_max(
        pos2(rect.left() + 1.0, to_y(view.offset)),
        pos2(
            rect.right(),
            to_y(view.offset + view.view_h).max(to_y(view.offset) + 8.0),
        ),
    );
    let drag_id = id.with("drag_from_slider");
    let mut new_offset = None;
    if response.drag_started() || response.clicked() {
        let on_slider = response
            .interact_pointer_pos()
            .is_some_and(|p| slider.contains(p));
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
            32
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
        CornerRadius::same(3),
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
                ui.close();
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
                            ui.close();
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

/// A few derived views of the documents on screen, kept between frames: at most `CAPACITY`, the
/// least recently used one dropped first, so a long comparison doesn't keep one per file.
pub fn cached<T: Send + Sync + 'static>(
    ui: &Ui,
    id: Id,
    valid: impl Fn(&T) -> bool,
    build: impl FnOnce() -> T,
) -> Arc<T> {
    const CAPACITY: usize = 16;
    type Entries<T> = Arc<std::sync::Mutex<Vec<(Id, Arc<T>)>>>;
    let slot = Id::unique(("code_view_cache", std::any::type_name::<T>()));
    let entries: Entries<T> =
        ui.data_mut(|d| d.get_temp_mut_or_default::<Entries<T>>(slot).clone());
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
    value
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
