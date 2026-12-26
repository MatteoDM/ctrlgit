//! The Graph tab: the inspector on the right and, in the middle, the graph, or what takes its
//! place (a diff, a file, the merge tool, the rebase editor, the bisect view).

use super::*;

impl CtrlGitApp {
    /// The Graph tab, below the bars: the inspector first, so the central view gets what is left.
    pub(super) fn render_graph_tab(&mut self, ui: &mut egui::Ui) {
        // Right Inspector Panel
        self.render_inspector_panel(ui);

        // Central View: Rebase Editor, Center-Stage Diff Viewer OR Graph Canvas
        self.render_graph_center(ui);

        // Whether the commit shown is on HEAD's branch, when the rows did not tell: asked again
        // over a page appended this frame, of the graph that has just extended its map of the
        // rows, where HEAD's history goes on over the page (the panel, drawn first, kept the
        // answer unknown).
        if let Some(repo) = &self.repo_state
            && self.inspector_state.catch_up_on_head(
                self.graph_rows_epoch,
                repo.rows.len(),
                |a, d| self.graph_state.is_ancestor(repo, a, d),
            )
        {
            ui.ctx().request_repaint();
        }

        if let Some(hash) = self.blame_jump_commit.take()
            && !self.merge_picks_stay()
        {
            self.leave_file_view();
            self.editor_blame = file_reads::BlameView::default();
            self.editor_blame_active = false;
            self.inspector_state.selected_file = None;
            self.inspector_state.diff_content = None;
            self.diff_blame_active = false;
            self.diff_blame = file_reads::BlameView::default();
            self.select_commit(hash);
            self.active_tab = AppTab::Graph;
        }
    }

    /// Where the job of an interactive cherry-pick in `root`, started or going on after a stop,
    /// leaves the commits it made: they take the place of the commits selected now. One that
    /// stopped leaves nothing, and the next one's takes its place here.
    pub(super) fn expect_picked_commits(&mut self, root: &str) -> super::PickedCommits {
        let made = super::PickedCommits::default();
        self.picked_commits.insert(
            root.to_string(),
            super::Picking {
                made: made.clone(),
                selected: self.selected_hashes.clone(),
            },
        );
        made
    }

    /// What the cherry-pick of `root` that just ended made, in words
    /// (*Cherry-picked 2 commits onto main.*); read before [`Self::select_picked_commits`].
    pub(super) fn picked_said(&self, root: &str) -> Option<String> {
        let picking = self.picked_commits.get(root)?;
        picking.made.get().map(|picked| picked.said.clone())
    }

    /// *Skip commit* of the operation in progress in `root`: `what` is the commit in words,
    /// `label` the job's, `shown` what its question said goes with it.
    pub(super) fn skip_commit_in(
        &mut self,
        root: &str,
        operation: String,
        what: String,
        label: &str,
        shown: ctrlgit_core::ops::WorkingTreePreview,
    ) {
        let made = self.expect_picked_commits(root);
        self.queue_local_job_in(root, label, None, move |root| {
            super::Picked::going_on(root, &made, || {
                ctrlgit_core::ops::skip_operation_asked(root, &operation, &shown)
            })
            .map(|binned| {
                let bin = super::prompt_modal::what_the_bin_has(binned);
                match made.get() {
                    Some(picked) => format!("Skipped {what}{bin}. {}", picked.said),
                    None => format!("Skipped {what}{bin}"),
                }
            })
            .map_err(|error| super::failed(&format!("Could not skip {what}"), error))
        });
    }

    /// The commits an interactive cherry-pick in `root` made, once its job has ended: selected
    /// in the graph in place of those it picked, the newest the one a Shift+click goes from.
    /// Not over commits the user selected meanwhile: theirs stays.
    pub(super) fn select_picked_commits(&mut self, root: &str) {
        let Some(picking) = self.picked_done(root) else {
            return;
        };
        if root != self.repo_root
            || self.selected_hashes != picking.selected
            || self.merge_picks_unsaved()
        {
            return;
        }
        let Some((selection, last_clicked)) = made_selection(&picking) else {
            return;
        };
        self.graph_state.last_clicked_hash = last_clicked;
        self.selected_hashes = selection;
        self.update_commit_selection_details();
    }

    /// The cherry-pick of `root`, taken once it has ended.
    fn picked_done(&mut self, root: &str) -> Option<super::Picking> {
        self.picked_commits
            .get(root)
            .is_some_and(|picking| picking.made.get().is_some())
            .then(|| self.picked_commits.remove(root))
            .flatten()
    }

    /// The selection given back on the return to `root`, whose cherry-pick ended while another
    /// repository was shown: the commits it made when `kept` is still the selection it started
    /// from, as if the repository had stayed shown; `kept` otherwise. Never later: the first job
    /// of the repository to end after the return selected them over the user's selection.
    pub(super) fn picked_on_return(
        &mut self,
        root: &str,
        kept: (HashSet<String>, Option<String>),
    ) -> (HashSet<String>, Option<String>) {
        let Some(picking) = self.picked_done(root) else {
            return kept;
        };
        if kept.0 != picking.selected {
            return kept;
        }
        made_selection(&picking).unwrap_or(kept)
    }

    /// A click on a file of the inspector's list (a commit's, a comparison's, or the changes
    /// shown without a commit): its diff, read on a thread.
    pub(super) fn open_listed_file(&mut self, file: FileChange) {
        self.inspector_state.conflict_editor = None;
        self.inspector_state.selected_file = Some(file.clone());
        self.inspector_state.is_working_tree = false;
        self.inspector_state.is_staged = false;
        self.inspector_state.diff_selection.clear();
        let diff_source = if let Some(ref md) = self.multi_commit_detail {
            DiffSource::Compare {
                from: md.base.clone(),
                to: md.target.clone(),
            }
        } else if let Some(ref d) = self.commit_detail {
            d.diff_source_for(&file)
        } else {
            let is_staged = self
                .repo_state
                .as_ref()
                .map(|r| r.working.staged.iter().any(|f| f.path == file.path))
                .unwrap_or(false);
            self.inspector_state.is_working_tree = true;
            self.inspector_state.is_staged = is_staged;
            if is_staged {
                DiffSource::Staged
            } else {
                DiffSource::Unstaged
            }
        };
        self.request_file_diff(diff_source, &file, true);
    }

