//! Work on local branches reached from their menus and the palette alike: the upstream set,
//! changed or taken away without a push, and the clean-up of the branches merged or whose
//! remote branch is gone.

use super::*;

impl CtrlGitApp {
    /// The remote branches local branch `branch` can track: the one with its name first, then
    /// the others, its upstream now named as such. No `origin/HEAD`.
    pub(super) fn upstream_pick_items(&self, branch: &str) -> Vec<PickItem> {
        let Some(repo) = self.repo_state.as_ref() else {
            return Vec::new();
        };
        let upstream = repo
            .branches
            .iter()
            .find(|b| b.name == branch)
            .and_then(|b| b.upstream.as_ref())
            .map(|u| u.name.as_str());
        let mut items: Vec<PickItem> = repo
            .remote_branches
            .iter()
            .filter(|b| !b.name.ends_with("/HEAD"))
            .map(|b| PickItem {
                label: b.name.clone(),
                detail: if upstream == Some(b.name.as_str()) {
                    "upstream now".to_string()
                } else {
                    "remote".to_string()
                },
                value: b.name.clone(),
            })
            .collect();
        // Stable: the remotes keep their order among the branches named like this one.
        items.sort_by_key(|item| {
            ctrlgit_core::ops::local_name_of_remote_branch(&item.value) != branch
        });
        items
    }

    /// *Set Upstream…* of local branch `branch`: the remote branch is the palette's second
    /// step, answered in `handle_palette_pick`. What is missing is said instead.
    pub(crate) fn set_upstream_prompt(&mut self, branch: String) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        if repo.remotes.is_empty() {
            self.set_status("This repository has no remote: add one first (the + of REMOTE in the sidebar, or Git: Add Remote… in the palette)");
            return;
        }
        let items = self.upstream_pick_items(&branch);
        if items.is_empty() {
            self.set_status(format!(
                "No remote branch to track yet: push '{branch}' and set its upstream, or fetch"
            ));
            return;
        }
        let title = format!("Upstream of '{branch}' (nothing is pushed)");
        self.upstream_of = Some(branch);
        self.command_palette
            .open_pick(PickKind::SetUpstream, title, items);
    }

    /// The second step of *Set Upstream…* chose remote branch `upstream`.
    pub(super) fn set_upstream_to(&mut self, upstream: String) {
        let Some(branch) = self.upstream_of.take() else {
            return;
        };
        self.queue_local_job(
            &format!("Setting the upstream of '{branch}'"),
            None,
            move |root| {
                ctrlgit_core::ops::set_upstream(root, &branch, &upstream)
                    .map(|()| format!("'{branch}' now tracks '{upstream}'"))
                    .map_err(|e| format!("Could not set the upstream of '{branch}': {e}"))
            },
        );
    }

    /// *Unset Upstream* of local branch `branch`: both branches stay where they are.
    pub(super) fn unset_upstream_of(&mut self, branch: String) {
        let upstream = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.branches.iter().find(|b| b.name == branch))
            .and_then(|b| b.upstream.as_ref())
            .map(|u| u.name.clone());
        self.queue_local_job(
            &format!("Unsetting the upstream of '{branch}'"),
            None,
            move |root| {
                ctrlgit_core::ops::unset_upstream(root, &branch)
                    .map(|()| match upstream {
                        Some(upstream) => format!("'{branch}' no longer tracks '{upstream}'"),
                        None => format!("'{branch}' no longer tracks a remote branch"),
                    })
                    .map_err(|e| format!("Could not unset the upstream of '{branch}': {e}"))
            },
        );
    }
}
/// *Clean Up Branches…*: what the read found, and the user's choice of what goes.
#[derive(Debug, Clone)]
pub struct BranchCleanupForm {
    pub cleanup: ctrlgit_core::ops::BranchCleanup,
    /// One per branch of `cleanup`: deleted when ticked.
    pub ticked: Vec<bool>,
    /// The branches not merged may go too, with `git branch -D`: asked apart, never by default.
    pub force: bool,
}

impl BranchCleanupForm {
    pub fn new(cleanup: ctrlgit_core::ops::BranchCleanup) -> Self {
        // Merged branches are ticked, the main line and the ones only -D deletes are not.
        let ticked = cleanup
            .branches
            .iter()
            .map(|b| b.merged && !b.main_line)
            .collect();
        Self {
            cleanup,
            ticked,
            force: false,
        }
    }

