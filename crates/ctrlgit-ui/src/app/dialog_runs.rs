//! What a dialog's answer runs (the restructuring's leftovers, phase 1c): every action gets
//! the repository the dialog is about, the root given to [`CtrlGitApp::open_dialog`], and
//! works there: its git commands, the jobs it queues, the reads it starts and the dialogs it
//! opens. None reads the repository shown (`self.repo_root`) to know where to act: the test
//! `crates/ctrlgit-ui/tests/dialog_actions_root.rs` follows the calls from
//! [`CtrlGitApp::run_dialog`] and fails on one that does.
//!
//! An answer about a repository no longer shown runs nothing (the switch closed its dialog;
//! this is the last line of defence): what the answer runs also reads what is on screen (the
//! branch checked out, the open file, the selection), which is the shown repository's.

use super::*;

impl CtrlGitApp {
    /// Runs what the dialog about `root` answered: `run`, or `msg` (an action the dialog did
    /// itself, said and followed by a refresh).
    pub(super) fn run_dialog(
        &mut self,
        ctx: &egui::Context,
        root: String,
        run: Option<DialogRun>,
        msg: Option<String>,
    ) {
        if run.is_none() && msg.is_none() {
            return;
        }
        // The dialog acts on the repository it is about, never on another one shown since
        // (review 2026-11-26, A3): a switch closes it, and this is the last line of defence.
        if root != self.repo_root {
            self.say_from_elsewhere(format!(
                "Nothing was done: the dialog was about {}, which is no longer shown",
                repo_display_name(&root)
            ));
            return;
        }
        let root = root.as_str();
        match run {
            Some(DialogRun::Job(QueuedJob {
                label,
                follow_up,
                job,
            })) => {
                self.queue_local_job_in(root, &label, follow_up, job);
            }
            Some(DialogRun::Destructive(action, shown)) => {
                self.queue_destructive_in(root, action, shown)
            }
            Some(DialogRun::RetryableJob { label, detail, job }) => {
                self.queue_retryable_job_in(root, &label, detail, move |root| job(root));
            }
            Some(DialogRun::CreateBranch { name, at, checkout }) => {
                if let Some(QueuedJob {
                    label,
                    follow_up,
                    job,
                }) = create_branch_job(&name, &at, checkout, self.config.checkout_autostash)
                {
                    self.queue_local_job_in(root, &label, follow_up, job);
                }
            }
            Some(DialogRun::ResetLocalToRemote(remote_branch)) => {
                if let Some(QueuedJob {
                    label,
                    follow_up,
                    job,
                }) = reset_local_to_remote_job(&remote_branch, self.config.checkout_autostash)
                {
                    self.queue_local_job_in(root, &label, follow_up, job);
                }
            }
            Some(DialogRun::Checkout(branch)) => self.checkout_branch_in(root, &branch),
            Some(DialogRun::Push {
                root: asked_in,
                request,
                first,
                on_branch,
            }) => {
                if asked_in.as_ref().is_none_or(|asked_in| asked_in == root) {
                    self.start_push_on(root, request, first, on_branch);
                } else {
                    self.set_status_named(format!(
                        "Nothing was pushed: the question was about {}, which is no longer shown; push again there",
                        repo_display_name(asked_in.as_deref().unwrap_or_default())
                    ));
                }
            }
            Some(DialogRun::Submodule(action)) => self.run_submodule_action(root, action),
            Some(DialogRun::ReviewDrop(hashes)) => self.open_branch_rebase_editor_in(
                root,
                &hashes,
                Some(ctrlgit_core::interactive_rebase::RebaseAction::Drop),
                false,
            ),
            Some(DialogRun::SkipCommit {
                operation,
                what,
                label,
                shown,
            }) => self.skip_commit_in(root, operation, what, &label, *shown, None),
            Some(DialogRun::GoOnWithCommands { allowed, again }) => {
                self.go_on_with_commands(root, *allowed, again);
            }
            Some(DialogRun::Merge(branch)) => self.merge_into_current(root, branch),
            Some(DialogRun::Rebase(branch)) => self.rebase_current_onto(root, branch),
            Some(DialogRun::RangeDiff { old, new }) => {
                let base = self.range_diff_base(&new);
                self.open_range_diff_in(root, old, new, base);
            }
            Some(DialogRun::RefreshPullRequests) => self.load_pull_requests_in(root),
            Some(DialogRun::RemoveLockFile(lock)) => {
                self.set_status(match remove_stale_lock_file(root, lock.as_ref()) {
                    Ok(path) => format!("Removed {path}; try again"),
                    Err(error) => format!("Could not remove the lock file: {error}"),
                });
                self.refresh_after_git_action();
            }
            Some(DialogRun::RestartConflicts(paths)) => self.restart_conflicts(root, paths),
            Some(DialogRun::ResetMergeOutput(path)) => self.reset_merge_output(root, &path),
            Some(DialogRun::GitAutostash(autostash)) => {
                self.queue_asking_git_autostash(root, autostash)
            }
            Some(DialogRun::GitAutostashAsked(autostash)) => {
                self.queue_git_autostash_run(root, autostash)
            }
            Some(DialogRun::StageNested {
                paths,
                repositories,
                how,
            }) => self.stage_nested(root, paths, repositories, how),
            Some(DialogRun::AddNestedAsSubmodule(path)) => {
                self.add_nested_as_submodule_in(root, path)
            }
            Some(DialogRun::AddSubmodule { url, path, branch }) => {
                self.add_submodule(root, url, path, branch)
            }
            Some(DialogRun::OpenSettings(category)) => self.open_settings_page(category),
            Some(DialogRun::MarkResolvedWithMarkers(paths)) => {
                self.mark_conflicts_resolved_in(root, paths, true);
            }
            Some(DialogRun::ResolveWithAi(send)) => self.send_conflicts_to_ai(root, send),
            Some(DialogRun::SendCommitToAi(send)) => {
                self.send_ai_commit_message(root.to_string(), send)
            }
            Some(DialogRun::TrustRepository { path, key }) => {
                if !ctrlgit_core::trust::is_trusted(&self.config.trusted_repositories, &key) {
                    self.config.trusted_repositories.push(key);
                    self.save_settings();
                }
                if path == self.repo_root {
                    // Open already, it was not read since the question.
                    ctrlgit_core::trust_nested::set_trusted(&self.config.trusted_repositories);
                    self.refresh_state();
                } else {
                    self.open_repository_after_its_check(path);
                }
                self.say_startup_warnings();
            }
            Some(DialogRun::DontOpen { path, at_startup }) => self.dont_open(&path, at_startup),
            Some(DialogRun::SaveOverChangedFile { path, overwrite }) => {
                if overwrite {
                    self.write_editor_file_in(root, &path);
                } else if let Some(editor) = self.editors.get_mut(&path) {
                    match editor.reload(root) {
                        Ok(()) => self.set_status(format!("Read '{path}' again from disk")),
                        Err(error) => self.set_status(error),
                    }
                }
            }
            // Run by the next frame in `root` (`answer_conflict_changed`).
            Some(DialogRun::SaveConflictOverChangedFile { path, overwrite }) => {
                self.conflict_changed_answer = Some((root.to_string(), path, overwrite));
                ctx.request_repaint();
            }
            Some(DialogRun::CheckPatch { path, how }) => {
                let tested = path.clone();
                self.read_then_in(
                    root,
                    "patch check",
                    move |root| ctrlgit_core::ops::check_patch(root, &path, how),
                    move |app, result| {
                        app.patch_check = Some((tested, how, result.map_err(|e| e.to_string())));
                        app.repaint.request_repaint();
                    },
                );
            }
            Some(DialogRun::MergeToolOverPicks { path, command }) => {
                self.run_merge_tool_in(root, command, path);
            }
            Some(DialogRun::SaveLowConfidence(path)) => {
                if let Some(editor) = self
                    .inspector_state
                    .conflict_editor
                    .as_mut()
                    .filter(|editor| editor.path == path)
                {
                    editor.accept_all_ai();
                    self.merge_save_queued = Some((root.to_string(), path));
                    ctx.request_repaint();
                }
            }
            Some(DialogRun::Leave {
                target: LeaveTarget::OpenRepository(path),
                ..
            }) => {
                self.open_repository_now(path);
            }
            Some(DialogRun::Leave {
                target: LeaveTarget::CloseTab(index),
                ..
            }) => {
                self.close_repo_tab_confirmed(index);
            }
            Some(DialogRun::Leave {
                target: LeaveTarget::RemoveRepository(path),
                ..
            }) => {
                self.remove_repository_confirmed(path);
            }
            Some(DialogRun::Leave {
                target: LeaveTarget::NotTrusted(path),
                ..
            }) => self.close_not_trusted(&path),
            Some(DialogRun::Leave {
                target: LeaveTarget::Quit,
                wait,
            }) => {
                if wait {
                    self.quit_when_idle = true;
                    self.set_status("Quitting once the running Git command finishes…");
                } else {
                    self.quit_confirmed = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            None => {
                if let Some(msg) = msg {
                    self.set_status(msg);
                    self.refresh_after_git_action();
                }
            }
        }
    }
}
