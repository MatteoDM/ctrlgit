//! Text that fits the room it is given. Names in a Git client (branches, tags, paths, people)
//! have no length limit, so every piece of variable text goes through one of these rules:
//!
//! - **One line, shortened**: [`elided`] / [`paint_elided`] cut the text with "…" to a width;
//!   a widget built on them shows the full text on hover.
//! - **Paths**: [`paint_path`] keeps the file's name whole and shortens the folders before it.
//! - **Title and tail**: [`paint_title_and_tail`] gives a title its room, then what is left to
//!   the rest of the text.
//! - **Chips**: [`chip`] never wraps inside; in a wrapping row it moves whole to the next line,
//!   and a chip wider than the row is shortened to the row's width.
//! - **Trailing controls first**: [`row_with_trailing`] lays out the buttons on the right before
//!   the text on the left, which then gets only the width that is left.
//!
//! `e2e_layout_survives_very_long_names` checks the whole window for text drawn over other text
//! or squeezed into a narrow column.

use crate::icons::{Codicon, paint_codicon};
use egui::text::{LayoutJob, TextWrapping};
use egui::{Color32, CornerRadius, FontId, Galley, Response, Sense, Stroke, Ui, vec2};
use std::sync::Arc;

/// `text` laid out on one line no wider than `max_width`, cut with "…" when it is longer.
pub fn elided(ui: &Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> Arc<Galley> {
    elided_with(ui.painter(), text, font, color, max_width)
}

/// [`elided`] for code that paints with a [`egui::Painter`].
pub fn elided_with(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), egui::TextFormat::simple(font, color));
    job.wrap = TextWrapping {
        max_width: max_width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

/// Width of `text` on one line, unshortened.
pub fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size()
        .x
}

/// `text` cut with "…" at its end to fit `max_width` in `font`, for a widget that takes a string
/// (a button naming a branch): unchanged when it fits. A few layouts of short strings, which
/// egui's galley cache keeps from one frame to the next.
pub fn shortened(ui: &Ui, text: &str, font: FontId, max_width: f32) -> String {
    if text_width(ui, text, font.clone()) <= max_width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |n: usize| chars[..n].iter().collect::<String>() + "…";
    // The longest start of `text` that fits with "…" after it.
    let (mut fits, mut too_long) = (0, chars.len());
    while too_long - fits > 1 {
        let mid = (fits + too_long) / 2;
        if text_width(ui, &cut(mid), font.clone()) <= max_width {
            fits = mid;
        } else {
            too_long = mid;
        }
    }
    cut(fits)
}

/// The width a button needs around a label `label_width` wide: its padding and its outline.
pub fn button_width(ui: &Ui, label_width: f32) -> f32 {
    label_width + 2.0 * ui.spacing().button_padding.x + 2.0
}

/// Paints `text` on one line within `max_width`, shortened with "…" when longer. `anchor` is the
/// left edge (`align` [`egui::Align::Min`]) or the right edge ([`egui::Align::Max`]), and the
/// vertical centre. Columns of painted rows (the graph) use it instead of clipping, which cuts
/// characters in half.
pub fn paint_elided(
    painter: &egui::Painter,
    anchor: egui::Pos2,
    align: egui::Align,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) {
    if max_width < 6.0 || text.is_empty() {
        return;
    }
    let galley = elided_with(painter, text, font, color, max_width);
    let x = match align {
        egui::Align::Max => anchor.x - galley.size().x,
        _ => anchor.x,
    };
    painter.galley(
        egui::pos2(x, anchor.y - galley.size().y / 2.0),
        galley,
        color,
    );
}

/// [`paint_elided`] left-aligned at `anchor`, as wide as the painter's clip rect allows: the
/// drop-in for `clipped_painter.text(anchor, Align2::LEFT_CENTER, ...)`, which cuts characters.
pub fn paint_elided_clipped(
    painter: &egui::Painter,
    anchor: egui::Pos2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let max_width = painter.clip_rect().right() - anchor.x;
    paint_elided(
        painter,
        anchor,
        egui::Align::Min,
        text,
        font,
        color,
        max_width,
    );
}

