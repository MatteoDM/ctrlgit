//! Conflicts and the operations that stop on them (merge, rebase, cherry-pick, revert): the
//! banner and the panel that offer the way out, marking files resolved, restarting them, the
//! external merge tool, and the AI that proposes resolutions.

use super::conflict_opening::{ConflictWanted, OpeningAs};
use super::*;
use crate::inspector::operation_panel::RebaseAs;
use ctrlgit_core::mergetool::known_merge_tool;

/// The label of the job that continues a cherry-pick of the graph (D27): git continues a
/// rebase, so its hooks are a rebase's (`hooks::hooked_operation_of`), and the label tells it
/// from a `git cherry-pick --continue` ("Continue cherry-pick").
pub(crate) const PICK_CONTINUE: &str = "Continue the cherry-pick";

/// The end of the label of the job that skips a commit of a cherry-pick of the graph (D27),
/// a rebase's skip for git: "Skipping commit abc1234 of the commits picked".
pub(crate) const PICK_SKIP_END: &str = " of the commits picked";

/// The Outputs of a file's Saves the merge tool remembers as its own writes
/// (`ConflictEditorState::saved_outputs`).
const MAX_SAVED_OUTPUTS: usize = 4;

impl CtrlGitApp {
    /// Asks before anything leaves the machine (unless Settings → AI Assistant → Ask before
    /// sending is off and nothing in it may be a secret), for this file alone. What the
    /// answer to that sends is built here, so that what is shown is exactly what goes.
    pub(super) fn confirm_conflicts_for_ai(&mut self, again: Option<usize>) {
        let Some(editor) = self.inspector_state.conflict_editor.as_ref() else {
            return;
        };
        if let Some(off) = self
            .config
            .ai
            .feature_off(ctrlgit_core::ai::AiFeature::Conflicts)
        {
            self.set_status(off);
            return;
        }
        if let Some(refusal) = editor.ai_refusal() {
            let refusal = refusal.to_string();
            self.set_status(refusal);
            return;
        }
        let Some(request) = self.conflicts_request(again) else {
            return;
        };
        let config = self.config.ai.clone();
        let asked = request.clone();
        // One at a time for a file: another file's is asked while this one's, left, is dropped.
        // Who answers is looked for on PATH, and every conflict searched for secrets: on a
        // thread (0.34 plan, phase 6c).
        self.read_once_then(
            format!("conflicts of '{}' for the AI", asked.path),
            move |_| ctrlgit_core::ai::prepare_conflicts(&config, &request),
            move |app, prepared| app.offer_conflicts_to_ai(again, &asked, prepared),
        );
    }

    /// What the open file's conflicts would ask of the AI now: all those left, or one `again`.
    fn conflicts_request(
        &self,
        again: Option<usize>,
    ) -> Option<ctrlgit_core::ai::AiConflictRequest> {
        let editor = self.inspector_state.conflict_editor.as_ref()?;
        let mut request = match again {
            Some(conflict) => editor.ai_request_again(conflict),
            None => editor.ai_request(),
        }?;
        request.instructions = self
            .config
            .ai_repository_instructions
            .get(&self.repo_root)
            .cloned()
            .unwrap_or_default();
        Some(request)
    }

