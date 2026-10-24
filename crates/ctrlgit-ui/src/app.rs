use crossbeam_channel::{Receiver, unbounded};
use ctrlgit_core::config::{CtrlGitConfig, load_config};
use ctrlgit_core::git::discover::canonical_path;
use ctrlgit_core::git_exec;
use ctrlgit_core::interactive_rebase::{branch_rebase_plan, cherry_pick_plan, run_interactive_rebase};
use ctrlgit_core::mergetool::{MergeToolOutcome, effective_merge_tool, merge_tool_name, run_merge_tool};
use ctrlgit_core::ops::*;
use ctrlgit_core::prefetch::{PrefetchTask, prefetch};
use ctrlgit_core::repo::{
    RefreshCursor, RefreshOutcome, cached_commit_detail, get_commit_detail, refresh_repo_state,
};
use ctrlgit_core::types::{CommitDetail, DiffSource, FileChange, Filter, RepoState, Row, Scope};
use ctrlgit_core::watcher::{WatcherHandle, start_watcher};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::branch_menu::{
    BranchAction, BranchDropMenu, DropAction, DropMenuOutcome, drop_menu_for, paint_drag_ghost,
    render_drop_menu,
};
use crate::console::{ConsoleDrawerState, render_console_drawer};
use crate::dialog::{spawn_safe_folder_dialog, spawn_safe_folder_dialog_with_title};
use crate::graph::{GraphAction, GraphCanvasState, render_graph_canvas};
use crate::icons::*;
use crate::inspector::blame_view::{BlameHeat, render_file_editor_view, render_interactive_blame};
use crate::inspector::conflict_merge::{
    ConflictEditorState, ConflictMergeAction, Side, render_conflict_merge,
};
use crate::inspector::diff_view::{DiffAction, DiffMode, render_diff_content, render_diff_viewer};
use crate::inspector::file_tree::{TreeNode, render_tree_node};
use crate::inspector::{InspectorAction, InspectorState, MultiCommitDetail, render_inspector};
use crate::modals::{
    CloneRepoModal, OpenRepoModal, PreferencesModalState, render_preferences_modal,
};
use crate::rebase_editor::{
    RebaseEditorAction, RebaseEditorKind, RebaseEditorState, render_rebase_editor,
};
use crate::settings::{SettingsState, render_settings_content, render_settings_sidebar};
use crate::sidebar::{SidebarAction, SidebarState, render_sidebar};
use crate::theme::*;
use egui::{Align2, CornerRadius, Rect, Sense, Stroke, pos2, vec2};
use ctrlgit_core::types::FileBlameResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTab {
    Graph,
    Changes,
    Compare,
    Settings,
}