/// A name followed by a small suffix such as a count, "name (3)": the suffix always shows, right
/// after the name, and the name is shortened with "…" to leave it room before `right`. A suffix
/// too wide for that (a submodule's "modified content, untracked content" in a narrow list)
/// leaves the name up to half the room and is itself shortened in the rest, never dropped.
#[allow(clippy::too_many_arguments)]
pub fn paint_name_and_suffix(
    painter: &egui::Painter,
    left: f32,
    center_y: f32,
    right: f32,
    name: &str,
    font: FontId,
    color: Color32,
    suffix: &str,
    suffix_font: FontId,
    suffix_color: Color32,
) {
    const GAP: f32 = 6.0;
    let suffix_galley =
        painter.layout_no_wrap(suffix.to_owned(), suffix_font.clone(), suffix_color);
    let name_room = right - left - suffix_galley.size().x - GAP;
    if name_room < 12.0 {
        let room = right - left;
        if room < 6.0 {
            return;
        }
        let name_galley = elided_with(painter, name, font, color, (room / 2.0).max(12.0).min(room));
        let suffix_left = left + name_galley.size().x + GAP;
        painter.galley(
            egui::pos2(left, center_y - name_galley.size().y / 2.0),
            name_galley,
            color,
        );
        paint_elided(
            painter,
            egui::pos2(suffix_left, center_y),
            egui::Align::Min,
            suffix,
            suffix_font,
            suffix_color,
            right - suffix_left,
        );
        return;
    }
    let name_galley = elided_with(painter, name, font, color, name_room);
    let name_width = name_galley.size().x;
    painter.galley(
        egui::pos2(left, center_y - name_galley.size().y / 2.0),
        name_galley,
        color,
    );
    let suffix_pos = egui::pos2(
        left + name_width + GAP,
        center_y - suffix_galley.size().y / 2.0,
    );
    painter.galley(suffix_pos, suffix_galley, suffix_color);
}

/// The folders of a path as a file list shows it and the file's name, whole: the name of a
/// rename or a copy (`old → new`) is the new one.
pub fn split_path(path: &str) -> (&str, &str) {
    let name_start = match (path.rfind('/'), path.rfind(" → ")) {
        (Some(slash), Some(arrow)) => (slash + 1).max(arrow + " → ".len()),
        (Some(slash), None) => slash + 1,
        (None, Some(arrow)) => arrow + " → ".len(),
        (None, None) => 0,
    };
    path.split_at(name_start)
}

/// Paints `path` on one line from `left`: the folders in `folder_color`, the file's name in
/// `name_color`. When it is wider than `max_width` the folders are cut with "…" as far as they
/// reach and the name stays whole; a name too long by itself is cut too. Returns whether it
/// was shortened, for the row to show the whole path on hover.
#[allow(clippy::too_many_arguments)]
pub fn paint_path(
    painter: &egui::Painter,
    left: f32,
    center_y: f32,
    max_width: f32,
    path: &str,
    font: FontId,
    folder_color: Color32,
    name_color: Color32,
) -> bool {
    if max_width < 6.0 || path.is_empty() {
        return false;
    }
    let (folders, name) = split_path(path);
    let line = |galley: Arc<Galley>, x: f32, color: Color32| {
        painter.galley(
            egui::pos2(x, center_y - galley.size().y / 2.0),
            galley,
            color,
        );
    };
    let full = painter.layout_no_wrap(folders.to_owned(), font.clone(), folder_color);
    let name_galley = painter.layout_no_wrap(name.to_owned(), font.clone(), name_color);
    if full.size().x + name_galley.size().x <= max_width {
        let name_left = left + full.size().x;
        line(full, left, folder_color);
        line(name_galley, name_left, name_color);
        return false;
    }
    // "…/" stays with the name, so what is left of the folders reads as a cut path.
    let slash = if folders.ends_with('/') { "/" } else { "" };
    let slash_galley = painter.layout_no_wrap(slash.to_owned(), font.clone(), folder_color);
    let ellipsis = painter
        .layout_no_wrap("…".to_owned(), font.clone(), folder_color)
        .size()
        .x;
    let folders_room = max_width - name_galley.size().x - slash_galley.size().x;
    if folders_room < ellipsis {
        line(
            elided_with(painter, name, font, name_color, max_width),
            left,
            name_color,
        );
        return true;
    }
    let cut = elided_with(
        painter,
        folders.trim_end_matches('/'),
        font,
        folder_color,
        folders_room,
    );
    let slash_left = left + cut.size().x;
    let name_left = slash_left + slash_galley.size().x;
    line(cut, left, folder_color);
    line(slash_galley, slash_left, folder_color);
    line(name_galley, name_left, name_color);
    true
}

