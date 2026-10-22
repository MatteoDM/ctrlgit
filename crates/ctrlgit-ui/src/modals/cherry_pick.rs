use crate::theme::*;
use egui::{Window, vec2};
use ctrlgit_core::ops::InteractiveCherryPickItem;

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

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, FullOutput, PointerButton, Pos2, RawInput, Rect, Shape, vec2};

    fn render(
        ctx: &egui::Context,
        state: &mut CherryPickModalState,
        events: Vec<Event>,
    ) -> FullOutput {
        let mut action = None;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))),
                events,
                ..Default::default()
            },
            |ui| action = render_cherry_pick_modal(ui.ctx(), state),
        );
        let _ = action;
        output.textures_delta.clear();
        output
    }

    fn text_center(output: &FullOutput, text: &str) -> Pos2 {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(shape) if shape.galley.job.text.contains(text) => {
                    Some(shape.pos + shape.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("text not rendered: {text}"))
    }

    fn click(
        ctx: &egui::Context,
        state: &mut CherryPickModalState,
        label: &str,
    ) -> Option<Vec<InteractiveCherryPickItem>> {
        let initial = render(ctx, state, Vec::new());
        let position = text_center(&initial, label);
        let press = Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        };
        let _ = render(ctx, state, vec![Event::PointerMoved(position), press]);
        let release = Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        };
        let mut result = None;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))),
                events: vec![Event::PointerMoved(position), release],
                ..Default::default()
            },
            |ui| result = render_cherry_pick_modal(ui.ctx(), state),
        );
        output.textures_delta.clear();
        result
    }

    #[test]
    fn rendering_covers_pick_reword_drop_and_execute_maps_reword_message() {
        let ctx = egui::Context::default();
        let mut state = CherryPickModalState {
            is_open: true,
            items: vec![
                CherryPickModalItem {
                    hash: "0123456789abcdef".into(),
                    subject: "picked commit".into(),
                    action: "pick".into(),
                    message: String::new(),
                },
                CherryPickModalItem {
                    hash: "abcdef0123456789".into(),
                    subject: "old subject".into(),
                    action: "reword".into(),
                    message: "new subject".into(),
                },
                CherryPickModalItem {
                    hash: "fedcba9876543210".into(),
                    subject: "dropped commit".into(),
                    action: "drop".into(),
                    message: String::new(),
                },
            ],
        };

        let output = render(&ctx, &mut state, Vec::new());
        assert!(!output.shapes.is_empty());
        let result = click(&ctx, &mut state, "Execute Cherry-Pick").expect("execute result");

        assert_eq!(result.len(), 3);
        assert_eq!(result[0].hash, "0123456789abcdef");
        assert_eq!(result[0].action, "pick");
        assert_eq!(result[0].message, None);
        assert_eq!(result[1].action, "reword");
        assert_eq!(result[1].message.as_deref(), Some("new subject"));
        assert_eq!(result[2].action, "drop");
        assert_eq!(result[2].message, None);
        assert!(!state.is_open);
    }

    #[test]
    fn closed_modal_has_no_rendered_action() {
        let mut state = CherryPickModalState::default();
        assert!(render_cherry_pick_modal(&egui::Context::default(), &mut state).is_none());
    }
}
