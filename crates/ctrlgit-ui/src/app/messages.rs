//! What runs every frame before the window is drawn (`eframe::App::logic`): the settings applied
//! to the core, the timers, and the answers of every background thread taken from their channels.

use super::*;

/// How often a press is looked at again while something read waits for it to end: nothing says so when it
/// ends outside the window.
const WHILE_PRESSED: Duration = Duration::from_millis(100);

/// A button of the mouse that is down.
#[derive(Default)]
pub(crate) struct Press {
    /// The pointer or the focus left the window since it was pressed: no click comes of it, and its release
    /// may never be said.
    over: bool,
    /// Something read waited for it to end.
    held: bool,
    /// Whether the window had the focus on the last frame.
    focused: bool,
}

impl Press {
    /// Whether what moves the rows is to wait in this frame: a button is down over the window, or was let go
    /// in this frame, whose clicks are still to be given out.
    fn is_on(&mut self, ctx: &egui::Context) -> bool {
        ctx.input(|input| {
            let pointer = &input.pointer;
            if pointer.any_pressed() {
                self.over = false;
            }
            // The focus as it leaves, not while it is away: the click that brings the window back can be said
            // before the focus it brings.
            self.over |= !pointer.has_pointer() || (self.focused && !input.focused);
            self.focused = input.focused;
            (pointer.any_down() || pointer.any_released()) && !self.over
        })
    }
}

