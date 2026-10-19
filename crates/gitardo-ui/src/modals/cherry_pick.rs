use crate::theme::*;
use egui::{Window, vec2};
use gitardo_core::ops::InteractiveCherryPickItem;

#[derive(Debug, Clone)]
pub struct CherryPickModalItem {
    pub hash: String,
    pub subject: String,
    pub action: String, // "pick" | "reword" | "drop"
    pub message: String,
}

pub struct CherryPickModalState {
    pub is_open: bool,
    pub items: Vec<CherryPickModalItem>,
}

impl Default for CherryPickModalState {
    fn default() -> Self {
        Self {
            is_open: false,
            items: Vec::new(),
        }
    }
}

pub fn render_cherry_pick_modal(
    ctx: &egui::Context,
    state: &mut CherryPickModalState,
) -> Option<Vec<InteractiveCherryPickItem>> {
    if !state.is_open {
        return None;
    }

    let mut result = None;

    Window::new("Interactive Cherry-Pick")
        .collapsible(false)
        .resizable(true)
        .default_size(vec2(520.0, 400.0))
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new("Reorder, edit commit messages, or drop commits:")
                    .font(font_small())
                    .color(COLOR_TEXT_MUTED),
            );
            ui.add_space(8.0);
            ui.separator();

            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    for (idx, item) in state.items.iter_mut().enumerate() {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                let short_sha = &item.hash[..7.min(item.hash.len())];
                                ui.label(
                                    egui::RichText::new(format!("#{}: {}", idx + 1, short_sha))
                                        .font(font_code())
                                        .strong(),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.selectable_value(
                                            &mut item.action,
                                            "drop".to_string(),
                                            "Drop",
                                        );
                                        ui.selectable_value(
                                            &mut item.action,
                                            "reword".to_string(),
                                            "Reword",
                                        );
                                        ui.selectable_value(
                                            &mut item.action,
                                            "pick".to_string(),
                                            "Pick",
                                        );
                                    },
                                );
                            });

                            ui.add_space(2.0);
                            if item.action == "reword" {
                                ui.label(
                                    egui::RichText::new("Edited message:")
                                        .font(font_small())
                                        .color(COLOR_ACCENT_YELLOW),
                                );
                                ui.add(
                                    egui::TextEdit::multiline(&mut item.message).desired_rows(2),
                                );
                            } else if item.action == "drop" {
                                ui.label(
                                    egui::RichText::new(format!("(Dropped) {}", item.subject))
                                        .font(font_small())
                                        .color(COLOR_TEXT_DIM),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(&item.subject)
                                        .font(font_small())
                                        .color(COLOR_TEXT_PRIMARY),
                                );
                            }
                        });
                        ui.add_space(4.0);
                    }
                });

            ui.add_space(8.0);
            ui.separator();

            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    state.is_open = false;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Execute Cherry-Pick").clicked() {
                        let ops_items: Vec<InteractiveCherryPickItem> = state
                            .items
                            .iter()
                            .map(|it| InteractiveCherryPickItem {
                                hash: it.hash.clone(),
                                action: it.action.clone(),
                                message: if it.action == "reword" {
                                    Some(it.message.clone())
                                } else {
                                    None
                                },
                            })
                            .collect();
                        result = Some(ops_items);
                        state.is_open = false;
                    }
                });
            });
        });

    result
}
