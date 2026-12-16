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
    let active_custom_slot = custom_slot_index(&config.ui_theme);

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        for preset in PRESETS {
            let selected = config.ui_theme == preset.id;
            if theme_card(ui, preset.name, &preset.colors, selected).clicked() && !selected {
                config.ui_theme = preset.id.to_string();
                changed = true;
            }
        }
        for slot in 0..CUSTOM_THEME_SLOT_COUNT {
            let slot_id = custom_slot_id(slot);
            let selected = active_custom_slot == Some(slot);
            let slot_map = config.custom_theme_slot(slot);
            let slot_colors = resolve_theme(slot_id, slot_map);
            let display_name = custom_slot_display_name(slot, slot_map);
            if theme_card(ui, &display_name, &slot_colors, selected).clicked() && !selected {
                if config.custom_theme_slot(slot).is_empty() {
                    // Start from the theme in use, so the first edit changes one color only.
                    let current = resolve_config_theme(config);
                    *config.custom_theme_slot_mut(slot) = custom_theme_map(&current);
                }
                config.ui_theme = slot_id.to_string();
                changed = true;
            }
        }
    });

    ui.add_space(8.0);
    changed |= render_slot_question(ui, config);
    if let Some(slot) = custom_slot_index(&config.ui_theme) {
        changed |= custom_theme_editor(ui, config, slot);
    } else if let Some(preset) = preset(&config.ui_theme) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("Want to tweak a color?")
                    .font(font_small())
                    .color(text_muted()),
            );
            if ui.button(format!("Customize {}", preset.name)).clicked() {
                changed |= write_slot(ui, config, 0, preset.colors, true);
            }
            for slot in 1..CUSTOM_THEME_SLOT_COUNT {
                let slot_label = custom_slot_display_name(slot, config.custom_theme_slot(slot));
                if ui
                    .button(format!("Save to {slot_label}"))
                    .on_hover_text(format!(
                        "Copy {} into slot {} and open the color editor",
                        preset.name,
                        custom_slot_default_name(slot)
                    ))
                    .clicked()
                {
                    changed |= write_slot(ui, config, slot, preset.colors, true);
                }
            }
        });
    }
    changed
}

/// A write over a custom slot whose colors it would lose, waiting for *Replace* or *Cancel*.
#[derive(Clone, Copy)]
struct SlotReplace {
    slot: usize,
    colors: ThemeColors,
    /// Whether the slot becomes the theme in use once written (**Customize**, **Save to**).
    choose: bool,
}

fn slot_question_id() -> egui::Id {
    egui::Id::unique("theme_picker_slot_replace")
}

/// Drops the question of a write over a custom slot: asked in place, it goes with the page
/// however it is left (another tab, another page of Settings) and with *Reset Defaults*, as the
/// question of *Reset Defaults* does, instead of waiting there to write colors chosen before.
pub fn forget_slot_question(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<SlotReplace>(slot_question_id()));
}

/// Whether writing `colors` over `slot_map` loses colors of its own: a slot with colors other
/// than these (its name aside, which a write keeps).
fn loses_colors(
    slot_map: &std::collections::BTreeMap<String, String>,
    colors: &ThemeColors,
) -> bool {
    let mut own = slot_map.clone();
    own.remove(CUSTOM_THEME_NAME_KEY);
    !own.is_empty() && own != custom_theme_map(colors)
}

/// Writes `colors` in `slot`, its name kept, and with `choose` makes it the theme in use; returns
/// whether the config changed. Over a slot holding colors of its own the write waits for the
/// question [`render_slot_question`] asks instead: **Customize**, **Save to**, **Copy →** and
/// *Start from* wrote over it unasked, and those colors were kept nowhere else.
fn write_slot(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    slot: usize,
    colors: ThemeColors,
    choose: bool,
) -> bool {
    if loses_colors(config.custom_theme_slot(slot), &colors) {
        ui.data_mut(|data| {
            data.insert_temp(
                slot_question_id(),
                SlotReplace {
                    slot,
                    colors,
                    choose,
                },
            )
        });
        return false;
    }
    ui.data_mut(|data| data.remove::<SlotReplace>(slot_question_id()));
    replace_slot(
        config,
        SlotReplace {
            slot,
            colors,
            choose,
        },
    );
    true
}

fn replace_slot(config: &mut CtrlGitConfig, write: SlotReplace) {
    update_custom_slot_colors(config.custom_theme_slot_mut(write.slot), &write.colors);
    if write.choose {
        config.ui_theme = custom_slot_id(write.slot).to_string();
    }
}

