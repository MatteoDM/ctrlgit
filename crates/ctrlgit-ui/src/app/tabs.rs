//! The tabs of the title bar and of the bars below it: their width, how they are drawn, and the
//! zones of the title bar they are laid out in.

use super::*;

/// The label of the primary tab of the file open in the editor: its name and a close mark.
pub(super) fn editor_tab_label(path: &str) -> String {
    let base_name = path.rsplit('/').next().unwrap_or(path);
    format!("{base_name} \u{E4F6}")
}

pub(super) fn render_compare_tab(ui: &mut egui::Ui, active: bool) -> bool {
    paint_tab_item(
        ui,
        TabStyle::Folder,
        active,
        Codicon::GitCompare,
        "Compare",
        None,
        purple(),
        purple_bg(),
    )
}

/// A primary tab of the title bar (Graph, Changes, ...).
pub(super) fn render_primary_tab(
    ui: &mut egui::Ui,
    active: bool,
    icon: Codicon,
    label: &str,
    badge: Option<usize>,
) -> bool {
    paint_tab_item(
        ui,
        TabStyle::Folder,
        active,
        icon,
        label,
        badge,
        accent(),
        bg_selected(),
    )
}

/// Lays out one top-bar zone inside a fixed rect. Overflowing content is clipped instead of
/// pushing the following zones sideways, which `allocate_ui_with_layout` would do.
pub(crate) fn top_bar_zone<R>(
    ui: &mut egui::Ui,
    rect: Rect,
    layout: egui::Layout,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    add_contents(&mut child)
}

/// Width of one primary tab: icon, label and optional badge.
pub(super) fn tab_item_width(ui: &egui::Ui, label: &str, has_badge: bool) -> f32 {
    let padding_x = 8.0;
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_body(), egui::Color32::WHITE)
        .size()
        .x;
    let badge_w = if has_badge { 24.0 } else { 0.0 };
    14.0 + 6.0 + text_w + badge_w + padding_x * 2.0
}

pub(crate) fn render_tab_item(
    ui: &mut egui::Ui,
    active: bool,
    icon: Codicon,
    label: &str,
    badge: Option<usize>,
) -> bool {
    render_tab_item_styled(ui, active, icon, label, badge, accent(), bg_selected())
}

pub(crate) fn render_tab_item_styled(
    ui: &mut egui::Ui,
    active: bool,
    icon: Codicon,
    label: &str,
    badge: Option<usize>,
    tint: egui::Color32,
    active_bg: egui::Color32,
) -> bool {
    paint_tab_item(
        ui,
        TabStyle::Pill,
        active,
        icon,
        label,
        badge,
        tint,
        active_bg,
    )
}

#[derive(Clone, Copy, PartialEq)]
enum TabStyle {
    /// A rounded highlight, for tabs inside a view.
    Pill,
    /// As tall as the title bar: the active tab takes the chrome's color and opens into the
    /// toolbar below it, with a line of its tint along the top.
    Folder,
}

#[allow(clippy::too_many_arguments)]
fn paint_tab_item(
    ui: &mut egui::Ui,
    style: TabStyle,
    active: bool,
    icon: Codicon,
    label: &str,
    badge: Option<usize>,
    tint: egui::Color32,
    active_bg: egui::Color32,
) -> bool {
    let padding = vec2(8.0, 4.0);
    let icon_size = 14.0;
    let font = font_body();
    let has_badge = badge.map(|c| c > 0).unwrap_or(false);
    let total_w = tab_item_width(ui, label, has_badge);
    let total_h = match style {
        TabStyle::Pill => 24.0,
        TabStyle::Folder => ui.available_height().max(24.0),
    };

    let (rect, resp) = ui.allocate_exact_size(vec2(total_w, total_h), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fg = if active {
            text_bright()
        } else if resp.hovered() {
            text_primary()
        } else {
            text_muted()
        };
        match style {
            TabStyle::Pill => {
                let bg = if active { active_bg } else { bg_hover() };
                if active || resp.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(crate::theme::RADIUS_ROW),
                        bg,
                    );
                }
            }
            TabStyle::Folder => {
                let top = CornerRadius {
                    nw: 5,
                    ne: 5,
                    sw: 0,
                    se: 0,
                };
                if active {
                    ui.painter().rect_filled(rect, top, chrome());
                    let line = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 2.0));
                    ui.painter().rect_filled(line, top, tint);
                } else if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, top, mix(bg_secondary(), chrome(), 0.6));
                }
            }
        }

        let icon_rect = Rect::from_min_size(
            pos2(rect.left() + padding.x, rect.center().y - icon_size * 0.5),
            vec2(icon_size, icon_size),
        );
        paint_codicon(
            ui.painter(),
            icon_rect,
            icon,
            if active { tint } else { fg },
        );

        let text_pos = pos2(icon_rect.right() + 6.0, rect.center().y);
        ui.painter()
            .text(text_pos, Align2::LEFT_CENTER, label, font, fg);

        if let Some(count) = badge
            && count > 0
        {
            let count_str = count.to_string();
            let b_rect = Rect::from_min_size(
                pos2(rect.right() - padding.x - 20.0, rect.center().y - 8.0),
                vec2(20.0, 16.0),
            );
            ui.painter()
                .rect_filled(b_rect, CornerRadius::same(8), accent());
            ui.painter().text(
                b_rect.center(),
                Align2::CENTER_CENTER,
                &count_str,
                font_small(),
                on_accent(),
            );
        }
    }
    resp.clicked()
}
