//! What the panels' actions do: the sidebar's (`SidebarAction`), the branch menus' and drags'
//! (`BranchAction`, `DropAction`), and the command palette's (`PaletteCommand`).

use super::git_autostash::{Autostashes, GitAutostashRun};
use super::*;
use ctrlgit_core::ops::AutostashSetting;

fn unread_parts(repo: Option<&RepoState>) -> Vec<ctrlgit_core::types::RepoPart> {
    let unread = repo.map_or(&[][..], |repo| &repo.unread);
    let whole = unread.iter().filter(|unread| unread.only.is_empty());
    whole.map(|unread| unread.part).collect()
}

impl CtrlGitApp {
    /// The stash the list on screen shows as `shown`, pinned by its commit: the action finds it
    /// again where it is when it runs (review of the 0.34, I3).
    pub(super) fn picked_stash(&self, shown: &str) -> ctrlgit_core::ops::PickedStash {
        let listed = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.stashes.iter().find(|stash| stash.r#ref == shown));
        ctrlgit_core::ops::PickedStash {
            shown: shown.to_string(),
            id: listed.map(|stash| stash.hash.clone()).unwrap_or_default(),
            message: listed
                .map(|stash| stash.message.clone())
                .unwrap_or_default(),
        }
    }

    /// *Apply* or *Pop* of the stash shown as `shown`.
    pub(super) fn apply_stash_shown(&mut self, shown: &str, pop: bool) {
        let stash = self.picked_stash(shown);
        let label = if pop { "Pop stash" } else { "Apply stash" };
        self.run_git_action_async(label, move |root| {
            ctrlgit_core::ops::apply_picked_stash(&root, &stash, pop).map_err(|e| e.to_string())
        });
    }

    /// *Drop* of the stash shown as `shown`: asked first, naming its message.
    pub(super) fn drop_stash_shown(&mut self, shown: &str) {
        let stash = self.picked_stash(shown);
        self.request_destructive(DestructiveAction::DropStash { stash });
    }

    /// *Branch from Stash* of the stash shown as `shown`: its name asked first.
    pub(super) fn branch_from_stash_shown(&mut self, shown: &str) {
        let stash = self.picked_stash(shown);
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::BranchFromStash {
                stash,
                branch_name: String::new(),
            },
        );
    }

    /// Whether the Repositories view is on screen: chosen, in a sidebar shown.
    pub(super) fn repositories_view_shown(&self) -> bool {
        self.sidebar_state.show_repo_manager && self.is_sidebar_visible()
    }

    /// *View: Toggle Repositories View* and a click on the repository's name in the title bar:
    /// hides the view on screen, else shows it, with the sidebar when that is hidden. A view
    /// chosen in a hidden sidebar was turned off, and nothing showed (interface review 0.33, X8).
    pub(super) fn toggle_repositories_view(&mut self) {
        if self.repositories_view_shown() {
            self.sidebar_state.show_repo_manager = false;
        } else {
            self.sidebar_state.show_repo_manager = true;
            if !self.is_sidebar_visible() {
                self.toggle_sidebar();
            }
        }
    }
}

