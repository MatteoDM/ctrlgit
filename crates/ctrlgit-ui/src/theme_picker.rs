//! The theme card of Settings > Appearance: a preview of every preset, and an editor for the
//! colors of the custom theme.

use crate::buttons::segment_button;
use crate::icons::accessible;
use crate::theme::*;
use ctrlgit_core::config::CtrlGitConfig;
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};

const CARD_SIZE: egui::Vec2 = vec2(172.0, 104.0);

/// Returns whether the theme changed.
pub fn render_theme_picker(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    let mut changed = false;
    let is_custom = config.ui_theme == CUSTOM_THEME_ID;
    let custom = resolve_theme(CUSTOM_THEME_ID, &config.custom_theme_colors);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        for preset in PRESETS {
            let selected = config.ui_theme == preset.id;
            if theme_card(ui, preset.name, &preset.colors, selected).clicked() && !selected {
                config.ui_theme = preset.id.to_string();
                changed = true;
            }
        }
        if theme_card(ui, "Custom", &custom, is_custom).clicked() && !is_custom {
            if config.custom_theme_colors.is_empty() {
                // Start from the theme in use, so the first edit changes one color only.
                let current = resolve_theme(&config.ui_theme, &config.custom_theme_colors);
                config.custom_theme_colors = custom_theme_map(&current);
            }
            config.ui_theme = CUSTOM_THEME_ID.to_string();
            changed = true;
        }
    });

    ui.add_space(8.0);
    if is_custom {
        changed |= custom_theme_editor(ui, config);
    } else if let Some(preset) = preset(&config.ui_theme) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Want to tweak a color?")
                    .font(font_small())
                    .color(text_muted()),
            );
            if ui.button(format!("Customize {}", preset.name)).clicked() {
                config.custom_theme_colors = custom_theme_map(&preset.colors);
                config.ui_theme = CUSTOM_THEME_ID.to_string();
                changed = true;
            }
        });
    }
    changed
}

/// A miniature of the app in `colors`: sidebar, a selected row, a diff and the accents.
fn theme_card(ui: &mut Ui, name: &str, colors: &ThemeColors, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(CARD_SIZE, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let radius = CornerRadius::same(WINDOW_RADIUS);
        p.rect_filled(rect, radius, colors.bg_primary);

        let inner = rect.shrink(1.0);
        let preview = Rect::from_min_max(inner.min, pos2(inner.right(), inner.bottom() - 30.0));
        let sidebar =
            Rect::from_min_max(preview.min, pos2(preview.left() + 46.0, preview.bottom()));
        p.rect_filled(
            sidebar,
            CornerRadius {
                nw: WINDOW_RADIUS - 1,
                ..CornerRadius::ZERO
            },
            colors.bg_secondary,
        );
        for (i, width) in [30.0, 22.0, 26.0].into_iter().enumerate() {
            let y = sidebar.top() + 12.0 + i as f32 * 12.0;
            let color = if i == 0 {
                colors.accent
            } else {
                colors.text_muted
            };
            bar(p, pos2(sidebar.left() + 8.0, y), width, color);
        }
        // The first graph lanes, as short vertical strokes under the sidebar's rows.
        let lanes = Palette::derive(colors).lanes;
        for (i, lane) in lanes.iter().take(5).enumerate() {
            let x = sidebar.left() + 9.0 + i as f32 * 7.0;
            p.line_segment(
                [
                    pos2(x, sidebar.bottom() - 22.0),
                    pos2(x, sidebar.bottom() - 8.0),
                ],
                Stroke::new(2.0, *lane),
            );
        }

        let main_left = sidebar.right() + 8.0;
        let main_w = preview.right() - main_left - 8.0;
        let header = Rect::from_min_size(
            pos2(sidebar.right(), preview.top()),
            vec2(preview.right() - sidebar.right(), 14.0),
        );
        p.rect_filled(
            header,
            CornerRadius {
                ne: WINDOW_RADIUS - 1,
                ..CornerRadius::ZERO
            },
            colors.bg_tertiary,
        );
        bar(
            p,
            pos2(main_left, header.center().y),
            34.0,
            colors.text_bright,
        );

        let selected_row = Rect::from_min_size(
            pos2(sidebar.right(), header.bottom() + 4.0),
            vec2(header.width(), 12.0),
        );
        p.rect_filled(selected_row, CornerRadius::ZERO, colors.bg_selected);
        bar(
            p,
            pos2(main_left, selected_row.center().y),
            main_w * 0.7,
            colors.text_bright,
        );
        bar(
            p,
            pos2(main_left, selected_row.bottom() + 8.0),
            main_w * 0.55,
            colors.text_primary,
        );

        let code = Rect::from_min_max(
            pos2(main_left - 2.0, selected_row.bottom() + 16.0),
            pos2(preview.right() - 6.0, preview.bottom() - 4.0),
        );
        p.rect_filled(code, CornerRadius::same(2), colors.code_bg);
        let half = code.height() / 2.0;
        for (i, line) in [colors.diff_add, colors.diff_del].into_iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(code.left(), code.top() + i as f32 * half),
                vec2(code.width(), half),
            );
            p.rect_filled(
                row.shrink2(vec2(0.0, 1.0)),
                CornerRadius::ZERO,
                mix(colors.code_bg, line, 0.18),
            );
            p.rect_filled(
                Rect::from_min_size(row.min, vec2(2.0, half)),
                CornerRadius::ZERO,
                line,
            );
            bar(
                p,
                pos2(row.left() + 7.0, row.center().y),
                code.width() * if i == 0 { 0.6 } else { 0.45 },
                colors.text_primary,
            );
        }

        // Name and swatches on the theme's own background.
        p.text(
            pos2(inner.left() + 8.0, inner.bottom() - 15.0),
            Align2::LEFT_CENTER,
            name,
            font_small(),
            colors.text_primary,
        );
        let swatches = [
            colors.accent,
            colors.success,
            colors.warning,
            colors.danger,
            colors.purple,
        ];
        for (i, color) in swatches.into_iter().enumerate() {
            let center = pos2(
                inner.right() - 9.0 - (swatches.len() - 1 - i) as f32 * 10.0,
                inner.bottom() - 15.0,
            );
            p.circle_filled(center, 3.5, color);
        }

        let stroke = if selected {
            Stroke::new(2.0, accent())
        } else if resp.hovered() {
            Stroke::new(1.0, accent_hover())
        } else {
            Stroke::new(1.0, mix(colors.border, colors.bg_primary, 0.2))
        };
        p.rect_stroke(rect, radius, stroke, egui::epaint::StrokeKind::Inside);
        if selected {
            let badge = Rect::from_center_size(
                pos2(rect.right() - 12.0, rect.top() + 12.0),
                vec2(16.0, 16.0),
            );
            p.circle_filled(badge.center(), 8.0, accent());
            p.text(
                badge.center(),
                Align2::CENTER_CENTER,
                "✓",
                font_small(),
                on_accent(),
            );
        }
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    accessible(resp, egui::Role::RadioButton, Some(selected), name)
}

