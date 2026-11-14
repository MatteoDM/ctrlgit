//! The controls every section is made of: cards, toggle, slider, text and list rows, labels
//! and statuses.

use super::*;

/// Where the cards drawn this frame are counted, for the search that finds none.
pub(super) fn cards_drawn_id() -> egui::Id {
    egui::Id::unique("ctrlgit_settings_cards_drawn")
}

pub(super) fn card_frame<R>(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.data_mut(|data| *data.get_temp_mut_or_default::<usize>(cards_drawn_id()) += 1);
    ui.add_space(6.0);
    // Raised out of the content well: the chrome's color.
    let frame = egui::Frame::new()
        .fill(chrome())
        .stroke(Stroke::new(1.0, border_subtle()))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(16, 14));

    frame
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .font(font_heading())
                        .strong()
                        .color(text_bright()),
                );
            });
            if !subtitle.is_empty() {
                ui.label(
                    egui::RichText::new(subtitle)
                        .font(font_small())
                        .color(text_muted()),
                );
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
            add_contents(ui)
        })
        .inner
}

pub(super) fn setting_toggle_row(ui: &mut Ui, title: &str, desc: &str, value: &mut bool) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 70.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let resp = ui.checkbox(value, "");
            let resp = crate::icons::accessible(resp, egui::Role::CheckBox, Some(*value), title);
            if resp.changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

pub(super) fn setting_slider_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 220.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let slider = egui::Slider::new(value, range).suffix(suffix);
            if ui.add(slider).changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

pub(super) fn setting_u32_slider_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
) -> bool {
    setting_u32_slider_row_scaled(ui, title, desc, value, range, suffix, false)
}

/// [`setting_u32_slider_row`] whose slider is logarithmic when `logarithmic`, for ranges over
/// several orders of magnitude, where a linear one can't pick the small values.
pub(super) fn setting_u32_slider_row_scaled(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
    logarithmic: bool,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 220.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let slider = egui::Slider::new(value, range)
                .suffix(suffix)
                .logarithmic(logarithmic);
            if ui.add(slider).changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

pub(super) fn setting_text_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut String,
    placeholder: &str,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 280.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let edit = egui::TextEdit::singleline(value)
                .hint_text(placeholder)
                .desired_width(260.0);
            if ui.add(edit).changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

/// A list setting edited one entry per line; returns whether the list changed.
pub(super) fn setting_list_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut Vec<String>,
    hint: &str,
) -> bool {
    setting_label(ui, title, desc);
    let id = ui.make_persistent_id(("setting_list", title));
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| value.join("\n"));
    let resp = ui.add(
        egui::TextEdit::multiline(&mut text)
            .id(id.with("edit"))
            .hint_text(hint)
            .desired_rows(2)
            .desired_width(f32::INFINITY),
    );
    let mut changed = false;
    if resp.changed() {
        let parsed: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        if parsed != *value {
            *value = parsed;
            changed = true;
        }
    }
    // While typed in, the text keeps its blank lines; otherwise it shows the list as saved.
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    ui.add_space(6.0);
    changed
}

pub(super) fn matches_filter(filter: Option<&str>, texts: &[&str]) -> bool {
    match filter {
        None => true,
        Some(query) => {
            let q = query.to_lowercase();
            texts.iter().any(|t| t.to_lowercase().contains(&q))
        }
    }
}

/// A setting's title and description on their own lines, for rows whose controls sit below.
pub(super) fn setting_label(ui: &mut Ui, title: &str, desc: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(font_body())
            .strong()
            .color(text_primary()),
    );
    ui.label(
        egui::RichText::new(desc)
            .font(font_small())
            .color(text_muted()),
    );
    ui.add_space(2.0);
}

/// A small ✓ or ⚠ line under a setting, saying what it resolves to.
pub(super) fn setting_status(ui: &mut Ui, ok: bool, text: &str) {
    let (icon, color) = if ok {
        (Codicon::Check, success())
    } else {
        (Codicon::Warning, warning())
    };
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        paint_codicon(ui.painter(), icon_rect, icon, color);
        // Without wrapping, a long note widens the whole page and pushes its fields out of the window.
        ui.add(egui::Label::new(egui::RichText::new(text).font(font_small()).color(color)).wrap());
    });
}

/// Where the tokens and keys typed on this page are kept: the system's keychain, or this
/// session only when it can't be reached.
pub(super) fn secrets_storage_status(ui: &mut Ui) {
    match ctrlgit_core::secrets::status() {
        ctrlgit_core::secrets::SecretsStatus::Keychain => setting_status(
            ui,
            true,
            "Saved in the system keychain (Secret Service, Keychain or Credential Manager), never in config.json",
        ),
        ctrlgit_core::secrets::SecretsStatus::Loading => {
            ui.label(
                egui::RichText::new("Reading the system keychain…")
                    .font(font_small())
                    .color(text_dim()),
            );
        }
        ctrlgit_core::secrets::SecretsStatus::SessionOnly(why) => setting_status(
            ui,
            false,
            &format!(
                "The system keychain can't be used ({why}): kept in memory for this session only"
            ),
        ),
    }
}
