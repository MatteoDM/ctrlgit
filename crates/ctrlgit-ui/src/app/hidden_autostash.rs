//! The note above the graph while git keeps uncommitted changes where no list shows them: a pull or a
//! merge was stopped before it began, by a terminal or by a CtrlGit that was closed or killed
//! meanwhile (one of CtrlGit's own that fails brings them back itself: `ops::hidden_autostash`).

use super::*;
use ctrlgit_core::ops::PUT_IN_THE_STASH_LIST;

pub(crate) const SET_ASIDE_IN_NO_LIST: &str =
    "A pull or a merge was stopped here, and your uncommitted changes are set aside, in no list";

impl CtrlGitApp {
    /// Not while an action runs here: a pull has its own set aside meanwhile.
    pub(super) fn render_hidden_autostash_note(&mut self, ui: &mut egui::Ui) {
        let there = self
            .repo_state
            .as_ref()
            .is_some_and(|repo| repo.changes_set_aside && repo.operation.is_none());
        if !there || self.repo_busy(&self.repo_root) {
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
                        egui::RichText::new(SET_ASIDE_IN_NO_LIST)
                            .font(font_body())
                            .strong()
                            .color(text_bright()),
                    );
                });
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "If nothing is running it any more, put them in the stash list: then \
                             apply the stash to have them back. After a squash merge the next \
                             commit brings them back by itself.",
                        )
                        .font(font_small())
                        .color(text_muted()),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                if ui
                    .button(PUT_IN_THE_STASH_LIST)
                    .on_hover_text("git merge --quit")
                    .clicked()
                {
                    self.put_autostash_in_the_list();
                }
            });
    }

    fn put_autostash_in_the_list(&mut self) {
        self.queue_local_job("Putting your changes in the stash list", None, |root| {
            ctrlgit_core::ops::list_the_autostash(root)
                .map(|()| {
                    "Your uncommitted changes are in the stash list (its 'autostash' entry): apply \
                     it to have them back"
                        .to_string()
                })
                .map_err(|e| failed("Could not put the changes in the stash list", e))
        });
    }
}