    /// The inspector on the right (the commit's details or the working changes), and what is done
    /// with the actions it returns: stage, unstage, discard, commit, ...
    fn render_inspector_panel(&mut self, ui: &mut egui::Ui) {
        let visible = self.is_inspector_visible() && !self.first_screen_alone();
        if !visible {
            self.inspector_hovered = false;
            self.perf_inspector_rect = None;
        }
        if visible {
            let insp_width = self
                .side_panels
                .right_drawn_for(self.config.inspector_width.clamp(200.0, 750.0), 200.0);
            let insp_response = egui::Panel::right("inspector_panel")
                .frame(chrome_frame(ui.style()))
                .exact_size(insp_width)
                .resizable(false)
                .show_separator_line(false)
                .show(ui, |ui| {
                    let loading_detail = self.commit_detail_loading.as_ref().is_some_and(|hash| {
                        self.selected_hashes.len() == 1 && self.selected_hashes.contains(hash)
                    });
                    if loading_detail {
                        ui.centered_and_justified(|ui| {
                            ui.spinner();
                        });
                    } else if let Some(ref repo) = self.repo_state {
                        self.inspector_state.message_height = self.config.commit_message_height;
                        self.inspector_state.rows_epoch = self.graph_rows_epoch;
                        if self.inspector_state.autolink_rules != self.config.forge_autolinks {
                            self.inspector_state
                                .autolink_rules
                                .clone_from(&self.config.forge_autolinks);
                        }
                        let ai_off = self
                            .config
                            .ai
                            .feature_off(ctrlgit_core::ai::AiFeature::CommitMessages)
                            .is_some();
                        self.inspector_state.ai_commit_off = ai_off;
                        // With the AI off, nothing looks for the CLIs.
                        self.inspector_state.ai_commit_missing =
                            if ai_off { None } else { crate::ai_programs::missing_model(ui.ctx(), &self.config.ai) };
                        self.inspector_state.keys_free = !self.something_on_top(ui.ctx());
                        let graph = &self.graph_state;
                        let action = render_inspector(
                            ui,
                            &mut self.inspector_state,
                            repo,
                            &|a, d| graph.is_ancestor(repo, a, d),
                            self.commit_detail.as_ref(),
                            self.multi_commit_detail.as_ref(),
                        );
                        self.config.commit_message_height = self.inspector_state.message_height;
                        if std::mem::take(&mut self.inspector_state.message_height_changed) {
                            self.save_settings();
                        }
                        // A file or a commit clicked in the panel shows instead of the merge tool.
                        let shows_other = matches!(
                            action,
                            Some(
                                InspectorAction::SelectFile(_)
                                    | InspectorAction::OpenFileAsCommitted(_)
                                    | InspectorAction::SelectWorkingFile { .. }
                                    | InspectorAction::SelectConflictFile(_)
                                    | InspectorAction::SelectCommit(_)
                            )
                        );
                        let action = action.filter(|_| !(shows_other && self.merge_picks_stay()));
                        if let Some(action) = action {
                            match action {
                                InspectorAction::SetFileView { tree } => self.set_file_view(tree),
                                InspectorAction::SelectFile(file) => self.open_listed_file(file),
                                InspectorAction::OpenFileAsCommitted(file) => {
                                    self.open_listed_file(file);
                                    self.diff_file_mode = true;
                                    self.diff_blame_active = false;
                                    self.diff_history_active = false;
                                }
                                InspectorAction::SelectWorkingFile { file, is_staged } => {
                                    self.select_working_file(file, is_staged);
                                }
                                InspectorAction::SelectConflictFile(file) => {
                                    self.open_conflict_file(file);
                                }
                                InspectorAction::ContinueOperation { kind, message, skip_hooks } => {
                                    self.continue_operation(kind, message, skip_hooks);
                                }
                                InspectorAction::CommitAtTheStop(message) => {
                                    self.queue_local_job("Commit", None, move |root| {
                                        ctrlgit_core::ops::commit_changes(root, &message, false)
                                            .map(|()| "Committed: the rebase waits where it was".to_string())
                                            .map_err(|error| super::failed("Commit failed", error))
                                    });
                                }
                                InspectorAction::SkipOperation(operation) => {
                                    self.ask_leaving_operation(operation, true);
                                }
                                InspectorAction::AbortOperation(operation) => {
                                    self.ask_leaving_operation(operation, false);
                                }
                                InspectorAction::MarkResolved(paths) => {
                                    self.mark_conflicts_resolved(paths, false);
                                }
                                InspectorAction::RestartConflicts(paths) => {
                                    if !self.conflict_job_waits(&self.repo_root.clone(), "Restart conflict resolution") {
                                        self.ask_restart_conflicts(paths);
                                    }
                                }
                                InspectorAction::StageFiles(paths) => self.stage_paths(paths),
                                InspectorAction::UnstageFiles(paths) => self.unstage_paths(paths),
                                InspectorAction::OpenSubmodule(path) => {
                                    let full = std::path::Path::new(&self.repo_root)
                                        .join(&path)
                                        .to_string_lossy()
                                        .to_string();
                                    self.handle_sidebar_action(ui.ctx(), crate::sidebar::SidebarAction::OpenSubmodule(full));
                                }
                                InspectorAction::OpenNestedRepository(path) => {
                                    self.open_nested_repository(&path);
                                }
                                InspectorAction::AddNestedAsSubmodule(path) => {
                                    self.add_nested_as_submodule(path);
                                }
                                InspectorAction::DiscardFiles(paths) => {
                                    // From the unstaged list: what is staged stays staged,
                                    // so a staged rename's old name is left alone too.
                                    self.request_destructive(DestructiveAction::DiscardFiles(paths));
                                }
                                InspectorAction::DiscardAllUnstaged(files) => {
                                    self.request_destructive(DestructiveAction::DiscardUnstaged(files));
                                }
                                InspectorAction::FilterGraphByPath(path) => {
                                    self.set_graph_path_filter(Some(path));
                                    self.active_tab = AppTab::Graph;
                                }
                                InspectorAction::AddToGitignore(pattern) => {
                                    let p = pattern.clone();
                                    self.queue_local_job("Adding to .gitignore", None, move |root| {
                                        add_to_gitignore(root, &p)
                                            .map(|_| format!("Added '{p}' to .gitignore"))
                                            .map_err(|e| format!("Failed to update .gitignore: {e}"))
                                    });
                                }
                                InspectorAction::AddToGitignoreMultiple(patterns) => {
                                    let count = patterns.len();
                                    self.queue_local_job("Adding to .gitignore", None, move |root| {
                                        add_patterns_to_gitignore(root, &patterns)
                                            .map(|_| format!("Added {count} pattern(s) to .gitignore"))
                                            .map_err(|e| format!("Failed to update .gitignore: {e}"))
                                    });
                                }
                                InspectorAction::SetAssumeUnchanged { paths, assume } => {
                                    let count = paths.len();
                                    let label = if assume { "Assuming unchanged" } else { "Tracking changes" };
                                    self.queue_local_job(label, None, move |root| {
                                        ctrlgit_core::ops::set_assume_unchanged(root, &paths, assume)
                                            .map(|_| format!("{} {} file(s)", if assume { "Assumed unchanged" } else { "Restored tracking for" }, count))
                                            .map_err(|e| format!("Failed to update index: {e}"))
                                    });
                                }
                                InspectorAction::SetSkipWorktree { paths, skip } => {
                                    let count = paths.len();
                                    let label = if skip { "Skipping worktree" } else { "Tracking worktree" };
                                    self.queue_local_job(label, None, move |root| {
                                        ctrlgit_core::ops::set_skip_worktree(root, &paths, skip)
                                            .map(|_| format!("{} {} file(s)", if skip { "Skipped worktree on" } else { "Restored tracking for" }, count))
                                            .map_err(|e| format!("Failed to update index: {e}"))
                                    });
                                }
                                InspectorAction::ClearAllLocallyIgnored => {
                                    self.queue_local_job("Restoring all locally ignored files", None, move |root| {
                                        let c1 = ctrlgit_core::ops::clear_all_assume_unchanged(root)?;
                                        let c2 = ctrlgit_core::ops::clear_all_skip_worktree(root)?;
                                        Ok(format!("Restored tracking for {} assume-unchanged and {} skip-worktree file(s)", c1, c2))
                                    });
                                }
                                InspectorAction::LfsLockFiles(paths) => self.lfs_lock(paths, true),
                                InspectorAction::LfsUnlockFiles(paths) => self.lfs_lock(paths, false),
                                InspectorAction::LfsTrackPattern(pattern) => {
                                    self.queue_local_job(&format!("Tracking '{pattern}' with Git LFS"), None, move |root| {
                                        ctrlgit_core::ops::lfs_track(root, &pattern)
                                            .map(|_| format!("Tracked '{pattern}' with Git LFS"))
                                            .map_err(|e| format!("Failed to track with LFS: {e}"))
                                    });
                                }
                                InspectorAction::LfsUntrackPattern(pattern) => {
                                    self.queue_local_job(&format!("Untracking '{pattern}' from Git LFS"), None, move |root| {
                                        ctrlgit_core::ops::lfs_untrack(root, &pattern)
                                            .map(|_| format!("Untracked '{pattern}' from Git LFS"))
                                            .map_err(|e| format!("Failed to untrack from LFS: {e}"))
                                    });
                                }
                                InspectorAction::OpenLfsLocksModal => {
                                    self.open_lfs_locks();
                                }
                                InspectorAction::StashFilesPrompt(paths) => {
                                    self.open_dialog(self.repo_root.clone(), PromptModal::StashSave {
                                        message: String::new(),
                                        staged_only: false,
                                        include_untracked: true,
                                        paths: Some(paths),
                                    });
                                }
                                InspectorAction::QuickStashFiles(paths) => {
                                    let count = paths.len();
                                    self.queue_local_job(
                                        &format!("Stashing {count} file(s)"),
                                        None,
                                        move |root| {
                                            stash_push_with_options(
                                                root,
                                                Some(&paths),
                                                false,
                                                true,
                                                None,
                                            )
                                            .map(|_| format!("Stashed {count} selected file(s)"))
                                            .map_err(|e| failed("Stash failed", e))
                                        },
                                    );
                                }
                                InspectorAction::OpenInEditor(path) => {
                                    self.open_file_in_editor(path);
                                }
                                InspectorAction::PreviewMarkdown {
                                    file,
                                    working_tree,
                                    staged,
                                } => {
                                    self.preview_file_change(&file, working_tree, Some(staged));
                                }
                                InspectorAction::OpenInExternalEditor(path) => {
                                    self.open_file_in_external_editor(&path);
                                }
                                InspectorAction::OpenInDiffTool { file, staged } => {
                                    self.inspector_file_in_diff_tool(file, staged);
                                }
                                InspectorAction::OpenInExternalMergeTool(path) => {
                                    self.launch_merge_tool(path);
                                }
                                InspectorAction::RevealInFolder(path) => {
                                    self.reveal_path_in_folder(&path);
                                }
                                InspectorAction::GenerateAiCommitMessage => {
                                    self.trigger_ai_commit_generation();
                                }
                                InspectorAction::Commit {
                                    message,
                                    amend,
                                    signoff,
                                    gpg_sign,
                                    push,
                                } => self.commit_staged(message, amend, signoff, gpg_sign, push),
                                InspectorAction::PushAfterCommitToggled(push) => {
                                    self.config.commit_push_after = push;
                                    self.save_settings();
                                }
                                InspectorAction::OpenIdentitySettings => {
                                    self.open_settings_page(crate::settings::SettingsCategory::GitIdentity);
                                }
                                InspectorAction::CommitBlocked(reason) => self.set_status(reason),
                                InspectorAction::ClearMessageHistory => self.clear_message_history(),
                                InspectorAction::OpenCommitOnService(hash) => {
                                    self.open_commit_on_service(&hash);
                                }
                                InspectorAction::CopyCommitLink(hash) => {
                                    self.copy_commit_link(ui.ctx(), &hash);
                                }
                                InspectorAction::OpenLink(url) => self.open_web_link(url),
                                InspectorAction::LoadCoauthors => self.load_coauthors(false),
                                InspectorAction::ShowGitConsole => self.show_git_console(),
                                InspectorAction::CommitWithoutHooks => self.commit_without_hooks(),
                                InspectorAction::OpenHooksFolder => self.open_hooks_folder(),
                                InspectorAction::OpenHookSettings => self.open_hook_settings(),
                                InspectorAction::AmendToggled(amend) => self.amend_toggled(amend),
                                InspectorAction::RewordCommitPrompt { hash } => {
                                    self.open_reword_prompt(hash);
                                }
                                InspectorAction::SelectCommit(hash) => {
                                    self.graph_state.scroll_to_hash = Some(hash.clone());
                                    self.select_commit_in_graph(hash);
                                }
                                InspectorAction::ApplyStashFile(file) => self.apply_stash_file(file),
                                InspectorAction::RestoreFileVersion { file, before } => {
                                    self.restore_commit_file(file, before)
                                }
                                InspectorAction::SaveFileVersionAs(file) => {
                                    if let Some(detail) = self.commit_detail.as_ref() {
                                        let rev = detail.hash.clone();
                                        self.save_file_version_as(rev, file.path);
                                    }
                                }
                                InspectorAction::TakeFileFromBranch(path) => {
                                    self.take_file_from_branch(path)
                                }
                                InspectorAction::ApplyStash(r) => self.apply_stash_shown(&r, false),
                                InspectorAction::PopStash(r) => self.apply_stash_shown(&r, true),
                                InspectorAction::DropStash(r) => self.drop_stash_shown(&r),
                                InspectorAction::BranchFromStash(r) => self.branch_from_stash_shown(&r),
                                InspectorAction::CopyHash(hash) => {
                                    ui.ctx().copy_text(hash.clone());
                                    let what = if hash.contains("..") {
                                        "commit range"
                                    } else {
                                        "commit hash"
                                    };
                                    self.set_status(format!("Copied the {what}: {hash}"));
                                }
                            }
                        }
                    }
                });

            // What the panel just drew asked for.
            self.read_rerere_line();

            let insp_rect = insp_response.response.rect;
            self.perf_inspector_rect = Some(insp_rect);
            self.inspector_hovered = insp_response.response.hovered()
                || insp_rect.contains(ui.ctx().pointer_latest_pos().unwrap_or_default());
            let insp_sep_rect = Rect::from_min_max(
                pos2(insp_rect.left() - 4.0, insp_rect.top()),
                pos2(insp_rect.left() + 4.0, insp_rect.bottom()),
            );
            let insp_sep_resp = ui.interact(
                insp_sep_rect,
                ui.make_persistent_id("inspector_resize_splitter"),
                Sense::click_and_drag(),
            );
            if insp_sep_resp.hovered() || insp_sep_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                ui.painter().line_segment(
                    [
                        pos2(insp_rect.left(), insp_rect.top()),
                        pos2(insp_rect.left(), insp_rect.bottom()),
                    ],
                    Stroke::new(2.0, accent()),
                );
            }
            if insp_sep_resp.dragged() {
                let delta = insp_sep_resp.drag_delta().x;
                // The width that draws the inspector where the pointer is (`panel_widths`).
                if delta != 0.0 {
                    self.config.inspector_width =
                        self.side_panels.right_for(insp_width - delta, 200.0, 750.0);
                }
            }
            if insp_sep_resp.drag_stopped() {
                self.save_settings();
            }
            if insp_sep_resp.double_clicked() {
                self.config.inspector_width = 340.0;
                self.save_settings();
            }
        }
    }

    /// The central view: the toolbar and banners above the graph, and the graph or what replaces
    /// it.
    fn render_graph_center(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default().show(ui, |ui| {
            // The integrated terminal slides up over the bottom of the graph area.
            if !self.repo_root.is_empty() {
                render_terminal_drawer(ui, &mut self.terminal_state, &self.repo_root);
            }
            let keys_free = !self.something_on_top(ui.ctx());
            if let Some(editor) = self.rebase_editor.as_mut() {
                match render_rebase_editor(ui, editor, keys_free) {
                    Some(RebaseEditorAction::Start) => self.start_rebase_editor(),
                    Some(RebaseEditorAction::Cancel) => self.rebase_editor = None,
                    None => {}
                }
                return;
            }
            self.render_git_action_toolbar(ui);
            self.render_git_check_banner(ui);
            self.render_config_file_banner(ui);
            self.render_speedup_note(ui);
            self.render_git_view_note(ui);
            self.render_hidden_autostash_note(ui);
            self.render_operation_banner(ui);
            self.render_hook_banner(ui);
            self.render_bisect_banner(ui);
            self.render_path_filter_banner(ui);
            self.render_first_parent_banner(ui);
            ui.add_space(6.0);
            if self.bisect_open && self.repo_state.as_ref().is_some_and(|r| r.bisect.is_some()) {
                let busy = self.repo_busy(&self.repo_root);
                let selected = (self.selected_hashes.len() == 1)
                    .then(|| self.selected_hashes.iter().next().cloned())
                    .flatten();
                let keys_free = !self.something_on_top(ui.ctx());
                let off = (self.repo_state.as_ref()).and_then(crate::branch_menu::bisect_off);
                if let Some(action) = crate::bisect_panel::render_bisect_view(
                    ui,
                    self.bisect_view.as_ref(),
                    busy,
                    off.as_deref(),
                    keys_free,
                    selected.as_deref(),
                ) {
                    self.handle_bisect_action(action);
                }
                return;
            }
            let (locked, being_written) = self
                .inspector_state
                .conflict_editor
                .as_ref()
                .map(|editor| {
                    (
                        self.conflict_locked(&editor.path).is_some(),
                        self.conflict_being_written(&editor.path),
                    )
                })
                .unwrap_or_default();
            if let (Some(file), Some(editor)) = (
                self.inspector_state.selected_file.clone(),
                self.inspector_state.conflict_editor.as_mut(),
            ) {
                let mut close_conflict = false;
                let conflicts = self.repo_state.as_ref().map_or(&[][..], |repo| repo.working.conflicts.as_slice());
                editor.file_position = conflicts
                    .iter()
                    .position(|conflict| conflict.path == editor.path)
                    .map(|position| (position, conflicts.len()));
                editor.panes_share = self.config.conflicts_panes_share;
                editor.version_running = locked;
                editor.being_written = being_written;
                // A Save confirmed while a version is being kept waits for it.
                let queued_save = self
                    .merge_save_queued
                    .take_if(|_| !editor.version_running)
                    .filter(|(root, path)| *root == self.repo_root && *path == editor.path)
                    .map(|_| ConflictMergeAction::Save);
                editor.ai_off = self
                    .config
                    .ai
                    .feature_off(ctrlgit_core::ai::AiFeature::Conflicts)
                    .is_some();
                let conflict_action = render_conflict_merge(ui, editor).or(queued_save);
                // Ctrl+S is the button's: it saves when the button would, else says why.
                let keyed = std::mem::take(&mut self.merge_save_keyed);
                let key_refused = keyed.then(|| crate::inspector::conflict_merge::save_refusal(editor)).flatten();
                let conflict_action = conflict_action.or((keyed && key_refused.is_none()).then_some(ConflictMergeAction::Save));
                self.config.conflicts_panes_share = editor.panes_share;
                if std::mem::take(&mut editor.panes_share_dropped) {
                    self.save_settings();
                }
                if let Some(why) = key_refused {
                    self.set_status(why);
                }

                match conflict_action {
                    Some(ConflictMergeAction::OpenExternal) => {
                        self.launch_merge_tool(file.path.clone());
                    }
                    Some(ConflictMergeAction::StepFile(forward)) => self.step_inspector_file(forward),
                    Some(ConflictMergeAction::ResetOutput) => self.request_reset_merge_output(),
                    Some(ConflictMergeAction::Close) => close_conflict = true,
                    Some(ConflictMergeAction::ResolveWithAi) => self.confirm_conflicts_for_ai(None),
                    Some(ConflictMergeAction::AskAiAgain(conflict)) => self.confirm_conflicts_for_ai(Some(conflict)),
                    Some(ConflictMergeAction::CancelAi) => {
                        if self.inspector_state.conflict_editor.as_mut().is_some_and(|editor| editor.ai_cancel()) {
                            self.set_status("The request to the AI was cancelled");
                        }
                    }
                    Some(ConflictMergeAction::Save)
                        if self
                            .inspector_state
                            .conflict_editor
                            .as_ref()
                            .is_some_and(|editor| editor.can_save() && (editor.ai_low_to_review() > 0 || editor.ai_file_doubt().is_some())) =>
                    {
                        let editor = self.inspector_state.conflict_editor.as_ref();
                        let answers = editor.map_or(0, |editor| editor.ai_low_to_review());
                        let doubt = editor.and_then(|editor| editor.ai_file_doubt());
                        self.open_dialog(self.repo_root.clone(), PromptModal::SaveLowConfidence { path: file.path.clone(), answers, doubt });
                    }
                    Some(chosen @ (ConflictMergeAction::UseSide(_) | ConflictMergeAction::UseBase)) => {
                        // *Delete the file* (git's `rm`) and *Keep modified version*, said as such.
                        let side = match chosen {
                            ConflictMergeAction::UseSide(side) => Some(side),
                            _ => None,
                        };
                        let kept = KeptVersion::chosen(self.inspector_state.conflict_editor.as_ref(), side);
                        self.keep_conflict_version(file.path.clone(), kept);
                    }
                    Some(ConflictMergeAction::Save) => {
                        if let Some(editor) = self.inspector_state.conflict_editor.as_ref() {
                            if editor.conflict_count() == 0 {
                                self.set_status("No text conflict markers were detected; use the external editor and mark the file resolved");
                            } else if !editor.can_save() {
                                self.set_status("Review each conflict section before saving this file");
                            } else if let Some(use_current) = editor.delete_on_resolution {
                                // The side that deletes the file: git's `rm`, in the queue as
                                // the other sides.
                                self.keep_conflict_version(file.path.clone(), KeptVersion::Deletion { use_current });
                            } else {
                                self.save_conflict_output(file.path.clone());
                            }
                        }
                    }
                    None => {}
                }

                if close_conflict {
                    self.inspector_state.conflict_editor = None;
                    self.inspector_state.selected_file = None;
                    self.inspector_state.diff_content = None;
                }
            } else if let (Some(file), Some(diff)) = (&self.inspector_state.selected_file.clone(), &self.inspector_state.diff_content.clone()) {
                let mut close_diff = false;
                let mut diff_action = None;
                let mut encoding_choice = None;
                let mut large_diff_wanted = false;
                let mut save_file = false;
                let mut open_preview = false;
                let mut submodule_action = None;
                let mut nested_action = None;
                let ctx = ui.ctx().clone();
                ui.vertical(|ui| {
                    // Center-Stage Diff Top Bar (tabbed editor)
                    let is_working_tree = self.inspector_state.is_working_tree;
                    let is_staged = self.inspector_state.is_staged;
                    // An unstaged submodule with uncommitted work inside: said in a panel of its
                    // own, alone when that work is all there is (`inside_only`).
                    let work_inside = (is_working_tree && !is_staged)
                        .then_some(self.repo_state.as_ref())
                        .flatten()
                        .and_then(|repo| repo.submodules.iter().find(|s| s.path == file.path))
                        .filter(|sub| sub.is_dirty())
                        .cloned();
                    let inside_only = work_inside.is_some() && self.is_work_inside_submodule(&file.path);
                    // An untracked folder that is a repository of its own: its own panel, no diff.
                    let nested = is_working_tree && !is_staged && self.is_nested_repository(&file.path);
                    if nested {
                        // A folder: no file view, blame or history of it (they stay on from the
                        // row selected before; the file view would try to open it every frame).
                        self.diff_file_mode = false;
                        self.diff_blame_active = false;
                        self.diff_history_active = false;
                    }
                    // A gitlink (a submodule's entry, or an embedded repository's): its diff is
                    // the commit it records, and it has no text of its own here. A file view or
                    // blame left on from the row before would hide its diff and the panel above
                    // it (with its buttons), and the file view would try to open a folder (code
                    // review 2026-11-25, M22). History stays: the repository has one.
                    let gitlink = self.is_gitlink_row(&file.path, diff);
                    if gitlink || inside_only {
                        self.diff_file_mode = false;
                        self.diff_blame_active = false;
                    }
                    // What the actions would change: the selected added and removed lines.
                    let is_hex = self.is_hex_diff_active(diff, &file.path);
                    let sel_count = self.inspector_state.diff_selection.selected_changes;
                    let is_image = is_image_path(&file.path);
                    // Nothing to blame, and no lit button to turn the blame off with; nor the
                    // pencil of the file before: an image showed as "not UTF-8 text" (review of
                    // the 0.34, minor 9).
                    if is_hex || is_image {
                        self.diff_blame_active = false;
                        self.diff_file_mode = false;
                    }
                    // A gitlink's lines are commits, not text: no line of them is staged or
                    // discarded (`git apply` of one changes nothing in the working tree, M24).
                    let has_text_selection = is_working_tree && !is_hex && !is_image && !gitlink && sel_count > 0
                        && !self.diff_lines_off().is_some_and(|off| {
                            off.everywhere || self.inspector_state.diff_selection.selected_other_bytes
                        });
                    // What applies to what is shown stays lit, the rest stays in its place.
                    let diff_shown = self.diff_shown();
                    let text_diff_shown = diff_shown && !is_hex;
                    let wraps = text_diff_shown || self.diff_file_mode;
                    let editing = self.diff_file_mode && is_working_tree;

                    let context = self.diff_context();
                    // The buttons for the whole file show on a wide bar only. A bar remembers
                    // how wide its controls were to choose between one row and two, so each
                    // set of controls is a bar of its own: the narrow one would otherwise
                    // keep the wide one's width and stay split.
                    let whole_file_buttons =
                        ui.available_width() >= ui_px(WHOLE_FILE_BUTTONS_FROM);
                    let bar_id = if whole_file_buttons {
                        "diff_bar_wide"
                    } else {
                        "diff_bar"
                    };
                    let (back, file_step) = toolbar::bar(ui, bar_id, |ui| {
                            if toolbar::close_button(ui, "Close diff (Esc)") {
                                close_diff = true;
                            }
                            // The preview's eye where the file view has it, beside the close
                            // button: it stays under the pointer when the preview opens.
                            if crate::markdown::is_markdown_path(&file.path) {
                                ui.separator();
                                open_preview |= toolbar::markdown_toggle(ui, false);
                            }
                            // The panel of a submodule's work inside, or of a repository of its
                            // own, has no text: no diff tools.
                            if !is_image && !inside_only && !nested {
                                ui.separator();
                                if let Some(mode) = toolbar::diff_style(ui, self.inspector_state.diff_mode, diff_shown) {
                                    self.set_diff_mode(mode);
                                }
                                if toolbar::hex_toggle(ui, is_hex, diff_shown) {
                                    self.hex_diff_override = Some((file.path.clone(), !is_hex));
                                    self.hex_diff_state.reset_cache();
                                }
                                ui.separator();
                                if let Some(forward) = toolbar::change_steps(ui, text_diff_shown) {
                                    self.inspector_state.diff_selection.step_change(forward);
                                }
                                ui.separator();
                                if toolbar::wrap_toggle(ui, self.config.diff_word_wrap, wraps) {
                                    self.toggle_word_wrap();
                                }
                                if toolbar::full_file_toggle(ui, !self.config.flow_diff_collapse_unchanged, text_diff_shown) {
                                    self.toggle_collapse_unchanged();
                                }
                                if toolbar::whitespace_toggle(ui, !self.config.diff_ignore_trim_whitespace, text_diff_shown) {
                                    self.toggle_trim_whitespace();
                                }
                                let guessed = self.file_encodings.get(&file.path).is_some_and(|c| c == ctrlgit_core::encoding::GUESS);
                                encoding_choice = crate::buttons::ui_or_why(ui, (!wraps).then_some("Only for a text diff or a file shown as text"), |ui| encoding_picker(
                                    ui,
                                    self.diff_encoding.unwrap_or(ctrlgit_core::encoding::UTF8),
                                    guessed,
                                    true,
                                    self.diff_has_invalid_utf8,
                                )).inner;
                                ui.separator();
                                if toolbar::find_button(ui, text_diff_shown) {
                                    self.inspector_state.diff_selection.view.find.request_open();
                                }
                                // Hidden when blame is turned off in Settings.
                                if self.config.blame_enabled && toolbar::blame_toggle(ui, self.diff_blame_active, !is_hex && !nested && !gitlink) {
                                    self.toggle_blame(file_reads::BlameTarget::Diff);
                                }
                                let toggle_file = if is_working_tree {
                                    toolbar::edit_toggle(ui, self.diff_file_mode, !is_hex && !nested && !gitlink)
                                } else {
                                    toolbar::committed_file_toggle(ui, self.diff_file_mode, !is_hex && !gitlink)
                                };
                                if toggle_file {
                                    self.diff_file_mode = !self.diff_file_mode;
                                    self.diff_blame_active = false;
                                    self.diff_history_active = false;
                                    if self.diff_file_mode && is_working_tree {
                                        // Asked again: a file that could not be opened is tried
                                        // once more.
                                        self.editor_open_error = None;
                                        let target = self.diff_edit_target();
                                        let spot = self.inspector_state.diff_selection.file_spot();
                                        if let Some(editor) = self.editors.get_mut(&file.path) {
                                            editor.reload_if_clean(&self.repo_root);
                                            editor.go_to_spot(target, spot);
                                            editor.take_keyboard();
                                        } else if let Ok(mut editor) =
                                            CodeEditor::open(&self.repo_root, &file.path)
                                        {
                                            // Opened here rather than on its first frame, so the
                                            // keyboard goes in with it (a file that cannot be
                                            // read is said by the view).
                                            editor.go_to_spot(target, spot);
                                            editor.take_keyboard();
                                            self.editors.insert(file.path.clone(), editor);
                                        }
                                    } else if is_working_tree
                                        && let Some(spot) = self.editors.get(&file.path).and_then(|e| e.spot())
                                    {
                                        // Back to the diff at the line the editor had at its top.
                                        self.inspector_state.diff_selection.show_file_spot(spot);
                                    }
                                }
                            }
                            if crate::buttons::ui_or_why(ui, nested.then_some("A repository of its own: open it to see its history"), |ui| toolbar::history_toggle(ui, self.diff_history_active)).inner {
                                self.diff_history_active = !self.diff_history_active;
                                self.diff_blame_active = false;
                                self.diff_file_mode = false;
                                if self.diff_history_active {
                                    let at = self.history_commit(file);
                                    self.open_file_history(&file.path, at);
                                }
                            }
                            ui.separator();
                            if toolbar::filter_graph_button(ui) {
                                self.set_graph_path_filter(Some(file.path.clone()));
                                self.active_tab = AppTab::Graph;
                            }
                            if toolbar::reveal_button(ui) {
                                self.reveal_path_in_folder(&file.path);
                            }
                            if editing {
                                let dirty = self.editors.get(&file.path).is_some_and(|e| e.is_dirty());
                                ui.separator();
                                save_file = toolbar::edit_state(ui, dirty);
                            }
                            if is_image {
                                ui.separator();
                                ui.label(egui::RichText::new("Image Diff").font(font_small()).color(accent()));
                            }

                            if has_text_selection {
                                ui.separator();
                                // Short labels: selecting must not take the file's name's room, nor
                                // split the bar under the dragging mouse.
                                let clear_btn = egui::Button::new(
                                    egui::RichText::new("Clear")
                                        .font(font_small())
                                        .color(text_secondary()),
                                ).corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW));
                                if ui.add(clear_btn).on_hover_text(crate::keys::Shortcut::Escape.hint("Clear the Selection")).clicked() {
                                    diff_action = Some(DiffAction::ClearSelection);
                                }

                                if is_staged {
                                    let unstage_btn = tinted_button(format!("Unstage ({sel_count})"), warning());
                                    if ui.add(unstage_btn).on_hover_text("Unstage the Selected Lines").clicked() {
                                        diff_action = Some(DiffAction::UnstageSelectedLines);
                                    }
                                } else {
                                    let discard_btn = tinted_button(format!("Discard ({sel_count})"), danger());
                                    if ui.add(discard_btn).on_hover_text("Discard the Selected Lines").clicked() {
                                        diff_action = Some(DiffAction::DiscardSelectedLines);
                                    }

                                    let stage_btn = tinted_button(format!("Stage ({sel_count})"), success());
                                    if ui.add(stage_btn).on_hover_text("Stage the Selected Lines").clicked() {
                                        diff_action = Some(DiffAction::StageSelectedLines);
                                    }
                                }
                            } else if nested {
                                ui.separator();
                                if ui
                                    .button(format!("{} Open Repository", Codicon::Repo.glyph()))
                                    .on_hover_text("Open this repository in a CtrlGit tab, to see and commit its changes")
                                    .clicked()
                                {
                                    nested_action = Some(InspectorAction::OpenNestedRepository(file.path.clone()));
                                }
                            } else if self.is_hex_diff_active(diff, &file.path) && is_working_tree {
                                ui.separator();
                                if is_staged {
                                    let unstage_btn = tinted_button("Unstage Binary", warning());
                                    if ui.add(unstage_btn).clicked() {
                                        self.unstage_paths(vec![file.path.clone()]);
                                    }
                                } else {
                                    let discard_btn = tinted_button("Discard Binary", danger());
                                    if ui.add(discard_btn).clicked() {
                                        self.request_destructive(DestructiveAction::DiscardFiles(vec![file.path.clone()]));
                                    }
                                    let stage_btn = tinted_button("Stage Binary", success());
                                    if ui.add(stage_btn).clicked() {
                                        self.stage_paths(vec![file.path.clone()]);
                                    }
                                }
                            } else if is_image_path(&file.path) && is_working_tree {
                                ui.separator();
                                if is_staged {
                                    let unstage_btn = tinted_button("Unstage Image", warning());
                                    if ui.add(unstage_btn).clicked() {
                                        self.unstage_paths(vec![file.path.clone()]);
                                    }
                                } else {
                                    let discard_btn = tinted_button("Discard Image", danger());
                                    if ui.add(discard_btn).clicked() {
                                        self.request_destructive(DestructiveAction::DiscardFiles(vec![file.path.clone()]));
                                    }
                                    let stage_btn = tinted_button("Stage Image", success());
                                    if ui.add(stage_btn).clicked() {
                                        self.stage_paths(vec![file.path.clone()]);
                                    }
                                }
                            } else if inside_only {
                                // No file buttons, and no copy of the panel's: *Open Submodule* and
                                // *Discard Submodule Changes…* stand right below, beside what they
                                // do (a copy here was a second button users took for a broken one).
                            } else if is_working_tree
                                && !editing
                                && whole_file_buttons
                                && self.inspector_state.conflict_editor.is_none()
                            {
                                // No lines selected: the buttons act on the whole file, and
                                // the review moves on to the next one of the list. Only on a
                                // bar wide enough to hold them on its row: a narrower one would
                                // wrap, and take a row of code away for what Space and the
                                // file's own row do as well. Whether the file is still one
                                // of the list's is asked on the click: a scan of the list is
                                // not for every frame.
                                ui.separator();
                                if is_staged {
                                    // The icon is part of the name: the files' menus have a
                                    // plain "Unstage File" of their own.
                                    let unstage_btn = tinted_button(
                                        format!("{} Unstage File", Codicon::Minus.glyph()),
                                        warning(),
                                    );
                                    if ui
                                        .add(unstage_btn)
                                        .on_hover_text(crate::keys::Shortcut::StageAndNext.hint("Unstage this file and show the next staged one"))
                                        .clicked()
                                        && self.is_listed_change(&file.path, true)
                                    {
                                        self.move_working_files(vec![file.path.clone()], true);
                                    }
                                } else {
                                    let discard_btn = tinted_button(
                                        format!("{} Discard File…", Codicon::Discard.glyph()),
                                        danger(),
                                    );
                                    if ui
                                        .add(discard_btn)
                                        .on_hover_text("Discard this file's unstaged changes…")
                                        .clicked()
                                        && self.is_listed_change(&file.path, false)
                                    {
                                        self.request_destructive(DestructiveAction::DiscardFiles(vec![file.path.clone()]));
                                    }
                                    let stage_btn = tinted_button(
                                        format!("{} Stage File", Codicon::Plus.glyph()),
                                        success(),
                                    );
                                    if ui
                                        .add(stage_btn)
                                        .on_hover_text(crate::keys::Shortcut::StageAndNext.hint("Stage this file and show the next unstaged one"))
                                        .clicked()
                                        && self.is_listed_change(&file.path, false)
                                    {
                                        self.move_working_files(vec![file.path.clone()], false);
                                    }
                                }
                            }
                    }, |ui| {
                        // Narrow, the file's name gets the room: the way back and where the
                        // file comes from shrink to icons (named in their tooltips).
                        let room = ui.available_width();
                        let narrow = room < ui_px(480.0);
                        let back = toolbar::back_to_graph(ui, narrow);
                        ui.separator();
                        // Where the file comes from: a stash, a commit, the working tree.
                        if let Some((icon, label, color, tip)) = &context {
                            let text = if narrow && room < ui_px(300.0) {
                                icon.glyph().to_string()
                            } else {
                                format!("{} {}", icon.glyph(), label)
                            };
                            let chip = egui::Button::new(
                                egui::RichText::new(text).font(font_small()).color(*color),
                            )
                            .fill(color.linear_multiply(0.12))
                            .stroke(Stroke::new(1.0, color.linear_multiply(0.5)))
                            .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW));
                            ui.add(chip).on_hover_text(tip);
                        }
                        let step = toolbar::file_steps(ui);
                        let (b_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        paint_file_status(ui.painter(), b_rect, &file.status);

                        let disp_path = file.display_path();
                        let path_room = (ui.available_width() - 4.0).max(10.0);
                        let p_resp = crate::fit::path_label(ui, &disp_path, font_heading(), text_muted(), text_bright(), path_room);
                        p_resp.on_hover_text(&*disp_path);
                        (back, step)
                    });
                    close_diff |= back;
                    if let Some(forward) = file_step {
                        self.step_inspector_file(forward);
                    }
                    if save_file {
                        self.save_editor_file(&file.path);
                    }
                    if open_preview {
                        self.toggle_markdown_preview();
                        return;
                    }
                    ui.separator();

                    // Diff Viewer Full Width/Height Body, the File, its History or Blame
                    if self.diff_history_active {
                        let at = self.history_commit(file);
                        self.keep_file_history_on(&file.path, at);
                        self.render_history_body(ui);
                    } else if self.diff_file_mode {
                        self.render_diff_file(ui, file);
                    } else if self.diff_blame_active {
                        self.keep_diff_blame_on(file);
                        let heat = BlameHeat::from_config(&self.config);
                        let source = self.diff_blame.source().cloned();
                        let line_history = match &source {
                            Some((Some(_), _)) => Ok(()),
                            _ => Err(crate::inspector::blame_view::WORKING_TREE_BLAME),
                        };
                        let mut asked = BlameRequests::default();
                        render_blame(ui, &file.path, &self.diff_blame, heat, line_history, &mut asked);
                        if let Some(commit) = asked.select_commit {
                            self.blame_jump_commit = Some(commit);
                        }
                        if asked.show_anyway {
                            self.show_large_blame(file_reads::BlameTarget::Diff);
                        }
                        if let (Some(line), Some((Some(rev), blamed))) = (asked.line_history, source) {
                            self.open_line_history(super::line_history::LineHistoryTarget { rev, path: blamed, start: line, end: line });
                        }
                    } else if nested {
                        let focused = ui.ctx().input(|i| i.focused);
                        let refreshed = self
                            .repo_state
                            .as_ref()
                            .is_some_and(|repo| repo.working.nested_without_commit.contains(&file.path))
                            .then_some(crate::inspector::NESTED_NO_COMMIT_YET);
                        let read = self.nested_panel_read(&file.path, focused);
                        // Kept when None: the header's Open Repository may have set it.
                        if let Some(action) = super::nested_repos::render_nested_repository(ui, &file.path, read.as_ref(), refreshed) {
                            nested_action = Some(action);
                        }
                    } else if is_image_path(&file.path) {
                        self.render_image_diff(ui, file);
                    } else if self.is_hex_diff_active(diff, &file.path) {
                        self.render_hex_diff(ui, file);
                    } else if let Some(sub) = work_inside.as_ref().filter(|_| inside_only) {
                        // Only a click sets it: an action decided elsewhere in this frame is never
                        // undone by a panel nobody clicked.
                        if let Some(action) = super::submodules::render_work_inside_submodule(ui, sub, true, &self.repo_root) {
                            submodule_action = Some(action);
                        }
                    } else if self.diff_loading {
                        ui.centered_and_justified(|ui| {
                            ui.spinner();
                        });
                    } else if let Some(size) = self
                        .diff_too_large
                        .as_ref()
                        .filter(|(path, _)| *path == file.path && diff.trim().is_empty())
                        .map(|(_, size)| *size)
                    {
                        large_diff_wanted = crate::inspector::reading::render_too_large(ui, "This diff", size);
                    } else if let Some((_, error)) = self
                        .diff_error
                        .as_ref()
                        .filter(|(path, _)| *path == file.path && diff.trim().is_empty())
                    {
                        ui.vertical_centered(|ui| {
                            ui.add_space(40.0);
                            ui.label(
                                egui::RichText::new("Git could not show the changes of this file.")
                                    .font(font_heading())
                                    .color(danger()),
                            );
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new(error).font(font_small()).color(text_muted()));
                        });
                    } else {
                        // Lines read in another encoding than UTF-8 can't be staged one by one.
                        // With whitespace changes hidden, the lines are mapped back to the real diff.
                        // A gitlink's diff has no hunk buttons nor lines to pick: its row's Stage,
                        // and Discard (Discard Submodule Changes… for work inside), are its own.
                        // Nor the hunks that show bytes that are not UTF-8: the patch would
                        // write others (until the patch is made from the file's own).
                        let selectable = self.inspector_state.is_working_tree && !gitlink;
                        let lines_off = self.diff_lines_off();
                        if let Some(sub) = &work_inside {
                            // At another commit too: the work inside above the commit's diff.
                            if let Some(action) = super::submodules::render_work_inside_submodule(ui, sub, false, &self.repo_root) {
                                submodule_action = Some(action);
                            }
                        }
                        if let Some(act) = render_diff_viewer(
                            ui,
                            diff,
                            &file.path,
                            &mut self.inspector_state.diff_mode,
                            &mut self.inspector_state.diff_selection,
                            selectable,
                            self.inspector_state.is_staged,
                            DiffViewOptions {
                                word_wrap: self.config.diff_word_wrap,
                                ignore_trim_whitespace: self.config.diff_ignore_trim_whitespace,
                                whitespace_only_hidden: self.diff_whitespace_hidden.as_ref().is_some_and(|(shown, raw, _)| {
                                    shown.trim().is_empty() && !raw.trim().is_empty()
                                }),
                                lines_off,
                            },
                        ) {
                            diff_action = Some(act);
                        }
                    }
                });

                if large_diff_wanted {
                    self.show_large_diff();
                }
                if let Some(action) = submodule_action {
                    self.handle_sidebar_action(&ctx, action);
                    return;
                }
                if let Some(action) = nested_action {
                    self.nested_repository_action(action);
                    return;
                }
                if let Some(choice) = encoding_choice {
                    self.set_file_encoding(&file.path, choice);
                }
                if let Some(act) = diff_action {
                    match act {
                        DiffAction::ClearSelection => {
                            self.inspector_state.diff_selection.clear_selection();
                        }
                        DiffAction::ShowWhitespaceChanges => {
                            self.toggle_trim_whitespace();
                        }
                        DiffAction::ShowLineHistory => self.show_selected_lines_history(),
                        DiffAction::StageSelectedLines => {
                            let patch_opt = self.build_diff_selection_patch(diff, &file.path, SelectedPatchMode::Stage);
                            if let Some(patch) = patch_opt {
                                let path = file.path.clone();
                                self.queue_local_job(
                                    "Staging selected lines",
                                    Some(JobFollowUp::ReloadDiff { file: file.clone(), source: DiffSource::Unstaged }),
                                    move |root| {
                                        stage_selected_patch(root, &patch)
                                            .map(|_| format!("Staged selected changes in {}", path))
                                            .map_err(|e| format!("Stage selected failed: {}", e))
                                    },
                                );
                            } else {
                                self.set_status("No valid changes selected to stage");
                            }
                        }
                        DiffAction::DiscardSelectedLines => {
                            let patch_opt = self.build_diff_selection_patch(diff, &file.path, SelectedPatchMode::Discard);
                            if let Some(patch) = patch_opt {
                                self.request_destructive(DestructiveAction::DiscardSelectedPatch {
                                    file: file.clone(),
                                    patch,
                                });
                            } else {
                                self.set_status("No valid changes selected to discard");
                            }
                        }
                        DiffAction::UnstageSelectedLines => {
                            let patch_opt = self.build_diff_selection_patch(diff, &file.path, SelectedPatchMode::Unstage);
                            if let Some(patch) = patch_opt {
                                let path = file.path.clone();
                                self.queue_local_job(
                                    "Unstaging selected lines",
                                    Some(JobFollowUp::ReloadDiff { file: file.clone(), source: DiffSource::Staged }),
                                    move |root| {
                                        unstage_selected_patch(root, &patch)
                                            .map(|_| format!("Unstaged selected changes in {}", path))
                                            .map_err(|e| format!("Unstage selected failed: {}", e))
                                    },
                                );
                            } else {
                                self.set_status("No valid changes selected to unstage");
                            }
                        }
                        DiffAction::StageHunk(hunk_idx) => {
                            let patch_opt = self.build_hunk_patch(diff, &file.path, hunk_idx, SelectedPatchMode::Stage);
                            if let Some(patch) = patch_opt {
                                let path = file.path.clone();
                                self.queue_local_job(
                                    "Staging hunk",
                                    Some(JobFollowUp::ReloadDiff { file: file.clone(), source: DiffSource::Unstaged }),
                                    move |root| {
                                        stage_hunk(root, &patch)
                                            .map(|_| format!("Staged hunk in {}", path))
                                            .map_err(|e| format!("Stage hunk failed: {}", e))
                                    },
                                );
                            } else {
                                self.set_status("No valid changes in hunk to stage");
                            }
                        }
                        DiffAction::DiscardHunk(hunk_idx) => {
                            let patch_opt = self.build_hunk_patch(diff, &file.path, hunk_idx, SelectedPatchMode::Discard);
                            if let Some(patch) = patch_opt {
                                self.request_destructive(DestructiveAction::DiscardHunkPatch {
                                    file: file.clone(),
                                    patch,
                                });
                            } else {
                                self.set_status("No valid changes in hunk to discard");
                            }
                        }
                        DiffAction::UnstageHunk(hunk_idx) => {
                            let patch_opt = self.build_hunk_patch(diff, &file.path, hunk_idx, SelectedPatchMode::Unstage);
                            if let Some(patch) = patch_opt {
                                let path = file.path.clone();
                                self.queue_local_job(
                                    "Unstaging hunk",
                                    Some(JobFollowUp::ReloadDiff { file: file.clone(), source: DiffSource::Staged }),
                                    move |root| {
                                        unstage_hunk(root, &patch)
                                            .map(|_| format!("Unstaged hunk in {}", path))
                                            .map_err(|e| format!("Unstage hunk failed: {}", e))
                                    },
                                );
                            } else {
                                self.set_status("No valid changes in hunk to unstage");
                            }
                        }
                    }
                }

                let typing = ui.ctx().egui_wants_keyboard_input();
                let back_taken = self.back_keys_taken;
                let mouse_back = !back_taken
                    && ui.input(|i| {
                        super::shortcuts::mouse_back_pressed(i)
                            || (!typing && i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft))
                    });

                if mouse_back {
                    close_diff = true;
                }

                if close_diff {
                    self.inspector_state.selected_file = None;
                    self.inspector_state.diff_content = None;
                    self.inspector_state.diff_selection.clear();
                    self.diff_blame_active = false;
                    self.diff_blame = file_reads::BlameView::default();
                    self.diff_file_mode = false;
                    self.diff_history_active = false;
                    self.active_diff_source = None;
                    self.image_diff_state.reset_cache();
                    self.hex_diff_state.reset_cache();
                    self.hex_diff_override = None;
                }
            } else if let (Some(file_path), Some(content)) = (&self.editor_file_path.clone(), &self.editor_file_content.clone()) {
                let mut toggle_blame = false;
                let mut close_editor = false;
                let revision = self.editor_revision.clone();
                let text_options = TextOptions {
                    word_wrap: self.config.diff_word_wrap,
                    encoding: self.editor_encoding,
                    encoding_guessed: self.file_encodings.get(file_path).is_some_and(|c| c == ctrlgit_core::encoding::GUESS),
                    invalid_text: self.editor_has_invalid_text,
                    history_active: self.editor_history_active,
                    image_shown: is_image_path(file_path)
                        && !self.editor_blame_active
                        && !self.editor_edit_mode
                        && !self.editor_history_active,
                    markdown: crate::markdown::is_markdown_path(file_path),
                    preview: self.editor_preview
                        && !self.editor_blame_active
                        && !self.editor_edit_mode
                        && !self.editor_history_active,
                    revision: revision.as_deref(),
                    diagrams: self.markdown.diagrams,
                };
                let previewing = text_options.markdown && text_options.preview;
                let image_shown = text_options.image_shown;
                let mut text_requests = TextRequests {
                    edit_active: self.editor_edit_mode,
                    edit_dirty: self.editors.get(file_path).is_some_and(|e| e.is_dirty()),
                    ..Default::default()
                };
                let mut other_body = None;

                // Esc is handled with the other keys: it closes the search and drops the
                // selection before it closes the file.
                // Alt+← moves a word back while the file is being edited.
                let typing = ui.ctx().egui_wants_keyboard_input();
                let back_taken = self.back_keys_taken;
                let editor_back = !back_taken
                    && ui.input(|i| {
                        super::shortcuts::mouse_back_pressed(i)
                            || (!typing && i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft))
                    });
                // Back along the preview's links first, then to the diff the preview was opened
                // from, then out of the file.
                if editor_back && !self.preview_go_back() {
                    if self.back_to_change_diff() {
                        return;
                    }
                    close_editor = true;
                }

                // A commit's file offers the history of the lines selected in it.
                self.editor_view.offer_line_history = revision.is_some();
                self.keep_editor_text_coming(file_path);
                if self.editor_blame_active {
                    self.keep_editor_blame_on(file_path);
                }
                render_file_editor_view(
                    ui,
                    file_path,
                    content,
                    &self.editor_file_text,
                    self.editor_blame_active.then_some(&self.editor_blame),
                    self.config.blame_enabled,
                    BlameHeat::from_config(&self.config),
                    &mut toggle_blame,
                    &mut close_editor,
                    &text_options,
                    &mut text_requests,
                    &mut self.editor_view,
                    &mut |ui| other_body = Some(ui.available_rect_before_wrap()),
                );
                if let Some(rect) = other_body {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                        if self.editor_history_active {
                            self.keep_file_history_on(file_path, self.editor_revision.clone());
                            self.render_history_body(ui);
                        } else if previewing {
                            self.render_markdown_preview(ui);
                        } else if self.editor_edit_mode {
                            self.render_editor_file_body(ui, file_path);
                        } else if image_shown {
                            self.render_file_image(ui, file_path);
                        }
                    });
                }
                if text_requests.toggle_edit {
                    self.editor_edit_mode = !self.editor_edit_mode;
                    if self.editor_edit_mode {
                        self.editor_blame_active = false;
                        self.editor_history_active = false;
                        // Asked again: a file that could not be opened is tried once more.
                        self.editor_open_error = None;
                        let target = EditTarget::of_view(&self.editor_view);
                        let spot = self.editor_view.scrolled;
                        if let Some(editor) = self.editors.get_mut(file_path) {
                            editor.reload_if_clean(&self.repo_root);
                            editor.go_to_spot(target, spot);
                            editor.take_keyboard();
                        } else if let Ok(mut editor) = CodeEditor::open(&self.repo_root, file_path)
                        {
                            editor.go_to_spot(target, spot);
                            editor.take_keyboard();
                            self.editors.insert(file_path.to_string(), editor);
                        }
                    } else {
                        // Back to the view where the editor left the file, caret and all.
                        if let Some(editor) = self.editors.get(file_path) {
                            self.editor_view.scroll_to = editor.spot();
                            if let Some(selection) = editor.selection() {
                                self.editor_view.selection = Some(selection);
                            }
                            // The text the editor left is not the one on screen (it was just
                            // saved): waited for, or the line to go back to would be looked for
                            // in the old one.
                            if !editor.is_dirty() && editor.stamp() != self.editor_file_stamp {
                                self.await_editor_text();
                            }
                        }
                        self.load_editor_file(file_path);
                    }
                }
                if std::mem::take(&mut self.editor_view.line_history_asked) {
                    self.show_selected_lines_history();
                }
                if let Some(commit) = text_requests.blame.select_commit.take() {
                    self.blame_jump_commit = Some(commit);
                }
                if text_requests.blame.show_anyway {
                    self.show_large_blame(file_reads::BlameTarget::Editor);
                }
                if text_requests.show_anyway {
                    self.show_large_editor_file(file_path);
                }
                if let (Some(line), Some(rev)) = (text_requests.blame.line_history, revision.clone()) {
                    self.open_line_history(super::line_history::LineHistoryTarget {
                        rev,
                        path: file_path.clone(),
                        start: line,
                        end: line,
                    });
                }
                if text_requests.save_edit {
                    self.save_editor_file(file_path);
                }
                if let Some(forward) = text_requests.step_file {
                    self.step_inspector_file(forward);
                }
                if text_requests.reveal_in_folder {
                    self.reveal_path_in_folder(file_path);
                }
                if text_requests.filter_graph {
                    self.set_graph_path_filter(Some(file_path.clone()));
                    close_editor = true;
                }
                if text_requests.toggle_history {
                    self.editor_history_active = !self.editor_history_active;
                    if self.editor_history_active {
                        self.editor_blame_active = false;
                        self.editor_edit_mode = false;
                        self.open_file_history(file_path, self.editor_revision.clone());
                    }
                }
                if text_requests.toggle_diagrams {
                    self.toggle_mermaid_diagrams();
                }
                if text_requests.toggle_preview {
                    self.toggle_markdown_preview();
                }
                if text_requests.toggle_wrap {
                    self.toggle_word_wrap();
                }
                if let Some(choice) = text_requests.encoding {
                    self.set_file_encoding(file_path, choice);
                }

                if toggle_blame {
                    self.toggle_blame(file_reads::BlameTarget::Editor);
                }

                if close_editor {
                    self.close_file_view();
                    self.editor_history_active = false;
                    self.editor_edit_mode = false;
                }
            } else if let Some(ref repo) = self.repo_state {
                let branch_colors = self.config.graph_branch_label_colors;

                let keyboard = !self.dialog_on_top();
                // Delete drops the commits selected (asking first) when the keys are the graph's:
                // not a dialog's, a menu's, a field's, the sidebar's or the file list's.
                let drop_key = keyboard
                    && self.sidebar_state.picks.is_empty()
                    && !self.sidebar_state.keys.active
                    && !self.inspector_hovered
                    && !ui.ctx().egui_wants_keyboard_input()
                    && !egui::Popup::is_any_open(ui.ctx())
                    && !self.selected_hashes.contains("WORKTREE")
                    && !self.selected_hashes.is_empty()
                    && ui.input(crate::keys::delete_pressed);
                self.graph_state.show_avatars = self.config.graph_avatars;
                let action = render_graph_canvas(
                    ui,
                    &mut self.graph_state,
                    repo,
                    &self.selected_hashes,
                    branch_colors,
                    keyboard,
                    (&self.inspector_state.commit_message, &self.inspector_state.commit_description),
                )
                .or_else(|| {
                    drop_key.then(|| GraphAction::DropCommits(self.selected_hashes.iter().cloned().collect()))
                });
                // What takes the merge tool's place: nothing, while its picks are not saved.
                let shows_other = matches!(
                    action,
                    Some(
                        GraphAction::SelectCommit(_)
                            | GraphAction::OpenCommitDiff(_)
                            | GraphAction::ToggleSelectCommit(_)
                            | GraphAction::SelectRange(_)
                            | GraphAction::OpenWorkingChanges
                    )
                );
                let action = action.filter(|_| !(shows_other && self.merge_picks_stay()));
                if let (Some(action), Some(repo)) = (action, self.repo_state.as_ref()) {
                    match action {
                        GraphAction::SelectCommit(hash) => {
                            self.select_commit_in_graph(hash);
                        }
                        GraphAction::OpenCommitDiff(hash) => {
                            self.select_commit_in_graph(hash);
                            // The details arrive in the background; open the first file then.
                            self.open_first_file_on_detail = Some(self.commit_detail_request_id);
                        }
                        GraphAction::ToggleSelectCommit(hash) => {
                            if self.selected_hashes.contains(&hash) {
                                self.selected_hashes.remove(&hash);
                            } else {
                                self.selected_hashes.insert(hash);
                            }
                            self.update_commit_selection_details();
                        }
                        GraphAction::SelectRange(hash) => {
                            let row_of = |wanted: &str| repo.rows.iter().position(|r| r.hash == wanted);
                            let anchor = self.graph_state.last_clicked_hash.as_deref().and_then(row_of);
                            if let Some(end_idx) = row_of(&hash) {
                                // The commit the range started from is gone (history moved):
                                // only the one clicked.
                                let start_idx = anchor.unwrap_or(end_idx);
                                self.selected_hashes = history_range(&repo.rows, start_idx, end_idx).into_iter().collect();
                                if anchor.is_none() {
                                    self.graph_state.last_clicked_hash = Some(hash);
                                }
                            }
                            self.update_commit_selection_details();
                        }
                        GraphAction::Checkout(hash) => {
                            self.checkout_branch(&hash);
                        }
                        GraphAction::CheckoutBranch(ref_name) => {
                            self.checkout_branch(&ref_name);
                        }
                        GraphAction::CheckoutTag(tag_name) => {
                            let tag = self.tag_revision(&tag_name);
                            self.checkout_branch(&tag);
                        }
                        GraphAction::FastForward(target) => {
                            let root = self.repo_root.clone();
                            self.queue_asking_git_autostash(&root, super::actions::fast_forward_run(target));
                        }
                        GraphAction::CreateBranchPrompt(hash) => {
                            self.open_dialog(self.repo_root.clone(), PromptModal::CreateBranch { at: hash, name: String::new() });
                        }
                        GraphAction::CreateTagPrompt(hash) => {
                            self.open_dialog(self.repo_root.clone(), PromptModal::CreateTag {
                                at: hash,
                                name: String::new(),
                                message: String::new(),
                                sign: false,
                            });
                        }
                        GraphAction::CompareCommits { from, to } => {
                            self.compare_base = from.clone();
                            self.compare_target = to.clone();
                            self.active_tab = AppTab::Compare;
                        }
                        GraphAction::StashChanges => {
                            self.quick_stash();
                        }
                        GraphAction::StashStaged => {
                            self.run_git_action_async("Stash staged changes", |root| stash_push(&root, None, true, Some("CtrlGit staged stash")).map_err(|e| e.to_string()));
                        }
                        GraphAction::StashPrompt => {
                            self.open_dialog(self.repo_root.clone(), PromptModal::StashSave {
                                message: String::new(),
                                staged_only: false,
                                include_untracked: true,
                                paths: None,
                            });
                        }
                        GraphAction::ApplyStash(ref_name) => self.apply_stash_shown(&ref_name, false),
                        GraphAction::PopStash(ref_name) => self.apply_stash_shown(&ref_name, true),
                        GraphAction::DropStash(ref_name) => self.drop_stash_shown(&ref_name),
                        GraphAction::BranchFromStashPrompt(ref_name) => self.branch_from_stash_shown(&ref_name),
                        GraphAction::DeleteBranch(name) => {
                            self.delete_local_branch(name);
                        }
                        GraphAction::Branch(action) => {
                            self.handle_branch_action(ui.ctx(), action);
                        }
                        GraphAction::DeleteRemoteBranchPrompt(name) => {
                            // As from the sidebar: one confirmation, which names the remote
                            // (interface review of 0.33, X1).
                            self.request_destructive(DestructiveAction::DeleteRemoteBranches {
                                names: vec![name],
                            });
                        }
                        GraphAction::DeleteTag(name) => {
                            self.request_destructive(self.delete_tags(vec![name]));
                        }
                        GraphAction::ToggleMuteTag(tag) => {
                            self.toggle_mute_tag(tag);
                        }
                        GraphAction::ToggleMuteStash(stash) => {
                            // By commit id, as from the sidebar.
                            let name = repo
                                .stashes
                                .iter()
                                .find(|s| s.hash == stash)
                                .map(|s| s.r#ref.clone())
                                .unwrap_or_else(|| stash.clone());
                            self.toggle_mute_stash(stash, &name);
                        }
                        GraphAction::DeleteRemoteTagPrompt(tag) => {
                            self.confirm_delete_remote_tag(tag);
                        }
                        GraphAction::DeleteRemoteTagFrom { tag, remote } => {
                            self.open_dialog(
                                self.repo_root.clone(),
                                PromptModal::DeleteRemoteTagConfirm { tag, remote },
                            );
                        }
                        GraphAction::FetchRemoteTag { remote, tag } => {
                            self.restore_remote_tag(remote, tag);
                        }
                        GraphAction::DeleteAllBranchesPrompt { commit_hash, branches } => {
                            self.open_dialog(self.repo_root.clone(), PromptModal::DeleteAllBranchesConfirm {
                                commit_hash,
                                branches,
                                force: false,
                            });
                        }
                        GraphAction::DeleteAllTagsPrompt { commit_hash, tags } => {
                            let remotes_said = tags_on_remotes_said(self.repo_state.as_ref(), &tags);
                            self.open_dialog(self.repo_root.clone(), PromptModal::DeleteAllTagsConfirm {
                                commit_hash,
                                tags,
                                remotes_said,
                            });
                        }
                        GraphAction::PushTag(name) => self.push_tags(vec![name], false),
                        GraphAction::CopyBranchName(name) => {
                            ctx.copy_text(name.clone());
                            self.set_status(format!("Copied the branch name: {name}"));
                        }
                        GraphAction::CopyTagName(name) => {
                            ctx.copy_text(name.clone());
                            self.set_status(format!("Copied the tag name: {name}"));
                        }
                        GraphAction::StageAll => self.stage_all_changes(),
                        GraphAction::UnstageAll => self.unstage_all_changes(),
                        GraphAction::DiscardAll => {
                            self.request_destructive(self.discard_all_action());
                        }
                        GraphAction::ExportCommitPatch(hash) => {
                            let subject = self.repo_state.as_ref().and_then(|repo| repo.rows.iter().find(|r| r.hash == hash)).map(|r| r.subject.clone()).unwrap_or_else(|| "commit".to_string());
                            self.open_export_commit_patch_prompt(&hash, &subject);
                        }
                        GraphAction::ExportWorkingPatch(staged) => {
                            self.open_export_working_patch_prompt(staged);
                        }
                        GraphAction::ViewTagDetails(name) => self.open_tag_detail(name),
                        GraphAction::ExportArchive(tree_ish) => {
                            // A tag's, or a commit's by its id.
                            let tree_ish = self.tag_revision(&tree_ish);
                            self.open_export_archive_prompt(&tree_ish);
                        }
                        GraphAction::ApplyPatch => {
                            self.open_apply_patch_prompt();
                        }
                        GraphAction::CherryPick(hashes) => self.replay_commits(false, hashes),
                        GraphAction::RewordCommits(hashes) => {
                            self.open_branch_rebase_editor(&hashes, true);
                        }
                        GraphAction::SquashCommits(hashes) => self.open_branch_rebase_editor_with(
                            &hashes,
                            Some(ctrlgit_core::interactive_rebase::RebaseAction::Squash),
                            false,
                        ),
                        GraphAction::CopyHashes(hashes) => {
                            ui.ctx().copy_text(hashes.join("\n"));
                            self.set_status(format!("Copied {} commit hashes", hashes.len()));
                        }
                        GraphAction::InteractiveRebase(hash) => {
                            self.open_branch_rebase_editor(&[hash], false);
                        }
                        GraphAction::DropCommits(hashes) => self.request_drop_commits(hashes),
                        GraphAction::AutosquashRebase(hash) => {
                            self.open_branch_rebase_editor_ext(&[hash], false, true);
                        }
                        GraphAction::CreateFixupCommit(target) => {
                            self.run_git_action_async("Creating fixup commit", move |root| {
                                ctrlgit_core::ops::create_fixup_commit(&root, &target)
                                    .map(|_| ())
                                    .map_err(|e| format!("Failed to create fixup commit: {e}"))
                            });
                        }
                        GraphAction::CreateSquashCommit(target) => {
                            self.open_dialog(self.repo_root.clone(), PromptModal::CreateSquashCommit {
                                target,
                                message: String::new(),
                            });
                        }
                        GraphAction::CommitDropped { source, target } => {
                            let source_summary = self.repo_state.as_ref()
                                .and_then(|r| r.rows.iter().find(|row| row.hash == source).map(|row| row.subject.clone()))
                                .unwrap_or_default();
                            let target_summary = self.repo_state.as_ref()
                                .and_then(|r| r.rows.iter().find(|row| row.hash == target).map(|row| row.subject.clone()))
                                .unwrap_or_default();
                            self.open_dialog(self.repo_root.clone(), PromptModal::CommitDropAction {
                                source_hash: source,
                                source_summary,
                                target_hash: target,
                                target_summary,
                            });
                        }
                        GraphAction::Revert(hashes) => self.replay_commits(true, hashes),
                        // Asked about first when `merge.autoStash` or `rebase.autoStash` would delete
                        // something (the release review of 2026-12-07, I2).
                        GraphAction::Merge(hash) => {
                            let root = self.repo_root.clone();
                            let autostashes = super::git_autostash::Autostashes::Merge {
                                target: hash.clone(),
                                into: None,
                                fast_forward_only: false,
                            };
                            let run = super::git_autostash::GitAutostashRun::when(
                                autostashes,
                                "Merging",
                                "merge",
                                "Nothing was merged",
                                false,
                                move |root| {
                                    merge(root, &hash)
                                        .map(|_| format!("Merged commit {}", &hash[..7.min(hash.len())]))
                                        .map_err(|e| format!("Merge failed: {e}"))
                                },
                            );
                            self.queue_asking_git_autostash(&root, run);
                        }
                        GraphAction::Rebase(hash) => {
                            // Its own label: the kept job to retry is found by it.
                            let label = format!("Rebasing onto {}", &hash[..7.min(hash.len())]);
                            let root = self.repo_root.clone();
                            let run = super::git_autostash::GitAutostashRun::when(
                                super::git_autostash::Autostashes::Setting(
                                    ctrlgit_core::ops::AutostashSetting::Rebase,
                                ),
                                label,
                                "rebase",
                                "Nothing was rebased",
                                true,
                                move |root| {
                                    rebase(root, &hash, None)
                                        .map(|moved| {
                                            format!(
                                                "Rebased onto {}.{}",
                                                &hash[..7.min(hash.len())],
                                                super::branch_tools::stacked_note(&moved)
                                            )
                                        })
                                        .map_err(super::branch_tools::rebase_failed)
                                },
                            );
                            self.queue_asking_git_autostash(&root, run);
                        }
                        GraphAction::Reset { hash, mode } if mode == "hard" => {
                            self.request_destructive(DestructiveAction::HardReset { hash });
                        }
                        GraphAction::Reset { hash, mode } => {
                            self.queue_local_job("Resetting", None, move |root| {
                                reset(root, &hash, &mode)
                                    .map(|_| format!("Reset ({}) to {}", mode, &hash[..7.min(hash.len())]))
                                    .map_err(|e| format!("Reset failed: {e}"))
                            });
                        }
                        GraphAction::BisectStart { bad, good } => self.start_bisect(bad, good),
                        GraphAction::BisectMark(verdict, hash) => self.mark_bisect(verdict, Some(hash)),
                        GraphAction::BisectOpen => self.bisect_open = true,
                        GraphAction::BisectStop => self.finish_bisect(None),
                        GraphAction::RewordCommit(hash) => {
                            self.open_reword_prompt(hash);
                        }
                        GraphAction::CopySubject(subject) => {
                            ui.ctx().copy_text(subject);
                            self.set_status("Copied the commit subject");
                        }
                        GraphAction::CopyMessage(hash) => self.read_then(
                            "copy-message",
                            move |root| ctrlgit_core::ops::commit_message(root, &hash),
                            |app, read| match read {
                                Ok(message) => {
                                    app.repaint.copy_text(message);
                                    app.set_status("Copied the commit message");
                                }
                                Err(e) => app.set_status(format!("Could not read the commit message: {e}")),
                            },
                        ),
                        GraphAction::OpenCommitOnService(hash) => self.open_commit_on_service(&hash),
                        GraphAction::OpenCommitInDiffTool { hash, parents } => {
                            self.commit_in_diff_tool(hash, parents)
                        }
                        GraphAction::CopyCommitLink(hash) => self.copy_commit_link(ui.ctx(), &hash),
                        GraphAction::SearchCode(hash) => self.open_code_search(hash),
                        GraphAction::CopySha(hash) => {
                            ui.ctx().copy_text(hash.clone());
                            self.set_status(format!("Copied the commit hash: {hash}"));
                        }
                        GraphAction::OpenWorkingChanges => {
                            self.selected_hashes.clear();
                            self.selected_hashes.insert("WORKTREE".to_string());
                            self.commit_detail = None;
                            self.multi_commit_detail = None;
                            self.inspector_state.selected_file = None;
                            self.inspector_state.diff_content = None;
                            self.inspector_state.diff_selection.clear();
                            self.inspector_state.is_working_tree = true;
                            self.inspector_state.is_staged = false;
                            self.graph_state.scroll_to_hash = None;
                            self.graph_state.target_scroll_y = None;
                            self.graph_state.scroll_anim_start_time = None;
                        }
                        GraphAction::LoadMore => {
                            let busy = self.more_commits_epoch == Some(self.graph_rows_epoch);
                            if !self.is_refreshing && !busy && repo.has_more {
                                self.load_more_commits(MORE_COMMITS_PAGE);
                            } else {
                                // Not asked this frame: the reason is not another read's.
                                #[cfg(test)]
                                crate::test_trace::take_reason();
                            }
                        }
                    }
                }
            } else if self.is_refreshing {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.spinner();
                        ui.add_space(8.0);
                        let repo_name = std::path::Path::new(&self.repo_root)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("repository");
                        ui.label(egui::RichText::new(format!("Loading {}...", repo_name)).font(font_heading()).color(text_dim()));
                    });
                });
            } else {
                self.render_first_screen(ui);
            }
        });
    }

    /// The first screen: nothing open (a first start among them). The Graph tab shows it, and
    /// Compare and Reflog show it too rather than ask git about no repository (interface review
    /// of 0.33, F1).
    pub(super) fn render_first_screen(&mut self, ui: &mut egui::Ui) {
        // Nothing open (a first start among them): what the window is for, and the
        // three ways in, as git clients usually offer them. The window
        // is theirs (`first_screen_alone`); in a short one the room above them gives
        // way, and what is left scrolls: at the smallest size, with eight recent
        // repositories, the list goes past the window's bottom (review 2026-12-01b, M4).
        let room = ui.available_height();
        let drawn_id = egui::Id::unique("first_screen_height");
        let drawn: f32 = ui.ctx().data(|d| d.get_temp(drawn_id)).unwrap_or(0.0);
        let above = (room * 0.3).min(room - drawn - 16.0).max(16.0);
        egui::ScrollArea::vertical()
            .id_salt("first_screen")
            .auto_shrink([false, false])
            .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(above);
                let top = ui.min_rect().bottom();
                crate::icons::ui_codicon(ui, Codicon::GitBranch, ui_px(34.0), text_dim());
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("No repository open")
                        .font(font_heading())
                        .color(text_primary()),
                );
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new("Open a folder that holds one, or clone or create one.")
                        .font(font_small())
                        .color(text_muted()),
                );
                ui.add_space(14.0);
                // One width for the three, the widest label's.
                let way_in = vec2(ui_px(220.0), 0.0);
                if ui
                    .add_sized(way_in, crate::buttons::solid_button(
                        "Open a Repository…",
                        crate::buttons::Tone::Accent,
                    ))
                    .on_hover_text(crate::keys::Shortcut::OpenRepository.hint("Choose a repository's folder"))
                    .clicked()
                {
                    self.open_repository_dialog();
                }
                ui.add_space(6.0);
                if ui
                    .add_sized(way_in, egui::Button::new("Clone a Repository…"))
                    .on_hover_text(crate::keys::Shortcut::CloneRepository.hint("Clone from a URL or from an account's repositories"))
                    .clicked()
                {
                    self.open_clone_dialog();
                }
                ui.add_space(6.0);
                if ui
                    .add_sized(way_in, egui::Button::new("Create a New Repository…"))
                    .on_hover_text("Start a new repository, with a .gitignore, a license, a README and a remote if you want them")
                    .clicked()
                {
                    self.open_init_dialog();
                }
                // The repositories opened last, one click away.
                let recent: Vec<String> = self
                    .config
                    .recent_repos
                    .iter()
                    .filter(|path| !path.trim().is_empty())
                    .take(WELCOME_RECENT_REPOS)
                    .cloned()
                    .collect();
                if !recent.is_empty() {
                    ui.add_space(22.0);
                    ui.label(
                        egui::RichText::new("Recent")
                            .font(font_small())
                            .strong()
                            .color(text_muted()),
                    );
                    ui.add_space(4.0);
                    let width = ui.available_width().min(ui_px(420.0));
                    for path in recent {
                        let name = repo_display_name(&path);
                        let row = ui.allocate_ui(vec2(width, 0.0), |ui| {
                            ui.horizontal(|ui| {
                                let link = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&name)
                                            .font(font_body())
                                            .color(accent()),
                                    )
                                    .truncate()
                                    .sense(Sense::click()),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&path)
                                            .font(font_small())
                                            .color(text_dim()),
                                    )
                                    .truncate(),
                                );
                                link
                            })
                            .inner
                        });
                        let link = row
                            .inner
                            .on_hover_text(format!("Open {path}"))
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if link.clicked() {
                            self.open_repository(path);
                        }
                    }
                }
                // How tall it is under the room above, for the next frame's room.
                let height = (ui.min_rect().bottom() - top).ceil();
                if height != drawn {
                    ui.ctx().data_mut(|d| d.insert_temp(drawn_id, height));
                    ui.ctx().request_repaint();
                }
            });
            });
    }
}

