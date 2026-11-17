use crate::theme::*;
use ctrlgit_core::config::{CtrlGitConfig, save_config};
use egui::{Window, vec2};

#[derive(Default)]
pub struct PreferencesModalState {
    pub is_open: bool,
}

pub fn render_preferences_modal(
    ctx: &egui::Context,
    state: &mut PreferencesModalState,
    config: &mut CtrlGitConfig,
) -> bool {
    if !state.is_open {
        return false;
    }

    let mut changed = false;

    Window::new("CtrlGit Preferences")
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
                .add(crate::toggles::Switch::new(
                    &mut config.submodules_update_after_checkout,
                    "Update submodules after checkout",
                ))
                .changed()
            {
                changed = true;
            }
            if ui
                .add(crate::toggles::Switch::new(
                    &mut config.submodules_recurse,
                    "Recursive submodule updates (--recursive)",
                ))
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
                    .add(egui::DragValue::new(&mut config.initial_load_commits).range(50..=50_000))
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
            ui.horizontal_wrapped(|ui| {
                for (value, label) in [
                    ("gitConfig", "As configured in Git"),
                    ("merge", "Merge"),
                    ("rebase", "Rebase"),
                    ("ffOnly", "Fast-forward only"),
                ] {
                    changed |= ui
                        .radio_value(&mut config.pull_mode, value.to_string(), label)
                        .changed();
                }
            });
            if ui
                .add(crate::toggles::Switch::new(
                    &mut config.pull_autostash,
                    "Pull with autostash (--autostash)",
                ))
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
