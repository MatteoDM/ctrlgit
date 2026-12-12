//! The git CtrlGit runs, checked when the window opens and whenever its executable changes in
//! Settings: missing, or older than CtrlGit needs, it is said in a banner above the graph
//! before anything fails, with the way to fix it.

use super::*;
use ctrlgit_core::ops::{GitInstallation, RECOMMENDED_GIT};

/// What the banner says under the title of a git older than [`RECOMMENDED_GIT`]: that CtrlGit
/// is tested from that version on, and what the tests found wrong with older ones
/// (`scripts/test-guard-with-git.sh`, `docs/ROADMAP.md`): with 2.43 and 2.44 a few readings
/// (the conflict preview of a rebase), below 2.43 also what CtrlGit says about a push, below
/// 2.37 the confirmations' lists of what goes (the guard's tests pass with 2.39 and 2.42: the
/// release review of 0.31, minor 20). A warning, never a block (Matteo, 06/12/2026).
fn old_git_detail() -> String {
    format!(
        "CtrlGit is tested with Git {}.{} and later. Most of it works with an older git, but \
         some of what it shows may be wrong (such as the conflicts a rebase would stop on), with \
         a git older than 2.43 also what CtrlGit says about a refused or forced push, and with \
         one older than 2.37 what a discard or a Hard Reset throws away, as its confirmation \
         lists it. What needs a newer git (Stash Staged Changes) says so when used. Update Git, \
         or choose a newer one in Settings → General.",
        RECOMMENDED_GIT.0, RECOMMENDED_GIT.1
    )
}

/// Where Git is downloaded from, for the banner's button.
const GIT_DOWNLOAD_URL: &str = "https://git-scm.com/downloads";

/// What the check knows: the executable it checked (`None`: the one on PATH), the answer, and
/// the thread asking while it has none.
#[derive(Default)]
pub struct GitCheck {
    checked_for: Option<Option<PathBuf>>,
    pub installation: Option<GitInstallation>,
    answer: Option<Receiver<GitInstallation>>,
    /// *Dismiss* of an old git's banner, for this executable.
    dismissed: bool,
}

impl CtrlGitApp {
    /// Starts the check when the executable to run changed (a comparison a frame), and takes
    /// the answer of the one running.
    pub(super) fn keep_git_checked(&mut self) {
        let wanted = self.config.custom_git_executable();
        let changed = match &self.git_check.checked_for {
            None => true,
            Some(checked) => checked.as_deref() != wanted,
        };
        if changed {
            self.git_check.checked_for = Some(wanted.map(std::path::Path::to_path_buf));
            self.git_check.dismissed = false;
            let (tx, rx) = crossbeam_channel::bounded(1);
            let repaint = self.repaint.clone();
            let spawned = std::thread::Builder::new()
                .name("ctrlgit-git-check".into())
                .spawn(move || {
                    let _ = tx.send(ctrlgit_core::ops::check_git_installation());
                    repaint.request_repaint();
                });
            self.git_check.answer = spawned.is_ok().then_some(rx);
        }
        if let Some(installation) = self
            .git_check
            .answer
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            self.git_check.installation = Some(installation);
            self.git_check.answer = None;
            // The menus grey out what this git can't do, before it is tried.
            crate::branch_menu::set_conflict_preview_unavailable(
                self.conflict_preview_unavailable(),
            );
        }
    }

    /// The banner of a missing or old git, above the graph (and above the first screen).
    pub(super) fn render_git_check_banner(&mut self, ui: &mut egui::Ui) {
        let (title, detail, tone) = match &self.git_check.installation {
            Some(GitInstallation::Missing { reason }) => (
                "Git was not found".to_string(),
                format!(
                    "CtrlGit runs git for everything. Install Git, or choose its executable in \
                     Settings → General. ({reason})"
                ),
                danger(),
            ),
            Some(GitInstallation::Old { version }) if !self.git_check.dismissed => (
                format!(
                    "{version} is older than Git {}.{}",
                    RECOMMENDED_GIT.0, RECOMMENDED_GIT.1
                ),
                old_git_detail(),
                warning(),
            ),
            _ => return,
        };
        let missing = matches!(
            self.git_check.installation,
            Some(GitInstallation::Missing { .. })
        );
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
                        egui::RichText::new(&title)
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
                        .add(solid_button("Choose Git Executable…", Tone::Accent))
                        .clicked()
                    {
                        self.open_settings_page(crate::settings::SettingsCategory::General);
                    }
                    if ui
                        .button("Download Git")
                        .on_hover_text(GIT_DOWNLOAD_URL)
                        .clicked()
                    {
                        crate::external::open(&self.repaint, GIT_DOWNLOAD_URL, |e| {
                            format!("Could not open the browser: {e}")
                        });
                    }
                    if ui
                        .button("Check Again")
                        .on_hover_text("Look for git again, after installing it")
                        .clicked()
                    {
                        self.git_check.checked_for = None;
                    }
                    if !missing && ui.button("Dismiss").clicked() {
                        self.git_check.dismissed = true;
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    /// An old git is said with what it may cost, and never blocks anything (criterion 2 of
    /// the 1.0).
    #[test]
    fn an_old_git_is_said_with_the_guard_tested_from_the_recommended_version() {
        let detail = super::old_git_detail();
        assert!(
            detail.starts_with("CtrlGit is tested with Git 2.45 and later.")
                && detail.contains(
                    "with a git older than 2.43 also what CtrlGit says about a refused or forced \
                     push, and with one older than 2.37 what a discard or a Hard Reset throws \
                     away, as its confirmation lists it."
                )
                // The guard's tests pass with 2.39 and 2.42 (the release review of 0.31, minor
                // 20): the confirmations are not said wrong below 2.43.
                && !detail.contains("2.43 also what a discard"),
            "{detail}"
        );
    }
}