    /// [`Self::confirm_conflicts_for_ai`], once what would go is ready: nothing is asked nor
    /// sent if the file was closed, or a conflict resolved, or the AI turned off meanwhile, and
    /// the status bar says which, unless the user left the file.
    fn offer_conflicts_to_ai(
        &mut self,
        again: Option<usize>,
        asked: &ctrlgit_core::ai::AiConflictRequest,
        prepared: Result<ctrlgit_core::ai::AiConflictSend, String>,
    ) {
        if let Some(off) = self
            .config
            .ai
            .feature_off(ctrlgit_core::ai::AiFeature::Conflicts)
        {
            self.set_status(format!("Nothing was sent: {off}"));
            return;
        }
        let now = self.conflicts_request(again);
        if now.as_ref() != Some(asked) {
            // Another file, or none: the user left this one.
            if self
                .inspector_state
                .conflict_editor
                .as_ref()
                .is_some_and(|editor| editor.path == asked.path)
            {
                self.set_status(format!(
                    "Nothing was sent: the conflicts of '{}' changed meanwhile",
                    asked.path
                ));
            }
            return;
        }
        match prepared {
            // Settings → Ask before sending off: what goes without a doubt goes at once.
            Ok(send)
                if !self.config.ai.ask_before_sending
                    && send.doubtful.is_empty()
                    && send.withheld.is_empty() =>
            {
                let root = self.repo_root.clone();
                self.send_conflicts_to_ai(&root, Box::new(send));
            }
            Ok(send) => {
                let requests = send.batches.len();
                let mut text = Vec::new();
                for (index, request) in send.texts().iter().enumerate() {
                    if requests > 1 {
                        text.push(format!("--- Request {} of {requests} ---", index + 1));
                    }
                    text.extend(request.lines().map(str::to_string));
                }
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::ResolveWithAi {
                        send: Box::new(send),
                        text,
                        show_text: false,
                    },
                );
            }
            Err(error) => self.set_status(format!("AI resolution not started: {error}")),
        }
    }

    /// AI turned off in Settings (all of it, or for conflicts) while a file's conflicts are
    /// being resolved: the requests not sent yet stay here, and the one under way is stopped
    /// (review 2026-11-18, M8). A comparison a frame.
    pub(super) fn stop_ai_turned_off(&mut self) {
        let Some(off) = self
            .config
            .ai
            .feature_off(ctrlgit_core::ai::AiFeature::Conflicts)
        else {
            return;
        };
        if let Some(editor) = self.inspector_state.conflict_editor.as_mut()
            && editor.ai_cancel()
        {
            self.set_status(format!(
                "AI resolution stopped, the rest was not sent: {off}"
            ));
        }
    }

    /// Sends what the user agreed to on a thread of its own, if that file is still open.
    pub(super) fn send_conflicts_to_ai(
        &mut self,
        root: &str,
        send: Box<ctrlgit_core::ai::AiConflictSend>,
    ) {
        // Turned off since it was asked (in Settings, behind the confirmation): nothing goes.
        if let Some(off) = self
            .config
            .ai
            .feature_off(ctrlgit_core::ai::AiFeature::Conflicts)
        {
            self.set_status(format!("Nothing was sent: {off}"));
            return;
        }
        let Some(editor) = self
            .inspector_state
            .conflict_editor
            .as_mut()
            .filter(|editor| editor.path == send.path)
        else {
            return;
        };
        self.ai_conflicts_request += 1;
        let id = self.ai_conflicts_request;
        let (cancel, answered) = editor.ai_asked(id, send.asked.len());
        editor.ai_hint_taken();
        self.set_status(format!("Asking {} about '{}'...", send.who, send.path));
        let (tx, repaint, root) = (
            self.ai_conflicts_tx.clone(),
            self.repaint.clone(),
            root.to_string(),
        );
        std::thread::spawn(move || {
            let wake = repaint.clone();
            let progress = move |count: usize| {
                answered.store(count, std::sync::atomic::Ordering::Relaxed);
                wake.request_repaint();
            };
            let answer = ctrlgit_core::ai::resolve_conflicts_with_ai(&send, &cancel, &progress);
            let _ = tx.send((root, send.path.clone(), id, answer));
            repaint.request_repaint();
        });
    }

    /// An answer of the AI goes in the output of its file, if that file is still open.
    pub(super) fn take_ai_conflicts_answer(&mut self, (root, path, id, answer): AiConflictsAnswer) {
        let being_written = self.conflict_being_written(&path);
        let Some(editor) = self
            .inspector_state
            .conflict_editor
            .as_mut()
            .filter(|editor| root == self.repo_root && editor.path == path)
        else {
            return;
        };
        if !editor.ai_waits_for(id) {
            return;
        }
        // Being saved: the answer would change the Output on its way to the file.
        if being_written {
            editor.ai_failed();
            self.set_status(format!(
                "'{path}' was being saved or replaced when the AI answered: its answer was left out"
            ));
            return;
        }
        let asked = editor
            .ai_request()
            .map_or(0, |request| request.conflicts.len());
        let result = answer.and_then(|answers| editor.apply_ai(answers));
        if result.is_err() {
            editor.ai_failed();
        }
        self.set_status(match result {
            Ok(placed) => format!("The AI resolved {placed} of {asked} conflict(s) in '{path}': review them in the Output"),
            Err(error) => format!("AI resolution failed: {error}"),
        });
    }

    /// A read that shows no rebase after one did (`before` `None`: the state just replaced was
    /// a rebase's), or the first read of a repository: files set aside for a rebase that ended
    /// outside CtrlGit (in a terminal), or before CtrlGit was last closed, may wait in its Git
    /// directory. Noted only; [`Self::settle_put_back`] looks. No git, no file read here.
    pub(super) fn note_rebase_end(
        &mut self,
        before: Option<&ctrlgit_core::types::RepoState>,
        now: &ctrlgit_core::types::RepoState,
    ) {
        if now.operation.as_deref() == Some("rebase") {
            return;
        }
        let ended_or_first = before.is_none_or(|before| {
            before.root != now.root || before.operation.as_deref() == Some("rebase")
        });
        if ended_or_first {
            self.put_back_due.insert(now.root.clone());
        }
    }

    /// The state just read of a repository opened (`before` is another one's, or none) has first in
    /// its stashes one a checkout made for the user's changes: the CtrlGit that made it was closed or
    /// killed before it applied it again. Said once; applying it is the user's.
    pub(super) fn note_left_autostash(
        &mut self,
        before: Option<&ctrlgit_core::types::RepoState>,
        now: &ctrlgit_core::types::RepoState,
    ) {
        let Some(stash) = now
            .stashes
            .first()
            .filter(|stash| ctrlgit_core::ops::is_checkout_autostash(&stash.message))
        else {
            return;
        };
        let opened = before.is_none_or(|before| before.root != now.root);
        if self.autostashes_seen.insert(stash.hash.clone()) && opened {
            self.status_after_refresh = Some(self.after_read(format!(
                "A stash CtrlGit made for a checkout is still in the list, {} ({}): if your changes of \
                 then are not in the files, apply it",
                stash.r#ref, stash.message
            )));
        }
    }

    /// Puts back the files set aside for a rebase in the repository [`Self::note_rebase_end`]
    /// noted, once nothing of CtrlGit's runs there: the action or job that ended a rebase puts
    /// them back itself and says what it kept, which a job queued behind it would cover with
    /// its own words. One look in the Git directory (`ctrlgit_core::has_set_aside`), then a job
    /// only when files wait.
    pub(super) fn settle_put_back(&mut self) {
        let root = self.repo_root.clone();
        if !self.put_back_due.contains(&root)
            || self.repo_busy(&root)
            || self
                .repo_state
                .as_ref()
                .is_some_and(|repo| repo.operation.as_deref() == Some("rebase"))
        {
            return;
        }
        self.put_back_due.remove(&root);
        // A CtrlGit killed as it saved a file: said, never put back by itself, as the file may have
        // been changed since.
        if let Some(copy) = ctrlgit_core::whole_files::left(&root).first() {
            self.status_after_refresh = Some(self.after_read(format!(
                "CtrlGit was closed while it was writing a file, which may not be whole: a copy is \
                 in '{}'. Delete it once you have looked",
                copy.display()
            )));
        }
        if !ctrlgit_core::has_set_aside(&root) {
            return;
        }
        self.queue_local_job(
            "Putting back the untracked files set aside for the rebase",
            None,
            |root| {
                ctrlgit_core::restore_set_aside(root)
                    .map(|restored| {
                        restored.kept.unwrap_or_else(|| {
                            format!(
                                "Put back {} untracked file(s) set aside for the rebase",
                                restored.put_back
                            )
                        })
                    })
                    .map_err(|e| {
                        format!("Could not put back the files set aside for the rebase: {e}")
                    })
            },
        );
    }

    /// While a merge, rebase, cherry-pick or revert is in progress (or files are left in
    /// conflict), a full-width bar under the toolbar says so and offers the way out: resolve the
    /// conflicts or continue, restart conflict resolution of the current commit, and abort.
    pub(super) fn render_operation_banner(&mut self, ui: &mut egui::Ui) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let conflict_count = repo.conflict_files.len();
        let operation = repo.operation.clone();
        if conflict_count == 0 && operation.is_none() {
            return;
        }
        if let Some(kind) = operation.as_deref() {
            let key = crate::inspector::operation_panel::operation_message_key(repo, kind);
            if self.inspector_state.operation_message_key.as_deref() != Some(key.as_str()) {
                let raw = repo
                    .operation_detail
                    .as_ref()
                    .and_then(|d| d.message.clone())
                    .unwrap_or_default();
                let (summary, description) = crate::inspector::panel_kit::split_message(&raw);
                self.inspector_state.operation_summary = summary;
                self.inspector_state.operation_description = description;
                self.inspector_state.operation_message_key = Some(key);
            }
        }
        let texts = operation
            .as_deref()
            .map(|kind| crate::inspector::operation_panel::operation_texts(repo, kind));
        let step_label = crate::inspector::operation_panel::operation_step_label(repo);
        let can_restart = self.conflicts_restartable();
        let rebase_as = self.rebase_as();
        let dropping = rebase_as == RebaseAs::Drop;
        let title = match operation.as_deref() {
            Some("rebase") if dropping => "Drop in progress",
            Some("rebase") if rebase_as == RebaseAs::CherryPick => "Cherry-pick in progress",
            Some("merge") => "Merge in progress",
            Some("rebase") => "Rebase in progress",
            Some("am") => "Patch in progress (am)",
            Some("revert") => "Revert in progress",
            Some(_) => "Cherry-pick in progress",
            None => "Conflicts in the working tree",
        };
        // A hook stopped it: said so, as the panel does, never "conflicts resolved" for a step
        // that may never have had one.
        let hook_stopped = conflict_count == 0 && self.inspector_state.hook_stop.is_some();
        // Nor for a rebase stopped at an `edit` (the commit to edit named) or a `break`.
        let stopped_for_the_user =
            crate::inspector::operation_panel::stopped_without_conflicts(repo);
        // Nor for one that has not begun, or was ending: *Abort* alone ends it.
        let half_made = crate::inspector::operation_panel::half_made(repo);
        // Nor where the list is empty because it could not be read.
        let unread = repo.unread(RepoPart::Changes).is_some();
        let status = match conflict_count {
            0 if unread => "the changes can't be read".to_string(),
            _ if half_made => "under way, or interrupted".to_string(),
            0 if crate::inspector::operation_panel::already_done(repo) => {
                "done, still to be ended".to_string()
            }
            0 if hook_stopped => "stopped by a hook".to_string(),
            0 if let Some(commit) = crate::inspector::operation_panel::applied_again(repo) => {
                format!("stopped while applying {commit}")
            }
            0 if stopped_for_the_user => {
                match repo
                    .operation_detail
                    .as_ref()
                    .and_then(|d| d.commit.as_deref())
                {
                    Some(commit) => format!("stopped at {commit}"),
                    None => "nothing to resolve".to_string(),
                }
            }
            0 if repo
                .operation_detail
                .as_ref()
                .is_some_and(|d| d.kind == "am") =>
            {
                "no conflict left".to_string()
            }
            0 if repo
                .operation_detail
                .as_ref()
                .is_some_and(|d| d.leaves_commit_out) =>
            {
                "nothing staged for this commit".to_string()
            }
            0 => "all conflicts resolved".to_string(),
            1 => "1 conflicted file".to_string(),
            n => format!("{n} conflicted files"),
        };
        let detail = match (&texts, &step_label) {
            (Some((_, subtitle, _)), Some(step)) => format!("{subtitle} · {step} · {status}"),
            (Some((_, subtitle, _)), None) => format!("{subtitle} · {status}"),
            (None, _) => status,
        };
        let applied_again = crate::inspector::operation_panel::applied_from_the_start(repo);
        let after_a_command = crate::inspector::operation_panel::after_a_command(repo);
        let tone = if unread || conflict_count > 0 || hook_stopped || half_made || applied_again {
            warning()
        } else {
            success()
        };

        ui.add_space(6.0);
        egui::Frame::new()
            .fill(tone.gamma_multiply(0.10))
            .stroke(Stroke::new(1.0, tone.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                crate::fit::row_with_trailing(
                    ui,
                    "operation_banner",
                    220.0,
                    |ui| {
                        // Right to left: the main action ends the row.
                        let button = if conflict_count > 0 {
                            solid_button(format!("Resolve Conflicts ({conflict_count})"), Tone::Warning)
                        } else {
                            let label = texts
                                .as_ref()
                                .map_or("Commit".to_string(), |(_, _, finish)| format!("{finish}…"));
                            solid_button(label, Tone::Success)
                        };
                        let hint = if conflict_count > 0 {
                            "Show the conflicts panel and open the next conflicted file"
                        } else {
                            "Finish this step of the operation with the commit message in the panel"
                        };
                        let main = ui
                            .add_enabled(!half_made && !(unread && conflict_count == 0), button)
                            .on_disabled_hover_text(match half_made {
                                true => crate::inspector::operation_panel::NOTHING_TO_CONTINUE,
                                false => super::unread::off_for(RepoPart::Changes),
                            });
                        if main.on_hover_text(hint).clicked() {
                            if conflict_count > 0 {
                                let next_conflict = self
                                    .inspector_state
                                    .conflict_editor
                                    .as_ref()
                                    .filter(|editor| !editor.has_unsaved_work() && conflict_count > 1)
                                    .and_then(|editor| {
                                        let conflicts = &self.repo_state.as_ref()?.working.conflicts;
                                        let idx = conflicts.iter().position(|f| f.path == editor.path)?;
                                        conflicts.get((idx + 1) % conflicts.len()).cloned()
                                    });
                                self.show_operation_panel_from_the_bar();
                                if let Some(next_file) = next_conflict {
                                    self.open_conflict_file(next_file);
                                }
                            } else if let Some(kind) = operation.clone() {
                                let summary = self.inspector_state.operation_summary.trim();
                                if !summary.is_empty() {
                                    let desc = self.inspector_state.operation_description.trim();
                                    let message = if desc.is_empty() {
                                        summary.to_string()
                                    } else {
                                        format!("{summary}\n\n{desc}")
                                    };
                                    self.continue_operation(kind, Some(message), false);
                                } else if applied_again || after_a_command {
                                    self.continue_operation(kind, None, false);
                                } else {
                                    self.show_operation_panel_for_its_summary();
                                    self.set_status("Enter a commit summary in the panel to continue");
                                }
                            } else {
                                self.show_operation_panel_from_the_bar();
                            }
                        }
                        if operation.is_none()
                            && self.undoable_stash_apply().is_some()
                            && ui
                                .add(tinted_button("Undo Stash Apply…", danger()))
                                .on_hover_text("Put the stash's files back as in HEAD; the stash stays in the list and your other changes are kept")
                                .clicked()
                        {
                            self.request_undo_stash_apply();
                        }
                        if can_restart
                            && ui
                                .add(tinted_button("Restart Conflicts", warning()))
                                .on_hover_text("Reset all conflicts of this commit back to their initial conflicted state")
                                .clicked()
                            && !self.conflict_job_waits(&self.repo_root.clone(), "Restart conflict resolution")
                        {
                            self.ask_restart_conflicts(None);
                        }
                        if let Some(kind) = operation.clone()
                            && ui
                                .add(tinted_button("Abort", danger()))
                                .on_hover_text(if dropping {
                                    "Stop the drop and put the branch back as it was, the commits you were dropping included".to_string()
                                } else if kind == "rebase" {
                                    format!("Stop the {} and go back to where it started", rebase_as.noun())
                                } else {
                                    format!("Stop the {kind} and go back to where it started")
                                })
                                .clicked()
                        {
                            self.ask_leaving_operation(kind, false);
                        }
                    },
                    |ui| {
                        let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        let icon = if conflict_count > 0 || hook_stopped {
                            Codicon::Warning
                        } else {
                            Codicon::Check
                        };
                        paint_codicon(ui.painter(), icon_rect, icon, tone);
                        ui.label(egui::RichText::new(title).font(font_body()).strong().color(text_bright()));
                        let room = ui.available_width();
                        let galley = crate::fit::elided(ui, &detail, font_small(), text_muted(), room);
                        let shortened = galley.size().x + 0.5 < crate::fit::text_width(ui, &detail, font_small());
                        let response = ui.label(galley);
                        if shortened {
                            response.on_hover_text(&detail);
                        }
                    },
                );
            });
    }

    /// Finishes the in-progress merge, rebase, cherry-pick or revert from the conflicts panel.
    pub(super) fn continue_operation(
        &mut self,
        kind: String,
        message: Option<String>,
        skip_hooks: bool,
    ) {
        if self.refused_unread(super::unread::CHANGES) {
            return;
        }
        if self.git_action_running() {
            self.set_status("A Git operation is already running");
            return;
        }
        // Nothing staged for the commit the rebase stopped at (its changes discarded, or resolved
        // to nothing): git goes on without it and says nothing. Asked as the *Skip* it is.
        let leaves_out = |detail: &ctrlgit_core::types::OperationDetail| detail.leaves_commit_out;
        if kind == "rebase"
            && self
                .repo_state
                .as_ref()
                .and_then(|repo| repo.operation_detail.as_ref())
                .is_some_and(leaves_out)
        {
            self.ask_leaving_operation(kind, true);
            return;
        }
        let root = self.repo_root.clone();
        self.continue_operation_in(&root, kind, message, skip_hooks, None);
    }

    /// [`Self::continue_operation`] in the repository at `root`, which is shown, with the commands of
    /// the steps left the user `allowed`.
    pub(super) fn continue_operation_in(
        &mut self,
        root: &str,
        kind: String,
        message: Option<String>,
        skip_hooks: bool,
        allowed: Option<ctrlgit_core::ops::CommandsAhead>,
    ) {
        // The changes may have become unreadable, or another action begun, while the question of its
        // commands was open.
        if self.refused_unread(super::unread::CHANGES) {
            return;
        }
        if self.git_actions.contains_key(root) {
            self.set_status("A Git operation is already running");
            return;
        }
        let label = match kind.as_str() {
            "merge" => "Commit merge",
            "rebase" if self.rebase_as() == RebaseAs::Drop => "Continue drop",
            // Git continues a rebase, and runs a rebase's hooks (`hooks::hooked_operation_of`).
            "rebase" if self.rebase_as() == RebaseAs::CherryPick => PICK_CONTINUE,
            "rebase" => "Continue rebase",
            "am" => "Continue patch",
            "revert" => "Continue revert",
            _ => "Continue cherry-pick",
        };
        self.inspector_state.conflict_editor = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.inspector_state.operation_message_key = None;
        // Said again if the hook stops this Continue too.
        self.inspector_state.hook_stop = None;
        if skip_hooks {
            self.runs_without_hooks(root, label);
        }
        let made = self.expect_picked_commits(root);
        let to_ask = self.commands_to_ask.clone();
        let again = commands_ahead::GoOn::Continue {
            operation: kind.clone(),
            message: message.clone(),
            skip_hooks,
        };
        self.run_git_action_async_in(root, label, move |root| {
            commands_ahead::asking(&root, &to_ask, again, allowed.as_ref(), || {
                Picked::going_on(&root, &made, || {
                    if skip_hooks {
                        continue_operation_without_hooks(&root, &kind, message.as_deref())
                    } else {
                        continue_operation(&root, &kind, message.as_deref())
                    }
                })
            })
            .map_err(|error| error.to_string())
        });
    }

    /// What the rebase in progress is to the user, as the last refresh read it
    /// (`OperationDetail::dropping`, `OperationDetail::picking`): a drop or a cherry-pick of the
    /// graph is said as one in the banner, the panel and their confirmations.
    pub(crate) fn rebase_as(&self) -> RebaseAs {
        self.repo_state
            .as_ref()
            .map_or(RebaseAs::Rebase, RebaseAs::of)
    }

    /// Stages conflicted files as they are on disk, then opens the next unresolved one, if any.
    /// Files that still look conflicted are not staged; they are listed in a dialog that can
    /// stage them anyway (`with_markers`), as `git add` would.
    pub(super) fn mark_conflicts_resolved(&mut self, paths: Vec<String>, with_markers: bool) {
        let root = self.repo_root.clone();
        self.mark_conflicts_resolved_in(&root, paths, with_markers);
    }

    /// [`Self::mark_conflicts_resolved`] in the repository at `root`: the one a dialog is about
    /// (`app/dialog_runs.rs`), which is shown. In the repository's queue, in click order after
    /// what runs, as Stage: several files can be marked in a row. While a Save, a version kept
    /// or a restart runs there it says to wait: what it would stage is being written.
    pub(super) fn mark_conflicts_resolved_in(
        &mut self,
        root: &str,
        mut paths: Vec<String>,
        with_markers: bool,
    ) {
        if self.conflict_job_waits(root, "Mark resolved") {
            return;
        }
        // Clicked again while its first click waits.
        if !with_markers {
            paths.retain(|path| !self.conflict_being_marked(root, path));
        }
        if !paths.is_empty() {
            self.queue_marking(root, paths, with_markers, None);
        }
    }

    /// The files of `root` whose *Mark resolved* is queued or running.
    pub(super) fn conflicts_being_marked(&self, root: &str) -> Vec<String> {
        self.conflicts_marking
            .iter()
            .filter(|(marked_in, _)| marked_in == root)
            .flat_map(|(_, paths)| paths.iter().cloned())
            .collect()
    }

    /// Whether the *Mark resolved* of `path` in `root` is queued or running.
    fn conflict_being_marked(&self, root: &str, path: &str) -> bool {
        self.conflicts_marking.iter().any(|(marked_in, paths)| {
            marked_in == root && paths.iter().any(|marked| marked == path)
        })
    }

    /// Queues the `git add` of the resolved `paths` of `root`; `tool` is the external merge
    /// tool that resolved its one file.
    fn queue_marking(
        &mut self,
        root: &str,
        paths: Vec<String>,
        with_markers: bool,
        tool: Option<String>,
    ) {
        let label = match paths.as_slice() {
            [path] => format!("Marking '{path}' as resolved"),
            _ => format!("Marking {} files as resolved", paths.len()),
        };
        let outcome = std::sync::Arc::new(std::sync::OnceLock::new());
        let found = outcome.clone();
        let follow_up = JobFollowUp::ConflictsMarked {
            paths: paths.clone(),
            tool: tool.clone(),
            outcome,
        };
        let marked = paths.clone();
        // The step the files were seen at, when it is known.
        let seen = self.step_seen_in(root);
        let queued = self.queue_local_job_in(root, &label, Some(follow_up), move |root| {
            // Cancelled while it waited: nothing done. Once started, *Cancel* does not stop it
            // halfway.
            ctrlgit_core::git::exec::past_cancelling_unless_cancelled()
                .map_err(|error| error.to_string())?;
            // After a skip or a continue that stopped on the same files, they are another
            // step's conflicts, which nobody has seen.
            if seen.is_some_and(|seen| seen != ctrlgit_core::ops::operation_step(root)) {
                return Err(
                    "Nothing was marked as resolved: the operation is at another step \
                     than when you asked"
                        .to_string(),
                );
            }
            let failed = if with_markers {
                ctrlgit_core::mark_conflicts_resolved_with_markers(root, &paths)
            } else {
                ctrlgit_core::mark_conflicts_resolved(root, &paths)
            };
            let (markers_left, other): (Vec<_>, Vec<_>) = failed
                .into_iter()
                .partition(|(_, error)| ctrlgit_core::is_conflict_markers_error(error));
            let failures: Vec<String> = other
                .iter()
                .map(|(path, error)| format!("{path}: {error}"))
                .collect();
            let resolved = paths.len() - failures.len() - markers_left.len();
            let marked = MarkedResolved {
                all: failures.is_empty() && markers_left.is_empty(),
                markers_left: markers_left.into_iter().map(|(path, _)| path).collect(),
            };
            let said = match (&tool, marked.all) {
                _ if !failures.is_empty() => Err(format!(
                    "Could not mark as resolved: {}",
                    failures.join("; ")
                )),
                (Some(tool), true) => Ok(format!("Resolved '{}' in {tool}", paths[0])),
                (None, true) => Ok(format!("Marked {resolved} file(s) as resolved")),
                (_, false) => Ok(format!(
                    "Marked {resolved} file(s) as resolved; conflict markers remain in the others"
                )),
            };
            let _ = found.set(marked);
            said
        });
        if queued {
            self.conflicts_marking.push((root.to_string(), marked));
        }
    }

    /// Reads what the operation panel's rerere line is missing, on a thread: the folders of
    /// `rr-cache` listed, `MERGE_RR` and a setting read. The line keeps what it says until then.
    pub(super) fn read_rerere_line(&mut self) {
        let Some(wanted) = self.inspector_state.rerere.wanted() else {
            return;
        };
        // One read at a time: what is asked meanwhile is read once it ends.
        if self.rerere_reading.is_some() {
            return;
        }
        let key = wanted.clone();
        let pending = self.reads_pending;
        self.rerere_reading = Some(key.clone());
        self.read_then(
            "rerere state",
            |root| {
                // A read that stops says nothing in the line, and is not asked again.
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    ctrlgit_core::ops::get_rerere_info(root)
                }))
                .unwrap_or_default()
            },
            move |app, info| {
                if app.rerere_reading.as_ref() == Some(&key) {
                    app.rerere_reading = None;
                }
                app.inspector_state.rerere.was_read(key, info);
            },
        );
        if self.reads_pending == pending
            && let Some(key) = self.rerere_reading.take()
        {
            // No thread could start, which the status bar says: not asked again every frame.
            self.inspector_state
                .rerere
                .was_read(key, Default::default());
        }
    }

    /// Files marked resolved in the repository shown: those still holding markers are asked
    /// about, and the next conflict opens when the merge tool showed one of them.
    pub(super) fn after_conflicts_marked(
        &mut self,
        paths: Vec<String>,
        marked: Option<&MarkedResolved>,
    ) {
        // Cancelled before it started.
        let Some(marked) = marked else {
            return;
        };
        if !marked.markers_left.is_empty() {
            self.offer_modal(
                self.repo_root.clone(),
                PromptModal::MarkResolvedWithMarkers {
                    paths: marked.markers_left.clone(),
                },
            );
        }
        if marked.all {
            self.open_conflict_after(paths);
        }
    }

    /// Writes the Output of the merge tool over `path` and stages it: in the repository's
    /// queue, as the versions kept (`keep_conflict_version`). Nothing can be picked or typed
    /// meanwhile; then the next conflict opens. Refused by git, the file stays open with its
    /// picks; changed by another program since it was opened, nothing is written and the user
    /// is asked (`PromptModal::SaveConflictOverChangedFile`).
    pub(super) fn save_conflict_output(&mut self, path: String) {
        self.save_conflict_output_over(path, false);
    }

    /// [`Self::save_conflict_output`]; with `overwrite`, the answer *Overwrite* to a file
    /// changed on disk: it goes to the bin, when the bin is on, and the Output is written.
    pub(super) fn save_conflict_output_over(&mut self, path: String, overwrite: bool) {
        let root = self.repo_root.clone();
        if self.conflict_locked_says_to_wait(&path, "Save") {
            return;
        }
        let Some(editor) = self
            .inspector_state
            .conflict_editor
            .as_mut()
            .filter(|editor| editor.path == path)
        else {
            return;
        };
        let output = editor.proposal.clone();
        let opened = editor.versions.stages.clone();
        let opened_text = editor.versions.working.clone();
        let mut ours = editor.saved_outputs.clone();
        ours.push(output.clone());
        let written_now = output.clone();
        let line_ending = LineEnding::from_setting(&self.config.editor_line_ending);
        let label = saving_label(&path);
        let written = vec![path.clone()];
        let follow_up = JobFollowUp::ConflictKept { path: path.clone() };
        let queued = self.queue_local_job_in(&root, &label, Some(follow_up), move |root| {
            // As the versions kept: cancelled while it waited, nothing is written; once
            // started, *Cancel* does not stop it between the file and its `git add`.
            ctrlgit_core::git::exec::past_cancelling_unless_cancelled()
                .map_err(|error| error.to_string())?;
            ctrlgit_core::ops::check_same_conflict(root, &path, &opened)
                .and_then(|()| {
                    if overwrite {
                        return ctrlgit_core::ops::save_conflict_over_changed_file(
                            root,
                            &path,
                            &output,
                            line_ending,
                        );
                    }
                    ctrlgit_core::ops::check_conflict_file_unchanged(
                        root,
                        &path,
                        opened_text.as_deref(),
                        &ours,
                    )?;
                    save_conflict_resolution_with(root, &path, &output, line_ending)
                })
                .map_err(|error| failed("Could not save conflict resolution", error))?;
            Ok(format!("Resolved '{path}'"))
        });
        if queued {
            // Only a Save that runs may write its Output; the last few are enough, each one up
            // to a diff's size (second review of the 0.34 phase 9b).
            if let Some(editor) = self.inspector_state.conflict_editor.as_mut() {
                let saved = &mut editor.saved_outputs;
                saved.retain(|text| *text != written_now);
                saved.push(written_now);
                let over = saved.len().saturating_sub(MAX_SAVED_OUTPUTS);
                saved.drain(..over);
            }
            let paths = Some(written);
            self.conflict_jobs
                .insert(root, ConflictJob { label, paths });
        }
    }

    /// Whether the merge tool's Save of `path` is queued or running in the repository shown.
    pub(super) fn conflict_being_saved(&self, path: &str) -> bool {
        self.conflict_job_running() == Some(saving_label(path).as_str())
    }

    /// Whether *Restart Conflicts* has something to put back: conflicts or an operation, and
    /// something resolved (staged) or edited in the merge tool. A step a hook stopped that was
    /// never in conflict has none: its staged files are the commit's changes. The banner's button
    /// and the palette's command alike.
    pub(super) fn conflicts_restartable(&self) -> bool {
        let Some(repo) = self.repo_state.as_ref() else {
            return false;
        };
        if repo.conflict_files.is_empty() && repo.operation.is_none() {
            return false;
        }
        let never_conflicted =
            crate::inspector::operation_panel::nothing_to_resolve(&self.inspector_state, repo);
        !never_conflicted
            && (!repo.working.staged.is_empty()
                || self
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .is_some_and(|editor| editor.has_unsaved_work()))
    }

    /// Resets resolved or edited conflicts of the current commit back to their initial conflicted
    /// state and reopens the merge tool. In the repository's queue, as the other
    /// writes: the window goes on while git puts the markers back (3 or 4 processes, each slow
    /// under an antivirus); the follow-up opens the first conflict
    /// (`after_conflicts_restarted`).
    pub(super) fn restart_conflicts(&mut self, root: &str, paths: Option<Vec<String>>) {
        if self.conflict_job_waits(root, "Restart conflict resolution") {
            return;
        }
        let label = match paths.as_deref() {
            Some([path]) => format!("Restarting the conflict of '{path}'"),
            _ => "Restarting conflict resolution".to_string(),
        };
        let first = std::sync::Arc::new(std::sync::OnceLock::new());
        let found = first.clone();
        // The question said the bin as it was when it was answered, which is now: the restart
        // keeps that bin even if the setting is turned off before the job runs.
        let asked_the_bin = ctrlgit_core::trash::discards_go_to_trash();
        let follow_up = JobFollowUp::ConflictsRestarted {
            all: paths.is_none(),
            paths: paths.clone().unwrap_or_default(),
            first,
        };
        let written = paths.clone();
        let queued = self.queue_local_job_in(root, &label, Some(follow_up), move |root| {
            // Cancelled while it waited: nothing done. Once started, as on the window's thread
            // before: *Cancel* does not stop it halfway.
            ctrlgit_core::git::exec::past_cancelling_unless_cancelled()
                .map_err(|error| error.to_string())?;
            let restarted = ctrlgit_core::trash::with_the_bin_as_asked(asked_the_bin, || {
                restart_conflict_resolution(root, paths.as_deref())
            })
            .map_err(|error| failed("Could not restart conflict resolution", error))?;
            // Nothing was in conflict nor resolved: the editor, the banner's message and what
            // is selected stay as they are (`found` unset).
            if restarted.files == 0 {
                return Ok("Nothing to restart: no conflict of this commit was resolved".into());
            }
            let _ = found.set(
                get_unresolved_conflict_paths(root)
                    .ok()
                    .and_then(|unresolved| unresolved.into_iter().next()),
            );
            Ok(format!(
                "Restarted conflict resolution for {} file(s){}",
                restarted.files,
                ctrlgit_core::ops::conflict_bin_note(&restarted.binned)
            ))
        });
        if queued {
            let paths = written;
            self.conflict_jobs
                .insert(root.to_string(), ConflictJob { label, paths });
        }
    }

    /// Conflicts were put back in `root`, the repository shown: the merge tool opens `first`,
    /// the first file in conflict (`None` when the job found nothing restarted). A restart of
    /// some files (`paths`) leaves alone the merge tool opened meanwhile on another file, with
    /// the picks not saved yet (the release review of 2026-12-07, minor 15), and the tab shown
    /// stays the one the user went to (minor 16).
    pub(super) fn after_conflicts_restarted(
        &mut self,
        all: bool,
        paths: &[String],
        first: Option<Option<String>>,
    ) {
        let Some(first) = first else {
            return;
        };
        if all {
            self.inspector_state.operation_message_key = None;
        }
        let another_file = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| !paths.contains(&editor.path));
        if !all && another_file {
            return;
        }
        if self.keep_the_conflict_asked(&[]) {
            return;
        }
        self.last_auto_opened_conflict_key = None;
        match first {
            Some(path) => self.open_in_merge_tool(
                ConflictWanted::File(path),
                OpeningAs {
                    keep_tab: true,
                    replaces: true,
                    ..Default::default()
                },
            ),
            None => self.close_conflict_editor(),
        }
    }

    /// Keeps a version of the file in conflict `path` of the repository shown: the merge tool's
    /// *Use current/incoming version*, *Keep base version* and Save of a resolution that deletes
    /// the file, and the palette's commands for the file open in it. In the repository's queue:
    /// git compares, bins and writes with 2 to 5 processes, and the window goes on meanwhile;
    /// the follow-up opens the next conflict (`open_conflict_after`). One at a time: a second
    /// click while it runs says to wait.
    pub(crate) fn keep_conflict_version(&mut self, path: String, kept: KeptVersion) {
        let root = self.repo_root.clone();
        let what = match kept {
            KeptVersion::Deletion { .. } => "Delete the file",
            KeptVersion::Modified { .. } => "Keep modified version",
            KeptVersion::Added { .. } => "Keep the file",
            _ => "Use this version",
        };
        if self.conflict_locked_says_to_wait(&path, what) {
            return;
        }
        let label = match kept {
            KeptVersion::Deletion { .. } => format!("Deleting '{path}'"),
            KeptVersion::Base => format!("Keeping the base version of '{path}'"),
            KeptVersion::Modified { .. } => format!("Keeping the modified version of '{path}'"),
            KeptVersion::Added { .. } => format!("Keeping '{path}'"),
            _ => format!("Using the {} version of '{path}'", kept.name()),
        };
        // The conflict on screen, when it is this one.
        let opened = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .filter(|editor| editor.path == path)
            .map(|editor| editor.versions.stages.clone());
        let written = vec![path.clone()];
        let follow_up = JobFollowUp::ConflictKept { path: path.clone() };
        // The bin as it was at the click, even if the setting is turned off before the job runs.
        let asked_the_bin = ctrlgit_core::trash::discards_go_to_trash();
        let queued = self.queue_local_job_in(&root, &label, Some(follow_up), move |root| {
            // Cancelled while it waited: nothing done. Once started, as on the window's thread
            // before: *Cancel* does not stop it halfway.
            ctrlgit_core::git::exec::past_cancelling_unless_cancelled()
                .map_err(|error| error.to_string())?;
            // A submodule's side checks its commit out there.
            let paths = std::slice::from_ref(&path);
            let keep = || {
                ctrlgit_core::trash::with_the_bin_as_asked(asked_the_bin, || {
                    if let Some(opened) = &opened {
                        ctrlgit_core::ops::check_same_conflict(root, &path, opened)?;
                    }
                    match kept {
                        KeptVersion::Current => resolve_conflict_with_side(root, &path, true),
                        KeptVersion::Incoming => resolve_conflict_with_side(root, &path, false),
                        KeptVersion::Base => resolve_conflict_with_base(root, &path),
                        KeptVersion::Deletion { use_current }
                        | KeptVersion::Modified { use_current }
                        | KeptVersion::Added { use_current } => {
                            resolve_conflict_with_side(root, &path, use_current)
                        }
                    }
                })
            };
            let (kept_it, left) = ctrlgit_core::ops::with_what_submodules_leave(root, paths, keep);
            let binned = kept_it.map_err(|error| match kept {
                KeptVersion::Deletion { .. } => failed("Could not delete the file", error),
                KeptVersion::Modified { .. } => {
                    failed("Could not keep the modified version", error)
                }
                KeptVersion::Added { .. } => failed("Could not keep the file", error),
                _ => failed("Could not use selected conflict version", error),
            })?;
            let note = ctrlgit_core::ops::conflict_bin_note(&binned);
            let done = match kept {
                KeptVersion::Deletion { .. } => format!("Deleted '{path}'{note}"),
                KeptVersion::Modified { .. } => {
                    format!("Kept the modified version of '{path}'{note}")
                }
                KeptVersion::Added { .. } => format!("Kept '{path}'{note}"),
                _ => format!("Used {} version for '{path}'{note}", kept.name()),
            };
            Ok(ctrlgit_core::ops::and_left(&done, left.as_deref()))
        });
        if queued {
            let paths = Some(written);
            self.conflict_jobs
                .insert(root, ConflictJob { label, paths });
        }
    }

    /// *Reset Output* asked about `path` in `root`: done when the merge tool still shows it
    /// there, otherwise said and nothing changes.
    pub(super) fn reset_merge_output(&mut self, root: &str, path: &str) {
        let shown = (root == self.repo_root)
            .then_some(self.inspector_state.conflict_editor.as_mut())
            .flatten()
            .filter(|editor| editor.path == path);
        match shown {
            Some(editor) => {
                editor.reset_output();
                self.set_status(format!("Reset the Output of '{path}'"));
            }
            None => self.set_status(format!(
                "Nothing was reset: the merge tool no longer shows '{path}'"
            )),
        }
    }

    /// Asks before *Reset Output* of the file open in the merge tool (its button and the
    /// palette's command).
    pub(crate) fn request_reset_merge_output(&mut self) {
        let Some(path) = self
            .merge_tool_on_screen()
            .filter(|editor| editor.can_reset_output())
            .map(|editor| editor.path.clone())
        else {
            return;
        };
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::ResetMergeOutputConfirm { path },
        );
    }

    /// Whether a Save of the merge tool, a conflict's version or a restart is queued or running
    /// in `root`: then the status bar says to wait for it, and `what` does not run.
    pub(super) fn conflict_job_waits(&mut self, root: &str, what: &str) -> bool {
        let Some(running) = self.conflict_jobs.get(root) else {
            return false;
        };
        let said = format!("{what}: wait until '{}' finishes", running.label);
        self.set_status(said);
        true
    }

    /// What the conflict of `path`, in the repository shown, waits for before it is saved or a
    /// version of it kept: a job about the content of a conflict, its own *Mark resolved*, or
    /// the next conflict being read in its place.
    pub(super) fn conflict_locked(&self, path: &str) -> Option<String> {
        if let Some(running) = self.conflict_job_running() {
            return Some(running.to_string());
        }
        if let Some(marking) = self.conflict_writer(path) {
            return Some(marking);
        }
        self.conflict_being_replaced()
            .then(|| "Opening the next conflict".to_string())
    }

    /// The job queued or running that writes or stages `path` in the repository shown.
    pub(super) fn conflict_writer(&self, path: &str) -> Option<String> {
        self.conflict_writer_in(&self.repo_root, path)
    }

    /// [`Self::conflict_writer`] in the repository at `root`.
    fn conflict_writer_in(&self, root: &str, path: &str) -> Option<String> {
        let writes = |job: &&ConflictJob| {
            job.paths
                .as_ref()
                .is_none_or(|paths| paths.iter().any(|written| written == path))
        };
        if let Some(job) = self.conflict_jobs.get(root).filter(writes) {
            return Some(job.label.clone());
        }
        self.conflict_being_marked(root, path)
            .then(|| format!("Marking '{path}' as resolved"))
    }

    /// Whether the content of `path`'s conflict is being written or replaced: what is picked or
    /// typed in it now would be lost. A job about other files leaves it free.
    pub(super) fn conflict_being_written(&self, path: &str) -> bool {
        self.conflict_being_replaced() || self.conflict_writer(path).is_some()
    }

    /// [`Self::conflict_locked`], said in the status bar: `what` waits for it and does not run.
    fn conflict_locked_says_to_wait(&mut self, path: &str, what: &str) -> bool {
        let Some(running) = self.conflict_locked(path) else {
            return false;
        };
        self.set_status(format!("{what}: wait until '{running}' finishes"));
        true
    }

    /// The label of the Save, the conflict's version or the restart queued or running in the
    /// repository shown, if one is.
    pub(crate) fn conflict_job_running(&self) -> Option<&str> {
        self.conflict_jobs
            .get(&self.repo_root)
            .map(|job| job.label.as_str())
    }

    /// The conflicts of `resolved` are resolved in the repository shown: when the merge tool
    /// still shows one of them, the next conflict opens, or it closes after the last one. One
    /// opened since (the user went on), or the merge tool closed, stays as it is, and so does
    /// the tab the user went to while the job ran (the release review of 2026-12-07, minor 16:
    /// the next conflict brought the Graph back). A file the user asked since, still being
    /// read, opens; one of `resolved` does not, and the next one takes its place.
    pub(super) fn open_conflict_after(&mut self, resolved: Vec<String>) {
        let shown = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| resolved.contains(&editor.path));
        let asked = self
            .conflict_being_opened()
            .is_some_and(|path| resolved.iter().any(|resolved| resolved == path));
        if !shown && (!asked || self.conflict_asked_was_left()) {
            return;
        }
        if shown && self.keep_the_conflict_asked(&resolved) {
            return;
        }
        // The next file that can't be opened is said after what was resolved.
        let said = self
            .status_message
            .as_ref()
            .map(|(message, _)| message.clone());
        self.open_in_merge_tool(
            ConflictWanted::After(resolved),
            OpeningAs {
                keep_tab: true,
                replaces: shown,
                quiet: false,
                said,
            },
        );
    }

    /// Opens `path`'s conflict in the external merge tool. With picks or text not saved in the
    /// merge tool shown, asked about first: the tool starts from the versions in conflict and
    /// knows nothing of them, and what it saves takes their place.
    /// On a worker thread; the result comes back through `merge_tool_rx` when the tool is closed.
    pub(super) fn launch_merge_tool(&mut self, path: String) {
        let configured = self.config.merge_tool_command.clone();
        match known_merge_tool(&configured) {
            Some(command) => self.launch_merge_tool_with(command, path),
            // Not looked up yet (no conflict was opened): a look at every folder of PATH.
            None => self.read_once_then(
                "merge tool",
                move |_| effective_merge_tool(&configured),
                move |app, command| app.launch_merge_tool_with(command, path),
            ),
        }
    }

    pub(super) fn launch_merge_tool_with(&mut self, command: Option<String>, path: String) {
        let Some(command) = command else {
            self.set_status("No merge tool found: choose one in Settings → External Tools");
            self.open_settings_page(crate::settings::SettingsCategory::ExternalTools);
            return;
        };
        let root = self.repo_root.clone();
        let unsaved = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| editor.path == path && editor.has_unsaved_work());
        if unsaved && self.conflict_writer_in(&root, &path).is_none() {
            self.open_dialog(root, PromptModal::MergeToolOverPicks { path, command });
            return;
        }
        self.run_merge_tool_in(&root, command, path);
    }

    /// Runs the merge tool `command` on `path` of the repository at `root`, the question about the
    /// picks answered or not needed.
    pub(super) fn run_merge_tool_in(&mut self, root: &str, command: String, path: String) {
        // What the tool saves over a file being saved or staged would stay out of the index.
        if let Some(running) = self.conflict_writer_in(root, &path) {
            self.set_status(format!(
                "Open in the merge tool: wait until '{running}' finishes"
            ));
            return;
        }
        let tool = merge_tool_name(&command);
        // The merge tool waits only if it shows this file (a conflict's menu may name another).
        if let Some(editor) = self
            .inspector_state
            .conflict_editor
            .as_mut()
            .filter(|editor| editor.path == path)
        {
            editor.external_running = true;
        }
        self.set_status(format!("Waiting for {tool} to close…"));
        let root = root.to_string();
        let tx = self.merge_tool_tx.clone();
        let ctx = self.repaint.clone();
        let asked = path.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-merge-tool".into())
            .spawn(move || {
                let result =
                    run_merge_tool(&root, &path, &command).map_err(|error| error.to_string());
                let _ = tx.send((root, path, result));
                ctx.request_repaint();
            });
        if spawned.is_err() {
            self.set_status(format!("Could not start {tool}"));
            self.merge_tool_closed(&asked);
        }
    }

    /// The merge tool of `path` is no longer running: the merge tool stops waiting, only if it
    /// shows that file (review 2026-11-18, B8: a tool closed on one file freed another's editor,
    /// the same filter as when it starts).
    fn merge_tool_closed(&mut self, path: &str) {
        if let Some(editor) = self
            .inspector_state
            .conflict_editor
            .as_mut()
            .filter(|editor| editor.path == path)
        {
            editor.external_running = false;
        }
    }

    /// After the merge tool closed: a file it saved without conflict markers is staged as resolved
    /// and the next conflict opens; with some left the editor reloads what the tool saved. A tool
    /// closed without saving changes nothing: the file is still in conflict and the merge tool
    /// stays as it was, with the picks not saved. A tool opened in a
    /// repository no longer shown resolves the file there, never in the one on screen.
    pub(super) fn finish_merge_tool(
        &mut self,
        root: String,
        path: String,
        result: Result<MergeToolOutcome, String>,
    ) {
        // Staged in the repository where the tool ran, after what runs there.
        let resolved = match &result {
            Ok(outcome) if outcome.changed && !outcome.markers_remain => Some(outcome.tool.clone()),
            _ => None,
        };
        let left_alone = result.as_ref().is_ok_and(|outcome| !outcome.changed);
        if root != self.repo_root {
            let name = repo_display_name(&root);
            if let Some(tool) = resolved {
                // What the status bar and *Redo* say here stays the repository shown's.
                let redo = self.redo_available;
                self.queue_marking(&root, vec![path.clone()], false, Some(tool));
                self.redo_available = redo;
                self.say_from_elsewhere(format!("Marking '{path}' as resolved in {name}…"));
                return;
            }
            let message = match result {
                Ok(outcome) if left_alone => format!(
                    "{} closed without saving; '{path}' in {name} is still in conflict",
                    outcome.tool
                ),
                Ok(outcome) => format!(
                    "{} closed; '{path}' in {name} still has conflict markers",
                    outcome.tool
                ),
                Err(error) => format!("{error} (in {name})"),
            };
            self.repo_cache.retain(|cached| cached.root != root);
            self.say_from_elsewhere(message);
            return;
        }
        let editing_this = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| editor.path == path);
        self.merge_tool_closed(&path);
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(error) => {
                self.set_status(error);
                return;
            }
        };
        if let Some(tool) = resolved {
            self.queue_marking(&root, vec![path], false, Some(tool));
            return;
        }
        if left_alone {
            self.set_status(format!(
                "{} closed without saving; '{path}' is still in conflict",
                outcome.tool
            ));
            return;
        }
        self.set_status(format!(
            "{} closed; '{path}' still has conflict markers",
            outcome.tool
        ));
        if editing_this && !self.keep_the_conflict_asked(&[]) {
            self.open_in_merge_tool(
                ConflictWanted::File(path),
                OpeningAs {
                    keep_tab: true,
                    replaces: true,
                    quiet: true,
                    said: None,
                },
            );
        }
    }

    /// Brings the conflicts panel into view (the inspector, on the working changes) and opens the
    /// next conflicted file in the merge tool.
    /// [`Self::show_operation_panel`] asked for by a button of the operation's bar: with the merge
    /// tool filling the window, the panel the button names comes back for this time, as with
    /// its own button (a stop seen at a refresh leaves the tool the window).
    fn show_operation_panel_from_the_bar(&mut self) {
        self.show_operation_panel();
        if self.merge_tool_open() {
            self.conflict_inspector_override = Some(true);
        }
        if let Some(opening) = self.conflict_opening.as_mut() {
            opening.with_inspector = true;
        }
    }

    /// The bar's *Continue…* with no summary written: the panel where it is written comes
    /// into view. With the working changes already shown, what the centre shows (a file's diff
    /// of *Changes*) stays (counter-review of the 0.32's phase 5: it closed); otherwise as
    /// [`Self::show_operation_panel_from_the_bar`].
    fn show_operation_panel_for_its_summary(&mut self) {
        let on_the_changes = self.active_tab == AppTab::Graph
            && self.selected_hashes.len() == 1
            && self.selected_hashes.contains("WORKTREE");
        if !on_the_changes {
            self.show_operation_panel_from_the_bar();
            return;
        }
        if !self.config.show_inspector {
            self.config.show_inspector = true;
            self.save_settings();
        }
        if self.merge_tool_open() {
            self.conflict_inspector_override = Some(true);
        }
    }

    fn show_operation_panel(&mut self) {
        self.show_stopped_operation();
        // Open, or being read to open.
        let shown = self.conflict_being_opened().or(self
            .inspector_state
            .conflict_editor
            .as_ref()
            .map(|editor| editor.path.as_str()));
        let already_open_valid = self.conflict_being_replaced()
            || shown.is_some_and(|path| {
                self.repo_state
                    .as_ref()
                    .is_some_and(|repo| repo.working.conflicts.iter().any(|f| f.path == path))
            });
        if !already_open_valid
            && let Some(file) = self
                .repo_state
                .as_ref()
                .and_then(|repo| repo.working.conflicts.first().cloned())
        {
            self.open_conflict_file(file);
        }
    }

    /// The view of an operation that stopped, from wherever the window was (the graph with a
    /// commit selected, *Compare*, *Reflog*): the working changes in the graph, with the
    /// operation panel on the right (decision of Matteo of 13/12/2026, plan of the 0.32, phase
    /// 5). A dialog open stays on top.
    pub(super) fn show_stopped_operation(&mut self) {
        self.active_tab = AppTab::Graph;
        if !self.config.show_inspector {
            self.config.show_inspector = true;
            self.save_settings();
        }
        self.selected_hashes.clear();
        self.selected_hashes.insert("WORKTREE".to_string());
        self.commit_detail = None;
        self.multi_commit_detail = None;
        // What the centre showed (a commit's file, the file editor) goes, as for *Changes*;
        // the merge tool open stays, `show_operation_panel` keeps it.
        if self.inspector_state.conflict_editor.is_none() {
            self.bisect_open = false;
            self.leave_file_view();
            self.inspector_state.selected_file = None;
            self.inspector_state.diff_content = None;
            self.inspector_state.clear_file_selection();
            self.inspector_state.diff_selection.clear();
            self.inspector_state.is_working_tree = true;
            self.inspector_state.is_staged = false;
        } else if self.merge_picks_unsaved() {
            self.put_merge_tool_on_screen();
        }
    }

    /// [`show_stopped_operation`](Self::show_stopped_operation) as soon as git stopped, before
    /// the repository is read again: that read does not show it a second time.
    pub(super) fn show_stop_at_once(&mut self) {
        self.show_stopped_operation();
        self.stop_shown_at_once = Some(self.repo_root.clone());
    }

    /// *Restart Conflicts*' question for `paths` (`None`: every conflict of the commit), opened
    /// at once: with the bin on, what the bin would make of the files it throws away is read on
    /// a thread (`ops::restart_conflicts_bin`), *Put markers back* off until then, and a refusal
    /// is said before the click and keeps it off, as the other questions that use the bin do
    /// (review of the 0.33, minor 15: the question promised the bin, then the click was refused).
    pub(crate) fn ask_restart_conflicts(&mut self, paths: Option<Vec<String>>) {
        if self.refused_unread(super::unread::CHANGES) {
            return;
        }
        static NEXT_READING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let reading = NEXT_READING.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = self.repo_root.clone();
        // With the bin off, or one that never refuses, there is nothing to read.
        let bin = (!ctrlgit_core::ops::the_bin_is_read()).then(ctrlgit_core::ops::BinRead::default);
        let read = bin.is_none();
        self.open_dialog(
            root.clone(),
            PromptModal::RestartConflictsConfirm {
                paths: paths.clone(),
                bin,
                reading,
            },
        );
        if !read {
            return;
        }
        let started = self.read_then_in(
            &root,
            "conflicts to restart",
            // A read that stops says so in the question, which would otherwise wait for it.
            move |root| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    ctrlgit_core::ops::restart_conflicts_bin(root, paths.as_deref())
                }))
                .unwrap_or_else(|_| ctrlgit_core::ops::BinRead::not_checked("the read stopped"))
            },
            move |app, read| app.answer_restart_conflicts(reading, read),
        );
        // Nothing is on its way: said in the question, which would wait for it until closed.
        if !started {
            self.answer_restart_conflicts(
                reading,
                ctrlgit_core::ops::BinRead::not_checked("the read could not start"),
            );
        }
    }

    /// Gives *Restart Conflicts*' question number `reading` what the bin would make of its files.
    /// The question is set aside while an answer applies (`apply_answer`), or waits behind
    /// another dialog.
    fn answer_restart_conflicts(&mut self, reading: u64, read: ctrlgit_core::ops::BinRead) {
        let waiting = self
            .answer_under_dialog
            .as_mut()
            .map(|(modal, _, _)| modal)
            .into_iter()
            .chain(self.prompt_modal.as_mut())
            .chain(self.pending_modal.iter_mut().map(|(_, _, modal)| modal));
        for modal in waiting {
            if let PromptModal::RestartConflictsConfirm {
                bin, reading: of, ..
            } = modal
                && *of == reading
            {
                *bin = Some(read);
                break;
            }
        }
    }

    pub(super) fn close_conflict_editor(&mut self) {
        self.inspector_state.conflict_editor = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
    }

    /// `conflicts` are the files git left in conflict, read on the thread that ran it.
    /// The panel around it comes at once too: on a large repository the refresh that would
    /// bring it takes seconds, and the window stayed on what it showed (Matteo's video of
    /// 12/12/2026).
    pub(super) fn open_first_conflict_now(&mut self, conflicts: &[String]) {
        let Some(path) = conflicts.first().cloned() else {
            return;
        };
        self.show_stop_at_once();
        // The merge tool open on a file still in conflict stays (the read to come shows this
        // stop's conflict in it, `refresh_selected_working_diff`); open on one that no longer is
        // (the commit skipped had it, this one does not), it goes to this stop's first file.
        if self
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| conflicts.contains(&editor.path))
        {
            return;
        }
        self.open_conflict_file(FileChange {
            status: "C".to_string(),
            path,
            old_path: None,
        });
    }

    /// Automatically opens the conflict resolution view as soon as a conflict is detected on a
    /// commit or working tree, without reopening it on periodic refreshes if the user closed it.
    /// A rebase stopped with nothing in conflict (an `edit` or a `break`, from CtrlGit or a
    /// terminal) shows its panel the same way, once per stop.
    pub(super) fn maybe_auto_open_conflict_view(&mut self) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        // Not a rebase between two steps, in a terminal (a `reword` in its editor, an `exec`):
        // the window is left alone while it runs.
        let rebase_stopped = repo.operation.as_deref() == Some("rebase")
            && repo
                .operation_detail
                .as_ref()
                .is_some_and(|detail| detail.waits_for_user);
        if repo.working.conflicts.is_empty() && !rebase_stopped {
            self.last_auto_opened_conflict_key = None;
            self.conflict_stop_left = None;
            // The stop shown at once is over (aborted, or its one file resolved, before this
            // read): nothing left to record, and a later stop is shown.
            if self.stop_shown_at_once.as_deref() == Some(self.repo_root.as_str()) {
                self.stop_shown_at_once = None;
            }
            return;
        }
        // Read between two steps of a rebase CtrlGit is still running: not a stop.
        if repo.working.conflicts.is_empty()
            && (self.git_action_running() || self.repo_work.pending_in(&self.repo_root) > 0)
        {
            return;
        }
        let key = format!(
            "{}:{}:{}:{:?}",
            self.repo_root,
            repo.operation.as_deref().unwrap_or("worktree"),
            repo.operation_detail
                .as_ref()
                .and_then(|d| d.commit.as_deref())
                .unwrap_or(""),
            repo.operation_detail.as_ref().and_then(|d| d.current_step),
        );
        // Already shown when git stopped, before this read: what the user did since (closed
        // the merge tool, picked a commit) stays.
        if self.stop_shown_at_once.take().as_deref() == Some(self.repo_root.as_str()) {
            self.last_auto_opened_conflict_key = Some(key);
            return;
        }
        // Back at the stop the repository was left at (another tab shown meanwhile): as it
        // was left, a merge tool closed stays closed and one open comes back on its file, if
        // that is still in conflict (decision D3 of Matteo, 14/12/2026), else on the next
        // conflict, as when that file is resolved here (review of the 0.33, minor 17: it stayed
        // closed with conflicts left). Another stop is shown.
        if let Some((stop, file)) = self.conflict_stop_left.take()
            && stop == key
        {
            self.last_auto_opened_conflict_key = Some(key);
            if let Some(path) = file
                && self.inspector_state.conflict_editor.is_none()
                && self.conflict_opening.is_none()
            {
                // The state shown first on the return is the one the tab was left with: the file
                // may have been resolved since (in a terminal), which reading it finds out, as the
                // index says. Then, as after a file resolved in the merge tool, the next conflict,
                // quietly. The tab it was left on stays in front.
                let wanted = if repo.working.conflicts.iter().any(|file| file.path == path) {
                    ConflictWanted::Left(path)
                } else {
                    ConflictWanted::After(vec![path])
                };
                self.open_in_merge_tool(
                    wanted,
                    OpeningAs {
                        keep_tab: true,
                        quiet: true,
                        ..Default::default()
                    },
                );
            }
            return;
        }
        if self.last_auto_opened_conflict_key.as_deref() != Some(key.as_str()) {
            self.last_auto_opened_conflict_key = Some(key);
            self.show_operation_panel();
        }
    }

    /// The stash CtrlGit applied that git left in conflict, while it can be undone: no operation
    /// in progress, its conflicts still there and `HEAD` where it was.
    pub(crate) fn undoable_stash_apply(&self) -> Option<&ctrlgit_core::ops::StashApplied> {
        let repo = self.repo_state.as_ref()?;
        repo.stash_applied
            .as_ref()
            .filter(|applied| repo.head.as_deref() == Some(applied.head.as_str()))
    }

    /// Asks before taking back the stash applied in conflict (`undoable_stash_apply`): what the
    /// undo does (which files go back, which are kept, changed since the apply) is read on a
    /// thread first (`ops::stash_apply_undo_plan`), with what the bin would make of the files it
    /// gives it (`ops::undo_stash_apply_bin`: a refusal, or the time it takes, said before the
    /// click), then the question lists it.
    pub(crate) fn request_undo_stash_apply(&mut self) {
        if self.refused_unread(super::unread::CHANGES) {
            return;
        }
        if self.undoable_stash_apply().is_none() {
            return;
        }
        let root = self.repo_root.clone();
        self.read_once_then(
            "stash apply",
            |root| {
                let plan = ctrlgit_core::ops::stash_apply_undo_plan(root)?;
                let bin = ctrlgit_core::ops::undo_stash_apply_bin(root, &plan);
                Ok::<_, ctrlgit_core::AppError>((plan, bin))
            },
            move |app, plan| match plan {
                Ok((plan, bin)) if !app.dialog_open() => {
                    app.open_dialog(
                        root,
                        PromptModal::UndoStashApplyConfirm(Box::new(plan), bin),
                    );
                }
                Ok(_) => app.set_status(
                    "Nothing was undone: answer the dialog open first, then undo the stash apply again",
                ),
                Err(error) => app.set_status(format!("Cannot undo the stash apply: {error}")),
            },
        );
    }

    /// Forgets a stash applied in conflict once nothing is in conflict there any more: its
    /// conflicts are resolved, and *Undo Stash Apply* would take back the resolution. A file
    /// removed once, when the conflicts go.
    pub(super) fn forget_resolved_stash_apply(&mut self, repo: &RepoState) {
        if repo.unread(RepoPart::Changes).is_some() {
            // Whether a file is still in conflict is not known.
        } else if repo.stash_applied.is_some() {
            self.stash_apply_root = Some(repo.root.clone());
        } else if repo.conflict_files.is_empty()
            && self.stash_apply_root.as_deref() == Some(repo.root.as_str())
        {
            self.stash_apply_root = None;
            ctrlgit_core::ops::forget_stash_apply(&repo.root);
        }
    }

    /// The step of a merge tool opened now: until the repository is read after a stop shown at
    /// once, the state in memory is the one before it, so the step is read with it next
    /// (`refresh_selected_working_diff`), not taken from there; else [`operation_step`].
    pub(super) fn editor_step_now(&self) -> Option<String> {
        if self.stop_shown_at_once.as_deref() == Some(self.repo_root.as_str()) {
            return Some(STEP_READ_NEXT.to_string());
        }
        self.operation_step()
    }

    /// The step (`None`: no operation) at which the window shows the conflicts of `root`; `None`
    /// when it is not known: another repository is shown, or the stop shown at once is not read
    /// yet.
    fn step_seen_in(&self, root: &str) -> Option<Option<String>> {
        let known = root == self.repo_root && self.stop_shown_at_once.as_deref() != Some(root);
        known.then(|| self.operation_step())
    }

    /// The step of the operation in progress as last read (`operation_message_key`): what the
    /// merge tool's file was read at.
    pub(super) fn operation_step(&self) -> Option<String> {
        operation_step_of(self.repo_state.as_ref()?)
    }

    /// What to say when a merge, rebase, cherry-pick, revert, pull or stash stopped on conflicts:
    /// git reports that as a failure (or with rerere's "Recorded preimage" first), but it is the
    /// expected stop before resolving them. `None` when `error` is something else. `conflicts`
    /// are the files left in conflict, read on the thread that ran git (`None`: unknown).
    ///
    /// CtrlGit's own words about an autostash kept ("… kept in the stash '<message>' (<id>)",
    /// [`ctrlgit_core::ops::AutostashName::named_in`]) are said as they are: the checkout or Put
    /// Back is done, no operation is in progress to continue or abort, and the id of the stash
    /// is what tells it from another with the same message (code review 2026-11-26, M7).
    pub(super) fn conflict_stop_message(
        &self,
        error: &str,
        conflicts: Option<&[String]>,
    ) -> Option<String> {
        if ctrlgit_core::ops::AutostashName::named_in(error).is_some() {
            return None;
        }
        let lower = error.to_lowercase();
        // git refusing to start because files are still in conflict is not a new stop: said as
        // what it is, not as "Stopped on N files" of an operation that never began.
        if [
            "not possible because you have unmerged files",
            "you have not concluded your merge",
            "you need to resolve your current index first",
        ]
        .iter()
        .any(|refusal| lower.contains(refusal))
        {
            return Some(
                "Files are still in conflict: resolve them and continue, or abort, before starting another merge, rebase or pull"
                    .to_string(),
            );
        }
        let about_conflicts = ["conflict", "preimage", "could not apply", "fix them up"]
            .iter()
            .any(|hint| lower.contains(hint));
        if !about_conflicts {
            return None;
        }
        let count = conflicts?.len();
        if count > 0 && error.starts_with(super::push_refusal::INTEGRATE_STOPPED) {
            return Some(error.to_string());
        }
        (count > 0).then(|| {
            format!(
                "Stopped on {}: resolve them (Resolve Conflicts), then continue, or abort",
                conflicted_files(count)
            )
        })
    }

    /// [`Self::conflict_stop_message`] for the job `label`: a stash applied or popped in
    /// conflict has no operation in progress to continue or abort, and git keeps the stash
    /// (`git stash pop` too), so its stop says that (M1, plan 0.34 phase 2, approved by Matteo
    /// on 17/12/2026).
    pub(super) fn conflict_stop_for(
        &self,
        label: &str,
        error: &str,
        conflicts: Option<&[String]>,
    ) -> Option<String> {
        let stop = self.conflict_stop_message(error, conflicts)?;
        match stash_stop(label, &stop, conflicts) {
            Some((files, them)) if label == "Pop stash" => Some(format!(
                "Applied the stash with {files} and kept it, as git does: resolve {them} (Resolve Conflicts), then drop the stash"
            )),
            Some((files, them)) => Some(format!(
                "Applied the stash with {files}: resolve {them} (Resolve Conflicts); the stash stays in the list"
            )),
            None => Some(stop),
        }
    }

    /// What to say when an operation stopped on conflicts in `root`, a repository other than the
    /// one shown: no error, and nothing opens here; the conflicts open when that repository is
    /// shown again (decision of Matteo of 13/12/2026, plan of the 0.32, phase 5). `None` when
    /// `error` is no stop on conflicts.
    pub(super) fn conflict_stop_elsewhere(
        &self,
        root: &str,
        label: &str,
        error: &str,
        conflicts: Option<&[String]>,
    ) -> Option<String> {
        // Done in part (the stashed changes conflicted on the way back): git's words.
        if ctrlgit_core::ops::is_partly_done(error) {
            return None;
        }
        let stop = self.conflict_stop_message(error, conflicts)?;
        let name = super::repo_display_name(root);
        // A stash applied there in conflict: nothing in progress to look for.
        if let Some((files, them)) = stash_stop(label, &stop, conflicts) {
            return Some(format!(
                "'{name}': the stash was applied with {files}: switch to it to resolve {them}"
            ));
        }
        let count = conflicts.map_or(0, <[String]>::len);
        // A refusal to start, or the push's own words: said as they are, naming the repository.
        if count == 0 || !stop.starts_with("Stopped on ") {
            return Some(format!("{stop} (in {name})"));
        }
        // An operation left in progress there, or no stop (an autostash that conflicted, an
        // action that failed while files were in conflict): one look at its Git directory,
        // once, when the job ends.
        ctrlgit_core::git::gitdir::detect_operation(std::path::Path::new(root))?;
        Some(format!(
            "'{name}' stopped on {}: switch to it to resolve them, then continue, or abort",
            conflicted_files(count)
        ))
    }

    /// Why committing now would record a submodule in the middle of an operation (its HEAD is
    /// a half-replayed commit), if a staged submodule is.
    pub(super) fn unfinished_submodule_staged(&self) -> Option<String> {
        let repo = self.repo_state.as_ref()?;
        let submodule = repo.submodules.iter().find(|submodule| {
            submodule.operation.is_some()
                && repo
                    .working
                    .staged
                    .iter()
                    .any(|file| file.path == submodule.path)
        })?;
        Some(format!(
            "Submodule '{}' is in the middle of a {}: finish or abort it there, or unstage it, before committing",
            submodule.path,
            submodule.operation.as_deref().unwrap_or("operation")
        ))
    }

    /// Whether the commit message in the operation panel differs from the one git prepared.
    pub(super) fn operation_message_edited(&self) -> bool {
        let Some(repo) = self.repo_state.as_ref() else {
            return false;
        };
        let Some(kind) = repo.operation.as_deref() else {
            return false;
        };
        let state = &self.inspector_state;
        if state.operation_message_key.as_deref()
            != Some(crate::inspector::operation_panel::operation_message_key(repo, kind).as_str())
        {
            return false;
        }
        let prepared = repo
            .operation_detail
            .as_ref()
            .and_then(|d| d.message.clone())
            .unwrap_or_default();
        crate::inspector::panel_kit::split_message(&prepared)
            != (
                state.operation_summary.clone(),
                state.operation_description.clone(),
            )
    }
}

