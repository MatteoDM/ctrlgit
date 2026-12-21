//! `config.json` as the window sees it (`settings.read`, `settings.save`): every save of the
//! window goes through [`CtrlGitApp::save_settings`], a failed one is said in the status bar,
//! and a file that is there but could not be read is said in a banner above the graph and the
//! first screen, with **Retry** (decision Q5 of the 0.34 plan): until it is read, CtrlGit runs
//! on the default settings and never writes the file, on exit neither.

use super::*;

/// The banner's title.
pub(crate) const SETTINGS_NOT_SAVED: &str = "Settings are not being saved";

impl CtrlGitApp {
    /// Saves the settings (`settings.save`); a failure is said once in the status bar
    /// ([`Self::say_failed_saves`]).
    pub(crate) fn save_settings(&mut self) {
        crate::settings::save_settings(&mut self.config);
    }

    /// Says a save that failed outside Settings, once, and saves what a drag in Settings left
    /// to save. Every frame: a lock and a flag, nothing read.
    pub(super) fn say_failed_saves(&mut self, ctx: &egui::Context) {
        crate::settings::save_after_a_drag(ctx, &mut self.config, &mut self.settings_state);
        if let Some(error) = crate::settings::take_failed_save() {
            self.set_status_named(format!(
                "Could not save the settings: {error}. The changes last until CtrlGit closes."
            ));
        }
    }

    /// *Retry* of the banner and of the palette: reads `config.json` again; read, the settings
    /// are the file's with what was changed since CtrlGit started laid over them, and saving
    /// starts again.
    pub(crate) fn retry_reading_settings(&mut self) {
        match ctrlgit_core::config::retry_reading_config(&mut self.config) {
            Ok(problem) => {
                self.settings_state.sync_inputs_from_config(&self.config);
                // What the window took from the defaults at its start, as the file has it now:
                // left as they were, the next frame wrote them over the file's (review of the
                // 0.34, minor 23). The repository tabs are not given back (`docs/ROADMAP.md`).
                self.graph_columns_from_config();
                self.sidebar_state.take_saved_sections(&self.config);
                self.settings_state.save_error = None;
                let read = format!(
                    "Read the settings from {}: they are saved again.",
                    ctrlgit_core::config::get_config_path().display()
                );
                self.set_status_named(match problem {
                    Some(problem) => format!("{read} {}", config_problem_message(&problem)),
                    None => read,
                });
            }
            Err(ctrlgit_core::config::RetryFailed::NotRead(why)) => self.set_status_named(format!(
                "Could not read {} ({why}): the settings are still not saved.",
                ctrlgit_core::config::get_config_path().display()
            )),
            Err(ctrlgit_core::config::RetryFailed::NotSaved(why)) => {
                self.set_status_named(format!(
                    "Read {}, but could not write it ({why}): the settings are still not saved.",
                    ctrlgit_core::config::get_config_path().display()
                ))
            }
        }
    }

    /// The banner of a `config.json` that could not be read, above the graph and the first
    /// screen: the file, why, and **Retry** and **Show in Folder**. Nothing when it was read.
    pub(super) fn render_config_file_banner(&mut self, ui: &mut egui::Ui) {
        let Some(why) = self.config.file_unread.clone() else {
            return;
        };
        let path = ctrlgit_core::config::get_config_path();
        let detail = format!(
            "CtrlGit could not read {} ({why}), so it started with the default settings and \
             leaves that file as it is. Changes made now last until CtrlGit closes.",
            path.display()
        );
        let tone = warning();
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(tone.gamma_multiply(0.10))
            .stroke(Stroke::new(1.0, tone.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    paint_codicon(ui.painter(), icon_rect, Codicon::Warning, tone);
                    ui.label(
                        egui::RichText::new(SETTINGS_NOT_SAVED)
                            .font(font_body())
                            .strong()
                            .color(text_bright()),
                    );
                });
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&detail)
                            .font(font_small())
                            .color(text_muted()),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(solid_button("Retry", Tone::Accent))
                        .on_hover_text("Read the settings file again")
                        .clicked()
                    {
                        self.retry_reading_settings();
                    }
                    if ui.button("Show in Folder").clicked() {
                        let folder = path
                            .parent()
                            .map(std::path::Path::to_path_buf)
                            .unwrap_or_default();
                        crate::external::open(&self.repaint, folder, |e| {
                            format!("Could not open the file manager: {e}")
                        });
                    }
                });
            });
    }
}