    /// The branches that go: ticked, and when not merged only with `force`. `(-d, -D)`.
    pub fn chosen(&self) -> (Vec<String>, Vec<String>) {
        let mut merged = Vec::new();
        let mut forced = Vec::new();
        for (branch, ticked) in self.cleanup.branches.iter().zip(&self.ticked) {
            if !ticked {
                continue;
            }
            if !branch.needs_force() {
                merged.push(branch.name.clone());
            } else if self.force {
                forced.push(branch.name.clone());
            }
        }
        (merged, forced)
    }
}

/// What the dialog's buttons asked.
pub(super) enum CleanupAnswer {
    Cancel,
    Delete {
        merged: Vec<String>,
        forced: Vec<String>,
    },
}

/// Why a branch of the clean-up is offered, said beside it.
fn cleanup_reason(branch: &ctrlgit_core::ops::CleanupBranch, head: Option<&str>) -> String {
    let into = head.map_or("HEAD".to_string(), |h| format!("'{h}'"));
    let mut reason = match (branch.merged, branch.gone) {
        (true, true) => format!("merged into {into}, remote branch gone"),
        (true, false) => format!("merged into {into}"),
        (false, _) => "remote branch gone, not merged: only -D deletes it".to_string(),
    };
    if branch.main_line {
        reason.push_str("; main line, kept unless ticked");
    }
    reason
}

/// The body of *Clean Up Branches*: the list to tick, the -D choice, the buttons.
pub(super) fn render_branch_cleanup(
    ui: &mut egui::Ui,
    form: &mut BranchCleanupForm,
    focus_now: bool,
) -> Option<CleanupAnswer> {
    let mut answer = None;
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        answer = Some(CleanupAnswer::Cancel);
    }
    let head = form.cleanup.head.clone();
    ui.add(
        egui::Label::new(
            egui::RichText::new(match &head {
                Some(head) => format!(
                    "Local branches merged into '{head}', or whose branch on the remote is gone. The ticked ones are deleted with git branch -d, which keeps any branch with commits found nowhere else."
                ),
                None => "Local branches merged into HEAD, or whose branch on the remote is gone. The ticked ones are deleted with git branch -d, which keeps any branch with commits found nowhere else.".to_string(),
            })
            .color(text_primary()),
        )
        .wrap(),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.small_button("Tick all").clicked() {
            form.ticked.iter_mut().for_each(|t| *t = true);
        }
        if ui.small_button("Tick none").clicked() {
            form.ticked.iter_mut().for_each(|t| *t = false);
        }
    });
    let row_h = crate::theme::list_row_h();
    let force = form.force;
    // Twelve rows, fewer in a low window: the dialog's title and buttons stay on screen (what
    // is around the list takes about 280 points).
    let room = ui.ctx().viewport_rect().height() - ui_px(280.0);
    egui::ScrollArea::vertical()
        .max_height((row_h * 12.0).min(room).max(row_h * 3.0))
        .auto_shrink([false, true])
        .show_rows(ui, row_h, form.cleanup.branches.len(), |ui, rows| {
            for index in rows {
                let branch = &form.cleanup.branches[index];
                let usable = !branch.needs_force() || force;
                let reason = cleanup_reason(branch, head.as_deref());
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(usable, |ui| {
                        let mut ticked = form.ticked[index] && usable;
                        if ui
                            .add(crate::toggles::CheckBox::new(&mut ticked, &branch.name))
                            .changed()
                        {
                            form.ticked[index] = ticked;
                        }
                    });
                    ui.add(
                        egui::Label::new(egui::RichText::new(reason).font(font_small()).color(
                            if branch.needs_force() {
                                warning()
                            } else {
                                text_dim()
                            },
                        ))
                        .truncate(),
                    );
                });
            }
        });
    let unmerged = form
        .cleanup
        .branches
        .iter()
        .filter(|b| b.needs_force())
        .count();
    if unmerged > 0 {
        ui.add_space(6.0);
        let forced = ui.add(
            crate::toggles::CheckBox::new(
                &mut form.force,
                format!(
                    "Also delete the {unmerged} not merged (git branch -D): their commits stay only in the reflog"
                ),
            )
            .color(warning()),
        );
        // Asking for -D is asking for them: they get ticked, and can be unticked one by one.
        if forced.changed() && form.force {
            for (branch, ticked) in form.cleanup.branches.iter().zip(form.ticked.iter_mut()) {
                if branch.needs_force() {
                    *ticked = true;
                }
            }
        }
    }
    if !form.cleanup.in_other_worktrees.is_empty() {
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!(
                    "Kept, checked out in another worktree: {}",
                    form.cleanup.in_other_worktrees.join(", ")
                ))
                .font(font_small())
                .color(text_dim()),
            )
            .wrap(),
        );
    }
    ui.add_space(12.0);
    let (merged, forced) = form.chosen();
    let count = merged.len() + forced.len();
    ui.horizontal(|ui| {
        if super::prompt_modal::safe_choice(ui, "Cancel (Esc)", focus_now) {
            answer = Some(CleanupAnswer::Cancel);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = match (count, forced.len()) {
                (1, 0) => "Delete 1 Branch".to_string(),
                (n, 0) => format!("Delete {n} Branches"),
                (n, f) => format!("Delete {n} Branches ({f} with -D)"),
            };
            if ui
                .add_enabled(count > 0, solid_button(label, Tone::Danger))
                .clicked()
            {
                answer = Some(CleanupAnswer::Delete { merged, forced });
            }
        });
    });
    answer
}