/// The question of a write over a custom slot's own colors, asked in place under the cards:
/// *Replace the colors of '<slot>'? They are kept nowhere else.* **Cancel** / **Replace**.
/// Returns whether the config changed.
fn render_slot_question(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    let Some(pending) = ui.data(|data| data.get_temp::<SlotReplace>(slot_question_id())) else {
        return false;
    };
    let name = custom_slot_display_name(pending.slot, config.custom_theme_slot(pending.slot));
    let mut answered = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(format!(
                "Replace the colors of '{name}'? They are kept nowhere else."
            ))
            .color(warning()),
        );
        if ui.button("Cancel").clicked() {
            answered = Some(false);
        }
        if ui.button("Replace").clicked() {
            answered = Some(true);
        }
    });
    ui.add_space(8.0);
    match answered {
        Some(replace) => {
            ui.data_mut(|data| data.remove::<SlotReplace>(slot_question_id()));
            if replace {
                replace_slot(config, pending);
            }
            replace
        }
        None => false,
    }
}

/// A miniature of the app in `colors`: the chrome of the sidebar and toolbar around the content,
/// a selected row, a diff and the accents.
fn theme_card(ui: &mut Ui, name: &str, colors: &ThemeColors, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(CARD_SIZE, Sense::click());
    let mut shortened = false;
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
            colors.chrome,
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
            colors.chrome,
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
        p.rect_filled(
            code,
            CornerRadius::same(crate::theme::RADIUS_SMALL),
            colors.code_bg,
        );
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

        // Name and swatches on the theme's own background. The name ends before the swatches,
        // shortened with "…" when it is longer ("Catppuccin Mocha" ran under them at 16 px).
        let swatches_left = inner.right() - 9.0 - 4.0 * 10.0 - 3.5;
        let name_room = swatches_left - 6.0 - (inner.left() + 8.0);
        shortened = crate::fit::text_width(ui, name, font_small()) > name_room;
        crate::fit::paint_elided(
            p,
            pos2(inner.left() + 8.0, inner.bottom() - 15.0),
            egui::Align::Min,
            name,
            font_small(),
            colors.text_primary,
            name_room,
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
                "\u{E182}",
                font_small(),
                on_accent(),
            );
        }
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    // The full name on hover, when the card shortened it.
    let resp = if shortened {
        resp.on_hover_text(name)
    } else {
        resp
    };
    accessible(resp, egui::Role::RadioButton, Some(selected), name)
}

/// A rounded line standing for text.
fn bar(p: &egui::Painter, left_center: egui::Pos2, width: f32, color: Color32) {
    p.rect_filled(
        Rect::from_min_size(
            pos2(left_center.x, left_center.y - 2.0),
            vec2(width.max(4.0), 4.0),
        ),
        CornerRadius::same(crate::theme::RADIUS_SMALL),
        color,
    );
}

