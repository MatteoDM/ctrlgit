//! What merging a branch into the one checked out, or rebasing onto it, would leave in
//! conflict, shown before either runs (GitKraken's and Tower's conflict preview): read with
//! `git merge-tree --write-tree`, off the window's thread, the working tree untouched.

use super::*;
use ctrlgit_core::ops::{MergePreview, REBASE_PREVIEW_COMMITS, RebasePreview};

/// The preview of merging and rebasing with `branch`, for the dialog.
#[derive(Debug, Clone)]
pub struct ConflictPreviewForm {
    /// The branch (or remote branch) merged in or rebased onto.
    pub branch: String,
    /// The branch checked out, which the merge or the rebase changes.
    pub current: String,
    pub merge: Result<MergePreview, String>,
    pub rebase: Result<RebasePreview, String>,
    /// A merge, rebase, cherry-pick or revert in progress: the preview is shown, its buttons are
    /// not (git refuses to start another until it is finished or aborted).
    pub in_progress: Option<String>,
}

/// What the dialog's buttons asked.
pub(super) enum PreviewAnswer {
    Close,
    Run(BranchAction),
}

/// One line of the preview: a mark, then the sentence, in the colour of what it says.
fn verdict(ui: &mut egui::Ui, clean: bool, text: &str) {
    ui.horizontal_wrapped(|ui| {
        let (icon, _) = ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
        let (codicon, color) = if clean {
            (Codicon::Check, success())
        } else {
            (Codicon::Warning, warning())
        };
        paint_codicon(ui.painter(), icon, codicon, color);
        ui.add(egui::Label::new(egui::RichText::new(text).color(text_primary())).wrap());
    });
}

/// The paths in conflict, as many as fit in a few rows of a list that scrolls.
fn conflict_list(ui: &mut egui::Ui, id: &str, paths: &[String]) {
    let row_h = crate::theme::list_row_h();
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(row_h * 6.0)
        .auto_shrink([false, true])
        .show_rows(ui, row_h, paths.len(), |ui, rows| {
            for path in &paths[rows] {
                ui.add(
                    egui::Label::new(egui::RichText::new(path).font(font_code()).color(warning()))
                        .truncate(),
                );
            }
        });
}