/// How many recent repositories the first screen lists.
const WELCOME_RECENT_REPOS: usize = 8;

impl CtrlGitApp {
    /// The branch checked out as the window shows it: the one a click means.
    pub(super) fn branch_shown(&self) -> Option<String> {
        self.repo_state
            .as_ref()
            .and_then(|repo| repo.branch.clone())
    }

    /// Commits `message` (the commit box, Ctrl+Enter or the command palette), then pushes when
    /// `push`. Queued behind any staging still running, so it commits exactly what was staged
    /// before the click.
    pub(super) fn commit_staged(
        &mut self,
        message: String,
        amend: bool,
        signoff: bool,
        gpg_sign: bool,
        push: bool,
    ) {
        if let Some(refusal) = self.unfinished_submodule_staged() {
            self.set_status(refusal);
            return;
        }
        self.record_commit_message(&message);
        let (summary, description) = crate::inspector::panel_kit::split_message(&message);
        let done = commit_done_message(&summary, amend);
        // An amended commit that was pushed needs a force push, which is never automatic: the
        // push git refuses is explained (`push_refusal`), and *Force Push* asks
        // before anything replaces the old commit.
        let follow_up = JobFollowUp::Commit {
            summary,
            description,
            push: self.branch_shown().filter(|_| push),
        };
        let gpg_sign_opt = if gpg_sign {
            Some(true)
        } else if self.inspector_state.gpg_sign_toggled {
            Some(false)
        } else {
            None
        };
        self.queue_local_job("Committing", Some(follow_up), move |root| {
            ctrlgit_core::ops::commit_changes_ext(root, &message, amend, signoff, gpg_sign_opt)
                .map(|_| done)
                .map_err(|e| format!("Commit failed: {}", e))
        });
    }
}

