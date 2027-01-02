//! *Remove Worktree*, with its branch here and on its remote, and *Prune Worktrees*: what goes with a
//! worktree is read on a thread as the dialog opens, named before the click, and read again by the job,
//! which does what the dialog showed or nothing.

use super::question_read::QuestionRead;
use super::submodules::{commands, listed, sentence, short_hash, work_lost_words};
use super::*;
use ctrlgit_core::ops::{ForgottenWorktree, WorktreeLoss};

/// *Remove Worktree*, with its branch and that branch on its remote.
#[derive(Debug, Clone)]
pub struct WorktreeRemoveForm {
    pub path: String,
    pub branch: Option<String>,
    /// The branch's upstream, `(remote, branch)`, when it has one that is not gone.
    pub upstream: Option<(String, String)>,
    pub locked: bool,
    pub delete_branch: bool,
    pub delete_remote: bool,
    pub force: bool,
    /// Where files set aside for a rebase there wait, read when the dialog opened.
    pub set_aside: Option<String>,
    /// What goes with it.
    pub loss: QuestionRead<WorktreeLoss>,
}

/// *Prune Worktrees*: the worktrees whose folder is gone, and what goes with each.
#[derive(Debug, Clone)]
pub struct PruneForm {
    pub read: QuestionRead<Vec<ForgottenWorktree>>,
    /// Which are ticked, once read: those that lose nothing.
    pub ticked: Vec<bool>,
}

impl CtrlGitApp {
    /// The linked worktrees that can be removed, for the palette's second step.
    pub(crate) fn open_worktree_pick(&mut self) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let items: Vec<PickItem> = repo
            .worktrees
            .iter()
            .filter(|w| !w.main && !w.current && !w.prunable)
            .map(|w| PickItem {
                label: w
                    .branch
                    .clone()
                    .unwrap_or_else(|| format!("detached at {}", short_hash(&w.hash))),
                detail: w.path.clone(),
                value: w.path.clone(),
            })
            .collect();
        self.command_palette
            .open_pick(PickKind::RemoveWorktree, "Remove worktree", items);
    }

    /// *Remove Worktree…* of the worktree at `path`, its branch (and its remote branch) ticked
    /// as asked. A remote branch of another name is never ticked: a branch made from
    /// `origin/develop` follows it, and it is everyone's (WORKTREE-7 of the search for lost work).
    pub(crate) fn open_remove_worktree(
        &mut self,
        path: &str,
        delete_branch: bool,
        delete_remote: bool,
    ) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let Some(wt) = repo.worktrees.iter().find(|w| w.path == path) else {
            self.set_status(format!("No worktree at '{path}'"));
            return;
        };
        if wt.main || wt.current {
            self.set_status(if wt.main {
                "The main worktree can't be removed".to_string()
            } else {
                "This worktree is the one open: open another one to remove it".to_string()
            });
            return;
        }
        let upstream = wt.branch.as_ref().and_then(|name| {
            repo.branches
                .iter()
                .find(|b| &b.name == name)
                .and_then(|b| b.upstream.as_ref())
                .filter(|u| !u.gone && !u.remote.is_empty() && !u.branch.is_empty())
                .map(|u| (u.remote.clone(), u.branch.clone()))
        });
        let same_name = upstream.as_ref().map(|(_, branch)| branch) == wt.branch.as_ref();
        let (root, folder) = (self.repo_root.clone(), wt.path.clone());
        let form = WorktreeRemoveForm {
            path: wt.path.clone(),
            delete_branch: delete_branch && wt.branch.is_some(),
            delete_remote: delete_remote && upstream.is_some() && same_name,
            branch: wt.branch.clone(),
            upstream,
            locked: wt.locked.is_some(),
            force: false,
            set_aside: ctrlgit_core::ops::set_aside_waiting(&wt.path)
                .map(|folder| folder.display().to_string()),
            loss: QuestionRead::start(&self.repaint, move || {
                Ok(ctrlgit_core::ops::worktree_loss(&root, &folder))
            }),
        };
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::RemoveWorktree(Box::new(form)),
        );
    }

    /// *Prune Worktrees…*.
    pub(crate) fn open_prune_worktrees(&mut self) {
        let root = self.repo_root.clone();
        let form = PruneForm {
            read: QuestionRead::start(&self.repaint, move || {
                Ok(ctrlgit_core::ops::forgotten_worktrees(&root))
            }),
            ticked: Vec::new(),
        };
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::PruneWorktrees(Box::new(form)),
        );
    }
}

