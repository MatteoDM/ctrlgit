//! What the panels' actions do: the sidebar's (`SidebarAction`), the branch menus' and drags'
//! (`BranchAction`, `DropAction`), and the command palette's (`PaletteCommand`).

use super::*;

impl CtrlGitApp {
    /// Runs a sidebar action as a click in the sidebar would, for tests that skip its menus.
    #[cfg(test)]
    pub(crate) fn handle_sidebar_action(&mut self, ctx: &egui::Context, action: SidebarAction) {
        let mut next_open_repo = None;
        self.dispatch_sidebar_action(ctx, action, &mut next_open_repo);
        if let Some(path) = next_open_repo {
            self.open_repository(path);
        }
    }

    pub(super) fn dispatch_sidebar_action(
        &mut self,
        ctx: &egui::Context,
        action: SidebarAction,
        next_open_repo: &mut Option<String>,
    ) {
        match action {
            SidebarAction::SelectCommit(hash) => {
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.select_commit(hash);
                self.active_tab = AppTab::Graph;
            }
            SidebarAction::CheckoutBranch(branch) => {
                self.checkout_branch(&branch);
            }
            SidebarAction::CreateBranchPrompt(at) => {
                self.prompt_modal = Some(PromptModal::CreateBranch {
                    at,
                    name: String::new(),
                });
            }
            SidebarAction::CreateTagPrompt(at) => {
                self.prompt_modal = Some(PromptModal::CreateTag {
                    at,
                    name: String::new(),
                    message: String::new(),
                    sign: false,
                });
            }
            SidebarAction::ViewTagDetails(name) => self.open_tag_detail(name),
            SidebarAction::SoloRemoteBranch(branch) => {
                self.set_solo(Some(crate::branch_menu::remote_solo_ref(&branch)));
            }
            SidebarAction::ExitSolo => self.set_solo(None),
            SidebarAction::ToggleMuteBranch(branch) => {
                if self.muted_branches.contains(&branch) {
                    self.muted_branches.remove(&branch);
                    self.set_status(format!("Showing branch '{branch}' in graph"));
                } else {
                    self.muted_branches.insert(branch.clone());
                    self.set_status(format!("Hiding branch '{branch}' in graph"));
                }
                self.sidebar_state.muted_branches = self.muted_branches.clone();
                self.refresh_state();
            }
            SidebarAction::ToggleMuteAllLocalBranches => {
                if let Some(repo) = &self.repo_state {
                    let all_muted = !repo.branches.is_empty()
                        && repo
                            .branches
                            .iter()
                            .all(|b| self.muted_branches.contains(&b.name));
                    if all_muted {
                        for b in &repo.branches {
                            self.muted_branches.remove(&b.name);
                        }
                        self.set_status("Showing all local branches in graph");
                    } else {
                        for b in &repo.branches {
                            self.muted_branches.insert(b.name.clone());
                        }
                        self.set_status("Hiding all local branches from graph");
                    }
                    self.sidebar_state.muted_branches = self.muted_branches.clone();
                    self.refresh_state();
                }
            }
            SidebarAction::ToggleMuteAllRemoteBranches => {
                if let Some(repo) = &self.repo_state {
                    let all_muted = !repo.remote_branches.is_empty()
                        && repo
                            .remote_branches
                            .iter()
                            .all(|rb| self.muted_branches.contains(&rb.name));
                    if all_muted {
                        for rb in &repo.remote_branches {
                            self.muted_branches.remove(&rb.name);
                        }
                        self.set_status("Showing all remote branches in graph");
                    } else {
                        for rb in &repo.remote_branches {
                            self.muted_branches.insert(rb.name.clone());
                        }
                        self.set_status("Hiding all remote branches from graph");
                    }
                    self.sidebar_state.muted_branches = self.muted_branches.clone();
                    self.refresh_state();
                }
            }
            SidebarAction::ToggleMuteBranchFolder { folder, branches } => {
                let all_muted = branches
                    .iter()
                    .all(|name| self.muted_branches.contains(name));
                if all_muted {
                    for name in &branches {
                        self.muted_branches.remove(name);
                    }
                    self.set_status(format!("Showing the branches in '{folder}' in graph"));
                } else {
                    self.muted_branches.extend(branches);
                    self.set_status(format!("Hiding the branches in '{folder}' from graph"));
                }
                self.sidebar_state.muted_branches = self.muted_branches.clone();
                self.refresh_state();
            }
            SidebarAction::ToggleMuteRemoteGroup(remote_name) => {
                if let Some(repo) = &self.repo_state {
                    let prefix = format!("{remote_name}/");
                    let group_branches: Vec<String> = repo
                        .remote_branches
                        .iter()
                        .filter(|rb| rb.name.starts_with(&prefix))
                        .map(|rb| rb.name.clone())
                        .collect();
                    let all_muted = !group_branches.is_empty()
                        && group_branches
                            .iter()
                            .all(|name| self.muted_branches.contains(name));
                    if all_muted {
                        for name in &group_branches {
                            self.muted_branches.remove(name);
                        }
                        self.set_status(format!("Showing branches of '{remote_name}' in graph"));
                    } else {
                        for name in &group_branches {
                            self.muted_branches.insert(name.clone());
                        }
                        self.set_status(format!("Hiding branches of '{remote_name}' from graph"));
                    }
                    self.sidebar_state.muted_branches = self.muted_branches.clone();
                    self.refresh_state();
                }
            }
            SidebarAction::ToggleMuteTag(tag) => {
                self.toggle_mute_tag(tag);
            }
            SidebarAction::ToggleMuteStash(stash) => {
                // Kept by commit id: `stash@{n}` names another stash after the
                // next push or pop.
                let name = self
                    .repo_state
                    .as_ref()
                    .and_then(|r| {
                        r.stashes
                            .iter()
                            .find(|s| s.hash == stash || s.r#ref == stash)
                    })
                    .map(|s| s.r#ref.clone())
                    .unwrap_or_else(|| stash.clone());
                let hash = self
                    .repo_state
                    .as_ref()
                    .and_then(|r| {
                        r.stashes
                            .iter()
                            .find(|s| s.r#ref == stash)
                            .map(|s| s.hash.clone())
                    })
                    .unwrap_or(stash);
                self.toggle_mute_stash(hash, &name);
            }
            SidebarAction::ToggleHideTags => {
                let any_muted = self.hide_tags || !self.muted_tags.is_empty();
                if any_muted {
                    self.hide_tags = false;
                    self.muted_tags.clear();
                    self.set_status("Showing all tags in graph");
                } else {
                    self.hide_tags = true;
                    self.muted_tags.clear();
                    self.set_status("Hiding all tags from graph");
                }
                self.sidebar_state.hide_tags = self.hide_tags;
                self.sidebar_state.muted_tags = self.muted_tags.clone();
                self.refresh_state();
            }
            SidebarAction::ToggleHideStashes => {
                let any_muted = self.hide_stashes || !self.muted_stashes.is_empty();
                if any_muted {
                    self.hide_stashes = false;
                    self.muted_stashes.clear();
                    self.set_status("Showing all stashes in graph");
                } else {
                    self.hide_stashes = true;
                    self.muted_stashes.clear();
                    self.set_status("Hiding all stashes from graph");
                }
                self.sidebar_state.hide_stashes = self.hide_stashes;
                self.sidebar_state.muted_stashes = self.muted_stashes.clone();
                self.refresh_state();
            }
            SidebarAction::DeleteRemoteBranch(name) => {
                self.request_destructive(DestructiveAction::DeleteRemoteBranches {
                    names: vec![name],
                });
            }
            SidebarAction::DeleteRemoteBranches(names) => {
                self.request_destructive(DestructiveAction::DeleteRemoteBranches { names });
            }
            SidebarAction::DropStashes(stash_refs) => {
                self.request_destructive(DestructiveAction::DropStashes { stash_refs });
            }
            SidebarAction::DeleteBranches(names) => {
                self.request_destructive(DestructiveAction::DeleteBranches { names });
            }
            SidebarAction::DeleteTags(names) => {
                self.request_destructive(DestructiveAction::DeleteTags { names });
            }
            SidebarAction::PushTags(names) => {
                self.queue_local_job(
                    &format!("Pushing {} tags", names.len()),
                    None,
                    move |root| {
                        Ok(run_each(&names, "Pushed tags:", |name| {
                            push_tag(root, name).map(|_| ()).map_err(|e| e.to_string())
                        }))
                    },
                );
            }
            SidebarAction::CheckoutTag(tag_name) => {
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.checkout_branch(&tag_name);
            }
            SidebarAction::Branch(action) => {
                self.handle_branch_action(ctx, action);
            }
            SidebarAction::FetchRemoteTag { remote, tag } => {
                self.restore_remote_tag(remote, tag);
            }
            SidebarAction::DeleteRemoteTagPrompt(tag) => {
                self.confirm_delete_remote_tag(tag);
            }
            SidebarAction::DeleteTag(name) => {
                self.request_destructive(DestructiveAction::DeleteTags { names: vec![name] });
            }
            SidebarAction::PushTag(name) => {
                self.queue_local_job(&format!("Pushing tag '{name}'"), None, move |root| {
                    push_tag(root, &name)
                        .map(|remote| format!("Pushed tag '{name}' to {remote}"))
                        .map_err(|e| format!("Push tag failed: {e}"))
                });
            }
            SidebarAction::UpdateSubmodule { path, recursive } => {
                self.queue_local_job("Updating submodule", None, move |root| {
                    update_submodules(root, Some(&[path]), recursive)
                        .map(|_| "Updated submodule".to_string())
                        .map_err(|e| format!("Submodule update failed: {e}"))
                });
            }
            SidebarAction::AddSubmodulePrompt => {
                self.prompt_modal = Some(PromptModal::AddSubmodule {
                    url: String::new(),
                    path: String::new(),
                    branch: String::new(),
                });
            }
            SidebarAction::SyncSubmodule(path) => {
                self.queue_local_job(&format!("Syncing submodule '{path}'"), None, move |root| {
                    ctrlgit_core::ops::sync_submodules(
                        root,
                        Some(std::slice::from_ref(&path)),
                        false,
                    )
                    .map(|_| format!("Synchronized submodule '{path}'"))
                    .map_err(|e| format!("Failed to sync submodule: {e}"))
                });
            }
            SidebarAction::SyncAllSubmodules => {
                self.queue_local_job("Syncing submodules", None, move |root| {
                    ctrlgit_core::ops::sync_submodules(root, None, true)
                        .map(|_| "Synchronized all submodules".to_string())
                        .map_err(|e| format!("Failed to sync submodules: {e}"))
                });
            }
            SidebarAction::UpdateAllSubmodules => {
                self.queue_local_job("Updating all submodules", None, move |root| {
                    ctrlgit_core::ops::update_submodules(root, None, true)
                        .map(|_| "Updated all submodules (recursive)".to_string())
                        .map_err(|e| format!("Submodule update failed: {e}"))
                });
            }
            SidebarAction::DeinitSubmodulePrompt(path) => {
                self.prompt_modal =
                    Some(PromptModal::DeinitSubmoduleConfirm { path, force: false });
            }
            SidebarAction::OpenSubmodule(full_path) => {
                if std::path::Path::new(&full_path).join(".git").exists() {
                    *next_open_repo = Some(full_path);
                } else {
                    // Not cloned yet: clone it in the background (it may take a
                    // while, and may ask for credentials), then open it.
                    let rel_str = std::path::Path::new(&full_path)
                        .strip_prefix(&self.repo_root)
                        .map(|r| r.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| full_path.clone());
                    let follow_up = Some(JobFollowUp::OpenRepository {
                        path: full_path.clone(),
                    });
                    self.queue_local_job(
                        &format!("Initializing submodule '{rel_str}'"),
                        follow_up,
                        move |root| {
                            update_submodules(root, Some(std::slice::from_ref(&rel_str)), true)
                                .map(|_| format!("Initialized submodule '{rel_str}'"))
                                .map_err(|e| {
                                    format!("Could not initialize submodule '{rel_str}': {e}")
                                })
                        },
                    );
                }
            }
            SidebarAction::RevealPath(path) => {
                self.reveal_path_in_folder(&path);
            }
            SidebarAction::TerminalPath(path) => {
                if let Err(e) = open_terminal(&path) {
                    self.set_status(format!("Error opening terminal: {}", e));
                }
            }
            SidebarAction::EditorPath(path) => {
                if let Err(e) = ctrlgit_core::open_in_editor(&path, &self.config.editor_command) {
                    self.set_status(format!("Error opening editor: {}", e));
                } else {
                    let ed_name =
                        ctrlgit_core::ops::editor_display_name(&self.config.editor_command);
                    self.set_status(format!("Opened in {}", ed_name));
                }
            }
            SidebarAction::MergeBranch(branch) => {
                self.run_git_action_async("Merge branch", move |root| {
                    merge(&root, &branch).map_err(|e| e.to_string())
                });
            }
            SidebarAction::RebaseOnto(branch) => {
                self.queue_local_job(&format!("Rebasing onto '{branch}'"), None, move |root| {
                    rebase(root, &branch, None)
                        .map(|_| {
                            format!(
                                "Rebased onto '{branch}'. Remote branch may require force-push."
                            )
                        })
                        .map_err(|e| format!("Rebase failed: {e}"))
                });
            }
            SidebarAction::FastForward(target) => {
                self.queue_local_job(
                    &format!("Fast-forwarding to '{target}'"),
                    None,
                    move |root| {
                        fast_forward(root, &target)
                            .map(|_| format!("Fast-forwarded to '{target}'"))
                            .map_err(|e| format!("Fast-forward failed: {e}"))
                    },
                );
            }
            SidebarAction::CopyBranchName(name) => {
                ctx.copy_text(name.clone());
                self.set_status(format!("Copied branch name: {}", name));
            }
            SidebarAction::CopyTagName(name) => {
                ctx.copy_text(name.clone());
                self.set_status(format!("Copied tag name: {}", name));
            }
            SidebarAction::ApplyStash(r) => {
                self.run_git_action_async("Apply stash", move |root| {
                    stash_apply(&root, &r).map_err(|e| e.to_string())
                });
            }
            SidebarAction::PopStash(r) => {
                self.run_git_action_async("Pop stash", move |root| {
                    stash_pop(&root, &r).map_err(|e| e.to_string())
                });
            }
            SidebarAction::DropStash(r) => {
                self.request_destructive(DestructiveAction::DropStash { stash_ref: r });
            }
            SidebarAction::ClearStashes => {
                self.request_destructive(DestructiveAction::ClearStashes);
            }
            SidebarAction::BranchFromStashPrompt(r) => {
                self.prompt_modal = Some(PromptModal::BranchFromStash {
                    stash_ref: r,
                    branch_name: String::new(),
                });
            }
            SidebarAction::StashPrompt => {
                self.prompt_modal = Some(PromptModal::StashSave {
                    message: String::new(),
                    staged_only: false,
                    include_untracked: true,
                    paths: None,
                });
            }
            SidebarAction::OpenRepo(path) => {
                *next_open_repo = Some(path);
            }
            SidebarAction::AddRemotePrompt => self.open_add_remote(),
            SidebarAction::EditRemoteUrlPrompt(name) => self.open_edit_remote_url(&name),
            SidebarAction::RenameRemotePrompt(name) => self.open_rename_remote(&name),
            SidebarAction::RemoveRemotePrompt(name) => self.open_remove_remote(&name),
            SidebarAction::PruneRemote(name) => self.prune_remote_named(&name),
            SidebarAction::FetchRemote(name) => {
                self.fetch_remote_named(&name, self.config.fetch_auto_prune)
            }
            SidebarAction::ExportArchive(tree_ish) => {
                self.open_export_archive_prompt(&tree_ish);
            }
            SidebarAction::AddRepoPrompt => {
                spawn_safe_folder_dialog(
                    self.folder_pick_tx.clone(),
                    Some(PathBuf::from(&self.repo_root)),
                );
            }
            SidebarAction::CloneRepoPrompt => {
                self.open_clone_dialog();
            }
            SidebarAction::OpenWorktree(path) => {
                *next_open_repo = Some(path);
            }
            SidebarAction::AddWorktreePrompt(reference) => self.open_add_worktree(reference),
            SidebarAction::RemoveWorktree { path, force: true } => {
                self.request_destructive(DestructiveAction::ForceRemoveWorktree { path });
            }
            SidebarAction::RemoveWorktree { path, force } => {
                self.queue_local_job("Removing worktree", None, move |root| {
                    worktree_remove(root, &path, force)
                        .map(|_| format!("Removed worktree '{path}'"))
                        .map_err(|e| format!("Error removing worktree: {e}"))
                });
            }
            SidebarAction::LockWorktreePrompt(path) => {
                self.prompt_modal = Some(PromptModal::LockWorktree {
                    path,
                    reason: String::new(),
                });
            }
            SidebarAction::UnlockWorktree(path) => {
                self.queue_local_job("Unlocking worktree", None, move |root| {
                    worktree_unlock(root, &path)
                        .map(|_| format!("Unlocked worktree '{path}'"))
                        .map_err(|e| format!("Error unlocking worktree: {e}"))
                });
            }
            SidebarAction::OpenFile(path) => {
                self.open_editor_file(path);
            }
            SidebarAction::EditFile(path) => {
                self.open_file_in_editor(path);
            }
            SidebarAction::LfsLock { path, lock } => self.lfs_lock(path, lock),
            SidebarAction::FilterGraphByPath(path) => {
                self.set_graph_path_filter(Some(path));
                self.active_tab = AppTab::Graph;
            }
            SidebarAction::CheckoutPullRequest(number, head) => {
                let provider = self.sidebar_state.forge_provider;
                let request = if provider == ctrlgit_core::ForgeProvider::GitLab {
                    format!("MR !{number}")
                } else {
                    format!("PR #{number}")
                };
                self.queue_local_job(&format!("Checking out {request}"), None, move |root| {
                    ctrlgit_core::checkout_pull_request(root, provider, number, Some(&head))
                        .map(|msg| format!("Checked out {request}: {msg}"))
                        .map_err(|e| format!("Failed to checkout {request}: {e}"))
                });
            }
            SidebarAction::RefreshPullRequests => {
                self.load_pull_requests_async();
            }
            SidebarAction::OpenPullRequestsModal => {
                self.open_pull_requests_modal();
            }
            SidebarAction::ShowPullRequest(number) => {
                self.open_pull_requests_modal();
                if let Some(PromptModal::PullRequests {
                    filter,
                    state_filter,
                    ..
                }) = &mut self.prompt_modal
                {
                    *filter = format!("#{number}");
                    *state_filter = "ALL".to_string();
                }
            }
            SidebarAction::ViewPullRequestWeb(url) => {
                if !ctrlgit_core::forge::is_web_url(&url) {
                    self.set_status(format!("Not opened: '{url}' is not a web address"));
                } else {
                    let shown = url.clone();
                    crate::external::open(ctx, url, move |e| {
                        format!("Could not open the browser for {shown}: {e}")
                    });
                }
            }
            SidebarAction::CopyPullRequestUrl(url) => {
                ctx.copy_text(url);
                self.set_status("PR URL copied to clipboard");
            }
            SidebarAction::OpenIntegrationsSettings => {
                self.settings_state.active_category =
                    crate::settings::SettingsCategory::Integrations;
                self.settings_state.search_query = "pull".to_string();
                self.active_tab = AppTab::Settings;
            }
        }
    }

    pub(super) fn handle_branch_action(&mut self, ctx: &egui::Context, action: BranchAction) {
        match action {
            BranchAction::Checkout(name) => self.checkout_branch(&name),
            BranchAction::Pull => {
                let (mode, options) = self.configured_pull();
                self.run_git_action_async(mode.label(), move |root| {
                    pull(&root, mode, options).map_err(|e| e.to_string())
                });
            }
            BranchAction::Push => {
                self.run_git_action_async("Push", |root| {
                    push(&root, None).map_err(|e| e.to_string())
                });
            }
            BranchAction::ForcePushPrompt(branch) => {
                self.prompt_modal = Some(PromptModal::ForcePushConfirm {
                    branch,
                    reason: "Force push requested from branch context menu.".to_string(),
                });
            }
            BranchAction::MergeIntoCurrent(name) => {
                self.queue_local_job(&format!("Merging '{name}'"), None, move |root| {
                    merge(root, &name)
                        .map(|_| format!("Merged '{name}'"))
                        .map_err(|e| format!("Merge failed: {e}"))
                });
            }
            BranchAction::FastForwardCurrent(name) => {
                self.queue_local_job(&format!("Fast-forwarding to '{name}'"), None, move |root| {
                    fast_forward(root, &name)
                        .map(|_| format!("Fast-forwarded to '{name}'"))
                        .map_err(|e| format!("Fast-forward failed: {e}"))
                });
            }
            BranchAction::RebaseCurrentOnto(name) => {
                self.queue_local_job(&format!("Rebasing onto '{name}'"), None, move |root| {
                    rebase(root, &name, None)
                        .map(|_| {
                            format!(
                                "Rebased onto '{name}'. The remote branch may need a force push."
                            )
                        })
                        .map_err(|e| format!("Rebase failed: {e}"))
                });
            }
            BranchAction::CreateBranchPrompt(at) => {
                self.prompt_modal = Some(PromptModal::CreateBranch {
                    at,
                    name: String::new(),
                });
            }
            BranchAction::CreateTagPrompt(at) => {
                self.prompt_modal = Some(PromptModal::CreateTag {
                    at,
                    name: String::new(),
                    message: String::new(),
                    sign: false,
                });
            }
            BranchAction::CreateWorktreePrompt(branch) => self.open_add_worktree(Some(branch)),
            BranchAction::Solo(branch) => {
                self.set_solo(Some(crate::branch_menu::local_solo_ref(&branch)));
            }
            BranchAction::SoloRemote(branch) => {
                self.set_solo(Some(crate::branch_menu::remote_solo_ref(&branch)));
            }
            BranchAction::ResetLocalToRemote(remote_branch) => {
                match self.reset_local_prompt(&remote_branch) {
                    Some(modal) => self.prompt_modal = Some(modal),
                    None => self.set_status(format!(
                        "No local branch tracking '{remote_branch}' points elsewhere: nothing to reset"
                    )),
                }
            }
            BranchAction::ExitSolo => self.set_solo(None),
            BranchAction::ToggleMute(branch) => {
                if self.muted_branches.contains(&branch) {
                    self.muted_branches.remove(&branch);
                    self.set_status(format!("Unmuted branch '{branch}' in graph"));
                } else {
                    self.muted_branches.insert(branch.clone());
                    self.set_status(format!("Muted branch '{branch}' in graph"));
                }
                self.sidebar_state.muted_branches = self.muted_branches.clone();
                self.refresh_state();
            }
            BranchAction::RenamePrompt(old) => {
                self.prompt_modal = Some(PromptModal::RenameBranch {
                    old,
                    new: String::new(),
                });
            }
            BranchAction::CopyName(name) => {
                ctx.copy_text(name.clone());
                self.set_status(format!("Copied branch name: {name}"));
            }
            BranchAction::ExportArchive(name) => {
                self.open_export_archive_prompt(&name);
            }
            BranchAction::Delete(name) => self.delete_local_branch(name),
            BranchAction::Compare { base, head } => {
                self.compare_base = base;
                self.compare_target = head;
                self.compare_last_key = None;
                self.active_tab = AppTab::Compare;
            }
            BranchAction::ForceDeletePrompt(name) => {
                self.prompt_modal = Some(PromptModal::DeleteBranchConfirm {
                    name,
                    unmerged: true,
                });
            }
            BranchAction::Dropped { source, target } => {
                if let Some(repo) = self.repo_state.as_ref() {
                    let pos = ctx.pointer_latest_pos().unwrap_or_default();
                    self.branch_drop_menu = Some(drop_menu_for(repo, &source, &target, pos));
                }
            }
        }
    }

    /// Runs the action picked in the drop menu, checking out the branch it changes when needed.
    pub(super) fn run_drop_action(&mut self, action: DropAction) {
        let current = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.branch.clone());
        let label = action.label();
        match action {
            DropAction::FastForward { branch, to } => {
                self.queue_local_job(&label, None, move |root| {
                    fast_forward_branch(root, &branch, &to)
                        .map(|_| format!("Fast-forwarded '{branch}' to '{to}'"))
                        .map_err(|e| format!("Fast-forward failed: {e}"))
                });
            }
            DropAction::Merge { source, into } => {
                self.queue_local_job(&label, None, move |root| {
                    if current.as_deref() != Some(into.as_str()) {
                        checkout(root, &into)
                            .map_err(|e| format!("Could not check out '{into}': {e}"))?;
                    }
                    merge(root, &source)
                        .map(|_| format!("Merged '{source}' into '{into}'"))
                        .map_err(|e| format!("Merge into '{into}' failed: {e}"))
                });
            }
            DropAction::Rebase { branch, onto } => {
                self.queue_local_job(&label, None, move |root| {
                    if current.as_deref() != Some(branch.as_str()) {
                        checkout(root, &branch)
                            .map_err(|e| format!("Could not check out '{branch}': {e}"))?;
                    }
                    rebase(root, &onto, None)
                        .map(|_| format!("Rebased '{branch}' onto '{onto}'"))
                        .map_err(|e| format!("Rebase failed: {e}"))
                });
            }
            DropAction::Push {
                local,
                remote,
                remote_branch,
                set_upstream,
                force,
            } => {
                let force_opt = if force { Some("forceWithLease") } else { None };
                self.queue_local_job(&label, None, move |root| {
                    ctrlgit_core::ops::push_branch_to(
                        root,
                        &local,
                        &remote,
                        &remote_branch,
                        set_upstream,
                        force_opt,
                    )
                    .map_err(|e| {
                        format!("Push of '{local}' to {remote}/{remote_branch} failed: {e}")
                    })
                });
            }
            DropAction::Compare { base, head } => {
                self.compare_base = base;
                self.compare_target = head;
                self.compare_last_key = None;
                self.active_tab = AppTab::Compare;
            }
            DropAction::CheckoutRemote { remote_branch, .. } => {
                self.checkout_branch(&remote_branch);
            }
            DropAction::CreatePullRequest { head, base } => {
                self.create_pull_request_web(&head, &base);
            }
        }
    }

    pub fn execute_palette_command(&mut self, cmd: PaletteCommand) {
        match cmd {
            PaletteCommand::Fetch => {
                self.run_toolbar_fetch(ToolbarFetchMode::FetchAll);
            }
            PaletteCommand::Pull => {
                let (configured, options) = self.configured_pull();
                self.run_git_action_async(configured.label(), move |root| {
                    pull(&root, configured, options).map_err(|error| error.to_string())
                });
            }
            PaletteCommand::Push => {
                self.run_git_action_async("Push", |root| {
                    push(&root, None).map_err(|error| error.to_string())
                });
            }
            PaletteCommand::CreateBranch => {
                self.prompt_modal = Some(PromptModal::CreateBranch {
                    at: "HEAD".to_string(),
                    name: String::new(),
                });
            }
            PaletteCommand::CreateTag => {
                self.prompt_modal = Some(PromptModal::CreateTag {
                    at: "HEAD".to_string(),
                    name: String::new(),
                    message: String::new(),
                    sign: false,
                });
            }
            PaletteCommand::StashSave => {
                self.prompt_modal = Some(PromptModal::StashSave {
                    message: String::new(),
                    staged_only: false,
                    include_untracked: true,
                    paths: None,
                });
            }
            PaletteCommand::StashPop => {
                self.run_git_action_async("Pop stash", |root| {
                    stash_pop(&root, "stash@{0}").map_err(|error| error.to_string())
                });
            }
            PaletteCommand::StageAll => {
                self.queue_local_job("Staging all changes", None, |root| {
                    stage_all(root)
                        .map(|_| "Staged all changes".to_string())
                        .map_err(|e| format!("Stage all failed: {}", e))
                });
            }
            PaletteCommand::UnstageAll => {
                self.queue_local_job("Unstaging all changes", None, |root| {
                    unstage_all(root)
                        .map(|_| "Unstaged all changes".to_string())
                        .map_err(|e| format!("Unstage all failed: {}", e))
                });
            }
            PaletteCommand::Refresh => {
                self.refresh_state();
            }
            PaletteCommand::FindInGraph => {
                self.graph_search_open = true;
                self.graph_search_focus = true;
                self.active_tab = AppTab::Graph;
            }
            PaletteCommand::ToggleSidebar => {
                self.toggle_sidebar();
            }
            PaletteCommand::ToggleInspector => {
                self.config.show_inspector = !self.config.show_inspector;
                let _ = ctrlgit_core::config::save_config(&self.config);
            }
            PaletteCommand::ToggleConsole => {
                self.console_state.is_open = !self.console_state.is_open;
                if self.console_state.is_open {
                    self.terminal_state.is_open = false;
                }
            }
            PaletteCommand::ToggleTerminal => {
                self.terminal_state.is_open = !self.terminal_state.is_open;
                if self.terminal_state.is_open {
                    self.console_state.is_open = false;
                }
            }
            PaletteCommand::ToggleWordWrap => {
                self.toggle_word_wrap();
            }
            PaletteCommand::Undo => {
                self.run_undo();
            }
            PaletteCommand::Redo => {
                self.run_redo();
            }
            PaletteCommand::OpenRepo => {
                self.open_repository_dialog();
            }
            PaletteCommand::CloneRepo => {
                self.open_clone_dialog();
            }
            PaletteCommand::OpenSettings => {
                if self.active_tab == AppTab::Settings {
                    self.active_tab = AppTab::Graph;
                } else {
                    self.active_tab = AppTab::Settings;
                }
            }
            PaletteCommand::ClearPathFilter => {
                self.set_graph_path_filter(None);
            }
            PaletteCommand::AddRemote => {
                self.open_add_remote();
            }
            PaletteCommand::PruneRemotes => {
                self.prune_all_remotes();
            }
            PaletteCommand::ToggleCommitSignoff => {
                self.inspector_state.signoff = !self.inspector_state.signoff;
                self.set_status(format!(
                    "Commit sign-off {}",
                    if self.inspector_state.signoff {
                        "enabled"
                    } else {
                        "disabled"
                    }
                ));
            }
            PaletteCommand::ToggleCommitGpgSign => {
                self.inspector_state.gpg_sign = !self.inspector_state.gpg_sign;
                self.inspector_state.gpg_sign_toggled = true;
                self.set_status(format!(
                    "Commit GPG signing {}",
                    if self.inspector_state.gpg_sign {
                        "enabled"
                    } else {
                        "disabled"
                    }
                ));
            }
            PaletteCommand::ToggleHexDiff => {
                let shown = self
                    .inspector_state
                    .diff_content
                    .as_ref()
                    .zip(self.inspector_state.selected_file.as_ref())
                    .map(|(d, f)| (f.path.clone(), self.is_hex_diff_active(d, &f.path)));
                let current = shown.as_ref().is_some_and(|(_, hex)| *hex);
                self.hex_diff_override = shown.map(|(path, hex)| (path, !hex));
                self.hex_diff_state.reset_cache();
                self.set_status(format!(
                    "Hex diff viewer {}",
                    if !current { "enabled" } else { "disabled" }
                ));
            }
            PaletteCommand::ManageLocallyIgnored => {
                let repo_path = self.repo_root.clone();
                let files =
                    ctrlgit_core::ops::list_locally_ignored_files(&repo_path).unwrap_or_default();
                self.prompt_modal = Some(PromptModal::LocallyIgnoredFiles {
                    filter: String::new(),
                    files,
                });
            }
            PaletteCommand::ClearAssumeUnchanged => {
                self.queue_local_job("Clearing assume-unchanged files", None, |root| {
                    ctrlgit_core::ops::clear_all_assume_unchanged(root)
                        .map(|count| format!("Cleared {count} assume-unchanged file(s)"))
                        .map_err(|e| format!("Failed to clear assume-unchanged files: {e}"))
                });
            }
            PaletteCommand::ClearSkipWorktree => {
                self.queue_local_job("Clearing skip-worktree files", None, |root| {
                    ctrlgit_core::ops::clear_all_skip_worktree(root)
                        .map(|count| format!("Cleared {count} skip-worktree file(s)"))
                        .map_err(|e| format!("Failed to clear skip-worktree files: {e}"))
                });
            }
            PaletteCommand::AddSubmodule => {
                self.prompt_modal = Some(PromptModal::AddSubmodule {
                    url: String::new(),
                    path: String::new(),
                    branch: String::new(),
                });
            }
            PaletteCommand::SyncAllSubmodules => {
                self.queue_local_job("Syncing submodules", None, move |root| {
                    ctrlgit_core::ops::sync_submodules(root, None, true)
                        .map(|_| "Synchronized all submodules".to_string())
                        .map_err(|e| format!("Failed to sync submodules: {e}"))
                });
            }
            PaletteCommand::UpdateAllSubmodules => {
                self.queue_local_job("Updating all submodules", None, move |root| {
                    ctrlgit_core::ops::update_submodules(root, None, true)
                        .map(|_| "Updated all submodules (recursive)".to_string())
                        .map_err(|e| format!("Submodule update failed: {e}"))
                });
            }
            PaletteCommand::PruneWorktrees => {
                self.queue_local_job("Pruning worktrees", None, |root| {
                    worktree_prune(root)
                        .map(|_| "Pruned stale worktrees".to_string())
                        .map_err(|e| format!("Error pruning worktrees: {e}"))
                });
            }
            PaletteCommand::OpenCompare => {
                self.active_tab = AppTab::Compare;
                self.bisect_open = false;
            }
            PaletteCommand::OpenReflog => {
                self.active_tab = AppTab::Reflog;
                self.bisect_open = false;
                self.editor_file_path = None;
                self.load_reflog_if_needed();
            }
            PaletteCommand::ApplyPatch => {
                self.open_apply_patch_prompt();
            }
            PaletteCommand::ExportWorkingPatch => {
                self.open_export_working_patch_prompt(false);
            }
            PaletteCommand::ExportArchive => {
                let tree_ish = self
                    .repo_state
                    .as_ref()
                    .and_then(|r| r.branch.clone())
                    .unwrap_or_else(|| "HEAD".to_string());
                self.open_export_archive_prompt(&tree_ish);
            }
            PaletteCommand::CheckoutPullRequest => {
                self.open_pull_requests_modal();
            }
            PaletteCommand::RefreshPullRequests => {
                self.load_pull_requests_async();
            }
            PaletteCommand::UnmuteAllBranches => {
                self.muted_branches.clear();
                self.muted_tags.clear();
                self.muted_stashes.clear();
                self.hide_tags = false;
                self.hide_stashes = false;
                self.sidebar_state.muted_branches.clear();
                self.sidebar_state.muted_tags.clear();
                self.sidebar_state.muted_stashes.clear();
                self.sidebar_state.hide_tags = false;
                self.sidebar_state.hide_stashes = false;
                self.set_status("Unmuted all branches, tags, and stashes in graph");
                self.refresh_state();
            }
            PaletteCommand::ViewLfsLocks => {
                self.open_lfs_locks();
            }
            PaletteCommand::LfsPrune => self.queue_lfs_action(
                crate::settings::LfsAction::Prune(self.config.lfs_prune_older_than_days),
                None,
            ),
            PaletteCommand::LfsPull => {
                self.queue_lfs_action(crate::settings::LfsAction::Pull, None)
            }
            PaletteCommand::LfsFetchAll => {
                self.queue_lfs_action(crate::settings::LfsAction::FetchAll, None)
            }
            PaletteCommand::LfsOpenSettings => {
                self.settings_state.active_category = crate::settings::SettingsCategory::GitLfs;
                self.settings_state.search_query.clear();
                self.active_tab = AppTab::Settings;
            }
            PaletteCommand::RerereRun => {
                self.run_git_action_async("Applying rerere recorded resolutions", |root| {
                    ctrlgit_core::ops::rerere_run(&root)
                        .map(|_| ())
                        .map_err(|e| format!("Rerere failed: {e}"))
                });
            }
            PaletteCommand::RerereToggle => {
                let curr = ctrlgit_core::ops::get_rerere_info(&self.repo_root).enabled;
                let next = !curr;
                let root = self.repo_root.clone();
                let Some(result) = self.while_no_write(&root, "Toggle rerere", |_| {
                    ctrlgit_core::ops::rerere_set_enabled(&root, next)
                }) else {
                    return;
                };
                if let Err(e) = result {
                    self.set_status(format!("Failed to toggle rerere: {e}"));
                } else {
                    self.set_status(format!(
                        "Git rerere {}",
                        if next { "enabled" } else { "disabled" }
                    ));
                }
            }
            PaletteCommand::AiGenerateCommitMessage => {
                self.trigger_ai_commit_generation();
            }
            PaletteCommand::NewRepoTab => {
                self.open_repository_dialog();
            }
            PaletteCommand::CloseRepoTab => {
                if let Some(pos) = self
                    .open_repo_tabs
                    .iter()
                    .position(|r| r == &self.repo_root)
                {
                    self.close_repo_tab(pos);
                }
            }
            PaletteCommand::NextRepoTab => {
                self.next_repo_tab();
            }
            PaletteCommand::PrevRepoTab => {
                self.prev_repo_tab();
            }
        }
    }
}
