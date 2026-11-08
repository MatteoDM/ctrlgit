use crossbeam_channel::{Receiver, unbounded};
use ctrlgit_core::config::{ConfigProblem, CtrlGitConfig, HiddenRefs, load_config_checked};
use ctrlgit_core::git::discover::canonical_path;
use ctrlgit_core::git_exec;
use ctrlgit_core::interactive_rebase::{
    RebaseOutcome, branch_rebase_plan, cherry_pick_plan, run_interactive_rebase,
};
use ctrlgit_core::mergetool::{
    MergeToolOutcome, effective_merge_tool, merge_tool_name, run_merge_tool,
};
use ctrlgit_core::ops::*;
use ctrlgit_core::prefetch::{PrefetchTask, prefetch};
use ctrlgit_core::repo::{
    HistoryPage, RefreshCursor, RefreshOutcome, cached_commit_detail, get_commit_detail,
    load_more_history, refresh_repo_state,
};
use ctrlgit_core::types::{
    CommitDetail, DiffSource, FileChange, FileHistoryStart, Filter, RepoState, Row, Scope,
};
use ctrlgit_core::watcher::{WatcherHandle, start_watcher};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::branch_menu::{
    BranchAction, BranchDropMenu, DropAction, DropMenuOutcome, drop_menu_for, paint_drag_ghost,
    render_drop_menu,
};
use crate::buttons::*;
use crate::console::{ConsoleDrawerState, render_console_drawer};
use crate::dialog::{
    spawn_safe_file_dialog, spawn_safe_folder_dialog, spawn_safe_folder_dialog_with_title,
    spawn_safe_save_file_dialog,
};
use crate::graph::{GraphAction, GraphCanvasState, history_range, render_graph_canvas};
use crate::icons::*;
use crate::inspector::blame_view::{
    BlameHeat, TextOptions, TextRequests, render_file_editor_view, render_interactive_blame,
};
use crate::inspector::code_editor::{CodeEditor, EditorAction, render_code_editor};
use crate::inspector::code_view::{CodeViewState, encoding_picker};
use crate::inspector::conflict_merge::{
    ConflictEditorState, ConflictMergeAction, Side, render_conflict_merge,
};
use crate::inspector::diff_view::{
    DiffAction, DiffMode, DiffViewOptions, render_diff_content, render_diff_viewer,
};
use crate::inspector::file_tree::TreeNode;
use crate::inspector::hex_diff::HexDiffUiState;
use crate::inspector::history_view::{
    FileHistoryState, HistoryAction, VIEWED_COMMIT_WAIT, render_file_history,
};
use crate::inspector::image_diff::{
    ImageDiffState, is_image_path, is_raster_image_path, is_svg_path,
};
use crate::inspector::{InspectorAction, InspectorState, MultiCommitDetail, render_inspector};
use crate::modals::{
    AddWorktreeForm, AddWorktreeOutcome, CloneRepoModal, CommandPaletteModal, PaletteAction,
    PaletteCommand, PaletteMode, PreferencesModalState, render_add_worktree,
    render_preferences_modal,
};
use crate::rebase_editor::{
    RebaseEditorAction, RebaseEditorKind, RebaseEditorState, render_rebase_editor,
};
use crate::settings::{SettingsState, render_settings_content, render_settings_sidebar};
use crate::sidebar::{SidebarAction, SidebarState, render_sidebar};
use crate::terminal::{TerminalDrawerState, render_terminal_drawer};
use crate::theme::*;
use crate::toolbar;
use ctrlgit_core::types::FileBlameResult;
use ctrlgit_core::{read_diff_images_raw_bytes, read_file_image_raw_bytes};
use egui::{Align2, CornerRadius, Rect, Sense, Stroke, pos2, vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTab {
    Graph,
    Changes,
    Compare,
    Reflog,
    Settings,
}

/// Height of the title bar's row, which the primary tabs fill.
const TOP_BAR_HEIGHT: f32 = 28.0;
const UI_ZOOM_STEP: f32 = 0.1;
const UI_ZOOM_DEFAULT: f32 = 1.0;

use ctrlgit_core::config::{UI_ZOOM_MAX, UI_ZOOM_MIN};

fn normalize_zoom_factor(zoom: f32) -> f32 {
    let clamped = if zoom.is_finite() {
        zoom.clamp(UI_ZOOM_MIN, UI_ZOOM_MAX)
    } else {
        UI_ZOOM_DEFAULT
    };
    ((clamped * 100.0).round()) / 100.0
}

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

/// (epoch, repository root, refresh result, announce) sent by the background refresh thread.
type RefreshMessage = (u64, String, Option<(RefreshOutcome, RefreshCursor)>, bool);

/// (repository root, `graph_rows_epoch` of the rows continued, commits asked, the page) sent by
/// the thread that loads more commits into the graph.
type MoreCommitsMessage = (String, u64, usize, HistoryPage);

/// The commits loaded each time the graph is scrolled to its end.
const MORE_COMMITS_PAGE: usize = 500;

/// A local Git job (stage, commit, checkout, ...) run on the serial worker. It returns the
/// status message to show, or the error message.
type LocalJob = Box<dyn FnOnce(&str) -> Result<String, String> + Send>;

/// What the UI does after a local Git job succeeds.
pub enum JobFollowUp {
    /// Update submodules if configured, as after any checkout.
    Checkout { target: String },
    /// Reload the diff of the file being edited; close it when nothing is left.
    ReloadDiff {
        file: FileChange,
        source: DiffSource,
    },
    /// A `git branch -d` that fails because the branch isn't merged asks again, offering `-D`.
    DeleteBranch { name: String },
    /// A branch renamed: hidden in the graph, it stays hidden under its new name.
    RenameBranch { old: String, new: String },
    /// A remote renamed: its branches hidden in the graph stay hidden under the new name.
    RenameRemote { old: String, new: String },
    /// An undo that worked can be redone.
    Undone,
    /// A commit: the message box was emptied on click, so a commit git refuses (a hook, no
    /// identity, nothing staged) puts the message back instead of losing it.
    Commit {
        summary: String,
        description: String,
    },
    /// Open this repository: a submodule cloned so that it could be opened.
    OpenRepository { path: String },
    /// An LFS command from the Settings page: the page says how it went and reads the LFS
    /// state again, whether it worked or not.
    LfsSettings(crate::settings::LfsAction),
    /// The identity of the Settings page written: the page says how it went.
    IdentitySettings,
}

/// What a dialog asks the app to run once it closes, so git never runs on the UI thread.
enum DialogRun {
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

/// The AI's answer about the conflicts of a file: the repository, the file, which request it
/// answers and the answer.
pub type AiConflictsAnswer = (
    String,
    String,
    u64,
    Result<Vec<ctrlgit_core::ai::AiResolution>, String>,
);

/// A file's history, or a diff from it, read in the background (`request` drops late ones).
enum HistoryMessage {
    Start {
        request: u64,
        start: ctrlgit_core::types::FileHistoryStart,
    },
    Entries {
        request: u64,
        entries: Vec<ctrlgit_core::types::FileHistoryEntry>,
    },
    Finished {
        request: u64,
        result: Result<(), String>,
    },
    Diff {
        request: u64,
        hash: String,
        result: Result<String, String>,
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

/// A Git job a dialog hands to the app when it closes.
pub struct QueuedJob {
    label: String,
    follow_up: Option<JobFollowUp>,
    job: LocalJob,
}

/// Whether a state read with `read` hides what `wanted` hides: neither hides anything, or both
/// hide the same branches, tags and stashes.
fn same_hidden_refs(read: Option<&Scope>, wanted: Option<&Scope>) -> bool {
    let hidden = |scope: Option<&Scope>| match scope {
        Some(Scope::Muted {
            muted_branches,
            muted_tags,
            muted_stashes,
            hide_tags,
            hide_stashes,
            ..
        }) => {
            let set = |names: &Vec<String>| names.iter().cloned().collect::<HashSet<String>>();
            Some((
                set(muted_branches),
                set(muted_tags),
                set(muted_stashes),
                *hide_tags,
                *hide_stashes,
            ))
        }
        _ => None,
    };
    match (read, wanted) {
        (None, None) => true,
        (Some(_), Some(_)) => hidden(read).is_some() && hidden(read) == hidden(wanted),
        _ => false,
    }
}

fn queue(
    label: impl Into<String>,
    follow_up: Option<JobFollowUp>,
    job: impl FnOnce(&str) -> Result<String, String> + Send + 'static,
) -> Option<QueuedJob> {
    Some(QueuedJob {
        label: label.into(),
        follow_up,
        job: Box::new(job),
    })
}

/// Creates a branch at `at` and checks it out, then updates submodules if configured. With
/// `autostash`, uncommitted changes that would be overwritten move to the new branch through a
/// stash ([`checkout_with_autostash`]).
fn create_branch_job(name: &str, at: &str, autostash: bool) -> Option<QueuedJob> {
    let (name, at) = (name.trim().to_string(), at.to_string());
    let follow_up = Some(JobFollowUp::Checkout {
        target: name.clone(),
    });
    queue(format!("Creating '{name}'"), follow_up, move |root| {
        let create = || create_branch(root, &name, &at, true);
        let note = if autostash {
            checkout_with_autostash(root, &name, create).map(|((), note)| note)
        } else {
            create().map(|()| None)
        }
        .map_err(|e| format!("Error: {e}"))?;
        Ok(match note {
            Some(note) => format!("Created and checked out '{name}'; {note}"),
            None => format!("Created and checked out '{name}'"),
        })
    })
}

/// `git stash push` with the Stash Changes dialog's options, on the local Git worker.
fn stash_save_job(
    message: &str,
    staged_only: bool,
    include_untracked: bool,
    paths: Option<Vec<String>>,
) -> Option<QueuedJob> {
    let message = Some(message.trim().to_string()).filter(|m| !m.is_empty());
    queue("Stashing", None, move |root| {
        let count = paths.as_ref().map(|p| p.len());
        stash_push_with_options(
            root,
            paths.as_deref(),
            staged_only,
            include_untracked,
            message.as_deref(),
        )
        .map(|_| match count {
            Some(n) => format!("Stashed {n} selected file(s)"),
            None => "Saved changes to stash".to_string(),
        })
        .map_err(|e| format!("Stash save failed: {e}"))
    })
}

/// `git branch -d`; see [`JobFollowUp::DeleteBranch`].
fn delete_branch_job(name: &str) -> Option<QueuedJob> {
    let name = name.to_string();
    let follow_up = Some(JobFollowUp::DeleteBranch { name: name.clone() });
    queue(format!("Deleting '{name}'"), follow_up, move |root| {
        delete_branch(root, &name, false)
            .map(|_| format!("Deleted branch '{name}'"))
            .map_err(|e| format!("Failed to delete branch: {e}"))
    })
}

/// (repository root, job result, follow-up) from the local Git worker.
/// What rewording a commit involves, as the reword dialog shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewordScope {
    /// The last commit: only its message changes.
    Head,
    /// An older commit; what the rewrite involves is being read (`git branch -r --contains` can
    /// take seconds on a large repository: off the UI thread).
    Reading,
    /// An older commit, and what the rewrite involves when it could be read.
    Older(Option<RewordImpact>),
}

/// (repository root, commit, what rewording it involves) from the thread that reads it.
type RewordImpactAnswer = (String, String, Option<RewordImpact>);

type TagDetailAnswer = (
    String,
    String,
    Result<ctrlgit_core::types::TagDetail, String>,
);
type LocalJobResult = (String, Result<String, String>, Option<JobFollowUp>);

/// (request id, repository root, commit hash, detail or error) from a background load.
type CommitDetailMessage = (u64, String, String, Result<Option<CommitDetail>, String>);

/// (request id, repository root, file path, diff or error) from a background diff load.
/// A file's diff from the worker: request id, repository, path, the diff, and the encoding it
/// was read in when the user picked one (`None`: as git prints it, UTF-8).
type DiffMessage = (
    u64,
    String,
    String,
    Result<String, DiffFailure>,
    Option<&'static str>,
);

/// Why a diff from the worker isn't shown.
#[derive(Debug)]
pub enum DiffFailure {
    /// Git could not give it.
    Git(String),
    /// It would read this many bytes, over `ops::DIFF_SIZE_LIMIT`: shown only when asked.
    TooLarge(u64),
}

/// (request id, repository root, base, target, changed files or error) from a background read
/// of a multi-commit selection.
type MultiFilesMessage = (u64, String, String, String, Result<Vec<FileChange>, String>);

/// A background read for the Compare tab, tagged with the comparison it belongs to.
enum CompareMessage {
    /// The two sides resolved to commits, and the files changed between them.
    Files {
        epoch: u64,
        root: String,
        result: Result<(String, String, Vec<FileChange>), String>,
    },
    Diff {
        epoch: u64,
        root: String,
        path: String,
        diff: String,
        /// Empty only because its whitespace changes at the ends of lines are hidden.
        whitespace_only: bool,
    },
    /// An image's two versions, small; a side is `None` where the file has no such version.
    Preview {
        epoch: u64,
        root: String,
        path: String,
        old: Option<Result<crate::inspector::image_diff::DecodedPreview, String>>,
        new: Option<Result<crate::inspector::image_diff::DecodedPreview, String>>,
    },
}

/// The diff mode a `ctrlgit.diff.style` value stands for.
fn diff_mode_of(style: &str) -> DiffMode {
    if style == "side-by-side" {
        DiffMode::SideBySide
    } else {
        DiffMode::Unified
    }
}

/// The `ctrlgit.diff.style` value of a diff mode.
fn diff_style_of(mode: DiffMode) -> &'static str {
    match mode {
        DiffMode::SideBySide => "side-by-side",
        DiffMode::Unified => "unified",
    }
}

/// Which view asked for a file's blame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlameTarget {
    /// The file opened from the file browser.
    Editor,
    /// The file whose diff is open.
    Diff,
}

/// (request id, repository root, file path, view, blame or error) from a background blame.
type BlameMessage = (
    u64,
    String,
    String,
    BlameTarget,
    Result<FileBlameResult, String>,
);

/// What a blame is about: a revision, `None` for the working tree, and the file's path there.
type BlameSource = (Option<String>, String);
/// (request id, repository, the bisect view or an error).
type BisectMessage = (
    u64,
    String,
    Result<Option<ctrlgit_core::bisect::BisectView>, String>,
);

/// How many recently left repositories keep their last state for instant switching.
const REPO_CACHE_SIZE: usize = 16;

/// A repository's last state and refresh cursor, kept when switching to another repository
/// (e.g. into a submodule and back) so it can be shown at once and then revalidated.
pub struct CachedRepo {
    pub root: String,
    pub state: RepoState,
    pub cursor: RefreshCursor,
}

/// How long after opening a repository the first background fetch starts.
const FIRST_AUTO_FETCH_DELAY: Duration = Duration::from_secs(3);
/// Slowest periodic refresh while the window is in the background.
const UNFOCUSED_REFRESH_INTERVAL: Duration = Duration::from_secs(30);

/// What the toolbar's Fetch button runs (`ctrlgit.toolbar.fetchAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolbarFetchMode {
    FetchAll,
    Pull,
    PullFfOnly,
    PullRebase,
}

impl ToolbarFetchMode {
    pub const ALL: [ToolbarFetchMode; 4] = [
        ToolbarFetchMode::FetchAll,
        ToolbarFetchMode::Pull,
        ToolbarFetchMode::PullFfOnly,
        ToolbarFetchMode::PullRebase,
    ];

    pub fn from_config(value: &str) -> Self {
        match value {
            "pull" => ToolbarFetchMode::Pull,
            "pullFfOnly" => ToolbarFetchMode::PullFfOnly,
            "pullRebase" => ToolbarFetchMode::PullRebase,
            _ => ToolbarFetchMode::FetchAll,
        }
    }

    pub fn config_value(self) -> &'static str {
        match self {
            ToolbarFetchMode::FetchAll => "fetchAll",
            ToolbarFetchMode::Pull => "pull",
            ToolbarFetchMode::PullFfOnly => "pullFfOnly",
            ToolbarFetchMode::PullRebase => "pullRebase",
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            ToolbarFetchMode::FetchAll => "Fetch All",
            ToolbarFetchMode::Pull => "Pull (as set in Settings)",
            ToolbarFetchMode::PullFfOnly => "Pull (fast-forward only)",
            ToolbarFetchMode::PullRebase => "Pull (rebase)",
        }
    }
}

pub struct CtrlGitApp {
    pub repo_root: String,
    pub repo_state: Option<RepoState>,
    pub commit_limit: usize,
    pub config: CtrlGitConfig,
    pub selected_hashes: HashSet<String>,
    pub commit_detail: Option<CommitDetail>,
    pub multi_commit_detail: Option<MultiCommitDetail>,

    // Tab Navigation & Filtering
    pub active_tab: AppTab,
    pub reflog_state: reflog_view::ReflogState,
    pub search_query: String,
    pub graph_search_open: bool,
    /// The graph search shows only the matching commits, searched by git over the whole
    /// history, instead of highlighting them among the loaded ones.
    pub graph_search_filter: bool,
    /// The loaded commits the graph search found, in graph order, the one it is on, and what
    /// they were found for (query, `graph_rows_epoch`).
    pub graph_search_hits: Vec<String>,
    pub graph_search_current: Option<usize>,
    graph_search_key: Option<(String, u64)>,
    /// Bumped whenever the graph's rows are read again: new rows can match the old ones in
    /// count and first commit while holding other commits (a side branch rewritten).
    graph_rows_epoch: u64,
    pub graph_search_focus: bool,
    /// An optional file or directory path filter for the commit graph.
    pub graph_path_filter: Option<String>,
    /// The branch the graph is in solo mode on, as a full ref (`refs/heads/topic`,
    /// `refs/remotes/origin/topic`).
    pub solo_ref: Option<String>,
    pub muted_branches: HashSet<String>,
    /// The tags hidden one by one; with `hide_tags` (all hidden, as new ones will be), the
    /// ones shown again one by one instead.
    pub muted_tags: HashSet<String>,
    /// The stashes hidden one by one, by commit; with `hide_stashes`, the ones shown again.
    pub muted_stashes: HashSet<String>,
    pub hide_tags: bool,
    pub hide_stashes: bool,
    pub prompt_modal: Option<PromptModal>,
    /// The menu opened where a branch was dropped on another one.
    pub branch_drop_menu: Option<BranchDropMenu>,

    // Compare tab state
    pub compare_base: String,
    pub compare_target: String,
    /// Why the last comparison failed, shown in place of the files.
    pub compare_error: Option<String>,
    pub compare_base_open: bool,
    pub compare_target_open: bool,
    pub compare_files: Vec<FileChange>,
    pub compare_selected_file: Option<FileChange>,
    pub compare_last_key: Option<(String, String)>,
    pub compare_files_filter: String,
    /// Diffs of the files in or near the view, by path (see `compare_view`).
    pub compare_diff_cache: HashMap<String, std::sync::Arc<str>>,
    /// The paths in `compare_diff_cache` whose diff is empty only because its whitespace
    /// changes at the ends of lines are hidden.
    compare_whitespace_only: HashSet<String>,
    /// Bytes of diff text in `compare_diff_cache`.
    compare_diff_bytes: usize,
    compare_tx: crossbeam_channel::Sender<CompareMessage>,
    compare_rx: crossbeam_channel::Receiver<CompareMessage>,
    /// Bumped by every comparison run; answers for an older one are ignored.
    compare_epoch: u64,
    /// Bumped whenever the diffs read so far stop being wanted (a new comparison, another
    /// diff context, the tab left); diffs read for an older one are ignored.
    compare_diff_epoch: u64,
    /// The commits the current comparison's two sides resolved to.
    compare_revs: Option<(String, String)>,
    /// Where each changed file is in `compare_files`.
    compare_index: HashMap<String, usize>,
    /// The changed files of the current comparison are being read.
    pub compare_files_loading: bool,
    /// Diffs waiting to be read or being read for the current comparison.
    compare_diff_pending: HashSet<String>,
    /// Diffs the Compare view wanted while drawing this frame, most wanted first.
    compare_diff_wanted: Vec<String>,
    compare_queue: compare_view::DiffQueue,
    /// The images of the stream, small, near the view; the bytes their textures take; the ones
    /// being read; the ones the view wants, as for the diffs.
    compare_previews: HashMap<String, crate::inspector::image_diff::ImagePreview>,
    compare_preview_bytes: usize,
    compare_preview_pending: HashSet<String>,
    compare_preview_wanted: Vec<String>,
    compare_preview_queue: compare_view::DiffQueue,
    /// The image shown in the image diff in place of the stream.
    pub compare_image: Option<String>,
    /// Heights and scroll position of the stream of diffs.
    compare_stream: compare_view::Stream,
    pub compare_collapsed_files: HashSet<String>,
    /// Folders folded in the changed files tree.
    pub compare_closed_folders: HashSet<String>,
    /// The changed files list, built for the current comparison and filter.
    compare_list: Option<compare_view::FileList>,
    /// The changed files list's scroll offset and height last frame, and whether it should
    /// bring the selected file into view (it was stepped to with the keyboard).
    compare_list_view: (f32, f32),
    compare_list_reveal: bool,
    /// The working-tree file edited in place of the stream (the Compare tab's edit mode).
    pub compare_editing: Option<String>,
    /// Why the file of the edit mode can't be edited, by path: found once, not every frame.
    compare_edit_error: Option<(String, String)>,

    // Editor & Blame State
    pub editor_file_path: Option<String>,
    /// The open file's text, shared so the view takes it each frame without copying it.
    pub editor_file_content: Option<std::sync::Arc<str>>,
    pub editor_blame_result: Option<FileBlameResult>,
    pub editor_blame_active: bool,
    pub editor_edit_mode: bool,
    pub diff_blame_active: bool,
    pub diff_blame_result: Option<FileBlameResult>,
    /// What `diff_blame_result` is, or is being read, about.
    diff_blame_source: Option<BlameSource>,
    /// The diff's file shown whole instead of its changes: editable for a working-tree file,
    /// as committed for a commit's.
    pub diff_file_mode: bool,
    /// Working-tree files open in the editor, by path, with their unsaved edits.
    pub editors: HashMap<String, CodeEditor>,
    /// The committed file the File mode shows: (revision, path, contents or why there are none).
    diff_file_snapshot: Option<(String, String, Result<std::sync::Arc<str>, String>)>,
    /// The caret, selection and search of that read-only file.
    diff_file_view: CodeViewState,
    /// The diff's file shown as its history, and the file view's.
    pub diff_history_active: bool,
    pub editor_history_active: bool,
    /// The history on screen (of the diff's file or of the file view's).
    pub file_history: Option<FileHistoryState>,
    /// The last number given to a reading of a history or of a diff from it, never reused.
    history_requests: u64,
    history_tx: crossbeam_channel::Sender<HistoryMessage>,
    history_rx: crossbeam_channel::Receiver<HistoryMessage>,
    /// The encoding picked for a file in the diff or file view (`encoding::GUESS` to guess
    /// it), by path, for this session; other files read as UTF-8.
    pub file_encodings: HashMap<String, String>,
    /// The encoding the open diff was read in, when one was picked.
    pub diff_encoding: Option<&'static str>,
    /// The open diff, read as UTF-8, has bytes UTF-8 can't read (shown as U+FFFD).
    pub diff_has_invalid_utf8: bool,
    /// Why git could not give the diff of the file named first, shown in the diff panel in place
    /// of "no differences".
    pub diff_error: Option<(String, String)>,
    /// The file named first has a diff too large to read unasked, of this many bytes.
    pub diff_too_large: Option<(String, u64)>,
    /// The files (repository, path) whose large diff the user asked to see anyway.
    large_diffs_shown: HashSet<(String, String)>,
    /// When the open diff is shown without its whitespace-only changes: the diff shown, the
    /// diff as git gave it and where each shown line is in it, so selected lines are staged,
    /// unstaged or discarded from the real diff.
    /// Whether the diff view and the file view were open last frame: when one closes, it
    /// frees its layouts.
    views_open: (bool, bool),
    pub diff_whitespace_hidden: Option<(
        std::sync::Arc<str>,
        std::sync::Arc<str>,
        ctrlgit_core::text_diff::HiddenWhitespaceMap,
    )>,
    /// The caret, the selection and the search of the open file.
    pub editor_view: CodeViewState,
    /// The encoding the open file was read in, and whether it has bytes it can't read.
    pub editor_encoding: &'static str,
    pub editor_has_invalid_text: bool,
    blame_tx: crossbeam_channel::Sender<BlameMessage>,
    blame_rx: crossbeam_channel::Receiver<BlameMessage>,
    /// The bisect view replaces the graph (while a bisect runs; the Graph tab hides it).
    pub bisect_open: bool,
    /// What the bisect view shows, read in the background each time the bisect refs or HEAD
    /// move (`bisect_view_key`).
    pub bisect_view: Option<ctrlgit_core::bisect::BisectView>,
    bisect_view_key: Option<String>,
    bisect_request_id: u64,
    bisect_tx: crossbeam_channel::Sender<BisectMessage>,
    bisect_rx: crossbeam_channel::Receiver<BisectMessage>,
    /// The latest blame requested; older answers are ignored.
    blame_request_id: u64,
    /// `(enabled, -w -M)` from Settings when the blames on screen were requested.
    blame_options: (bool, bool),
    multi_files_tx: crossbeam_channel::Sender<MultiFilesMessage>,
    multi_files_rx: crossbeam_channel::Receiver<MultiFilesMessage>,
    /// The latest multi-commit file list requested; older answers are ignored.
    multi_files_request_id: u64,
    pub blame_jump_commit: Option<String>,

    // View states
    pub graph_state: GraphCanvasState,
    pub sidebar_state: SidebarState,
    pub inspector_state: InspectorState,
    pub inspector_hovered: bool,
    /// The interactive cherry-pick / rebase editor, shown in place of the graph while open.
    pub rebase_editor: Option<RebaseEditorState>,
    pub preferences_modal: PreferencesModalState,
    pub settings_state: SettingsState,
    pub clone_repo_modal: CloneRepoModal,
    pub command_palette: CommandPaletteModal,
    pub console_state: ConsoleDrawerState,
    pub terminal_state: TerminalDrawerState,

    pub status_message: Option<(String, Instant)>,
    pub watcher_tx: crossbeam_channel::Sender<String>,
    pub watcher_rx: Receiver<String>,
    pub _watcher_handle: Option<WatcherHandle>,

    pub is_refreshing: bool,
    pub refresh_epoch: u64,
    pub last_periodic_refresh: Instant,
    pub last_refresh_interval_seconds: u32,
    pub refresh_tx: crossbeam_channel::Sender<RefreshMessage>,
    pub refresh_rx: crossbeam_channel::Receiver<RefreshMessage>,
    /// What the last refresh saw; lets the periodic refresh skip unchanged history.
    pub refresh_cursor: Option<RefreshCursor>,
    /// A full refresh was requested while another refresh was running.
    pub pending_full_refresh: bool,
    pub more_commits_tx: crossbeam_channel::Sender<MoreCommitsMessage>,
    pub more_commits_rx: crossbeam_channel::Receiver<MoreCommitsMessage>,
    /// The `graph_rows_epoch` of the rows more commits are being loaded after; rows read again
    /// since then make the page stale, and another can be asked.
    pub more_commits_epoch: Option<u64>,
    /// Recently left repositories, most recent last.
    pub repo_cache: Vec<CachedRepo>,
    /// How each repository left was looking, by root: its searches, drafts and comparison.
    repo_views: HashMap<String, repo_view::RepoView>,
    /// Open repository paths in window tabs, ordered from left to right.
    pub open_repo_tabs: Vec<String>,

    pub diff_tx: crossbeam_channel::Sender<DiffMessage>,
    pub diff_rx: crossbeam_channel::Receiver<DiffMessage>,
    /// The latest file diff requested; older answers are ignored.
    pub diff_request_id: u64,
    /// The selected file's diff is being loaded; the panel shows a spinner meanwhile.
    pub diff_loading: bool,
    /// A diff request whose empty answer closes the diff panel (after staging selected lines).
    pub diff_close_if_empty: Option<u64>,
    pub image_diff_state: ImageDiffState,
    pub hex_diff_state: HexDiffUiState,
    pub hex_diff_override: Option<bool>,
    /// The diff text last checked for binary content, and the answer (`diff_text_is_binary`).
    binary_diff_seen: std::cell::RefCell<Option<(std::sync::Weak<str>, bool)>>,
    pub active_diff_source: Option<DiffSource>,

    /// Local Git jobs, one worker per repository: one at a time, in click order, so a commit
    /// never runs before the staging clicked just before it; and every write to a repository
    /// (the Git actions too) one at a time (`repo_work`).
    repo_work: repo_work::RepoWork,
    pub local_result_rx: crossbeam_channel::Receiver<LocalJobResult>,
    pub local_jobs_pending: usize,

    pub commit_detail_tx: crossbeam_channel::Sender<CommitDetailMessage>,
    pub commit_detail_rx: crossbeam_channel::Receiver<CommitDetailMessage>,
    pub commit_detail_request_id: u64,
    /// Reads the details of the commit selected, the newest request only (`latest`).
    detail_reader: latest::LatestReader,
    /// Reads the diff of the file selected, the newest request only.
    diff_reader: latest::LatestReader,
    /// The commit whose details are being loaded; the inspector shows a spinner meanwhile.
    pub commit_detail_loading: Option<String>,
    /// Open the first changed file once the loading commit details arrive (double click).
    pub open_first_file_on_detail: bool,
    /// Wakes the window when a background read finishes, instead of waiting for the next poll.
    pub repaint: egui::Context,
    /// Receives what git and ssh ask (credentials, passphrases, unknown hosts).
    askpass: Option<ctrlgit_core::askpass::AskpassServer>,
    /// The question on screen.
    pub askpass_dialog: Option<crate::askpass_dialog::AskpassDialog>,
    /// Graph column widths or visibility changed and are not saved yet.
    graph_columns_unsaved: bool,
    /// "Collapse unchanged regions" as the diffs on screen were read.
    diff_collapse_unchanged: bool,
    pub window_focused: bool,

    /// Results of the external merge tool: the repository, the file and what happened once the
    /// tool closed.
    pub merge_tool_tx:
        crossbeam_channel::Sender<(String, String, Result<MergeToolOutcome, String>)>,
    pub merge_tool_rx:
        crossbeam_channel::Receiver<(String, String, Result<MergeToolOutcome, String>)>,
    pub auto_fetch_tx: crossbeam_channel::Sender<(String, Result<(), String>)>,
    pub auto_fetch_rx: crossbeam_channel::Receiver<(String, Result<(), String>)>,
    pub auto_fetch_running: bool,
    pub next_auto_fetch: Instant,
    /// The last background fetch failed; the error is reported once, not on every retry.
    pub auto_fetch_failing: bool,

    /// Results of `run_git_action_async`: the repository it ran in, its label and outcome.
    pub git_action_tx: crossbeam_channel::Sender<(String, String, Result<(), String>)>,
    pub git_action_rx: crossbeam_channel::Receiver<(String, String, Result<(), String>)>,
    /// The `run_git_action_async` actions running: the repository's root and the action's label.
    /// One at a time per repository.
    pub git_actions: HashMap<String, String>,
    /// Quitting was confirmed: the next close request goes through.
    quit_confirmed: bool,
    /// Quit as soon as no Git command is running any more.
    quit_when_idle: bool,
    /// The commit message edited in the operation panel of a repository left meanwhile, by root:
    /// the operation's key, summary and description, given back on return.
    operation_messages: HashMap<String, (String, String, String)>,
    /// The repositories (by `trust::trust_key`) found this session to run no command of their
    /// own: not looked at again until CtrlGit restarts.
    trust_checked: HashSet<String>,
    /// Key of the conflict step that was already auto-opened, so background refreshes do not
    /// reopen the conflict editor after the user closes it on the same commit.
    last_auto_opened_conflict_key: Option<String>,
    /// Manual sidebar visibility override while the conflict merge editor is open.
    conflict_sidebar_override: Option<bool>,
    /// The sidebar shown or hidden by hand while a file's diff or contents are open.
    code_sidebar_override: Option<bool>,
    /// A file fills the centre and no menu is open: the sidebar steps aside only then, since
    /// a right-click on a file opens it and its menu together, and the layout moving under
    /// the menu would close it.
    code_view_settled: bool,
    /// Set after an Undo; Redo restores it until another Git action runs.
    pub redo_available: bool,
    /// The theme colors last applied, so a theme picked in Settings repaints on the next frame.
    applied_theme: Option<crate::theme::ThemeColors>,
    /// The UI zoom factor last applied, kept in sync with `config.ui_zoom_factor` and `ctx.zoom_factor()`.
    applied_zoom: f32,
    pub status_after_refresh: Option<String>,

    pub folder_pick_tx: crossbeam_channel::Sender<PathBuf>,
    pub folder_pick_rx: crossbeam_channel::Receiver<PathBuf>,

    pub clone_dest_pick_tx: crossbeam_channel::Sender<PathBuf>,
    pub clone_dest_pick_rx: crossbeam_channel::Receiver<PathBuf>,
    pub clone_res_tx: crossbeam_channel::Sender<(Result<String, String>, String)>,
    pub clone_res_rx: crossbeam_channel::Receiver<(Result<String, String>, String)>,
    pub patch_file_pick_tx: crossbeam_channel::Sender<PathBuf>,
    pub patch_file_pick_rx: crossbeam_channel::Receiver<PathBuf>,
    pub export_settings_pick_tx: crossbeam_channel::Sender<PathBuf>,
    pub export_settings_pick_rx: crossbeam_channel::Receiver<PathBuf>,
    pub import_settings_pick_tx: crossbeam_channel::Sender<PathBuf>,
    pub import_settings_pick_rx: crossbeam_channel::Receiver<PathBuf>,
    pub git_executable_pick_tx: crossbeam_channel::Sender<PathBuf>,
    pub git_executable_pick_rx: crossbeam_channel::Receiver<PathBuf>,
    /// The outcome of **Forget Saved Credentials**, from the thread that talks to the keychain.
    credentials_forgotten_tx: crossbeam_channel::Sender<Result<(), String>>,
    credentials_forgotten_rx: crossbeam_channel::Receiver<Result<(), String>>,
    pub pull_requests_tx: crossbeam_channel::Sender<(
        String,
        ctrlgit_core::ForgeProvider,
        Result<Vec<ctrlgit_core::PullRequestItem>, String>,
    )>,
    pub pull_requests_rx: crossbeam_channel::Receiver<(
        String,
        ctrlgit_core::ForgeProvider,
        Result<Vec<ctrlgit_core::PullRequestItem>, String>,
    )>,
    pub ai_generating: bool,
    pub ai_commit_tx: crossbeam_channel::Sender<(String, Result<(String, String), String>)>,
    pub ai_commit_rx: crossbeam_channel::Receiver<(String, Result<(String, String), String>)>,
    /// The AI's answers about the conflicts of a file: the repository, the file and the answer.
    pub ai_conflicts_tx: crossbeam_channel::Sender<AiConflictsAnswer>,
    pub ai_conflicts_rx: crossbeam_channel::Receiver<AiConflictsAnswer>,
    /// The last request about conflicts, so that a late answer is not taken for the next one's.
    ai_conflicts_request: u64,
    /// The file to save as soon as the merge tool draws, the user having agreed.
    merge_save_queued: Option<String>,
    /// Signatures of the graph's rows on screen, checked on a thread (`ops::signature_statuses`):
    /// the repository, the hashes asked and what git answered.
    signature_tx: crossbeam_channel::Sender<SignatureAnswer>,
    signature_rx: crossbeam_channel::Receiver<SignatureAnswer>,
    signature_in_flight: bool,
    /// The server's Git LFS locks (`git lfs locks`), read on a thread for the locks dialog.
    lfs_locks_tx:
        crossbeam_channel::Sender<(String, Result<Vec<ctrlgit_core::ops::LfsLock>, String>)>,
    lfs_locks_rx:
        crossbeam_channel::Receiver<(String, Result<Vec<ctrlgit_core::ops::LfsLock>, String>)>,
    /// A tag's details for the Tag Details dialog, read on a thread (`git verify-tag` runs gpg,
    /// which may ask a keyserver): the repository, the tag and what was read.
    tag_detail_tx: crossbeam_channel::Sender<TagDetailAnswer>,
    tag_detail_rx: crossbeam_channel::Receiver<TagDetailAnswer>,
    reword_impact_tx: crossbeam_channel::Sender<RewordImpactAnswer>,
    reword_impact_rx: crossbeam_channel::Receiver<RewordImpactAnswer>,
}

type SignatureAnswer = (
    String,
    Vec<String>,
    Result<Vec<(String, ctrlgit_core::types::SignatureStatus)>, String>,
);

pub use ctrlgit_core::CommitSearchQuery;

impl CtrlGitApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_repo: Option<PathBuf>) -> Self {
        let (config, problem) = load_config_checked();
        let mut app = Self::from_context(&cc.egui_ctx, initial_repo, config);
        if let Some(problem) = problem {
            app.set_status(config_problem_message(&problem));
        }
        // git and ssh ask their questions by running this executable (apps/ctrlgit/src/main.rs).
        // Only here: in tests the executable is the test binary.
        if let Some(server) = app.askpass.as_ref() {
            server.set_program(std::env::current_exe().ok());
        }
        app
    }

    fn from_context(
        ctx: &egui::Context,
        initial_repo: Option<PathBuf>,
        config: CtrlGitConfig,
    ) -> Self {
        configure_theme(ctx);
        // Before the first refresh below, so it already runs the chosen git and reader.
        ctrlgit_core::git::exec::set_git_executable(config.custom_git_executable());
        ctrlgit_core::git::inproc::set_enabled(config.git_in_process_reads);
        ctrlgit_core::git::exec::set_skip_hooks_when_replaying(
            config.git_skip_hooks_when_replaying,
        );
        ctrlgit_core::askpass::set_save_credentials(config.git_save_credentials);
        let initial_zoom = normalize_zoom_factor(config.ui_zoom_factor);
        crate::theme::apply_zoom(ctx, initial_zoom);
        let limit = config.initial_load_commits as usize;

        let root_str = initial_repo
            .as_ref()
            .and_then(|p| canonical_path(p).ok())
            .map(|p| p.to_string_lossy().to_string())
            .or_else(|| last_opened_repo(&config))
            .unwrap_or_else(|| {
                std::env::current_dir()
                    .map(|d| d.to_string_lossy().to_string())
                    .unwrap_or_default()
            });

        let open_repo_tabs = if !root_str.is_empty() {
            vec![root_str.clone()]
        } else {
            Vec::new()
        };
        let mut config = config;
        let blame_options = (
            config.blame_enabled,
            config.blame_ignore_whitespace_and_moves,
        );
        let diff_collapse_unchanged = config.flow_diff_collapse_unchanged;
        set_collapse_unchanged(diff_collapse_unchanged);
        if std::path::Path::new(&root_str).join(".git").exists() {
            config.last_opened_repo = Some(root_str.clone());
        }

        let (tx, rx) = unbounded();
        let watcher_handle = if !root_str.is_empty() {
            start_watcher(&root_str, tx.clone()).ok()
        } else {
            None
        };

        let (refresh_tx, refresh_rx) = unbounded();
        let (more_commits_tx, more_commits_rx) = unbounded();
        let (auto_fetch_tx, auto_fetch_rx) = unbounded();
        let (merge_tool_tx, merge_tool_rx) = unbounded();
        let (diff_tx, diff_rx) = unbounded();
        let (blame_tx, blame_rx) = unbounded();
        let (history_tx, history_rx) = unbounded();
        let (bisect_tx, bisect_rx) = unbounded();
        let (multi_files_tx, multi_files_rx) = unbounded();
        let (compare_tx, compare_rx) = unbounded();
        let (commit_detail_tx, commit_detail_rx) = unbounded();
        let (local_result_tx, local_result_rx) = unbounded::<LocalJobResult>();
        let (git_action_tx, git_action_rx) = unbounded();
        let (folder_pick_tx, folder_pick_rx) = unbounded();
        let (clone_dest_pick_tx, clone_dest_pick_rx) = unbounded();
        let (clone_res_tx, clone_res_rx) = unbounded();
        let (patch_file_pick_tx, patch_file_pick_rx) = unbounded();
        let (export_settings_pick_tx, export_settings_pick_rx) = unbounded();
        let (import_settings_pick_tx, import_settings_pick_rx) = unbounded();
        let (git_executable_pick_tx, git_executable_pick_rx) = unbounded();
        let (credentials_forgotten_tx, credentials_forgotten_rx) = unbounded();
        let (pull_requests_tx, pull_requests_rx) = unbounded();
        let (ai_commit_tx, ai_commit_rx) = unbounded();
        let (ai_conflicts_tx, ai_conflicts_rx) = unbounded();
        let (signature_tx, signature_rx) = unbounded();
        let (lfs_locks_tx, lfs_locks_rx) = unbounded();
        let (tag_detail_tx, tag_detail_rx) = unbounded();
        let (reword_impact_tx, reword_impact_rx) = unbounded();

        let clone_dir = if !config.clone_default_folder.trim().is_empty() {
            Some(PathBuf::from(config.clone_default_folder.trim()))
        } else {
            initial_repo.clone()
        };
        let clone_repo_modal = CloneRepoModal::new(clone_dir, config.clone_recurse_submodules);

        let graph_state = GraphCanvasState {
            custom_graph_width: config.graph_width,
            refs_width: config.refs_width,
            show_refs: config.show_refs,
            author_width: config.author_width,
            date_width: config.date_width,
            sha_width: config.sha_width,
            show_author: config.show_author,
            show_date: config.show_date,
            show_sha: config.show_sha,
            date_format: config.graph_date_format.clone(),
            time_format: config.graph_time_format.clone(),
            ..Default::default()
        };

        // The questions of git and ssh (passwords, passphrases, unknown hosts) come to this
        // window, on this thread: a git started here is never let ask.
        let askpass = {
            let ctx = ctx.clone();
            ctrlgit_core::askpass::AskpassServer::start(None, move || ctx.request_repaint())
        }
        .map_err(|error| log::warn!("Git and SSH cannot ask for credentials: {error}"))
        .ok();

        let sidebar_state = SidebarState::with_saved_sections(&config);
        let initial_refresh_interval = config.repository_refresh_interval_seconds;
        let mut app = Self {
            repo_root: root_str.clone(),
            repo_state: None,
            commit_limit: limit,
            config,
            selected_hashes: HashSet::new(),
            commit_detail: None,
            multi_commit_detail: None,

            active_tab: AppTab::Graph,
            reflog_state: reflog_view::ReflogState::default(),
            search_query: String::new(),
            graph_search_open: false,
            graph_search_filter: false,
            graph_search_hits: Vec::new(),
            graph_search_current: None,
            graph_search_key: None,
            graph_rows_epoch: 0,
            graph_search_focus: false,
            graph_path_filter: None,
            solo_ref: None,
            muted_branches: HashSet::new(),
            muted_tags: HashSet::new(),
            muted_stashes: HashSet::new(),
            hide_tags: false,
            hide_stashes: false,
            prompt_modal: None,
            branch_drop_menu: None,
            askpass,
            askpass_dialog: None,

            compare_base: repo_view::DEFAULT_COMPARE_BASE.to_string(),
            compare_target: repo_view::DEFAULT_COMPARE_TARGET.to_string(),
            compare_error: None,
            compare_base_open: false,
            compare_target_open: false,
            compare_files: Vec::new(),
            compare_selected_file: None,
            compare_last_key: None,
            compare_files_filter: String::new(),
            compare_diff_cache: HashMap::new(),
            compare_whitespace_only: HashSet::new(),
            compare_diff_bytes: 0,
            compare_queue: compare_view::DiffQueue::for_diffs(compare_tx.clone(), ctx.clone()),
            compare_previews: HashMap::new(),
            compare_preview_bytes: 0,
            compare_preview_pending: HashSet::new(),
            compare_preview_wanted: Vec::new(),
            compare_preview_queue: compare_view::DiffQueue::for_previews(
                compare_tx.clone(),
                ctx.clone(),
            ),
            compare_image: None,
            compare_tx,
            compare_rx,
            compare_epoch: 0,
            compare_diff_epoch: 0,
            compare_revs: None,
            compare_index: HashMap::new(),
            compare_files_loading: false,
            compare_diff_pending: HashSet::new(),
            compare_diff_wanted: Vec::new(),
            compare_stream: compare_view::Stream::default(),
            compare_collapsed_files: HashSet::new(),
            compare_closed_folders: HashSet::new(),
            compare_list: None,
            compare_list_view: (0.0, 0.0),
            compare_list_reveal: false,
            compare_editing: None,
            compare_edit_error: None,

            editor_file_path: None,
            editor_file_content: None,
            editor_blame_result: None,
            editor_blame_active: false,
            editor_edit_mode: false,
            diff_blame_active: false,
            diff_file_mode: false,
            editors: HashMap::new(),
            diff_file_snapshot: None,
            diff_file_view: CodeViewState::default(),
            diff_history_active: false,
            editor_history_active: false,
            file_history: None,
            history_requests: 0,
            history_tx,
            history_rx,
            diff_blame_result: None,
            diff_blame_source: None,
            file_encodings: HashMap::new(),
            diff_encoding: None,
            diff_has_invalid_utf8: false,
            diff_error: None,
            diff_too_large: None,
            large_diffs_shown: HashSet::new(),
            diff_whitespace_hidden: None,
            views_open: (false, false),
            editor_view: CodeViewState::default(),
            editor_encoding: ctrlgit_core::encoding::UTF8,
            editor_has_invalid_text: false,
            blame_tx,
            blame_rx,
            bisect_open: false,
            bisect_view: None,
            bisect_view_key: None,
            bisect_request_id: 0,
            bisect_tx,
            bisect_rx,
            blame_request_id: 0,
            blame_options,
            multi_files_tx,
            multi_files_rx,
            multi_files_request_id: 0,
            blame_jump_commit: None,

            graph_state,
            sidebar_state,
            inspector_state: InspectorState::default(),
            inspector_hovered: false,
            rebase_editor: None,
            preferences_modal: PreferencesModalState::default(),
            settings_state: SettingsState::default(),
            clone_repo_modal,
            command_palette: CommandPaletteModal::default(),
            console_state: ConsoleDrawerState::default(),
            terminal_state: TerminalDrawerState::default(),

            status_message: None,
            watcher_tx: tx,
            watcher_rx: rx,
            _watcher_handle: watcher_handle,

            is_refreshing: false,
            refresh_epoch: 0,
            last_periodic_refresh: Instant::now(),
            last_refresh_interval_seconds: initial_refresh_interval,
            refresh_tx,
            refresh_rx,
            refresh_cursor: None,
            pending_full_refresh: false,
            more_commits_tx,
            more_commits_rx,
            more_commits_epoch: None,
            repo_cache: Vec::new(),
            repo_views: HashMap::new(),
            open_repo_tabs,
            diff_tx,
            diff_rx,
            diff_request_id: 0,
            diff_loading: false,
            diff_close_if_empty: None,
            image_diff_state: ImageDiffState::default(),
            hex_diff_state: HexDiffUiState::default(),
            hex_diff_override: None,
            binary_diff_seen: Default::default(),
            active_diff_source: None,
            repo_work: repo_work::RepoWork::new(local_result_tx, ctx.clone()),
            local_result_rx,
            local_jobs_pending: 0,
            commit_detail_tx,
            commit_detail_rx,
            commit_detail_request_id: 0,
            detail_reader: latest::LatestReader::new("ctrlgit-commit-detail"),
            diff_reader: latest::LatestReader::new("ctrlgit-diff"),
            commit_detail_loading: None,
            open_first_file_on_detail: false,
            repaint: ctx.clone(),
            graph_columns_unsaved: false,
            diff_collapse_unchanged,
            window_focused: true,
            auto_fetch_tx,
            auto_fetch_rx,
            merge_tool_tx,
            merge_tool_rx,
            auto_fetch_running: false,
            next_auto_fetch: Instant::now() + FIRST_AUTO_FETCH_DELAY,
            auto_fetch_failing: false,
            git_action_tx,
            git_action_rx,
            git_actions: HashMap::new(),
            quit_confirmed: false,
            quit_when_idle: false,
            operation_messages: HashMap::new(),
            trust_checked: HashSet::new(),
            last_auto_opened_conflict_key: None,
            conflict_sidebar_override: None,
            code_sidebar_override: None,
            code_view_settled: false,
            redo_available: false,
            applied_theme: None,
            applied_zoom: initial_zoom,
            status_after_refresh: None,

            folder_pick_tx,
            folder_pick_rx,
            clone_dest_pick_tx,
            clone_dest_pick_rx,
            clone_res_tx,
            clone_res_rx,
            patch_file_pick_tx,
            patch_file_pick_rx,
            export_settings_pick_tx,
            export_settings_pick_rx,
            import_settings_pick_tx,
            import_settings_pick_rx,
            git_executable_pick_tx,
            git_executable_pick_rx,
            credentials_forgotten_tx,
            credentials_forgotten_rx,
            pull_requests_tx,
            pull_requests_rx,
            ai_generating: false,
            ai_commit_tx,
            ai_commit_rx,
            ai_conflicts_tx,
            ai_conflicts_rx,
            ai_conflicts_request: 0,
            merge_save_queued: None,
            signature_tx,
            signature_rx,
            signature_in_flight: false,
            lfs_locks_tx,
            lfs_locks_rx,
            tag_detail_tx,
            tag_detail_rx,
            reword_impact_tx,
            reword_impact_rx,
        };

        // A repository that runs commands of its own opens once the user trusts it.
        if !root_str.is_empty()
            && let Some(ask) = app.trust_needed(&root_str)
        {
            app.repo_root.clear();
            app.open_repo_tabs.clear();
            app.prompt_modal = Some(ask);
        } else if !root_str.is_empty() {
            app.inspector_state.gpg_sign = ctrlgit_core::ops::is_commit_gpgsign_enabled(&root_str);
            app.inspector_state.gpg_sign_toggled = false;
            app.restore_hidden_refs();
            app.refresh_state();
        }

        app
    }

    pub fn trigger_ai_commit_generation(&mut self) {
        if self.repo_root.is_empty() {
            self.set_status("No repository open to generate commit message");
            return;
        }
        let root = self.repo_root.clone();

        if self.ai_generating {
            self.set_status("AI commit generation already in progress...");
            return;
        }

        let recipient = match ctrlgit_core::ai::ai_recipient(&self.config.ai) {
            Ok(recipient) => recipient,
            Err(error) => {
                self.set_status(format!("AI generation not started: {error}"));
                return;
            }
        };

        self.ai_generating = true;
        let tools = if recipient.caution().is_some() {
            ", which keeps web search and subagents,"
        } else {
            ""
        };
        self.set_status(format!(
            "✨ Sending the changes to {}{tools} for a commit message...",
            recipient.describe(&self.config.ai)
        ));

        let tx = self.ai_commit_tx.clone();
        let ai_config = self.config.ai.clone();
        let repaint = self.repaint.clone();
        std::thread::spawn(move || {
            let res = ctrlgit_core::ai::generate_ai_commit_message_from_repo(
                &root, &ai_config, recipient,
            );
            let _ = tx.send((root, res));
            repaint.request_repaint();
        });
    }

    /// Asks before anything leaves the machine, every time and for this file alone. What the
    /// answer to that sends is built here, so that what is shown is exactly what goes.
    fn confirm_conflicts_for_ai(&mut self, again: Option<usize>) {
        let Some(editor) = self.inspector_state.conflict_editor.as_ref() else {
            return;
        };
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
            Ok(send) => {
                let requests = send.batches.len();
                let mut text = Vec::new();
                for (index, request) in send.texts().iter().enumerate() {
                    if requests > 1 {
                        text.push(format!("--- Request {} of {requests} ---", index + 1));
                    }
                    text.extend(request.lines().map(str::to_string));
                }
                self.prompt_modal = Some(PromptModal::ResolveWithAi {
                    send: Box::new(send),
                    text,
                    show_text: false,
                });
            }
            Err(error) => self.set_status(format!("AI resolution not started: {error}")),
        }
    }

    /// Sends what the user agreed to on a thread of its own, if that file is still open.
    fn send_conflicts_to_ai(&mut self, send: Box<ctrlgit_core::ai::AiConflictSend>) {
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
            self.repo_root.clone(),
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
    fn take_ai_conflicts_answer(&mut self, (root, path, id, answer): AiConflictsAnswer) {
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

    /// File > Open Repository (Ctrl+O): the system's folder dialog, from the folder that holds
    /// the open repository, where its neighbours are. The pick arrives on `folder_pick_rx`.
    pub fn open_repository_dialog(&mut self) {
        let start = std::path::Path::new(&self.repo_root)
            .parent()
            .filter(|parent| parent.is_dir())
            .map(std::path::Path::to_path_buf)
            .or_else(|| self.default_clone_dir());
        spawn_safe_folder_dialog(self.folder_pick_tx.clone(), start);
    }

    /// File > Clone Repository (Ctrl+Shift+O).
    pub fn open_clone_dialog(&mut self) {
        let was_cloning = self.clone_repo_modal.is_cloning;
        let default_dir = self.default_clone_dir();
        self.clone_repo_modal.open(default_dir);
        if !was_cloning {
            // The Settings default, as it is now (the modal outlives a change to it).
            self.clone_repo_modal.recurse_submodules = self.config.clone_recurse_submodules;
        }
    }

    /// A folder picked in the system dialog to open: the repository it is in (a subfolder of
    /// a repository opens that repository), or a message when it is in none.
    fn open_picked_folder(&mut self, path: &std::path::Path) {
        match ctrlgit_core::git::discover::find_repo_root(path) {
            Some(root) => self.open_repository(root.to_string_lossy().to_string()),
            None => self.set_status(format!("{} is not a Git repository", path.display())),
        }
    }

    pub fn default_clone_dir(&self) -> Option<PathBuf> {
        if !self.config.clone_default_folder.trim().is_empty() {
            let p = PathBuf::from(self.config.clone_default_folder.trim());
            if p.is_dir() {
                return Some(p);
            }
        }
        if !self.repo_root.is_empty()
            && let Some(parent) = std::path::Path::new(&self.repo_root).parent()
            && parent.is_dir()
        {
            return Some(parent.to_path_buf());
        }
        std::env::current_dir().ok()
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), Instant::now()));
    }

    /// The pull mode, autostash and Auto-Prune chosen in Settings, used by every Pull but the
    /// toolbar's explicit choices of mode.
    fn configured_pull(&self) -> (PullMode, PullOptions) {
        let options = PullOptions {
            autostash: self.config.pull_autostash,
            prune: self.config.fetch_auto_prune,
        };
        (PullMode::from_setting(&self.config.pull_mode), options)
    }

    /// The File mode of the diff: the working-tree file in the editor, or the file as the
    /// commit (or comparison) shown has it, read-only.
    fn render_editor_file_body(&mut self, ui: &mut egui::Ui, file_path: &str) {
        if !self.editors.contains_key(file_path) {
            match CodeEditor::open(&self.repo_root, file_path) {
                Ok(mut editor) => {
                    let target_line = self
                        .editor_view
                        .selection
                        .map(|s| s.caret.line as usize + 1);
                    if let Some(line) = target_line {
                        editor.pending_scroll_line = Some(line);
                    }
                    self.editors.insert(file_path.to_string(), editor);
                }
                Err(error) => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(40.0);
                        ui.label(
                            egui::RichText::new(&error)
                                .font(font_body())
                                .color(text_muted()),
                        );
                    });
                    return;
                }
            }
        }
        let Some(editor) = self.editors.get_mut(file_path) else {
            return;
        };
        if render_code_editor(ui, editor, self.config.diff_word_wrap) == Some(EditorAction::Save) {
            self.save_editor_file(file_path);
        }
    }

    pub fn save_editor_file(&mut self, file_path: &str) {
        let Some(editor) = self.editors.get_mut(file_path) else {
            return;
        };
        match editor.save(&self.repo_root) {
            Ok(()) => {
                self.set_status(format!("Saved '{}'", file_path));
                self.load_editor_file(file_path);
                self.refresh_state();
                self.reload_open_diff();
            }
            Err(error) => self.set_status(error),
        }
    }

    /// The revision and path of `file` as the selected commits have it: the version before them
    /// for a file they deleted. `None` with no commit selected.
    fn committed_version(&self, file: &FileChange) -> Option<(String, String)> {
        let deleted = file.status.contains('D');
        let rev = if let Some(md) = self.multi_commit_detail.as_ref() {
            if deleted {
                md.base.clone()
            } else {
                md.target.clone()
            }
        } else {
            let detail = self.commit_detail.as_ref()?;
            match detail.diff_source_for(file) {
                DiffSource::Commit { hash, parent } => {
                    if deleted {
                        parent.unwrap_or(hash)
                    } else {
                        hash
                    }
                }
                _ => detail.hash.clone(),
            }
        };
        let path = if deleted {
            file.old_path.clone().unwrap_or_else(|| file.path.clone())
        } else {
            file.path.clone()
        };
        Some((rev, path))
    }

    fn render_diff_file(&mut self, ui: &mut egui::Ui, file: &FileChange) {
        let message = |ui: &mut egui::Ui, text: &str| {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label(
                    egui::RichText::new(text)
                        .font(font_body())
                        .color(text_muted()),
                );
            });
        };
        if self.inspector_state.is_working_tree {
            if !self.editors.contains_key(&file.path) {
                match CodeEditor::open(&self.repo_root, &file.path) {
                    Ok(mut editor) => {
                        let target_line = self
                            .inspector_state
                            .diff_selection
                            .target_file_line()
                            .or_else(|| {
                                self.diff_file_view
                                    .selection
                                    .map(|s| s.caret.line as usize + 1)
                            });
                        if let Some(line) = target_line {
                            editor.pending_scroll_line = Some(line);
                        }
                        self.editors.insert(file.path.clone(), editor);
                    }
                    Err(_) if file.status.contains('D') => {
                        return message(ui, "The file is deleted in the working tree.");
                    }
                    Err(error) => return message(ui, &error),
                }
            }
            let Some(editor) = self.editors.get_mut(&file.path) else {
                return;
            };
            if render_code_editor(ui, editor, self.config.diff_word_wrap)
                == Some(EditorAction::Save)
            {
                match editor.save(&self.repo_root) {
                    Ok(()) => {
                        self.set_status(format!("Saved '{}'", file.path));
                        self.refresh_state();
                        self.reload_open_diff();
                    }
                    Err(error) => self.set_status(error),
                }
            }
            return;
        }
        let Some((rev, path)) = self.committed_version(file) else {
            return message(ui, "No commit is selected.");
        };
        if !self
            .diff_file_snapshot
            .as_ref()
            .is_some_and(|(r, p, _)| *r == rev && *p == path)
        {
            let contents = ctrlgit_core::ops::file_at_revision(&self.repo_root, &rev, &path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| {
                    String::from_utf8(bytes).map_err(|_| "This file is not UTF-8 text.".to_string())
                })
                .map(std::sync::Arc::from);
            self.diff_file_view = CodeViewState::default();
            self.diff_file_snapshot = Some((rev.clone(), path.clone(), contents));
        }
        if let Some((_, path, contents)) = self.diff_file_snapshot.as_ref() {
            match contents {
                Ok(contents) => {
                    let contents = contents.clone();
                    crate::inspector::blame_view::render_clean_code(
                        ui,
                        path,
                        &contents,
                        self.config.diff_word_wrap,
                        &mut self.diff_file_view,
                    );
                }
                Err(error) => message(ui, error),
            }
        }
    }

    /// Visual image diffing for images (PNG, JPG, WebP, GIF, BMP, ICO, SVG).
    fn render_image_diff(&mut self, ui: &mut egui::Ui, file: &FileChange) {
        let diff_source = self.current_diff_source_for(file);
        let commit_hash = match &diff_source {
            DiffSource::Commit { hash, .. } => hash.clone(),
            DiffSource::Compare { from, to } => format!("{from}..{to}"),
            _ => String::new(),
        };

        let key = format!(
            "{}:{}:{}:{}:{:?}:{}",
            self.repo_root,
            file.path,
            file.status,
            commit_hash,
            diff_source,
            self.inspector_state.is_staged
        );

        if !self.image_diff_state.is_for(&key) {
            let (root, file_change) = (self.repo_root.clone(), file.clone());
            self.image_diff_state
                .load(ui.ctx(), key, is_svg_path(&file.path), move || {
                    read_diff_images_raw_bytes(&root, &diff_source, &file_change)
                });
        }

        self.image_diff_state.render(ui, &file.path);
    }

    /// The image of the file view, read again when the file is ([`Self::load_editor_file`]).
    fn render_file_image(&mut self, ui: &mut egui::Ui, path: &str) {
        let key = format!("file:{}:{}", self.repo_root, path);
        if !self.image_diff_state.is_for(&key) {
            let (root, file) = (self.repo_root.clone(), path.to_string());
            self.image_diff_state
                .load(ui.ctx(), key, is_svg_path(path), move || {
                    (None, read_file_image_raw_bytes(&root, &file))
                });
        }
        self.image_diff_state.render_single(ui);
    }

    /// Returns true if hex diff viewer should be displayed for this file change.
    pub fn is_hex_diff_active(&self, diff: &std::sync::Arc<str>, path: &str) -> bool {
        if is_image_path(path) {
            return false;
        }
        if let Some(forced) = self.hex_diff_override {
            return forced;
        }
        ctrlgit_core::is_binary_path(path) || self.diff_text_is_binary(diff)
    }

    /// Whether `diff`'s text says a binary file or a Git LFS pointer. Decided once per text:
    /// the check reads all of it (3.4 ms on a 100 000-line diff) and the diff panel asks up to
    /// three times a frame. The `Weak` keeps the text's address from going to another text.
    fn diff_text_is_binary(&self, diff: &std::sync::Arc<str>) -> bool {
        let mut seen = self.binary_diff_seen.borrow_mut();
        if let Some((text, binary)) = seen.as_ref()
            && std::ptr::addr_eq(text.as_ptr(), std::sync::Arc::as_ptr(diff))
        {
            return *binary;
        }
        let binary =
            ctrlgit_core::is_binary_diff_text(diff) || ctrlgit_core::is_lfs_pointer_diff(diff);
        *seen = Some((std::sync::Arc::downgrade(diff), binary));
        binary
    }

    /// Hex dump diffing for binary files (and text files when Hex view is forced).
    fn render_hex_diff(&mut self, ui: &mut egui::Ui, file: &FileChange) {
        let diff_source = self.current_diff_source_for(file);
        let commit_hash = match &diff_source {
            DiffSource::Commit { hash, .. } => hash.clone(),
            DiffSource::Compare { from, to } => format!("{from}..{to}"),
            _ => String::new(),
        };

        let key = format!(
            "{}:{}:{}:{}:{:?}:{}",
            self.repo_root,
            file.path,
            file.status,
            commit_hash,
            diff_source,
            self.inspector_state.is_staged
        );

        if !self.hex_diff_state.is_for(&key) {
            let (root, file_change) = (self.repo_root.clone(), file.clone());
            self.hex_diff_state.load(ui.ctx(), key, move || {
                read_diff_images_raw_bytes(&root, &diff_source, &file_change)
            });
        }

        let is_split = self.inspector_state.diff_mode == DiffMode::SideBySide;
        self.hex_diff_state.render(ui, &file.path, is_split);
    }

    /// Determines the active or inferred DiffSource for a given file change.
    pub fn current_diff_source_for(&self, file: &FileChange) -> DiffSource {
        if let Some(ref src) = self.active_diff_source {
            return src.clone();
        }
        if let Some(ref md) = self.multi_commit_detail {
            DiffSource::Compare {
                from: md.base.clone(),
                to: md.target.clone(),
            }
        } else if let Some(ref d) = self.commit_detail {
            d.diff_source_for(file)
        } else if self.inspector_state.is_staged {
            DiffSource::Staged
        } else {
            DiffSource::Unstaged
        }
    }

    pub fn open_export_commit_patch_prompt(&mut self, rev: &str, subject: &str) {
        let clean_slug: String = subject
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let slug = clean_slug.trim_matches('_');
        let short = &rev[..rev.len().min(7)];
        let default_file = if slug.is_empty() {
            format!("{short}.patch")
        } else {
            format!("{short}-{slug}.patch")
        };
        let output_path = PathBuf::from(&self.repo_root)
            .join(default_file)
            .to_string_lossy()
            .to_string();
        self.prompt_modal = Some(PromptModal::ExportPatch {
            rev: rev.to_string(),
            description: format!("Commit {short} ({subject})"),
            output_path,
        });
    }

    pub fn open_export_working_patch_prompt(&mut self, staged: bool) {
        let default_file = if staged {
            "staged.patch"
        } else {
            "working.patch"
        };
        let output_path = PathBuf::from(&self.repo_root)
            .join(default_file)
            .to_string_lossy()
            .to_string();
        self.prompt_modal = Some(PromptModal::ExportPatch {
            rev: if staged {
                "STAGED".to_string()
            } else {
                "WORKING".to_string()
            },
            description: if staged {
                "Staged Changes".to_string()
            } else {
                "Working Tree Changes".to_string()
            },
            output_path,
        });
    }

    pub fn open_export_archive_prompt(&mut self, tree_ish: &str) {
        let repo_name = std::path::Path::new(&self.repo_root)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("repo");
        let safe_tree = tree_ish.replace('/', "-");
        let default_file = format!("{repo_name}-{safe_tree}.zip");
        let output_path = PathBuf::from(&self.repo_root)
            .join(default_file)
            .to_string_lossy()
            .to_string();
        let prefix = format!("{repo_name}-{safe_tree}/");
        self.prompt_modal = Some(PromptModal::ExportArchive {
            tree_ish: tree_ish.to_string(),
            output_path,
            prefix,
            format_is_tar_gz: false,
        });
    }

    pub fn open_apply_patch_prompt(&mut self) {
        self.prompt_modal = Some(PromptModal::ApplyPatch {
            patch_path: String::new(),
            as_commit: false,
            three_way: true,
            index: false,
            check_result: None,
        });
    }

    pub fn open_pull_requests_modal(&mut self) {
        if self.sidebar_state.forge_provider == ctrlgit_core::ForgeProvider::None
            && !self.repo_root.is_empty()
        {
            self.sidebar_state.forge_provider = ctrlgit_core::detect_repo_forge(&self.repo_root);
        }
        let provider = self.sidebar_state.forge_provider;
        let prs = self.sidebar_state.pull_requests.clone();
        let state_filter = self
            .sidebar_state
            .pull_requests_filter_state
            .as_deref()
            .unwrap_or(&self.config.integrations.pr_state_filter)
            .to_uppercase();
        self.prompt_modal = Some(PromptModal::PullRequests {
            filter: String::new(),
            state_filter,
            prs,
            provider,
        });
        if (self.sidebar_state.pull_requests.is_empty()
            || self.sidebar_state.pull_requests_error.is_some())
            && !self.sidebar_state.pull_requests_loading
        {
            self.load_pull_requests_async();
        }
    }

    /// Locks (`lock`) or unlocks a file on the Git LFS server, on the job queue (a network
    /// request); the status bar says how it went.
    fn lfs_lock(&mut self, path: String, lock: bool) {
        let label = if lock {
            format!("Locking LFS file '{path}'")
        } else {
            format!("Unlocking LFS file '{path}'")
        };
        self.queue_local_job(&label, None, move |root| {
            if lock {
                ctrlgit_core::ops::lfs_lock(root, &path)
                    .map(|_| format!("Locked LFS file '{path}'"))
                    .map_err(|e| format!("Failed to lock '{path}': {e}"))
            } else {
                ctrlgit_core::ops::lfs_unlock(root, &path, false)
                    .map(|_| format!("Unlocked LFS file '{path}'"))
                    .map_err(|e| format!("Failed to unlock '{path}': {e}"))
            }
        });
    }

    /// With Auto-prune on in Settings → Git LFS, deletes in the background the local LFS objects
    /// the retention period no longer keeps: after a background fetch, or a pull.
    fn lfs_auto_prune(&self) {
        if !self.config.lfs_auto_prune
            || self.repo_root.is_empty()
            || !ctrlgit_core::ops::is_lfs_installed()
            || !ctrlgit_core::ops::get_lfs_local_state(&self.repo_root).has_lfs_attributes
        {
            return;
        }
        let (root, keep_days) = (
            self.repo_root.clone(),
            self.config.lfs_prune_older_than_days,
        );
        std::thread::Builder::new()
            .name("ctrlgit-lfs-auto-prune".into())
            .spawn(move || {
                let _ = ctrlgit_core::ops::lfs_prune(&root, keep_days);
            })
            .ok();
    }

    /// Opens the Git LFS locks dialog once the server answered: `git lfs locks` is a network
    /// request, never run on the UI thread.
    pub fn open_lfs_locks(&mut self) {
        if self.repo_root.is_empty() {
            return;
        }
        self.set_status("Reading Git LFS locks…");
        let root = self.repo_root.clone();
        let tx = self.lfs_locks_tx.clone();
        let repaint = self.repaint.clone();
        std::thread::Builder::new()
            .name("ctrlgit-lfs-locks".into())
            .spawn(move || {
                let res = ctrlgit_core::ops::lfs_locks(&root).map_err(|e| e.to_string());
                let _ = tx.send((root, res));
                repaint.request_repaint();
            })
            .ok();
    }

    /// Opens the Tag Details dialog once the tag is read: checking its signature runs gpg,
    /// never on the UI thread.
    fn open_tag_detail(&mut self, name: String) {
        if self.repo_root.is_empty() {
            return;
        }
        self.set_status(format!("Reading tag '{name}'…"));
        let root = self.repo_root.clone();
        let tx = self.tag_detail_tx.clone();
        let repaint = self.repaint.clone();
        std::thread::Builder::new()
            .name("ctrlgit-tag-detail".into())
            .spawn(move || {
                let res =
                    ctrlgit_core::ops::read_tag_detail(&root, &name).map_err(|e| e.to_string());
                let _ = tx.send((root, name, res));
                repaint.request_repaint();
            })
            .ok();
    }

    pub fn load_pull_requests_async(&mut self) {
        if self.repo_root.is_empty() || self.sidebar_state.pull_requests_loading {
            return;
        }
        let root = self.repo_root.clone();
        let provider = if let Some(state) = &self.repo_state {
            let p = ctrlgit_core::detect_forge_from_remotes(&state.remote_details);
            if p != ctrlgit_core::ForgeProvider::None {
                p
            } else {
                ctrlgit_core::detect_repo_forge(&root)
            }
        } else {
            ctrlgit_core::detect_repo_forge(&root)
        };
        self.sidebar_state.forge_provider = provider;
        if provider == ctrlgit_core::ForgeProvider::None {
            self.sidebar_state.pull_requests.clear();
            self.sidebar_state.pull_requests_loading = false;
            self.sidebar_state.pull_requests_loaded = false;
            self.sidebar_state.pull_requests_error = None;
            return;
        }
        self.sidebar_state.pull_requests_loading = true;
        self.sidebar_state.pull_requests_error = None;
        let tx = self.pull_requests_tx.clone();
        let ctx = self.repaint.clone();
        std::thread::Builder::new()
            .name("ctrlgit-pull-requests".into())
            .spawn(move || {
                let res = ctrlgit_core::list_pull_requests(&root, provider, "all");
                let _ = tx.send((root, provider, res));
                ctx.request_repaint();
            })
            .ok();
    }

    pub fn open_add_remote(&mut self) {
        let default_name = if self
            .repo_state
            .as_ref()
            .is_some_and(|r| r.remotes.is_empty())
        {
            "origin".to_string()
        } else {
            String::new()
        };
        self.prompt_modal = Some(PromptModal::AddRemote {
            name: default_name,
            url: String::new(),
        });
    }

    pub fn open_edit_remote_url(&mut self, remote_name: &str) {
        let (fetch, push) = self
            .repo_state
            .as_ref()
            .and_then(|r| r.remote_details.iter().find(|d| d.name == remote_name))
            .map(|d| {
                (
                    d.fetch_url.clone().unwrap_or_default(),
                    d.push_url.clone().unwrap_or_default(),
                )
            })
            .unwrap_or_default();
        let separate_push = !push.is_empty() && push != fetch;
        self.prompt_modal = Some(PromptModal::EditRemoteUrl {
            name: remote_name.to_string(),
            url: fetch,
            push_url: push,
            separate_push,
        });
    }

    pub fn open_rename_remote(&mut self, remote_name: &str) {
        self.prompt_modal = Some(PromptModal::RenameRemote {
            old: remote_name.to_string(),
            new: String::new(),
        });
    }

    pub fn open_remove_remote(&mut self, remote_name: &str) {
        self.prompt_modal = Some(PromptModal::RemoveRemoteConfirm {
            name: remote_name.to_string(),
        });
    }

    pub fn prune_remote_named(&mut self, remote_name: &str) {
        let name = remote_name.to_string();
        self.queue_local_job(&format!("Pruning remote '{name}'"), None, move |root| {
            ctrlgit_core::ops::prune_remote(root, &name)
                .map(|out| {
                    if out.trim().is_empty() {
                        format!("Pruned remote '{name}': up to date")
                    } else {
                        format!(
                            "Pruned remote '{name}':
{}",
                            out.trim()
                        )
                    }
                })
                .map_err(|e| format!("Error pruning remote '{name}': {e}"))
        });
    }

    pub fn fetch_remote_named(&mut self, remote_name: &str, prune: bool) {
        let name = remote_name.to_string();
        self.queue_local_job(&format!("Fetching remote '{name}'"), None, move |root| {
            ctrlgit_core::ops::fetch_remote_named(root, &name, prune)
                .map(|_| format!("Fetched remote '{name}'"))
                .map_err(|e| format!("Error fetching remote '{name}': {e}"))
        });
    }

    pub fn prune_all_remotes(&mut self) {
        self.queue_local_job("Pruning all remotes", None, move |root| {
            ctrlgit_core::ops::prune_all_remotes(root)
                .map(|out| out.to_string())
                .map_err(|e| format!("Error pruning remotes: {e}"))
        });
    }

    /// The commit whose diff of `file` is open, which its history is read from: `None` for the
    /// working tree, whose history is the one of `HEAD`.
    fn history_commit(&self, file: &FileChange) -> Option<String> {
        match self.current_diff_source_for(file) {
            DiffSource::Commit { hash, .. } => Some(hash),
            DiffSource::Compare { to, .. } => Some(to),
            _ => None,
        }
    }

    /// Keeps the history on screen the one of what is open: stepping to another file or opening
    /// another diff leaves the history showing.
    fn keep_file_history_on(&mut self, path: &str, at: Option<String>) {
        if !self
            .file_history
            .as_ref()
            .is_some_and(|h| h.path == path && h.at == at)
        {
            self.open_file_history(path, at);
        }
    }

    /// Reads the history of `path` as seen from the commit `at`: each time it is opened, as
    /// commits may have come since.
    fn open_file_history(&mut self, path: &str, at: Option<String>) {
        self.read_file_history(path, at, None);
    }

    /// Reads a history in the background, from `start` or else from where the commit `at` says.
    fn read_file_history(
        &mut self,
        path: &str,
        at: Option<String>,
        start: Option<FileHistoryStart>,
    ) {
        self.history_requests += 1;
        let request = self.history_requests;
        let mut state = FileHistoryState::new(path, at.clone(), request);
        state.start = start.clone();
        let cancel = state.cancel.clone();
        let (tx, root, path, ctx) = (
            self.history_tx.clone(),
            self.repo_root.clone(),
            path.to_string(),
            self.repaint.clone(),
        );
        self.file_history = Some(state);
        let started = std::thread::Builder::new()
            .name("ctrlgit-file-history".into())
            .spawn(move || {
                let result = start
                    .map_or_else(
                        || ctrlgit_core::ops::file_history_start(&root, at.as_deref()),
                        Ok,
                    )
                    .and_then(|start| {
                        let _ = tx.send(HistoryMessage::Start {
                            request,
                            start: start.clone(),
                        });
                        ctx.request_repaint();
                        ctrlgit_core::ops::read_file_history(
                            &root,
                            &start.rev,
                            &path,
                            &cancel,
                            &mut |entries| {
                                let _ = tx.send(HistoryMessage::Entries { request, entries });
                                ctx.request_repaint();
                            },
                        )
                    });
                let _ = tx.send(HistoryMessage::Finished {
                    request,
                    result: result.map_err(|e| e.to_string()),
                });
                ctx.request_repaint();
            });
        if started.is_err() {
            self.set_status("Could not start reading the file's history");
        }
    }

    /// Reads, in the background, the file's diff in the commit selected in its history.
    fn request_history_diff(&mut self) {
        self.history_requests += 1;
        let request = self.history_requests;
        let Some(history) = self.file_history.as_mut() else {
            return;
        };
        let Some(entry) = history.selected_entry().cloned() else {
            return;
        };
        history.diff_request = request;
        history.diff = None;
        history.diff_selection.clear();
        // An image's two versions are read when it is drawn: it has no text diff to wait for.
        if is_image_path(&entry.path) {
            return;
        }
        let (tx, root, ctx) = (
            self.history_tx.clone(),
            self.repo_root.clone(),
            self.repaint.clone(),
        );
        let started = std::thread::Builder::new()
            .name("ctrlgit-file-history".into())
            .spawn(move || {
                let source = DiffSource::Commit {
                    hash: entry.hash.clone(),
                    parent: entry.parents.first().cloned(),
                };
                let file = entry.file_change();
                let result = ctrlgit_core::ops::get_change_diff(&root, &source, &file)
                    .map_err(|e| e.to_string());
                let _ = tx.send(HistoryMessage::Diff {
                    request,
                    hash: entry.hash,
                    result,
                });
                ctx.request_repaint();
            });
        if started.is_err() {
            self.set_status("Could not start reading the diff");
        }
    }

    fn receive_history(&mut self, message: HistoryMessage) {
        let Some(history) = self.file_history.as_mut() else {
            return;
        };
        match message {
            HistoryMessage::Start { request, start } if request == history.request => {
                history.start = Some(start)
            }
            HistoryMessage::Entries { request, entries } if request == history.request => {
                history.append(entries)
            }
            HistoryMessage::Finished { request, result } if request == history.request => {
                if let Some(error) = history.finish(result) {
                    self.set_status(format!("The file's history stopped short: {error}"));
                }
            }
            HistoryMessage::Diff {
                request,
                hash,
                result,
            } if request == history.diff_request => {
                history.diff = Some((hash, result.map(|diff| std::sync::Arc::from(diff.as_str()))));
            }
            _ => {}
        }
    }

    /// The history of the file on screen in place of its diff or contents.
    fn render_history_body(&mut self, ui: &mut egui::Ui) {
        let Some(history) = self.file_history.as_mut() else {
            return;
        };
        if history.settle() {
            self.request_history_diff();
        }
        let Some(history) = self.file_history.as_mut() else {
            return;
        };
        if history.waits_for_viewed() {
            ui.ctx().request_repaint_after(VIEWED_COMMIT_WAIT);
        }
        let options = DiffViewOptions {
            word_wrap: self.config.diff_word_wrap,
            ignore_trim_whitespace: self.config.diff_ignore_trim_whitespace,
            whitespace_only_hidden: false,
        };
        let (root, images) = (&self.repo_root, &mut self.image_diff_state);
        let mut image_diff = |ui: &mut egui::Ui, entry: &ctrlgit_core::types::FileHistoryEntry| {
            let key = format!("history:{root}:{}:{}", entry.hash, entry.path);
            if !images.is_for(&key) {
                let root = root.clone();
                let source = DiffSource::Commit {
                    hash: entry.hash.clone(),
                    parent: entry.parents.first().cloned(),
                };
                let file = entry.file_change();
                images.load(ui.ctx(), key, is_svg_path(&entry.path), move || {
                    read_diff_images_raw_bytes(&root, &source, &file)
                });
            }
            images.render(ui, &entry.path);
        };
        match render_file_history(
            ui,
            history,
            &mut self.inspector_state.diff_mode,
            options,
            &mut image_diff,
        ) {
            Some(HistoryAction::LoadDiff) => self.request_history_diff(),
            Some(HistoryAction::ShowCommit(hash)) => {
                self.diff_history_active = false;
                self.editor_history_active = false;
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.editor_file_path = None;
                self.editor_file_content = None;
                self.select_commit_in_graph(hash.clone());
                self.graph_state.scroll_to_hash = Some(hash);
            }
            Some(HistoryAction::ReadFrom(rev)) => {
                let (path, at) = (history.path.clone(), history.at.clone());
                let branches = history
                    .start
                    .as_ref()
                    .map_or_else(Vec::new, |s| s.branches.clone());
                self.read_file_history(&path, at, Some(FileHistoryStart { rev, branches }));
            }
            None => {}
        }
    }

    /// Opens Push To for the current branch. `refused` is set when git refused a plain push
    /// because the upstream has another name: the upstream is offered first.
    fn open_push_to(&mut self, refused: bool) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let Some(branch) = repo.branches.iter().find(|b| b.current) else {
            self.set_status("Check out a branch to push it");
            return;
        };
        let upstream = branch
            .upstream
            .as_ref()
            .and_then(|u| split_remote_branch(&repo.remotes, &u.name));
        let (remote, target) = match &upstream {
            Some((remote, name)) => (remote.clone(), name.clone()),
            None => (
                repo.remotes
                    .iter()
                    .find(|r| *r == "origin")
                    .or(repo.remotes.first())
                    .cloned()
                    .unwrap_or_default(),
                branch.name.clone(),
            ),
        };
        self.prompt_modal = Some(PromptModal::PushTo {
            branch: branch.name.clone(),
            remotes: repo.remotes.clone(),
            remote,
            target,
            set_upstream: branch.upstream.is_none(),
            upstream: if refused {
                upstream.map(|(_, name)| name)
            } else {
                None
            },
        });
    }

    /// Opens Pull From, starting from the upstream of the current branch.
    fn open_pull_from(&mut self) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        if repo.remotes.is_empty() {
            self.set_status("No remote is configured");
            return;
        }
        let upstream = repo
            .branches
            .iter()
            .find(|b| b.current)
            .and_then(|b| b.upstream.as_ref())
            .and_then(|u| split_remote_branch(&repo.remotes, &u.name));
        let (remote, branch) = upstream.unwrap_or_else(|| {
            let remote = repo
                .remotes
                .iter()
                .find(|r| *r == "origin")
                .unwrap_or(&repo.remotes[0])
                .clone();
            (remote, String::new())
        });
        self.prompt_modal = Some(PromptModal::PullFrom {
            remotes: repo.remotes.clone(),
            branches: repo
                .remote_branches
                .iter()
                .map(|b| b.name.clone())
                .filter(|name| !name.ends_with("/HEAD"))
                .collect(),
            remote,
            branch,
            pull: self.configured_pull(),
        });
    }

    /// Width of the primary tabs that stay put whatever is selected (Graph, Compare, Reflog,
    /// Bisect while bisecting, Changes while there are changes), mirroring `render_primary_tabs`.
    /// The strip is centred on this width alone, so opening a file, switching to Reflog or
    /// Settings, or hiding a side panel never moves the tabs.
    fn stable_primary_tabs_width(&self, ui: &egui::Ui) -> f32 {
        let mut widths = vec![
            tab_item_width(ui, "Graph", false),
            tab_item_width(ui, "Compare", false),
            tab_item_width(ui, "Reflog", false),
        ];
        if self.repo_state.as_ref().is_some_and(|r| r.bisect.is_some()) {
            widths.push(tab_item_width(ui, "Bisect", false));
        }
        if self
            .repo_state
            .as_ref()
            .is_some_and(|repo| repo.changes > 0)
        {
            widths.push(tab_item_width(ui, "Changes", true));
        }
        let gap = ui.spacing().item_spacing.x * (widths.len().saturating_sub(1)) as f32;
        widths.iter().sum::<f32>() + gap
    }

    /// Width of the tab of the file open in the editor, laid out after the stable tabs.
    fn transient_primary_tabs_width(&self, ui: &egui::Ui) -> f32 {
        match self.editor_file_path.as_ref() {
            Some(path) if self.active_tab != AppTab::Settings => {
                ui.spacing().item_spacing.x + tab_item_width(ui, &editor_tab_label(path), false)
            }
            _ => 0.0,
        }
    }

    fn render_primary_tabs(&mut self, ui: &mut egui::Ui) {
        // Settings shows the same tabs, none active, so entering it moves nothing.
        let in_settings = self.active_tab == AppTab::Settings;
        let bisecting = self.repo_state.as_ref().is_some_and(|r| r.bisect.is_some());
        let bisect_shown =
            !in_settings && bisecting && self.bisect_open && self.active_tab == AppTab::Graph;
        let is_graph = !in_settings
            && self.active_tab == AppTab::Graph
            && self.editor_file_path.is_none()
            && !bisect_shown;
        if render_primary_tab(ui, is_graph, Codicon::GitCommit, "Graph", None) {
            self.active_tab = AppTab::Graph;
            self.bisect_open = false;
            self.inspector_state.selected_file = None;
            self.inspector_state.diff_content = None;
            self.editor_file_path = None;
        }
        if render_compare_tab(ui, self.active_tab == AppTab::Compare) {
            self.active_tab = AppTab::Compare;
        }
        if render_primary_tab(
            ui,
            self.active_tab == AppTab::Reflog,
            Codicon::History,
            "Reflog",
            None,
        ) {
            self.active_tab = AppTab::Reflog;
            self.bisect_open = false;
            self.editor_file_path = None;
            self.load_reflog_if_needed();
        }
        if bisecting && render_primary_tab(ui, bisect_shown, Codicon::Search, "Bisect", None) {
            self.active_tab = AppTab::Graph;
            self.bisect_open = true;
        }

        let changes_count = self
            .repo_state
            .as_ref()
            .map(|repo| repo.changes)
            .unwrap_or(0);
        if changes_count > 0 {
            let is_wip_active = !in_settings
                && self.selected_hashes.contains("WORKTREE")
                && self.active_tab == AppTab::Graph
                && self.editor_file_path.is_none()
                && self.commit_detail.is_none();
            if render_primary_tab(
                ui,
                is_wip_active,
                Codicon::DiffUnified,
                "Changes",
                Some(changes_count),
            ) {
                self.show_working_changes();
            }
        }

        // Last, so that opening or closing a file never shifts the tabs before it.
        if !in_settings
            && let Some(path) = self.editor_file_path.clone()
            && render_primary_tab(
                ui,
                self.active_tab == AppTab::Graph,
                Codicon::File,
                &editor_tab_label(&path),
                None,
            )
        {
            self.editor_file_path = None;
        }
    }

    /// Selects the working tree, so the inspector lists the uncommitted changes.
    fn show_working_changes(&mut self) {
        self.active_tab = AppTab::Graph;
        self.bisect_open = false;
        self.editor_file_path = None;
        self.selected_hashes.clear();
        self.selected_hashes.insert("WORKTREE".to_string());
        self.commit_detail = None;
        self.multi_commit_detail = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.inspector_state.conflict_editor = None;
        self.inspector_state.clear_file_selection();
        self.inspector_state.diff_selection.clear();
        self.inspector_state.is_working_tree = true;
        self.inspector_state.is_staged = false;
        self.graph_state.scroll_to_hash = Some("WORKTREE".to_string());
    }

    /// What the graph hides now, as the configuration keeps it.
    fn hidden_refs(&self) -> HiddenRefs {
        let sorted = |set: &HashSet<String>| {
            let mut names: Vec<String> = set.iter().cloned().collect();
            names.sort();
            names
        };
        HiddenRefs {
            branches: sorted(&self.muted_branches),
            tags: sorted(&self.muted_tags),
            stashes: sorted(&self.muted_stashes),
            all_tags: self.hide_tags,
            all_stashes: self.hide_stashes,
        }
    }

    /// Keeps what the open repository's graph hides in the configuration, saved when it changed,
    /// for its next opening: in another tab, or after a restart.
    fn remember_hidden_refs(&mut self) {
        if self.repo_root.is_empty() {
            return;
        }
        let hidden = self.hidden_refs();
        let kept = self.config.graph_hidden_refs.get(&self.repo_root);
        if kept.unwrap_or(&HiddenRefs::default()) == &hidden {
            return;
        }
        if hidden.is_empty() {
            self.config.graph_hidden_refs.remove(&self.repo_root);
        } else {
            self.config
                .graph_hidden_refs
                .insert(self.repo_root.clone(), hidden);
        }
        let _ = ctrlgit_core::config::save_config(&self.config);
    }

    /// Hides in the graph what the open repository hid when it was last shown.
    fn restore_hidden_refs(&mut self) {
        let hidden = self
            .config
            .graph_hidden_refs
            .get(&self.repo_root)
            .cloned()
            .unwrap_or_default();
        self.muted_branches = hidden.branches.into_iter().collect();
        self.muted_tags = hidden.tags.into_iter().collect();
        self.muted_stashes = hidden.stashes.into_iter().collect();
        self.hide_tags = hidden.all_tags;
        self.hide_stashes = hidden.all_stashes;
        self.sidebar_state.muted_branches = self.muted_branches.clone();
        self.sidebar_state.muted_tags = self.muted_tags.clone();
        self.sidebar_state.muted_stashes = self.muted_stashes.clone();
        self.sidebar_state.hide_tags = self.hide_tags;
        self.sidebar_state.hide_stashes = self.hide_stashes;
    }

    /// Forgets the hidden branches, tags and stashes `repo` no longer has (deleted, pruned,
    /// dropped): the banner would go on counting them, and a branch created later under the
    /// same name would start out hidden.
    fn forget_vanished_mutes(&mut self, repo: &RepoState) {
        let before = (
            self.muted_branches.len(),
            self.muted_tags.len(),
            self.muted_stashes.len(),
        );
        self.muted_branches.retain(|name| {
            repo.branches.iter().any(|b| &b.name == name)
                || repo.remote_branches.iter().any(|b| &b.name == name)
        });
        self.muted_tags
            .retain(|name| repo.tags.iter().any(|t| &t.name == name));
        self.muted_stashes
            .retain(|hash| repo.stashes.iter().any(|s| &s.hash == hash));
        if before
            != (
                self.muted_branches.len(),
                self.muted_tags.len(),
                self.muted_stashes.len(),
            )
        {
            self.sidebar_state.muted_branches = self.muted_branches.clone();
            self.sidebar_state.muted_tags = self.muted_tags.clone();
            self.sidebar_state.muted_stashes = self.muted_stashes.clone();
        }
    }

    /// Keeps the selection on something `new_state` still shows. Committing or stashing every
    /// change removes the working-tree row: `HEAD` is selected instead. A selected commit
    /// rewritten (reword, amend, rebase), reset away or a stash dropped is no longer listed:
    /// its details close and what is left of the selection, or the changes, show.
    fn follow_vanished_selection(&mut self, new_state: &RepoState) {
        let Some(old_state) = self.repo_state.as_ref() else {
            return;
        };
        let worktree_only =
            self.selected_hashes.len() == 1 && self.selected_hashes.contains("WORKTREE");
        if worktree_only {
            let all_saved = old_state.changes > 0
                && new_state.changes == 0
                && new_state.operation.is_none()
                && self.inspector_state.conflict_editor.is_none();
            if all_saved && let Some(head) = new_state.head.clone() {
                self.select_commit_in_graph(head.clone());
                self.graph_state.scroll_to_hash = Some(head);
            }
            return;
        }
        let listed = |hash: &str| {
            hash == "WORKTREE"
                || new_state.rows.iter().any(|row| row.hash == hash)
                || new_state.stashes.iter().any(|stash| stash.hash == hash)
        };
        // A commit can also fall past the rows loaded; that is only taken for gone when
        // history moved (HEAD changed) or it was a stash, or when every commit is loaded.
        let was_stash = |hash: &str| old_state.stashes.iter().any(|stash| stash.hash == hash);
        let history_moved = old_state.head != new_state.head || !new_state.has_more;
        let gone: Vec<String> = self
            .selected_hashes
            .iter()
            .filter(|hash| !listed(hash) && (history_moved || was_stash(hash)))
            .cloned()
            .collect();
        if gone.is_empty() {
            return;
        }
        self.selected_hashes.retain(|hash| !gone.contains(hash));
        if self.selected_hashes.is_empty() {
            if new_state.changes > 0 {
                self.show_working_changes();
            } else if let Some(head) = new_state.head.clone() {
                self.select_commit_in_graph(head.clone());
                self.graph_state.scroll_to_hash = Some(head);
            } else {
                self.commit_detail = None;
                self.multi_commit_detail = None;
            }
        } else {
            // What is left of a multi-selection is shown on its own.
            self.update_commit_selection_details();
        }
    }

    /// `paths` and, for each staged rename among them, its old name: unstaging or discarding
    /// a rename puts the old file back too.
    fn with_renamed_from(&self, mut paths: Vec<String>) -> Vec<String> {
        let Some(repo) = self.repo_state.as_ref() else {
            return paths;
        };
        let old_paths: Vec<String> = repo
            .working
            .staged
            .iter()
            .filter(|file| paths.contains(&file.path))
            .filter_map(|file| file.old_path.clone())
            .filter(|old| !paths.contains(old))
            .collect();
        paths.extend(old_paths);
        paths
    }

    fn set_zoom_factor(&mut self, ctx: &egui::Context, zoom: f32) {
        let zoom = normalize_zoom_factor(zoom);
        self.config.ui_zoom_factor = zoom;
        self.applied_zoom = zoom;
        crate::theme::apply_zoom(ctx, zoom);
        let _ = ctrlgit_core::config::save_config(&self.config);
    }

    /// Compact `- 100% +` zoom control in the top-right bar, styled to match the sidebar toggle
    /// icons beside it. Called inside a right-to-left layout, so `+` is added first, then the
    /// percentage button (click to reset to default), then `-`.
    fn render_zoom_controls(&mut self, ui: &mut egui::Ui) {
        let zoom = normalize_zoom_factor(self.config.ui_zoom_factor);
        let pct = (zoom * 100.0).round() as i32;
        let can_zoom_in = zoom < UI_ZOOM_MAX - 0.005;
        let can_zoom_out = zoom > UI_ZOOM_MIN + 0.005;

        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;

            if codicon_icon_button_enabled(ui, Codicon::Plus, 14.0, can_zoom_in, "Zoom In (Ctrl++)")
                .clicked()
            {
                self.set_zoom_factor(ui.ctx(), zoom + UI_ZOOM_STEP);
            }

            let pct_label = format!("{pct}%");
            let (pct_rect, pct_resp) = ui.allocate_exact_size(vec2(38.0, 20.0), Sense::click());
            if ui.is_rect_visible(pct_rect) {
                let fg = if pct_resp.is_pointer_button_down_on() {
                    ui.visuals().widgets.active.fg_stroke.color
                } else if pct_resp.hovered() {
                    ui.painter().rect_filled(
                        pct_rect,
                        CornerRadius::same(crate::theme::RADIUS),
                        ui.visuals().widgets.hovered.bg_fill,
                    );
                    ui.visuals().widgets.hovered.fg_stroke.color
                } else {
                    ui.visuals().widgets.inactive.fg_stroke.color
                };
                ui.painter().text(
                    pct_rect.center(),
                    Align2::CENTER_CENTER,
                    &pct_label,
                    font_small(),
                    fg,
                );
            }
            let pct_resp = pct_resp.on_hover_text("Reset Zoom (100%)");
            let pct_resp = accessible(pct_resp, egui::Role::Button, None, "Reset Zoom");
            if pct_resp.clicked() {
                self.set_zoom_factor(ui.ctx(), UI_ZOOM_DEFAULT);
            }

            if codicon_icon_button_enabled(
                ui,
                Codicon::Minus,
                14.0,
                can_zoom_out,
                "Zoom Out (Ctrl+-)",
            )
            .clicked()
            {
                self.set_zoom_factor(ui.ctx(), zoom - UI_ZOOM_STEP);
            }
        });
    }

    /// Runs an irreversible action, asking first unless its confirmation is turned off in Settings.
    fn request_destructive(&mut self, action: DestructiveAction) {
        let confirm = match &action {
            DestructiveAction::DiscardAll => self.config.confirm_discard_all,
            DestructiveAction::DiscardFiles(_) => self.config.confirm_discard_files,
            DestructiveAction::DiscardSelectedPatch { .. }
            | DestructiveAction::DiscardHunkPatch { .. } => {
                self.config.confirm_discard_selected_lines
            }
            DestructiveAction::HardReset { .. } => self.config.confirm_hard_reset,
            DestructiveAction::DropStash { .. } | DestructiveAction::DropStashes { .. } => {
                self.config.confirm_drop_stash
            }
            DestructiveAction::ClearStashes => self.config.confirm_clear_stashes,
            // Several refs at once, or a branch others share: always asked.
            DestructiveAction::DeleteBranches { .. }
            | DestructiveAction::DeleteTags { .. }
            | DestructiveAction::DeleteRemoteBranches { .. }
            | DestructiveAction::ForceUnlockLfs { .. }
            | DestructiveAction::ForceRemoveWorktree { .. } => true,
        };
        if confirm {
            self.prompt_modal = Some(PromptModal::DestructiveConfirm { action });
            return;
        }
        self.queue_destructive(action);
    }

    /// Runs a confirmed destructive action on the local Git worker, after any staging queued
    /// before it.
    fn queue_destructive(&mut self, action: DestructiveAction) {
        let follow_up = match &action {
            // Keep the file open on what is left of its diff; close it when nothing is.
            DestructiveAction::DiscardSelectedPatch { file, .. }
            | DestructiveAction::DiscardHunkPatch { file, .. } => Some(JobFollowUp::ReloadDiff {
                file: file.clone(),
                source: DiffSource::Unstaged,
            }),
            // On the server: nothing shown here changes.
            DestructiveAction::ForceUnlockLfs { .. } => None,
            _ => {
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.inspector_state.clear_file_selection();
                self.inspector_state.diff_selection.clear();
                None
            }
        };
        let label = destructive_question(&action).1;
        self.queue_local_job(label, follow_up, move |root| {
            Ok(run_destructive(&action, root))
        });
    }

    /// Starts a bisect from the graph's menu and shows the bisect view.
    fn start_bisect(&mut self, bad: String, good: Option<String>) {
        self.bisect_open = true;
        self.queue_local_job("Starting bisect", None, move |root| {
            ctrlgit_core::bisect::bisect_start(root, &bad, good.as_deref())
                .map(|summary| {
                    if summary.is_empty() {
                        "Bisect started".to_string()
                    } else {
                        summary
                    }
                })
                .map_err(|e| format!("Could not start the bisect: {e}"))
        });
    }

    /// Marks `hash` (the commit checked out when `None`) good, bad or skipped.
    fn mark_bisect(&mut self, verdict: ctrlgit_core::bisect::BisectVerdict, hash: Option<String>) {
        use ctrlgit_core::bisect::BisectVerdict;
        let label = match verdict {
            BisectVerdict::Good => "Marking good",
            BisectVerdict::Bad => "Marking bad",
            BisectVerdict::Skip => "Skipping",
        };
        self.queue_local_job(label, None, move |root| {
            ctrlgit_core::bisect::bisect_mark(root, verdict, hash.as_deref())
                .map(|summary| {
                    if summary.is_empty() {
                        "Bisect updated".to_string()
                    } else {
                        summary
                    }
                })
                .map_err(|e| format!("Bisect failed: {e}"))
        });
    }

    /// Ends the bisect (git checks out the branch it started from); `show` selects the first bad
    /// commit in the graph.
    fn finish_bisect(&mut self, show: Option<String>) {
        self.bisect_open = false;
        self.queue_local_job("Finishing bisect", None, |root| {
            ctrlgit_core::bisect::bisect_reset(root)
                .map(|_| "Bisect finished".to_string())
                .map_err(|e| format!("Could not finish the bisect: {e}"))
        });
        if let Some(hash) = show {
            self.select_commit_in_graph(hash);
        }
    }

    fn handle_bisect_action(&mut self, action: crate::bisect_panel::BisectAction) {
        use crate::bisect_panel::BisectAction;
        match action {
            BisectAction::Mark(verdict, hash) => self.mark_bisect(verdict, hash),
            BisectAction::Finish(show) => self.finish_bisect(show),
            BisectAction::Select(hash) => self.select_commit(hash),
        }
    }

    /// Keeps the bisect view in step with the repository: read again when the bisect refs or
    /// HEAD move, dropped when the bisect ends (here or on the command line).
    fn sync_bisect_view(&mut self) {
        while let Ok((id, root, result)) = self.bisect_rx.try_recv() {
            if id != self.bisect_request_id || root != self.repo_root {
                continue;
            }
            match result {
                Ok(view) => {
                    // A new commit to test, or the first bad commit once found: show its
                    // details and changes in the inspector.
                    let focus = |view: Option<&ctrlgit_core::bisect::BisectView>| {
                        use ctrlgit_core::bisect::BisectPhase;
                        view.and_then(|v| match &v.phase {
                            BisectPhase::Testing { .. } => {
                                v.current.as_ref().map(|c| c.hash.clone())
                            }
                            BisectPhase::Found { hash } => Some(hash.clone()),
                            _ => None,
                        })
                    };
                    let next = focus(view.as_ref());
                    if let Some(hash) = next.clone()
                        && focus(self.bisect_view.as_ref()) != next
                    {
                        self.select_commit(hash);
                    }
                    self.bisect_view = view;
                }
                Err(error) => self.set_status(format!("Could not read the bisect: {error}")),
            }
        }
        let key = self.repo_state.as_ref().and_then(|repo| {
            let bisect = repo.bisect.as_ref()?;
            Some(format!(
                "{}|{:?}|{:?}|{:?}|{:?}",
                repo.root, bisect.bad, bisect.good, bisect.skipped, repo.head
            ))
        });
        if key.is_none() {
            // Only a bisect that ended closes the view: one just started from the menu is not
            // in the repository state until the next refresh.
            if self.bisect_view_key.take().is_some() {
                self.bisect_open = false;
            }
            self.bisect_view = None;
            return;
        }
        if key == self.bisect_view_key {
            return;
        }
        self.bisect_view_key = key;
        self.bisect_request_id += 1;
        let id = self.bisect_request_id;
        let tx = self.bisect_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-bisect".into())
            .spawn(move || {
                let view = ctrlgit_core::bisect::bisect_view(&root).map_err(|e| e.to_string());
                let _ = tx.send((id, root, view));
                repaint.request_repaint();
            });
        if let Err(error) = spawned {
            self.set_status(format!("Could not read the bisect: {error}"));
        }
    }

    /// On the graph while a bisect runs: what it is at, with the way back to the bisect view.
    fn render_bisect_banner(&mut self, ui: &mut egui::Ui) {
        if self.bisect_open || !self.repo_state.as_ref().is_some_and(|r| r.bisect.is_some()) {
            return;
        }
        use ctrlgit_core::bisect::BisectPhase;
        let detail = match self.bisect_view.as_ref().map(|v| &v.phase) {
            Some(BisectPhase::Testing { remaining, .. }) => {
                format!("{remaining} commits left to check")
            }
            Some(BisectPhase::Found { hash }) => {
                format!("first bad commit: {}", &hash[..hash.len().min(7)])
            }
            Some(BisectPhase::NeedGood) => "mark a good commit to begin".to_string(),
            Some(BisectPhase::NeedBad) => "mark a bad commit to begin".to_string(),
            Some(BisectPhase::OnlySkipped) => "only skipped commits left".to_string(),
            None => String::new(),
        };
        let tone = info();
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
                    "bisect_banner",
                    200.0,
                    |ui| {
                        if ui.add(solid_button("Open Bisect", Tone::Accent)).clicked() {
                            self.bisect_open = true;
                        }
                        if ui
                            .add(tinted_button("Stop", danger()))
                            .on_hover_text(
                                "End the bisect and check out the branch it started from",
                            )
                            .clicked()
                        {
                            self.finish_bisect(None);
                        }
                    },
                    |ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        paint_codicon(ui.painter(), icon_rect, Codicon::Search, tone);
                        ui.label(
                            egui::RichText::new("Bisect in progress")
                                .font(font_body())
                                .strong()
                                .color(text_bright()),
                        );
                        let room = ui.available_width();
                        let galley =
                            crate::fit::elided(ui, &detail, font_small(), text_muted(), room);
                        ui.label(galley);
                    },
                );
            });
    }

    /// While a merge, rebase, cherry-pick or revert is in progress (or files are left in
    /// conflict), a full-width bar under the toolbar says so and offers the way out: resolve the
    /// conflicts or continue, restart conflict resolution of the current commit, and abort.
    fn render_path_filter_banner(&mut self, ui: &mut egui::Ui) {
        let Some(path) = self.graph_path_filter.clone() else {
            return;
        };
        let mut clear = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let banner_frame = egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .stroke(Stroke::new(1.0, info()))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin::symmetric(8, 3));
            banner_frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (ic_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                    paint_codicon(ui.painter(), ic_rect, Codicon::Filter, info());
                    ui.label(
                        egui::RichText::new("Path Filter:")
                            .font(font_small())
                            .color(text_dim()),
                    );
                    ui.label(egui::RichText::new(&path).font(font_small()).color(info()));
                    if codicon_icon_button(ui, Codicon::Close, 11.0, "Clear path filter (Esc)")
                        .clicked()
                    {
                        clear = true;
                    }
                });
            });
        });
        ui.add_space(2.0);
        if clear {
            self.set_graph_path_filter(None);
        }
    }

    fn render_operation_banner(&mut self, ui: &mut egui::Ui) {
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
        let can_restart = !repo.working.staged.is_empty()
            || self
                .inspector_state
                .conflict_editor
                .as_ref()
                .is_some_and(|editor| editor.has_unsaved_work());
        let title = match operation.as_deref() {
            Some("merge") => "Merge in progress",
            Some("rebase") => "Rebase in progress",
            Some("am") => "Patch in progress (am)",
            Some("revert") => "Revert in progress",
            Some(_) => "Cherry-pick in progress",
            None => "Conflicts in the working tree",
        };
        let status = match conflict_count {
            0 => "all conflicts resolved".to_string(),
            1 => "1 conflicted file".to_string(),
            n => format!("{n} conflicted files"),
        };
        let detail = match (&texts, &step_label) {
            (Some((_, subtitle, _)), Some(step)) => format!("{subtitle} · {step} · {status}"),
            (Some((_, subtitle, _)), None) => format!("{subtitle} · {status}"),
            (None, _) => status,
        };
        let tone = if conflict_count > 0 {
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
                                self.show_operation_panel();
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
                                    self.show_operation_panel();
                                    self.set_status("Enter a commit summary in the panel to continue");
                                }
                            } else {
                                self.show_operation_panel();
                            }
                        }
                        if can_restart
                            && ui
                                .add(tinted_button("Restart Conflicts", warning()))
                                .on_hover_text("Reset all conflicts of this commit back to their initial conflicted state")
                                .clicked()
                        {
                            self.prompt_modal =
                                Some(PromptModal::RestartConflictsConfirm { paths: None });
                        }
                        if let Some(kind) = operation.clone()
                            && ui
                                .add(tinted_button("Abort", danger()))
                                .on_hover_text(format!("Stop the {kind} and go back to where it started"))
                                .clicked()
                        {
                            self.prompt_modal = Some(PromptModal::AbortOperationConfirm { operation: kind });
                        }
                    },
                    |ui| {
                        let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        let icon = if conflict_count > 0 { Codicon::Warning } else { Codicon::Check };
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

    fn render_git_action_toolbar(&mut self, ui: &mut egui::Ui) {
        if self.active_tab == AppTab::Settings {
            return;
        }

        let compact = ui.available_width() < ui_px(620.0);

        chrome_band(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                let undo_button = toolbar_button(ui, Codicon::Undo, "Undo", true, compact)
                    .on_hover_text("Undo the last commit, reset or checkout (Ctrl+Z)");
                if undo_button.clicked() {
                    self.run_undo();
                }
                let redo_button = toolbar_button(ui, Codicon::Redo, "Redo", self.redo_available, compact)
                    .on_hover_text("Redo what the last Undo reverted");
                if redo_button.clicked() {
                    self.run_redo();
                }
                ui.separator();

                // Fetch / pull: the arrow chooses what the button runs.
                let mode = ToolbarFetchMode::from_config(&self.config.toolbar_fetch_action);
                let (icon, label) = if mode == ToolbarFetchMode::FetchAll {
                    (Codicon::RepoFetch, "Fetch")
                } else {
                    (Codicon::RepoPull, "Pull")
                };
                let fetch_button = toolbar_button(ui, icon, label, true, compact)
                    .on_hover_text(mode.menu_label());
                if fetch_button.clicked() {
                    self.run_toolbar_fetch(mode);
                }
                let (arrow_rect, arrow) = ui.allocate_exact_size(vec2(14.0, if compact { 30.0 } else { 40.0 }), Sense::click());
                if arrow.hovered() {
                    ui.painter().rect_filled(arrow_rect, CornerRadius::same(3), ui.visuals().widgets.hovered.bg_fill);
                }
                paint_codicon(
                    ui.painter(),
                    Rect::from_center_size(arrow_rect.center(), vec2(10.0, 10.0)),
                    Codicon::ChevronDown,
                    text_muted(),
                );
                let arrow = accessible(arrow, egui::Role::Button, None, "Fetch options")
                    .on_hover_text("Choose what the Fetch button does");
                egui::Popup::menu(&arrow).show(|ui| {
                    ui.set_min_width(300.0);
                    ui.label(
                        egui::RichText::new("Select a default pull/fetch operation to execute when clicking this button")
                            .color(text_dim()),
                    );
                    ui.separator();
                    for option in ToolbarFetchMode::ALL {
                        let selected = option == mode;
                        let text = format!("{}  {}", if selected { "◉" } else { "○" }, option.menu_label());
                        if ui.add(egui::Button::selectable(selected, text)).clicked() {
                            self.config.toolbar_fetch_action = option.config_value().to_string();
                            let _ = ctrlgit_core::config::save_config(&self.config);
                            ui.close();
                        }
                    }
                });

                let current_branch = self
                    .repo_state
                    .as_ref()
                    .and_then(|repo| repo.branches.iter().find(|branch| branch.current));
                let (push_label, push_tooltip) = match current_branch {
                    Some(branch) => match branch.upstream.as_ref() {
                        Some(upstream) if upstream.ahead > 0 => (
                            format!("Push ↑{}", upstream.ahead),
                            format!(
                                "Push {} commit(s) to {} ({} commit(s) to pull); right-click to force push",
                                upstream.ahead, upstream.name, upstream.behind
                            ),
                        ),
                        Some(upstream) => (
                            "Push".to_string(),
                            format!("Push current branch to {}; right-click to force push", upstream.name),
                        ),
                        None => (
                            "Publish".to_string(),
                            format!(
                                "Publish local branch '{}' and set its upstream",
                                branch.name
                            ),
                        ),
                    },
                    None => (
                        "Push".to_string(),
                        "Push current branch; first push sets an upstream if needed".to_string(),
                    ),
                };
                let push_button = toolbar_button(ui, Codicon::RepoPush, &push_label, true, compact)
                    .on_hover_text(&push_tooltip);
                if push_button.clone().clicked() {
                    self.run_git_action_async("Push", |root| {
                        push(&root, None).map_err(|error| error.to_string())
                    });
                }
                push_button.context_menu(|ui| {
                    if ui.button("Push To…").clicked() {
                        self.open_push_to(false);
                        ui.close();
                    }
                    if ui.button("Force Push…").clicked() {
                        let branch = self
                            .repo_state
                            .as_ref()
                            .and_then(|repo| repo.branch.clone())
                            .unwrap_or_else(|| "HEAD".to_string());
                        self.prompt_modal = Some(PromptModal::ForcePushConfirm {
                            branch,
                            reason: "Force push requested from toolbar options.".to_string(),
                        });
                        ui.close();
                    }
                });

                let branch_button = toolbar_button(ui, Codicon::GitBranch, "Branch", true, compact)
                    .on_hover_text("Create a branch at HEAD");
                if branch_button.clicked() {
                    self.prompt_modal = Some(PromptModal::CreateBranch {
                        at: "HEAD".to_string(),
                        name: String::new(),
                    });
                }

                if self.config.scm_stash_buttons {
                    let changes_exist = self
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.changes > 0);
                    let stash_button = toolbar_button(ui, Codicon::Stash, "Stash", changes_exist, compact)
                        .on_hover_text(if changes_exist {
                            "Stash working tree changes (right-click for options)"
                        } else {
                            "Working tree is clean: nothing to stash"
                        });
                    if stash_button.clone().clicked() {
                        self.run_git_action_async("Stash", |root| {
                            stash_push(&root, None, false, Some("CtrlGit quick stash"))
                                .map_err(|error| error.to_string())
                        });
                    }
                    stash_button.context_menu(|ui| {
                        if ui.button("Quick stash all changes").clicked() {
                            self.run_git_action_async("Stash", |root| {
                                stash_push(&root, None, false, Some("CtrlGit quick stash"))
                                    .map_err(|error| error.to_string())
                            });
                            ui.close();
                        }
                        if ui.button("Stash with message / options…").clicked() {
                            self.prompt_modal = Some(PromptModal::StashSave {
                                message: String::new(),
                                staged_only: false,
                                include_untracked: true,
                                paths: None,
                            });
                            ui.close();
                        }
                    });

                    let stashes: Vec<(String, String)> = self
                        .repo_state
                        .as_ref()
                        .map(|repo| {
                            repo.stashes
                                .iter()
                                .map(|stash| (stash.r#ref.clone(), stash.message.clone()))
                                .collect()
                        })
                        .unwrap_or_default();
                    let has_stashes = !stashes.is_empty();
                    let pop_button = toolbar_button(ui, Codicon::StashPop, "Pop", has_stashes, compact)
                        .on_hover_text(if has_stashes {
                            "Apply and remove the latest stash (right-click to pick one)"
                        } else {
                            "No stashes saved"
                        });
                    pop_button.context_menu(|ui| {
                        ui.label(
                            egui::RichText::new("Pop specific stash:")
                                .font(font_small())
                                .color(text_dim()),
                        );
                        for (stash_ref, message) in &stashes {
                            if ui.button(format!("🍿 Pop '{}' ({})", stash_ref, message)).clicked() {
                                let stash_ref = stash_ref.clone();
                                self.run_git_action_async("Pop stash", move |root| {
                                    stash_pop(&root, &stash_ref).map_err(|error| error.to_string())
                                });
                                ui.close();
                            }
                        }
                    });
                    if pop_button.clicked() {
                        self.run_git_action_async("Pop stash", |root| {
                            stash_pop(&root, "stash@{0}").map_err(|error| error.to_string())
                        });
                    }
                }

                ui.separator();
                let terminal_button = toolbar_button(ui, Codicon::Terminal, "Terminal", true, compact)
                    .on_hover_text("Open a system terminal in the repository root");
                if terminal_button.clicked()
                    && let Err(e) = open_terminal(&self.repo_root) {
                        self.set_status(format!("Failed to open terminal: {}", e));
                    }
                if ctrlgit_core::is_editor_available(&self.config.editor_command) {
                    let editor_name = ctrlgit_core::ops::editor_display_name(&self.config.editor_command);
                    let editor_button = toolbar_button(ui, Codicon::Code, "Editor", true, compact)
                        .on_hover_text(format!("Open the repository in {editor_name}"));
                    if editor_button.clicked() {
                        match ctrlgit_core::open_in_editor(&self.repo_root, &self.config.editor_command) {
                            Ok(()) => self.set_status(format!("Opened in {editor_name}")),
                            Err(e) => self.set_status(format!("Failed to open editor: {}", e)),
                        }
                    }
                }
                let folder_button = toolbar_button(ui, Codicon::FolderOpen, "Folder", true, compact)
                    .on_hover_text("Open the repository folder in the file manager");
                if folder_button.clicked() {
                    match open::that_detached(&self.repo_root) {
                        Ok(()) => self.set_status("Opened repository in file manager"),
                        Err(e) => self.set_status(format!("Could not open file manager: {}", e)),
                    }
                }

                ui.separator();
                if self.graph_search_open {
                    // The search box is one block: the row wraps before it, not inside it.
                    let search_w = ui_px(130.0)
                        + crate::fit::text_width(ui, "999+ of 999", font_small())
                        + 4.0 * (ui_px(11.0) + 9.0)
                        + 40.0;
                    if ui.max_rect().right() - ui.cursor().min.x < search_w {
                        ui.end_row();
                    }
                    self.render_graph_search(ui);
                } else {
                    let search_button = toolbar_button(ui, Codicon::Search, "Search", true, compact)
                        .on_hover_text("Find commits by message, author or hash (Ctrl+F)");
                    if search_button.clicked() {
                        self.graph_search_open = true;
                        self.graph_search_focus = true;
                        self.active_tab = AppTab::Graph;
                    }
                }

                // What runs here, with a way to stop it (a push to a server that doesn't answer,
                // a pull of large LFS files).
                if let Some(running) = self.running_here() {
                    ui.separator();
                    ui.spinner();
                    ui.label(
                        egui::RichText::new(format!("{running}…"))
                            .font(font_small())
                            .color(text_muted()),
                    );
                    if ui
                        .button("Cancel")
                        .on_hover_text(
                            "Stop the Git command running in this repository, and the ones waiting to run after it",
                        )
                        .clicked()
                    {
                        self.cancel_repo_work();
                    }
                }
            });
        });
    }

    fn run_undo(&mut self) {
        self.queue_local_job("Undoing", Some(JobFollowUp::Undone), |root| {
            undo(root).map_err(|error| format!("Undo failed: {error}"))
        });
    }

    fn run_redo(&mut self) {
        self.queue_local_job("Redoing", None, |root| {
            redo(root).map_err(|error| format!("Redo failed: {error}"))
        });
    }

    /// Finishes the in-progress merge, rebase, cherry-pick or revert from the conflicts panel.
    fn continue_operation(&mut self, kind: String, message: Option<String>, skip_hooks: bool) {
        let label = match kind.as_str() {
            "merge" => "Commit merge",
            "rebase" => "Continue rebase",
            "am" => "Continue patch",
            "revert" => "Continue revert",
            _ => "Continue cherry-pick",
        };
        self.inspector_state.conflict_editor = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.inspector_state.operation_message_key = None;
        self.run_git_action_async(label, move |root| {
            let result = if skip_hooks {
                continue_operation_without_hooks(&root, &kind, message.as_deref())
            } else {
                continue_operation(&root, &kind, message.as_deref())
            };
            result.map_err(|error| error.to_string())
        });
    }

    /// Stages conflicted files as they are on disk, then opens the next unresolved one, if any.
    /// Files that still look conflicted are not staged; they are listed in a dialog that can
    /// stage them anyway (`with_markers`), as `git add` would.
    fn mark_conflicts_resolved(&mut self, paths: Vec<String>, with_markers: bool) {
        let root = self.repo_root.clone();
        self.while_no_write(&root, "Mark resolved", |app| {
            app.mark_conflicts_resolved_now(paths, with_markers)
        });
    }

    /// Runs `f`, a short write to the repository at `root` that the window waits for (a
    /// `git add` of a resolved conflict), holding the repository's write lock; when CtrlGit is
    /// writing there already (a pull, a queued job), `f` doesn't run and the status bar says to
    /// wait: the two would otherwise collide on `index.lock`.
    fn while_no_write<T>(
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
                    .running_here()
                    .unwrap_or_else(|| "A Git command".into());
                self.set_status(format!(
                    "{what}: wait until '{running}' finishes in {}",
                    repo_display_name(root)
                ));
                return None;
            }
        };
        Some(f(self))
    }

    fn mark_conflicts_resolved_now(&mut self, paths: Vec<String>, with_markers: bool) {
        let failed = if with_markers {
            ctrlgit_core::mark_conflicts_resolved_with_markers(&self.repo_root, &paths)
        } else {
            ctrlgit_core::mark_conflicts_resolved(&self.repo_root, &paths)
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
        if all_resolved {
            self.set_status(format!("Marked {resolved} file(s) as resolved"));
        } else if failures.is_empty() {
            self.set_status(format!(
                "Marked {resolved} file(s) as resolved; conflict markers remain in the others"
            ));
        } else {
            self.set_status(format!(
                "Could not mark as resolved: {}",
                failures.join("; ")
            ));
        }
        if !with_markers_left.is_empty() {
            self.prompt_modal = Some(PromptModal::MarkResolvedWithMarkers {
                paths: with_markers_left
                    .into_iter()
                    .map(|(path, _)| path)
                    .collect(),
            });
        }
        let open_resolved = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| paths.contains(&editor.path));
        if open_resolved && all_resolved {
            match get_unresolved_conflict_paths(&self.repo_root) {
                Ok(remaining) => {
                    if let Some(next_path) = remaining.first() {
                        self.open_conflict_file(FileChange {
                            status: "C".to_string(),
                            path: next_path.clone(),
                            old_path: None,
                        });
                    } else {
                        self.inspector_state.conflict_editor = None;
                        self.inspector_state.selected_file = None;
                        self.inspector_state.diff_content = None;
                    }
                }
                Err(_) => {
                    self.inspector_state.conflict_editor = None;
                    self.inspector_state.selected_file = None;
                    self.inspector_state.diff_content = None;
                }
            }
        }
        self.refresh_state();
    }

    /// Resets resolved or edited conflicts of the current commit back to their initial conflicted
    /// state and reopens the conflict merge editor.
    fn restart_conflicts(&mut self, paths: Option<Vec<String>>) {
        let root = self.repo_root.clone();
        self.while_no_write(&root, "Restart conflict resolution", |app| {
            app.restart_conflicts_now(paths)
        });
    }

    fn restart_conflicts_now(&mut self, paths: Option<Vec<String>>) {
        let restart_all = paths.is_none();
        match restart_conflict_resolution(&self.repo_root, paths.as_deref()) {
            Ok(count) => {
                if restart_all {
                    self.inspector_state.operation_message_key = None;
                }
                self.inspector_state.conflict_editor = None;
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.last_auto_opened_conflict_key = None;
                if let Ok(unresolved) = get_unresolved_conflict_paths(&self.repo_root)
                    && let Some(first) = unresolved.first()
                {
                    self.open_conflict_file(FileChange {
                        status: "C".to_string(),
                        path: first.clone(),
                        old_path: None,
                    });
                }
                self.set_status(format!(
                    "Restarted conflict resolution for {} file(s)",
                    count.max(1)
                ));
                self.refresh_state();
            }
            Err(error) => {
                self.set_status(format!("Could not restart conflict resolution: {error}"));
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
                let current = self
                    .inspector_state
                    .diff_content
                    .as_ref()
                    .zip(self.inspector_state.selected_file.as_ref())
                    .is_some_and(|(d, f)| self.is_hex_diff_active(d, &f.path));
                self.hex_diff_override = Some(!current);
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

    /// Runs what the toolbar's Fetch button is set to.
    fn run_toolbar_fetch(&mut self, mode: ToolbarFetchMode) {
        let (configured, options) = self.configured_pull();
        let pull_mode = match mode {
            ToolbarFetchMode::FetchAll => {
                let prune = self.config.fetch_auto_prune;
                self.run_git_action_async("Fetch all remotes", move |root| {
                    fetch(&root, prune).map_err(|error| error.to_string())
                });
                return;
            }
            ToolbarFetchMode::Pull => configured,
            ToolbarFetchMode::PullFfOnly => PullMode::FastForwardOnly,
            ToolbarFetchMode::PullRebase => PullMode::Rebase,
        };
        self.run_git_action_async(pull_mode.label(), move |root| {
            pull(&root, pull_mode, options).map_err(|error| error.to_string())
        });
    }

    /// Opens `path`'s conflict in the external merge tool on a worker thread; the result comes
    /// back through `merge_tool_rx` when the tool is closed.
    fn launch_merge_tool(&mut self, ctx: &egui::Context, path: String) {
        let Some(command) = effective_merge_tool(&self.config.merge_tool_command) else {
            self.set_status("No merge tool found: choose one in Settings → General → Merge Tool");
            self.settings_state.active_category = crate::settings::SettingsCategory::General;
            self.settings_state.search_query = "merge tool".to_string();
            self.active_tab = AppTab::Settings;
            return;
        };
        let tool = merge_tool_name(&command);
        if let Some(editor) = self.inspector_state.conflict_editor.as_mut() {
            editor.external_running = true;
        }
        self.set_status(format!("Waiting for {tool} to close…"));
        let root = self.repo_root.clone();
        let tx = self.merge_tool_tx.clone();
        let ctx = ctx.clone();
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
            if let Some(editor) = self.inspector_state.conflict_editor.as_mut() {
                editor.external_running = false;
            }
        }
    }

    /// After the merge tool closed: a file without conflict markers is staged as resolved and the
    /// next conflict opens; otherwise the editor reloads what the tool saved. A tool opened in a
    /// repository no longer shown resolves the file there, never in the one on screen.
    fn finish_merge_tool(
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
            self.set_status(message);
            return;
        }
        let editing_this = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| editor.path == path);
        if let Some(editor) = self.inspector_state.conflict_editor.as_mut() {
            editor.external_running = false;
        }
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
                        Some(format!("Resolved '{path}' in {}", outcome.tool));
                    self.refresh_state();
                    if editing_this {
                        match get_unresolved_conflict_paths(&self.repo_root) {
                            Ok(paths) if !paths.is_empty() => self.open_conflict_file(FileChange {
                                status: "C".to_string(),
                                path: paths[0].clone(),
                                old_path: None,
                            }),
                            _ => {
                                self.inspector_state.conflict_editor = None;
                                self.inspector_state.selected_file = None;
                                self.inspector_state.diff_content = None;
                            }
                        }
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
        }
    }

    /// Opens the reword dialog with the commit's full message and, for an older commit, what
    /// rewriting it involves.
    fn open_reword_prompt(&mut self, hash: String) {
        let message = match commit_message(&self.repo_root, &hash) {
            Ok(message) => message,
            Err(error) => {
                self.set_status(format!("Could not read the commit message: {error}"));
                return;
            }
        };
        let is_head =
            self.repo_state.as_ref().and_then(|r| r.head.as_deref()) == Some(hash.as_str());
        let impact = if is_head {
            RewordScope::Head
        } else {
            let (tx, repaint) = (self.reword_impact_tx.clone(), self.repaint.clone());
            let (root, asked) = (self.repo_root.clone(), hash.clone());
            let spawned = std::thread::Builder::new()
                .name("ctrlgit-reword-impact".into())
                .spawn(move || {
                    let impact = reword_impact(&root, &asked).ok();
                    let _ = tx.send((root, asked, impact));
                    repaint.request_repaint();
                });
            if spawned.is_ok() {
                RewordScope::Reading
            } else {
                RewordScope::Older(None)
            }
        };
        self.prompt_modal = Some(PromptModal::RewordCommit {
            hash,
            message,
            impact,
        });
    }

    /// Opens the interactive cherry-pick editor for `hashes`, applied on top of HEAD, or applies
    /// them right away when cherry-picks are not to be confirmed.
    /// Asks to delete `tag` from the remote tags go to ([`tag_remote`]), or says why there is
    /// none.
    fn confirm_delete_remote_tag(&mut self, tag: String) {
        match tag_remote(&self.repo_root) {
            Ok(remote) => {
                self.prompt_modal = Some(PromptModal::DeleteRemoteTagConfirm { tag, remote })
            }
            Err(error) => self.set_status(format!("Cannot delete remote tag '{tag}': {error}")),
        }
    }

    /// When `hashes` has merge commits, opens the dialog that asks which parent's side a revert
    /// (`revert`) or cherry-pick keeps, as `git revert -m` / `git cherry-pick -m` need, and
    /// returns true; a merge cannot be replayed without it.
    fn ask_merge_parent(&mut self, revert: bool, hashes: &[String]) -> bool {
        let merges = match merge_commits_among(&self.repo_root, hashes) {
            Ok(merges) if !merges.is_empty() => merges,
            Ok(_) => return false,
            Err(error) => {
                self.set_status(format!("Could not read the selected commits: {error}"));
                return true;
            }
        };
        let (merge, parent_ids) = merges[0].clone();
        let branches = |hash: &str| -> Vec<String> {
            self.repo_state
                .as_ref()
                .map(|repo| {
                    repo.branches
                        .iter()
                        .filter(|branch| branch.hash == hash)
                        .map(|branch| branch.name.clone())
                        .collect()
                })
                .unwrap_or_default()
        };
        let parents = parent_ids
            .iter()
            .map(|parent| {
                let subject = commit_message(&self.repo_root, parent)
                    .ok()
                    .and_then(|message| message.lines().next().map(str::to_string))
                    .unwrap_or_default();
                let at = branches(parent);
                let at = if at.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", at.join(", "))
                };
                format!("{} {subject}{at}", &parent[..7.min(parent.len())])
            })
            .collect();
        self.prompt_modal = Some(PromptModal::ReplayMerge {
            revert,
            hashes: hashes.to_vec(),
            merge,
            merges: merges.len(),
            parents,
            mainline: 1,
        });
        true
    }

    fn open_cherry_pick_editor(&mut self, hashes: &[String]) {
        let commits = match cherry_pick_plan(&self.repo_root, hashes) {
            Ok(commits) if !commits.is_empty() => commits,
            Ok(_) => return,
            Err(error) => {
                self.set_status(format!("Cannot cherry-pick: {error}"));
                return;
            }
        };
        let onto = self.cherry_pick_onto();
        self.active_tab = AppTab::Graph;
        self.rebase_editor = Some(RebaseEditorState::new(
            RebaseEditorKind::CherryPick { onto },
            commits,
            &HashSet::new(),
        ));
        // "Prompt before cherry-pick" off: apply the plan as listed, without the review step.
        if !self.config.cherry_pick_prompt_confirmation {
            self.start_rebase_editor();
        }
    }

    /// Opens the interactive rebase editor for the current branch, from the oldest of `hashes`
    /// to HEAD; with `reword` those commits start as Reword.
    fn open_branch_rebase_editor_ext(&mut self, hashes: &[String], reword: bool, autosquash: bool) {
        let (base, commits) = match branch_rebase_plan(&self.repo_root, hashes) {
            Ok(plan) => plan,
            Err(error) => {
                self.set_status(format!("Cannot rebase: {error}"));
                return;
            }
        };
        let Some(branch) = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.branch.clone())
        else {
            self.set_status("Check out a branch to rebase it.");
            return;
        };
        let base_label = match base.as_deref() {
            Some(base) => {
                let subject = commit_message(&self.repo_root, base)
                    .ok()
                    .and_then(|message| message.lines().next().map(str::to_string))
                    .unwrap_or_default();
                format!("{} {subject}", &base[..7.min(base.len())])
            }
            None => "its root commit".to_string(),
        };
        let published = commits.first().is_some_and(|oldest| {
            reword_impact(&self.repo_root, &oldest.hash).is_ok_and(|impact| impact.published)
        });
        let reworded: HashSet<String> = if reword {
            commits
                .iter()
                .filter(|commit| {
                    hashes
                        .iter()
                        .any(|hash| commit.hash.starts_with(hash.as_str()))
                })
                .map(|commit| commit.hash.clone())
                .collect()
        } else {
            HashSet::new()
        };
        self.active_tab = AppTab::Graph;
        let mut editor = RebaseEditorState::new(
            RebaseEditorKind::Branch {
                branch,
                base,
                base_label,
                published,
            },
            commits,
            &reworded,
        );
        if autosquash {
            editor.apply_autosquash();
        }
        self.rebase_editor = Some(editor);
    }

    fn open_branch_rebase_editor(&mut self, hashes: &[String], reword: bool) {
        self.open_branch_rebase_editor_ext(hashes, reword, false);
    }

    /// Runs the plan of the open rebase editor in the background and closes the editor.
    /// Where an interactive cherry-pick goes: the branch checked out, or HEAD's short id.
    fn cherry_pick_onto(&self) -> String {
        let repo = self.repo_state.as_ref();
        repo.and_then(|repo| repo.branch.clone())
            .or_else(|| {
                repo.and_then(|repo| repo.head.as_deref())
                    .map(|head| head[..7.min(head.len())].to_string())
            })
            .unwrap_or_else(|| "HEAD".to_string())
    }

    fn start_rebase_editor(&mut self) {
        // The editor names where the commits go; after a checkout they would go elsewhere.
        if let Some(RebaseEditorKind::CherryPick { onto }) =
            self.rebase_editor.as_ref().map(|editor| &editor.kind)
            && *onto != self.cherry_pick_onto()
        {
            let message = format!(
                "Cannot cherry-pick: the plan was made for '{onto}', and '{}' is checked out now. Open the editor again.",
                self.cherry_pick_onto()
            );
            self.rebase_editor = None;
            self.set_status(message);
            return;
        }
        let Some(editor) = self.rebase_editor.take() else {
            return;
        };
        let target = editor.target();
        let steps = editor.steps();
        let label = match editor.kind {
            RebaseEditorKind::CherryPick { .. } => "Interactive cherry-pick",
            RebaseEditorKind::Branch { .. } => "Interactive rebase",
        };
        self.queue_local_job(label, None, move |root| match run_interactive_rebase(root, &target, &steps) {
            Ok(RebaseOutcome::Finished) => Ok(format!("{label} completed")),
            Ok(RebaseOutcome::StoppedToEdit(commit)) => Ok(format!(
                "Stopped at {commit} to edit it: amend the commit (or commit more), then Continue"
            )),
            Err(error) => Err(format!("{label} failed: {error}")),
        });
    }

    /// Brings the conflicts panel into view (the inspector, on the working changes) and opens the
    /// next conflicted file in the merge tool.
    fn show_operation_panel(&mut self) {
        self.active_tab = AppTab::Graph;
        if !self.config.show_inspector {
            self.config.show_inspector = true;
            let _ = ctrlgit_core::config::save_config(&self.config);
        }
        self.selected_hashes.clear();
        self.selected_hashes.insert("WORKTREE".to_string());
        self.commit_detail = None;
        self.multi_commit_detail = None;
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

    /// Goes to the first conflicted file as soon as git stops on it, not once the whole
    /// repository is read again, which takes seconds on a long history. The refresh then fills
    /// in the conflicts panel around it.
    fn open_first_conflict_now(&mut self) {
        if self.inspector_state.conflict_editor.is_some() {
            return;
        }
        let Some(path) = get_unresolved_conflict_paths(&self.repo_root)
            .ok()
            .and_then(|paths| paths.into_iter().next())
        else {
            return;
        };
        if !self.config.show_inspector {
            self.config.show_inspector = true;
            let _ = ctrlgit_core::config::save_config(&self.config);
        }
        self.open_conflict_file(FileChange {
            status: "C".to_string(),
            path,
            old_path: None,
        });
    }

    /// Automatically opens the conflict resolution view as soon as a conflict is detected on a
    /// commit or working tree, without reopening it on periodic refreshes if the user closed it.
    fn maybe_auto_open_conflict_view(&mut self) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        if repo.working.conflicts.is_empty() {
            self.last_auto_opened_conflict_key = None;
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
        if self.last_auto_opened_conflict_key.as_deref() != Some(key.as_str()) {
            self.last_auto_opened_conflict_key = Some(key);
            self.show_operation_panel();
        }
    }

    /// Whether the left sidebar should be shown in the current view. During conflict resolution in
    /// the merge editor, it is hidden by default (`ctrlgit.conflicts.hideSidebar`) to give the
    /// side-by-side panes maximum horizontal space, unless manually toggled on; likewise while a
    /// file's diff, contents or history, or a comparison, fill the centre (`ctrlgit.diff.hideSidebar`).
    pub fn is_sidebar_visible(&self) -> bool {
        if self.active_tab == AppTab::Settings {
            return true;
        }
        if self.active_tab == AppTab::Graph && self.inspector_state.conflict_editor.is_some() {
            return self
                .conflict_sidebar_override
                .unwrap_or(!self.config.conflicts_hide_sidebar);
        }
        if self.code_view_open() && self.code_view_settled {
            return self
                .code_sidebar_override
                .unwrap_or(self.config.show_sidebar && !self.config.diff_hide_sidebar);
        }
        self.config.show_sidebar
    }

    /// Whether code fills the centre in place of the graph: a file's diff, its contents or its
    /// history, or the diff between two commits of the Compare tab.
    fn code_view_open(&self) -> bool {
        match self.active_tab {
            AppTab::Compare => true,
            AppTab::Reflog => false,
            AppTab::Graph => {
                self.rebase_editor.is_none()
                    && (self.inspector_state.selected_file.is_some()
                        || self.editor_file_path.is_some())
            }
            _ => false,
        }
    }

    fn toggle_sidebar(&mut self) {
        if self.active_tab == AppTab::Graph && self.inspector_state.conflict_editor.is_some() {
            let visible = self.is_sidebar_visible();
            self.conflict_sidebar_override = Some(!visible);
        } else if self.code_view_open() {
            let visible = self.is_sidebar_visible();
            self.code_sidebar_override = Some(!visible);
        } else {
            self.config.show_sidebar = !self.config.show_sidebar;
            let _ = ctrlgit_core::config::save_config(&self.config);
        }
    }

    /// What the history is read through: the path filter, or the search filtering it.
    fn history_filter(&self) -> Option<Filter> {
        if let Some(path) = &self.graph_path_filter {
            Some(Filter::Path {
                path: path.clone(),
                renamed_from: Vec::new(),
            })
        } else if self.graph_filter_active() {
            Some(Filter::Message {
                query: self.search_query.trim().to_string(),
            })
        } else {
            None
        }
    }

    /// Whether the graph shows only the commits git found for the search.
    fn graph_filter_active(&self) -> bool {
        self.graph_search_filter && !self.search_query.trim().is_empty()
    }

    /// Finds the graph search's query among the loaded commits, in their message, author or
    /// hash, when the query or the commits changed; the first one found is selected.
    fn update_graph_search(&mut self) {
        let query = self.search_query.trim().to_lowercase();
        let rows = self
            .repo_state
            .as_ref()
            .map_or(&[][..], |repo| repo.rows.as_slice());
        let key = (query.clone(), self.graph_rows_epoch);
        let active = self.graph_search_open && !query.is_empty() && !self.graph_search_filter;
        if !active {
            self.graph_search_hits.clear();
            self.graph_search_current = None;
            self.graph_search_key = None;
            self.graph_state.search_matches = None;
            return;
        }
        if self.graph_search_key.as_ref() == Some(&key) {
            return;
        }
        let query_changed = self
            .graph_search_key
            .as_ref()
            .is_none_or(|old| old.0 != key.0);
        let parsed_query = CommitSearchQuery::parse(&query);
        self.graph_search_hits = rows
            .iter()
            .filter(|row| row.hash != "WORKTREE")
            .filter(|row| {
                parsed_query.matches(&row.hash, &row.subject, &row.author, &row.email, row.date)
            })
            .map(|row| row.hash.clone())
            .collect();
        self.graph_state.search_matches = Some(self.graph_search_hits.iter().cloned().collect());
        self.graph_search_key = Some(key);
        if query_changed {
            self.graph_search_current = None;
            self.step_graph_search(true);
        } else {
            // More commits loaded: stay on the same one.
            let current = self
                .graph_search_current
                .and_then(|_| self.selected_hashes.iter().next().cloned());
            self.graph_search_current =
                current.and_then(|hash| self.graph_search_hits.iter().position(|h| *h == hash));
        }
    }

    /// Selects the next (or previous) commit the graph search found.
    fn step_graph_search(&mut self, forward: bool) {
        let count = self.graph_search_hits.len();
        if count == 0 {
            self.graph_search_current = None;
            return;
        }
        let next = match self.graph_search_current {
            Some(current) if forward => (current + 1) % count,
            Some(current) => (current + count - 1) % count,
            None => 0,
        };
        self.graph_search_current = Some(next);
        self.select_commit(self.graph_search_hits[next].clone());
    }

    /// The commit search, shown in the action bar while searching (Ctrl+F), as in GitKraken:
    /// the commits whose message, author or hash match are highlighted as you type and the
    /// others dimmed; Enter or Down goes to the next one, Shift+Enter or Up to the previous.
    /// The filter button shows only the matching commits of the whole history instead.
    fn render_graph_search(&mut self, ui: &mut egui::Ui) {
        let search_frame = egui::Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .stroke(Stroke::new(1.0, accent()))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(6, 3));
        let mut step = None;
        search_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let (ic_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                paint_codicon(ui.painter(), ic_rect, Codicon::Search, accent());

                let text_edit = egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text("Search commits...")
                    .desired_width(ui_px(130.0));
                let resp = ui.add(text_edit).on_hover_text("Message, author or SHA");
                if self.graph_search_focus {
                    resp.request_focus();
                    self.graph_search_focus = false;
                }
                let (enter, shift, up, down) = ui.input(|i| {
                    (
                        i.key_pressed(egui::Key::Enter),
                        i.modifiers.shift,
                        i.key_pressed(egui::Key::ArrowUp),
                        i.key_pressed(egui::Key::ArrowDown),
                    )
                });
                let trimmed = self.search_query.trim();
                let path_filter_target = if let Some(p) = trimmed.strip_prefix("path:") {
                    Some(p.trim())
                } else {
                    trimmed.strip_prefix("-- ").map(|p| p.trim())
                };

                if self.graph_search_filter {
                    if let Some(p) = path_filter_target
                        && enter
                        && !p.is_empty()
                    {
                        self.set_graph_path_filter(Some(p.to_string()));
                        self.search_query.clear();
                        self.graph_search_open = false;
                        return;
                    }
                    if resp.changed() || (resp.lost_focus() && enter) {
                        self.refresh_state();
                    }
                } else if (resp.lost_focus() && enter) || (resp.has_focus() && (up || down)) {
                    if let Some(p) = path_filter_target
                        && enter
                        && !p.is_empty()
                    {
                        self.set_graph_path_filter(Some(p.to_string()));
                        self.search_query.clear();
                        self.graph_search_open = false;
                        return;
                    }
                    step = Some(!(up || (enter && shift)));
                }
                if resp.lost_focus() && enter {
                    resp.request_focus();
                }

                if !self.search_query.trim().is_empty() {
                    let label = if self.graph_search_filter {
                        let count = self.repo_state.as_ref().map(|r| r.rows.len()).unwrap_or(0);
                        let more = self
                            .repo_state
                            .as_ref()
                            .map(|r| r.has_more)
                            .unwrap_or(false);
                        if more {
                            format!("{}+", count)
                        } else {
                            format!("{}", count)
                        }
                    } else if self.graph_search_hits.is_empty() {
                        "No results".to_string()
                    } else {
                        let current = self
                            .graph_search_current
                            .map_or("?".to_string(), |c| (c + 1).to_string());
                        format!("{} of {}", current, self.graph_search_hits.len())
                    };
                    let missing = !self.graph_search_filter && self.graph_search_hits.is_empty();
                    ui.label(
                        egui::RichText::new(label)
                            .font(font_small())
                            .color(if missing { danger() } else { text_dim() }),
                    );
                }
                if !self.graph_search_filter {
                    let has_hits = !self.graph_search_hits.is_empty();
                    step = crate::toolbar::arrow_steps(
                        ui,
                        11.0,
                        has_hits,
                        "Previous Result (Shift+Enter, Up)",
                        "Next Result (Enter, Down)",
                    )
                    .or(step);
                }
                if codicon_icon_toggle_button(
                    ui,
                    Codicon::Filter,
                    11.0,
                    self.graph_search_filter,
                    "Show only matching commits (searches the whole history)",
                )
                .clicked()
                {
                    self.graph_search_filter = !self.graph_search_filter;
                    if !self.search_query.trim().is_empty() {
                        self.refresh_state();
                    }
                }

                if codicon_icon_button(ui, Codicon::Close, 11.0, "Close search (Esc)").clicked() {
                    self.close_graph_search();
                }
            });
        });
        if let Some(forward) = step {
            self.step_graph_search(forward);
        }
    }

    /// Filters the commit graph to show only commits that modified the specified path.
    pub fn set_graph_path_filter(&mut self, path: Option<String>) {
        let clean = path
            .map(|p| p.trim().trim_start_matches('/').to_string())
            .filter(|p| !p.is_empty());
        if self.graph_path_filter == clean {
            return;
        }
        self.graph_path_filter = clean.clone();
        self.selected_hashes.clear();
        self.commit_detail = None;
        self.multi_commit_detail = None;
        if let Some(p) = &clean {
            self.set_status(format!("Filtering commit graph by path: '{}'", p));
        } else {
            self.set_status("Cleared path filter");
        }
        self.refresh_state();
    }

    /// Closes the graph search; a filtered graph shows every commit again.
    fn close_graph_search(&mut self) {
        let was_filtered = self.graph_filter_active();
        self.graph_search_open = false;
        self.search_query.clear();
        self.update_graph_search();
        if was_filtered {
            self.refresh_state();
        }
    }

    fn open_conflict_file(&mut self, mut file: FileChange) {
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
                self.inspector_state.clear_file_selection();
                self.inspector_state.selected_files.insert(file.path);
                self.selected_hashes.clear();
                self.selected_hashes.insert("WORKTREE".to_string());
                self.commit_detail = None;
                self.multi_commit_detail = None;
                self.active_tab = AppTab::Graph;
            }
            Err(error) => {
                self.set_status(format!("Could not open conflict: {}", error));
            }
        }
    }

    /// Shows the next question git or ssh asked, one at a time. A notice (touch the security
    /// key) waits for no answer: it goes to the status bar.
    fn take_askpass_question(&mut self, ctx: &egui::Context) {
        if self.askpass_dialog.is_some() {
            return;
        }
        let Some(request) = self
            .askpass
            .as_ref()
            .and_then(|server| server.next_request())
        else {
            return;
        };
        if request.kind == ctrlgit_core::askpass::PromptKind::Notice {
            self.set_status(request.prompt.trim().to_string());
            request.answer(String::new());
            return;
        }
        if !self.window_focused {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
        self.askpass_dialog = Some(crate::askpass_dialog::AskpassDialog::new(request));
    }

    /// Whether a Git action runs in the repository shown.
    pub fn git_action_running(&self) -> bool {
        self.git_actions.contains_key(&self.repo_root)
    }

    /// Whether CtrlGit is writing to the repository at `root`, or will: a Git action, a local
    /// job queued or running, the background fetch.
    fn repo_busy(&self, root: &str) -> bool {
        self.git_actions.contains_key(root)
            || self.repo_work.pending_in(root) > 0
            || (self.auto_fetch_running && root == self.repo_root)
    }

    /// What runs in the repository shown, for the toolbar: the action's or local job's label.
    fn running_here(&self) -> Option<String> {
        self.git_actions
            .get(&self.repo_root)
            .cloned()
            .or_else(|| {
                self.repo_work
                    .running_in(&self.repo_root)
                    .map(str::to_string)
            })
            .or_else(|| {
                self.auto_fetch_running
                    .then(|| "Background fetch".to_string())
            })
    }

    /// Stops the git commands running in the repository shown, and what waits to run there.
    pub fn cancel_repo_work(&mut self) {
        let root = self.repo_root.clone();
        self.repo_work.cancel(&root);
        self.set_status("Cancelling…");
    }

    fn run_git_action_async<F>(&mut self, label: &'static str, action: F)
    where
        F: FnOnce(String) -> Result<(), String> + Send + 'static,
    {
        if self.git_action_running() {
            self.set_status("A Git operation is already running");
            return;
        }
        self.redo_available = false;

        let root = self.repo_root.clone();
        self.git_actions.insert(root.clone(), label.to_string());
        self.set_status(format!("{}…", label));
        let tx = self.git_action_tx.clone();
        let lock = self.repo_work.locks.of(&root);
        let cancel = self.repo_work.cancel_flag(&root);
        let repaint = self.repaint.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("ctrlgit-git-action".into())
            .spawn(move || {
                // After the writes queued before it in this repository.
                let result = {
                    let _writing = repo_work::hold(&lock);
                    repo_work::run_caught(|| {
                        ctrlgit_core::git::exec::cancellable(cancel, || action(root.clone()))
                    })
                    .and_then(|result| result)
                };
                let _ = tx.send((root, label.to_string(), result));
                repaint.request_repaint();
            })
        {
            self.git_actions.remove(&self.repo_root);
            self.set_status(format!("Could not start {}: {}", label, error));
        }
    }

    /// Loads a file's diff on a worker thread so a click never blocks the window on git. With
    /// `show_loading` the panel shows a spinner until it arrives; otherwise (background
    /// refreshes) the current diff stays on screen and is replaced in place.
    fn request_file_diff(&mut self, source: DiffSource, file: &FileChange, show_loading: bool) {
        self.active_diff_source = Some(source.clone());
        self.diff_request_id += 1;
        let id = self.diff_request_id;
        let encoding = self.file_encodings.get(&file.path).cloned();
        if encoding.is_none()
            && let Some(diff) = cached_change_diff(&self.repo_root, &source, file)
        {
            // Seen before or prefetched: it shows on the next frame, without a spinner.
            self.diff_loading = false;
            let root = self.repo_root.clone();
            let _ = self
                .diff_tx
                .send((id, root, file.path.clone(), Ok(diff), None));
            self.repaint.request_repaint();
            return;
        }
        if show_loading {
            self.diff_loading = true;
            self.inspector_state.diff_content = Some("".into());
        }
        let tx = self.diff_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let file = file.clone();
        let size_checked = !self
            .large_diffs_shown
            .contains(&(root.clone(), file.path.clone()));
        // On the diff reader: a newer click replaces this one if it hasn't started yet.
        let spawned = self.diff_reader.submit(move || {
            if size_checked
                && let Some(size) = ctrlgit_core::ops::change_diff_size(&root, &source, &file)
                    .filter(|size| *size > ctrlgit_core::ops::DIFF_SIZE_LIMIT)
            {
                let _ = tx.send((id, root, file.path, Err(DiffFailure::TooLarge(size)), None));
                repaint.request_repaint();
                return;
            }
            let (result, read_in) = match encoding {
                Some(encoding) => {
                    match ctrlgit_core::ops::get_change_diff_in_encoding(
                        &root, &source, &file, &encoding,
                    ) {
                        Ok((diff, name)) => (Ok(diff), Some(name)),
                        Err(e) => (Err(DiffFailure::Git(e.to_string())), None),
                    }
                }
                None => (
                    get_change_diff(&root, &source, &file)
                        .map_err(|e| DiffFailure::Git(e.to_string())),
                    None,
                ),
            };
            let _ = tx.send((id, root, file.path, result, read_in));
            repaint.request_repaint();
        });
        if !spawned {
            self.diff_loading = false;
        }
    }

    /// Queues a local Git job on the serial worker. The window stays responsive; the status bar
    /// shows `label…` until it finishes, then the repository is refreshed.
    /// Returns whether the job was queued.
    fn queue_local_job<F>(&mut self, label: &str, follow_up: Option<JobFollowUp>, job: F) -> bool
    where
        F: FnOnce(&str) -> Result<String, String> + Send + 'static,
    {
        self.redo_available = false;
        let root = self.repo_root.clone();
        if !self.repo_work.queue(&root, label, Box::new(job), follow_up) {
            self.set_status(format!("Could not start {label}"));
            return false;
        }
        self.local_jobs_pending += 1;
        self.set_status(format!("{label}…"));
        true
    }

    /// Queues a Git LFS command, from the palette or (with its follow-up) the Settings page.
    fn queue_lfs_action(
        &mut self,
        action: crate::settings::LfsAction,
        follow_up: Option<JobFollowUp>,
    ) {
        let label = action.label();
        let settings = matches!(follow_up, Some(JobFollowUp::LfsSettings(_)));
        let done = action.clone();
        if !self.queue_local_job(&label, follow_up, move |root| action.run(root)) && settings {
            self.settings_state
                .lfs_action_done(&done, &Err(format!("Could not start {label}")));
        }
    }

    /// Writes the name and email typed on the Settings page with `git config`, in the
    /// repository's queue; the page says what git answered. `--global` also works with no
    /// repository open, from the temporary folder.
    fn apply_identity(&mut self, scope: crate::settings::IdentityScope) {
        let name = self.settings_state.git_name_input.trim().to_string();
        let email = self.settings_state.git_email_input.trim().to_string();
        if name.is_empty() || email.is_empty() {
            self.settings_state.identity_applied(&Err(
                "Could not set the git identity: type a name and an email".to_string(),
            ));
            return;
        }
        let global = scope == crate::settings::IdentityScope::Global;
        let label = if global {
            "Setting the global git identity"
        } else {
            "Setting the repository's git identity"
        };
        let queued =
            self.queue_local_job(label, Some(JobFollowUp::IdentitySettings), move |root| {
                let dir = if root.is_empty() {
                    std::env::temp_dir().to_string_lossy().into_owned()
                } else {
                    root.to_string()
                };
                for (key, value) in [("user.name", &name), ("user.email", &email)] {
                    let mut args = vec!["config"];
                    if global {
                        args.push("--global");
                    }
                    args.extend([key, value.as_str()]);
                    git_exec(&dir, &args)
                        .map_err(|e| format!("Could not set the git identity: {e}"))?;
                }
                Ok(if global {
                    "Updated the global git identity".to_string()
                } else {
                    "Updated the repository's git identity".to_string()
                })
            });
        if !queued {
            self.settings_state
                .identity_applied(&Err(format!("Could not start {label}")));
        }
    }

    /// Brings one file of the stash shown back into the working tree and keeps the stash, which
    /// stays selected so more of its files can follow.
    fn apply_stash_file(&mut self, file: FileChange) {
        let Some(detail) = self.commit_detail.as_ref() else {
            return;
        };
        let stash = detail.hash.clone();
        let untracked = detail.is_untracked_file(&file);
        self.queue_local_job(
            &format!("Applying '{}' from stash", file.path),
            None,
            move |root| match stash_apply_file(root, &stash, &file, untracked) {
                Ok(false) => Ok(format!("Applied '{}' from stash", file.path)),
                Ok(true) => Ok(format!(
                    "Applied '{}' from stash with conflicts to resolve",
                    file.path
                )),
                Err(e) => Err(format!("Apply file from stash failed: {e}")),
            },
        );
    }

    /// Ticking Amend fills an empty message box with the last commit's message, which Amend
    /// would otherwise replace with whatever is typed, and notes whether that commit is already
    /// pushed. Unticking takes the message back out if it was not edited.
    fn amend_toggled(&mut self, amend: bool) {
        let state = &mut self.inspector_state;
        if !amend {
            if let Some((summary, description)) = state.amend_prefill.take()
                && state.commit_message == summary
                && state.commit_description == description
            {
                state.commit_message.clear();
                state.commit_description.clear();
            }
            state.amend_published = false;
            return;
        }
        let Some(head) = self.repo_state.as_ref().and_then(|repo| repo.head.clone()) else {
            return;
        };
        state.amend_published =
            reword_impact(&self.repo_root, &head).is_ok_and(|impact| impact.published);
        if state.commit_message.trim().is_empty() && state.commit_description.trim().is_empty() {
            match commit_message(&self.repo_root, &head) {
                Ok(message) => {
                    let (summary, description) =
                        crate::inspector::panel_kit::split_message(&message);
                    state.commit_message = summary.clone();
                    state.commit_description = description.clone();
                    state.amend_prefill = Some((summary, description));
                }
                Err(error) => {
                    self.set_status(format!("Could not read the last commit message: {error}"))
                }
            }
        }
    }

    /// Puts back the message of a commit git refused. Something typed since then is kept, with
    /// the refused message after it, so neither is lost.
    fn restore_commit_message(&mut self, summary: String, description: String) {
        let state = &mut self.inspector_state;
        if state.commit_message.trim().is_empty() && state.commit_description.trim().is_empty() {
            state.commit_message = summary;
            state.commit_description = description;
        } else {
            let refused = crate::inspector::panel_kit::full_message(&summary, &description);
            if !state.commit_description.is_empty() {
                state.commit_description.push_str("\n\n");
            }
            state.commit_description.push_str(&refused);
        }
    }

    /// Runs what a successful local job asks for.
    fn after_local_job(&mut self, follow_up: JobFollowUp) {
        match follow_up {
            JobFollowUp::Checkout { target } => self.update_submodules_after_checkout(&target),
            JobFollowUp::DeleteBranch { .. } => {}
            JobFollowUp::RenameBranch { old, new } => {
                if self.muted_branches.remove(&old) {
                    self.muted_branches.insert(new);
                    self.sidebar_state.muted_branches = self.muted_branches.clone();
                }
            }
            JobFollowUp::RenameRemote { old, new } => {
                let prefix = format!("{old}/");
                let renamed: Vec<String> = self
                    .muted_branches
                    .iter()
                    .filter(|name| name.starts_with(&prefix))
                    .cloned()
                    .collect();
                for name in renamed {
                    self.muted_branches.remove(&name);
                    self.muted_branches
                        .insert(format!("{new}/{}", &name[prefix.len()..]));
                }
                self.sidebar_state.muted_branches = self.muted_branches.clone();
            }
            JobFollowUp::OpenRepository { path } => self.open_repository(path),
            JobFollowUp::Undone => self.redo_available = true,
            JobFollowUp::LfsSettings(_) | JobFollowUp::IdentitySettings => {}
            JobFollowUp::Commit { .. } => {
                // Amend applies to one commit, as in other GUIs: the next one is a new commit.
                self.inspector_state.amend = false;
                self.inspector_state.amend_prefill = None;
            }
            JobFollowUp::ReloadDiff { file, source } => {
                let still_selected = self
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|selected| selected.path == file.path);
                if still_selected {
                    // The same diff, without the lines just staged: it stays where it was.
                    self.inspector_state.diff_selection.clear_selection();
                    self.request_file_diff(source, &file, false);
                    self.diff_close_if_empty = Some(self.diff_request_id);
                }
            }
        }
    }

    /// Loads a commit's details on a worker thread; the inspector shows a spinner meanwhile.
    fn request_commit_detail(&mut self, hash: &str) {
        self.commit_detail_request_id += 1;
        let id = self.commit_detail_request_id;
        if let Some(detail) = cached_commit_detail(&self.repo_root, hash) {
            // Seen before or prefetched: it shows on the next frame, without a spinner.
            self.commit_detail_loading = None;
            let root = self.repo_root.clone();
            let _ = self
                .commit_detail_tx
                .send((id, root, hash.to_string(), Ok(Some(detail))));
            self.repaint.request_repaint();
            return;
        }
        self.commit_detail_loading = Some(hash.to_string());
        let tx = self.commit_detail_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let hash = hash.to_string();
        // On the details reader: a newer selection replaces this one if it hasn't started yet.
        let spawned = self.detail_reader.submit(move || {
            let result = get_commit_detail(&root, &hash).map_err(|e| e.to_string());
            let _ = tx.send((id, root, hash, result));
            repaint.request_repaint();
        });
        if !spawned {
            self.commit_detail_loading = None;
        }
    }

    /// Reads ahead what the next click on the shown commit will likely want: its files' diffs
    /// and the details of the commits next to it in the graph.
    fn prefetch_around_commit(&mut self) {
        /// Files read before the neighbours (the ones clicked first), and in all.
        const FIRST_FILES: usize = 6;
        const MAX_FILES: usize = 80;
        let Some(detail) = self.commit_detail.as_ref() else {
            return;
        };
        let source = DiffSource::Commit {
            hash: detail.hash.clone(),
            parent: detail.parents.first().cloned(),
        };
        let file_task = |file: &FileChange| PrefetchTask::FileDiff {
            source: source.clone(),
            path: file.path.clone(),
        };
        // A stash's untracked files, against nothing in its third parent.
        let untracked_source = detail.parents.get(2).map(|snapshot| DiffSource::Commit {
            hash: snapshot.clone(),
            parent: None,
        });
        let untracked_files = detail
            .untracked
            .iter()
            .flat_map(|untracked| &untracked.files)
            .filter_map(|file| {
                Some(PrefetchTask::FileDiff {
                    source: untracked_source.clone()?,
                    path: file.path.clone(),
                })
            });
        let mut ordered = detail.files.iter().map(file_task).chain(untracked_files);
        let mut tasks: Vec<PrefetchTask> = ordered.by_ref().take(FIRST_FILES).collect();
        if let Some(repo) = self.repo_state.as_ref()
            && let Some(index) = repo.rows.iter().position(|row| row.hash == detail.hash)
        {
            let neighbours = [
                index + 1,
                index.wrapping_sub(1),
                index + 2,
                index.wrapping_sub(2),
            ];
            tasks.extend(
                neighbours
                    .iter()
                    .filter_map(|&i| repo.rows.get(i))
                    .map(|row| PrefetchTask::CommitDetail {
                        hash: row.hash.clone(),
                    }),
            );
        }
        tasks.extend(ordered.take(MAX_FILES - FIRST_FILES));
        prefetch(&self.repo_root, tasks);
    }

    /// Opens the first changed file of the commit shown in the inspector.
    fn open_first_commit_file(&mut self) {
        let Some(detail) = self.commit_detail.as_ref() else {
            return;
        };
        // A stash of only untracked files has no changed files: open the first of those.
        let first = detail
            .files
            .first()
            .or_else(|| detail.untracked.as_ref().and_then(|u| u.files.first()));
        let Some(first) = first.cloned() else {
            return;
        };
        let source = detail.diff_source_for(&first);
        self.inspector_state.selected_file = Some(first.clone());
        self.request_file_diff(source, &first, true);
    }

    /// Recreates a local tag that exists only on `remote`, in the background (network).
    fn restore_remote_tag(&mut self, remote: String, tag: String) {
        self.run_git_action_async("Restore tag", move |root| {
            fetch_remote_tag(&root, &remote, &tag).map_err(|e| e.to_string())
        });
    }

    /// Reads the open file in the encoding picked for it (UTF-8 unless one was).
    fn load_editor_file(&mut self, path: &str) {
        use ctrlgit_core::encoding;
        self.image_diff_state.reset_cache();
        if is_raster_image_path(path) {
            // No text: the image is read on a thread when it is drawn.
            self.editor_has_invalid_text = false;
            self.editor_encoding = encoding::UTF8;
            self.editor_file_content = Some("".into());
            return;
        }
        match ctrlgit_core::ops::get_file_bytes(&self.repo_root, path) {
            Ok(bytes) => {
                let choice = self
                    .file_encodings
                    .get(path)
                    .map_or(encoding::UTF8, String::as_str);
                let (content, name) = encoding::decode(&bytes, choice);
                self.editor_has_invalid_text = content.contains('\u{FFFD}');
                self.editor_encoding = name;
                self.editor_file_content = Some(content.into());
            }
            Err(e) => {
                self.editor_has_invalid_text = false;
                self.editor_encoding = encoding::UTF8;
                self.editor_file_content = Some(format!("Error reading file: {}", e).into());
            }
        }
    }

    /// What to say when a merge, rebase, cherry-pick, revert, pull or stash stopped on conflicts:
    /// git reports that as a failure (or with rerere's "Recorded preimage" first), but it is the
    /// expected stop before resolving them. `None` when `error` is something else.
    fn conflict_stop_message(&self, error: &str) -> Option<String> {
        let lower = error.to_lowercase();
        let about_conflicts = ["conflict", "preimage", "could not apply", "fix them up"]
            .iter()
            .any(|hint| lower.contains(hint));
        if !about_conflicts {
            return None;
        }
        let count = get_unresolved_conflict_paths(&self.repo_root).ok()?.len();
        (count > 0).then(|| {
            let files = if count == 1 {
                "1 conflicted file".to_string()
            } else {
                format!("{count} conflicted files")
            };
            format!("Stopped on {files}: resolve them (Resolve Conflicts), then continue, or abort")
        })
    }

    /// What the open diff shows a file of, for its bar: the stash (`stash@{1}`), the commit,
    /// the commits compared, or the staged or unstaged changes; with a tooltip naming it.
    fn diff_context(&self) -> Option<(Codicon, String, egui::Color32, String)> {
        if self.inspector_state.is_working_tree {
            return Some(if self.inspector_state.is_staged {
                (
                    Codicon::Check,
                    "Staged".to_string(),
                    success(),
                    "Staged changes, in the index".to_string(),
                )
            } else {
                (
                    Codicon::Edit,
                    "Working Tree".to_string(),
                    warning(),
                    "Changes in the working tree, not staged".to_string(),
                )
            });
        }
        if let Some(md) = &self.multi_commit_detail {
            let short = |h: &str| h[..7.min(h.len())].to_string();
            return Some((
                Codicon::GitCompare,
                format!("{}..{}", short(&md.base), short(&md.target)),
                info(),
                format!("Changes from {} to {}", md.base, md.target),
            ));
        }
        let d = self.commit_detail.as_ref()?;
        let stash = self
            .repo_state
            .as_ref()?
            .stashes
            .iter()
            .find(|st| st.hash == d.hash);
        Some(match stash {
            Some(st) => (
                Codicon::Stash,
                st.r#ref.clone(),
                purple(),
                format!("{}: {}", st.r#ref, st.message),
            ),
            None => (
                Codicon::GitCommit,
                d.hash[..7.min(d.hash.len())].to_string(),
                info(),
                format!("Commit {}: {}", &d.hash[..7.min(d.hash.len())], d.subject),
            ),
        })
    }

    pub fn open_editor_file(&mut self, path: String) {
        self.active_tab = AppTab::Graph;
        self.inspector_state.conflict_editor = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.diff_blame_active = false;
        self.diff_blame_result = None;
        self.editor_edit_mode = false;
        self.editor_file_path = Some(path.clone());
        self.editor_view = CodeViewState::default();
        self.load_editor_file(&path);
        self.editor_blame_result = None;
        self.editor_blame_active &= !is_raster_image_path(&path);
        if self.editor_blame_active {
            self.request_blame(BlameTarget::Editor, path.clone(), (None, path));
        }
    }

    pub fn open_file_in_editor(&mut self, path: String) {
        self.open_editor_file(path.clone());
        if is_raster_image_path(&path) {
            return;
        }
        self.editor_edit_mode = true;
        self.editor_blame_active = false;
        self.editor_history_active = false;
        let target_line = self
            .inspector_state
            .diff_selection
            .target_file_line()
            .or_else(|| {
                self.editor_view
                    .selection
                    .map(|s| s.caret.line as usize + 1)
            });
        if let Some(editor) = self.editors.get_mut(&path) {
            editor.reload_if_clean(&self.repo_root);
            if let Some(line) = target_line {
                editor.pending_scroll_line = Some(line);
            }
        } else if let Ok(mut editor) = CodeEditor::open(&self.repo_root, &path) {
            if let Some(line) = target_line {
                editor.pending_scroll_line = Some(line);
            }
            self.editors.insert(path, editor);
        }
    }

    pub fn reveal_path_in_folder(&mut self, rel_path: &str) {
        let candidate = if std::path::Path::new(rel_path).is_absolute() {
            std::path::PathBuf::from(rel_path)
        } else {
            std::path::Path::new(&self.repo_root).join(rel_path)
        };
        let target_dir = if candidate.is_dir() {
            candidate
        } else if let Some(parent) = candidate.parent()
            && parent.exists()
        {
            parent.to_path_buf()
        } else {
            std::path::PathBuf::from(&self.repo_root)
        };
        match open::that_detached(&target_dir) {
            Ok(()) => self.set_status(format!("Opened '{}' in file manager", rel_path)),
            Err(e) => self.set_status(format!(
                "Could not reveal '{}' in file manager: {}",
                rel_path, e
            )),
        }
    }

    /// Runs `git blame` on a worker thread: on a long history it takes seconds, and the view
    /// shows its loading state meanwhile instead of freezing the window.
    fn request_blame(&mut self, target: BlameTarget, path: String, source: BlameSource) {
        self.blame_request_id += 1;
        let id = self.blame_request_id;
        let tx = self.blame_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let ignore_whitespace_and_moves = self.config.blame_ignore_whitespace_and_moves;
        self.blame_options = (self.config.blame_enabled, ignore_whitespace_and_moves);
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-blame".into())
            .spawn(move || {
                let (rev, blamed) = source;
                let result = match rev {
                    Some(rev) => ctrlgit_core::ops::get_file_blame_at(
                        &root,
                        &rev,
                        &blamed,
                        ignore_whitespace_and_moves,
                    ),
                    None => get_file_blame_with(&root, &blamed, ignore_whitespace_and_moves),
                }
                .map_err(|e| e.to_string());
                let _ = tx.send((id, root, path, target, result));
                repaint.request_repaint();
            });
        if let Err(error) = spawned {
            self.set_status(format!("Blame failed: {}", error));
        }
    }

    /// Reads the files changed across a multi-commit selection on a worker thread: it runs
    /// `git diff`, which costs a second per click where starting a process is slow. Falls back
    /// to `oldest` as the base when `base` (the oldest commit's parent) can't be read.
    fn request_multi_files(&mut self, base: String, oldest: String, target: String) {
        self.multi_files_request_id += 1;
        let id = self.multi_files_request_id;
        let tx = self.multi_files_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-multi-files".into())
            .spawn(move || {
                let files = get_compare_files(&root, &base, &target)
                    .or_else(|_| get_compare_files(&root, &oldest, &target))
                    .map_err(|e| e.to_string());
                let _ = tx.send((id, root, base, target, files));
                repaint.request_repaint();
            });
        if spawned.is_err()
            && let Some(detail) = self.multi_commit_detail.as_mut()
        {
            detail.loading = false;
        }
    }

    /// Switches between unified and side-by-side diffs and remembers the choice: it is the
    /// "Default Diff Presentation" setting.
    fn set_diff_mode(&mut self, mode: DiffMode) {
        self.inspector_state.diff_mode = mode;
        let style = diff_style_of(mode);
        if self.config.diff_style != style {
            self.config.diff_style = style.to_string();
            let _ = ctrlgit_core::config::save_config(&self.config);
        }
    }

    /// Whether the open file shows its diff, not its contents, blame or history.
    fn diff_shown(&self) -> bool {
        !self.diff_file_mode && !self.diff_blame_active && !self.diff_history_active
    }

    fn set_file_view(&mut self, tree: bool) {
        self.inspector_state.tree_mode = tree;
        if self.config.files_tree_view != tree {
            self.config.files_tree_view = tree;
            let _ = ctrlgit_core::config::save_config(&self.config);
        }
    }

    /// Follows "Collapse unchanged regions": diffs read from now on use the new context, and
    /// the ones on screen are read again.
    fn apply_diff_context_setting(&mut self) {
        let collapse = self.config.flow_diff_collapse_unchanged;
        if collapse == self.diff_collapse_unchanged {
            return;
        }
        self.diff_collapse_unchanged = collapse;
        set_collapse_unchanged(collapse);
        self.clear_compare_diffs();
        self.reload_open_diff();
        // The whole file or only the changes: the line at the top of the view stays there
        // when the new diff arrives (`DiffSelectionState`'s anchor).
    }

    /// Reads the open diff, too large to read unasked, now that the user asked: this file's
    /// diff is read whatever its size until CtrlGit closes.
    fn show_large_diff(&mut self) {
        let Some(file) = self.inspector_state.selected_file.as_ref() else {
            return;
        };
        self.large_diffs_shown
            .insert((self.repo_root.clone(), file.path.clone()));
        self.diff_too_large = None;
        self.diff_loading = true;
        self.reload_open_diff();
    }

    /// Reads the open diff again (another context, another encoding), keeping it on screen
    /// until the new one arrives.
    fn reload_open_diff(&mut self) {
        let Some(file) = self.inspector_state.selected_file.clone() else {
            return;
        };
        if self.inspector_state.conflict_editor.is_some() {
            return;
        }
        let source = if self.inspector_state.is_working_tree {
            if self.inspector_state.is_staged {
                DiffSource::Staged
            } else {
                DiffSource::Unstaged
            }
        } else if let Some(md) = self.multi_commit_detail.as_ref() {
            DiffSource::Compare {
                from: md.base.clone(),
                to: md.target.clone(),
            }
        } else if let Some(detail) = self.commit_detail.as_ref() {
            detail.diff_source_for(&file)
        } else {
            return;
        };
        self.inspector_state.diff_selection.clear_selection();
        self.request_file_diff(source, &file, false);
    }

    /// Reads the open diff or file in `choice` (an encoding name, or `encoding::GUESS`); UTF-8
    /// is the default, so it forgets the file's choice.
    fn set_file_encoding(&mut self, path: &str, choice: String) {
        if choice == ctrlgit_core::encoding::UTF8 {
            self.file_encodings.remove(path);
        } else {
            self.file_encodings.insert(path.to_string(), choice);
        }
        if self.editor_file_path.as_deref() == Some(path) {
            self.load_editor_file(path);
        }
        if self
            .inspector_state
            .selected_file
            .as_ref()
            .is_some_and(|file| file.path == path)
        {
            self.reload_open_diff();
        }
    }

    /// The patch that stages, unstages or discards the lines selected in the open diff `diff`.
    /// When it is shown without its whitespace-only changes, the patch is made from the diff
    /// git gave, with the selected lines mapped back to it.
    fn build_diff_selection_patch(
        &self,
        diff: &std::sync::Arc<str>,
        path: &str,
        mode: SelectedPatchMode,
    ) -> Option<String> {
        let selected = &self.inspector_state.diff_selection.selected_lines;
        match &self.diff_whitespace_hidden {
            // The text shown is the one read without them (the same allocation, not a copy).
            Some((shown, raw, map)) if std::sync::Arc::ptr_eq(shown, diff) => {
                let lines = selected
                    .iter()
                    .filter_map(|&(hunk, line)| map.get(hunk)?.get(line).copied().flatten())
                    .map(|(hunk, line)| (hunk as usize, line as usize))
                    .collect();
                build_selected_patch(raw, path, &lines, mode)
            }
            _ => build_selected_patch(diff, path, selected, mode),
        }
    }

    /// Builds a patch for an entire hunk (`hunk_idx`), mapping lines back to raw if whitespace
    /// changes are hidden.
    fn build_hunk_patch(
        &self,
        diff: &std::sync::Arc<str>,
        path: &str,
        hunk_idx: usize,
        mode: SelectedPatchMode,
    ) -> Option<String> {
        match &self.diff_whitespace_hidden {
            Some((shown, raw, map)) if std::sync::Arc::ptr_eq(shown, diff) => {
                let mut lines = std::collections::HashSet::new();
                if let Some(hunk_map) = map.get(hunk_idx) {
                    for (raw_hunk, raw_line) in hunk_map.iter().flatten() {
                        lines.insert((*raw_hunk as usize, *raw_line as usize));
                    }
                }
                build_selected_patch(raw, path, &lines, mode)
            }
            _ => build_hunk_patch(diff, path, hunk_idx, mode),
        }
    }

    /// Shows or hides changes that are only whitespace at the start or end of lines, and reads
    /// the open diff and the Compare diffs again.
    fn toggle_trim_whitespace(&mut self) {
        self.config.diff_ignore_trim_whitespace = !self.config.diff_ignore_trim_whitespace;
        let _ = ctrlgit_core::config::save_config(&self.config);
        self.clear_compare_diffs();
        self.reload_open_diff();
    }

    /// Switches the diff between the changes with a few lines around them and the whole file,
    /// and remembers it ("Collapse unchanged regions"); the open diff is read again.
    fn toggle_collapse_unchanged(&mut self) {
        self.config.flow_diff_collapse_unchanged = !self.config.flow_diff_collapse_unchanged;
        let _ = ctrlgit_core::config::save_config(&self.config);
        self.apply_diff_context_setting();
    }

    /// Turns word wrap in the diff and file views on or off, and remembers it.
    fn toggle_word_wrap(&mut self) {
        self.config.diff_word_wrap = !self.config.diff_word_wrap;
        let _ = ctrlgit_core::config::save_config(&self.config);
    }

    /// Follows the blame settings: turning blame off closes the blames on screen; changing
    /// `-w -M` reads them again.
    fn apply_blame_settings(&mut self) {
        let options = (
            self.config.blame_enabled,
            self.config.blame_ignore_whitespace_and_moves,
        );
        if options == self.blame_options {
            return;
        }
        self.blame_options = options;
        self.editor_blame_result = None;
        self.diff_blame_result = None;
        self.diff_blame_source = None;
        if !self.config.blame_enabled {
            self.editor_blame_active = false;
            self.diff_blame_active = false;
            return;
        }
        self.diff_blame_source = None;
        if self.editor_blame_active
            && let Some(path) = self.editor_file_path.clone()
        {
            self.request_blame(BlameTarget::Editor, path.clone(), (None, path));
        }
    }

    /// The version of `file` the open diff shows, which its blame is about: the working tree's,
    /// or `HEAD`'s when the file is gone from it, or the selected commit's.
    fn diff_blame_source_of(&self, file: &FileChange) -> BlameSource {
        if self.inspector_state.is_working_tree {
            let gone = file.status.contains('D');
            return (gone.then(|| "HEAD".to_string()), file.path.clone());
        }
        match self.committed_version(file) {
            Some((rev, path)) => (Some(rev), path),
            None => (None, file.path.clone()),
        }
    }

    /// Keeps the blame on screen the one of what is open: stepping to another file or opening
    /// another diff leaves the blame showing.
    fn keep_diff_blame_on(&mut self, file: &FileChange) {
        let source = self.diff_blame_source_of(file);
        if self.diff_blame_source.as_ref() != Some(&source) {
            self.diff_blame_result = None;
            self.diff_blame_source = Some(source.clone());
            self.request_blame(BlameTarget::Diff, file.path.clone(), source);
        }
    }

    /// Shows a finished blame if the view that asked for it still shows that file.
    fn receive_blame(&mut self, message: BlameMessage) {
        let (id, root, path, target, result) = message;
        if id != self.blame_request_id || root != self.repo_root {
            return;
        }
        let (active, wanted) = match target {
            BlameTarget::Editor => (
                self.editor_blame_active,
                self.editor_file_path.as_deref() == Some(path.as_str()),
            ),
            BlameTarget::Diff => (
                self.diff_blame_active,
                self.inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|file| file.path == path),
            ),
        };
        if !active || !wanted {
            return;
        }
        match (result, target) {
            (Ok(blame), BlameTarget::Editor) => self.editor_blame_result = Some(blame),
            (Ok(blame), BlameTarget::Diff) => self.diff_blame_result = Some(blame),
            (Err(error), _) => {
                match target {
                    BlameTarget::Editor => self.editor_blame_active = false,
                    BlameTarget::Diff => self.diff_blame_active = false,
                }
                self.set_status(format!("Blame failed: {}", error));
            }
        }
    }

    /// Hides the tag in the graph, or shows it again, also while all tags are hidden: then it
    /// is listed as shown instead.
    fn toggle_mute_tag(&mut self, tag: String) {
        let listed = !self.muted_tags.remove(&tag) && self.muted_tags.insert(tag.clone());
        if self.hide_tags != listed {
            self.set_status(format!("Hiding tag '{tag}' from graph"));
        } else {
            self.set_status(format!("Showing tag '{tag}' in graph"));
        }
        self.sidebar_state.muted_tags = self.muted_tags.clone();
        self.refresh_state();
    }

    /// [`Self::toggle_mute_tag`] for the stash with commit `hash`, called `name`.
    fn toggle_mute_stash(&mut self, hash: String, name: &str) {
        let listed = !self.muted_stashes.remove(&hash) && self.muted_stashes.insert(hash);
        if self.hide_stashes != listed {
            self.set_status(format!("Hiding stash '{name}' from graph"));
        } else {
            self.set_status(format!("Showing stash '{name}' in graph"));
        }
        self.sidebar_state.muted_stashes = self.muted_stashes.clone();
        self.refresh_state();
    }

    pub fn refresh_state(&mut self) {
        self.refresh_state_with_status(true);
    }

    fn refresh_state_with_status(&mut self, announce: bool) {
        self.start_refresh(announce, true);
        if self.sidebar_state.forge_provider != ctrlgit_core::ForgeProvider::None {
            self.load_pull_requests_async();
        }
    }

    /// Cheap refresh for timers, the file watcher and focus changes: rebuilds history only
    /// when refs moved, otherwise just re-reads the working tree.
    pub fn refresh_incremental(&mut self) {
        self.start_refresh(false, false);
    }

    fn start_refresh(&mut self, announce: bool, full: bool) {
        if self.repo_root.is_empty() {
            return;
        }
        // Every change of what is hidden reads the graph again: it is kept from here.
        self.remember_hidden_refs();
        if self.is_refreshing {
            // Don't drop an explicit refresh: its filter or commit limit may have changed.
            self.pending_full_refresh |= full;
            return;
        }
        if full {
            self.pending_full_refresh = false;
        }
        self.is_refreshing = true;
        self.refresh_epoch += 1;
        let epoch = self.refresh_epoch;
        let root = self.repo_root.clone();
        let limit = self.commit_limit;
        let config = self.config.clone();
        let tx = self.refresh_tx.clone();
        let cursor = if full {
            None
        } else {
            self.refresh_cursor.clone()
        };

        let scope = self.solo_scope();
        let filter = self.history_filter();

        std::thread::Builder::new()
            .name("ctrlgit-bg-refresh".into())
            .spawn(move || {
                // A panic still answers (as a failed refresh): otherwise `is_refreshing` would
                // stay set and the app would never refresh again.
                let res = repo_work::run_caught(|| {
                    refresh_repo_state(
                        &root,
                        limit,
                        filter.as_ref(),
                        scope.as_ref(),
                        &config,
                        cursor.as_ref(),
                    )
                    .ok()
                })
                .ok()
                .flatten();
                let _ = tx.send((epoch, root, res, announce));
            })
            .ok();
    }

    /// Loads `count` more commits into the graph: the history continues where its rows end,
    /// on a background thread, and the page is appended to them. Rows that can only be read
    /// again whole (a message search, a history that moved) are, with the larger limit.
    fn load_more_commits(&mut self, count: usize) {
        let busy = self.more_commits_epoch == Some(self.graph_rows_epoch);
        let Some(repo) = self.repo_state.as_mut() else {
            return;
        };
        if !repo.has_more || count == 0 {
            return;
        }
        let cursor = if self.is_refreshing || busy {
            None
        } else {
            repo.history.take()
        };
        let Some(cursor) = cursor else {
            self.commit_limit += count;
            self.refresh_state();
            return;
        };
        let root = self.repo_root.clone();
        let epoch = self.graph_rows_epoch;
        let tx = self.more_commits_tx.clone();
        self.more_commits_epoch = Some(epoch);
        std::thread::Builder::new()
            .name("ctrlgit-bg-history".into())
            .spawn(move || {
                let page = load_more_history(&root, cursor, count);
                let _ = tx.send((root, epoch, count, page));
            })
            .ok();
    }

    /// Appends a page of commits loaded by [`Self::load_more_commits`] to the rows it continues.
    fn apply_more_commits(&mut self, ctx: &egui::Context) {
        while let Ok((root, epoch, count, page)) = self.more_commits_rx.try_recv() {
            if self.more_commits_epoch == Some(epoch) {
                self.more_commits_epoch = None;
            }
            if root != self.repo_root || epoch != self.graph_rows_epoch {
                continue; // the rows were read again meanwhile, with a cursor of their own
            }
            let Some(repo) = self.repo_state.as_mut() else {
                continue;
            };
            match page {
                HistoryPage::More {
                    rows,
                    has_more,
                    cursor,
                } => {
                    repo.rows.extend(rows);
                    repo.has_more = has_more;
                    repo.history = cursor;
                    self.commit_limit += count;
                    self.graph_rows_epoch = self.graph_rows_epoch.wrapping_add(1);
                }
                HistoryPage::Reload => {
                    self.commit_limit += count;
                    self.refresh_state();
                }
            }
            ctx.request_repaint();
        }
    }

    /// What the graph walks for the solo setting: the soloed branch and its counterpart, as
    /// known from the loaded refs.
    fn solo_scope(&self) -> Option<Scope> {
        if let Some(solo) = self.solo_ref.as_deref() {
            let refs = match &self.repo_state {
                Some(repo) => crate::branch_menu::solo_refs(repo, solo),
                None => vec![solo.to_string()],
            };
            return Some(Scope::Refs { refs });
        }
        if !self.muted_branches.is_empty()
            || !self.muted_tags.is_empty()
            || !self.muted_stashes.is_empty()
            || self.hide_tags
            || self.hide_stashes
        {
            // The branches walked are the ones the refresh reads, not the loaded ones: a branch
            // deleted, created or fetched since then is left out or walked as it should be.
            return Some(Scope::Muted {
                visible_refs: Vec::new(),
                muted_branches: self.muted_branches.iter().cloned().collect(),
                muted_tags: self.muted_tags.iter().cloned().collect(),
                muted_stashes: self.muted_stashes.iter().cloned().collect(),
                hide_tags: self.hide_tags,
                hide_stashes: self.hide_stashes,
            });
        }
        None
    }

    /// Shows only `full_ref`'s history in the graph, or every branch with `None`.
    fn set_solo(&mut self, full_ref: Option<String>) {
        self.solo_ref = full_ref;
        self.refresh_state();
    }

    /// Starts a background `git fetch --all --prune` when the configured interval elapsed.
    fn maybe_start_auto_fetch(&mut self, ctx: &egui::Context) {
        let minutes = self.config.auto_fetch_interval_minutes;
        if minutes == 0
            || self.auto_fetch_running
            || self.git_action_running()
            || Instant::now() < self.next_auto_fetch
            || !self
                .repo_state
                .as_ref()
                .is_some_and(|repo| !repo.remotes.is_empty())
        {
            return;
        }

        self.auto_fetch_running = true;
        self.next_auto_fetch = Instant::now() + Duration::from_secs(u64::from(minutes) * 60);
        let root = self.repo_root.clone();
        let prune = self.config.fetch_auto_prune;
        let tx = self.auto_fetch_tx.clone();
        let ctx = ctx.clone();
        let lock = self.repo_work.locks.of(&root);
        let cancel = self.repo_work.cancel_flag(&root);
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-auto-fetch".into())
            .spawn(move || {
                // A fetch writes refs: after the writes queued in this repository, and never
                // beside a pull or push the user starts meanwhile.
                let result = {
                    let _writing = repo_work::hold(&lock);
                    repo_work::run_caught(|| {
                        ctrlgit_core::git::exec::cancellable(cancel, || {
                            fetch_in_background(&root, prune).map_err(|error| error.to_string())
                        })
                    })
                    .and_then(|result| result)
                };
                let _ = tx.send((root, result));
                ctx.request_repaint();
            });
        if spawned.is_err() {
            self.auto_fetch_running = false;
        }
    }

    fn refresh_selected_working_diff(&mut self, repo: &RepoState) -> Option<String> {
        // The open file is no longer conflicted (operation aborted or skipped, here or from a
        // terminal): there is nothing left to merge, so the editor closes back to the graph.
        if let Some(editor) = self.inspector_state.conflict_editor.as_ref() {
            if !repo
                .working
                .conflicts
                .iter()
                .any(|file| file.path == editor.path)
            {
                self.inspector_state.conflict_editor = None;
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
            }
            return None;
        }
        if !self.inspector_state.is_working_tree {
            return None;
        }

        let selected = self.inspector_state.selected_file.as_ref()?;
        let staged = repo
            .working
            .staged
            .iter()
            .find(|file| file.path == selected.path);
        let unstaged = repo
            .working
            .unstaged
            .iter()
            .find(|file| file.path == selected.path);
        let selected = if self.inspector_state.is_staged {
            staged
                .map(|file| (file, true))
                .or_else(|| unstaged.map(|file| (file, false)))
        } else {
            unstaged
                .map(|file| (file, false))
                .or_else(|| staged.map(|file| (file, true)))
        };
        let Some((file, is_staged)) = selected else {
            self.inspector_state.selected_file = None;
            self.inspector_state.clear_file_selection();
            self.inspector_state.diff_content = None;
            return None;
        };

        let source = if is_staged {
            DiffSource::Staged
        } else {
            DiffSource::Unstaged
        };
        let file = file.clone();
        self.inspector_state.selected_file = Some(file.clone());
        if self.inspector_state.is_staged != is_staged {
            // The file moved to the other section: the lines selected were in the other diff.
            self.inspector_state.diff_selection.clear();
        }
        self.inspector_state.is_staged = is_staged;
        // The current diff stays visible and is replaced when the new one arrives.
        self.request_file_diff(source, &file, false);
        None
    }

    fn refresh_after_git_action(&mut self) {
        if self.status_after_refresh.is_none() {
            self.status_after_refresh = self
                .status_message
                .as_ref()
                .map(|(message, _)| message.clone());
        }
        self.drop_refresh_in_flight();
        self.refresh_state();
    }

    /// Ignores the answer of a refresh still running: it may have read the repository before
    /// git finished, and would undo what is shown now (a merge tool just opened on a conflict
    /// that refresh does not list closes, for the next refresh to open it again).
    fn drop_refresh_in_flight(&mut self) {
        self.refresh_epoch = self.refresh_epoch.wrapping_add(1);
        self.is_refreshing = false;
    }

    pub fn close_repo_tab(&mut self, index: usize) {
        if index >= self.open_repo_tabs.len() {
            return;
        }
        let is_active = self.open_repo_tabs[index] == self.repo_root;
        if is_active {
            let reasons = self.unsaved_work(false);
            if !reasons.is_empty() {
                self.prompt_modal = Some(PromptModal::LeaveConfirm {
                    target: LeaveTarget::CloseTab(index),
                    reasons,
                    running: false,
                });
                return;
            }
        }
        self.close_repo_tab_confirmed(index);
    }

    pub fn close_repo_tab_confirmed(&mut self, index: usize) {
        if index >= self.open_repo_tabs.len() {
            return;
        }
        let is_active = self.open_repo_tabs[index] == self.repo_root;
        if self.open_repo_tabs.len() <= 1 {
            self.open_repository_dialog();
            return;
        }
        let removed = self.open_repo_tabs.remove(index);
        self.repo_cache.retain(|c| c.root != removed);
        self.repo_work.forget(&removed);
        ctrlgit_core::git::inproc::forget_repository(&removed);
        self.repo_views.remove(&removed);
        if is_active {
            let next_index = if index >= self.open_repo_tabs.len() {
                self.open_repo_tabs.len().saturating_sub(1)
            } else {
                index
            };
            let next_path = self.open_repo_tabs[next_index].clone();
            self.open_repository_now(next_path);
        }
    }

    pub fn next_repo_tab(&mut self) {
        if self.open_repo_tabs.len() <= 1 {
            return;
        }
        if let Some(pos) = self
            .open_repo_tabs
            .iter()
            .position(|r| r == &self.repo_root)
        {
            let next_idx = (pos + 1) % self.open_repo_tabs.len();
            let target = self.open_repo_tabs[next_idx].clone();
            self.open_repository(target);
        }
    }

    pub fn prev_repo_tab(&mut self) {
        if self.open_repo_tabs.len() <= 1 {
            return;
        }
        if let Some(pos) = self
            .open_repo_tabs
            .iter()
            .position(|r| r == &self.repo_root)
        {
            let prev_idx = if pos == 0 {
                self.open_repo_tabs.len() - 1
            } else {
                pos - 1
            };
            let target = self.open_repo_tabs[prev_idx].clone();
            self.open_repository(target);
        }
    }

    pub fn switch_to_repo_tab(&mut self, index: usize) {
        if let Some(target) = self.open_repo_tabs.get(index).cloned()
            && target != self.repo_root
        {
            self.open_repository(target);
        }
    }

    fn render_repo_tabs_bar(
        &mut self,
        ui: &mut egui::Ui,
        next_open_repo: &mut Option<String>,
        next_close_tab: &mut Option<usize>,
    ) {
        let mut close_tab_idx: Option<usize> = None;
        let mut switch_to_tab: Option<String> = None;
        let mut trigger_new_tab = false;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            for (idx, repo_path) in self.open_repo_tabs.iter().enumerate() {
                let is_active = repo_path == &self.repo_root;

                let (repo_name, branch_name, has_changes) = if is_active {
                    let name = self
                        .repo_state
                        .as_ref()
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| repo_display_name(repo_path));
                    let branch = self
                        .repo_state
                        .as_ref()
                        .and_then(|r| r.branch.clone())
                        .unwrap_or_else(|| "HEAD".to_string());
                    let changes = self.repo_state.as_ref().map_or(0, |r| r.changes);
                    (name, branch, changes > 0)
                } else if let Some(cached) = self.repo_cache.iter().find(|c| &c.root == repo_path) {
                    let name = cached.state.name.clone();
                    let branch = cached
                        .state
                        .branch
                        .clone()
                        .unwrap_or_else(|| "HEAD".to_string());
                    let changes = cached.state.changes;
                    (name, branch, changes > 0)
                } else {
                    (repo_display_name(repo_path), String::new(), false)
                };

                let bg_color = if is_active { chrome() } else { bg_secondary() };
                let stroke_color = if is_active { accent() } else { border_subtle() };

                let frame = egui::Frame::new()
                    .fill(bg_color)
                    .stroke(Stroke::new(1.0, stroke_color))
                    .corner_radius(CornerRadius {
                        nw: 4,
                        ne: 4,
                        sw: 2,
                        se: 2,
                    })
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 6,
                        top: 3,
                        bottom: 3,
                    });

                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        let (ic_rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        paint_codicon(
                            ui.painter(),
                            ic_rect,
                            Codicon::Repo,
                            if is_active { accent() } else { text_dim() },
                        );

                        let mut tab_label = repo_name.clone();
                        if has_changes {
                            tab_label.push('*');
                        }
                        if !branch_name.is_empty() {
                            tab_label.push_str(&format!(" ({})", branch_name));
                        }

                        let tab_btn = ui.add(
                            egui::Label::new(
                                egui::RichText::new(&tab_label)
                                    .color(if is_active {
                                        text_bright()
                                    } else {
                                        text_primary()
                                    })
                                    .font(font_small()),
                            )
                            .sense(Sense::click()),
                        );

                        if tab_btn.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if tab_btn.clicked() && !is_active {
                            switch_to_tab = Some(repo_path.clone());
                        }

                        let close_btn = ui.add(
                            egui::Label::new(
                                egui::RichText::new("×")
                                    .color(if is_active {
                                        text_primary()
                                    } else {
                                        text_dim()
                                    })
                                    .font(font_body()),
                            )
                            .sense(Sense::click()),
                        );

                        if close_btn.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if close_btn.clicked() {
                            close_tab_idx = Some(idx);
                        }
                    });
                });
            }

            let plus_btn = ui.add(
                egui::Button::new(egui::RichText::new("+").font(font_body()))
                    .min_size(vec2(22.0, 22.0)),
            );
            if plus_btn
                .on_hover_text("Open repository in a new tab (Ctrl+T)")
                .clicked()
            {
                trigger_new_tab = true;
            }
        });

        if let Some(target) = switch_to_tab {
            *next_open_repo = Some(target);
        }
        if let Some(idx) = close_tab_idx {
            *next_close_tab = Some(idx);
        }
        if trigger_new_tab {
            self.open_repository_dialog();
        }
    }

    /// Opens the repository at `path`, asking first when leaving the current one would lose work
    /// not saved yet (picks in the merge tool, an interactive rebase plan being edited).
    pub fn open_repository(&mut self, path: String) {
        let target = canonical_path(std::path::Path::new(&path))
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| path.clone());
        let reasons = self.unsaved_work(false);
        if target != self.repo_root && !reasons.is_empty() {
            self.prompt_modal = Some(PromptModal::LeaveConfirm {
                target: LeaveTarget::OpenRepository(path),
                reasons,
                running: false,
            });
            return;
        }
        self.open_repository_now(path);
    }

    /// What leaving the repository (or quitting, with `quitting`) would lose, one sentence each.
    /// The repository itself keeps any operation in progress and its conflicts either way.
    fn unsaved_work(&self, quitting: bool) -> Vec<String> {
        let mut reasons = Vec::new();
        if let Some(editor) = self.inspector_state.conflict_editor.as_ref() {
            if editor.has_unsaved_work() {
                reasons.push(format!(
                    "Your picks and edits in the merge tool for '{}' are not saved; the file keeps its conflict.",
                    editor.path
                ));
            }
            if quitting && editor.external_running {
                reasons.push(format!(
                    "{} is still open on '{}'; CtrlGit will not mark it resolved when it closes.",
                    editor.external_tool.as_deref().unwrap_or("The merge tool"),
                    editor.path
                ));
            }
        }
        if self
            .rebase_editor
            .as_ref()
            .is_some_and(|editor| editor.is_modified())
        {
            reasons.push(
                "The interactive rebase plan you are editing has not been started.".to_string(),
            );
        }
        let mut edited: Vec<&str> = self
            .editors
            .values()
            .filter(|e| e.is_dirty())
            .map(|e| e.path.as_str())
            .collect();
        edited.sort_unstable();
        for path in edited {
            reasons.push(format!("'{path}' has edits that are not saved."));
        }
        // Kept per repository when switching; only quitting loses it.
        if quitting && self.operation_message_edited() {
            reasons.push(
                "The commit message you edited for the operation in progress is not used yet."
                    .to_string(),
            );
        }
        if quitting && self.clone_repo_modal.is_cloning {
            reasons.push(format!(
                "A repository is still being cloned into {}; quitting cancels the clone.",
                self.clone_repo_modal.target_directory().display()
            ));
        }
        reasons
    }

    /// The Git command still running, as a sentence, if any: quitting would stop it midway.
    fn running_work(&self) -> Option<String> {
        let what = match (self.git_actions.values().next(), self.local_jobs_pending) {
            (Some(label), _) => format!("{label} is still running"),
            (None, 0) => return None,
            (None, 1) => "A Git command is still running".to_string(),
            (None, jobs) => format!("{jobs} Git commands are still running"),
        };
        Some(format!(
            "{what}. Quitting now stops Git midway: a rebase, merge or cherry-pick stays in progress, to continue or abort when you reopen the repository."
        ))
    }

    /// Handles the window's close button (and File > Quit): quits at once when nothing would be
    /// lost, otherwise cancels the close and asks.
    fn handle_close_request(&mut self, ctx: &egui::Context, requested: bool) {
        if requested && !self.quit_confirmed {
            let running = self.running_work();
            let mut reasons = self.unsaved_work(true);
            if let Some(running) = &running {
                reasons.insert(0, running.clone());
            }
            if !reasons.is_empty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.prompt_modal = Some(PromptModal::LeaveConfirm {
                    target: LeaveTarget::Quit,
                    reasons,
                    running: running.is_some(),
                });
            }
        }
        if self.quit_when_idle && self.running_work().is_none() {
            self.quit_when_idle = false;
            self.quit_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Why committing now would record a submodule in the middle of an operation (its HEAD is
    /// a half-replayed commit), if a staged submodule is.
    fn unfinished_submodule_staged(&self) -> Option<String> {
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

    /// Asks to remove a lock file an interrupted Git command left in the repository, if there is
    /// one. Returns whether it asked.
    fn offer_stale_lock_removal(&mut self) -> bool {
        // A lock of a git CtrlGit runs is alive, however old (a long checkout, an LFS download):
        // the next write waits for it, nothing is to be removed.
        if self.repo_busy(&self.repo_root) {
            return false;
        }
        let Some((path, age)) = stale_lock_file(&self.repo_root) else {
            return false;
        };
        self.prompt_modal = Some(PromptModal::RemoveStaleLock {
            path: path.display().to_string(),
            minutes: age.as_secs() / 60,
        });
        true
    }

    /// Whether the commit message in the operation panel differs from the one git prepared.
    fn operation_message_edited(&self) -> bool {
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

    /// The question to ask before opening the repository at `path`, when its own settings or
    /// hooks run commands (`trust.rs`) and the user has not trusted it yet.
    fn trust_needed(&mut self, path: &str) -> Option<PromptModal> {
        let key = ctrlgit_core::trust::trust_key(path)?;
        if self.trust_checked.contains(&key)
            || ctrlgit_core::trust::is_trusted(&self.config.trusted_repositories, &key)
        {
            return None;
        }
        let commands = ctrlgit_core::trust::commands_run_by(path);
        if commands.is_empty() {
            self.trust_checked.insert(key);
            return None;
        }
        Some(PromptModal::TrustRepository {
            path: path.to_string(),
            key,
            commands,
        })
    }

    fn open_repository_now(&mut self, path: String) {
        // A repository deleted or moved since it was listed: forget it and stay on the current
        // one, or, if that is gone too, open the first listed repository that still exists.
        if !std::path::Path::new(&path).join(".git").exists() {
            self.config.remove_repo(&path);
            let _ = ctrlgit_core::config::save_config(&self.config);
            let message = format!("{path} is no longer a Git repository; removed from the list");
            let current_is_valid = std::path::Path::new(&self.repo_root).join(".git").exists();
            if !current_is_valid {
                let fallback = self
                    .config
                    .recent_repos
                    .iter()
                    .chain(
                        self.config
                            .repo_groups
                            .iter()
                            .flat_map(|group| group.repos.iter()),
                    )
                    .find(|repo| std::path::Path::new(repo).join(".git").exists())
                    .cloned();
                if let Some(fallback) = fallback {
                    self.open_repository(fallback);
                    // Shown once the fallback has loaded, instead of "Repository refreshed".
                    self.status_after_refresh = Some(message.clone());
                }
            }
            self.set_status(message);
            return;
        }
        let path = canonical_path(std::path::Path::new(&path))
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or(path);

        // Nothing of a repository that runs commands of its own is read before the user trusts
        // it: the current repository stays open meanwhile.
        if path != self.repo_root
            && let Some(ask) = self.trust_needed(&path)
        {
            self.prompt_modal = Some(ask);
            return;
        }

        if !path.is_empty() && !self.open_repo_tabs.contains(&path) {
            self.open_repo_tabs.push(path.clone());
        }

        // A commit message edited for the operation in progress waits for the return.
        if path != self.repo_root
            && self.operation_message_edited()
            && let Some(key) = self.inspector_state.operation_message_key.clone()
        {
            self.operation_messages.insert(
                self.repo_root.clone(),
                (
                    key,
                    std::mem::take(&mut self.inspector_state.operation_summary),
                    std::mem::take(&mut self.inspector_state.operation_description),
                ),
            );
        }

        self.remember_hidden_refs();

        // Keep the repository being left, unfiltered and at the default depth, for a quick return.
        let initial_limit = self.config.initial_load_commits as usize;
        let previous_state = self.repo_state.take();
        let previous_cursor = self.refresh_cursor.take();
        if let (Some(state), Some(cursor)) = (previous_state, previous_cursor) {
            let unfiltered = self.history_filter().is_none() && self.solo_ref.is_none();
            if unfiltered && self.commit_limit == initial_limit && self.repo_root != path {
                self.repo_cache
                    .retain(|cached| cached.root != self.repo_root);
                self.repo_cache.push(CachedRepo {
                    root: self.repo_root.clone(),
                    state,
                    cursor,
                });
                if self.repo_cache.len() > REPO_CACHE_SIZE {
                    self.repo_cache.remove(0);
                }
            }
        }
        let cached = self
            .repo_cache
            .iter()
            .position(|cached| cached.root == path)
            .map(|index| self.repo_cache.remove(index));

        if path != self.repo_root {
            // The panel compares the key with the operation shown: a stale one is replaced.
            let restored = self.operation_messages.remove(&path);
            let state = &mut self.inspector_state;
            match restored {
                Some((key, summary, description)) => {
                    state.operation_message_key = Some(key);
                    state.operation_summary = summary;
                    state.operation_description = description;
                }
                None => state.operation_message_key = None,
            }
        }
        if path != self.repo_root {
            self.swap_repo_view(&path);
            // What the in-process reads keep of the repository left (open handles with up to
            // 96 MB of caches each, cached diffs): nothing shows it any more.
            if !self.repo_root.is_empty() {
                ctrlgit_core::git::inproc::forget_repository(&self.repo_root);
            }
        }
        self.repo_root = path.clone();
        self.rebase_editor = None;
        self.last_periodic_refresh = Instant::now();
        // What this repository hides, as it was left (here, in another tab, before a restart).
        self.restore_hidden_refs();
        self.active_diff_source = None;
        self.image_diff_state.reset_cache();
        self.hex_diff_state.reset_cache();
        self.hex_diff_override = None;
        self.ai_generating = false;
        self.inspector_state.gpg_sign =
            ctrlgit_core::ops::is_commit_gpgsign_enabled(&self.repo_root);
        self.inspector_state.gpg_sign_toggled = false;
        self.redo_available = false;
        self.selected_hashes.clear();
        self.commit_detail = None;
        self.multi_commit_detail = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.clear_file_selection();
        self.inspector_state.last_clicked_file = None;
        self.inspector_state.cached_multi_tree = None;
        self.inspector_state.cached_unstaged_tree = None;
        self.inspector_state.cached_staged_tree = None;
        self.inspector_state.diff_content = None;
        self.inspector_state.conflict_editor = None;
        self.inspector_state.diff_selection.clear();
        self.last_auto_opened_conflict_key = None;
        self.conflict_sidebar_override = None;
        // Unsaved edits were confirmed lost before leaving (`unsaved_work`).
        self.editors.clear();
        self.diff_file_mode = false;
        self.diff_file_snapshot = None;
        self.diff_history_active = false;
        self.editor_history_active = false;
        self.editor_edit_mode = false;
        self.file_history = None;
        self.compare_files.clear();
        self.compare_index.clear();
        self.compare_revs = None;
        self.compare_list = None;
        self.compare_error = None;
        self.compare_editing = None;
        // The new repository's comparison is read when the tab is next shown.
        self.compare_last_key = None;
        self.compare_epoch += 1;
        self.compare_files_loading = false;
        self.clear_compare_diffs();
        self.compare_image = None;
        self.compare_stream = compare_view::Stream::default();
        self.editor_file_path = None;
        self.editor_file_content = None;
        self.editor_blame_result = None;
        self.diff_blame_result = None;
        self.sidebar_state.cached_tree = None;
        self.sidebar_state.repo_files.clear();
        self.sidebar_state.expanded_folders.clear();
        self.sidebar_state.pull_requests.clear();
        self.sidebar_state.pull_requests_loading = false;
        self.sidebar_state.pull_requests_loaded = false;
        self.sidebar_state.pull_requests_error = None;
        self.sidebar_state.forge_provider = ctrlgit_core::ForgeProvider::None;
        self.graph_state.invalidate_cache();
        self.graph_rows_epoch = self.graph_rows_epoch.wrapping_add(1);
        self.commit_limit = self.config.initial_load_commits as usize;

        // Invalidate previous in-flight refreshes
        self.refresh_epoch += 1;
        let epoch = self.refresh_epoch;
        self.is_refreshing = true;
        self.refresh_cursor = None;
        self.pending_full_refresh = false;
        self.next_auto_fetch = Instant::now() + FIRST_AUTO_FETCH_DELAY;
        self.auto_fetch_failing = false;

        let (tx, rx) = unbounded();
        self._watcher_handle = start_watcher(&path, tx.clone()).ok();
        self.watcher_tx = tx;
        self.watcher_rx = rx;

        // A state read hiding other references than this repository hides now is read again.
        let scope = self.solo_scope();
        let cached =
            cached.filter(|cached| same_hidden_refs(cached.state.scope.as_ref(), scope.as_ref()));
        if let Some(cached) = cached {
            // Show the last known state at once, then revalidate it: the cursor's fingerprints
            // rebuild history if refs moved while the repository was not shown, and re-read the
            // working tree and submodules otherwise.
            let detected_forge =
                ctrlgit_core::detect_forge_from_remotes(&cached.state.remote_details);
            self.repo_state = Some(natural_order(cached.state));
            self.refresh_cursor = Some(cached.cursor);
            self.is_refreshing = false;
            self.sidebar_state.forge_provider = detected_forge;
            if detected_forge != ctrlgit_core::ForgeProvider::None {
                self.load_pull_requests_async();
            }
            self.maybe_auto_open_conflict_view();
            self.refresh_incremental();
        } else {
            let root = path.clone();
            let limit = self.commit_limit;
            let config = self.config.clone();
            let refresh_tx = self.refresh_tx.clone();
            let filter = self.history_filter();

            std::thread::Builder::new()
                .name("ctrlgit-bg-refresh".into())
                .spawn(move || {
                    let res = repo_work::run_caught(|| {
                        refresh_repo_state(
                            &root,
                            limit,
                            filter.as_ref(),
                            scope.as_ref(),
                            &config,
                            None,
                        )
                        .ok()
                    })
                    .ok()
                    .flatten();
                    let _ = refresh_tx.send((epoch, root, res, true));
                })
                .ok();
        }

        // Track in recent_repos & repo_groups
        self.config.ensure_repo_in_group(&path, None);
        self.config.last_opened_repo = Some(path.clone());
        if self.config.recent_repos.len() > 15 {
            self.config.recent_repos.truncate(15);
        }
        let _ = ctrlgit_core::config::save_config(&self.config);

        if self.config.auto_open_in_editor
            && ctrlgit_core::is_editor_available(&self.config.editor_command)
        {
            let _ = ctrlgit_core::open_in_editor(&path, &self.config.editor_command);
        }
    }

    fn load_commit_detail_view(&mut self, hash: &str) {
        self.request_commit_detail(hash);
        // CRITICAL: Do NOT auto-select a file or auto-open diff view when selecting a commit!
        // Keeping selected_file = None and diff_content = None leaves the central area on the Graph,
        // allowing multi-selection with Control / Shift and browsing the commit's changed files in the inspector.
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.inspector_state.conflict_editor = None;
        self.inspector_state.diff_selection.clear();
        self.inspector_state.is_working_tree = false;
        self.inspector_state.is_staged = false;
    }

    /// Runs an action chosen from a branch's menu (graph label or sidebar row) or a drag and drop.
    #[allow(dead_code)]
    pub(crate) fn handle_sidebar_action(&mut self, ctx: &egui::Context, action: SidebarAction) {
        let mut next_open_repo = None;
        self.dispatch_sidebar_action(ctx, action, &mut next_open_repo);
        if let Some(path) = next_open_repo {
            self.open_repository(path);
        }
    }

    fn dispatch_sidebar_action(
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
            SidebarAction::PruneAllRemotes => self.prune_all_remotes(),
            SidebarAction::ExportArchive(tree_ish) => {
                self.open_export_archive_prompt(&tree_ish);
            }
            SidebarAction::ApplyPatchPrompt => {
                self.open_apply_patch_prompt();
            }
            SidebarAction::ExportWorkingPatchPrompt => {
                self.open_export_working_patch_prompt(false);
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
            SidebarAction::PruneWorktrees => {
                self.queue_local_job("Pruning worktrees", None, |root| {
                    worktree_prune(root)
                        .map(|_| "Pruned stale worktrees".to_string())
                        .map_err(|e| format!("Error pruning worktrees: {e}"))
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
                } else if let Err(e) = open::that_detached(&url) {
                    self.set_status(format!("Could not open the browser for {url}: {e}"));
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

    fn handle_branch_action(&mut self, ctx: &egui::Context, action: BranchAction) {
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
    fn run_drop_action(&mut self, action: DropAction) {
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

    /// Opens the forge's page to create a pull request from `head` into `base` (either may be a
    /// remote branch, `origin/feature`). The forge is the one of `base`'s remote, then `head`'s,
    /// then the repository's first forge remote: a fork's pull request goes to `upstream`.
    pub fn create_pull_request_web(&mut self, head: &str, base: &str) {
        let Some(repo) = &self.repo_state else {
            return;
        };
        let split = |name: &str| ctrlgit_core::ops::split_remote_branch(&repo.remotes, name);
        let (base_remote, clean_base) =
            split(base).map_or((None, base.to_string()), |(r, b)| (Some(r), b));
        let (head_remote, clean_head) =
            split(head).map_or((None, head.to_string()), |(r, b)| (Some(r), b));
        let forge_of = |remote: &ctrlgit_core::types::RemoteDetail| {
            [&remote.fetch_url, &remote.push_url]
                .into_iter()
                .flatten()
                .find_map(|url| ctrlgit_core::forge::parse_forge_url(url))
        };
        let forge_info = [
            base_remote.as_deref(),
            head_remote.as_deref(),
            Some("origin"),
        ]
        .into_iter()
        .flatten()
        .find_map(|name| {
            repo.remote_details
                .iter()
                .find(|d| d.name == name)
                .and_then(forge_of)
        })
        .or_else(|| repo.remote_details.iter().find_map(forge_of));
        let Some((provider, host, project)) = forge_info else {
            self.set_status(format!("No GitHub, GitLab or Azure DevOps remote to open a pull request {clean_head} → {clean_base}"));
            return;
        };
        let q = |s: &str| ctrlgit_core::forge::url_encode_component(s);
        let path = |s: &str| {
            s.split('/')
                .map(ctrlgit_core::forge::url_encode_component)
                .collect::<Vec<_>>()
                .join("/")
        };
        let pr_url = match provider {
            ctrlgit_core::forge::ForgeProvider::GitHub => {
                format!(
                    "https://{host}/{project}/compare/{}...{}?expand=1",
                    path(&clean_base),
                    path(&clean_head)
                )
            }
            ctrlgit_core::forge::ForgeProvider::GitLab => format!(
                "https://{host}/{project}/-/merge_requests/new?merge_request%5Bsource_branch%5D={}&merge_request%5Btarget_branch%5D={}",
                q(&clean_head),
                q(&clean_base)
            ),
            ctrlgit_core::forge::ForgeProvider::AzureDevOps => {
                let (org, proj, repo_name) = ctrlgit_core::forge::parse_azure_devops_coords(
                    &project,
                )
                .unwrap_or(("".to_string(), "".to_string(), project.clone()));
                if !org.is_empty() && !proj.is_empty() {
                    format!(
                        "https://{host}/{org}/{proj}/_git/{repo_name}/pullrequestcreate?sourceRef={}&targetRef={}",
                        q(&clean_head),
                        q(&clean_base)
                    )
                } else {
                    format!(
                        "https://{host}/{project}/pullrequestcreate?sourceRef={}&targetRef={}",
                        q(&clean_head),
                        q(&clean_base)
                    )
                }
            }
            ctrlgit_core::forge::ForgeProvider::None => format!("https://{host}/{project}"),
        };
        match open::that_detached(&pr_url) {
            Ok(()) => self.set_status(format!(
                "Opened the browser to create a pull request: {clean_head} → {clean_base}"
            )),
            Err(e) => self.set_status(format!("Could not open the browser for {pr_url}: {e}")),
        }
    }

    /// Deletes a local branch, asking before discarding unmerged commits.
    fn delete_local_branch(&mut self, name: String) {
        let is_current =
            self.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some(name.as_str());
        if is_current {
            self.set_status(format!(
                "Cannot delete current checked-out branch '{}'. Switch to another branch first.",
                name
            ));
            return;
        }
        if let Some(QueuedJob {
            label,
            follow_up,
            job,
        }) = delete_branch_job(&name)
        {
            self.queue_local_job(&label, follow_up, job);
        }
    }

    pub fn checkout_branch(&mut self, branch_or_ref: &str) {
        let target = branch_or_ref.to_string();
        let job_target = target.clone();
        let autostash = self.config.checkout_autostash;
        self.queue_local_job(
            &format!("Checking out '{}'", target),
            Some(JobFollowUp::Checkout { target }),
            move |root| {
                let run = || checkout(root, &job_target);
                let done = if autostash {
                    checkout_with_autostash(root, &job_target, run).map(
                        |(message, note)| match note {
                            Some(note) => format!("{message}; {note}"),
                            None => message,
                        },
                    )
                } else {
                    run()
                };
                done.map_err(|e| format!("Checkout failed: {}", e))
            },
        );
    }

    /// Opens **Add Worktree**, checking out `reference` (the current branch when `None`).
    fn open_add_worktree(&mut self, reference: Option<String>) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let main_root = repo
            .worktrees
            .iter()
            .find(|w| w.main)
            .map_or_else(|| self.repo_root.clone(), |w| w.path.clone());
        let mut form = AddWorktreeForm {
            local_branches: repo.branches.iter().map(|b| b.name.clone()).collect(),
            remote_branches: repo
                .remote_branches
                .iter()
                .map(|r| r.name.clone())
                .filter(|n| !n.ends_with("/HEAD"))
                .collect(),
            tags: repo.tags.iter().map(|t| t.name.clone()).collect(),
            checked_out: repo
                .worktrees
                .iter()
                .filter_map(|w| Some((w.branch.clone()?, w.path.clone())))
                .collect(),
            init_submodules: (!repo.submodules.is_empty()).then_some(true),
            main_root,
            folder_template: self.config.worktrees_folder.clone(),
            repo_root: self.repo_root.clone(),
            copy_files: self.config.worktrees_copy_files.clone(),
            link_folders: self.config.worktrees_link_folders.clone(),
            ..Default::default()
        };
        match reference {
            Some(reference) => form.choose_reference(&reference),
            None => form.reference = repo.branch.clone().unwrap_or_else(|| "HEAD".to_string()),
        }
        self.prompt_modal = Some(PromptModal::AddWorktree(Box::new(form)));
    }

    /// Runs `git submodule update` after a checkout when the user asked for it in Settings, as a
    /// queued job whose outcome is reported. Off by default: git leaves submodules alone on
    /// checkout unless `submodule.recurse` is set, and then it updates them itself.
    fn update_submodules_after_checkout(&mut self, target: &str) {
        let has_submodules = self
            .repo_state
            .as_ref()
            .is_some_and(|r| !r.submodules.is_empty())
            || std::path::Path::new(&self.repo_root)
                .join(".gitmodules")
                .exists();
        if !has_submodules || !self.config.submodules_update_after_checkout {
            return;
        }
        let checked_out = self
            .status_message
            .as_ref()
            .map(|(message, _)| message.clone())
            .unwrap_or_else(|| format!("Checked out '{target}'"));
        let recursive = self.config.submodules_recurse;
        self.queue_local_job("Updating submodules", None, move |root| {
            ctrlgit_core::ops::update_submodules_after_checkout(root, recursive)
                .map(|_| format!("{checked_out}; submodules updated"))
                .map_err(|e| format!("{checked_out}, but updating the submodules failed: {e}"))
        });
    }

    /// Steps through the list of changed files in the inspector (commit, multi-commit, or working directory),
    /// selecting the file, opening it in the editor or requesting its diff, and scrolling the inspector row into view.
    pub fn step_inspector_file(&mut self, forward: bool) {
        if let Some(ref md) = self.multi_commit_detail.clone() {
            if md.files.is_empty() {
                return;
            }
            let current_idx = self
                .inspector_state
                .selected_file
                .as_ref()
                .and_then(|sel| md.files.iter().position(|f| f.path == sel.path));
            let next_idx = match current_idx {
                Some(idx) => {
                    if forward {
                        (idx + 1) % md.files.len()
                    } else {
                        (idx + md.files.len() - 1) % md.files.len()
                    }
                }
                None => {
                    if forward {
                        0
                    } else {
                        md.files.len() - 1
                    }
                }
            };
            let file = md.files[next_idx].clone();
            self.inspector_state.conflict_editor = None;
            self.inspector_state.selected_file = Some(file.clone());
            self.inspector_state.is_working_tree = false;
            self.inspector_state.is_staged = false;
            self.inspector_state.diff_selection.clear();
            self.inspector_state.scroll_to_selected = true;
            if self.editor_file_path.is_some() {
                self.open_editor_file(file.path.clone());
                self.inspector_state.selected_file = Some(file.clone());
            } else {
                let diff_source = DiffSource::Compare {
                    from: md.base.clone(),
                    to: md.target.clone(),
                };
                self.request_file_diff(diff_source, &file, true);
            }
            return;
        }

        if let Some(ref d) = self.commit_detail.clone() {
            let mut files = d.files.clone();
            if let Some(ref untracked) = d.untracked {
                files.extend(untracked.files.clone());
            }
            if files.is_empty() {
                return;
            }
            let current_idx = self.inspector_state.selected_file.as_ref().and_then(|sel| {
                files
                    .iter()
                    .position(|f| f.path == sel.path && f.status == sel.status)
            });
            let next_idx = match current_idx {
                Some(idx) => {
                    if forward {
                        (idx + 1) % files.len()
                    } else {
                        (idx + files.len() - 1) % files.len()
                    }
                }
                None => {
                    if forward {
                        0
                    } else {
                        files.len() - 1
                    }
                }
            };
            let file = files[next_idx].clone();
            self.inspector_state.conflict_editor = None;
            self.inspector_state.selected_file = Some(file.clone());
            self.inspector_state.is_working_tree = false;
            self.inspector_state.is_staged = false;
            self.inspector_state.diff_selection.clear();
            self.inspector_state.scroll_to_selected = true;
            if self.editor_file_path.is_some() {
                self.open_editor_file(file.path.clone());
                self.inspector_state.selected_file = Some(file.clone());
            } else {
                let diff_source = d.diff_source_for(&file);
                self.request_file_diff(diff_source, &file, true);
            }
            return;
        }

        // Operation / Conflicts
        if let Some(ref repo) = self.repo_state
            && repo.operation.is_some()
            && !repo.working.conflicts.is_empty()
        {
            let conflicts = &repo.working.conflicts;
            let current_idx = self
                .inspector_state
                .conflict_editor
                .as_ref()
                .and_then(|c| conflicts.iter().position(|f| f.path == c.path));
            let next_idx = match current_idx {
                Some(idx) => {
                    if forward {
                        (idx + 1) % conflicts.len()
                    } else {
                        (idx + conflicts.len() - 1) % conflicts.len()
                    }
                }
                None => {
                    if forward {
                        0
                    } else {
                        conflicts.len() - 1
                    }
                }
            };
            let conflict_file = conflicts[next_idx].clone();
            self.open_conflict_file(conflict_file);
            return;
        }

        // Working tree changes (WIP mode: unstaged first, staged second)
        if let Some(ref repo) = self.repo_state.clone() {
            let mut items: Vec<(FileChange, bool)> = Vec::new();
            for f in &repo.working.unstaged {
                items.push((f.clone(), false));
            }
            for f in &repo.working.staged {
                items.push((f.clone(), true));
            }
            if items.is_empty() {
                return;
            }
            let current_idx = self.inspector_state.selected_file.as_ref().and_then(|sel| {
                items.iter().position(|(f, staged)| {
                    f.path == sel.path && *staged == self.inspector_state.is_staged
                })
            });
            let next_idx = match current_idx {
                Some(idx) => {
                    if forward {
                        (idx + 1) % items.len()
                    } else {
                        (idx + items.len() - 1) % items.len()
                    }
                }
                None => {
                    if forward {
                        0
                    } else {
                        items.len() - 1
                    }
                }
            };
            let (file, staged) = items[next_idx].clone();
            if staged {
                self.inspector_state.selected_files.clear();
                self.inspector_state.selected_staged_files.clear();
                self.inspector_state
                    .selected_staged_files
                    .insert(file.path.clone());
            } else {
                self.inspector_state.selected_staged_files.clear();
                self.inspector_state.selected_files.clear();
                self.inspector_state
                    .selected_files
                    .insert(file.path.clone());
            }
            self.inspector_state.last_clicked_file = Some(file.path.clone());
            self.inspector_state.conflict_editor = None;
            self.inspector_state.selected_file = Some(file.clone());
            self.inspector_state.is_working_tree = true;
            self.inspector_state.is_staged = staged;
            self.inspector_state.diff_selection.clear();
            self.inspector_state.scroll_to_selected = true;
            if self.editor_file_path.is_some() {
                self.open_editor_file(file.path.clone());
                self.inspector_state.selected_file = Some(file.clone());
                self.inspector_state.is_working_tree = true;
                self.inspector_state.is_staged = staged;
            } else {
                let diff_source = if staged {
                    DiffSource::Staged
                } else {
                    DiffSource::Unstaged
                };
                self.request_file_diff(diff_source, &file, true);
            }
        }
    }

    /// Steps through settings categories forward or backward.
    pub fn step_settings_category(&mut self, forward: bool) {
        let all = crate::settings::SettingsCategory::all();
        if let Some(pos) = all
            .iter()
            .position(|c| *c == self.settings_state.active_category)
        {
            let next_pos = if forward {
                (pos + 1) % all.len()
            } else {
                (pos + all.len() - 1) % all.len()
            };
            self.settings_state.active_category = all[next_pos];
        }
    }

    fn select_commit(&mut self, hash: String) {
        self.select_commit_internal(hash, true);
    }

    fn select_commit_in_graph(&mut self, hash: String) {
        self.select_commit_internal(hash, false);
    }

    fn select_commit_internal(&mut self, hash: String, scroll: bool) {
        self.selected_hashes.clear();
        self.selected_hashes.insert(hash.clone());
        self.multi_commit_detail = None;
        self.load_commit_detail_view(&hash);

        if !scroll {
            self.graph_state.scroll_to_hash = None;
            self.graph_state.target_scroll_y = None;
            self.graph_state.scroll_anim_start_time = None;
            return;
        }

        self.graph_state.scroll_to_hash = Some(hash.clone());

        if let Some(ref repo) = self.repo_state {
            let is_present = repo
                .rows
                .iter()
                .any(|r| r.hash == hash || r.hash.starts_with(&hash) || hash.starts_with(&r.hash));
            if !is_present {
                if let Some(stash) = repo.stashes.iter().find(|s| s.hash == hash)
                    && let Some(ref p) = stash.parent_hash
                    && repo
                        .rows
                        .iter()
                        .any(|r| r.hash == *p || r.hash.starts_with(p) || p.starts_with(&r.hash))
                {
                    self.graph_state.scroll_to_hash = Some(p.clone());
                    return;
                }

                if repo.has_more {
                    let needed_count = match git_exec(
                        &self.repo_root,
                        &["rev-list", "--count", "--all", &format!("^{}", hash)],
                    ) {
                        Ok(out) => out.trim().parse::<usize>().unwrap_or(1000) + 150,
                        Err(_) => 1000,
                    };
                    self.load_more_commits(needed_count.saturating_sub(self.commit_limit));
                    self.graph_state.scroll_to_hash = Some(hash);
                }
            }
        }
    }

    fn update_commit_selection_details(&mut self) {
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.inspector_state.diff_selection.clear();
        self.inspector_state.is_working_tree = false;
        self.inspector_state.is_staged = false;

        if self.selected_hashes.is_empty() {
            self.commit_detail = None;
            self.multi_commit_detail = None;
        } else if self.selected_hashes.len() == 1 {
            let hash = self.selected_hashes.iter().next().unwrap().clone();
            self.load_commit_detail_view(&hash);
            self.multi_commit_detail = None;
        } else {
            self.commit_detail = None;
            if let Some(ref repo) = self.repo_state {
                let mut selected_indices: Vec<usize> = repo
                    .rows
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| self.selected_hashes.contains(&r.hash))
                    .map(|(idx, _)| idx)
                    .collect();
                selected_indices.sort_unstable();

                if !selected_indices.is_empty() {
                    let newest_idx = selected_indices[0];
                    let oldest_idx = selected_indices[selected_indices.len() - 1];
                    let newest_row = &repo.rows[newest_idx];
                    let oldest_row = &repo.rows[oldest_idx];

                    let target = newest_row.hash.clone();
                    // Two commits are compared with each other, wherever they are in the graph
                    // (`git diff older newer`), as GitKraken does; more show the changes they
                    // bring together, from the parent of the oldest. A root commit is compared
                    // from the empty tree.
                    let pair = selected_indices.len() == 2;
                    let base = if pair {
                        oldest_row.hash.clone()
                    } else {
                        oldest_row
                            .parents
                            .first()
                            .cloned()
                            .unwrap_or_else(|| ctrlgit_core::EMPTY_TREE_SHA1.to_string())
                    };

                    let oldest = oldest_row.hash.clone();
                    self.multi_commit_detail = Some(MultiCommitDetail {
                        count: self.selected_hashes.len(),
                        pair,
                        base: base.clone(),
                        target: target.clone(),
                        files: Vec::new(),
                        loading: true,
                    });
                    self.request_multi_files(base, oldest, target);
                }
            }
        }
    }
}

impl eframe::App for CtrlGitApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        self.handle_close_request(ctx, close_requested);
        ctrlgit_core::git::inproc::set_enabled(self.config.git_in_process_reads);
        ctrlgit_core::git::exec::set_skip_hooks_when_replaying(
            self.config.git_skip_hooks_when_replaying,
        );
        ctrlgit_core::askpass::set_save_credentials(self.config.git_save_credentials);
        ctrlgit_core::git::exec::set_git_executable(self.config.custom_git_executable());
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
        self.apply_blame_settings();
        self.apply_diff_context_setting();
        crate::theme::set_editor_settings(
            self.config.editor_font_size,
            self.config.editor_tab_size,
        );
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
                let _ = ctrlgit_core::config::save_config(&self.config);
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
        let mut refresh_interval = Duration::from_secs(u64::from(refresh_interval_seconds));
        if !focused {
            refresh_interval = refresh_interval.max(UNFOCUSED_REFRESH_INTERVAL);
        }
        let elapsed = now.duration_since(self.last_periodic_refresh);
        if regained_focus || elapsed >= refresh_interval {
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
        if should_refresh {
            self.refresh_incremental();
        }

        self.maybe_start_auto_fetch(ctx);
        while let Ok((root, result)) = self.ai_commit_rx.try_recv() {
            if root != self.repo_root {
                if let Ok((summary, description)) = result {
                    self.keep_generated_message(&root, summary, description);
                }
                continue;
            }
            self.ai_generating = false;
            match result {
                Ok((summary, description)) => {
                    self.inspector_state.commit_message = summary.clone();
                    self.inspector_state.commit_description = description;
                    self.set_status(format!("✨ AI generated commit message: \"{summary}\""));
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
        self.take_askpass_question(ctx);
        while let Ok((root, result)) = self.auto_fetch_rx.try_recv() {
            self.auto_fetch_running = false;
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
                        self.set_status(format!("Background fetch failed: {}", error));
                    }
                    self.auto_fetch_failing = true;
                }
            }
            self.refresh_incremental();
        }

        while let Ok((root, result, follow_up)) = self.local_result_rx.try_recv() {
            self.local_jobs_pending = self.local_jobs_pending.saturating_sub(1);
            self.repo_work.answered(&root);
            let result = result.map_err(cancelled_message);
            if root != self.repo_root {
                // A job queued before switching repository: a failure there is still reported.
                match &follow_up {
                    Some(JobFollowUp::LfsSettings(action)) => {
                        self.settings_state.lfs_action_done(action, &result)
                    }
                    Some(JobFollowUp::IdentitySettings) => {
                        self.settings_state.identity_applied(&result)
                    }
                    _ => {}
                }
                if let Err(message) = result {
                    self.set_status(format!("{message} (in {})", repo_display_name(&root)));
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
                _ => {}
            }
            match (result, follow_up) {
                (Err(message), Some(JobFollowUp::DeleteBranch { name }))
                    if message.contains("not fully merged") =>
                {
                    self.prompt_modal = Some(PromptModal::DeleteBranchConfirm {
                        name,
                        unmerged: true,
                    });
                }
                (Ok(message), follow_up) => {
                    self.set_status(message);
                    if let Some(follow_up) = follow_up {
                        self.after_local_job(follow_up);
                    }
                }
                (
                    Err(message),
                    Some(JobFollowUp::Commit {
                        summary,
                        description,
                    }),
                ) => {
                    self.restore_commit_message(summary, description);
                    self.set_status(message)
                }
                (Err(message), _) => {
                    if is_lock_file_error(&message) {
                        self.offer_stale_lock_removal();
                    }
                    let stopped = self.conflict_stop_message(&message);
                    if stopped.is_some() {
                        self.open_first_conflict_now();
                        self.drop_refresh_in_flight();
                    }
                    let message = stopped.unwrap_or(message);
                    self.set_status(message)
                }
            }
            // One refresh once the queue drains, not one per queued click; a refresh that
            // started while the jobs ran read the repository before they finished.
            if self.repo_work.pending_in(&root) == 0 {
                self.status_after_refresh = self.status_message.as_ref().map(|(m, _)| m.clone());
                self.drop_refresh_in_flight();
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
                self.open_first_file_on_detail = false;
                continue;
            }
            match result {
                Ok(mut detail) => {
                    if let Some(detail) = detail.as_mut() {
                        ctrlgit_core::types::sort_files_naturally(&mut detail.files);
                        if let Some(untracked) = detail.untracked.as_mut() {
                            ctrlgit_core::types::sort_files_naturally(&mut untracked.files);
                        }
                    }
                    self.commit_detail = detail;
                    self.multi_commit_detail = None;
                    self.prefetch_around_commit();
                    if std::mem::take(&mut self.open_first_file_on_detail) {
                        self.open_first_commit_file();
                    }
                }
                Err(error) => {
                    self.open_first_file_on_detail = false;
                    self.set_status(format!(
                        "Could not load commit {}: {}",
                        &hash[..7.min(hash.len())],
                        error
                    ));
                }
            }
            ctx.request_repaint();
        }

        while let Ok((id, root, base, target, files)) = self.multi_files_rx.try_recv() {
            if id != self.multi_files_request_id || root != self.repo_root {
                continue;
            }
            if let Some(detail) = self.multi_commit_detail.as_mut()
                && detail.base == base
                && detail.target == target
            {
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
        }
        // Their history shows images too, in the textures of the view that closed.
        if self.views_open != views_open && views_open == (false, false) {
            self.image_diff_state.reset_cache();
        }
        self.views_open = views_open;

        while let Ok(message) = self.blame_rx.try_recv() {
            self.receive_blame(message);
            ctx.request_repaint();
        }
        while let Ok(message) = self.history_rx.try_recv() {
            self.receive_history(message);
            ctx.request_repaint();
        }
        // It is read again when opened: closed, it neither keeps reading nor keeps its commits.
        if self.file_history.is_some() && !self.diff_history_active && !self.editor_history_active {
            self.file_history = None;
        }
        self.sync_bisect_view();

        while let Ok((id, root, path, result, read_in)) = self.diff_rx.try_recv() {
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
                Ok(diff) if close_if_empty && diff.trim().is_empty() => {
                    self.diff_error = None;
                    self.diff_too_large = None;
                    self.inspector_state.selected_file = None;
                    self.inspector_state.diff_content = None;
                }
                Ok(diff) => {
                    self.diff_error = None;
                    self.diff_too_large = None;
                    self.diff_encoding = read_in;
                    self.diff_has_invalid_utf8 = read_in.is_none() && diff.contains('\u{FFFD}');
                    let diff: std::sync::Arc<str> = if self.config.diff_ignore_trim_whitespace
                        && self.inspector_state.conflict_editor.is_none()
                    {
                        let (shown, map) =
                            ctrlgit_core::text_diff::hide_trim_whitespace_changes_mapped(&diff);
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
                    self.prompt_modal = Some(PromptModal::LfsLocks { locks });
                }
                Err(e) => self.set_status(format!("Could not read Git LFS locks: {e}")),
            }
        }

        while let Ok((root, asked, found)) = self.reword_impact_rx.try_recv() {
            if let Some(PromptModal::RewordCommit { hash, impact, .. }) = self.prompt_modal.as_mut()
                && root == self.repo_root
                && *hash == asked
                && *impact == RewordScope::Reading
            {
                *impact = RewordScope::Older(found);
            }
        }

        while let Ok((root, name, res)) = self.tag_detail_rx.try_recv() {
            if root != self.repo_root {
                continue;
            }
            match res {
                Ok(detail) => {
                    self.set_status(format!("Read tag '{name}'"));
                    self.prompt_modal = Some(PromptModal::TagDetail(detail));
                }
                Err(e) => self.set_status(format!("Failed to read tag details: {e}")),
            }
        }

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

        while let Ok((root, provider, res)) = self.pull_requests_rx.try_recv() {
            if root != self.repo_root {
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

        while let Ok((epoch, root, result, announce)) = self.refresh_rx.try_recv() {
            if epoch != self.refresh_epoch || root != self.repo_root {
                continue;
            }
            // The files on disk may have changed: found again when next drawn.
            self.compare_edit_error = None;
            self.is_refreshing = false;
            let maybe_state = match result {
                Some((RefreshOutcome::Full(state), _))
                    if crate::branch_menu::solo_scope_refs(&state)
                        .and_then(|refs| refs.first())
                        != self.solo_ref.as_ref() =>
                {
                    // Started before solo mode was entered or left: load what is asked now.
                    self.pending_full_refresh = true;
                    continue;
                }
                Some((RefreshOutcome::Full(state), cursor)) => {
                    self.refresh_cursor = Some(cursor);
                    // New rows can match the old ones in count, first commit and HEAD while
                    // holding other commits, which the graph's own cache keys would miss.
                    self.graph_state.invalidate_cache();
                    self.graph_rows_epoch = self.graph_rows_epoch.wrapping_add(1);
                    Some(*state)
                }
                Some((RefreshOutcome::Working(snapshot), cursor)) => {
                    if let Some(mut repo) = self.repo_state.take() {
                        repo.apply_working(snapshot);
                        self.refresh_cursor = Some(cursor);
                        let selected_diff_error = self.refresh_selected_working_diff(&repo);
                        self.repo_state = Some(natural_order(repo));
                        self.maybe_auto_open_conflict_view();
                        if let Some(status) = self.status_after_refresh.take() {
                            self.set_status(status);
                        } else if let Some(error) = selected_diff_error {
                            self.set_status(error);
                        }
                    } else {
                        self.pending_full_refresh = true;
                    }
                    ctx.request_repaint();
                    continue;
                }
                Some((RefreshOutcome::Unchanged, cursor)) => {
                    self.refresh_cursor = Some(cursor);
                    if let Some(status) = self.status_after_refresh.take() {
                        self.set_status(status);
                    }
                    continue;
                }
                None => {
                    self.refresh_cursor = None;
                    None
                }
            };
            if let Some(new_state) = maybe_state {
                if let Some(solo) = self.solo_ref.clone() {
                    if !crate::branch_menu::branch_ref_exists(&new_state, &solo) {
                        let name = crate::branch_menu::solo_ref_name(&solo).to_string();
                        self.repo_state = Some(natural_order(new_state));
                        self.status_after_refresh =
                            Some(format!("'{name}' no longer exists; showing every branch"));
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
                let has_filter = self.graph_filter_active();
                let first_match = if has_filter {
                    new_state.rows.first().map(|r| r.hash.clone())
                } else {
                    None
                };
                self.follow_vanished_selection(&new_state);
                self.forget_vanished_mutes(&new_state);
                let selected_diff_error = self.refresh_selected_working_diff(&new_state);
                let detected_forge =
                    ctrlgit_core::detect_forge_from_remotes(&new_state.remote_details);
                let prev_forge = self.sidebar_state.forge_provider;
                self.sidebar_state.forge_provider = detected_forge;
                self.repo_state = Some(natural_order(new_state));
                if detected_forge == ctrlgit_core::ForgeProvider::None {
                    self.sidebar_state.pull_requests.clear();
                    self.sidebar_state.pull_requests_loaded = false;
                } else if prev_forge != detected_forge
                    || (!self.sidebar_state.pull_requests_loaded
                        && !self.sidebar_state.pull_requests_loading
                        && self.sidebar_state.pull_requests_error.is_none())
                {
                    self.load_pull_requests_async();
                }
                self.maybe_auto_open_conflict_view();
                if let Some(status) = self.status_after_refresh.take() {
                    self.set_status(status);
                } else if let Some(error) = selected_diff_error {
                    self.set_status(error);
                } else if announce {
                    self.set_status("Repository refreshed");
                }
                if let Some(h) = first_match {
                    self.select_commit(h);
                }
            } else {
                if let Some(status) = self.status_after_refresh.take() {
                    self.set_status(format!("{} (repository refresh failed)", status));
                } else {
                    self.set_status("Failed to refresh repository");
                }
            }
            ctx.request_repaint();
        }

        while let Ok((root, label, result)) = self.git_action_rx.try_recv() {
            self.git_actions.remove(&root);
            if let Err(error) = &result
                && ctrlgit_core::git::exec::is_cancelled(error)
            {
                let name = repo_display_name(&root);
                self.set_status(if root == self.repo_root {
                    format!("{label} cancelled")
                } else {
                    format!("{label} cancelled in {name}")
                });
                if root == self.repo_root {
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
                match result {
                    Ok(()) => self.set_status(format!("{label} completed in {name}")),
                    Err(error) => self.set_status(format!("{label} failed in {name}: {error}")),
                }
                self.repo_cache.retain(|cached| cached.root != root);
                ctx.request_repaint();
                continue;
            }
            // What a stash brought back is a working-tree change: show the changes, not the
            // stash details still selected (its untracked files would otherwise seem missing).
            // Conflicts make git fail, and they are working-tree changes to resolve too.
            if matches!(label.as_str(), "Apply stash" | "Pop stash")
                && (result.is_ok()
                    || get_unresolved_conflict_paths(&self.repo_root)
                        .is_ok_and(|paths| !paths.is_empty()))
            {
                self.show_working_changes();
            }
            // Discard any repository snapshot started while the Git action was
            // in progress, then start a fresh one from the completed state.
            let status = match result {
                Ok(()) => {
                    if label.starts_with("Pull") || label.starts_with("Fetch") {
                        self.lfs_auto_prune();
                    }
                    Some(format!("{} completed", label))
                }
                Err(error) if label == "Push" && lfs_locked_push_message(&error).is_some() => {
                    lfs_locked_push_message(&error)
                }
                Err(error) if label == "Push" && is_push_rejection(&error) => {
                    let branch = self
                        .repo_state
                        .as_ref()
                        .and_then(|repo| repo.branch.clone())
                        .unwrap_or_else(|| "HEAD".to_string());
                    self.prompt_modal = Some(PromptModal::PushRejected {
                        branch,
                        pull: self.configured_pull(),
                    });
                    None
                }
                Err(error) if label == "Push" && is_upstream_name_mismatch(&error) => {
                    self.open_push_to(true);
                    None
                }
                Err(_error)
                    if label == "Continue rebase"
                        && get_unresolved_conflict_paths(&self.repo_root)
                            .is_ok_and(|paths| !paths.is_empty()) =>
                {
                    self.open_first_conflict_now();
                    Some(
                        "Rebase paused at conflicts in the next commit; resolve them and continue"
                            .to_string(),
                    )
                }
                Err(error) if is_lock_file_error(&error) && self.offer_stale_lock_removal() => {
                    Some(format!("{label} failed: a Git lock file is in the way"))
                }
                Err(error) if label.starts_with("Continue") && error.contains("is now empty") => Some(
                    "Nothing is left to commit once the conflicts were resolved: skip this commit, or abort"
                        .to_string(),
                ),
                Err(error)
                    if label.starts_with("Continue ")
                        && !ctrlgit_core::git::exec::skip_hooks_when_replaying()
                        && get_unresolved_conflict_paths(&self.repo_root).is_ok_and(|paths| paths.is_empty()) =>
                {
                    Some(format!(
                        "{label} failed: {error} — if a repository hook stopped it, use Continue without hooks"
                    ))
                }
                Err(error) => {
                    let stopped = self.conflict_stop_message(&error);
                    if stopped.is_some() {
                        self.open_first_conflict_now();
                    }
                    Some(stopped.unwrap_or_else(|| format!("{} failed: {}", label, error)))
                }
            };
            self.status_after_refresh = status;
            self.refresh_after_git_action();
            ctx.request_repaint();
        }

        while let Ok(path) = self.folder_pick_rx.try_recv() {
            if path.is_dir() {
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

        while let Ok(path) = self.clone_dest_pick_rx.try_recv() {
            if let Some(PromptModal::AddWorktree(form)) = self.prompt_modal.as_mut() {
                if path.is_dir() {
                    form.picked_folder(&path);
                }
            } else if !self.clone_repo_modal.is_open && self.active_tab == AppTab::Settings {
                if path.is_dir() {
                    let chosen = path.to_string_lossy().to_string();
                    self.settings_state.clone_folder_input = chosen.clone();
                    self.config.clone_default_folder = chosen;
                    let _ = ctrlgit_core::config::save_config(&self.config);
                }
            } else {
                self.clone_repo_modal.set_destination_dir(path);
            }
            ctx.request_repaint();
        }

        while let Ok((res, target_path)) = self.clone_res_rx.try_recv() {
            match res {
                Ok(_) => {
                    self.clone_repo_modal.finish_success();
                    self.set_status(format!("Cloned into {target_path}"));
                    self.open_repository(target_path);
                }
                Err(err) if err == ctrlgit_core::CLONE_CANCELLED => {
                    self.clone_repo_modal.finish_error(None);
                    self.set_status("Clone cancelled".to_string());
                }
                Err(err) => {
                    self.clone_repo_modal.finish_error(Some(err.clone()));
                    self.set_status(format!("Clone failed: {}", err));
                }
            }
            ctx.request_repaint();
        }

        while let Ok(path) = self.patch_file_pick_rx.try_recv() {
            let path_str = path.to_string_lossy().to_string();
            match &mut self.prompt_modal {
                Some(PromptModal::ExportPatch { output_path, .. }) => {
                    *output_path = path_str;
                }
                Some(PromptModal::ApplyPatch {
                    patch_path,
                    check_result,
                    ..
                }) => {
                    *patch_path = path_str;
                    *check_result = None;
                }
                Some(PromptModal::ExportArchive { output_path, .. }) => {
                    *output_path = path_str;
                }
                _ => {}
            }
            ctx.request_repaint();
        }

        while let Ok(path) = self.export_settings_pick_rx.try_recv() {
            if let Err(err) = self
                .settings_state
                .export_settings_to_path(&self.config, &path)
            {
                self.set_status(err);
            } else {
                self.set_status(format!("Exported settings to {}", path.display()));
            }
            ctx.request_repaint();
        }

        while let Ok(path) = self.git_executable_pick_rx.try_recv() {
            let chosen = path.to_string_lossy().to_string();
            self.settings_state.git_executable_input = chosen.clone();
            self.config.git_use_custom_executable = true;
            self.config.git_executable_path = chosen;
            let _ = ctrlgit_core::config::save_config(&self.config);
            ctx.request_repaint();
        }

        while let Ok(result) = self.credentials_forgotten_rx.try_recv() {
            let message = match result {
                Ok(()) => "Forgot the saved credentials: the next command asks again".to_string(),
                Err(e) => format!("Could not forget the saved credentials: {e}"),
            };
            self.settings_state.feedback_message = Some((message.clone(), Instant::now()));
            self.set_status(message);
            ctx.request_repaint();
        }

        while let Ok(path) = self.import_settings_pick_rx.try_recv() {
            match self
                .settings_state
                .import_settings_from_path(ctx, &mut self.config, &path)
            {
                Ok(()) => {
                    self.applied_theme = Some(resolve_config_theme(&self.config));
                    self.applied_zoom = normalize_zoom_factor(self.config.ui_zoom_factor);
                    self.sidebar_state = SidebarState::with_saved_sections(&self.config);
                    self.set_status(format!("Imported settings from {}", path.display()));
                }
                Err(err) => {
                    self.set_status(err);
                }
            }
            ctx.request_repaint();
        }

        // The system dialogs run in another process: look for their answer until they close.
        if crate::dialog::picker_open() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        self.apply_more_commits(ctx);

        if self.pending_full_refresh && !self.is_refreshing {
            self.refresh_state_with_status(false);
        }

        if !self.git_actions.is_empty()
            || self.is_refreshing
            || self.more_commits_epoch.is_some()
            || self.auto_fetch_running
            || self.diff_loading
            || self.local_jobs_pending > 0
            || self.commit_detail_loading.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // First, so its Enter and Escape reach no other dialog or shortcut.
        if let Some(dialog) = self.askpass_dialog.take() {
            self.askpass_dialog = dialog.show(&ctx);
        }
        // Before any shortcut: while the terminal has the keyboard, its keys go to the shell.
        self.terminal_state.capture_input(&ctx);
        let mut next_open_repo = None;
        let mut next_close_tab = None;
        if self.inspector_state.conflict_editor.is_none() {
            self.conflict_sidebar_override = None;
        }
        if !self.code_view_open() {
            self.code_sidebar_override = None;
        }
        self.code_view_settled =
            self.code_view_open() && (self.code_view_settled || !egui::Popup::is_any_open(&ctx));

        // Keyboard Shortcuts
        let typing = ui.ctx().egui_wants_keyboard_input() || ui.ctx().text_edit_focused();
        // Arrow keys move through lists only when no dialog, menu or palette has them.
        let nothing_on_top = self.prompt_modal.is_none()
            && !self.command_palette.is_open
            && !self.clone_repo_modal.is_open
            && !egui::Popup::is_any_open(&ctx);
        let lists_have_keys = !typing && nothing_on_top;
        // F7 types nothing, so the merge tool takes it from its output and its find bar too.
        if nothing_on_top && self.active_tab == AppTab::Graph {
            let step = ui.input(|i| {
                (!i.modifiers.command && !i.modifiers.ctrl && i.key_pressed(egui::Key::F7))
                    .then_some(!i.modifiers.shift)
            });
            if let (Some(forward), Some(editor)) =
                (step, self.inspector_state.conflict_editor.as_mut())
                && (!ctx.text_edit_focused() || editor.has_text_focus(&ctx))
            {
                editor.step_conflict(forward);
            }
        }
        if !typing {
            let alt_up = ui.input(|i| {
                i.modifiers.alt
                    && !i.modifiers.command
                    && !i.modifiers.ctrl
                    && i.key_pressed(egui::Key::ArrowUp)
            });
            let alt_down = ui.input(|i| {
                i.modifiers.alt
                    && !i.modifiers.command
                    && !i.modifiers.ctrl
                    && i.key_pressed(egui::Key::ArrowDown)
            });
            let plain_up = ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::ArrowUp));
            let plain_down =
                ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::ArrowDown));
            let f7_next = ui.input(|i| {
                !i.modifiers.shift
                    && !i.modifiers.command
                    && !i.modifiers.ctrl
                    && i.key_pressed(egui::Key::F7)
            });
            let f7_prev = ui.input(|i| {
                i.modifiers.shift
                    && !i.modifiers.command
                    && !i.modifiers.ctrl
                    && i.key_pressed(egui::Key::F7)
            });

            // The Compare tab steps through its files itself (`render_compare_view`).
            if lists_have_keys && self.active_tab == AppTab::Settings {
                if plain_down {
                    self.step_settings_category(true);
                } else if plain_up {
                    self.step_settings_category(false);
                }
            } else if lists_have_keys && self.active_tab == AppTab::Graph {
                let diff_open =
                    self.inspector_state.selected_file.is_some() || self.editor_file_path.is_some();
                let has_text_caret = self.inspector_state.diff_selection.view.selection.is_some()
                    || self.editor_view.selection.is_some();

                if f7_next || f7_prev {
                    if self.inspector_state.selected_file.is_some()
                        && self.inspector_state.conflict_editor.is_none()
                        && self.diff_shown()
                    {
                        self.inspector_state.diff_selection.step_change(f7_next);
                    }
                } else if alt_down {
                    self.step_inspector_file(true);
                } else if alt_up {
                    self.step_inspector_file(false);
                } else if (plain_down || plain_up)
                    && !has_text_caret
                    && !self.diff_history_active
                    && !self.editor_history_active
                    && (diff_open || self.inspector_hovered)
                {
                    // The file list has the key: the graph under it must not move its selection too.
                    ui.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown);
                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp);
                    });
                    self.step_inspector_file(plain_down);
                }
            }

            if ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && !i.modifiers.shift
                    && i.key_pressed(egui::Key::Tab)
            }) {
                self.next_repo_tab();
            } else if ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && i.modifiers.shift
                    && i.key_pressed(egui::Key::Tab)
            }) {
                self.prev_repo_tab();
            } else if ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && !i.modifiers.shift
                    && i.key_pressed(egui::Key::W)
            }) {
                if self.editor_file_path.is_some() {
                    self.editor_file_path = None;
                    self.editor_file_content = None;
                    self.editor_blame_result = None;
                    self.editor_blame_active = false;
                } else if let Some(pos) = self
                    .open_repo_tabs
                    .iter()
                    .position(|r| r == &self.repo_root)
                {
                    next_close_tab = Some(pos);
                }
            } else if ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && !i.modifiers.shift
                    && i.key_pressed(egui::Key::T)
            }) {
                self.open_repository_dialog();
            }
        }
        if !typing
            && ui.input(|i| {
                (i.modifiers.command || i.modifiers.ctrl)
                    && !i.modifiers.shift
                    && i.key_pressed(egui::Key::H)
            })
        {
            if self.active_tab == AppTab::Reflog {
                self.active_tab = AppTab::Graph;
            } else {
                self.active_tab = AppTab::Reflog;
                self.bisect_open = false;
                self.editor_file_path = None;
                self.load_reflog_if_needed();
            }
        }
        if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && i.modifiers.shift
                && i.key_pressed(egui::Key::P)
        }) {
            if self.command_palette.is_open && self.command_palette.mode == PaletteMode::Commands {
                self.command_palette.close();
            } else {
                self.command_palette
                    .open(PaletteMode::Commands, &self.repo_root);
            }
        } else if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && !i.modifiers.shift
                && i.key_pressed(egui::Key::P)
        }) {
            if self.command_palette.is_open && self.command_palette.mode == PaletteMode::Files {
                self.command_palette.close();
            } else {
                self.command_palette
                    .open(PaletteMode::Files, &self.repo_root);
            }
        } else if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && i.modifiers.shift
                && i.key_pressed(egui::Key::O)
        }) {
            self.open_clone_dialog();
        } else if ui
            .input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::O))
        {
            self.open_repository_dialog();
        }
        if ui.input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::F)) {
            // Ctrl+F searches what is on screen: the merge tool, the open diff, the open file,
            // else the graph.
            let merge_tool =
                self.active_tab == AppTab::Graph && self.inspector_state.conflict_editor.is_some();
            let diff_open = self.active_tab == AppTab::Graph
                && self.inspector_state.selected_file.is_some()
                && self.inspector_state.diff_content.is_some()
                && self.inspector_state.conflict_editor.is_none()
                && !self.diff_blame_active;
            if merge_tool {
                if let Some(editor) = &mut self.inspector_state.conflict_editor {
                    editor.request_find();
                }
            } else if diff_open {
                self.inspector_state.diff_selection.view.find.request_open();
            } else if self.active_tab == AppTab::Graph
                && self.editor_file_path.is_some()
                && !self.editor_blame_active
            {
                self.editor_view.find.request_open();
            } else {
                self.graph_search_open = true;
                self.graph_search_focus = true;
                self.active_tab = AppTab::Graph;
            }
        }
        self.update_graph_search();
        // In a text field (commit message, conflict output, find bar) Ctrl+Z / Ctrl+Y undo and
        // redo the typing: they must never also rewrite the repository's history.
        let redo_keys = ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && ((i.modifiers.shift && i.key_pressed(egui::Key::Z))
                    || i.key_pressed(egui::Key::Y))
        });
        if !typing {
            if redo_keys {
                self.run_redo();
            } else if ui
                .input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Z))
            {
                self.run_undo();
            }
        }
        // Zoom by 10% steps (egui's own keyboard zoom is off, see `configure_theme`).
        let zoom_key = ui.input(|i| {
            if !(i.modifiers.command || i.modifiers.ctrl) {
                None
            } else if i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals) {
                Some(UI_ZOOM_STEP)
            } else if i.key_pressed(egui::Key::Minus) {
                Some(-UI_ZOOM_STEP)
            } else if i.key_pressed(egui::Key::Num0) {
                Some(0.0)
            } else {
                None
            }
        });
        if let Some(step) = zoom_key {
            let zoom = if step == 0.0 {
                UI_ZOOM_DEFAULT
            } else {
                normalize_zoom_factor(self.config.ui_zoom_factor) + step
            };
            self.set_zoom_factor(ui.ctx(), zoom);
        }
        if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && (i.key_pressed(egui::Key::Backtick) || i.key_pressed(egui::Key::J))
        }) {
            self.console_state.is_open = !self.console_state.is_open;
            if self.console_state.is_open {
                self.terminal_state.is_open = false;
            }
        }
        let code_on_screen = self.editor_file_path.is_some()
            || self.inspector_state.diff_content.is_some()
            || (self.active_tab == AppTab::Compare && !self.compare_files.is_empty());
        if code_on_screen
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| {
                i.modifiers.alt
                    && !i.modifiers.command
                    && !i.modifiers.ctrl
                    && i.key_pressed(egui::Key::Z)
            })
        {
            self.toggle_word_wrap();
        }
        if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && i.modifiers.shift
                && i.key_pressed(egui::Key::B)
        }) {
            self.toggle_sidebar();
        } else if ui
            .input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::B))
        {
            self.config.show_inspector = !self.config.show_inspector;
            let _ = ctrlgit_core::config::save_config(&self.config);
        }
        if ui
            .input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Comma))
        {
            if self.active_tab == AppTab::Settings {
                self.active_tab = AppTab::Graph;
            } else {
                self.active_tab = AppTab::Settings;
            }
        }
        let mouse_back = ui.input(|i| {
            i.pointer.button_clicked(egui::PointerButton::Extra1)
                || i.raw.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::PointerButton {
                            button: egui::PointerButton::Extra1,
                            pressed: true,
                            ..
                        }
                    )
                })
        });
        if mouse_back {
            if self.active_tab == AppTab::Settings {
                self.active_tab = AppTab::Graph;
            } else if let Some(parent) = self
                .repo_state
                .as_ref()
                .and_then(|r| r.parent_repo.as_ref())
            {
                next_open_repo = Some(parent.root.clone());
            }
        }
        // In a text field Alt+← moves a word back (Option+← on macOS).
        let return_to_parent_key = !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft));
        if return_to_parent_key
            && let Some(parent) = self
                .repo_state
                .as_ref()
                .and_then(|r| r.parent_repo.as_ref())
        {
            next_open_repo = Some(parent.root.clone());
        }
        if ui.input(|i| i.key_pressed(egui::Key::F5)) {
            self.refresh_state();
        }
        // Esc with a menu or a list open closes just that (egui does it).
        let popup_open = egui::Popup::is_any_open(&ctx);
        if !popup_open && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.command_palette.is_open {
                self.command_palette.close();
            } else if self.active_tab == AppTab::Settings {
                self.active_tab = AppTab::Graph;
            } else if self.clone_repo_modal.is_open && !self.clone_repo_modal.is_cloning {
                self.clone_repo_modal.close();
            } else if self.prompt_modal.is_some() {
                self.prompt_modal = None;
            } else if self.console_state.is_open {
                self.console_state.is_open = false;
            } else if !self.sidebar_state.picks.is_empty() {
                self.sidebar_state.picks.clear();
            } else if self.active_tab == AppTab::Compare {
                // Typing in the file, Esc leaves the text first; then it leaves the edit mode.
                // The Graph's search, filter and diff are not on screen here: Esc leaves them be.
                if self.compare_editing.is_some() && !ui.ctx().egui_wants_keyboard_input() {
                    self.compare_editing = None;
                }
                self.compare_image = None;
            } else if self.graph_search_open {
                self.close_graph_search();
            } else if self.graph_path_filter.is_some() {
                self.set_graph_path_filter(None);
            } else if self
                .inspector_state
                .conflict_editor
                .as_ref()
                .is_some_and(|editor| editor.find_open())
            {
                // Esc closes the search before it closes the merge tool.
                if let Some(editor) = &mut self.inspector_state.conflict_editor {
                    editor.close_find();
                }
            } else if self
                .inspector_state
                .conflict_editor
                .as_mut()
                .is_some_and(|editor| editor.close_completion(&ctx))
            {
                // And the list of words in its output.
            } else if (self.diff_file_mode || self.editor_edit_mode)
                && ui.ctx().egui_wants_keyboard_input()
            {
                // Typing in the file: Esc leaves the text (or closes its completion) first.
            } else if self.inspector_state.selected_file.is_some()
                && self.inspector_state.conflict_editor.is_none()
                && self.inspector_state.diff_selection.view.find.open
            {
                // Esc closes the search first, then drops the selection, then closes the diff.
                self.inspector_state.diff_selection.view.find.open = false;
                self.inspector_state.diff_selection.view.find.in_selection = None;
            } else if self.inspector_state.selected_file.is_some()
                && self.inspector_state.conflict_editor.is_none()
                && (!self
                    .inspector_state
                    .diff_selection
                    .selected_lines
                    .is_empty()
                    || self.inspector_state.diff_selection.view.selection.is_some())
            {
                self.inspector_state.diff_selection.clear_selection();
            } else if self.inspector_state.selected_file.is_some() {
                self.inspector_state.conflict_editor = None;
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.inspector_state.diff_selection.clear();
                self.diff_blame_active = false;
                self.diff_blame_result = None;
            } else if self.editor_file_path.is_some() && self.editor_view.find.open {
                self.editor_view.find.open = false;
                self.editor_view.find.in_selection = None;
            } else if self.editor_file_path.is_some() && self.editor_view.selection.is_some() {
                self.editor_view.selection = None;
            } else if self.editor_file_path.is_some() {
                self.editor_file_path = None;
                self.editor_file_content = None;
                self.editor_blame_result = None;
                self.editor_blame_active = false;
            } else if self.selected_hashes.len() > 1 {
                self.selected_hashes.clear();
                if let Some(ref d) = self.commit_detail {
                    self.selected_hashes.insert(d.hash.clone());
                }
            }
        }

        // Top Toolbar & Menu Bar
        // The title bar is the deepest layer; it has no bottom margin, so the active tab reaches
        // its edge and opens into the chrome below.
        let top_bar_frame = bar_frame(ui.style()).inner_margin(egui::Margin {
            left: 8,
            right: 8,
            top: 4,
            bottom: 0,
        });
        egui::Panel::top("top_menu")
            .frame(top_bar_frame)
            .show_separator_line(false)
            .show(ui, |ui| {
                let avail_w = ui.available_width();

                // Panel toggles and zoom controls live on the right; tools are in the action bar above the graph.
                let zoom_controls_w: f32 = if avail_w >= 560.0 { 96.0 } else { 0.0 };
                let needed_right_w: f32 = 26.0 * 2.0 + 4.0 + zoom_controls_w;
                let right_need_w = needed_right_w.min((avail_w * 0.88).max(180.0));

                // Primary tabs are centred on the window. Not on the graph area: the sidebar and the
                // inspector come and go with what is selected (a diff puts the sidebar aside, Reflog
                // and Settings have no inspector), and the tabs moved with them.
                let stable_tabs_w = self.stable_primary_tabs_width(ui);
                let transient_tabs_w = self.transient_primary_tabs_width(ui);
                let gap = ui.spacing().item_spacing.x;
                let max_left_w = (avail_w - stable_tabs_w - gap * 2.0 - right_need_w).max(0.0);
                // Keep File / Repository and the current branch visible: on a narrow window the tabs
                // move right of the centre rather than push the branch out of view. This depends on
                // the window's width only, never on the selection.
                let min_left_w = 300.0_f32.min(max_left_w);
                let left_w = (avail_w * 0.5 - gap - stable_tabs_w * 0.5)
                    .max(min_left_w)
                    .min(max_left_w);
                // The file tab takes what is left before the right zone, and is clipped past it.
                let tabs_w = (stable_tabs_w + transient_tabs_w)
                    .min((avail_w - left_w - gap * 2.0 - right_need_w).max(stable_tabs_w));

                let zone_ltr = egui::Layout::left_to_right(egui::Align::Center);
                let zone_rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.horizontal(|ui| {
                    let (bar_rect, _) =
                        ui.allocate_exact_size(vec2(avail_w, TOP_BAR_HEIGHT), Sense::hover());
                    let left_rect = Rect::from_min_size(bar_rect.min, vec2(left_w, TOP_BAR_HEIGHT));
                    let tabs_rect = Rect::from_min_size(
                        pos2(left_rect.right() + gap, bar_rect.top()),
                        vec2(tabs_w, TOP_BAR_HEIGHT),
                    );
                    let right_rect = Rect::from_min_max(
                        pos2(tabs_rect.right() + gap, bar_rect.top()),
                        bar_rect.right_bottom(),
                    );
                    top_bar_zone(ui, left_rect, zone_ltr, |ui| {
                        ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));

                        egui::MenuBar::new().ui(ui, |ui| {
                            // File: where repositories come from and the application itself.
                            // Repository: what to do with the one that is open. Nothing in both.
                            ui.menu_button("File", |ui| {
                                if ui
                                    .add(
                                        egui::Button::new("New Repository Tab…")
                                            .shortcut_text("Ctrl+T"),
                                    )
                                    .clicked()
                                {
                                    self.open_repository_dialog();
                                    ui.close();
                                }
                                if ui
                                    .add(
                                        egui::Button::new("Open Repository…")
                                            .shortcut_text("Ctrl+O"),
                                    )
                                    .clicked()
                                {
                                    self.open_repository_dialog();
                                    ui.close();
                                }
                                if self.open_repo_tabs.len() > 1
                                    && ui
                                        .add(
                                            egui::Button::new("Close Repository Tab")
                                                .shortcut_text("Ctrl+W"),
                                        )
                                        .clicked()
                                {
                                    if let Some(pos) = self
                                        .open_repo_tabs
                                        .iter()
                                        .position(|r| r == &self.repo_root)
                                    {
                                        next_close_tab = Some(pos);
                                    }
                                    ui.close();
                                }
                                if ui
                                    .add(
                                        egui::Button::new("Clone Repository…")
                                            .shortcut_text("Ctrl+Shift+O"),
                                    )
                                    .clicked()
                                {
                                    self.open_clone_dialog();
                                    ui.close();
                                }
                                let recent: Vec<String> = self
                                    .config
                                    .recent_repos
                                    .iter()
                                    .filter(|path| **path != self.repo_root)
                                    .take(10)
                                    .cloned()
                                    .collect();
                                ui.add_enabled_ui(!recent.is_empty(), |ui| {
                                    ui.menu_button("Open Recent", |ui| {
                                        for path in &recent {
                                            let name = repo_display_name(path);
                                            if ui.button(&name).on_hover_text(path).clicked() {
                                                next_open_repo = Some(path.clone());
                                                ui.close();
                                            }
                                        }
                                    });
                                });
                                ui.separator();
                                if self.active_tab == AppTab::Settings {
                                    if ui
                                        .add(
                                            egui::Button::new("Exit Settings").shortcut_text("Esc"),
                                        )
                                        .clicked()
                                    {
                                        self.active_tab = AppTab::Graph;
                                        ui.close();
                                    }
                                } else if ui
                                    .add(egui::Button::new("Settings").shortcut_text("Ctrl+,"))
                                    .clicked()
                                {
                                    self.active_tab = AppTab::Settings;
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button("Quit").clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });

                            ui.menu_button("Repository", |ui| {
                                if let Some(parent) = self
                                    .repo_state
                                    .as_ref()
                                    .and_then(|r| r.parent_repo.as_ref())
                                {
                                    let parent_root = parent.root.clone();
                                    if ui
                                        .add(
                                            egui::Button::new(format!(
                                                "↖ Return to {}",
                                                parent.name
                                            ))
                                            .shortcut_text("Alt+Up"),
                                        )
                                        .clicked()
                                    {
                                        next_open_repo = Some(parent_root);
                                        ui.close();
                                    }
                                    ui.separator();
                                }
                                let has_repo = self.repo_state.is_some();
                                ui.add_enabled_ui(has_repo, |ui| {
                                    if ui.button("Fetch All Remotes").clicked() {
                                        let prune = self.config.fetch_auto_prune;
                                        self.run_git_action_async(
                                            "Fetch all remotes",
                                            move |root| {
                                                fetch(&root, prune).map_err(|e| e.to_string())
                                            },
                                        );
                                        ui.close();
                                    }
                                    let (pull_mode, options) = self.configured_pull();
                                    if ui.button(pull_mode.label()).clicked() {
                                        self.run_git_action_async(pull_mode.label(), move |root| {
                                            pull(&root, pull_mode, options)
                                                .map_err(|e| e.to_string())
                                        });
                                        ui.close();
                                    }
                                    if ui.button("Push").clicked() {
                                        self.run_git_action_async("Push", |root| {
                                            push(&root, None).map_err(|e| e.to_string())
                                        });
                                        ui.close();
                                    }
                                    if ui
                                        .button("Pull From…")
                                        .on_hover_text(
                                            "Pull a branch of a remote other than the upstream",
                                        )
                                        .clicked()
                                    {
                                        self.open_pull_from();
                                        ui.close();
                                    }
                                    if ui
                                        .button("Push To…")
                                        .on_hover_text(
                                            "Push the current branch to a remote branch you choose",
                                        )
                                        .clicked()
                                    {
                                        self.open_push_to(false);
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("Reveal in File Manager").clicked() {
                                        let root = self.repo_root.clone();
                                        match open::that_detached(&root) {
                                            Ok(()) => self.set_status(format!(
                                                "Opened '{root}' in file manager"
                                            )),
                                            Err(e) => self.set_status(format!(
                                                "Could not reveal '{root}' in file manager: {e}"
                                            )),
                                        }
                                        ui.close();
                                    }
                                    if ui.button("Open in Terminal").clicked() {
                                        if let Err(e) = open_terminal(&self.repo_root) {
                                            self.set_status(format!(
                                                "Could not open a terminal: {e}"
                                            ));
                                        }
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui
                                        .add(egui::Button::new("Refresh").shortcut_text("F5"))
                                        .clicked()
                                    {
                                        self.refresh_state();
                                        ui.close();
                                    }
                                });
                            });

                            ui.separator();

                            // Repository › branch, inside the menu bar: egui's MenuBar takes the zone's
                            // whole width, so anything after it was out of view. Both names shorten
                            // with "…" to the room left before the tabs (the full names on hover).
                            let repo_name = self
                                .repo_state
                                .as_ref()
                                .map(|r| r.name.clone())
                                .unwrap_or_else(|| "CtrlGit".to_string());
                            // A rebase leaves HEAD detached: name the branch being rebased. Otherwise a
                            // detached HEAD (as submodules usually are) shows its commit.
                            let current_branch = self
                                .repo_state
                                .as_ref()
                                .and_then(|r| {
                                    r.branch.clone().or_else(|| {
                                        if r.operation.as_deref() == Some("rebase") {
                                            r.operation_detail.as_ref().map(|d| d.source.clone())
                                        } else {
                                            r.head.as_ref().map(|h| {
                                                format!(
                                                    "{} (detached)",
                                                    h.chars().take(7).collect::<String>()
                                                )
                                            })
                                        }
                                    })
                                })
                                .unwrap_or_else(|| "HEAD".to_string());
                            let in_operation = self
                                .repo_state
                                .as_ref()
                                .is_some_and(|r| r.operation.is_some());

                            // In a submodule the first crumb leads back to the main repository. It is
                            // the one visible way back (with Repository > Return, Alt+Up and the
                            // mouse's back button), so it never hides: on a narrow bar it is "↖" alone.
                            if let Some(parent) = self
                                .repo_state
                                .as_ref()
                                .and_then(|r| r.parent_repo.as_ref())
                            {
                                let room = ui.available_width();
                                let label = if room >= 240.0 {
                                    crate::fit::elided(
                                        ui,
                                        &format!("↖ {}", parent.name),
                                        font_small(),
                                        warning(),
                                        (room * 0.3).min(180.0),
                                    )
                                } else {
                                    crate::fit::elided(ui, "↖", font_small(), warning(), 40.0)
                                };
                                let parent_btn = ui.add(tinted_galley_button(label, warning()));
                                let parent_btn = accessible(
                                    parent_btn,
                                    egui::Role::Button,
                                    None,
                                    "Return to the main repository",
                                );
                                if parent_btn
                                    .on_hover_text(format!(
                                        "Return to the main repository {}\n{} (Alt+Up)",
                                        parent.name, parent.root
                                    ))
                                    .clicked()
                                {
                                    next_open_repo = Some(parent.root.clone());
                                }
                                ui.label(
                                    egui::RichText::new("›")
                                        .font(font_small())
                                        .color(text_dim()),
                                );
                            }

                            let room = ui.available_width() - 8.0;
                            if room >= 180.0 {
                                let (r_ic, _) =
                                    ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                paint_codicon(ui.painter(), r_ic, Codicon::Folder, info());
                                let repo_room = (room * 0.4).min(220.0);
                                let galley = crate::fit::elided(
                                    ui,
                                    &repo_name,
                                    font_small(),
                                    text_bright(),
                                    repo_room,
                                );
                                let repo_btn =
                                    ui.add(egui::Label::new(galley).sense(Sense::click()));
                                if repo_btn.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if repo_btn
                                    .on_hover_text(format!(
                                        "{repo_name}\nOpen the repository manager"
                                    ))
                                    .clicked()
                                {
                                    self.sidebar_state.show_repo_manager =
                                        !self.sidebar_state.show_repo_manager;
                                }
                                ui.label(
                                    egui::RichText::new("›")
                                        .font(font_small())
                                        .color(text_dim()),
                                );
                            }
                            let branch_color = if in_operation { warning() } else { success() };
                            let branch_room = ui.available_width() - 8.0;
                            if let Some(chip) = crate::fit::chip_within(
                                ui,
                                Some(Codicon::GitBranch),
                                &current_branch,
                                branch_color,
                                font_small(),
                                branch_room.min(320.0),
                            ) {
                                chip.on_hover_text(format!("Current branch: {current_branch}"));
                            }
                        });
                    });

                    // Centre Zone: Primary tabs (Graph, Compare, Reflog, Changes), centred on the window
                    top_bar_zone(ui, tabs_rect, zone_ltr, |ui| self.render_primary_tabs(ui));

                    // Right Zone: zoom controls and panel toggles; tools sit in the action bar above the graph.
                    top_bar_zone(ui, right_rect, zone_rtl, |ui| {
                        ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                        if self.active_tab != AppTab::Settings {
                            let is_insp = self.config.show_inspector;
                            let insp_tt = if is_insp {
                                "Hide Inspector Panel (Ctrl+B)"
                            } else {
                                "Show Inspector Panel (Ctrl+B)"
                            };
                            if codicon_icon_toggle_button(
                                ui,
                                Codicon::LayoutSidebarRight,
                                14.0,
                                is_insp,
                                insp_tt,
                            )
                            .clicked()
                            {
                                self.config.show_inspector = !self.config.show_inspector;
                                let _ = ctrlgit_core::config::save_config(&self.config);
                            }

                            let is_sb = self.is_sidebar_visible();
                            let sb_tt = if is_sb {
                                "Hide Left Sidebar (Ctrl+Shift+B)"
                            } else {
                                "Show Left Sidebar (Ctrl+Shift+B)"
                            };
                            if codicon_icon_toggle_button(
                                ui,
                                Codicon::LayoutSidebarLeft,
                                14.0,
                                is_sb,
                                sb_tt,
                            )
                            .clicked()
                            {
                                self.toggle_sidebar();
                            }
                        }
                        if ui.available_width() >= 92.0 {
                            if self.active_tab != AppTab::Settings {
                                let (sep_rect, _) =
                                    ui.allocate_exact_size(vec2(6.0, 14.0), Sense::hover());
                                ui.painter().line_segment(
                                    [
                                        pos2(sep_rect.center().x, sep_rect.top() + 1.0),
                                        pos2(sep_rect.center().x, sep_rect.bottom() - 1.0),
                                    ],
                                    Stroke::new(1.0, border_subtle()),
                                );
                            }
                            self.render_zoom_controls(ui);
                        }
                    });
                });
            });

        // Repository Tabs Bar (when multiple repositories are open)
        if self.active_tab != AppTab::Settings && self.open_repo_tabs.len() > 1 {
            let tabs_bar_frame = egui::Frame::new()
                .fill(bg_secondary())
                .stroke(Stroke::new(1.0, border_subtle()))
                .inner_margin(egui::Margin {
                    left: 8,
                    right: 8,
                    top: 3,
                    bottom: 3,
                });
            egui::Panel::top("repo_tabs_bar")
                .frame(tabs_bar_frame)
                .show_separator_line(false)
                .show(ui, |ui| {
                    self.render_repo_tabs_bar(ui, &mut next_open_repo, &mut next_close_tab);
                });
        }

        // Solo Mode Banner
        if self.active_tab != AppTab::Settings {
            if let Some(ref solo) = self.solo_ref {
                let shown: Vec<String> = self
                    .repo_state
                    .as_ref()
                    .and_then(crate::branch_menu::solo_scope_refs)
                    .filter(|refs| refs.first() == Some(solo))
                    .unwrap_or(std::slice::from_ref(solo))
                    .iter()
                    .map(|r| format!("'{}'", crate::branch_menu::solo_ref_name(r)))
                    .collect();
                let solo_name = shown.join(" and ");
                egui::Panel::top("solo_banner")
                    .frame(
                        egui::Frame::new()
                            .fill(info().linear_multiply(0.14))
                            .stroke(Stroke::new(1.0, info().linear_multiply(0.6)))
                            .inner_margin(egui::Margin::symmetric(10, 6)),
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("🎯 Solo Mode").strong().color(info()));
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!(
                                        "Showing only the history of {}",
                                        solo_name
                                    ))
                                    .color(text_primary()),
                                )
                                .truncate(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let exit = ui
                                        .add(
                                            solid_button("✕ Show All Branches", Tone::Accent)
                                                .min_size(vec2(0.0, 24.0)),
                                        )
                                        .on_hover_text(
                                            "Exit solo mode and show every branch in the graph",
                                        );
                                    if exit.clicked() {
                                        self.set_solo(None);
                                    }
                                },
                            );
                        });
                    });
            }

            let elements_hidden = !self.muted_branches.is_empty()
                || !self.muted_tags.is_empty()
                || !self.muted_stashes.is_empty()
                || self.hide_tags
                || self.hide_stashes;
            if self.solo_ref.is_none() && elements_hidden {
                let mut parts = Vec::new();
                if !self.muted_branches.is_empty() {
                    let count = self.muted_branches.len();
                    parts.push(format!("{count} branch(es)"));
                }
                if self.hide_tags {
                    parts.push(match self.muted_tags.len() {
                        0 => "all tags".to_string(),
                        shown => format!("all tags but {shown}"),
                    });
                } else if !self.muted_tags.is_empty() {
                    let count = self.muted_tags.len();
                    parts.push(format!("{count} tag(s)"));
                }
                if self.hide_stashes {
                    parts.push(match self.muted_stashes.len() {
                        0 => "all stashes".to_string(),
                        shown => format!("all stashes but {shown}"),
                    });
                } else if !self.muted_stashes.is_empty() {
                    let count = self.muted_stashes.len();
                    parts.push(format!("{count} stash(es)"));
                }
                let hidden_summary = parts.join(", ");
                egui::Panel::top("muted_banner")
                    .frame(
                        egui::Frame::new()
                            .fill(warning().linear_multiply(0.12))
                            .stroke(Stroke::new(1.0, warning().linear_multiply(0.5)))
                            .inner_margin(egui::Margin::symmetric(10, 6)),
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            paint_codicon(ui.painter(), icon_rect, Codicon::EyeClosed, warning());
                            ui.label(
                                egui::RichText::new(format!("👁 Elements hidden in graph: {hidden_summary}"))
                                    .strong()
                                    .color(warning()),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let exit = ui
                                    .add(
                                        solid_button("👁 Show All (Unmute All)", Tone::Accent)
                                            .min_size(vec2(0.0, 24.0)),
                                    )
                                    .on_hover_text("Unmute all hidden branches, tags, and stashes in the graph");
                                if exit.clicked() {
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
                                    self.refresh_state();
                                }
                            });
                        });
                    });
            }
        }

        // Bottom Status Bar (3 distinct non-overlapping zones: Left Repo info, Center Notification badge, Right Tools)
        egui::Panel::bottom("status_bar")
            .frame(bar_frame(ui.style()))
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // As tall as the notification badge, so the bar and the panels above it don't
                    // jump when a notification comes and goes.
                    ui.set_min_height(ui_px(20.0) + 12.0);
                    let avail_w = ui.available_width();
                    let (logs_len, err_count) = ctrlgit_core::get_git_command_log_summary();
                    let is_open = self.console_state.is_open;

                    let is_narrow = avail_w < 700.0;
                    let is_very_narrow = avail_w < 500.0;

                    let mut console_label = if is_narrow {
                        format!("Console ({})", logs_len)
                    } else {
                        format!("Git Console ({})", logs_len)
                    };
                    if err_count > 0 {
                        console_label.push_str(&format!(" ⚠ {}", err_count));
                    }

                    let has_editor = ctrlgit_core::is_editor_available(&self.config.editor_command);
                    let active_operation = self
                        .repo_state
                        .as_ref()
                        .and_then(|repo| repo.operation.as_deref())
                        .filter(|operation| matches!(*operation, "merge" | "rebase" | "am"))
                        .map(str::to_string);
                    let editor_name =
                        ctrlgit_core::ops::editor_display_name(&self.config.editor_command);
                    // A failure stays longer than other news, and as long as the pointer is on it.
                    let has_status_msg = self.status_message.as_ref().is_some_and(|(msg, time)| {
                        time.elapsed()
                            < Duration::from_secs(if is_failure_status(msg) { 15 } else { 5 })
                    });

                    // 1. Calculate space for Right Tools (Console, Terminal, Editor)
                    let mut tools_w = 0.0;
                    tools_w +=
                        crate::fit::text_width(ui, &console_label, font_body()) + 26.0 + 16.0;
                    tools_w += if is_very_narrow {
                        32.0
                    } else {
                        crate::fit::text_width(ui, "Terminal", font_body()) + 26.0 + 16.0
                    } + 8.0;
                    if has_editor {
                        tools_w += if is_very_narrow {
                            32.0
                        } else {
                            crate::fit::text_width(ui, &editor_name, font_body()) + 26.0 + 16.0
                        } + 8.0;
                    }
                    if active_operation.is_some() {
                        tools_w += 210.0;
                    }
                    let tools_w = tools_w.min((avail_w * 0.55).max(70.0));

                    // 2. Budget space for Left repo/branch info vs Center status notification
                    let rem_w = (avail_w - tools_w - 16.0).max(20.0);
                    let (left_w, badge_w) = if has_status_msg {
                        let bw = if is_narrow {
                            (rem_w * 0.40).clamp(60.0, 180.0)
                        } else {
                            (rem_w * 0.45).clamp(80.0, 260.0)
                        };
                        let lw = (rem_w - bw - 8.0).max(10.0);
                        (lw, bw)
                    } else {
                        (rem_w, 0.0)
                    };

                    // Zone A: Left Repository Path & Active Branch (Strictly clipped and truncated)
                    ui.allocate_ui_with_layout(
                        vec2(left_w, ui_px(20.0)),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                            // The branch's room is set aside first, up to half the zone; a long path is
                            // then shortened into what is left instead of squeezing the branch to nothing.
                            let branch = self
                                .repo_state
                                .as_ref()
                                .and_then(|state| state.branch.as_deref());
                            let branch_room = match branch {
                                Some(branch) if left_w >= 160.0 => {
                                    (crate::fit::text_width(ui, branch, font_small()) + 40.0)
                                        .min(left_w * 0.5)
                                }
                                _ => 0.0,
                            };
                            ui.allocate_ui_with_layout(
                                vec2((left_w - branch_room).max(10.0), ui_px(20.0)),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&self.repo_root)
                                                .font(font_small())
                                                .color(text_dim()),
                                        )
                                        .truncate(),
                                    );
                                },
                            );

                            if left_w >= 160.0
                                && let Some(branch) =
                                    self.repo_state.as_ref().and_then(|r| r.branch.as_ref())
                            {
                                ui.separator();
                                let (icon_rect, _) =
                                    ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                                paint_codicon(
                                    ui.painter(),
                                    icon_rect,
                                    Codicon::GitBranch,
                                    success(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(branch)
                                            .font(font_small())
                                            .color(success())
                                            .strong(),
                                    )
                                    .truncate(),
                                );
                            }
                        },
                    );

                    // Zone B: Center Notification Badge (Dedicated isolated rect, no overlap with repo root or tools)
                    if has_status_msg && let Some((ref msg, _)) = self.status_message {
                        let failure = is_failure_status(msg);
                        let (icon, tone) = if failure {
                            (Codicon::Error, danger())
                        } else {
                            (Codicon::Info, info())
                        };
                        let one_line = msg
                            .split('\n')
                            .map(str::trim)
                            .filter(|line| !line.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        let badge = ui.allocate_ui_with_layout(
                            vec2(badge_w, ui_px(20.0)),
                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| {
                                ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                                egui::Frame::new()
                                    .fill(mix(bg_primary(), tone, 0.12))
                                    .stroke(Stroke::new(1.0, tone.linear_multiply(0.4)))
                                    .corner_radius(CornerRadius::same(3))
                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                                            let (ic_rect, _) = ui.allocate_exact_size(
                                                vec2(12.0, 12.0),
                                                Sense::hover(),
                                            );
                                            paint_codicon(ui.painter(), ic_rect, icon, tone);
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&one_line)
                                                        .font(font_small())
                                                        .color(tone)
                                                        .strong(),
                                                )
                                                .truncate()
                                                .selectable(false),
                                            );
                                        });
                                    });
                            },
                        );
                        let badge = ui.interact(
                            badge.response.rect,
                            egui::Id::unique("ctrlgit_status_badge"),
                            Sense::click(),
                        );
                        let tip = if failure {
                            format!("{msg}\n\nClick to open the Git Console")
                        } else {
                            msg.clone()
                        };
                        let badge = badge.on_hover_ui(|ui| {
                            ui.set_max_width(ui_px(560.0));
                            ui.label(tip);
                        });
                        if badge.hovered()
                            && let Some((_, time)) = self.status_message.as_mut()
                        {
                            *time = Instant::now();
                        }
                        if failure && badge.clicked() {
                            self.console_state.is_open = true;
                            self.terminal_state.is_open = false;
                        }
                        if failure {
                            badge.on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                    }

                    // Zone C: Right Tools (Console, Terminal, Editor)
                    let right_alloc_w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        vec2(right_alloc_w, ui_px(20.0)),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));

                            // Console Drawer Toggle Button in Status Bar
                            let console_btn = ui.add(
                                egui::Button::new(
                                    egui::RichText::new(&console_label)
                                        .font(font_small())
                                        .color(if err_count > 0 {
                                            danger()
                                        } else if is_open {
                                            text_bright()
                                        } else {
                                            text_muted()
                                        })
                                        .strong(),
                                )
                                .fill(if is_open {
                                    bg_selected()
                                } else {
                                    egui::Color32::TRANSPARENT
                                }),
                            );
                            if console_btn
                                .on_hover_text(
                                    "Toggle Git Console & Diagnostics (Ctrl+` or Ctrl+J)",
                                )
                                .clicked()
                            {
                                self.console_state.is_open = !self.console_state.is_open;
                                if self.console_state.is_open {
                                    self.terminal_state.is_open = false;
                                }
                            }

                            let (icon_rect, _) =
                                ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                            paint_codicon(
                                ui.painter(),
                                icon_rect,
                                Codicon::Terminal,
                                if is_open { accent() } else { text_muted() },
                            );

                            ui.separator();

                            // Integrated terminal, sliding up over the graph, in the open repository
                            let term_open = self.terminal_state.is_open;
                            let term_tooltip =
                                "Toggle the integrated terminal at the repository root";
                            let term_btn = if is_very_narrow {
                                codicon_icon_button(ui, Codicon::Terminal, 12.0, term_tooltip)
                            } else {
                                let btn = ui.add(
                                    egui::Button::new(
                                        egui::RichText::new("Terminal")
                                            .font(font_small())
                                            .color(if term_open {
                                                text_bright()
                                            } else {
                                                text_muted()
                                            })
                                            .strong(),
                                    )
                                    .fill(if term_open {
                                        bg_selected()
                                    } else {
                                        egui::Color32::TRANSPARENT
                                    }),
                                );
                                let (t_icon_rect, _) =
                                    ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                paint_codicon(
                                    ui.painter(),
                                    t_icon_rect,
                                    Codicon::Terminal,
                                    if term_open { accent() } else { text_muted() },
                                );
                                btn
                            };
                            if term_btn.on_hover_text(term_tooltip).clicked() {
                                self.terminal_state.toggle();
                                // In place of the console: one drawer at a time.
                                if self.terminal_state.is_open {
                                    self.console_state.is_open = false;
                                }
                            }

                            if has_editor {
                                ui.separator();
                                let ed_btn = if is_very_narrow {
                                    codicon_icon_button(
                                        ui,
                                        Codicon::Code,
                                        12.0,
                                        &format!("Open in {}", editor_name),
                                    )
                                } else {
                                    let btn = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new(&editor_name)
                                                .font(font_small())
                                                .color(text_muted())
                                                .strong(),
                                        )
                                        .fill(egui::Color32::TRANSPARENT),
                                    );
                                    let (ed_icon_rect, _) =
                                        ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                    paint_codicon(
                                        ui.painter(),
                                        ed_icon_rect,
                                        Codicon::Code,
                                        text_muted(),
                                    );
                                    btn
                                };
                                if ed_btn
                                    .on_hover_text(format!("Open in {}", editor_name))
                                    .clicked()
                                {
                                    if let Err(e) = ctrlgit_core::open_in_editor(
                                        &self.repo_root,
                                        &self.config.editor_command,
                                    ) {
                                        self.set_status(format!("Failed to open editor: {}", e));
                                    } else {
                                        self.set_status(format!("Opened in {}", editor_name));
                                    }
                                }
                            }
                        },
                    );
                });
            });

        // Git Output & Diagnostics Console Drawer Panel (sits above Status Bar)
        if self.console_state.is_open {
            egui::Panel::bottom("console_drawer_panel")
                .exact_size(self.console_state.height)
                .resizable(false)
                .show_separator_line(true)
                .show(ui, |ui| {
                    render_console_drawer(ui, &mut self.console_state);
                });
        }

        // Left Sidebar (Branches, Remotes, Submodules, Tags, Stashes, or Settings Navigation)
        if self.is_sidebar_visible() {
            let sb_width = self.config.sidebar_width.clamp(140.0, 600.0);
            let sidebar_response = egui::Panel::left("sidebar_panel")
                .frame(chrome_frame(ui.style()))
                .exact_size(sb_width)
                .resizable(false)
                .show_separator_line(false)
                .show(ui, |ui| {
                    if self.active_tab == AppTab::Settings {
                        render_settings_sidebar(ui, &mut self.settings_state, &mut self.config);
                    } else if let Some(ref repo) = self.repo_state {
                        if self.sidebar_state.selected_hashes != self.selected_hashes {
                            self.sidebar_state.selected_hashes = self.selected_hashes.clone();
                        }
                        if let Some(action) =
                            render_sidebar(ui, &mut self.sidebar_state, repo, &mut self.config)
                        {
                            self.dispatch_sidebar_action(ui.ctx(), action, &mut next_open_repo);
                        }
                    } else if self.is_refreshing {
                        ui.vertical_centered(|ui| {
                            ui.add_space(30.0);
                            ui.spinner();
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new("Loading repository...").color(text_dim()),
                            );
                        });
                    } else {
                        ui.vertical_centered(|ui| {
                            ui.add_space(30.0);
                            ui.label(egui::RichText::new("No repository opened").color(text_dim()));
                            ui.horizontal(|ui| {
                                if ui.button("Open Repository…").clicked() {
                                    self.open_repository_dialog();
                                }
                                if ui.button("Clone Repository…").clicked() {
                                    self.open_clone_dialog();
                                }
                            });
                        });
                    }
                });

            let sb_rect = sidebar_response.response.rect;
            let sb_sep_rect = Rect::from_min_max(
                pos2(sb_rect.right() - 4.0, sb_rect.top()),
                pos2(sb_rect.right() + 4.0, sb_rect.bottom()),
            );
            let sb_sep_resp = ui.interact(
                sb_sep_rect,
                ui.make_persistent_id("sidebar_resize_splitter"),
                Sense::click_and_drag(),
            );
            if sb_sep_resp.hovered() || sb_sep_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                ui.painter().line_segment(
                    [
                        pos2(sb_rect.right(), sb_rect.top()),
                        pos2(sb_rect.right(), sb_rect.bottom()),
                    ],
                    Stroke::new(2.0, accent()),
                );
            }
            if sb_sep_resp.dragged() {
                let delta = sb_sep_resp.drag_delta().x;
                self.config.sidebar_width = (self.config.sidebar_width + delta).clamp(140.0, 600.0);
            }
            // Saved once, when the drag ends: `dragged()` is already false on the release frame.
            if sb_sep_resp.drag_stopped() {
                let _ = ctrlgit_core::config::save_config(&self.config);
            }
            if sb_sep_resp.double_clicked() {
                self.config.sidebar_width = 240.0;
                let _ = ctrlgit_core::config::save_config(&self.config);
            }
        }

        if let Some(p) = next_open_repo {
            self.open_repository(p);
        }
        if let Some(idx) = next_close_tab {
            self.close_repo_tab(idx);
        }

        // Main Center Content based on Active Tab
        match self.active_tab {
            AppTab::Settings => {
                egui::CentralPanel::default().show(ui, |ui| {
                    if render_settings_content(
                        ui,
                        &mut self.config,
                        &mut self.settings_state,
                        self.repo_state.as_ref(),
                        &self.repo_root,
                    ) {
                        self.active_tab = AppTab::Graph;
                    }
                });
            }
            AppTab::Graph => {
                // Right Inspector Panel
                if !self.config.show_inspector {
                    self.inspector_hovered = false;
                }
                if self.config.show_inspector {
                    let insp_width = self.config.inspector_width.clamp(200.0, 750.0);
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
                                self.inspector_state.keys_free = self.prompt_modal.is_none()
                                    && !self.command_palette.is_open
                                    && !self.clone_repo_modal.is_open
                                    && !egui::Popup::is_any_open(ui.ctx());
                                let action = render_inspector(
                                    ui,
                                    &mut self.inspector_state,
                                    repo,
                                    self.commit_detail.as_ref(),
                                    self.multi_commit_detail.as_ref(),
                                );
                                self.config.commit_message_height = self.inspector_state.message_height;
                                if std::mem::take(&mut self.inspector_state.message_height_changed) {
                                    let _ = ctrlgit_core::config::save_config(&self.config);
                                }
                                if let Some(action) = action {
                                    match action {
                                        InspectorAction::SetFileView { tree } => self.set_file_view(tree),
                                        InspectorAction::SelectFile(file) => {
                                            self.inspector_state.conflict_editor = None;
                                            self.inspector_state.selected_file = Some(file.clone());
                                            self.inspector_state.is_working_tree = false;
                                            self.inspector_state.is_staged = false;
                                            self.inspector_state.diff_selection.clear();
                                            let diff_source =
                                                if let Some(ref md) = self.multi_commit_detail {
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
                                                        .map(|r| {
                                                            r.working
                                                                .staged
                                                                .iter()
                                                                .any(|f| f.path == file.path)
                                                        })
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
                                        InspectorAction::SelectWorkingFile { file, is_staged } => {
                                            // The other section's selection goes: one section
                                            // at a time holds the selected files.
                                            if is_staged {
                                                self.inspector_state.selected_files.clear();
                                            } else {
                                                self.inspector_state.selected_staged_files.clear();
                                            }
                                            self.inspector_state.conflict_editor = None;
                                            self.inspector_state.selected_file = Some(file.clone());
                                            self.inspector_state.is_working_tree = true;
                                            self.inspector_state.is_staged = is_staged;
                                            self.inspector_state.diff_selection.clear();
                                            let diff_source = if is_staged {
                                                DiffSource::Staged
                                            } else {
                                                DiffSource::Unstaged
                                            };
                                            self.request_file_diff(diff_source, &file, true);
                                        }
                                        InspectorAction::SelectConflictFile(file) => {
                                            self.open_conflict_file(file);
                                        }
                                        InspectorAction::ContinueOperation { kind, message, skip_hooks } => {
                                            self.continue_operation(kind, message, skip_hooks);
                                        }
                                        InspectorAction::SkipOperation(operation) => {
                                            let commit = self
                                                .repo_state
                                                .as_ref()
                                                .and_then(|repo| repo.operation_detail.as_ref())
                                                .and_then(|detail| detail.commit.clone());
                                            self.prompt_modal = Some(PromptModal::SkipCommitConfirm { operation, commit });
                                        }
                                        InspectorAction::AbortOperation(operation) => {
                                            self.prompt_modal = Some(PromptModal::AbortOperationConfirm { operation });
                                        }
                                        InspectorAction::MarkResolved(paths) => {
                                            self.mark_conflicts_resolved(paths, false);
                                        }
                                        InspectorAction::RestartConflicts(paths) => {
                                            self.prompt_modal = Some(PromptModal::RestartConflictsConfirm { paths });
                                        }
                                        InspectorAction::StageFiles(paths) => {
                                            self.queue_local_job("Staging", None, move |root| {
                                                stage_files(root, &paths)
                                                    .map(|_| format!("Staged {} file(s)", paths.len()))
                                                    .map_err(|e| format!("Stage failed: {}", e))
                                            });
                                        }
                                        InspectorAction::UnstageFiles(paths) => {
                                            let count = paths.len();
                                            let paths = self.with_renamed_from(paths);
                                            self.queue_local_job("Unstaging", None, move |root| {
                                                unstage_files(root, &paths)
                                                    .map(|_| format!("Unstaged {count} file(s)"))
                                                    .map_err(|e| format!("Unstage failed: {}", e))
                                            });
                                        }
                                        InspectorAction::DiscardFiles(paths) => {
                                            // From the unstaged list: what is staged stays staged,
                                            // so a staged rename's old name is left alone too.
                                            self.request_destructive(DestructiveAction::DiscardFiles(paths));
                                        }
                                        InspectorAction::DiscardAll => {
                                            self.request_destructive(DestructiveAction::DiscardAll);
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
                                        InspectorAction::OpenLocallyIgnoredModal => {
                                            let repo_path = self.repo_root.clone();
                                            let files = ctrlgit_core::ops::list_locally_ignored_files(&repo_path).unwrap_or_default();
                                            self.prompt_modal = Some(PromptModal::LocallyIgnoredFiles {
                                                filter: String::new(),
                                                files,
                                            });
                                        }
                                        InspectorAction::LfsLockFile(path) => self.lfs_lock(path, true),
                                        InspectorAction::LfsUnlockFile(path) => self.lfs_lock(path, false),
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
                                            self.prompt_modal = Some(PromptModal::StashSave {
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
                                                    .map_err(|e| format!("Stash failed: {e}"))
                                                },
                                            );
                                        }
                                        InspectorAction::OpenInEditor(path) => {
                                            self.open_file_in_editor(path);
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
                                        } => {
                                            if let Some(refusal) = self.unfinished_submodule_staged() {
                                                self.set_status(refusal);
                                            } else {
                                                // Queued behind any staging still running, so it
                                                // commits exactly what was staged before the click.
                                                let (summary, description) =
                                                    crate::inspector::panel_kit::split_message(&message);
                                                let follow_up = JobFollowUp::Commit { summary, description };
                                                let gpg_sign_opt = if gpg_sign {
                                                    Some(true)
                                                } else if self.inspector_state.gpg_sign_toggled {
                                                    Some(false)
                                                } else {
                                                    None
                                                };
                                                self.queue_local_job("Committing", Some(follow_up), move |root| {
                                                    ctrlgit_core::ops::commit_changes_ext(
                                                        root,
                                                        &message,
                                                        amend,
                                                        signoff,
                                                        gpg_sign_opt,
                                                    )
                                                    .map(|_| "Changes committed".to_string())
                                                    .map_err(|e| format!("Commit failed: {}", e))
                                                });
                                            }
                                        }
                                        InspectorAction::AmendToggled(amend) => self.amend_toggled(amend),
                                        InspectorAction::RewordCommitPrompt { hash } => {
                                            self.open_reword_prompt(hash);
                                        }
                                        InspectorAction::SelectCommit(hash) => {
                                            self.graph_state.scroll_to_hash = Some(hash.clone());
                                            self.select_commit_in_graph(hash);
                                        }
                                        InspectorAction::ApplyStashFile(file) => self.apply_stash_file(file),
                                        InspectorAction::ApplyStash(r) => {
                                            self.run_git_action_async("Apply stash", move |root| stash_apply(&root, &r).map_err(|e| e.to_string()));
                                        }
                                        InspectorAction::PopStash(r) => {
                                            self.run_git_action_async("Pop stash", move |root| stash_pop(&root, &r).map_err(|e| e.to_string()));
                                        }
                                        InspectorAction::DropStash(r) => {
                                            self.request_destructive(DestructiveAction::DropStash { stash_ref: r });
                                        }
                                        InspectorAction::BranchFromStash(r) => {
                                            self.prompt_modal = Some(PromptModal::BranchFromStash {
                                                stash_ref: r,
                                                branch_name: String::new(),
                                            });
                                        }
                                        InspectorAction::CopyHash(hash) => {
                                            ui.ctx().copy_text(hash.clone());
                                            self.set_status(format!("Copied {}", hash));
                                        }
                                    }
                                }
                            }
                        });

                    let insp_rect = insp_response.response.rect;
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
                        self.config.inspector_width =
                            (self.config.inspector_width - delta).clamp(200.0, 750.0);
                    }
                    if insp_sep_resp.drag_stopped() {
                        let _ = ctrlgit_core::config::save_config(&self.config);
                    }
                    if insp_sep_resp.double_clicked() {
                        self.config.inspector_width = 340.0;
                        let _ = ctrlgit_core::config::save_config(&self.config);
                    }
                }

                // Central View: Rebase Editor, Center-Stage Diff Viewer OR Graph Canvas
                egui::CentralPanel::default().show(ui, |ui| {
                    // The integrated terminal slides up over the bottom of the graph area.
                    if !self.repo_root.is_empty() {
                        render_terminal_drawer(ui, &mut self.terminal_state, &self.repo_root);
                    }
                    if let Some(editor) = self.rebase_editor.as_mut() {
                        match render_rebase_editor(ui, editor) {
                            Some(RebaseEditorAction::Start) => self.start_rebase_editor(),
                            Some(RebaseEditorAction::Cancel) => self.rebase_editor = None,
                            None => {}
                        }
                        return;
                    }
                    self.render_git_action_toolbar(ui);
                    self.render_operation_banner(ui);
                    self.render_bisect_banner(ui);
                    self.render_path_filter_banner(ui);
                    ui.add_space(6.0);
                    if self.bisect_open && self.repo_state.as_ref().is_some_and(|r| r.bisect.is_some()) {
                        let busy = self.repo_busy(&self.repo_root);
                        let selected = (self.selected_hashes.len() == 1)
                            .then(|| self.selected_hashes.iter().next().cloned())
                            .flatten();
                        let keys_free = self.prompt_modal.is_none()
                            && !self.command_palette.is_open
                            && !self.clone_repo_modal.is_open
                            && !egui::Popup::is_any_open(ui.ctx());
                        if let Some(action) = crate::bisect_panel::render_bisect_view(
                            ui,
                            self.bisect_view.as_ref(),
                            busy,
                            keys_free,
                            selected.as_deref(),
                        ) {
                            self.handle_bisect_action(action);
                        }
                        return;
                    }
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
                        let queued_save = self
                            .merge_save_queued
                            .take()
                            .filter(|path| *path == editor.path)
                            .map(|_| ConflictMergeAction::Save);
                        let conflict_action = render_conflict_merge(ui, editor).or(queued_save);
                        self.config.conflicts_panes_share = editor.panes_share;
                        if std::mem::take(&mut editor.panes_share_dropped) {
                            let _ = ctrlgit_core::config::save_config(&self.config);
                        }

                        match conflict_action {
                            Some(ConflictMergeAction::OpenExternal) => {
                                self.launch_merge_tool(ui.ctx(), file.path.clone());
                            }
                            Some(ConflictMergeAction::StepFile(forward)) => self.step_inspector_file(forward),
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
                                self.prompt_modal = Some(PromptModal::SaveLowConfidence { path: file.path.clone(), answers, doubt });
                            }
                            Some(chosen @ (ConflictMergeAction::UseSide(_) | ConflictMergeAction::UseBase)) => {
                                let root = self.repo_root.clone();
                                let resolved = self.while_no_write(&root, "Use this version", |_| match chosen {
                                    ConflictMergeAction::UseSide(Side::Current) => {
                                        (resolve_conflict_with_side(&root, &file.path, true), "current")
                                    }
                                    ConflictMergeAction::UseSide(Side::Incoming) => {
                                        (resolve_conflict_with_side(&root, &file.path, false), "incoming")
                                    }
                                    _ => (resolve_conflict_with_base(&root, &file.path), "base"),
                                });
                                // None: the repository was busy, and the status bar says so.
                                if let Some((result, version)) = resolved {
                                match result {
                                    Ok(()) => {
                                        self.refresh_state();
                                        self.set_status(format!("Used {version} version for '{}'", file.path));
                                        match get_unresolved_conflict_paths(&self.repo_root) {
                                            Ok(paths) => {
                                                if let Some(next_path) = paths.first() {
                                                    self.open_conflict_file(FileChange {
                                                        status: "C".to_string(),
                                                        path: next_path.clone(),
                                                        old_path: None,
                                                    });
                                                } else {
                                                    self.inspector_state.conflict_editor = None;
                                                    self.inspector_state.selected_file = None;
                                                    self.inspector_state.diff_content = None;
                                                }
                                            }
                                            Err(error) => self.set_status(format!(
                                                "Conflict resolved, but remaining conflicts could not be loaded: {}",
                                                error
                                            )),
                                        }
                                    }
                                    Err(error) => self.set_status(format!(
                                        "Could not use selected conflict version: {}",
                                        error
                                    )),
                                }
                                }
                            }
                            Some(ConflictMergeAction::Save) => {
                                if let Some(editor) = self.inspector_state.conflict_editor.as_ref() {
                                    if editor.conflict_count() == 0 {
                                        self.set_status("No text conflict markers were detected; use the external editor and mark the file resolved");
                                    } else if !editor.can_save() {
                                        self.set_status("Review each conflict section before saving this file");
                                    } else {
                                        let resolution_result = match editor.delete_on_resolution {
                                            Some(use_current) => resolve_conflict_with_side(
                                                &self.repo_root,
                                                &file.path,
                                                use_current,
                                            ),
                                            None => save_conflict_resolution_with(
                                                &self.repo_root,
                                                &file.path,
                                                &editor.proposal,
                                                LineEnding::from_setting(&self.config.editor_line_ending),
                                            ),
                                        };
                                        match resolution_result {
                                            Ok(()) => {
                                                self.refresh_state();
                                                self.set_status(format!("Resolved '{}'", file.path));
                                                match get_unresolved_conflict_paths(&self.repo_root) {
                                                    Ok(paths) => {
                                                        if let Some(next_path) = paths.first() {
                                                            self.open_conflict_file(FileChange {
                                                                status: "C".to_string(),
                                                                path: next_path.clone(),
                                                                old_path: None,
                                                            });
                                                        } else {
                                                            self.inspector_state.conflict_editor = None;
                                                            self.inspector_state.selected_file = None;
                                                            self.inspector_state.diff_content = None;
                                                        }
                                                    }
                                                    Err(error) => self.set_status(format!(
                                                        "Conflict resolved, but remaining conflicts could not be loaded: {}",
                                                        error
                                                    )),
                                                }
                                            }
                                            Err(error) => self.set_status(format!(
                                                "Could not save conflict resolution: {}",
                                                error
                                            )),
                                        }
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
                        ui.vertical(|ui| {
                            // Center-Stage Diff Top Bar (tabbed editor)
                            let is_working_tree = self.inspector_state.is_working_tree;
                            let is_staged = self.inspector_state.is_staged;
                            // What the actions would change: the selected added and removed lines.
                            let is_hex = self.is_hex_diff_active(diff, &file.path);
                            let sel_count = self.inspector_state.diff_selection.selected_changes;
                            let is_image = is_image_path(&file.path);
                            let has_text_selection = is_working_tree && !is_hex && !is_image && sel_count > 0;
                            // What applies to what is shown stays lit, the rest stays in its place.
                            let diff_shown = self.diff_shown();
                            let text_diff_shown = diff_shown && !is_hex;
                            let wraps = text_diff_shown || self.diff_file_mode;
                            let editing = self.diff_file_mode && is_working_tree;

                            let context = self.diff_context();
                            let (back, file_step) = toolbar::bar(ui, "diff_bar", |ui| {
                                    if toolbar::close_button(ui, "Close diff (Esc)") {
                                        close_diff = true;
                                    }
                                    if !is_image {
                                        ui.separator();
                                        if let Some(mode) = toolbar::diff_style(ui, self.inspector_state.diff_mode, diff_shown) {
                                            self.set_diff_mode(mode);
                                        }
                                        if toolbar::hex_toggle(ui, is_hex, diff_shown) {
                                            self.hex_diff_override = Some(!is_hex);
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
                                        encoding_choice = ui.add_enabled_ui(wraps, |ui| encoding_picker(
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
                                        if self.config.blame_enabled && toolbar::blame_toggle(ui, self.diff_blame_active, !is_hex) {
                                            self.diff_blame_active = !self.diff_blame_active;
                                            self.diff_file_mode = false;
                                            self.diff_history_active = false;
                                            if self.diff_blame_result.is_none() {
                                                self.diff_blame_source = None;
                                            }
                                        }
                                        let toggle_file = if is_working_tree {
                                            toolbar::edit_toggle(ui, self.diff_file_mode, !is_hex)
                                        } else {
                                            toolbar::committed_file_toggle(ui, self.diff_file_mode, !is_hex)
                                        };
                                        if toggle_file {
                                            self.diff_file_mode = !self.diff_file_mode;
                                            self.diff_blame_active = false;
                                            self.diff_history_active = false;
                                            if self.diff_file_mode && is_working_tree {
                                                let target_line = self.inspector_state.diff_selection.target_file_line()
                                                    .or_else(|| self.diff_file_view.selection.map(|s| s.caret.line as usize + 1));
                                                if let Some(editor) = self.editors.get_mut(&file.path) {
                                                    editor.reload_if_clean(&self.repo_root);
                                                    if let Some(line) = target_line {
                                                        editor.pending_scroll_line = Some(line);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if toolbar::history_toggle(ui, self.diff_history_active) {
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
                                        ).corner_radius(CornerRadius::same(3));
                                        if ui.add(clear_btn).on_hover_text("Clear the Selection (Esc)").clicked() {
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
                                    } else if self.is_hex_diff_active(diff, &file.path) && is_working_tree {
                                        ui.separator();
                                        if is_staged {
                                            let unstage_btn = tinted_button("Unstage Binary", warning());
                                            if ui.add(unstage_btn).clicked() {
                                                let paths = vec![file.path.clone()];
                                                let count = paths.len();
                                                let paths = self.with_renamed_from(paths);
                                                self.queue_local_job("Unstaging", None, move |root| {
                                                    ctrlgit_core::ops::unstage_files(root, &paths)
                                                        .map(|_| format!("Unstaged {count} file(s)"))
                                                        .map_err(|e| format!("Unstage failed: {}", e))
                                                });
                                            }
                                        } else {
                                            let discard_btn = tinted_button("Discard Binary", danger());
                                            if ui.add(discard_btn).clicked() {
                                                self.request_destructive(DestructiveAction::DiscardFiles(vec![file.path.clone()]));
                                            }
                                            let stage_btn = tinted_button("Stage Binary", success());
                                            if ui.add(stage_btn).clicked() {
                                                let paths = vec![file.path.clone()];
                                                self.queue_local_job("Staging", None, move |root| {
                                                    ctrlgit_core::ops::stage_files(root, &paths)
                                                        .map(|_| format!("Staged {} file(s)", paths.len()))
                                                        .map_err(|e| format!("Stage failed: {}", e))
                                                });
                                            }
                                        }
                                    } else if is_image_path(&file.path) && is_working_tree {
                                        ui.separator();
                                        if is_staged {
                                            let unstage_btn = tinted_button("Unstage Image", warning());
                                            if ui.add(unstage_btn).clicked() {
                                                let paths = vec![file.path.clone()];
                                                let count = paths.len();
                                                let paths = self.with_renamed_from(paths);
                                                self.queue_local_job("Unstaging", None, move |root| {
                                                    ctrlgit_core::ops::unstage_files(root, &paths)
                                                        .map(|_| format!("Unstaged {count} file(s)"))
                                                        .map_err(|e| format!("Unstage failed: {}", e))
                                                });
                                            }
                                        } else {
                                            let discard_btn = tinted_button("Discard Image", danger());
                                            if ui.add(discard_btn).clicked() {
                                                self.request_destructive(DestructiveAction::DiscardFiles(vec![file.path.clone()]));
                                            }
                                            let stage_btn = tinted_button("Stage Image", success());
                                            if ui.add(stage_btn).clicked() {
                                                let paths = vec![file.path.clone()];
                                                self.queue_local_job("Staging", None, move |root| {
                                                    ctrlgit_core::ops::stage_files(root, &paths)
                                                        .map(|_| format!("Staged {} file(s)", paths.len()))
                                                        .map_err(|e| format!("Stage failed: {}", e))
                                                });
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
                                    .corner_radius(CornerRadius::same(3));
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
                                if let Some(ref blame) = self.diff_blame_result {
                                    let heat = BlameHeat::from_config(&self.config);
                                    render_interactive_blame(ui, &file.path, blame, heat, &mut self.blame_jump_commit);
                                } else {
                                    ui.centered_and_justified(|ui| {
                                        ui.spinner();
                                    });
                                }
                            } else if is_image_path(&file.path) {
                                self.render_image_diff(ui, file);
                            } else if self.is_hex_diff_active(diff, &file.path) {
                                self.render_hex_diff(ui, file);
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
                                large_diff_wanted = render_too_large_diff(ui, size);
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
                                let selectable = self.inspector_state.is_working_tree
                                    && self.diff_encoding.is_none_or(|name| name == ctrlgit_core::encoding::UTF8);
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
                                    },
                                ) {
                                    diff_action = Some(act);
                                }
                            }
                        });

                        if large_diff_wanted {
                            self.show_large_diff();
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
                        let mouse_back = ui.input(|i| {
                            i.pointer.button_clicked(egui::PointerButton::Extra1)
                                || (!typing && i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft))
                                || i.raw.events.iter().any(|e| {
                                    matches!(
                                        e,
                                        egui::Event::PointerButton {
                                            button: egui::PointerButton::Extra1,
                                            pressed: true,
                                            ..
                                        }
                                    )
                                })
                        });

                        if mouse_back {
                            close_diff = true;
                        }

                        if close_diff {
                            self.inspector_state.selected_file = None;
                            self.inspector_state.diff_content = None;
                            self.inspector_state.diff_selection.clear();
                            self.diff_blame_active = false;
                            self.diff_blame_result = None;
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
                        };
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
                        let editor_back = ui.input(|i| {
                            i.pointer.button_clicked(egui::PointerButton::Extra1)
                                || (!typing && i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft))
                                || i.raw.events.iter().any(|e| {
                                    matches!(
                                        e,
                                        egui::Event::PointerButton {
                                            button: egui::PointerButton::Extra1,
                                            pressed: true,
                                            ..
                                        }
                                    )
                                })
                        });
                        if editor_back {
                            close_editor = true;
                        }

                        let external_open_error = render_file_editor_view(
                            ui,
                            &self.repo_root,
                            file_path,
                            content,
                            self.editor_blame_result.as_ref(),
                            self.editor_blame_active,
                            self.config.blame_enabled,
                            BlameHeat::from_config(&self.config),
                            &mut toggle_blame,
                            &mut close_editor,
                            &mut self.blame_jump_commit,
                            &text_options,
                            &mut text_requests,
                            &mut self.editor_view,
                            &mut |ui| other_body = Some(ui.available_rect_before_wrap()),
                        );
                        if let Some(rect) = other_body {
                            ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                                if self.editor_history_active {
                                    self.keep_file_history_on(file_path, None);
                                    self.render_history_body(ui);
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
                                let target_line = self.editor_view.selection.map(|s| s.caret.line as usize + 1);
                                if let Some(editor) = self.editors.get_mut(file_path) {
                                    editor.reload_if_clean(&self.repo_root);
                                    if let Some(line) = target_line {
                                        editor.pending_scroll_line = Some(line);
                                    }
                                }
                            } else {
                                self.load_editor_file(file_path);
                            }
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
                                self.open_file_history(file_path, None);
                            }
                        }
                        if let Some(error) = external_open_error {
                            self.set_status(error);
                        }
                        if text_requests.toggle_wrap {
                            self.toggle_word_wrap();
                        }
                        if let Some(choice) = text_requests.encoding {
                            self.set_file_encoding(file_path, choice);
                        }

                        if toggle_blame {
                            self.editor_blame_active = !self.editor_blame_active;
                            if self.editor_blame_active {
                                self.editor_edit_mode = false;
                                self.editor_history_active = false;
                                if self.editor_blame_result.is_none() {
                                    self.request_blame(BlameTarget::Editor, file_path.clone(), (None, file_path.clone()));
                                }
                            }
                        }

                        if close_editor {
                            self.editor_file_path = None;
                            self.editor_file_content = None;
                            self.editor_blame_result = None;
                            self.editor_blame_active = false;
                            self.editor_history_active = false;
                            self.editor_edit_mode = false;
                        }
                    } else if let Some(ref repo) = self.repo_state {
                        let branch_colors = self.config.graph_branch_label_colors;

                        let keyboard = self.prompt_modal.is_none()
                            && !self.clone_repo_modal.is_open
                            && !self.command_palette.is_open;
                        self.graph_state.show_avatars = self.config.graph_avatars;
                        if let Some(action) = render_graph_canvas(
                            ui,
                            &mut self.graph_state,
                            repo,
                            &self.selected_hashes,
                            branch_colors,
                            keyboard,
                            (&self.inspector_state.commit_message, &self.inspector_state.commit_description),
                        ) {
                            match action {
                                GraphAction::SelectCommit(hash) => {
                                    self.select_commit_in_graph(hash);
                                }
                                GraphAction::OpenCommitDiff(hash) => {
                                    self.select_commit_in_graph(hash);
                                    // The details arrive in the background; open the first file then.
                                    self.open_first_file_on_detail = true;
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
                                    self.checkout_branch(&tag_name);
                                }
                                GraphAction::FastForward(target) => {
                                    self.queue_local_job(&format!("Fast-forwarding to '{target}'"), None, move |root| {
                                        fast_forward(root, &target)
                                            .map(|_| format!("Fast-forwarded to '{target}'"))
                                            .map_err(|e| format!("Fast-forward failed: {e}"))
                                    });
                                }
                                GraphAction::CreateBranchPrompt(hash) => {
                                    self.prompt_modal = Some(PromptModal::CreateBranch { at: hash, name: String::new() });
                                }
                                GraphAction::CreateTagPrompt(hash) => {
                                    self.prompt_modal = Some(PromptModal::CreateTag {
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
                                    self.run_git_action_async("Stash", |root| stash_push(&root, None, false, Some("CtrlGit quick stash")).map_err(|e| e.to_string()));
                                }
                                GraphAction::StashStaged => {
                                    self.run_git_action_async("Stash staged changes", |root| stash_push(&root, None, true, Some("CtrlGit staged stash")).map_err(|e| e.to_string()));
                                }
                                GraphAction::StashPrompt => {
                                    self.prompt_modal = Some(PromptModal::StashSave {
                                        message: String::new(),
                                        staged_only: false,
                                        include_untracked: true,
                                        paths: None,
                                    });
                                }
                                GraphAction::ApplyStash(ref_name) => {
                                    self.run_git_action_async("Apply stash", move |root| stash_apply(&root, &ref_name).map_err(|e| e.to_string()));
                                }
                                GraphAction::PopStash(ref_name) => {
                                    self.run_git_action_async("Pop stash", move |root| stash_pop(&root, &ref_name).map_err(|e| e.to_string()));
                                }
                                GraphAction::DropStash(ref_name) => {
                                    self.request_destructive(DestructiveAction::DropStash { stash_ref: ref_name });
                                }
                                GraphAction::BranchFromStashPrompt(ref_name) => {
                                    self.prompt_modal = Some(PromptModal::BranchFromStash {
                                        stash_ref: ref_name,
                                        branch_name: String::new(),
                                    });
                                }
                                GraphAction::DeleteBranch(name) => {
                                    self.delete_local_branch(name);
                                }
                                GraphAction::Branch(action) => {
                                    self.handle_branch_action(ui.ctx(), action);
                                }
                                GraphAction::ForceDeleteBranchPrompt(name) => {
                                    self.prompt_modal = Some(PromptModal::DeleteBranchConfirm {
                                        name,
                                        unmerged: true,
                                    });
                                }
                                GraphAction::DeleteRemoteBranchPrompt(name) => {
                                    self.prompt_modal = Some(PromptModal::DeleteRemoteBranchConfirm { name });
                                }
                                GraphAction::DeleteRemoteBranch(name) => {
                                    self.request_destructive(DestructiveAction::DeleteRemoteBranches { names: vec![name] });
                                }
                                GraphAction::DeleteTag(name) => {
                                    self.request_destructive(DestructiveAction::DeleteTags { names: vec![name] });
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
                                GraphAction::FetchRemoteTag { remote, tag } => {
                                    self.restore_remote_tag(remote, tag);
                                }
                                GraphAction::DeleteAllBranchesPrompt { commit_hash, branches } => {
                                    self.prompt_modal = Some(PromptModal::DeleteAllBranchesConfirm {
                                        commit_hash,
                                        branches,
                                        force: false,
                                    });
                                }
                                GraphAction::DeleteAllTagsPrompt { commit_hash, tags } => {
                                    self.prompt_modal = Some(PromptModal::DeleteAllTagsConfirm {
                                        commit_hash,
                                        tags,
                                    });
                                }
                                GraphAction::PushTag(name) => {
                                    self.queue_local_job(&format!("Pushing tag '{name}'"), None, move |root| {
                                        push_tag(root, &name)
                                            .map(|remote| format!("Pushed tag '{name}' to {remote}"))
                                            .map_err(|e| format!("Failed to push tag '{name}': {e}"))
                                    });
                                }
                                GraphAction::CopyBranchName(name) => {
                                    ctx.copy_text(name.clone());
                                    self.set_status(format!("Copied branch '{}' to clipboard", name));
                                }
                                GraphAction::CopyTagName(name) => {
                                    ctx.copy_text(name.clone());
                                    self.set_status(format!("Copied tag '{}' to clipboard", name));
                                }
                                GraphAction::StageAll => {
                                    self.queue_local_job("Staging all changes", None, |root| {
                                        stage_all(root)
                                            .map(|_| "Staged all changes".to_string())
                                            .map_err(|e| format!("Stage all failed: {}", e))
                                    });
                                }
                                GraphAction::UnstageAll => {
                                    self.queue_local_job("Unstaging all changes", None, |root| {
                                        unstage_all(root)
                                            .map(|_| "Unstaged all changes".to_string())
                                            .map_err(|e| format!("Unstage all failed: {}", e))
                                    });
                                }
                                GraphAction::DiscardAll => {
                                    self.request_destructive(DestructiveAction::DiscardAll);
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
                                    self.open_export_archive_prompt(&tree_ish);
                                }
                                GraphAction::ApplyPatch => {
                                    self.open_apply_patch_prompt();
                                }
                                GraphAction::CherryPick(hashes) => {
                                    if !self.ask_merge_parent(false, &hashes) {
                                        self.open_cherry_pick_editor(&hashes);
                                    }
                                }
                                GraphAction::RewordCommits(hashes) => {
                                    self.open_branch_rebase_editor(&hashes, true);
                                }
                                GraphAction::InteractiveRebase(hash) => {
                                    self.open_branch_rebase_editor(&[hash], false);
                                }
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
                                    self.prompt_modal = Some(PromptModal::CreateSquashCommit {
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
                                    self.prompt_modal = Some(PromptModal::CommitDropAction {
                                        source_hash: source,
                                        source_summary,
                                        target_hash: target,
                                        target_summary,
                                    });
                                }
                                GraphAction::Revert(hashes) => {
                                    if !self.ask_merge_parent(true, &hashes) {
                                        self.queue_local_job("Reverting", None, move |root| {
                                            revert_multiple(root, &hashes)
                                                .map(|_| format!("Reverted {} commit(s)", hashes.len()))
                                                .map_err(|e| format!("Revert failed: {e}"))
                                        });
                                    }
                                }
                                GraphAction::Merge(hash) => {
                                    self.queue_local_job("Merging", None, move |root| {
                                        merge(root, &hash)
                                            .map(|_| format!("Merged commit {}", &hash[..7.min(hash.len())]))
                                            .map_err(|e| format!("Merge failed: {e}"))
                                    });
                                }
                                GraphAction::Rebase(hash) => {
                                    self.queue_local_job("Rebasing", None, move |root| {
                                        rebase(root, &hash, None)
                                            .map(|_| format!("Rebased onto {}", &hash[..7.min(hash.len())]))
                                            .map_err(|e| format!("Rebase failed: {e}"))
                                    });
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
                                    self.set_status("Copied commit message");
                                }
                                GraphAction::CopySha(hash) => {
                                    ui.ctx().copy_text(hash.clone());
                                    self.set_status(format!("Copied {}", hash));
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
                        ui.centered_and_justified(|ui| {
                            ui.label(egui::RichText::new("Open a Git repository to start").font(font_heading()).color(text_dim()));
                        });
                    }
                });

                if let Some(hash) = self.blame_jump_commit.take() {
                    self.editor_file_path = None;
                    self.editor_file_content = None;
                    self.editor_blame_result = None;
                    self.editor_blame_active = false;
                    self.inspector_state.selected_file = None;
                    self.inspector_state.diff_content = None;
                    self.diff_blame_active = false;
                    self.diff_blame_result = None;
                    self.select_commit(hash);
                    self.active_tab = AppTab::Graph;
                }
            }
            AppTab::Changes => {
                // Working Changes seamlessly integrates into the Right Toolbar & Central Diff View
                self.active_tab = AppTab::Graph;
                self.selected_hashes.clear();
                self.selected_hashes.insert("WORKTREE".to_string());
                self.commit_detail = None;
                self.graph_state.scroll_to_hash = Some("WORKTREE".to_string());
            }
            AppTab::Compare => {
                egui::CentralPanel::default().show(ui, |ui| self.render_compare_view(ui));
            }
            AppTab::Reflog => {
                egui::CentralPanel::default().show(ui, |ui| self.render_reflog_view(ui));
            }
        }

        // Modals

        let active_operation = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.operation.clone());
        let editor_command = self.config.editor_command.clone();
        let line_ending = LineEnding::from_setting(&self.config.editor_line_ending);
        let mut run = None;
        let msg = render_prompt_modal(
            &ctx,
            &mut self.prompt_modal,
            &self.repo_root,
            &editor_command,
            line_ending,
            active_operation.as_deref(),
            &self.clone_dest_pick_tx,
            &self.patch_file_pick_tx,
            &mut run,
        );
        match run {
            Some(DialogRun::Job(QueuedJob {
                label,
                follow_up,
                job,
            })) => {
                self.queue_local_job(&label, follow_up, job);
            }
            Some(DialogRun::Destructive(action)) => self.queue_destructive(action),
            Some(DialogRun::CreateBranch { name, at }) => {
                if let Some(QueuedJob {
                    label,
                    follow_up,
                    job,
                }) = create_branch_job(&name, &at, self.config.checkout_autostash)
                {
                    self.queue_local_job(&label, follow_up, job);
                }
            }
            Some(DialogRun::RestartConflicts(paths)) => self.restart_conflicts(paths),
            Some(DialogRun::MarkResolvedWithMarkers(paths)) => {
                self.mark_conflicts_resolved(paths, true);
                self.refresh_after_git_action();
            }
            Some(DialogRun::ResolveWithAi(send)) => self.send_conflicts_to_ai(send),
            Some(DialogRun::TrustRepository { path, key }) => {
                if !ctrlgit_core::trust::is_trusted(&self.config.trusted_repositories, &key) {
                    self.config.trusted_repositories.push(key);
                    let _ = ctrlgit_core::config::save_config(&self.config);
                }
                self.open_repository_now(path);
            }
            Some(DialogRun::SaveLowConfidence(path)) => {
                if let Some(editor) = self
                    .inspector_state
                    .conflict_editor
                    .as_mut()
                    .filter(|editor| editor.path == path)
                {
                    editor.accept_all_ai();
                    self.merge_save_queued = Some(path);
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
        if ctx
            .data_mut(|d| d.remove_temp::<bool>(egui::Id::unique("ctrlgit_trigger_pr_refresh")))
            .unwrap_or(false)
        {
            self.load_pull_requests_async();
        }

        if let Some(menu) = self.branch_drop_menu.as_ref() {
            match render_drop_menu(&ctx, menu) {
                DropMenuOutcome::Open => {}
                DropMenuOutcome::Close => self.branch_drop_menu = None,
                DropMenuOutcome::Run(action) => {
                    self.branch_drop_menu = None;
                    self.run_drop_action(action);
                }
            }
        }
        paint_drag_ghost(&ctx);
        crate::graph::canvas::paint_commit_drag_ghost(&ctx);

        render_preferences_modal(&ctx, &mut self.preferences_modal, &mut self.config);

        if let Some(palette_action) = self.command_palette.render(&ctx) {
            match palette_action {
                PaletteAction::OpenFile(path) => {
                    self.open_editor_file(path);
                }
                PaletteAction::ExecuteCommand(cmd) => {
                    self.execute_palette_command(cmd);
                }
            }
        }

        if let Some((url, target_path, recurse)) = self.clone_repo_modal.render(&ctx) {
            let (cancel, progress) = self.clone_repo_modal.begin_clone();
            self.set_status(format!("Cloning {}...", url));

            let tx = self.clone_res_tx.clone();
            let target = target_path.to_string_lossy().to_string();
            let repaint = ctx.clone();

            std::thread::Builder::new()
                .name("ctrlgit-bg-clone".into())
                .spawn(move || {
                    let res = ctrlgit_core::clone_repository_with_progress(
                        &url,
                        &target,
                        recurse,
                        &cancel,
                        |line| {
                            if let Ok(mut last) = progress.lock() {
                                *last = line.to_string();
                            }
                        },
                    )
                    .map_err(|e| e.to_string());
                    let _ = tx.send((res, target));
                    repaint.request_repaint();
                })
                .ok();
        }
        if self.clone_repo_modal.request_system_picker {
            self.clone_repo_modal.request_system_picker = false;
            let current = PathBuf::from(&self.clone_repo_modal.parent_dir_input);
            spawn_safe_folder_dialog_with_title(
                self.clone_dest_pick_tx.clone(),
                Some(current),
                "Select Clone Destination Directory",
            );
        }
        if self.settings_state.request_clone_folder_picker {
            self.settings_state.request_clone_folder_picker = false;
            let current = self.default_clone_dir();
            spawn_safe_folder_dialog_with_title(
                self.clone_dest_pick_tx.clone(),
                current,
                "Select Default Clone Directory",
            );
        }
        if self.settings_state.request_export_settings_picker {
            self.settings_state.request_export_settings_picker = false;
            let start = ctrlgit_core::config::get_config_path()
                .parent()
                .map(std::path::Path::to_path_buf)
                .or_else(|| self.default_clone_dir());
            spawn_safe_save_file_dialog(
                self.export_settings_pick_tx.clone(),
                start,
                "ctrlgit-settings.json",
                "Export CtrlGit Settings",
            );
        }
        if let Some(action) = self.settings_state.request_lfs_action.take() {
            self.queue_lfs_action(action.clone(), Some(JobFollowUp::LfsSettings(action)));
        }
        if let Some(scope) = self.settings_state.request_identity_apply.take() {
            self.apply_identity(scope);
        }
        if self.settings_state.request_forget_credentials {
            self.settings_state.request_forget_credentials = false;
            match self.askpass.as_ref() {
                Some(server) => {
                    let (tx, ctx) = (self.credentials_forgotten_tx.clone(), ctx.clone());
                    server.forget_credentials(move |result| {
                        let _ = tx.send(result);
                        ctx.request_repaint();
                    });
                }
                None => self.set_status(
                    "No credentials to forget: CtrlGit could not start asking for them",
                ),
            }
        }
        if self.settings_state.request_git_executable_picker {
            self.settings_state.request_git_executable_picker = false;
            let start = std::path::Path::new(self.config.git_executable_path.trim())
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())
                .map(std::path::Path::to_path_buf)
                .or_else(|| {
                    ctrlgit_core::git::exec::find_system_git()
                        .ok()
                        .and_then(|git| git.parent().map(std::path::Path::to_path_buf))
                });
            spawn_safe_file_dialog(
                self.git_executable_pick_tx.clone(),
                start,
                "Select Git Executable",
            );
        }
        if self.settings_state.request_import_settings_picker {
            self.settings_state.request_import_settings_picker = false;
            let start = ctrlgit_core::config::get_config_path()
                .parent()
                .map(std::path::Path::to_path_buf)
                .or_else(|| self.default_clone_dir());
            spawn_safe_file_dialog(
                self.import_settings_pick_tx.clone(),
                start,
                "Import CtrlGit Settings",
            );
        }

        // Sync and persist graph column dimensions & visibility
        if self.active_tab == AppTab::Settings {
            self.graph_state.custom_graph_width = self.config.graph_width;
            self.graph_state.refs_width = self.config.refs_width;
            self.graph_state.show_refs = self.config.show_refs;
            self.graph_state.author_width = self.config.author_width;
            self.graph_state.date_width = self.config.date_width;
            self.graph_state.sha_width = self.config.sha_width;
            self.graph_state.show_author = self.config.show_author;
            self.graph_state.show_date = self.config.show_date;
            self.graph_state.show_sha = self.config.show_sha;
            self.graph_state
                .date_format
                .clone_from(&self.config.graph_date_format);
            self.graph_state
                .time_format
                .clone_from(&self.config.graph_time_format);
        } else if self.config.graph_width != self.graph_state.custom_graph_width
            || (self.config.refs_width - self.graph_state.refs_width).abs() > 0.5
            || self.config.show_refs != self.graph_state.show_refs
            || (self.config.author_width - self.graph_state.author_width).abs() > 0.5
            || (self.config.date_width - self.graph_state.date_width).abs() > 0.5
            || (self.config.sha_width - self.graph_state.sha_width).abs() > 0.5
            || self.config.show_author != self.graph_state.show_author
            || self.config.show_date != self.graph_state.show_date
            || self.config.show_sha != self.graph_state.show_sha
        {
            self.config.graph_width = self.graph_state.custom_graph_width;
            self.config.refs_width = self.graph_state.refs_width;
            self.config.show_refs = self.graph_state.show_refs;
            self.config.author_width = self.graph_state.author_width;
            self.config.date_width = self.graph_state.date_width;
            self.config.sha_width = self.graph_state.sha_width;
            self.config.show_author = self.graph_state.show_author;
            self.config.show_date = self.graph_state.show_date;
            self.config.show_sha = self.graph_state.show_sha;
            self.graph_columns_unsaved = true;
        }
        // A column drag changes the config on every frame; save once the button is up.
        if self.graph_columns_unsaved && !ui.input(|i| i.pointer.any_down()) {
            self.graph_columns_unsaved = false;
            let _ = ctrlgit_core::config::save_config(&self.config);
        }
    }

    /// Saves the configuration once more on the way out, for anything changed since the last
    /// save (a width still being dragged, say).
    fn on_exit(&mut self) {
        let _ = ctrlgit_core::config::save_config(&self.config);
        // A token typed just before closing is still to be written to the keychain.
        ctrlgit_core::secrets::flush(Duration::from_secs(2));
        // Removes the askpass socket and its folder now: a question still open is cancelled.
        self.askpass_dialog = None;
        self.askpass = None;
        // A clone left running would go on without CtrlGit: stop it, and give it a moment
        // to remove what it downloaded.
        if self.clone_repo_modal.is_cloning {
            self.clone_repo_modal
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            let _ = self.clone_res_rx.recv_timeout(Duration::from_secs(2));
        }
    }
}

/// A job's error when it was cancelled, as news: "Reword cancelled" rather than "Reword failed:
/// Git error: Cancelled before it finished".
fn cancelled_message(message: String) -> String {
    if !ctrlgit_core::git::exec::is_cancelled(&message) {
        return message;
    }
    let what = message.split(": ").next().unwrap_or_default().trim();
    let what = what.strip_suffix(" failed").unwrap_or(what);
    if what.is_empty() || what == "Git error" || ctrlgit_core::git::exec::is_cancelled(what) {
        "Cancelled".to_string()
    } else {
        format!("{what} cancelled")
    }
}

/// The folder name of the repository at `root`, for messages about a repository not shown.
fn repo_display_name(root: &str) -> String {
    std::path::Path::new(root)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| root.to_string())
}

/// The repository to reopen at startup when none is given: the last one opened, if it is still
/// a Git repository.
fn last_opened_repo(config: &CtrlGitConfig) -> Option<String> {
    config
        .last_opened_repo
        .clone()
        .filter(|repo| std::path::Path::new(repo).join(".git").exists())
}

fn new_conflict_editor(
    repo_root: &str,
    path: &str,
    auto_resolve: bool,
) -> Result<ConflictEditorState, String> {
    // The versions and the side labels take about ten reads: one look at the configuration.
    ctrlgit_core::git::inproc::config_checked_once(|| {
        conflict_editor(repo_root, path, auto_resolve)
    })
}

fn conflict_editor(
    repo_root: &str,
    path: &str,
    auto_resolve: bool,
) -> Result<ConflictEditorState, String> {
    let versions = get_conflict_versions(repo_root, path).map_err(|error| error.to_string())?;
    let mut editor = ConflictEditorState::new(path.to_string(), versions);
    if auto_resolve {
        editor.auto_resolve_trivial();
    }
    let (current_label, incoming_label) = get_merge_side_labels(repo_root);
    editor.current_label = current_label;
    editor.incoming_label = incoming_label;
    Ok(editor)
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
fn destructive_question(action: &DestructiveAction) -> (String, &'static str) {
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

/// The state with its working changes in the order their trees show them (see
/// [`ctrlgit_core::types::sort_files_naturally`]).
fn natural_order(mut state: RepoState) -> RepoState {
    let working = &mut state.working;
    for files in [
        &mut working.staged,
        &mut working.unstaged,
        &mut working.conflicts,
    ] {
        ctrlgit_core::types::sort_files_naturally(files);
    }
    state
}

/// The first few of `names`, for a question about all of them.
fn listed_names(names: &[String]) -> String {
    let shown: Vec<&str> = names.iter().map(String::as_str).take(4).collect();
    match names.len().saturating_sub(shown.len()) {
        0 => shown.join(", "),
        more => format!("{} and {} more", shown.join(", "), more),
    }
}

/// Runs `one` on each of `names`; says how many were done and why the others were not.
fn run_each(names: &[String], done: &str, one: impl Fn(&str) -> Result<(), String>) -> String {
    let failed: Vec<String> = names
        .iter()
        .filter_map(|name| one(name).err().map(|e| format!("{name}: {}", e.trim())))
        .collect();
    let ok = names.len() - failed.len();
    if failed.is_empty() {
        format!("{done} {ok}")
    } else {
        format!(
            "{done} {ok} of {}; not done: {}",
            names.len(),
            failed.join("; ")
        )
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
fn run_destructive(action: &DestructiveAction, repo_root: &str) -> String {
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

fn render_prompt_modal(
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
                                                        let _ = open::that_detached(&pr.url);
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

/// Whether a push failed because the remote branch has commits the local one doesn't (git's
/// `! [rejected] ... (fetch first)` / `(non-fast-forward)`), which a pull resolves. A
/// `[remote rejected]` (a server hook, a protected branch) is not: no pull or force fixes it.
/// Push runs with `LC_ALL=C`, so these are git's English messages.
/// `origin/feature/x` as (`origin`, `feature/x`), taking the longest remote name that matches,
/// since both remote and branch names may hold slashes.
fn split_remote_branch(remotes: &[String], name: &str) -> Option<(String, String)> {
    remotes
        .iter()
        .filter(|remote| {
            name.len() > remote.len() + 1
                && name.starts_with(remote.as_str())
                && name.as_bytes()[remote.len()] == b'/'
        })
        .max_by_key(|remote| remote.len())
        .map(|remote| (remote.clone(), name[remote.len() + 1..].to_string()))
}

/// Whether a status-bar message says that something failed: shown in red, longer, and a click
/// on it opens the Git Console with the command's whole output.
/// The diff panel's place for a diff too large to read unasked (`size` bytes); `true` when the
/// user asks to see it anyway.
fn render_too_large_diff(ui: &mut egui::Ui, size: u64) -> bool {
    let mut show = false;
    ui.vertical_centered(|ui| {
        ui.add_space(40.0);
        ui.label(
            egui::RichText::new(format!(
                "This diff is too large to show ({}).",
                ctrlgit_core::hex_diff::format_byte_size(size as usize)
            ))
            .font(font_heading())
            .color(text_primary()),
        );
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(
                "Its lines would take several times that in memory, and the window would stall \
                 while they are laid out.",
            )
            .font(font_small())
            .color(text_muted()),
        );
        ui.add_space(12.0);
        show = ui.button("Show Anyway").clicked();
    });
    show
}

/// What the status bar says once when `config.json` was not read in full: what was lost and
/// where the file as it was is kept.
fn config_problem_message(problem: &ConfigProblem) -> String {
    let what = if problem.unreadable {
        "Could not read config.json: the settings are back to their defaults.".to_string()
    } else if !problem.lost.is_empty() {
        format!(
            "Could not read some settings in config.json ({}): they are back to their defaults.",
            problem.lost.join(", ")
        )
    } else {
        "Could not read all of config.json: characters not in UTF-8 were replaced.".to_string()
    };
    match &problem.backup {
        Some(backup) => format!("{what} The file as it was is in {}.", backup.display()),
        None => what,
    }
}

fn is_failure_status(message: &str) -> bool {
    let first = message.lines().next().unwrap_or_default();
    [
        "Could not ",
        "Failed ",
        "Failed:",
        "Error ",
        "Error:",
        "Cannot ",
        "Unable ",
    ]
    .iter()
    .any(|start| first.starts_with(start))
        || first.contains(" failed:")
        || first.contains(" failed in ")
        || first.ends_with(" failed")
        || first.ends_with(" failed)")
        || first.starts_with("Push stopped")
        // Several refs at once, some refused (`run_each`).
        || first.contains("; not done: ")
        || first.contains(" not started: ")
        || first.contains(" stopped short: ")
        || first.ends_with(" is not a Git repository")
        || first.starts_with("Not opened: ")
        || (first.starts_with("Created the worktree at ") && first.contains(", but "))
}

/// The push Git LFS stopped because someone else locked files it changes, said with the files
/// and who holds them (the pre-push hook lists them as `* path - owner (refs: main)`).
fn lfs_locked_push_message(error: &str) -> Option<String> {
    if !error.contains("Cannot update locked files") {
        return None;
    }
    let locked: Vec<&str> = error
        .lines()
        .filter_map(|line| line.trim().strip_prefix("* "))
        .map(|entry| entry.split(" (refs:").next().unwrap_or(entry).trim())
        .collect();
    let files = if locked.is_empty() {
        "files someone else locked".to_string()
    } else {
        locked.join(", ")
    };
    Some(format!(
        "Push stopped by Git LFS locks: {files}. Ask for them to be unlocked, or force-unlock them in Git LFS: View Locked Files"
    ))
}

fn is_push_rejection(error: &str) -> bool {
    [
        "[rejected]",
        "(fetch first)",
        "(non-fast-forward)",
        "non-fast-forward",
        "Updates were rejected because",
    ]
    .iter()
    .any(|needle| error.contains(needle))
        && !error.contains("[remote rejected]")
}

#[cfg(test)]
mod action_tests {
    use super::is_push_rejection;

    #[test]
    fn failures_are_told_apart_from_other_status_news() {
        for failure in [
            "Push failed: Git error: rejected",
            "Could not read Git LFS locks: no server",
            "Failed to open editor: not found",
            "Background fetch failed: offline",
            "Push stopped by Git LFS locks: a.psd - Alice. Ask for them to be unlocked",
            // Messages that did not start the usual way (docs/CODE_REVIEW_2026-11.md, 5.8).
            "Push of 'main' to origin/main failed: ! [rejected] main -> main (fetch first)",
            "Deleted branches: 1 of 2; not done: topic: not fully merged",
            "AI generation not started: no API key",
            "Created the worktree at '/w/x', but its submodules could not be cloned",
            "Repository refreshed (repository refresh failed)",
            "The file's history stopped short: bad object",
            "/home/me/notes is not a Git repository",
            "Not opened: 'file:///etc' is not a web address",
        ] {
            assert!(super::is_failure_status(failure), "{failure}");
        }
        for news in [
            "Push completed",
            "Reading Git LFS locks…",
            "Unlocked 'a.psd' (forced)",
            "Copied branch name: failed-build",
            "Deleted branches: 2",
            "Created the worktree at '/w/x'",
        ] {
            assert!(!super::is_failure_status(news), "{news}");
        }
    }

    #[test]
    fn a_config_file_not_read_in_full_is_said_as_a_failure_with_its_backup() {
        let problem = |unreadable, lost: &[&str], not_utf8| ctrlgit_core::config::ConfigProblem {
            unreadable,
            lost: lost.iter().map(|s| s.to_string()).collect(),
            not_utf8,
            backup: Some(std::path::PathBuf::from("config.json.bak")),
        };
        for (problem, says) in [
            (problem(true, &[], false), "back to their defaults"),
            (
                problem(false, &["ctrlgit.diff.style"], false),
                "(ctrlgit.diff.style)",
            ),
            (problem(false, &[], true), "not in UTF-8"),
        ] {
            let message = super::config_problem_message(&problem);
            assert!(message.contains(says), "{message}");
            assert!(message.ends_with("is in config.json.bak."), "{message}");
            assert!(super::is_failure_status(&message), "stays 15 s: {message}");
        }
    }

    #[test]
    fn a_push_stopped_by_lfs_locks_names_the_files_and_their_owners() {
        let error = "Unable to push locked files:\n* art/hero.psd - Alice (refs: main)\n* a b.bin - Bob (refs: main)\nCannot update locked files.\nerror: failed to push some refs to 'origin'";
        assert_eq!(
            super::lfs_locked_push_message(error).as_deref(),
            Some(
                "Push stopped by Git LFS locks: art/hero.psd - Alice, a b.bin - Bob. Ask for them to be unlocked, or force-unlock them in Git LFS: View Locked Files"
            )
        );
        assert_eq!(
            super::lfs_locked_push_message("error: failed to push some refs"),
            None
        );
    }

    #[test]
    fn only_non_fast_forward_rejections_offer_pull_or_force() {
        assert!(is_push_rejection(
            "Updates were rejected because the remote contains work"
        ));
        assert!(is_push_rejection("non-fast-forward"));
        assert!(is_push_rejection(
            " ! [rejected]        main -> main (fetch first)"
        ));
        assert!(!is_push_rejection(
            "Could not resolve host: example.invalid"
        ));
        assert!(!is_push_rejection(
            " ! [remote rejected] main -> main (protected branch hook declined)"
        ));
        assert!(!is_push_rejection(
            " ! [remote rejected] main -> main (pre-receive hook declined)"
        ));
    }
}

/// The label of the primary tab of the file open in the editor: its name and a close mark.
fn editor_tab_label(path: &str) -> String {
    let base_name = path.rsplit('/').next().unwrap_or(path);
    format!("{base_name} ✕")
}

fn render_compare_tab(ui: &mut egui::Ui, active: bool) -> bool {
    paint_tab_item(
        ui,
        TabStyle::Folder,
        active,
        Codicon::GitCompare,
        "Compare",
        None,
        purple(),
        purple_bg(),
    )
}

/// A primary tab of the title bar (Graph, Changes, ...).
fn render_primary_tab(
    ui: &mut egui::Ui,
    active: bool,
    icon: Codicon,
    label: &str,
    badge: Option<usize>,
) -> bool {
    paint_tab_item(
        ui,
        TabStyle::Folder,
        active,
        icon,
        label,
        badge,
        accent(),
        bg_selected(),
    )
}

/// Lays out one top-bar zone inside a fixed rect. Overflowing content is clipped instead of
/// pushing the following zones sideways, which `allocate_ui_with_layout` would do.
pub(crate) fn top_bar_zone<R>(
    ui: &mut egui::Ui,
    rect: Rect,
    layout: egui::Layout,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    add_contents(&mut child)
}

/// Width of one primary tab: icon, label and optional badge.
fn tab_item_width(ui: &egui::Ui, label: &str, has_badge: bool) -> f32 {
    let padding_x = 8.0;
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_body(), egui::Color32::WHITE)
        .size()
        .x;
    let badge_w = if has_badge { 24.0 } else { 0.0 };
    14.0 + 6.0 + text_w + badge_w + padding_x * 2.0
}

pub(crate) fn render_tab_item(
    ui: &mut egui::Ui,
    active: bool,
    icon: Codicon,
    label: &str,
    badge: Option<usize>,
) -> bool {
    render_tab_item_styled(ui, active, icon, label, badge, accent(), bg_selected())
}

pub(crate) fn render_tab_item_styled(
    ui: &mut egui::Ui,
    active: bool,
    icon: Codicon,
    label: &str,
    badge: Option<usize>,
    tint: egui::Color32,
    active_bg: egui::Color32,
) -> bool {
    paint_tab_item(
        ui,
        TabStyle::Pill,
        active,
        icon,
        label,
        badge,
        tint,
        active_bg,
    )
}

#[derive(Clone, Copy, PartialEq)]
enum TabStyle {
    /// A rounded highlight, for tabs inside a view.
    Pill,
    /// As tall as the title bar: the active tab takes the chrome's color and opens into the
    /// toolbar below it, with a line of its tint along the top.
    Folder,
}

#[allow(clippy::too_many_arguments)]
fn paint_tab_item(
    ui: &mut egui::Ui,
    style: TabStyle,
    active: bool,
    icon: Codicon,
    label: &str,
    badge: Option<usize>,
    tint: egui::Color32,
    active_bg: egui::Color32,
) -> bool {
    let padding = vec2(8.0, 4.0);
    let icon_size = 14.0;
    let font = font_body();
    let has_badge = badge.map(|c| c > 0).unwrap_or(false);
    let total_w = tab_item_width(ui, label, has_badge);
    let total_h = match style {
        TabStyle::Pill => 24.0,
        TabStyle::Folder => ui.available_height().max(24.0),
    };

    let (rect, resp) = ui.allocate_exact_size(vec2(total_w, total_h), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fg = if active {
            text_bright()
        } else if resp.hovered() {
            text_primary()
        } else {
            text_muted()
        };
        match style {
            TabStyle::Pill => {
                let bg = if active { active_bg } else { bg_hover() };
                if active || resp.hovered() {
                    ui.painter().rect_filled(rect, CornerRadius::same(3), bg);
                }
            }
            TabStyle::Folder => {
                let top = CornerRadius {
                    nw: 5,
                    ne: 5,
                    sw: 0,
                    se: 0,
                };
                if active {
                    ui.painter().rect_filled(rect, top, chrome());
                    let line = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 2.0));
                    ui.painter().rect_filled(line, top, tint);
                } else if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, top, mix(bg_secondary(), chrome(), 0.6));
                }
            }
        }

        let icon_rect = Rect::from_min_size(
            pos2(rect.left() + padding.x, rect.center().y - icon_size * 0.5),
            vec2(icon_size, icon_size),
        );
        paint_codicon(
            ui.painter(),
            icon_rect,
            icon,
            if active { tint } else { fg },
        );

        let text_pos = pos2(icon_rect.right() + 6.0, rect.center().y);
        ui.painter()
            .text(text_pos, Align2::LEFT_CENTER, label, font, fg);

        if let Some(count) = badge
            && count > 0
        {
            let count_str = count.to_string();
            let b_rect = Rect::from_min_size(
                pos2(rect.right() - padding.x - 20.0, rect.center().y - 8.0),
                vec2(20.0, 16.0),
            );
            ui.painter()
                .rect_filled(b_rect, CornerRadius::same(8), accent());
            ui.painter().text(
                b_rect.center(),
                Align2::CENTER_CENTER,
                &count_str,
                font_small(),
                on_accent(),
            );
        }
    }
    resp.clicked()
}

fn ref_match_rank(name: &str, query: &str) -> Option<(u8, usize)> {
    if query.is_empty() {
        return Some((3, 0));
    }
    let lower = name.to_lowercase();
    if lower == query {
        Some((0, 0))
    } else if lower.starts_with(query) {
        Some((1, lower.len()))
    } else {
        lower.find(query).map(|pos| (2, pos))
    }
}

fn commit_match_rank(c: &Row, query: &str) -> Option<(u8, usize)> {
    if query.is_empty() {
        return Some((3, 0));
    }
    let hash_lower = c.hash.to_lowercase();
    if hash_lower.starts_with(query) {
        return Some((0, 0));
    }
    let subj_lower = c.subject.to_lowercase();
    if subj_lower.starts_with(query) {
        return Some((1, 0));
    }
    if let Some(pos) = subj_lower.find(query) {
        return Some((2, pos));
    }
    let auth_lower = c.author.to_lowercase();
    if auth_lower.starts_with(query) {
        return Some((2, 10));
    }
    if let Some(pos) = auth_lower.find(query) {
        return Some((3, pos));
    }
    None
}

/// One choice of the Compare tab's revision picker.
struct RefChoice {
    group: &'static str,
    icon: Codicon,
    color: egui::Color32,
    label: String,
    /// What picking it puts in the field.
    value: String,
}

/// The picker's choices matching `query`, best first within each group: what was typed, tags,
/// local and remote branches, stashes and commits.
fn ref_choices(query: &str, typed: &str, repo: Option<&RepoState>) -> Vec<RefChoice> {
    let mut choices = Vec::new();
    let working_tree = ctrlgit_core::ops::WORKING_TREE;
    if typed != working_tree && (query.is_empty() || working_tree.to_lowercase().contains(query)) {
        choices.push(RefChoice {
            group: "Working Tree",
            icon: Codicon::Edit,
            color: warning(),
            label: "Working Tree (the files on disk, uncommitted changes included)".to_string(),
            value: working_tree.to_string(),
        });
    }
    if !query.is_empty() {
        choices.push(RefChoice {
            group: "",
            icon: Codicon::Check,
            color: success(),
            label: format!("Use: \"{}\"", typed),
            value: typed.to_string(),
        });
    }
    let Some(repo) = repo else { return choices };
    let mut push_refs =
        |group: &'static str, icon: Codicon, color: egui::Color32, names: Vec<&str>| {
            let mut ranked: Vec<(&str, (u8, usize))> = names
                .into_iter()
                .filter_map(|name| ref_match_rank(name, query).map(|rank| (name, rank)))
                .collect();
            ranked.sort_by(|(a, ra), (b, rb)| ra.cmp(rb).then_with(|| a.cmp(b)));
            choices.extend(ranked.into_iter().map(|(name, _)| RefChoice {
                group,
                icon,
                color,
                label: name.to_string(),
                value: name.to_string(),
            }));
        };
    push_refs(
        "Tags",
        Codicon::Tag,
        warning(),
        repo.tags.iter().map(|t| t.name.as_str()).collect(),
    );
    push_refs(
        "Local Branches",
        Codicon::GitBranch,
        accent(),
        repo.branches.iter().map(|b| b.name.as_str()).collect(),
    );
    push_refs(
        "Remote Branches",
        Codicon::Cloud,
        info(),
        repo.remote_branches
            .iter()
            .map(|b| b.name.as_str())
            .collect(),
    );
    let stashes = repo.stashes.iter().filter(|st| {
        query.is_empty()
            || st.r#ref.to_lowercase().contains(query)
            || st.message.to_lowercase().contains(query)
    });
    choices.extend(stashes.map(|st| RefChoice {
        group: "Stashes",
        icon: Codicon::Stash,
        color: accent(),
        label: format!("{}  {}", st.r#ref, st.message),
        value: st.r#ref.clone(),
    }));
    let mut commits: Vec<(&Row, (u8, usize))> = if query.is_empty() {
        repo.rows
            .iter()
            .filter(|r| !is_virtual_row(r))
            .take(25)
            .map(|r| (r, (3, 0)))
            .collect()
    } else {
        repo.rows
            .iter()
            .filter(|r| !is_virtual_row(r))
            .filter_map(|c| commit_match_rank(c, query).map(|rank| (c, rank)))
            .take(60)
            .collect()
    };
    commits.sort_by_key(|(_, ra)| *ra);
    choices.extend(commits.into_iter().map(|(c, _)| {
        let short = &c.hash[..7.min(c.hash.len())];
        RefChoice {
            group: "Commits",
            icon: Codicon::GitCommit,
            color: text_muted(),
            label: format!("{} {}", short, c.subject),
            value: short.to_string(),
        }
    }));
    choices
}

/// Rows of the graph that are not commits (the working tree's changes).
fn is_virtual_row(row: &Row) -> bool {
    row.hash == "WORKTREE" || row.hash.len() < 7
}

/// A revision field of the Compare tab with its list of references, filtered as it is typed:
/// Up/Down move through the list, Enter picks (what was typed, unless a row was moved to),
/// Esc closes it. Returns whether a revision was committed to.
fn render_ref_picker(
    ui: &mut egui::Ui,
    id_source: &str,
    selected: &mut String,
    is_open: &mut bool,
    repo: Option<&RepoState>,
) -> bool {
    let mut changed = false;
    let field_w = 230.0;

    let current_icon = if selected == ctrlgit_core::ops::WORKING_TREE {
        Codicon::Edit
    } else if repo.is_some_and(|r| r.tags.iter().any(|t| &t.name == selected)) {
        Codicon::Tag
    } else if repo.is_some_and(|r| r.remote_branches.iter().any(|b| &b.name == selected)) {
        Codicon::Cloud
    } else if selected.starts_with("stash@{") {
        Codicon::Stash
    } else if selected.chars().all(|c| c.is_ascii_hexdigit()) && selected.len() >= 4 {
        Codicon::GitCommit
    } else {
        Codicon::GitBranch
    };

    let start_pos = ui.cursor().min;
    let edit_id = ui.make_persistent_id(id_source);
    // The row moved to with the keyboard, if any.
    let highlight_id = edit_id.with("highlight");
    let mut highlight: Option<usize> = ui.data(|d| d.get_temp(highlight_id)).flatten();
    let s_query = selected.trim().to_lowercase();
    let choices = if *is_open {
        ref_choices(&s_query, selected.trim(), repo)
    } else {
        Vec::new()
    };
    let mut moved = false;

    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        paint_codicon(ui.painter(), icon_rect, current_icon, accent());

        let has_focus = ui.memory(|m| m.has_focus(edit_id));
        if has_focus && *is_open && !choices.is_empty() {
            let (down, up) = ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                )
            });
            if down {
                // The first move goes to the first reference, past "Use: <typed>".
                let first = usize::from(choices.len() > 1 && choices[0].group.is_empty());
                highlight = Some(highlight.map_or(first, |h| (h + 1).min(choices.len() - 1)));
                moved = true;
            } else if up {
                highlight = highlight.and_then(|h| h.checked_sub(1));
                moved = true;
            }
        }

        let text_resp = ui.add(
            egui::TextEdit::singleline(selected)
                .id(edit_id)
                .desired_width(field_w - 40.0)
                .hint_text("Branch, tag, stash or SHA..."),
        );

        // Typing only filters the list: the comparison runs on Enter, a pick or leaving the field.
        if text_resp.changed() {
            *is_open = true;
            highlight = None;
        }

        if text_resp.gained_focus() {
            *is_open = true;
            highlight = None;
        }

        if text_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Some(choice) = highlight.and_then(|h| choices.get(h)) {
                *selected = choice.value.clone();
            }
            *is_open = false;
            changed = true;
        }

        let (toggle_rect, toggle_resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
        if toggle_resp.hovered() {
            ui.painter()
                .rect_filled(toggle_rect, CornerRadius::same(2), bg_hover());
        }
        paint_codicon(
            ui.painter(),
            toggle_rect,
            if *is_open {
                Codicon::ChevronUp
            } else {
                Codicon::ChevronDown
            },
            text_muted(),
        );
        if toggle_resp
            .on_hover_text("Branches, Tags, Stashes and Commits")
            .clicked()
        {
            *is_open = !*is_open;
            if *is_open {
                ui.memory_mut(|m| m.request_focus(edit_id));
            }
        }
    });

    if *is_open {
        let popup_pos = start_pos + vec2(0.0, 26.0);
        let popup_width = 380.0;
        let popup_id = ui.make_persistent_id(format!("{}_popup", id_source));
        let row_h = ui_px(20.0);
        let header_h = ui_px(18.0);
        let mut groups = 0;
        let mut last_group = None;
        for choice in &choices {
            if !choice.group.is_empty() && last_group != Some(choice.group) {
                groups += 1;
            }
            last_group = Some(choice.group);
        }
        // An area keeps the size it had: tell it the size of what it shows now.
        let content_h = (choices.len() as f32 * row_h + groups as f32 * header_h).max(row_h);
        let list_h = content_h.min(340.0);

        let area_resp = egui::Area::new(popup_id)
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style())
                    .fill(chrome())
                    .stroke(Stroke::new(1.0, border()))
                    .corner_radius(CornerRadius::same(4))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 12,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(180),
                    })
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(popup_width);
                        ui.set_min_height(list_h);

                        egui::ScrollArea::vertical()
                            .max_height(340.0)
                            .min_scrolled_height(list_h)
                            .id_salt(format!("{}_scroll", id_source))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                let mut last_group = None;
                                for (idx, choice) in choices.iter().enumerate() {
                                    if !choice.group.is_empty() && last_group != Some(choice.group)
                                    {
                                        let count = choices
                                            .iter()
                                            .filter(|c| c.group == choice.group)
                                            .count();
                                        let (rect, _) = ui.allocate_exact_size(
                                            vec2(ui.available_width(), header_h),
                                            Sense::hover(),
                                        );
                                        ui.painter().text(
                                            pos2(rect.left() + 2.0, rect.center().y + 1.0),
                                            Align2::LEFT_CENTER,
                                            format!("{} ({})", choice.group, count),
                                            font_small(),
                                            text_dim(),
                                        );
                                    }
                                    last_group = Some(choice.group);
                                    // "Use: <typed>" is always what was typed: not marked as picked.
                                    let is_curr = !choice.group.is_empty()
                                        && selected.as_str() == choice.value.as_str();
                                    let is_highlighted = highlight == Some(idx);
                                    let (row_r, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), row_h),
                                        Sense::click(),
                                    );
                                    if is_highlighted {
                                        ui.painter().rect_filled(
                                            row_r,
                                            CornerRadius::same(2),
                                            bg_selected(),
                                        );
                                        ui.painter().rect_stroke(
                                            row_r,
                                            CornerRadius::same(2),
                                            Stroke::new(1.0, accent()),
                                            egui::StrokeKind::Inside,
                                        );
                                        if moved {
                                            resp.scroll_to_me(None);
                                        }
                                    } else if is_curr {
                                        ui.painter().rect_filled(
                                            row_r,
                                            CornerRadius::same(2),
                                            bg_selected(),
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            row_r,
                                            CornerRadius::same(2),
                                            bg_hover(),
                                        );
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    let ic_r = Rect::from_min_size(
                                        pos2(row_r.left() + 4.0, row_r.center().y - 6.0),
                                        vec2(12.0, 12.0),
                                    );
                                    paint_codicon(ui.painter(), ic_r, choice.icon, choice.color);
                                    let text_left = ic_r.right() + 6.0;
                                    let clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                        pos2(text_left, row_r.top()),
                                        row_r.max,
                                    ));
                                    let font =
                                        if choice.group == "Commits" || choice.group == "Stashes" {
                                            font_small()
                                        } else {
                                            font_body()
                                        };
                                    let color = if choice.group.is_empty() {
                                        accent()
                                    } else if is_curr || is_highlighted {
                                        text_bright()
                                    } else {
                                        text_primary()
                                    };
                                    clip.text(
                                        pos2(text_left, row_r.center().y),
                                        Align2::LEFT_CENTER,
                                        &choice.label,
                                        font,
                                        color,
                                    );
                                    if resp.clicked() {
                                        *selected = choice.value.clone();
                                        *is_open = false;
                                        changed = true;
                                    }
                                }
                                if choices.is_empty() {
                                    ui.label(
                                        egui::RichText::new("No matching references")
                                            .font(font_small())
                                            .color(text_muted()),
                                    );
                                }
                            });
                    });
            });

        // Close on click outside or Escape
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            *is_open = false;
        } else if ui.input(|i| i.pointer.any_pressed())
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
            && !area_resp.response.rect.contains(pos)
            && (pos.x < start_pos.x
                || pos.x > start_pos.x + field_w
                || pos.y < start_pos.y
                || pos.y > start_pos.y + 26.0)
        {
            *is_open = false;
        }
    }
    if changed || !*is_open {
        highlight = None;
    }
    ui.data_mut(|d| d.insert_temp(highlight_id, highlight));

    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use ctrlgit_core::repo::assemble_repo_state;
    use std::fs;
    use std::process::Command;

    #[test]
    fn test_toolbar_search_frame_render() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let mut search_query = String::from("test commit");
            let mut graph_search_focus = true;

            let search_frame = egui::Frame::new()
                .fill(bg_primary())
                .stroke(Stroke::new(1.0, accent()))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin::symmetric(6, 3));

            search_frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (ic_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                    paint_codicon(ui.painter(), ic_rect, Codicon::Search, accent());

                    let text_edit = egui::TextEdit::singleline(&mut search_query)
                        .hint_text("Search message, author, branch, SHA...")
                        .desired_width(210.0);
                    let resp = ui.add(text_edit);
                    if graph_search_focus {
                        resp.request_focus();
                        graph_search_focus = false;
                    }

                    if !search_query.trim().is_empty() {
                        let count = 5;
                        let badge_txt = format!("{}", count);
                        ui.label(
                            egui::RichText::new(badge_txt)
                                .font(font_small())
                                .color(text_dim()),
                        );
                    }

                    codicon_icon_button(ui, Codicon::Close, 11.0, "Close search (Esc)");
                });
            });
        });
        output.textures_delta.clear();
    }

    #[test]
    fn primary_tabs_keep_their_place_whatever_is_selected() {
        let repo_path = std::env::temp_dir().join(format!(
            "ctrlgit_tabs_stable_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock is after Unix epoch")
                .as_nanos()
        ));
        fs::create_dir_all(&repo_path).expect("create repository");
        git_exec(&repo_path, &["init", "-q", "-b", "main"]).expect("init");
        git_exec(&repo_path, &["config", "user.name", "CtrlGit UI Test"]).expect("name");
        git_exec(
            &repo_path,
            &["config", "user.email", "ui-test@example.invalid"],
        )
        .expect("email");
        fs::write(repo_path.join("file.txt"), "base\n").expect("write");
        git_exec(&repo_path, &["add", "file.txt"]).expect("add");
        git_exec(&repo_path, &["commit", "-qm", "base"]).expect("commit");
        fs::write(repo_path.join("file.txt"), "changed\n").expect("modify");

        let ctx = egui::Context::default();
        let mut app = CtrlGitApp::from_context(
            &ctx,
            Some(repo_path.clone()),
            CtrlGitConfig {
                show_sidebar: true,
                show_inspector: true,
                ..Default::default()
            },
        );
        app.repo_state = Some(
            assemble_repo_state(&app.repo_root, 20, None, None, &app.config)
                .expect("repository state"),
        );
        assert!(
            app.repo_state.as_ref().is_some_and(|r| r.changes > 0),
            "the Changes tab must show"
        );

        let width = 1440.0;
        let positions = |app: &mut CtrlGitApp, case: &str| -> Vec<f32> {
            let mut frame = eframe::Frame::_new_kittest();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 900.0))),
                    ..Default::default()
                },
                |ui| eframe::App::ui(app, ui, &mut frame),
            );
            output.textures_delta.clear();
            ["Graph", "Compare", "Reflog", "Changes"]
                .iter()
                .map(|label| {
                    output
                        .shapes
                        .iter()
                        .find_map(|clipped| match &clipped.shape {
                            egui::Shape::Text(text)
                                if text.galley.job.text == *label && text.pos.y < 40.0 =>
                            {
                                Some(text.pos.x)
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("{label} tab missing from the top bar ({case})"))
                })
                .collect()
        };

        // Two frames per case: the first may settle the panels.
        let check = |app: &mut CtrlGitApp, case: &str, expected: &Option<Vec<f32>>| -> Vec<f32> {
            positions(app, case);
            let now = positions(app, case);
            if let Some(expected) = expected {
                for (a, b) in now.iter().zip(expected) {
                    assert!(
                        (a - b).abs() < 0.5,
                        "tabs moved for {case}: {now:?} vs {expected:?}"
                    );
                }
            }
            now
        };

        app.active_tab = AppTab::Graph;
        let base = Some(check(&mut app, "Graph", &None));
        app.editor_file_path = Some("file.txt".into());
        app.editor_file_content = Some("changed\n".into());
        check(&mut app, "a file open in the editor", &base);
        app.editor_file_path = None;
        app.editor_file_content = None;
        app.active_tab = AppTab::Reflog;
        check(&mut app, "Reflog", &base);
        app.active_tab = AppTab::Compare;
        check(&mut app, "Compare", &base);
        app.active_tab = AppTab::Settings;
        check(&mut app, "Settings", &base);
        app.active_tab = AppTab::Graph;
        app.config.show_sidebar = false;
        check(&mut app, "the sidebar hidden", &base);
        app.config.show_inspector = false;
        check(&mut app, "the inspector hidden", &base);

        let graph_x = base.as_ref().expect("base positions")[0];
        assert!(
            graph_x > width * 0.3 && graph_x < width * 0.5,
            "tabs must sit around the window centre: {graph_x}"
        );

        drop(app);
        let _ = fs::remove_dir_all(&repo_path);
    }

    #[test]
    fn app_renders_all_tabs_responsive_layouts_and_open_modals_headlessly() {
        let repo_path = std::env::temp_dir().join(format!(
            "ctrlgit_app_ui_render_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock is after Unix epoch")
                .as_nanos()
        ));
        fs::create_dir_all(&repo_path).expect("create UI render repository");
        git_exec(&repo_path, &["init", "-q", "-b", "main"]).expect("initialize test repository");
        git_exec(&repo_path, &["config", "user.name", "CtrlGit UI Test"])
            .expect("configure test repository author");
        git_exec(
            &repo_path,
            &["config", "user.email", "ui-test@example.invalid"],
        )
        .expect("configure test repository email");
        fs::write(repo_path.join("file.txt"), "base contents\n").expect("write base file");
        git_exec(&repo_path, &["add", "file.txt"]).expect("stage base file");
        git_exec(&repo_path, &["commit", "-qm", "base commit"]).expect("commit base file");
        fs::write(repo_path.join("file.txt"), "changed contents\n").expect("write modified file");
        fs::write(repo_path.join("staged.txt"), "staged contents\n").expect("write staged file");
        fs::write(repo_path.join("untracked.txt"), "untracked contents\n")
            .expect("write untracked file");
        git_exec(&repo_path, &["add", "staged.txt"]).expect("stage additional file");
        git_exec(&repo_path, &["commit", "-qm", "second commit"]).expect("commit staged file");

        let ctx = egui::Context::default();
        let mut app = CtrlGitApp::from_context(
            &ctx,
            Some(repo_path.clone()),
            CtrlGitConfig {
                show_sidebar: true,
                show_inspector: true,
                ..Default::default()
            },
        );
        app.repo_state = Some(
            assemble_repo_state(&app.repo_root, 20, None, None, &app.config)
                .expect("assemble test repository state"),
        );
        let latest_hash = app
            .repo_state
            .as_ref()
            .and_then(|repo| repo.rows.first())
            .expect("test repository has a commit")
            .hash
            .clone();
        app.select_commit_internal(latest_hash, false);
        app.graph_search_open = true;
        app.console_state.is_open = true;
        app.editor_file_path = Some("file.txt".into());
        app.editor_file_content = Some("changed contents\n".into());
        app.clone_repo_modal.is_open = true;
        app.preferences_modal.is_open = true;
        app.prompt_modal = Some(PromptModal::ForcePushConfirm {
            branch: "feature".into(),
            reason: "Remote contains additional commits".into(),
        });

        for (tab, width) in [
            (AppTab::Graph, 520.0),
            (AppTab::Graph, 1440.0),
            (AppTab::Changes, 800.0),
            (AppTab::Compare, 1440.0),
            (AppTab::Reflog, 1440.0),
            (AppTab::Settings, 800.0),
        ] {
            app.active_tab = tab;
            let mut frame = eframe::Frame::_new_kittest();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 900.0))),
                    ..Default::default()
                },
                |ui| eframe::App::ui(&mut app, ui, &mut frame),
            );
            output.textures_delta.clear();
            assert!(
                !output.shapes.is_empty(),
                "expected visible UI output for {tab:?} at width {width}"
            );
            if tab == AppTab::Graph && width == 520.0 {
                assert!(
                    output.shapes.iter().any(|clipped| {
                        matches!(
                            &clipped.shape,
                            egui::Shape::Text(text)
                                if text.galley.job.text == "Compare"
                                    && clipped.clip_rect.intersects(Rect::from_min_size(
                                        text.pos,
                                        text.galley.rect.size()
                                    ))
                        )
                    }),
                    "Compare navigation must remain visible in a narrow window; rendered text: {:?}",
                    output
                        .shapes
                        .iter()
                        .filter_map(|clipped| match &clipped.shape {
                            egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                );
            }
            if tab == AppTab::Graph && width == 1440.0 {
                let top_bar_x = |label: &str| -> Vec<f32> {
                    output
                        .shapes
                        .iter()
                        .filter_map(|clipped| match &clipped.shape {
                            egui::Shape::Text(text)
                                if text.galley.job.text == label && text.pos.y < 40.0 =>
                            {
                                Some(text.pos.x)
                            }
                            _ => None,
                        })
                        .collect()
                };
                let graph_x = top_bar_x("Graph");
                let file_x = top_bar_x("File");
                assert!(
                    !graph_x.is_empty() && !file_x.is_empty(),
                    "File menu and Graph tab must render in the top bar"
                );
                assert!(
                    file_x.iter().any(|&f| graph_x.iter().all(|&g| f < g)),
                    "File menu must sit left of the primary tabs; File x: {file_x:?}, Graph x: {graph_x:?}"
                );
                assert!(
                    !top_bar_x("Compare").is_empty() && !top_bar_x("Changes").is_empty(),
                    "Compare and Changes tabs must stay visible next to Graph in a wide window"
                );
                let graph_left = graph_x.iter().cloned().fold(f32::MAX, f32::min);
                let changes_right = output
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        egui::Shape::Text(text)
                            if text.galley.job.text == "Changes" && text.pos.y < 40.0 =>
                        {
                            Some(text.pos.x + text.galley.rect.width())
                        }
                        _ => None,
                    })
                    .fold(f32::MIN, f32::max);
                // Graph … Changes is the stable strip; the file tab comes after it.
                let tabs_center = (graph_left + changes_right) / 2.0;
                assert!(
                    (tabs_center - width / 2.0).abs() < 24.0,
                    "Primary tabs must be centred on the window: tabs {tabs_center}, window {}",
                    width / 2.0
                );
            }
            if tab == AppTab::Compare {
                assert_eq!(app.active_tab, AppTab::Compare);
                assert!(
                    output.shapes.iter().any(|clipped| {
                        matches!(
                            &clipped.shape,
                            egui::Shape::Text(text)
                                if text.galley.job.text.contains("Compare")
                        )
                    }),
                    "Compare controls must render when the Compare tab is selected"
                );
            }
        }
        drop(app);
        fs::remove_dir_all(&repo_path).expect("remove UI render repository");
    }

    /// The diff panel asks up to three times a frame whether the diff is binary, and each
    /// answer read the whole text: 10 ms of a frame on a 100 000-line diff. It is read once per
    /// text now, and the text is let go when the diff closes.
    #[test]
    fn a_diff_is_checked_for_binary_content_once_per_text() {
        let ctx = egui::Context::default();
        let mut app = CtrlGitApp::from_context(&ctx, None, CtrlGitConfig::default());
        let mut text = String::from(
            "diff --git a/big.txt b/big.txt\n--- a/big.txt\n+++ b/big.txt\n@@ -1,100000 +1,100000 @@\n",
        );
        for i in 0..100_000 {
            text.push_str(&format!("-old line {i}\n+new line {i}\n"));
        }
        let diff: std::sync::Arc<str> = text.into();
        assert!(!app.is_hex_diff_active(&diff, "big.txt"));
        let started = std::time::Instant::now();
        for _ in 0..1_000 {
            assert!(!app.is_hex_diff_active(&diff, "big.txt"));
        }
        // Reading 3.6 MB a thousand times takes seconds, even in release.
        assert!(
            started.elapsed() < std::time::Duration::from_millis(300),
            "the same text is not read again: {:?}",
            started.elapsed()
        );

        let binary: std::sync::Arc<str> =
            "diff --git a/x.txt b/x.txt\nBinary files a/x.txt and b/x.txt differ\n".into();
        assert!(
            app.is_hex_diff_active(&binary, "x.txt"),
            "another text is read"
        );
        assert!(!app.is_hex_diff_active(&diff, "big.txt"));
        app.hex_diff_override = Some(true);
        assert!(
            app.is_hex_diff_active(&diff, "big.txt"),
            "the Hex toggle still wins"
        );
        app.hex_diff_override = None;

        // The diff closes: its text is not kept allocated by the check.
        app.inspector_state.diff_content = Some(diff.clone());
        let mut frame = eframe::Frame::_new_kittest();
        for open in [true, false] {
            if !open {
                app.inspector_state.diff_content = None;
            }
            let mut output = ctx.run_ui(Default::default(), |ui| {
                eframe::App::logic(&mut app, ui.ctx(), &mut frame);
            });
            output.textures_delta.clear();
        }
        assert!(app.binary_diff_seen.borrow().is_none());
        assert_eq!(std::sync::Arc::weak_count(&diff), 0);
    }

    #[test]
    fn app_logic_ignores_stale_refreshes_and_handles_async_action_results() {
        let ctx = egui::Context::default();
        let mut app = CtrlGitApp::from_context(&ctx, None, CtrlGitConfig::default());
        app.repo_root.clear();
        app.refresh_epoch = 7;
        app.is_refreshing = true;
        app.refresh_tx
            .send((
                6,
                String::new(),
                Some((
                    RefreshOutcome::Full(Box::default()),
                    RefreshCursor::default(),
                )),
                true,
            ))
            .expect("send stale refresh result");
        app.refresh_tx
            .send((
                7,
                String::new(),
                Some((
                    RefreshOutcome::Full(Box::default()),
                    RefreshCursor::default(),
                )),
                true,
            ))
            .expect("send current refresh result");
        app.git_action_tx
            .send((
                app.repo_root.clone(),
                "Push".into(),
                Err("non-fast-forward update rejected".into()),
            ))
            .expect("send rejected push result");
        app.clone_dest_pick_tx
            .send(std::env::temp_dir())
            .expect("send clone destination");
        app.clone_res_tx
            .send((Err("remote unavailable".into()), String::new()))
            .expect("send failed clone result");

        let mut frame = eframe::Frame::_new_kittest();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            eframe::App::logic(&mut app, ui.ctx(), &mut frame);
        });
        output.textures_delta.clear();

        assert!(!app.is_refreshing);
        assert_eq!(
            app.clone_repo_modal.parent_dir_input,
            std::env::temp_dir().to_string_lossy()
        );
        assert_eq!(
            app.clone_repo_modal.error_msg.as_deref(),
            Some("remote unavailable")
        );
        assert!(
            app.status_message
                .as_ref()
                .is_some_and(|(status, _)| status == "Clone failed: remote unavailable")
        );
        assert!(matches!(
            app.prompt_modal,
            Some(PromptModal::PushRejected { ref branch, .. }) if branch == "HEAD"
        ));
    }

    #[test]
    fn public_app_methods_use_a_real_repository_and_isolated_config() {
        const CHILD_MARKER: &str = "CTRLGIT_APP_API_E2E_CHILD";
        const TEST_ROOT: &str = "CTRLGIT_APP_API_E2E_ROOT";
        if std::env::var_os(CHILD_MARKER).is_none() {
            let area = std::env::temp_dir().join(format!(
                "ctrlgit_app_api_{}_{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .expect("system clock is after Unix epoch")
                    .as_nanos()
            ));
            fs::create_dir_all(&area).expect("create isolated app-test directory");
            let output = Command::new(std::env::current_exe().expect("test executable"))
                .args([
                    "--exact",
                    "app::tests::public_app_methods_use_a_real_repository_and_isolated_config",
                    "--nocapture",
                ])
                .env("XDG_CONFIG_HOME", &area)
                .env("HOME", &area)
                .env(ctrlgit_core::config::CONFIG_DIR_ENV, area.join("ctrlgit"))
                .env(TEST_ROOT, &area)
                .env(CHILD_MARKER, "1")
                .output()
                .expect("run isolated app test");
            let cleanup = fs::remove_dir_all(&area);
            assert!(
                output.status.success(),
                "isolated app test failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            cleanup.expect("remove isolated app-test directory");
            return;
        }

        let area = PathBuf::from(std::env::var_os(TEST_ROOT).expect("isolated test root"));
        let repo = area.join("repo");
        fs::create_dir_all(&repo).expect("create app test repository");
        git_exec(&repo, &["init", "-q", "-b", "main"]).expect("initialize app test repository");
        git_exec(&repo, &["config", "user.name", "CtrlGit UI E2E"])
            .expect("configure repository user");
        git_exec(&repo, &["config", "user.email", "ui-e2e@example.invalid"])
            .expect("configure repository email");
        git_exec(&repo, &["config", "core.autocrlf", "false"]).expect("disable autocrlf");
        fs::write(repo.join("file.txt"), "main contents\n").expect("write main file");
        git_exec(&repo, &["add", "file.txt"]).expect("stage main file");
        git_exec(&repo, &["commit", "-qm", "main commit"]).expect("commit main file");
        git_exec(&repo, &["checkout", "-qb", "topic"]).expect("create topic branch");
        fs::write(repo.join("file.txt"), "topic contents\n").expect("write topic file");
        git_exec(&repo, &["commit", "-qam", "topic commit"]).expect("commit topic file");
        git_exec(&repo, &["checkout", "-q", "main"]).expect("return to main");

        let repo = canonical_path(&repo).expect("canonicalize app test repository");
        let config = CtrlGitConfig {
            clone_default_folder: area.to_string_lossy().into_owned(),
            ..Default::default()
        };
        let mut app =
            CtrlGitApp::from_context(&egui::Context::default(), Some(repo.clone()), config);

        assert_eq!(app.default_clone_dir(), Some(area.clone()));
        app.set_status("API status");
        assert_eq!(
            app.status_message
                .as_ref()
                .map(|(message, _)| message.as_str()),
            Some("API status")
        );
        app.open_editor_file("file.txt".into());
        assert_eq!(app.editor_file_content.as_deref(), Some("main contents\n"));

        app.open_repository(repo.to_string_lossy().into_owned());
        assert_eq!(app.repo_root, repo.to_string_lossy());
        assert_eq!(app.config.recent_repos.first(), Some(&app.repo_root));
        assert!(app.editor_file_path.is_none());
        app.checkout_branch("topic");
        assert_eq!(
            app.local_jobs_pending, 1,
            "checkout runs on the local Git worker"
        );
        let (_, result, follow_up) = app
            .local_result_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("checkout result");
        assert_eq!(result.as_deref(), Ok("Checked out 'topic'"));
        assert!(
            matches!(follow_up, Some(JobFollowUp::Checkout { ref target }) if target == "topic")
        );
        assert_eq!(
            git_exec(&repo, &["branch", "--show-current"])
                .expect("read current branch")
                .trim(),
            "topic"
        );

        fs::write(repo.join("file.txt"), "updated outside CtrlGit\n")
            .expect("modify working-tree file");
        let fresh_state = assemble_repo_state(
            repo.to_str().expect("UTF-8 repository path"),
            20,
            None,
            None,
            &app.config,
        )
        .expect("refresh working-tree state");
        app.inspector_state.selected_file = Some(FileChange {
            status: "M".into(),
            path: "file.txt".into(),
            old_path: None,
        });
        app.inspector_state.is_working_tree = true;
        app.inspector_state.is_staged = false;
        app.inspector_state.diff_content = Some("stale diff".into());
        assert!(app.refresh_selected_working_diff(&fresh_state).is_none());
        assert_eq!(
            app.inspector_state.diff_content.as_deref(),
            Some("stale diff"),
            "the shown diff stays until the new one arrives"
        );
        let (id, _, path, refreshed_diff, _) = app
            .diff_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("background diff for the selected file");
        assert_eq!(id, app.diff_request_id);
        assert_eq!(path, "file.txt");
        let refreshed_diff = refreshed_diff.expect("selected working-tree diff");
        assert!(refreshed_diff.contains("updated outside CtrlGit"));
        assert!(!refreshed_diff.contains("stale diff"));

        let previous_epoch = app.refresh_epoch;
        app.is_refreshing = false;
        app.refresh_state();
        assert!(app.is_refreshing);
        assert_eq!(app.refresh_epoch, previous_epoch + 1);
    }

    #[test]
    fn test_advanced_commit_search_query() {
        let q = CommitSearchQuery::parse(
            "author:alice since:2026-01-01 until:2026-12-31 regex:^feat\\(.*\\): my_feature",
        );
        assert_eq!(q.authors, vec!["alice"]);
        assert!(q.since_ts.is_some());
        assert!(q.until_ts.is_some());
        assert_eq!(q.regexes.len(), 1);
        assert_eq!(q.plain_terms, vec!["my_feature"]);

        let dt = chrono::NaiveDate::from_ymd_opt(2026, 5, 10)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        assert!(q.matches(
            "abc1234",
            "feat(auth): my_feature implemented",
            "Alice Walker",
            "alice@example.com",
            dt
        ));

        assert!(!q.matches(
            "abc1234",
            "feat(auth): my_feature implemented",
            "Bob Smith",
            "bob@example.com",
            dt
        ));

        let old_dt = chrono::NaiveDate::from_ymd_opt(2025, 5, 10)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        assert!(!q.matches(
            "abc1234",
            "feat(auth): my_feature implemented",
            "Alice Walker",
            "alice@example.com",
            old_dt
        ));

        assert!(!q.matches(
            "abc1234",
            "fix: my_feature implemented",
            "Alice Walker",
            "alice@example.com",
            dt
        ));

        let q_slash = CommitSearchQuery::parse("/(fix|feat):/");
        assert_eq!(q_slash.regexes.len(), 1);
        assert!(q_slash.matches("111", "fix: broken parser", "Dev", "dev@test.com", 0));
        assert!(q_slash.matches("222", "feat: new parser", "Dev", "dev@test.com", 0));
        assert!(!q_slash.matches("333", "docs: update readme", "Dev", "dev@test.com", 0));
    }
}

mod compare_view;
mod latest;
pub mod reflog_view;
mod repo_view;
mod repo_work;
pub use reflog_view::ReflogState;
#[cfg(test)]
mod e2e_tests;