/// The list of what goes, as tall as the window leaves beside `around`, what the dialog draws above and
/// below it: it scrolls past that, and the buttons stay in the smallest window.
fn list_in(ui: &mut egui::Ui, around: f32, add_contents: impl FnOnce(&mut egui::Ui)) {
    let viewport = ui.ctx().viewport_rect().height();
    let room = (viewport - crate::theme::ui_px(around)).max(crate::theme::ui_px(90.0));
    egui::ScrollArea::vertical()
        .id_salt("what-goes")
        .max_height(room)
        // Else the height the window was first made with: what it read came after.
        .min_scrolled_height(room)
        .auto_shrink([false, true])
        .show(ui, add_contents);
}

/// What goes with a worktree, named; nothing when nothing does. `folder_gone`: its files are not
/// touched, and `loss.files` are those it had staged.
fn show_loss(ui: &mut egui::Ui, loss: &WorktreeLoss, folder_gone: bool) {
    let warn = |ui: &mut egui::Ui, text: String| {
        ui.add_space(4.0);
        sentence(
            ui,
            format!("{} {text}", Codicon::Warning.glyph()),
            warning(),
        );
    };
    for unread in &loss.unread {
        warn(ui, format!("{}.", super::nested_repos::capitalized(unread)));
    }
    if let Some(operation) = &loss.operation {
        let made = match loss.made_at_stops.len() {
            0 => String::new(),
            1 => ", with a commit made at its stops, which its branch does not have:".to_string(),
            n => format!(", with {n} commits made at its stops, which its branch does not have:"),
        };
        let end = if made.is_empty() { "." } else { "" };
        warn(
            ui,
            format!("The {operation} in progress in it is forgotten{made}{end}"),
        );
        listed(ui, &loss.made_at_stops);
    }
    for aside in &loss.set_aside {
        warn(
            ui,
            format!(
                "The uncommitted changes it set aside go too, {} file(s). To keep them in the stashes: git \
                 stash store {}",
                aside.files.len(),
                &aside.id[..aside.id.len().min(10)]
            ),
        );
        listed(ui, &aside.files);
    }
    if !loss.commits.is_empty() {
        let (are, them) = match loss.commits.count {
            1 => ("is", "it"),
            _ => ("are", "them"),
        };
        let commits = loss.commits.how_many();
        warn(ui, format!("{commits} {are} on no branch:"));
        let names: Vec<String> = (loss.commits.commits.iter())
            .map(|(_, shown)| shown.clone())
            .collect();
        listed(ui, &names);
        sentence(
            ui,
            format!("To keep {them}, in a terminal of this repository:"),
            warning(),
        );
        commands(ui, &loss.commits.to_keep());
    }
    for submodule in &loss.submodules {
        warn(
            ui,
            format!(
                "Submodule '{}' has {}, in {}.",
                submodule.name,
                submodule.what(),
                submodule.folder.display()
            ),
        );
        if !submodule.to_keep.is_empty() {
            sentence(ui, "To keep them, in a terminal there:", warning());
            commands(ui, &submodule.to_keep);
        }
    }
    if !loss.only_logged.is_empty() {
        let (commits, are) = match loss.only_logged.count {
            1 => ("1 more commit".to_string(), "is"),
            n => (format!("{n} more commits"), "are"),
        };
        ui.add_space(4.0);
        sentence(
            ui,
            format!(
                "{commits} {are} only in its reflog, which goes too: an earlier version, one undone or left out there, or \
                 somebody else's that was looked at."
            ),
            text_secondary(),
        );
    }
    let files = &loss.files;
    if folder_gone {
        if !files.named.is_empty() {
            let count = files.named.len();
            warn(ui, format!("What was staged in it goes ({count} file(s)):"));
            listed(ui, &files.named);
        }
        return;
    }
    if files.any() {
        warn(
            ui,
            format!(
                "What no commit holds is deleted with its folder, and nothing goes to the {}: {}.",
                ctrlgit_core::trash::bin_name(),
                work_lost_words(files)
            ),
        );
        super::submodules::list_lost(ui, files);
    }
}