/// The step of a merge tool opened as git stopped, before the repository was read again: the
/// read that follows gives it its step (no operation step is ever this).
pub(super) const STEP_READ_NEXT: &str = "\0read next";

/// Whether `message` says an interactive rebase stopped at an `edit` to amend the commit
/// (`app.rs`, the interactive rebase's job).
pub(super) fn is_edit_stop(message: &str) -> bool {
    message.starts_with("Stopped at ") && message.contains(" to edit it: ")
}

/// The step of the operation in progress in `repo`, if one is: its kind, the commit it stopped
/// at and its step number, as for opening the panel at each new stop. Never the branches it
/// names (`operation_message_key`): a fetch that moves `origin/main` mid-resolution is the same
/// step, and the editor's picks stay.
pub(super) fn operation_step_of(repo: &RepoState) -> Option<String> {
    let kind = repo.operation.as_deref()?;
    Some(ctrlgit_core::ops::step_name(
        kind,
        repo.operation_detail.as_ref(),
    ))
}

/// The label of the job that saves the merge tool's Output over `path`.
fn saving_label(path: &str) -> String {
    format!("Saving '{path}'")
}

/// A job about the content of conflicts, queued or running (`CtrlGitApp::conflict_jobs`).
#[derive(Debug)]
pub struct ConflictJob {
    label: String,
    /// The files it writes; `None`, every conflict's.
    paths: Option<Vec<String>>,
}