/// A rounded line standing for text.
fn bar(p: &egui::Painter, left_center: egui::Pos2, width: f32, color: Color32) {
    p.rect_filled(
        Rect::from_min_size(
            pos2(left_center.x, left_center.y - 2.0),
            vec2(width.max(4.0), 4.0),
        ),
        CornerRadius::same(2),
        color,
    );
}

fn custom_theme_editor(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    let mut colors = resolve_theme(CUSTOM_THEME_ID, &config.custom_theme_colors);
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Start from")
                .font(font_body())
                .color(text_primary()),
        );
        egui::ComboBox::from_id_salt("custom_theme_base")
            .selected_text("Choose a preset…")
            .show_ui(ui, |ui| {
                for preset in PRESETS {
                    if ui.selectable_label(false, preset.name).clicked() {
                        colors = preset.colors;
                        changed = true;
                    }
                }
            });
        ui.label(
            egui::RichText::new("Click a color to pick it, or type its #rrggbb.")
                .font(font_small())
                .color(text_muted()),
        );
    });
    ui.add_space(6.0);

    let groups = ["Surfaces", "Text", "Accents"];
    ui.columns(groups.len(), |columns| {
        for (ui, group) in columns.iter_mut().zip(groups) {
            ui.label(
                egui::RichText::new(group)
                    .font(font_small())
                    .strong()
                    .color(text_muted()),
            );
            ui.add_space(2.0);
            for (key, _, label) in ThemeColors::FIELDS.iter().filter(|(_, g, _)| *g == group) {
                if let Some(color) = colors.get_mut(key) {
                    changed |= color_row(ui, key, label, color);
                }
            }
        }
    });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Graph lanes")
                .font(font_small())
                .color(text_primary()),
        );
        for set in LaneSet::ALL {
            let selected = colors.lanes == set;
            if ui.add(segment_button(set.name(), selected)).clicked() && !selected {
                colors.lanes = set;
                changed = true;
            }
        }
    });

    if changed {
        config.custom_theme_colors = custom_theme_map(&colors);
    }
    changed
}

/// One custom color: the swatch opens egui's color picker, the field takes a typed hex value.
fn color_row(ui: &mut Ui, key: &str, label: &str, color: &mut Color32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let swatch = egui::color_picker::color_edit_button_srgba(
            ui,
            color,
            egui::color_picker::Alpha::Opaque,
        );
        // Outlined, so a swatch as dark as the panel still shows.
        ui.painter().rect_stroke(
            swatch.rect,
            CornerRadius::same(RADIUS),
            Stroke::new(1.0, border()),
            egui::epaint::StrokeKind::Outside,
        );
        changed |= accessible(swatch, egui::Role::Button, None, label).changed();

        let id = ui.make_persistent_id(("custom_theme_hex", key));
        let draft_id = id.with("draft");
        let mut text = ui
            .data(|d| d.get_temp::<String>(draft_id))
            .unwrap_or_else(|| color_to_hex(*color));
        let field = ui.add(
            egui::TextEdit::singleline(&mut text)
                .id(id)
                .font(font_code())
                .desired_width(74.0),
        );
        let field = accessible(field, egui::Role::TextInput, None, &format!("{label} hex"));
        if field.changed()
            && let Some(parsed) = color_from_hex(&text)
            && parsed != *color
        {
            *color = parsed;
            changed = true;
        }
        // While typing, keep the text even when it is not a color yet.
        if field.has_focus() {
            ui.data_mut(|d| d.insert_temp(draft_id, text));
        } else {
            ui.data_mut(|d| d.remove::<String>(draft_id));
        }
        ui.label(
            egui::RichText::new(label)
                .font(font_small())
                .color(text_primary()),
        );
    });
    changed
}
