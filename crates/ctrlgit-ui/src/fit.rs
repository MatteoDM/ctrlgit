//! Text that fits the room it is given. Names in a Git client (branches, tags, paths, people)
//! have no length limit, so every piece of variable text goes through one of these rules:
//!
//! - **One line, shortened**: [`elided`] / [`paint_elided`] cut the text with "…" to a width;
//!   a widget built on them shows the full text on hover.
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
    ui.painter().layout_no_wrap(text.to_owned(), font, Color32::WHITE).size().x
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
    painter.galley(egui::pos2(x, anchor.y - galley.size().y / 2.0), galley, color);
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
    paint_elided(painter, anchor, egui::Align::Min, text, font, color, max_width);
}

/// A name followed by a small suffix such as a count, "name (3)": the suffix always shows, right
/// after the name, and the name is shortened with "…" to leave it room before `right`.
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
    let suffix_galley = painter.layout_no_wrap(suffix.to_owned(), suffix_font, suffix_color);
    let name_room = right - left - suffix_galley.size().x - GAP;
    if name_room < 12.0 {
        paint_elided(painter, egui::pos2(left, center_y), egui::Align::Min, name, font, color, right - left);
        return;
    }
    let name_galley = elided_with(painter, name, font, color, name_room);
    let name_width = name_galley.size().x;
    painter.galley(egui::pos2(left, center_y - name_galley.size().y / 2.0), name_galley, color);
    let suffix_pos = egui::pos2(left + name_width + GAP, center_y - suffix_galley.size().y / 2.0);
    painter.galley(suffix_pos, suffix_galley, suffix_color);
}

const CHIP_PAD_X: f32 = 5.0;
const CHIP_ICON: f32 = 11.0;
const CHIP_GAP: f32 = 3.0;

/// A tinted chip with an icon and a name (branch, remote branch, tag). It stays on one line: in
/// a wrapping row it moves to the next line when it doesn't fit, and when it is wider than the
/// whole row its name is shortened with "…" (the full name shows on hover).
pub fn chip(ui: &mut Ui, icon: Codicon, text: &str, color: Color32, font: FontId) -> Response {
    let row_width = ui.max_rect().width().max(40.0);
    chip_within(ui, Some(icon), text, color, font, row_width).expect("a row is wide enough for a chip")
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
    let icon_room = if icon.is_some() { CHIP_ICON + CHIP_GAP } else { 0.0 };
    let chrome = CHIP_PAD_X * 2.0 + icon_room;
    let full = text_width(ui, text, font.clone());
    let text_room = (max_width - chrome).min(full);
    if text_room < 24.0_f32.min(full) {
        return None;
    }
    let galley = elided(ui, text, font, color, text_room + 0.5);
    let height = galley.size().y.max(CHIP_ICON) + 2.0;
    let (rect, response) = ui.allocate_exact_size(vec2(chrome + galley.size().x, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(3), color.linear_multiply(0.14));
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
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
    let response = if shortened { response.on_hover_text(text) } else { response };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    Some(response)
}

/// A row with content on the left and controls on the right. The controls are laid out first,
/// so the content gets only the width that remains and must shorten itself there. When that
/// would leave the content less than `min_leading`, the row splits in two: the content on its
/// own line, and below it the controls, right-aligned and wrapping if they are wider than the
/// row. The controls' width is remembered between frames (under `id_salt`) to choose.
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
    if total - remembered >= min_leading {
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
                // Wrapped controls don't tell their single-line width: keep the one measured
                // on one line, so the row joins up again once the window is wide enough.
                trailing(ui);
            },
        );
        inner
    }
}