/// Deletes the branches the clean-up chose, `merged` with `git branch -d` and `forced` with
/// `-D`, and says what went and what git kept.
pub(super) fn run_branch_cleanup(
    root: &str,
    merged: &[String],
    forced: &[String],
) -> Result<String, String> {
    let mut deleted = Vec::new();
    let mut not_merged = Vec::new();
    let mut kept = Vec::new();
    for (names, force) in [(merged, false), (forced, true)] {
        if names.is_empty() {
            continue;
        }
        let done = ctrlgit_core::ops::delete_branches(root, names, force)
            .map_err(|e| format!("Clean up failed: {e}"))?;
        // Nothing else may have their commits: what brings them back is said.
        if force {
            not_merged.extend(done.were_at);
        }
        deleted.extend(done.deleted);
        kept.extend(done.kept);
    }
    let mut status = match deleted.len() {
        0 => "No branch was deleted".to_string(),
        1 => format!("Deleted branch '{}'", deleted[0]),
        n => format!("Deleted {n} branches"),
    };
    if !not_merged.is_empty() {
        let shown: Vec<String> = (not_merged.iter().take(3))
            .map(|(name, at)| format!("'{name}' was at {at}"))
            .collect();
        let more = match not_merged.len() - shown.len() {
            0 => String::new(),
            more => format!(" and {more} more, in the Git Console"),
        };
        status.push_str(&format!(" (not merged: {}{more})", shown.join(", ")));
    }
    for (name, reason) in kept.iter().take(3) {
        status.push_str(&format!("; kept '{name}': {reason}"));
    }
    if kept.len() > 3 {
        status.push_str(&format!("; and {} more kept", kept.len() - 3));
    }
    if deleted.is_empty() {
        Err(status)
    } else {
        Ok(status)
    }
}

impl CtrlGitApp {
    /// *Clean Up Branches…*: reads which local branches are merged or lost their remote
    /// branch (two `for-each-ref`, off the window's thread), then asks which go.
    pub(crate) fn open_branch_cleanup(&mut self) {
        let asked_in = self.repo_root.clone();
        self.read_then(
            "branches to clean up",
            ctrlgit_core::ops::branch_cleanup,
            move |app, cleanup| match cleanup {
                Ok(cleanup) if cleanup.branches.is_empty() => {
                    let into = cleanup
                        .head
                        .map_or("HEAD".to_string(), |head| format!("'{head}'"));
                    let mut status = format!(
                        "No branch to clean up: none is merged into {into} or lost its remote branch"
                    );
                    if !cleanup.in_other_worktrees.is_empty() {
                        status.push_str(&format!(
                            " (checked out in another worktree: {})",
                            cleanup.in_other_worktrees.join(", ")
                        ));
                    }
                    app.set_status(status);
                }
                Ok(cleanup) => {
                    app.offer_modal(asked_in, PromptModal::CleanUpBranches(Box::new(
                        BranchCleanupForm::new(cleanup),
                    )));
                }
                Err(e) => app.set_status(format!("Could not read the branches to clean up: {e}")),
            },
        );
    }
}

/// What the status line says of a rebase that did not end as planned: "Rebase failed: …", or,
/// for one that finished but could not put back every untracked file it set aside, what it says
/// of them as it is.
pub(crate) fn rebase_failed(error: ctrlgit_core::AppError) -> String {
    match error {
        ctrlgit_core::AppError::PartlyDone(message) => message,
        error => format!("Rebase failed: {error}"),
    }
}

/// What the status line of a rebase adds about the branches stacked on its commits that moved
/// with them (`--update-refs`): nothing when none did.
pub(crate) fn stacked_note(moved: &[String]) -> String {
    match moved {
        [] => String::new(),
        [one] => format!(" '{one}', stacked on its commits, moved with them."),
        many => format!(
            " {} branches stacked on its commits moved with them: {}.",
            many.len(),
            many.iter()
                .map(|name| format!("'{name}'"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}
