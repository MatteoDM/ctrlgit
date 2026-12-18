//! Conflicts and the operations that stop on them (merge, rebase, cherry-pick, revert): the
//! banner and the panel that offer the way out, marking files resolved, restarting them, the
//! external merge tool, and the AI that proposes resolutions.

use super::*;
use crate::inspector::operation_panel::RebaseAs;

/// The label of the job that continues a cherry-pick of the graph (D27): git continues a
/// rebase, so its hooks are a rebase's (`hooks::hooked_operation_of`), and the label tells it
/// from a `git cherry-pick --continue` ("Continue cherry-pick").
pub(crate) const PICK_CONTINUE: &str = "Continue the cherry-pick";

/// The end of the label of the job that skips a commit of a cherry-pick of the graph (D27),
/// a rebase's skip for git: "Skipping commit abc1234 of the commits picked".
pub(crate) const PICK_SKIP_END: &str = " of the commits picked";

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
        let request = match again {
            Some(conflict) => editor.ai_request_again(conflict),
            None => editor.ai_request(),
        };
        let Some(mut request) = request else { return };
        request.instructions = self
            .config
            .ai_repository_instructions
            .get(&self.repo_root)
            .cloned()
            .unwrap_or_default();
        match ctrlgit_core::ai::prepare_conflicts(&self.config.ai, &request) {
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
        let (tx, ai_config, repaint, root) = (
            self.ai_conflicts_tx.clone(),
            self.config.ai.clone(),
            self.repaint.clone(),
            root.to_string(),
        );
        std::thread::spawn(move || {
            let wake = repaint.clone();
            let progress = move |count: usize| {
                answered.store(count, std::sync::atomic::Ordering::Relaxed);
                wake.request_repaint();
            };
            let answer =
                ctrlgit_core::ai::resolve_conflicts_with_ai(&ai_config, &send, &cancel, &progress);
            let _ = tx.send((root, send.path.clone(), id, answer));
            repaint.request_repaint();
        });
    }

    /// An answer of the AI goes in the output of its file, if that file is still open.
    pub(super) fn take_ai_conflicts_answer(&mut self, (root, path, id, answer): AiConflictsAnswer) {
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
        let status = match conflict_count {
            0 if hook_stopped => "stopped by a hook".to_string(),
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
            0 => "all conflicts resolved".to_string(),
            1 => "1 conflicted file".to_string(),
            n => format!("{n} conflicted files"),
        };
        let detail = match (&texts, &step_label) {
            (Some((_, subtitle, _)), Some(step)) => format!("{subtitle} · {step} · {status}"),
            (Some((_, subtitle, _)), None) => format!("{subtitle} · {status}"),
            (None, _) => status,
        };
        let tone = if conflict_count > 0 || hook_stopped {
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
                        if ui.add(button).on_hover_text(hint).clicked() {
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
                            let rebase_as = self.rebase_as();
                            self.open_dialog(self.repo_root.clone(), PromptModal::AbortOperationConfirm { operation: kind, rebase_as });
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
        if self.git_action_running() {
            self.set_status("A Git operation is already running");
            return;
        }
        self.inspector_state.conflict_editor = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.inspector_state.operation_message_key = None;
        // Said again if the hook stops this Continue too.
        self.inspector_state.hook_stop = None;
        if skip_hooks {
            self.runs_without_hooks(label);
        }
        self.run_git_action_async(label, move |root| {
            let result = if skip_hooks {
                continue_operation_without_hooks(&root, &kind, message.as_deref())
            } else {
                continue_operation(&root, &kind, message.as_deref())
            };
            result.map_err(|error| error.to_string())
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
    /// (`app/dialog_runs.rs`), which is shown.
    pub(super) fn mark_conflicts_resolved_in(
        &mut self,
        root: &str,
        paths: Vec<String>,
        with_markers: bool,
    ) {
        self.while_no_write(root, "Mark resolved", |app| {
            app.mark_conflicts_resolved_now(root, paths, with_markers)
        });
    }

    /// Runs `f`, a short write to the repository at `root` that the window waits for (a
    /// `git add` of a resolved conflict), holding the repository's write lock; when CtrlGit is
    /// writing there already (a pull, a queued job), `f` doesn't run and the status bar says to
    /// wait: the two would otherwise collide on `index.lock`.
    pub(super) fn while_no_write<T>(
        &mut self,
        root: &str,
        what: &str,
        f: impl FnOnce(&mut Self) -> T,
    ) -> Option<T> {
        let lock = self.repo_work.locks.of(root);
        let _writing = match lock.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                let running = self
                    .running_in(root)
                    .unwrap_or_else(|| "A Git command".into());
                self.set_status_named(format!(
                    "{what}: wait until '{running}' finishes in {}",
                    repo_display_name(root)
                ));
                return None;
            }
        };
        Some(f(self))
    }

    fn mark_conflicts_resolved_now(&mut self, root: &str, paths: Vec<String>, with_markers: bool) {
        let failed = if with_markers {
            ctrlgit_core::mark_conflicts_resolved_with_markers(root, &paths)
        } else {
            ctrlgit_core::mark_conflicts_resolved(root, &paths)
        };
        let (with_markers_left, other): (Vec<_>, Vec<_>) = failed
            .into_iter()
            .partition(|(_, error)| ctrlgit_core::is_conflict_markers_error(error));
        let failures: Vec<String> = other
            .iter()
            .map(|(path, error)| format!("{path}: {error}"))
            .collect();
        let resolved = paths.len() - failures.len() - with_markers_left.len();
        let all_resolved = failures.is_empty() && with_markers_left.is_empty();
        if failures.is_empty() {
            let said = if all_resolved {
                format!("Marked {resolved} file(s) as resolved")
            } else {
                format!(
                    "Marked {resolved} file(s) as resolved; conflict markers remain in the others"
                )
            };
            // Kept once the refresh lands, instead of "Repository refreshed".
            self.status_after_refresh = Some(self.after_read(said.clone()));
            self.set_status(said);
        } else {
            self.set_status(format!(
                "Could not mark as resolved: {}",
                failures.join("; ")
            ));
        }
        if !with_markers_left.is_empty() {
            self.open_dialog(
                root.to_string(),
                PromptModal::MarkResolvedWithMarkers {
                    paths: with_markers_left
                        .into_iter()
                        .map(|(path, _)| path)
                        .collect(),
                },
            );
        }
        let open_resolved = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| paths.contains(&editor.path));
        if open_resolved && all_resolved && self.open_next_conflict(&paths).is_err() {
            self.close_conflict_editor();
        }
        self.refresh_state();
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
            self.conflict_jobs.insert(root.to_string(), label);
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
        self.close_conflict_editor();
        self.last_auto_opened_conflict_key = None;
        if let Some(path) = first {
            let tab = self.active_tab;
            self.open_conflict_file(FileChange {
                status: "C".to_string(),
                path,
                old_path: None,
            });
            self.active_tab = tab;
        }
    }

    /// Keeps a version of the file in conflict `path` of the repository shown: the merge tool's
    /// *Use current/incoming version*, *Keep base version* and Save of a resolution that deletes
    /// the file, and the palette's commands for the file open in it. In the repository's queue:
    /// git compares, bins and writes with 2 to 5 processes, and the window goes on meanwhile;
    /// the follow-up opens the next conflict (`after_conflict_kept`). One at a time: a second
    /// click while it runs says to wait.
    pub(crate) fn keep_conflict_version(&mut self, path: String, kept: KeptVersion) {
        let root = self.repo_root.clone();
        let what = match kept {
            KeptVersion::Deletion { .. } => "Delete the file",
            KeptVersion::Modified { .. } => "Keep modified version",
            KeptVersion::Added { .. } => "Keep the file",
            _ => "Use this version",
        };
        if self.conflict_job_waits(&root, what) {
            return;
        }
        let label = match kept {
            KeptVersion::Deletion { .. } => format!("Deleting '{path}'"),
            KeptVersion::Base => format!("Keeping the base version of '{path}'"),
            KeptVersion::Modified { .. } => format!("Keeping the modified version of '{path}'"),
            KeptVersion::Added { .. } => format!("Keeping '{path}'"),
            _ => format!("Using the {} version of '{path}'", kept.name()),
        };
        let follow_up = JobFollowUp::ConflictKept { path: path.clone() };
        // The bin as it was at the click, even if the setting is turned off before the job runs.
        let asked_the_bin = ctrlgit_core::trash::discards_go_to_trash();
        let queued = self.queue_local_job_in(&root, &label, Some(follow_up), move |root| {
            // Cancelled while it waited: nothing done. Once started, as on the window's thread
            // before: *Cancel* does not stop it halfway.
            ctrlgit_core::git::exec::past_cancelling_unless_cancelled()
                .map_err(|error| error.to_string())?;
            let kept_it =
                ctrlgit_core::trash::with_the_bin_as_asked(asked_the_bin, || match kept {
                    KeptVersion::Current => resolve_conflict_with_side(root, &path, true),
                    KeptVersion::Incoming => resolve_conflict_with_side(root, &path, false),
                    KeptVersion::Base => resolve_conflict_with_base(root, &path),
                    KeptVersion::Deletion { use_current }
                    | KeptVersion::Modified { use_current }
                    | KeptVersion::Added { use_current } => {
                        resolve_conflict_with_side(root, &path, use_current)
                    }
                });
            let binned = kept_it.map_err(|error| match kept {
                KeptVersion::Deletion { .. } => failed("Could not delete the file", error),
                KeptVersion::Modified { .. } => {
                    failed("Could not keep the modified version", error)
                }
                KeptVersion::Added { .. } => failed("Could not keep the file", error),
                _ => failed("Could not use selected conflict version", error),
            })?;
            let note = ctrlgit_core::ops::conflict_bin_note(&binned);
            Ok(match kept {
                KeptVersion::Deletion { .. } => format!("Deleted '{path}'{note}"),
                KeptVersion::Modified { .. } => {
                    format!("Kept the modified version of '{path}'{note}")
                }
                KeptVersion::Added { .. } => format!("Kept '{path}'{note}"),
                _ => format!("Used {} version for '{path}'{note}", kept.name()),
            })
        });
        if queued {
            self.conflict_jobs.insert(root, label);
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

    /// Whether a conflict's version or a restart is queued or running in `root`: then the
    /// status bar says to wait for it, and `what` does not run.
    pub(super) fn conflict_job_waits(&mut self, root: &str, what: &str) -> bool {
        let Some(running) = self.conflict_jobs.get(root) else {
            return false;
        };
        let said = format!("{what}: wait until '{running}' finishes");
        self.set_status(said);
        true
    }

    /// The label of the conflict's version or restart queued or running in the repository
    /// shown, if one is.
    pub(crate) fn conflict_job_running(&self) -> Option<&str> {
        self.conflict_jobs.get(&self.repo_root).map(String::as_str)
    }

    /// A conflict's version kept in the repository shown: when the merge tool still shows
    /// `path`, the next conflict opens, or it closes after the last one. One opened since (the
    /// user went on), or the merge tool closed, stays as it is.
    pub(super) fn after_conflict_kept(&mut self, path: &str) {
        let shown = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| editor.path == path);
        if !shown {
            return;
        }
        let said = self
            .status_message
            .as_ref()
            .map(|(message, _)| message.clone())
            .unwrap_or_default();
        // The tab shown stays the one the user went to while the job ran (the release review
        // of 2026-12-07, minor 16: the next conflict brought the Graph back).
        let tab = self.active_tab;
        let next = self.open_next_conflict(&[path.to_string()]);
        self.active_tab = tab;
        match next {
            Err(error) => {
                self.set_status(format!(
                    "{said}, but could not load the remaining conflicts: {error}"
                ));
            }
            // The next file could not be opened ("Could not open conflict: …"): said after
            // what was kept, which stays once the refresh lands.
            Ok(()) => {
                let now = self
                    .status_message
                    .as_ref()
                    .map(|(message, _)| message.clone());
                if let Some(now) = now.filter(|now| *now != said) {
                    self.set_status(format!("{said}; {now}"));
                }
            }
        }
    }

    /// Opens `path`'s conflict in the external merge tool on a worker thread; the result comes
    /// back through `merge_tool_rx` when the tool is closed.
    pub(super) fn launch_merge_tool(&mut self, path: String) {
        let Some(command) = effective_merge_tool(&self.config.merge_tool_command) else {
            self.set_status("No merge tool found: choose one in Settings → External Tools");
            self.open_settings_page(crate::settings::SettingsCategory::ExternalTools);
            return;
        };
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
        let root = self.repo_root.clone();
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

    /// After the merge tool closed: a file without conflict markers is staged as resolved and the
    /// next conflict opens; otherwise the editor reloads what the tool saved. A tool opened in a
    /// repository no longer shown resolves the file there, never in the one on screen.
    pub(super) fn finish_merge_tool(
        &mut self,
        root: String,
        path: String,
        result: Result<MergeToolOutcome, String>,
    ) {
        if root != self.repo_root {
            let name = repo_display_name(&root);
            let message = match result {
                Ok(outcome) if !outcome.markers_remain => {
                    match self
                        .while_no_write(&root, "Mark resolved", |_| {
                            mark_conflict_resolved(&root, &path)
                        })
                        .unwrap_or_else(|| {
                            Err(ctrlgit_core::AppError::General(
                                "the repository was busy".into(),
                            ))
                        }) {
                        Ok(()) => format!("Resolved '{path}' in {name} with {}", outcome.tool),
                        Err(error) => {
                            format!("Could not mark '{path}' as resolved in {name}: {error}")
                        }
                    }
                }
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
        if !outcome.markers_remain {
            let root = self.repo_root.clone();
            let Some(marked) = self.while_no_write(&root, "Mark resolved", |_| {
                mark_conflict_resolved(&root, &path)
            }) else {
                return;
            };
            match marked {
                Ok(()) => {
                    // Shown once the refresh lands, instead of "Repository refreshed".
                    self.status_after_refresh =
                        Some(self.after_read(format!("Resolved '{path}' in {}", outcome.tool)));
                    self.refresh_state();
                    if editing_this
                        && self
                            .open_next_conflict(std::slice::from_ref(&path))
                            .is_err()
                    {
                        self.close_conflict_editor();
                    }
                }
                Err(error) => {
                    self.set_status(format!("Could not mark '{path}' as resolved: {error}"))
                }
            }
            return;
        }
        self.set_status(format!(
            "{} closed; '{path}' still has conflict markers",
            outcome.tool
        ));
        if editing_this
            && let Ok(mut editor) =
                new_conflict_editor(&self.repo_root, &path, self.config.conflicts_auto_resolve)
        {
            editor.external_tool = Some(outcome.tool);
            self.inspector_state.conflict_editor = Some(editor);
            self.inspector_state.conflict_editor_step = self.editor_step_now();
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
            let _ = ctrlgit_core::config::save_config(&self.config);
        }
        if self.merge_tool_open() {
            self.conflict_inspector_override = Some(true);
        }
    }

    fn show_operation_panel(&mut self) {
        self.show_stopped_operation();
        let already_open_valid =
            self.inspector_state
                .conflict_editor
                .as_ref()
                .is_some_and(|editor| {
                    self.repo_state.as_ref().is_some_and(|repo| {
                        repo.working.conflicts.iter().any(|f| f.path == editor.path)
                    })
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
            let _ = ctrlgit_core::config::save_config(&self.config);
        }
        self.selected_hashes.clear();
        self.selected_hashes.insert("WORKTREE".to_string());
        self.commit_detail = None;
        self.multi_commit_detail = None;
        // What the centre showed (a commit's file, the file editor) goes, as for *Changes*;
        // the merge tool open stays, `show_operation_panel` keeps it.
        if self.inspector_state.conflict_editor.is_none() {
            self.bisect_open = false;
            self.editor_file_path = None;
            self.inspector_state.selected_file = None;
            self.inspector_state.diff_content = None;
            self.inspector_state.clear_file_selection();
            self.inspector_state.diff_selection.clear();
            self.inspector_state.is_working_tree = true;
            self.inspector_state.is_staged = false;
        }
    }

    /// [`show_stopped_operation`](Self::show_stopped_operation) as soon as git stopped, before
    /// the repository is read again: that read does not show it a second time.
    pub(super) fn show_stop_at_once(&mut self) {
        self.show_stopped_operation();
        self.stop_shown_at_once = Some(self.repo_root.clone());
    }

    /// Once `resolved` are resolved, opens the next file in conflict in the merge tool (the
    /// first after them, else the first), or closes it when none is left. The list is the last refresh's, with no git on the UI thread;
    /// the index is read only when that list is older than the files just resolved (they are not
    /// in it: the refresh after git stopped at them has not landed yet).
    pub(super) fn open_next_conflict(&mut self, resolved: &[String]) -> Result<(), String> {
        let known: Vec<String> = self
            .repo_state
            .as_ref()
            .map(|repo| {
                repo.working
                    .conflicts
                    .iter()
                    .map(|file| file.path.clone())
                    .collect()
            })
            .unwrap_or_default();
        let mut remaining: Vec<String> = if resolved.iter().all(|path| known.contains(path)) {
            known
                .into_iter()
                .filter(|path| !resolved.contains(path))
                .collect()
        } else {
            get_unresolved_conflict_paths(&self.repo_root).map_err(|error| error.to_string())?
        };
        // In the order git lists them: the first after the file just resolved, then from the
        // top (the 0.32's phase 5b opened the first one left, before the file the user was on).
        remaining.sort();
        let after = resolved.iter().max();
        let next = remaining
            .iter()
            .position(|path| after.is_some_and(|after| path > after))
            .unwrap_or(0);
        match remaining.into_iter().nth(next) {
            Some(path) => self.open_conflict_file(FileChange {
                status: "C".to_string(),
                path,
                old_path: None,
            }),
            None => self.close_conflict_editor(),
        }
        Ok(())
    }

    /// *Restart Conflicts*' question for `paths` (`None`: every conflict of the commit), opened
    /// at once: with the bin on, what the bin would make of the files it throws away is read on
    /// a thread (`ops::restart_conflicts_bin`), *Put markers back* off until then, and a refusal
    /// is said before the click and keeps it off, as the other questions that use the bin do
    /// (review of the 0.33, minor 15: the question promised the bin, then the click was refused).
    pub(crate) fn ask_restart_conflicts(&mut self, paths: Option<Vec<String>>) {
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
        self.read_then_in(
            &root,
            "conflicts to restart",
            // A read that stops says so in the question, which would otherwise wait for it.
            move |root| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    ctrlgit_core::ops::restart_conflicts_bin(root, paths.as_deref())
                }))
                .unwrap_or_else(|_| ctrlgit_core::ops::BinRead::not_checked("the read stopped"))
            },
            move |app, read| {
                // The question is set aside while an answer applies (`apply_answer`), or waits
                // behind another dialog.
                let waiting = app
                    .answer_under_dialog
                    .as_mut()
                    .map(|(modal, _, _)| modal)
                    .into_iter()
                    .chain(app.prompt_modal.as_mut())
                    .chain(app.pending_modal.iter_mut().map(|(_, _, modal)| modal));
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
            },
        );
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
            {
                let conflicts: Vec<String> = repo
                    .working
                    .conflicts
                    .iter()
                    .map(|conflict| conflict.path.clone())
                    .collect();
                // The tab it was left on stays in front.
                let tab = self.active_tab;
                // The state shown first on the return is the one the tab was left with: the file
                // may have been resolved since (in a terminal), which opening it finds out, as the
                // index says. Then, as after a file resolved in the merge tool, the next conflict,
                // from the index read once more (the cached list is older than that), quietly.
                let open = |app: &mut Self, path: String| {
                    app.try_open_conflict_file(FileChange {
                        status: "C".to_string(),
                        path,
                        old_path: None,
                    })
                    .is_ok()
                };
                if !(conflicts.contains(&path) && open(self, path.clone()))
                    && let Ok(mut remaining) = get_unresolved_conflict_paths(&self.repo_root)
                {
                    remaining.sort();
                    let next = remaining
                        .iter()
                        .position(|conflict| *conflict > path)
                        .unwrap_or(0);
                    if let Some(next) = remaining.into_iter().nth(next) {
                        open(self, next);
                    }
                }
                self.active_tab = tab;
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
        if repo.stash_applied.is_some() {
            self.stash_apply_root = Some(repo.root.clone());
        } else if repo.conflict_files.is_empty()
            && self.stash_apply_root.as_deref() == Some(repo.root.as_str())
        {
            self.stash_apply_root = None;
            ctrlgit_core::ops::forget_stash_apply(&repo.root);
        }
    }

    /// The step of the operation in progress as last read (`operation_message_key`): what the
    /// merge tool's file was read at.
    /// The step of a merge tool opened now: until the repository is read after a stop shown at
    /// once, the state in memory is the one before it, so the step is read with it next
    /// (`refresh_selected_working_diff`), not taken from there; else [`operation_step`].
    pub(super) fn editor_step_now(&self) -> Option<String> {
        if self.stop_shown_at_once.as_deref() == Some(self.repo_root.as_str()) {
            return Some(STEP_READ_NEXT.to_string());
        }
        self.operation_step()
    }

    pub(super) fn operation_step(&self) -> Option<String> {
        operation_step_of(self.repo_state.as_ref()?)
    }

    pub(super) fn open_conflict_file(&mut self, file: FileChange) {
        if let Err(error) = self.try_open_conflict_file(file) {
            self.set_status(format!("Could not open conflict: {}", error));
        }
    }

    /// [`Self::open_conflict_file`], saying nothing when the file can't be opened (no longer in
    /// conflict in the index, say): the caller decides.
    fn try_open_conflict_file(&mut self, mut file: FileChange) -> Result<(), String> {
        match new_conflict_editor(
            &self.repo_root,
            &file.path,
            self.config.conflicts_auto_resolve,
        ) {
            Ok(mut editor) => {
                editor.external_tool = effective_merge_tool(&self.config.merge_tool_command)
                    .map(|command| merge_tool_name(&command));
                file.status = "C".to_string();
                self.inspector_state.selected_file = Some(file.clone());
                self.inspector_state.is_working_tree = true;
                self.inspector_state.is_staged = false;
                self.inspector_state.diff_content = None;
                self.inspector_state.diff_selection.clear();
                self.inspector_state.conflict_editor = Some(editor);
                self.inspector_state.conflict_editor_step = self.editor_step_now();
                self.inspector_state.clear_file_selection();
                self.inspector_state.selected_files.insert(file.path);
                self.selected_hashes.clear();
                self.selected_hashes.insert("WORKTREE".to_string());
                self.commit_detail = None;
                self.multi_commit_detail = None;
                self.active_tab = AppTab::Graph;
                Ok(())
            }
            Err(error) => Err(error.to_string()),
        }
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
    let detail = repo.operation_detail.as_ref();
    Some(format!(
        "{kind}:{}:{:?}",
        detail.and_then(|d| d.commit.as_deref()).unwrap_or(""),
        detail.and_then(|d| d.current_step),
    ))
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