/// *Remove Worktree*.
pub(super) fn render_remove_worktree(
    ui: &mut egui::Ui,
    form: &mut WorktreeRemoveForm,
    focus_now: bool,
    run: &mut Option<DialogRun>,
    close: &mut bool,
) {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *close = true;
    }
    sentence(
        ui,
        format!(
            "Remove the worktree at {}? Its folder is deleted.",
            form.path
        ),
        text_bright(),
    );
    if form.locked {
        ui.add_space(4.0);
        sentence(
            ui,
            format!(
                "{} It is locked: git refuses to remove it until it is unlocked (its menu, Unlock This Worktree).",
                Codicon::Lock.glyph()
            ),
            warning(),
        );
    }
    if let Some(folder) = &form.set_aside {
        ui.add_space(4.0);
        sentence(
            ui,
            format!(
                "{} Untracked files set aside for a rebase there wait in {folder}: they are put back first, and the removal is refused while some are still there (a rebase stopped there, or a copy kept), since it would delete them.",
                Codicon::Warning.glyph()
            ),
            warning(),
        );
    }
    let around = 350.0
        + f32::from(u8::from(form.locked)) * 50.0
        + f32::from(u8::from(form.set_aside.is_some())) * 110.0
        + f32::from(u8::from(form.branch.is_some())) * 30.0
        + f32::from(u8::from(form.upstream.is_some())) * 90.0;
    let loss = match form.loss.poll() {
        None => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading what goes with it\u{2026}");
            });
            None
        }
        Some(Ok(loss)) => {
            list_in(ui, around, |ui| show_loss(ui, loss, false));
            Some(std::borrow::Cow::Borrowed(loss))
        }
        // The thread itself failed: nothing is known of it.
        Some(Err(error)) => {
            let loss = WorktreeLoss {
                unread: vec![format!("what goes with it could not be read: {error}")],
                needs_force: true,
                ..Default::default()
            };
            show_loss(ui, &loss, false);
            Some(std::borrow::Cow::Owned(loss))
        }
    };
    let needs_force = loss.as_ref().is_some_and(|loss| loss.needs_force);
    ui.add_space(6.0);
    // Off until what it deletes is on screen.
    ui.add_enabled(
        loss.is_some(),
        crate::toggles::CheckBox::new(
            &mut form.force,
            "Force (--force): delete uncommitted and untracked files and submodules too",
        ),
    );
    if let Some(branch) = form.branch.clone() {
        ui.add(crate::toggles::CheckBox::new(
            &mut form.delete_branch,
            format!("Also delete branch '{branch}' (only if merged, as git branch -d)"),
        ));
        if !form.delete_branch {
            form.delete_remote = false;
        }
        if let Some((remote, remote_branch)) = form.upstream.clone() {
            let upstream = format!("{remote}/{remote_branch}");
            ui.add_enabled(
                form.delete_branch,
                crate::toggles::CheckBox::new(
                    &mut form.delete_remote,
                    format!("Also delete '{upstream}' on the remote, for everyone who fetches it"),
                ),
            );
            if form.delete_remote {
                sentence(
                    ui,
                    format!(
                        "'{upstream}' is kept if its commits are on no other branch, or if someone pushed to it since it was last fetched: deleting it would lose them."
                    ),
                    text_muted(),
                );
            }
        }
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if safe_choice(ui, "Cancel", focus_now) {
            *close = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if form.delete_remote {
                "Remove Worktree and Branches"
            } else if form.delete_branch {
                "Remove Worktree and Branch"
            } else {
                "Remove Worktree"
            };
            let why_not = match &loss {
                None => Some("Reading what goes with it first"),
                Some(_) if needs_force && !form.force => Some(
                    "Tick Force: git refuses to remove a worktree with uncommitted or untracked files, or with submodules, without --force",
                ),
                Some(_) => None,
            };
            if ui
                // Not disabled when locked: the lock is as the last refresh saw it, and git
                // refuses a locked worktree itself, saying why.
                .add_enabled(why_not.is_none(), solid_button(label, Tone::Danger))
                .on_disabled_hover_text(why_not.unwrap_or_default())
                .clicked()
                && let Some(shown) = loss
            {
                // Copied for the job alone: it may name many files.
                let shown = shown.into_owned();
                let path = form.path.clone();
                let force = form.force;
                let branch = form.branch.clone().filter(|_| form.delete_branch);
                let remote = form.upstream.clone().filter(|_| form.delete_remote);
                *run = DialogRun::job(queue(
                    format!("Removing worktree '{path}'"),
                    None,
                    move |root| {
                        ctrlgit_core::ops::remove_worktree_and_branch(
                            root,
                            &path,
                            force,
                            branch.as_deref(),
                            remote.as_ref().map(|(r, b)| (r.as_str(), b.as_str())),
                            Some(&shown),
                        )
                        .map_err(|e| e.to_string())
                    },
                ));
                *close = true;
            }
        });
    });
}