impl CtrlGitApp {
    /// The body of `eframe::App::logic`.
    pub(super) fn run_logic(&mut self, ctx: &egui::Context) {
        // A dialog opened since the last frame is tied to the repository it was opened in.
        self.bind_dialog();
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        self.handle_close_request(ctx, close_requested);
        self.follow_commit_gpg_sign();
        ctrlgit_core::git::inproc::set_enabled(self.config.git_in_process_reads);
        ctrlgit_core::git::exec::set_skip_hooks_when_replaying(
            self.config.git_skip_hooks_when_replaying,
        );
        ctrlgit_core::trust_nested::set_trusted(&self.config.trusted_repositories);
        ctrlgit_core::askpass::set_save_credentials(self.config.git_save_credentials);
        // The tokens of the accounts answer git over HTTPS: given again when Settings change them
        // (a comparison of a few strings a frame, no copy unless they changed).
        if self.applied_accounts.as_ref() != Some(&self.config.integrations) {
            ctrlgit_core::account_credentials::set_accounts(&self.config.integrations);
            self.applied_accounts = Some(self.config.integrations.clone());
        }
        ctrlgit_core::git::exec::set_git_executable(self.config.custom_git_executable());
        self.keep_git_checked();
        self.keep_repo_health_checked();
        self.tick_update_check();
        ctrlgit_core::trash::set_discard_to_trash(self.config.discard_to_trash);
        self.open_dropped_folders(ctx);
        self.show_pending_modal(ctx);
        self.poll_save_version_pick();
        // Three string comparisons a frame; only a change rebuilds `GIT_SSH_COMMAND`.
        ctrlgit_core::ssh::set_ssh(
            &self.config.ssh_mode,
            &self.config.ssh_private_key_path,
            &self.config.ssh_strict_host_key_checking,
        );
        // A comparison a frame; a change of choice or key queues its keychain work on a thread.
        ctrlgit_core::ssh::passphrase::set_storage(
            ctrlgit_core::ssh::passphrase::PassphraseStorage::from_setting(
                &self.config.ssh_passphrase_storage,
            ),
        );
        crate::avatars::sync(
            ctx,
            self.config.avatars_download,
            self.repo_state
                .as_ref()
                .map_or("", |repo| repo.root.as_str()),
        );
        // The Settings page and the diff toolbar both change the diff style, and it and the file
        // lists' toolbars the view of the files.
        self.inspector_state.diff_mode = diff_mode_of(&self.config.diff_style);
        self.inspector_state.tree_mode = self.config.files_tree_view;
        // The commit template read with the repository: a comparison a frame, the box changes
        // only when the template does. Not from a repository left a moment ago.
        if let Some(repo) = self.repo_state.as_ref()
            && repo.root == self.repo_root
        {
            let template = repo
                .identity
                .commit_template
                .as_ref()
                .and_then(|template| template.message.as_deref().ok())
                .filter(|message| !message.trim().is_empty());
            self.inspector_state.offer_template(template);
        }
        self.apply_blame_settings();
        self.apply_diff_context_setting();
        crate::theme::set_editor_settings(
            self.config.editor_font_size,
            self.config.editor_tab_size,
        );
        crate::theme::set_pixels_per_point(ctx.pixels_per_point());
        crate::file_icons::set_material(self.config.material_file_icons);
        crate::theme::set_ui_font_size(ctx, self.config.ui_font_size);
        let theme = resolve_config_theme(&self.config);
        if self.applied_theme != Some(theme) {
            apply_theme(ctx, &theme);
            self.applied_theme = Some(theme);
        }
        let config_zoom = normalize_zoom_factor(self.config.ui_zoom_factor);
        if (config_zoom - self.applied_zoom).abs() > 0.005 {
            self.config.ui_zoom_factor = config_zoom;
            self.applied_zoom = config_zoom;
            crate::theme::apply_zoom(ctx, config_zoom);
        } else {
            // egui's own Ctrl+/Ctrl- change the window's scale, base included.
            let ctx_zoom = normalize_zoom_factor(crate::theme::applied_zoom(ctx));
            if (ctx_zoom - self.applied_zoom).abs() > 0.005 {
                self.config.ui_zoom_factor = ctx_zoom;
                self.applied_zoom = ctx_zoom;
                crate::theme::apply_zoom(ctx, ctx_zoom);
                self.save_settings();
            }
        }
        let refresh_interval_seconds = self.config.repository_refresh_interval_seconds.clamp(1, 60);
        if refresh_interval_seconds != self.last_refresh_interval_seconds {
            self.last_refresh_interval_seconds = refresh_interval_seconds;
            self.last_periodic_refresh = Instant::now();
        }

        let now = Instant::now();
        let focused = ctx.input(|i| i.focused);
        let regained_focus = focused && !self.window_focused;
        self.window_focused = focused;
        if regained_focus {
            self.focus_regained_at = Some(now);
        }
        let mut refresh_interval = Duration::from_secs(u64::from(refresh_interval_seconds));
        if !focused {
            refresh_interval = refresh_interval.max(UNFOCUSED_REFRESH_INTERVAL);
        }
        let elapsed = now.duration_since(self.last_periodic_refresh);
        if regained_focus {
            // The submodules were probably edited in another window: read them now.
            self.read_submodules_next = true;
        }
        // Not while the Performance Report measures: its timed reads would share the machine
        // with it. It reads what changed meanwhile when it ends.
        if (regained_focus || elapsed >= refresh_interval) && self.perf_report.is_none() {
            self.last_periodic_refresh = now;
            if !self.is_refreshing {
                self.refresh_incremental();
            }
        }
        let until_next_refresh = refresh_interval
            .saturating_sub(Instant::now().duration_since(self.last_periodic_refresh));
        ctx.request_repaint_after(until_next_refresh);

        let mut should_refresh = false;
        while let Ok(changed) = self.watcher_rx.try_recv() {
            // The watcher of the repository left may still have said something.
            should_refresh |= changed == self.repo_root;
        }
        if should_refresh && self.perf_report.is_none() {
            self.refresh_incremental();
        }

        self.maybe_start_auto_fetch(ctx);
        self.take_trust_check();
        while let Ok((root, answer)) = self.ai_commit_rx.try_recv() {
            let result = match answer {
                AiCommitAnswer::Started(status) => {
                    if root == self.repo_root && self.ai_generating {
                        self.set_status(status);
                    }
                    continue;
                }
                AiCommitAnswer::NotStarted(error) => {
                    if root == self.repo_root {
                        self.ai_generating = false;
                        self.set_status(format!("AI generation not started: {error}"));
                    }
                    continue;
                }
                AiCommitAnswer::Message(result) => result,
                // Asked only where it was asked for, and over no other question.
                AiCommitAnswer::Confirm(send) => {
                    if root == self.repo_root {
                        self.ai_generating = false;
                        if self.prompt_modal.is_none() {
                            // "Sending..." was said before the check: nothing has gone yet.
                            self.set_status(if send.doubtful.is_empty() {
                                "\u{E6A2} Nothing sent yet: confirm what goes to the AI."
                            } else {
                                "\u{E6A2} Nothing sent yet: the changes may hold a password or a key."
                            });
                            let text = send.text().lines().map(str::to_string).collect();
                            self.offer_modal(
                                root.clone(),
                                PromptModal::SendCommitToAi {
                                    send,
                                    text,
                                    show_text: false,
                                },
                            );
                        } else {
                            self.set_status(
                                "AI generation not started: another dialog is open. Nothing was sent.",
                            );
                        }
                    }
                    continue;
                }
            };
            if root != self.repo_root {
                if let Ok((summary, description)) = result {
                    self.keep_generated_message(&root, summary, description);
                }
                continue;
            }
            self.ai_generating = false;
            match result {
                Ok((summary, description)) => {
                    self.show_ai_message(summary, description);
                }
                Err(err) => {
                    self.set_status(format!("AI generation failed: {err}"));
                }
            }
        }
        while let Ok(answer) = self.ai_conflicts_rx.try_recv() {
            self.take_ai_conflicts_answer(answer);
        }
        while let Ok((root, path, result)) = self.merge_tool_rx.try_recv() {
            self.finish_merge_tool(root, path, result);
        }
        while let Ok((root, result)) = self.diff_tool_rx.try_recv() {
            self.finish_diff_tool(root, result);
        }
        self.take_askpass_question(ctx);
        while let Ok((root, result)) = self.auto_fetch_rx.try_recv() {
            self.auto_fetch_running = None;
            // The fetch held the write lock: a run of writes there ends with it too.
            self.writes_ended(&root, None, "", None);
            if root != self.repo_root {
                continue;
            }
            match result {
                Ok(()) => {
                    if self.auto_fetch_failing {
                        self.set_status("Background fetch is working again");
                    }
                    self.auto_fetch_failing = false;
                    self.lfs_auto_prune();
                }
                Err(error) => {
                    if !self.auto_fetch_failing {
                        self.set_status(
                            if ctrlgit_core::ops::background_fetch_needs_an_answer(&error) {
                                // Not a failure: the background fetch may not ask (a key's
                                // passphrase, a new host, a sign-in); the user's Fetch does.
                                "Background fetch skipped a remote that needs an answer (a key's \
                                 passphrase, a new host or a sign-in): Fetch to give it"
                                    .to_string()
                            } else {
                                format!("Background fetch failed: {}", error)
                            },
                        );
                    }
                    self.auto_fetch_failing = true;
                }
            }
            self.refresh_incremental();
        }

        while let Ok((root, result, follow_up, conflicts)) = self.local_result_rx.try_recv() {
            self.local_jobs_pending = self.local_jobs_pending.saturating_sub(1);
            let label = self.repo_work.answered(&root).unwrap_or_default();
            let asks = self.ask_about_commands(&root);
            // A conflict's version or a restart answered, in whichever repository: the next
            // click there runs.
            if matches!(
                follow_up,
                Some(JobFollowUp::ConflictKept { .. } | JobFollowUp::ConflictsRestarted { .. })
            ) {
                self.conflict_jobs.remove(&root);
            }
            // Its files are no longer being marked resolved (the jobs of a repository answer in
            // order: the first entry of these files is this one's).
            if let Some(JobFollowUp::ConflictsMarked { paths, .. }) = &follow_up
                && let Some(entry) = self
                    .conflicts_marking
                    .iter()
                    .position(|(marked_in, marked)| *marked_in == root && marked == paths)
            {
                self.conflicts_marking.remove(entry);
            }
            let hooks_off = self.ran_without_hooks(&root, &label);
            let refused = result
                .as_ref()
                .map_or(true, |said| super::conflicts::is_edit_stop(said));
            self.stay_open_unless_done(&root, &label, refused);
            if let Some(JobFollowUp::Commit { .. }) = &follow_up {
                self.inspector_state.long_commits.remove(&root);
                if result.is_ok()
                    && let Some(left) = self.operation_messages.get_mut(&root)
                {
                    left.commit_made();
                }
            }
            // A hooked action of the repository that ended replaces the note of an earlier
            // one: a hook that stopped this one puts up its own, with this action to retry.
            if hooks::hooked_operation_of(&label).is_some() {
                self.forget_hook_notice(&root);
            }
            // A skipped commit takes the panel's note of the hook that stopped it along: the
            // next stop (a conflict, an `edit`) is not that hook's; a hook that stops the next
            // commit puts up its own note below.
            if label.starts_with("Skipping ")
                && hooks::hooked_operation_of(&label).is_some()
                && root == self.repo_root
            {
                self.inspector_state.hook_stop = None;
            }
            let stopped = result.as_ref().err().cloned();
            // Cancelled by the user while a hook ran: never the hook's refusal (code review of
            // 2026-11-25, M6). Nor is a run without hooks.
            let hooks_off = hooks_off
                || stopped
                    .as_deref()
                    .is_some_and(ctrlgit_core::git::exec::is_cancelled);
            let result = result.map_err(cancelled_message);
            let cancelled = result.as_ref().err().cloned().unwrap_or_default();
            // What was left is said after "… cancelled" alone.
            let cancelled = match cancelled
                .split_once(HAD_WRITTEN)
                .or_else(|| cancelled.split_once(SET_ASIDE_NOTE))
            {
                Some((cancelled, _)) => cancelled.to_string(),
                None => cancelled,
            };
            let checkout = match &follow_up {
                Some(JobFollowUp::Checkout(what)) => Some(what),
                _ => None,
            };
            self.writes_ended(&root, stopped.as_deref(), &cancelled, checkout);
            if root != self.repo_root {
                // A job queued before switching repository: a failure there is still reported.
                // A refused commit keeps its message and note in that repository (B11).
                if let (
                    Err(message),
                    Some(JobFollowUp::Commit {
                        summary,
                        description,
                        from_panel: false,
                        ..
                    }),
                ) = (&result, &follow_up)
                {
                    let conflicted = conflicts.as_ref().is_some_and(|paths| !paths.is_empty());
                    self.keep_refused_commit(
                        &root,
                        (summary.clone(), description.clone()),
                        message.clone(),
                        (!hooks_off).then_some(conflicted),
                    );
                } else if let Err(message) = &result
                    && !hooks_off
                {
                    // Any other action a hook stopped is said on the return too.
                    self.keep_hook_stop_unread(&root, &label, message, conflicts.as_deref());
                }
                // The Settings page shows the repository shown: what an action of the other one
                // says there names it (phase 2b of the 0.34 plan).
                let named = |said: &String| format!("{said} (in {})", repo_display_name(&root));
                let named_result = result.as_ref().map(named).map_err(named);
                match &follow_up {
                    Some(JobFollowUp::LfsSettings(action)) => {
                        self.settings_state.lfs_action_done(action, &named_result)
                    }
                    Some(JobFollowUp::IdentitySettings) => {
                        self.settings_state.identity_applied(&named_result)
                    }
                    Some(JobFollowUp::GitConfigSettings) => {
                        self.settings_state.git_config_written(&named_result)
                    }
                    _ => {}
                }
                let committed = result.is_ok();
                let said = match result {
                    // Stopped there on conflicts: no error, and nothing opens here; the
                    // conflicts open when that repository is shown again.
                    // Never for an action that stops on no conflict (Stage, Discard, Restore,
                    // a conflict's version kept or put back), as in the repository shown.
                    Err(message)
                        if !matches!(
                            follow_up,
                            Some(
                                JobFollowUp::Expect { .. }
                                    | JobFollowUp::ConflictKept { .. }
                                    | JobFollowUp::ConflictsRestarted { .. }
                                    | JobFollowUp::ConflictsMarked { .. }
                            )
                        ) && !label.starts_with("Restore file")
                            && let Some(stop) = self.conflict_stop_elsewhere(
                                &root,
                                &label,
                                &message,
                                conflicts.as_deref(),
                            ) =>
                    {
                        Some(stop)
                    }
                    Err(message) => Some(format!(
                        "{} (in {})",
                        super::submodule_push::readable(&message),
                        repo_display_name(&root)
                    )),
                    Ok(message) if super::conflicts::is_edit_stop(&message) => {
                        Some(format!("{message} (in {})", repo_display_name(&root)))
                    }
                    // Resolved in an external tool opened there.
                    Ok(_)
                        if let Some(JobFollowUp::ConflictsMarked {
                            paths,
                            tool: Some(tool),
                            outcome,
                        }) = &follow_up
                            && outcome.get().is_some_and(|marked| marked.all) =>
                    {
                        Some(format!(
                            "Resolved '{}' in {} with {tool}",
                            paths.first().map_or("", String::as_str),
                            repo_display_name(&root)
                        ))
                    }
                    // A conflict's version kept there says so, and what the bin took: nothing
                    // opens here, in the repository shown.
                    Ok(message)
                        if matches!(
                            follow_up,
                            Some(
                                JobFollowUp::ConflictKept { .. }
                                    | JobFollowUp::ConflictsRestarted { .. }
                                    | JobFollowUp::ConflictsMarked { .. }
                            )
                        ) =>
                    {
                        Some(format!("{message} (in {})", repo_display_name(&root)))
                    }
                    // The bar still says it is being done there ("Staging… (in views)", said as
                    // that repository was left): how it ended, named (review of the 0.34, minor
                    // 21).
                    Ok(message)
                        if self.status_message.as_ref().is_some_and(|(shown, _)| {
                            *shown == format!("{label}… (in {})", repo_display_name(&root))
                        }) && !message.trim().is_empty() =>
                    {
                        Some(format!("{message} (in {})", repo_display_name(&root)))
                    }
                    Ok(_) => None,
                };
                // The push that was to follow is that of the repository shown: said, not left to be
                // believed done (the rest is COMMIT-2, phase 12 of the plan by root causes).
                let said = match (&follow_up, committed) {
                    (Some(JobFollowUp::Commit { push: Some(_), .. }), true) => {
                        self.stay_open();
                        Some(format!(
                            "Committed in {}, not pushed: switch to it and Push",
                            repo_display_name(&root)
                        ))
                    }
                    _ => said,
                };
                if let Some(said) = said {
                    // The repository shown still being read (just opened): its refresh says
                    // nothing over this.
                    self.say_from_elsewhere(said);
                }
                self.repo_cache.retain(|cached| cached.root != root);
                continue;
            }
            match &follow_up {
                Some(JobFollowUp::LfsSettings(action)) => {
                    self.settings_state.lfs_action_done(action, &result)
                }
                Some(JobFollowUp::IdentitySettings) => {
                    self.settings_state.identity_applied(&result)
                }
                Some(JobFollowUp::GitConfigSettings) => {
                    self.settings_state.git_config_written(&result)
                }
                _ => {}
            }
            match (result, follow_up) {
                (Err(message), _) if asks => self.set_status(message),
                (Err(message), Some(JobFollowUp::DeleteBranch { name }))
                    if message.contains("not fully merged") =>
                {
                    let commits = question_read::commits_of_a_branch(&self.repaint, &root, &name);
                    self.offer_modal(
                        root.clone(),
                        PromptModal::DeleteBranchConfirm { name, commits },
                    );
                }
                (Err(message), _) if super::submodule_push::is_question(&message) => {
                    self.ask_about_unpushed_submodules(&message);
                    self.set_status(super::submodule_push::readable(&message).to_string());
                }
                (Ok(message), follow_up) => {
                    self.expect_after_job(&root, &message, follow_up.as_ref());
                    // An interactive rebase stopped at an `edit`: its panel, to amend and go on.
                    if super::conflicts::is_edit_stop(&message) {
                        self.show_stop_at_once();
                    }
                    self.set_status(message);
                    self.select_picked_commits(&root);
                    if let Some(follow_up) = follow_up {
                        self.after_local_job(follow_up);
                    }
                }
                // A conflict's version or a restart git refused: its own words
                // (`failed`), never a stop at the conflicts that are still there.
                (
                    Err(message),
                    Some(
                        follow_up @ (JobFollowUp::ConflictKept { .. }
                        | JobFollowUp::ConflictsRestarted { .. }),
                    ),
                ) => {
                    self.offer_stale_lock_removal(&message);
                    let another_conflict = ctrlgit_core::ops::is_another_conflict(&message);
                    let changed_on_disk = ctrlgit_core::ops::is_conflict_changed_on_disk(&message);
                    self.set_status(message);
                    if let JobFollowUp::ConflictKept { path } = follow_up {
                        if another_conflict {
                            self.reopen_conflict(path);
                        } else if changed_on_disk {
                            self.offer_modal(
                                root.clone(),
                                PromptModal::SaveConflictOverChangedFile { path },
                            );
                        }
                    }
                }
                // Some files could not be staged: said, and those with markers left are asked
                // about as when the others were.
                (Err(message), Some(JobFollowUp::ConflictsMarked { paths, outcome, .. })) => {
                    self.offer_stale_lock_removal(&message);
                    self.set_status(message);
                    self.after_conflicts_marked(paths, outcome.get());
                }
                // HEAD moved but files were left behind: said as a failure, and the submodules
                // follow the commit checked out as after any checkout.
                (Err(message), Some(follow_up @ JobFollowUp::Checkout(_)))
                    if ctrlgit_core::ops::is_partly_done(&message) =>
                {
                    self.note_post_checkout_failure(&root, &message);
                    self.set_status(message);
                    self.after_local_job(follow_up);
                }
                (
                    Err(message),
                    Some(JobFollowUp::Commit {
                        summary,
                        description,
                        from_panel: false,
                        ..
                    }),
                ) => {
                    self.inspector_state
                        .put_back_refused((summary, description));
                    // Told where the commit was asked for, whole: the status bar shows its
                    // first words for a few seconds. A hook that refused it is named there,
                    // with *Commit without hooks*.
                    self.inspector_state.commit_hook_stop = (!hooks_off)
                        .then(|| self.hook_stop_for("Committing", &message, conflicts.as_deref()))
                        .flatten();
                    self.inspector_state.commit_error = Some(message.clone());
                    self.set_status(message)
                }
                // Done in part (the commits rewritten but the stashed changes conflicted on the
                // way back, a checkout whose post-checkout hook failed): git's words, as they
                // are, never a conflict stop or a hook's refusal.
                (Err(message), _) if ctrlgit_core::ops::is_partly_done(&message) => {
                    self.note_post_checkout_failure(&root, &message);
                    // A checkout done whose submodules' update then stopped at a lock file.
                    self.offer_stale_lock_removal(&message);
                    if super::conflicts::is_edit_stop(&message) {
                        self.show_stop_at_once();
                    }
                    self.set_status(message)
                }
                // A submodule's push failed before this one: said as it is, never this
                // repository's hook (as for the toolbar's Push).
                (Err(message), _) if ctrlgit_core::ops::is_submodule_push_failure(&message) => {
                    self.set_status(message)
                }
                // Files someone else locked (Git LFS), for every push and the force push of
                // *Integrate and Replace* (still saying their commits are re-applied): the
                // lock, not a hook. Only Git LFS says these words (its `pre-push`, `git lfs push`).
                (Err(message), _) if lfs_locked_push_message(&message).is_some() => {
                    let locks = lfs_locked_push_message(&message).unwrap_or_default();
                    let status =
                        match message.strip_prefix(super::push_refusal::INTEGRATED_NOT_PUSHED) {
                            Some(rest) => format!(
                                "{}{}', but: {locks}",
                                super::push_refusal::INTEGRATED_NOT_PUSHED,
                                rest.split('\'').next().unwrap_or_default()
                            ),
                            None => locks,
                        };
                    self.set_status(status)
                }
                (Err(message), _)
                    if !hooks_off
                        && self
                            .hook_stop_for(&label, &message, conflicts.as_deref())
                            .is_some() =>
                {
                    let stop = self
                        .hook_stop_for(&label, &message, conflicts.as_deref())
                        .expect("checked by the guard");
                    let status = self.show_hook_stop(&label, stop);
                    self.set_status(status)
                }
                // Stage, Unstage and Discard stop on no conflict: their error is said as it is,
                // even when a name in it holds "conflict" (`conflict-dir/`) while files are in
                // conflict (plan after review 2026-11-25, phase 7).
                // A Restore stops on no conflict either: refused on a file in conflict, it says so
                // (code review 2026-11-26, counter-review of the merge of phase 9).
                (Err(message), None) if label == "Restore file" || label == "Restore files" => {
                    self.offer_stale_lock_removal(&message);
                    self.set_status(message)
                }
                (Err(message), Some(JobFollowUp::Expect { .. })) => {
                    self.offer_stale_lock_removal(&message);
                    self.set_status(message)
                }
                // Lines or a hunk not staged, unstaged or discarded: the diff may be an old one, and
                // is read again to choose from.
                (Err(message), Some(follow_up @ JobFollowUp::ReloadDiff { .. })) => {
                    self.offer_stale_lock_removal(&message);
                    self.set_status(message);
                    self.after_local_job(follow_up);
                }
                (Err(message), _) => {
                    self.offer_stale_lock_removal(&message);
                    let stopped = self.conflict_stop_for(&label, &message, conflicts.as_deref());
                    if stopped.is_some() {
                        self.open_first_conflict_now(conflicts.as_deref().unwrap_or_default());
                        self.drop_refresh_in_flight();
                    }
                    let message = stopped.unwrap_or(message);
                    self.set_status(message)
                }
            }
            // One refresh once the queue drains, not one per queued click; a refresh that
            // started while the jobs ran read the repository before they finished.
            if self.repo_work.pending_in(&root) == 0 {
                // What a refresh does not look at: `rerere.enabled`, the resolutions recorded.
                self.inspector_state.rerere.repository_read();
                self.status_after_refresh = self.screen_after_read();
                self.drop_refresh_in_flight();
                // The refresh that starts now reads what every job of the queue left.
                self.expectations_due = !self.expectations.is_empty();
                self.refresh_state();
            }
            ctx.request_repaint();
        }

        while let Ok((id, root, hash, result)) = self.commit_detail_rx.try_recv() {
            if id != self.commit_detail_request_id {
                continue;
            }
            self.commit_detail_loading = None;
            let still_selected =
                self.selected_hashes.len() == 1 && self.selected_hashes.contains(&hash);
            if root != self.repo_root || !still_selected {
                self.open_first_file_on_detail = None;
                continue;
            }
            match result {
                Ok(detail) => {
                    // Sorted, and for many files laid out as trees, where it was read.
                    let detail = detail.map(|(detail, trees)| {
                        if let Some(trees) = trees {
                            self.inspector_state.take_trees(trees);
                        }
                        detail
                    });
                    self.commit_detail = detail;
                    self.multi_commit_detail = None;
                    self.prefetch_around_commit();
                    if self
                        .open_first_file_on_detail
                        .take_if(|asked| *asked == id)
                        .is_some()
                    {
                        self.open_first_commit_file();
                    }
                }
                Err(error) => {
                    self.open_first_file_on_detail = None;
                    self.set_status(format!(
                        "Could not load commit {}: {}",
                        &hash[..7.min(hash.len())],
                        error
                    ));
                }
            }
            ctx.request_repaint();
        }

        while let Ok((id, root, base, target, turned, files)) = self.multi_files_rx.try_recv() {
            if id != self.multi_files_request_id || root != self.repo_root {
                continue;
            }
            if let Some(detail) = self.multi_commit_detail.as_mut()
                && detail.base == base
                && detail.target == target
            {
                if turned {
                    std::mem::swap(&mut detail.base, &mut detail.target);
                }
                detail.loading = false;
                detail.files = files.unwrap_or_default();
                ctrlgit_core::types::sort_files_naturally(&mut detail.files);
            }
            ctx.request_repaint();
        }

        while let Ok(message) = self.compare_rx.try_recv() {
            self.receive_compare(message);
            ctx.request_repaint();
        }
        if self.active_tab == AppTab::Compare {
            self.request_compare_diffs();
            self.request_compare_previews();
        } else {
            self.release_compare_memory(ctx);
        }
        let views_open = (
            self.inspector_state.diff_content.is_some(),
            self.editor_file_content.is_some(),
        );
        if self.views_open.0 && !views_open.0 {
            crate::inspector::diff_view::release_diff_layouts(ctx);
            // Its `Weak` keeps the closed diff's text allocated.
            self.binary_diff_seen.take();
        }
        if self.views_open.1 && !views_open.1 {
            crate::inspector::blame_view::release_file_layouts(ctx);
            // The preview's documents, images and the way back go with the file view.
            self.markdown.release();
            self.preview_back.clear();
            self.editor_revision = None;
        }
        self.receive_revision_read();
        self.follow_mermaid_setting();
        // Their history shows images too, in the textures of the view that closed.
        if self.views_open != views_open && views_open == (false, false) {
            self.image_diff_state.reset_cache();
        }
        self.views_open = views_open;

        while let Ok(message) = self.history_rx.try_recv() {
            self.receive_history(message);
            ctx.request_repaint();
        }
        // It is read again when opened: closed, it neither keeps reading nor keeps its commits.
        if self.file_history.is_some() && !self.diff_history_active && !self.editor_history_active {
            self.file_history = None;
        }
        self.sync_bisect_view();

        while let Ok((id, root, path, result)) = self.diff_rx.try_recv() {
            let still_selected = self
                .inspector_state
                .selected_file
                .as_ref()
                .is_some_and(|file| file.path == path);
            if id != self.diff_request_id {
                continue;
            }
            self.diff_loading = false;
            if root != self.repo_root || !still_selected {
                continue;
            }
            let close_if_empty = self.diff_close_if_empty.take() == Some(id);
            match result {
                Ok(diff) if close_if_empty && diff.text.trim().is_empty() => {
                    self.diff_error = None;
                    self.diff_too_large = None;
                    self.inspector_state.selected_file = None;
                    self.inspector_state.diff_content = None;
                }
                Ok(shown) => {
                    self.diff_error = None;
                    self.diff_too_large = None;
                    self.diff_encoding = shown.read_in;
                    self.diff_has_invalid_utf8 = shown.not_utf8;
                    self.diff_bytes = shown.bytes;
                    self.diff_lines_off = shown.lines_off;
                    let diff = shown.text;
                    let diff: std::sync::Arc<str> = if self.config.diff_ignore_trim_whitespace
                        && self.inspector_state.conflict_editor.is_none()
                    {
                        let (shown, map) = ctrlgit_core::text_diff::hide_trim_whitespace_changes_of(
                            &diff,
                            self.diff_bytes.as_deref(),
                        );
                        let shown: std::sync::Arc<str> = shown.into();
                        self.diff_whitespace_hidden = Some((shown.clone(), diff.into(), map));
                        shown
                    } else {
                        self.diff_whitespace_hidden = None;
                        diff.into()
                    };
                    // Another text (the file changed on disk): the selection and the lines
                    // picked were places in the old one.
                    if self
                        .inspector_state
                        .diff_content
                        .as_deref()
                        .is_some_and(|old| old != &*diff)
                    {
                        self.inspector_state.diff_selection.clear_selection();
                    }
                    self.inspector_state.diff_content = Some(diff);
                }
                Err(DiffFailure::TooLarge(size)) => {
                    self.inspector_state.diff_content = Some("".into());
                    self.inspector_state.diff_selection.clear_selection();
                    self.diff_error = None;
                    self.diff_too_large = Some((path.clone(), size));
                }
                Err(DiffFailure::Git(error)) => {
                    self.inspector_state.diff_content = Some("".into());
                    self.set_status(format!("Could not load the diff of {}: {}", path, error));
                    self.diff_too_large = None;
                    self.diff_error = Some((path.clone(), error));
                }
            }
            ctx.request_repaint();
        }

        while let Ok((root, res)) = self.lfs_locks_rx.try_recv() {
            if root != self.repo_root {
                continue;
            }
            match res {
                Ok(locks) => {
                    self.set_status(format!("{} Git LFS lock(s)", locks.len()));
                    self.offer_modal(root.clone(), PromptModal::LfsLocks { locks });
                }
                Err(e) => self.set_status(format!("Could not read Git LFS locks: {e}")),
            }
        }

        self.apply_read_answers();
        for failure in crate::external::take_failures() {
            self.set_status(failure);
        }
        while let Ok((root, asked, found)) = self.reword_impact_rx.try_recv() {
            if root != self.repo_root {
                continue;
            }
            // The dialog on screen, or one waiting behind another (`offer_modal`).
            for modal in self
                .prompt_modal
                .iter_mut()
                .chain(self.pending_modal.iter_mut().map(|(_, _, modal)| modal))
            {
                if let PromptModal::RewordCommit { hash, impact, .. } = modal
                    && *hash == asked
                    && *impact == RewordScope::Reading
                {
                    *impact = RewordScope::Older(found);
                }
            }
        }

        while let Ok((root, name, res)) = self.tag_detail_rx.try_recv() {
            if root != self.repo_root {
                continue;
            }
            match res {
                Ok(detail) => {
                    self.set_status(format!("Read tag '{name}'"));
                    self.offer_modal(root.clone(), PromptModal::TagDetail(detail));
                }
                Err(e) => self.set_status(format!("Failed to read tag details: {e}")),
            }
        }

        self.ci_status_logic(ctx);

        while let Ok((root, asked, res)) = self.signature_rx.try_recv() {
            self.signature_in_flight = false;
            if root != self.repo_root || self.graph_state.signatures_root != root {
                continue;
            }
            // A failed check is remembered as unsigned, so it is not asked again every frame.
            let found: HashMap<String, ctrlgit_core::types::SignatureStatus> =
                res.unwrap_or_default().into_iter().collect();
            for hash in asked {
                let status = found.get(&hash).copied().unwrap_or_default();
                self.graph_state.signatures.insert(hash, status);
            }
            ctx.request_repaint();
        }
        if !self.signature_in_flight
            && !self.graph_state.signatures_wanted.is_empty()
            && !self.repo_root.is_empty()
        {
            let mut asked = std::mem::take(&mut self.graph_state.signatures_wanted);
            // Drawn before the last answer arrived: some may be known by now.
            asked.retain(|hash| !self.graph_state.signatures.contains_key(hash));
            asked.sort();
            asked.dedup();
            asked.truncate(128);
            let root = self.repo_root.clone();
            let tx = self.signature_tx.clone();
            let repaint = self.repaint.clone();
            self.signature_in_flight = !asked.is_empty()
                && std::thread::Builder::new()
                    .name("ctrlgit-signatures".into())
                    .spawn(move || {
                        let res = ctrlgit_core::ops::signature_statuses(&root, &asked)
                            .map_err(|e| e.to_string());
                        let _ = tx.send((root, asked, res));
                        repaint.request_repaint();
                    })
                    .is_ok();
        }

        while let Ok((epoch, root, provider, res)) = self.pull_requests_rx.try_recv() {
            #[cfg(test)]
            crate::test_trace::note(
                "pull requests",
                format!(
                    "answer of epoch {epoch} {} (epoch now {}): {}",
                    if epoch != self.pull_requests_epoch || root != self.repo_root {
                        "dropped"
                    } else {
                        "taken"
                    },
                    self.pull_requests_epoch,
                    match &res {
                        Ok(prs) => format!("{} pull requests", prs.len()),
                        Err(error) => format!("error {error}"),
                    },
                ),
            );
            // Started before the pull requests were turned off or the repository was left.
            if epoch != self.pull_requests_epoch || root != self.repo_root {
                continue;
            }
            self.sidebar_state.pull_requests_loading = false;
            self.sidebar_state.pull_requests_loaded = true;
            self.sidebar_state.forge_provider = provider;
            match res {
                Ok(prs) => {
                    self.sidebar_state.pull_requests = prs.clone();
                    self.sidebar_state.pull_requests_error = None;
                    if let Some(PromptModal::PullRequests {
                        prs: modal_prs,
                        provider: modal_prov,
                        ..
                    }) = &mut self.prompt_modal
                    {
                        *modal_prs = prs;
                        *modal_prov = provider;
                    }
                }
                Err(e) => {
                    self.sidebar_state.pull_requests_error = Some(e);
                }
            }
            ctx.request_repaint();
        }

        // What was read waits for the button to be up: it would move the rows and the menu entries under a
        // press, and the release would be on another one.
        let waits = self.press.is_on(ctx) && !self.refresh_rx.is_empty();
        if waits {
            self.press.held = true;
            ctx.request_repaint_after(WHILE_PRESSED);
        } else if self.press.held {
            ctx.request_repaint();
            // Not while the Performance Report measures: it waits for its own reads.
            if self.refresh_rx.is_empty() && !self.is_refreshing && self.perf_report.is_none() {
                // And what changed meanwhile, which nothing read: the one that waited stood in its way.
                self.press.held = false;
                self.refresh_incremental();
            }
        }
        while !waits && let Ok((epoch, root, result, announce, ahead)) = self.refresh_rx.try_recv()
        {
            if epoch != self.refresh_epoch || root != self.repo_root {
                continue;
            }
            // The files on disk may have changed: found again when next drawn.
            self.compare_edit_error = None;
            self.follow_files_changed_on_disk();
            self.is_refreshing = false;
            self.last_read_failed = result.is_none();
            let quiet = self.refresh_quiet_epoch.take() == Some(epoch);
            let maybe_state = match result {
                Some((RefreshOutcome::Full(state), _))
                    if crate::branch_menu::solo_scope_refs(&state)
                        .and_then(|refs| refs.first())
                        != self
                            .solo_ref
                            .as_ref()
                            .filter(|_| self.graph_place.from.is_none())
                        || crate::branch_menu::shown_from(&state)
                            != self.graph_place.from.as_deref() =>
                {
                    // Started before solo mode, or the graph from a commit, was entered or left:
                    // load what is asked now.
                    self.pending_full_refresh = true;
                    continue;
                }
                Some((RefreshOutcome::Full(state), _)) if !self.reads_what_is_asked(&state) => {
                    // The commits of another question, or of a filter left since.
                    self.pending_full_refresh = true;
                    continue;
                }
                Some((RefreshOutcome::Full(state), _))
                    if state.has_more
                        && self.refresh_limit < self.commit_limit
                        && state.rows.len() < self.commit_limit
                        && !super::found::shows_the_found(&state)
                        && !self.keeps_the_graph(&state, &ahead) =>
                {
                    // More rows are asked for since it started: a page that came meanwhile, whose
                    // rows it would take away.
                    self.pending_full_refresh = true;
                    continue;
                }
                Some((RefreshOutcome::Full(state), _))
                    if ahead.same_rows && !self.keeps_the_graph(&state, &ahead) =>
                {
                    // Nothing was made of rows the graph had then and has no more.
                    self.pending_full_refresh = true;
                    continue;
                }
                Some((RefreshOutcome::Full(state), _))
                    if self.reads_again_for_the_view(&state, &ahead) =>
                {
                    crate::worker::free_on_thread((state, ahead));
                    self.start_refresh(announce && !quiet, true);
                    continue;
                }
                Some((RefreshOutcome::Full(mut state), cursor)) => {
                    self.refresh_cursor = Some(cursor);
                    // With the funnel on it reads no commit: the graph's are, once it is closed.
                    if !super::found::shows_the_found(&state) {
                        self.reads_from_nothing.read();
                        if state.unread(RepoPart::History).is_none() {
                            self.graph_funnel.rows_of_before = false;
                        }
                        if ahead.reached_the_view {
                            self.commit_limit = self.commit_limit.max(state.rows.len());
                        }
                    }
                    let keeps_the_graph = self.keeps_the_graph(&state, &ahead);
                    let shown = self.repo_state.as_mut();
                    let shown = shown.filter(|shown| shown.rows.same_history(&state.rows));
                    let same_history = shown.is_some();
                    let same_names = (shown.as_ref())
                        .is_some_and(|shown| shown.mailmap.stamp() == state.mailmap.stamp());
                    if let Some(shown) = shown {
                        // With the pages that came since, and the one on its way: it goes on from the
                        // same commit.
                        state.rows = shown.rows.clone();
                        state.has_more = shown.has_more;
                        state.history = shown.history.take();
                    }
                    #[cfg(test)]
                    if self.spoil_a_full_read(&mut state) {
                        self.refresh_cursor = None;
                    }
                    // What the graph had before a search is what is shown of a history that can't
                    // be read.
                    let put_back = state.unread(RepoPart::History).is_some()
                        && !super::found::shows_the_found(&state)
                        && self.put_the_graph_back();
                    let same_rows = self.keep_what_is_shown(&mut state) && !put_back;
                    // With the funnel on the commits shown stay, and follow the history apart.
                    let same_rows = same_rows
                        || keeps_the_graph
                        || (super::found::shows_the_found(&state) && self.repo_state.is_some());
                    // The list of changes shown is the disk as this read found it.
                    if state.unread(RepoPart::Changes).is_none() {
                        self.working_read_at = Some(self.refresh_started_at);
                    }
                    // Kept from what is shown, with the layout and the answers found over them.
                    if keeps_the_graph {
                        self.graph_state.names_read_again();
                    }
                    if !same_rows {
                        if !same_history {
                            self.hold_the_view(&state, ahead.layout.as_ref());
                        }
                        // New rows can match the old ones in count, first commit and HEAD while
                        // holding other commits, which the graph's own cache keys would miss.
                        // Laid out with these rows on the refresh's thread: taken when they are
                        // drawn, instead of laying them out again on this one.
                        #[cfg(test)]
                        let told = !crate::graph_faults::keeps_the_old_lines();
                        #[cfg(not(test))]
                        let told = true;
                        if told {
                            self.graph_state.invalidate_cache();
                            self.graph_state.layout_ahead = ahead.layout;
                        }
                        // The rows are others, or found by other names: the page on its way to the same
                        // ones is still theirs.
                        if !same_history || !same_names {
                            self.graph_rows_epoch = self.graph_rows_epoch.wrapping_add(1);
                        }
                        // Found over these rows on the refresh's thread: the details panel's answer
                        // for the commit it showed, if it still shows it.
                        if let Some((hash, head, answer)) = ahead.on_head {
                            self.inspector_state.cached_on_head =
                                Some((hash, head, self.graph_rows_epoch, answer));
                            self.inspector_state.on_head_rows = state.rows.len();
                        }
                        // And the graph search's hits among them, for the query it searched.
                        self.graph_search_ahead = ahead
                            .search
                            .map(|(query, hits)| (query, self.graph_rows_epoch, hits));
                    }
                    Some(*state)
                }
                Some((RefreshOutcome::Working(snapshot), cursor)) => {
                    let saved = self.follow_from.saved;
                    self.note_working_read(snapshot.operation.as_deref());
                    if let Some(mut repo) = self.repo_state.take() {
                        let was_rebasing = repo.operation.as_deref() == Some("rebase");
                        repo.apply_working(snapshot);
                        if was_rebasing {
                            self.note_rebase_end(None, &repo);
                        }
                        // An operation aborted in a terminal moves no ref: only this read says
                        // it is over, and what stopped it goes with it.
                        self.settle_hook_notes(&repo);
                        self.forget_resolved_stash_apply(&repo);
                        self.refresh_cursor = Some(cursor);
                        if repo.unread(RepoPart::Changes).is_none() {
                            self.working_read_at = Some(self.refresh_started_at);
                        }
                        self.inspector_state.rerere.repository_read();
                        let selected_diff_error = self.refresh_selected_working_diff(&repo);
                        // The file the editor could not open may be there now.
                        self.editor_open_error = None;
                        self.repo_state = Some(natural_order(repo));
                        self.select_head_once_saved(saved);
                        self.maybe_auto_open_conflict_view();
                        self.settle_expectations();
                        self.settle_half_done();
                        self.settle_put_back();
                        if let Some(said) = self.status_after_refresh.take() {
                            self.say_after_read(said, |status| status);
                        } else if let Some(error) = selected_diff_error {
                            self.set_status(error);
                        }
                    } else {
                        self.pending_full_refresh = true;
                    }
                    ctx.request_repaint();
                    continue;
                }
                Some((RefreshOutcome::NotTrusted(commands), _)) => {
                    self.ask_about_a_submodule_that_came(commands);
                    ctx.request_repaint();
                    continue;
                }
                Some((RefreshOutcome::Unchanged, cursor)) => {
                    self.refresh_cursor = Some(cursor);
                    let shown = self.repo_state.as_ref();
                    // Nothing changed since the list shown was read: it is the disk as found now.
                    if shown.is_some_and(|repo| repo.unread(RepoPart::Changes).is_none()) {
                        self.working_read_at = Some(self.refresh_started_at);
                    }
                    let operation = shown.and_then(|repo| repo.operation.clone());
                    self.select_head_once_saved(self.follow_from.saved);
                    self.note_working_read(operation.as_deref());
                    // The state shown is this read's: what hooks left is settled against it
                    // (a return to a repository shown from the cache).
                    if let Some(repo) = self.repo_state.take() {
                        self.settle_hook_notes(&repo);
                        self.repo_state = Some(repo);
                    }
                    // Nothing changed since the last read: what the jobs expected is checked
                    // against the state shown.
                    self.settle_expectations();
                    self.settle_half_done();
                    self.settle_put_back();
                    if let Some(said) = self.status_after_refresh.take() {
                        self.say_after_read(said, |status| status);
                    }
                    continue;
                }
                None => {
                    self.refresh_cursor = None;
                    None
                }
            };
            if let Some(new_state) = maybe_state {
                #[cfg(test)]
                crate::test_trace::note(
                    "graph",
                    format!(
                        "full read applied: {} rows, more {}, commit limit {}",
                        new_state.rows.len(),
                        new_state.has_more,
                        self.commit_limit
                    ),
                );
                // The file the editor could not open may be there now.
                self.editor_open_error = None;
                // What stopped an operation is gone with it: read here, once git says so, not
                // from the state drawn before this read (an operation a hook stopped as it
                // started is not in that one yet).
                self.settle_hook_notes(&new_state);
                let before = self.repo_state.take();
                self.note_rebase_end(before.as_ref(), &new_state);
                self.note_left_autostash(before.as_ref(), &new_state);
                self.repo_state = before;
                let mut new_state = new_state;
                if self.the_commit_shown_from_is_gone(&new_state) {
                    self.refresh_state_with_status(false);
                }
                let solo = self.solo_ref.clone();
                if let Some(solo) = solo.filter(|_| self.graph_place.from.is_none()) {
                    if !crate::branch_menu::branch_ref_exists(&new_state, &solo)
                        && !new_state.may_be_unread(&solo)
                    {
                        let name = crate::branch_menu::solo_ref_name(&solo).to_string();
                        self.keep_the_rows_shown(&mut new_state);
                        let replaced = self.repo_state.replace(natural_order(new_state));
                        crate::worker::free_on_thread(replaced);
                        self.status_after_refresh = Some(self.after_read(format!(
                            "'{name}' no longer exists; showing every branch"
                        )));
                        self.set_solo(None);
                        ctx.request_repaint();
                        continue;
                    }
                    // The upstream may have been set or removed since the scope was chosen.
                    let wanted = crate::branch_menu::solo_refs(&new_state, &solo);
                    if crate::branch_menu::solo_scope_refs(&new_state) != Some(wanted.as_slice()) {
                        self.pending_full_refresh = true;
                    }
                }
                self.inspector_state.rerere.repository_read();
                self.follow_vanished_selection(&new_state);
                self.forget_resolved_stash_apply(&new_state);
                self.forget_vanished_mutes(&new_state);
                let selected_diff_error = self.refresh_selected_working_diff(&new_state);
                let detected_forge =
                    ctrlgit_core::detect_forge_from_remotes(&new_state.remote_details);
                let prev_forge = self.sidebar_state.forge_provider;
                self.sidebar_state.forge_provider = detected_forge;
                let url_note = self
                    .repo_state
                    .as_ref()
                    .and_then(|before| submodules::url_change_note(before, &new_state));
                self.keep_the_rows_shown(&mut new_state);
                let replaced = self.repo_state.replace(natural_order(new_state));
                self.keep_or_free_replaced(replaced);
                self.settle_restored_selection();
                self.redo_selection_details();
                // The remotes just read and the settings in memory: what the pull requests
                // miss without an account.
                self.sidebar_state.pull_requests_account_note = self.pull_requests_account_note();
                if detected_forge == ctrlgit_core::ForgeProvider::None {
                    self.sidebar_state.pull_requests.clear();
                    self.sidebar_state.pull_requests_loaded = false;
                } else if prev_forge != detected_forge
                    || (!self.sidebar_state.pull_requests_loaded
                        && !self.sidebar_state.pull_requests_loading
                        && self.sidebar_state.pull_requests_error.is_none())
                {
                    self.auto_load_pull_requests();
                }
                self.maybe_auto_open_conflict_view();
                self.settle_expectations();
                self.settle_half_done();
                self.settle_put_back();
                if let Some(said) = self.status_after_refresh.take() {
                    self.say_after_read(said, |status| match url_note {
                        Some(note) => format!("{}. {note}", status.trim_end_matches('.')),
                        None => status,
                    });
                } else if let Some(error) = selected_diff_error {
                    self.set_status(match url_note {
                        Some(note) => format!("{}. {note}", error.trim_end_matches('.')),
                        None => error,
                    });
                } else if let Some(note) = url_note {
                    self.set_status(note);
                } else if announce && !quiet {
                    match self.read_but() {
                        Some(unread) => self.set_status(unread),
                        None => self.set_status_named("Repository refreshed"),
                    }
                }
                self.settle_the_found();
            } else {
                // Nothing read to check against.
                self.expectations.clear();
                self.expectations_due = false;
                self.half_done = None;
                self.half_done_due = false;
                if let Some(said) = self.status_after_refresh.take() {
                    self.say_after_read(said, |status| {
                        format!("{status} (repository refresh failed)")
                    });
                } else {
                    self.set_status(
                        ahead
                            .refused
                            .unwrap_or_else(|| "Failed to refresh repository".to_string()),
                    );
                }
            }
            ctx.request_repaint();
        }

        while let Ok((root, label, result, conflicts)) = self.git_action_rx.try_recv() {
            self.git_actions.remove(&root);
            self.stay_open_unless_done(&root, &label, result.is_err());
            let asks = self.ask_about_commands(&root);
            // Forgotten however it ended (cancelled, in a repository no longer shown).
            let hooks_off = self.ran_without_hooks(&root, &label);
            // A hooked action of the repository that ended replaces the note of an earlier
            // one, shown or kept for the return: a hook that stopped this one puts up its own,
            // with this action to retry.
            if hooks::hooked_operation_of(&label).is_some() {
                self.forget_hook_notice(&root);
            }
            self.writes_ended(
                &root,
                result.as_ref().err().map(String::as_str),
                &format!("{} cancelled", said_as(&label)),
                None,
            );
            if let Err(error) = &result
                && ctrlgit_core::git::exec::is_cancelled(error)
            {
                let name = repo_display_name(&root);
                let said = |cancelled: String| with_what_it_wrote(cancelled, error);
                if root == self.repo_root {
                    self.set_status(said(format!("{} cancelled", said_as(&label))));
                } else {
                    self.say_from_elsewhere(said(format!(
                        "{} cancelled in {name}",
                        said_as(&label)
                    )));
                }
                if root == self.repo_root {
                    // *Publish and Create* stopped while pushing: the window goes back to its
                    // form, or it would wait for the push for ever.
                    if label == create_pull_request::PUBLISH_FOR_PULL_REQUEST {
                        self.create_pr_published(&result);
                    }
                    self.refresh_after_git_action();
                } else {
                    self.repo_cache.retain(|cached| cached.root != root);
                }
                ctx.request_repaint();
                continue;
            }
            // Started in a repository no longer shown: say how it went, naming it, and leave
            // this one alone (no force-push prompt, no conflict hint for the wrong repository).
            if root != self.repo_root {
                let name = repo_display_name(&root);
                // A hook that stopped it is said on the return, with the way on.
                if let Err(error) = &result
                    && !hooks_off
                {
                    self.keep_hook_stop_unread(&root, &label, error, conflicts.as_deref());
                }
                match result {
                    Ok(more) => self.say_from_elsewhere(with_more(
                        format!("{} completed in {name}", said_as(&label)),
                        more,
                    )),
                    Err(error)
                        if let Some(stop) = self.conflict_stop_elsewhere(
                            &root,
                            &label,
                            &error,
                            conflicts.as_deref(),
                        ) =>
                    {
                        self.say_from_elsewhere(stop)
                    }
                    Err(error) => self.say_from_elsewhere(format!(
                        "{} failed in {name}: {}",
                        said_as(&label),
                        super::push_refusal::readable(super::submodule_push::readable(&error))
                    )),
                }
                self.repo_cache.retain(|cached| cached.root != root);
                ctx.request_repaint();
                continue;
            }
            // *Publish and Create*: the window goes on with the request, or says why not.
            if label == create_pull_request::PUBLISH_FOR_PULL_REQUEST {
                self.create_pr_published(&result);
            }
            // What a stash brought back is a working-tree change: show the changes, not the
            // stash details still selected (its untracked files would otherwise seem missing).
            // Conflicts make git fail, and they are working-tree changes to resolve too. The
            // graph stays where it is (docs/reviews/PIANO_UI_2026-11-17.md, point 16).
            if matches!(label.as_str(), "Apply stash" | "Pop stash")
                && (result.is_ok() || conflicts.as_ref().is_some_and(|paths| !paths.is_empty()))
            {
                // With picks of the merge tool not saved it stays: the stash's own message follows.
                let _ = self.show_working_changes();
                self.graph_state.scroll_to_hash = None;
            }
            // A repository hook that stopped it is said where the user looks, with the way on.
            let mut hook_stop = result
                .as_ref()
                .err()
                .filter(|_| !hooks_off)
                .and_then(|error| self.hook_stop_for(&label, error, conflicts.as_deref()));
            // Discard any repository snapshot started while the Git action was
            // in progress, then start a fresh one from the completed state.
            let status = match result {
                Err(error) if asks => Some(error),
                Ok(more) => {
                    if label.starts_with("Pull") || label.starts_with("Fetch") {
                        self.lfs_auto_prune();
                    }
                    if label == "Fetch full history" {
                        // No longer shallow: its command and banner go.
                        self.after_repo_layout_changed();
                    }
                    let said = self
                        .picked_said(&root)
                        .filter(|_| label == super::conflicts::PICK_CONTINUE)
                        .unwrap_or_else(|| format!("{} completed", said_as(&label)));
                    self.select_picked_commits(&root);
                    Some(with_more(said, more))
                }
                // Submodule commits no remote has: nothing was pushed, the question says why.
                // The pull request window says it itself, and is on top.
                Err(error) if super::submodule_push::is_question(&error) => {
                    if label != create_pull_request::PUBLISH_FOR_PULL_REQUEST {
                        self.ask_about_unpushed_submodules(&error);
                    }
                    Some(super::submodule_push::readable(&error).to_string())
                }
                // A submodule's push failed before this one: said as it is, never this
                // repository's rejection, upstream name or LFS locks.
                Err(error) if ctrlgit_core::ops::is_submodule_push_failure(&error) => Some(error),
                // Done in part (a stash saved, files left behind): its message says both.
                Err(error) if ctrlgit_core::ops::is_partly_done(&error) => {
                    self.note_post_checkout_failure(&root, &error);
                    Some(error)
                }
                Err(error) if label == "Push" && lfs_locked_push_message(&error).is_some() => {
                    lfs_locked_push_message(&error)
                }
                Err(error) if label == "Push" && is_push_rejection(&error) => {
                    // Explained on the push's thread (`push_refusal`): a branch rewritten here,
                    // or whose missing commits are all the user's, is offered to replace the
                    // remote one; someone else's commits are offered to pull first.
                    let sent = ctrlgit_core::ops::sent_beside_a_refused_branch(
                        super::push_refusal::readable(&error),
                    );
                    let refusal = super::push_refusal::take(&error);
                    let replace = refusal.as_ref().is_some_and(|r| {
                        matches!(
                            r.kind(),
                            ctrlgit_core::ops::RefusalKind::Rewritten
                                | ctrlgit_core::ops::RefusalKind::OwnUnverified
                        )
                    });
                    match refusal {
                        Some(refusal) if replace => {
                            self.offer_modal(root.clone(), PromptModal::ReplaceRemote {
                                root: self.repo_root.clone(),
                                refusal,
                                pull: self.configured_pull(),
                                sent,
                            });
                        }
                        refusal => {
                            let branch = refusal
                                .as_ref()
                                .map(|r| r.branch.clone())
                                .or_else(|| self.repo_state.as_ref().and_then(|r| r.branch.clone()))
                                .unwrap_or_else(|| "HEAD".to_string());
                            self.offer_modal(root.clone(), PromptModal::PushRejected {
                                branch,
                                pull: self.configured_pull(),
                                sent,
                                refusal: refusal.filter(|r| {
                                    r.kind() != ctrlgit_core::ops::RefusalKind::Unknown
                                }),
                            });
                        }
                    }
                    None
                }
                Err(error) if label == "Push" && is_upstream_name_mismatch(&error) => {
                    self.open_push_to(true);
                    None
                }
                Err(_error)
                    if matches!(
                        label.as_str(),
                        "Continue rebase" | "Continue drop" | super::conflicts::PICK_CONTINUE
                    ) && conflicts.as_ref().is_some_and(|paths| !paths.is_empty()) =>
                {
                    self.open_first_conflict_now(conflicts.as_deref().unwrap_or_default());
                    let what = match label.as_str() {
                        "Continue drop" => "Drop",
                        super::conflicts::PICK_CONTINUE => "Cherry-pick",
                        _ => "Rebase",
                    };
                    Some(format!(
                        "{what} paused at conflicts in the next commit; resolve them and continue"
                    ))
                }
                Err(error) if self.offer_stale_lock_removal(&error) => {
                    Some(format!("{} failed: a Git lock file is in the way", said_as(&label)))
                }
                Err(error) if label.starts_with("Continue") && error.contains("is now empty") => Some(
                    "Nothing is left to commit once the conflicts were resolved: skip this commit, or abort"
                        .to_string(),
                ),
                Err(_) if hook_stop.is_some() => {
                    let stop = hook_stop.take().expect("checked by the guard");
                    Some(self.show_hook_stop(&label, stop))
                }
                // A retry refused before it ran: CtrlGit's own sentence, as it is.
                Err(error) if hooks::is_retry_refusal(&error) => Some(error),
                Err(error) => {
                    let stopped = self.conflict_stop_for(&label, &error, conflicts.as_deref());
                    if stopped.is_some() {
                        self.open_first_conflict_now(conflicts.as_deref().unwrap_or_default());
                    }
                    Some(stopped.unwrap_or_else(|| format!("{} failed: {}", said_as(&label), error)))
                }
            };
            self.inspector_state.rerere.repository_read();
            self.status_after_refresh = status.map(|message| self.after_read(message));
            self.refresh_after_git_action();
            ctx.request_repaint();
        }

        // The system's folder dialog is not modal: a folder picked while a dialog of CtrlGit is
        // open waits for it to close, as that dialog answers for the repository shown (review
        // 2026-11-26, A3); the last one picked wins.
        if self.picked_folder_waiting.is_some()
            && !self.something_on_top(ctx)
            && let Some(path) = self.picked_folder_waiting.take()
        {
            self.open_picked_folder(&path);
        }
        while let Ok(path) = self.folder_pick_rx.try_recv() {
            if path.is_dir() && self.something_on_top(ctx) {
                self.set_status_named(format!(
                    "{} opens once the dialog is closed",
                    path.display()
                ));
                self.picked_folder_waiting = Some(path);
            } else if path.is_dir() {
                self.picked_folder_waiting = None;
                self.open_picked_folder(&path);
            } else if path.is_file() {
                if let Ok(rel) = path.strip_prefix(&self.repo_root) {
                    self.open_editor_file(rel.to_string_lossy().to_string());
                } else {
                    self.open_editor_file(path.to_string_lossy().to_string());
                }
            }
            ctx.request_repaint();
        }

        // A picker answers who opened it, and only them: a dialog by its repository and
        // number, on screen or set aside under another one (*Quit CtrlGit?*), never another
        // dialog of the same kind shown since (review 2026-11-26, R13).
        while let Ok(path) = self.clone_dest_pick_rx.try_recv() {
            match self.folder_pick_asker.take() {
                Some(PickAsker::Dialog { root, instance }) => {
                    match self.dialog_numbered(&root, instance) {
                        Some(PromptModal::AddWorktree(form)) => {
                            if path.is_dir() {
                                form.picked_folder(&path);
                            }
                        }
                        _ => self.pick_not_used(&path),
                    }
                }
                Some(PickAsker::DefaultCloneFolder) => {
                    if path.is_dir() {
                        let chosen = path.to_string_lossy().to_string();
                        self.settings_state.clone_folder_input = chosen.clone();
                        self.config.clone_default_folder = chosen;
                        self.save_settings();
                    }
                }
                Some(PickAsker::CloneWindow) => self.clone_repo_modal.set_destination_dir(path),
                None => self.pick_not_used(&path),
            }
            ctx.request_repaint();
        }

        while let Ok((res, target_path)) = self.clone_res_rx.try_recv() {
            match res {
                Ok(_) => {
                    self.clone_repo_modal.finish_success();
                    // Compared with the repository opened, whose path is the real one: a folder
                    // reached through a symlink or a junction is the same folder.
                    if let Some(path) = self.large_repo.sparse_after_clone.take() {
                        let real = ctrlgit_core::git::discover::canonical_path(
                            std::path::Path::new(&path),
                        )
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or(path);
                        self.large_repo.sparse_after_clone = Some(real);
                    }
                    self.set_status(format!("Cloned into {target_path}"));
                    self.open_repository(target_path);
                }
                // Followed by the files left in the folder, when it had others than the clone's.
                Err(err) if err.starts_with(ctrlgit_core::CLONE_CANCELLED) => {
                    self.large_repo.sparse_after_clone = None;
                    self.clone_repo_modal.finish_error(None);
                    self.set_status(err.trim_start_matches("Error: ").to_string());
                }
                Err(err) => {
                    self.large_repo.sparse_after_clone = None;
                    self.clone_repo_modal.finish_error(Some(err.clone()));
                    self.set_status(format!("Clone failed: {}", err));
                }
            }
            ctx.request_repaint();
        }

        while let Ok(path) = self.patch_file_pick_rx.try_recv() {
            let path_str = path.to_string_lossy().to_string();
            let asking = match self.file_pick_asker.take() {
                Some((root, instance)) => self.dialog_numbered(&root, instance),
                None => None,
            };
            match asking {
                Some(PromptModal::ExportPatch { output_path, .. }) => {
                    *output_path = path_str;
                }
                Some(PromptModal::ApplyPatch {
                    patch_path,
                    check_result,
                    checking,
                    ..
                }) => {
                    *patch_path = path_str;
                    *check_result = None;
                    *checking = false;
                }
                Some(PromptModal::ExportArchive { output_path, .. }) => {
                    *output_path = path_str;
                }
                _ => self.pick_not_used(&path),
            }
            ctx.request_repaint();
        }

        while let Ok(path) = self.export_settings_pick_rx.try_recv() {
            if let Err(err) = self
                .settings_state
                .export_settings_to_path(&self.config, &path)
            {
                self.set_status_named(err);
            } else {
                self.set_status_named(format!("Exported settings to {}", path.display()));
            }
            ctx.request_repaint();
        }

        while let Ok(path) = self.git_executable_pick_rx.try_recv() {
            let chosen = path.to_string_lossy().to_string();
            self.settings_state.git_executable_input = chosen.clone();
            self.config.git_use_custom_executable = true;
            self.config.git_executable_path = chosen;
            self.save_settings();
            ctx.request_repaint();
        }

        while let Ok(result) = self.credentials_forgotten_rx.try_recv() {
            let message = match result {
                Ok(()) => "Forgot the saved credentials: the next command asks again".to_string(),
                Err(e) => format!("Could not forget the saved credentials: {e}"),
            };
            self.settings_state.feedback_message = Some((message.clone(), Instant::now()));
            self.set_status_named(message);
            ctx.request_repaint();
        }

        while let Ok(path) = self.import_settings_pick_rx.try_recv() {
            // Asked in the Settings footer first (`settings.import`).
            match self.settings_state.ask_to_import(&self.config, &path) {
                Ok(()) => self.active_tab = AppTab::Settings,
                Err(err) => self.set_status_named(err),
            }
            ctx.request_repaint();
        }
        if let Some(imported) = self.settings_state.import_confirmed(ctx, &mut self.config) {
            match imported {
                Ok(said) => {
                    self.applied_theme = Some(resolve_config_theme(&self.config));
                    self.applied_zoom = normalize_zoom_factor(self.config.ui_zoom_factor);
                    self.sidebar_state = SidebarState::with_saved_sections(&self.config);
                    self.set_status_named(said);
                }
                Err(err) => self.set_status_named(err),
            }
            ctx.request_repaint();
        }

        // The system dialogs run in another process: look for their answer until they close.
        if crate::dialog::picker_open() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        self.apply_more_commits(ctx);
        self.take_the_found(ctx);

        if self.pending_full_refresh && !self.is_refreshing {
            self.refresh_state_with_status(false);
        }

        if !self.git_actions.is_empty()
            || self.is_refreshing
            || self.more_commits_epoch.is_some()
            || self.auto_fetch_running.is_some()
            || self.diff_loading
            || self.local_jobs_pending > 0
            || self.commit_detail_loading.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

/// A job's label as its status line says it: the cherry-pick replayed as a rebase has a label of
/// its own, apart from `git cherry-pick --continue`'s, that reads as the user's action.
fn said_as(label: &str) -> &str {
    if label == super::conflicts::PICK_CONTINUE {
        "Continue cherry-pick"
    } else {
        label
    }
}
