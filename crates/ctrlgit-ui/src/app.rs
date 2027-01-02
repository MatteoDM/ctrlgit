use crossbeam_channel::{Receiver, unbounded};
use ctrlgit_core::config::{
    ConfigProblem, CtrlGitConfig, HiddenRefs, load_config_checked_without_waiting,
};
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
    load_more_history, refresh_what_is_shown,
};
use ctrlgit_core::types::{
    CommitDetail, DiffSource, FileChange, FileHistoryStart, Filter, RepoPart, RepoState, Row, Scope,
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
    BlameHeat, BlameRequests, TextOptions, TextRequests, render_blame, render_file_editor_view,
};
use crate::inspector::code_editor::{CodeEditor, EditTarget, EditorAction, render_code_editor};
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
use crate::inspector::reading::FileText;
use crate::inspector::{
    CommitTrees, InspectorAction, InspectorState, MultiCommitDetail, render_inspector,
};
use crate::modals::{
    AddWorktreeForm, AddWorktreeOutcome, CloneRepoModal, CommandPaletteModal, PaletteAction,
    PaletteCommand, PaletteContext, PaletteMode, PickItem, PickKind, RepoManagementAction,
    render_add_worktree,
};
use crate::rebase_editor::{
    RebaseEditorAction, RebaseEditorKind, RebaseEditorState, render_rebase_editor,
};
use crate::settings::{SettingsState, render_settings_content, render_settings_sidebar};
use crate::sidebar::{SidebarAction, SidebarState, render_sidebar};
use crate::terminal::{TerminalDrawerState, render_terminal_drawer};
use crate::theme::*;
use crate::toolbar;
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

/// What Undo takes back, in one sentence for its button, its menu entry and the Shortcuts page,
/// from the card `undo.undo` and `ops::undo`: the Shortcuts page promised staging, which it
/// never undid (interface review of 0.33, E1).
pub const UNDO_DOES: &str = "Undo the last commit, amend, reset, checkout or drop of commits";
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

/// (epoch, repository root, refresh result, announce, what was worked out from a full state
/// read) sent by the background refresh thread.
type RefreshMessage = (
    u64,
    String,
    Option<(RefreshOutcome, RefreshCursor)>,
    bool,
    refresh::RefreshAhead,
);

/// (repository root, `graph_rows_epoch` of the rows continued, commits asked, the page and its
/// lanes laid out, or the panic that stopped them) sent by the thread that loads more commits
/// into the graph.
type MoreCommitsMessage = (
    String,
    u64,
    usize,
    Result<(HistoryPage, Option<crate::graph::full_layout::PageAhead>), String>,
);

/// The commits loaded each time the graph is scrolled to its end.
const MORE_COMMITS_PAGE: usize = 500;

/// A local Git job (stage, commit, checkout, ...) run on the serial worker. It returns the
/// status message to show, or the error message.
type LocalJob = Box<dyn FnOnce(&str) -> Result<String, String> + Send>;

/// Who opened the folder picker that answers on `clone_dest_pick_rx`: its answer goes there
/// only (review 2026-11-26, R13).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PickAsker {
    /// A dialog (*Add Worktree*): the repository it is about and its number.
    Dialog { root: String, instance: u64 },
    /// The clone window's destination.
    CloneWindow,
    /// The default clone folder of Settings.
    DefaultCloneFolder,
}

/// What an interactive cherry-pick made, given by its job when it ends.
pub(crate) type PickedCommits = std::sync::Arc<std::sync::OnceLock<Picked>>;

/// The commits of an interactive cherry-pick that ended.
pub(crate) struct Picked {
    /// Newest first.
    pub commits: Vec<String>,
    /// *Cherry-picked 2 commits onto main.*
    pub said: String,
}

impl Picked {
    /// The commits `HEAD` has since `tip`, where the cherry-pick onto `branch` started: one git
    /// call, on the job's thread. `None` when it made none.
    fn since(root: &str, tip: &str, branch: Option<&str>) -> Option<Self> {
        let commits = ctrlgit_core::interactive_rebase::commits_since(root, tip).ok()?;
        let said = match commits.len() {
            0 => return None,
            count => format!(
                "Cherry-picked {} onto {}.",
                conflict_preview::count(count, "commit"),
                branch.unwrap_or("HEAD")
            ),
        };
        Some(Self { commits, said })
    }

    /// Runs `go_on`, the continue or the skip of the operation in progress in `root`, and gives
    /// `made` the commits when that ended a cherry-pick of the graph; not when it stopped again.
    pub(crate) fn going_on<T, E>(
        root: &str,
        made: &PickedCommits,
        go_on: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let started = ctrlgit_core::interactive_rebase::cherry_pick_started_at(root);
        let done = go_on()?;
        if let Some((tip, branch)) = started
            && ctrlgit_core::git::gitdir::detect_operation(std::path::Path::new(root)).is_none()
            && let Some(picked) = Self::since(root, &tip, branch.as_deref())
        {
            let _ = made.set(picked);
        }
        Ok(done)
    }
}

/// An interactive cherry-pick running in a repository, or ended there: the graph selects the
/// commits it made once it ends, in place of the selection it started from, and only while that
/// selection is still the user's (phase 2c of the 0.34 plan).
pub(crate) struct Picking {
    /// The commits it made, once it has ended.
    pub made: PickedCommits,
    /// The commits selected when it started.
    pub selected: HashSet<String>,
}

/// What the UI does after a local Git job succeeds.
pub enum JobFollowUp {
    /// Update submodules if configured, as after any checkout.
    Checkout(half_done::CheckingOut),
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
        /// Push this branch, the one of the click, once the commit is made (Commit and Push):
        /// never one checked out while the commit waited or ran.
        push: Option<String>,
    },
    /// Open this repository: a submodule cloned so that it could be opened.
    OpenRepository { path: String },
    /// An LFS command from the Settings page: the page says how it went and reads the LFS
    /// state again, whether it worked or not.
    LfsSettings(crate::settings::LfsAction),
    /// The identity of the Settings page written: the page says how it went.
    IdentitySettings,
    /// A value of git's configuration written from the Settings page: the page says how it
    /// went and reads the values again.
    GitConfigSettings,
    /// The sparse checkout or a speed-up of a large repository changed: its health and the
    /// files list are read again.
    RepoLayout,
    /// Stage, Unstage or Discard: the state read next must no longer list `paths` where the
    /// action took them from, or the status says what git left (`action_check`).
    Expect {
        kind: action_check::Expected,
        paths: Vec<String>,
    },
    /// Tags pushed: their CI (a release workflow) runs on the commits they point at, whose
    /// status is read again (`ci_tags_pushed`).
    TagsPushed { commits: Vec<String> },
    /// A conflict's side, its base or the side that deletes it kept for `path`
    /// (`CtrlGitApp::keep_conflict_version`): the next conflict opens, or the merge tool
    /// closes after the last one, when the merge tool still shows `path`.
    ConflictKept { path: String },
    /// *Restart Conflict Resolution* (`CtrlGitApp::restart_conflicts`): the merge tool opens the
    /// first file in conflict, which the job read after it (`first`, unset when nothing was
    /// put back: the editor and the banner stay as they are). `all`: every conflict, whose
    /// message written in the banner starts over; else `paths`, the files restarted, and an
    /// editor opened since on another file stays as it is.
    ConflictsRestarted {
        all: bool,
        paths: Vec<String>,
        first: std::sync::Arc<std::sync::OnceLock<Option<String>>>,
    },
    /// *Mark resolved* of `paths` (`CtrlGitApp::queue_marking`), or the file an external merge
    /// `tool` resolved: those that still hold markers are asked about, and the next conflict
    /// opens when the merge tool shows one of them. `outcome` is unset when the job never ran.
    ConflictsMarked {
        paths: Vec<String>,
        tool: Option<String>,
        outcome: std::sync::Arc<std::sync::OnceLock<conflicts::MarkedResolved>>,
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

/// A Git action of `run_git_action_async` that ended: the repository it ran in, its label, its
/// outcome and, after a failure, the files left in conflict ([`conflicts_after`]).
///
/// Done, it may have more to say after "<label> completed" ([`ActionSaid`]).
pub type GitActionDone = (
    String,
    String,
    Result<Option<String>, String>,
    Option<Vec<String>>,
);

/// What an action of `run_git_action_async` gives back when it is done.
pub(crate) trait ActionSaid {
    /// What the status bar adds to "<label> completed".
    fn said(self) -> Option<String>;
}

impl ActionSaid for () {
    fn said(self) -> Option<String> {
        None
    }
}

impl ActionSaid for ctrlgit_core::ops::NotEntered {
    fn said(self) -> Option<String> {
        self.all_said()
    }
}

/// `said`, and what an action has to add.
fn with_more(said: String, more: Option<String>) -> String {
    match more {
        Some(more) => format!("{said}. {more}"),
        None => said,
    }
}

/// What the thread of a commit message gives back, for its repository.
#[derive(Debug)]
pub enum AiCommitAnswer {
    /// The recipient is known and the changes are being read: what the status says.
    Started(String),
    /// Nobody to send to (a CLI not installed, a model missing): why nothing was sent.
    NotStarted(String),
    /// The summary and the description, or why there are none.
    Message(Result<(String, String), String>),
    /// Prepared, and not sent: the changes may hold a password or a key, so the user is asked.
    Confirm(Box<ctrlgit_core::ai::AiCommitSend>),
}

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
    /// Commits of a line history, each with its diff of the lines.
    LineEntries {
        request: u64,
        entries: Vec<ctrlgit_core::ops::LineHistoryEntry>,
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
fn create_branch_job(name: &str, at: &str, checkout: bool, autostash: bool) -> Option<QueuedJob> {
    let (name, at) = (name.trim().to_string(), at.to_string());
    if !checkout {
        return queue(format!("Creating '{name}'"), None, move |root| {
            create_branch(root, &name, &at, false)
                .map(|_| format!("Created '{name}'"))
                .map_err(|e| failed(&format!("Could not create '{name}'"), e))
        });
    }
    let what = half_done::CheckingOut {
        target: name,
        how: half_done::How::Create { at },
    };
    what.job(autostash)
}

/// Checks out the local branch of `remote_branch` and resets it there ("Reset Local to Here"),
/// with the configured autostash.
fn reset_local_to_remote_job(remote_branch: &str, autostash: bool) -> Option<QueuedJob> {
    let what = half_done::CheckingOut {
        target: local_name_of_remote_branch(remote_branch).to_string(),
        how: half_done::How::ResetTo {
            remote: remote_branch.to_string(),
        },
    };
    what.job(autostash)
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
        .map_err(|e| failed("Stash save failed", e))
    })
}

/// [`stash_save_job`], as the dialog runs it: a stash of the whole working tree (not of paths,
/// nor of the staged changes) is asked about first when it would delete something
/// (`app/git_autostash.rs`).
fn stash_save_run(
    message: &str,
    staged_only: bool,
    include_untracked: bool,
    paths: Option<Vec<String>>,
) -> Option<DialogRun> {
    if staged_only || paths.is_some() {
        return DialogRun::job(stash_save_job(
            message,
            staged_only,
            include_untracked,
            paths,
        ));
    }
    let message = Some(message.trim().to_string()).filter(|m| !m.is_empty());
    Some(DialogRun::GitAutostash(
        git_autostash::GitAutostashRun::stash("Stashing", include_untracked, move |root| {
            stash_push_with_options(root, None, false, include_untracked, message.as_deref())
                .map(|_| "Saved changes to stash".to_string())
                .map_err(|e| failed("Stash save failed", e))
        }),
    ))
}

/// `git branch -d`; see [`JobFollowUp::DeleteBranch`].
fn delete_branch_job(name: &str) -> Option<QueuedJob> {
    let name = name.to_string();
    let follow_up = Some(JobFollowUp::DeleteBranch { name: name.clone() });
    queue(format!("Deleting '{name}'"), follow_up, move |root| {
        delete_branch(root, &name, false).map_err(|e| format!("Failed to delete branch: {e}"))
    })
}

/// What rewording a commit involves, as the reword dialog shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewordScope {
    /// The last commit: only its message changes.
    Head,
    /// The last commit, where a rebase stopped at its `edit`: the message changes inside the
    /// rebase, and an abort drops it with the rest (0.34 plan, D-B).
    HeadAtEditStop,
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
/// (repository root, job result, follow-up, conflicts) from the local Git worker. After a
/// failure, the files left in conflict, read on the worker's thread (`None`: not read, or
/// unreadable), so the UI never asks git itself whether the job stopped at conflicts.
type LocalJobResult = (
    String,
    Result<String, String>,
    Option<JobFollowUp>,
    Option<Vec<String>>,
);

/// The files left in conflict after `result`, read on the thread that ran the Git command: only
/// after a failure that was not a cancel, as success leaves nothing new to resolve.
fn conflicts_after<T>(root: &str, result: &Result<T, String>) -> Option<Vec<String>> {
    match result {
        Err(error) if !ctrlgit_core::git::exec::is_cancelled(error) => {
            get_unresolved_conflict_paths(root).ok()
        }
        _ => None,
    }
}

/// (request id, repository root, commit hash, detail or error) from a background load, the
/// detail with its files sorted and, for a commit with many files, their trees.
type CommitDetailMessage = (
    u64,
    String,
    String,
    Result<Option<(CommitDetail, Option<CommitTrees>)>, String>,
);

/// A file's diff from the worker: request id, repository, path and the diff.
type DiffMessage = (
    u64,
    String,
    String,
    Result<ctrlgit_core::ops::ShownDiff, DiffFailure>,
);

/// Why a diff from the worker isn't shown.
#[derive(Debug)]
pub enum DiffFailure {
    /// Git could not give it.
    Git(String),
    /// It would read this many bytes, over `ops::DIFF_SIZE_LIMIT`: shown only when asked.
    TooLarge(u64),
}

/// (request id, repository root, base, target, whether the target came before the base and they are
/// compared the other way round, changed files or error) from a background read of a multi-commit
/// selection.
type MultiFilesMessage = (
    u64,
    String,
    String,
    String,
    bool,
    Result<Vec<FileChange>, String>,
);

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
/// A sentence the status bar says again once the repository is read, instead of "Repository
/// refreshed" (which would replace it in the same second), with the repository it is about.
/// Another repository shown before that read says it at once, naming its repository
/// (`close_what_is_about_the_repository_left`): the read that comes is not of that repository
/// (phase 2b of the 0.34 plan).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AfterRead {
    pub message: String,
    /// The repository it is about: the one shown when it was said, the one being opened for a
    /// sentence about that opening, or empty for one about no repository.
    pub root: String,
    /// It names the repository it is about, or is about none: said as it is wherever it is
    /// said, never named again (phase 2c of the 0.34 plan).
    pub named: bool,
}

pub struct CachedRepo {
    pub root: String,
    pub state: RepoState,
    pub cursor: RefreshCursor,
    /// The lines of its rows, as the graph had them.
    pub lines: Option<crate::graph::full_layout::FullLayout>,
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
    PullMerge,
    PullFfOnly,
    PullRebase,
}

impl ToolbarFetchMode {
    pub const ALL: [ToolbarFetchMode; 5] = [
        ToolbarFetchMode::FetchAll,
        ToolbarFetchMode::Pull,
        ToolbarFetchMode::PullMerge,
        ToolbarFetchMode::PullFfOnly,
        ToolbarFetchMode::PullRebase,
    ];

    pub fn from_config(value: &str) -> Self {
        match value {
            "pull" => ToolbarFetchMode::Pull,
            "pullMerge" => ToolbarFetchMode::PullMerge,
            "pullFfOnly" => ToolbarFetchMode::PullFfOnly,
            "pullRebase" => ToolbarFetchMode::PullRebase,
            _ => ToolbarFetchMode::FetchAll,
        }
    }

    pub fn config_value(self) -> &'static str {
        match self {
            ToolbarFetchMode::FetchAll => "fetchAll",
            ToolbarFetchMode::Pull => "pull",
            ToolbarFetchMode::PullMerge => "pullMerge",
            ToolbarFetchMode::PullFfOnly => "pullFfOnly",
            ToolbarFetchMode::PullRebase => "pullRebase",
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            ToolbarFetchMode::FetchAll => "Fetch All",
            ToolbarFetchMode::Pull => "Pull (as set in Settings)",
            ToolbarFetchMode::PullMerge => "Pull (merge)",
            ToolbarFetchMode::PullFfOnly => "Pull (fast-forward only)",
            ToolbarFetchMode::PullRebase => "Pull (rebase)",
        }
    }
}

