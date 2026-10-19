use crate::theme::*;
use egui::{Window, vec2};
use gitardo_core::config::{GitardoConfig, save_config};

pub struct PreferencesModalState {
    pub is_open: bool,
}

impl Default for PreferencesModalState {
    fn default() -> Self {
        Self { is_open: false }
    }
}

pub fn render_preferences_modal(
    ctx: &egui::Context,
    state: &mut PreferencesModalState,
    config: &mut GitardoConfig,
) -> bool {
    if !state.is_open {
        return false;
    }

    let mut changed = false;

    Window::new("Gitardo Preferences")
        .collapsible(false)
        .resizable(false)
        .default_size(vec2(450.0, 360.0))
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new("General Settings")
                    .font(font_heading())
                    .strong(),
            );
            ui.add_space(6.0);
            ui.separator();

            // Submodules
            ui.label(
                egui::RichText::new("Git Submodules")
                    .font(font_body())
                    .strong(),
            );
            if ui
                .checkbox(
                    &mut config.submodules_update_on_checkout,
                    "Auto-update submodules on branch checkout",
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(
                    &mut config.submodules_recurse,
                    "Recursive submodule updates (--recursive)",
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(
                    &mut config.submodules_update_in_background,
                    "Run submodule updates in background thread",
                )
                .changed()
            {
                changed = true;
            }

            ui.add_space(8.0);
            ui.separator();

            // Commit Graph
            ui.label(egui::RichText::new("Git Graph").font(font_body()).strong());
            ui.horizontal(|ui| {
                ui.label("Default commits to load:");
                if ui
                    .add(egui::DragValue::new(&mut config.initial_load_commits).range(50..=1000))
                    .changed()
                {
                    changed = true;
                }
            });

            ui.add_space(8.0);
            ui.separator();

            // Pull defaults
            ui.label(
                egui::RichText::new("Pull Defaults")
                    .font(font_body())
                    .strong(),
            );
            if ui
                .checkbox(&mut config.pull_rebase, "Pull with rebase (--rebase)")
                .changed()
            {
                changed = true;
            }
            if ui
                .checkbox(
                    &mut config.pull_autostash,
                    "Pull with autostash (--autostash)",
                )
                .changed()
            {
                changed = true;
            }

            ui.add_space(12.0);
            ui.separator();

            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        let _ = save_config(config);
                        state.is_open = false;
                    }
                });
            });
        });

    if changed {
        let _ = save_config(config);
    }

    changed
}