fn custom_theme_editor(ui: &mut Ui, config: &mut CtrlGitConfig, slot: usize) -> bool {
    let slot_id = custom_slot_id(slot);
    let mut colors = resolve_theme(slot_id, config.custom_theme_slot(slot));
    let mut changed = false;
    let mut colors_changed = false;

    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new("Slot:")
                .font(font_body())
                .color(text_primary()),
        );
        for target_slot in 0..CUSTOM_THEME_SLOT_COUNT {
            let selected = target_slot == slot;
            let btn_label = custom_slot_default_name(target_slot);
            if ui
                .add(segment_button(btn_label, selected))
                .on_hover_text(format!("Switch to {btn_label}"))
                .clicked()
                && !selected
            {
                if config.custom_theme_slot(target_slot).is_empty() {
                    *config.custom_theme_slot_mut(target_slot) = custom_theme_map(&colors);
                }
                config.ui_theme = custom_slot_id(target_slot).to_string();
                changed = true;
            }
        }

        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Slot name:")
                .font(font_small())
                .color(text_muted()),
        );
        let mut custom_name = config
            .custom_theme_slot(slot)
            .get(CUSTOM_THEME_NAME_KEY)
            .cloned()
            .unwrap_or_default();
        let name_resp = ui.add(
            egui::TextEdit::singleline(&mut custom_name)
                .id(ui.make_persistent_id(("custom_theme_slot_name", slot)))
                .hint_text(custom_slot_default_name(slot))
                .desired_width(120.0),
        );
        let name_resp = accessible(
            name_resp,
            egui::Role::TextInput,
            None,
            "Custom theme slot name",
        );
        if name_resp.changed() {
            let trimmed = custom_name.trim().to_string();
            let slot_map = config.custom_theme_slot_mut(slot);
            if slot_map.is_empty() {
                *slot_map = custom_theme_map(&colors);
            }
            if trimmed.is_empty() {
                slot_map.remove(CUSTOM_THEME_NAME_KEY);
            } else {
                slot_map.insert(CUSTOM_THEME_NAME_KEY.to_string(), trimmed);
            }
            changed = true;
        }

        ui.add_space(8.0);
        for other_slot in 0..CUSTOM_THEME_SLOT_COUNT {
            if other_slot == slot {
                continue;
            }
            let other_label =
                custom_slot_display_name(other_slot, config.custom_theme_slot(other_slot));
            if ui
                .small_button(format!("Copy → {other_label}"))
                .on_hover_text(format!(
                    "Save a copy of the current colors into {}",
                    custom_slot_default_name(other_slot)
                ))
                .clicked()
            {
                changed |= write_slot(ui, config, other_slot, colors, false);
            }
        }
    });
    ui.add_space(4.0);

    let mut start_from = None;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Start from")
                .font(font_body())
                .color(text_primary()),
        );
        egui::ComboBox::from_id_salt(("custom_theme_base", slot))
            .selected_text("Choose a preset…")
            .show_ui(ui, |ui| {
                for preset in PRESETS {
                    if ui.selectable_label(false, preset.name).clicked() {
                        start_from = Some(preset.colors);
                    }
                }
            });
    });
    if let Some(preset_colors) = start_from {
        changed |= write_slot(ui, config, slot, preset_colors, false);
        colors = resolve_theme(slot_id, config.custom_theme_slot(slot));
    }
    // On a line of its own, wrapped: after the preset on one line, with a large font in a narrow
    // window, it widened the page past the window and pushed the colors' third column out of it.
    ui.add(
        egui::Label::new(
            egui::RichText::new("Click a color to pick it, or type its #rrggbb.")
                .font(font_small())
                .color(text_muted()),
        )
        .wrap(),
    );
    ui.add_space(6.0);

    let groups = ["Surfaces", "Text", "Accents"];
    let mut group = |ui: &mut Ui, group: &str| {
        ui.label(
            egui::RichText::new(group)
                .font(font_small())
                .strong()
                .color(text_muted()),
        );
        ui.add_space(2.0);
        for (key, _, label) in ThemeColors::FIELDS.iter().filter(|(_, g, _)| *g == group) {
            if let Some(color) = colors.get_mut(key) {
                colors_changed |= color_row(ui, slot, key, label, color);
            }
        }
    };
    // Three columns when each has room for a swatch, a hex field and some of a name; one below
    // the other otherwise (a narrow window, a large font), where three columns ran past the
    // window's right edge.
    let column_w = ui.spacing().interact_size.x
        + hex_field_width(ui)
        + 2.0 * ui.spacing().item_spacing.x
        + crate::fit::text_width(ui, "Headings and", font_small());
    let spacing = ui.spacing().item_spacing.x;
    if ui.available_width() >= groups.len() as f32 * (column_w + spacing) {
        ui.columns(groups.len(), |columns| {
            for (ui, name) in columns.iter_mut().zip(groups) {
                group(ui, name);
            }
        });
    } else {
        for name in groups {
            group(ui, name);
            ui.add_space(6.0);
        }
    }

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
                colors_changed = true;
            }
        }
    });

    if colors_changed {
        update_custom_slot_colors(config.custom_theme_slot_mut(slot), &colors);
        changed = true;
    }
    changed
}

/// The width of a color's hex field: "#rrggbb" in the code font, plus a character for the cursor
/// and the field's margins. A fixed width cut the last digit with a larger font (seen in the real
/// window, 24/11/2026).
fn hex_field_width(ui: &Ui) -> f32 {
    crate::fit::text_width(ui, "#ffffff0", font_code()) + 2.0 * ui.spacing().button_padding.x + 4.0
}

/// One custom color: the swatch opens egui's color picker, the field takes a typed hex value.
fn color_row(ui: &mut Ui, slot: usize, key: &str, label: &str, color: &mut Color32) -> bool {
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

        // Not derived from the parent: the field keeps its focus and draft when the groups
        // switch between columns and one below the other (a window resized while typing).
        let id = egui::Id::unique(("custom_theme_hex", slot, key));
        let draft_id = id.with("draft");
        let mut text = ui
            .data(|d| d.get_temp::<String>(draft_id))
            .unwrap_or_else(|| color_to_hex(*color));
        let hex_w = hex_field_width(ui);
        let field = ui.add(
            egui::TextEdit::singleline(&mut text)
                .id(id)
                .font(font_code())
                .desired_width(hex_w),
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
        // Shortened with "…" to its column (the full name on hover): left whole, a long name
        // ran under the next column's swatch, and the last column's widened the page past the
        // window (seen in the real window, 24/11/2026).
        ui.add(
            egui::Label::new(
                egui::RichText::new(label)
                    .font(font_small())
                    .color(text_primary()),
            )
            .truncate(),
        );
    });
    changed
}