/// What a *Mark resolved* of some files left (`CtrlGitApp::queue_marking`).
#[derive(Debug)]
pub struct MarkedResolved {
    /// Every one of them is staged.
    pub all: bool,
    /// Not staged: they still hold conflict markers.
    pub markers_left: Vec<String>,
}

/// Which version of a file in conflict [`CtrlGitApp::keep_conflict_version`] keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeptVersion {
    /// The current side (stage 2, ours).
    Current,
    /// The incoming side (stage 3, theirs).
    Incoming,
    /// The common ancestor (stage 1).
    Base,
    /// Save of a resolution that deletes the file, or *Delete the file* of one a side deleted:
    /// the side that deleted it (`use_current`: the current one).
    Deletion { use_current: bool },
    /// *Keep modified version* of a file a side deleted: the side that changed it
    /// (`use_current`: the current one).
    Modified { use_current: bool },
    /// *Keep the file* of a file one side added alone: the side that added it (`use_current`:
    /// the current one).
    Added { use_current: bool },
}

impl KeptVersion {
    /// What keeping `side` (`None`: the base) keeps of the file open in `editor`, for the merge
    /// tool's buttons and the palette's commands alike: on a file one side deleted, the
    /// deletion or the modified version, said with the buttons' words (*Delete the file*, *Keep
    /// modified version*, *Keep the file* of one a side added alone), never as "current" or
    /// "incoming" (review before 0.32.0, minor 7).
    pub(crate) fn chosen(editor: Option<&ConflictEditorState>, side: Option<Side>) -> Self {
        let deleted = editor.and_then(|editor| editor.deleted_side());
        match side {
            Some(side) if deleted == Some(side) => KeptVersion::Deletion {
                use_current: side == Side::Current,
            },
            Some(side) if editor.is_some_and(ConflictEditorState::added_on_one_side) => {
                KeptVersion::Added {
                    use_current: side == Side::Current,
                }
            }
            Some(side) if deleted.is_some() => KeptVersion::Modified {
                use_current: side == Side::Current,
            },
            Some(Side::Current) => KeptVersion::Current,
            Some(Side::Incoming) => KeptVersion::Incoming,
            None => KeptVersion::Base,
        }
    }

    /// The version's name in the status bar ("Used incoming version for …").
    fn name(self) -> &'static str {
        match self {
            KeptVersion::Current => "current",
            KeptVersion::Incoming => "incoming",
            KeptVersion::Base => "base",
            KeptVersion::Deletion { .. } => "deleting",
            KeptVersion::Modified { .. } => "modified",
            KeptVersion::Added { .. } => "added",
        }
    }
}

/// "1 conflicted file", "3 conflicted files".
fn conflicted_files(count: usize) -> String {
    if count == 1 {
        "1 conflicted file".to_string()
    } else {
        format!("{count} conflicted files")
    }
}

/// When the job `label` is a stash applied or popped and `stop` is its stop on conflicts (not a
/// refusal to start): how many files, and "it" or "them" for them.
fn stash_stop(
    label: &str,
    stop: &str,
    conflicts: Option<&[String]>,
) -> Option<(String, &'static str)> {
    let count = conflicts.map_or(0, <[String]>::len);
    (matches!(label, "Apply stash" | "Pop stash") && count > 0 && stop.starts_with("Stopped on "))
        .then(|| {
            (
                conflicted_files(count),
                if count == 1 { "it" } else { "them" },
            )
        })
}