impl CtrlGitApp {
    /// Runs a sidebar action as a click in the sidebar would: from the inspector's and the
    /// palette's entries that do what a sidebar menu does, and for tests that skip the menus.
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
        if self.refused_unread(super::unread::of_sidebar_action(&action)) {
            return;
        }
        match action {
            SidebarAction::SelectCommit(hash) => {
                if self.merge_picks_stay() {
                    return;
                }
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.select_commit(hash);
                self.active_tab = AppTab::Graph;
            }
            SidebarAction::SelectRef { full, hash } => {
                if !self.said_on_no_commit(&full) {
                    let select = SidebarAction::SelectCommit(hash);
                    self.dispatch_sidebar_action(ctx, select, next_open_repo);
                }
            }
            SidebarAction::CheckoutBranch(branch) => {
                self.checkout_branch(&branch);
            }
            SidebarAction::CreateBranchPrompt(at) => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::CreateBranch {
                        at,
                        name: String::new(),
                    },
                );
            }
            SidebarAction::CreateTagPrompt(at) => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::CreateTag {
                        at,
                        name: String::new(),
                        message: String::new(),
                        sign: false,
                    },
                );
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
            SidebarAction::DropStashes(ids) => {
                // Picked by their commits: a stash pushed meanwhile moves the places, not the
                // picks (review of the 0.34, I3).
                let listed = self.repo_state.as_ref().map(|repo| repo.stashes.as_slice());
                let stashes = ids
                    .iter()
                    .filter_map(|id| listed?.iter().find(|stash| stash.hash == *id))
                    .map(|stash| ctrlgit_core::ops::PickedStash {
                        shown: stash.r#ref.clone(),
                        id: stash.hash.clone(),
                        message: stash.message.clone(),
                    })
                    .collect();
                self.request_destructive(DestructiveAction::DropStashes { stashes });
            }
            SidebarAction::DeleteBranches(names) => {
                self.request_destructive(DestructiveAction::DeleteBranches { names });
            }
            SidebarAction::CleanUpBranches => self.open_branch_cleanup(),
            SidebarAction::DeleteTags(names) => {
                self.request_destructive(self.delete_tags(names));
            }
            SidebarAction::PushTags(names) => self.push_tags(names, false),
            SidebarAction::CheckoutTag(tag_name) => {
                // A double click or Enter, which no menu entry turned off.
                let full = format!("refs/tags/{tag_name}");
                let on = (self.repo_state.as_ref()).and_then(|repo| repo.on_no_commit(&full));
                if let Some(on) = on {
                    self.set_status(format!("{}. Nothing was checked out.", on.said()));
                    return;
                }
                if !self.merge_picks_unsaved() {
                    self.inspector_state.selected_file = None;
                    self.inspector_state.diff_content = None;
                }
                let tag = self.tag_revision(&tag_name);
                self.checkout_branch(&tag);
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
            SidebarAction::DeleteRemoteTagFrom { tag, remote } => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::DeleteRemoteTagConfirm { tag, remote },
                );
            }
            SidebarAction::DeleteTag(name) => {
                self.request_destructive(self.delete_tags(vec![name]));
            }
            SidebarAction::PushTag(name) => self.push_tags(vec![name], false),
            SidebarAction::UpdateSubmodule { path, recursive } => {
                let root = self.repo_root.clone();
                self.update_submodule(&root, path, recursive);
            }
            SidebarAction::AddSubmodulePrompt => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::AddSubmodule {
                        url: String::new(),
                        path: String::new(),
                        branch: String::new(),
                        existing: None,
                    },
                );
            }
            SidebarAction::SyncSubmodule(path) => {
                let root = self.repo_root.clone();
                self.sync_submodule(&root, path);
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
                        .map(|left| {
                            let done = "Updated all submodules (recursive)";
                            ctrlgit_core::ops::and_left(done, left.as_deref())
                        })
                        .map_err(|e| failed("Submodule update failed", e))
                });
            }
            SidebarAction::EditSubmodule(path) => self.open_edit_submodule(&path),
            SidebarAction::DiscardSubmodulePrompt(path) => self.open_discard_submodule(&path),
            SidebarAction::DeleteSubmodulePrompt(path) => self.open_delete_submodule(&path),
            SidebarAction::UpdateSubmoduleFromRemote(path) => {
                let root = self.repo_root.clone();
                self.update_submodule_from_remote(&root, path);
            }
            SidebarAction::DeinitSubmodulePrompt(path) => self.open_deinit_submodule(&path),
            SidebarAction::OpenSubmodule(full_path) => {
                let root = self.repo_root.clone();
                if let Some(path) = self.open_submodule(&root, full_path) {
                    *next_open_repo = Some(path);
                }
            }
            SidebarAction::RevealPath(path) => {
                self.reveal_path_in_folder(&path);
            }
            SidebarAction::TerminalPath(path) => self.open_system_terminal(&path),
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
                // Asked about first when `merge.autoStash` would delete something (the release
                // review of 2026-12-07, I2); else as it always ran.
                let root = self.repo_root.clone();
                let asked = branch.clone();
                let run = GitAutostashRun::when(
                    Autostashes::Merge {
                        target: branch.clone(),
                        into: None,
                        fast_forward_only: false,
                    },
                    "Merge branch",
                    "merge",
                    "Nothing was merged",
                    false,
                    move |root| {
                        merge(root, &asked)
                            .map(|()| "Merge branch completed".to_string())
                            .map_err(|e| failed("Merge branch failed", e))
                    },
                );
                self.ask_git_autostash_then(&root, run, move |app| {
                    app.run_git_action_async("Merge branch", move |root| {
                        merge(&root, &branch).map_err(|e| e.to_string())
                    });
                });
            }
            SidebarAction::RebaseOnto(branch) => {
                let root = self.repo_root.clone();
                let run = GitAutostashRun::when(
                    Autostashes::Setting(AutostashSetting::Rebase),
                    format!("Rebasing onto '{branch}'"),
                    "rebase",
                    "Nothing was rebased",
                    true,
                    move |root| {
                        rebase(root, &branch, None)
                            .map(|moved| {
                                format!(
                                    "Rebased onto '{branch}'.{} Remote branch may require force-push.",
                                    super::branch_tools::stacked_note(&moved)
                                )
                            })
                            .map_err(super::branch_tools::rebase_failed)
                    },
                );
                self.queue_asking_git_autostash(&root, run);
            }
            SidebarAction::FastForward(target) => {
                let root = self.repo_root.clone();
                self.queue_asking_git_autostash(&root, fast_forward_run(target));
            }
            SidebarAction::CopyBranchName(name) => {
                ctx.copy_text(name.clone());
                self.set_status(format!("Copied the branch name: {name}"));
            }
            SidebarAction::CopyPath { path, full } => {
                ctx.copy_text(path.clone());
                let which = if full { "full" } else { "relative" };
                self.set_status(format!("Copied the {which} path: {path}"));
            }
            SidebarAction::CopyTagName(name) => {
                ctx.copy_text(name.clone());
                self.set_status(format!("Copied the tag name: {name}"));
            }
            SidebarAction::ApplyStash(r) => self.apply_stash_shown(&r, false),
            SidebarAction::UndoStashApply => self.request_undo_stash_apply(),
            SidebarAction::PopStash(r) => self.apply_stash_shown(&r, true),
            SidebarAction::DropStash(r) => self.drop_stash_shown(&r),
            SidebarAction::FindLostCommits => self.find_lost_commits(),
            SidebarAction::ClearStashes => {
                self.request_destructive(DestructiveAction::ClearStashes);
            }
            SidebarAction::ExportStashPatch(hash) => {
                let message = self
                    .repo_state
                    .as_ref()
                    .and_then(|repo| repo.stashes.iter().find(|stash| stash.hash == hash))
                    .map(|stash| stash.message.clone())
                    .unwrap_or_else(|| "stash".to_string());
                self.open_export_commit_patch_prompt(&hash, &message);
            }
            SidebarAction::BranchFromStashPrompt(r) => self.branch_from_stash_shown(&r),
            SidebarAction::StashPrompt => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::StashSave {
                        message: String::new(),
                        staged_only: false,
                        include_untracked: true,
                        paths: None,
                    },
                );
            }
            SidebarAction::OpenRepo(path) => {
                *next_open_repo = Some(path);
            }
            SidebarAction::OpenRepoHere(path) => self.open_repository_here(path),
            SidebarAction::OpenRepoInBackground(path) => self.open_repository_in_background(path),
            SidebarAction::RemoveRepo(path) => self.remove_repository_from_list(path),
            SidebarAction::MoveRepoToCategory { path, category } => {
                self.config.move_repo_to_group(&path, &category);
                self.save_settings();
                self.set_status_named(format!("Moved {} to {category}", repo_display_name(&path)));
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
            SidebarAction::OpenWorktreeHere(path) => self.open_repository_here(path),
            SidebarAction::OpenWorktreeInBackground(path) => {
                self.open_repository_in_background(path)
            }
            SidebarAction::RemoveWorktreePrompt {
                path,
                delete_branch,
                delete_remote,
            } => self.open_remove_worktree(&path, delete_branch, delete_remote),
            SidebarAction::PruneWorktrees => self.open_prune_worktrees(),
            SidebarAction::AddWorktreePrompt(reference) => self.open_add_worktree(reference),
            SidebarAction::LockWorktreePrompt(path) => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::LockWorktree {
                        path,
                        reason: String::new(),
                    },
                );
            }
            SidebarAction::UnlockWorktree(path) => {
                self.queue_local_job("Unlocking worktree", None, move |root| {
                    worktree_unlock(root, &path)
                        .map(|_| format!("Unlocked worktree '{path}'"))
                        .map_err(|e| format!("Error unlocking worktree: {e}"))
                });
            }
            SidebarAction::OpenFile(path) => {
                if self.open_editor_file(path) {
                    self.editor_from_files = true;
                }
            }
            SidebarAction::PreviewMarkdown(path) => {
                self.open_markdown_preview(path, None);
                self.editor_from_files = true;
            }
            SidebarAction::EditFile(path) => {
                self.open_file_in_editor(path);
                self.editor_from_files = true;
            }
            SidebarAction::OpenFileExternally(path) => self.open_file_in_external_editor(&path),
            SidebarAction::LfsLock { path, lock } => self.lfs_lock(vec![path], lock),
            SidebarAction::TakeFileFromBranch(path) => self.take_file_from_branch(path),
            SidebarAction::OpenSparseCheckout => self.open_sparse_checkout(),
            SidebarAction::FilterGraphByPath(path) => {
                self.set_graph_path_filter(Some(path));
                self.active_tab = AppTab::Graph;
            }
            SidebarAction::CheckoutPullRequest(number, head, head_repo) => {
                let provider = self.sidebar_state.forge_provider;
                let request = if provider == ctrlgit_core::ForgeProvider::GitLab {
                    format!("MR {}", provider.numbered(number))
                } else {
                    format!("PR {}", provider.numbered(number))
                };
                let root = self.repo_root.clone();
                let run =
                    pull_request_checkout_run(provider, number, head, head_repo, request.clone());
                self.queue_asking_git_autostash(&root, run);
            }
            SidebarAction::RefreshPullRequests => {
                self.load_pull_requests_async();
            }
            SidebarAction::CreatePullRequestForCurrentBranch => {
                let head = self.current_branch_name();
                self.open_create_pull_request(&head, None);
            }
            SidebarAction::OpenPullRequestsModal => {
                self.open_pull_requests_modal();
            }
            SidebarAction::ShowPullRequest(number) => {
                self.open_pull_requests_modal();
                if let Some(PromptModal::PullRequests {
                    filter,
                    state_filter,
                    provider,
                    ..
                }) = &mut self.prompt_modal
                {
                    // As the window writes it, `!12` on GitLab: what the filter field shows.
                    *filter = provider.numbered(number);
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
                let said = format!("Copied the pull request's URL: {url}");
                ctx.copy_text(url);
                self.set_status(said);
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
        if self.refused_unread(super::unread::of_branch_action(&action)) {
            return;
        }
        match action {
            BranchAction::Checkout(name) => self.checkout_branch(&name),
            BranchAction::Pull => {
                let (mode, options) = self.configured_pull();
                self.start_pull(mode, options);
            }
            BranchAction::Push => self.push_current(),
            BranchAction::ForcePushPrompt(branch) => {
                self.open_force_push(Some(branch));
            }
            BranchAction::MergeIntoCurrent(name) => {
                let root = self.repo_root.clone();
                self.merge_into_current(&root, name);
            }
            BranchAction::FastForwardCurrent(name) => {
                let root = self.repo_root.clone();
                self.queue_asking_git_autostash(&root, fast_forward_run(name));
            }
            // As the drop of the branch on its upstream does: the branch checked out with
            // `git merge --ff-only`, another with a fetch that touches no file.
            BranchAction::FastForwardToUpstream(name) => {
                let upstream = self.repo_state.as_ref().and_then(|repo| {
                    let (_, upstream) = crate::branch_menu::behind_their_upstream(repo)
                        .find(|(branch, _)| branch.name == name)?;
                    Some(crate::branch_menu::upstream_revision(repo, upstream))
                });
                match upstream {
                    Some(to) => self.run_drop_action(DropAction::FastForward { branch: name, to }),
                    None => self.set_status(format!(
                        "Nothing was fast-forwarded: '{name}' is not behind its upstream, or has commits of its own"
                    )),
                }
            }
            BranchAction::RebaseCurrentOnto(name) => {
                let root = self.repo_root.clone();
                self.rebase_current_onto(&root, name);
            }
            BranchAction::InteractiveRebaseCurrentOnto(name) => {
                match self
                    .repo_state
                    .as_ref()
                    .and_then(|repo| repo.branch.clone())
                {
                    Some(current) => self.open_onto_rebase_editor(current, name),
                    None => self.set_status("Check out a branch to rebase it."),
                }
            }
            BranchAction::CreateBranchPrompt(at) => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::CreateBranch {
                        at,
                        name: String::new(),
                    },
                );
            }
            BranchAction::CreateTagPrompt(at) => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::CreateTag {
                        at,
                        name: String::new(),
                        message: String::new(),
                        sign: false,
                    },
                );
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
                    Some(modal) => self.open_dialog(self.repo_root.clone(), modal),
                    None => self.set_status(format!(
                        "No local branch tracking '{remote_branch}' points elsewhere: nothing to reset"
                    )),
                }
            }
            BranchAction::ExitSolo => self.set_solo(None),
            BranchAction::ShowGraphFrom(hash) => self.show_graph_from(hash),
            BranchAction::ToggleMute(branch) => {
                if self.muted_branches.contains(&branch) {
                    self.muted_branches.remove(&branch);
                    self.set_status(format!("Showing branch '{branch}' in the graph again"));
                } else {
                    self.muted_branches.insert(branch.clone());
                    self.set_status(format!("Hid branch '{branch}' in the graph"));
                }
                self.sidebar_state.muted_branches = self.muted_branches.clone();
                self.refresh_state();
            }
            BranchAction::RenamePrompt(old) => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::RenameBranch {
                        new: old.clone(),
                        old,
                    },
                );
            }
            BranchAction::CopyName(name) => {
                ctx.copy_text(name.clone());
                self.set_status(format!("Copied the branch name: {name}"));
            }
            BranchAction::ExportArchive(name) => {
                self.open_export_archive_prompt(&name);
            }
            BranchAction::Delete(name) => self.delete_local_branch(name),
            BranchAction::CreatePullRequest(head) => self.open_create_pull_request(&head, None),
            BranchAction::RangeDiff { old, new } => {
                let base = self.range_diff_base(&new);
                self.open_range_diff(old, new, base);
            }
            BranchAction::Compare { base, head } => {
                self.compare_base = base;
                self.compare_target = head;
                self.compare_last_key = None;
                self.active_tab = AppTab::Compare;
            }
            BranchAction::ForceDeletePrompt(name) => {
                let root = self.repo_root.clone();
                let commits = question_read::commits_of_a_branch(&self.repaint, &root, &name);
                self.open_dialog(root, PromptModal::DeleteBranchConfirm { name, commits });
            }
            BranchAction::SetUpstreamPrompt(branch) => self.set_upstream_prompt(branch),
            BranchAction::UnsetUpstream(branch) => self.unset_upstream_of(branch),
            BranchAction::PreviewConflicts(branch) => self.open_conflict_preview(branch),
            BranchAction::Dropped { source, target } => {
                let pos = ctx.pointer_latest_pos().unwrap_or_default();
                if let Some(menu) = self.drop_menu(&source, &target, pos, Err(ctx)) {
                    self.branch_drop_menu = Some(menu);
                }
            }
        }
    }

    /// The drop menu of `source` dropped on `target`, from the loaded history. With `Err(ctx)` it
    /// is the first one: what the rows can't tell (how the two stand, whether a merge into a
    /// branch behind always commits) is asked of git on a thread, the menu saying it reads
    /// meanwhile when it needs the history ([`crate::branch_menu::DropMenuRead`]). With
    /// `Ok(answer)` it is made again with what git answered. No git on the window's thread.
    pub(super) fn drop_menu(
        &self,
        source: &crate::branch_menu::BranchDragPayload,
        target: &crate::branch_menu::BranchDragPayload,
        pos: egui::Pos2,
        answer: Result<&crate::branch_menu::DropReadAnswer, &egui::Context>,
    ) -> Option<BranchDropMenu> {
        use crate::branch_menu::{
            DropMenuRead, DropReadAnswer, answered_ancestry, branches_fast_forwarded,
            offer_merge_commits, tips_to_ask,
        };
        let repo = self.repo_state.as_ref()?;
        let rows = |a: &str, d: &str| self.graph_state.is_ancestor(repo, a, d);
        let mut menu = match answer {
            Ok(answer) => {
                let ancestry = answered_ancestry(answer, &rows);
                drop_menu_for(repo, &ancestry, source, target, pos)
            }
            Err(_) => drop_menu_for(repo, &rows, source, target, pos),
        };
        // About the repository shown, whatever its state says.
        menu.root = self.repo_root.clone();
        // Settings → Pull requests off: no request of the drop menu goes there.
        if !self.config.pull_requests_enabled {
            menu.actions
                .retain(|action| !matches!(action, DropAction::CreatePullRequest { .. }));
        }
        let ctx = match answer {
            Ok(answer) => {
                offer_merge_commits(&mut menu, repo, &answer.merge_commits);
                return Some(menu);
            }
            Err(ctx) => ctx,
        };
        let tips = tips_to_ask(repo, &rows, source, target);
        let mut branches = branches_fast_forwarded(&menu);
        if tips.is_some() {
            branches = [source, target]
                .into_iter()
                .filter(|payload| !payload.remote && !payload.section)
                .map(|payload| payload.name.clone())
                .collect();
        }
        if tips.is_none() && (branches.is_empty() || repo.operation.is_some()) {
            return Some(menu);
        }
        let reading = tips.is_some();
        let answer = std::sync::Arc::new(std::sync::OnceLock::new());
        let (given, root, ctx) = (answer.clone(), self.repo_root.clone(), ctx.clone());
        let stop = std::sync::Arc::new(crate::branch_menu::StopRead::default());
        let stopped = stop.0.clone();
        let started = std::thread::Builder::new()
            .name("ctrlgit-drop-menu".into())
            .spawn(move || {
                let _ = given.set(ctrlgit_core::git::exec::cancellable(stopped, || {
                    let histories = tips.and_then(|(s, t)| {
                        ctrlgit_core::ops::histories_of(&root, &s, &t)
                            .inspect_err(|e| log::warn!("reading how two branches stand: {e}"))
                            .ok()
                            .map(|(s_in_t, t_in_s)| (s, t, s_in_t, t_in_s))
                    });
                    let merge_commits = branches
                        .into_iter()
                        .filter(|branch| ctrlgit_core::ops::merge_always_commits(&root, branch))
                        .collect();
                    DropReadAnswer {
                        histories,
                        merge_commits,
                    }
                }));
                ctx.request_repaint();
            });
        // Without the thread, the menu stays as the rows say: every action where they can't tell.
        if started.is_ok() {
            if reading {
                // On a remote's row: the remote branch it stands for, which git is asked about.
                let target_name = if target.section {
                    crate::branch_menu::remote_row_drop(repo, source, target)
                        .remote_branch
                        .map_or_else(|| target.name.clone(), |branch| branch.name)
                } else {
                    target.name.clone()
                };
                menu.actions.clear();
                menu.note = Some(format!(
                    "Reading how '{}' and '{target_name}' stand in the history…",
                    source.name
                ));
            }
            menu.read = Some(DropMenuRead {
                source: source.clone(),
                target: target.clone(),
                answer,
                stop,
            });
        }
        Some(menu)
    }

    /// The drop menu on screen, made again once git answered what it asked when it opened.
    pub(super) fn answer_drop_menu(&mut self) {
        let Some(menu) = self.branch_drop_menu.as_ref() else {
            return;
        };
        let Some(read) = menu.read.as_ref() else {
            return;
        };
        let Some(answer) = read.answer.get().cloned() else {
            return;
        };
        // About another repository (a switch closes it first): nothing is made again.
        if menu.root != self.repo_root {
            return;
        }
        let (source, target, pos) = (read.source.clone(), read.target.clone(), menu.pos);
        self.branch_drop_menu = self.drop_menu(&source, &target, pos, Ok(&answer));
    }

    /// Deleting tags `names` here, with what the remotes' lists say of them for the question.
    pub(super) fn delete_tags(&self, names: Vec<String>) -> DestructiveAction {
        let remotes_said =
            super::prompt_modal::tags_on_remotes_said(self.repo_state.as_ref(), &names);
        DestructiveAction::DeleteTags {
            names,
            remotes_said,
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
            // The branch checked out moves with `git merge --ff-only`, which `merge.autoStash`
            // makes stash and reset first: asked about then (the release review of 2026-12-07,
            // I2). Another branch moves with a fetch, which touches no file.
            DropAction::FastForward { branch, to } => {
                let autostashes =
                    (current.as_deref() == Some(branch.as_str())).then(|| Autostashes::Merge {
                        target: to.clone(),
                        into: None,
                        fast_forward_only: true,
                    });
                let run = GitAutostashRun::when(
                    Autostashes::Always,
                    label,
                    "fast-forward",
                    "Nothing was fast-forwarded",
                    false,
                    move |root| {
                        fast_forward_branch(root, &branch, &to)
                            .map(|_| format!("Fast-forwarded '{branch}' to '{to}'"))
                            .map_err(|e| format!("Fast-forward failed: {e}"))
                    },
                );
                let root = self.repo_root.clone();
                match autostashes {
                    Some(autostashes) => self
                        .queue_asking_git_autostash(&root, GitAutostashRun { autostashes, ..run }),
                    None => self.queue_git_autostash_run(&root, run),
                }
            }
            // After the checkout of `into` when it is not the branch checked out: the question
            // reads the working tree as it is, which the checkout carries over (git refuses one
            // that would change a file the working tree changed).
            DropAction::Merge { source, into } => {
                let autostashes = Autostashes::Merge {
                    target: source.clone(),
                    into: (current.as_deref() != Some(into.as_str())).then(|| into.clone()),
                    fast_forward_only: false,
                };
                let run = GitAutostashRun::when(
                    autostashes,
                    label,
                    "merge",
                    "Nothing was merged",
                    false,
                    move |root| {
                        let switched = current.as_deref() != Some(into.as_str());
                        let left = match switched {
                            true => check_out_first(root, &into, "merge")?,
                            false => None,
                        };
                        merge(root, &source)
                            .map(|_| {
                                let done = format!("Merged '{source}' into '{into}'");
                                ctrlgit_core::ops::and_left(&done, left.as_deref())
                            })
                            .map_err(|e| {
                                // The checkout stays: said first, as the graph shows it (the
                                // targeted review of 0.32, minor 23).
                                if switched {
                                    let was = current.as_deref().map_or_else(
                                        || "the detached HEAD".to_string(),
                                        |branch| format!("'{branch}'"),
                                    );
                                    format!(
                                        "Merge into '{into}' failed: '{into}' is checked out now, no longer {was}. {e}"
                                    )
                                } else {
                                    format!("Merge into '{into}' failed: {e}")
                                }
                            })
                    },
                );
                let root = self.repo_root.clone();
                self.queue_asking_git_autostash(&root, run);
            }
            DropAction::Rebase { branch, onto } => {
                let run = GitAutostashRun::when(
                    Autostashes::Setting(AutostashSetting::Rebase),
                    label,
                    "rebase",
                    "Nothing was rebased",
                    true,
                    move |root| {
                        // Another branch than the one checked out: `git rebase <onto> <branch>`,
                        // which refuses what it can't do (a change in the working tree, the
                        // `pre-rebase` hook) before it switches, as git does from a terminal. A
                        // checkout first left that branch checked out when the rebase was then
                        // refused (the review of 0.32, I9).
                        let other = (current.as_deref() != Some(branch.as_str()))
                            .then_some(branch.as_str());
                        if other.is_some() {
                            refuse_untracked_in_the_way(root, &branch)?;
                        }
                        let (rebased, left) =
                            ctrlgit_core::ops::with_what_head_leaves(root, || {
                                rebase(root, &onto, other)
                            });
                        // The branch checked out, or the commit, is rewritten, not left.
                        let left = left.filter(|_| other.is_some());
                        rebased
                            .map(|moved| {
                                let done = format!(
                                    "Rebased '{branch}' onto '{onto}'.{}",
                                    super::branch_tools::stacked_note(&moved)
                                );
                                ctrlgit_core::ops::and_left(&done, left.as_deref())
                            })
                            .map_err(super::branch_tools::rebase_failed)
                    },
                );
                let root = self.repo_root.clone();
                self.queue_asking_git_autostash(&root, run);
            }
            DropAction::InteractiveRebase { branch, onto } => {
                self.open_onto_rebase_editor(branch, onto);
            }
            // A force push replaces commits on the remote: asked in *Confirm Force Push* first,
            // as from every other entry (guide §7; decision of Q13).
            DropAction::Push {
                local,
                remote,
                remote_branch,
                set_upstream,
                force: true,
            } => {
                let replaced = format!("{remote}/{remote_branch}");
                let reason = format!(
                    "Replaces '{replaced}' with '{local}': the commits only '{replaced}' has are deleted from it. Force Push with Lease refuses when one of them was never in '{local}' (someone else's), or when the remote changed since it was last fetched."
                );
                let root = self.repo_root.clone();
                self.open_dialog(
                    root.clone(),
                    PromptModal::ForcePushConfirm {
                        branch: local.clone(),
                        reason,
                        replace: None,
                        dropped: Some(DroppedForcePush {
                            root,
                            request: PushRequest::Branch {
                                label,
                                local,
                                remote,
                                target: remote_branch,
                                set_upstream,
                                force: true,
                            },
                        }),
                    },
                );
            }
            DropAction::Push {
                local,
                remote,
                remote_branch,
                set_upstream,
                force,
            } => {
                self.start_push(
                    PushRequest::Branch {
                        label,
                        local,
                        remote,
                        target: remote_branch,
                        set_upstream,
                        force,
                    },
                    SubmodulesFirst::Check,
                );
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
                self.open_create_pull_request(&head, Some(&base));
            }
        }
    }

    /// The merge tool, when it is what the Graph tab shows: not behind another tab, the rebase
    /// or cherry-pick editor, the bisect view, or with no file selected (`graph_tab.rs` draws it only then).
    pub(super) fn merge_tool_on_screen(
        &self,
    ) -> Option<&crate::inspector::conflict_merge::ConflictEditorState> {
        let bisect_shown =
            self.bisect_open && self.repo_state.as_ref().is_some_and(|r| r.bisect.is_some());
        (self.active_tab == AppTab::Graph
            && self.rebase_editor.is_none()
            && !bisect_shown
            && self.inspector_state.selected_file.is_some())
        .then_some(())
        .and(self.inspector_state.conflict_editor.as_ref())
    }

    /// The part of [`Self::palette_context`] the action bar's Fetch, Pull and Push need, read
    /// on every frame from the branch list alone (no file list walked): their reasons are the
    /// palette's (interface review of 0.33, A5, X5).
    pub(crate) fn sync_context(&self) -> PaletteContext {
        let repo = self.repo_state.as_ref();
        PaletteContext {
            has_repo: repo.is_some(),
            has_commits: repo.is_some_and(|r| r.head.is_some()),
            on_branch: repo.is_some_and(|r| r.head.is_some() && r.branch.is_some()),
            has_remotes: repo.is_some_and(|r| !r.remotes.is_empty()),
            has_upstream: repo
                .is_some_and(|r| r.branches.iter().any(|b| b.current && b.upstream.is_some())),
            redo_available: self.redo_available,
            operation: repo.and_then(|r| r.operation.clone()),
            unread: unread_parts(repo),
            ..PaletteContext::default()
        }
    }

    /// What the command palette needs to know of the window to say which commands can run:
    /// read from what the app already holds, never git (it runs every frame the palette is
    /// open), nor the disk: what is looked up for it (Git LFS, the diff and merge tools, the AI's
    /// programs) is on a thread, and counts as unknown until then.
    pub(crate) fn palette_context(&self) -> PaletteContext {
        let repo = self.repo_state.as_ref();
        let forge_remote = repo.is_some_and(crate::branch_menu::has_forge_remote);
        let health = self.repo_health();
        let to_drop = self.selected_commits_to_drop();
        // Read on a thread: `None` while it is.
        let lfs =
            repo.and_then(|r| crate::inspector::lfs_reads::local_state(&self.repaint, &r.root));
        PaletteContext {
            lfs_unread: repo.is_some() && lfs.is_none(),
            lfs_installed: lfs.as_ref().is_some_and(|lfs| lfs.installed),
            uses_lfs: lfs.is_some_and(|lfs| {
                lfs.installed && (lfs.has_lfs_attributes || lfs.has_lfs_objects)
            }),
            has_repo: repo.is_some(),
            has_commits: repo.is_some_and(|r| r.head.is_some()),
            on_branch: repo.is_some_and(|r| r.head.is_some() && r.branch.is_some()),
            has_remotes: repo.is_some_and(|r| !r.remotes.is_empty()),
            forge_remote,
            local_branches: repo.map_or(0, |r| r.branches.len()),
            behind_upstream: repo.is_some_and(|r| {
                crate::branch_menu::behind_their_upstream(r)
                    .next()
                    .is_some()
            }),
            has_staged: repo.is_some_and(|r| !r.working.staged.is_empty()),
            // A submodule listed for the work inside it has nothing to stage, stash or discard
            // here (its own Discard Submodule Changes is `changed_submodules`).
            has_unstaged: repo.is_some_and(|r| {
                r.working
                    .unstaged
                    .iter()
                    .any(|f| !r.working.is_work_inside_submodule(&f.path))
                    || !r.working.conflicts.is_empty()
            }),
            has_stashes: repo.is_some_and(|r| !r.stashes.is_empty()),
            has_tags: repo.is_some_and(|r| !r.tags.is_empty()),
            has_submodules: repo.is_some_and(|r| !r.submodules.is_empty()),
            changed_submodules: repo.is_some_and(|r| {
                r.submodules
                    .iter()
                    .any(|s| s.initialized && (s.is_dirty() || s.is_moved()))
            }),
            checked_out_submodules: repo
                .is_some_and(|r| r.submodules.iter().any(|s| s.initialized)),
            nested_repositories: repo.is_some_and(|r| !r.working.nested_repositories.is_empty()),
            drifting_submodules: repo
                .is_some_and(|r| r.submodules.iter().any(|s| s.url_drift.is_some())),
            removable_worktrees: repo.is_some_and(|r| {
                r.worktrees
                    .iter()
                    .any(|w| !w.main && !w.current && !w.prunable)
            }),
            unread: unread_parts(repo),
            operation: repo.and_then(|r| r.operation.clone()),
            step_applied: repo
                .and_then(|r| r.operation_detail.as_ref())
                .is_some_and(|detail| detail.step_applied),
            stash_off: repo.is_some_and(|r| crate::branch_menu::stash_off(r).is_some()),
            rebase_half_made: repo.is_some_and(crate::inspector::operation_panel::half_made),
            rebase_as: self.rebase_as(),
            has_conflicts: repo
                .is_some_and(|r| !r.conflict_files.is_empty() || !r.working.conflicts.is_empty()),
            conflicts_restartable: self.conflicts_restartable(),
            open_conflict_sides: self
                .merge_tool_on_screen()
                .is_some_and(|editor| editor.offers_sides()),
            open_conflict_base: self
                .merge_tool_on_screen()
                .is_some_and(|editor| editor.offers_base()),
            merge_output: self
                .merge_tool_on_screen()
                .filter(|editor| editor.has_output())
                .map(|editor| editor.can_reset_output()),
            conflict_job: self.conflict_job_running().map(str::to_string),
            stash_apply_undoable: self.undoable_stash_apply().is_some(),
            has_hooks: repo.is_some_and(|r| !r.hooks.is_empty()),
            hook_retry: self.hook_retry_offered(),
            git_busy: self.git_action_running() || self.repo_busy(&self.repo_root),
            perf_report_blocked: self.perf_report_blocked(),
            bisecting: repo.is_some_and(|r| r.bisect.is_some()),
            bisect_off: repo.is_some_and(|r| crate::branch_menu::bisect_off(r).is_some()),
            redo_available: self.redo_available,
            repo_tabs: self.open_repo_tabs.len(),
            settings_unread: self.config.file_unread.is_some(),
            has_recent_repos: self
                .config
                .recent_repos
                .iter()
                .any(|path| *path != self.repo_root),
            recent_not_in_tabs: self
                .config
                .recent_repos
                .iter()
                .any(|path| !self.open_repo_tabs.contains(path)),
            repositories_view: self.sidebar_state.show_repo_manager,
            other_categories: self
                .config
                .repo_groups
                .iter()
                .any(|group| !group.repos.contains(&self.repo_root)),
            path_filter: self.graph_path_filter.is_some(),
            anything_hidden: !self.muted_branches.is_empty()
                || !self.muted_tags.is_empty()
                || !self.muted_stashes.is_empty()
                || self.hide_tags
                || self.hide_stashes,
            diff_shown: self.inspector_state.selected_file.is_some()
                && self.inspector_state.diff_content.is_some(),
            image_shown: self
                .inspector_state
                .selected_file
                .as_ref()
                .is_some_and(|file| is_image_path(&file.path)),
            editor_available: ctrlgit_core::is_editor_available(&self.config.editor_command),
            signoff: self.inspector_state.signoff,
            sign_commits: self.inspector_state.gpg_sign,
            word_wrap: self.config.diff_word_wrap,
            markdown_file: repo.is_some() && self.markdown_preview_possible(),
            markdown_preview: self.markdown_preview_visible(),
            mermaid_diagrams: self.markdown.diagrams,
            file_shown: repo.is_some() && self.shown_file_path().is_some(),
            find_in_view: self.find_in_view_target().is_some(),
            version_shown: repo.is_some() && self.shown_file_version().is_some(),
            other_refs: repo.is_some_and(|r| {
                !r.tags.is_empty()
                    || !r.remote_branches.is_empty()
                    || r.branches.iter().any(|b| !b.current)
            }),
            ci_status: self.config.forge_ci_status,
            pull_requests: self.config.pull_requests_enabled,
            pull_requests_auto: self.config.pull_requests_auto_load,
            ai_enabled: self.config.ai.enabled,
            ai_ask: self.config.ai.ask_before_sending,
            material_file_icons: self.config.material_file_icons,
            ai_commit_off: self
                .config
                .ai
                .feature_off(ctrlgit_core::ai::AiFeature::CommitMessages)
                .or_else(|| crate::ai_programs::missing_model(&self.repaint, &self.config.ai)),
            diff_tool_file: self.shown_diff_for_diff_tool().is_some(),
            commit_shown: self.commit_detail.is_some() || self.multi_commit_detail.is_some(),
            // Looked up on a thread while the palette shows: unknown counts as there.
            diff_tool_missing: repo.is_some()
                && matches!(
                    crate::external_editor::diff_tool_state(&self.repaint),
                    Some(Err(_))
                ),
            // The tool that would run, Settings' or the one found by itself.
            diff_tool_no_folders: repo.is_some()
                && !crate::external_editor::diff_tool_compares_folders(&self.repaint),
            compare_shown: self.compare_revs.is_some(),
            working_file_shown: self.working_file_shown().is_some(),
            merge_tool_missing: repo.is_some()
                && matches!(
                    crate::external_editor::merge_tool_state(&self.repaint),
                    Some(Err(_))
                ),
            sparse_checkout: health.is_some_and(|h| h.sparse),
            shallow: health.is_some_and(|h| h.shallow),
            maintenance_on: health.is_some_and(|h| h.maintenance),
            // Until the repository's speed-ups are read, git's version and what is on are not
            // known: nothing is offered that would write the configuration blind.
            maintenance_unavailable: match health {
                Some(h) => h.maintenance_unavailable(),
                None => Some("Reading the repository's speed-ups…"),
            },
            has_remote_branches: repo
                .is_some_and(|r| r.remote_branches.iter().any(|b| !b.name.ends_with("/HEAD"))),
            conflict_preview_unavailable: self
                .conflict_preview_unavailable()
                .map(|_| "Needs Git 2.38 or newer (git merge-tree --write-tree)"),
            has_upstream: repo
                .is_some_and(|r| r.branches.iter().any(|b| b.current && b.upstream.is_some())),
            no_new_tab: crate::app::why_no_new_tab(&self.open_repo_tabs, &self.repo_root),
            file_open: self.editor_file_path.is_some(),
            upstream_gone: repo.is_some_and(|r| {
                r.branches
                    .iter()
                    .any(|b| b.current && b.upstream.as_ref().is_some_and(|u| u.gone))
            }),
            has_message_history: !self
                .inspector_state
                .message_history
                .messages(&self.repo_root)
                .is_empty(),
            first_parent: self.first_parent_history(),
            from_a_commit: self.graph_place.from.is_some(),
            line_history: self.line_history_target().err(),
            blame_unavailable: self.blame_on_screen().err(),
            blame_shown: self.blame_shown(),
            selected_commits: to_drop.len(),
            worktree_selected: self.selected_hashes.contains("WORKTREE"),
            // The graph's answers over the rows it holds (no git): one walk from HEAD, kept.
            // Not for a range of hundreds: the drop's own read says it then.
            selection_off_branch: to_drop.len() <= 64
                && repo.is_some_and(|repo| {
                    let head = repo.head.as_deref().unwrap_or_default();
                    to_drop
                        .iter()
                        .any(|hash| self.graph_state.is_ancestor(repo, hash, head) == Some(false))
                }),
        }
    }

    /// The commits selected in the graph, the working-tree row aside: what Delete and *Drop
    /// Selected Commits…* drop.
    pub(super) fn selected_commits_to_drop(&self) -> Vec<String> {
        self.selected_hashes
            .iter()
            .filter(|hash| hash.as_str() != "WORKTREE")
            .cloned()
            .collect()
    }

    /// Settings, on page `category`, with no search typed.
    pub(super) fn open_settings_page(&mut self, category: crate::settings::SettingsCategory) {
        self.settings_state.active_category = category;
        self.settings_state.search_query.clear();
        self.active_tab = AppTab::Settings;
    }

    /// The branch checked out, or "HEAD" when none is.
    fn current_branch_name(&self) -> String {
        self.repo_state
            .as_ref()
            .and_then(|repo| repo.branch.clone())
            .unwrap_or_else(|| "HEAD".to_string())
    }

    /// The branches a command picks from: the local ones but the checked-out one, then the
    /// remote ones when `remote` (without `origin/HEAD`), each given back as the actions name it
    /// to git (`crate::branch_menu::branch_revision`).
    pub(super) fn branch_pick_items(&self, local: bool, remote: bool) -> Vec<PickItem> {
        let Some(repo) = self.repo_state.as_ref() else {
            return Vec::new();
        };
        let mut items = Vec::new();
        let revisions = crate::branch_menu::BranchRevisions::new(repo);
        if local {
            items.extend(
                repo.branches
                    .iter()
                    .filter(|b| !b.current)
                    .map(|b| PickItem {
                        label: b.name.clone(),
                        detail: "local".to_string(),
                        value: b.name.clone(),
                    }),
            );
        }
        if remote {
            items.extend(
                repo.remote_branches
                    .iter()
                    .filter(|b| !b.name.ends_with("/HEAD"))
                    .map(|b| PickItem {
                        label: b.name.clone(),
                        detail: "remote".to_string(),
                        value: revisions.revision(&b.name, true),
                    }),
            );
        }
        items
    }

    /// A pull in `mode`, whatever Settings → Pull mode says.
    fn pull_with(&mut self, mode: PullMode) {
        let (_, options) = self.configured_pull();
        self.start_pull(mode, options);
    }

    /// Commit (and push) from the palette: what the commit box would commit, or, when it
    /// can't yet, the commit box with the keyboard in the summary and the step that is missing.
    fn commit_from_palette(&mut self, push: bool) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let state = &self.inspector_state;
        // The message on screen is the stopped operation's, not the draft of other work left in the
        // box behind it (COMMIT-13 of the search for lost work of 24/12/2026).
        if repo.operation.is_some() {
            self.commit_at_the_stop_from_palette(push);
            return;
        }
        let blocked = crate::inspector::commit_unread(repo).or_else(|| {
            crate::inspector::commit_blocked(
                &state.commit_message,
                repo.working.staged.len(),
                repo.working.unstaged.len(),
                state.amend,
                state.template_untouched(),
            )
        });
        let push = push && crate::inspector::can_push_now(repo);
        match blocked {
            None => {
                let message = crate::inspector::panel_kit::full_message(
                    &state.commit_message,
                    &state.commit_description,
                );
                let (amend, signoff, gpg_sign) = (state.amend, state.signoff, state.gpg_sign);
                self.commit_staged(message, amend, signoff, gpg_sign, push);
            }
            Some(reason) => {
                if !self.show_working_changes() {
                    return;
                }
                self.inspector_state.focus_message = true;
                self.set_status(reason.explanation());
            }
        }
    }

    /// *Git: Amend Last Commit…* at a stop where the commit is in the branch: its message comes in the
    /// panel, the one on screen, and the palette's commit amends it.
    fn amend_at_the_stop(&mut self) {
        let Some(head) = self.repo_state.as_ref().and_then(|repo| repo.head.clone()) else {
            return;
        };
        let asked = head.clone();
        self.read_then(
            "last commit",
            move |root| ctrlgit_core::ops::commit_message(root, &asked),
            move |app, message| {
                let still_there = app.repo_state.as_ref().is_some_and(|repo| {
                    repo.head.as_deref() == Some(head.as_str())
                        && (repo.operation_detail.as_ref()).is_some_and(|d| d.step_applied)
                });
                if !still_there {
                    return;
                }
                match message {
                    Ok(message) => app.amend_from_the_panel(head, &message),
                    Err(error) => {
                        app.set_status(format!("Could not read the last commit message: {error}"))
                    }
                }
            },
        );
    }

    /// [`Self::commit_from_palette`] while an operation is stopped: what is staged, with the message
    /// of its panel. A merge is finished as *Commit and Merge* does, and a patch as *Continue Patch*:
    /// `git commit` there would make the patch the user's, without its author, and git would have
    /// nothing left to continue with.
    fn commit_at_the_stop_from_palette(&mut self, push: bool) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let state = &self.inspector_state;
        let blocked = crate::inspector::commit_unread(repo).or_else(|| {
            crate::inspector::commit_blocked(
                &state.operation_summary,
                repo.working.staged.len(),
                repo.working.unstaged.len(),
                false,
                false,
            )
        });
        if let Some(reason) = blocked {
            if self.show_working_changes() {
                self.set_status(reason.explanation());
            }
            return;
        }
        let push = push && crate::inspector::can_push_now(repo);
        let kind = repo.operation.clone().unwrap_or_default();
        if kind == "am" && push {
            self.set_status(
                "Nothing was committed: a patch is being applied. Continue Patch commits it, then push",
            );
            return;
        }
        let finishes = kind == "am" || kind == "merge" && !push;
        let message = crate::inspector::panel_kit::full_message(
            &state.operation_summary,
            &state.operation_description,
        );
        // *Amend* ticked before the stop, in the box the panel hides, is not for this commit: it
        // rewrote the one before it (counter-review of phase 7).
        let amends = state.operation_amends.clone();
        if amends.is_some() && amends != repo.head {
            self.inspector_state.operation_amends = None;
            self.set_status(super::graph_tab::ANOTHER_LAST_COMMIT);
            return;
        }
        let (signoff, gpg_sign) = (state.signoff, state.gpg_sign);
        if finishes {
            self.continue_operation(kind, Some(message), false);
        } else {
            let from = super::graph_tab::MessageFrom::Panel { amends };
            self.commit_staged_from(message, false, signoff, gpg_sign, push, from);
        }
    }

    /// The second step of a command chose `value`.
    pub(super) fn handle_palette_pick(
        &mut self,
        ctx: &egui::Context,
        kind: PickKind,
        value: String,
    ) {
        match kind {
            PickKind::SwitchBranch => self.checkout_branch(&value),
            PickKind::MergeIntoCurrent => {
                self.handle_branch_action(ctx, BranchAction::MergeIntoCurrent(value))
            }
            PickKind::RebaseCurrentOnto => {
                self.handle_branch_action(ctx, BranchAction::RebaseCurrentOnto(value))
            }
            PickKind::InteractiveRebaseCurrentOnto => {
                self.handle_branch_action(ctx, BranchAction::InteractiveRebaseCurrentOnto(value))
            }
            PickKind::DeleteBranch => self.delete_local_branch(value),
            PickKind::DropStash => {
                let mut parts = value.splitn(3, ' ');
                let stash = ctrlgit_core::ops::PickedStash {
                    id: parts.next().unwrap_or_default().to_string(),
                    shown: parts.next().unwrap_or_default().to_string(),
                    message: parts.next().unwrap_or_default().to_string(),
                };
                self.request_destructive(DestructiveAction::DropStash { stash });
            }
            PickKind::DeleteTag => self.request_destructive(self.delete_tags(vec![value])),
            PickKind::EditRemoteUrl => self.open_edit_remote_url(&value),
            PickKind::OpenRecent => self.open_repository(value),
            PickKind::OpenRecentHere => self.open_repository_here(value),
            PickKind::OpenRecentInBackground => self.open_repository_in_background(value),
            PickKind::SwitchRepoTab => self.open_repository(value),
            PickKind::MoveToCategory => {
                let root = self.repo_root.clone();
                let mut next_open_repo = None;
                self.dispatch_sidebar_action(
                    ctx,
                    SidebarAction::MoveRepoToCategory {
                        path: root,
                        category: value,
                    },
                    &mut next_open_repo,
                );
            }
            PickKind::TakeFileFrom => {
                if let Some(path) = self.take_file_path.take() {
                    self.restore_file_version(value, path, false);
                }
            }
            PickKind::SetUpstream => self.set_upstream_to(value),
            PickKind::FastForwardToUpstream => {
                self.handle_branch_action(ctx, BranchAction::FastForwardToUpstream(value))
            }
            PickKind::PreviewConflicts => self.open_conflict_preview(value),
            PickKind::PreviousCommitMessage => self.use_previous_message(&value),
            PickKind::CoAuthor => self.add_coauthor(&value),
            PickKind::EditSubmodule => self.open_edit_submodule(&value),
            PickKind::DiscardSubmodule => self.open_discard_submodule(&value),
            PickKind::OpenNestedRepository => self.open_nested_repository(&value),
            PickKind::AddNestedAsSubmodule => self.add_nested_as_submodule(value),
            PickKind::SyncSubmoduleUrl => {
                self.handle_sidebar_action(ctx, SidebarAction::SyncSubmodule(value))
            }
            PickKind::DeleteSubmodule => self.open_delete_submodule(&value),
            // The same path as the menu's *Open This Submodule* / *Initialize and Open This
            // Submodule* (code review 2026-12-01b, B12).
            PickKind::OpenSubmodule => {
                let full_path = std::path::Path::new(&self.repo_root)
                    .join(&value)
                    .to_string_lossy()
                    .to_string();
                self.handle_sidebar_action(ctx, SidebarAction::OpenSubmodule(full_path))
            }
            PickKind::DeinitSubmodule => self.open_deinit_submodule(&value),
            PickKind::RemoveWorktree => self.open_remove_worktree(&value, false, false),
        }
    }

    pub fn execute_palette_command(&mut self, cmd: PaletteCommand) {
        if self.refused_unread(super::unread::of_command(cmd)) {
            return;
        }
        match cmd {
            PaletteCommand::Fetch => {
                self.run_toolbar_fetch(ToolbarFetchMode::FetchAll);
            }
            PaletteCommand::Pull => {
                let (configured, options) = self.configured_pull();
                self.start_pull(configured, options);
            }
            PaletteCommand::Push => self.push_current(),
            PaletteCommand::PullMerge => self.pull_with(PullMode::Merge),
            PaletteCommand::PullRebase => self.pull_with(PullMode::Rebase),
            PaletteCommand::PullFastForwardOnly => self.pull_with(PullMode::FastForwardOnly),
            PaletteCommand::PullFrom => self.open_pull_from(),
            PaletteCommand::PushTo => self.open_push_to(false),
            PaletteCommand::ForcePush => self.open_force_push(None),
            PaletteCommand::SwitchBranch => {
                let items = self.branch_pick_items(true, true);
                self.command_palette.open_pick(
                    PickKind::SwitchBranch,
                    crate::labels::CHECK_OUT_BRANCH,
                    items,
                );
            }
            PaletteCommand::MergeIntoCurrent => {
                let items = self.branch_pick_items(true, true);
                let title = format!("Merge into '{}'", self.current_branch_name());
                self.command_palette
                    .open_pick(PickKind::MergeIntoCurrent, title, items);
            }
            PaletteCommand::RebaseCurrentOnto => {
                let items = self.branch_pick_items(true, true);
                let title = format!("Rebase '{}' onto", self.current_branch_name());
                self.command_palette
                    .open_pick(PickKind::RebaseCurrentOnto, title, items);
            }
            PaletteCommand::InteractiveRebaseCurrentOnto => {
                let items = self.branch_pick_items(true, true);
                let title = format!("Interactive rebase '{}' onto", self.current_branch_name());
                self.command_palette.open_pick(
                    PickKind::InteractiveRebaseCurrentOnto,
                    title,
                    items,
                );
            }
            PaletteCommand::DropStash => {
                let items = self
                    .repo_state
                    .as_ref()
                    .map(|repo| {
                        repo.stashes
                            .iter()
                            .map(|stash| PickItem {
                                label: stash.message.clone(),
                                detail: stash.r#ref.clone(),
                                // The stash as listed when the picker opened: a refresh while
                                // it is open moves the places (counter-review of the 0.34
                                // phase 9b).
                                value: format!("{} {} {}", stash.hash, stash.r#ref, stash.message),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.command_palette.open_pick(
                    PickKind::DropStash,
                    "Drop a stash (asks first)",
                    items,
                );
            }
            PaletteCommand::DeleteTag => {
                let items = self
                    .repo_state
                    .as_ref()
                    .map(|repo| {
                        repo.tags
                            .iter()
                            .map(|tag| PickItem {
                                label: tag.name.clone(),
                                detail: tag.hash.chars().take(7).collect(),
                                value: tag.name.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.command_palette.open_pick(
                    PickKind::DeleteTag,
                    "Delete a local tag (asks first; the remotes keep theirs)",
                    items,
                );
            }
            PaletteCommand::DeleteBranch => {
                let items = self.branch_pick_items(true, false);
                self.command_palette.open_pick(
                    PickKind::DeleteBranch,
                    "Delete branch (asks first when it is not merged)",
                    items,
                );
            }
            PaletteCommand::RenameCurrentBranch => {
                let current = self.current_branch_name();
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::RenameBranch {
                        new: current.clone(),
                        old: current,
                    },
                );
            }
            PaletteCommand::CreatePullRequest => {
                let head = self.current_branch_name();
                self.open_create_pull_request(&head, None);
            }
            PaletteCommand::SetUpstream => {
                let branch = self.current_branch_name();
                self.set_upstream_prompt(branch);
            }
            PaletteCommand::UnsetUpstream => {
                let branch = self.current_branch_name();
                self.unset_upstream_of(branch);
            }
            PaletteCommand::FastForwardToUpstream => {
                let items = self
                    .repo_state
                    .as_ref()
                    .map(|repo| {
                        crate::branch_menu::behind_their_upstream(repo)
                            .map(|(branch, upstream)| PickItem {
                                label: branch.name.clone(),
                                detail: format!("{} behind '{}'", upstream.behind, upstream.name),
                                value: branch.name.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.command_palette.open_pick(
                    PickKind::FastForwardToUpstream,
                    "Fast-forward branch to its upstream (no checkout)",
                    items,
                );
            }
            PaletteCommand::CleanUpBranches => self.open_branch_cleanup(),
            PaletteCommand::OpenCommitOnService => {
                if let Some(hash) = self.commit_for_links() {
                    self.open_commit_on_service(&hash);
                }
            }
            PaletteCommand::CopyCommitLink => {
                if let Some(hash) = self.commit_for_links() {
                    let ctx = self.repaint.clone();
                    self.copy_commit_link(&ctx, &hash);
                }
            }
            PaletteCommand::PreviewConflicts => {
                let items = self.branch_pick_items(true, true);
                let title = format!(
                    "Conflicts of a merge or a rebase of '{}' with",
                    self.current_branch_name()
                );
                self.command_palette
                    .open_pick(PickKind::PreviewConflicts, title, items);
            }
            PaletteCommand::DropSelectedCommits => {
                let hashes = self.selected_commits_to_drop();
                self.request_drop_commits(hashes);
            }
            PaletteCommand::Commit => self.commit_from_palette(false),
            PaletteCommand::UsePreviousCommitMessage => self.open_previous_messages_pick(),
            PaletteCommand::AddCoAuthor => self.open_coauthors_pick(),
            PaletteCommand::CommitAndPush => self.commit_from_palette(true),
            PaletteCommand::AmendLastCommit => {
                if !self.show_working_changes() {
                    return;
                }
                if (self.repo_state.as_ref()).is_some_and(|repo| repo.operation.is_some()) {
                    self.amend_at_the_stop();
                    return;
                }
                if !self.inspector_state.amend {
                    self.inspector_state.amend = true;
                    self.amend_toggled(true);
                }
                self.inspector_state.focus_message = true;
                self.set_status("Amend: edit the last commit's message, then commit");
            }
            PaletteCommand::DiscardAll => {
                self.request_destructive(self.discard_all_action());
            }
            PaletteCommand::StashStaged => {
                self.run_git_action_async("Stash staged changes", |root| {
                    stash_push(&root, None, true, Some("CtrlGit staged stash"))
                        .map_err(|e| e.to_string())
                });
            }
            PaletteCommand::StashApplyLatest => {
                self.run_git_action_async("Apply stash", |root| {
                    stash_apply(&root, "stash@{0}").map_err(|e| e.to_string())
                });
            }
            PaletteCommand::ExportLatestStashPatch => {
                let latest = self
                    .repo_state
                    .as_ref()
                    .and_then(|repo| repo.stashes.first())
                    .map(|stash| (stash.hash.clone(), stash.message.clone()));
                if let Some((hash, message)) = latest {
                    self.open_export_commit_patch_prompt(&hash, &message);
                }
            }
            PaletteCommand::ClearStashes => {
                self.request_destructive(DestructiveAction::ClearStashes);
            }
            PaletteCommand::ContinueOperation => {
                if let Some(kind) = self.repo_state.as_ref().and_then(|r| r.operation.clone()) {
                    let state = &self.inspector_state;
                    let message = crate::inspector::panel_kit::full_message(
                        &state.operation_summary,
                        &state.operation_description,
                    );
                    let message = (!message.trim().is_empty()).then_some(message);
                    self.continue_operation(kind, message, false);
                }
            }
            PaletteCommand::ContinueWithoutHooks => self.continue_without_hooks(),
            PaletteCommand::RetryWithoutHooks => self.retry_hook_stop_without_hooks(),
            PaletteCommand::OpenHooksFolder => self.open_hooks_folder(),
            PaletteCommand::SkipCommit => {
                if let Some(operation) = self.repo_state.as_ref().and_then(|r| r.operation.clone())
                {
                    self.ask_leaving_operation(operation, true);
                }
            }
            PaletteCommand::UndoStashApply => self.request_undo_stash_apply(),
            PaletteCommand::AbortOperation => {
                if let Some(operation) = self.repo_state.as_ref().and_then(|r| r.operation.clone())
                {
                    self.ask_leaving_operation(operation, false);
                }
            }
            PaletteCommand::BisectStart => {
                if let Some(head) = self.repo_state.as_ref().and_then(|r| r.head.clone()) {
                    self.active_tab = AppTab::Graph;
                    self.start_bisect(head, None);
                }
            }
            PaletteCommand::BisectGood => {
                self.mark_bisect(ctrlgit_core::bisect::BisectVerdict::Good, None)
            }
            PaletteCommand::BisectBad => {
                self.mark_bisect(ctrlgit_core::bisect::BisectVerdict::Bad, None)
            }
            PaletteCommand::BisectSkip => {
                self.mark_bisect(ctrlgit_core::bisect::BisectVerdict::Skip, None)
            }
            PaletteCommand::BisectStop => self.finish_bisect(None),
            PaletteCommand::BisectShow => {
                self.active_tab = AppTab::Graph;
                self.bisect_open = true;
            }
            PaletteCommand::ShowGraph => {
                if self.merge_picks_stay() {
                    return;
                }
                self.active_tab = AppTab::Graph;
                self.bisect_open = false;
            }
            PaletteCommand::ShowWorkingChanges => {
                self.show_working_changes();
            }
            PaletteCommand::ZoomIn | PaletteCommand::ZoomOut | PaletteCommand::ActualSize => {
                let zoom = normalize_zoom_factor(self.config.ui_zoom_factor);
                let zoom = match cmd {
                    PaletteCommand::ZoomIn => zoom + UI_ZOOM_STEP,
                    PaletteCommand::ZoomOut => zoom - UI_ZOOM_STEP,
                    _ => UI_ZOOM_DEFAULT,
                };
                let ctx = self.repaint.clone();
                self.set_zoom_factor(&ctx, zoom);
            }
            PaletteCommand::OpenRecent
            | PaletteCommand::OpenRecentHere
            | PaletteCommand::OpenRecentInBackground => {
                let (kind, title) = match cmd {
                    PaletteCommand::OpenRecentHere => (
                        PickKind::OpenRecentHere,
                        "Open a recent repository in this tab",
                    ),
                    PaletteCommand::OpenRecentInBackground => (
                        PickKind::OpenRecentInBackground,
                        "Open a recent repository in a background tab",
                    ),
                    _ => (PickKind::OpenRecent, "Open a recent repository"),
                };
                let behind = kind == PickKind::OpenRecentInBackground;
                let items = self
                    .config
                    .recent_repos
                    .iter()
                    .filter(|path| **path != self.repo_root)
                    .filter(|path| !behind || !self.open_repo_tabs.contains(path))
                    .map(|path| PickItem {
                        label: repo_display_name(path),
                        detail: path.clone(),
                        value: path.clone(),
                    })
                    .collect();
                self.command_palette.open_pick(kind, title, items);
            }
            PaletteCommand::ToggleRepositoriesView => self.toggle_repositories_view(),
            PaletteCommand::MoveRepoToCategory => {
                let items = self
                    .config
                    .repo_groups
                    .iter()
                    .filter(|group| !group.repos.contains(&self.repo_root))
                    .map(|group| PickItem {
                        label: group.name.clone(),
                        detail: format!("{} repositories", group.repos.len()),
                        value: group.name.clone(),
                    })
                    .collect();
                self.command_palette.open_pick(
                    PickKind::MoveToCategory,
                    "Move the repository to a category",
                    items,
                );
            }
            PaletteCommand::InitRepo => self.open_init_dialog(),
            PaletteCommand::RevealInFileManager => {
                let root = self.repo_root.clone();
                self.reveal_path_in_folder(&root);
            }
            PaletteCommand::OpenInTerminal => {
                let root = self.repo_root.clone();
                self.open_system_terminal(&root);
            }
            PaletteCommand::OpenInEditor => self.open_repository_in_external_editor(),
            PaletteCommand::OpenIdentitySettings => {
                self.open_settings_page(crate::settings::SettingsCategory::GitIdentity)
            }
            PaletteCommand::OpenAccountsSettings => {
                self.open_settings_page(crate::settings::SettingsCategory::Integrations)
            }
            PaletteCommand::OpenSshSettings => {
                self.open_settings_page(crate::settings::SettingsCategory::Ssh)
            }
            PaletteCommand::OpenConfirmationsSettings => {
                self.open_settings_page(crate::settings::SettingsCategory::Confirmations)
            }
            PaletteCommand::OpenSubmodulesSettings => {
                self.open_settings_page(crate::settings::SettingsCategory::SubmodulesWorktrees)
            }
            PaletteCommand::OpenThemeSettings => {
                self.open_settings_page(crate::settings::SettingsCategory::Appearance)
            }
            PaletteCommand::OpenAiSettings => {
                self.open_settings_page(crate::settings::SettingsCategory::AiAssistant)
            }
            PaletteCommand::OpenExternalToolsSettings => {
                self.open_settings_page(crate::settings::SettingsCategory::ExternalTools)
            }
            PaletteCommand::OpenDiffSettings => {
                self.open_settings_page(crate::settings::SettingsCategory::DiffBlame)
            }
            PaletteCommand::OpenGeneralSettings => {
                self.open_settings_page(crate::settings::SettingsCategory::General)
            }
            PaletteCommand::OpenGraphSettings => {
                self.open_settings_page(crate::settings::SettingsCategory::GraphView)
            }
            PaletteCommand::OpenEditorSettings => {
                self.open_settings_page(crate::settings::SettingsCategory::Editor)
            }
            PaletteCommand::ToggleMermaidDiagrams => self.toggle_mermaid_diagrams(),
            PaletteCommand::ToggleAi => {
                self.config.ai.enabled = !self.config.ai.enabled;
                self.save_settings();
                self.set_status(if self.config.ai.enabled {
                    "AI features turned on"
                } else {
                    "AI features turned off: nothing is sent to an AI"
                });
            }
            PaletteCommand::ToggleAiAskBeforeSending => {
                self.config.ai.ask_before_sending = !self.config.ai.ask_before_sending;
                self.save_settings();
                self.set_status(if self.config.ai.ask_before_sending {
                    "CtrlGit asks before sending anything to the AI"
                } else {
                    "CtrlGit sends to the AI without asking, unless a secret may be in it"
                });
            }
            PaletteCommand::RetryReadingSettings => self.retry_reading_settings(),
            // As **Import…** of the Settings footer, where its question shows.
            PaletteCommand::ImportSettings => {
                self.active_tab = AppTab::Settings;
                self.settings_state.request_import_settings_picker = true;
            }
            PaletteCommand::PlayStartupAnimation => {
                // Off only at startup: asked for by name, it plays at the cinematic pace.
                let pace = match crate::splash::Pace::from_setting(&self.config.startup_animation) {
                    crate::splash::Pace::Off => crate::splash::Pace::Cinematic,
                    pace => pace,
                };
                self.play_startup_animation(pace);
            }
            PaletteCommand::ToggleMaterialFileIcons => {
                self.config.material_file_icons = !self.config.material_file_icons;
                self.save_settings();
                self.set_status(if self.config.material_file_icons {
                    "Files and folders show icons by type"
                } else {
                    "Files and folders show the simple icons"
                });
            }
            PaletteCommand::OpenShortcuts => {
                self.open_settings_page(crate::settings::SettingsCategory::Shortcuts)
            }
            PaletteCommand::AddWorktree => self.open_add_worktree(None),
            PaletteCommand::CreateBranch => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::CreateBranch {
                        at: "HEAD".to_string(),
                        name: String::new(),
                    },
                );
            }
            PaletteCommand::CreateTag => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::CreateTag {
                        at: "HEAD".to_string(),
                        name: String::new(),
                        message: String::new(),
                        sign: false,
                    },
                );
            }
            PaletteCommand::StashSave => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::StashSave {
                        message: String::new(),
                        staged_only: false,
                        include_untracked: true,
                        paths: None,
                    },
                );
            }
            PaletteCommand::StashPop => {
                self.pop_latest_stash();
            }
            PaletteCommand::StageAll => self.stage_all_changes(),
            PaletteCommand::UnstageAll => self.unstage_all_changes(),
            PaletteCommand::Refresh => {
                self.refresh_asked();
            }
            PaletteCommand::FindInFile => {
                self.open_find_in_view();
            }
            PaletteCommand::FindInGraph => {
                self.graph_search_open = true;
                self.graph_search_focus = true;
                self.active_tab = AppTab::Graph;
            }
            PaletteCommand::SearchHistory => {
                self.graph_search_open = true;
                self.graph_search_focus = true;
                self.active_tab = AppTab::Graph;
                self.set_graph_search_filter(true);
            }
            PaletteCommand::ToggleSidebar => {
                self.toggle_sidebar();
            }
            PaletteCommand::ToggleInspector => self.toggle_inspector(),
            PaletteCommand::ToggleConsole => {
                self.console_state.is_open = !self.console_state.is_open;
                if self.console_state.is_open {
                    self.terminal_state.is_open = false;
                }
            }
            PaletteCommand::ToggleTerminal => {
                // No repository: no folder to start the shell in (Ctrl+` comes here too).
                if self.repo_root.is_empty() && !self.terminal_state.is_open {
                    self.set_status(crate::modals::command_palette::NO_REPO);
                    return;
                }
                self.terminal_state.toggle();
                if self.terminal_state.is_open {
                    self.console_state.is_open = false;
                }
            }
            PaletteCommand::ToggleWordWrap => {
                self.toggle_word_wrap();
            }
            PaletteCommand::ToggleMarkdownPreview => {
                self.toggle_markdown_preview();
            }
            PaletteCommand::ToggleBlame => match self.blame_on_screen() {
                Ok(target) => self.toggle_blame(target),
                Err(why) => self.set_status(why),
            },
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
            // The remote is chosen, as in REMOTE: never guessed (`feature-completeness`).
            PaletteCommand::EditRemoteUrl => {
                let items = self
                    .repo_state
                    .as_ref()
                    .map(|repo| {
                        repo.remote_details
                            .iter()
                            .map(|remote| PickItem {
                                label: remote.name.clone(),
                                detail: remote.fetch_url.clone().unwrap_or_default(),
                                value: remote.name.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                self.command_palette.open_pick(
                    PickKind::EditRemoteUrl,
                    "Edit the URLs of remote",
                    items,
                );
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
                let needs_key = self
                    .repo_state
                    .as_ref()
                    .is_some_and(|repo| crate::inspector::signing_needs_a_key(&repo.identity));
                self.set_status(if !self.inspector_state.gpg_sign {
                    "Commit signing disabled".to_string()
                } else if needs_key {
                    "Commit signing enabled, but SSH signing has no key: choose one in Settings → \
                     Git & Identity → Commit Signing"
                        .to_string()
                } else {
                    "Commit signing enabled".to_string()
                });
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
                // `git ls-files -v` on a thread: a large repository lists for a while.
                let asked_in = self.repo_root.clone();
                self.read_then(
                    "locally ignored",
                    |root| ctrlgit_core::ops::list_locally_ignored_files(root).unwrap_or_default(),
                    move |app, files| {
                        app.offer_modal(
                            asked_in,
                            PromptModal::LocallyIgnoredFiles {
                                filter: String::new(),
                                files,
                            },
                        );
                    },
                );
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
            PaletteCommand::RefreshGitView => self.refresh_git_view(),
            PaletteCommand::AddSubmodule => {
                self.open_dialog(
                    self.repo_root.clone(),
                    PromptModal::AddSubmodule {
                        url: String::new(),
                        path: String::new(),
                        branch: String::new(),
                        existing: None,
                    },
                );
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
                        .map(|left| {
                            let done = "Updated all submodules (recursive)";
                            ctrlgit_core::ops::and_left(done, left.as_deref())
                        })
                        .map_err(|e| failed("Submodule update failed", e))
                });
            }
            PaletteCommand::OpenNestedRepository => {
                self.open_nested_pick(PickKind::OpenNestedRepository, "Open nested repository")
            }
            PaletteCommand::AddNestedAsSubmodule => self.open_nested_pick(
                PickKind::AddNestedAsSubmodule,
                "Add nested repository as submodule",
            ),
            PaletteCommand::EditSubmodule => {
                self.open_submodule_pick(PickKind::EditSubmodule, "Edit submodule", |_| true)
            }
            PaletteCommand::DiscardSubmoduleChanges => self.open_submodule_pick(
                PickKind::DiscardSubmodule,
                "Discard the changes of submodule",
                |s| s.initialized && (s.is_dirty() || s.is_moved()),
            ),
            PaletteCommand::SyncSubmoduleUrl => self.open_submodule_pick(
                PickKind::SyncSubmoduleUrl,
                "Sync the URL of submodule (git submodule sync)",
                |s| s.url_drift.is_some(),
            ),
            PaletteCommand::DeleteSubmodule => {
                self.open_submodule_pick(PickKind::DeleteSubmodule, "Delete submodule", |_| true)
            }
            PaletteCommand::OpenSubmodule => self.open_submodule_pick(
                PickKind::OpenSubmodule,
                "Open submodule (one not checked out is initialized first)",
                |_| true,
            ),
            PaletteCommand::DeinitSubmodule => {
                self.open_submodule_pick(PickKind::DeinitSubmodule, "Deinitialize submodule", |s| {
                    s.initialized
                })
            }
            PaletteCommand::RemoveWorktree => self.open_worktree_pick(),
            PaletteCommand::PruneWorktrees => self.open_prune_worktrees(),
            PaletteCommand::OpenCompare => {
                self.active_tab = AppTab::Compare;
                self.bisect_open = false;
            }
            PaletteCommand::FindLostCommits => self.find_lost_commits(),
            PaletteCommand::OpenReflog => {
                self.active_tab = AppTab::Reflog;
                self.bisect_open = false;
                self.leave_file_view();
                self.load_reflog_if_needed();
            }
            PaletteCommand::ApplyPatch => {
                self.open_apply_patch_prompt();
            }
            PaletteCommand::TakeFileFromBranch => {
                if let Some(path) = self.shown_file_path() {
                    self.take_file_from_branch(path);
                }
            }
            PaletteCommand::RestoreShownVersion => {
                if let Some((rev, path)) = self.shown_file_version() {
                    self.restore_file_version(rev, path, false);
                }
            }
            PaletteCommand::SaveShownVersionAs => {
                if let Some((rev, path)) = self.shown_file_version() {
                    self.save_file_version_as(rev, path);
                }
            }
            PaletteCommand::ExportWorkingPatch => {
                self.open_export_working_patch_prompt(false);
            }
            PaletteCommand::ExportArchive => {
                // The commit selected in the graph, as the title says; else the current branch.
                let selected = self.selected_commits_to_drop();
                let tree_ish = match selected.as_slice() {
                    [commit] => commit.clone(),
                    _ => self
                        .repo_state
                        .as_ref()
                        .and_then(|r| r.branch.clone())
                        .unwrap_or_else(|| "HEAD".to_string()),
                };
                self.open_export_archive_prompt(&tree_ish);
            }
            PaletteCommand::CheckoutPullRequest => {
                self.open_pull_requests_modal();
            }
            PaletteCommand::RefreshPullRequests => {
                self.load_pull_requests_async();
            }
            PaletteCommand::RefreshCiStatus => {
                self.refresh_ci_status();
            }
            PaletteCommand::ToggleCiStatus => {
                self.toggle_ci_status();
            }
            PaletteCommand::TogglePullRequests => {
                let on = !self.config.pull_requests_enabled;
                let closed = self.set_pull_requests_enabled(on);
                self.save_settings();
                self.set_status(match (on, closed) {
                    (true, _) => "Pull requests turned on".to_string(),
                    (false, Some(closed)) => {
                        format!("Pull requests turned off: no request is sent for them. {closed}")
                    }
                    (false, None) => {
                        "Pull requests turned off: no request is sent for them".to_string()
                    }
                });
            }
            PaletteCommand::TogglePullRequestsAutoLoad => {
                self.config.pull_requests_auto_load = !self.config.pull_requests_auto_load;
                self.save_settings();
                if self.config.pull_requests_auto_load {
                    self.auto_load_pull_requests();
                    self.set_status("Pull requests are read when a repository opens or refreshes");
                } else {
                    self.set_status("Pull requests are read only when you refresh their section");
                }
            }
            PaletteCommand::OpenFileInDiffTool => {
                if let Some((file, staged)) = self.shown_diff_for_diff_tool() {
                    self.inspector_file_in_diff_tool(file, staged);
                }
            }
            PaletteCommand::OpenComparisonInDiffTool => self.compare_in_diff_tool(None),
            PaletteCommand::EditFileShown => {
                if let Some(path) = self.working_file_shown() {
                    self.open_file_in_editor(path);
                }
            }
            PaletteCommand::OpenFileShownInEditor => {
                if let Some(path) = self.working_file_shown() {
                    self.open_file_in_external_editor(&path);
                }
            }
            PaletteCommand::OpenCommitInDiffTool => {
                if let Some(multi) = self.multi_commit_detail.as_ref() {
                    let range = ctrlgit_core::difftool::DiffToolRange::Between {
                        from: Some(multi.base.clone()),
                        to: multi.target.clone(),
                    };
                    self.open_in_diff_tool(range, Vec::new(), true, "the commits selected".into());
                } else if let Some(detail) = self.commit_detail.as_ref() {
                    let (hash, parents) = (detail.hash.clone(), detail.parents.clone());
                    self.commit_in_diff_tool(hash, parents);
                }
            }
            PaletteCommand::OpenConflictInMergeTool => {
                if let Some(path) = self.conflict_for_merge_tool() {
                    self.launch_merge_tool(path);
                }
            }
            // The merge tool's buttons, for the file open in it.
            PaletteCommand::UseCurrentVersionOfConflict
            | PaletteCommand::UseIncomingVersionOfConflict
            | PaletteCommand::KeepBaseVersionOfConflict => {
                let side = match cmd {
                    PaletteCommand::UseCurrentVersionOfConflict => Some(Side::Current),
                    PaletteCommand::UseIncomingVersionOfConflict => Some(Side::Incoming),
                    _ => None,
                };
                // As the buttons: on a file a side deleted, *Delete the file* or *Keep modified
                // version*, with their words.
                let editor = self.inspector_state.conflict_editor.as_ref();
                let kept = KeptVersion::chosen(editor, side);
                if let Some(path) = editor.map(|editor| editor.path.clone()) {
                    self.keep_conflict_version(path, kept);
                }
            }
            // The question of the conflicts panel's *Restart Conflicts*, for every conflict.
            // The question of the merge tool's *Reset Output*.
            PaletteCommand::ResetMergeToolOutput => self.request_reset_merge_output(),
            PaletteCommand::RestartConflicts => self.ask_restart_conflicts(None),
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
                self.set_status("Showing all hidden branches, tags and stashes in the graph again");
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
                self.open_settings_page(crate::settings::SettingsCategory::GitLfs)
            }
            PaletteCommand::RerereRun => {
                self.run_git_action_async("Applying rerere recorded resolutions", |root| {
                    ctrlgit_core::ops::rerere_run(&root)
                        .map(|_| ())
                        .map_err(|e| format!("Rerere failed: {e}"))
                });
            }
            PaletteCommand::ChooseSparseFolders => self.open_sparse_checkout(),
            PaletteCommand::DisableSparseCheckout => self.disable_sparse_checkout(),
            PaletteCommand::FetchFullHistory => self.fetch_full_history(),
            PaletteCommand::WriteCommitGraph => {
                self.run_speedup(ctrlgit_core::ops::SpeedupAction::WriteCommitGraph)
            }
            PaletteCommand::StartMaintenance => {
                self.run_speedup(ctrlgit_core::ops::SpeedupAction::StartMaintenance)
            }
            PaletteCommand::OpenLargeRepoSettings => self.open_large_repo_settings(),
            PaletteCommand::ToggleFirstParent => {
                self.set_first_parent_history(!self.first_parent_history());
            }
            PaletteCommand::ShowGraphFromCommit => self.show_graph_from_the_selected(),
            PaletteCommand::ShowWholeGraph => self.show_whole_graph(),
            PaletteCommand::ShowLineHistory => self.show_selected_lines_history(),
            PaletteCommand::CheckForUpdates => self.check_for_updates(),
            PaletteCommand::PerformanceReport => self.start_perf_report(),
            PaletteCommand::RangeDiffPrevious => {
                if let Some(branch) = self.repo_state.as_ref().and_then(|r| r.branch.clone()) {
                    self.open_range_diff_of_previous_version(&branch);
                }
            }
            PaletteCommand::RangeDiffUpstream => {
                // As the branch's menu: the remote branch, the old version after a force push.
                let target = self.repo_state.as_ref().and_then(|repo| {
                    let name = repo.branch.clone()?;
                    let upstream = repo
                        .branches
                        .iter()
                        .find(|b| b.name == name)?
                        .upstream
                        .as_ref()
                        .filter(|u| !u.gone)?;
                    // In full when a local branch has its name, as the branch menu's.
                    let old = crate::branch_menu::branch_revision(repo, &upstream.name, true);
                    Some((old, name))
                });
                if let Some((old, new)) = target {
                    let base = self.range_diff_base(&new);
                    self.open_range_diff(old, new, base);
                }
            }
            PaletteCommand::SearchCode => {
                if let Some(commit) = self.code_search_target() {
                    self.open_code_search(commit);
                }
            }
            PaletteCommand::RerereToggle => {
                self.queue_local_job("Toggling rerere", None, |root| {
                    let next = !ctrlgit_core::ops::get_rerere_info(root).enabled;
                    ctrlgit_core::ops::rerere_set_enabled(root, next)
                        .map(|_| {
                            format!("Git rerere {}", if next { "enabled" } else { "disabled" })
                        })
                        .map_err(|e| format!("Failed to toggle rerere: {e}"))
                });
            }
            PaletteCommand::AiGenerateCommitMessage => {
                self.trigger_ai_commit_generation();
            }
            PaletteCommand::NewTab => self.open_new_tab(),
            // What Ctrl+W does, whose key the row shows: the file first, then the tab.
            PaletteCommand::CloseRepoTab => {
                let mut close = None;
                self.close_view_or_tab(&mut close);
                if let Some(pos) = close {
                    self.close_repo_tab(pos);
                }
            }
            PaletteCommand::NextRepoTab => {
                self.next_repo_tab();
            }
            PaletteCommand::PrevRepoTab => {
                self.prev_repo_tab();
            }
            PaletteCommand::SwitchRepoTab => {
                // Every tab but the one shown, in the bar's order, named as its tab is: the
                // palette's search finds one among many, the bar's menu only those left out.
                let items = self
                    .repo_tab_faces()
                    .into_iter()
                    .filter(|face| !face.active)
                    .map(|face| PickItem {
                        label: face.label.into_owned(),
                        detail: face.path.to_owned(),
                        value: face.path.to_owned(),
                    })
                    .collect();
                self.command_palette.open_pick(
                    PickKind::SwitchRepoTab,
                    "Switch to a repository tab",
                    items,
                );
            }
        }
    }
}

/// *Fast-forward* of the branch checked out to `target` (`git merge --ff-only`), from a branch's
/// menu, the sidebar or the graph: asked about first when `merge.autoStash` would delete
/// something (the release review of 2026-12-07, I2).
pub(super) fn fast_forward_run(target: String) -> GitAutostashRun {
    GitAutostashRun::when(
        Autostashes::Merge {
            target: target.clone(),
            into: None,
            fast_forward_only: true,
        },
        format!("Fast-forwarding to '{target}'"),
        "fast-forward",
        "Nothing was fast-forwarded",
        false,
        move |root| {
            fast_forward(root, &target)
                .map(|_| format!("Fast-forwarded to '{target}'"))
                .map_err(|e| format!("Fast-forward failed: {e}"))
        },
    )
}

/// The checkout of pull request `number` (`request` names it: "PR #12", "MR !3"), from the
/// sidebar or the pull requests' dialog. When its branch is the one checked out, it is brought
/// up to date with `git merge --ff-only` (by the provider's CLI too), and an existing branch
/// tracking the remote one is fast-forwarded after its checkout: with `merge.autoStash` on,
/// asked about first when git's autostash would delete something (the release review of
/// 2026-12-07, I2). Which of those happens is known only after the fetch: the question comes
/// when either branch's merge would autostash (`merge.autoStash`, or its `mergeOptions`).
pub(super) fn pull_request_checkout_run(
    provider: ctrlgit_core::ForgeProvider,
    number: u64,
    head: String,
    head_repo: String,
    request: String,
) -> GitAutostashRun {
    GitAutostashRun::when(
        Autostashes::PullRequest { head: head.clone() },
        format!("Checking out {request}"),
        "checkout",
        "Nothing was checked out",
        false,
        move |root| {
            ctrlgit_core::checkout_pull_request(
                root,
                provider,
                number,
                Some(&head),
                Some(&head_repo),
            )
            .map(|msg| format!("Checked out {request}: {msg}"))
            .map_err(|e| failed(&format!("Failed to checkout {request}"), e))
        },
    )
}

/// Refuses, before anything runs, the rebase of `branch` (not checked out) when a path it adds
/// to what is checked out has an untracked file in the way that is not ignored: the checkout
/// CtrlGit ran first refused it so ("would be overwritten by checkout"), while `git rebase
/// <onto> <branch>` replays the commit that adds it and stops there with HEAD detached, where
/// neither `--abort` (it can't go back to the branch) nor `--skip` (the same stop again) gets
/// out (the counter-review of 0.32's I9, with git 2.39 to 2.56). `git read-tree -n -m -u` would
/// say it too, but stops first at a tracked change, which `rebase.autoStash` moves aside.
///
/// In the way of a path the branch adds: what is at it, or a file or a link at a folder above
/// it, when `git ls-files --others --exclude-standard` lists it or a file under it (a tracked
/// file the branch replaces, an empty folder or ignored files, git replaces). Run for every
/// rebase of another branch, whatever the window last read (untracked files may be hidden by
/// `status.showUntrackedFiles=no`, or made since): one `git diff --no-renames --diff-filter=A`
/// of the two trees, a look at each path it adds and the folders above it, and `git ls-files`
/// only for what is found. A file added by a commit of `branch` and gone by its tip is not
/// seen, as the checkout did not see it.
fn refuse_untracked_in_the_way(root: &str, branch: &str) -> Result<(), String> {
    let added = ctrlgit_core::git_exec(
        root,
        &[
            "diff",
            "--no-renames",
            "--diff-filter=A",
            "--name-only",
            "-z",
            "HEAD",
            &format!("refs/heads/{branch}"),
            "--",
        ],
    )
    .map_err(|error| format!("Rebase failed: {error}"))?;
    let mut found: std::collections::BTreeSet<String> = Default::default();
    for path in added.split('\0').filter(|path| !path.is_empty()) {
        let mut above = String::new();
        for (n, part) in path.split('/').enumerate() {
            if n > 0 {
                above.push('/');
            }
            above.push_str(part);
            let Ok(meta) = std::fs::symlink_metadata(std::path::Path::new(root).join(&above))
            else {
                break;
            };
            if !meta.is_dir() || above.len() == path.len() {
                found.insert(above.clone());
                break;
            }
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    let mut args = vec![
        "--literal-pathspecs",
        "ls-files",
        "-z",
        "--others",
        "--exclude-standard",
        "--",
    ];
    args.extend(found.iter().map(String::as_str));
    let untracked =
        ctrlgit_core::git_exec(root, &args).map_err(|error| format!("Rebase failed: {error}"))?;
    let untracked: Vec<&str> = untracked.split('\0').filter(|p| !p.is_empty()).collect();
    let in_the_way: Vec<String> = found
        .iter()
        .filter(|path| {
            untracked.iter().any(|file| {
                file == path
                    || file
                        .strip_prefix(path.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            })
        })
        .map(|path| format!("'{path}'"))
        .collect();
    let (said, them) = match in_the_way.as_slice() {
        [] => return Ok(()),
        [one] => (format!("the untracked file {one} would be"), "it"),
        [first, second] => (
            format!("the untracked files {first} and {second} would be"),
            "them",
        ),
        [first, second, third] => (
            format!("the untracked files {first}, {second} and {third} would be"),
            "them",
        ),
        [first, second, rest @ ..] => (
            format!(
                "the untracked files {first}, {second} and {} more would be",
                rest.len()
            ),
            "them",
        ),
    };
    Err(format!(
        "Rebase failed: {said} overwritten by '{branch}'. Nothing was rebased: move or remove {them} first."
    ))
}

/// Checks out `name` before `what` ("merge", "rebase") there. A checkout whose `post-checkout`
/// hook alone failed is done (git switched first): what follows it still runs. One done in part
/// otherwise (files left behind) stops there, said as it is with `what` not started: it would
/// carry what was left as changes. Returns what it left on no branch, to say with what follows.
pub(super) fn check_out_first(
    root: &str,
    name: &str,
    what: &str,
) -> Result<Option<String>, String> {
    let (done, left) = ctrlgit_core::ops::with_what_head_leaves(root, || checkout(root, name));
    match done {
        Ok(_) => Ok(left),
        Err(error) => {
            let error = error.to_string();
            if ctrlgit_core::ops::only_post_checkout_hook_failed(&error) {
                Ok(left)
            } else if ctrlgit_core::ops::is_partly_done(&error) {
                // Switched: never "Could not check out", which the note above the graph would
                // then contradict.
                Err(ctrlgit_core::ops::add_to_checkout_message(
                    &error,
                    &format!("The {what} was not started."),
                ))
            } else {
                Err(format!("Could not check out '{name}': {error}"))
            }
        }
    }
}

/// The names in `folder`, a submodule's not checked out, said in a sentence (`a.txt`, `b/`, three
/// at most and how many more), or `None` when it is empty or not there: git clones a submodule
/// only into an empty folder. One `read_dir`, on a click.
impl CtrlGitApp {
    /// Says in the status bar, before anything runs, that the submodule at `path` (from the top)
    /// is not checked out and its folder holds files of the user's: without its clone git refuses
    /// to clone into it, after the click (screen tests of 2026-12-01), and with its clone still in
    /// the Git directory (deinitialized) git checks it out there with `checkout -f`, writing the
    /// recorded commit's files over those of the same name (code review 2026-12-01b, C2). `true`
    /// when it said so. One look at the folder, on the click.
    fn said_files_in_submodule_folder(
        &mut self,
        root: &str,
        path: &str,
        nothing_done: &str,
    ) -> bool {
        let folder = std::path::Path::new(root).join(path);
        if folder.join(".git").exists() {
            return false;
        }
        let Some(names) = files_in_folder(&folder) else {
            return false;
        };
        self.set_status(format!(
            "{nothing_done}: submodule '{path}' is not checked out, and its folder holds files \
             of yours ({names}), which git would write over where the submodule has a file of \
             the same name. Move them elsewhere first (Delete This Submodule… names them too)"
        ));
        true
    }
}

fn files_in_folder(folder: &std::path::Path) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                format!("{name}/")
            } else {
                name
            }
        })
        .collect();
    if names.is_empty() {
        return None;
    }
    names.sort();
    let more = names.len().saturating_sub(3);
    names.truncate(3);
    let mut said = names.join(", ");
    if more > 0 {
        said.push_str(&format!(" and {more} more"));
    }
    Some(said)
}

/// What a branch's menu, a sidebar entry or a dialog's answer runs in the repository at `root`
/// (the dialog's, `app/dialog_runs.rs`; the one shown for a menu).
impl CtrlGitApp {
    /// *Merge into Current*: `git merge` of `name` into the branch checked out, asked about
    /// first when `merge.autoStash` would delete something (the release review of 2026-12-07,
    /// I2). Into the branch on screen at the click, which the entry names, or nowhere.
    pub(super) fn merge_into_current(&mut self, root: &str, name: String) {
        let run = GitAutostashRun::when(
            Autostashes::Merge {
                target: name.clone(),
                into: None,
                fast_forward_only: false,
            },
            format!("Merging '{name}'"),
            "merge",
            "Nothing was merged",
            false,
            move |root| {
                merge(root, &name)
                    .map(|_| format!("Merged '{name}'"))
                    .map_err(|e| format!("Merge failed: {e}"))
            },
        )
        .only_on(self.branch_shown(), "merged", "merge");
        self.queue_asking_git_autostash(root, run);
    }

    /// *Rebase Current onto*: `git rebase` of the branch checked out onto `name`, again without
    /// hooks when `pre-rebase` refuses it.
    pub(super) fn rebase_current_onto(&mut self, root: &str, name: String) {
        // Asked about first when `rebase.autoStash` would delete something (the release review
        // of 2026-12-07, I2).
        let run = GitAutostashRun::when(
            Autostashes::Setting(AutostashSetting::Rebase),
            format!("Rebasing onto '{name}'"),
            "rebase",
            "Nothing was rebased",
            true,
            move |root| {
                rebase(root, &name, None)
                    .map(|moved| {
                        format!(
                            "Rebased onto '{name}'.{} The remote branch may need a force push.",
                            super::branch_tools::stacked_note(&moved)
                        )
                    })
                    .map_err(super::branch_tools::rebase_failed)
            },
        );
        self.queue_asking_git_autostash(root, run);
    }

    /// `git submodule update` of the submodule at `path`, `--recursive` with `recursive`.
    pub(super) fn update_submodule(&mut self, root: &str, path: String, recursive: bool) {
        if self.said_files_in_submodule_folder(root, &path, "Not initialized") {
            return;
        }
        self.queue_local_job_in(
            root,
            &format!("Updating submodule '{path}'"),
            None,
            move |root| {
                update_submodules(root, Some(std::slice::from_ref(&path)), recursive)
                    .map(|left| {
                        let done = format!("Submodule '{path}' is at its recorded commit");
                        ctrlgit_core::ops::and_left(&done, left.as_deref())
                    })
                    .map_err(|e| failed(&format!("Update of submodule '{path}' failed"), e))
            },
        );
    }

    /// `git submodule sync` of the submodule at `path`.
    pub(super) fn sync_submodule(&mut self, root: &str, path: String) {
        self.queue_local_job_in(
            root,
            &format!("Syncing submodule '{path}'"),
            None,
            move |root| {
                ctrlgit_core::ops::sync_submodules(root, Some(std::slice::from_ref(&path)), false)
                    .map(|_| format!("Submodule '{path}' now uses the URL .gitmodules gives"))
                    .map_err(|e| format!("Failed to sync submodule: {e}"))
            },
        );
    }

    /// `git submodule update --remote` of the submodule at `path`.
    pub(super) fn update_submodule_from_remote(&mut self, root: &str, path: String) {
        if self.said_files_in_submodule_folder(root, &path, "Not updated") {
            return;
        }
        let recursive = self.config.submodules_recurse;
        self.queue_local_job_in(
            root,
            &format!("Updating submodule '{path}' from its remote branch"),
            None,
            move |root| {
                ctrlgit_core::ops::update_submodule_from_remote(root, &path, recursive)
                    .map(|left| {
                        let done = format!("Submodule '{path}' is at the tip of its remote branch: commit it here to record it");
                        ctrlgit_core::ops::and_left(&done, left.as_deref())
                    })
                    .map_err(|e| failed("Submodule update from its remote failed", e))
            },
        );
    }

    /// Opens the submodule at `full_path`: the path to open now when it is checked out; else
    /// it is cloned in the background (it may take a while, and may ask for credentials), and
    /// opened once cloned.
    pub(super) fn open_submodule(&mut self, root: &str, full_path: String) -> Option<String> {
        if std::path::Path::new(&full_path).join(".git").exists() {
            return Some(full_path);
        }
        let rel_str = std::path::Path::new(&full_path)
            .strip_prefix(root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| full_path.clone());
        // Files of the user's in its folder: said before, and nothing runs (the update refuses
        // them too, `ops::update_submodules`).
        if self.said_files_in_submodule_folder(root, &rel_str, "Not opened") {
            return None;
        }
        let follow_up = Some(JobFollowUp::OpenRepository {
            path: full_path.clone(),
        });
        self.queue_local_job_in(
            root,
            &format!("Initializing submodule '{rel_str}'"),
            follow_up,
            move |root| {
                update_submodules(root, Some(std::slice::from_ref(&rel_str)), true)
                    .map(|_| format!("Initialized submodule '{rel_str}'"))
                    .map_err(|e| failed(&format!("Could not initialize submodule '{rel_str}'"), e))
            },
        );
        None
    }
}

#[cfg(test)]
mod check_out_first_tests {
    use super::check_out_first;
    use std::path::Path;
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("run git");
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// The checkout before a merge or a rebase dropped on a branch: a `post-checkout` hook that
    /// alone failed lets what follows run (`Ok`, git switched); a checkout that left something
    /// else undone, or that git refused, stops it.
    #[test]
    fn a_checkout_whose_post_checkout_hook_alone_failed_lets_what_follows_run() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let area = std::env::temp_dir().join(format!(
            "ctrlgit_check_out_first_{}_{nanos}",
            std::process::id()
        ));
        let repo = area.join("repo");
        std::fs::create_dir_all(&repo).expect("create the repository folder");
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "T"]);
        git(&repo, &["config", "user.email", "t@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        std::fs::write(repo.join("a.txt"), "a\n").expect("write a.txt");
        git(&repo, &["add", "a.txt"]);
        git(&repo, &["commit", "-qm", "base"]);
        git(&repo, &["branch", "other"]);
        let hook = repo.join(".git/hooks/post-checkout");
        std::fs::write(&hook, "#!/bin/sh\necho 'npm install failed' >&2\nexit 1\n")
            .expect("write the hook");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755))
                .expect("make the hook executable");
        }
        let root = repo.to_str().expect("UTF-8 path");
        assert_eq!(check_out_first(root, "other", "merge"), Ok(None));
        assert_eq!(git(&repo, &["branch", "--show-current"]), "other");
        let refused = check_out_first(root, "nope", "merge").expect_err("no such branch");
        assert!(
            refused.starts_with("Could not check out 'nope'"),
            "{refused}"
        );

        // 'main' behind 'origin/main', which it tracks: the hook's failure skips the
        // fast-forward, so the merge would start from the old commit. Not started, said so.
        // The fixture's own checkouts run no hook.
        let no_hooks = area.join("no-hooks");
        std::fs::create_dir_all(&no_hooks).expect("create the empty hooks folder");
        let no_hooks = format!("core.hooksPath={}", no_hooks.display());
        std::fs::write(repo.join("b.txt"), "b\n").expect("write b.txt");
        git(&repo, &["-c", &no_hooks, "checkout", "-q", "main"]);
        git(&repo, &["add", "b.txt"]);
        git(&repo, &["commit", "-qm", "theirs"]);
        git(&repo, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
        git(&repo, &["config", "remote.origin.url", "."]);
        git(
            &repo,
            &[
                "config",
                "remote.origin.fetch",
                "+refs/heads/*:refs/remotes/origin/*",
            ],
        );
        git(&repo, &["config", "branch.main.remote", "origin"]);
        git(&repo, &["config", "branch.main.merge", "refs/heads/main"]);
        git(&repo, &["-c", &no_hooks, "checkout", "-q", "other"]);
        let stopped =
            check_out_first(root, "origin/main", "merge").expect_err("not brought up to date");
        assert!(
            stopped.contains("was not brought up to date with 'origin/main'")
                && stopped.contains("The merge was not started."),
            "{stopped}"
        );
        assert!(
            !stopped.starts_with("Could not check out"),
            "switched: {stopped}"
        );
        assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
        let _ = std::fs::remove_dir_all(&area);
    }
}