/// [`paint_path`] as a widget no wider than `max_width` that shows the whole path on hover.
pub fn path_label(
    ui: &mut Ui,
    path: &str,
    font: FontId,
    folder_color: Color32,
    name_color: Color32,
    max_width: f32,
) -> Response {
    let full = ui
        .painter()
        .layout_no_wrap(path.to_owned(), font.clone(), name_color)
        .size();
    let (rect, response) =
        ui.allocate_exact_size(vec2((full.x + 1.0).min(max_width), full.y), Sense::hover());
    paint_path(
        ui.painter(),
        rect.left(),
        rect.center().y,
        rect.width(),
        path,
        font,
        folder_color,
        name_color,
    );
    response
}

/// A title and, after it in a quieter colour, the rest of its text, as the graph lists commits:
/// the title takes the room it needs and the tail what is left of it before `right`, when that
/// is enough to read something.
#[allow(clippy::too_many_arguments)]
pub fn paint_title_and_tail(
    painter: &egui::Painter,
    left: f32,
    center_y: f32,
    right: f32,
    title: &str,
    tail: &str,
    font: FontId,
    title_color: Color32,
    tail_color: Color32,
) {
    const GAP: f32 = 8.0;
    const MIN_TAIL: f32 = 24.0;
    if right - left < 6.0 {
        return;
    }
    let title_galley = elided_with(painter, title, font.clone(), title_color, right - left);
    let tail_left = left + title_galley.size().x + GAP;
    painter.galley(
        egui::pos2(left, center_y - title_galley.size().y / 2.0),
        title_galley,
        title_color,
    );
    if right - tail_left >= MIN_TAIL {
        paint_elided(
            painter,
            egui::pos2(tail_left, center_y),
            egui::Align::Min,
            tail,
            font,
            tail_color,
            right - tail_left,
        );
    }
}

const CHIP_PAD_X: f32 = 5.0;
const CHIP_ICON: f32 = 11.0;
const CHIP_GAP: f32 = 3.0;