/// *Prune Worktrees*: those ticked are forgotten. One that loses something is not ticked.
pub(super) fn render_prune_worktrees(
    ui: &mut egui::Ui,
    form: &mut PruneForm,
    focus_now: bool,
    run: &mut Option<DialogRun>,
    close: &mut bool,
) {
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *close = true;
    }
    let worktrees = match form.read.poll() {
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Looking for the worktrees whose folder is gone\u{2026}");
            });
            ui.add_space(6.0);
            if safe_choice(ui, "Cancel", focus_now) {
                *close = true;
            }
            return;
        }
        Some(Err(error)) => {
            sentence(
                ui,
                format!("Could not look for the worktrees whose folder is gone: {error}"),
                warning(),
            );
            &Vec::new()
        }
        Some(Ok(worktrees)) => {
            if worktrees.is_empty() {
                sentence(
                    ui,
                    "No worktree has lost its folder: there is nothing to prune.",
                    text_bright(),
                );
            }
            worktrees
        }
    };
    if worktrees.is_empty() {
        ui.add_space(10.0);
        if safe_choice(ui, "Close", focus_now) {
            *close = true;
        }
        return;
    }
    if form.ticked.len() != worktrees.len() {
        form.ticked = worktrees.iter().map(|one| !one.loss.any()).collect();
    }
    sentence(
        ui,
        "Forget the worktrees whose folder is gone? If a folder was only moved or renamed, or is on a disk not connected, its files stay, but it is no repository any more.",
        text_bright(),
    );
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(
            egui::RichText::new(
                "To keep one that was moved, in a terminal of this repository: git worktree repair <its new folder>",
            )
            .color(text_secondary()),
        )
        .wrap()
        .selectable(true),
    );
    ui.add_space(6.0);
    list_in(ui, 370.0, |ui| {
        for (one, ticked) in worktrees.iter().zip(form.ticked.iter_mut()) {
            ui.add(crate::toggles::CheckBox::new(
                ticked,
                one.folder.display().to_string(),
            ));
            ui.indent(("worktree", &one.admin), |ui| {
                if let Some(branch) = &one.branch {
                    sentence(ui, format!("Branch '{branch}' stays."), text_secondary());
                }
                show_loss(ui, &one.loss, true);
            });
            ui.add_space(4.0);
        }
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if safe_choice(ui, "Cancel", focus_now) {
            *close = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let chosen: Vec<std::path::PathBuf> = worktrees
                .iter()
                .zip(&form.ticked)
                .filter(|(_, ticked)| **ticked)
                .map(|(one, _)| one.admin.clone())
                .collect();
            let label = match chosen.len() {
                1 => "Prune 1 Worktree".to_string(),
                n => format!("Prune {n} Worktrees"),
            };
            if ui
                .add_enabled(!chosen.is_empty(), solid_button(label, Tone::Danger))
                .on_disabled_hover_text("Tick the worktrees to forget")
                .clicked()
            {
                let worktrees = worktrees.clone();
                *run = DialogRun::job(queue("Pruning worktrees", None, move |root| {
                    ctrlgit_core::ops::worktree_prune_asked(root, &worktrees, &chosen)
                        .map(|pruned| match pruned {
                            0 => "No worktree was pruned: their folders are back".to_string(),
                            1 => "Pruned 1 worktree whose folder is gone".to_string(),
                            n => format!("Pruned {n} worktrees whose folder is gone"),
                        })
                        .map_err(|e| failed("Prune failed", e))
                }));
                *close = true;
            }
        });
    });
}