/// From which width (at the design font size) the bar over a diff shows the buttons that
/// stage or discard the whole file.
const WHOLE_FILE_BUTTONS_FROM: f32 = 840.0;

/// What the status bar says after a commit: that it happened, then which one. The subject goes
/// on a line of its own: only a status's first line is read for whether it tells of a failure,
/// so "fix: retry when the upload failed" stays good news.
fn commit_done_message(summary: &str, amend: bool) -> String {
    let done = if amend {
        "Last commit amended"
    } else {
        "Changes committed"
    };
    match summary.trim() {
        "" => done.to_string(),
        subject => format!("{done}\n{subject}"),
    }
}

/// The commits `picking` made, as a selection and the newest, when it made any.
fn made_selection(picking: &super::Picking) -> Option<(HashSet<String>, Option<String>)> {
    let made = &picking.made.get()?.commits;
    Some((made.iter().cloned().collect(), made.first().cloned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_commit_is_told_with_its_subject_on_a_line_of_its_own() {
        assert_eq!(
            commit_done_message("Add the parser", false),
            "Changes committed\nAdd the parser"
        );
        assert_eq!(
            commit_done_message("  Add the parser ", true),
            "Last commit amended\nAdd the parser"
        );
        assert_eq!(commit_done_message(" ", false), "Changes committed");
        // A subject that tells of a failure is still a commit that worked.
        let told = commit_done_message("fix: retry when the upload failed", false);
        assert!(!is_failure_status(&told), "{told}");
        assert!(is_success_status(&told), "{told}");
    }

    #[test]
    fn good_news_and_failures_are_told_apart() {
        for done in [
            "Push completed",
            "Changes committed",
            "Last commit amended",
            "Created tag 'v1'",
            "Renamed 'a' to 'b'",
        ] {
            assert!(is_success_status(done), "{done}");
            assert!(!is_failure_status(done), "{done}");
        }
        for failed in [
            "Push failed: no route",
            "Could not stage a.txt",
            "Error: locked",
        ] {
            assert!(!is_success_status(failed), "{failed}");
            assert!(is_failure_status(failed), "{failed}");
        }
        for news in ["Fetching…", "Nothing is staged: stage the files"] {
            assert!(!is_success_status(news), "{news}");
            assert!(!is_failure_status(news), "{news}");
        }
        assert_eq!(commits(1), "1 commit");
        assert_eq!(commits(0), "0 commits");
        assert_eq!(commits(12), "12 commits");
    }
}