/// Irreversible actions that must be confirmed before they run.
#[derive(Debug, Clone)]
pub enum DestructiveAction {
    DiscardFiles(Vec<String>),
    DiscardAll,
    DiscardSelectedPatch { file: FileChange, patch: String },
    HardReset { hash: String },
    DropStash { stash_ref: String },
    ClearStashes,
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
    },
    RenameBranch {
        old: String,
        new: String,
    },
    RewordCommit {
        hash: String,
        message: String,
        /// For a commit older than HEAD: what the rewrite involves.
        impact: Option<RewordImpact>,
    },
    AddWorktree {
        path: String,
        branch: String,
        create_branch: bool,
    },
    LockWorktree {
        path: String,
        reason: String,
    },
    ForcePushConfirm {
        branch: String,
        reason: String,
    },
    AbortOperationConfirm {
        operation: String,
    },
    StashSave {
        message: String,
        staged_only: bool,
        include_untracked: bool,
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

/// A local Git job (stage, commit, checkout, ...) run on the serial worker. It returns the
/// status message to show, or the error message.
type LocalJob = Box<dyn FnOnce(&str) -> Result<String, String> + Send>;

/// What the UI does after a local Git job succeeds.
pub enum JobFollowUp {
    /// Update submodules if configured, as after any checkout.
    Checkout { target: String },
    /// Reload the diff of the file being edited; close it when nothing is left.
    ReloadDiff { file: FileChange, source: DiffSource },
    /// A `git branch -d` that fails because the branch isn't merged asks again, offering `-D`.
    DeleteBranch { name: String },
    /// An undo that worked can be redone.
    Undone,
}

/// What a dialog asks the app to run once it closes, so git never runs on the UI thread.
enum DialogRun {
    /// A confirmed destructive action, queued like the others.
    Destructive(DestructiveAction),
    Job(QueuedJob),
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

/// Creates a branch at `at` and checks it out, then updates submodules in the background.
fn create_branch_job(name: &str, at: &str) -> Option<QueuedJob> {
    let (name, at) = (name.trim().to_string(), at.to_string());
    queue(format!("Creating '{name}'"), None, move |root| {
        create_branch(root, &name, &at, true).map_err(|e| format!("Error: {e}"))?;
        if std::path::Path::new(root).join(".gitmodules").exists() {
            let root = root.to_string();
            std::thread::Builder::new()
                .name("submodule-bg-update".into())
                .spawn(move || {
                    let _ = git_exec(&root, &["submodule", "update", "--init", "--recursive"]);
                })
                .ok();
        }
        Ok(format!("Created and checked out '{name}'"))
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
type LocalJobResult = (String, Result<String, String>, Option<JobFollowUp>);

/// (request id, repository root, commit hash, detail or error) from a background load.
type CommitDetailMessage = (u64, String, String, Result<Option<CommitDetail>, String>);

/// (request id, repository root, file path, diff or error) from a background diff load.
type DiffMessage = (u64, String, String, Result<String, String>);

/// (request id, repository root, base, target, changed files or error) from a background read
/// of a multi-commit selection.
type MultiFilesMessage = (u64, String, String, String, Result<Vec<FileChange>, String>);

/// A background read for the Compare tab, tagged with the comparison it belongs to.
enum CompareMessage {
    Files {
        epoch: u64,
        root: String,
        result: Result<Vec<FileChange>, String>,
    },
    Diff {
        epoch: u64,
        root: String,
        path: String,
        diff: String,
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
type BlameMessage = (u64, String, String, BlameTarget, Result<FileBlameResult, String>);

/// How many recently left repositories keep their last state for instant switching.
const REPO_CACHE_SIZE: usize = 8;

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

/// (last compare key, filter text) identifying a cached Compare file tree.
type CompareTreeKey = (Option<(String, String)>, String);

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
            ToolbarFetchMode::Pull => "Pull (fast-forward if possible)",
            ToolbarFetchMode::PullFfOnly => "Pull (fast-forward only)",
            ToolbarFetchMode::PullRebase => "Pull (rebase)",
        }
    }

    fn status_label(self) -> &'static str {
        match self {
            ToolbarFetchMode::FetchAll => "Fetch all remotes",
            ToolbarFetchMode::Pull => "Pull",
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
    pub search_query: String,
    pub graph_search_open: bool,
    pub graph_search_focus: bool,
    pub solo_branch: Option<String>,
    pub prompt_modal: Option<PromptModal>,
    /// The menu opened where a branch was dropped on another one.
    pub branch_drop_menu: Option<BranchDropMenu>,

    // Compare tab state
    pub compare_base: String,
    pub compare_target: String,
    pub compare_diff: Option<String>,
    pub compare_base_open: bool,
    pub compare_target_open: bool,
    pub compare_base_search: String,
    pub compare_target_search: String,
    pub compare_files: Vec<FileChange>,
    pub compare_selected_file: Option<FileChange>,
    pub compare_last_key: Option<(String, String)>,
    pub compare_files_filter: String,
    pub compare_diff_cache: HashMap<String, String>,
    compare_tx: crossbeam_channel::Sender<CompareMessage>,
    compare_rx: crossbeam_channel::Receiver<CompareMessage>,
    /// Bumped by every comparison run; answers for an older one are ignored.
    compare_epoch: u64,
    /// The changed files of the current comparison are being read.
    pub compare_files_loading: bool,
    /// Diffs being read for the current comparison.
    compare_diff_pending: HashSet<String>,
    /// Diffs the Compare view wanted while drawing this frame, read once it is drawn.
    compare_diff_wanted: Vec<String>,
    pub compare_collapsed_files: HashSet<String>,
    pub compare_stream_files: Vec<String>,
    pub compare_scroll_to_file: Option<String>,
    /// Cached file tree for the Compare file list, keyed by (last compare key, filter).
    pub compare_tree_cache: Option<(CompareTreeKey, BTreeMap<String, TreeNode>)>,

    // Editor & Blame State
    pub editor_file_path: Option<String>,
    pub editor_file_content: Option<String>,
    pub editor_blame_result: Option<FileBlameResult>,
    pub editor_blame_active: bool,
    pub diff_blame_active: bool,
    pub diff_blame_result: Option<FileBlameResult>,
    blame_tx: crossbeam_channel::Sender<BlameMessage>,
    blame_rx: crossbeam_channel::Receiver<BlameMessage>,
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
    /// The interactive cherry-pick / rebase editor, shown in place of the graph while open.
    pub rebase_editor: Option<RebaseEditorState>,
    pub preferences_modal: PreferencesModalState,
    pub settings_state: SettingsState,
    pub open_repo_modal: OpenRepoModal,
    pub clone_repo_modal: CloneRepoModal,
    pub console_state: ConsoleDrawerState,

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
    /// Recently left repositories, most recent last.
    pub repo_cache: Vec<CachedRepo>,

    pub diff_tx: crossbeam_channel::Sender<DiffMessage>,
    pub diff_rx: crossbeam_channel::Receiver<DiffMessage>,
    /// The latest file diff requested; older answers are ignored.
    pub diff_request_id: u64,
    /// The selected file's diff is being loaded; the panel shows a spinner meanwhile.
    pub diff_loading: bool,
    /// A diff request whose empty answer closes the diff panel (after staging selected lines).
    pub diff_close_if_empty: Option<u64>,

    /// Serial worker for local Git jobs: one at a time, in click order, so a commit never runs
    /// before the staging clicked just before it.
    pub local_job_tx: crossbeam_channel::Sender<(String, LocalJob, Option<JobFollowUp>)>,
    pub local_result_rx: crossbeam_channel::Receiver<LocalJobResult>,
    pub local_jobs_pending: usize,

    pub commit_detail_tx: crossbeam_channel::Sender<CommitDetailMessage>,
    pub commit_detail_rx: crossbeam_channel::Receiver<CommitDetailMessage>,
    pub commit_detail_request_id: u64,
    /// The commit whose details are being loaded; the inspector shows a spinner meanwhile.
    pub commit_detail_loading: Option<String>,
    /// Open the first changed file once the loading commit details arrive (double click).
    pub open_first_file_on_detail: bool,
    /// Wakes the window when a background read finishes, instead of waiting for the next poll.
    pub repaint: egui::Context,
    /// Graph column widths or visibility changed and are not saved yet.
    graph_columns_unsaved: bool,
    /// "Collapse unchanged regions" as the diffs on screen were read.
    diff_collapse_unchanged: bool,
    pub window_focused: bool,

    /// Results of the external merge tool: the file and what happened once the tool closed.
    pub merge_tool_tx: crossbeam_channel::Sender<(String, Result<MergeToolOutcome, String>)>,
    pub merge_tool_rx: crossbeam_channel::Receiver<(String, Result<MergeToolOutcome, String>)>,
    pub auto_fetch_tx: crossbeam_channel::Sender<(String, Result<(), String>)>,
    pub auto_fetch_rx: crossbeam_channel::Receiver<(String, Result<(), String>)>,
    pub auto_fetch_running: bool,
    pub next_auto_fetch: Instant,
    /// The last background fetch failed; the error is reported once, not on every retry.
    pub auto_fetch_failing: bool,

    pub git_action_tx: crossbeam_channel::Sender<(String, Result<(), String>)>,
    pub git_action_rx: crossbeam_channel::Receiver<(String, Result<(), String>)>,
    pub git_action_running: bool,
    /// Set after an Undo; Redo restores it until another Git action runs.
    pub redo_available: bool,
    pub status_after_refresh: Option<String>,

    pub folder_pick_tx: crossbeam_channel::Sender<PathBuf>,
    pub folder_pick_rx: crossbeam_channel::Receiver<PathBuf>,

    pub clone_dest_pick_tx: crossbeam_channel::Sender<PathBuf>,
    pub clone_dest_pick_rx: crossbeam_channel::Receiver<PathBuf>,
    pub clone_res_tx: crossbeam_channel::Sender<(Result<String, String>, String)>,
    pub clone_res_rx: crossbeam_channel::Receiver<(Result<String, String>, String)>,
}

impl CtrlGitApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_repo: Option<PathBuf>) -> Self {
        let config = load_config();
        Self::from_context(&cc.egui_ctx, initial_repo, config)
    }

    fn from_context(
        ctx: &egui::Context,
        initial_repo: Option<PathBuf>,
        config: CtrlGitConfig,
    ) -> Self {
        configure_theme(ctx);
        ctx.set_zoom_factor(config.ui_zoom_factor.clamp(0.8, 2.0));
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

        let mut config = config;
        let blame_options = (config.blame_enabled, config.blame_ignore_whitespace_and_moves);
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
        let (auto_fetch_tx, auto_fetch_rx) = unbounded();
        let (merge_tool_tx, merge_tool_rx) = unbounded();
        let (diff_tx, diff_rx) = unbounded();
        let (blame_tx, blame_rx) = unbounded();
        let (multi_files_tx, multi_files_rx) = unbounded();
        let (compare_tx, compare_rx) = unbounded();
        let (commit_detail_tx, commit_detail_rx) = unbounded();
        let (local_job_tx, local_job_rx) =
            unbounded::<(String, LocalJob, Option<JobFollowUp>)>();
        let (local_result_tx, local_result_rx) = unbounded::<LocalJobResult>();
        let worker_ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("ctrlgit-local-git".into())
            .spawn(move || {
                for (root, job, follow_up) in local_job_rx {
                    let result = job(&root);
                    if local_result_tx.send((root, result, follow_up)).is_err() {
                        break;
                    }
                    worker_ctx.request_repaint();
                }
            });
        let (git_action_tx, git_action_rx) = unbounded();
        let (folder_pick_tx, folder_pick_rx) = unbounded();
        let (clone_dest_pick_tx, clone_dest_pick_rx) = unbounded();
        let (clone_res_tx, clone_res_rx) = unbounded();

        let clone_dir = if !config.clone_default_folder.trim().is_empty() {
            Some(PathBuf::from(config.clone_default_folder.trim()))
        } else {
            initial_repo.clone()
        };
        let clone_repo_modal = CloneRepoModal::new(clone_dir, config.clone_recurse_submodules);

        let graph_state = GraphCanvasState {
            custom_graph_width: config.graph_width,
            author_width: config.author_width,
            date_width: config.date_width,
            sha_width: config.sha_width,
            show_author: config.show_author,
            show_date: config.show_date,
            show_sha: config.show_sha,
            ..Default::default()
        };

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
            search_query: String::new(),
            graph_search_open: false,
            graph_search_focus: false,
            solo_branch: None,
            prompt_modal: None,
            branch_drop_menu: None,

            compare_base: "HEAD~1".to_string(),
            compare_target: "HEAD".to_string(),
            compare_diff: None,
            compare_base_open: false,
            compare_target_open: false,
            compare_base_search: String::new(),
            compare_target_search: String::new(),
            compare_files: Vec::new(),
            compare_selected_file: None,
            compare_last_key: None,
            compare_files_filter: String::new(),
            compare_diff_cache: HashMap::new(),
            compare_tx,
            compare_rx,
            compare_epoch: 0,
            compare_files_loading: false,
            compare_diff_pending: HashSet::new(),
            compare_diff_wanted: Vec::new(),
            compare_collapsed_files: HashSet::new(),
            compare_stream_files: Vec::new(),
            compare_scroll_to_file: None,
            compare_tree_cache: None,

            editor_file_path: None,
            editor_file_content: None,
            editor_blame_result: None,
            editor_blame_active: false,
            diff_blame_active: false,
            diff_blame_result: None,
            blame_tx,
            blame_rx,
            blame_request_id: 0,
            blame_options,
            multi_files_tx,
            multi_files_rx,
            multi_files_request_id: 0,
            blame_jump_commit: None,

            graph_state,
            sidebar_state,
            inspector_state: InspectorState::default(),
            rebase_editor: None,
            preferences_modal: PreferencesModalState::default(),
            settings_state: SettingsState::default(),
            open_repo_modal: OpenRepoModal::new(initial_repo),
            clone_repo_modal,
            console_state: ConsoleDrawerState::default(),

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
            repo_cache: Vec::new(),
            diff_tx,
            diff_rx,
            diff_request_id: 0,
            diff_loading: false,
            diff_close_if_empty: None,
            local_job_tx,
            local_result_rx,
            local_jobs_pending: 0,
            commit_detail_tx,
            commit_detail_rx,
            commit_detail_request_id: 0,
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
            git_action_running: false,
            redo_available: false,
            status_after_refresh: None,

            folder_pick_tx,
            folder_pick_rx,
            clone_dest_pick_tx,
            clone_dest_pick_rx,
            clone_res_tx,
            clone_res_rx,
        };

        if !root_str.is_empty() {
            app.refresh_state();
        }

        app
    }

    pub fn default_clone_dir(&self) -> Option<PathBuf> {
        if !self.config.clone_default_folder.trim().is_empty() {
            let p = PathBuf::from(self.config.clone_default_folder.trim());
            if p.is_dir() {
                return Some(p);
            }
        }
        if !self.repo_root.is_empty() {
            if let Some(parent) = std::path::Path::new(&self.repo_root).parent() {
                if parent.is_dir() {
                    return Some(parent.to_path_buf());
                }
            }
        }
        std::env::current_dir().ok()
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), Instant::now()));
    }

    fn configured_pull_action(&self) -> String {
        self.repo_state
            .as_ref()
            .map(|repo| repo.default_pull.clone())
            .unwrap_or_else(|| "pull".to_string())
    }

    /// Width of the primary tab strip, mirroring the tabs `render_primary_tabs` lays out.
    fn primary_tabs_width(&self, ui: &egui::Ui) -> f32 {
        let mut widths = vec![
            tab_item_width(ui, "Graph", false),
            tab_item_width(ui, "Compare", false),
        ];
        if self.active_tab != AppTab::Settings {
            if let Some(ref path) = self.editor_file_path {
                let base_name = path.rsplit('/').next().unwrap_or(path.as_str());
                widths.push(tab_item_width(ui, &format!("{} ✕", base_name), false));
            }
            let changes_count = self.repo_state.as_ref().map(|repo| repo.changes).unwrap_or(0);
            if changes_count > 0 {
                widths.push(tab_item_width(ui, "Changes", true));
            }
        }
        let gap = ui.spacing().item_spacing.x * (widths.len().saturating_sub(1)) as f32;
        widths.iter().sum::<f32>() + gap
    }

    fn render_primary_tabs(&mut self, ui: &mut egui::Ui) {
        if self.active_tab == AppTab::Settings {
            if render_tab_item(ui, false, Codicon::GitCommit, "Graph", None) {
                self.active_tab = AppTab::Graph;
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.editor_file_path = None;
            }
            if render_compare_tab(ui, false) {
                self.active_tab = AppTab::Compare;
            }
            return;
        }

        let is_graph = self.active_tab == AppTab::Graph && self.editor_file_path.is_none();
        if render_tab_item(ui, is_graph, Codicon::GitCommit, "Graph", None) {
            self.active_tab = AppTab::Graph;
            self.inspector_state.selected_file = None;
            self.inspector_state.diff_content = None;
            self.editor_file_path = None;
        }
        if render_compare_tab(ui, self.active_tab == AppTab::Compare) {
            self.active_tab = AppTab::Compare;
        }

        if let Some(ref path) = self.editor_file_path {
            let base_name = path.rsplit('/').next().unwrap_or(path.as_str());
            let tab_label = format!("{} ✕", base_name);
            if render_tab_item(
                ui,
                self.active_tab == AppTab::Graph,
                Codicon::File,
                &tab_label,
                None,
            ) {
                self.editor_file_path = None;
            }
        }

        let changes_count = self.repo_state.as_ref().map(|repo| repo.changes).unwrap_or(0);
        if changes_count > 0 {
            let is_wip_active = self.selected_hashes.contains("WORKTREE")
                && self.active_tab == AppTab::Graph
                && self.commit_detail.is_none();
            if render_tab_item(
                ui,
                is_wip_active,
                Codicon::DiffUnified,
                "Changes",
                Some(changes_count),
            ) {
                self.active_tab = AppTab::Graph;
                self.selected_hashes.clear();
                self.selected_hashes.insert("WORKTREE".to_string());
                self.commit_detail = None;
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.graph_state.scroll_to_hash = Some("WORKTREE".to_string());
            }
        }
    }

    /// Runs an irreversible action, asking first unless its confirmation is turned off in Settings.
    fn request_destructive(&mut self, action: DestructiveAction) {
        let confirm = match &action {
            DestructiveAction::DiscardAll => self.config.confirm_discard_all,
            DestructiveAction::DiscardFiles(_) => self.config.confirm_discard_files,
            DestructiveAction::DiscardSelectedPatch { .. } => self.config.confirm_discard_selected_lines,
            DestructiveAction::HardReset { .. } => self.config.confirm_hard_reset,
            DestructiveAction::DropStash { .. } => self.config.confirm_drop_stash,
            DestructiveAction::ClearStashes => self.config.confirm_clear_stashes,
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
            DestructiveAction::DiscardSelectedPatch { file, .. } => Some(JobFollowUp::ReloadDiff {
                file: file.clone(),
                source: DiffSource::Unstaged,
            }),
            _ => {
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.inspector_state.selected_files.clear();
                self.inspector_state.diff_selection.clear();
                None
            }
        };
        let label = destructive_question(&action).1;
        self.queue_local_job(label, follow_up, move |root| Ok(run_destructive(&action, root)));
    }

    fn render_git_action_toolbar(&mut self, ui: &mut egui::Ui) {
        if self.active_tab == AppTab::Settings {
            return;
        }

        let compact = ui.available_width() < 620.0;
        let branch_name = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.branch.as_deref())
            .unwrap_or("HEAD")
            .to_string();
        let conflict_count = self
            .repo_state
            .as_ref()
            .map(|repo| repo.conflict_files.len())
            .unwrap_or(0);
        let operation = self.repo_state.as_ref().and_then(|repo| repo.operation.clone());
        let operation_hint = self
            .repo_state
            .as_ref()
            .zip(operation.as_deref())
            .map(|(repo, kind)| crate::inspector::operation_panel::operation_texts(repo, kind).1);

        egui::Frame::new()
            .fill(COLOR_BG_SECONDARY)
            .stroke(Stroke::new(1.0, COLOR_BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    paint_codicon(ui.painter(), icon_rect, Codicon::GitBranch, COLOR_ACCENT_CYAN);
                    if !compact {
                        ui.label(
                            egui::RichText::new("GIT")
                                .font(font_small())
                                .strong()
                                .color(COLOR_TEXT_MUTED),
                        );
                        // During a merge or rebase the badge says so: HEAD alone means little.
                        let (badge_text, badge_color) = match operation.as_deref() {
                            Some(kind) => (operation_badge(kind).to_string(), COLOR_WARNING),
                            None => (branch_name.clone(), COLOR_SUCCESS),
                        };
                        let branch_badge = egui::Frame::new()
                            .fill(badge_color.linear_multiply(0.12))
                            .corner_radius(CornerRadius::same(3))
                            .inner_margin(egui::Margin::symmetric(6, 2));
                        let badge = branch_badge.show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(&badge_text)
                                    .font(font_small())
                                    .color(badge_color),
                            );
                        });
                        if let Some(hint) = &operation_hint {
                            badge.response.on_hover_text(hint);
                        }
                    }
                    ui.separator();

                    if conflict_count > 0 || operation.is_some() {
                        // One role: take the user to the conflicts panel and the next conflict.
                        let label = if conflict_count > 0 {
                            format!("Resolve ({conflict_count})")
                        } else {
                            "Finish".to_string()
                        };
                        let response = if compact {
                            codicon_icon_button(ui, Codicon::Warning, 14.0, &label)
                        } else {
                            ui.button(egui::RichText::new(label).strong().color(COLOR_WARNING))
                        }
                        .on_hover_text("Show the conflicts panel and open the next conflicted file");
                        if response.clicked() {
                            self.show_operation_panel();
                        }
                        ui.separator();
                    }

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
                        COLOR_TEXT_MUTED,
                    );
                    let arrow = accessible(arrow, egui::Role::Button, None, "Fetch options")
                        .on_hover_text("Choose what the Fetch button does");
                    egui::Popup::menu(&arrow).show(|ui| {
                        ui.set_min_width(300.0);
                        ui.label(
                            egui::RichText::new("Select a default pull/fetch operation to execute when clicking this button")
                                .color(COLOR_TEXT_DIM),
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
                                    .color(COLOR_TEXT_DIM),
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
                    if terminal_button.clicked() {
                        if let Err(e) = open_terminal(&self.repo_root) {
                            self.set_status(format!("Failed to open terminal: {}", e));
                        }
                    }
                    if ctrlgit_core::is_editor_available(&self.config.editor_command) {
                        let editor_name = if self.config.editor_command.trim().is_empty() {
                            "code".to_string()
                        } else {
                            self.config.editor_command.trim().to_string()
                        };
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
    fn continue_operation(&mut self, kind: String, message: Option<String>) {
        let label = match kind.as_str() {
            "merge" => "Commit merge",
            "rebase" => "Continue rebase",
            "revert" => "Continue revert",
            _ => "Continue cherry-pick",
        };
        self.inspector_state.conflict_editor = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.inspector_state.operation_message_key = None;
        self.run_git_action_async(label, move |root| {
            continue_operation(&root, &kind, message.as_deref()).map_err(|error| error.to_string())
        });
    }

    /// Stages conflicted files as they are on disk, then opens the next unresolved one, if any.
    fn mark_conflicts_resolved(&mut self, paths: Vec<String>) {
        let mut failures = Vec::new();
        for path in &paths {
            if let Err(error) = mark_conflict_resolved(&self.repo_root, path) {
                failures.push(format!("{path}: {error}"));
            }
        }
        let resolved = paths.len() - failures.len();
        if failures.is_empty() {
            self.set_status(format!("Marked {resolved} file(s) as resolved"));
        } else {
            self.set_status(format!("Could not mark as resolved: {}", failures.join("; ")));
        }
        let open_resolved = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| paths.contains(&editor.path));
        if open_resolved && failures.is_empty() {
            self.inspector_state.conflict_editor = None;
            self.inspector_state.selected_file = None;
            self.inspector_state.diff_content = None;
        }
        self.refresh_state();
    }

    /// Runs what the toolbar's Fetch button is set to.
    fn run_toolbar_fetch(&mut self, mode: ToolbarFetchMode) {
        let autostash = self.config.pull_autostash;
        let pull_mode = match mode {
            ToolbarFetchMode::FetchAll => {
                self.run_git_action_async("Fetch all remotes", |root| {
                    fetch(&root).map_err(|error| error.to_string())
                });
                return;
            }
            ToolbarFetchMode::Pull if autostash => "pullAutostash",
            ToolbarFetchMode::Pull => "pull",
            ToolbarFetchMode::PullFfOnly => "pullFfOnly",
            ToolbarFetchMode::PullRebase if autostash => "pullRebaseAutostash",
            ToolbarFetchMode::PullRebase => "pullRebase",
        };
        self.run_git_action_async(mode.status_label(), move |root| {
            pull(&root, Some(pull_mode)).map_err(|error| error.to_string())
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
                let result = run_merge_tool(&root, &path, &command).map_err(|error| error.to_string());
                let _ = tx.send((path, result));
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
    /// next conflict opens; otherwise the editor reloads what the tool saved.
    fn finish_merge_tool(&mut self, path: String, result: Result<MergeToolOutcome, String>) {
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
            match mark_conflict_resolved(&self.repo_root, &path) {
                Ok(()) => {
                    // Shown once the refresh lands, instead of "Repository refreshed".
                    self.status_after_refresh = Some(format!("Resolved '{path}' in {}", outcome.tool));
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
                Err(error) => self.set_status(format!("Could not mark '{path}' as resolved: {error}")),
            }
            return;
        }
        self.set_status(format!(
            "{} closed; '{path}' still has conflict markers",
            outcome.tool
        ));
        if editing_this {
            if let Ok(mut editor) = new_conflict_editor(&self.repo_root, &path, self.config.conflicts_auto_resolve) {
                editor.external_tool = Some(outcome.tool);
                self.inspector_state.conflict_editor = Some(editor);
            }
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
        let is_head = self.repo_state.as_ref().and_then(|r| r.head.as_deref()) == Some(hash.as_str());
        let impact = if is_head { None } else { reword_impact(&self.repo_root, &hash).ok() };
        self.prompt_modal = Some(PromptModal::RewordCommit { hash, message, impact });
    }

    /// Opens the interactive cherry-pick editor for `hashes`, applied on top of HEAD, or applies
    /// them right away when cherry-picks are not to be confirmed.
    fn open_cherry_pick_editor(&mut self, hashes: &[String]) {
        let commits = match cherry_pick_plan(&self.repo_root, hashes) {
            Ok(commits) if !commits.is_empty() => commits,
            Ok(_) => return,
            Err(error) => {
                self.set_status(format!("Cannot cherry-pick: {error}"));
                return;
            }
        };
        let repo = self.repo_state.as_ref();
        let onto = repo
            .and_then(|repo| repo.branch.clone())
            .or_else(|| repo.and_then(|repo| repo.head.as_deref()).map(|head| head[..7.min(head.len())].to_string()))
            .unwrap_or_else(|| "HEAD".to_string());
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
    fn open_branch_rebase_editor(&mut self, hashes: &[String], reword: bool) {
        let (base, commits) = match branch_rebase_plan(&self.repo_root, hashes) {
            Ok(plan) => plan,
            Err(error) => {
                self.set_status(format!("Cannot rebase: {error}"));
                return;
            }
        };
        let Some(branch) = self.repo_state.as_ref().and_then(|repo| repo.branch.clone()) else {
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
                .filter(|commit| hashes.iter().any(|hash| commit.hash.starts_with(hash.as_str())))
                .map(|commit| commit.hash.clone())
                .collect()
        } else {
            HashSet::new()
        };
        self.active_tab = AppTab::Graph;
        self.rebase_editor = Some(RebaseEditorState::new(
            RebaseEditorKind::Branch { branch, base, base_label, published },
            commits,
            &reworded,
        ));
    }

    /// Runs the plan of the open rebase editor in the background and closes the editor.
    fn start_rebase_editor(&mut self) {
        let Some(editor) = self.rebase_editor.take() else {
            return;
        };
        let target = editor.target();
        let steps = editor.steps();
        let label = match editor.kind {
            RebaseEditorKind::CherryPick { .. } => "Interactive cherry-pick",
            RebaseEditorKind::Branch { .. } => "Interactive rebase",
        };
        self.run_git_action_async(label, move |root| {
            run_interactive_rebase(&root, &target, &steps).map_err(|error| error.to_string())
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
        if let Some(file) = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.working.conflicts.first().cloned())
        {
            self.open_conflict_file(file);
        }
    }

    /// The commit search field, shown in the action bar while searching (Ctrl+F).
    fn render_graph_search(&mut self, ui: &mut egui::Ui) {
        let search_frame = egui::Frame::new()
            .fill(COLOR_BG_PRIMARY)
            .stroke(Stroke::new(1.0, COLOR_ACCENT))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(6, 3));
        search_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                let (ic_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                paint_codicon(ui.painter(), ic_rect, Codicon::Search, COLOR_ACCENT);

                let text_edit = egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text("Search commits...")
                    .desired_width(180.0);
                let resp = ui.add(text_edit);
                if self.graph_search_focus {
                    resp.request_focus();
                    self.graph_search_focus = false;
                }
                if resp.changed() || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                    self.refresh_state();
                }

                if !self.search_query.trim().is_empty() {
                    let count = self.repo_state.as_ref().map(|r| r.rows.len()).unwrap_or(0);
                    let more = self.repo_state.as_ref().map(|r| r.has_more).unwrap_or(false);
                    let badge_txt = if more { format!("{}+", count) } else { format!("{}", count) };
                    ui.label(egui::RichText::new(badge_txt).font(font_small()).color(COLOR_TEXT_DIM));
                }

                if codicon_icon_button(ui, Codicon::Close, 11.0, "Close search (Esc)").clicked() {
                    self.graph_search_open = false;
                    if !self.search_query.is_empty() {
                        self.search_query.clear();
                        self.refresh_state();
                    }
                }
            });
        });
    }

    fn open_conflict_file(&mut self, mut file: FileChange) {
        match new_conflict_editor(&self.repo_root, &file.path, self.config.conflicts_auto_resolve) {
            Ok(mut editor) => {
                editor.external_tool =
                    effective_merge_tool(&self.config.merge_tool_command).map(|command| merge_tool_name(&command));
                file.status = "C".to_string();
                self.inspector_state.selected_file = Some(file.clone());
                self.inspector_state.is_working_tree = true;
                self.inspector_state.is_staged = false;
                self.inspector_state.diff_content = None;
                self.inspector_state.diff_selection.clear();
                self.inspector_state.conflict_editor = Some(editor);
                self.inspector_state.selected_files.clear();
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

    fn run_git_action_async<F>(&mut self, label: &'static str, action: F)
    where
        F: FnOnce(String) -> Result<(), String> + Send + 'static,
    {
        if self.git_action_running {
            self.set_status("A Git operation is already running");
            return;
        }
        self.redo_available = false;

        self.git_action_running = true;
        self.set_status(format!("{}…", label));
        let tx = self.git_action_tx.clone();
        let root = self.repo_root.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("ctrlgit-git-action".into())
            .spawn(move || {
                let result = action(root).map_err(|error| error.to_string());
                let _ = tx.send((label.to_string(), result));
            })
        {
            self.git_action_running = false;
            self.set_status(format!("Could not start {}: {}", label, error));
        }
    }

    /// Loads a file's diff on a worker thread so a click never blocks the window on git. With
    /// `show_loading` the panel shows a spinner until it arrives; otherwise (background
    /// refreshes) the current diff stays on screen and is replaced in place.
    fn request_file_diff(&mut self, source: DiffSource, file: &FileChange, show_loading: bool) {
        self.diff_request_id += 1;
        let id = self.diff_request_id;
        if let Some(diff) = cached_file_diff(&self.repo_root, &source, &file.path) {
            // Seen before or prefetched: it shows on the next frame, without a spinner.
            self.diff_loading = false;
            let root = self.repo_root.clone();
            let _ = self.diff_tx.send((id, root, file.path.clone(), Ok(diff)));
            self.repaint.request_repaint();
            return;
        }
        if show_loading {
            self.diff_loading = true;
            self.inspector_state.diff_content = Some(String::new());
        }
        let tx = self.diff_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let path = file.path.clone();
        let status = file.status.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-diff".into())
            .spawn(move || {
                let result =
                    get_file_diff(&root, &source, &path, &status).map_err(|e| e.to_string());
                let _ = tx.send((id, root, path, result));
                repaint.request_repaint();
            });
        if spawned.is_err() {
            self.diff_loading = false;
        }
    }

    /// Queues a local Git job on the serial worker. The window stays responsive; the status bar
    /// shows `label…` until it finishes, then the repository is refreshed.
    fn queue_local_job<F>(&mut self, label: &str, follow_up: Option<JobFollowUp>, job: F)
    where
        F: FnOnce(&str) -> Result<String, String> + Send + 'static,
    {
        self.local_jobs_pending += 1;
        self.redo_available = false;
        self.set_status(format!("{label}…"));
        if self
            .local_job_tx
            .send((self.repo_root.clone(), Box::new(job), follow_up))
            .is_err()
        {
            self.local_jobs_pending -= 1;
            self.set_status(format!("Could not start {label}"));
        }
    }

    /// Runs what a successful local job asks for.
    fn after_local_job(&mut self, follow_up: JobFollowUp) {
        match follow_up {
            JobFollowUp::Checkout { target } => self.update_submodules_after_checkout(&target),
            JobFollowUp::DeleteBranch { .. } => {}
            JobFollowUp::Undone => self.redo_available = true,
            JobFollowUp::ReloadDiff { file, source } => {
                let still_selected = self
                    .inspector_state
                    .selected_file
                    .as_ref()
                    .is_some_and(|selected| selected.path == file.path);
                if still_selected {
                    self.inspector_state.diff_selection.clear();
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
            let _ = self.commit_detail_tx.send((id, root, hash.to_string(), Ok(Some(detail))));
            self.repaint.request_repaint();
            return;
        }
        self.commit_detail_loading = Some(hash.to_string());
        let tx = self.commit_detail_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let hash = hash.to_string();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-commit-detail".into())
            .spawn(move || {
                let result = get_commit_detail(&root, &hash).map_err(|e| e.to_string());
                let _ = tx.send((id, root, hash, result));
                repaint.request_repaint();
            });
        if spawned.is_err() {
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
        let mut tasks: Vec<PrefetchTask> =
            detail.files.iter().take(FIRST_FILES).map(file_task).collect();
        if let Some(repo) = self.repo_state.as_ref()
            && let Some(index) = repo.rows.iter().position(|row| row.hash == detail.hash)
        {
            let neighbours = [index + 1, index.wrapping_sub(1), index + 2, index.wrapping_sub(2)];
            tasks.extend(neighbours.iter().filter_map(|&i| repo.rows.get(i)).map(|row| {
                PrefetchTask::CommitDetail {
                    hash: row.hash.clone(),
                }
            }));
        }
        tasks.extend(
            detail
                .files
                .iter()
                .skip(FIRST_FILES)
                .take(MAX_FILES - FIRST_FILES)
                .map(file_task),
        );
        prefetch(&self.repo_root, tasks);
    }

    /// Opens the first changed file of the commit shown in the inspector.
    fn open_first_commit_file(&mut self) {
        let Some(detail) = self.commit_detail.as_ref() else {
            return;
        };
        let Some(first) = detail.files.first().cloned() else {
            return;
        };
        let source = DiffSource::Commit {
            hash: detail.hash.clone(),
            parent: detail.parents.first().cloned(),
        };
        self.inspector_state.selected_file = Some(first.clone());
        self.request_file_diff(source, &first, true);
    }

    /// Recreates a local tag that exists only on `remote`, in the background (network).
    fn restore_remote_tag(&mut self, remote: String, tag: String) {
        self.run_git_action_async("Restore tag", move |root| {
            fetch_remote_tag(&root, &remote, &tag).map_err(|e| e.to_string())
        });
    }

    pub fn open_editor_file(&mut self, path: String) {
        self.active_tab = AppTab::Graph;
        self.inspector_state.conflict_editor = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.diff_blame_active = false;
        self.diff_blame_result = None;
        self.editor_file_path = Some(path.clone());
        match get_file_content(&self.repo_root, &path) {
            Ok(content) => self.editor_file_content = Some(content),
            Err(e) => self.editor_file_content = Some(format!("Error reading file: {}", e)),
        }
        self.editor_blame_result = None;
        if self.editor_blame_active {
            self.request_blame(BlameTarget::Editor, path);
        }
    }

    /// Runs `git blame` on a worker thread: on a long history it takes seconds, and the view
    /// shows its loading state meanwhile instead of freezing the window.
    fn request_blame(&mut self, target: BlameTarget, path: String) {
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
                let result = get_file_blame_with(&root, &path, ignore_whitespace_and_moves)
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

    /// Starts reading the files changed between the Compare tab's two revisions; their diffs
    /// follow as the view asks for them.
    fn start_compare(&mut self) {
        self.compare_last_key = Some((self.compare_base.clone(), self.compare_target.clone()));
        self.compare_epoch += 1;
        self.compare_files_loading = true;
        self.compare_diff_cache.clear();
        self.compare_diff_pending.clear();
        self.compare_diff_wanted.clear();
        let epoch = self.compare_epoch;
        let tx = self.compare_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let (base, target) = (self.compare_base.clone(), self.compare_target.clone());
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-compare".into())
            .spawn(move || {
                let result = get_compare_files(&root, &base, &target).map_err(|e| e.to_string());
                let _ = tx.send(CompareMessage::Files {
                    epoch,
                    root,
                    result,
                });
                repaint.request_repaint();
            });
        if spawned.is_err() {
            self.compare_files_loading = false;
        }
    }

    /// Reads, on one worker thread and in order, the Compare diffs the view asked for that are
    /// neither shown nor already being read.
    fn request_compare_diffs(&mut self) {
        let mut paths = std::mem::take(&mut self.compare_diff_wanted);
        paths.retain(|path| {
            !self.compare_diff_cache.contains_key(path) && self.compare_diff_pending.insert(path.clone())
        });
        if paths.is_empty() {
            return;
        }
        let epoch = self.compare_epoch;
        let tx = self.compare_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let (base, target) = (self.compare_base.clone(), self.compare_target.clone());
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-compare-diff".into())
            .spawn({
                let paths = paths.clone();
                move || {
                    for path in paths {
                        let diff = get_compare_file_diff(&root, &base, &target, &path)
                            .unwrap_or_default();
                        let message = CompareMessage::Diff {
                            epoch,
                            root: root.clone(),
                            path,
                            diff,
                        };
                        if tx.send(message).is_err() {
                            break;
                        }
                        repaint.request_repaint();
                    }
                }
            });
        if spawned.is_err() {
            for path in &paths {
                self.compare_diff_pending.remove(path);
            }
        }
    }

    fn receive_compare(&mut self, message: CompareMessage) {
        match message {
            CompareMessage::Files {
                epoch,
                root,
                result,
            } => {
                if epoch != self.compare_epoch || root != self.repo_root {
                    return;
                }
                self.compare_files_loading = false;
                self.compare_tree_cache = None;
                self.compare_collapsed_files.clear();
                self.compare_stream_files.clear();
                match result {
                    Ok(files) => {
                        self.compare_files = files;
                        self.compare_selected_file = self.compare_files.first().cloned();
                        self.compare_stream_files
                            .extend(self.compare_files.iter().take(15).map(|f| f.path.clone()));
                        self.compare_diff_wanted.extend(self.compare_stream_files.iter().cloned());
                    }
                    Err(e) => {
                        self.set_status(format!("Compare failed: {}", e));
                        self.compare_files.clear();
                        self.compare_selected_file = None;
                        self.compare_diff = None;
                    }
                }
            }
            CompareMessage::Diff {
                epoch,
                root,
                path,
                diff,
            } => {
                if epoch != self.compare_epoch || root != self.repo_root {
                    return;
                }
                self.compare_diff_pending.remove(&path);
                self.compare_diff_cache.insert(path, diff);
            }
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

    /// Follows "Collapse unchanged regions": diffs read from now on use the new context, and
    /// the ones on screen are read again.
    fn apply_diff_context_setting(&mut self) {
        let collapse = self.config.flow_diff_collapse_unchanged;
        if collapse == self.diff_collapse_unchanged {
            return;
        }
        self.diff_collapse_unchanged = collapse;
        set_collapse_unchanged(collapse);
        self.compare_diff_cache.clear();
        self.compare_diff_pending.clear();
        self.compare_epoch += 1;
        self.compare_diff_wanted.extend(self.compare_stream_files.iter().cloned());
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
            DiffSource::Commit {
                hash: detail.hash.clone(),
                parent: detail.parents.first().cloned(),
            }
        } else {
            return;
        };
        self.inspector_state.diff_selection.clear();
        self.request_file_diff(source, &file, false);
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
        if !self.config.blame_enabled {
            self.editor_blame_active = false;
            self.diff_blame_active = false;
            return;
        }
        if self.editor_blame_active
            && let Some(path) = self.editor_file_path.clone()
        {
            self.request_blame(BlameTarget::Editor, path);
        } else if self.diff_blame_active
            && let Some(file) = self.inspector_state.selected_file.clone()
        {
            self.request_blame(BlameTarget::Diff, file.path);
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

    pub fn refresh_state(&mut self) {
        self.refresh_state_with_status(true);
    }

    fn refresh_state_with_status(&mut self, announce: bool) {
        self.start_refresh(announce, true);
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

        let scope = self.solo_branch.as_ref().map(|b| Scope::Refs {
            refs: vec![format!("refs/heads/{}", b)],
        });
        let filter = if !self.search_query.trim().is_empty() {
            Some(Filter::Message {
                query: self.search_query.trim().to_string(),
            })
        } else {
            None
        };

        std::thread::Builder::new()
            .name("ctrlgit-bg-refresh".into())
            .spawn(move || {
                let res = refresh_repo_state(
                    &root,
                    limit,
                    filter.as_ref(),
                    scope.as_ref(),
                    &config,
                    cursor.as_ref(),
                );
                let _ = tx.send((epoch, root, res.ok(), announce));
            })
            .ok();
    }

    /// Starts a background `git fetch --all --prune` when the configured interval elapsed.
    fn maybe_start_auto_fetch(&mut self, ctx: &egui::Context) {
        let minutes = self.config.auto_fetch_interval_minutes;
        if minutes == 0
            || self.auto_fetch_running
            || self.git_action_running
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
        let tx = self.auto_fetch_tx.clone();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-auto-fetch".into())
            .spawn(move || {
                let result = fetch_in_background(&root).map_err(|error| error.to_string());
                let _ = tx.send((root, result));
                ctx.request_repaint();
            });
        if spawned.is_err() {
            self.auto_fetch_running = false;
        }
    }

    fn refresh_selected_working_diff(&mut self, repo: &RepoState) -> Option<String> {
        if !self.inspector_state.is_working_tree || self.inspector_state.conflict_editor.is_some() {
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
            self.inspector_state.selected_files.clear();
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
        self.refresh_epoch = self.refresh_epoch.wrapping_add(1);
        self.is_refreshing = false;
        self.refresh_state();
    }

    pub fn open_repository(&mut self, path: String) {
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
                    .chain(self.config.repo_groups.iter().flat_map(|group| group.repos.iter()))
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

        // Keep the repository being left, unfiltered and at the default depth, for a quick return.
        let initial_limit = self.config.initial_load_commits as usize;
        let previous_state = self.repo_state.take();
        let previous_cursor = self.refresh_cursor.take();
        if let (Some(state), Some(cursor)) = (previous_state, previous_cursor) {
            let unfiltered = self.search_query.trim().is_empty() && self.solo_branch.is_none();
            if unfiltered && self.commit_limit == initial_limit && self.repo_root != path {
                self.repo_cache.retain(|cached| cached.root != self.repo_root);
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

        self.repo_root = path.clone();
        self.rebase_editor = None;
        self.last_periodic_refresh = Instant::now();
        self.solo_branch = None; // a branch filter from another repository would hide everything
        self.redo_available = false;
        self.selected_hashes.clear();
        self.commit_detail = None;
        self.multi_commit_detail = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.inspector_state.conflict_editor = None;
        self.inspector_state.diff_selection.clear();
        self.compare_diff_cache.clear();
        self.compare_files.clear();
        self.compare_diff = None;
        self.compare_epoch += 1;
        self.compare_files_loading = false;
        self.compare_diff_pending.clear();
        self.editor_file_path = None;
        self.editor_file_content = None;
        self.editor_blame_result = None;
        self.diff_blame_result = None;
        self.sidebar_state.cached_tree = None;
        self.sidebar_state.repo_files.clear();
        self.sidebar_state.expanded_folders.clear();
        self.graph_state.invalidate_cache();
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

        if let Some(cached) = cached {
            // Show the last known state at once, then revalidate it: the cursor's fingerprints
            // rebuild history if refs moved while the repository was not shown, and re-read the
            // working tree and submodules otherwise.
            self.repo_state = Some(cached.state);
            self.refresh_cursor = Some(cached.cursor);
            self.is_refreshing = false;
            self.refresh_incremental();
        } else {
            let root = path.clone();
            let limit = self.commit_limit;
            let config = self.config.clone();
            let refresh_tx = self.refresh_tx.clone();

            std::thread::Builder::new()
                .name("ctrlgit-bg-refresh".into())
                .spawn(move || {
                    let res = refresh_repo_state(&root, limit, None, None, &config, None);
                    let _ = refresh_tx.send((epoch, root, res.ok(), true));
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
    fn handle_branch_action(&mut self, ctx: &egui::Context, action: BranchAction) {
        match action {
            BranchAction::Checkout(name) => self.checkout_branch(&name),
            BranchAction::Pull => {
                let action = self.configured_pull_action();
                self.run_git_action_async("Pull", move |root| {
                    pull(&root, Some(&action)).map_err(|e| e.to_string())
                });
            }
            BranchAction::Push => {
                self.run_git_action_async("Push", |root| push(&root, None).map_err(|e| e.to_string()));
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
                        .map(|_| format!("Rebased onto '{name}'. The remote branch may need a force push."))
                        .map_err(|e| format!("Rebase failed: {e}"))
                });
            }
            BranchAction::CreateBranchPrompt(at) => {
                self.prompt_modal = Some(PromptModal::CreateBranch { at, name: String::new() });
            }
            BranchAction::CreateTagPrompt(at) => {
                self.prompt_modal = Some(PromptModal::CreateTag { at, name: String::new() });
            }
            BranchAction::Solo(branch) => {
                self.solo_branch = Some(branch);
                self.refresh_state();
            }
            BranchAction::ExitSolo => {
                self.solo_branch = None;
                self.refresh_state();
            }
            BranchAction::RenamePrompt(old) => {
                self.prompt_modal = Some(PromptModal::RenameBranch { old, new: String::new() });
            }
            BranchAction::CopyName(name) => {
                ctx.copy_text(name.clone());
                self.set_status(format!("Copied branch name: {name}"));
            }
            BranchAction::Delete(name) => self.delete_local_branch(name),
            BranchAction::ForceDeletePrompt(name) => {
                self.prompt_modal = Some(PromptModal::DeleteBranchConfirm { name, unmerged: true });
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
        let current = self.repo_state.as_ref().and_then(|repo| repo.branch.clone());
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
                        checkout(root, &into, false, false)
                            .map_err(|e| format!("Could not check out '{into}': {e}"))?;
                    }
                    merge(root, &source)
                        .map(|_| format!("Merged '{source}' into '{into}'"))
                        .map_err(|e| format!("Merge into '{into}' failed: {e}"))
                });
            }
            DropAction::Rebase { branch, onto } => {
                self.queue_local_job(&label, None, move |root| {
                    rebase(root, &onto, Some(&branch))
                        .map(|_| format!("Rebased '{branch}' onto '{onto}'"))
                        .map_err(|e| format!("Rebase failed: {e}"))
                });
            }
        }
    }

    /// Deletes a local branch, asking before discarding unmerged commits.
    fn delete_local_branch(&mut self, name: String) {
        let is_current = self.repo_state.as_ref().and_then(|r| r.branch.as_deref()) == Some(name.as_str());
        if is_current {
            self.set_status(format!(
                "Cannot delete current checked-out branch '{}'. Switch to another branch first.",
                name
            ));
            return;
        }
        if let Some(QueuedJob { label, follow_up, job }) = delete_branch_job(&name) {
            self.queue_local_job(&label, follow_up, job);
        }
    }

    pub fn checkout_branch(&mut self, branch_or_ref: &str) {
        let target = branch_or_ref.to_string();
        let job_target = target.clone();
        self.queue_local_job(
            &format!("Checking out '{}'", target),
            Some(JobFollowUp::Checkout { target }),
            move |root| {
                checkout(root, &job_target, false, false)
                    .map(|_| format!("Checked out '{}'", job_target))
                    .map_err(|e| format!("Checkout failed: {}", e))
            },
        );
    }

    /// Starts `git submodule update` in the background after a checkout, if configured.
    fn update_submodules_after_checkout(&mut self, target: &str) {
        let has_submodules = self
            .repo_state
            .as_ref()
            .is_some_and(|r| !r.submodules.is_empty())
            || std::path::Path::new(&self.repo_root)
                .join(".gitmodules")
                .exists();
        if !has_submodules || !self.config.submodules_update_on_checkout {
            return;
        }
        self.set_status(format!(
            "Checked out '{}' (updating submodules in background...)",
            target
        ));
        let recurse_sub = self.config.submodules_recurse;
        let root = self.repo_root.clone();
        let tx = self.watcher_tx.clone();
        std::thread::Builder::new()
            .name("submodule-bg-update".into())
            .spawn(move || {
                let mut args = vec!["submodule", "update", "--init"];
                if recurse_sub {
                    args.push("--recursive");
                }
                match git_exec(&root, &args) {
                    // Trigger a watcher refresh to update submodules in the UI.
                    Ok(_) => {
                        let _ = tx.send("submodules_updated".to_string());
                    }
                    Err(e) => log::warn!("Submodule background update failed: {}", e),
                }
            })
            .ok();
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
                if let Some(stash) = repo.stashes.iter().find(|s| s.hash == hash) {
                    if let Some(ref p) = stash.parent_hash {
                        if repo.rows.iter().any(|r| {
                            r.hash == *p || r.hash.starts_with(p) || p.starts_with(&r.hash)
                        }) {
                            self.graph_state.scroll_to_hash = Some(p.clone());
                            return;
                        }
                    }
                }

                if repo.has_more {
                    let needed_count = match git_exec(
                        &self.repo_root,
                        &["rev-list", "--count", "--all", &format!("^{}", hash)],
                    ) {
                        Ok(out) => out.trim().parse::<usize>().unwrap_or(1000) + 150,
                        Err(_) => 1000,
                    };
                    self.commit_limit = self.commit_limit.max(needed_count);
                    self.refresh_state();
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
                    let base = if let Some(parent) = oldest_row.parents.first() {
                        parent.clone()
                    } else {
                        format!("{}^", oldest_row.hash)
                    };

                    let oldest = oldest_row.hash.clone();
                    self.multi_commit_detail = Some(MultiCommitDetail {
                        count: self.selected_hashes.len(),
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
        ctrlgit_core::git::inproc::set_enabled(self.config.git_in_process_reads);
        // The Settings page and the diff toolbar both change the diff style.
        self.inspector_state.diff_mode = diff_mode_of(&self.config.diff_style);
        self.apply_blame_settings();
        self.apply_diff_context_setting();
        crate::theme::set_editor_settings(self.config.editor_font_size, self.config.editor_tab_size);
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
        while let Ok(_changed_path) = self.watcher_rx.try_recv() {
            should_refresh = true;
        }
        if should_refresh {
            self.refresh_incremental();
        }

        self.maybe_start_auto_fetch(ctx);
        while let Ok((path, result)) = self.merge_tool_rx.try_recv() {
            self.finish_merge_tool(path, result);
        }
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
            if root != self.repo_root {
                continue;
            }
            match (result, follow_up) {
                (Err(message), Some(JobFollowUp::DeleteBranch { name }))
                    if message.contains("not fully merged") =>
                {
                    self.prompt_modal = Some(PromptModal::DeleteBranchConfirm { name, unmerged: true });
                }
                (Ok(message), follow_up) => {
                    self.set_status(message);
                    if let Some(follow_up) = follow_up {
                        self.after_local_job(follow_up);
                    }
                }
                (Err(message), _) => self.set_status(message),
            }
            // One refresh once the queue drains, not one per queued click.
            if self.local_jobs_pending == 0 {
                self.status_after_refresh = self.status_message.as_ref().map(|(m, _)| m.clone());
                self.refresh_state();
            }
            ctx.request_repaint();
        }

        while let Ok((id, root, hash, result)) = self.commit_detail_rx.try_recv() {
            if id != self.commit_detail_request_id {
                continue;
            }
            self.commit_detail_loading = None;
            let still_selected = self.selected_hashes.len() == 1 && self.selected_hashes.contains(&hash);
            if root != self.repo_root || !still_selected {
                self.open_first_file_on_detail = false;
                continue;
            }
            match result {
                Ok(detail) => {
                    self.commit_detail = detail;
                    self.multi_commit_detail = None;
                    self.prefetch_around_commit();
                    if std::mem::take(&mut self.open_first_file_on_detail) {
                        self.open_first_commit_file();
                    }
                }
                Err(error) => {
                    self.open_first_file_on_detail = false;
                    self.set_status(format!("Could not load commit {}: {}", &hash[..7.min(hash.len())], error));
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
            }
            ctx.request_repaint();
        }

        while let Ok(message) = self.compare_rx.try_recv() {
            self.receive_compare(message);
            ctx.request_repaint();
        }
        self.request_compare_diffs();

        while let Ok(message) = self.blame_rx.try_recv() {
            self.receive_blame(message);
            ctx.request_repaint();
        }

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
                Ok(diff) if close_if_empty && diff.trim().is_empty() => {
                    self.inspector_state.selected_file = None;
                    self.inspector_state.diff_content = None;
                }
                Ok(diff) => self.inspector_state.diff_content = Some(diff),
                Err(error) => {
                    self.inspector_state.diff_content = Some(String::new());
                    self.set_status(format!("Could not load the diff of {}: {}", path, error));
                }
            }
            ctx.request_repaint();
        }

        while let Ok((epoch, root, result, announce)) = self.refresh_rx.try_recv() {
            if epoch != self.refresh_epoch || root != self.repo_root {
                continue;
            }
            self.is_refreshing = false;
            let maybe_state = match result {
                Some((RefreshOutcome::Full(state), cursor)) => {
                    self.refresh_cursor = Some(cursor);
                    Some(*state)
                }
                Some((RefreshOutcome::Working(snapshot), cursor)) => {
                    if let Some(mut repo) = self.repo_state.take() {
                        repo.apply_working(snapshot);
                        self.refresh_cursor = Some(cursor);
                        let selected_diff_error = self.refresh_selected_working_diff(&repo);
                        self.repo_state = Some(repo);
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
                let has_filter = !self.search_query.trim().is_empty();
                let first_match = if has_filter {
                    new_state.rows.first().map(|r| r.hash.clone())
                } else {
                    None
                };
                let selected_diff_error = self.refresh_selected_working_diff(&new_state);
                self.repo_state = Some(new_state);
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

        while let Ok((label, result)) = self.git_action_rx.try_recv() {
            self.git_action_running = false;
            // Discard any repository snapshot started while the Git action was
            // in progress, then start a fresh one from the completed state.
            let status = match result {
                Ok(()) => Some(format!("{} completed", label)),
                Err(error) if label == "Push" && is_push_rejection(&error) => {
                    let branch = self
                        .repo_state
                        .as_ref()
                        .and_then(|repo| repo.branch.clone())
                        .unwrap_or_else(|| "HEAD".to_string());
                    self.prompt_modal = Some(PromptModal::ForcePushConfirm {
                        branch,
                        reason: "Push rejected by remote (remote has commits not present locally). Force push confirmation required:".to_string(),
                    });
                    None
                }
                Err(_error)
                    if label == "Continue rebase"
                        && get_unresolved_conflict_paths(&self.repo_root)
                            .is_ok_and(|paths| !paths.is_empty()) =>
                {
                    Some(
                        "Rebase paused at conflicts in the next commit; resolve them and continue"
                            .to_string(),
                    )
                }
                Err(error) => Some(format!("{} failed: {}", label, error)),
            };
            self.status_after_refresh = status;
            self.refresh_after_git_action();
            ctx.request_repaint();
        }

        while let Ok(path) = self.folder_pick_rx.try_recv() {
            if path.is_dir() {
                self.open_repository(path.to_string_lossy().to_string());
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
            self.clone_repo_modal.set_destination_dir(path);
            ctx.request_repaint();
        }

        while let Ok((res, target_path)) = self.clone_res_rx.try_recv() {
            self.clone_repo_modal.is_cloning = false;
            match res {
                Ok(msg) => {
                    self.clone_repo_modal.is_open = false;
                    self.set_status(msg);
                    self.open_repository(target_path);
                }
                Err(err) => {
                    self.clone_repo_modal.error_msg = Some(err.clone());
                    self.set_status(format!("Clone failed: {}", err));
                }
            }
            ctx.request_repaint();
        }

        if self.pending_full_refresh && !self.is_refreshing {
            self.refresh_state_with_status(false);
        }

        if self.git_action_running
            || self.is_refreshing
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
        let mut next_open_repo = None;

        // Keyboard Shortcuts
        if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && i.modifiers.shift
                && i.key_pressed(egui::Key::O)
        }) {
            let default_dir = self.default_clone_dir();
            self.clone_repo_modal.open(default_dir);
            // The Settings default, as it is now (the modal outlives a change to it).
            self.clone_repo_modal.recurse_submodules = self.config.clone_recurse_submodules;
        } else if ui
            .input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::O))
        {
            self.open_repo_modal
                .open(Some(PathBuf::from(&self.repo_root)));
        }
        if ui.input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::F)) {
            self.graph_search_open = true;
            self.graph_search_focus = true;
            self.active_tab = AppTab::Graph;
            self.inspector_state.selected_file = None;
            self.inspector_state.diff_content = None;
            self.editor_file_path = None;
        }
        let redo_keys = ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && ((i.modifiers.shift && i.key_pressed(egui::Key::Z)) || i.key_pressed(egui::Key::Y))
        });
        if redo_keys {
            self.run_redo();
        } else if ui.input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Z)) {
            self.run_undo();
        }
        if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && (i.key_pressed(egui::Key::Backtick) || i.key_pressed(egui::Key::J))
        }) {
            self.console_state.is_open = !self.console_state.is_open;
        }
        if ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && i.modifiers.shift
                && i.key_pressed(egui::Key::B)
        }) {
            self.config.show_sidebar = !self.config.show_sidebar;
            let _ = ctrlgit_core::config::save_config(&self.config);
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
        let return_to_parent_key = ui.input(|i| {
            i.modifiers.alt
                && (i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::ArrowLeft))
        });
        if return_to_parent_key {
            if let Some(parent) = self
                .repo_state
                .as_ref()
                .and_then(|r| r.parent_repo.as_ref())
            {
                next_open_repo = Some(parent.root.clone());
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::F5)) {
            self.refresh_state();
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.active_tab == AppTab::Settings {
                self.active_tab = AppTab::Graph;
            } else if self.clone_repo_modal.is_open && !self.clone_repo_modal.is_cloning {
                self.clone_repo_modal.close();
            } else if self.open_repo_modal.is_open {
                self.open_repo_modal.close();
            } else if self.prompt_modal.is_some() {
                self.prompt_modal = None;
            } else if self.console_state.is_open {
                self.console_state.is_open = false;
            } else if self.graph_search_open {
                self.graph_search_open = false;
                if !self.search_query.is_empty() {
                    self.search_query.clear();
                    self.refresh_state();
                }
            } else if self.inspector_state.selected_file.is_some() {
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                self.diff_blame_active = false;
                self.diff_blame_result = None;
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
        egui::Panel::top("top_menu").show(ui, |ui| {
            let avail_w = ui.available_width();

            // Only the panel toggles live on the right; tools are in the action bar above the graph.
            let needed_right_w: f32 = 26.0 * 2.0 + 4.0;
            let right_need_w = needed_right_w.min((avail_w * 0.88).max(180.0));

            // Primary tabs are centred on the graph area, i.e. between the sidebar and the inspector.
            let sidebar_w = if self.active_tab == AppTab::Settings || self.config.show_sidebar {
                self.config.sidebar_width.clamp(140.0, 600.0)
            } else {
                0.0
            };
            // Compare keeps the Graph anchor so switching between them doesn't shift the tabs.
            let inspector_w = if matches!(self.active_tab, AppTab::Graph | AppTab::Compare)
                && self.config.show_inspector
            {
                self.config.inspector_width.clamp(200.0, 750.0)
            } else {
                0.0
            };
            let graph_center_x = (sidebar_w + (avail_w - inspector_w)) * 0.5;
            let tabs_w = self.primary_tabs_width(ui);
            let gap = ui.spacing().item_spacing.x;
            let max_left_w = (avail_w - tabs_w - gap * 2.0 - right_need_w).max(0.0);
            let min_left_w = 160.0_f32.min(max_left_w); // keep File / Repository reachable
            let left_w = (graph_center_x - gap - tabs_w * 0.5)
                .max(min_left_w)
                .min(max_left_w);

            let zone_ltr = egui::Layout::left_to_right(egui::Align::Center);
            let zone_rtl = egui::Layout::right_to_left(egui::Align::Center);
            ui.horizontal(|ui| {
                let (bar_rect, _) = ui.allocate_exact_size(vec2(avail_w, 24.0), Sense::hover());
                let left_rect = Rect::from_min_size(bar_rect.min, vec2(left_w, 24.0));
                let tabs_rect = Rect::from_min_size(
                    pos2(left_rect.right() + gap, bar_rect.top()),
                    vec2(tabs_w, 24.0),
                );
                let right_rect = Rect::from_min_max(
                    pos2(tabs_rect.right() + gap, bar_rect.top()),
                    bar_rect.right_bottom(),
                );
                top_bar_zone(ui, left_rect, zone_ltr, |ui| {
                    ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));

                    egui::MenuBar::new().ui(ui, |ui| {
                        ui.menu_button("File", |ui| {
                            if ui.button("Open Repository... (Ctrl+O)").clicked() {
                                self.open_repo_modal.open(Some(PathBuf::from(&self.repo_root)));
                                ui.close();
                            }
                            if ui.button("Clone Repository... (Ctrl+Shift+O)").clicked() {
                                let default_dir = self.default_clone_dir();
                                self.clone_repo_modal.open(default_dir);
                                // The Settings default, as it is now (the modal outlives a change to it).
                                self.clone_repo_modal.recurse_submodules = self.config.clone_recurse_submodules;
                                ui.close();
                            }
                            if self.active_tab == AppTab::Settings {
                                if ui.button("Exit Settings (Esc)").clicked() {
                                    self.active_tab = AppTab::Graph;
                                    ui.close();
                                }
                            } else {
                                if ui.button("Settings (Ctrl+,)").clicked() {
                                    self.active_tab = AppTab::Settings;
                                    ui.close();
                                }
                            }
                            ui.separator();
                            if ui.button("Quit").clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });

                        ui.menu_button("Repository", |ui| {
                            if let Some(parent) = self.repo_state.as_ref().and_then(|r| r.parent_repo.as_ref()) {
                                let parent_root = parent.root.clone();
                                if ui.button(format!("↖ Return to Main Repo ({}) (Alt+Up)", parent.name)).clicked() {
                                    next_open_repo = Some(parent_root);
                                    ui.close();
                                }
                                ui.separator();
                            }
                            if ui.button("Open Repository... (Ctrl+O)").clicked() {
                                self.open_repo_modal.open(Some(PathBuf::from(&self.repo_root)));
                                ui.close();
                            }
                            if ui.button("Clone Repository... (Ctrl+Shift+O)").clicked() {
                                let default_dir = self.default_clone_dir();
                                self.clone_repo_modal.open(default_dir);
                                // The Settings default, as it is now (the modal outlives a change to it).
                                self.clone_repo_modal.recurse_submodules = self.config.clone_recurse_submodules;
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Fetch All Remotes").clicked() {
                                self.run_git_action_async("Fetch all remotes", |root| fetch(&root).map_err(|e| e.to_string()));
                                ui.close();
                            }
                            if ui.button("Pull").clicked() {
                                let action = self.configured_pull_action();
                                self.run_git_action_async("Pull", move |root| pull(&root, Some(&action)).map_err(|e| e.to_string()));
                                ui.close();
                            }
                            if ui.button("Push").clicked() {
                                self.run_git_action_async("Push", |root| push(&root, None).map_err(|e| e.to_string()));
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Refresh (F5)").clicked() {
                                self.refresh_state();
                                ui.close();
                            }
                        });
                    });

                    ui.separator();

                    if left_w >= 300.0 {
                        // Hide breadcrumbs first on narrow toolbars so the primary tabs stay reachable.
                        let repo_name = self
                            .repo_state
                            .as_ref()
                            .map(|r| r.name.as_str())
                            .unwrap_or("CtrlGit");
                        let current_branch = self
                            .repo_state
                            .as_ref()
                            .and_then(|r| r.branch.as_deref())
                            .unwrap_or("HEAD");

                        if let Some(parent) =
                            self.repo_state.as_ref().and_then(|r| r.parent_repo.as_ref())
                        {
                            let parent_root = parent.root.clone();
                            let parent_btn = ui.add(
                                egui::Button::new(
                                    egui::RichText::new(format!("↖ {}", parent.name))
                                        .font(font_small())
                                        .color(COLOR_WARNING)
                                        .strong(),
                                )
                                .fill(COLOR_WARNING.linear_multiply(0.15))
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    COLOR_WARNING.linear_multiply(0.4),
                                )),
                            );
                            if parent_btn
                                .on_hover_text(format!(
                                    "Return to main repository: {}\nPath: {} (Alt+Up or Alt+Left)",
                                    parent.name, parent.root
                                ))
                                .clicked()
                            {
                                next_open_repo = Some(parent_root);
                            }
                            ui.label(
                                egui::RichText::new("›")
                                    .font(font_small())
                                    .color(COLOR_TEXT_MUTED),
                            );
                        }

                        if left_w >= 260.0 {
                            let (r_ic, _) =
                                ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                            paint_codicon(ui.painter(), r_ic, Codicon::Folder, COLOR_ACCENT_CYAN);
                            if left_w >= 390.0 {
                                ui.label(
                                    egui::RichText::new("repository:")
                                        .font(font_small())
                                        .color(COLOR_TEXT_DIM),
                                );
                            }
                            let repo_btn = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(repo_name)
                                        .font(font_small())
                                        .strong()
                                        .color(COLOR_TEXT_BRIGHT),
                                )
                                .sense(Sense::click()),
                            );
                            if repo_btn
                                .on_hover_text("Open repository manager / switcher")
                                .clicked()
                            {
                                self.sidebar_state.show_repo_manager =
                                    !self.sidebar_state.show_repo_manager;
                            }

                            if left_w >= 340.0 {
                                ui.label(
                                    egui::RichText::new("›")
                                        .font(font_small())
                                        .color(COLOR_TEXT_MUTED),
                                );
                                let (b_ic, _) =
                                    ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                                paint_codicon(
                                    ui.painter(),
                                    b_ic,
                                    Codicon::Check,
                                    COLOR_ACCENT_GREEN,
                                );
                                if left_w >= 440.0 {
                                    ui.label(
                                        egui::RichText::new("branch:")
                                            .font(font_small())
                                            .color(COLOR_TEXT_DIM),
                                    );
                                }
                                ui.label(
                                    egui::RichText::new(current_branch)
                                        .font(font_small())
                                        .strong()
                                        .color(COLOR_ACCENT_GREEN),
                                );
                            }

                            ui.separator();
                        }
                    }

                });

                // Centre Zone: Primary tabs (Graph, Compare, Changes), centred on the graph area
                top_bar_zone(ui, tabs_rect, zone_ltr, |ui| {
                    self.render_primary_tabs(ui)
                });

                // Right Zone: panel toggles only; tools sit in the action bar above the graph.
                top_bar_zone(ui, right_rect, zone_rtl, |ui| {
                    ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                    if self.active_tab != AppTab::Settings {
                        let is_insp = self.config.show_inspector;
                        let insp_tt = if is_insp { "Hide Inspector Panel (Ctrl+B)" } else { "Show Inspector Panel (Ctrl+B)" };
                        if codicon_icon_toggle_button(ui, Codicon::LayoutSidebarRight, 14.0, is_insp, insp_tt).clicked() {
                            self.config.show_inspector = !self.config.show_inspector;
                            let _ = ctrlgit_core::config::save_config(&self.config);
                        }

                        let is_sb = self.config.show_sidebar;
                        let sb_tt = if is_sb { "Hide Left Sidebar (Ctrl+Shift+B)" } else { "Show Left Sidebar (Ctrl+Shift+B)" };
                        if codicon_icon_toggle_button(ui, Codicon::LayoutSidebarLeft, 14.0, is_sb, sb_tt).clicked() {
                            self.config.show_sidebar = !self.config.show_sidebar;
                            let _ = ctrlgit_core::config::save_config(&self.config);
                        }
                    }
                });

            });

        });

        // Solo Mode Banner
        if self.active_tab != AppTab::Settings {
            if let Some(ref solo) = self.solo_branch {
                let solo_name = solo.clone();
                egui::Panel::top("solo_banner")
                    .frame(
                        egui::Frame::new()
                            .fill(COLOR_ACCENT_CYAN.linear_multiply(0.14))
                            .stroke(Stroke::new(1.0, COLOR_ACCENT_CYAN.linear_multiply(0.6)))
                            .inner_margin(egui::Margin::symmetric(10, 6)),
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("🎯 Solo Mode")
                                    .strong()
                                    .color(COLOR_ACCENT_CYAN),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!("Showing only the history of '{}'", solo_name))
                                        .color(COLOR_TEXT_PRIMARY),
                                )
                                .truncate(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let exit = ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("✕ Show All Branches")
                                                .strong()
                                                .color(egui::Color32::BLACK),
                                        )
                                        .fill(COLOR_ACCENT_CYAN)
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(0.0, 24.0)),
                                    )
                                    .on_hover_text("Exit solo mode and show every branch in the graph");
                                if exit.clicked() {
                                    self.solo_branch = None;
                                    self.refresh_state();
                                }
                            });
                        });
                    });
            }
        }

        // Git Bisect Banner
        enum BisectBannerAction {
            Good,
            Bad,
            Abort,
        }
        let mut bisect_action = None;

        if self.active_tab != AppTab::Settings {
            if let Some(ref repo) = self.repo_state {
                if let Some(ref bisect) = repo.bisect {
                    egui::Panel::top("bisect_banner").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("🔀 Git Bisect Active")
                                    .strong()
                                    .color(COLOR_WARNING),
                            );
                            if let Some(ref bad) = bisect.bad {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Bad: {}",
                                        &bad[..7.min(bad.len())]
                                    ))
                                    .font(font_small())
                                    .color(COLOR_DANGER),
                                );
                            }
                            if !bisect.good.is_empty() {
                                let good_str = bisect
                                    .good
                                    .iter()
                                    .map(|g| &g[..7.min(g.len())])
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                ui.label(
                                    egui::RichText::new(format!("Good: {}", good_str))
                                        .font(font_small())
                                        .color(COLOR_SUCCESS),
                                );
                            }
                            if let Some(steps) = bisect.suspects {
                                ui.label(
                                    egui::RichText::new(format!("(~{} steps left)", steps))
                                        .font(font_small())
                                        .color(COLOR_TEXT_MUTED),
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("⏹ Abort Bisect").clicked() {
                                        bisect_action = Some(BisectBannerAction::Abort);
                                    }
                                    if ui.button("✗ Mark Bad").clicked() {
                                        bisect_action = Some(BisectBannerAction::Bad);
                                    }
                                    if ui.button("✓ Mark Good").clicked() {
                                        bisect_action = Some(BisectBannerAction::Good);
                                    }
                                },
                            );
                        });
                    });
                }
            }
        }

        if let Some(act) = bisect_action {
            match act {
                BisectBannerAction::Abort => self.queue_local_job("Aborting bisect", None, |root| {
                    let _ = bisect_reset(root);
                    Ok("Bisect aborted".into())
                }),
                BisectBannerAction::Bad => self.queue_local_job("Marking bad", None, |root| {
                    let _ = bisect_bad(root, None);
                    Ok("Marked commit as bad".into())
                }),
                BisectBannerAction::Good => self.queue_local_job("Marking good", None, |root| {
                    let _ = bisect_good(root, None);
                    Ok("Marked commit as good".into())
                }),
            }
        }

        // Bottom Status Bar (3 distinct non-overlapping zones: Left Repo info, Center Notification badge, Right Tools)
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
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
                    .filter(|operation| matches!(*operation, "merge" | "rebase"))
                    .map(str::to_string);
                let editor_name = if self.config.editor_command.trim().is_empty() {
                    "code".to_string()
                } else {
                    self.config.editor_command.trim().to_string()
                };
                let has_status_msg = self.status_message.as_ref().map_or(false, |(_, time)| time.elapsed() < Duration::from_secs(5));

                // 1. Calculate space for Right Tools (Console, Terminal, Editor)
                let mut tools_w = 0.0;
                tools_w += (console_label.len() as f32 * 7.0 + 26.0) + 16.0;
                tools_w += if is_very_narrow { 32.0 } else { 74.0 + 16.0 } + 8.0;
                if has_editor {
                    tools_w += if is_very_narrow { 32.0 } else { editor_name.len() as f32 * 7.0 + 26.0 + 16.0 } + 8.0;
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
                ui.allocate_ui_with_layout(vec2(left_w, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                    // The branch's room is set aside first, up to half the zone; a long path is
                    // then shortened into what is left instead of squeezing the branch to nothing.
                    let branch = self.repo_state.as_ref().and_then(|state| state.branch.as_deref());
                    let branch_room = match branch {
                        Some(branch) if left_w >= 160.0 => {
                            (crate::fit::text_width(ui, branch, font_small()) + 40.0).min(left_w * 0.5)
                        }
                        _ => 0.0,
                    };
                    ui.allocate_ui_with_layout(
                        vec2((left_w - branch_room).max(10.0), 20.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.add(egui::Label::new(egui::RichText::new(&self.repo_root).font(font_small()).color(COLOR_TEXT_DIM)).truncate());
                        },
                    );

                    if left_w >= 160.0 {
                        if let Some(ref state) = self.repo_state {
                            if let Some(ref branch) = state.branch {
                                ui.separator();
                                let (icon_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                                paint_codicon(ui.painter(), icon_rect, Codicon::GitBranch, COLOR_SUCCESS);
                                ui.add(egui::Label::new(egui::RichText::new(branch).font(font_small()).color(COLOR_SUCCESS).strong()).truncate());
                            }
                            if left_w >= 280.0 {
                                if let Some(ref parent) = state.parent_repo {
                                    ui.separator();
                                    let (icon_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                                    paint_codicon(ui.painter(), icon_rect, Codicon::Folder, COLOR_WARNING);
                                    let parent_lbl = ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(format!("↖ Submodule of {}", parent.name))
                                                .font(font_small())
                                                .color(COLOR_WARNING)
                                                .strong(),
                                        )
                                        .sense(Sense::click()),
                                    );
                                    if parent_lbl.on_hover_text(format!("Click to return to main repository: {} (Alt+Up or Alt+Left)", parent.name)).clicked() {
                                        next_open_repo = Some(parent.root.clone());
                                    }
                                }
                            }
                        }
                    }
                });

                // Zone B: Center Notification Badge (Dedicated isolated rect, no overlap with repo root or tools)
                if has_status_msg {
                    if let Some((ref msg, _)) = self.status_message {
                        ui.allocate_ui_with_layout(vec2(badge_w, 20.0), egui::Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
                            ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                            egui::Frame::new()
                                .fill(egui::Color32::from_rgb(26, 35, 48))
                                .stroke(Stroke::new(1.0, COLOR_ACCENT.linear_multiply(0.4)))
                                .corner_radius(CornerRadius::same(3))
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                                        let (ic_rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                        paint_codicon(ui.painter(), ic_rect, Codicon::Info, COLOR_INFO);
                                        ui.add(egui::Label::new(
                                            egui::RichText::new(msg)
                                                .font(font_small())
                                                .color(COLOR_INFO)
                                                .strong(),
                                        ).truncate());
                                    });
                                });
                        });
                    }
                }

                // Zone C: Right Tools (Console, Terminal, Editor)
                let right_alloc_w = ui.available_width();
                ui.allocate_ui_with_layout(vec2(right_alloc_w, 20.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));

                    // Console Drawer Toggle Button in Status Bar
                    let console_btn = ui.add(
                        egui::Button::new(
                            egui::RichText::new(&console_label)
                                .font(font_small())
                                .color(if err_count > 0 { COLOR_DANGER } else if is_open { COLOR_TEXT_BRIGHT } else { COLOR_TEXT_MUTED })
                                .strong(),
                        )
                        .fill(if is_open { COLOR_BG_SELECTED } else { egui::Color32::TRANSPARENT }),
                    );
                    if console_btn.on_hover_text("Toggle Git Console & Diagnostics (Ctrl+` or Ctrl+J)").clicked() {
                        self.console_state.is_open = !self.console_state.is_open;
                    }

                    let (icon_rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                    paint_codicon(ui.painter(), icon_rect, Codicon::Terminal, if is_open { COLOR_ACCENT } else { COLOR_TEXT_MUTED });

                    ui.separator();

                    // Generic System Terminal Button
                    let term_btn = if is_very_narrow {
                        codicon_icon_button(ui, Codicon::Terminal, 12.0, "Open System Terminal at repository root")
                    } else {
                        let btn = ui.add(
                            egui::Button::new(
                                egui::RichText::new("Terminal")
                                    .font(font_small())
                                    .color(COLOR_TEXT_MUTED)
                                    .strong(),
                            )
                            .fill(egui::Color32::TRANSPARENT),
                        );
                        let (t_icon_rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        paint_codicon(ui.painter(), t_icon_rect, Codicon::Terminal, COLOR_TEXT_MUTED);
                        btn
                    };
                    if term_btn.on_hover_text("Open System Terminal at repository root").clicked() {
                        if let Err(e) = open_terminal(&self.repo_root) {
                            self.set_status(format!("Failed to open terminal: {}", e));
                        }
                    }

                    if has_editor {
                        ui.separator();
                        let ed_btn = if is_very_narrow {
                            codicon_icon_button(ui, Codicon::Code, 12.0, &format!("Open in {}", editor_name))
                        } else {
                            let btn = ui.add(
                                egui::Button::new(
                                    egui::RichText::new(&editor_name)
                                        .font(font_small())
                                        .color(COLOR_TEXT_MUTED)
                                        .strong(),
                                )
                                .fill(egui::Color32::TRANSPARENT),
                            );
                            let (ed_icon_rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                            paint_codicon(ui.painter(), ed_icon_rect, Codicon::Code, COLOR_TEXT_MUTED);
                            btn
                        };
                        if ed_btn.on_hover_text(format!("Open in {}", editor_name)).clicked() {
                            if let Err(e) = ctrlgit_core::open_in_editor(&self.repo_root, &self.config.editor_command) {
                                self.set_status(format!("Failed to open editor: {}", e));
                            } else {
                                self.set_status(format!("Opened in {}", editor_name));
                            }
                        }
                    }
                });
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
        if self.active_tab == AppTab::Settings || self.config.show_sidebar {
            let sb_width = self.config.sidebar_width.clamp(140.0, 600.0);
            let sidebar_response = egui::Panel::left("sidebar_panel")
                .exact_size(sb_width)
                .resizable(false)
                .show_separator_line(true)
                .show(ui, |ui| {
                if self.active_tab == AppTab::Settings {
                    render_settings_sidebar(ui, &mut self.settings_state, &mut self.config);
                } else if let Some(ref repo) = self.repo_state {
                    if let Some(action) = render_sidebar(ui, &mut self.sidebar_state, repo, &mut self.config) {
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
                                self.prompt_modal = Some(PromptModal::CreateBranch { at, name: String::new() });
                            }
                            SidebarAction::CreateTagPrompt(at) => {
                                self.prompt_modal = Some(PromptModal::CreateTag { at, name: String::new() });
                            }
                            SidebarAction::SoloBranch(branch) => {
                                self.solo_branch = Some(branch);
                                self.refresh_state();
                            }
                            SidebarAction::DeleteRemoteBranch(name) => {
                                self.queue_local_job(&format!("Deleting remote branch '{name}'"), None, move |root| {
                                    delete_remote_branch(root, &name)
                                        .map(|_| format!("Deleted remote branch '{name}' from origin"))
                                        .map_err(|e| format!("Failed to delete remote branch '{name}': {e}"))
                                });
                            }
                            SidebarAction::CheckoutTag(hash) => {
                                self.inspector_state.selected_file = None;
                                self.inspector_state.diff_content = None;
                                self.select_commit(hash);
                                self.active_tab = AppTab::Graph;
                            }
                            SidebarAction::Branch(action) => {
                                self.handle_branch_action(ui.ctx(), action);
                            }
                            SidebarAction::FetchRemoteTag { remote, tag } => {
                                self.restore_remote_tag(remote, tag);
                            }
                            SidebarAction::DeleteRemoteTagPrompt(tag) => {
                                self.prompt_modal = Some(PromptModal::DeleteRemoteTagConfirm { tag });
                            }
                            SidebarAction::DeleteTag(name) => {
                                self.queue_local_job(&format!("Deleting tag '{name}'"), None, move |root| {
                                    delete_tag(root, &name)
                                        .map(|_| format!("Deleted tag '{name}'"))
                                        .map_err(|e| format!("Failed to delete tag '{name}': {e}"))
                                });
                            }
                            SidebarAction::PushTag(name) => {
                                self.queue_local_job(&format!("Pushing tag '{name}'"), None, move |root| {
                                    push_tag(root, &name)
                                        .map(|_| format!("Pushed tag '{name}'"))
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
                            SidebarAction::OpenSubmodule(full_path) => {
                                let sub_git = std::path::Path::new(&full_path).join(".git");
                                if !sub_git.exists() {
                                    self.set_status("Initializing submodule...");
                                    let rel_str = std::path::Path::new(&full_path)
                                        .strip_prefix(&self.repo_root)
                                        .map(|r| r.to_string_lossy().to_string())
                                        .unwrap_or_else(|_| full_path.clone());
                                    let _ = update_submodules(&self.repo_root, Some(&[rel_str]), true);
                                }
                                if std::path::Path::new(&full_path).join(".git").exists() {
                                    next_open_repo = Some(full_path);
                                } else {
                                    self.set_status(format!("Submodule is not initialized or failed to clone: {}", full_path));
                                }
                            }
                            SidebarAction::OpenParentRepo(parent_root) => {
                                next_open_repo = Some(parent_root);
                            }
                            SidebarAction::RevealPath(path) => {
                                match open::that_detached(&path) {
                                    Ok(()) => self.set_status(format!("Opened '{}' in file manager", path)),
                                    Err(e) => self.set_status(format!("Could not reveal '{}' in file manager: {}", path, e)),
                                }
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
                                    let ed_name = if self.config.editor_command.trim().is_empty() { "editor" } else { self.config.editor_command.trim() };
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
                                        .map(|_| format!("Rebased onto '{branch}'. Remote branch may require force-push."))
                                        .map_err(|e| format!("Rebase failed: {e}"))
                                });
                            }
                            SidebarAction::FastForward(target) => {
                                self.queue_local_job(&format!("Fast-forwarding to '{target}'"), None, move |root| {
                                    fast_forward(root, &target)
                                        .map(|_| format!("Fast-forwarded to '{target}'"))
                                        .map_err(|e| format!("Fast-forward failed: {e}"))
                                });
                            }
                            SidebarAction::CopyBranchName(name) => {
                                ui.ctx().copy_text(name.clone());
                                self.set_status(format!("Copied branch name: {}", name));
                            }
                            SidebarAction::CopyTagName(name) => {
                                ui.ctx().copy_text(name.clone());
                                self.set_status(format!("Copied tag name: {}", name));
                            }
                            SidebarAction::ApplyStash(r) => {
                                self.run_git_action_async("Apply stash", move |root| stash_apply(&root, &r).map_err(|e| e.to_string()));
                            }
                            SidebarAction::PopStash(r) => {
                                self.run_git_action_async("Pop stash", move |root| stash_pop(&root, &r).map_err(|e| e.to_string()));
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
                                });
                            }
                            SidebarAction::OpenRepo(path) => {
                                next_open_repo = Some(path);
                            }
                            SidebarAction::AddRepoPrompt => {
                                spawn_safe_folder_dialog(self.folder_pick_tx.clone(), Some(PathBuf::from(&self.repo_root)));
                            }
                            SidebarAction::CloneRepoPrompt => {
                                let default_dir = self.default_clone_dir();
                                self.clone_repo_modal.open(default_dir);
                                // The Settings default, as it is now (the modal outlives a change to it).
                                self.clone_repo_modal.recurse_submodules = self.config.clone_recurse_submodules;
                            }
                            SidebarAction::OpenWorktree(path) => {
                                next_open_repo = Some(path);
                            }
                            SidebarAction::AddWorktreePrompt => {
                                self.prompt_modal = Some(PromptModal::AddWorktree {
                                    path: String::new(),
                                    branch: String::new(),
                                    create_branch: false,
                                });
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
                        }
                    }
                } else if self.is_refreshing {
                    ui.vertical_centered(|ui| {
                        ui.add_space(30.0);
                        ui.spinner();
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("Loading repository...").color(COLOR_TEXT_DIM));
                    });
                } else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(30.0);
                        ui.label(egui::RichText::new("No repository opened").color(COLOR_TEXT_DIM));
                        ui.horizontal(|ui| {
                            if ui.button("Open Folder...").clicked() {
                                self.open_repo_modal.open(Some(PathBuf::from(&self.repo_root)));
                            }
                            if ui.button("Clone Repository...").clicked() {
                                let default_dir = self.default_clone_dir();
                                self.clone_repo_modal.open(default_dir);
                                // The Settings default, as it is now (the modal outlives a change to it).
                                self.clone_repo_modal.recurse_submodules = self.config.clone_recurse_submodules;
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
                    Stroke::new(2.0, COLOR_ACCENT),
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
                if self.config.show_inspector {
                    let insp_width = self.config.inspector_width.clamp(200.0, 750.0);
                    let insp_response = egui::Panel::right("inspector_panel")
                        .exact_size(insp_width)
                        .resizable(false)
                        .show_separator_line(true)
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
                                                    DiffSource::Commit {
                                                        hash: d.hash.clone(),
                                                        parent: d.parents.first().cloned(),
                                                    }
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
                                        InspectorAction::ContinueOperation { kind, message } => {
                                            self.continue_operation(kind, message);
                                        }
                                        InspectorAction::AbortOperation(operation) => {
                                            self.prompt_modal = Some(PromptModal::AbortOperationConfirm { operation });
                                        }
                                        InspectorAction::MarkResolved(paths) => {
                                            self.mark_conflicts_resolved(paths);
                                        }
                                        InspectorAction::StageFiles(paths) => {
                                            self.queue_local_job("Staging", None, move |root| {
                                                stage_files(root, &paths)
                                                    .map(|_| format!("Staged {} file(s)", paths.len()))
                                                    .map_err(|e| format!("Stage failed: {}", e))
                                            });
                                        }
                                        InspectorAction::UnstageFiles(paths) => {
                                            self.queue_local_job("Unstaging", None, move |root| {
                                                unstage_files(root, &paths)
                                                    .map(|_| format!("Unstaged {} file(s)", paths.len()))
                                                    .map_err(|e| format!("Unstage failed: {}", e))
                                            });
                                        }
                                        InspectorAction::DiscardFiles(paths) => {
                                            self.request_destructive(DestructiveAction::DiscardFiles(paths));
                                        }
                                        InspectorAction::DiscardAll => {
                                            self.request_destructive(DestructiveAction::DiscardAll);
                                        }
                                        InspectorAction::Commit { message, amend } => {
                                            // Queued behind any staging still running, so it
                                            // commits exactly what was staged before the click.
                                            self.queue_local_job("Committing", None, move |root| {
                                                commit_changes(root, &message, amend)
                                                    .map(|_| "Changes committed".to_string())
                                                    .map_err(|e| format!("Commit failed: {}", e))
                                            });
                                        }
                                        InspectorAction::RewordCommitPrompt { hash } => {
                                            self.open_reword_prompt(hash);
                                        }
                                        InspectorAction::SelectCommit(hash) => {
                                            self.graph_state.scroll_to_hash = Some(hash.clone());
                                            self.select_commit_in_graph(hash);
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
                            Stroke::new(2.0, COLOR_ACCENT),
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
                    if let Some(editor) = self.rebase_editor.as_mut() {
                        match render_rebase_editor(ui, editor) {
                            Some(RebaseEditorAction::Start) => self.start_rebase_editor(),
                            Some(RebaseEditorAction::Cancel) => self.rebase_editor = None,
                            None => {}
                        }
                        return;
                    }
                    self.render_git_action_toolbar(ui);
                    ui.add_space(6.0);
                    if let (Some(file), Some(editor)) = (
                        self.inspector_state.selected_file.clone(),
                        self.inspector_state.conflict_editor.as_mut(),
                    ) {
                        let mut close_conflict = false;
                        let conflict_action = render_conflict_merge(ui, editor);

                        if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                            close_conflict = true;
                        }
                        match conflict_action {
                            Some(ConflictMergeAction::OpenExternal) => {
                                self.launch_merge_tool(ui.ctx(), file.path.clone());
                            }
                            Some(ConflictMergeAction::Close) => close_conflict = true,
                            Some(ConflictMergeAction::UseSide(side)) => {
                                let use_current = side == Side::Current;
                                match resolve_conflict_with_side(
                                    &self.repo_root,
                                    &file.path,
                                    use_current,
                                ) {
                                    Ok(()) => {
                                        self.refresh_state();
                                        self.set_status(format!(
                                            "Used {} version for '{}'",
                                            if use_current { "current" } else { "incoming" },
                                            file.path
                                        ));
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
                        ui.vertical(|ui| {
                            // Center-Stage Diff Top Bar (tabbed editor)
                            let total_w = ui.available_width();
                            let is_working_tree = self.inspector_state.is_working_tree;
                            let is_staged = self.inspector_state.is_staged;
                            let sel_count = self.inspector_state.diff_selection.selected_lines.len();
                            let has_selection = is_working_tree && sel_count > 0;
                            let right_w: f32 = (if has_selection { 540.0_f32 } else { 210.0_f32 }).min((total_w - 120.0).max(210.0));
                            let left_w = (total_w - right_w - 10.0).max(60.0);

                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(vec2(left_w, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    if render_tab_item(ui, false, Codicon::GitCommit, "Graph (Esc)", None) {
                                        close_diff = true;
                                    }

                                    let status_color = match file.status.as_str() {
                                        "C" => egui::Color32::from_rgb(100, 230, 222),
                                        "A" => COLOR_SUCCESS,
                                        "D" => COLOR_DANGER,
                                        "M" => COLOR_WARNING,
                                        "R" => COLOR_ACCENT_PURPLE,
                                        _ => COLOR_TEXT_MUTED,
                                    };
                                    let (b_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                    ui.painter().rect_filled(b_rect, CornerRadius::same(3), status_color.linear_multiply(0.2));
                                    ui.painter().rect_stroke(b_rect, CornerRadius::same(3), Stroke::new(1.0, status_color), egui::epaint::StrokeKind::Inside);
                                    ui.painter().text(b_rect.center(), Align2::CENTER_CENTER, &file.status, font_small(), status_color);

                                    ui.add(egui::Label::new(egui::RichText::new(&file.path).font(font_heading()).strong()).truncate());
                                });

                                ui.allocate_ui_with_layout(vec2(right_w, 26.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if codicon_icon_button(ui, Codicon::Close, 14.0, "Close diff (Esc)").clicked() {
                                        close_diff = true;
                                    }
                                    ui.separator();
                                    let is_split = self.inspector_state.diff_mode == DiffMode::SideBySide;
                                    let is_unified = self.inspector_state.diff_mode == DiffMode::Unified;
                                    if codicon_icon_toggle_button(ui, Codicon::DiffSplit, 14.0, is_split, "Side-by-Side Diff").clicked() {
                                        self.set_diff_mode(DiffMode::SideBySide);
                                    }
                                    if codicon_icon_toggle_button(ui, Codicon::DiffUnified, 14.0, is_unified, "Unified Diff").clicked() {
                                        self.set_diff_mode(DiffMode::Unified);
                                    }
                                    ui.separator();
                                    // Hidden when blame is turned off in Settings.
                                    if self.config.blame_enabled {
                                        let is_blame = self.diff_blame_active;
                                        if codicon_icon_toggle_button(ui, Codicon::Search, 14.0, is_blame, "Toggle Git Blame").clicked() {
                                            self.diff_blame_active = !self.diff_blame_active;
                                            if self.diff_blame_active && self.diff_blame_result.is_none() {
                                                self.request_blame(BlameTarget::Diff, file.path.clone());
                                            }
                                        }
                                    }
                                    ui.label(egui::RichText::new(if self.diff_blame_active { "Blame" } else { "Diff:" }).font(font_small()).color(if self.diff_blame_active { COLOR_ACCENT_CYAN } else { COLOR_TEXT_DIM }));

                                    if has_selection {
                                        ui.separator();
                                        let clear_btn = egui::Button::new(
                                            egui::RichText::new("Clear (Esc)")
                                                .font(font_small())
                                                .color(COLOR_TEXT_SECONDARY),
                                        ).corner_radius(CornerRadius::same(3));
                                        if ui.add(clear_btn).clicked() {
                                            diff_action = Some(DiffAction::ClearSelection);
                                        }

                                        if is_staged {
                                            let unstage_btn = egui::Button::new(
                                                egui::RichText::new(format!("Unstage Selected ({})", sel_count))
                                                    .font(font_small())
                                                    .color(egui::Color32::WHITE),
                                            ).fill(egui::Color32::from_rgb(180, 110, 20)).corner_radius(CornerRadius::same(3));
                                            if ui.add(unstage_btn).clicked() {
                                                diff_action = Some(DiffAction::UnstageSelectedLines);
                                            }
                                        } else {
                                            let discard_btn = egui::Button::new(
                                                egui::RichText::new(format!("Discard Selected ({})", sel_count))
                                                    .font(font_small())
                                                    .color(egui::Color32::WHITE),
                                            ).fill(egui::Color32::from_rgb(180, 40, 40)).corner_radius(CornerRadius::same(3));
                                            if ui.add(discard_btn).clicked() {
                                                diff_action = Some(DiffAction::DiscardSelectedLines);
                                            }

                                            let stage_btn = egui::Button::new(
                                                egui::RichText::new(format!("Stage Selected ({})", sel_count))
                                                    .font(font_small())
                                                    .color(egui::Color32::WHITE),
                                            ).fill(egui::Color32::from_rgb(34, 134, 58)).corner_radius(CornerRadius::same(3));
                                            if ui.add(stage_btn).clicked() {
                                                diff_action = Some(DiffAction::StageSelectedLines);
                                            }
                                        }
                                    }
                                });
                            });
                            ui.separator();

                            // Diff Viewer Full Width/Height Body or Blame
                            if self.diff_blame_active {
                                if let Some(ref blame) = self.diff_blame_result {
                                    let heat = BlameHeat::from_config(&self.config);
                                    render_interactive_blame(ui, &file.path, blame, heat, &mut self.blame_jump_commit);
                                } else {
                                    ui.centered_and_justified(|ui| {
                                        ui.spinner();
                                    });
                                }
                            } else if self.diff_loading {
                                ui.centered_and_justified(|ui| {
                                    ui.spinner();
                                });
                            } else {
                                if let Some(act) = render_diff_viewer(
                                    ui,
                                    diff,
                                    &file.path,
                                    &mut self.inspector_state.diff_mode,
                                    &mut self.inspector_state.diff_selection,
                                    self.inspector_state.is_working_tree,
                                    self.inspector_state.is_staged,
                                ) {
                                    diff_action = Some(act);
                                }
                            }
                        });

                        if let Some(act) = diff_action {
                            match act {
                                DiffAction::ClearSelection => {
                                    self.inspector_state.diff_selection.clear();
                                }
                                DiffAction::StageSelectedLines => {
                                    let patch_opt = build_selected_patch(
                                        diff,
                                        &file.path,
                                        &self.inspector_state.diff_selection.selected_lines,
                                        SelectedPatchMode::Stage,
                                    );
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
                                    let patch_opt = build_selected_patch(
                                        diff,
                                        &file.path,
                                        &self.inspector_state.diff_selection.selected_lines,
                                        SelectedPatchMode::Discard,
                                    );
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
                                    let patch_opt = build_selected_patch(
                                        diff,
                                        &file.path,
                                        &self.inspector_state.diff_selection.selected_lines,
                                        SelectedPatchMode::Unstage,
                                    );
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
                            }
                        }

                        let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        let mouse_back = ui.input(|i| {
                            i.pointer.button_clicked(egui::PointerButton::Extra1)
                                || (i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft))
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

                        if esc_pressed {
                            if !self.inspector_state.diff_selection.selected_lines.is_empty() {
                                self.inspector_state.diff_selection.clear();
                            } else {
                                close_diff = true;
                            }
                        }
                        if mouse_back {
                            close_diff = true;
                        }

                        if close_diff {
                            self.inspector_state.selected_file = None;
                            self.inspector_state.diff_content = None;
                            self.inspector_state.diff_selection.clear();
                            self.diff_blame_active = false;
                            self.diff_blame_result = None;
                        }
                    } else if let (Some(file_path), Some(content)) = (&self.editor_file_path.clone(), &self.editor_file_content.clone()) {
                        let mut toggle_blame = false;
                        let mut close_editor = false;

                        let editor_back = ui.input(|i| {
                            i.pointer.button_clicked(egui::PointerButton::Extra1)
                                || i.key_pressed(egui::Key::Escape)
                                || (i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft))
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
                        );
                        if let Some(error) = external_open_error {
                            self.set_status(error);
                        }

                        if toggle_blame {
                            self.editor_blame_active = !self.editor_blame_active;
                            if self.editor_blame_active && self.editor_blame_result.is_none() {
                                self.request_blame(BlameTarget::Editor, file_path.clone());
                            }
                        }

                        if close_editor {
                            self.editor_file_path = None;
                            self.editor_file_content = None;
                            self.editor_blame_result = None;
                            self.editor_blame_active = false;
                        }
                    } else if let Some(ref repo) = self.repo_state {
                        let branch_colors = self.config.graph_branch_label_colors;

                        let keyboard = self.prompt_modal.is_none()
                            && !self.open_repo_modal.is_open
                            && !self.clone_repo_modal.is_open;
                        if let Some(action) = render_graph_canvas(
                            ui,
                            &mut self.graph_state,
                            repo,
                            &self.selected_hashes,
                            branch_colors,
                            keyboard,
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
                                    if let Some(start_idx) = self.graph_state.last_clicked_index {
                                        if let Some(end_idx) = repo.rows.iter().position(|r| r.hash == hash) {
                                            let (min, max) = (start_idx.min(end_idx), start_idx.max(end_idx));
                                            self.selected_hashes.clear();
                                            for idx in min..=max {
                                                if let Some(r) = repo.rows.get(idx) {
                                                    self.selected_hashes.insert(r.hash.clone());
                                                }
                                            }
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
                                    self.prompt_modal = Some(PromptModal::CreateTag { at: hash, name: String::new() });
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
                                    self.queue_local_job(&format!("Deleting remote branch '{name}'"), None, move |root| {
                                        delete_remote_branch(root, &name)
                                            .map(|_| format!("Deleted remote branch '{name}' from origin"))
                                            .map_err(|e| format!("Failed to delete remote branch '{name}': {e}"))
                                    });
                                }
                                GraphAction::DeleteTag(name) => {
                                    self.queue_local_job(&format!("Deleting tag '{name}'"), None, move |root| {
                                        delete_tag(root, &name)
                                            .map(|_| format!("Deleted tag '{name}'"))
                                            .map_err(|e| format!("Failed to delete tag '{name}': {e}"))
                                    });
                                }
                                GraphAction::DeleteRemoteTagPrompt(tag) => {
                                    self.prompt_modal = Some(PromptModal::DeleteRemoteTagConfirm { tag });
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
                                            .map(|_| format!("Pushed tag '{name}' to origin"))
                                            .map_err(|e| format!("Failed to push tag '{name}': {e}"))
                                    });
                                }
                                GraphAction::CopyBranchName(name) => {
                                    ui.ctx().copy_text(name.clone());
                                    self.set_status(format!("Copied branch '{}' to clipboard", name));
                                }
                                GraphAction::CopyTagName(name) => {
                                    ui.ctx().copy_text(name.clone());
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
                                GraphAction::CherryPick(hashes) => {
                                    self.open_cherry_pick_editor(&hashes);
                                }
                                GraphAction::RewordCommits(hashes) => {
                                    self.open_branch_rebase_editor(&hashes, true);
                                }
                                GraphAction::InteractiveRebase(hash) => {
                                    self.open_branch_rebase_editor(&[hash], false);
                                }
                                GraphAction::Revert(hashes) => {
                                    self.queue_local_job("Reverting", None, move |root| {
                                        revert_multiple(root, &hashes)
                                            .map(|_| format!("Reverted {} commit(s)", hashes.len()))
                                            .map_err(|e| format!("Revert failed: {e}"))
                                    });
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
                                GraphAction::BisectGood(hash) => {
                                    self.queue_local_job("Bisecting", None, move |root| {
                                        bisect_good(root, Some(&hash))
                                            .map(|_| format!("Marked {} as good", &hash[..7.min(hash.len())]))
                                            .map_err(|e| format!("Bisect good failed: {e}"))
                                    });
                                }
                                GraphAction::BisectBad(hash) => {
                                    self.queue_local_job("Bisecting", None, move |root| {
                                        bisect_bad(root, Some(&hash))
                                            .map(|_| format!("Marked {} as bad", &hash[..7.min(hash.len())]))
                                            .map_err(|e| format!("Bisect bad failed: {e}"))
                                    });
                                }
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
                                    if !self.is_refreshing && repo.has_more {
                                        self.commit_limit += 500;
                                        self.refresh_state();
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
                                ui.label(egui::RichText::new(format!("Loading {}...", repo_name)).font(font_heading()).color(COLOR_TEXT_DIM));
                            });
                        });
                    } else {
                        ui.centered_and_justified(|ui| {
                            ui.label(egui::RichText::new("Open a Git repository to start").font(font_heading()).color(COLOR_TEXT_DIM));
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
                // Branch / Commit Comparison View (Searchable Autocomplete & Diff)
                egui::CentralPanel::default().show(ui, |ui| {
                    let mut run_compare = false;

                    let current_key = (self.compare_base.clone(), self.compare_target.clone());
                    if self.compare_last_key.as_ref() != Some(&current_key) {
                        run_compare = true;
                    }

                    ui.vertical(|ui| {
                        // Compare Control Bar
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), 28.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new("From:")
                                            .font(font_small())
                                            .color(COLOR_TEXT_MUTED)
                                            .strong(),
                                    );
                                    if render_ref_picker(
                                        ui,
                                        "compare_base_picker",
                                        &mut self.compare_base,
                                        &mut self.compare_base_open,
                                        self.repo_state.as_ref(),
                                    ) {
                                        run_compare = true;
                                    }

                                    let swap_btn = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("⇄ Swap")
                                                .strong()
                                                .color(COLOR_TEXT_BRIGHT),
                                        )
                                        .fill(COLOR_BG_TERTIARY)
                                        .stroke(Stroke::new(1.0, COLOR_BORDER))
                                        .corner_radius(CornerRadius::same(3)),
                                    );
                                    if swap_btn.on_hover_text("Swap From and To").clicked() {
                                        std::mem::swap(
                                            &mut self.compare_base,
                                            &mut self.compare_target,
                                        );
                                        run_compare = true;
                                    }

                                    ui.label(
                                        egui::RichText::new("To:")
                                            .font(font_small())
                                            .color(COLOR_TEXT_MUTED)
                                            .strong(),
                                    );
                                    if render_ref_picker(
                                        ui,
                                        "compare_target_picker",
                                        &mut self.compare_target,
                                        &mut self.compare_target_open,
                                        self.repo_state.as_ref(),
                                    ) {
                                        run_compare = true;
                                    }

                                    let cmp_btn = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("🔍 Compare")
                                                .strong()
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(COLOR_BUTTON_VIOLET)
                                        .corner_radius(CornerRadius::same(3)),
                                    );
                                    if cmp_btn.clicked() {
                                        run_compare = true;
                                    }
                                },
                            );

                        });

                        ui.separator();

                        if run_compare {
                            self.start_compare();
                        }

                        // Comparison Body
                        if self.compare_files_loading {
                            ui.centered_and_justified(|ui| {
                                ui.spinner();
                            });
                        } else if self.compare_files.is_empty() {
                            ui.centered_and_justified(|ui| {
                                ui.vertical_centered(|ui| {
                                    let (icon_rect, _) =
                                        ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                                    paint_codicon(
                                        ui.painter(),
                                        icon_rect,
                                        Codicon::Check,
                                        COLOR_SUCCESS,
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "No differences between '{}' and '{}'",
                                            self.compare_base, self.compare_target
                                        ))
                                        .font(font_heading())
                                        .color(egui::Color32::WHITE),
                                    );
                                    ui.label(
                                        egui::RichText::new(
                                            "Both revisions are identical or have no file changes.",
                                        )
                                        .font(font_body())
                                        .color(COLOR_TEXT_MUTED),
                                    );
                                    ui.add_space(12.0);
                                    if codicon_button(ui, Codicon::GitCompare, "Run Comparison")
                                        .clicked()
                                    {
                                        run_compare = true;
                                    }
                                });
                            });
                        } else {
                            // Two-column layout: Center Consecutive Diffs | Splitter | Right Changed Files Panel
                            let total_h = ui.available_height();
                            let right_w = self.config.inspector_width.clamp(220.0, 600.0);
                            let center_w = (ui.available_width() - right_w - 6.0).max(100.0);

                            ui.horizontal(|ui| {
                                // Center Stage: Consecutive Diffs per File
                                ui.allocate_ui(vec2(center_w, total_h), |center_ui| {
                                    center_ui.vertical(|ui| {
                                        // Actions banner: buttons first, the count shortens in what is left.
                                        let showing = format!(
                                            "Showing {} of {} changed files",
                                            self.compare_stream_files.len(),
                                            self.compare_files.len()
                                        );
                                        crate::fit::row_with_trailing(
                                            ui,
                                            "compare_actions",
                                            150.0,
                                            |ui| {
                                                    let is_split = self.inspector_state.diff_mode
                                                        == DiffMode::SideBySide;
                                                    let is_unified = self.inspector_state.diff_mode
                                                        == DiffMode::Unified;
                                                    if codicon_icon_toggle_button(
                                                        ui,
                                                        Codicon::DiffSplit,
                                                        14.0,
                                                        is_split,
                                                        "Side-by-Side Diff",
                                                    )
                                                    .clicked()
                                                    {
                                                        self.set_diff_mode(DiffMode::SideBySide);
                                                    }
                                                    if codicon_icon_toggle_button(
                                                        ui,
                                                        Codicon::DiffUnified,
                                                        14.0,
                                                        is_unified,
                                                        "Unified Diff",
                                                    )
                                                    .clicked()
                                                    {
                                                        self.set_diff_mode(DiffMode::Unified);
                                                    }
                                                    ui.separator();
                                                    if ui
                                                        .button(
                                                            egui::RichText::new("Collapse All")
                                                                .font(font_small()),
                                                        )
                                                        .clicked()
                                                    {
                                                        for f in &self.compare_files {
                                                            self.compare_collapsed_files
                                                                .insert(f.path.clone());
                                                        }
                                                    }
                                                    if ui
                                                        .button(
                                                            egui::RichText::new("Expand All")
                                                                .font(font_small()),
                                                        )
                                                        .clicked()
                                                    {
                                                        self.compare_collapsed_files.clear();
                                                    }
                                                    if self.compare_stream_files.len()
                                                        < self.compare_files.len()
                                                    {
                                                        if ui
                                                            .button(
                                                                egui::RichText::new(
                                                                    "+ Load Next 25 Files",
                                                                )
                                                                .font(font_small()),
                                                            )
                                                            .clicked()
                                                        {
                                                            let next_files: Vec<String> = self
                                                                .compare_files
                                                                .iter()
                                                                .filter(|f| {
                                                                    !self
                                                                        .compare_stream_files
                                                                        .contains(&f.path)
                                                                })
                                                                .take(25)
                                                                .map(|f| f.path.clone())
                                                                .collect();
                                                            self.compare_stream_files
                                                                .extend(next_files);
                                                        }
                                                    }
                                            },
                                            |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(&showing)
                                                            .font(font_body())
                                                            .color(COLOR_TEXT_DIM),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );

                                        ui.separator();

                                        // Consecutive Diffs Scroll Area
                                        egui::ScrollArea::both()
                                            .id_salt("compare_consecutive_diffs_scroll")
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                let stream_list = self.compare_stream_files.clone();
                                                for file_path in &stream_list {
                                                    ui.push_id(file_path, |ui| {
                                                        let is_collapsed = self
                                                            .compare_collapsed_files
                                                            .contains(file_path);
                                                        let file_entry = self
                                                            .compare_files
                                                            .iter()
                                                            .find(|f| &f.path == file_path);
                                                        let status_str = file_entry
                                                            .map(|f| f.status.as_str())
                                                            .unwrap_or("M");
                                                        let status_color = match status_str {
                                                            "A" => COLOR_SUCCESS,
                                                            "D" => COLOR_DANGER,
                                                            "M" => COLOR_WARNING,
                                                            "R" => COLOR_ACCENT_CYAN,
                                                            _ => COLOR_TEXT_MUTED,
                                                        };

                                                        let header_h = 28.0;
                                                        let (h_rect, h_resp) = ui
                                                            .allocate_exact_size(
                                                                vec2(
                                                                    ui.available_width().max(640.0),
                                                                    header_h,
                                                                ),
                                                                Sense::click(),
                                                            );

                                                        if self.compare_scroll_to_file.as_deref()
                                                            == Some(file_path.as_str())
                                                        {
                                                            h_resp.scroll_to_me(Some(
                                                                egui::Align::TOP,
                                                            ));
                                                            self.compare_scroll_to_file = None;
                                                        }

                                                        let is_hov = h_resp.hovered();
                                                        let bg_color = if is_hov {
                                                            COLOR_BG_HOVER
                                                        } else {
                                                            COLOR_BG_TERTIARY
                                                        };

                                                        ui.painter().rect_filled(
                                                            h_rect,
                                                            CornerRadius::same(3),
                                                            bg_color,
                                                        );
                                                        ui.painter().rect_stroke(
                                                            h_rect,
                                                            CornerRadius::same(3),
                                                            Stroke::new(1.0, COLOR_BORDER),
                                                            egui::epaint::StrokeKind::Inside,
                                                        );

                                                        // Chevron toggle icon
                                                        let ic_r = Rect::from_min_size(
                                                            pos2(
                                                                h_rect.left() + 8.0,
                                                                h_rect.center().y - 6.0,
                                                            ),
                                                            vec2(12.0, 12.0),
                                                        );
                                                        paint_codicon(
                                                            ui.painter(),
                                                            ic_r,
                                                            if is_collapsed {
                                                                Codicon::ChevronRight
                                                            } else {
                                                                Codicon::ChevronDown
                                                            },
                                                            COLOR_TEXT_MUTED,
                                                        );

                                                        // Status badge
                                                        let b_r = Rect::from_min_size(
                                                            pos2(
                                                                h_rect.left() + 26.0,
                                                                h_rect.center().y - 8.0,
                                                            ),
                                                            vec2(16.0, 16.0),
                                                        );
                                                        ui.painter().rect_filled(
                                                            b_r,
                                                            CornerRadius::same(2),
                                                            status_color.linear_multiply(0.2),
                                                        );
                                                        ui.painter().rect_stroke(
                                                            b_r,
                                                            CornerRadius::same(2),
                                                            Stroke::new(1.0, status_color),
                                                            egui::epaint::StrokeKind::Inside,
                                                        );
                                                        ui.painter().text(
                                                            b_r.center(),
                                                            Align2::CENTER_CENTER,
                                                            status_str,
                                                            font_small(),
                                                            status_color,
                                                        );

                                                        // File path, shortened to the header's width
                                                        crate::fit::paint_elided(
                                                            ui.painter(),
                                                            pos2(
                                                                h_rect.left() + 48.0,
                                                                h_rect.center().y,
                                                            ),
                                                            egui::Align::Min,
                                                            file_path,
                                                            font_body(),
                                                            COLOR_TEXT_BRIGHT,
                                                            h_rect.right().min(ui.clip_rect().right())
                                                                - 8.0
                                                                - (h_rect.left() + 48.0),
                                                        );

                                                        if h_resp.clicked() {
                                                            if is_collapsed {
                                                                self.compare_collapsed_files
                                                                    .remove(file_path);
                                                            } else {
                                                                self.compare_collapsed_files
                                                                    .insert(file_path.clone());
                                                            }
                                                        }

                                                        if !is_collapsed {
                                                            if let Some(diff) = self
                                                                .compare_diff_cache
                                                                .get(file_path)
                                                            {
                                                                render_diff_content(
                                                                    ui,
                                                                    diff,
                                                                    file_path,
                                                                    self.inspector_state.diff_mode,
                                                                );
                                                            } else {
                                                                self.compare_diff_wanted
                                                                    .push(file_path.clone());
                                                                ui.add_space(6.0);
                                                                ui.spinner();
                                                            }
                                                            ui.add_space(14.0);
                                                        } else {
                                                            ui.add_space(4.0);
                                                        }
                                                    });
                                                }

                                                // Bottom batch loader
                                                if self.compare_stream_files.len()
                                                    < self.compare_files.len()
                                                {
                                                    ui.add_space(16.0);
                                                    ui.vertical_centered(|ui| {
                                                        let remaining = self.compare_files.len()
                                                            - self.compare_stream_files.len();
                                                        ui.label(
                                                            egui::RichText::new(format!(
                                                                "... and {} more changed files",
                                                                remaining
                                                            ))
                                                            .font(font_body())
                                                            .color(COLOR_TEXT_MUTED),
                                                        );
                                                        ui.add_space(6.0);
                                                        ui.horizontal(|ui| {
                                                            if ui
                                                                .button(format!(
                                                                    "Load Next {} Files",
                                                                    remaining.min(25)
                                                                ))
                                                                .clicked()
                                                            {
                                                                let next_files: Vec<String> = self
                                                                    .compare_files
                                                                    .iter()
                                                                    .filter(|f| {
                                                                        !self
                                                                            .compare_stream_files
                                                                            .contains(&f.path)
                                                                    })
                                                                    .take(25)
                                                                    .map(|f| f.path.clone())
                                                                    .collect();
                                                                self.compare_stream_files
                                                                    .extend(next_files);
                                                            }
                                                            if ui
                                                                .button(format!(
                                                                    "Load All Remaining ({})",
                                                                    remaining
                                                                ))
                                                                .clicked()
                                                            {
                                                                for f in &self.compare_files {
                                                                    if !self
                                                                        .compare_stream_files
                                                                        .contains(&f.path)
                                                                    {
                                                                        self.compare_stream_files
                                                                            .push(f.path.clone());
                                                                    }
                                                                }
                                                            }
                                                        });
                                                    });
                                                    ui.add_space(20.0);
                                                }
                                            });
                                    });
                                });

                                // Splitter handle between center diffs and right file list
                                let (sep_rect, sep_resp) = ui.allocate_exact_size(
                                    vec2(6.0, total_h),
                                    Sense::click_and_drag(),
                                );
                                if sep_resp.hovered() || sep_resp.dragged() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                                    ui.painter().line_segment(
                                        [
                                            pos2(sep_rect.center().x, sep_rect.top()),
                                            pos2(sep_rect.center().x, sep_rect.bottom()),
                                        ],
                                        Stroke::new(2.0, COLOR_ACCENT),
                                    );
                                } else {
                                    ui.painter().line_segment(
                                        [
                                            pos2(sep_rect.center().x, sep_rect.top()),
                                            pos2(sep_rect.center().x, sep_rect.bottom()),
                                        ],
                                        Stroke::new(1.0, COLOR_BORDER),
                                    );
                                }
                                if sep_resp.dragged() {
                                    let delta = sep_resp.drag_delta().x;
                                    self.config.inspector_width =
                                        (self.config.inspector_width - delta).clamp(220.0, 600.0);
                                }
                                if sep_resp.drag_stopped() {
                                    let _ = ctrlgit_core::config::save_config(&self.config);
                                }
                                if sep_resp.double_clicked() {
                                    self.config.inspector_width = 300.0;
                                    let _ = ctrlgit_core::config::save_config(&self.config);
                                }

                                // Right Column: Changed Files Toolbar
                                let actual_right_w = ui.available_width();
                                ui.allocate_ui(vec2(actual_right_w, total_h), |right_ui| {
                                    right_ui.vertical(|ui| {
                                        let filter_str =
                                            self.compare_files_filter.trim().to_lowercase();
                                        let filtered_indices: Vec<usize> = self
                                            .compare_files
                                            .iter()
                                            .enumerate()
                                            .filter(|(_, f)| {
                                                filter_str.is_empty()
                                                    || f.path.to_lowercase().contains(&filter_str)
                                            })
                                            .map(|(i, _)| i)
                                            .collect();

                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "Changed Files ({})",
                                                    self.compare_files.len()
                                                ))
                                                .font(font_body())
                                                .strong(),
                                            );
                                            if !filter_str.is_empty() {
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "({} matched)",
                                                        filtered_indices.len()
                                                    ))
                                                    .font(font_small())
                                                    .color(COLOR_TEXT_MUTED),
                                                );
                                            }
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let is_tree = self.inspector_state.tree_mode;
                                                    if codicon_icon_toggle_button(
                                                        ui,
                                                        Codicon::ListTree,
                                                        14.0,
                                                        is_tree,
                                                        "Tree View",
                                                    )
                                                    .clicked()
                                                    {
                                                        self.inspector_state.tree_mode = true;
                                                    }
                                                    if codicon_icon_toggle_button(
                                                        ui,
                                                        Codicon::ListFlat,
                                                        14.0,
                                                        !is_tree,
                                                        "Flat View",
                                                    )
                                                    .clicked()
                                                    {
                                                        self.inspector_state.tree_mode = false;
                                                    }
                                                },
                                            );
                                        });

                                        ui.add_space(4.0);
                                        ui.add(
                                            egui::TextEdit::singleline(
                                                &mut self.compare_files_filter,
                                            )
                                            .hint_text("Filter files...")
                                            .desired_width(ui.available_width()),
                                        );
                                        ui.add_space(4.0);
                                        ui.separator();

                                        let row_height = 24.0;
                                        let active_path = self
                                            .compare_selected_file
                                            .as_ref()
                                            .map(|f| f.path.clone());
                                        let mut file_to_select = None;

                                        if self.inspector_state.tree_mode {
                                            let tree_key =
                                                (self.compare_last_key.clone(), filter_str.clone());
                                            if self.compare_tree_cache.as_ref().map(|(k, _)| k)
                                                != Some(&tree_key)
                                            {
                                                let filtered_files: Vec<FileChange> =
                                                    filtered_indices
                                                        .iter()
                                                        .map(|&i| self.compare_files[i].clone())
                                                        .collect();
                                                self.compare_tree_cache = Some((
                                                    tree_key,
                                                    TreeNode::build_tree(&filtered_files),
                                                ));
                                            }
                                            egui::ScrollArea::vertical()
                                                .id_salt("compare_files_tree_scroll")
                                                .auto_shrink([false, false])
                                                .show(ui, |ui| {
                                                    if let Some((_, tree)) =
                                                        &self.compare_tree_cache
                                                    {
                                                        for node in tree.values() {
                                                            if let Some(f) = render_tree_node(
                                                                ui,
                                                                node,
                                                                active_path.as_deref(),
                                                            ) {
                                                                file_to_select = Some(f);
                                                            }
                                                        }
                                                    }
                                                });
                                        } else {
                                            egui::ScrollArea::vertical()
                                                .id_salt("compare_files_right_scroll")
                                                .show_rows(
                                                    ui,
                                                    row_height,
                                                    filtered_indices.len(),
                                                    |ui, row_range| {
                                                        for &idx in &filtered_indices[row_range] {
                                                            let f = &self.compare_files[idx];
                                                            let is_selected = active_path
                                                                .as_deref()
                                                                == Some(&f.path);
                                                            let (row_rect, resp) = ui
                                                                .allocate_exact_size(
                                                                    vec2(
                                                                        ui.available_width(),
                                                                        row_height,
                                                                    ),
                                                                    Sense::click(),
                                                                );
                                                            if is_selected {
                                                                ui.painter().rect_filled(
                                                                    row_rect,
                                                                    CornerRadius::same(2),
                                                                    COLOR_BG_SELECTED,
                                                                );
                                                            } else if resp.hovered() {
                                                                ui.painter().rect_filled(
                                                                    row_rect,
                                                                    CornerRadius::same(2),
                                                                    COLOR_BG_HOVER,
                                                                );
                                                                ui.ctx().set_cursor_icon(
                                                                    egui::CursorIcon::PointingHand,
                                                                );
                                                            }

                                                            let status_color =
                                                                match f.status.as_str() {
                                                                    "A" => COLOR_SUCCESS,
                                                                    "D" => COLOR_DANGER,
                                                                    "M" => COLOR_WARNING,
                                                                    "R" => COLOR_ACCENT_CYAN,
                                                                    _ => COLOR_TEXT_MUTED,
                                                                };
                                                            let b_rect = Rect::from_min_size(
                                                                pos2(
                                                                    row_rect.left() + 4.0,
                                                                    row_rect.center().y - 8.0,
                                                                ),
                                                                vec2(16.0, 16.0),
                                                            );
                                                            ui.painter().rect_filled(
                                                                b_rect,
                                                                CornerRadius::same(2),
                                                                status_color.linear_multiply(0.2),
                                                            );
                                                            ui.painter().rect_stroke(
                                                                b_rect,
                                                                CornerRadius::same(2),
                                                                Stroke::new(1.0, status_color),
                                                                egui::epaint::StrokeKind::Inside,
                                                            );
                                                            ui.painter().text(
                                                                b_rect.center(),
                                                                Align2::CENTER_CENTER,
                                                                &f.status,
                                                                font_small(),
                                                                status_color,
                                                            );

                                                            let text_clip =
                                                                ui.painter().with_clip_rect(
                                                                    Rect::from_min_max(
                                                                        pos2(
                                                                            row_rect.left() + 26.0,
                                                                            row_rect.top(),
                                                                        ),
                                                                        row_rect.max,
                                                                    ),
                                                                );
                                                            text_clip.text(
                                                                pos2(
                                                                    row_rect.left() + 26.0,
                                                                    row_rect.center().y,
                                                                ),
                                                                Align2::LEFT_CENTER,
                                                                &f.path,
                                                                font_small(),
                                                                if is_selected {
                                                                    egui::Color32::WHITE
                                                                } else {
                                                                    COLOR_TEXT_PRIMARY
                                                                },
                                                            );

                                                            if resp.clicked() {
                                                                file_to_select = Some(f.clone());
                                                            }
                                                        }
                                                    },
                                                );
                                        }

                                        if let Some(file) = file_to_select {
                                            self.compare_selected_file = Some(file.clone());
                                            if !self.compare_stream_files.contains(&file.path) {
                                                self.compare_stream_files.push(file.path.clone());
                                            }
                                            self.compare_collapsed_files.remove(&file.path);
                                            self.compare_scroll_to_file = Some(file.path.clone());
                                            self.compare_diff_wanted.push(file.path.clone());
                                            ui.ctx().request_repaint();
                                        }
                                    });
                                });
                            });
                        }
                    });
                });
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
            &mut run,
        );
        match run {
            Some(DialogRun::Job(QueuedJob { label, follow_up, job })) => {
                self.queue_local_job(&label, follow_up, job);
            }
            Some(DialogRun::Destructive(action)) => self.queue_destructive(action),
            None => {
                if let Some(msg) = msg {
                    self.set_status(msg);
                    self.refresh_after_git_action();
                }
            }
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

        render_preferences_modal(&ctx, &mut self.preferences_modal, &mut self.config);

        if let Some(folder) = self.open_repo_modal.render(&ctx, &self.config.recent_repos) {
            self.open_repository(folder.to_string_lossy().to_string());
        }
        if self.open_repo_modal.request_system_picker {
            self.open_repo_modal.request_system_picker = false;
            let current = self.open_repo_modal.current_dir.clone();
            spawn_safe_folder_dialog(self.folder_pick_tx.clone(), Some(current));
        }
        if self.open_repo_modal.request_clone_modal {
            self.open_repo_modal.request_clone_modal = false;
            self.open_repo_modal.close();
            let default_dir = self.default_clone_dir();
            self.clone_repo_modal.open(default_dir);
            // The Settings default, as it is now (the modal outlives a change to it).
            self.clone_repo_modal.recurse_submodules = self.config.clone_recurse_submodules;
        }

        if let Some((url, target_path, recurse)) = self.clone_repo_modal.render(&ctx) {
            self.clone_repo_modal.is_cloning = true;
            self.clone_repo_modal.error_msg = None;
            self.set_status(format!("Cloning {}...", url));

            let tx = self.clone_res_tx.clone();
            let target_str = target_path.to_string_lossy().to_string();
            let url_clone = url.clone();
            let target_clone = target_str.clone();

            std::thread::Builder::new()
                .name("ctrlgit-bg-clone".into())
                .spawn(move || {
                    let res = ctrlgit_core::clone_repository(&url_clone, &target_clone, recurse)
                        .map_err(|e| e.to_string());
                    let _ = tx.send((res, target_clone));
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

        // Sync and persist graph column dimensions & visibility
        if self.active_tab == AppTab::Settings {
            self.graph_state.custom_graph_width = self.config.graph_width;
            self.graph_state.author_width = self.config.author_width;
            self.graph_state.date_width = self.config.date_width;
            self.graph_state.sha_width = self.config.sha_width;
            self.graph_state.show_author = self.config.show_author;
            self.graph_state.show_date = self.config.show_date;
            self.graph_state.show_sha = self.config.show_sha;
        } else if self.config.graph_width != self.graph_state.custom_graph_width
            || (self.config.author_width - self.graph_state.author_width).abs() > 0.5
            || (self.config.date_width - self.graph_state.date_width).abs() > 0.5
            || (self.config.sha_width - self.graph_state.sha_width).abs() > 0.5
            || self.config.show_author != self.graph_state.show_author
            || self.config.show_date != self.graph_state.show_date
            || self.config.show_sha != self.graph_state.show_sha
        {
            self.config.graph_width = self.graph_state.custom_graph_width;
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
    }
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
                    "Discard the uncommitted changes in {} file(s)? Untracked files among them will be deleted. This cannot be undone.\n\n{}{}",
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
        DestructiveAction::DropStash { stash_ref } => (
            format!("Drop {}? Its changes will be permanently removed from the stash list.", stash_ref),
            "Drop stash",
        ),
        DestructiveAction::ClearStashes => (
            "Remove every stash entry? All stashed changes will be permanently lost.".to_string(),
            "Clear stashes",
        ),
    }
}

/// Runs a confirmed destructive action and returns the status message to show.
fn run_destructive(action: &DestructiveAction, repo_root: &str) -> String {
    match action {
        DestructiveAction::DiscardFiles(paths) => match discard_files(repo_root, paths) {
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
        DestructiveAction::DropStash { stash_ref } => match stash_drop(repo_root, stash_ref) {
            Ok(()) => format!("Dropped {}", stash_ref),
            Err(e) => format!("Drop stash failed: {}", e),
        },
        DestructiveAction::ClearStashes => match stash_clear(repo_root) {
            Ok(()) => "Cleared all stashes".to_string(),
            Err(e) => format!("Clear stashes failed: {}", e),
        },
    }
}

fn render_prompt_modal(
    ctx: &egui::Context,
    modal: &mut Option<PromptModal>,
    repo_root: &str,
    editor_command: &str,
    line_ending: LineEnding,
    active_operation: Option<&str>,
    run: &mut Option<DialogRun>,
) -> Option<String> {
    let mut status_update = None;
    let mut close = false;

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
                DestructiveAction::HardReset { .. } => "Hard Reset",
                DestructiveAction::DropStash { .. } => "Drop Stash",
                DestructiveAction::ClearStashes => "Clear All Stashes",
            },
            PromptModal::CreateBranch { .. } => "Create Branch",
            PromptModal::CreateTag { .. } => "Create Tag",
            PromptModal::RenameBranch { .. } => "Rename Branch",
            PromptModal::RewordCommit { .. } => "Reword Commit",
            PromptModal::AddWorktree { .. } => "Add Worktree",
            PromptModal::LockWorktree { .. } => "Lock Worktree",
            PromptModal::ForcePushConfirm { .. } => "Confirm Force Push",
            PromptModal::AbortOperationConfirm { operation } => {
                if operation == "rebase" {
                    "Abort Rebase"
                } else {
                    "Abort Merge"
                }
            }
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
        };
        let focus_now = ctx.data(|d| d.get_temp::<&'static str>(focus_key)) != Some(title);
        if focus_now {
            ctx.data_mut(|d| d.insert_temp(focus_key, title));
        }

        egui::Window::new(title)
            .collapsible(false)
            .resizable(matches!(m, PromptModal::ConflictResolver { .. }))
            .default_size(if matches!(m, PromptModal::ConflictResolver { .. }) {
                vec2(1000.0, 760.0)
            } else {
                vec2(420.0, 320.0)
            })
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            // Long branch or path names wrap instead of widening the dialog past its buttons.
            .max_width(if matches!(m, PromptModal::ConflictResolver { .. }) {
                f32::INFINITY
            } else {
                480.0
            })
            .show(ctx, |ui| {
                ui.set_min_width(if matches!(m, PromptModal::ConflictResolver { .. }) {
                    820.0
                } else {
                    320.0
                });
                match m {
                    PromptModal::DestructiveConfirm { action } => {
                        let (question, confirm_label) = destructive_question(action);
                        ui.label(egui::RichText::new(question).color(COLOR_TEXT_DIM));
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let confirm = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new(confirm_label)
                                                .strong()
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(COLOR_DANGER.linear_multiply(0.85))
                                        .corner_radius(CornerRadius::same(4)),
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
                        ui.label(
                            egui::RichText::new(format!(
                                "Abort the in-progress {operation}? This will discard its conflict-resolution progress."
                            ))
                            .color(COLOR_TEXT_DIM),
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
                                        egui::Button::new(
                                            egui::RichText::new(format!("Abort {operation}"))
                                                .strong()
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(COLOR_DANGER.linear_multiply(0.85))
                                        .corner_radius(CornerRadius::same(4)),
                                    );
                                    if abort.clicked() {
                                        let operation = operation.clone();
                                        *run = DialogRun::job(queue(format!("Aborting {operation}"), None, move |root| {
                                            abort_operation(root, &operation)
                                                .map(|()| format!("{operation} aborted"))
                                                .map_err(|error| format!("Could not abort {operation}: {error}"))
                                        }));
                                        close = true;
                                    }
                                },
                            );
                        });
                    }
                    PromptModal::CreateBranch { at, name } => {
                        let short_at = at.char_indices().nth(7).map(|(i, _)| &at[..i]).unwrap_or(at);
                        ui.label(egui::RichText::new(format!("Create new branch starting at {}", short_at)).color(COLOR_TEXT_DIM));
                        ui.add_space(6.0);
                        ui.label("Branch name:");
                        let text_resp = ui.text_edit_singleline(name);
                        if focus_now {
                            text_resp.request_focus();
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !name.trim().is_empty() {
                            *run = DialogRun::job(create_branch_job(name, at));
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
                                    *run = DialogRun::job(create_branch_job(name, at));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::CreateTag { at, name } => {
                        let short_at = at.char_indices().nth(7).map(|(i, _)| &at[..i]).unwrap_or(at);
                        ui.label(egui::RichText::new(format!("Create tag at {}", short_at)).color(COLOR_TEXT_DIM));
                        ui.add_space(6.0);
                        ui.label("Tag name:");
                        let text_resp = ui.text_edit_singleline(name);
                        if focus_now {
                            text_resp.request_focus();
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !name.trim().is_empty() {
                            let (name, at) = (name.trim().to_string(), at.clone());
                            *run = DialogRun::job(queue(format!("Creating tag '{name}'"), None, move |root| {
                                create_tag(root, &name, &at, None)
                                    .map(|_| format!("Created tag '{name}'"))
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
                                let valid = !name.trim().is_empty();
                                if ui.add_enabled(valid, egui::Button::new("Create Tag")).clicked() {
                                    let (name, at) = (name.trim().to_string(), at.clone());
                                    *run = DialogRun::job(queue(format!("Creating tag '{name}'"), None, move |root| {
                                        create_tag(root, &name, &at, None)
                                            .map(|_| format!("Created tag '{name}'"))
                                            .map_err(|e| format!("Error: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RenameBranch { old, new } => {
                        ui.label(egui::RichText::new(format!("Rename branch '{}'", old)).color(COLOR_TEXT_DIM));
                        ui.add_space(6.0);
                        ui.label("New name:");
                        let text_resp = ui.text_edit_singleline(new);
                        if focus_now {
                            text_resp.request_focus();
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !new.trim().is_empty() {
                            let (old, new) = (old.clone(), new.trim().to_string());
                            *run = DialogRun::job(queue(format!("Renaming '{old}'"), None, move |root| {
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
                                    *run = DialogRun::job(queue(format!("Renaming '{old}'"), None, move |root| {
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
                            None => format!("Edit the message of the last commit ({short_hash})"),
                            Some(_) => format!("Edit the message of commit {short_hash}"),
                        };
                        ui.label(egui::RichText::new(heading).color(COLOR_TEXT_DIM));
                        if let Some(impact) = impact {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "This rewrites the commit with a rebase and replays the {} commit{} after it; their content does not change.",
                                    impact.commits_after,
                                    if impact.commits_after == 1 { "" } else { "s" }
                                ))
                                .font(font_small())
                                .color(COLOR_WARNING),
                            );
                            if impact.published {
                                ui.label(
                                    egui::RichText::new("⚠ Already pushed: the branch will need a force push afterwards.")
                                        .font(font_small())
                                        .color(COLOR_DANGER),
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
                                let valid = !message.trim().is_empty();
                                let label = if impact.is_some() { "Rewrite Commit" } else { "Save Message" };
                                if ui.add_enabled(valid, egui::Button::new(label)).clicked() {
                                    let done = match impact {
                                                Some(impact) if impact.published => format!(
                                                    "Reworded {short_hash} and replayed {} commit(s); force push to update the remote",
                                                    impact.commits_after
                                                ),
                                                Some(impact) => format!(
                                                    "Reworded {short_hash} and replayed {} commit(s)",
                                                    impact.commits_after
                                                ),
                                        None => "Reworded commit message".to_string(),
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
                    PromptModal::AddWorktree { path, branch, create_branch } => {
                        ui.label(egui::RichText::new("Add a new linked worktree").color(COLOR_TEXT_DIM));
                        ui.add_space(6.0);
                        ui.label("Worktree Directory Path:");
                        ui.text_edit_singleline(path);
                        ui.add_space(6.0);
                        ui.label("Branch (optional):");
                        ui.text_edit_singleline(branch);
                        ui.add_space(4.0);
                        ui.checkbox(create_branch, "Create new branch (-b)");
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let valid = !path.trim().is_empty();
                                if ui.add_enabled(valid, egui::Button::new("Add Worktree")).clicked() {
                                    let branch = Some(branch.trim().to_string()).filter(|b| !b.is_empty());
                                    let (path, create) = (path.trim().to_string(), *create_branch);
                                    *run = DialogRun::job(queue("Adding worktree", None, move |root| {
                                        worktree_add(root, &path, branch.as_deref(), create)
                                            .map(|_| format!("Added worktree at '{path}'"))
                                            .map_err(|e| format!("Error: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::LockWorktree { path, reason } => {
                        ui.label(egui::RichText::new(format!("Lock worktree '{}'", path)).color(COLOR_TEXT_DIM));
                        ui.add_space(6.0);
                        ui.label("Reason (optional):");
                        let text_resp = ui.text_edit_singleline(reason);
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
                    PromptModal::ForcePushConfirm { branch, reason } => {
                        ui.set_min_width(400.0);
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close = true;
                        }
                        ui.horizontal(|ui| {
                            let (icon_rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                            paint_codicon(ui.painter(), icon_rect, Codicon::Error, COLOR_WARNING);
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("Force Push Confirmation Required")
                                        .font(font_heading())
                                        .strong()
                                        .color(COLOR_WARNING),
                                );
                                ui.label(
                                    egui::RichText::new(format!("Branch: '{}'", branch))
                                        .font(font_body())
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                );
                            });
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(
                            egui::RichText::new(reason.as_str())
                                .font(font_body())
                                .color(COLOR_TEXT_PRIMARY),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("⚠️ Warning: Force pushing will overwrite commits on the remote repository. Remote commits that do not exist locally will be permanently lost for all collaborators.")
                                .font(font_small())
                                .color(COLOR_TEXT_MUTED),
                        );

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_safe = egui::Button::new(
                                    egui::RichText::new("Force with Lease (Safe)")
                                        .font(font_body())
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(COLOR_WARNING.linear_multiply(0.85))
                                .corner_radius(CornerRadius::same(4));

                                if ui.add(btn_safe).on_hover_text("Safely force push only if remote ref has not been updated by someone else (--force-with-lease)").clicked() {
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
                                        .color(COLOR_DANGER),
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
                    PromptModal::StashSave { message, staged_only, include_untracked } => {
                        ui.label(egui::RichText::new("Save working directory changes into Git stash").color(COLOR_TEXT_DIM));
                        ui.add_space(6.0);
                        ui.label("Stash Message (optional):");
                        let text_resp = ui.text_edit_singleline(message);
                        if focus_now {
                            text_resp.request_focus();
                        }
                        ui.add_space(6.0);
                        ui.checkbox(staged_only, "Staged changes only (--staged)");
                        if !*staged_only {
                            ui.checkbox(include_untracked, "Include untracked files (--include-untracked)");
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            let msg_opt = if message.trim().is_empty() { None } else { Some(message.trim()) };
                                match stash_push_with_options(repo_root, None, *staged_only, *include_untracked, msg_opt) {
                                Ok(_) => status_update = Some("Saved changes to stash".to_string()),
                                Err(e) => status_update = Some(format!("Stash save failed: {}", e)),
                            }
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Save Stash").clicked() {
                                    let msg_opt = if message.trim().is_empty() { None } else { Some(message.trim()) };
                                    match stash_push_with_options(repo_root, None, *staged_only, *include_untracked, msg_opt) {
                                        Ok(_) => status_update = Some("Saved changes to stash".to_string()),
                                        Err(e) => status_update = Some(format!("Stash save failed: {}", e)),
                                    }
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::BranchFromStash { stash_ref, branch_name } => {
                        ui.label(egui::RichText::new(format!("Create and checkout a new branch starting from {}", stash_ref)).color(COLOR_TEXT_DIM));
                        ui.add_space(6.0);
                        ui.label("New Branch Name:");
                        let text_resp = ui.text_edit_singleline(branch_name);
                        if focus_now {
                            text_resp.request_focus();
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !branch_name.trim().is_empty() {
                            let (branch, stash) = (branch_name.trim().to_string(), stash_ref.clone());
                            *run = DialogRun::job(queue(format!("Creating '{branch}'"), None, move |root| {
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
                                    *run = DialogRun::job(queue(format!("Creating '{branch}'"), None, move |root| {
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
                                paint_codicon(ui.painter(), ic_rect, Codicon::Warning, COLOR_WARNING);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!("Branch '{}' is not fully merged", name))
                                            .font(font_body())
                                            .strong()
                                            .color(COLOR_WARNING),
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
                                .color(COLOR_TEXT_PRIMARY),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new("⚠️ Warning: Force deleting (-D) this branch will permanently discard those unmerged commits.")
                                    .font(font_small())
                                    .color(COLOR_TEXT_MUTED),
                            );

                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                if ui.button("Cancel (Esc)").clicked() {
                                    close = true;
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let btn_force = egui::Button::new(
                                        egui::RichText::new("Force Delete (-D)")
                                            .font(font_body())
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(COLOR_DANGER.linear_multiply(0.85))
                                    .corner_radius(CornerRadius::same(4));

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
                                    .color(COLOR_TEXT_PRIMARY),
                            );
                            ui.add_space(14.0);
                            ui.horizontal(|ui| {
                                if ui.button("Cancel (Esc)").clicked() {
                                    close = true;
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let btn_delete = egui::Button::new(
                                        egui::RichText::new("Delete Branch")
                                            .font(font_body())
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(COLOR_DANGER.linear_multiply(0.85))
                                    .corner_radius(CornerRadius::same(4));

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
                            paint_codicon(ui.painter(), ic_rect, Codicon::Warning, COLOR_WARNING);
                            ui.label(
                                egui::RichText::new(format!("Delete Remote Branch '{}'?", name))
                                    .font(font_heading())
                                    .strong()
                                    .color(COLOR_WARNING),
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
                            .color(COLOR_TEXT_PRIMARY),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("⚠️ Warning: This will delete the branch from the remote repository (git push --delete) for all collaborators.")
                                .font(font_small())
                                .color(COLOR_TEXT_MUTED),
                        );

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_delete = egui::Button::new(
                                    egui::RichText::new("Delete from Remote")
                                        .font(font_body())
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(COLOR_DANGER.linear_multiply(0.85))
                                .corner_radius(CornerRadius::same(4));

                                if ui.add(btn_delete).clicked() {
                                    let name = name.clone();
                                    *run = DialogRun::job(queue(format!("Deleting remote branch '{name}'"), None, move |root| {
                                        delete_remote_branch(root, &name)
                                            .map(|_| format!("Deleted remote branch '{name}' from origin"))
                                            .map_err(|e| format!("Failed to delete remote branch: {e}"))
                                    }));
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::DeleteRemoteTagConfirm { tag } => {
                        ui.horizontal(|ui| {
                            let (ic_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), ic_rect, Codicon::Warning, COLOR_WARNING);
                            ui.label(
                                egui::RichText::new(format!("Delete Remote Tag '{}'?", tag))
                                    .font(font_heading())
                                    .strong()
                                    .color(COLOR_WARNING),
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(
                            egui::RichText::new(format!(
                                "Are you sure you want to delete tag '{}' from the remote origin server?",
                                tag
                            ))
                            .font(font_body())
                            .color(COLOR_TEXT_PRIMARY),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("⚠️ Warning: This will delete the tag from the remote repository (git push origin --delete).")
                                .font(font_small())
                                .color(COLOR_TEXT_MUTED),
                        );

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_delete = egui::Button::new(
                                    egui::RichText::new("Delete Tag from Remote")
                                        .font(font_body())
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(COLOR_DANGER.linear_multiply(0.85))
                                .corner_radius(CornerRadius::same(4));

                                if ui.add(btn_delete).clicked() {
                                    let tag = tag.clone();
                                    *run = DialogRun::job(queue(format!("Deleting remote tag '{tag}'"), None, move |root| {
                                        delete_remote_tag(root, "origin", &tag)
                                            .map(|_| format!("Deleted remote tag '{tag}' from origin"))
                                            .map_err(|e| format!("Failed to delete remote tag: {e}"))
                                    }));
                                    close = true;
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
                                        .color(COLOR_WARNING),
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
                                            .color(COLOR_ACCENT_CYAN),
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
                                                .color(COLOR_ACCENT_GREEN),
                                        );
                                        columns[1].label(
                                            egui::RichText::new("INCOMING (theirs)")
                                                .strong()
                                                .color(COLOR_ACCENT_CYAN),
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
                                        ui.colored_label(COLOR_WARNING, message);
                                    }
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new("Resolution")
                                            .strong()
                                            .color(COLOR_TEXT_PRIMARY),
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
                                            .color(COLOR_SUCCESS),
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
                            ui.colored_label(COLOR_DANGER, message);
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
                            paint_codicon(ui.painter(), ic_rect, Codicon::Warning, COLOR_WARNING);
                            ui.label(
                                egui::RichText::new(format!("Delete {} Local Branches on {}", branches.len(), short_h))
                                    .font(font_heading())
                                    .strong()
                                    .color(COLOR_WARNING),
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(egui::RichText::new("The following local branches planted on this commit will be deleted:").font(font_body()));
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                            for b in branches.iter() {
                                ui.label(egui::RichText::new(format!("• {}", b)).font(font_code()).color(COLOR_ACCENT));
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
                                let btn_delete = egui::Button::new(
                                    egui::RichText::new(format!("Delete All ({} branches)", branches.len()))
                                        .font(font_body())
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(COLOR_DANGER.linear_multiply(0.85))
                                .corner_radius(CornerRadius::same(4));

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
                            paint_codicon(ui.painter(), ic_rect, Codicon::Tag, COLOR_WARNING);
                            ui.label(
                                egui::RichText::new(format!("Delete {} Tags on {}", tags.len(), short_h))
                                    .font(font_heading())
                                    .strong()
                                    .color(COLOR_WARNING),
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(egui::RichText::new("The following local tags pointing to this commit will be deleted:").font(font_body()));
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                            for t in tags.iter() {
                                ui.label(egui::RichText::new(format!("🏷 {}", t)).font(font_code()).color(COLOR_WARNING));
                            }
                        });

                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel (Esc)").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn_delete = egui::Button::new(
                                    egui::RichText::new(format!("Delete All ({} tags)", tags.len()))
                                        .font(font_body())
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(COLOR_DANGER.linear_multiply(0.85))
                                .corner_radius(CornerRadius::same(4));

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

    if close {
        *modal = None;
    }

    status_update
}

fn is_push_rejection(error: &str) -> bool {
    [
        "rejected",
        "fetch first",
        "non-fast-forward",
        "diverged",
        "Updates were rejected",
    ]
    .iter()
    .any(|needle| error.contains(needle))
}

#[cfg(test)]
mod action_tests {
    use super::is_push_rejection;

    #[test]
    fn push_rejections_offer_force_push_confirmation() {
        assert!(is_push_rejection(
            "Updates were rejected because the remote contains work"
        ));
        assert!(is_push_rejection("non-fast-forward"));
        assert!(!is_push_rejection(
            "Could not resolve host: example.invalid"
        ));
    }
}

/// The toolbar badge shown instead of the branch name while an operation is in progress.
fn operation_badge(kind: &str) -> &'static str {
    match kind {
        "merge" => "MERGING",
        "rebase" => "REBASING",
        "revert" => "REVERTING",
        _ => "CHERRY-PICKING",
    }
}

fn render_compare_tab(ui: &mut egui::Ui, active: bool) -> bool {
    render_tab_item_styled(
        ui,
        active,
        Codicon::GitCompare,
        "Compare",
        None,
        COLOR_ACCENT_PURPLE,
        COLOR_BG_VIOLET_SELECTED,
    )
}

/// Lays out one top-bar zone inside a fixed rect. Overflowing content is clipped instead of
/// pushing the following zones sideways, which `allocate_ui_with_layout` would do.
fn top_bar_zone<R>(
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
    render_tab_item_styled(
        ui,
        active,
        icon,
        label,
        badge,
        COLOR_ACCENT,
        COLOR_BG_SELECTED,
    )
}

pub(crate) fn render_tab_item_styled(
    ui: &mut egui::Ui,
    active: bool,
    icon: Codicon,
    label: &str,
    badge: Option<usize>,
    accent: egui::Color32,
    active_bg: egui::Color32,
) -> bool {
    let padding = vec2(8.0, 4.0);
    let icon_size = 14.0;
    let font = font_body();
    let has_badge = badge.map(|c| c > 0).unwrap_or(false);
    let total_w = tab_item_width(ui, label, has_badge);
    let total_h = 24.0;

    let (rect, resp) = ui.allocate_exact_size(vec2(total_w, total_h), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let (bg, fg) = if active {
            (active_bg, COLOR_TEXT_BRIGHT)
        } else if resp.hovered() {
            (COLOR_BG_HOVER, COLOR_TEXT_PRIMARY)
        } else {
            (egui::Color32::TRANSPARENT, COLOR_TEXT_MUTED)
        };

        if active || resp.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(3), bg);
        }

        let icon_rect = Rect::from_min_size(
            pos2(rect.left() + padding.x, rect.center().y - icon_size * 0.5),
            vec2(icon_size, icon_size),
        );
        paint_codicon(
            ui.painter(),
            icon_rect,
            icon,
            if active { accent } else { fg },
        );

        let text_pos = pos2(icon_rect.right() + 6.0, rect.center().y);
        ui.painter()
            .text(text_pos, Align2::LEFT_CENTER, label, font, fg);

        if let Some(count) = badge {
            if count > 0 {
                let count_str = count.to_string();
                let b_rect = Rect::from_min_size(
                    pos2(rect.right() - padding.x - 20.0, rect.center().y - 8.0),
                    vec2(20.0, 16.0),
                );
                ui.painter()
                    .rect_filled(b_rect, CornerRadius::same(8), COLOR_ACCENT);
                ui.painter().text(
                    b_rect.center(),
                    Align2::CENTER_CENTER,
                    &count_str,
                    font_small(),
                    egui::Color32::WHITE,
                );
            }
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
    } else if let Some(pos) = lower.find(query) {
        Some((2, pos))
    } else {
        None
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

fn render_ref_picker(
    ui: &mut egui::Ui,
    id_source: &str,
    selected: &mut String,
    is_open: &mut bool,
    repo: Option<&RepoState>,
) -> bool {
    let mut changed = false;
    let field_w = 230.0;

    let current_icon = if selected.contains('/') {
        Codicon::Cloud
    } else if repo.map_or(false, |r| r.tags.iter().any(|t| &t.name == selected)) {
        Codicon::Tag
    } else if selected.chars().all(|c| c.is_ascii_hexdigit()) && selected.len() >= 4 {
        Codicon::GitCommit
    } else {
        Codicon::GitBranch
    };

    let start_pos = ui.cursor().min;
    let edit_id = ui.make_persistent_id(id_source);

    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        paint_codicon(ui.painter(), icon_rect, current_icon, COLOR_ACCENT);

        let text_resp = ui.add(
            egui::TextEdit::singleline(selected)
                .id(edit_id)
                .desired_width(field_w - 40.0)
                .hint_text("Search or enter ref/SHA..."),
        );

        if text_resp.changed() {
            *is_open = true;
            changed = true;
        }

        if text_resp.gained_focus() {
            *is_open = true;
        }

        if text_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            *is_open = false;
            changed = true;
        }

        let (toggle_rect, toggle_resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
        if toggle_resp.hovered() {
            ui.painter()
                .rect_filled(toggle_rect, CornerRadius::same(2), COLOR_BG_HOVER);
        }
        paint_codicon(
            ui.painter(),
            toggle_rect,
            if *is_open {
                Codicon::ChevronUp
            } else {
                Codicon::ChevronDown
            },
            COLOR_TEXT_MUTED,
        );
        if toggle_resp.clicked() {
            *is_open = !*is_open;
        }
    });

    let s_query = selected.trim().to_lowercase();

    if *is_open {
        let popup_pos = start_pos + vec2(0.0, 26.0);
        let popup_width = 380.0;
        let popup_id = ui.make_persistent_id(format!("{}_popup", id_source));

        let area_resp = egui::Area::new(popup_id)
            .order(egui::Order::Foreground)
            .fixed_pos(popup_pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style())
                    .fill(COLOR_BG_SECONDARY)
                    .stroke(Stroke::new(1.0, COLOR_BORDER))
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

                        egui::ScrollArea::vertical()
                            .max_height(340.0)
                            .id_salt(format!("{}_scroll", id_source))
                            .show(ui, |ui| {
                                let mut any_item = false;

                                // Custom entered option
                                if !s_query.is_empty() {
                                    let (row_r, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 22.0),
                                        Sense::click(),
                                    );
                                    if resp.hovered() {
                                        ui.painter().rect_filled(
                                            row_r,
                                            CornerRadius::same(2),
                                            COLOR_BG_HOVER,
                                        );
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    let ic_r = Rect::from_min_size(
                                        pos2(row_r.left() + 4.0, row_r.center().y - 6.0),
                                        vec2(12.0, 12.0),
                                    );
                                    paint_codicon(
                                        ui.painter(),
                                        ic_r,
                                        Codicon::Check,
                                        COLOR_SUCCESS,
                                    );
                                    ui.painter().text(
                                        pos2(ic_r.right() + 6.0, row_r.center().y),
                                        Align2::LEFT_CENTER,
                                        format!("Use: \"{}\"", selected.trim()),
                                        font_body(),
                                        COLOR_ACCENT,
                                    );
                                    if resp.clicked() {
                                        *is_open = false;
                                        changed = true;
                                    }
                                    any_item = true;
                                }

                                if let Some(repo) = repo {
                                    // Tags (first priority in compare selection)
                                    let mut matching_tags: Vec<(
                                        &ctrlgit_core::types::NamedRef,
                                        (u8, usize),
                                    )> = repo
                                        .tags
                                        .iter()
                                        .filter_map(|t| {
                                            ref_match_rank(&t.name, &s_query).map(|rank| (t, rank))
                                        })
                                        .collect();
                                    matching_tags.sort_by(|(a, ra), (b, rb)| {
                                        ra.cmp(rb).then_with(|| a.name.cmp(&b.name))
                                    });

                                    if !matching_tags.is_empty() {
                                        ui.add_space(2.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Tags ({})",
                                                matching_tags.len()
                                            ))
                                            .font(font_small())
                                            .color(COLOR_TEXT_DIM)
                                            .strong(),
                                        );
                                        for (t, _) in matching_tags {
                                            any_item = true;
                                            let is_curr = selected.as_str() == t.name.as_str();
                                            let (row_r, resp) = ui.allocate_exact_size(
                                                vec2(ui.available_width(), 20.0),
                                                Sense::click(),
                                            );
                                            if is_curr {
                                                ui.painter().rect_filled(
                                                    row_r,
                                                    CornerRadius::same(2),
                                                    COLOR_BG_SELECTED,
                                                );
                                            } else if resp.hovered() {
                                                ui.painter().rect_filled(
                                                    row_r,
                                                    CornerRadius::same(2),
                                                    COLOR_BG_HOVER,
                                                );
                                                ui.ctx().set_cursor_icon(
                                                    egui::CursorIcon::PointingHand,
                                                );
                                            }
                                            let ic_r = Rect::from_min_size(
                                                pos2(row_r.left() + 4.0, row_r.center().y - 6.0),
                                                vec2(12.0, 12.0),
                                            );
                                            paint_codicon(
                                                ui.painter(),
                                                ic_r,
                                                Codicon::Tag,
                                                COLOR_WARNING,
                                            );
                                            let text_clip =
                                                ui.painter().with_clip_rect(Rect::from_min_max(
                                                    pos2(ic_r.right() + 6.0, row_r.top()),
                                                    row_r.max,
                                                ));
                                            text_clip.text(
                                                pos2(ic_r.right() + 6.0, row_r.center().y),
                                                Align2::LEFT_CENTER,
                                                &t.name,
                                                font_body(),
                                                if is_curr {
                                                    COLOR_TEXT_BRIGHT
                                                } else {
                                                    COLOR_TEXT_PRIMARY
                                                },
                                            );
                                            if resp.clicked() {
                                                *selected = t.name.clone();
                                                *is_open = false;
                                                changed = true;
                                            }
                                        }
                                    }

                                    // Local branches
                                    let mut matching_local: Vec<(
                                        &ctrlgit_core::types::Branch,
                                        (u8, usize),
                                    )> = repo
                                        .branches
                                        .iter()
                                        .filter_map(|b| {
                                            ref_match_rank(&b.name, &s_query).map(|rank| (b, rank))
                                        })
                                        .collect();
                                    matching_local.sort_by(|(a, ra), (b, rb)| {
                                        ra.cmp(rb).then_with(|| a.name.cmp(&b.name))
                                    });

                                    if !matching_local.is_empty() {
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Local Branches ({})",
                                                matching_local.len()
                                            ))
                                            .font(font_small())
                                            .color(COLOR_TEXT_DIM)
                                            .strong(),
                                        );
                                        for (b, _) in matching_local {
                                            any_item = true;
                                            let is_curr = selected.as_str() == b.name.as_str();
                                            let (row_r, resp) = ui.allocate_exact_size(
                                                vec2(ui.available_width(), 20.0),
                                                Sense::click(),
                                            );
                                            if is_curr {
                                                ui.painter().rect_filled(
                                                    row_r,
                                                    CornerRadius::same(2),
                                                    COLOR_BG_SELECTED,
                                                );
                                            } else if resp.hovered() {
                                                ui.painter().rect_filled(
                                                    row_r,
                                                    CornerRadius::same(2),
                                                    COLOR_BG_HOVER,
                                                );
                                                ui.ctx().set_cursor_icon(
                                                    egui::CursorIcon::PointingHand,
                                                );
                                            }
                                            let ic_r = Rect::from_min_size(
                                                pos2(row_r.left() + 4.0, row_r.center().y - 6.0),
                                                vec2(12.0, 12.0),
                                            );
                                            paint_codicon(
                                                ui.painter(),
                                                ic_r,
                                                Codicon::GitBranch,
                                                COLOR_ACCENT,
                                            );
                                            let text_clip =
                                                ui.painter().with_clip_rect(Rect::from_min_max(
                                                    pos2(ic_r.right() + 6.0, row_r.top()),
                                                    row_r.max,
                                                ));
                                            text_clip.text(
                                                pos2(ic_r.right() + 6.0, row_r.center().y),
                                                Align2::LEFT_CENTER,
                                                &b.name,
                                                font_body(),
                                                if is_curr {
                                                    COLOR_TEXT_BRIGHT
                                                } else {
                                                    COLOR_TEXT_PRIMARY
                                                },
                                            );
                                            if resp.clicked() {
                                                *selected = b.name.clone();
                                                *is_open = false;
                                                changed = true;
                                            }
                                        }
                                    }

                                    // Remote branches
                                    let mut matching_remote: Vec<(
                                        &ctrlgit_core::types::NamedRef,
                                        (u8, usize),
                                    )> = repo
                                        .remote_branches
                                        .iter()
                                        .filter_map(|b| {
                                            ref_match_rank(&b.name, &s_query).map(|rank| (b, rank))
                                        })
                                        .collect();
                                    matching_remote.sort_by(|(a, ra), (b, rb)| {
                                        ra.cmp(rb).then_with(|| a.name.cmp(&b.name))
                                    });

                                    if !matching_remote.is_empty() {
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Remote Branches ({})",
                                                matching_remote.len()
                                            ))
                                            .font(font_small())
                                            .color(COLOR_TEXT_DIM)
                                            .strong(),
                                        );
                                        for (b, _) in matching_remote {
                                            any_item = true;
                                            let is_curr = selected.as_str() == b.name.as_str();
                                            let (row_r, resp) = ui.allocate_exact_size(
                                                vec2(ui.available_width(), 20.0),
                                                Sense::click(),
                                            );
                                            if is_curr {
                                                ui.painter().rect_filled(
                                                    row_r,
                                                    CornerRadius::same(2),
                                                    COLOR_BG_SELECTED,
                                                );
                                            } else if resp.hovered() {
                                                ui.painter().rect_filled(
                                                    row_r,
                                                    CornerRadius::same(2),
                                                    COLOR_BG_HOVER,
                                                );
                                                ui.ctx().set_cursor_icon(
                                                    egui::CursorIcon::PointingHand,
                                                );
                                            }
                                            let ic_r = Rect::from_min_size(
                                                pos2(row_r.left() + 4.0, row_r.center().y - 6.0),
                                                vec2(12.0, 12.0),
                                            );
                                            paint_codicon(
                                                ui.painter(),
                                                ic_r,
                                                Codicon::Cloud,
                                                COLOR_ACCENT_CYAN,
                                            );
                                            let text_clip =
                                                ui.painter().with_clip_rect(Rect::from_min_max(
                                                    pos2(ic_r.right() + 6.0, row_r.top()),
                                                    row_r.max,
                                                ));
                                            text_clip.text(
                                                pos2(ic_r.right() + 6.0, row_r.center().y),
                                                Align2::LEFT_CENTER,
                                                &b.name,
                                                font_body(),
                                                if is_curr {
                                                    COLOR_TEXT_BRIGHT
                                                } else {
                                                    COLOR_TEXT_PRIMARY
                                                },
                                            );
                                            if resp.clicked() {
                                                *selected = b.name.clone();
                                                *is_open = false;
                                                changed = true;
                                            }
                                        }
                                    }

                                    // Commits
                                    let mut matching_commits: Vec<(
                                        &ctrlgit_core::types::Row,
                                        (u8, usize),
                                    )> = if s_query.is_empty() {
                                        repo.rows.iter().take(25).map(|r| (r, (3, 0))).collect()
                                    } else {
                                        repo.rows
                                            .iter()
                                            .filter_map(|c| {
                                                commit_match_rank(c, &s_query).map(|rank| (c, rank))
                                            })
                                            .take(60)
                                            .collect()
                                    };
                                    if !s_query.is_empty() {
                                        matching_commits.sort_by(|(_, ra), (_, rb)| ra.cmp(rb));
                                    }

                                    if !matching_commits.is_empty() {
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Commits ({})",
                                                matching_commits.len()
                                            ))
                                            .font(font_small())
                                            .color(COLOR_TEXT_DIM)
                                            .strong(),
                                        );
                                        for (c, _) in matching_commits {
                                            any_item = true;
                                            let short_sha = &c.hash[..7.min(c.hash.len())];
                                            let is_curr = selected.as_str() == c.hash.as_str()
                                                || selected.as_str() == short_sha;
                                            let (row_r, resp) = ui.allocate_exact_size(
                                                vec2(ui.available_width(), 20.0),
                                                Sense::click(),
                                            );
                                            if is_curr {
                                                ui.painter().rect_filled(
                                                    row_r,
                                                    CornerRadius::same(2),
                                                    COLOR_BG_SELECTED,
                                                );
                                            } else if resp.hovered() {
                                                ui.painter().rect_filled(
                                                    row_r,
                                                    CornerRadius::same(2),
                                                    COLOR_BG_HOVER,
                                                );
                                                ui.ctx().set_cursor_icon(
                                                    egui::CursorIcon::PointingHand,
                                                );
                                            }
                                            let ic_r = Rect::from_min_size(
                                                pos2(row_r.left() + 4.0, row_r.center().y - 6.0),
                                                vec2(12.0, 12.0),
                                            );
                                            paint_codicon(
                                                ui.painter(),
                                                ic_r,
                                                Codicon::GitCommit,
                                                COLOR_TEXT_MUTED,
                                            );
                                            let label_text = format!("{} {}", short_sha, c.subject);
                                            let clip_text =
                                                ui.painter().with_clip_rect(Rect::from_min_max(
                                                    pos2(ic_r.right() + 6.0, row_r.top()),
                                                    row_r.max,
                                                ));
                                            clip_text.text(
                                                pos2(ic_r.right() + 6.0, row_r.center().y),
                                                Align2::LEFT_CENTER,
                                                label_text,
                                                font_small(),
                                                if is_curr {
                                                    COLOR_TEXT_BRIGHT
                                                } else {
                                                    COLOR_TEXT_PRIMARY
                                                },
                                            );
                                            if resp.clicked() {
                                                *selected = short_sha.to_string();
                                                *is_open = false;
                                                changed = true;
                                            }
                                        }
                                    }
                                }

                                if !any_item {
                                    ui.label(
                                        egui::RichText::new("No matching references")
                                            .font(font_small())
                                            .color(COLOR_TEXT_MUTED),
                                    );
                                }
                            });
                    });
            });

        // Close on click outside or Escape
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            *is_open = false;
        } else if ui.input(|i| i.pointer.any_pressed()) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                if !area_resp.response.rect.contains(pos)
                    && (pos.x < start_pos.x
                        || pos.x > start_pos.x + field_w
                        || pos.y < start_pos.y
                        || pos.y > start_pos.y + 26.0)
                {
                    *is_open = false;
                }
            }
        }
    }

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
                .fill(COLOR_BG_PRIMARY)
                .stroke(Stroke::new(1.0, COLOR_ACCENT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin::symmetric(6, 3));

            search_frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (ic_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                    paint_codicon(ui.painter(), ic_rect, Codicon::Search, COLOR_ACCENT);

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
                                .color(COLOR_TEXT_DIM),
                        );
                    }

                    codicon_icon_button(ui, Codicon::Close, 11.0, "Close search (Esc)");
                });
            });
        });
        output.textures_delta.clear();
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
        git_exec(&repo_path, &["config", "user.email", "ui-test@example.invalid"])
            .expect("configure test repository email");
        fs::write(repo_path.join("file.txt"), "base contents\n").expect("write base file");
        git_exec(&repo_path, &["add", "file.txt"]).expect("stage base file");
        git_exec(&repo_path, &["commit", "-qm", "base commit"]).expect("commit base file");
        fs::write(repo_path.join("file.txt"), "changed contents\n")
            .expect("write modified file");
        fs::write(repo_path.join("staged.txt"), "staged contents\n")
            .expect("write staged file");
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
        app.open_repo_modal.is_open = true;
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
            (AppTab::Settings, 800.0),
        ] {
            app.active_tab = tab;
            let mut frame = eframe::Frame::_new_kittest();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(width, 900.0),
                    )),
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
                    output.shapes.iter().filter_map(|clipped| match &clipped.shape {
                        egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                        _ => None,
                    }).collect::<Vec<_>>()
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
                let sidebar_w = app.config.sidebar_width.clamp(140.0, 600.0);
                let inspector_w = app.config.inspector_width.clamp(200.0, 750.0);
                let graph_center = (sidebar_w + (width - inspector_w)) / 2.0;
                let tabs_center = (graph_left + changes_right) / 2.0;
                assert!(
                    (tabs_center - graph_center).abs() < 40.0,
                    "Primary tabs must be centred on the graph area: tabs {tabs_center}, graph {graph_center}"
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
        assert!(app
            .status_message
            .as_ref()
            .is_some_and(|(status, _)| status == "Clone failed: remote unavailable"));
        assert!(matches!(
            app.prompt_modal,
            Some(PromptModal::ForcePushConfirm { ref branch, .. }) if branch == "HEAD"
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
        assert_eq!(app.local_jobs_pending, 1, "checkout runs on the local Git worker");
        let (_, result, follow_up) = app
            .local_result_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("checkout result");
        assert_eq!(result.as_deref(), Ok("Checked out 'topic'"));
        assert!(matches!(follow_up, Some(JobFollowUp::Checkout { ref target }) if target == "topic"));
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
        let (id, _, path, refreshed_diff) = app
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
}

#[cfg(test)]
mod e2e_tests;