pub struct CtrlGitApp {
    pub repo_root: String,
    pub repo_state: Option<RepoState>,
    pub commit_limit: usize,
    /// [`Self::commit_limit`] as the refresh under way was asked for it.
    refresh_limit: usize,
    pub config: CtrlGitConfig,
    pub selected_hashes: HashSet<String>,
    /// The selection a repository had when it was left, given back on the return: its
    /// details (and what of it is gone) are settled when the first state of it arrives.
    pub(crate) restored_selection_pending: bool,
    pub commit_detail: Option<CommitDetail>,
    pub multi_commit_detail: Option<MultiCommitDetail>,
    /// How many of the commits selected were among the rows when `multi_commit_detail` was
    /// made: a refresh that brings more of them makes it again ([`Self::redo_selection_details`]).
    multi_detail_rows: usize,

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
    /// Where the rows appended since the hits were found start ([`Self::graph_search_rows_appended`]):
    /// only those are searched, not every loaded row again for each page.
    graph_search_unsearched: Option<usize>,
    /// How many rows the graph search has searched in all: what the tests and the benchmark
    /// watch.
    pub(crate) graph_search_rows_searched: usize,
    /// The hits of rows read again, found on the refresh's thread: (query, `graph_rows_epoch`,
    /// hits), taken by [`Self::update_graph_search`] for that query and those rows.
    graph_search_ahead: Option<(String, u64, Vec<String>)>,
    /// Bumped whenever the graph's rows are read again: new rows can match the old ones in
    /// count and first commit while holding other commits (a side branch rewritten).
    graph_rows_epoch: u64,
    pub graph_search_focus: bool,
    pub(crate) graph_funnel: graph_search::Funnel,
    /// What the graph is shown from, and where it goes (`app/graph_jump.rs`).
    pub(crate) graph_place: graph_jump::GraphPlace,
    graph_jump: Option<graph_jump::Jump>,
    graph_not_reached: Option<graph_jump::NotReached>,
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
    /// The dialog on screen. It is opened only in `app/open_dialog.rs`: by
    /// [`CtrlGitApp::open_dialog`] (and `offer_modal`, `show_dialog_over`, which go through it),
    /// and put back there when it was set aside (`show_pending_modal`, `apply_answer`); a test
    /// (`tests/dialog_openings.rs`) reads the sources and refuses it written elsewhere.
    pub prompt_modal: Option<PromptModal>,
    /// The repository the dialog on screen is about: the one shown where its action started
    /// ([`CtrlGitApp::open_dialog`]). Its buttons run there and nowhere else, and a switch to
    /// another repository closes it (review 2026-11-26, A3).
    pub(crate) prompt_modal_root: Option<String>,
    /// Counts the dialogs shown, one number each: the keyboard focus goes to a dialog's safe
    /// button once per dialog, not once per title (review 2026-11-26, M11).
    pub(crate) prompt_modal_instance: u64,
    /// The last number given to a dialog: a dialog set aside comes back with its own number,
    /// and the next one shown still gets a new one.
    dialog_numbers: u64,
    /// While the answer of a thread is applied ([`CtrlGitApp::apply_answer`]): the dialog on
    /// screen then, with its repository and its number, set aside so the answer cannot replace
    /// it, which its checks still see ([`CtrlGitApp::dialog_open`]).
    answer_under_dialog: Option<(PromptModal, Option<String>, u64)>,
    /// The reads started with [`CtrlGitApp::read_once_then`] still running, by repository and
    /// name: a second one waits for no answer of its own (Delete held on a commit, a button
    /// double-clicked, review 2026-11-26, M11). The same read of another repository is not held
    /// back by it (R12).
    reads_in_flight: HashSet<(String, std::borrow::Cow<'static, str>)>,
    /// The dialog whose **Browse…** opened the file picker answering on `patch_file_pick_rx`:
    /// its repository and number. The file picked goes to that dialog only, on screen or set
    /// aside (review 2026-11-26, R13).
    file_pick_asker: Option<(String, u64)>,
    /// Who opened the folder picker answering on `clone_dest_pick_rx` (R13).
    folder_pick_asker: Option<PickAsker>,
    /// A folder picked in *Open Repository* (its dialog is the system's, on a thread) while a
    /// dialog of CtrlGit was open: it opens once that one is answered, never under it (review
    /// 2026-11-26, A3).
    picked_folder_waiting: Option<PathBuf>,
    /// What *Test Patch* of the Apply Patch dialog found, for the patch and choices it tested:
    /// given to the dialog on the next frame (an answer may not change the dialog shown).
    patch_check: Option<(
        PathBuf,
        ctrlgit_core::ops::PatchApply,
        Result<String, String>,
    )>,
    /// What the panel of the nested repository selected shows, read on a thread
    /// (`nested_repos`).
    nested_panel: Option<nested_repos::NestedPanel>,
    /// A Discard of submodule rows waits for the read of what a discard of files would leave
    /// ([`CtrlGitApp::request_destructive`]): one at a time.
    discard_submodules_read: bool,
    /// The dialogs background answers opened while another was on screen, each with the
    /// repository it is about: shown once the one before is answered, in the order they came,
    /// never in its place (`offer_modal`); a dialog set aside by *Quit CtrlGit?* waits here too.
    /// Only the shown repository's are shown; a switch drops the others. The number is the
    /// dialog's own for one set aside, kept when it comes back; 0 for one never shown.
    pub(crate) pending_modal: std::collections::VecDeque<(String, u64, PromptModal)>,
    /// The menu opened where a branch was dropped on another one, about the repository in its
    /// `root`: it counts as a dialog (`dialog_on_top`), and a switch closes it (review
    /// 2026-11-26, R11).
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
    /// The same text as the file view shows it, or why it has none yet: being read, or too
    /// large to read unasked.
    editor_file_text: FileText,
    /// The read of the working-tree file of the file view in flight (`app/file_reads.rs`).
    editor_reading: Option<file_reads::InFlight>,
    /// When and how large the working-tree file of the file view was when it was read: a
    /// refresh reads it again when these changed (review 2026-11-18, M18).
    editor_file_stamp: Option<(std::time::SystemTime, u64)>,
    /// The file view's blame.
    pub editor_blame: file_reads::BlameView,
    pub editor_blame_active: bool,
    /// The file whose editor was drawn on the last frame ([`crate::inspector::code_editor::shown_editor`]),
    /// read once at the start of each frame: what Ctrl+F and the palette's *Edit: Find* search.
    shown_editor: Option<String>,
    pub editor_edit_mode: bool,
    /// The file view shows its Markdown preview instead of its text. Kept for the next
    /// Markdown file opened, as the last choice.
    pub editor_preview: bool,
    /// The commit the file view shows its file at (read-only); `None` for the working tree.
    pub editor_revision: Option<String>,
    /// A file of a commit being read for the file view.
    editor_revision_read: Option<markdown_view::RevisionRead>,
    /// Where the preview's links came from, to go back to (Alt+←, the mouse's back button).
    pub preview_back: Vec<markdown_view::PreviewPlace>,
    /// The back keys of this frame (the mouse's back button, Alt+←) are not the views': a dialog,
    /// the palette or a menu is on top (they reach nothing behind it), or the mouse's back button
    /// went back already, out of Settings, and the graph tab shown in its place does not take it
    /// again.
    back_keys_taken: bool,
    /// The change whose diff the preview was opened from: turning the preview off goes back
    /// to it.
    preview_origin: Option<markdown_view::PreviewOrigin>,
    /// The Markdown preview's documents, its place in the one shown, its images.
    pub markdown: crate::markdown::Markdown,
    /// The setting of the Mermaid diagrams last followed: a change resets the view's switch.
    mermaid_setting_seen: Option<bool>,
    pub diff_blame_active: bool,
    /// The open diff's blame.
    pub diff_blame: file_reads::BlameView,
    /// The diff's file shown whole instead of its changes: editable for a working-tree file,
    /// as committed for a commit's.
    pub diff_file_mode: bool,
    /// Working-tree files open in the editor, by path, with their unsaved edits.
    pub editors: HashMap<String, CodeEditor>,
    /// Why the working-tree file at this path could not be opened in the editor: said by the
    /// file view without trying again every frame (each try opens the file; code review
    /// 2026-11-25, M22). Tried again when the file view is turned on, and after a refresh that
    /// read the working tree.
    pub(crate) editor_open_error: Option<(String, String)>,
    /// The committed file the File mode shows: (revision, path, its text).
    diff_file_snapshot: Option<(String, String, FileText)>,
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
    /// The open diff as git gave it, when its text is not it: what the lines picked are found in.
    pub diff_bytes: Option<std::sync::Arc<[u8]>>,
    /// Why no line nor hunk of the open diff can be staged, unstaged or discarded.
    pub diff_lines_off: Option<&'static str>,
    /// Why git could not give the diff of the file named first, shown in the diff panel in place
    /// of "no differences".
    pub diff_error: Option<(String, String)>,
    /// The file named first has a diff too large to read unasked, of this many bytes.
    pub diff_too_large: Option<(String, u64)>,
    /// The files (repository, path) whose large diff the user asked to see anyway.
    large_files_shown: HashSet<(String, String)>,
    /// Whether the diff view and the file view were open last frame: when one closes, it
    /// frees its layouts.
    views_open: (bool, bool),
    /// When the open diff is shown without its whitespace-only changes: the diff shown, the
    /// diff as git gave it and where each shown line is in it, so selected lines are staged,
    /// unstaged or discarded from the real diff.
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
    /// The reads asked for the file view and the blames: each one's number.
    file_reads_asked: u64,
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
    /// The side panels' widths this frame (`panel_widths`), read before the sidebar is drawn.
    side_panels: panel_widths::SidePanels,
    /// The interactive cherry-pick / rebase editor, shown in place of the graph while open.
    pub rebase_editor: Option<RebaseEditorState>,
    pub settings_state: SettingsState,
    pub clone_repo_modal: CloneRepoModal,
    pub command_palette: CommandPaletteModal,
    pub console_state: ConsoleDrawerState,
    pub terminal_state: TerminalDrawerState,

    pub status_message: Option<(String, Instant)>,
    /// The repository the status message is about without naming it: the one shown when it was
    /// said ([`Self::set_status`]); empty when it names its repository or is about none
    /// ([`Self::set_status_named`]). Still on screen when that repository is left, it is said
    /// again naming it (phase 2c of the 0.34 plan).
    status_about: String,
    /// The status bar said the system keychain was given up on ([`Self::say_keychain_given_up`]).
    keychain_given_up_said: bool,
    pub watcher_tx: crossbeam_channel::Sender<String>,
    pub watcher_rx: Receiver<String>,
    pub _watcher_handle: Option<WatcherHandle>,

    pub is_refreshing: bool,
    pub refresh_epoch: u64,
    /// *Refresh* asked by the user reads every commit again.
    pub reads_from_nothing: refresh::ReadsFromNothing,
    /// When the refresh in flight, or the last one, started.
    pub(crate) refresh_started_at: Instant,
    /// When the read of the list of changes on screen started: the list is the disk as it was
    /// then or later. `None` until a refresh of the repository shown answered. What git's
    /// autostash may delete is read from that list only while it is fresh
    /// (`app/git_autostash.rs`, the release review of 2026-12-07, I1).
    pub(crate) working_read_at: Option<Instant>,
    /// What the selection is followed from while something writes to the repository shown.
    follow_from: refresh::FollowFrom,
    /// When the window last got the focus back: a list read before then may miss what was done
    /// meanwhile in a terminal.
    pub(crate) focus_regained_at: Option<Instant>,
    pub last_periodic_refresh: Instant,
    pub last_refresh_interval_seconds: u32,
    pub refresh_tx: crossbeam_channel::Sender<RefreshMessage>,
    pub refresh_rx: crossbeam_channel::Receiver<RefreshMessage>,
    /// What the last refresh saw; lets the periodic refresh skip unchanged history.
    pub refresh_cursor: Option<RefreshCursor>,
    /// A full refresh was requested while another refresh was running.
    pub pending_full_refresh: bool,
    /// The last refresh could not read the repository (its folder is gone): no more commits are asked for
    /// until one can.
    pub(crate) last_read_failed: bool,
    pub(crate) press: messages::Press,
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
    /// A repository asked to open in the current tab (a click in the Repositories view), and
    /// the repository whose tab it takes: applied when it really opens, after any question
    /// asked on the way, and only if that tab is still the one being left.
    tab_to_replace: Option<(String, String)>,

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
    /// The Hex toggle's choice and the file it was made for: another file opens as what it is.
    pub hex_diff_override: Option<(String, bool)>,
    /// The diff text last checked for binary content, and the answer (`diff_text_is_binary`).
    binary_diff_seen: std::cell::RefCell<Option<(std::sync::Weak<str>, bool)>>,
    pub active_diff_source: Option<DiffSource>,

    /// Local Git jobs, one worker per repository: one at a time, in click order, so a commit
    /// never runs before the staging clicked just before it; and every write to a repository
    /// (the Git actions too) one at a time (`repo_work`).
    repo_work: repo_work::RepoWork,
    pub local_result_rx: crossbeam_channel::Receiver<LocalJobResult>,
    /// The local jobs queued or running in every repository, for quitting and the repaint;
    /// one repository's are `repo_work.pending_in(root)`.
    pub local_jobs_pending: usize,
    /// The repositories where a Save of the merge tool, a conflict's side, its base or a
    /// restart is queued or running, with its label: one at a time there, and a second click
    /// says to wait instead of running twice (`conflicts::save_conflict_output`,
    /// `keep_conflict_version`, `restart_conflicts`).
    conflict_jobs: HashMap<String, conflicts::ConflictJob>,
    /// The files being marked resolved, queued or running, with their repository: one entry a
    /// job, in click order (`conflicts::queue_marking`).
    conflicts_marking: Vec<(String, Vec<String>)>,
    /// What the rerere line being read on a thread is about (`read_rerere_line`).
    rerere_reading: Option<crate::inspector::operation_panel::RerereKey>,
    /// The conflict asked and not yet in the merge tool (`conflict_opening.rs`).
    conflict_opening: Option<conflict_opening::ConflictOpening>,
    /// The opening whose file is being read on a thread: one at a time.
    conflict_read: Option<u64>,
    /// The openings asked so far: the number of the last one.
    conflict_openings: u64,
    /// The refresh (`refresh_epoch`) in flight when a job of a repository no longer shown said
    /// how it went: that refresh landing does not say "Repository refreshed" over it.
    refresh_quiet_epoch: Option<u64>,

    pub commit_detail_tx: crossbeam_channel::Sender<CommitDetailMessage>,
    pub commit_detail_rx: crossbeam_channel::Receiver<CommitDetailMessage>,
    pub commit_detail_request_id: u64,
    /// Reads the details of the commit selected, the newest request only (`latest`).
    detail_reader: latest::LatestReader,
    /// Reads the diff of the file selected, the newest request only.
    diff_reader: latest::LatestReader,
    /// The commit whose details are being loaded; the inspector shows a spinner meanwhile.
    pub commit_detail_loading: Option<String>,
    /// The request of the details of the commit double-clicked (`commit_detail_request_id`):
    /// its first changed file opens when they arrive. The details of any other request (a commit
    /// clicked since, or another repository's) open nothing (phase 2b of the 0.34 plan).
    pub open_first_file_on_detail: Option<u64>,
    /// Wakes the window when a background read finishes, instead of waiting for the next poll.
    pub repaint: egui::Context,
    /// The *Create Pull Request* window, while open (`app/create_pull_request.rs`).
    pub create_pr: Option<crate::modals::create_pull_request::CreatePullRequestWindow>,
    /// What was typed in a *Create Pull Request* window closed before creating it (Esc, Cancel,
    /// *Add Account…*, another repository): it comes back when the window opens again for the
    /// same branch.
    pub(crate) create_pr_kept: Option<create_pull_request::KeptPullRequestText>,
    /// *Search Code* (`git grep` at a commit), while open (`app/code_search.rs`).
    pub(crate) code_search: Option<code_search::CodeSearch>,
    /// *Range-Diff* (`git range-diff`), while open (`app/range_diff.rs`).
    pub(crate) range_diff: Option<range_diff::RangeDiff>,
    /// The *Performance Report* while it measures (`app/perf_report.rs`); `None` costs nothing.
    pub(crate) perf_report: Option<Box<perf_report::PerfReport>>,
    /// Its window once done.
    pub(crate) perf_report_window: Option<perf_report::PerfReportWindow>,
    /// While the report times a stage or a discard: a job queued now is not started, and the
    /// moment it reached the queue is kept here (`queue_local_job_in`).
    pub(crate) measure_only: Option<Option<Instant>>,
    /// Where the sidebar and the inspector were drawn last, for the report's wheel events.
    pub(crate) perf_sidebar_rect: Option<Rect>,
    pub(crate) perf_inspector_rect: Option<Rect>,
    /// The report moved the pointer: it leaves the window on the next frame.
    pub(crate) perf_pointer_gone: bool,
    /// The lines a wheel notch scrolls in the system's mouse settings (Windows), read at the
    /// start and each time the window comes back to the front, where they may have changed.
    system_wheel: crate::scroll::SystemWheel,
    /// Whether a trackpad gesture is going on, as egui sees it (`scroll::PixelGesture`).
    pixel_gesture: crate::scroll::PixelGesture,
    /// The file *Take File from Branch…* replaces, while the palette asks the branch.
    take_file_path: Option<String>,
    /// The local branch *Set Upstream…* sets, while the palette asks the remote branch.
    upstream_of: Option<String>,
    /// A *Save This Version As…* waiting for its place (`app/restore_file.rs`).
    save_version_pick: Option<restore_file::SaveVersionPick>,
    /// The git CtrlGit runs: missing or too old, the graph says so in a banner.
    git_check: git_check::GitCheck,
    /// A large repository: its health, the note above the graph, the Sparse Checkout window.
    pub(crate) large_repo: large_repo::LargeRepo,
    /// The repository whose note on git's out-of-date view was dismissed, until it is found
    /// out of date again (`git_view.rs`).
    git_view_note_dismissed: Option<String>,
    /// The note on the parts that can't be read, dismissed: its repository, and what it said.
    unread_note_dismissed: Option<(String, Vec<ctrlgit_core::types::UnreadPart>)>,
    /// Receives what git and ssh ask (credentials, passphrases, unknown hosts).
    askpass: Option<ctrlgit_core::askpass::AskpassServer>,
    /// The question on screen.
    pub askpass_dialog: Option<crate::askpass_dialog::AskpassDialog>,
    /// The git commands whose "Should I try again?" about a file in use is answered no without
    /// asking (*Skip All*); the last few, a command's name is never reused.
    retries_skipped: std::collections::VecDeque<String>,
    /// Graph column widths or visibility changed and are not saved yet.
    graph_columns_unsaved: bool,
    /// "Collapse unchanged regions" as the diffs on screen were read.
    diff_collapse_unchanged: bool,
    pub window_focused: bool,
    /// The next incremental refresh reads the submodules' working trees whatever their
    /// interval (`ctrlgit.submodules.statusIntervalSeconds`): set when the window comes back.
    pub(crate) read_submodules_next: bool,

    /// Results of the external merge tool: the repository, the file and what happened once the
    /// tool closed.
    pub merge_tool_tx:
        crossbeam_channel::Sender<(String, String, Result<MergeToolOutcome, String>)>,
    pub merge_tool_rx:
        crossbeam_channel::Receiver<(String, String, Result<MergeToolOutcome, String>)>,
    /// What the external diff tool left once closed, in which repository: its name, or why it
    /// failed.
    pub diff_tool_tx: crossbeam_channel::Sender<(String, Result<String, String>)>,
    /// The pull requests' switches of Settings as last acted on (on, read automatically): a
    /// change made on the Settings page is followed on the next frame.
    pull_requests_settings_seen: (bool, bool),
    /// The generation of the pull request reads: turning them off (or leaving the repository)
    /// bumps it, and an answer read under an older one is dropped instead of filling the list
    /// again.
    pull_requests_epoch: u64,
    pub diff_tool_rx: crossbeam_channel::Receiver<(String, Result<String, String>)>,
    pub auto_fetch_tx: crossbeam_channel::Sender<(String, Result<(), String>)>,
    pub auto_fetch_rx: crossbeam_channel::Receiver<(String, Result<(), String>)>,
    /// The repository whose background fetch runs, one at a time: busy there only, whichever
    /// repository is shown.
    pub auto_fetch_running: Option<String>,
    pub next_auto_fetch: Instant,
    /// The last background fetch failed; the error is reported once, not on every retry.
    pub auto_fetch_failing: bool,

    /// Results of `run_git_action_async`.
    pub git_action_tx: crossbeam_channel::Sender<GitActionDone>,
    pub git_action_rx: crossbeam_channel::Receiver<GitActionDone>,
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
    /// The working trees (by their folder and `trust::check_key`, their own Git folder) found this
    /// session to run no command of their own: not looked at again until CtrlGit restarts.
    trust_checked: HashSet<String>,
    /// What the reads of nested repositories found this session of their commands
    /// (`ops::NestedTrust`, without the trusted ones, taken from the settings when read): those
    /// that run none, and the commands of the others, whose panel reads no status. Not looked
    /// at again until CtrlGit restarts.
    nested_answers: ctrlgit_core::ops::NestedTrust,
    /// The repository whose commands are being looked at before it opens
    /// ([`Self::start_trust_check`]): its path, its trust key and the answer to come (the
    /// commands, and the working tree's `trust::check_key` read with them when it did not change).
    trust_check: Option<(
        String,
        String,
        crossbeam_channel::Receiver<(Vec<ctrlgit_core::trust::RepoCommand>, Option<String>)>,
    )>,
    /// The repository being looked at is the one CtrlGit started with: it opens as at startup.
    trust_at_startup: bool,
    /// Work not saved was already asked about (or there was none) when the trust check began:
    /// work begun during the check is asked about before the repository opens over it (review
    /// of the 0.34, minor 13).
    trust_unsaved_asked: bool,
    /// The warnings of the start that wait for the trust check of the repository CtrlGit
    /// started with: said once it opens, or once the user chose not to open it
    /// ([`Self::say_startup_warnings`]).
    startup_warnings: Vec<String>,
    /// The repository CtrlGit starts with was asked for, by a path or by the folder it was
    /// started in, not reopened as the last one: it enters *Recent* as it opens.
    asked_at_startup: bool,
    /// Key of the conflict step that was already auto-opened, so background refreshes do not
    /// reopen the merge tool after the user closes it on the same commit.
    last_auto_opened_conflict_key: Option<String>,
    /// The stop the repository shown was left at, and the file its merge tool showed then
    /// (`RepoView::conflict_stop`), until its first read says whether it is still there.
    conflict_stop_left: Option<(String, Option<String>)>,
    /// The repository whose stop was shown as soon as git stopped (`show_stop_at_once`): its
    /// next read records the stop as shown instead of showing it again.
    stop_shown_at_once: Option<String>,
    /// The repository where a stash applied in conflict is remembered (`ops::StashApplied`):
    /// forgotten there once nothing is in conflict (`forget_resolved_stash_apply`).
    stash_apply_root: Option<String>,
    /// The sidebar shown or hidden by hand while the merge tool is open: for this time only
    /// (`ctrlgit.conflicts.fillWindow`).
    conflict_sidebar_override: Option<bool>,
    /// The inspector shown or hidden by hand while the merge tool is open, for this time only.
    conflict_inspector_override: Option<bool>,
    /// The sidebar shown or hidden by hand while a file's diff or contents are open.
    code_sidebar_override: Option<bool>,
    /// A file fills the centre and no menu is open: the sidebar steps aside only then, since
    /// a right-click on a file opens it and its menu together, and the layout moving under
    /// the menu would close it.
    code_view_settled: bool,
    /// The open file was picked in the sidebar's Files tab: the file tree stays beside it and
    /// the inspector steps aside instead ([`Self::files_view_open`]).
    editor_from_files: bool,
    /// The inspector shown or hidden by hand while a file picked in the Files tab is open.
    files_inspector_override: Option<bool>,
    /// Set after an Undo; Redo restores it until another Git action runs.
    pub redo_available: bool,
    /// The last interactive cherry-pick of each repository, by root, and once it has finished
    /// the commits it made: the graph selects them (interface review 0.33, F3), there only, and
    /// only over the selection it started from.
    pub(crate) picked_commits: HashMap<String, Picking>,
    /// What a *Continue* or a *Skip* was refused for, until its question opens.
    pub(crate) commands_to_ask: commands_ahead::CommandsToAsk,
    /// The theme colors last applied, so a theme picked in Settings repaints on the next frame.
    applied_theme: Option<crate::theme::ThemeColors>,
    /// The hosting accounts last given to git (`account_credentials`), so they are given again
    /// only when Settings change them, not every frame.
    applied_accounts: Option<ctrlgit_core::config::IntegrationsConfig>,
    /// The UI zoom factor last applied, kept in sync with `config.ui_zoom_factor` and `ctx.zoom_factor()`.
    applied_zoom: f32,
    /// The window's state between launches, saved here (`window_state`).
    window_state: crate::window_state::WindowState,
    /// How wide the title bar's right zone (the panel toggles and the Settings gear) was drawn on
    /// the last frame: the next frame keeps it that much room (`render_top_bar`). 0 before the
    /// first frame.
    top_bar_right_w: f32,
    /// The repository tabs' names and widths, measured when they change (`repo_tab_bar`).
    tab_bar: repo_tab_bar::TabBarMeasures,
    pub status_after_refresh: Option<AfterRead>,
    /// Stage, Unstage and Discard jobs git reported done, compared with the state the refresh
    /// after them reads (`action_check`).
    expectations: Vec<action_check::Expectation>,
    /// Set when the queue of jobs drained and its refresh started: the next state read comes
    /// after every job of `expectations`.
    expectations_due: bool,
    /// What each repository's working tree held when its current run of jobs and Git actions
    /// started (`action_check::BeforeWrites`): dropped when they end, kept for a cancel.
    before_writes: HashMap<String, action_check::BeforeWrites>,
    /// A command of the repository shown stopped while it was updating the files, waiting for
    /// the state read once nothing runs there; `half_done_due` once that refresh started.
    half_done: Option<action_check::HalfDone>,
    /// A repository hook stopped an action with nothing left in progress (`pre-push`,
    /// `pre-rebase`): the note above the graph, with the way on (`app/hooks.rs`).
    hook_notice: Option<hooks::HookNotice>,
    /// An action of the repository shown that a hook may have stopped while another one was
    /// shown: said by the first read of it (`settle_hook_notes`).
    hook_unread: Option<hooks::UnreadHookStop>,
    /// The last action a hook may refuse before anything is in progress, kept to run it again
    /// without hooks.
    retryable: Option<hooks::Retryable>,
    /// The actions running without hooks, by repository and label: a failure of theirs is
    /// never put on a hook.
    hooks_off: Vec<(String, String)>,
    /// The last push started (a branch, forced or not, or tags), kept to push it again without
    /// hooks when `pre-push` refuses it.
    last_push: Option<hooks::LastPush>,
    /// The next push [`CtrlGitApp::start_push`] starts runs without hooks (taken by it), only
    /// while the branch refused is still checked out.
    push_without_hooks_next: Option<hooks::HooklessPush>,
    half_done_due: bool,
    /// The repositories whose rebase a read saw end (or read for the first time), where files
    /// set aside for a rebase may wait to be put back (`conflicts::settle_put_back`): each
    /// checked once it is shown and nothing of CtrlGit's runs there.
    put_back_due: std::collections::HashSet<String>,
    /// The autostashes of a checkout seen first in a list of stashes: one there when its repository
    /// is opened was left by a CtrlGit closed halfway, and is said once (`note_left_autostash`).
    autostashes_seen: std::collections::HashSet<String>,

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
    /// The answers of the pull request reads: the generation they started under
    /// (`pull_requests_epoch`), the repository, the service and the list.
    pub pull_requests_tx: crossbeam_channel::Sender<(
        u64,
        String,
        ctrlgit_core::ForgeProvider,
        Result<Vec<ctrlgit_core::PullRequestItem>, String>,
    )>,
    pub pull_requests_rx: crossbeam_channel::Receiver<(
        u64,
        String,
        ctrlgit_core::ForgeProvider,
        Result<Vec<ctrlgit_core::PullRequestItem>, String>,
    )>,
    pub ai_generating: bool,
    pub ai_commit_tx: crossbeam_channel::Sender<(String, AiCommitAnswer)>,
    pub ai_commit_rx: crossbeam_channel::Receiver<(String, AiCommitAnswer)>,
    /// The AI's answers about the conflicts of a file: the repository, the file and the answer.
    pub ai_conflicts_tx: crossbeam_channel::Sender<AiConflictsAnswer>,
    pub ai_conflicts_rx: crossbeam_channel::Receiver<AiConflictsAnswer>,
    /// The last request about conflicts, so that a late answer is not taken for the next one's.
    ai_conflicts_request: u64,
    /// The repository and the file to save as soon as the merge tool draws it, the user having
    /// agreed (*Save anyway*) while a conflict's version was being kept there. Only there: the
    /// switch to another repository drops it (`close_what_is_about_the_repository_left`).
    merge_save_queued: Option<(String, String)>,
    /// The answer to **File Changed on Disk** (repository, file, `true` for *Overwrite*, `false`
    /// for *Reload from Disk*), run on the next frame in that repository
    /// ([`Self::answer_conflict_changed`]); the switch to another repository drops it.
    conflict_changed_answer: Option<(String, String, bool)>,
    /// `Ctrl+S` pressed this frame with the merge tool open, for the merge tool drawn after it.
    merge_save_keyed: bool,
    /// Signatures of the graph's rows on screen, checked on a thread (`ops::signature_statuses`):
    /// the repository, the hashes asked and what git answered.
    signature_tx: crossbeam_channel::Sender<SignatureAnswer>,
    signature_rx: crossbeam_channel::Receiver<SignatureAnswer>,
    signature_in_flight: bool,
    /// The CI status of the commits on screen, read on a thread (`app/ci_status.rs`).
    pub(crate) ci: ci_status::CiReader,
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
    /// Reads a click asked for, done on a thread (`app/click_reads.rs`).
    read_answers_tx: crossbeam_channel::Sender<click_reads::ReadAnswer>,
    read_answers_rx: crossbeam_channel::Receiver<click_reads::ReadAnswer>,
    /// How many of them are still reading.
    pub(crate) reads_pending: usize,
    /// How many guard reads of a discard's confirmation were started: the number of the latest
    /// ([`prompt_modal::GuardRead::Reading`]).
    guard_reads: u64,
    /// The latest release of CtrlGit, looked for once a day (`app/update_check.rs`).
    pub(crate) update_check: update_check::UpdateCheck,
    /// The animation over the window while it starts, or played again (`crate::splash`).
    pub(crate) splash: Option<crate::splash::Splash>,
}

type SignatureAnswer = (
    String,
    Vec<String>,
    Result<Vec<(String, ctrlgit_core::types::SignatureStatus)>, String>,
);

pub use ctrlgit_core::CommitSearchQuery;

impl CtrlGitApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_repo: Option<PathBuf>) -> Self {
        // The first frame does not wait for the keychain: its tokens come a moment later
        // (`fill_pending_secrets`), and the reads that need them wait on their own threads.
        let (config, problem) = load_config_checked_without_waiting();
        // Only the window: tests keep nothing in the user's folder.
        ctrlgit_core::ops::keep_commands_in(Some(
            ctrlgit_core::config::get_config_path()
                .with_file_name(ctrlgit_core::ops::REBASE_COMMANDS_FILE),
        ));
        let mut app = Self::from_context(&cc.egui_ctx, initial_repo, config);
        if let Some(saved) = crate::window_state::WindowState::restored(cc.storage) {
            app.window_state.seed(saved.normal_geometry);
        }
        if let Some(problem) = problem {
            app.say_at_startup(config_problem_message(&problem));
        }
        // git and ssh ask their questions by running this executable (apps/ctrlgit/src/main.rs).
        // Only here: in tests the executable is the test binary.
        if let Some(server) = app.askpass.as_ref() {
            server.set_program(std::env::current_exe().ok());
        }
        // A `.cmd` or `.bat` diff tool is started by this executable too (review 2026-11-18, W1).
        ctrlgit_core::difftool::set_tool_launcher(std::env::current_exe().ok());
        // Only the window looks for new versions by itself: tests never reach GitHub.
        app.update_check.automatic = true;
        // Only the window opens with the animation: a test's first frames are the interface.
        let pace = crate::splash::Pace::from_setting(&app.config.startup_animation);
        app.play_startup_animation(pace);
        app
    }

    /// The window's state for eframe's saves: the executable tells it how the window was
    /// created (`apps/ctrlgit/src/main.rs`).
    pub fn window_state(&mut self) -> &mut crate::window_state::WindowState {
        &mut self.window_state
    }

    /// Plays the next of the startup animation's seals at `pace` over the window, and makes
    /// the one after it the next. Kept in memory: the config is saved on the way out, so the
    /// start writes no file.
    pub(crate) fn play_startup_animation(&mut self, pace: crate::splash::Pace) {
        let variant = crate::splash::variant_for(self.config.startup_animation_next);
        self.splash = crate::splash::Splash::start(pace, variant);
        if self.splash.is_some() {
            self.config.startup_animation_next = crate::splash::next_after(variant);
        }
    }

    fn from_context(
        ctx: &egui::Context,
        initial_repo: Option<PathBuf>,
        config: CtrlGitConfig,
    ) -> Self {
        // The thread the window runs on (in the tests, the one that drives the app): what it
        // asks of git and of the disk is counted from here (M3, `WindowThreadWork`).
        ctrlgit_core::git::exec::mark_window_thread();
        configure_theme(ctx);
        // Before the first refresh below, so it already runs the chosen git and reader.
        ctrlgit_core::git::exec::set_git_executable(config.custom_git_executable());
        ctrlgit_core::git::inproc::set_enabled(config.git_in_process_reads);
        ctrlgit_core::git::exec::set_skip_hooks_when_replaying(
            config.git_skip_hooks_when_replaying,
        );
        ctrlgit_core::trust_nested::set_trusted(&config.trusted_repositories);
        ctrlgit_core::askpass::set_save_credentials(config.git_save_credentials);
        ctrlgit_core::ssh::set_ssh(
            &config.ssh_mode,
            &config.ssh_private_key_path,
            &config.ssh_strict_host_key_checking,
        );
        ctrlgit_core::ssh::passphrase::set_storage(
            ctrlgit_core::ssh::passphrase::PassphraseStorage::from_setting(
                &config.ssh_passphrase_storage,
            ),
        );
        let initial_zoom = normalize_zoom_factor(config.ui_zoom_factor);
        crate::theme::start_at_zoom(ctx, initial_zoom);
        let limit = config.initial_load_commits as usize;

        // A folder inside a repository (Explorer's "Open in CtrlGit" on a subfolder) opens the
        // repository, found on disk with no git (`repository_to_open`; git only for a folder in
        // a submodule's or a linked worktree's Git folder). A bare repository, or a folder in no
        // repository, is said and not opened: it has no working tree, and every git there fails.
        let mut not_opened_given = None;
        let given = initial_repo
            .as_ref()
            .and_then(|p| canonical_path(p).ok())
            .and_then(|p| {
                if ctrlgit_core::git::discover::is_bare_repository(&p) {
                    not_opened_given = Some(repo_tabs::bare_repository_not_opened(&p));
                    return None;
                }
                let Some(root) = ctrlgit_core::git::discover::repository_to_open(&p) else {
                    not_opened_given = Some(repo_tabs::not_a_repository_not_opened(&p));
                    return None;
                };
                let root = canonical_path(&root).unwrap_or(root);
                Some(root.to_string_lossy().to_string())
            });
        let given_here = given.is_some();
        let startup = repo_tabs::startup_tabs(given, &config, repo_tabs::has_dot_git);
        let asked_at_startup = given_here || startup.active.is_none();
        let root_str = startup.active.unwrap_or_else(|| {
            // A folder given and not opened (not there, a bare repository, no repository) leaves
            // the first screen and the reason, not the folder CtrlGit was started in shown in
            // its place.
            if initial_repo.is_some() {
                return String::new();
            }
            // The repository the folder is in, as for a folder given: a subfolder or a folder in
            // `.git` opened as a repository of its own, with no trust question, while git there
            // ran the settings of the repository above (counter-review of the screen tests of
            // 2026-12-01). A folder in none (the home folder a terminal starts in, the `/` of a
            // launcher) leaves the first screen: it was opened as a repository, and its fifteen
            // reads failed at every refresh (first start, 2026-12-01). Git runs only when a
            // `.git` is there to be found.
            std::env::current_dir()
                .ok()
                .filter(|d| !ctrlgit_core::git::discover::is_bare_repository(d))
                .and_then(|d| ctrlgit_core::git::discover::repository_to_open(&d))
                .map(|root| canonical_path(&root).unwrap_or(root))
                .map(|root| root.to_string_lossy().to_string())
                .unwrap_or_default()
        });

        let mut open_repo_tabs = startup.tabs;
        if open_repo_tabs.is_empty() && !root_str.is_empty() {
            open_repo_tabs.push(root_str.clone());
        }
        let not_reopened = (!startup.skipped.is_empty()).then(|| {
            format!(
                "Not reopened, no longer a Git repository: {}",
                startup.skipped.join(", ")
            )
        });
        // A folder given that is not there (a mistyped path, a share not mounted): said, not
        // replaced by the last repository without a word.
        let not_found = initial_repo
            .as_ref()
            .filter(|path| canonical_path(path).is_err())
            .map(|path| format!("Not opened, not found: {}", path.display()))
            .or(not_opened_given);
        let not_reopened = match (not_found, not_reopened) {
            (Some(missing), Some(skipped)) => Some(format!("{missing}. {skipped}")),
            (missing, skipped) => missing.or(skipped),
        };
        let mut config = config;
        // Saved tabs are repositories: not the folder CtrlGit was started in when it is none.
        config.open_repo_tabs = open_repo_tabs
            .iter()
            .filter(|tab| repo_tabs::has_dot_git(tab))
            .cloned()
            .collect();
        let blame_options = (
            config.blame_enabled,
            config.blame_ignore_whitespace_and_moves,
        );
        let diff_collapse_unchanged = config.flow_diff_collapse_unchanged;
        set_collapse_unchanged(diff_collapse_unchanged);
        // The last repository becomes the one shown once it opens (`open_at_startup`, or the
        // trust question's *Trust and Open*): one refused with *Don't Open* was kept as the last
        // and asked about again at every start (review 2026-12-01b, M3).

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
        let (diff_tool_tx, diff_tool_rx) = unbounded();
        let pull_requests_settings = (config.pull_requests_enabled, config.pull_requests_auto_load);
        let (diff_tx, diff_rx) = unbounded();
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
        let (read_answers_tx, read_answers_rx) = unbounded();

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
        let update_check = update_check::UpdateCheck::from_config(&config);
        let (message_history, history_problem) = message_history::load_message_history();
        let mut app = Self {
            repo_root: root_str.clone(),
            repo_state: None,
            commit_limit: limit,
            refresh_limit: limit,
            config,
            selected_hashes: HashSet::new(),
            restored_selection_pending: false,
            commit_detail: None,
            multi_commit_detail: None,
            multi_detail_rows: 0,

            active_tab: AppTab::Graph,
            reflog_state: reflog_view::ReflogState::default(),
            search_query: String::new(),
            graph_search_open: false,
            graph_search_filter: false,
            graph_search_hits: Vec::new(),
            graph_search_current: None,
            graph_search_key: None,
            graph_search_unsearched: None,
            graph_search_rows_searched: 0,
            graph_search_ahead: None,
            graph_rows_epoch: 0,
            graph_search_focus: false,
            graph_funnel: Default::default(),
            graph_place: Default::default(),
            graph_jump: None,
            graph_not_reached: None,
            graph_path_filter: None,
            solo_ref: None,
            muted_branches: HashSet::new(),
            muted_tags: HashSet::new(),
            muted_stashes: HashSet::new(),
            hide_tags: false,
            hide_stashes: false,
            prompt_modal: None,
            prompt_modal_root: None,
            prompt_modal_instance: 0,
            dialog_numbers: 0,
            answer_under_dialog: None,
            reads_in_flight: HashSet::new(),
            file_pick_asker: None,
            folder_pick_asker: None,
            picked_folder_waiting: None,
            patch_check: None,
            nested_panel: None,
            discard_submodules_read: false,
            pending_modal: std::collections::VecDeque::new(),
            branch_drop_menu: None,
            askpass,
            askpass_dialog: None,
            retries_skipped: std::collections::VecDeque::new(),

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
            editor_file_text: FileText::Text("".into()),
            editor_reading: None,
            editor_file_stamp: None,
            editor_blame: file_reads::BlameView::default(),
            editor_blame_active: false,
            shown_editor: None,
            editor_edit_mode: false,
            editor_preview: false,
            editor_revision: None,
            editor_revision_read: None,
            preview_back: Vec::new(),
            back_keys_taken: false,
            preview_origin: None,
            markdown: crate::markdown::Markdown::default(),
            mermaid_setting_seen: None,
            diff_blame_active: false,
            diff_file_mode: false,
            editors: HashMap::new(),
            editor_open_error: None,
            diff_file_snapshot: None,
            diff_file_view: CodeViewState::default(),
            diff_history_active: false,
            editor_history_active: false,
            file_history: None,
            history_requests: 0,
            history_tx,
            history_rx,
            diff_blame: file_reads::BlameView::default(),
            file_encodings: HashMap::new(),
            diff_encoding: None,
            diff_has_invalid_utf8: false,
            diff_bytes: None,
            diff_lines_off: None,
            diff_error: None,
            diff_too_large: None,
            large_files_shown: HashSet::new(),
            diff_whitespace_hidden: None,
            views_open: (false, false),
            editor_view: CodeViewState::default(),
            editor_encoding: ctrlgit_core::encoding::UTF8,
            editor_has_invalid_text: false,
            bisect_open: false,
            bisect_view: None,
            bisect_view_key: None,
            bisect_request_id: 0,
            bisect_tx,
            bisect_rx,
            file_reads_asked: 0,
            blame_options,
            multi_files_tx,
            multi_files_rx,
            multi_files_request_id: 0,
            blame_jump_commit: None,

            graph_state,
            sidebar_state,
            inspector_state: InspectorState {
                message_history,
                ..InspectorState::default()
            },
            inspector_hovered: false,
            side_panels: panel_widths::SidePanels::default(),
            rebase_editor: None,
            settings_state: SettingsState::default(),
            clone_repo_modal,
            command_palette: CommandPaletteModal::default(),
            console_state: ConsoleDrawerState::default(),
            terminal_state: TerminalDrawerState::default(),

            status_message: None,
            status_about: String::new(),
            keychain_given_up_said: false,
            watcher_tx: tx,
            watcher_rx: rx,
            _watcher_handle: watcher_handle,

            is_refreshing: false,
            refresh_epoch: 0,
            reads_from_nothing: Default::default(),
            refresh_started_at: Instant::now(),
            working_read_at: None,
            follow_from: refresh::FollowFrom::default(),
            focus_regained_at: None,
            last_periodic_refresh: Instant::now(),
            last_refresh_interval_seconds: initial_refresh_interval,
            refresh_tx,
            refresh_rx,
            refresh_cursor: None,
            pending_full_refresh: false,
            last_read_failed: false,
            press: Default::default(),
            more_commits_tx,
            more_commits_rx,
            more_commits_epoch: None,
            repo_cache: Vec::new(),
            repo_views: HashMap::new(),
            open_repo_tabs,
            tab_to_replace: None,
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
            conflict_jobs: HashMap::new(),
            conflicts_marking: Vec::new(),
            rerere_reading: None,
            conflict_opening: None,
            conflict_read: None,
            conflict_openings: 0,
            refresh_quiet_epoch: None,
            commit_detail_tx,
            commit_detail_rx,
            commit_detail_request_id: 0,
            detail_reader: latest::LatestReader::new("ctrlgit-commit-detail"),
            diff_reader: latest::LatestReader::new("ctrlgit-diff"),
            commit_detail_loading: None,
            open_first_file_on_detail: None,
            repaint: ctx.clone(),
            create_pr: None,
            create_pr_kept: None,
            code_search: None,
            range_diff: None,
            perf_report: None,
            perf_report_window: None,
            measure_only: None,
            perf_sidebar_rect: None,
            perf_inspector_rect: None,
            perf_pointer_gone: false,
            system_wheel: crate::scroll::SystemWheel::read(),
            pixel_gesture: crate::scroll::PixelGesture::default(),
            take_file_path: None,
            upstream_of: None,
            save_version_pick: None,
            git_check: git_check::GitCheck::default(),
            large_repo: large_repo::LargeRepo::default(),
            git_view_note_dismissed: None,
            unread_note_dismissed: None,
            graph_columns_unsaved: false,
            diff_collapse_unchanged,
            window_focused: true,
            read_submodules_next: false,
            auto_fetch_tx,
            auto_fetch_rx,
            merge_tool_tx,
            merge_tool_rx,
            diff_tool_tx,
            diff_tool_rx,
            pull_requests_settings_seen: pull_requests_settings,
            pull_requests_epoch: 0,
            auto_fetch_running: None,
            next_auto_fetch: Instant::now() + FIRST_AUTO_FETCH_DELAY,
            auto_fetch_failing: false,
            git_action_tx,
            git_action_rx,
            git_actions: HashMap::new(),
            quit_confirmed: false,
            quit_when_idle: false,
            operation_messages: HashMap::new(),
            trust_checked: HashSet::new(),
            nested_answers: Default::default(),
            trust_check: None,
            trust_at_startup: false,
            startup_warnings: Vec::new(),
            trust_unsaved_asked: false,
            asked_at_startup,
            last_auto_opened_conflict_key: None,
            conflict_stop_left: None,
            stop_shown_at_once: None,
            stash_apply_root: None,
            conflict_sidebar_override: None,
            conflict_inspector_override: None,
            code_sidebar_override: None,
            code_view_settled: false,
            editor_from_files: false,
            files_inspector_override: None,
            redo_available: false,
            picked_commits: HashMap::new(),
            commands_to_ask: Default::default(),
            applied_theme: None,
            applied_accounts: None,
            applied_zoom: initial_zoom,
            window_state: Default::default(),
            top_bar_right_w: 0.0,
            tab_bar: Default::default(),
            status_after_refresh: None,
            expectations: Vec::new(),
            expectations_due: false,
            before_writes: HashMap::new(),
            half_done: None,
            hook_notice: None,
            hook_unread: None,
            retryable: None,
            hooks_off: Vec::new(),
            last_push: None,
            push_without_hooks_next: None,
            half_done_due: false,
            put_back_due: std::collections::HashSet::new(),
            autostashes_seen: std::collections::HashSet::new(),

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
            conflict_changed_answer: None,
            merge_save_keyed: false,
            signature_tx,
            signature_rx,
            signature_in_flight: false,
            ci: Default::default(),
            lfs_locks_tx,
            lfs_locks_rx,
            tag_detail_tx,
            tag_detail_rx,
            reword_impact_tx,
            reword_impact_rx,
            read_answers_tx,
            read_answers_rx,
            reads_pending: 0,
            guard_reads: 0,
            update_check,
            splash: None,
        };
        app.inspector_state.push_after_commit = app.config.commit_push_after;
        if let Some(message) = not_reopened {
            // Shown once the repository has loaded, instead of "Repository refreshed".
            app.status_after_refresh = Some(AfterRead {
                message: message.clone(),
                root: app.repo_root.clone(),
                named: true,
            });
            app.set_status_named(message);
        }

        // A repository that runs commands of its own opens once the user trusts it; one not
        // known yet opens once its commands are looked at, on a thread. The other tabs stay. A
        // folder with no `.git` of its own has no trust key: it is never opened as "nothing to
        // ask" (review 2026-12-01b, C1: git there reads the settings of another repository).
        if !root_str.is_empty() {
            match app.trust_known(&root_str) {
                Some((_, true)) => app.open_at_startup(root_str),
                Some((key, false)) => {
                    app.repo_root.clear();
                    if app.open_repo_tabs == [root_str.clone()] {
                        app.open_repo_tabs.clear();
                    }
                    app.start_trust_check(root_str.clone(), key);
                    app.trust_at_startup = true;
                }
                None => {
                    app.repo_root.clear();
                    app.open_repo_tabs.retain(|tab| *tab != root_str);
                    app.remember_open_tabs();
                    app.set_status(repo_tabs::not_a_repository_not_opened(
                        std::path::Path::new(&root_str),
                    ));
                }
            }
        }
        if let Some(problem) = history_problem {
            app.say_at_startup(message_history::problem_message(&problem));
        }

        app
    }

    /// A warning of the start (a `config.json` or a history of commit messages that could not
    /// be read as it was): said once the repository being opened is read, joined with what
    /// waits to be said then, where said at once *Repository refreshed* covered it within a
    /// second (review of the 0.34, minor 24). With no read under way, said now.
    pub(super) fn say_at_startup(&mut self, warning: String) {
        // The repository's commands are being looked at: its read comes only after that, and
        // what is said now would be covered by it (counter-review of the 0.34 phase 9b).
        if self.trust_at_startup {
            self.startup_warnings.push(warning);
            return;
        }
        let join = |said: &str| format!("{}. {warning}", said.trim_end_matches('.'));
        if let Some(waiting) = self.status_after_refresh.as_mut() {
            waiting.message = join(&waiting.message);
        } else if self.is_refreshing {
            // About no repository: said by the read that comes.
            self.status_after_refresh = Some(AfterRead {
                message: warning,
                root: String::new(),
                named: true,
            });
        } else {
            let message = match &self.status_message {
                Some((said, _)) => join(said),
                None => warning,
            };
            self.set_status_named(message);
        }
    }

    /// The answer to **File Changed on Disk** (`conflict_changed_answer`), on the frame after
    /// it, whatever tab is shown: *Overwrite* saves the merge tool's Output over the change,
    /// *Reload from Disk* reads the file again. With the merge tool on another file since, or
    /// closed, nothing is done, and the status bar says so.
    fn answer_conflict_changed(&mut self) {
        let Some((_, path, overwrite)) = self
            .conflict_changed_answer
            .take()
            .filter(|(root, ..)| *root == self.repo_root)
        else {
            return;
        };
        let shown = self
            .inspector_state
            .conflict_editor
            .as_ref()
            .is_some_and(|editor| editor.path == path);
        if !shown {
            self.set_status(format!(
                "'{path}': nothing was written, the merge tool no longer shows it"
            ));
        } else if overwrite {
            self.save_conflict_output_over(path, true);
        } else {
            self.reopen_conflict(path);
        }
    }

    /// The warnings of the start that waited for the trust check ([`Self::say_at_startup`]).
    pub(super) fn say_startup_warnings(&mut self) {
        for warning in std::mem::take(&mut self.startup_warnings) {
            self.say_at_startup(warning);
        }
    }

    /// Opens the repository CtrlGit started with, as it starts: once its commands were looked
    /// at when it was not known yet ([`Self::take_trust_check`]). It becomes the last repository
    /// and a saved tab only now that it opens.
    pub(super) fn open_at_startup(&mut self, root: String) {
        // *Sign* follows `commit.gpgSign` once the refresh read it (`follow_commit_gpg_sign`).
        self.inspector_state.gpg_sign = false;
        self.inspector_state.gpg_sign_toggled = false;
        if self.repo_root.is_empty() {
            self.repo_root = root.clone();
            if !self.open_repo_tabs.contains(&root) {
                self.open_repo_tabs.push(root.clone());
            }
        }
        if repo_tabs::has_dot_git(&root) {
            let asked = std::mem::take(&mut self.asked_at_startup);
            if asked {
                self.config.list_opened_repo(&root);
            }
            self.config.last_opened_repo = Some(root);
            self.remember_open_tabs();
            if asked {
                self.save_settings();
            }
        }
        self.restore_hidden_refs();
        self.refresh_state();
    }

    /// [`Self::from_context`], once the repository is open: what it runs is looked at on a
    /// thread, which this waits for (tests and benchmarks that use the app at once).
    #[cfg(test)]
    pub(crate) fn started(
        ctx: &egui::Context,
        initial_repo: Option<PathBuf>,
        config: CtrlGitConfig,
    ) -> Self {
        let mut app = Self::from_context(ctx, initial_repo, config);
        let deadline = Instant::now() + Duration::from_secs(20);
        while app.trust_check.is_some() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
            app.take_trust_check();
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
        if let Some(off) = self
            .config
            .ai
            .feature_off(ctrlgit_core::ai::AiFeature::CommitMessages)
        {
            self.set_status(off);
            return;
        }

        // Who gets the changes depends on the programs installed: looked up on the thread (a
        // probe per PATH folder), never on the window's (`ai.commit-message`, M3). The status
        // names the recipient once it is known.
        self.ai_generating = true;
        self.set_status("\u{E6A2} Preparing a commit message with AI...");
        let tx = self.ai_commit_tx.clone();
        let ai_config = self.config.ai.clone();
        let ask = ai_config.ask_before_sending;
        let repaint = self.repaint.clone();
        std::thread::spawn(move || {
            let recipient = match ctrlgit_core::ai::ai_recipient(&ai_config) {
                Ok(recipient) => recipient,
                Err(error) => {
                    let _ = tx.send((root, AiCommitAnswer::NotStarted(error)));
                    repaint.request_repaint();
                    return;
                }
            };
            let tools = if recipient.caution().is_some() {
                ", which keeps web search and subagents,"
            } else {
                ""
            };
            let status = if ask {
                // Nothing goes before the user saw what: the confirmation comes first.
                format!(
                    "\u{E6A2} Reading the changes to show what would go to {}...",
                    recipient.describe(&ai_config)
                )
            } else {
                format!(
                    "\u{E6A2} Sending the changes to {}{tools} for a commit message...",
                    recipient.describe(&ai_config)
                )
            };
            let _ = tx.send((root.clone(), AiCommitAnswer::Started(status)));
            repaint.request_repaint();
            let answer =
                match ctrlgit_core::ai::prepare_ai_commit_message(&root, &ai_config, recipient) {
                    Ok(send) if ask || !send.doubtful.is_empty() => {
                        AiCommitAnswer::Confirm(Box::new(send))
                    }
                    Ok(send) => AiCommitAnswer::Message(ctrlgit_core::ai::send_ai_commit_message(
                        &ai_config, &send,
                    )),
                    Err(error) => AiCommitAnswer::Message(Err(error)),
                };
            let _ = tx.send((root, answer));
            repaint.request_repaint();
        });
    }

    /// Sends the commit message's prompt the user agreed to, for the repository it was made in.
    pub(crate) fn send_ai_commit_message(
        &mut self,
        root: String,
        send: Box<ctrlgit_core::ai::AiCommitSend>,
    ) {
        // Turned off since it was asked (in Settings, behind the confirmation): nothing goes.
        if let Some(off) = self
            .config
            .ai
            .feature_off(ctrlgit_core::ai::AiFeature::CommitMessages)
        {
            self.set_status(format!("Nothing was sent: {off}"));
            return;
        }
        if self.ai_generating {
            self.set_status("AI commit generation already in progress...");
            return;
        }
        self.ai_generating = true;
        self.set_status(format!(
            "\u{E6A2} Sending the changes to {} for a commit message...",
            send.who
        ));
        let (tx, ai_config, repaint) = (
            self.ai_commit_tx.clone(),
            self.config.ai.clone(),
            self.repaint.clone(),
        );
        std::thread::spawn(move || {
            let answer = ctrlgit_core::ai::send_ai_commit_message(&ai_config, &send);
            let _ = tx.send((root, AiCommitAnswer::Message(answer)));
            repaint.request_repaint();
        });
    }

    /// Says once, in the status bar, that the system keychain did not answer and CtrlGit goes
    /// on without it (review 2026-11-18, phase 10): the pull requests are then read without the
    /// token saved there. An atomic load per frame.
    fn say_keychain_given_up(&mut self) {
        if self.keychain_given_up_said || ctrlgit_core::credential_cache::system_keychain_answers()
        {
            return;
        }
        self.keychain_given_up_said = true;
        if self.is_refreshing && self.status_after_refresh.is_none() {
            // Said when the refresh lands, instead of "Repository refreshed", which would
            // replace it in the same second.
            // About no repository: said by whichever repository's read comes.
            self.status_after_refresh = Some(AfterRead {
                message: KEYCHAIN_GIVEN_UP.to_string(),
                root: String::new(),
                named: true,
            });
        } else {
            self.set_status_named(KEYCHAIN_GIVEN_UP);
        }
    }

    /// The tokens and the AI key of the settings loaded before the keychain answered, once it
    /// has or was given up on: a lock per frame until then, nothing after.
    fn fill_pending_secrets(&mut self) {
        if !ctrlgit_core::config::fill_pending_secrets(&mut self.config) {
            if self.config.secrets_pending {
                // Nothing else may draw a frame while the keychain is read (at most 5 s).
                self.repaint
                    .request_repaint_after(std::time::Duration::from_millis(100));
            }
            return;
        }
        // A token typed in Settings meanwhile was kept from the keychain: it goes now.
        ctrlgit_core::secrets::save(&self.config);
        if self.repo_state.is_some() {
            self.sidebar_state.pull_requests_account_note = self.pull_requests_account_note();
        }
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        // Kept for the console's Messages tab: the bar shows a message for seconds, and the
        // next one replaces it.
        let kind = if is_failure_status(&msg) {
            crate::console::NoteKind::Failure
        } else if is_warning_status(&msg) {
            crate::console::NoteKind::Warning
        } else if is_success_status(&msg) {
            crate::console::NoteKind::Success
        } else {
            crate::console::NoteKind::Info
        };
        self.console_state.note(
            chrono::Local::now().format("%H:%M:%S").to_string(),
            &msg,
            kind,
        );
        self.status_message = Some((msg, Instant::now()));
        self.status_about.clone_from(&self.repo_root);
    }

    /// [`Self::set_status`] for a sentence never said again when the repository shown is left:
    /// one that names the repository it is about (*… (in alpha)*), one about no repository (the
    /// settings, the update check), or the read's own *Repository refreshed*.
    pub(super) fn set_status_named(&mut self, msg: impl Into<String>) {
        self.set_status(msg);
        self.status_about.clear();
    }

    /// Says now how something of a repository no longer shown ended, `said` naming it. The read
    /// of the repository shown, if one runs, says nothing over it: neither *Repository
    /// refreshed* nor the sentence a switch left waiting to repeat once read, the one on screen
    /// until now, which this newer one replaces.
    pub(super) fn say_from_elsewhere(&mut self, said: String) {
        if self.is_refreshing {
            self.refresh_quiet_epoch = Some(self.refresh_epoch);
        }
        let repeats_the_screen = self.status_after_refresh.as_ref().is_some_and(|waiting| {
            waiting.named
                && self
                    .status_message
                    .as_ref()
                    .is_some_and(|(on_screen, _)| *on_screen == waiting.message)
        });
        if repeats_the_screen {
            self.status_after_refresh = None;
        }
        self.set_status_named(said);
    }

    /// Says `said`, waiting for the repository's read, now, as `text` makes it.
    pub(super) fn say_after_read(&mut self, said: AfterRead, text: impl FnOnce(String) -> String) {
        let message = text(said.message);
        if said.named {
            self.set_status_named(message);
        } else {
            self.set_status(message);
        }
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

    /// The Export Patch dialog for the commit `rev` (`subject` names the file): a stash or a
    /// merge is said so, with what its patch is, from what the graph already holds.
    pub fn open_export_commit_patch_prompt(&mut self, rev: &str, subject: &str) {
        let short = &rev[..rev.len().min(7)];
        let repo = self.repo_state.as_ref();
        let stash = repo.and_then(|repo| repo.stashes.iter().find(|stash| stash.hash == rev));
        let merge = repo
            .and_then(|repo| repo.rows.iter().find(|row| row.hash == rev))
            .is_some_and(|row| row.parents.len() > 1);
        let (description, note, prefix) = if let Some(stash) = stash {
            (
                format!("Stash {} ({})", stash.r#ref, stash.message),
                Some(STASH_PATCH_NOTE),
                "stash-",
            )
        } else if merge {
            (
                format!("Merge commit {short} ({subject})"),
                Some(MERGE_PATCH_NOTE),
                "",
            )
        } else {
            (format!("Commit {short} ({subject})"), None, "")
        };
        let output_path = PathBuf::from(&self.repo_root)
            .join(patch_file_name(&format!("{prefix}{short}"), subject))
            .to_string_lossy()
            .to_string();
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::ExportPatch {
                source: PatchSource::Commit(rev.to_string()),
                description,
                note,
                output_path,
            },
        );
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
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::ExportPatch {
                source: if staged {
                    PatchSource::Staged
                } else {
                    PatchSource::Working { untracked: true }
                },
                description: if staged {
                    "Staged Changes".to_string()
                } else {
                    "Working Tree Changes".to_string()
                },
                note: (!staged).then_some(WORKING_PATCH_NOTE),
                output_path,
            },
        );
    }

    pub fn open_export_archive_prompt(&mut self, tree_ish: &str) {
        let repo_name = std::path::Path::new(&self.repo_root)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("repo");
        // Named as the menus show it: a tag named in full beside a branch of its name is `b`.
        let shown = ["refs/tags/", "refs/heads/", "refs/remotes/"]
            .into_iter()
            .find_map(|prefix| tree_ish.strip_prefix(prefix))
            .unwrap_or(tree_ish);
        let safe_tree = shown.replace('/', "-");
        let default_file = format!("{repo_name}-{safe_tree}.zip");
        let output_path = PathBuf::from(&self.repo_root)
            .join(default_file)
            .to_string_lossy()
            .to_string();
        let prefix = format!("{repo_name}-{safe_tree}/");
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::ExportArchive {
                tree_ish: tree_ish.to_string(),
                output_path,
                prefix,
                format_is_tar_gz: false,
            },
        );
    }

    pub fn open_apply_patch_prompt(&mut self) {
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::ApplyPatch {
                patch_path: String::new(),
                as_commit: false,
                three_way: true,
                index: false,
                check_result: None,
                checking: false,
            },
        );
    }

    pub fn open_pull_requests_modal(&mut self) {
        if !self.config.pull_requests_enabled {
            self.set_status(create_pull_request::PULL_REQUESTS_OFF);
            return;
        }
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
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::PullRequests {
                filter: String::new(),
                state_filter,
                prs,
                provider,
            },
        );
        if (self.sidebar_state.pull_requests.is_empty()
            || self.sidebar_state.pull_requests_error.is_some())
            && !self.sidebar_state.pull_requests_loading
        {
            self.load_pull_requests_async();
        }
    }

    /// Locks (`lock`) or unlocks a file on the Git LFS server, on the job queue (a network
    /// request); the status bar says how it went.
    /// Locks or unlocks `paths` on the LFS server, one `git lfs lock` each (older git-lfs take one
    /// path), in one job; the first refusal stops it and says which files were done.
    fn lfs_lock(&mut self, paths: Vec<String>, lock: bool) {
        let (doing, done, verb) = if lock {
            ("Locking", "Locked", "lock")
        } else {
            ("Unlocking", "Unlocked", "unlock")
        };
        let what = match paths.as_slice() {
            [one] => format!("LFS file '{one}'"),
            many => format!("{} LFS files", many.len()),
        };
        let label = format!("{doing} {what}");
        self.queue_local_job(&label, None, move |root| {
            for (done_so_far, path) in paths.iter().enumerate() {
                let result = if lock {
                    ctrlgit_core::ops::lfs_lock(root, path)
                } else {
                    ctrlgit_core::ops::lfs_unlock(root, path, false)
                };
                if let Err(e) = result {
                    let before = if done_so_far == 0 {
                        String::new()
                    } else {
                        format!(" ({done_so_far} done before it)")
                    };
                    return Err(format!("Failed to {verb} '{path}'{before}: {e}"));
                }
            }
            Ok(format!("{done} {what}"))
        });
    }

    /// With Auto-prune on in Settings → Git LFS, deletes in the background the local LFS objects
    /// the retention period no longer keeps: after a background fetch, or a pull.
    fn lfs_auto_prune(&self) {
        if !self.config.lfs_auto_prune || self.repo_root.is_empty() {
            return;
        }
        let (root, keep_days) = (
            self.repo_root.clone(),
            self.config.lfs_prune_older_than_days,
        );
        std::thread::Builder::new()
            .name("ctrlgit-lfs-auto-prune".into())
            .spawn(move || {
                // Both look at the disk: here, not where the fetch ended.
                if !ctrlgit_core::ops::is_lfs_installed()
                    || !ctrlgit_core::ops::get_lfs_local_state(&root).has_lfs_attributes
                {
                    return;
                }
                let _ = ctrlgit_core::ops::lfs_prune(&root, keep_days, true);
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

    /// Reads the pull requests of the repository from its hosting service, on a thread: when
    /// asked (the section's refresh, the palette, the dialog). With pull requests off in
    /// Settings nothing is sent.
    pub fn load_pull_requests_async(&mut self) {
        let root = self.repo_root.clone();
        self.load_pull_requests_in(&root);
    }

    /// [`Self::load_pull_requests_async`] of the repository at `root`: the one the *Pull
    /// Requests* dialog is about (`app/dialog_runs.rs`), which is shown.
    pub(crate) fn load_pull_requests_in(&mut self, root: &str) {
        if root.is_empty()
            || self.sidebar_state.pull_requests_loading
            || !self.config.pull_requests_enabled
        {
            return;
        }
        let root = root.to_string();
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
        self.sidebar_state.pull_requests_account_note = self.pull_requests_account_note();
        let epoch = self.pull_requests_epoch;
        #[cfg(test)]
        crate::test_trace::note_with_callers(
            "pull requests",
            format!(
                "read started (epoch {epoch}, refreshing {}, full refresh pending {})",
                self.is_refreshing, self.pending_full_refresh
            ),
        );
        let tx = self.pull_requests_tx.clone();
        let ctx = self.repaint.clone();
        std::thread::Builder::new()
            .name("ctrlgit-pull-requests".into())
            .spawn(move || {
                let res = ctrlgit_core::list_pull_requests(&root, provider, "all");
                let _ = tx.send((epoch, root, provider, res));
                ctx.request_repaint();
            })
            .ok();
    }

    /// [`Self::load_pull_requests_async`] for what the user did not ask: a repository opened, a
    /// refresh. Only with *Load automatically* on (and pull requests on) in Settings.
    pub(crate) fn auto_load_pull_requests(&mut self) {
        if self.config.pull_requests_auto_load {
            self.load_pull_requests_async();
        }
    }

    /// Turns the pull requests on or off (Settings, the palette): off forgets the list read,
    /// drops the answer of a read still running and closes the dialog that shows them, and the
    /// *Create Pull Request* window, whose *Create* would still send one; on reads them again
    /// when they load by themselves. Returns what closing that window did, to say.
    pub(crate) fn set_pull_requests_enabled(&mut self, on: bool) -> Option<String> {
        self.config.pull_requests_enabled = on;
        if on {
            self.auto_load_pull_requests();
            None
        } else {
            self.forget_pull_requests();
            if matches!(self.prompt_modal, Some(PromptModal::PullRequests { .. })) {
                self.prompt_modal = None;
            }
            self.close_create_pr_turned_off()
        }
    }

    /// Empties the pull request list and drops the answer of a read still running: it would
    /// fill the list again. The request already sent is not stopped; its answer is ignored.
    pub(crate) fn forget_pull_requests(&mut self) {
        self.pull_requests_epoch = self.pull_requests_epoch.wrapping_add(1);
        self.sidebar_state.pull_requests.clear();
        self.sidebar_state.pull_requests_loading = false;
        self.sidebar_state.pull_requests_loaded = false;
        self.sidebar_state.pull_requests_error = None;
    }

    /// What the pull requests of a repository on a Bitbucket server without an account in
    /// Settings miss: read from the remotes and the settings the app holds.
    fn pull_requests_account_note(&self) -> Option<String> {
        let info = self
            .repo_state
            .as_ref()
            .and_then(|state| ctrlgit_core::forge::forge_remote_from_remotes(&state.remote_details))
            .filter(|info| info.provider.is_bitbucket())?;
        let kind = if info.provider == ctrlgit_core::ForgeProvider::Bitbucket {
            ctrlgit_core::hosting::HostingKind::Bitbucket
        } else {
            ctrlgit_core::hosting::HostingKind::BitbucketDataCenter
        };
        if self.config.integrations.has_account_for(kind, &info.host) {
            return None;
        }
        Some(if kind == ctrlgit_core::hosting::HostingKind::Bitbucket {
            "No Bitbucket account in Settings: only a public repository's pull requests are listed. Add one, then refresh.".to_string()
        } else {
            format!(
                "No account for {} in Settings: Bitbucket Data Center lists pull requests to signed-in users. Add one, then refresh.",
                ctrlgit_core::config::forge_host_name(&info.host)
            )
        })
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
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::AddRemote {
                name: default_name,
                url: String::new(),
            },
        );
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
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::EditRemoteUrl {
                name: remote_name.to_string(),
                url: fetch,
                push_url: push,
                separate_push,
            },
        );
    }

    pub fn open_rename_remote(&mut self, remote_name: &str) {
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::RenameRemote {
                old: remote_name.to_string(),
                new: remote_name.to_string(),
            },
        );
    }

    pub fn open_remove_remote(&mut self, remote_name: &str) {
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::RemoveRemoteConfirm {
                name: remote_name.to_string(),
                left: question_read::commits_only_a_remote_has(
                    &self.repaint,
                    &self.repo_root,
                    remote_name,
                ),
            },
        );
    }

    /// The commits only the references `going` have, read on a thread for the question that deletes them.
    pub(crate) fn commits_only_in(
        &self,
        going: impl IntoIterator<Item = String>,
    ) -> question_read::LeftRead {
        let going = going.into_iter().collect();
        question_read::commits_only_in(&self.repaint, &self.repo_root, going)
    }

    pub fn prune_remote_named(&mut self, remote_name: &str) {
        let name = remote_name.to_string();
        self.queue_local_job(&format!("Pruning remote '{name}'"), None, move |root| {
            ctrlgit_core::ops::prune_remote(root, &name)
                .map(|out| prune_said(&name, &out))
                .map_err(|e| format!("Error pruning remote '{name}': {e}"))
        });
    }

    pub fn fetch_remote_named(&mut self, remote_name: &str, prune: bool) {
        let name = remote_name.to_string();
        self.queue_local_job(&format!("Fetching remote '{name}'"), None, move |root| {
            ctrlgit_core::ops::fetch_remote_named(root, &name, prune)
                .map(|left| left.after(format!("Fetched remote '{name}'")))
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
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::PushTo {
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
            },
        );
    }

    /// *Confirm Force Push* for `branch` (`None`: the one checked out), saying what it replaces:
    /// the remote branch `git push` updates (a fork's `pushRemote`, a push refspec), read on a
    /// thread as a refused push reads it (`ops::push_destination`; code review of 2026-11-25, M3:
    /// the upstream was named while the fork's branch was replaced). From the Push button's menu,
    /// the branch's menu, *Repository → Force Push…* and the palette; a refused push explains
    /// itself instead (`push_refusal`).
    fn open_force_push(&mut self, branch: Option<String>) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let Some(branch) = branch.or_else(|| repo.branch.clone()) else {
            self.set_status("Check out a branch to push it");
            return;
        };
        let named = branch.clone();
        let root = self.repo_root.clone();
        self.read_once_then(
            "force push destination",
            move |root| ctrlgit_core::ops::push_destination(root, &named),
            move |app, destination| {
                if app.dialog_open() {
                    app.set_status(
                        "Nothing was pushed: answer the dialog open first, then force push again",
                    );
                    return;
                }
                app.open_dialog(
                    root,
                    PromptModal::ForcePushConfirm {
                        reason: force_push_reason(&branch, destination),
                        branch,
                        replace: None,
                        dropped: None,
                    },
                );
            },
        );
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
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::PullFrom {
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
            },
        );
    }

    /// Selects the working tree, so the inspector lists the uncommitted changes. With picks of
    /// the merge tool not saved it brings the graph and the merge tool on screen and says how to
    /// keep or drop them, as the back keys do: closing the merge tool would drop them unasked.
    /// Returns whether the working changes are shown: a caller that goes on to use the commit box
    /// stops otherwise, leaving that sentence in the status bar.
    fn show_working_changes(&mut self) -> bool {
        self.active_tab = AppTab::Graph;
        self.bisect_open = false;
        if self.merge_picks_stay() {
            return false;
        }
        self.leave_file_view();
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
        true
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

    /// *Discard All Changes*, with the operation in progress it would end and the nested
    /// repositories it keeps.
    fn discard_all_action(&self) -> DestructiveAction {
        let repo = self.repo_state.as_ref();
        DestructiveAction::DiscardAll {
            // A drop or a cherry-pick of the graph is a rebase, said as one.
            operation: match self.rebase_as() {
                crate::inspector::operation_panel::RebaseAs::Drop => Some("drop".to_string()),
                crate::inspector::operation_panel::RebaseAs::CherryPick => {
                    Some(prompt_modal::PICKING.to_string())
                }
                crate::inspector::operation_panel::RebaseAs::Rebase => {
                    repo.and_then(|repo| repo.operation.clone())
                }
            },
            repositories: repo.map_or_else(Vec::new, |repo| {
                repo.working
                    .unstaged
                    .iter()
                    .filter(|file| file.status == "?" && file.path.ends_with('/'))
                    .map(|file| file.path.clone())
                    .collect()
            }),
        }
    }

    /// Runs an irreversible action, asking first unless its confirmation is turned off in Settings.
    fn request_destructive(&mut self, action: DestructiveAction) {
        if self.refused_unread(unread::of_destructive_action(&action)) {
            return;
        }
        // A submodule listed only for the work inside it: discarding it is discarding that
        // work, which *Discard Submodule Changes* shows before it goes. So is one at another
        // commit that a discard of files would leave there (moving it would cost its work), as
        // it would ask, then fail (code review 2026-11-25, B20): one with uncommitted changes
        // inside or an operation in progress, as the list says; one whose work the list can't
        // tell (its `ignore` setting, commits on no branch) is read first, on a thread.
        if let DestructiveAction::DiscardFiles(paths) = &action
            && !paths.is_empty()
            && paths.iter().all(|path| {
                self.is_work_inside_submodule(path)
                    || self.is_moved_submodule_with_work(path)
                    || self.is_moved_submodule_unread(path)
            })
        {
            let unread: Vec<String> = paths
                .iter()
                .filter(|path| self.is_moved_submodule_unread(path))
                .cloned()
                .collect();
            if unread.is_empty() {
                self.discard_kept_submodules(paths.clone());
                return;
            }
            // Every answer counts down `reads_pending`: none left means this one never comes
            // (its read stopped), and the next click reads again.
            if self.discard_submodules_read && self.reads_pending > 0 {
                return;
            }
            self.discard_submodules_read = true;
            let reading = format!(
                "Reading what a discard would leave in {}\u{2026}",
                unread
                    .iter()
                    .map(|path| format!("'{path}'"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            self.set_status(reading.clone());
            let paths = paths.clone();
            self.read_then(
                "submodule",
                move |root| {
                    unread.iter().all(|path| {
                        matches!(
                            ctrlgit_core::ops::why_a_discard_keeps_submodule(root, path),
                            Ok(Some(_))
                        )
                    })
                },
                move |app, all_kept| {
                    app.discard_submodules_read = false;
                    if app
                        .status_message
                        .as_ref()
                        .is_some_and(|(message, _)| *message == reading)
                    {
                        app.status_message = None;
                    }
                    // Asked for the rows shown then: not over a dialog opened since, nor for a
                    // row gone since.
                    let listed = app.repo_state.as_ref().is_some_and(|repo| {
                        paths
                            .iter()
                            .all(|path| repo.working.unstaged.iter().any(|f| &f.path == path))
                    });
                    if app.dialog_open() || !listed {
                        return;
                    }
                    if all_kept {
                        app.discard_kept_submodules(paths);
                    } else {
                        app.confirm_destructive(DestructiveAction::DiscardFiles(paths));
                    }
                },
            );
            return;
        }
        self.confirm_destructive(action);
    }

    /// A discard of submodules that a discard of files would each leave where they are (work
    /// inside them, or at another commit with work a checkout would cost): *Discard Submodule
    /// Changes…* of the one, which says what goes and puts it back; for several, why not.
    fn discard_kept_submodules(&mut self, paths: Vec<String>) {
        match paths.as_slice() {
            [path] => self.open_discard_submodule(&path.clone()),
            _ => self.set_status(
                "Nothing was discarded: these submodules hold work a discard of files would cost \
                 (changes inside them, or commits on no branch). Discard Submodule Changes (a \
                 submodule's row, or its menu in the sidebar) shows and discards it one \
                 submodule at a time",
            ),
        }
    }

    /// [`Self::request_destructive`] once the submodules it names are known to be discarded as
    /// files: asks, unless its confirmation is turned off in Settings.
    fn confirm_destructive(&mut self, action: DestructiveAction) {
        // A Discard all whose list holds only such submodules: nothing of this repository's
        // to discard (git would run and change nothing).
        let only_inside = match &action {
            DestructiveAction::DiscardUnstaged(files) => {
                !files.is_empty()
                    && files
                        .iter()
                        .all(|file| self.is_work_inside_submodule(&file.path))
            }
            DestructiveAction::DiscardAll {
                operation: None, ..
            } => self
                .repo_state
                .as_ref()
                .is_some_and(|repo| repo.changes > 0 && repo.own_changes() == 0),
            _ => false,
        };
        if only_inside {
            self.set_status(
                "Nothing was discarded: the changes listed are inside submodules. Discard Submodule \
                 Changes (a submodule's row, or its menu in the sidebar) shows and discards them",
            );
            return;
        }
        // A submodule listed for the work inside it only is no file of this repository's: the
        // discard leaves it (it is named in the question), and it is not counted as one
        // (code review 2026-11-25, B19).
        let action = match action {
            DestructiveAction::DiscardUnstaged(files) => DestructiveAction::DiscardUnstaged(
                files
                    .into_iter()
                    .filter(|file| !self.is_work_inside_submodule(&file.path))
                    .collect(),
            ),
            other => other,
        };
        let confirm = match &action {
            // Ending a merge, a cherry-pick or a revert is asked whatever the setting: turning
            // off the question of a discard doesn't say yes to that.
            DestructiveAction::DiscardAll {
                operation: Some(_), ..
            } => true,
            DestructiveAction::DiscardAll {
                operation: None, ..
            }
            | DestructiveAction::DiscardUnstaged(_) => self.config.confirm_discard_all,
            DestructiveAction::DiscardFiles(_) | DestructiveAction::RestoreFile { .. } => {
                self.config.confirm_discard_files
            }
            DestructiveAction::DiscardSelectedLines { .. }
            | DestructiveAction::DiscardHunk { .. } => self.config.confirm_discard_selected_lines,
            DestructiveAction::HardReset { .. } => self.config.confirm_hard_reset,
            DestructiveAction::DropStash { .. } | DestructiveAction::DropStashes { .. } => {
                self.config.confirm_drop_stash
            }
            DestructiveAction::ClearStashes => self.config.confirm_clear_stashes,
            DestructiveAction::DeleteBranch { .. } => self.config.confirm_delete_branch,
            // Several refs at once, or a branch others share: always asked.
            DestructiveAction::DeleteBranches { .. }
            | DestructiveAction::DeleteTags { .. }
            | DestructiveAction::DeleteRemoteBranches { .. }
            | DestructiveAction::ForceUnlockLfs { .. }
            | DestructiveAction::RestoreFiles { .. } => true,
        };
        if confirm {
            self.ask_destructive(action);
            return;
        }
        self.queue_destructive(action, None);
    }

    /// Opens the confirmation of `action`. A discard's (and a Hard Reset's, the restructuring's
    /// residues, phase 2b) opens at once with its question, and the working tree's guard reads
    /// on a thread what it would do (`ops::working_tree_preview`: a broken or bare repository it
    /// keeps, a file marked Assume Unchanged, what goes to the bin; for a reset, every file it
    /// throws away and what refuses it); its destructive button turns on once that read is here
    /// (the restructuring's phase 2, decided by Matteo on 2026-11-30).
    fn ask_destructive(&mut self, action: DestructiveAction) {
        let Some(guarded) = prompt_modal::guarded_action(&action) else {
            let read = match &action {
                DestructiveAction::DeleteTags { names, .. } => prompt_modal::GuardRead::Names(
                    self.commits_only_in(names.iter().map(|name| format!("refs/tags/{name}"))),
                ),
                _ => prompt_modal::GuardRead::NotAsked,
            };
            self.open_dialog(
                self.repo_root.clone(),
                PromptModal::DestructiveConfirm { action, read },
            );
            return;
        };
        self.guard_reads += 1;
        let id = self.guard_reads;
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::DestructiveConfirm {
                action,
                read: prompt_modal::GuardRead::Reading(id),
            },
        );
        let asked = match &self.prompt_modal {
            Some(PromptModal::DestructiveConfirm { action, .. }) => action.clone(),
            _ => return,
        };
        // The rows of the list on the click: what the read loses beyond them is named. A Hard
        // Reset names all it loses, whatever the list shows: no copy of its rows.
        let all_rows: Vec<String> = self
            .repo_state
            .as_ref()
            .filter(|_| !matches!(asked, DestructiveAction::HardReset { .. }))
            .map_or_else(Vec::new, |repo| {
                let working = &repo.working;
                [&working.staged, &working.unstaged, &working.conflicts]
                    .into_iter()
                    .flatten()
                    .flat_map(|file| {
                        std::iter::once(file.path.clone()).chain(file.old_path.clone())
                    })
                    .collect()
            });
        let listed = prompt_modal::listed_rows(&asked, &all_rows);
        self.read_for_the_question(id, guarded, move |preview, root| {
            prompt_modal::GuardPreview::new(preview, &asked, root, &listed)
        });
    }

    /// Opens the question of *Abort* of `operation`, or with `skip` of *Skip* of the commit it
    /// stopped at: at once, while what goes with it that is not the operation's is read on a thread
    /// (`ops::WorkingTreeAction::LeaveOperation`); its button turns on once that is here, and it is
    /// said. Every *Abort* and *Skip* (the bar, the panel, the palette) comes here.
    pub(crate) fn ask_leaving_operation(&mut self, operation: String, skip: bool) {
        self.guard_reads += 1;
        let id = self.guard_reads;
        let read = prompt_modal::GuardRead::Reading(id);
        let rebase_as = self.rebase_as();
        let leaves = ctrlgit_core::ops::WorkingTreeAction::LeaveOperation {
            kind: operation.clone(),
            skip,
        };
        let question = if skip {
            let commit = self
                .repo_state
                .as_ref()
                .and_then(|repo| repo.operation_detail.as_ref())
                .and_then(|detail| detail.commit.clone());
            PromptModal::SkipCommitConfirm {
                operation,
                commit,
                rebase_as,
                read,
            }
        } else {
            PromptModal::AbortOperationConfirm {
                operation,
                rebase_as,
                read,
            }
        };
        self.open_dialog(self.repo_root.clone(), question);
        self.read_for_the_question(id, leaves, |preview, _| {
            prompt_modal::GuardPreview::of_leaving(preview)
        });
    }

    /// Reads on a thread what `action` would do, for the dialog that waits for the guard's read
    /// number `id`, as `shown` makes it of the preview.
    fn read_for_the_question(
        &mut self,
        id: u64,
        action: ctrlgit_core::ops::WorkingTreeAction,
        shown: impl FnOnce(ctrlgit_core::ops::WorkingTreePreview, &str) -> prompt_modal::GuardPreview
        + Send
        + 'static,
    ) {
        self.read_then(
            "working tree",
            move |root| {
                // A read that stops says so in the dialog, which would wait for good otherwise.
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    ctrlgit_core::ops::working_tree_preview(root, &action)
                        .map(|preview| shown(preview, root))
                        .map_err(|e| e.to_string())
                }))
                .unwrap_or_else(|_| Err("the read stopped".to_string()))
            },
            move |app, answer| {
                // Only for a dialog that still waits for it (shown, or set aside): an answer to
                // one closed meanwhile is dropped, not kept in egui's memory.
                let waiting = |modal: &PromptModal| {
                    matches!(
                        prompt_modal::guard_read_of(modal),
                        Some(prompt_modal::GuardRead::Reading(read)) if *read == id
                    )
                };
                // The dialog shown is set aside while an answer is applied
                // (`answer_under_dialog`).
                if !app.prompt_modal.as_ref().is_some_and(waiting)
                    && !app
                        .answer_under_dialog
                        .as_ref()
                        .is_some_and(|(modal, _, _)| waiting(modal))
                    && !app.pending_modal.iter().any(|(_, _, modal)| waiting(modal))
                {
                    return;
                }
                app.repaint.data_mut(|d| {
                    d.insert_temp::<Option<prompt_modal::GuardAnswer>>(
                        prompt_modal::guard_read_id(id),
                        Some(answer),
                    )
                });
                app.repaint.request_repaint();
            },
        );
    }

    /// Runs a confirmed destructive action on the local Git worker, after any staging queued
    /// before it.
    fn queue_destructive(
        &mut self,
        action: DestructiveAction,
        shown: Option<ctrlgit_core::ops::WorkingTreePreview>,
    ) {
        let root = self.repo_root.clone();
        self.queue_destructive_in(&root, action, shown);
    }

    /// [`Self::queue_destructive`] in the repository at `root`: the one its confirmation is
    /// about (`app/dialog_runs.rs`), which is shown.
    fn queue_destructive_in(
        &mut self,
        root: &str,
        action: DestructiveAction,
        shown: Option<ctrlgit_core::ops::WorkingTreePreview>,
    ) {
        // One branch: its own job, whose refusal of a branch not merged offers `-D`.
        if let DestructiveAction::DeleteBranch { name } = &action {
            if let Some(QueuedJob {
                label,
                follow_up,
                job,
            }) = delete_branch_job(name)
            {
                self.queue_local_job_in(root, &label, follow_up, job);
            }
            return;
        }
        let follow_up = match &action {
            // Keep the file open on what is left of its diff; close it when nothing is.
            DestructiveAction::DiscardSelectedLines { picked }
            | DestructiveAction::DiscardHunk { picked } => Some(JobFollowUp::ReloadDiff {
                file: picked.file.clone(),
                source: DiffSource::Unstaged,
            }),
            // On the server: nothing shown here changes.
            DestructiveAction::ForceUnlockLfs { .. } => None,
            // From a commit or a file's history, which stay on screen.
            DestructiveAction::RestoreFile { .. } | DestructiveAction::RestoreFiles { .. } => None,
            _ => {
                // Not the merge tool with picks not saved: it closes when its conflict is gone.
                if !self.merge_picks_unsaved() {
                    self.inspector_state.selected_file = None;
                    self.inspector_state.diff_content = None;
                    self.inspector_state.clear_file_selection();
                    self.inspector_state.diff_selection.clear();
                }
                // A discard of files is checked against the state read after it.
                let expect = |kind, paths| Some(JobFollowUp::Expect { kind, paths });
                match &action {
                    DestructiveAction::DiscardFiles(paths) => {
                        expect(action_check::Expected::Discarded, paths.clone())
                    }
                    DestructiveAction::DiscardUnstaged(files) => expect(
                        action_check::Expected::Discarded,
                        files.iter().map(|file| file.path.clone()).collect(),
                    ),
                    DestructiveAction::DiscardAll { .. } => {
                        let paths = self.repo_state.as_ref().map_or_else(Vec::new, |repo| {
                            let working = &repo.working;
                            [&working.staged, &working.unstaged, &working.conflicts]
                                .into_iter()
                                .flatten()
                                .map(|file| file.path.clone())
                                .collect()
                        });
                        expect(action_check::Expected::DiscardedAll, paths)
                    }
                    _ => None,
                }
            }
        };
        let label = destructive_question(&action).1;
        self.queue_local_job_in(root, label, follow_up, move |root| {
            run_destructive(&action, root, shown.as_ref())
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

                // Without a repository there is nothing these could act on.
                let has_repo = self.repo_state.is_some();
                // What the current branch has to push and to pull.
                let (ahead, behind) = self
                    .repo_state
                    .as_ref()
                    .and_then(|repo| repo.branches.iter().find(|branch| branch.current))
                    .and_then(|branch| branch.upstream.as_ref())
                    .map_or((0, 0), |upstream| (upstream.ahead, upstream.behind));

                // A button that can't act says why on hover, with the palette's reason
                // (interface review of 0.33, A5, A7, X5); dimmed buttons said nothing.
                let sync = self.sync_context();
                let why = |command: PaletteCommand| command.unavailable(&sync);
                let tip = |why: Option<&'static str>, normal: String| match why {
                    Some(why) => why.to_string(),
                    None => normal,
                };
                let undo_why = why(PaletteCommand::Undo);
                let undo_button = toolbar_button(ui, Codicon::Undo, "Undo", undo_why.is_none(), compact)
                    .on_hover_text(tip(undo_why, crate::keys::Shortcut::Undo.hint(UNDO_DOES)));
                if undo_button.clicked() {
                    self.run_undo();
                }
                let redo_why = why(PaletteCommand::Redo);
                let redo_button = toolbar_button(ui, Codicon::Redo, "Redo", redo_why.is_none(), compact)
                    .on_hover_text(tip(redo_why, crate::keys::Shortcut::Redo.hint("Redo what the last Undo reverted")));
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
                // Commits waiting on the remote show on the button that brings them in, as
                // Push shows the ones to send. A button set to Fetch All would not: there the
                // tooltip says where the pull is.
                let pulls = mode != ToolbarFetchMode::FetchAll;
                let fetch_text = if behind > 0 && pulls {
                    format!("{label} ↓{behind}")
                } else {
                    label.to_string()
                };
                let fetch_tooltip = match (behind > 0, pulls) {
                    (true, true) => format!("{}\n{} to pull", mode.menu_label(), commits(behind)),
                    (true, false) => format!(
                        "{}\n{} to pull: choose a Pull from the arrow beside this button",
                        mode.menu_label(),
                        commits(behind)
                    ),
                    (false, _) => mode.menu_label().to_string(),
                };
                let fetch_why = why(match mode {
                    ToolbarFetchMode::FetchAll => PaletteCommand::Fetch,
                    ToolbarFetchMode::Pull => PaletteCommand::Pull,
                    ToolbarFetchMode::PullMerge => PaletteCommand::PullMerge,
                    ToolbarFetchMode::PullFfOnly => PaletteCommand::PullFastForwardOnly,
                    ToolbarFetchMode::PullRebase => PaletteCommand::PullRebase,
                });
                let fetch_button = toolbar_button_with(
                    ui,
                    icon,
                    &fetch_text,
                    label,
                    fetch_why.is_none(),
                    compact,
                    behind > 0 && pulls,
                )
                .on_hover_text(tip(fetch_why, fetch_tooltip));
                if fetch_button.clicked() {
                    self.run_toolbar_fetch(mode);
                }
                let (arrow_rect, arrow) = ui.allocate_exact_size(vec2(14.0, if compact { 30.0 } else { 40.0 }), Sense::click());
                if arrow.hovered() {
                    ui.painter().rect_filled(arrow_rect, CornerRadius::same(crate::theme::RADIUS_ROW), ui.visuals().widgets.hovered.bg_fill);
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
                            self.save_settings();
                            self.set_status(format!(
                                "The toolbar button now runs: {}",
                                option.menu_label()
                            ));
                            crate::popup::close(ui);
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
                                "Push {} to {} ({} to pull); right-click to force push",
                                commits(upstream.ahead),
                                upstream.name,
                                commits(upstream.behind)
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
                // Rewritten here after it was pushed (found by the refresh, never per frame): the
                // button replaces the remote branch, through its dialog.
                let (push_label, push_tooltip, tint) = match self.rewritten_here() {
                    Some(rewritten) => (
                        if rewritten.ahead > 0 {
                            format!("Force Push ↑{}", rewritten.ahead)
                        } else {
                            "Force Push".to_string()
                        },
                        format!(
                            "You rewrote '{}' here: '{}' still has its old version ({}). Opens Force Push, which lists them before anything is pushed; right-click for other pushes",
                            rewritten.branch,
                            rewritten.remote_branch,
                            commits(rewritten.remote_only.len() as i32)
                        ),
                        Some(warning()),
                    ),
                    None => (push_label, push_tooltip, (ahead > 0).then(crate::theme::info)),
                };
                let push_why = why(PaletteCommand::Push);
                let push_button = toolbar_button_tinted(
                    ui,
                    Codicon::RepoPush,
                    &push_label,
                    &push_label,
                    push_why.is_none(),
                    compact,
                    tint,
                )
                .on_hover_text(tip(push_why, push_tooltip));
                if push_button.clone().clicked() {
                    self.push_current();
                }
                crate::popup::context_menu(&push_button, "toolbar-push", |ui| {
                    let context = self.sync_context();
                    for (command, label) in [
                        (PaletteCommand::PushTo, "Push To…"),
                        (PaletteCommand::ForcePush, crate::labels::FORCE_PUSH),
                    ] {
                        if top_bar::command_entry(ui, &context, command, label, None, None) {
                            self.execute_palette_command(command);
                        }
                    }
                });

                let branch_why = why(PaletteCommand::CreateBranch);
                let branch_button = toolbar_button(ui, Codicon::GitBranch, "Branch", branch_why.is_none(), compact)
                    .on_hover_text(tip(branch_why, "Create a branch at HEAD".to_string()));
                if branch_button.clicked() {
                    self.open_dialog(self.repo_root.clone(), PromptModal::CreateBranch {
                        at: "HEAD".to_string(),
                        name: String::new(),
                    });
                }

                if self.config.scm_stash_buttons {
                    // A submodule listed for the work inside it is not stashed here.
                    let changes_exist = self
                        .repo_state
                        .as_ref()
                        .is_some_and(|repo| repo.own_changes() > 0);
                    let unread = (self.repo_state.as_ref())
                        .and_then(|repo| repo.not_read(unread::CHANGES));
                    let no_stash = unread.or_else(|| {
                        (self.repo_state.as_ref()).and_then(crate::branch_menu::stash_off)
                    });
                    let can_stash = changes_exist && no_stash.is_none();
                    let stash_button = toolbar_button(ui, Codicon::Stash, "Stash", can_stash, compact)
                        .on_hover_text(match no_stash {
                            Some(why) => why,
                            None if changes_exist => {
                                "Stash working tree changes (right-click for options)".to_string()
                            }
                            None => "Working tree is clean: nothing to stash".to_string(),
                        });
                    if stash_button.clone().clicked() {
                        self.quick_stash();
                    }
                    crate::popup::context_menu(&stash_button, "toolbar-stash", |ui| {
                        if !can_stash {
                            ui.disable();
                        }
                        if ui.button(crate::labels::QUICK_STASH).on_hover_text(crate::labels::QUICK_STASH_DOES).clicked() {
                            self.quick_stash();
                            crate::popup::close(ui);
                        }
                        if ui.button(crate::labels::STASH_CHANGES).clicked() {
                            self.open_dialog(self.repo_root.clone(), PromptModal::StashSave {
                                message: String::new(),
                                staged_only: false,
                                include_untracked: true,
                                paths: None,
                            });
                            crate::popup::close(ui);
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
                    let pop_off = why(PaletteCommand::StashPop).filter(|_| !sync.unread.is_empty());
                    let has_stashes = !stashes.is_empty() && pop_off.is_none();
                    let pop_button = toolbar_button(ui, Codicon::StashPop, "Pop", has_stashes, compact)
                        .on_hover_text(match pop_off {
                            Some(why) => why,
                            None if has_stashes => {
                                "Apply and remove the latest stash (right-click to pick one)"
                            }
                            None => "No stashes saved",
                        });
                    crate::popup::window_sized_context_menu(&pop_button, "toolbar-pop", |ui| {
                        ui.label(
                            egui::RichText::new("Pop specific stash:")
                                .font(font_small())
                                .color(text_dim()),
                        );
                        for (stash_ref, message) in &stashes {
                            if ui.button(format!("\u{EE54} Pop '{}' ({})", stash_ref, message)).clicked() {
                                self.apply_stash_shown(stash_ref, true);
                                crate::popup::close(ui);
                            }
                        }
                    });
                    if pop_button.clicked() {
                        self.pop_latest_stash();
                    }
                }

                ui.separator();
                // Named as the Repository menu's entry: the status bar's *Terminal* is the
                // terminal drawer (interface review of 0.33, X6).
                let terminal_button = toolbar_button(ui, Codicon::Terminal, "Open in Terminal", has_repo, compact)
                    .on_hover_text(tip(why(PaletteCommand::OpenInTerminal), "Open a system terminal in the repository root".to_string()));
                if terminal_button.clicked() {
                    let root = self.repo_root.clone();
                    self.open_system_terminal(&root);
                }
                if ctrlgit_core::is_editor_available(&self.config.editor_command) {
                    let editor_name = ctrlgit_core::ops::editor_display_name(&self.config.editor_command);
                    let editor_button = toolbar_button(ui, Codicon::Code, "Editor", has_repo, compact)
                        .on_hover_text(format!("Open the repository in {editor_name}"));
                    if editor_button.clicked() {
                        self.open_repository_in_external_editor();
                    }
                }
                let folder_button = toolbar_button(ui, Codicon::FolderOpen, "Folder", has_repo, compact)
                    .on_hover_text(tip(why(PaletteCommand::RevealInFileManager), "Open the repository folder in the file manager".to_string()));
                if folder_button.clicked() {
                    let root = self.repo_root.clone();
                    self.reveal_path_in_folder(&root);
                }

                ui.separator();
                if self.graph_search_open {
                    // The search box is one block: the row wraps before it, not inside it.
                    let search_w =
                        graph_search::wanted_width(ui, self.graph_search_label().as_ref());
                    if ui.max_rect().right() - ui.cursor().min.x < search_w {
                        ui.end_row();
                    }
                    self.render_graph_search(ui);
                } else {
                    let search_button = toolbar_button(ui, Codicon::Search, "Search", has_repo, compact)
                        .on_hover_text(crate::keys::Shortcut::Find.hint("Find commits by message, author or hash"));
                    if search_button.clicked() {
                        self.graph_search_open = true;
                        self.graph_search_focus = true;
                        self.active_tab = AppTab::Graph;
                    }
                }

                // What runs here, with a way to stop it (a push to a server that doesn't answer,
                // a pull of large LFS files).
                // The spinner, the label and Cancel are one block: on a full row they move to the
                // next one together. A label left to wrap there starts on the full row and its box
                // spans both rows, over every button.
                if let Some(running) = self.running_here() {
                    let running = format!("{running}…");
                    let spacing = ui.spacing().item_spacing.x;
                    let cancel_w = crate::fit::text_width(
                        ui,
                        "Cancel",
                        egui::TextStyle::Button.resolve(ui.style()),
                    ) + 2.0 * ui.spacing().button_padding.x;
                    let block_w = ui.spacing().interact_size.y
                        + crate::fit::text_width(ui, &running, font_small())
                        + cancel_w
                        + 2.0 * spacing;
                    let separator_w = 6.0 + spacing;
                    if ui.max_rect().right() - ui.cursor().min.x < separator_w + block_w {
                        ui.end_row();
                    } else {
                        ui.separator();
                    }
                    ui.spinner();
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(running)
                                .font(font_small())
                                .color(text_muted()),
                        )
                        .truncate(),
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
        if self.refused_unread(unread::of_command(PaletteCommand::Undo)) {
            return;
        }
        self.queue_local_job("Undoing", Some(JobFollowUp::Undone), |root| {
            undo(root).map_err(|error| failed("Undo failed", error))
        });
    }

    fn run_redo(&mut self) {
        if self.refused_unread(unread::of_command(PaletteCommand::Redo)) {
            return;
        }
        self.queue_local_job("Redoing", None, |root| {
            redo(root).map_err(|error| failed("Redo failed", error))
        });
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
            ToolbarFetchMode::PullMerge => PullMode::Merge,
            ToolbarFetchMode::PullFfOnly => PullMode::FastForwardOnly,
            ToolbarFetchMode::PullRebase => PullMode::Rebase,
        };
        self.start_pull(pull_mode, options);
    }

    /// Opens the reword dialog with the commit's full message and, for an older commit, what
    /// rewriting it involves.
    ///
    /// The last commit with an operation in progress is reworded only at a rebase's `edit` stop
    /// of it, which the dialog says; any other stop is said in the status bar, before any
    /// dialog (`ops::last_commit_reword`, 0.34 plan, D-B).
    fn open_reword_prompt(&mut self, hash: String) {
        let asked = hash.clone();
        self.read_once_then(
            "commit message",
            move |root| {
                let message = commit_message(root, &asked)?;
                // Said before the dialog, not after a message is typed.
                let cut = ctrlgit_core::ops::refuse_where_history_stops(
                    root,
                    [asked.as_str()],
                    "Nothing was reworded",
                );
                if let Err(refusal) = cut {
                    return Ok((message, Some(Err(refusal))));
                }
                // Nothing in progress: no git process; otherwise whether it is the last commit.
                let last = match ctrlgit_core::ops::last_commit_reword(root) {
                    Ok(ctrlgit_core::ops::LastCommitReword::Plain) => None,
                    last => ctrlgit_core::ops::is_head(root, &asked).then_some(last),
                };
                Ok::<_, ctrlgit_core::AppError>((message, last))
            },
            move |app, read| match read {
                Ok((_, Some(Err(refusal)))) => app.set_status(refusal.to_string()),
                Ok((message, last)) => {
                    let at_edit_stop = matches!(
                        last,
                        Some(Ok(ctrlgit_core::ops::LastCommitReword::AtEditStop))
                    );
                    app.show_reword_prompt(hash, message, at_edit_stop);
                }
                Err(error) => app.set_status(format!("Could not read the commit message: {error}")),
            },
        );
    }

    fn show_reword_prompt(&mut self, hash: String, message: String, at_edit_stop: bool) {
        let is_head =
            self.repo_state.as_ref().and_then(|r| r.head.as_deref()) == Some(hash.as_str());
        let impact = if is_head && at_edit_stop {
            RewordScope::HeadAtEditStop
        } else if is_head {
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
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::RewordCommit {
                hash,
                message,
                impact,
            },
        );
    }

    /// Asks to delete `tag` from the remote tags go to ([`tag_remote`]), or says why there is
    /// none.
    fn confirm_delete_remote_tag(&mut self, tag: String) {
        match tag_remote(&self.repo_root) {
            Ok(remote) => self.open_dialog(
                self.repo_root.clone(),
                PromptModal::DeleteRemoteTagConfirm { tag, remote },
            ),
            Err(error) => self.set_status(format!("Cannot delete remote tag '{tag}': {error}")),
        }
    }

    /// Reverts or cherry-picks `hashes`. When they have merge commits, first opens the dialog
    /// that asks which parent's side a revert (`revert`) or cherry-pick keeps, as
    /// `git revert -m` / `git cherry-pick -m` need: a merge cannot be replayed without it.
    fn replay_commits(&mut self, revert: bool, hashes: Vec<String>) {
        let asked = hashes.clone();
        self.read_then(
            "selected commits",
            move |root| {
                let merges = merge_commits_among(root, &asked)?;
                // The subject of each parent of the first merge, for the dialog.
                let subjects: Vec<String> = merges
                    .first()
                    .map(|(_, parents)| {
                        parents
                            .iter()
                            .map(|parent| {
                                commit_message(root, parent)
                                    .ok()
                                    .and_then(|message| message.lines().next().map(str::to_string))
                                    .unwrap_or_default()
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Ok::<_, ctrlgit_core::AppError>((merges, subjects))
            },
            move |app, read| match read {
                Ok((merges, _)) if merges.is_empty() => app.replay_without_merges(revert, hashes),
                Ok((merges, subjects)) => app.ask_merge_parent(revert, hashes, merges, subjects),
                Err(error) => {
                    app.set_status(format!("Could not read the selected commits: {error}"))
                }
            },
        );
    }

    fn replay_without_merges(&mut self, revert: bool, hashes: Vec<String>) {
        if revert {
            self.queue_local_job("Reverting", None, move |root| {
                revert_multiple(root, &hashes)
                    .map(|_| format!("Reverted {} commit(s)", hashes.len()))
                    .map_err(|e| format!("Revert failed: {e}"))
            });
        } else {
            self.open_cherry_pick_editor(&hashes);
        }
    }

    fn ask_merge_parent(
        &mut self,
        revert: bool,
        hashes: Vec<String>,
        merges: Vec<(String, Vec<String>)>,
        subjects: Vec<String>,
    ) {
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
            .zip(subjects.iter().chain(std::iter::repeat(&String::new())))
            .map(|(parent, subject)| {
                let at = branches(parent);
                let at = if at.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", at.join(", "))
                };
                format!("{} {subject}{at}", &parent[..7.min(parent.len())])
            })
            .collect();
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::ReplayMerge {
                revert,
                hashes,
                merge,
                merges: merges.len(),
                parents,
                mainline: 1,
            },
        );
    }

    /// Opens the interactive cherry-pick editor for `hashes`, applied on top of HEAD, or applies
    /// them right away when cherry-picks are not to be confirmed.
    fn open_cherry_pick_editor(&mut self, hashes: &[String]) {
        let asked = hashes.to_vec();
        self.read_then(
            "cherry-pick plan",
            move |root| cherry_pick_plan(root, &asked),
            |app, plan| match plan {
                Ok(commits) if !commits.is_empty() => app.show_cherry_pick_editor(commits),
                Ok(_) => {}
                Err(error) => app.set_status(format!("Cannot cherry-pick: {error}")),
            },
        );
    }

    fn show_cherry_pick_editor(
        &mut self,
        commits: Vec<ctrlgit_core::interactive_rebase::PlanCommit>,
    ) {
        let onto = self.cherry_pick_onto();
        self.active_tab = AppTab::Graph;
        let mut editor = RebaseEditorState::new(
            RebaseEditorKind::CherryPick { onto },
            commits,
            &HashSet::new(),
        );
        editor.hooks = self.repo_state.as_ref().map(|repo| {
            (
                repo.hooks.clone(),
                ctrlgit_core::hooks::HookedOperation::Replay,
            )
        });
        self.rebase_editor = Some(editor);
        // "Prompt before cherry-pick" off: apply the plan as listed, without the review step.
        if !self.config.cherry_pick_prompt_confirmation {
            self.start_rebase_editor();
        }
    }

    /// Opens the interactive rebase editor for the current branch, from the oldest of `hashes`
    /// to HEAD; with `reword` those commits start as Reword.
    fn open_branch_rebase_editor_ext(&mut self, hashes: &[String], reword: bool, autosquash: bool) {
        let preset = reword.then_some(ctrlgit_core::interactive_rebase::RebaseAction::Reword);
        self.open_branch_rebase_editor_with(hashes, preset, autosquash);
    }

    /// Asks before dropping `hashes` from the branch checked out: the plan (what is dropped,
    /// what gets new ids, a force push to come) is read on a thread, then *Drop Commits* asks,
    /// or the status says why they can't be dropped. Delete, the commit menu and the palette
    /// come here.
    pub(crate) fn request_drop_commits(&mut self, hashes: Vec<String>) {
        if hashes.is_empty() {
            self.set_status("Select the commits to drop in the graph first");
            return;
        }
        let asked_in = self.repo_root.clone();
        self.read_once_then(
            "drop plan",
            move |root| ctrlgit_core::interactive_rebase::drop_plan(root, &hashes),
            move |app, plan| match plan {
                Ok(plan) if !app.dialog_open() => {
                    app.open_dialog(asked_in, PromptModal::DropCommits(Box::new(plan)));
                }
                Ok(_) => app.set_status(
                    "Nothing was dropped: answer the dialog open first, then drop again",
                ),
                Err(error) => app.set_status(format!("Cannot drop: {error}")),
            },
        );
    }

    /// [`Self::open_branch_rebase_editor_ext`], `hashes` starting as `preset` (Reword, Drop,
    /// Squash: all but the oldest of them).
    pub(crate) fn open_branch_rebase_editor_with(
        &mut self,
        hashes: &[String],
        preset: Option<ctrlgit_core::interactive_rebase::RebaseAction>,
        autosquash: bool,
    ) {
        let root = self.repo_root.clone();
        self.open_branch_rebase_editor_in(&root, hashes, preset, autosquash);
    }

    /// [`Self::open_branch_rebase_editor_with`], its plan read in the repository at `root`.
    fn open_branch_rebase_editor_in(
        &mut self,
        root: &str,
        hashes: &[String],
        preset: Option<ctrlgit_core::interactive_rebase::RebaseAction>,
        autosquash: bool,
    ) {
        let reword = preset == Some(ctrlgit_core::interactive_rebase::RebaseAction::Reword);
        let drop = preset == Some(ctrlgit_core::interactive_rebase::RebaseAction::Drop);
        let squash = preset == Some(ctrlgit_core::interactive_rebase::RebaseAction::Squash);
        let Some(branch) = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.branch.clone())
        else {
            self.set_status("Check out a branch to rebase it.");
            return;
        };
        let hashes = hashes.to_vec();
        let asked = hashes.clone();
        self.read_then_in(
            root,
            "rebase plan",
            move |root| {
                let (base, commits) = branch_rebase_plan(root, &asked)?;
                let base_label = match base.as_deref() {
                    Some(base) => {
                        let subject = commit_message(root, base)
                            .ok()
                            .and_then(|message| message.lines().next().map(str::to_string))
                            .unwrap_or_default();
                        format!("{} {subject}", &base[..7.min(base.len())])
                    }
                    None => "its root commit".to_string(),
                };
                let published = commits.first().is_some_and(|oldest| {
                    reword_impact(root, &oldest.hash).is_ok_and(|impact| impact.published)
                });
                Ok::<_, ctrlgit_core::AppError>((base, base_label, published, commits))
            },
            move |app, plan| {
                let (base, base_label, published, commits) = match plan {
                    Ok(plan) => plan,
                    Err(error) => {
                        app.set_status(format!("Cannot rebase: {error}"));
                        return;
                    }
                };
                let preset: HashSet<String> = commits
                    .iter()
                    .filter(|commit| {
                        hashes
                            .iter()
                            .any(|hash| commit.hash.starts_with(hash.as_str()))
                    })
                    .map(|commit| commit.hash.clone())
                    .collect();
                let none = HashSet::new();
                let reworded = if reword { &preset } else { &none };
                app.active_tab = AppTab::Graph;
                let mut editor = RebaseEditorState::new(
                    RebaseEditorKind::Branch {
                        branch,
                        base,
                        base_label,
                        published,
                    },
                    commits,
                    reworded,
                );
                if drop {
                    editor.preset_drops(&preset);
                }
                if squash {
                    editor.preset_squash(&preset);
                }
                if autosquash {
                    editor.apply_autosquash();
                }
                editor.hooks = app.repo_state.as_ref().map(|repo| {
                    (
                        repo.hooks.clone(),
                        ctrlgit_core::hooks::HookedOperation::RebaseStart,
                    )
                });
                app.rebase_editor = Some(editor);
            },
        );
    }

    fn open_branch_rebase_editor(&mut self, hashes: &[String], reword: bool) {
        self.open_branch_rebase_editor_ext(hashes, reword, false);
    }

    /// Opens the interactive rebase editor for `branch` onto `onto` (a local or remote branch),
    /// `git rebase -i <onto>`: its commits `onto` lacks, read on a thread. `branch` need not be
    /// checked out: Start checks it out first, as git does. The drop menu, the branch menu and
    /// the palette come here; what cannot be rebased (nothing to replay, a merge among the
    /// commits, `branch` checked out in another worktree) is said in the status instead.
    pub(crate) fn open_onto_rebase_editor(&mut self, branch: String, onto: String) {
        let checkout = self
            .repo_state
            .as_ref()
            .is_none_or(|repo| repo.branch.as_deref() != Some(branch.as_str()));
        let (planned, onto_planned) = (branch.clone(), onto.clone());
        self.read_then(
            "rebase plan",
            move |root| {
                let plan = ctrlgit_core::interactive_rebase::onto_rebase_plan(
                    root,
                    &planned,
                    &onto_planned,
                )?;
                // Any commit taken off the branch on a remote, listed or not (one whose change
                // the other branch has): the branch will need a force push.
                let published =
                    reword_impact(root, &plan.oldest).is_ok_and(|impact| impact.published);
                Ok::<_, ctrlgit_core::AppError>((plan, published))
            },
            move |app, plan| {
                let (plan, published) = match plan {
                    Ok(plan) => plan,
                    Err(error) => {
                        app.set_status(format!("Cannot rebase '{branch}' onto '{onto}': {error}"));
                        return;
                    }
                };
                app.active_tab = AppTab::Graph;
                let mut editor = RebaseEditorState::new(
                    RebaseEditorKind::Onto {
                        branch,
                        onto,
                        tip: plan.tip,
                        published,
                        checkout,
                    },
                    plan.commits,
                    &HashSet::new(),
                );
                editor.hooks = app.repo_state.as_ref().map(|repo| {
                    (
                        repo.hooks.clone(),
                        ctrlgit_core::hooks::HookedOperation::RebaseStart,
                    )
                });
                app.rebase_editor = Some(editor);
            },
        );
    }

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

    /// Runs the plan of the open rebase editor in the background and closes the editor.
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
        // A plan read with the branch checked out runs only while it still is: Start checks out
        // only the branch the editor said it would.
        let current = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.branch.clone());
        if let Some(RebaseEditorKind::Onto {
            branch,
            checkout: false,
            ..
        }) = self.rebase_editor.as_ref().map(|editor| &editor.kind)
            && current.as_deref() != Some(branch.as_str())
        {
            let message = format!(
                "Nothing was rebased: '{branch}' is no longer checked out. Check it out and rebase again."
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
            RebaseEditorKind::Branch { .. } | RebaseEditorKind::Onto { .. } => "Interactive rebase",
        };
        // The branch to check out first, when it was not checked out as the plan was read.
        let check_out = match &editor.kind {
            RebaseEditorKind::Onto {
                branch,
                checkout: true,
                ..
            } => Some(branch.clone()),
            _ => None,
        };
        let (what, nothing_done) = match editor.kind {
            RebaseEditorKind::CherryPick { .. } => ("cherry-pick", "Nothing was cherry-picked"),
            RebaseEditorKind::Branch { .. } | RebaseEditorKind::Onto { .. } => {
                ("rebase", "Nothing was rebased")
            }
        };
        // A cherry-pick says how many commits it made and where, and the graph selects them
        // (interface review 0.33, F3): read on the job's thread, before and after.
        let root = self.repo_root.clone();
        let picked: Option<PickedCommits> =
            matches!(editor.kind, RebaseEditorKind::CherryPick { .. })
                .then(|| self.expect_picked_commits(&root));
        // `git rebase -i --autostash`: asked about first when git's autostash would delete
        // something (`app/git_autostash.rs`).
        let run = git_autostash::GitAutostashRun::new(
            label,
            what,
            nothing_done,
            true,
            move |root| {
                let mut left = None;
                if let Some(branch) = check_out.as_deref() {
                    // Nothing is checked out for a plan that no longer fits.
                    match ctrlgit_core::interactive_rebase::onto_plan_out_of_date(
                        root, &target, &steps,
                    ) {
                        Ok(None) => {}
                        Ok(Some(problem)) => return Err(format!("{label} failed: {problem}")),
                        Err(error) => return Err(failed(&format!("{label} failed"), error)),
                    }
                    let checked_out = ctrlgit_core::ops::checked_out(root);
                    if checked_out.branch.as_deref() != Some(branch) {
                        left = actions::check_out_first(root, branch, "rebase")?;
                        // The rebase acts on the branch just checked out.
                        hooks::acts_on_what_is_checked_out_now(root);
                    }
                }
                let before = picked
                    .as_ref()
                    .map(|_| ctrlgit_core::ops::checked_out(root));
                match run_interactive_rebase(root, &target, &steps) {
                    Ok(RebaseOutcome::Finished { moved }) => {
                        let made = match (&picked, &before) {
                            (Some(cell), Some(before)) => before
                                .tip
                                .as_deref()
                                .and_then(|tip| Picked::since(root, tip, before.branch.as_deref()))
                                .map(|picked| {
                                    let said = picked.said.clone();
                                    let _ = cell.set(picked);
                                    said
                                }),
                            _ => None,
                        };
                        let said = made.unwrap_or_else(|| format!("{label} completed."));
                        let done = format!("{said}{}", branch_tools::stacked_note(&moved));
                        Ok(ctrlgit_core::ops::and_left(&done, left.as_deref()))
                    }
                    Ok(RebaseOutcome::StoppedToEdit(commit)) => Ok(format!(
                        "Stopped at {commit} to edit it: amend the commit (or commit more), then Continue"
                    )),
                    Err(error) => Err(failed(&format!("{label} failed"), error)),
                }
            },
        );
        self.queue_asking_git_autostash(&root, run);
    }

    /// Whether the left sidebar should be shown in the current view. While the merge tool is open
    /// it fills the window (`ctrlgit.conflicts.fillWindow`, [`Self::merge_tool_open`]) unless the
    /// sidebar is brought back by hand for this time; likewise while a file's diff, contents or
    /// history, or a comparison, fill the centre (`ctrlgit.diff.hideSidebar`).
    pub fn is_sidebar_visible(&self) -> bool {
        if self.active_tab == AppTab::Settings {
            return true;
        }
        if self.merge_tool_open() {
            return self
                .conflict_sidebar_override
                .unwrap_or(!self.config.conflicts_fill_window);
        }
        if self.files_view_open() {
            return self
                .code_sidebar_override
                .unwrap_or(self.config.show_sidebar);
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

    /// Whether a file picked in the sidebar's Files tab fills the centre: the file tree stays to
    /// browse on, and the inspector (the changes of a commit or of the working tree) steps aside.
    fn files_view_open(&self) -> bool {
        self.editor_from_files
            && self.active_tab == AppTab::Graph
            && self.rebase_editor.is_none()
            && self.inspector_state.conflict_editor.is_none()
            && self.inspector_state.selected_file.is_none()
            && self.editor_file_path.is_some()
    }

    /// Nothing open and nothing being opened, outside Settings: the window holds the first screen
    /// alone (`render_graph_tab`), its ways in in the middle. The sidebar and the inspector would
    /// be empty: they are not drawn and give it their room, and come back with a repository as
    /// their settings say (review 2026-12-01b, M4: at the window's smallest size they left it
    /// 160 points, its buttons out of view and the toolbar over five rows).
    pub(crate) fn first_screen_alone(&self) -> bool {
        self.repo_state.is_none() && !self.is_refreshing && self.active_tab != AppTab::Settings
    }

    /// Whether the merge tool holds the centre of the Graph tab (a conflicted file open in it).
    pub(crate) fn merge_tool_open(&self) -> bool {
        self.active_tab == AppTab::Graph
            && self.rebase_editor.is_none()
            && self.inspector_state.conflict_editor.is_some()
    }

    /// Whether the inspector on the right should be shown in the current view. While the merge
    /// tool is open it steps aside as the sidebar does (`ctrlgit.conflicts.fillWindow`): the
    /// operation's bar above the tool keeps *Abort*, and the inspector comes back when the tool
    /// closes, after the last file, or by hand for this time.
    pub fn is_inspector_visible(&self) -> bool {
        if self.merge_tool_open() && self.config.conflicts_fill_window {
            return self
                .conflict_inspector_override
                .unwrap_or(self.config.show_inspector && !self.config.conflicts_fill_window);
        }
        if self.files_view_open() {
            return self.files_inspector_override.unwrap_or(false);
        }
        self.config.show_inspector
    }

    fn toggle_inspector(&mut self) {
        // Off, the inspector stays beside the merge tool and its button saves the choice.
        if self.merge_tool_open() && self.config.conflicts_fill_window {
            let visible = self.is_inspector_visible();
            self.conflict_inspector_override = Some(!visible);
        } else if self.files_view_open() {
            let visible = self.is_inspector_visible();
            self.files_inspector_override = Some(!visible);
        } else {
            self.config.show_inspector = !self.config.show_inspector;
            self.save_settings();
        }
    }

    fn toggle_sidebar(&mut self) {
        if self.merge_tool_open() {
            let visible = self.is_sidebar_visible();
            self.conflict_sidebar_override = Some(!visible);
        } else if self.code_view_open() {
            let visible = self.is_sidebar_visible();
            self.code_sidebar_override = Some(!visible);
        } else {
            self.config.show_sidebar = !self.config.show_sidebar;
            self.save_settings();
        }
    }

    /// Shows the next question git or ssh asked, one at a time. A notice (touch the security
    /// key) waits for no answer: it goes to the status bar. A "Should I try again?" of a git
    /// command whose files in use the user chose to skip all is answered no at once. One whose
    /// command ended while it waited is dropped unseen; one on screen closes when its command
    /// ends (`ui`).
    fn take_askpass_question(&mut self, ctx: &egui::Context) {
        if self.askpass_dialog.is_some() {
            return;
        }
        let request = loop {
            let Some(request) = self
                .askpass
                .as_ref()
                .and_then(|server| server.next_request())
            else {
                return;
            };
            // Its git ended while it waited behind another question: never shown.
            if request.withdrawn() {
                continue;
            }
            let skipped = matches!(
                request.kind,
                ctrlgit_core::askpass::PromptKind::Retry { .. }
            ) && request
                .command
                .as_ref()
                .is_some_and(|command| self.retries_skipped.contains(command));
            if !skipped {
                break request;
            }
            request.confirm(false);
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
        self.askpass_dialog = Some(crate::askpass_dialog::AskpassDialog::new(
            request,
            ctrlgit_core::ssh::passphrase::PassphraseStorage::from_setting(
                &self.config.ssh_passphrase_storage,
            ),
        ));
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
            || self.auto_fetch_running.as_deref() == Some(root)
    }

    /// Whether a git CtrlGit runs, or will, may hold `lock`, one of the repository shown or of a
    /// submodule of it: a git at work in that submodule open in a tab of its own, or in a
    /// repository whose folder has the one shown in it. That one counts whatever its `.gitmodules`
    /// says: here a wrong "no" would offer to remove the lock of a git at work.
    fn may_hold_lock(&self, lock: &std::path::Path) -> bool {
        let busy: std::collections::BTreeSet<&str> = self
            .git_actions
            .keys()
            .map(String::as_str)
            .chain(self.repo_work.busy_roots())
            .chain(self.auto_fetch_running.as_deref())
            .collect();
        let real = |root: &str| std::fs::canonicalize(root).ok();
        let shown = real(&self.repo_root);
        busy.into_iter().any(|root| {
            ctrlgit_core::ops::is_lock_of(root, lock)
                || shown
                    .as_ref()
                    .zip(real(root))
                    .is_some_and(|(shown, root)| shown.starts_with(root))
        })
    }

    /// What runs in the repository shown, for the toolbar: the action's or local job's label.
    fn running_here(&self) -> Option<String> {
        self.running_in(&self.repo_root)
    }

    /// What runs in the repository at `root`: the action's or local job's label, or its
    /// background fetch.
    fn running_in(&self, root: &str) -> Option<String> {
        self.git_actions
            .get(root)
            .cloned()
            .or_else(|| self.repo_work.running_in(root).map(str::to_string))
            .or_else(|| {
                (self.auto_fetch_running.as_deref() == Some(root))
                    .then(|| "Background fetch".to_string())
            })
    }

    /// Stops the git commands running in the repository shown, and what waits to run there.
    pub fn cancel_repo_work(&mut self) {
        let root = self.repo_root.clone();
        self.repo_work.cancel(&root);
        self.set_status("Cancelling…");
    }

    fn run_git_action_async<F, T: ActionSaid>(&mut self, label: &'static str, action: F)
    where
        F: FnOnce(String) -> Result<T, String> + Send + 'static,
    {
        let root = self.repo_root.clone();
        self.run_git_action_async_in(&root, label, action);
    }

    /// [`Self::run_git_action_async`] in the repository at `root`: the one a dialog is about
    /// (`app/dialog_runs.rs`), which is shown.
    fn run_git_action_async_in<F, T: ActionSaid>(
        &mut self,
        root: &str,
        label: &'static str,
        action: F,
    ) where
        F: FnOnce(String) -> Result<T, String> + Send + 'static,
    {
        if self.git_actions.contains_key(root) {
            self.set_status("A Git operation is already running");
            return;
        }
        self.redo_available = false;
        self.remember_before_writes(root);

        let (asked_in, root) = (root, root.to_string());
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
                    .and_then(|result| result.map(ActionSaid::said))
                };
                // A failure may be a stop at conflicts: what the UI does next depends on it.
                let conflicts = conflicts_after(&root, &result);
                let _ = tx.send((root, label.to_string(), result, conflicts));
                repaint.request_repaint();
            })
        {
            self.git_actions.remove(asked_in);
            self.writes_ended(asked_in, None, "", None);
            self.set_status(format!("Could not start {}: {}", label, error));
        }
    }

    /// Queues a local Git job on the serial worker. The window stays responsive; the status bar
    /// shows `label…` until it finishes, then the repository is refreshed.
    /// Returns whether the job was queued.
    fn queue_local_job<F>(&mut self, label: &str, follow_up: Option<JobFollowUp>, job: F) -> bool
    where
        F: FnOnce(&str) -> Result<String, String> + Send + 'static,
    {
        let root = self.repo_root.clone();
        self.queue_local_job_in(&root, label, follow_up, job)
    }

    /// [`Self::queue_local_job`] in the repository at `root`: the one a dialog is about
    /// (`app/dialog_runs.rs`), which is shown.
    fn queue_local_job_in<F>(
        &mut self,
        root: &str,
        label: &str,
        follow_up: Option<JobFollowUp>,
        job: F,
    ) -> bool
    where
        F: FnOnce(&str) -> Result<String, String> + Send + 'static,
    {
        // The Performance Report times a click up to here: what the window does before the
        // queue, the copy of the state a job keeps included, and runs nothing.
        if let Some(reached) = self.measure_only.as_mut() {
            std::hint::black_box(self.repo_state.as_ref().map(action_check::BeforeWrites::of));
            *reached = Some(Instant::now());
            drop(job);
            return true;
        }
        self.redo_available = false;
        self.remember_before_writes(root);
        if !self.repo_work.queue(root, label, Box::new(job), follow_up) {
            self.writes_ended(root, None, "", None);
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

    /// Reads what the Settings page shows of git's configuration on a thread (several `git
    /// config` and a `git --version`, each a process): once at a time for a repository, the
    /// cards saying they are reading meanwhile. An answer that started before a write of
    /// those values (queued or ended since) is dropped, and the card asks again.
    fn read_git_config_shown(&mut self) {
        const NAME: &str = "git configuration shown in Settings";
        let key = (self.repo_root.clone(), NAME.into());
        if self.reads_in_flight.contains(&key) {
            return;
        }
        let pending = self.reads_pending;
        let writes = self.settings_state.git_config_writes;
        self.read_then(
            NAME,
            crate::settings::GitConfigShown::read,
            move |app, shown| {
                if app.settings_state.git_config_writes == writes {
                    app.settings_state.git_config = Some(shown);
                } else {
                    app.settings_state.git_config = None;
                }
            },
        );
        if self.reads_pending != pending {
            self.reads_in_flight.insert(key);
        }
    }

    /// Writes a value of git's configuration changed on the Settings page, in the
    /// repository's queue; the page says what git answered and reads the values again.
    fn write_git_config(&mut self, write: crate::settings::GitConfigWrite) {
        self.settings_state.git_config_writes += 1;
        let label = write.label();
        let queued =
            self.queue_local_job(&label, Some(JobFollowUp::GitConfigSettings), move |root| {
                write.run(root)
            });
        if !queued {
            self.settings_state
                .git_config_written(&Err(format!("Could not start {label}")));
        }
    }

    /// Writes the commit template typed on the Settings page with `git config`, in the
    /// repository's queue; the page says what git answered, and the refresh after the job reads
    /// the template into the commit box.
    fn apply_commit_template(&mut self, scope: crate::settings::IdentityScope) {
        let path = self.settings_state.commit_template_input.trim().to_string();
        let global = scope == crate::settings::IdentityScope::Global;
        let label = if global {
            "Setting the global commit template"
        } else {
            "Setting the repository's commit template"
        };
        let queued =
            self.queue_local_job(label, Some(JobFollowUp::IdentitySettings), move |root| {
                let dir = if root.is_empty() {
                    std::env::temp_dir().to_string_lossy().into_owned()
                } else {
                    root.to_string()
                };
                ctrlgit_core::commit_message::set_commit_template(&dir, global, &path)
                    .map_err(|e| format!("Could not set the commit template: {e}"))?;
                Ok(match (global, path.is_empty()) {
                    (true, false) => "Updated the global commit template",
                    (true, true) => "Removed the global commit template",
                    (false, false) => "Updated the repository's commit template",
                    (false, true) => "Removed the repository's commit template",
                }
                .to_string())
            });
        if !queued {
            self.settings_state
                .identity_applied(&Err(format!("Could not start {label}")));
        }
    }

    /// Writes the signing settings typed on the Settings page with `git config`, in the
    /// repository's queue; the page says what git answered.
    /// *Sign every commit* switched: `commit.gpgSign` written at once, as the other switches
    /// take effect, in the repository open (`git config` with no scope writes there too) or,
    /// with none, globally. The *Apply Signing* buttons still write it with the format and key.
    fn apply_sign_commits(&mut self, sign: bool) {
        let global = self.repo_root.is_empty();
        let label = if sign {
            "Turning on commit signing"
        } else {
            "Turning off commit signing"
        };
        let queued =
            self.queue_local_job(label, Some(JobFollowUp::IdentitySettings), move |root| {
                let dir = if root.is_empty() {
                    std::env::temp_dir().to_string_lossy().into_owned()
                } else {
                    root.to_string()
                };
                ctrlgit_core::ops::set_sign_commits(&dir, global, sign)
                    .map_err(|e| format!("Could not set commit.gpgSign: {e}"))?;
                Ok(format!(
                    "commit.gpgSign set to {sign} {}",
                    if global {
                        "globally"
                    } else {
                        "in this repository"
                    }
                ))
            });
        if !queued {
            self.settings_state
                .identity_applied(&Err(format!("Could not start {label}")));
        }
    }

    fn apply_signing(&mut self, scope: crate::settings::IdentityScope) {
        let settings = ctrlgit_core::ops::SigningSettings {
            format: self.settings_state.signing_format_input.clone(),
            key: self.settings_state.signing_key_input.trim().to_string(),
            sign_commits: self.settings_state.sign_commits_input,
        };
        let global = scope == crate::settings::IdentityScope::Global;
        let label = if global {
            "Setting the global commit signing"
        } else {
            "Setting the repository's commit signing"
        };
        let queued =
            self.queue_local_job(label, Some(JobFollowUp::IdentitySettings), move |root| {
                let dir = if root.is_empty() {
                    std::env::temp_dir().to_string_lossy().into_owned()
                } else {
                    root.to_string()
                };
                ctrlgit_core::ops::set_signing_settings(&dir, global, &settings)
                    .map_err(|e| format!("Could not set the commit signing: {e}"))?;
                Ok(if global {
                    "Updated the global commit signing".to_string()
                } else {
                    "Updated the repository's commit signing".to_string()
                })
            });
        if !queued {
            self.settings_state
                .identity_applied(&Err(format!("Could not start {label}")));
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
            state.fill_from_template();
            return;
        }
        let Some(head) = self.repo_state.as_ref().and_then(|repo| repo.head.clone()) else {
            return;
        };
        let asked = head.clone();
        self.read_then(
            "last commit",
            move |root| {
                let published = reword_impact(root, &asked).is_ok_and(|impact| impact.published);
                (published, commit_message(root, &asked))
            },
            move |app, (published, message)| {
                let state = &mut app.inspector_state;
                // Unticked meanwhile, or another commit is the last one now.
                let head_now = app
                    .repo_state
                    .as_ref()
                    .and_then(|repo| repo.head.as_deref());
                if !state.amend || head_now != Some(head.as_str()) {
                    return;
                }
                state.amend_published = published;
                if !state.message_is_blank() {
                    return;
                }
                match message {
                    Ok(message) => {
                        let (summary, description) =
                            crate::inspector::panel_kit::split_message(&message);
                        state.commit_message = summary.clone();
                        state.commit_description = description.clone();
                        state.amend_prefill = Some((summary, description));
                    }
                    Err(error) => {
                        app.set_status(format!("Could not read the last commit message: {error}"))
                    }
                }
            },
        );
    }

    /// Puts back the message of a commit git refused. Something typed since then is kept, with
    /// the refused message after it, so neither is lost.
    fn restore_commit_message(&mut self, summary: String, description: String) {
        let state = &mut self.inspector_state;
        // The template put back after the click is not something typed.
        if state.message_is_blank() {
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
            JobFollowUp::Checkout(what) => self.update_submodules_after_checkout(&what.target),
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
            // A job's repository (a submodule just cloned) waits for a dialog open since, as a
            // folder picked does (review 2026-11-26, A3).
            JobFollowUp::OpenRepository { path }
                if self.something_on_top(&self.repaint.clone()) =>
            {
                // About the repository that opens: said once it is read, as before.
                self.status_after_refresh = Some(AfterRead {
                    message: format!(
                        "{} opens once the dialog is closed",
                        repo_display_name(&path)
                    ),
                    root: path.clone(),
                    named: true,
                });
                self.picked_folder_waiting = Some(PathBuf::from(path));
            }
            JobFollowUp::OpenRepository { path } => self.open_repository(path),
            JobFollowUp::Undone => self.redo_available = true,
            JobFollowUp::LfsSettings(_)
            | JobFollowUp::IdentitySettings
            | JobFollowUp::GitConfigSettings => {}
            JobFollowUp::RepoLayout => self.after_repo_layout_changed(),
            JobFollowUp::TagsPushed { commits } => self.ci_tags_pushed(&commits),
            JobFollowUp::ConflictKept { path } => self.open_conflict_after(vec![path]),
            JobFollowUp::ConflictsMarked { paths, outcome, .. } => {
                self.after_conflicts_marked(paths, outcome.get());
            }
            JobFollowUp::ConflictsRestarted { all, paths, first } => {
                self.after_conflicts_restarted(all, &paths, first.get().cloned());
            }
            // Taken with the job's message where its result arrives.
            JobFollowUp::Expect { .. } => {}
            JobFollowUp::Commit {
                push: then_push, ..
            } => {
                if let Some(branch) = then_push {
                    // As the toolbar's Push: a refusal is explained (`push_refusal`), never
                    // forced, and submodule commits no remote has are asked about first.
                    let root = self.repo_root.clone();
                    self.start_push_on(
                        &root,
                        PushRequest::Current,
                        SubmodulesFirst::Check,
                        Some(branch),
                    );
                }
                self.inspector_state.commit_error = None;
                // Amend applies to one commit, as in other GUIs: the next one is a new commit.
                self.inspector_state.amend = false;
                self.inspector_state.amend_prefill = None;
                // The next message starts from the template again, as git's editor does.
                self.inspector_state.fill_from_template();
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
        if let Some(mut detail) = cached_commit_detail(&self.repo_root, hash) {
            // Seen before or prefetched: it shows on the next frame, without a spinner. A
            // commit with many files has its trees built on the details reader first.
            self.commit_detail_loading = None;
            let root = self.repo_root.clone();
            let hash = hash.to_string();
            let files = detail.files.len() + detail.untracked.as_ref().map_or(0, |u| u.files.len());
            if files < CommitTrees::FILES_OFF_THREAD {
                let trees = CommitTrees::of_detail(&mut detail);
                let _ = self
                    .commit_detail_tx
                    .send((id, root, hash, Ok(Some((detail, trees)))));
                self.repaint.request_repaint();
                return;
            }
            let (tx, repaint) = (self.commit_detail_tx.clone(), self.repaint.clone());
            self.detail_reader.submit(move || {
                let trees = CommitTrees::of_detail(&mut detail);
                let _ = tx.send((id, root, hash, Ok(Some((detail, trees)))));
                repaint.request_repaint();
            });
            return;
        }
        self.commit_detail_loading = Some(hash.to_string());
        let tx = self.commit_detail_tx.clone();
        let repaint = self.repaint.clone();
        let root = self.repo_root.clone();
        let hash = hash.to_string();
        // On the details reader: a newer selection replaces this one if it hasn't started yet.
        let spawned = self.detail_reader.submit(move || {
            let result = get_commit_detail(&root, &hash)
                .map(|detail| {
                    detail.map(|mut detail| {
                        let trees = CommitTrees::of_detail(&mut detail);
                        (detail, trees)
                    })
                })
                .map_err(|e| e.to_string());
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
        // The commit's row from the graph's index: a scan of the rows took milliseconds deep
        // in a large history, on the frame the details arrive (review 2026-11-18, B18).
        if let Some(repo) = self.repo_state.as_ref()
            && let Some(&index) = self.graph_state.hash_to_idx.get(&detail.hash)
            && repo
                .rows
                .get(index)
                .is_some_and(|row| row.hash == detail.hash)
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

    /// Shows the file view of `path`; `false` when the merge tool's picks not saved keep it on
    /// screen (nothing opened then).
    pub fn open_editor_file(&mut self, path: String) -> bool {
        if self.merge_picks_stay() {
            return false;
        }
        self.show_editor_file(path.clone());
        self.load_editor_file(&path);
        true
    }

    /// The file view made ready for `path`, its text not read yet.
    fn show_editor_file(&mut self, path: String) {
        self.active_tab = AppTab::Graph;
        self.editor_revision = None;
        self.editor_revision_read = None;
        self.preview_origin = None;
        self.inspector_state.conflict_editor = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.diff_blame_active = false;
        self.diff_blame = file_reads::BlameView::default();
        self.editor_edit_mode = false;
        self.editor_from_files = false;
        self.editor_file_path = Some(path.clone());
        self.editor_view = CodeViewState::default();
        self.await_editor_text();
        self.editor_blame = file_reads::BlameView::default();
        self.editor_blame_active &= !is_raster_image_path(&path);
        // A Markdown file opens as the last one was shown; the others as text.
        if crate::markdown::is_markdown_path(&path) && self.editor_preview {
            self.editor_blame_active = false;
        }
    }

    pub fn open_file_in_editor(&mut self, path: String) {
        // Where the caret was in the view on screen, if it shows this file: the diff (the line
        // and column clicked) or the file's own view. Another file's caret means nothing here.
        // The editor opens scrolled as that view is.
        let (target, spot) = if self
            .inspector_state
            .selected_file
            .as_ref()
            .is_some_and(|file| file.path == path)
        {
            (
                self.diff_edit_target(),
                self.inspector_state.diff_selection.file_spot(),
            )
        } else if self.editor_file_path.as_deref() == Some(path.as_str()) {
            (
                EditTarget::of_view(&self.editor_view),
                self.editor_view.scrolled,
            )
        } else {
            (None, None)
        };
        // Kept from opening: no editor is read or turned on for a file not shown (counter-review
        // of the 0.34 phase 9b).
        if !self.open_editor_file(path.clone()) || is_raster_image_path(&path) {
            return;
        }
        self.editor_edit_mode = true;
        self.editor_blame_active = false;
        self.editor_history_active = false;
        if let Some(editor) = self.editors.get_mut(&path) {
            editor.reload_if_clean(&self.repo_root);
            editor.go_to_spot(target, spot);
        } else if let Ok(mut editor) = CodeEditor::open(&self.repo_root, &path) {
            editor.go_to_spot(target, spot);
            self.editors.insert(path, editor);
        }
    }

    /// Opens `rel_path` of the repository in the external editor of Settings.
    pub fn open_file_in_external_editor(&mut self, rel_path: &str) {
        let full = std::path::Path::new(&self.repo_root).join(rel_path);
        let editor = ctrlgit_core::ops::editor_display_name(&self.config.editor_command);
        match ctrlgit_core::open_in_editor(&full.to_string_lossy(), &self.config.editor_command) {
            Ok(()) => self.set_status(format!("Opened '{rel_path}' in {editor}")),
            Err(e) => self.set_status(format!("Could not open '{rel_path}' in {editor}: {e}")),
        }
    }

    /// Opens the repository in the external editor of Settings.
    pub fn open_repository_in_external_editor(&mut self) {
        let editor = ctrlgit_core::ops::editor_display_name(&self.config.editor_command);
        match ctrlgit_core::open_in_editor(&self.repo_root, &self.config.editor_command) {
            Ok(()) => self.set_status(format!("Opened in {editor}")),
            Err(e) => self.set_status(format!("Failed to open editor: {e}")),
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
        // One message for every entry that reveals (interface review 0.33, X14): the toolbar's
        // Folder, the palette, the menus of files and folders.
        let shown = if candidate_is_root(&self.repo_root, rel_path) {
            "the repository's folder".to_string()
        } else {
            format!("'{rel_path}'")
        };
        self.set_status(format!("Opened in the file manager: {shown}"));
        crate::external::open(&self.repaint, target_dir, move |e| {
            format!("Could not open the file manager on {shown}: {e}")
        });
    }

    /// Opens a system terminal in `folder`, and says why when it cannot: one message for the
    /// toolbar, the palette, the menus (interface review 0.33, X14: three said it three ways).
    pub(crate) fn open_system_terminal(&mut self, folder: &str) {
        if let Err(e) = open_terminal(folder) {
            self.set_status(format!("Could not open the terminal: {e}"));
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
        // Asked first, as every delete is (`ctrlgit.confirm.deleteBranch`; interface review
        // 0.33, X2).
        self.request_destructive(DestructiveAction::DeleteBranch { name });
    }

    /// Tag `name` as an action names it to git ([`crate::branch_menu::tag_revision`]): in full
    /// beside a branch of its name or the stash. Anything that is no tag here (a commit's id) is
    /// passed as it is.
    pub(crate) fn tag_revision(&self, name: &str) -> String {
        match self.repo_state.as_ref() {
            Some(repo) if repo.tags.iter().any(|tag| tag.name == name) => {
                crate::branch_menu::tag_revision(repo, name)
            }
            _ => name.to_string(),
        }
    }

    pub fn checkout_branch(&mut self, branch_or_ref: &str) {
        let root = self.repo_root.clone();
        self.checkout_branch_in(&root, branch_or_ref);
    }

    /// [`Self::checkout_branch`] in the repository at `root`: the one a dialog is about
    /// (`app/dialog_runs.rs`), which is shown.
    pub(crate) fn checkout_branch_in(&mut self, root: &str, branch_or_ref: &str) {
        // A double click, which no menu entry turned off, while an operation is stopped: said now,
        // before any question. Looked at again on disk, as it may have ended in a terminal since.
        if self
            .repo_state
            .as_ref()
            .is_some_and(|repo| repo.root == root && repo.operation.is_some())
            && let Some(kind) = ctrlgit_core::ops::stopped_operation(root)
        {
            self.set_status(format!(
                "Checkout failed: {}. Nothing was changed.",
                ctrlgit_core::ops::no_checkout_during(&kind)
            ));
            return;
        }
        // A remote branch the local one has diverged from, after a rebase or force push on the
        // remote: checking out the local one would not move it, so ask.
        if let Some(modal) = self
            .reset_local_prompt(branch_or_ref)
            .filter(|m| matches!(m, PromptModal::ResetLocalToRemote { ahead, behind, .. } if *ahead > 0 && *behind > 0))
        {
            self.open_dialog(root.to_string(), modal);
            return;
        }
        let target = branch_or_ref.to_string();
        let job_target = target.clone();
        let autostash = self.config.checkout_autostash;
        let job = move |root: &str| {
            let run = || checkout(root, &job_target);
            let done = if autostash {
                checkout_with_autostash(root, &job_target, run).map(|(message, note)| match note {
                    Some(note) => format!("{message}; {note}"),
                    None => message,
                })
            } else {
                run()
            };
            done.map_err(|e| failed("Checkout failed", e))
        };
        let label = format!("Checking out '{target}'");
        // A remote branch: when its local branch tracks it and is behind, the checkout
        // fast-forwards it with `git merge --ff-only`, which `merge.autoStash` makes stash and
        // reset first. Asked about then (the release review of 2026-12-07, I2), decided off the
        // frame as the checkout decides, with the branches as they are now, never from those the
        // window last read (the release review of 0.30.1, minor 4: an upstream set in a terminal
        // since). With nothing in the way, or without the setting, no git process runs before
        // the checkout. A local branch of that name is what the name means, as for git; the
        // window's list says so only for its own repository.
        let local_branch = self.repo_state.as_ref().is_some_and(|repo| {
            repo.root == root
                && !branch_or_ref.starts_with("refs/remotes/")
                && repo.branches.iter().any(|b| b.name == branch_or_ref)
        });
        if local_branch {
            self.queue_local_job_in(
                root,
                &label,
                Some(JobFollowUp::Checkout(half_done::CheckingOut::switch(
                    target,
                ))),
                job,
            );
            return;
        }
        let run = git_autostash::GitAutostashRun {
            checkout: Some(half_done::CheckingOut::switch(target.clone())),
            ..git_autostash::GitAutostashRun::when(
                git_autostash::Autostashes::Checkout { target },
                label,
                "checkout",
                "Nothing was checked out",
                false,
                job,
            )
        };
        self.queue_asking_git_autostash(root, run);
    }

    /// The "Reset Local to Here" question for remote branch `remote_branch` (`origin/feat`), when
    /// the local branch of its name tracks it and points elsewhere; `None` otherwise.
    pub(crate) fn reset_local_prompt(&self, remote_branch: &str) -> Option<PromptModal> {
        let repo = self.repo_state.as_ref()?;
        // `refs/remotes/origin/feat` is the remote branch, named in full because a local branch
        // has its name (`crate::branch_menu::branch_revision`); that local branch is what the
        // short name means, as for `git checkout`.
        let remote_branch = match remote_branch.strip_prefix("refs/remotes/") {
            Some(name) => name,
            None if repo.branches.iter().any(|b| b.name == remote_branch) => return None,
            None => remote_branch,
        };
        let local = crate::branch_menu::local_to_reset(repo, remote_branch)?;
        let upstream = local.upstream.as_ref()?;
        Some(PromptModal::ResetLocalToRemote {
            branch: local.name.clone(),
            remote_branch: remote_branch.to_string(),
            ahead: upstream.ahead.max(0) as usize,
            behind: upstream.behind.max(0) as usize,
            current: local.current,
        })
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
            refs_ignore_case: repo.refs_ignore_case,
            remote_branches: repo
                .remote_branches
                .iter()
                .map(|r| r.name.clone())
                .filter(|n| !n.ends_with("/HEAD"))
                .collect(),
            tags: repo.tags.iter().map(|t| t.name.clone()).collect(),
            on_no_commit: repo.refs_on_no_commit.clone(),
            checked_out: repo
                .worktrees
                .iter()
                .filter_map(|w| Some((w.branch.clone()?, w.path.clone())))
                .collect(),
            // Not a branch a rebase's `update-refs` holds there: git checks it out here.
            held: repo
                .worktrees
                .iter()
                .flat_map(|w| {
                    w.held_branches
                        .iter()
                        .filter(|held| held.by.refuses_checkout())
                        .map(|held| (held.clone(), w.path.clone()))
                })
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
        self.open_dialog(
            self.repo_root.clone(),
            PromptModal::AddWorktree(Box::new(form)),
        );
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
            submodules_after(
                &checked_out,
                ctrlgit_core::ops::update_submodules_after_checkout(root, recursive),
            )
        });
    }

    /// Steps through the list of changed files in the inspector (commit, multi-commit, or working directory),
    /// selecting the file, opening it in the editor or requesting its diff, and scrolling the inspector row into view.
    pub fn step_inspector_file(&mut self, forward: bool) {
        // ↓, ↑, Alt+↓ and Alt+↑ too: with one file in conflict the "next" one is the same file,
        // opened again without its picks.
        if self.merge_picks_stay() {
            return;
        }
        // In the order the lists show them, tree or flat: folders first at each level.
        let as_shown = |mut files: Vec<FileChange>| {
            ctrlgit_core::types::sort_files_naturally(&mut files);
            files
        };
        if let Some(ref md) = self.multi_commit_detail.clone() {
            let md_files = as_shown(md.files.clone());
            if md_files.is_empty() {
                return;
            }
            let current_idx = self
                .inspector_state
                .selected_file
                .as_ref()
                .and_then(|sel| md_files.iter().position(|f| f.path == sel.path));
            let next_idx = match current_idx {
                Some(idx) => {
                    if forward {
                        (idx + 1) % md_files.len()
                    } else {
                        (idx + md_files.len() - 1) % md_files.len()
                    }
                }
                None => {
                    if forward {
                        0
                    } else {
                        md_files.len() - 1
                    }
                }
            };
            let file = md_files[next_idx].clone();
            self.inspector_state.conflict_editor = None;
            self.inspector_state.selected_file = Some(file.clone());
            self.inspector_state.is_working_tree = false;
            self.inspector_state.is_staged = false;
            self.inspector_state.diff_selection.clear();
            self.inspector_state.scroll_to_selected = true;
            if self.editor_file_path.is_some() {
                self.step_file_view_to_committed(&file);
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
            let mut files = as_shown(d.files.clone());
            if let Some(ref untracked) = d.untracked {
                files.extend(as_shown(untracked.files.clone()));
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
                self.step_file_view_to_committed(&file);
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
            // From the one being read, when the arrow is pressed again before it shows.
            let current_idx = self
                .conflict_being_opened()
                .or(self
                    .inspector_state
                    .conflict_editor
                    .as_ref()
                    .map(|editor| editor.path.as_str()))
                .and_then(|path| conflicts.iter().position(|f| f.path == path));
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
        if let Some(repo) = self.repo_state.as_ref() {
            let mut items: Vec<(FileChange, bool)> = Vec::new();
            for f in as_shown(repo.working.unstaged.clone()) {
                items.push((f, false));
            }
            for f in as_shown(repo.working.staged.clone()) {
                items.push((f, true));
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

    /// A commit selected by the user (a branch, a search, the reflog, bisect): not while the
    /// merge tool holds picks not saved (`merge_picks_stay`).
    fn select_commit(&mut self, hash: String) {
        if self.merge_picks_stay() {
            return;
        }
        self.select_commit_internal(hash, true);
    }

    /// [`Self::select_commit`] made by the app itself (a refresh with the graph's filter on, a
    /// bisect step): with the merge tool's picks not saved it selects nothing and says nothing,
    /// so a refresh never takes the user back to the graph or covers the bar (counter-review
    /// of the 0.34 phase 9b).
    pub(super) fn select_commit_quietly(&mut self, hash: String) {
        if !self.merge_picks_unsaved() {
            self.select_commit_internal(hash, true);
        }
    }

    /// [`Self::select_commit`] of a row on screen: the graph does not move.
    fn select_commit_in_graph(&mut self, hash: String) {
        if self.merge_picks_stay() {
            return;
        }
        self.select_commit_internal(hash, false);
    }

    fn select_commit_internal(&mut self, hash: String, scroll: bool) {
        self.selected_hashes.clear();
        self.selected_hashes.insert(hash.clone());
        self.reach_the_commit_selected();
        self.graph_place.once_shown = None;
        self.multi_commit_detail = None;
        self.load_commit_detail_view(&hash);

        if !scroll {
            self.forget_the_jump();
            self.graph_state.target_scroll_y = None;
            self.graph_state.scroll_anim_start_time = None;
            return;
        }

        self.scroll_graph_to(hash);
    }

    /// The graph's columns (widths, which are shown, the date's format) as the settings have
    /// them: on the Settings page, and once `config.json` is read again (*Retry*).
    pub(super) fn graph_columns_from_config(&mut self) {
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
    }

    /// The details of a selection of several commits made again when the rows just read have
    /// more of them than those it was made from: the commits a cherry-pick made are selected as
    /// its job ends, before the refresh that brings them, and the details compared the commits
    /// it picked, or the first one made only (review of the 0.34, I12). Counted once a refresh,
    /// never a frame.
    pub(super) fn redo_selection_details(&mut self) {
        if self.selected_hashes.len() < 2 || self.merge_picks_unsaved() {
            return;
        }
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        if self.rows_selected(repo).len() > self.multi_detail_rows {
            self.update_commit_selection_details();
        }
    }

    /// The rows of `repo` selected, from the top: looked up in the graph's index, as going through
    /// hundreds of thousands of rows for each refresh would take a frame.
    fn rows_selected(&self, repo: &RepoState) -> Vec<usize> {
        let mut rows: Vec<usize> = match self.graph_state.row_index_of(repo) {
            Some(index) => (self.selected_hashes.iter())
                .filter_map(|hash| index.get(hash).copied())
                .collect(),
            None => (repo.rows.iter().enumerate())
                .filter(|(_, row)| self.selected_hashes.contains(&row.hash))
                .map(|(at, _)| at)
                .collect(),
        };
        rows.sort_unstable();
        rows
    }

    fn update_commit_selection_details(&mut self) {
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.inspector_state.diff_selection.clear();
        self.inspector_state.is_working_tree = false;
        self.inspector_state.is_staged = false;

        self.multi_detail_rows = 0;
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
                let selected_indices = self.rows_selected(repo);
                self.multi_detail_rows = selected_indices.len();

                if !selected_indices.is_empty() {
                    let newest_idx = selected_indices[0];
                    let oldest_idx = selected_indices[selected_indices.len() - 1];
                    let newest_row = &repo.rows[newest_idx];
                    let oldest_row = &repo.rows[oldest_idx];

                    let target = newest_row.hash.clone();
                    // Two commits are compared with each other, wherever they are in the graph
                    // (`git diff older newer`); more show the changes they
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
                    // Those a search found are listed by date, and a commit rebased can be older
                    // than its parent: their history says which came first.
                    let by_history = pair && found::shows_the_found(repo);
                    self.request_multi_files(base, oldest, target, by_history);
                } else {
                    // None of them read yet: no details of other commits meanwhile.
                    self.multi_commit_detail = None;
                }
            }
        }
    }
}

impl eframe::App for CtrlGitApp {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.window_state.track(ctx);
        // The Performance Report times the frames while it runs, and only then.
        if let Some(report) = self.perf_report.as_mut() {
            report.frame_started(frame.info().cpu_usage);
        }
        self.run_logic(ctx);
        if self.perf_report.is_some() {
            self.advance_perf_report(ctx);
        }
    }

    /// On exit and every 30 seconds: the window's state, where eframe restores it from
    /// (`window_state`; the executable turns eframe's own save of it off).
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.window_state.save(storage);
    }

    /// The app's `persistence` feature keeps only the window's place and size: egui's own memory
    /// (scroll offsets, popups, the size of each panel) changes with every frame, and would
    /// rewrite the file every 30 seconds for state the config already keeps where it counts.
    fn persist_egui_memory(&self) -> bool {
        false
    }

    /// While the startup animation plays, its keys and clicks skip it and reach nothing else.
    /// The wheel and the trackpad scroll as far as the system's other apps (`scroll.rs`).
    /// While the Performance Report scrolls the lists, its wheel events, as the mouse's: after
    /// the scaling, so it measures the same distances on every machine.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(splash) = self.splash.as_mut() {
            splash.take_input(raw_input);
        }
        let (mut focused, mut wheel) = (false, false);
        for event in &raw_input.events {
            focused |= matches!(event, egui::Event::WindowFocused(true));
            wheel |= matches!(event, egui::Event::MouseWheel { .. });
        }
        if focused {
            self.system_wheel = crate::scroll::SystemWheel::read();
        }
        if wheel {
            let time = raw_input.time.unwrap_or_else(|| ctx.input(|i| i.time));
            self.pixel_gesture
                .start_where_missing(&mut raw_input.events, time);
            crate::scroll::WheelScaling {
                speed: self.config.scroll_speed,
                zoom_factor: ctx.zoom_factor(),
                system: self.system_wheel,
            }
            .apply(&mut raw_input.events);
        }
        if let Some(report) = self.perf_report.as_mut() {
            report.give_input(raw_input);
        } else if std::mem::take(&mut self.perf_pointer_gone) {
            raw_input.events.push(egui::Event::PointerGone);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.shown_editor = crate::inspector::code_editor::shown_editor(&ctx);
        // First, so its Enter and Escape reach no other dialog or shortcut.
        if let Some(dialog) = self.askpass_dialog.take_if(|dialog| dialog.withdrawn()) {
            // Its git ended (Cancel, a time limit, any other end): nobody waits for an answer.
            let said = dialog.close_withdrawn(&ctx);
            self.set_status(said);
            // The next question may be waiting already.
            ctx.request_repaint();
        }
        if let Some(dialog) = self.askpass_dialog.take() {
            let shown = dialog.show(&ctx);
            self.askpass_dialog = shown.dialog;
            if let Some(command) = shown.skip_retries_of {
                if self.retries_skipped.len() >= 16 {
                    self.retries_skipped.pop_front();
                }
                self.retries_skipped.push_back(command);
                // The next question may be waiting already.
                ctx.request_repaint();
            }
            // Chosen in the dialog: the setting follows, for every key, as in Settings → SSH.
            if let Some(remember) = shown.remember {
                self.config.ssh_passphrase_storage = remember.setting().to_string();
                self.save_settings();
            }
        }
        // A copy made in a menu last frame says so; the menus that copy a full path read the root.
        if let Some(said) = crate::buttons::take_copied(&ctx) {
            self.set_status(said);
        }
        crate::buttons::set_shown_root(&ctx, &self.repo_root);
        // Before any shortcut: while the terminal has the keyboard, its keys go to the shell.
        self.terminal_state.capture_input(&ctx);
        let mut next_open_repo = None;
        let mut next_close_tab = None;
        if self.inspector_state.conflict_editor.is_none() {
            self.conflict_sidebar_override = None;
            self.conflict_inspector_override = None;
        }
        if !self.code_view_open() {
            self.code_sidebar_override = None;
        }
        if !self.files_view_open() {
            self.files_inspector_override = None;
        }
        self.code_view_settled =
            self.code_view_open() && (self.code_view_settled || !egui::Popup::is_any_open(&ctx));

        // A click is waiting for a read (`app/click_reads.rs`): the pointer says so.
        if self.reads_pending > 0 {
            ctx.set_cursor_icon(egui::CursorIcon::Progress);
        }

        self.paint_drop_hint(&ctx);

        // The external editor the files' menus offer (from answers kept in `ctrlgit_core`).
        crate::external_editor::publish(&ctx, &self.config.editor_command);
        crate::branch_menu::publish_pull_requests(&ctx, self.config.pull_requests_enabled);
        let pull_requests = (
            self.config.pull_requests_enabled,
            self.config.pull_requests_auto_load,
        );
        if pull_requests != self.pull_requests_settings_seen {
            self.pull_requests_settings_seen = pull_requests;
            if let Some(closed) = self.set_pull_requests_enabled(pull_requests.0) {
                self.set_status(format!("Pull requests turned off. {closed}"));
            }
        }
        self.stop_ai_turned_off();
        self.fill_pending_secrets();
        self.say_failed_saves(&ctx);
        self.say_keychain_given_up();
        crate::external_editor::publish_tools(
            &ctx,
            &self.repo_root,
            &self.config.diff_tool_command,
            &self.config.merge_tool_command,
        );

        // Keyboard Shortcuts
        self.handle_shortcuts(ui, &mut next_open_repo, &mut next_close_tab);

        // Top Toolbar & Menu Bar
        self.render_top_bar(ui, &mut next_open_repo, &mut next_close_tab);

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
            let from_a_commit = self.graph_place.from.is_some();
            if let Some(ref solo) = self.solo_ref
                && !from_a_commit
            {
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
                            ui.label(
                                egui::RichText::new("\u{E47C} Solo Mode")
                                    .strong()
                                    .color(info()),
                            );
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
                                            solid_button(
                                                "\u{E4F6} Show All Branches",
                                                Tone::Accent,
                                            )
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
            if self.solo_ref.is_none() && elements_hidden && !from_a_commit {
                let mut parts = Vec::new();
                if !self.muted_branches.is_empty() {
                    parts.push(match self.muted_branches.len() {
                        1 => "1 branch".to_string(),
                        count => format!("{count} branches"),
                    });
                }
                if self.hide_tags {
                    parts.push(match self.muted_tags.len() {
                        0 => "all tags".to_string(),
                        shown => format!("all tags but {shown}"),
                    });
                } else if !self.muted_tags.is_empty() {
                    parts.push(match self.muted_tags.len() {
                        1 => "1 tag".to_string(),
                        count => format!("{count} tags"),
                    });
                }
                if self.hide_stashes {
                    parts.push(match self.muted_stashes.len() {
                        0 => "all stashes".to_string(),
                        shown => format!("all stashes but {shown}"),
                    });
                } else if !self.muted_stashes.is_empty() {
                    parts.push(match self.muted_stashes.len() {
                        1 => "1 stash".to_string(),
                        count => format!("{count} stashes"),
                    });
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
                        // The button first, the sentence in the room it leaves, cut with "…" and
                        // whole on hover; one eye, painted (interface review 0.33, F2: at 700 px
                        // the text ran under the button, and an eye in the text made two).
                        let text = format!("Elements hidden in graph: {hidden_summary}");
                        let mut show_all = false;
                        crate::fit::row_with_trailing(
                            ui,
                            "muted_banner",
                            ui_px(120.0),
                            |ui| {
                                show_all = ui
                                    .add(solid_button(SHOW_ALL_HIDDEN, Tone::Accent).min_size(vec2(0.0, 24.0)))
                                    .on_hover_text("Show all hidden branches, tags and stashes in the graph again")
                                    .clicked();
                            },
                            |ui| {
                                ui.horizontal(|ui| {
                                    let (icon_rect, _) =
                                        ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                                    paint_codicon(ui.painter(), icon_rect, Codicon::EyeClosed, warning());
                                    ui.add(
                                        egui::Label::new(egui::RichText::new(&text).strong().color(warning()))
                                            .truncate(),
                                    )
                                    .on_hover_text(&text);
                                });
                            },
                        );
                        if show_all {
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
            }
        }

        // Bottom Status Bar (3 distinct non-overlapping zones: Left Repo info, Center Notification badge, Right Tools)
        self.render_status_bar(ui);

        // Git Output & Diagnostics Console Drawer Panel (sits above Status Bar)
        if self.console_state.is_open {
            let max_height = crate::console::max_height(ui.available_height());
            self.console_state.height = self.console_state.height.min(max_height);
            egui::Panel::bottom("console_drawer_panel")
                .exact_size(self.console_state.height)
                .resizable(false)
                .show_separator_line(true)
                .show(ui, |ui| {
                    render_console_drawer(ui, &mut self.console_state);
                });
        }

        // The side panels' widths for this frame, narrower than chosen when the window is too
        // narrow for both and the middle (`panel_widths`). The right one is the tab's: the
        // inspector, or Compare's file list once there is one.
        let alone = self.first_screen_alone();
        let right = match self.active_tab {
            AppTab::Graph if self.is_inspector_visible() && !alone => {
                Some((self.config.inspector_width.clamp(200.0, 750.0), 200.0))
            }
            AppTab::Compare if self.compare_file_list_shown() => {
                Some((self.config.inspector_width.clamp(220.0, 600.0), 220.0))
            }
            _ => None,
        };
        self.side_panels = panel_widths::SidePanels {
            total: ui.available_width(),
            left: (self.is_sidebar_visible() && !alone).then(|| {
                let width = self.config.sidebar_width.clamp(140.0, 600.0);
                // Settings' column has the width of its longest page name (D1).
                if self.active_tab == AppTab::Settings {
                    crate::settings::settings_column_width(ui, width)
                } else {
                    width
                }
            }),
            right,
        };

        // Left Sidebar (Branches, Remotes, Submodules, Tags, Stashes, or Settings Navigation)
        self.perf_sidebar_rect = None;
        if self.is_sidebar_visible() && !alone {
            let sb_width = self.side_panels.left_drawn();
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
                        self.sidebar_state.sparse_checkout =
                            self.repo_health().is_some_and(|health| health.sparse);
                        // The rebase editor in the middle (the Graph tab's) has the keys too:
                        // its Delete marks a row, it does not drop the rows picked here earlier.
                        self.sidebar_state.keys_free = !self.something_on_top(ui.ctx())
                            && !(self.rebase_editor.is_some() && self.active_tab == AppTab::Graph);
                        let graph = &self.graph_state;
                        let ancestry = |a: &str, d: &str| graph.is_ancestor(repo, a, d);
                        if let Some(action) = render_sidebar(
                            ui,
                            &mut self.sidebar_state,
                            repo,
                            &ancestry,
                            &mut self.config,
                        ) {
                            self.dispatch_sidebar_action(ui.ctx(), action, &mut next_open_repo);
                        }
                    } else {
                        // Being opened: with nothing open the panel is not drawn
                        // (`first_screen_alone`).
                        ui.vertical_centered(|ui| {
                            ui.add_space(30.0);
                            ui.spinner();
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new("Loading repository...").color(text_dim()),
                            );
                        });
                    }
                });

            let sb_rect = sidebar_response.response.rect;
            self.perf_sidebar_rect = Some(sb_rect);
            let sb_sep_rect = Rect::from_min_max(
                pos2(sb_rect.right() - 4.0, sb_rect.top()),
                pos2(sb_rect.right() + 4.0, sb_rect.bottom()),
            );
            // Settings' column is as wide as its longest page name (D1): the edge doesn't move
            // it, nor the repository's sidebar, whose width is the one saved.
            let resizable = self.active_tab != AppTab::Settings;
            let sb_sep_resp = ui.interact(
                sb_sep_rect,
                ui.make_persistent_id("sidebar_resize_splitter"),
                if resizable {
                    Sense::click_and_drag()
                } else {
                    Sense::hover()
                },
            );
            if resizable && (sb_sep_resp.hovered() || sb_sep_resp.dragged()) {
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
                // The width that draws the sidebar where the pointer is: in a narrow window,
                // wider than that, as both panels give way in proportion (`panel_widths`).
                if delta != 0.0 {
                    self.config.sidebar_width =
                        self.side_panels.left_for(sb_width + delta, 140.0, 600.0);
                }
            }
            // Saved once, when the drag ends: `dragged()` is already false on the release frame.
            if sb_sep_resp.drag_stopped() {
                self.save_settings();
            }
            if sb_sep_resp.double_clicked() {
                self.config.sidebar_width = 240.0;
                self.save_settings();
            }
        }

        if let Some(p) = next_open_repo {
            self.open_repository(p);
        }
        if let Some(idx) = next_close_tab {
            self.close_repo_tab(idx);
        }

        if self.active_tab != AppTab::Settings {
            // Asked in place, the question of *Reset Defaults* goes with the page however it is
            // left (Esc, Ctrl+,, a tab): it is not waiting there when Settings opens again.
            self.settings_state.confirm_reset = false;
            self.settings_state.confirm_import = None;
            crate::theme_picker::forget_slot_question(ui.ctx());
            crate::settings::receive_ssh_answers(
                ui.ctx(),
                &mut self.config,
                &mut self.settings_state,
            );
        }

        self.answer_conflict_changed();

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
            AppTab::Graph => self.render_graph_tab(ui),
            AppTab::Changes => {
                // Working Changes seamlessly integrates into the Right Toolbar & Central Diff View
                self.active_tab = AppTab::Graph;
                self.selected_hashes.clear();
                self.selected_hashes.insert("WORKTREE".to_string());
                self.commit_detail = None;
                self.graph_state.scroll_to_hash = Some("WORKTREE".to_string());
            }
            // No repository: the first screen, as the Graph tab shows it; git is not asked
            // about a repository that isn't there (interface review of 0.33, F1).
            AppTab::Compare | AppTab::Reflog if self.repo_root.is_empty() => {
                egui::CentralPanel::default().show(ui, |ui| self.render_first_screen(ui));
            }
            AppTab::Compare => {
                egui::CentralPanel::default().show(ui, |ui| self.render_compare_view(ui));
            }
            AppTab::Reflog => {
                egui::CentralPanel::default().show(ui, |ui| self.render_reflog_view(ui));
            }
        }

        // Modals

        // The dialog on screen, or set aside under *Quit CtrlGit?* (B18).
        if let Some((tested, how, result)) = self.patch_check.take()
            && let Some(PromptModal::ApplyPatch {
                patch_path,
                as_commit,
                three_way,
                index,
                check_result,
                checking,
            }) = self
                .prompt_modal
                .iter_mut()
                .chain(self.pending_modal.iter_mut().map(|(_, _, modal)| modal))
                .find(|modal| matches!(modal, PromptModal::ApplyPatch { .. }))
        {
            *checking = false;
            // The answer for the patch and choices still shown, not for older ones.
            let shown = ctrlgit_core::ops::PatchApply {
                as_commit: *as_commit,
                three_way: *three_way,
                index: *index,
            };
            if std::path::Path::new(patch_path.trim()) == tested && shown == how {
                *check_result = Some(result);
            }
        }
        let mut run = None;
        let mut handed_over = None;
        // The dialog acts on the repository it is about, never on another one shown since
        // (review 2026-11-26, A3): a switch closes it, and this is the last line of defence.
        self.bind_dialog();
        let dialog_root = self
            .prompt_modal_root
            .clone()
            .unwrap_or_else(|| self.repo_root.clone());
        let instance = self.prompt_modal_instance;
        let mut pickers = crate::dialog::DialogPickers {
            folder_tx: &self.clone_dest_pick_tx,
            file_tx: &self.patch_file_pick_tx,
            opened: None,
        };
        let msg = render_prompt_modal(
            &ctx,
            &mut self.prompt_modal,
            &dialog_root,
            instance,
            &mut pickers,
            &mut run,
            &mut handed_over,
            self.repo_state.as_ref(),
            &mut self.sidebar_state.ci,
        );
        // The answer of the picker opened goes to this dialog only (review 2026-11-26, R13).
        match pickers.opened {
            Some(crate::dialog::Picker::File) => {
                self.file_pick_asker = Some((dialog_root.clone(), instance));
            }
            Some(crate::dialog::Picker::Folder) => {
                self.folder_pick_asker = Some(PickAsker::Dialog {
                    root: dialog_root.clone(),
                    instance,
                });
            }
            None => {}
        }
        // The next dialog of one that handed over, about the same repository.
        if let Some(next) = handed_over {
            self.open_dialog(dialog_root.clone(), next);
        }
        self.bind_dialog();
        self.run_dialog(&ctx, dialog_root, run, msg);

        self.answer_drop_menu();
        if let Some(menu) = self.branch_drop_menu.as_ref() {
            match render_drop_menu(&ctx, menu) {
                DropMenuOutcome::Open => {}
                DropMenuOutcome::Close => self.branch_drop_menu = None,
                // The menu acts on the repository it was opened in, never on another one shown
                // since (review 2026-11-26, R11): a switch closes it, and this is the last line
                // of defence, as for a dialog's `DialogRun`.
                DropMenuOutcome::Run(_) if menu.root != self.repo_root => {
                    let about = repo_display_name(&menu.root);
                    self.branch_drop_menu = None;
                    self.say_from_elsewhere(format!(
                        "Nothing was done: the menu was about {about}, which is no longer shown"
                    ));
                }
                DropMenuOutcome::Run(action) => {
                    self.branch_drop_menu = None;
                    self.run_drop_action(action);
                }
            }
        }
        paint_drag_ghost(&ctx);
        crate::graph::canvas::paint_commit_drag_ghost(&ctx);

        if self.command_palette.is_open {
            let context = self.palette_context();
            self.command_palette.set_context(context);
        }
        if let Some(palette_action) = self.command_palette.render(&ctx) {
            match palette_action {
                PaletteAction::OpenFile(path) => {
                    self.open_editor_file(path);
                }
                PaletteAction::ExecuteCommand(cmd) => {
                    self.execute_palette_command(cmd);
                }
                PaletteAction::Picked(kind, value) => {
                    self.handle_palette_pick(&ctx, kind, value);
                }
            }
        }

        self.render_sparse_window(&ctx);
        self.render_create_pr_window(&ctx);
        self.render_code_search(&ctx);
        self.render_range_diff(&ctx);
        self.render_perf_report(&ctx);
        let repo_action =
            self.clone_repo_modal
                .render(&ctx, &mut self.config, &mut self.settings_state);
        match &repo_action {
            Some(RepoManagementAction::Open(path)) => {
                self.clone_repo_modal.close();
                self.open_repository(path.clone());
            }
            Some(RepoManagementAction::BrowseToOpen) => {
                self.clone_repo_modal.close();
                self.open_repository_dialog();
            }
            Some(RepoManagementAction::Initialized {
                path,
                message,
                failed,
            }) => {
                let status = if *failed {
                    format!("Error: {message}")
                } else {
                    message.clone()
                };
                self.clone_repo_modal.close();
                self.open_repository(path.clone());
                // Shown once the new repository has loaded, instead of "Repository refreshed":
                // a push that failed must stay in sight.
                self.status_after_refresh = Some(AfterRead {
                    message: status.clone(),
                    root: path.clone(),
                    named: false,
                });
                // About the repository opened, which may wait for its trust check: still the one
                // shown before that.
                self.set_status(status);
                self.status_about.clone_from(path);
            }
            Some(RepoManagementAction::Clone { .. }) | None => {}
        }
        if let Some(RepoManagementAction::Clone {
            url,
            target: target_path,
            options,
        }) = repo_action
        {
            let (cancel, progress) = self.clone_repo_modal.begin_clone();
            // A sparse clone has only the files at the top: its folders are chosen next.
            self.large_repo.sparse_after_clone = options
                .sparse
                .then(|| target_path.to_string_lossy().to_string());
            self.set_status(format!("Cloning {}...", url));

            let tx = self.clone_res_tx.clone();
            let target = target_path.to_string_lossy().to_string();
            let repaint = ctx.clone();

            // A clone that never answered would leave the window "cloning", and it can't be closed
            // then: a panic is an error, and so is a thread that could not start.
            let spawned = std::thread::Builder::new()
                .name("ctrlgit-bg-clone".into())
                .spawn(move || {
                    let res = repo_work::run_caught(|| {
                        ctrlgit_core::clone_repository_with_options(
                            &url,
                            &target,
                            &options,
                            &cancel,
                            |line| {
                                if let Ok(mut last) = progress.lock() {
                                    *last = line.to_string();
                                }
                            },
                        )
                        .map_err(|e| e.to_string())
                    })
                    .and_then(|res| res);
                    let _ = tx.send((res, target));
                    repaint.request_repaint();
                });
            if let Err(error) = spawned {
                self.clone_repo_modal
                    .finish_error(Some(format!("Could not start the clone: {error}")));
            }
        }
        if self.clone_repo_modal.request_system_picker {
            self.clone_repo_modal.request_system_picker = false;
            let current = PathBuf::from(&self.clone_repo_modal.parent_dir_input);
            if spawn_safe_folder_dialog_with_title(
                self.clone_dest_pick_tx.clone(),
                Some(current),
                "Select Clone Destination Directory",
            ) {
                self.folder_pick_asker = Some(PickAsker::CloneWindow);
            }
        }
        if self.settings_state.request_clone_folder_picker {
            self.settings_state.request_clone_folder_picker = false;
            let current = self.default_clone_dir();
            if spawn_safe_folder_dialog_with_title(
                self.clone_dest_pick_tx.clone(),
                current,
                "Select Default Clone Directory",
            ) {
                self.folder_pick_asker = Some(PickAsker::DefaultCloneFolder);
            }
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
        if let Some(action) = self.settings_state.request_speedup.take() {
            self.run_speedup(action);
        }
        if std::mem::take(&mut self.settings_state.request_open_sparse) {
            self.open_sparse_checkout();
        }
        if std::mem::take(&mut self.settings_state.request_fetch_full_history) {
            self.fetch_full_history();
        }
        if let Some(action) = self.settings_state.request_lfs_action.take() {
            self.queue_lfs_action(action.clone(), Some(JobFollowUp::LfsSettings(action)));
        }
        if let Some(scope) = self.settings_state.request_identity_apply.take() {
            self.apply_identity(scope);
        }
        if let Some(scope) = self.settings_state.request_signing_apply.take() {
            self.apply_signing(scope);
        }
        if std::mem::take(&mut self.settings_state.request_git_config_read) {
            self.read_git_config_shown();
        }
        if let Some(write) = self.settings_state.request_git_config_write.take() {
            self.write_git_config(write);
        }
        if let Some(sign) = self.settings_state.request_sign_commits.take() {
            self.apply_sign_commits(sign);
        }
        if let Some(scope) = self.settings_state.request_commit_template_apply.take() {
            self.apply_commit_template(scope);
        }
        if std::mem::take(&mut self.settings_state.request_commit_template_picker) {
            let (tx, rx) = unbounded();
            let typed = self.settings_state.commit_template_input.trim();
            let start = (!typed.is_empty())
                .then(|| ctrlgit_core::ssh::expand_home(typed))
                .and_then(|path| path.parent().map(std::path::Path::to_path_buf))
                .filter(|dir| dir.is_absolute())
                .or_else(ctrlgit_core::ssh::home_dir);
            spawn_safe_file_dialog(tx, start, "Select Commit Template");
            self.settings_state.commit_template_pick = Some(rx);
        }
        if self.settings_state.request_signing_key_picker {
            self.settings_state.request_signing_key_picker = false;
            let (tx, rx) = unbounded();
            let start = std::env::home_dir().map(|home| home.join(".ssh"));
            spawn_safe_file_dialog(tx, start, "Select SSH Public Key");
            self.settings_state.signing_key_pick = Some(rx);
        }
        if self.settings_state.request_forget_credentials {
            self.settings_state.request_forget_credentials = false;
            // The passphrase of CtrlGit's key is one of the things remembered, too.
            ctrlgit_core::ssh::passphrase::forget();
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
                // The git on PATH, if it was looked up already: the dialog does not wait for it.
                .or_else(|| {
                    let git = crate::tool_probe::get(&ctx, &crate::tool_probe::Probe::SystemGit);
                    git?.ok().and_then(|git| {
                        std::path::Path::new(&git.path)
                            .parent()
                            .map(std::path::Path::to_path_buf)
                    })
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
            self.graph_columns_from_config();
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
            self.save_settings();
        }

        // Last, over everything else the frame drew.
        if crate::splash::take_play_request(&ctx) {
            self.execute_palette_command(PaletteCommand::PlayStartupAnimation);
        }
        if let Some(splash) = self.splash.as_mut() {
            // A question asked while it plays (a passphrase for the first fetch, a dialog the
            // first frames opened) is not left waiting under it.
            if self.askpass_dialog.is_some() || self.prompt_modal.is_some() {
                splash.skip();
            }
            if !splash.show(&ctx) {
                self.splash = None;
            }
        }
        if let Some(report) = self.perf_report.as_mut() {
            report.frame_ended();
        }
    }

    /// Saves the configuration once more on the way out, for anything changed since the last
    /// save (a width still being dragged, say).
    fn on_exit(&mut self) {
        self.save_settings();
        self.stop_the_search_and_wait();
        // A passphrase just typed is checked and handed to the secrets first (when it goes to
        // the keychain); then a token typed just before closing is still to be written there.
        ctrlgit_core::ssh::passphrase::settle(Duration::from_secs(2));
        ctrlgit_core::secrets::flush(Duration::from_secs(2));
        // Overwritten in memory before the process ends.
        ctrlgit_core::ssh::passphrase::forget_session();
        // Removes the askpass socket and its folder now: a question still open is cancelled.
        self.askpass_dialog = None;
        self.askpass = None;
        // The folder with no hooks a rebase got, if one did (Windows).
        ctrlgit_core::git::exec::remove_no_hooks_dir();
        // A clone left running would go on without CtrlGit: stop it, and give it a moment
        // to remove what it downloaded: up to two seconds go to what does not end when asked.
        if self.clone_repo_modal.is_cloning {
            self.clone_repo_modal
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            let _ = self.clone_res_rx.recv_timeout(Duration::from_secs(3));
        }
    }
}

/// What *Confirm Force Push* says a force push of `branch` replaces, from where git pushes it.
fn force_push_reason(
    branch: &str,
    destination: Result<ctrlgit_core::ops::PushDestination, ctrlgit_core::AppError>,
) -> String {
    match destination {
        Ok(to) if to.known => format!(
            "Replaces '{0}' with '{branch}': the commits only '{0}' has are deleted from it. Force Push with Lease refuses when one of them was never in '{branch}' (someone else's), or when the remote changed since it was last fetched.",
            to.tracking
        ),
        Ok(to) if to.remote_branch == branch => format!(
            "'{branch}' is pushed under its own name and replaces a branch of that name on the remote, if there is one."
        ),
        Ok(to) => format!(
            "'{branch}' is pushed to '{}' as '{}' and replaces a branch of that name there, if there is one.",
            to.remote, to.remote_branch
        ),
        Err(
            ctrlgit_core::AppError::General(said)
            | ctrlgit_core::AppError::Refused(said)
            | ctrlgit_core::AppError::GitError(said),
        ) => format!("Where a push of '{branch}' goes could not be read: {said}"),
        Err(error) => format!("Where a push of '{branch}' goes could not be read: {error}"),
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
    let cancelled = if what.is_empty()
        || what == "Git error"
        || ctrlgit_core::git::exec::is_cancelled(what)
        || what.starts_with("It had written")
    {
        "Cancelled".to_string()
    } else {
        format!("{what} cancelled")
    };
    with_what_it_wrote(cancelled, &message)
}

/// Before what a cancelled command had written, in its status ([`with_what_it_wrote`]).
const HAD_WRITTEN: &str = ". Before it stopped it wrote: ";

/// Before what became of the changes git had set aside for a cancelled command
/// (`ops::note_of`), in its status.
const SET_ASIDE_NOTE: &str = ". ";

/// `cancelled` ("Commit cancelled") with the line of `error` that says where a hook, or git, had
/// put the user's changes (`exec::written_before_cancel`), and where the rest is.
fn with_what_it_wrote(cancelled: String, error: &str) -> String {
    // What CtrlGit did with the changes git had set aside, instead of git's word that it had.
    if let Some(note) = ctrlgit_core::ops::note_of(error) {
        return format!("{cancelled}{SET_ASIDE_NOTE}{note}");
    }
    match ctrlgit_core::git::exec::written_before_cancel(error) {
        Some(line) => format!("{cancelled}{HAD_WRITTEN}{line} (all of it in the Git Console)"),
        None => cancelled,
    }
}

/// The folder name of the repository at `root`, for messages about a repository not shown.
fn repo_display_name(root: &str) -> String {
    std::path::Path::new(root)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| root.to_string())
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
    let (current_label, mut incoming_label) = get_merge_side_labels(repo_root);
    // A stash CtrlGit applied that git left in conflict, with no operation in progress: B is
    // that stash, named (0.32's phase 5: "Incoming (theirs)"). One small file read.
    if ctrlgit_core::git::gitdir::detect_operation(std::path::Path::new(repo_root)).is_none()
        && let Some(applied) = ctrlgit_core::ops::stash_applied_with(repo_root, &[path.to_string()])
    {
        incoming_label = format!("Stash '{}'", applied.subject);
    }
    editor.current_label = current_label;
    editor.incoming_label = incoming_label;
    Ok(editor)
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

/// What the status bar says once when `config.json` was not read in full: what was lost and
/// where the file as it was is kept.
/// What the status bar says once the system keychain is given up on.
pub(crate) const KEYCHAIN_GIVEN_UP: &str = "The system keychain did not answer in 5 s: CtrlGit goes on without the tokens and passwords saved there until it closes";

fn config_problem_message(problem: &ConfigProblem) -> String {
    if let Some(why) = &problem.not_read {
        return format!(
            "Could not read config.json ({why}): CtrlGit started with the default settings and \
             will not write over the file until it is read (Retry, above the graph)."
        );
    }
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

/// "1 commit", "3 commits": a count said the way it is read.
fn commits(count: i32) -> String {
    if count == 1 {
        "1 commit".to_string()
    } else {
        format!("{count} commits")
    }
}

/// Whether `path` names the repository's own folder (`root` itself, or empty).
fn candidate_is_root(root: &str, path: &str) -> bool {
    path.is_empty()
        || std::path::Path::new(path) == std::path::Path::new(root)
        || path.trim_end_matches(['/', '\\']) == root.trim_end_matches(['/', '\\'])
}

/// Whether a status message tells of something done, to show it as good news rather than as
/// plain information: "Push completed", "Changes committed", "Created tag 'v1'".
fn is_success_status(message: &str) -> bool {
    let first = message.lines().next().unwrap_or_default();
    !is_failure_status(message)
        && ([" completed", " committed", " amended", " aborted"]
            .iter()
            .any(|end| first.ends_with(end))
            || [
                "Created ",
                "Renamed ",
                "Deleted ",
                "Removed ",
                "Discarded ",
                "Reset ",
                "Skipped ",
                "Unlocked ",
                "Locked ",
                "Opened in ",
            ]
            .iter()
            .any(|start| first.starts_with(start)))
}

/// Whether a status-bar message says that something failed: shown in red, longer, and a click
/// on it opens the Git Console with the command's whole output.
/// The status of a job that failed: `<what>: <error>`, or the error alone when git did the
/// action in part (a checkout that left files behind, a stash saved but not cleaned), whose
/// message says what was done and what was not (`ops::is_partly_done`).
/// What the status says after a checkout (`checked_out`, its own message) and the submodule
/// update that followed it. A checkout git did only in part keeps its message whole, so the
/// status is still a failure that names the files; so does an update that left files behind.
fn submodules_after(
    checked_out: &str,
    updated: ctrlgit_core::error::AppResult<Option<String>>,
) -> Result<String, String> {
    let partly = ctrlgit_core::ops::is_partly_done(checked_out);
    match updated {
        // Said before a post-checkout hook's words: CtrlGit's own, never the hook's.
        Ok(left) if partly => Err(ctrlgit_core::ops::add_to_checkout_message(
            checked_out,
            &ctrlgit_core::ops::and_left(ctrlgit_core::ops::SUBMODULES_UPDATED, left.as_deref()),
        )),
        // What the checkout itself left is a sentence of its own.
        Ok(left) if checked_out.contains(ctrlgit_core::ops::ON_NO_BRANCH) => {
            let updated = format!("{checked_out} The submodules were updated");
            Ok(ctrlgit_core::ops::and_left(&updated, left.as_deref()))
        }
        Ok(left) => Ok(ctrlgit_core::ops::and_left(
            &format!("{checked_out}; submodules updated"),
            left.as_deref(),
        )),
        Err(error) if partly => Err(ctrlgit_core::ops::add_to_checkout_message(
            checked_out,
            &format!("{SUBMODULES_UPDATE_FAILED}{error}"),
        )),
        Err(error) if ctrlgit_core::ops::is_partly_done(&error.to_string()) => {
            Err(format!("{checked_out}. {error}"))
        }
        Err(error) => Err(format!(
            "{checked_out}, but updating the submodules failed: {error}"
        )),
    }
}

pub(crate) fn failed(what: &str, error: impl std::fmt::Display) -> String {
    let error = error.to_string();
    if ctrlgit_core::ops::is_partly_done(&error) {
        error
    } else {
        format!("{what}: {error}")
    }
}

/// After a checkout git did in part, what [`submodules_after`] says of an update that failed
/// (`ops::SUBMODULES_UPDATED` of one that worked).
const SUBMODULES_UPDATE_FAILED: &str = "Updating the submodules failed: ";

/// What the status bar says when its repository leaves the screen while a Performance Report
/// runs (another one shown, its tab closed): a warning, so the bar gives it the room to be read
/// whole.
pub(crate) const PERF_REPORT_STOPPED: &str =
    "Performance Report stopped: its repository is no longer shown";

/// Whether a status-bar message says something was done and only a hook that runs after it
/// failed: a checkout whose `post-checkout` hook then failed, with nothing else left undone. It
/// is shown as a warning, not a failure: the checkout is done, and the note above the graph says
/// what the hook may not have done (manual check 2026-11-25: the note said done, the bar in red
/// said failed). Also [`PERF_REPORT_STOPPED`].
pub(crate) fn is_warning_status(message: &str) -> bool {
    told_by_a_part(message, warning_line)
}

fn warning_line(first: &str) -> bool {
    first.starts_with(PERF_REPORT_STOPPED)
        // Done, and commits are left that nothing names.
        || ((first.contains(ctrlgit_core::ops::ON_NO_BRANCH)
            || first.contains(ctrlgit_core::ops::NO_LONGER_IN_THE_BRANCH))
            && !failure_start(first)
            && !ctrlgit_core::ops::is_partly_done(first))
        // The merge tool's picks not saved: read whole, never taken for a passing note (review
        // of the 0.34: on the bar it was cut after its first words).
        || first.ends_with(shortcuts::PICKS_NOT_SAVED)
        || first.ends_with(shortcuts::STILL_BEING_SAVED)
        || ctrlgit_core::ops::only_post_checkout_hook_failed(first)
        || first.starts_with(ctrlgit_core::ops::HALF_MADE_REBASE_ENDED)
        || first.starts_with(ctrlgit_core::ops::HALF_MADE_REBASE_LEFT)
        || first.starts_with(ctrlgit_core::git::exec::REPOSITORY_GONE)
        // Not beside a failure of another repository's (*Fetch failed (in alpha); Nothing …*).
        || (first.contains(submodule_push::NO_LONGER_CHECKED_OUT) && !first.contains(" failed"))
        // A rebase done, with untracked files it set aside kept in the Git directory (a failed
        // restore said with it stays a failure).
        || (first.contains(ctrlgit_core::ops::SET_ASIDE_KEPT)
            && !first.contains(ctrlgit_core::ops::SET_ASIDE_NOT_ALL_BACK))
}

/// Whether a status-bar message says what the bin took ("…; 'logo.png' as it was is in the
/// Trash", "(in the Recycle Bin)"): the status bar gives it the room to be read whole.
fn says_what_the_bin_took(message: &str) -> bool {
    // Drawn every frame: no allocation.
    const IN_THE: &str = " in the ";
    let first = message.lines().next().unwrap_or_default();
    let bin = ctrlgit_core::trash::bin_name();
    first
        .match_indices(IN_THE)
        .any(|(at, _)| first[at + IN_THE.len()..].starts_with(bin))
}

/// Whether the first line of `message` is one `told` recognizes, or, when a switch named a
/// repository in it, one of its parts joined with `; ` (*Fetch failed (in alpha); Closed …*)
/// without that name, as it was said: what a part ends with tells it (phase 2c of the 0.34
/// plan). No allocation: drawn every frame.
fn told_by_a_part(message: &str, told: fn(&str) -> bool) -> bool {
    let first = message.lines().next().unwrap_or_default();
    told(first)
        || (first.contains(" (in ")
            && first.split("; ").any(|part| {
                part.strip_suffix(')')
                    .and_then(|rest| rest.rfind(" (in "))
                    .is_some_and(|at| told(&part[..at]))
            }))
}

pub(crate) fn is_failure_status(message: &str) -> bool {
    // The hook's words may say "failed" too: the checkout is done all the same.
    if is_warning_status(message) {
        return false;
    }
    told_by_a_part(message, failure_line)
}

fn failure_start(first: &str) -> bool {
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
}

fn failure_line(first: &str) -> bool {
    failure_start(first)
        || first.contains(" failed:")
        // A rebase done, but none of the files it set aside could be put back.
        || first.contains(ctrlgit_core::ops::SET_ASIDE_NOT_ALL_BACK)
        || first.contains(" failed in ")
        || first.ends_with(" failed")
        || first.ends_with(" failed)")
        || first.starts_with("Push stopped")
        || first.starts_with(ctrlgit_core::ops::NOTHING_PUSHED)
        // Several refs at once, some refused (`run_each`).
        || first.contains("; not done: ")
        || first.contains(" not started: ")
        || first.contains(" stopped short: ")
        || first.ends_with(" is not a Git repository")
        || first.starts_with("Not opened: ")
        // Stage, Unstage or Discard that git reported done and left the file (`action_check`).
        || ["Not staged: ", "Not unstaged: ", "Not discarded: "]
            .iter()
            .any(|start| first.starts_with(start))
        || (first.starts_with("Created the worktree at ") && first.contains(", but "))
        // Done, then a step after it failed: "Resolved 'a.txt', but could not load ...".
        || first.contains(", but could not ")
        // Switched with files left behind, a stash saved but not cleaned.
        || ctrlgit_core::ops::is_partly_done(first)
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
        "Push stopped by Git LFS locks: {files}. Ask for them to be unlocked, or force-unlock them in Git LFS: Manage Locks…"
    ))
}

/// Whether a push failed because the remote branch has commits the local one doesn't (git's
/// `! [rejected] ... (fetch first)` / `(non-fast-forward)`), which a pull resolves. A
/// `[remote rejected]` (a server hook, a protected branch) is not: no pull or force fixes it.
/// Push runs with `LC_ALL=C`, so these are git's English messages.
pub(crate) fn is_push_rejection(error: &str) -> bool {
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
            // Messages that did not start the usual way (docs/reviews/CODE_REVIEW_2026-11.md, 5.8).
            "Push of 'main' to origin/main failed: ! [rejected] main -> main (fetch first)",
            "Deleted branches: 1 of 2; not done: topic: not fully merged",
            "AI generation not started: no API key",
            "Created the worktree at '/w/x', but its submodules could not be cloned",
            "Repository refreshed (repository refresh failed)",
            "The file's history stopped short: bad object",
            "/home/me/notes is not a Git repository",
            "Not opened: 'file:///etc' is not a web address",
            "Resolved 'a.txt', but could not load the remaining conflicts: index.lock exists",
            // Named by a switch (phase 2c of the 0.34 plan).
            "Merge tool failed (in alpha)",
            "/home/me/notes is not a Git repository (in my (old) repo)",
            "Fetch failed (in alpha); Closed 'Search Code' unanswered: about alpha",
        ] {
            assert!(super::is_failure_status(failure), "{failure}");
        }
        for news in [
            "Push completed",
            "Reading Git LFS locks…",
            "Unlocked 'a.psd' (forced)",
            "Copied the branch name: failed-build",
            "Deleted branches: 2",
            "Created the worktree at '/w/x'",
            "Background fetch skipped a remote that needs an answer (a key's passphrase, a new host or a sign-in): Fetch to give it",
        ] {
            assert!(!super::is_failure_status(news), "{news}");
        }
    }

    /// A checkout done whose `post-checkout` hook failed is a warning (manual check
    /// 2026-11-25: the note said done, the bar in red said failed); anything else left undone
    /// with it is still a failure.
    #[test]
    fn a_checkout_whose_post_checkout_hook_failed_is_a_warning() {
        // The hook's words may say "failed": the checkout is done all the same.
        let checkout = |done: &str| -> String {
            ctrlgit_core::ops::post_checkout_failed_message(done, None, &["tests failed: 3".into()])
        };
        let silent = "Switched to 'other', but the post-checkout hook failed.";
        let add = ctrlgit_core::ops::add_to_checkout_message;
        for warning in [
            checkout("Switched to 'other'"),
            silent.to_string(),
            super::submodules_after(&checkout("Switched to 'other'"), Ok(None))
                .expect_err("said whole"),
            super::submodules_after(silent, Ok(None)).expect_err("said whole"),
            // A checkout with autostash: the changes back, with or without the hook's words.
            add(
                &checkout("Switched to 'other'"),
                ctrlgit_core::ops::AUTOSTASH_APPLIED,
            ),
            add(silent, ctrlgit_core::ops::AUTOSTASH_APPLIED),
            // A rebase done, with files it set aside kept in the Git directory.
            format!(
                "The rebase finished, but 1 untracked file(s){}another file is in their place now): 'a'. Your copies are kept in x.",
                ctrlgit_core::ops::SET_ASIDE_KEPT
            ),
        ] {
            assert!(super::is_warning_status(&warning), "{warning}");
            assert!(!super::is_failure_status(&warning), "{warning}");
            assert!(!super::is_success_status(&warning), "{warning}");
        }
        for failure in [
            ctrlgit_core::ops::post_checkout_failed_message(
                "Switched to 'release'",
                Some("The branch was not reset to 'origin/release'."),
                &["npm install failed".into()],
            ),
            super::submodules_after(
                &checkout("Switched to 'other'"),
                Err(ctrlgit_core::error::AppError::GitError("no network".into())),
            )
            .expect_err("said whole"),
            // Files left behind as the hook failed (`ops::partial::post_checkout_failed`).
            ctrlgit_core::ops::post_checkout_failed_message(
                "Switched to 'other'",
                Some(
                    "'dir/c.txt' could not be updated: another program may have it open. Close it, then use Discard on that file to bring the branch's version.",
                ),
                &["tests failed: 3".into()],
            ),
            // The changes kept in the stash, the hook's words after them or not.
            add(
                &checkout("Switched to 'other'"),
                "Your uncommitted changes could not be applied again and are kept in the stash 'x': conflict",
            ),
            add(
                silent,
                "Your uncommitted changes could not be applied again and are kept in the stash 'x': conflict",
            ),
            // None of the files a rebase set aside could be put back, alone or with a kept note.
            format!(
                "The rebase finished, but the untracked files{}denied): they are in x.",
                ctrlgit_core::ops::SET_ASIDE_NOT_ALL_BACK
            ),
            format!(
                "The rebase finished, but the untracked files{}denied): they are in x. 1 untracked file(s){}another file is in their place now): 'a'. Your copies are kept in x.",
                ctrlgit_core::ops::SET_ASIDE_NOT_ALL_BACK,
                ctrlgit_core::ops::SET_ASIDE_KEPT
            ),
        ] {
            assert!(!super::is_warning_status(&failure), "{failure}");
            assert!(super::is_failure_status(&failure), "{failure}");
        }
    }

    #[test]
    fn a_config_file_not_read_in_full_is_said_as_a_failure_with_its_backup() {
        let problem = |unreadable, lost: &[&str], not_utf8| ctrlgit_core::config::ConfigProblem {
            unreadable,
            lost: lost.iter().map(|s| s.to_string()).collect(),
            not_utf8,
            backup: Some(std::path::PathBuf::from("config.json.bak")),
            not_read: None,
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
                "Push stopped by Git LFS locks: art/hero.psd - Alice, a b.bin - Bob. Ask for them to be unlocked, or force-unlock them in Git LFS: Manage Locks…"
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

/// The button of the bar that says what the graph hides: it shows all of it again.
pub(crate) const SHOW_ALL_HIDDEN: &str = "Show All";

/// What *Prune Stale Branches* did, from `git remote prune`'s `* [pruned] <remote>/<branch>`
/// lines: it runs without asking, as git's own command does, and says how many branches it
/// took and which (interface review 0.33, B4).
pub(crate) fn prune_said(remote: &str, out: &str) -> String {
    let pruned: Vec<&str> = out
        .lines()
        .filter_map(|line| line.split_once("[pruned]").map(|(_, name)| name.trim()))
        .filter(|name| !name.is_empty())
        .collect();
    match pruned.len() {
        0 => format!(
            "Nothing to prune: every remote branch of '{remote}' listed here is still on it"
        ),
        1 => format!("Pruned 1 stale branch of '{remote}': {}", pruned[0]),
        n => format!(
            "Pruned {n} stale branches of '{remote}': {}",
            pruned.join(", ")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn remote_prune__says_how_many_branches_went_and_which() {
        let out = "Pruning origin\nURL: /tmp/x\n * [pruned] origin/a\n * [pruned] origin/b\n";
        assert_eq!(
            super::prune_said("origin", out),
            "Pruned 2 stale branches of 'origin': origin/a, origin/b"
        );
        assert_eq!(
            super::prune_said("origin", " * [pruned] origin/a\n"),
            "Pruned 1 stale branch of 'origin': origin/a"
        );
        assert!(super::prune_said("origin", "").starts_with("Nothing to prune"));
    }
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
        let mut app = CtrlGitApp::started(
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
        // A read the app started may still run git in the repository: on Windows its folder
        // can't be removed until that git is done, and an empty folder was left in the temporary
        // directory after every suite (review 2026-11-18, W17).
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while let Err(error) = fs::remove_dir_all(&repo_path) {
            assert!(
                std::time::Instant::now() < deadline,
                "remove the test repository: {error}"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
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
        let mut app = CtrlGitApp::started(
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
        app.prompt_modal = Some(PromptModal::ForcePushConfirm {
            branch: "feature".into(),
            reason: "Remote contains additional commits".into(),
            replace: None,
            dropped: None,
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
        // A background read can still hold a file of the repository for a moment after the
        // app is gone (on Windows the folder can't be removed meanwhile).
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while let Err(error) = fs::remove_dir_all(&repo_path) {
            assert!(
                std::time::Instant::now() < deadline,
                "remove UI render repository: {error}"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    /// The diff panel asks up to three times a frame whether the diff is binary, and each
    /// answer read the whole text: 10 ms of a frame on a 100 000-line diff. It is read once per
    /// text now, and the text is let go when the diff closes.
    /// An empty folder under the temporary directory, removed at the end of the test.
    struct EmptyFolder(PathBuf);

    impl Drop for EmptyFolder {
        fn drop(&mut self) {
            // The app's watcher may still hold the folder for a moment on Windows.
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// An app with no repository open whose first refresh is over. It starts on an empty
    /// folder, not on the current directory, which for a test is the developer's checkout of
    /// CtrlGit; and a test that ended while that first refresh ran left git running behind it
    /// (docs/reviews/CODE_REVIEW_2026-11.md, 8.7).
    fn app_with_no_repository(ctx: &egui::Context) -> (EmptyFolder, CtrlGitApp) {
        let folder = EmptyFolder(std::env::temp_dir().join(format!(
            "ctrlgit_no_repository_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock is after Unix epoch")
                .as_nanos()
        )));
        fs::create_dir_all(&folder.0).expect("create an empty folder");
        let mut app = CtrlGitApp::started(ctx, Some(folder.0.clone()), CtrlGitConfig::default());
        let mut frame = eframe::Frame::_new_kittest();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while app.is_refreshing {
            assert!(
                std::time::Instant::now() < deadline,
                "the first refresh of an empty folder never ended"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
            let mut output = ctx.run_ui(Default::default(), |ui| {
                eframe::App::logic(&mut app, ui.ctx(), &mut frame);
            });
            output.textures_delta.clear();
        }
        app.repo_root.clear();
        app.open_repo_tabs.clear();
        app.status_message = None;
        (folder, app)
    }

    #[test]
    fn the_graph_search_takes_the_hits_found_ahead_only_for_its_query_and_rows() {
        use ctrlgit_core::types::Row;
        let row = |hash: &str, subject: &str| {
            std::sync::Arc::new(Row {
                hash: hash.into(),
                parents: Vec::new(),
                author: "".into(),
                email: "".into(),
                date: 0,
                subject: subject.into(),
                description: String::new(),
                walked_at: Default::default(),
            })
        };
        let ctx = egui::Context::default();
        let (_folder, mut app) = app_with_no_repository(&ctx);
        app.repo_state = Some(RepoState {
            rows: vec![row("c", "fix one"), row("b", "other"), row("a", "fix two")].into(),
            ..RepoState::default()
        });
        app.graph_search_open = true;
        app.search_query = " Fix ".into();
        let epoch = app.graph_rows_epoch;
        let found = |app: &CtrlGitApp| app.graph_search_hits.clone();

        // Found for another query, or for rows before these: searched here.
        for ahead in [
            ("other".to_string(), epoch, vec!["b".to_string()]),
            (
                "Fix".to_string(),
                epoch.wrapping_sub(1),
                vec!["b".to_string()],
            ),
        ] {
            app.graph_search_key = None;
            app.graph_search_ahead = Some(ahead);
            app.update_graph_search();
            assert_eq!(found(&app), ["c", "a"]);
            assert!(app.graph_search_ahead.is_none(), "dropped once seen");
        }

        // Found for this query among these rows: taken as is (the thread found what a search
        // here finds; a list no search gives shows it was taken), the rows not searched here.
        app.graph_search_key = None;
        let searched = app.graph_search_rows_searched;
        app.graph_search_ahead = Some(("Fix".into(), epoch, vec!["a".into()]));
        app.update_graph_search();
        assert_eq!(found(&app), ["a"]);
        assert_eq!(app.graph_search_rows_searched, searched);
        assert_eq!(
            app.graph_state.search_matches,
            Some(["a".to_string()].into_iter().collect())
        );

        // Closed: nothing kept.
        app.graph_search_ahead = Some(("Fix".into(), epoch, vec!["a".into()]));
        app.graph_search_open = false;
        app.update_graph_search();
        assert!(app.graph_search_ahead.is_none() && app.graph_search_hits.is_empty());
    }

    #[test]
    fn a_diff_is_checked_for_binary_content_once_per_text() {
        let ctx = egui::Context::default();
        let (_folder, mut app) = app_with_no_repository(&ctx);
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
        app.hex_diff_override = Some(("big.txt".to_string(), true));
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
        let (_folder, mut app) = app_with_no_repository(&ctx);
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
                Default::default(),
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
                Default::default(),
            ))
            .expect("send current refresh result");
        app.git_action_tx
            .send((
                app.repo_root.clone(),
                "Push".into(),
                Err("non-fast-forward update rejected".into()),
                Some(Vec::new()),
            ))
            .expect("send rejected push result");
        app.folder_pick_asker = Some(PickAsker::CloneWindow);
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
        let mut app = CtrlGitApp::started(&egui::Context::default(), Some(repo.clone()), config);

        assert_eq!(app.default_clone_dir(), Some(area.clone()));
        app.set_status("API status");
        assert_eq!(
            app.status_message
                .as_ref()
                .map(|(message, _)| message.as_str()),
            Some("API status")
        );
        app.open_editor_file("file.txt".into());
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while app.editor_reading.is_some() && std::time::Instant::now() < deadline {
            app.apply_read_answers();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.editor_file_content.as_deref(), Some("main contents\n"));

        app.open_repository(repo.to_string_lossy().into_owned());
        assert_eq!(app.repo_root, repo.to_string_lossy());
        assert_eq!(app.config.recent_repos.first(), Some(&app.repo_root));
        assert!(app.editor_file_path.is_none());
        app.checkout_branch("topic");
        // The window has not read the branches yet: whether "topic" is a remote branch to
        // fast-forward is read on a thread first (the release review of 0.30.1, minor 4), whose
        // answer queues the checkout.
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while app.local_jobs_pending == 0 && std::time::Instant::now() < deadline {
            app.apply_read_answers();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            app.local_jobs_pending, 1,
            "checkout runs on the local Git worker"
        );
        let (_, result, follow_up, _) = app
            .local_result_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("checkout result");
        assert_eq!(result.as_deref(), Ok("Checked out 'topic'"));
        assert!(
            matches!(follow_up, Some(JobFollowUp::Checkout(ref what)) if what.target == "topic")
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
        let (id, _, path, refreshed_diff, ..) = app
            .diff_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("background diff for the selected file");
        assert_eq!(id, app.diff_request_id);
        assert_eq!(path, "file.txt");
        let refreshed_diff = refreshed_diff.expect("selected working-tree diff").text;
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
        assert_eq!(q.problem(), None);
        let day = |year| {
            chrono::NaiveDate::from_ymd_opt(year, 5, 10)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap()
                .and_utc()
                .timestamp()
        };
        let commit = ctrlgit_core::commit_search::SearchedCommit {
            hash: "abc1234",
            subject: "feat(auth): my_feature implemented",
            author: "Alice Walker",
            email: "alice@example.com",
            date: day(2026),
            ..Default::default()
        };
        assert!(q.matches(&commit));
        let mut other = commit;
        (other.author, other.email) = ("Bob Smith", "bob@example.com");
        assert!(!q.matches(&other));
        other = commit;
        other.date = day(2025);
        assert!(!q.matches(&other));
        other = commit;
        other.subject = "fix: my_feature implemented";
        assert!(!q.matches(&other));

        let q_slash = CommitSearchQuery::parse("/(fix|feat):/");
        for (subject, found) in [
            ("fix: broken parser", true),
            ("feat: new parser", true),
            ("docs: update readme", false),
        ] {
            other.subject = subject;
            assert_eq!(q_slash.matches(&other), found, "{subject}");
        }
    }
}

mod action_check;
mod actions;
mod bisect;
mod branch_tools;
mod ci_status;
mod click_reads;
mod coauthors;
mod commands_ahead;
mod commit_links;
mod compare_view;
mod config_file;
mod conflict_opening;
mod conflict_preview;
mod conflicts;
use conflicts::KeptVersion;
mod create_pull_request;
mod dialog_runs;
mod diffs;
mod external_tools;
pub(crate) mod file_reads;
mod found;
mod git_autostash;
mod git_check;
mod git_view;
mod graph_jump;
mod graph_search;
mod graph_tab;
mod half_done;
mod hidden_autostash;
mod hooks;
mod large_repo;
mod latest;
mod message_history;
mod messages;
mod nested_repos;
mod open_dialog;
mod panel_widths;
mod prompt_modal;
mod push_refusal;
mod question_read;
mod ref_picker;
pub mod reflog_view;
mod refresh;
mod repo_tab_bar;
mod repo_tabs;
mod repo_view;
mod repo_windows;
mod repo_work;
mod restore_file;
mod submodule_push;
mod submodules;
#[cfg(test)]
pub(crate) use repo_tabs::{FIRST_SCREEN_SHOWN, NEW_TAB_SHOWN};
pub(crate) use repo_tabs::{ONLY_TAB, why_no_new_tab};
pub(crate) use repo_work::run_caught;
mod code_search;
mod line_history;
mod markdown_view;
mod perf_report;
mod range_diff;
mod shortcuts;
mod status_bar;
mod tabs;
mod top_bar;
mod unread;
pub(crate) use graph_jump::{FROM_HERE_HOVER, SHOW_GRAPH_FROM_HERE_ITEM, SHOW_IN_GRAPH_ITEM};
pub(crate) use unread::{
    MOVES, cannot_read, of_command as unread_parts_of_command, off_for as off_for_unread,
};
mod update_check;
mod working_changes;
mod worktree_dialogs;
pub use prompt_modal::*;
use ref_picker::render_ref_picker;
pub use reflog_view::ReflogState;
pub use submodule_push::{PushRequest, SubmodulesFirst};
use tabs::{
    editor_tab_label, render_compare_tab, render_primary_tab, render_primary_tab_hover,
    tab_item_width,
};
pub(crate) use tabs::{render_tab_item, top_bar_zone};
#[cfg(test)]
mod e2e_tests;