/// A tinted chip with an icon and a name (branch, remote branch, tag). It stays on one line: in
/// a wrapping row it moves to the next line when it doesn't fit, and when it is wider than the
/// whole row its name is shortened with "…" (the full name shows on hover).
pub fn chip(ui: &mut Ui, icon: Codicon, text: &str, color: Color32, font: FontId) -> Response {
    let row_width = ui.max_rect().width().max(40.0);
    if let Some(response) = chip_within(ui, Some(icon), text, color, font, row_width) {
        return response;
    }
    // No room for even a short name: the icon alone, the name on hover.
    let (rect, response) = ui.allocate_exact_size(
        vec2(CHIP_ICON + CHIP_PAD_X * 2.0, CHIP_ICON + 2.0),
        Sense::hover(),
    );
    if ui.is_rect_visible(rect) {
        let icon_rect = egui::Rect::from_center_size(rect.center(), vec2(CHIP_ICON, CHIP_ICON));
        paint_codicon(ui.painter(), icon_rect, icon, color);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    response.on_hover_text(text)
}

/// A chip no wider than `max_width`, its name shortened to fit; `None` (nothing drawn) when
/// even a shortened name would not be readable there.
pub fn chip_within(
    ui: &mut Ui,
    icon: Option<Codicon>,
    text: &str,
    color: Color32,
    font: FontId,
    max_width: f32,
) -> Option<Response> {
    let icon_room = if icon.is_some() {
        CHIP_ICON + CHIP_GAP
    } else {
        0.0
    };
    let chrome = CHIP_PAD_X * 2.0 + icon_room;
    let full = text_width(ui, text, font.clone());
    let text_room = (max_width - chrome).min(full);
    if text_room < 24.0_f32.min(full) {
        return None;
    }
    let galley = elided(ui, text, font, color, text_room + 0.5);
    let height = galley.size().y.max(CHIP_ICON) + 2.0;
    let (rect, response) =
        ui.allocate_exact_size(vec2(chrome + galley.size().x, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            CornerRadius::same(crate::theme::RADIUS_ROW),
            color.linear_multiply(0.14),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(crate::theme::RADIUS_ROW),
            Stroke::new(1.0, color.linear_multiply(0.7)),
            egui::epaint::StrokeKind::Inside,
        );
        let mut text_left = rect.left() + CHIP_PAD_X;
        if let Some(icon) = icon {
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(text_left + CHIP_ICON / 2.0, rect.center().y),
                vec2(CHIP_ICON, CHIP_ICON),
            );
            paint_codicon(painter, icon_rect, icon, color);
            text_left = icon_rect.right() + CHIP_GAP;
        }
        let text_pos = egui::pos2(text_left, rect.center().y - galley.size().y / 2.0);
        painter.galley(text_pos, galley.clone(), color);
    }
    let shortened = galley.size().x + 0.5 < full;
    let response = if shortened {
        response.on_hover_text(text)
    } else {
        response
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    Some(response)
}

/// The word on the mark of a service not yet tried with a real account.
pub const PREVIEW: &str = "Preview";

/// The *Preview* mark of a service not yet tried with a real account, `note` on hover.
pub fn preview_badge(ui: &mut Ui, note: &str) -> Response {
    let font = crate::theme::font_small();
    let response = match chip_within(ui, None, PREVIEW, crate::theme::warning(), font, 200.0) {
        Some(response) => response,
        None => ui.label(PREVIEW),
    };
    response.on_hover_text(note)
}

/// [`preview_badge`] painted with its right edge at `right`, centred on `center_y`, for a row
/// drawn by hand. Returns where it is, for its tooltip.
pub fn paint_preview_badge(
    ui: &Ui,
    painter: &egui::Painter,
    right: f32,
    center_y: f32,
) -> egui::Rect {
    let color = crate::theme::warning();
    let galley = elided(
        ui,
        PREVIEW,
        crate::theme::font_small(),
        color,
        f32::INFINITY,
    );
    let size = vec2(galley.size().x + CHIP_PAD_X * 2.0, galley.size().y + 2.0);
    let rect = egui::Rect::from_min_size(egui::pos2(right - size.x, center_y - size.y / 2.0), size);
    painter.rect_filled(
        rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        color.linear_multiply(0.14),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        Stroke::new(1.0, color.linear_multiply(0.7)),
        egui::epaint::StrokeKind::Inside,
    );
    let pos = egui::pos2(rect.left() + CHIP_PAD_X, center_y - galley.size().y / 2.0);
    painter.galley(pos, galley, color);
    rect
}

/// The width [`paint_preview_badge`] takes.
pub fn preview_badge_width(ui: &Ui) -> f32 {
    text_width(ui, PREVIEW, crate::theme::font_small()) + CHIP_PAD_X * 2.0
}

/// A row with content on the left and controls on the right. The controls are laid out first,
/// so the content gets only the width that remains and must shorten itself there. When that
/// would leave the content less than `min_leading`, the row splits in two: the content on its
/// own line, and below it the controls, right-aligned and wrapping if they are wider than the
/// row. The controls' width is remembered between frames (under `id_salt`) to choose. Split,
/// the row follows its controls too: when they change on their one line (a selection cleared
/// takes its buttons away), the width remembered changes by as much, and the row joins up
/// again if they now fit. Controls that change together with the row's width (a narrower bar
/// leaving buttons out) still need an `id_salt` per set: the first split frame has nothing to
/// compare them with.
pub fn row_with_trailing<R>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    min_leading: f32,
    trailing: impl FnOnce(&mut Ui),
    leading: impl FnOnce(&mut Ui) -> R,
) -> R {
    let id = ui.scope_id().with(("row_with_trailing", id_salt));
    let remembered: f32 = ui.data(|data| data.get_temp(id)).unwrap_or(0.0);
    let total = ui.available_width();
    let remember = |ui: &Ui, used: f32| {
        if (used - remembered).abs() > 0.5 {
            ui.data_mut(|data| data.insert_temp(id, used));
            ui.ctx().request_discard("controls changed width");
        }
    };
    let split_id = id.with("split");
    if total - remembered >= min_leading {
        // What the controls measured while split belonged to that split.
        ui.data_mut(|data| data.remove_temp::<SplitControls>(split_id));
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let before = ui.available_width();
                trailing(ui);
                remember(ui, before - ui.available_width());
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_max_width(ui.available_width());
                    leading(ui)
                })
                .inner
            })
            .inner
        })
        .inner
    } else {
        let inner = ui
            .horizontal(|ui| {
                ui.set_max_width(total);
                leading(ui)
            })
            .inner;
        ui.allocate_ui_with_layout(
            vec2(total, 0.0),
            egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
            |ui| {
                ui.set_min_width(total);
                let start = ui.cursor();
                trailing(ui);
                let end = ui.cursor();
                // Wrapped controls don't tell their single-line width: the one remembered is
                // kept, so the row joins up again once the window is wide enough. On one line
                // they tell when they change. The width measured here is not the joined
                // row's (taking it for that made a bar at the threshold flip between its two
                // layouts on every frame), so only its changes count: the first split frame
                // notes how far the two are apart, and a later change moves the remembered
                // width by as much. With the same controls nothing is touched, which is what
                // keeps the row from flipping.
                if (end.top() - start.top()).abs() < 0.5 {
                    let seen = start.right() - end.right();
                    match ui.data(|data| data.get_temp::<SplitControls>(split_id)) {
                        None => {
                            let first = SplitControls {
                                seen,
                                apart: remembered - seen,
                            };
                            ui.data_mut(|data| data.insert_temp(split_id, first));
                        }
                        Some(last) if (seen - last.seen).abs() > 0.5 => {
                            ui.data_mut(|data| {
                                data.insert_temp(split_id, SplitControls { seen, ..last });
                            });
                            remember(ui, seen + last.apart);
                        }
                        Some(_) => {}
                    }
                }
            },
        );
        inner
    }
}

