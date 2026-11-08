//! The dialogs that ask before Git runs: what each one shows (`PromptModal`), the confirmation of
//! actions that can lose work (`DestructiveAction`), and what a dialog hands back to run once it
//! closes (`DialogRun`), so git never runs on the UI thread.

use super::*;

/// Irreversible actions that must be confirmed before they run.
#[derive(Debug, Clone)]
pub enum DestructiveAction {
    DiscardFiles(Vec<String>),
    DiscardAll,
    DiscardSelectedPatch {
        file: FileChange,
        patch: String,
    },
    DiscardHunkPatch {
        file: FileChange,
        patch: String,
    },
    HardReset {
        hash: String,
    },
    DropStash {
        stash_ref: String,
    },
    /// Several stashes picked together in the sidebar.
    DropStashes {
        stash_refs: Vec<String>,
    },
    ClearStashes,
    /// Local branches picked together; `git branch -d` keeps the ones not merged.
    DeleteBranches {
        names: Vec<String>,
    },
    DeleteTags {
        names: Vec<String>,
    },
    /// Branches deleted on their remote (`origin/topic`), for everyone who fetches it.
    DeleteRemoteBranches {
        names: Vec<String>,
    },
    /// Someone else's Git LFS lock taken away (`git lfs unlock --force`).
    ForceUnlockLfs {
        path: String,
        owner: String,
    },
    /// A linked worktree removed with what is not committed in it (`git worktree remove --force`).
    ForceRemoveWorktree {
        path: String,
    },
}

#[derive(Debug, Clone)]
pub enum PromptModal {
    DestructiveConfirm {
        action: DestructiveAction,
    },
    CreateBranch {
        at: String,
        name: String,
    },
    CreateTag {
        at: String,
        name: String,
        message: String,
        sign: bool,
    },
    TagDetail(ctrlgit_core::types::TagDetail),
    LocallyIgnoredFiles {
        filter: String,
        files: Vec<ctrlgit_core::types::LocalIgnoredFile>,
    },
    ExportPatch {
        rev: String,
        description: String,
        output_path: String,
    },
    ApplyPatch {
        patch_path: String,
        as_commit: bool,
        three_way: bool,
        index: bool,
        check_result: Option<Result<(), String>>,
    },
    CommitDropAction {
        source_hash: String,
        source_summary: String,
        target_hash: String,
        target_summary: String,
    },
    CreateSquashCommit {
        target: String,
        message: String,
    },
    LfsLocks {
        locks: Vec<ctrlgit_core::ops::LfsLock>,
    },
    ExportArchive {
        tree_ish: String,
        output_path: String,
        prefix: String,
        format_is_tar_gz: bool,
    },
    PullRequests {
        filter: String,
        state_filter: String,
        prs: Vec<ctrlgit_core::PullRequestItem>,
        provider: ctrlgit_core::ForgeProvider,
    },
    AddSubmodule {
        url: String,
        path: String,
        branch: String,
    },
    DeinitSubmoduleConfirm {
        path: String,
        force: bool,
    },
    AddRemote {
        name: String,
        url: String,
    },
    EditRemoteUrl {
        name: String,
        url: String,
        push_url: String,
        separate_push: bool,
    },
    RenameRemote {
        old: String,
        new: String,
    },
    RemoveRemoteConfirm {
        name: String,
    },
    RenameBranch {
        old: String,
        new: String,
    },
    RewordCommit {
        hash: String,
        message: String,
        /// HEAD, or an older commit and what rewriting it involves.
        impact: RewordScope,
    },
    AddWorktree(Box<AddWorktreeForm>),
    LockWorktree {
        path: String,
        reason: String,
    },
    ForcePushConfirm {
        branch: String,
        reason: String,
    },
    /// A push the remote refused because it has commits the branch doesn't: offers Pull first,
    /// force push only as a second, explicit choice. `pull` is the configured pull mode and
    /// options.
    PushRejected {
        branch: String,
        pull: (PullMode, PullOptions),
    },
    /// The current branch pushed to a remote branch the user names (`git push <remote>
    /// <branch>:<target>`). `upstream` is the upstream's branch when git refused a plain push
    /// because its name differs from the branch's (`push.default=simple`).
    PushTo {
        branch: String,
        remotes: Vec<String>,
        remote: String,
        target: String,
        set_upstream: bool,
        upstream: Option<String>,
    },
    /// `git pull <remote> <branch>` with the configured pull mode, instead of the upstream.
    /// `branches` are the remote-tracking branches, as `remote/name`.
    PullFrom {
        remotes: Vec<String>,
        branches: Vec<String>,
        remote: String,
        branch: String,
        pull: (PullMode, PullOptions),
    },
    AbortOperationConfirm {
        operation: String,
    },
    /// The repository at `path` has settings or hooks of its own that run commands (`trust.rs`):
    /// it opens only if the user trusts it, under `key`.
    TrustRepository {
        path: String,
        key: String,
        commands: Vec<ctrlgit_core::trust::RepoCommand>,
    },
    /// A lock file left by an interrupted Git command blocks the repository.
    RemoveStaleLock {
        path: String,
        minutes: u64,
    },
    /// Revert or cherry-pick of a selection with merge commits: which parent's side is kept
    /// (`-m <mainline>`). `parents` lists the first merge's parents, labelled, first parent
    /// first; `merges` is how many of `hashes` are merges.
    ReplayMerge {
        revert: bool,
        hashes: Vec<String>,
        merge: String,
        merges: usize,
        parents: Vec<String>,
        mainline: u32,
    },
    /// Files marked resolved that still have lines git writes as conflict markers: stage them
    /// as they are?
    MarkResolvedWithMarkers {
        paths: Vec<String>,
    },
    /// Send the open conflicts of a file to the AI? `send` is what goes, to whom.
    ResolveWithAi {
        send: Box<ctrlgit_core::ai::AiConflictSend>,
        /// Its lines, for the view of what goes, and whether that view is open.
        text: Vec<String>,
        show_text: bool,
    },
    /// Save a file with answers of low confidence nobody reviewed?
    SaveLowConfidence {
        path: String,
        answers: usize,
        /// What the format of the file says against it.
        doubt: Option<String>,
    },
    /// Put the conflict markers back (`None`: every conflict of the commit), dropping what was
    /// written to resolve them?
    RestartConflictsConfirm {
        paths: Option<Vec<String>>,
    },
    SkipCommitConfirm {
        operation: String,
        /// The commit being skipped (short hash), when known.
        commit: Option<String>,
    },
    StashSave {
        message: String,
        staged_only: bool,
        include_untracked: bool,
        paths: Option<Vec<String>>,
    },
    BranchFromStash {
        stash_ref: String,
        branch_name: String,
    },
    DeleteBranchConfirm {
        name: String,
        unmerged: bool,
    },
    DeleteRemoteBranchConfirm {
        name: String,
    },
    DeleteRemoteTagConfirm {
        tag: String,
        /// The remote it is deleted from: [`tag_remote`].
        remote: String,
    },
    DeleteAllBranchesConfirm {
        commit_hash: String,
        branches: Vec<String>,
        force: bool,
    },
    DeleteAllTagsConfirm {
        commit_hash: String,
        tags: Vec<String>,
    },
    /// Leaving the repository, or quitting, would lose unsaved work or stop a running Git
    /// command midway.
    LeaveConfirm {
        target: LeaveTarget,
        /// What would be lost or interrupted, one sentence each.
        reasons: Vec<String>,
        /// A Git command is still running (quitting can wait for it).
        running: bool,
    },
    ConflictResolver {
        paths: Vec<String>,
        selected_path: Option<String>,
        versions: Option<ConflictVersions>,
        draft: String,
        error: Option<String>,
        confirm_abort: bool,
    },
}

/// What a dialog asks the app to run once it closes, so git never runs on the UI thread.
pub(super) enum DialogRun {
    /// A confirmed destructive action, queued like the others.
    Destructive(DestructiveAction),
    Job(QueuedJob),
    /// Create branch `name` at `at` and check it out, with the configured autostash.
    CreateBranch {
        name: String,
        at: String,
    },
    /// Leave the repository or quit, confirmed; `wait` quits once the running Git command ends.
    Leave {
        target: LeaveTarget,
        wait: bool,
    },
    /// Stage these conflicted files although conflict markers remain in them.
    MarkResolvedWithMarkers(Vec<String>),
    /// Put the conflict markers back in these files (`None`: all of the commit's).
    RestartConflicts(Option<Vec<String>>),
    /// Send what the user saw to the AI, about the file still open.
    ResolveWithAi(Box<ctrlgit_core::ai::AiConflictSend>),
    /// Save the open file with its answers of low confidence.
    SaveLowConfidence(String),
    /// Trust the repository at `path` (under `key`) and open it.
    TrustRepository {
        path: String,
        key: String,
    },
}

/// Where the user is going when work would be lost on the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeaveTarget {
    OpenRepository(String),
    CloseTab(usize),
    Quit,
}

impl DialogRun {
    fn job(job: Option<QueuedJob>) -> Option<Self> {
        job.map(Self::Job)
    }
}

fn reload_conflict_resolver(
    repo_root: &str,
    paths: &mut Vec<String>,
    selected_path: &mut Option<String>,
    versions: &mut Option<ConflictVersions>,
    draft: &mut String,
    error: &mut Option<String>,
) -> Result<(), String> {
    *paths = get_unresolved_conflict_paths(repo_root).map_err(|e| e.to_string())?;
    let next_path = selected_path
        .as_ref()
        .filter(|path| paths.contains(path))
        .cloned()
        .or_else(|| paths.first().cloned());
    *selected_path = next_path.clone();
    *versions = next_path
        .as_deref()
        .map(|path| get_conflict_versions(repo_root, path).map_err(|e| e.to_string()))
        .transpose()?;
    *draft = versions
        .as_ref()
        .and_then(|versions| versions.working.clone())
        .unwrap_or_default();
    *error = None;
    Ok(())
}

/// Explains what a destructive action will do, and names its confirm button.
pub(super) fn destructive_question(action: &DestructiveAction) -> (String, &'static str) {
    match action {
        DestructiveAction::DiscardFiles(paths) => {
            let listed: Vec<&str> = paths.iter().map(String::as_str).take(5).collect();
            let more = if paths.len() > listed.len() {
                format!("\n… and {} more", paths.len() - listed.len())
            } else {
                String::new()
            };
            (
                format!(
                    "Discard the unstaged changes in {} file(s)? Their staged changes are kept; untracked files among them will be deleted. This cannot be undone.\n\n{}{}",
                    paths.len(),
                    listed.join("\n"),
                    more
                ),
                "Discard changes",
            )
        }
        DestructiveAction::DiscardAll => (
            "Discard all uncommitted changes? Staged and unstaged edits will be reverted, and untracked files will be deleted. This cannot be undone.".to_string(),
            "Discard all changes",
        ),
        DestructiveAction::HardReset { hash } => (
            format!(
                "Hard reset the current branch to {}? Uncommitted changes will be discarded, and commits after it will be removed from the branch. This cannot be undone easily.",
                &hash[..7.min(hash.len())]
            ),
            "Hard reset",
        ),
        DestructiveAction::DiscardSelectedPatch { file, .. } => (
            format!(
                "Discard the selected lines in {}? These changes will be lost. This cannot be undone.",
                file.path
            ),
            "Discard selected lines",
        ),
        DestructiveAction::DiscardHunkPatch { file, .. } => (
            format!(
                "Discard this change block in {}? These changes will be lost. This cannot be undone.",
                file.path
            ),
            "Discard hunk",
        ),
        DestructiveAction::DropStash { stash_ref } => (
            format!("Drop {}? Its changes will be permanently removed from the stash list.", stash_ref),
            "Drop stash",
        ),
        DestructiveAction::ClearStashes => (
            "Remove every stash entry? All stashed changes will be permanently lost.".to_string(),
            "Clear stashes",
        ),
        DestructiveAction::DropStashes { stash_refs } => (
            format!(
                "Drop {} stashes ({})? Their changes will be permanently removed from the stash list.",
                stash_refs.len(),
                listed_names(stash_refs)
            ),
            "Drop stashes",
        ),
        DestructiveAction::DeleteBranches { names } => (
            format!(
                "Delete {} local branches ({})? Branches not merged yet are kept: delete those one by one with Force Delete.",
                names.len(),
                listed_names(names)
            ),
            "Delete branches",
        ),
        DestructiveAction::DeleteTags { names } => (
            if names.len() == 1 {
                format!(
                    "Delete tag '{}' from this repository? Undo can't bring it back; a copy already pushed stays on the remote.",
                    names[0]
                )
            } else {
                format!(
                    "Delete {} tags ({}) from this repository? Undo can't bring them back; copies already pushed stay on the remotes.",
                    names.len(),
                    listed_names(names)
                )
            },
            if names.len() == 1 { "Delete tag" } else { "Delete tags" },
        ),
        DestructiveAction::DeleteRemoteBranches { names } => (
            if names.len() == 1 {
                format!(
                    "Delete branch '{}' on its remote? Everyone who fetches will lose it; local branches are kept.",
                    names[0]
                )
            } else {
                format!(
                    "Delete {} branches on their remotes ({})? Everyone who fetches will lose them; local branches are kept.",
                    names.len(),
                    listed_names(names)
                )
            },
            if names.len() == 1 { "Delete remote branch" } else { "Delete remote branches" },
        ),
        DestructiveAction::ForceUnlockLfs { path, owner } => (
            if owner.is_empty() {
                format!("Force-unlock '{path}' on the Git LFS server? Whoever locked it can then lose their changes to it.")
            } else {
                format!("Take {owner}'s Git LFS lock on '{path}' away? Changes {owner} is making to it can then conflict with yours.")
            },
            "Force unlock",
        ),
        DestructiveAction::ForceRemoveWorktree { path } => (
            format!(
                "Remove the worktree at {path} with everything not committed in it? Its modified and untracked files are deleted with the folder. This cannot be undone."
            ),
            "Force remove worktree",
        ),
    }
}

