//! git's view of the working tree: when the refresh finds `git status` disagreeing with the
//! files (`ctrlgit_core::git::status_choice`, its untracked cache out of date), a note above
//! the graph says so, and *Repair Git's File Status* (`ops::refresh_git_view`) rewrites the index so
//! that git — CtrlGit's and the one in a terminal — sees the files again. Also in the
//! *Repository* menu and the palette, for git in a terminal whose caches CtrlGit doesn't read.

use super::*;

/// The note's title, which the tests look for.
pub(crate) const GIT_VIEW_NOTE: &str = "Git's view of the working tree is out of date";

impl CtrlGitApp {
    /// Whether the refresh found `git status` out of date in the repository open.
    pub(crate) fn git_view_out_of_date(&self) -> bool {
        self.repo_state
            .as_ref()
            .is_some_and(|repo| repo.working.git_view_out_of_date)
    }

    /// Rewrites the index from the files without git's untracked cache and file system
    /// monitor, on the repository's queue; the refresh after it reads the status again.
    pub(crate) fn refresh_git_view(&mut self) {
        self.git_view_note_dismissed = None;
        self.queue_local_job("Refreshing Git's view of the working tree", None, |root| {
            ctrlgit_core::ops::refresh_git_view(root)
                .map_err(|e| format!("Could not refresh Git's view of the working tree: {e}"))
        });
    }

    /// The note above the graph while git's view is out of date: what it means, *Refresh Git's
    /// View*, *Dismiss* (until it is found out of date again).
    pub(super) fn render_git_view_note(&mut self, ui: &mut egui::Ui) {
        if !self.git_view_out_of_date() {
            // Found right again: a later disagreement shows the note again.
            if self.git_view_note_dismissed.as_deref() == Some(self.repo_root.as_str()) {
                self.git_view_note_dismissed = None;
            }
            return;
        }
        if self.git_view_note_dismissed.as_deref() == Some(self.repo_root.as_str()) {
            return;
        }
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
                        egui::RichText::new(GIT_VIEW_NOTE)
                            .font(font_body())
                            .strong()
                            .color(text_bright()),
                    );
                });
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "git status lists files that are not there, or misses some: its \
                             untracked cache (or, for git in a terminal, its file system \
                             monitor) missed changes. CtrlGit shows the files as they are.",
                        )
                        .font(font_small())
                        .color(text_muted()),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(solid_button(
                            super::top_bar::REPAIR_GIT_FILE_STATUS,
                            Tone::Accent,
                        ))
                        .on_hover_text(
                            "Rewrite the index from the files (git status without its untracked \
                             cache and file system monitor): git, here and in a terminal, sees \
                             them again. Your configuration is not changed.",
                        )
                        .clicked()
                    {
                        self.refresh_git_view();
                    }
                    if ui
                        .button("Dismiss")
                        .on_hover_text("Until git's view is found out of date again")
                        .clicked()
                    {
                        self.git_view_note_dismissed = Some(self.repo_root.clone());
                    }
                });
            });
    }
}