/// What a split [`row_with_trailing`] knows of its controls: how wide they were on their one
/// line last frame, and how far that is from the width the joined row measured for them.
#[derive(Clone, Copy, Default)]
struct SplitControls {
    seen: f32,
    apart: f32,
}

#[cfg(test)]
mod tests {
    use super::split_path;

    /// A row split for its controls joins up again when they become fewer, without the window
    /// getting any wider: it used to stay on two lines until it did.
    #[test]
    fn a_split_row_joins_up_again_when_its_controls_become_fewer() {
        let ctx = egui::Context::default();
        // Whether the content and the controls end up on one line, with `buttons` controls.
        let frame = |buttons: usize| {
            let (mut content_y, mut controls_y) = (0.0, 0.0);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(320.0, 200.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                super::row_with_trailing(
                    ui,
                    "a_row",
                    150.0,
                    |ui| {
                        for index in 0..buttons {
                            let button = egui::Button::new(index.to_string());
                            controls_y =
                                ui.add_sized(egui::vec2(40.0, 20.0), button).rect.center().y;
                        }
                    },
                    |ui| content_y = ui.label("name").rect.center().y,
                );
            });
            output.textures_delta.clear();
            (content_y - controls_y).abs() < 6.0
        };
        let settled = |buttons: usize| {
            for _ in 0..4 {
                frame(buttons);
            }
            frame(buttons)
        };
        assert!(settled(2), "two controls leave the content its room");
        assert!(!settled(5), "five take it: the row splits");
        assert!(
            settled(2),
            "two again: the row joins up, the window as wide as before"
        );
        // And it stays put: the same controls change nothing from one frame to the next.
        assert!(!settled(5) && !frame(5) && !frame(5));
    }

    /// A suffix too wide for the row (a submodule's "modified content, untracked content" in the
    /// narrow list of changes) is shortened after the name, inside the row: it used to be
    /// dropped, leaving the row with no word of the submodule's state.
    #[test]
    fn a_suffix_too_wide_for_the_row_is_shortened_not_dropped() {
        let ctx = egui::Context::default();
        let (left, right) = (10.0, 130.0);
        let suffix = "modified content, untracked content";
        let mut output = ctx.run_ui(Default::default(), |ui| {
            super::paint_name_and_suffix(
                ui.painter(),
                left,
                20.0,
                right,
                "a",
                egui::FontId::proportional(12.0),
                egui::Color32::WHITE,
                suffix,
                egui::FontId::proportional(12.0),
                egui::Color32::GRAY,
            );
        });
        output.textures_delta.clear();
        // (text, shortened, where it is drawn)
        let texts: Vec<(String, bool, egui::Rect)> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.text().to_string(),
                    text.galley.elided,
                    text.visual_bounding_rect(),
                )),
                _ => None,
            })
            .collect();
        let shown = |prefix: &str| texts.iter().find(|(text, ..)| text.starts_with(prefix));
        let (_, name_shortened, name) = shown("a").expect("the name");
        assert!(!name_shortened, "{texts:?}");
        let (_, shortened, words) = shown("modified").expect("the state");
        assert!(*shortened, "{texts:?}");
        assert!(words.left() > name.right(), "after the name: {texts:?}");
        assert!(words.right() <= right + 0.5, "inside the row: {texts:?}");
    }

    #[test]
    fn a_chip_in_a_row_too_narrow_for_its_name_shows_its_icon() {
        let ctx = egui::Context::default();
        let mut width = None;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_max_width(30.0);
            let response = super::chip(
                ui,
                crate::icons::Codicon::GitBranch,
                "a-branch-name-much-wider-than-the-row",
                egui::Color32::WHITE,
                egui::FontId::proportional(12.0),
            );
            width = Some(response.rect.width());
        });
        output.textures_delta.clear();
        let width = width.expect("drawn");
        assert!(width < 30.0, "{width}");
    }

    #[test]
    fn a_path_splits_at_its_last_folder() {
        assert_eq!(split_path("src/ui/main.rs"), ("src/ui/", "main.rs"));
        assert_eq!(split_path("main.rs"), ("", "main.rs"));
        assert_eq!(split_path("a b/c d.txt"), ("a b/", "c d.txt"));
    }

    #[test]
    fn a_rename_keeps_the_new_name_whole() {
        assert_eq!(
            split_path("old/a.rs → new/b.rs"),
            ("old/a.rs → new/", "b.rs")
        );
        assert_eq!(split_path("a.rs → b.rs"), ("a.rs → ", "b.rs"));
        assert_eq!(split_path("src/a.rs → b.rs"), ("src/a.rs → ", "b.rs"));
    }
}