/// The first few of `names`, for a question about all of them.
fn listed_names(names: &[String]) -> String {
    let shown: Vec<&str> = names.iter().map(String::as_str).take(4).collect();
    match names.len().saturating_sub(shown.len()) {
        0 => shown.join(", "),
        more => format!("{} and {} more", shown.join(", "), more),
    }
}

/// The `n` of `stash@{n}`, to drop several stashes from the last one (each drop renumbers the
/// stashes after it).
fn stash_index(stash_ref: &str) -> usize {
    stash_ref
        .strip_prefix("stash@{")
        .and_then(|rest| rest.strip_suffix('}'))
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// Runs a confirmed destructive action and returns the status message to show.
pub(super) fn run_destructive(action: &DestructiveAction, repo_root: &str) -> String {
    match action {
        DestructiveAction::DiscardFiles(paths) => match discard_unstaged_files(repo_root, paths) {
            Ok(()) => format!("Discarded {} file(s)", paths.len()),
            Err(e) => format!("Discard failed: {}", e),
        },
        DestructiveAction::DiscardAll => match discard_all(repo_root) {
            Ok(()) => "Discarded all working tree changes".to_string(),
            Err(e) => format!("Discard all failed: {}", e),
        },
        DestructiveAction::HardReset { hash } => match reset(repo_root, hash, "hard") {
            Ok(()) => format!("Reset (hard) to {}", &hash[..7.min(hash.len())]),
            Err(e) => format!("Reset failed: {}", e),
        },
        DestructiveAction::DiscardSelectedPatch { file, patch } => {
            match discard_selected_patch(repo_root, patch) {
                Ok(()) => format!("Discarded selected changes in {}", file.path),
                Err(e) => format!("Discard selected failed: {}", e),
            }
        }
        DestructiveAction::DiscardHunkPatch { file, patch } => {
            match discard_hunk(repo_root, patch) {
                Ok(()) => format!("Discarded hunk in {}", file.path),
                Err(e) => format!("Discard hunk failed: {}", e),
            }
        }
        DestructiveAction::DropStash { stash_ref } => match stash_drop(repo_root, stash_ref) {
            Ok(()) => format!("Dropped {}", stash_ref),
            Err(e) => format!("Drop stash failed: {}", e),
        },
        DestructiveAction::ClearStashes => match stash_clear(repo_root) {
            Ok(()) => "Cleared all stashes".to_string(),
            Err(e) => format!("Clear stashes failed: {}", e),
        },
        DestructiveAction::DropStashes { stash_refs } => {
            let mut refs = stash_refs.clone();
            refs.sort_by_key(|r| std::cmp::Reverse(stash_index(r)));
            run_each(&refs, "Dropped stashes:", |r| {
                stash_drop(repo_root, r).map_err(|e| e.to_string())
            })
        }
        DestructiveAction::DeleteBranches { names } => {
            run_each(names, "Deleted branches:", |name| {
                delete_branch(repo_root, name, false).map_err(|e| e.to_string())
            })
        }
        DestructiveAction::DeleteTags { names } if names.len() == 1 => {
            match delete_tag(repo_root, &names[0]) {
                Ok(()) => format!("Deleted tag '{}'", names[0]),
                Err(e) => format!("Failed to delete tag '{}': {e}", names[0]),
            }
        }
        DestructiveAction::DeleteTags { names } => run_each(names, "Deleted tags:", |name| {
            delete_tag(repo_root, name).map_err(|e| e.to_string())
        }),
        DestructiveAction::DeleteRemoteBranches { names } if names.len() == 1 => {
            match delete_remote_branch(repo_root, &names[0]) {
                Ok(()) => format!("Deleted remote branch '{}'", names[0]),
                Err(e) => format!("Failed to delete remote branch '{}': {e}", names[0]),
            }
        }
        DestructiveAction::DeleteRemoteBranches { names } => {
            run_each(names, "Deleted remote branches:", |name| {
                delete_remote_branch(repo_root, name).map_err(|e| e.to_string())
            })
        }
        DestructiveAction::ForceUnlockLfs { path, .. } => {
            match ctrlgit_core::ops::lfs_unlock(repo_root, path, true) {
                Ok(_) => format!("Unlocked '{path}' (forced)"),
                Err(e) => format!("Force unlock of '{path}' failed: {e}"),
            }
        }
        DestructiveAction::ForceRemoveWorktree { path } => {
            match worktree_remove(repo_root, path, true) {
                Ok(()) => format!("Removed worktree '{path}'"),
                Err(e) => format!("Error removing worktree: {e}"),
            }
        }
    }
}

pub(super) fn render_prompt_modal(
    ctx: &egui::Context,
    modal: &mut Option<PromptModal>,
    repo_root: &str,
    editor_command: &str,
    line_ending: LineEnding,
    active_operation: Option<&str>,
    folder_pick_tx: &crossbeam_channel::Sender<PathBuf>,
    patch_file_pick_tx: &crossbeam_channel::Sender<PathBuf>,
    run: &mut Option<DialogRun>,
) -> Option<String> {
    let mut status_update = None;
    let mut close = false;
    // A dialog that hands over to another one (Push Rejected → Confirm Force Push).
    let mut next_modal: Option<PromptModal> = None;

    // Text fields take focus once, when a modal opens, not on every frame.
    let focus_key = egui::Id::unique("prompt_modal_focused_title");
    if modal.is_none() {
        ctx.data_mut(|d| d.remove_temp::<&'static str>(focus_key));
    }

    if let Some(m) = modal.as_mut() {
        let title = match m {
            PromptModal::DestructiveConfirm { action } => match action {
                DestructiveAction::DiscardFiles(_) => "Discard Changes",
                DestructiveAction::DiscardAll => "Discard All Changes",
                DestructiveAction::DiscardSelectedPatch { .. } => "Discard Selected Lines",
                DestructiveAction::DiscardHunkPatch { .. } => "Discard Hunk",
                DestructiveAction::HardReset { .. } => "Hard Reset",
                DestructiveAction::DropStash { .. } => "Drop Stash",
                DestructiveAction::DropStashes { .. } => "Drop Stashes",
                DestructiveAction::ClearStashes => "Clear All Stashes",
                DestructiveAction::DeleteBranches { .. } => "Delete Branches",
                DestructiveAction::DeleteTags { names } if names.len() == 1 => "Delete Tag",
                DestructiveAction::DeleteTags { .. } => "Delete Tags",
                DestructiveAction::DeleteRemoteBranches { names } if names.len() == 1 => {
                    "Delete Remote Branch"
                }
                DestructiveAction::DeleteRemoteBranches { .. } => "Delete Remote Branches",
                DestructiveAction::ForceUnlockLfs { .. } => "Force Unlock LFS File",
                DestructiveAction::ForceRemoveWorktree { .. } => "Force Remove Worktree",
            },
            PromptModal::LocallyIgnoredFiles { .. } => "Locally Ignored Files (update-index)",
            PromptModal::CommitDropAction { .. } => "Combine Commits (Squash / Fixup)",
            PromptModal::CreateSquashCommit { .. } => "Create Squash Commit",
            PromptModal::LfsLocks { .. } => "Git LFS Locks",
            PromptModal::ExportPatch { .. } => "Export Patch",
            PromptModal::ApplyPatch { .. } => "Apply Patch from File",
            PromptModal::ExportArchive { .. } => "Export Archive",
            PromptModal::PullRequests { provider, .. } => match provider {
                ctrlgit_core::ForgeProvider::GitLab => "GitLab Merge Requests",
                ctrlgit_core::ForgeProvider::GitHub => "GitHub Pull Requests",
                ctrlgit_core::ForgeProvider::AzureDevOps => "Azure DevOps Pull Requests",
                ctrlgit_core::ForgeProvider::None => "Pull Requests",
            },
            PromptModal::AddSubmodule { .. } => "Add Submodule",
            PromptModal::DeinitSubmoduleConfirm { .. } => "Deinitialize Submodule",
            PromptModal::CreateBranch { .. } => "Create Branch",
            PromptModal::CreateTag { .. } => "Create Tag",
            PromptModal::TagDetail(_) => "Tag Details",
            PromptModal::AddRemote { .. } => "Add Remote",
            PromptModal::EditRemoteUrl { .. } => "Edit Remote URL",
            PromptModal::RenameRemote { .. } => "Rename Remote",
            PromptModal::RemoveRemoteConfirm { .. } => "Remove Remote",
            PromptModal::RenameBranch { .. } => "Rename Branch",
            PromptModal::RewordCommit { .. } => "Reword Commit",
            PromptModal::AddWorktree(_) => "Add Worktree",
            PromptModal::LockWorktree { .. } => "Lock Worktree",
            PromptModal::ForcePushConfirm { .. } => "Confirm Force Push",
            PromptModal::PushRejected { .. } => "Push Rejected",
            PromptModal::PushTo {
                upstream: Some(_), ..
            } => "Where to Push?",
            PromptModal::PushTo { .. } => "Push To",
            PromptModal::PullFrom { .. } => "Pull From",
            PromptModal::AbortOperationConfirm { operation } => match operation.as_str() {
                "rebase" => "Abort Rebase",
                "cherry-pick" => "Abort Cherry-pick",
                "revert" => "Abort Revert",
                "am" => "Abort Patch",
                _ => "Abort Merge",
            },
            PromptModal::SkipCommitConfirm { .. } => "Skip Commit",
            PromptModal::RestartConflictsConfirm { .. } => "Restart Conflicts",
            PromptModal::MarkResolvedWithMarkers { .. } => "Conflict Markers Remain",
            PromptModal::ResolveWithAi { .. } => "Resolve with AI",
            PromptModal::SaveLowConfidence { .. } => "Answers Not Reviewed",
            PromptModal::ReplayMerge { revert: true, .. } => "Revert Merge Commit",
            PromptModal::ReplayMerge { revert: false, .. } => "Cherry-Pick Merge Commit",
            PromptModal::RemoveStaleLock { .. } => "Remove Git Lock File",
            PromptModal::TrustRepository { .. } => "Trust This Repository?",
            PromptModal::StashSave { .. } => "Stash Changes",
            PromptModal::BranchFromStash { .. } => "Branch from Stash",
            PromptModal::DeleteBranchConfirm { unmerged, .. } => {
                if *unmerged {
                    "Confirm Force Delete Branch"
                } else {
                    "Delete Branch"
                }
            }
            PromptModal::DeleteRemoteBranchConfirm { .. } => "Confirm Delete Remote Branch",
            PromptModal::DeleteRemoteTagConfirm { .. } => "Confirm Delete Remote Tag",
            PromptModal::DeleteAllBranchesConfirm { .. } => "Delete All Branches on Commit",
            PromptModal::DeleteAllTagsConfirm { .. } => "Delete All Tags on Commit",
            PromptModal::ConflictResolver { .. } => "Resolve Conflicts",
            PromptModal::LeaveConfirm {
                target: LeaveTarget::Quit,
                ..
            } => "Quit CtrlGit?",
            PromptModal::LeaveConfirm {
                target: LeaveTarget::CloseTab(_),
                ..
            } => "Close Repository Tab?",
            PromptModal::LeaveConfirm { .. } => "Leave This Repository?",
        };
        let focus_now = ctx.data(|d| d.get_temp::<&'static str>(focus_key)) != Some(title);
        if focus_now {
            ctx.data_mut(|d| d.insert_temp(focus_key, title));
        }

        let is_resolver = matches!(m, PromptModal::ConflictResolver { .. });
        let is_locally_ignored = matches!(m, PromptModal::LocallyIgnoredFiles { .. });
        let is_pr_modal = matches!(m, PromptModal::PullRequests { .. });
        // The commands of an untrusted repository are long lines of code.
        let is_trust = matches!(m, PromptModal::TrustRepository { .. });
        let prompt_w = if is_pr_modal {
            640.0
        } else if is_locally_ignored || is_trust {
            560.0
        } else {
            440.0
        };
        egui::Window::new(title)
            .collapsible(false)
            .resizable(is_resolver || is_locally_ignored || is_pr_modal)
            .default_size(if is_resolver {
                vec2(1000.0, 760.0)
            } else if is_pr_modal {
                vec2(640.0, 440.0)
            } else if is_locally_ignored {
                vec2(580.0, 380.0)
            } else {
                vec2(prompt_w, 320.0)
            })
            .min_width(if is_resolver { 820.0 } else { prompt_w })
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            // Long branch or path names wrap instead of widening the dialog past its buttons.
            .max_width(if is_resolver || is_pr_modal { f32::INFINITY } else { prompt_w })
            .show(ctx, |ui| {
                if is_resolver {
                    ui.set_min_width(820.0);
                } else {
                    ui.set_width(prompt_w - 2.0 * ui.spacing().window_margin.leftf());
                }
                match m {
                    PromptModal::DestructiveConfirm { action } => {
                        let (question, confirm_label) = destructive_question(action);
                        ui.label(egui::RichText::new(question).color(text_dim()));
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let confirm = ui.add(
                                        solid_button(confirm_label, Tone::Danger),
                                    );
                                    if confirm.clicked() {
                                        // The app queues it behind any running staging.
                                        status_update = Some(String::new());
                                        *run = Some(DialogRun::Destructive(action.clone()));
                                        close = true;
                                    }
                                },
                            );
                        });
                    }
                    PromptModal::AbortOperationConfirm { operation } => {
                        let name = match operation.as_str() {
                            "am" => "patch",
                            _ => operation.as_str(),
                        };
                        let btn_label = match operation.as_str() {
                            "am" => "Abort patch".to_string(),
                            _ => format!("Abort {operation}"),
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "Abort the in-progress {name}? This will discard its conflict-resolution progress."
                            ))
                            .color(text_dim()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Keep operation").clicked() {
                                close = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let abort = ui.add(
                                        solid_button(btn_label, Tone::Danger),
                                    );
                                    if abort.clicked() {
                                        let operation = operation.clone();
                                        let op_name = name.to_string();
                                        *run = DialogRun::job(queue(format!("Aborting {op_name}"), None, move |root| {
                                            abort_operation(root, &operation)
                                                .map(|()| format!("{op_name} aborted"))
                                                .map_err(|error| format!("Could not abort {op_name}: {error}"))
                                        }));
                                        close = true;
                                    }
                                },
                            );
                        });
                    }
                    PromptModal::TrustRepository { path, key, commands } => {
                        let name = std::path::Path::new(path.as_str())
                            .file_name()
                            .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "The settings or hooks of '{name}' itself run these commands, and Git runs them while CtrlGit only reads the repository (when it opens, on every refresh):"
                                ))
                                .color(text_primary()),
                            )
                            .wrap(),
                        );
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                            for command in commands.iter() {
                                let text: String = command.command.chars().take(200).collect();
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!("{}   {text}", command.source))
                                            .font(font_code())
                                            .color(text_dim()),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(egui::RichText::new(path.as_str()).font(font_small()).color(text_muted())).wrap());
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new("Open it only if you know where it comes from: a repository downloaded as an archive or copied from someone else could run anything. Trusted repositories are listed in Settings > Git & Identity.")
                                    .font(font_small())
                                    .color(text_muted()),
                            )
                            .wrap(),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Don't Open").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                status_update = Some(format!("Not opened: {path}"));
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Trust and Open", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::TrustRepository {
                                        path: path.clone(),
                                        key: key.clone(),
                                    });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RemoveStaleLock { path, minutes } => {
                        ui.set_min_width(420.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "A Git lock file has been in this repository since {}: a Git command stopped midway left it behind (CtrlGit or a terminal closed while it ran), or a Git program outside CtrlGit is still working here. Until it is gone, every change to this repository fails.",
                                    if *minutes == 0 { "less than a minute ago".to_string() } else { format!("{minutes} min ago") }
                                ))
                                .color(text_primary()),
                            )
                            .wrap(),
                        );
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(egui::RichText::new(path.as_str()).font(font_code()).color(text_dim())).wrap());
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Remove it only if no other Git program is working on this repository right now.")
                                .font(font_small())
                                .color(text_muted()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Keep it").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Remove lock file", Tone::Warning)).clicked() {
                                    status_update = Some(match remove_stale_lock_file(repo_root) {
                                        Ok(path) => format!("Removed {path}; try again"),
                                        Err(error) => format!("Could not remove the lock file: {error}"),
                                    });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::ReplayMerge { revert, hashes, merge, merges, parents, mainline } => {
                        let (verb, done) = if *revert { ("Revert", "Reverted") } else { ("Cherry-pick", "Cherry-picked") };
                        let short = &merge[..7.min(merge.len())];
                        let what = if *merges == 1 {
                            format!("Commit {short} is a merge.")
                        } else {
                            format!("{merges} of the selected commits are merges; the parent number chosen applies to each.")
                        };
                        ui.label(egui::RichText::new(what).color(text_primary()));
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(if *revert {
                                "Keep the side of the parent below and undo what the merge brought from the others (git revert -m)."
                            } else {
                                "Apply what the merge brought to the parent below (git cherry-pick -m)."
                            })
                            .color(text_dim()),
                        );
                        ui.add_space(8.0);
                        for (index, parent) in parents.iter().enumerate() {
                            let number = index as u32 + 1;
                            let hint = match number {
                                1 => " — the branch it was merged into",
                                2 => " — the branch that was merged",
                                _ => "",
                            };
                            ui.radio_value(mainline, number, format!("Parent {number}: {parent}{hint}"));
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button(format!("{verb} (parent {mainline})"), Tone::Accent)).clicked() {
                                    let (revert, hashes, mainline) = (*revert, hashes.clone(), *mainline);
                                    let count = hashes.len();
                                    *run = DialogRun::job(queue(format!("{verb} {count} commit(s)"), None, move |root| {
                                        let result = if revert {
                                            revert_with_mainline(root, &hashes, Some(mainline))
                                        } else {
                                            cherry_pick_with_mainline(root, &hashes, Some(mainline))
                                        };
                                        result
                                            .map(|()| format!("{done} {count} commit(s), keeping parent {mainline}"))
                                            .map_err(|error| format!("{verb} failed: {error}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::MarkResolvedWithMarkers { paths } => {
                        ui.label(
                            egui::RichText::new(match paths.as_slice() {
                                [path] => format!("'{path}' still has lines that look like conflict markers (<<<<<<< or >>>>>>>)."),
                                _ => format!("{} files still have lines that look like conflict markers (<<<<<<< or >>>>>>>).", paths.len()),
                            })
                            .color(text_primary()),
                        );
                        if paths.len() > 1 {
                            for path in paths.iter().take(8) {
                                ui.label(egui::RichText::new(format!("• {path}")).font(font_small()).color(text_dim()));
                            }
                        }
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("Stage them as they are only if those lines belong to the file; otherwise resolve them first.")
                                .color(text_dim()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Keep resolving").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Mark resolved anyway", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::MarkResolvedWithMarkers(paths.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::ResolveWithAi { send, text, show_text } => {
                        ui.label(
                            egui::RichText::new(format!("Send {} conflict(s) of '{}' to {}?", send.asked.len(), send.path, send.who))
                                .color(text_primary()),
                        );
                        ui.add_space(4.0);
                        let requests = match send.batches.len() {
                            1 => String::new(),
                            count => format!(" in {count} requests"),
                        };
                        let size = format!("{} lines and a few around them, {:.1} KB in all{requests},", send.lines, send.bytes() as f32 / 1000.0);
                        ui.label(
                            egui::RichText::new(if send.local {
                                format!("{size} go to the model on this computer.")
                            } else {
                                format!("{size} will leave this computer. Do this only if this file may be sent there.")
                            })
                            .color(if send.local { text_dim() } else { warning() }),
                        );
                        if let Some(caution) = send.caution {
                            ui.label(egui::RichText::new(caution).color(warning()));
                        }
                        for (number, kind) in &send.withheld {
                            ui.label(
                                egui::RichText::new(format!("Conflict {number} stays on this computer: it holds what looks like {kind}."))
                                    .color(warning()),
                            );
                        }
                        for number in &send.doubtful {
                            ui.label(
                                egui::RichText::new(format!("Conflict {number} may hold a password or a key: look at it before sending."))
                                    .color(warning()),
                            );
                        }
                        ui.label(
                            egui::RichText::new("The answer goes in the Output for you to review: nothing is saved.").color(text_dim()),
                        );
                        ui.add_space(4.0);
                        ui.toggle_value(show_text, "Show exactly what is sent");
                        if *show_text {
                            let row = ui.text_style_height(&egui::TextStyle::Monospace);
                            egui::ScrollArea::both()
                                .id_salt("ai-sent-text")
                                .max_height(240.0)
                                .auto_shrink([false, true])
                                .show_rows(ui, row, text.len(), |ui, rows| {
                                    for line in &text[rows] {
                                        // On one row each: the view scrolls sideways, and counts rows.
                                        ui.add(egui::Label::new(egui::RichText::new(line).monospace().color(text_dim())).extend());
                                    }
                                });
                        }
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Send to AI", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::ResolveWithAi(send.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::SaveLowConfidence { path, answers, doubt } => {
                        if *answers > 0 {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{answers} answer(s) of the AI in '{path}' are of low confidence and you have not reviewed them."
                                ))
                                .color(warning()),
                            );
                        }
                        if let Some(doubt) = doubt {
                            ui.label(egui::RichText::new(format!("{doubt}.")).color(warning()));
                        }
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new("Saving writes them to the file and stages it.").color(text_dim()));
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Keep reviewing").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Save anyway", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::SaveLowConfidence(path.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RestartConflictsConfirm { paths } => {
                        let what = match paths.as_deref() {
                            Some([path]) => format!("'{path}'"),
                            Some(paths) => format!("{} files", paths.len()),
                            None => "every conflicted file of this commit".to_string(),
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "Put the conflict markers back in {what}? What you wrote or picked to resolve them, saved or marked resolved, is lost."
                            ))
                            .color(text_dim()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Keep resolutions").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Put markers back", Tone::Warning)).clicked() {
                                    *run = Some(DialogRun::RestartConflicts(paths.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::SkipCommitConfirm { operation, commit } => {
                        let what = commit.as_deref().map(|hash| format!("commit {hash}")).unwrap_or_else(|| "this commit".to_string());
                        ui.label(
                            egui::RichText::new(format!(
                                "Skip {what} and go on with the {operation}? Its changes, and how you resolved its conflicts, are dropped."
                            ))
                            .color(text_dim()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Keep commit").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Skip commit", Tone::Warning)).clicked() {
                                    let operation = operation.clone();
                                    *run = DialogRun::job(queue(format!("Skipping {what}"), None, move |root| {
                                        skip_operation(root, &operation)
                                            .map(|()| format!("Skipped {what}"))
                                            .map_err(|error| format!("Could not skip {what}: {error}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::CreateBranch { at, name } => {
                        let short_at = at.char_indices().nth(7).map(|(i, _)| &at[..i]).unwrap_or(at);
                        ui.label(egui::RichText::new(format!("Create new branch starting at {}", short_at)).color(text_dim()));
                        ui.add_space(6.0);
                        ui.label("Branch name:");
                        let text_resp = ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                        if focus_now {
                            text_resp.request_focus();
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !name.trim().is_empty() {
                            *run = Some(DialogRun::CreateBranch { name: name.trim().to_string(), at: at.clone() });
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let valid = !name.trim().is_empty();
                                if ui.add_enabled(valid, egui::Button::new("Create & Checkout")).clicked() {
                                    *run = Some(DialogRun::CreateBranch { name: name.trim().to_string(), at: at.clone() });
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::CreateTag { at, name, message, sign } => {
                        let short_at = at.char_indices().nth(7).map(|(i, _)| &at[..i]).unwrap_or(at);
                        ui.label(egui::RichText::new(format!("Create tag at {}", short_at)).color(text_dim()));
                        ui.add_space(6.0);
                        ui.label("Tag name:");
                        let text_resp = ui.add(egui::TextEdit::singleline(name).hint_text("e.g. v1.0.0").desired_width(f32::INFINITY));
                        if focus_now {
                            text_resp.request_focus();
                        }
                        ui.add_space(6.0);
                        ui.label("Message (optional, creates an annotated tag):");
                        ui.add(
                            egui::TextEdit::multiline(message)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY)
                                .hint_text("Release notes or tag description...")
                        );
                        ui.add_space(6.0);
                        ui.checkbox(sign, "Sign tag with GPG / SSH key (-s)")
                            .on_hover_text("Create a cryptographically signed tag using git's configured signing key.");

                        let ctrl_enter = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
                        let name_enter = text_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && message.trim().is_empty();
                        let can_submit = !name.trim().is_empty();
                        let is_signed = *sign;
                        let is_annotated = !message.trim().is_empty();

                        let mut submit_now = (ctrl_enter || name_enter) && can_submit;

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_label = if is_signed {
                                    "Create Signed Tag"
                                } else if is_annotated {
                                    "Create Annotated Tag"
                                } else {
                                    "Create Tag"
                                };
                                if ui.add_enabled(can_submit, egui::Button::new(btn_label)).clicked() {
                                    submit_now = true;
                                }
                            });
                        });

                        if submit_now && can_submit {
                            let (name_val, at_val) = (name.trim().to_string(), at.clone());
                            let msg_val = if message.trim().is_empty() { None } else { Some(message.trim().to_string()) };
                            let tag_type = if is_signed {
                                "signed"
                            } else if msg_val.is_some() {
                                "annotated"
                            } else {
                                "lightweight"
                            };
                            *run = DialogRun::job(queue(format!("Creating {tag_type} tag '{name_val}'"), None, move |root| {
                                create_tag(root, &name_val, &at_val, msg_val.as_deref(), is_signed)
                                    .map(|_| format!("Created {tag_type} tag '{name_val}'"))
                                    .map_err(|e| format!("Error: {e}"))
                            }));
                            close = true;
                        }
                    }
                    PromptModal::TagDetail(d) => {
                        use ctrlgit_core::types::SignatureStatus;
                        ui.horizontal(|ui| {
                            let (icon, color) = match (d.is_annotated, d.signature_status) {
                                (_, SignatureStatus::Good | SignatureStatus::GoodUntrusted) => (Codicon::Lock, success()),
                                (_, SignatureStatus::Bad | SignatureStatus::RevokedKey) => (Codicon::Error, danger()),
                                (_, SignatureStatus::Expired | SignatureStatus::ExpiredKey | SignatureStatus::Error) => (Codicon::Warning, warning()),
                                (true, _) => (Codicon::Tag, warning()),
                                (false, _) => (Codicon::Tag, text_dim()),
                            };
                            let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                            paint_codicon(ui.painter(), rect, icon, color);
                            ui.label(egui::RichText::new(&d.name).font(font_body()).strong().size(15.0));
                            let kind_label = match (d.is_annotated, d.is_signed) {
                                (_, true) => "Signed Tag",
                                (true, false) => "Annotated Tag",
                                (false, false) => "Lightweight Tag",
                            };
                            ui.label(egui::RichText::new(format!("({kind_label})")).color(text_dim()));
                        });
                        ui.add_space(8.0);

                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Target Commit:").color(text_dim()));
                            let short_hash = d.target_commit.get(..8).unwrap_or(&d.target_commit);
                            ui.monospace(short_hash);
                        });

                        if d.is_annotated {
                            if let Some(tagger) = &d.tagger_name {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Tagger:").color(text_dim()));
                                    let email_part = d.tagger_email.as_deref().map(|e| format!(" <{e}>")).unwrap_or_default();
                                    ui.label(format!("{tagger}{email_part}"));
                                });
                            }
                            if let Some(date) = &d.tagger_date {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Date:").color(text_dim()));
                                    ui.label(date);
                                });
                            }
                        }

                        if d.is_signed || d.signature_status != SignatureStatus::None {
                            ui.add_space(4.0);
                            let (status_str, status_color) = match d.signature_status {
                                SignatureStatus::Good => ("Cryptographically Verified (Good Signature)", success()),
                                SignatureStatus::GoodUntrusted => ("Good Signature (Untrusted / Unknown Key)", warning()),
                                SignatureStatus::Bad => ("Invalid Signature (BAD)", danger()),
                                SignatureStatus::Expired | SignatureStatus::ExpiredKey => ("Expired Signature / Key", danger()),
                                SignatureStatus::RevokedKey => ("Revoked Key", danger()),
                                SignatureStatus::Error => (
                                    "Can't Be Checked (GPG key not imported, or gpg.ssh.allowedSignersFile not set for SSH)",
                                    warning(),
                                ),
                                SignatureStatus::None => ("Signed (Unverified)", warning()),
                            };
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Signature:").color(text_dim()));
                                ui.label(egui::RichText::new(status_str).color(status_color));
                            });
                            if let Some(signer) = &d.signature_signer {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Signer:").color(text_dim()));
                                    ui.label(signer);
                                });
                            }
                            if let Some(key) = &d.signature_key {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("Key ID:").color(text_dim()));
                                    ui.monospace(key);
                                });
                            }
                        }

                        if let Some(msg) = &d.message
                            && !msg.trim().is_empty() {
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new("Message:").color(text_dim()));
                                egui::Frame::new()
                                    .fill(bg_hover())
                                    .corner_radius(4.0)
                                    .inner_margin(8.0)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                                            ui.label(egui::RichText::new(msg.trim()));
                                        });
                                    });
                            }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Close").clicked() {
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::AddRemote { name, url } => {
                        ui.add(egui::Label::new(egui::RichText::new("Add a remote repository to track and sync branches.").color(text_dim())).wrap());
                        ui.add_space(6.0);
                        ui.label("Remote name:");
                        let name_resp = ui.add(egui::TextEdit::singleline(name).hint_text("e.g. origin or upstream").desired_width(f32::INFINITY));
                        if focus_now {
                            name_resp.request_focus();
                        }
                        ui.add_space(6.0);
                        ui.label("Remote URL:");
                        ui.add(egui::TextEdit::singleline(url).hint_text("https://github.com/user/repo.git or git@...").desired_width(f32::INFINITY));

                        let valid = !name.trim().is_empty() && !url.trim().is_empty();
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && valid {
                            let (name, url) = (name.trim().to_string(), url.trim().to_string());
                            *run = DialogRun::job(queue(format!("Adding remote '{name}'"), None, move |root| {
                                ctrlgit_core::ops::add_remote(root, &name, &url)
                                    .map(|_| format!("Added remote '{name}'"))
                                    .map_err(|e| format!("Error adding remote: {e}"))
                            }));
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = egui::Button::new("Add Remote");
                                if ui.add_enabled(valid, btn).clicked() {
                                    let (name, url) = (name.trim().to_string(), url.trim().to_string());
                                    *run = DialogRun::job(queue(format!("Adding remote '{name}'"), None, move |root| {
                                        ctrlgit_core::ops::add_remote(root, &name, &url)
                                            .map(|_| format!("Added remote '{name}'"))
                                            .map_err(|e| format!("Error adding remote: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::EditRemoteUrl { name, url, push_url, separate_push } => {
                        ui.add(egui::Label::new(egui::RichText::new(format!("Change repository URL for remote '{name}'")).color(text_dim())).wrap());
                        ui.add_space(6.0);
                        ui.label("Fetch URL:");
                        let url_resp = ui.add(egui::TextEdit::singleline(url).desired_width(f32::INFINITY));
                        if focus_now {
                            url_resp.request_focus();
                        }
                        ui.add_space(6.0);
                        ui.checkbox(separate_push, "Use separate Push URL");
                        if *separate_push {
                            ui.add_space(4.0);
                            ui.label("Push URL:");
                            ui.add(egui::TextEdit::singleline(push_url).desired_width(f32::INFINITY));
                        }

                        let valid = !url.trim().is_empty() && (!*separate_push || !push_url.trim().is_empty());
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && valid {
                            let (name, url) = (name.clone(), url.trim().to_string());
                            let push = if *separate_push { Some(push_url.trim().to_string()) } else { None };
                            *run = DialogRun::job(queue(format!("Updating remote '{name}' URL"), None, move |root| {
                                ctrlgit_core::ops::set_remote_url(root, &name, &url, push.as_deref())
                                    .map(|_| format!("Updated URL for remote '{name}'"))
                                    .map_err(|e| format!("Error updating URL: {e}"))
                            }));
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = egui::Button::new("Save Changes");
                                if ui.add_enabled(valid, btn).clicked() {
                                    let (name, url) = (name.clone(), url.trim().to_string());
                                    let push = if *separate_push { Some(push_url.trim().to_string()) } else { None };
                                    *run = DialogRun::job(queue(format!("Updating remote '{name}' URL"), None, move |root| {
                                        ctrlgit_core::ops::set_remote_url(root, &name, &url, push.as_deref())
                                            .map(|_| format!("Updated URL for remote '{name}'"))
                                            .map_err(|e| format!("Error updating URL: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RenameRemote { old, new } => {
                        ui.add(egui::Label::new(egui::RichText::new(format!("Rename remote '{old}' to a new name")).color(text_dim())).wrap());
                        ui.add_space(6.0);
                        ui.label("New name:");
                        let text_resp = ui.add(egui::TextEdit::singleline(new).desired_width(f32::INFINITY));
                        if focus_now {
                            text_resp.request_focus();
                        }
                        let valid = !new.trim().is_empty() && new.trim() != old;
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && valid {
                            let (old, new) = (old.clone(), new.trim().to_string());
                            let follow_up = Some(JobFollowUp::RenameRemote { old: old.clone(), new: new.clone() });
                            *run = DialogRun::job(queue(format!("Renaming remote '{old}'"), follow_up, move |root| {
                                ctrlgit_core::ops::rename_remote(root, &old, &new)
                                    .map(|_| format!("Renamed remote '{old}' to '{new}'"))
                                    .map_err(|e| format!("Error renaming remote: {e}"))
                            }));
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = egui::Button::new("Rename Remote");
                                if ui.add_enabled(valid, btn).clicked() {
                                    let (old, new) = (old.clone(), new.trim().to_string());
                                    let follow_up = Some(JobFollowUp::RenameRemote { old: old.clone(), new: new.clone() });
                                    *run = DialogRun::job(queue(format!("Renaming remote '{old}'"), follow_up, move |root| {
                                        ctrlgit_core::ops::rename_remote(root, &old, &new)
                                            .map(|_| format!("Renamed remote '{old}' to '{new}'"))
                                            .map_err(|e| format!("Error renaming remote: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RemoveRemoteConfirm { name } => {
                        ui.label(
                            egui::RichText::new(format!("Remove remote '{name}'?"))
                                .font(font_heading())
                                .color(danger()),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "This will remove the remote configuration and all remote-tracking branches (refs/remotes/{name}/*) from your local repository.

Commits on your local branches will not be affected."
                            ))
                            .font(font_small())
                            .color(text_secondary()),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = egui::Button::new(
                                    egui::RichText::new(format!("Remove '{name}'"))
                                        .color(egui::Color32::WHITE),
                                ).fill(danger());
                                if ui.add(btn).clicked() {
                                    let name = name.clone();
                                    *run = DialogRun::job(queue(format!("Removing remote '{name}'"), None, move |root| {
                                        ctrlgit_core::ops::remove_remote(root, &name)
                                            .map(|_| format!("Removed remote '{name}'"))
                                            .map_err(|e| format!("Error removing remote: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RenameBranch { old, new } => {
                        ui.add(egui::Label::new(egui::RichText::new(format!("Rename branch '{}'", old)).color(text_dim())).wrap());
                        ui.add_space(6.0);
                        ui.label("New name:");
                        let text_resp = ui.add(egui::TextEdit::singleline(new).desired_width(f32::INFINITY));
                        if focus_now {
                            text_resp.request_focus();
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !new.trim().is_empty() {
                            let (old, new) = (old.clone(), new.trim().to_string());
                            let follow_up = Some(JobFollowUp::RenameBranch { old: old.clone(), new: new.clone() });
                            *run = DialogRun::job(queue(format!("Renaming '{old}'"), follow_up, move |root| {
                                rename_branch(root, &old, &new)
                                    .map(|_| format!("Renamed '{old}' to '{new}'"))
                                    .map_err(|e| format!("Error: {e}"))
                            }));
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let valid = !new.trim().is_empty();
                                if ui.add_enabled(valid, egui::Button::new("Rename Branch")).clicked() {
                                    let (old, new) = (old.clone(), new.trim().to_string());
                                    let follow_up = Some(JobFollowUp::RenameBranch { old: old.clone(), new: new.clone() });
                                    *run = DialogRun::job(queue(format!("Renaming '{old}'"), follow_up, move |root| {
                                        rename_branch(root, &old, &new)
                                            .map(|_| format!("Renamed '{old}' to '{new}'"))
                                            .map_err(|e| format!("Error: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RewordCommit { hash, message, impact } => {
                        let short_hash = &hash[..7.min(hash.len())];
                        let heading = match impact {
                            RewordScope::Head => format!("Edit the message of the last commit ({short_hash})"),
                            _ => format!("Edit the message of commit {short_hash}"),
                        };
                        ui.label(egui::RichText::new(heading).color(text_dim()));
                        if *impact == RewordScope::Reading {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    egui::RichText::new("Reading which commits the rewrite changes and whether they are pushed…")
                                        .font(font_small())
                                        .color(text_muted()),
                                );
                            });
                        }
                        if let RewordScope::Older(Some(impact)) = impact {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "This rewrites the commit and the {} commit{} after it with new ids; their files do not change, and neither do your uncommitted changes.",
                                    impact.commits_after,
                                    if impact.commits_after == 1 { "" } else { "s" }
                                ))
                                .font(font_small())
                                .color(warning()),
                            );
                            if impact.published {
                                ui.label(
                                    egui::RichText::new("⚠ Already pushed: the branch will need a force push afterwards.")
                                        .font(font_small())
                                        .color(danger()),
                                );
                            }
                        }
                        ui.add_space(6.0);
                        ui.label("Commit message:");
                        ui.add(
                            egui::TextEdit::multiline(message)
                                .desired_rows(6)
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                // Not before the dialog can say whether the commits are pushed.
                                let valid = !message.trim().is_empty() && *impact != RewordScope::Reading;
                                let label = if *impact == RewordScope::Head { "Save Message" } else { "Rewrite Commit" };
                                if ui.add_enabled(valid, egui::Button::new(label)).clicked() {
                                    let done = match impact {
                                                RewordScope::Older(Some(impact)) if impact.published => format!(
                                                    "Reworded {short_hash} and rewrote the {} commit(s) after it; force push to update the remote",
                                                    impact.commits_after
                                                ),
                                                RewordScope::Older(Some(impact)) => format!(
                                                    "Reworded {short_hash} and rewrote the {} commit(s) after it",
                                                    impact.commits_after
                                                ),
                                        _ => "Reworded commit message".to_string(),
                                    };
                                    let (hash, message) = (hash.clone(), message.trim().to_string());
                                    *run = DialogRun::job(queue("Rewording commit", None, move |root| {
                                        reword_commit(root, &hash, &message)
                                            .map(|_| done)
                                            .map_err(|e| format!("Reword failed: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::AddWorktree(form) => match render_add_worktree(ui, form, focus_now, folder_pick_tx) {
                        AddWorktreeOutcome::Open => {}
                        AddWorktreeOutcome::Cancel => close = true,
                        AddWorktreeOutcome::Create(request) => {
                            *run = DialogRun::job(queue("Creating worktree", None, move |root| {
                                let path = request.path;
                                worktree_add(root, &path, &request.reference, request.new_branch.as_deref())
                                    .map_err(|e| format!("Could not create the worktree: {e}"))?;
                                // Before the submodules, so a failure there still has them.
                                let brought = worktree_bring_files(&request.main_root, &path, &request.copy_files, &request.link_folders)
                                    .map_err(|e| format!("Created the worktree at '{path}', but {e}"))?;
                                let brought = if brought.is_empty() { String::new() } else { format!("; {brought}") };
                                if !request.init_submodules {
                                    return Ok(format!("Created worktree at '{path}'{brought}"));
                                }
                                match worktree_update_submodules(&path) {
                                    Ok(true) => Ok(format!("Created worktree at '{path}' with its submodules{brought}")),
                                    Ok(false) => Ok(format!("Created worktree at '{path}'{brought}")),
                                    // The failure first: the status bar cuts long messages.
                                    Err(e) => Err(format!("Submodules failed in the new worktree at '{path}': {e}")),
                                }
                            }));
                            close = true;
                        }
                    },
                    PromptModal::LockWorktree { path, reason } => {
                        ui.add(egui::Label::new(egui::RichText::new(format!("Lock worktree '{}'", path)).color(text_dim())).wrap());
                        ui.add_space(6.0);
                        ui.label("Reason (optional):");
                        let text_resp = ui.add(egui::TextEdit::singleline(reason).desired_width(f32::INFINITY));
                        if focus_now {
                            text_resp.request_focus();
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Lock Worktree").clicked() {
                                    let reason = Some(reason.trim().to_string()).filter(|r| !r.is_empty());
                                    let path = path.clone();
                                    *run = DialogRun::job(queue("Locking worktree", None, move |root| {
                                        worktree_lock(root, &path, reason.as_deref())
                                            .map(|_| format!("Locked worktree '{path}'"))
                                            .map_err(|e| format!("Error: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::PushRejected { branch, pull: (pull_mode, options) } => {
                        ui.set_min_width(400.0);
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        ui.label(
                            egui::RichText::new(format!(
                                "The remote has commits that '{branch}' doesn't have, probably pushed by someone else."
                            ))
                            .font(font_body())
                            .color(text_bright()),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("Pull them into your branch, then push again. Force push only if those commits must be deleted from the remote.")
                                .font(font_small())
                                .color(text_muted()),
                        );
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(solid_button("Pull", Tone::Accent)).on_hover_text("Bring the remote's commits into your branch").clicked() {
                                    let (pull_mode, options) = (*pull_mode, *options);
                                    *run = DialogRun::job(queue("Pulling", None, move |root| {
                                        pull(root, pull_mode, options)
                                            .map(|_| "Pulled: push again to publish your commits".to_string())
                                            .map_err(|e| format!("Pull failed: {e}"))
                                    }));
                                    close = true;
                                }
                                ui.add_space(4.0);
                                let force = egui::Button::new(
                                    egui::RichText::new("Force Push…").font(font_small()).color(danger()),
                                )
                                .fill(egui::Color32::TRANSPARENT);
                                if ui.add(force).clicked() {
                                    next_modal = Some(PromptModal::ForcePushConfirm {
                                        branch: branch.clone(),
                                        reason: "The remote has commits your branch doesn't have. A force push deletes them from the remote.".to_string(),
                                    });
                                }
                            });
                        });
                    }
                    PromptModal::PushTo { branch, remotes, remote, target, set_upstream, upstream } => {
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        if let Some(upstream) = upstream.as_ref() {
                            ui.label(
                                egui::RichText::new(format!(
                                    "The upstream of '{branch}' is '{remote}/{upstream}', which has another name, so git does not guess where to push (push.default is 'simple')."
                                ))
                                .color(text_primary()),
                            );
                            ui.add_space(6.0);
                            let to_upstream = *target == *upstream;
                            if ui.radio(to_upstream, format!("Push to the upstream, {remote}/{upstream}")).clicked() {
                                *target = upstream.clone();
                                *set_upstream = false;
                            }
                            let same_name = *target == *branch;
                            if ui.radio(same_name, format!("Push to {remote}/{branch} and make it the upstream")).clicked() {
                                *target = branch.clone();
                                *set_upstream = true;
                            }
                            ui.add_space(8.0);
                        } else {
                            ui.label(egui::RichText::new(format!("Push '{branch}' to:")).color(text_primary()));
                            ui.add_space(6.0);
                        }
                        egui::Grid::new("push_to_grid").num_columns(2).spacing(vec2(8.0, 6.0)).show(ui, |ui| {
                            ui.label("Remote");
                            egui::ComboBox::from_id_salt("push_to_remote")
                                .selected_text(remote.as_str())
                                .width(260.0)
                                .show_ui(ui, |ui| {
                                    for name in remotes.iter() {
                                        ui.selectable_value(remote, name.clone(), name);
                                    }
                                });
                            ui.end_row();
                            ui.label("Branch");
                            let field = ui.add(egui::TextEdit::singleline(target).desired_width(260.0));
                            if focus_now && upstream.is_none() {
                                field.request_focus();
                            }
                            ui.end_row();
                        });
                        ui.add_space(4.0);
                        ui.checkbox(set_upstream, format!("Make it the upstream of '{branch}'"));
                        ui.add_space(12.0);
                        let ready = !remote.trim().is_empty() && !target.trim().is_empty();
                        let enter = ready && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let push_label = format!("Push to {}/{}", remote, target.trim());
                                if ui.add_enabled(ready, solid_button(push_label.clone(), Tone::Accent)).clicked() || enter {
                                    let (remote, target, set_upstream) = (remote.clone(), target.trim().to_string(), *set_upstream);
                                    *run = DialogRun::job(queue(push_label, None, move |root| {
                                        push_to(root, &remote, &target, set_upstream)
                                            .map(|()| format!("Pushed to {remote}/{target}"))
                                            .map_err(|e| format!("Push to {remote}/{target} failed: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::PullFrom { remotes, branches, remote, branch, pull: (pull_mode, options) } => {
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        ui.label(
                            egui::RichText::new(format!("{} from a branch of a remote; the upstream stays as it is.", pull_mode.label()))
                                .color(text_primary()),
                        );
                        ui.add_space(6.0);
                        let prefix = format!("{remote}/");
                        let on_remote: Vec<&str> = branches.iter().filter_map(|b| b.strip_prefix(prefix.as_str())).collect();
                        egui::Grid::new("pull_from_grid").num_columns(2).spacing(vec2(8.0, 6.0)).show(ui, |ui| {
                            ui.label("Remote");
                            egui::ComboBox::from_id_salt("pull_from_remote")
                                .selected_text(remote.as_str())
                                .width(260.0)
                                .show_ui(ui, |ui| {
                                    for name in remotes.iter() {
                                        ui.selectable_value(remote, name.clone(), name);
                                    }
                                });
                            ui.end_row();
                            ui.label("Branch");
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(branch).desired_width(232.0));
                                ui.add_enabled_ui(!on_remote.is_empty(), |ui| {
                                    egui::ComboBox::from_id_salt("pull_from_branch")
                                        .selected_text("")
                                        .width(20.0)
                                        .show_ui(ui, |ui| {
                                            for name in &on_remote {
                                                if ui.selectable_label(*branch == *name, *name).clicked() {
                                                    *branch = name.to_string();
                                                }
                                            }
                                        });
                                });
                            });
                            ui.end_row();
                        });
                        ui.add_space(12.0);
                        let ready = !remote.trim().is_empty() && !branch.trim().is_empty();
                        let enter = ready && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let pull_label = format!("Pull from {}/{}", remote, branch.trim());
                                if ui.add_enabled(ready, solid_button(pull_label.clone(), Tone::Accent)).clicked() || enter {
                                    let (remote, branch, mode, options) = (remote.clone(), branch.trim().to_string(), *pull_mode, *options);
                                    *run = DialogRun::job(queue(pull_label, None, move |root| {
                                        pull_from(root, mode, options, &remote, &branch)
                                            .map(|()| format!("Pulled {remote}/{branch}"))
                                            .map_err(|e| format!("Pull from {remote}/{branch} failed: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::ForcePushConfirm { branch, reason } => {
                        ui.set_min_width(400.0);
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        ui.horizontal(|ui| {
                            let (icon_rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                            paint_codicon(ui.painter(), icon_rect, Codicon::Error, warning());
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("Force Push Confirmation Required")
                                        .font(font_heading())
                                        .strong()
                                        .color(warning()),
                                );
                                ui.label(
                                    egui::RichText::new(format!("Branch: '{}'", branch))
                                        .font(font_body())
                                        .strong()
                                        .color(text_bright()),
                                );
                            });
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(
                            egui::RichText::new(reason.as_str())
                                .font(font_body())
                                .color(text_primary()),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("⚠️ Warning: Force pushing will overwrite commits on the remote repository. Remote commits that do not exist locally will be permanently lost for all collaborators.")
                                .font(font_small())
                                .color(text_muted()),
                        );

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_safe = solid_button("Force with Lease (Safe)", Tone::Warning);

                                if ui.add(btn_safe).on_hover_text("Overwrite the remote branch only if every commit on it is one your branch contained: refuses when someone else pushed commits you haven't pulled, even after a background fetch (--force-with-lease)").clicked() {
                                    let branch = branch.clone();
                                    *run = DialogRun::job(queue("Force pushing", None, move |root| {
                                        push(root, Some("--force-with-lease"))
                                            .map(|_| format!("Force-pushed '{branch}' (--force-with-lease) successfully"))
                                            .map_err(|e| format!("Force push failed: {e}"))
                                    }));
                                    close = true;
                                }

                                ui.add_space(4.0);

                                let btn_force = egui::Button::new(
                                    egui::RichText::new("Force (--force)")
                                        .font(font_small())
                                        .color(danger()),
                                )
                                .fill(egui::Color32::TRANSPARENT);

                                if ui.add(btn_force).on_hover_text("Unconditionally overwrite remote branch (--force)").clicked() {
                                    let branch = branch.clone();
                                    *run = DialogRun::job(queue("Force pushing", None, move |root| {
                                        push(root, Some("--force"))
                                            .map(|_| format!("Force-pushed '{branch}' (--force) successfully"))
                                            .map_err(|e| format!("Force push failed: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::StashSave { message, staged_only, include_untracked, paths } => {
                        if let Some(sel) = paths.as_ref() {
                            ui.label(
                                egui::RichText::new(format!(
                                    "Save changes in {} selected file(s) into Git stash",
                                    sel.len()
                                ))
                                .color(text_dim()),
                            );
                        } else {
                            ui.label(egui::RichText::new("Save working directory changes into Git stash").color(text_dim()));
                        }
                        ui.add_space(6.0);
                        ui.label("Stash Message (optional):");
                        let text_resp = ui.add(egui::TextEdit::singleline(message).desired_width(f32::INFINITY));
                        if focus_now {
                            text_resp.request_focus();
                        }
                        ui.add_space(6.0);
                        if paths.is_none() {
                            ui.checkbox(staged_only, "Staged changes only (--staged)");
                        }
                        if !*staged_only || paths.is_some() {
                            ui.checkbox(include_untracked, "Include untracked files (--include-untracked)");
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            *run = DialogRun::job(stash_save_job(message, *staged_only, *include_untracked, paths.clone()));
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Save Stash").clicked() {
                                    *run = DialogRun::job(stash_save_job(message, *staged_only, *include_untracked, paths.clone()));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::BranchFromStash { stash_ref, branch_name } => {
                        ui.add(egui::Label::new(egui::RichText::new(format!("Create and checkout a new branch starting from {}", stash_ref)).color(text_dim())).wrap());
                        ui.add_space(6.0);
                        ui.label("New Branch Name:");
                        let text_resp = ui.add(egui::TextEdit::singleline(branch_name).desired_width(f32::INFINITY));
                        if focus_now {
                            text_resp.request_focus();
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !branch_name.trim().is_empty() {
                            let (branch, stash) = (branch_name.trim().to_string(), stash_ref.clone());
                            let follow_up = Some(JobFollowUp::Checkout { target: branch.clone() });
                            *run = DialogRun::job(queue(format!("Creating '{branch}'"), follow_up, move |root| {
                                stash_branch(root, &branch, &stash)
                                    .map(|_| format!("Created and checked out '{branch}' from {stash}"))
                                    .map_err(|e| format!("Branch from stash failed: {e}"))
                            }));
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let valid = !branch_name.trim().is_empty();
                                if ui.add_enabled(valid, egui::Button::new("Create Branch")).clicked() {
                                    let (branch, stash) = (branch_name.trim().to_string(), stash_ref.clone());
                                    let follow_up = Some(JobFollowUp::Checkout { target: branch.clone() });
                                    *run = DialogRun::job(queue(format!("Creating '{branch}'"), follow_up, move |root| {
                                        stash_branch(root, &branch, &stash)
                                            .map(|_| format!("Created and checked out '{branch}' from {stash}"))
                                            .map_err(|e| format!("Branch from stash failed: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::DeleteBranchConfirm { name, unmerged } => {
                        if *unmerged {
                            ui.horizontal(|ui| {
                                let (ic_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                paint_codicon(ui.painter(), ic_rect, Codicon::Warning, warning());
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!("Branch '{}' is not fully merged", name))
                                            .font(font_body())
                                            .strong()
                                            .color(warning()),
                                    )
                                    .wrap(),
                                );
                            });
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(8.0);

                            ui.label(
                                egui::RichText::new(format!(
                                    "The branch '{}' contains commits that have not been merged into your current branch (HEAD).",
                                    name
                                ))
                                .font(font_body())
                                .color(text_primary()),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new("⚠️ Warning: Force deleting (-D) this branch will permanently discard those unmerged commits.")
                                    .font(font_small())
                                    .color(text_muted()),
                            );

                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                if ui.button("Cancel (Esc)").clicked() {
                                    close = true;
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let btn_force = solid_button("Force Delete (-D)", Tone::Danger);

                                    if ui.add(btn_force).on_hover_text("Unconditionally delete branch and unmerged commits (git branch -D)").clicked() {
                                        let name = name.clone();
                                        *run = DialogRun::job(queue(format!("Deleting '{name}'"), None, move |root| {
                                            delete_branch(root, &name, true)
                                                .map(|_| format!("Force-deleted branch '{name}'"))
                                                .map_err(|e| format!("Failed to force-delete branch: {e}"))
                                        }));
                                        close = true;
                                    }
                                });
                            });
                        } else {
                            ui.label(
                                egui::RichText::new(format!("Are you sure you want to delete branch '{}'?", name))
                                    .font(font_body())
                                    .color(text_primary()),
                            );
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                if ui.button("Cancel (Esc)").clicked() {
                                    close = true;
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let btn_delete = solid_button("Delete Branch", Tone::Danger);

                                    if ui.add(btn_delete).clicked() {
                                        *run = DialogRun::job(delete_branch_job(name));
                                        close = true;
                                    }
                                });
                            });
                        }
                    }
                    PromptModal::DeleteRemoteBranchConfirm { name } => {
                        ui.horizontal(|ui| {
                            let (ic_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), ic_rect, Codicon::Warning, warning());
                            ui.label(
                                egui::RichText::new(format!("Delete Remote Branch '{}'?", name))
                                    .font(font_heading())
                                    .strong()
                                    .color(warning()),
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(
                            egui::RichText::new(format!(
                                "Are you sure you want to delete branch '{}' on the remote origin server?",
                                name
                            ))
                            .font(font_body())
                            .color(text_primary()),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("⚠️ Warning: This will delete the branch from the remote repository (git push --delete) for all collaborators.")
                                .font(font_small())
                                .color(text_muted()),
                        );

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_delete = solid_button("Delete from Remote", Tone::Danger);

                                if ui.add(btn_delete).clicked() {
                                    let name = name.clone();
                                    *run = DialogRun::job(queue(format!("Deleting remote branch '{name}'"), None, move |root| {
                                        delete_remote_branch(root, &name)
                                            .map(|_| format!("Deleted remote branch '{name}'"))
                                            .map_err(|e| format!("Failed to delete remote branch: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::DeleteRemoteTagConfirm { tag, remote } => {
                        ui.horizontal(|ui| {
                            let (ic_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), ic_rect, Codicon::Warning, warning());
                            ui.label(
                                egui::RichText::new(format!("Delete Remote Tag '{}'?", tag))
                                    .font(font_heading())
                                    .strong()
                                    .color(warning()),
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(
                            egui::RichText::new(format!(
                                "Are you sure you want to delete tag '{tag}' from the remote '{remote}'?"
                            ))
                            .font(font_body())
                            .color(text_primary()),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!("⚠️ Warning: This will delete the tag from the remote repository (git push {remote} --delete)."))
                                .font(font_small())
                                .color(text_muted()),
                        );

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_delete = solid_button("Delete Tag from Remote", Tone::Danger);

                                if ui.add(btn_delete).clicked() {
                                    let (tag, remote) = (tag.clone(), remote.clone());
                                    *run = DialogRun::job(queue(format!("Deleting remote tag '{tag}'"), None, move |root| {
                                        delete_remote_tag(root, &remote, &tag)
                                            .map(|_| format!("Deleted remote tag '{tag}' from {remote}"))
                                            .map_err(|e| format!("Failed to delete remote tag: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::AddSubmodule { url, path, branch } => {
                        ui.label(egui::RichText::new("Add an external Git repository as a submodule of this repository.").color(text_dim()));
                        ui.add_space(6.0);

                        ui.label("Repository URL / Local Path:");
                        let prev_url = url.clone();
                        let url_resp = ui.add(egui::TextEdit::singleline(url).desired_width(f32::INFINITY).hint_text("https://github.com/owner/repo.git"));
                        if focus_now {
                            url_resp.request_focus();
                        }

                        // Auto-suggest path if path is empty when url changes
                        if *url != prev_url && path.trim().is_empty() {
                            let clean_url = url.trim().trim_end_matches('/').trim_end_matches(".git");
                            if let Some(name) = clean_url.rsplit('/').next().or_else(|| clean_url.rsplit('\\').next())
                                && !name.is_empty() {
                                    *path = name.to_string();
                                }
                        }

                        ui.add_space(6.0);
                        ui.label("Submodule Path (directory in worktree):");
                        ui.add(egui::TextEdit::singleline(path).desired_width(f32::INFINITY).hint_text("e.g. deps/mylib"));

                        ui.add_space(6.0);
                        ui.label("Branch to Track (optional):");
                        ui.add(egui::TextEdit::singleline(branch).desired_width(f32::INFINITY).hint_text("e.g. main or leave blank for default"));

                        let can_submit = !url.trim().is_empty() && !path.trim().is_empty();

                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && can_submit {
                            let (u, p, b) = (url.trim().to_string(), path.trim().to_string(), branch.trim().to_string());
                            let b_opt = if b.is_empty() { None } else { Some(b) };
                            *run = DialogRun::job(queue(format!("Adding submodule '{p}'"), None, move |root| {
                                ctrlgit_core::ops::add_submodule(root, &u, &p, b_opt.as_deref())
                                    .map(|_| format!("Submodule '{p}' added successfully"))
                                    .map_err(|e| format!("Failed to add submodule: {e}"))
                            }));
                            close = true;
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = ui.add_enabled(can_submit, egui::Button::new("Add Submodule"));
                                if btn.clicked() {
                                    let (u, p, b) = (url.trim().to_string(), path.trim().to_string(), branch.trim().to_string());
                                    let b_opt = if b.is_empty() { None } else { Some(b) };
                                    *run = DialogRun::job(queue(format!("Adding submodule '{p}'"), None, move |root| {
                                        ctrlgit_core::ops::add_submodule(root, &u, &p, b_opt.as_deref())
                                            .map(|_| format!("Submodule '{p}' added successfully"))
                                            .map_err(|e| format!("Failed to add submodule: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::DeinitSubmoduleConfirm { path, force } => {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "Deinitialize submodule '{}'?\n\n                                     This unbinds the submodule from the working tree and removes its checked-out                                      files from disk. The repository's registration in .gitmodules and history                                      in .git/modules remain intact.",
                                    path
                                ))
                                .color(text_dim())
                            ).wrap()
                        );
                        ui.add_space(8.0);
                        ui.checkbox(force, "Force (--force - discard uncommitted changes in submodule)");

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = egui::Button::new(
                                    egui::RichText::new("Deinitialize Submodule")
                                        .font(font_small())
                                        .color(danger())
                                )
                                .fill(egui::Color32::TRANSPARENT);

                                if ui.add(btn).clicked() {
                                    let p = path.clone();
                                    let f = *force;
                                    *run = DialogRun::job(queue(format!("Deinitializing submodule '{p}'"), None, move |root| {
                                        ctrlgit_core::ops::deinit_submodule(root, &p, f)
                                            .map(|_| format!("Deinitialized submodule '{p}'"))
                                            .map_err(|e| format!("Failed to deinitialize submodule: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::LocallyIgnoredFiles { filter, files } => {
                        ui.label(
                            egui::RichText::new(
                                "Files marked as assume-unchanged or skip-worktree via git update-index. \
                                Git ignores local modifications to these files without altering .gitignore."
                            ).color(text_dim())
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Filter:");
                            let text_resp = ui.add(egui::TextEdit::singleline(filter).desired_width(f32::INFINITY));
                            if focus_now {
                                text_resp.request_focus();
                            }
                        });
                        ui.add_space(6.0);

                        let filter_lower = filter.to_lowercase();
                        let matching_files: Vec<_> = files.iter()
                            .filter(|f| filter_lower.is_empty() || f.path.to_lowercase().contains(&filter_lower))
                            .cloned()
                            .collect();

                        if matching_files.is_empty() {
                            ui.add_space(10.0);
                            ui.label(egui::RichText::new(if files.is_empty() {
                                "No files are currently marked as assume-unchanged or skip-worktree."
                            } else {
                                "No files match the search filter."
                            }).color(text_dim()));
                        } else {
                            egui::ScrollArea::vertical()
                                .max_height(240.0)
                                .show(ui, |ui| {
                                    for item in matching_files {
                                        ui.horizontal(|ui| {
                                            let (badge_text, badge_color) = match item.kind {
                                                ctrlgit_core::types::LocalIgnoreKind::AssumeUnchanged => ("ASSUMED", egui::Color32::from_rgb(86, 156, 214)),
                                                ctrlgit_core::types::LocalIgnoreKind::SkipWorktree => ("SKIPPED", egui::Color32::from_rgb(180, 140, 220)),
                                            };
                                            ui.label(
                                                egui::RichText::new(format!("[{badge_text}]"))
                                                    .font(font_small())
                                                    .color(badge_color)
                                                    .strong()
                                            );
                                            ui.label(egui::RichText::new(&item.path).monospace());
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.button("Track File").clicked() {
                                                    let path = item.path.clone();
                                                    let kind = item.kind;
                                                    *run = DialogRun::job(queue(format!("Tracking changes for {path}"), None, move |root| {
                                                        match kind {
                                                            ctrlgit_core::types::LocalIgnoreKind::AssumeUnchanged => {
                                                                ctrlgit_core::ops::set_assume_unchanged(root, &[path], false)?;
                                                            }
                                                            ctrlgit_core::types::LocalIgnoreKind::SkipWorktree => {
                                                                ctrlgit_core::ops::set_skip_worktree(root, &[path], false)?;
                                                            }
                                                        }
                                                        Ok("Restored tracking for file".to_string())
                                                    }));
                                                    close = true;
                                                }
                                            });
                                        });
                                        ui.separator();
                                    }
                                });
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if !files.is_empty()
                                && ui.button("Restore All Files").clicked() {
                                    *run = DialogRun::job(queue("Restoring all locally ignored files", None, move |root| {
                                        let c1 = ctrlgit_core::ops::clear_all_assume_unchanged(root)?;
                                        let c2 = ctrlgit_core::ops::clear_all_skip_worktree(root)?;
                                        Ok(format!("Restored tracking for {} assume-unchanged and {} skip-worktree file(s)", c1, c2))
                                    }));
                                    close = true;
                                }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Close").clicked() {
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::CommitDropAction {
                        source_hash,
                        source_summary,
                        target_hash,
                        target_summary,
                    } => {
                        ui.label(egui::RichText::new("Drag & Drop Commit Melding").font(font_heading()));
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Choose how to combine the dropped commit into the target commit:").color(text_dim()));
                        ui.add_space(8.0);

                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Source:").strong());
                                ui.label(format!("{} - {}", &source_hash[..7.min(source_hash.len())], source_summary));
                            });
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Target:").strong());
                                ui.label(format!("{} - {}", &target_hash[..7.min(target_hash.len())], target_summary));
                            });
                        });
                        ui.add_space(12.0);

                        let s = source_hash.clone();
                        let t = target_hash.clone();
                        ui.horizontal(|ui| {
                            if ui.button("🔨 Squash (Combine Messages)").on_hover_text("Combines both commits and keeps their messages").clicked() {
                                let s_cl = s.clone();
                                let t_cl = t.clone();
                                *run = DialogRun::job(queue("Squashing commit", None, move |root| {
                                    ctrlgit_core::interactive_rebase::instant_squash_or_fixup(root, &s_cl, &t_cl, false)
                                        .map(|_| format!("Squashed commit {} into {}", &s_cl[..7.min(s_cl.len())], &t_cl[..7.min(t_cl.len())]))
                                        .map_err(|e| format!("Squash failed: {e}"))
                                }));
                                close = true;
                            }

                            if ui.button("⚡ Fixup (Keep Target Message)").on_hover_text("Melds source into target and discards source message").clicked() {
                                let s_cl = s.clone();
                                let t_cl = t.clone();
                                *run = DialogRun::job(queue("Fixing up commit", None, move |root| {
                                    ctrlgit_core::interactive_rebase::instant_squash_or_fixup(root, &s_cl, &t_cl, true)
                                        .map(|_| format!("Fixed up commit {} into {}", &s_cl[..7.min(s_cl.len())], &t_cl[..7.min(t_cl.len())]))
                                        .map_err(|e| format!("Fixup failed: {e}"))
                                }));
                                close = true;
                            }

                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    }
                    PromptModal::CreateSquashCommit { target, message } => {
                        ui.label(egui::RichText::new(format!("Create squash! commit targeting {}", &target[..7.min(target.len())])).color(text_dim()));
                        ui.add_space(6.0);
                        ui.label("Optional commit message / details:");
                        let text_resp = ui.add(egui::TextEdit::multiline(message).desired_width(f32::INFINITY).desired_rows(4));
                        if focus_now {
                            text_resp.request_focus();
                        }
                        ui.add_space(10.0);
                        let t = target.clone();
                        let m = message.clone();
                        ui.horizontal(|ui| {
                            if ui.button("Commit Squash").clicked() {
                                let opt_m = if m.trim().is_empty() { None } else { Some(m.as_str()) };
                                let opt_owned = opt_m.map(str::to_string);
                                *run = DialogRun::job(queue("Creating squash commit", None, move |root| {
                                    ctrlgit_core::ops::create_squash_commit(root, &t, opt_owned.as_deref())
                                        .map(|_| format!("Created squash commit targeting {}", &t[..7.min(t.len())]))
                                        .map_err(|e| format!("Squash commit failed: {e}"))
                                }));
                                close = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    }
                    PromptModal::LfsLocks { locks } => {
                        ui.label(egui::RichText::new(format!("Files locked on the Git LFS server ({})", locks.len())).color(text_dim()));
                        ui.add_space(6.0);
                        if locks.is_empty() {
                            ui.label(egui::RichText::new("No files currently locked.").color(text_muted()));
                        } else {
                            egui::ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
                                for lock in locks.clone() {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(&lock.path).strong());
                                        ui.label(egui::RichText::new(crate::settings::lfs_lock_owner_text(&lock)).color(text_muted()));
                                        let path = lock.path.clone();
                                        if lock.ours != Some(false)
                                            && ui.button("🔓 Unlock").on_hover_text("Release your lock (git lfs unlock)").clicked()
                                        {
                                            let path = path.clone();
                                            *run = DialogRun::job(queue(format!("Unlocking LFS file '{path}'"), None, move |root| {
                                                ctrlgit_core::ops::lfs_unlock(root, &path, false)
                                                    .map(|_| format!("Unlocked LFS file '{path}'"))
                                                    .map_err(|e| format!("Unlock failed: {e}"))
                                            }));
                                            close = true;
                                        }
                                        if lock.ours != Some(true)
                                            && ui
                                                .button("Force Unlock…")
                                                .on_hover_text("Take the lock away from whoever holds it (git lfs unlock --force); asks first")
                                                .clicked()
                                        {
                                            next_modal = Some(PromptModal::DestructiveConfirm {
                                                action: DestructiveAction::ForceUnlockLfs { path, owner: lock.owner.clone() },
                                            });
                                        }
                                    });
                                }
                            });
                        }
                        ui.add_space(10.0);
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    }
                    PromptModal::ExportPatch { rev, description, output_path } => {
                        ui.label(egui::RichText::new("Export Git changeset formatted as a unified patch file.").color(text_dim()));
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Target:").strong());
                            ui.label(description.as_str());
                        });
                        ui.add_space(6.0);

                        ui.label("Patch destination file path:");
                        ui.horizontal(|ui| {
                            let text_resp = ui.add(egui::TextEdit::singleline(output_path).desired_width(ui.available_width() - 80.0));
                            if focus_now {
                                text_resp.request_focus();
                            }
                            if ui.button("Browse...").clicked() {
                                let default_name = std::path::Path::new(output_path.as_str())
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("changes.patch");
                                crate::dialog::spawn_safe_save_file_dialog(
                                    patch_file_pick_tx.clone(),
                                    Some(PathBuf::from(repo_root)),
                                    default_name,
                                    "Save Patch File",
                                );
                            }
                        });

                        let can_export = !output_path.trim().is_empty();

                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && can_export {
                            let r = rev.clone();
                            let out = output_path.trim().to_string();
                            *run = DialogRun::job(queue(format!("Exporting patch to '{out}'"), None, move |root| {
                                let path = std::path::Path::new(&out);
                                if r == "WORKING" {
                                    ctrlgit_core::ops::export_working_patch(root, false, path)
                                } else if r == "STAGED" {
                                    ctrlgit_core::ops::export_working_patch(root, true, path)
                                } else {
                                    ctrlgit_core::ops::export_commit_patch(root, &r, path)
                                }
                                .map(|p| format!("Exported patch to {}", p.display()))
                                .map_err(|e| format!("Failed to export patch: {e}"))
                            }));
                            close = true;
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = ui.add_enabled(can_export, egui::Button::new("Export Patch"));
                                if btn.clicked() {
                                    let r = rev.clone();
                                    let out = output_path.trim().to_string();
                                    *run = DialogRun::job(queue(format!("Exporting patch to '{out}'"), None, move |root| {
                                        let path = std::path::Path::new(&out);
                                        if r == "WORKING" {
                                            ctrlgit_core::ops::export_working_patch(root, false, path)
                                        } else if r == "STAGED" {
                                            ctrlgit_core::ops::export_working_patch(root, true, path)
                                        } else {
                                            ctrlgit_core::ops::export_commit_patch(root, &r, path)
                                        }
                                        .map(|p| format!("Exported patch to {}", p.display()))
                                        .map_err(|e| format!("Failed to export patch: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::ApplyPatch { patch_path, as_commit, three_way, index, check_result } => {
                        ui.label(egui::RichText::new("Apply a patch file generated by git format-patch or git diff.").color(text_dim()));
                        ui.add_space(6.0);

                        ui.label("Patch file path:");
                        ui.horizontal(|ui| {
                            let text_resp = ui.add(egui::TextEdit::singleline(patch_path).desired_width(ui.available_width() - 80.0).hint_text("Path to .patch or .diff file"));
                            if focus_now {
                                text_resp.request_focus();
                            }
                            if ui.button("Browse...").clicked() {
                                crate::dialog::spawn_safe_file_dialog(
                                    patch_file_pick_tx.clone(),
                                    Some(PathBuf::from(repo_root)),
                                    "Select Patch File",
                                );
                            }
                        });

                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Application Mode:").strong());
                        ui.horizontal(|ui| {
                            if ui.radio(!*as_commit, "Apply to Working Copy (git apply)").clicked() {
                                *as_commit = false;
                            }
                            if ui.radio(*as_commit, "Apply as Commit (git am)").clicked() {
                                *as_commit = true;
                            }
                        });

                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Options:").strong());
                        ui.checkbox(three_way, "3-Way Merge fallback (--3way)");
                        if !*as_commit {
                            ui.checkbox(index, "Stage changes into index (--index)");
                        }

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let test_enabled = !patch_path.trim().is_empty();
                            if ui.add_enabled(test_enabled, egui::Button::new("Test Patch Cleanliness (apply --check)")).clicked() {
                                let p = std::path::PathBuf::from(patch_path.trim());
                                let root = repo_root.to_string();
                                *check_result = Some(ctrlgit_core::ops::check_patch(&root, &p).map_err(|e| e.to_string()));
                            }
                        });

                        if let Some(res) = check_result {
                            ui.add_space(4.0);
                            match res {
                                Ok(()) => {
                                    ui.label(egui::RichText::new("✓ Patch applies cleanly without conflicts.").color(success()).strong());
                                }
                                Err(err) => {
                                    ui.label(egui::RichText::new(format!("⚠ Patch test failed:
{err}")).color(danger()));
                                }
                            }
                        }

                        let can_apply = !patch_path.trim().is_empty();

                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && can_apply {
                            let p = std::path::PathBuf::from(patch_path.trim());
                            let c = *as_commit;
                            let tw = *three_way;
                            let idx = *index;
                            *run = DialogRun::job(queue(format!("Applying patch from {}", p.display()), None, move |root| {
                                if c {
                                    ctrlgit_core::ops::am_patch(root, &p, tw)
                                } else {
                                    ctrlgit_core::ops::apply_patch(root, &p, tw, idx)
                                }
                                .map_err(|e| format!("Failed to apply patch: {e}"))
                            }));
                            close = true;
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = ui.add_enabled(can_apply, egui::Button::new("Apply Patch"));
                                if btn.clicked() {
                                    let p = std::path::PathBuf::from(patch_path.trim());
                                    let c = *as_commit;
                                    let tw = *three_way;
                                    let idx = *index;
                                    *run = DialogRun::job(queue(format!("Applying patch from {}", p.display()), None, move |root| {
                                        if c {
                                            ctrlgit_core::ops::am_patch(root, &p, tw)
                                        } else {
                                            ctrlgit_core::ops::apply_patch(root, &p, tw, idx)
                                        }
                                        .map_err(|e| format!("Failed to apply patch: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::ExportArchive { tree_ish, output_path, prefix, format_is_tar_gz } => {
                        ui.label(egui::RichText::new("Export repository tree at a specific commit or branch as a compressed archive.").color(text_dim()));
                        ui.add_space(6.0);

                        ui.label("Revision / Tree-ish to archive:");
                        ui.add(egui::TextEdit::singleline(tree_ish).desired_width(f32::INFINITY).hint_text("HEAD, branch name, tag, or commit hash"));

                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Archive Format:").strong());
                        ui.horizontal(|ui| {
                            if ui.radio(!*format_is_tar_gz, "ZIP (.zip)").clicked() {
                                *format_is_tar_gz = false;
                                if output_path.ends_with(".tar.gz") {
                                    *output_path = format!("{}.zip", &output_path[..output_path.len() - 7]);
                                }
                            }
                            if ui.radio(*format_is_tar_gz, "Tarball (.tar.gz)").clicked() {
                                *format_is_tar_gz = true;
                                if output_path.ends_with(".zip") {
                                    *output_path = format!("{}.tar.gz", &output_path[..output_path.len() - 4]);
                                }
                            }
                        });

                        ui.add_space(6.0);
                        ui.label("Archive root prefix (optional):");
                        ui.add(egui::TextEdit::singleline(prefix).desired_width(f32::INFINITY).hint_text("e.g. project-v1.0/"));

                        ui.add_space(6.0);
                        ui.label("Output archive destination path:");
                        ui.horizontal(|ui| {
                            let text_resp = ui.add(egui::TextEdit::singleline(output_path).desired_width(ui.available_width() - 80.0));
                            if focus_now {
                                text_resp.request_focus();
                            }
                            if ui.button("Browse...").clicked() {
                                let default_name = std::path::Path::new(output_path.as_str())
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or(if *format_is_tar_gz { "archive.tar.gz" } else { "archive.zip" });
                                crate::dialog::spawn_safe_save_file_dialog(
                                    patch_file_pick_tx.clone(),
                                    Some(PathBuf::from(repo_root)),
                                    default_name,
                                    "Save Archive File",
                                );
                            }
                        });

                        let can_export = !tree_ish.trim().is_empty() && !output_path.trim().is_empty();

                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && can_export {
                            let t = tree_ish.trim().to_string();
                            let out = output_path.trim().to_string();
                            let pfx = prefix.trim().to_string();
                            let pfx_opt = if pfx.is_empty() { None } else { Some(pfx) };
                            *run = DialogRun::job(queue(format!("Exporting archive to '{out}'"), None, move |root| {
                                ctrlgit_core::ops::export_archive(root, &t, std::path::Path::new(&out), pfx_opt.as_deref())
                                    .map(|p| format!("Exported archive to {}", p.display()))
                                    .map_err(|e| format!("Failed to export archive: {e}"))
                            }));
                            close = true;
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = ui.add_enabled(can_export, egui::Button::new("Export Archive"));
                                if btn.clicked() {
                                    let t = tree_ish.trim().to_string();
                                    let out = output_path.trim().to_string();
                                    let pfx = prefix.trim().to_string();
                                    let pfx_opt = if pfx.is_empty() { None } else { Some(pfx) };
                                    *run = DialogRun::job(queue(format!("Exporting archive to '{out}'"), None, move |root| {
                                        ctrlgit_core::ops::export_archive(root, &t, std::path::Path::new(&out), pfx_opt.as_deref())
                                            .map(|p| format!("Exported archive to {}", p.display()))
                                            .map_err(|e| format!("Failed to export archive: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::PullRequests { filter, state_filter, prs, provider } => {
                        let is_gitlab = *provider == ctrlgit_core::ForgeProvider::GitLab;
                        let item_title = if is_gitlab { "Merge Request" } else { "Pull Request" };
                        // GitLab numbers merge requests `!12`.
                        let sign = if is_gitlab { "!" } else { "#" };
                        let cli_tool = provider.cli_name();

                        ui.horizontal(|ui| {
                            ui.label("Filter:");
                            let filter_resp = ui.add(
                                egui::TextEdit::singleline(filter)
                                    .hint_text("Search by #number, title, author, branch...")
                                    .desired_width(ui.available_width() - 80.0)
                            );
                            if focus_now {
                                filter_resp.request_focus();
                            }
                            if ui.button("Clear").clicked() {
                                filter.clear();
                            }
                        });

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("State:").color(text_dim()).font(font_small()));
                            for state_opt in ["OPEN", "MERGED", "CLOSED", "ALL"] {
                                let is_active = state_filter == state_opt;
                                if ui.selectable_label(is_active, state_opt).clicked() {
                                    *state_filter = state_opt.to_string();
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("↻ Refresh").on_hover_text(format!("Reload {item_title}s from remote")).clicked() {
                                    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("ctrlgit_trigger_pr_refresh"), true));
                                }
                            });
                        });

                        ui.separator();

                        let filter_lower = filter.trim().to_lowercase();
                        let filtered_prs: Vec<_> = prs.iter().filter(|pr| {
                            let matches_state = match state_filter.as_str() {
                                "OPEN" => matches!(pr.state, ctrlgit_core::PullRequestState::Open),
                                "MERGED" => matches!(pr.state, ctrlgit_core::PullRequestState::Merged),
                                "CLOSED" => matches!(pr.state, ctrlgit_core::PullRequestState::Closed),
                                _ => true,
                            };
                            if !matches_state {
                                return false;
                            }
                            if filter_lower.is_empty() {
                                return true;
                            }
                            let num_str = format!("{sign}{}", pr.number);
                            let bare_num = pr.number.to_string();
                            pr.title.to_lowercase().contains(&filter_lower)
                                || pr.author.to_lowercase().contains(&filter_lower)
                                || pr.head_ref.to_lowercase().contains(&filter_lower)
                                || pr.base_ref.to_lowercase().contains(&filter_lower)
                                || num_str.contains(&filter_lower)
                                || bare_num == filter_lower
                        }).collect();

                        if filtered_prs.is_empty() {
                            ui.add_space(20.0);
                            ui.vertical_centered(|ui| {
                                if *provider == ctrlgit_core::ForgeProvider::None {
                                    ui.label(egui::RichText::new("No GitHub or GitLab remote detected for this repository.").color(text_dim()));
                                    ui.label(egui::RichText::new("Configure a GitHub or GitLab remote URL to browse and checkout Pull / Merge Requests.").font(font_small()).color(text_dim()));
                                } else if prs.is_empty() {
                                    ui.label(egui::RichText::new(format!("No {item_title}s found for this repository.")).color(text_dim()));
                                    ui.label(egui::RichText::new(format!("Fetched via `{cli_tool}` CLI or REST API.")).font(font_small()).color(text_dim()));
                                } else {
                                    ui.label(egui::RichText::new(format!("No {item_title}s match the active filter ({state_filter}).")).color(text_dim()));
                                }
                            });
                            ui.add_space(20.0);
                        } else {
                            egui::ScrollArea::vertical()
                                .max_height(340.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for pr in &filtered_prs {
                                        ui.horizontal(|ui| {
                                            let (badge_txt, badge_color) = match pr.state {
                                                ctrlgit_core::PullRequestState::Open => {
                                                    if pr.is_draft {
                                                        ("DRAFT", text_dim())
                                                    } else {
                                                        ("OPEN", success())
                                                    }
                                                }
                                                ctrlgit_core::PullRequestState::Merged => ("MERGED", purple()),
                                                ctrlgit_core::PullRequestState::Closed => ("CLOSED", danger()),
                                            };

                                            ui.label(
                                                egui::RichText::new(format!("[{badge_txt}]"))
                                                    .font(font_small())
                                                    .color(badge_color)
                                                    .strong()
                                            );
                                            ui.label(
                                                egui::RichText::new(format!("{sign}{}", pr.number))
                                                    .font(font_small())
                                                    .color(accent())
                                                    .strong()
                                            );
                                            ui.label(egui::RichText::new(&pr.title).color(text_primary()).strong());

                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if !pr.url.is_empty() {
                                                    // Only a web address: the server chose it.
                                                    if ctrlgit_core::forge::is_web_url(&pr.url)
                                                        && ui.small_button("Web").on_hover_text("Open in Web Browser").clicked()
                                                    {
                                                        crate::external::open(ctx, pr.url.clone(), |error| {
                                                            format!("Could not open the browser: {error}")
                                                        });
                                                    }
                                                    if ui.small_button("Copy").on_hover_text("Copy URL").clicked() {
                                                        ctx.copy_text(pr.url.clone());
                                                        status_update = Some("URL copied to clipboard".to_string());
                                                    }
                                                }
                                                if ui.small_button("Checkout").on_hover_text(format!("Checkout branch '{}'", pr.head_ref)).clicked() {
                                                    let num = pr.number;
                                                    let prov = *provider;
                                                    let head = pr.head_ref.clone();
                                                    *run = DialogRun::job(queue(format!("Checking out {item_title} {sign}{num}"), None, move |root| {
                                                        ctrlgit_core::checkout_pull_request(root, prov, num, Some(&head))
                                                            .map(|msg| format!("Checked out {sign}{num}: {msg}"))
                                                            .map_err(|e| format!("Failed to checkout {sign}{num}: {e}"))
                                                    }));
                                                    close = true;
                                                }
                                            });
                                        });

                                        ui.horizontal(|ui| {
                                            ui.add_space(20.0);
                                            ui.label(
                                                egui::RichText::new(format!("{} -> {}", pr.head_ref, pr.base_ref))
                                                    .font(font_small())
                                                    .monospace()
                                                    .color(text_dim())
                                            );
                                            if !pr.author.is_empty() {
                                                ui.label(
                                                    egui::RichText::new(format!("by {}", pr.author))
                                                        .font(font_small())
                                                        .color(text_dim())
                                                );
                                            }
                                            if !pr.updated_at.is_empty() {
                                                ui.label(
                                                    egui::RichText::new(format!("updated {}", pr.updated_at))
                                                        .font(font_small())
                                                        .color(text_dim())
                                                );
                                            }
                                        });
                                        ui.separator();
                                    }
                                });
                        }

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("Showing {} of {} {item_title}(s)", filtered_prs.len(), prs.len()))
                                    .font(font_small())
                                    .color(text_dim())
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Close").clicked() {
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::LeaveConfirm { target, reasons, running } => {
                        ui.set_min_width(420.0);
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        for reason in reasons.iter() {
                            ui.horizontal(|ui| {
                                let (icon, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                paint_codicon(ui.painter(), icon, Codicon::Warning, warning());
                                ui.add(egui::Label::new(egui::RichText::new(reason.as_str()).color(text_primary())).wrap());
                            });
                            ui.add_space(4.0);
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Stay (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let leave_label = match target {
                                    LeaveTarget::Quit if *running => "Quit now",
                                    LeaveTarget::Quit => "Quit anyway",
                                    LeaveTarget::OpenRepository(_) | LeaveTarget::CloseTab(_) => "Leave anyway",
                                };
                                if ui.add(solid_button(leave_label, Tone::Danger)).clicked() {
                                    *run = Some(DialogRun::Leave { target: target.clone(), wait: false });
                                    close = true;
                                }
                                if *target == LeaveTarget::Quit && *running {
                                    let wait = ui
                                        .add(solid_button("Quit when finished", Tone::Accent))
                                        .on_hover_text("Let the running Git command end, then quit");
                                    if wait.clicked() {
                                        *run = Some(DialogRun::Leave { target: target.clone(), wait: true });
                                        close = true;
                                    }
                                }
                            });
                        });
                    }
                    PromptModal::ConflictResolver {
                        paths,
                        selected_path,
                        versions,
                        draft,
                        error,
                        confirm_abort,
                    } => {
                        let mut choose_side = None;
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(220.0);
                                ui.label(
                                    egui::RichText::new(format!("Unresolved files ({})", paths.len()))
                                        .strong()
                                        .color(warning()),
                                );
                                ui.separator();
                                egui::ScrollArea::vertical()
                                    .max_height(440.0)
                                    .show(ui, |ui| {
                                        for path in paths.iter() {
                                            if ui
                                                .selectable_label(
                                                    selected_path.as_deref() == Some(path.as_str()),
                                                    path,
                                                )
                                                .clicked()
                                            {
                                                *selected_path = Some(path.clone());
                                                match get_conflict_versions(repo_root, path) {
                                                    Ok(new_versions) => {
                                                        *draft = new_versions
                                                            .working
                                                            .clone()
                                                            .unwrap_or_default();
                                                        *versions = Some(new_versions);
                                                        *error = None;
                                                    }
                                                    Err(e) => *error = Some(e.to_string()),
                                                }
                                            }
                                        }
                                    });
                            });
                            ui.separator();
                            ui.vertical(|ui| {
                                ui.set_min_width(560.0);
                                if let (Some(path), Some(file_versions)) =
                                    (selected_path.as_deref(), versions.as_ref())
                                {
                                    ui.label(
                                        egui::RichText::new(path)
                                            .font(font_code())
                                            .strong()
                                            .color(info()),
                                    );
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        if ui.button("Use Current").clicked() {
                                            choose_side = Some(true);
                                        }
                                        if ui.button("Use Incoming").clicked() {
                                            choose_side = Some(false);
                                        }
                                        if ui.button("Open in External Editor").clicked() {
                                            let full_path =
                                                std::path::Path::new(repo_root).join(path);
                                            let full_path = full_path.to_string_lossy();
                                            match ctrlgit_core::open_in_editor(
                                                &full_path,
                                                editor_command,
                                            ) {
                                                Ok(()) => {
                                                    status_update = Some(format!(
                                                        "Opened '{}' in external editor",
                                                        path
                                                    ));
                                                }
                                                Err(e) => *error = Some(e),
                                            }
                                        }
                                    });
                                    ui.columns(2, |columns| {
                                        columns[0].label(
                                            egui::RichText::new("CURRENT (ours)")
                                                .strong()
                                                .color(success()),
                                        );
                                        columns[1].label(
                                            egui::RichText::new("INCOMING (theirs)")
                                                .strong()
                                                .color(info()),
                                        );
                                        let mut current_text = file_versions
                                            .current
                                            .clone()
                                            .unwrap_or_else(|| "(deleted on current side)".into());
                                        let mut incoming_text = file_versions
                                            .incoming
                                            .clone()
                                            .unwrap_or_else(|| "(deleted on incoming side)".into());
                                        columns[0].add_enabled(
                                            false,
                                            egui::TextEdit::multiline(&mut current_text)
                                                .desired_rows(9)
                                                .code_editor()
                                                .desired_width(f32::INFINITY),
                                        );
                                        columns[1].add_enabled(
                                            false,
                                            egui::TextEdit::multiline(&mut incoming_text)
                                                .desired_rows(9)
                                                .code_editor()
                                                .desired_width(f32::INFINITY),
                                        );
                                    });
                                    egui::CollapsingHeader::new("Common ancestor (base)")
                                        .default_open(false)
                                        .show(ui, |ui| {
                                            let mut base_text = file_versions
                                                .base
                                                .clone()
                                                .unwrap_or_else(|| {
                                                    "(no common ancestor version)".into()
                                                });
                                            ui.add_enabled(
                                                false,
                                                egui::TextEdit::multiline(&mut base_text)
                                                    .desired_rows(5)
                                                    .code_editor()
                                                    .desired_width(f32::INFINITY),
                                            );
                                        });
                                    if let Some(message) = file_versions.working_error.as_deref() {
                                        ui.colored_label(warning(), message);
                                    }
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new("Resolution")
                                            .strong()
                                            .color(text_primary()),
                                    );
                                    ui.add(
                                        egui::TextEdit::multiline(draft)
                                            .desired_rows(12)
                                            .code_editor()
                                            .desired_width(f32::INFINITY),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new("All conflicts are resolved.")
                                            .strong()
                                            .color(success()),
                                    );
                                }
                            });
                        });

                        if let (Some(use_current), Some(path)) =
                            (choose_side, selected_path.as_deref())
                        {
                            match resolve_conflict_with_side(repo_root, path, use_current) {
                                Ok(()) => {
                                    status_update = Some(format!(
                                        "Used {} version for '{}'",
                                        if use_current { "current" } else { "incoming" },
                                        path
                                    ));
                                    if let Err(e) = reload_conflict_resolver(
                                        repo_root,
                                        paths,
                                        selected_path,
                                        versions,
                                        draft,
                                        error,
                                    ) {
                                        *error = Some(e);
                                    }
                                }
                                Err(e) => *error = Some(e.to_string()),
                            }
                        }

                        if let Some(message) = error.as_deref() {
                            ui.colored_label(danger(), message);
                        }
                        ui.add_space(8.0);
                        ui.separator();
                        ui.horizontal(|ui| {
                            if let Some(path) = selected_path.clone() {
                                if ui.button("Mark resolved (external editor)").clicked() {
                                    match mark_conflict_resolved(repo_root, &path) {
                                        Ok(()) => {
                                            status_update =
                                                Some(format!("Marked '{}' as resolved", path));
                                            if let Err(e) = reload_conflict_resolver(
                                                repo_root,
                                                paths,
                                                selected_path,
                                                versions,
                                                draft,
                                                error,
                                            ) {
                                                *error = Some(e);
                                            }
                                        }
                                        Err(e) => *error = Some(e.to_string()),
                                    }
                                }
                                if ui.button("Save resolution & stage").clicked() {
                                    match save_conflict_resolution_with(repo_root, &path, draft, line_ending) {
                                        Ok(()) => {
                                            status_update = Some(format!("Resolved '{}'", path));
                                            if let Err(e) = reload_conflict_resolver(
                                                repo_root,
                                                paths,
                                                selected_path,
                                                versions,
                                                draft,
                                                error,
                                            ) {
                                                *error = Some(e);
                                            }
                                        }
                                        Err(e) => *error = Some(e.to_string()),
                                    }
                                }
                            }
                            if active_operation == Some("merge") {
                                if ui
                                    .add_enabled(
                                        paths.is_empty(),
                                        egui::Button::new("Continue merge"),
                                    )
                                    .clicked()
                                {
                                    match merge_continue(repo_root) {
                                        Ok(()) => {
                                            status_update = Some("Merge completed".to_string());
                                            close = true;
                                        }
                                        Err(e) => *error = Some(e.to_string()),
                                    }
                                }
                                if *confirm_abort {
                                    if ui.button("Confirm abort").clicked() {
                                        match merge_abort(repo_root) {
                                            Ok(()) => {
                                                status_update = Some("Merge aborted".to_string());
                                                close = true;
                                            }
                                            Err(e) => *error = Some(e.to_string()),
                                        }
                                    }
                                    if ui.button("Keep merge").clicked() {
                                        *confirm_abort = false;
                                    }
                                } else if ui.button("Abort merge…").clicked() {
                                    *confirm_abort = true;
                                }
                            }
                            if ui.button("Close").clicked() {
                                close = true;
                            }
                        });
                    }
                    PromptModal::DeleteAllBranchesConfirm { commit_hash, branches, force } => {
                        let short_h = commit_hash.char_indices().nth(7).map(|(i, _)| &commit_hash[..i]).unwrap_or(commit_hash);
                        ui.horizontal(|ui| {
                            let (ic_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), ic_rect, Codicon::Warning, warning());
                            ui.label(
                                egui::RichText::new(format!("Delete {} Local Branches on {}", branches.len(), short_h))
                                    .font(font_heading())
                                    .strong()
                                    .color(warning()),
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(egui::RichText::new("The following local branches planted on this commit will be deleted:").font(font_body()));
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                            for b in branches.iter() {
                                ui.label(egui::RichText::new(format!("• {}", b)).font(font_code()).color(accent()));
                            }
                        });
                        ui.add_space(6.0);
                        ui.checkbox(force, "Force delete (-D) unmerged branches");

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_delete = solid_button(format!("Delete All ({} branches)", branches.len()), Tone::Danger);

                                if ui.add(btn_delete).clicked() {
                                    let (branches, force) = (branches.clone(), *force);
                                    *run = DialogRun::job(queue("Deleting branches", None, move |root| {
                                        let mut deleted = 0;
                                        let mut errors = Vec::new();
                                        for b in &branches {
                                            match delete_branch(root, b, force) {
                                                Ok(_) => deleted += 1,
                                                Err(e) => errors.push(format!("{}: {}", b, e)),
                                            }
                                        }
                                        Ok(if errors.is_empty() {
                                            format!("Deleted all {} local branches", deleted)
                                        } else {
                                            format!("Deleted {}/{} branches (errors: {})", deleted, branches.len(), errors.join("; "))
                                        })
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::DeleteAllTagsConfirm { commit_hash, tags } => {
                        let short_h = commit_hash.char_indices().nth(7).map(|(i, _)| &commit_hash[..i]).unwrap_or(commit_hash);
                        ui.horizontal(|ui| {
                            let (ic_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), ic_rect, Codicon::Tag, warning());
                            ui.label(
                                egui::RichText::new(format!("Delete {} Tags on {}", tags.len(), short_h))
                                    .font(font_heading())
                                    .strong()
                                    .color(warning()),
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(egui::RichText::new("The following local tags pointing to this commit will be deleted:").font(font_body()));
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                            for t in tags.iter() {
                                ui.label(egui::RichText::new(format!("🏷 {}", t)).font(font_code()).color(warning()));
                            }
                        });

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_delete = solid_button(format!("Delete All ({} tags)", tags.len()), Tone::Danger);

                                if ui.add(btn_delete).clicked() {
                                    let tags = tags.clone();
                                    *run = DialogRun::job(queue("Deleting tags", None, move |root| {
                                        let mut deleted = 0;
                                        let mut errors = Vec::new();
                                        for t in &tags {
                                            match delete_tag(root, t) {
                                                Ok(_) => deleted += 1,
                                                Err(e) => errors.push(format!("{}: {}", t, e)),
                                            }
                                        }
                                        Ok(if errors.is_empty() {
                                            format!("Deleted all {} tags", deleted)
                                        } else {
                                            format!("Deleted {}/{} tags (errors: {})", deleted, tags.len(), errors.join("; "))
                                        })
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                }
            });
    }

    if let Some(next) = next_modal {
        *modal = Some(next);
    } else if close {
        *modal = None;
    }

    status_update
}