/// The body of *Conflict Preview*: the merge, the rebase, and the buttons that run them.
pub(super) fn render_conflict_preview(
    ui: &mut egui::Ui,
    form: &ConflictPreviewForm,
    focus_now: bool,
) -> Option<PreviewAnswer> {
    let mut answer = None;
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        answer = Some(PreviewAnswer::Close);
    }
    let (branch, current) = (&form.branch, &form.current);
    ui.label(
        egui::RichText::new(format!("Merge '{branch}' into '{current}'"))
            .font(font_heading())
            .color(text_bright()),
    );
    match &form.merge {
        Ok(merge) if merge.conflicts.is_empty() => verdict(ui, true, "No conflicts"),
        Ok(merge) => {
            verdict(
                ui,
                false,
                &format!("{} in conflict:", count(merge.conflicts.len(), "file")),
            );
            conflict_list(ui, "preview_merge_conflicts", &merge.conflicts);
        }
        Err(e) => verdict(ui, false, &format!("Could not preview the merge: {e}")),
    }
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(format!("Rebase '{current}' onto '{branch}'"))
            .font(font_heading())
            .color(text_bright()),
    );
    match &form.rebase {
        Ok(rebase) if rebase.commits == 0 => {
            verdict(ui, true, &format!("'{current}' has no commit to replay"))
        }
        Ok(rebase) if rebase.not_replayed => verdict(
            ui,
            true,
            &format!(
                "{} commit(s) to replay. This Git is older than 2.44 and can't replay them one by one here: the merge above is a guide",
                rebase.commits
            ),
        ),
        Ok(RebasePreview {
            stop: Some(stop),
            commits,
            ..
        }) => {
            let short = &stop.hash[..7.min(stop.hash.len())];
            verdict(
                ui,
                false,
                &format!(
                    "Stops at commit {} of {commits}, {short} \"{}\", on {}:",
                    stop.index,
                    stop.subject,
                    count(stop.conflicts.len(), "file")
                ),
            );
            conflict_list(ui, "preview_rebase_conflicts", &stop.conflicts);
        }
        Ok(rebase) if rebase.checked < rebase.commits => verdict(
            ui,
            true,
            &format!(
                "The first {} of {} commits replay without conflicts (later ones are not checked)",
                REBASE_PREVIEW_COMMITS.min(rebase.checked),
                rebase.commits
            ),
        ),
        Ok(rebase) => verdict(
            ui,
            true,
            &format!("{} without conflicts", replay(rebase.commits)),
        ),
        Err(e) => verdict(ui, false, &format!("Could not preview the rebase: {e}")),
    }
    ui.add_space(6.0);
    ui.add(
        egui::Label::new(
            egui::RichText::new(
                "Computed from the commits with git merge-tree: uncommitted changes are not counted, and nothing was changed.",
            )
            .font(font_small())
            .color(text_dim()),
        )
        .wrap(),
    );
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if super::prompt_modal::safe_choice(ui, "Close (Esc)", focus_now) {
            answer = Some(PreviewAnswer::Close);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Right to left: *Merge*, which rewrites nothing, is the main button, at the right.
            // Neither runs while another operation is in progress: git would refuse it.
            let blocked = form
                .in_progress
                .as_ref()
                .map(|op| format!("Finish or abort the {op} in progress first"));
            ui.add_enabled_ui(blocked.is_none(), |ui| {
                if ui
                    .add(crate::buttons::solid_button(
                        format!("Merge '{branch}'"),
                        crate::buttons::Tone::Accent,
                    ))
                    .on_disabled_hover_text(blocked.clone().unwrap_or_default())
                    .clicked()
                {
                    answer = Some(PreviewAnswer::Run(BranchAction::MergeIntoCurrent(
                        branch.clone(),
                    )));
                }
                if ui
                    .button(format!("Rebase onto '{branch}'"))
                    .on_disabled_hover_text(blocked.clone().unwrap_or_default())
                    .clicked()
                {
                    answer = Some(PreviewAnswer::Run(BranchAction::RebaseCurrentOnto(
                        branch.clone(),
                    )));
                }
            });
        });
    });
    answer
}

impl CtrlGitApp {
    /// Why the conflict preview can't run with the git CtrlGit runs (older than 2.38), from
    /// the version the window's git check read: never a git process.
    pub(crate) fn conflict_preview_unavailable(&self) -> Option<String> {
        let version = match &self.git_check.installation {
            Some(ctrlgit_core::ops::GitInstallation::Ready { version })
            | Some(ctrlgit_core::ops::GitInstallation::Old { version }) => {
                ctrlgit_core::ops::parse_git_version(version)
            }
            _ => None,
        };
        ctrlgit_core::ops::conflict_preview_unavailable(version)
    }

    /// *Preview Conflicts…* with `branch`: the merge and the rebase are read off the window's
    /// thread, then shown with buttons that run them.
    pub(crate) fn open_conflict_preview(&mut self, branch: String) {
        if let Some(reason) = self.conflict_preview_unavailable() {
            self.set_status(reason);
            return;
        }
        let in_progress = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.operation.clone());
        let Some(current) = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.branch.clone())
        else {
            self.set_status("Check out a branch to preview a merge or a rebase into it");
            return;
        };
        self.read_then(
            "conflict preview",
            move |root| ConflictPreviewForm {
                in_progress,
                merge: ctrlgit_core::ops::preview_merge(root, "HEAD", &branch)
                    .map_err(|e| e.to_string()),
                rebase: ctrlgit_core::ops::preview_rebase(root, &branch, "HEAD")
                    .map_err(|e| e.to_string()),
                branch,
                current,
            },
            |app, form| {
                app.offer_modal(PromptModal::ConflictPreview(Box::new(form)));
            },
        );
    }
}

/// `n` things, as people write it: "1 file", "3 files".
fn count(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

/// "1 commit replays", "3 commits replay".
fn replay(n: usize) -> String {
    if n == 1 {
        "1 commit replays".to_string()
    } else {
        format!("{n} commits replay")
    }
}
