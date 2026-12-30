//! The command palette (Ctrl+Shift+P), Quick Open (Ctrl+P) and the second step some commands
//! take (a branch to switch to, a repository to open).
//!
//! Every command says when it applies ([`PaletteCommand::unavailable`], from a
//! [`PaletteContext`] the app fills from what it already holds: no git and no disk here). With
//! nothing typed the list shows what can run now, the commands used last first, then, dimmed at
//! the end, the commands that can't run now with the reason; a search lists them the same way,
//! so a command looked for is never just missing (interface review of 0.33, C5). The rules a new command follows are in the
//! `feature-completeness` skill; `tests` below hold them.

use crate::icons::{Codicon, paint_codicon};
use crate::inspector::operation_panel::RebaseAs;
use crate::keys::Shortcut;
use crate::theme::{
    font_body, font_small, paint_row_bg, success, text_dim, text_muted, text_primary, ui_px,
};
use ctrlgit_core::types::RepoPart;
use egui::{Color32, Key, Rect, RichText, Sense, pos2, vec2};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteMode {
    Files,
    Commands,
    /// The second step of a command: one of [`CommandPaletteModal::pick_items`].
    Pick,
}

/// What a command's second step picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickKind {
    SwitchBranch,
    MergeIntoCurrent,
    RebaseCurrentOnto,
    InteractiveRebaseCurrentOnto,
    DeleteBranch,
    /// The stash *Drop Stash…* drops (asking first, as its menu does).
    DropStash,
    /// The tag *Delete Tag…* deletes (asking first, as its menu does).
    DeleteTag,
    /// The remote whose URLs *Edit Remote URL…* changes.
    EditRemoteUrl,
    OpenRecent,
    /// A recent repository opened in the current tab, in place of the one shown.
    OpenRecentHere,
    /// A recent repository added as a tab behind the current one.
    OpenRecentInBackground,
    /// The category of the Repositories view the open repository moves to.
    MoveToCategory,
    /// The branch or tag a file is taken from (*Take File from Branch…*).
    TakeFileFrom,
    /// The remote branch a local branch tracks (*Set Upstream…*).
    SetUpstream,
    /// The local branch brought up to its upstream (*Fast-forward Branch to Its Upstream…*).
    FastForwardToUpstream,
    /// The branch whose merge and rebase conflicts are previewed.
    PreviewConflicts,
    /// A message written before in the commit box (*Use a Previous Commit Message…*).
    PreviousCommitMessage,
    /// An author of the repository added as a co-author (*Add Co-Author…*).
    CoAuthor,
    /// The submodule *Edit Submodule…* opens.
    EditSubmodule,
    /// The submodule whose changes are discarded.
    DiscardSubmodule,
    /// The submodule whose URL is synchronized with `.gitmodules`.
    SyncSubmoduleUrl,
    /// The submodule deleted.
    DeleteSubmodule,
    /// The submodule opened (initialized first when it is not checked out).
    OpenSubmodule,
    /// The submodule deinitialized.
    DeinitSubmodule,
    /// The nested repository (an untracked folder that is a repository of its own) opened.
    OpenNestedRepository,
    /// The nested repository added as a submodule.
    AddNestedAsSubmodule,
    /// The linked worktree removed.
    RemoveWorktree,
    /// The open repository tab shown (*Switch to Repository Tab…*).
    SwitchRepoTab,
}

/// A row of the second step: what it shows and what it gives back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickItem {
    pub label: String,
    /// Shown dimmed after the label (a remote branch's remote, a repository's folder).
    pub detail: String,
    pub value: String,
}

/// What the palette knows of the window when it lists the commands, read by the app from what
/// it already holds (the repository's state, the open tabs): never git or the disk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaletteContext {
    pub has_repo: bool,
    pub has_commits: bool,
    /// HEAD is on a branch (not detached, not unborn).
    pub on_branch: bool,
    pub has_remotes: bool,
    /// A remote of GitHub, GitLab, Bitbucket or Azure DevOps, where a pull request can open.
    pub forge_remote: bool,
    pub local_branches: usize,
    /// A local branch is behind its upstream with no commit of its own
    /// (`branch_menu::behind_their_upstream`).
    pub behind_upstream: bool,
    pub has_staged: bool,
    pub has_unstaged: bool,
    pub has_stashes: bool,
    pub has_tags: bool,
    pub has_submodules: bool,
    /// A submodule has uncommitted changes or is not at its recorded commit.
    pub changed_submodules: bool,
    /// A submodule is checked out, which *Deinitialize Submodule…* can empty.
    pub checked_out_submodules: bool,
    /// An untracked folder of the changes is a Git repository of its own.
    pub nested_repositories: bool,
    /// Git uses another URL than `.gitmodules` gives for a submodule.
    pub drifting_submodules: bool,
    /// A linked worktree other than the one open, which can be removed.
    pub removable_worktrees: bool,
    /// The parts of the repository that could not be read, whole (`RepoState::unread`): what goes by
    /// them is off (`app/unread.rs`).
    pub unread: Vec<RepoPart>,
    /// The operation in progress (`merge`, `rebase`, `cherry-pick`, `revert`, `am`).
    pub operation: Option<String>,
    /// The commit the rebase stopped at is already in the branch (`OperationDetail::step_applied`).
    pub step_applied: bool,
    /// No stash runs while the operation is stopped (`branch_menu::stash_off`).
    pub stash_off: bool,
    /// The rebase has nothing to continue nor to skip: *Abort* ends it.
    pub rebase_half_made: bool,
    /// What the rebase in progress is to the user: the commands say "Drop" or "Cherry-pick" for
    /// a drop or a cherry-pick of the graph.
    pub rebase_as: RebaseAs,
    pub has_conflicts: bool,
    /// *Restart Conflicts* has something to put back, as the operation banner's button says
    /// (`CtrlGitApp::conflicts_restartable`).
    pub conflicts_restartable: bool,
    /// The merge tool shows *Use current version* and *Use incoming version* for the file open
    /// in it (`ConflictEditorState::offers_sides`), and *Keep base version*
    /// (`offers_base`).
    pub open_conflict_sides: bool,
    pub open_conflict_base: bool,
    /// The merge tool on screen shows an Output (`ConflictEditorState::has_output`), and
    /// whether *Reset Output* has something to put back in it (`can_reset_output`).
    pub merge_output: Option<bool>,
    /// The label of the merge tool's Save, of a conflict's version being kept, or of conflicts
    /// being restarted, in this repository (`CtrlGitApp::conflict_job_running`): the next one waits for it.
    pub conflict_job: Option<String>,
    /// A stash CtrlGit applied that git left in conflict can be taken back
    /// (`CtrlGitApp::undoable_stash_apply`).
    pub stash_apply_undoable: bool,
    /// The repository has hooks git runs (`RepoState::hooks`).
    pub has_hooks: bool,
    /// The label of what the note of a hook that stopped an action offers to run again without
    /// it ("Retry without any hooks"), when it offers that (`CtrlGitApp::hook_retry_offered`).
    pub hook_retry: Option<&'static str>,
    /// A Git command of the repository is running: the retry waits for it.
    pub git_busy: bool,
    pub bisecting: bool,
    /// An operation begun during the bisect is stopped (`branch_menu::bisect_off`).
    pub bisect_off: bool,
    pub redo_available: bool,
    pub repo_tabs: usize,
    pub has_recent_repos: bool,
    /// `config.json` is there but could not be read: the settings are not saved until it is.
    pub settings_unread: bool,
    /// A recent repository has no tab yet.
    pub recent_not_in_tabs: bool,
    /// The Repositories view is shown in the sidebar.
    pub repositories_view: bool,
    /// The Repositories view has a category other than the open repository's.
    pub other_categories: bool,
    pub path_filter: bool,
    pub anything_hidden: bool,
    /// A diff is shown, whose Hex view can be toggled.
    pub diff_shown: bool,
    /// It is an image's, which has a view of its own and no Hex one.
    pub image_shown: bool,
    pub editor_available: bool,
    pub signoff: bool,
    pub sign_commits: bool,
    pub word_wrap: bool,
    /// A Markdown file is on screen, in the file view or as a diff.
    pub markdown_file: bool,
    /// The file view shows its Markdown preview.
    pub markdown_preview: bool,
    /// The preview draws Mermaid blocks as diagrams.
    pub mermaid_diagrams: bool,
    /// A file is on screen (a diff, the file view, its history).
    pub file_shown: bool,
    /// A view with a search is on screen (a diff, the file view, an editor, the merge tool):
    /// what *Edit: Find* opens, as Ctrl+F does.
    pub find_in_view: bool,
    /// A version of a file on screen can be restored or saved: a file of the commit shown,
    /// or the commit selected in a file's history.
    pub version_shown: bool,
    /// A branch other than the one checked out, or a tag, to take a file from.
    pub other_refs: bool,
    /// The CI status is shown (`ctrlgit.forge.ciStatus`).
    pub ci_status: bool,
    /// Pull requests are on (`ctrlgit.forge.pullRequests`), and read by themselves
    /// (`ctrlgit.forge.pullRequestsAutoLoad`).
    pub pull_requests: bool,
    pub pull_requests_auto: bool,
    /// AI is on (`ctrlgit.ai.enabled`), asks before sending, and why its commit messages can't
    /// be asked for.
    pub ai_enabled: bool,
    pub ai_ask: bool,
    /// `ctrlgit.ui.materialFileIcons`.
    pub material_file_icons: bool,
    pub ai_commit_off: Option<&'static str>,
    /// A diff of a file whose two sides the diff tool can compare is on screen.
    pub diff_tool_file: bool,
    /// A commit (or range) is shown in the inspector, to open whole in the diff tool.
    pub commit_shown: bool,
    /// No diff tool was found, or the one set compares no folders.
    pub diff_tool_missing: bool,
    pub diff_tool_no_folders: bool,
    /// Compare shows two revisions.
    pub compare_shown: bool,
    /// A file of the working tree is on screen (its view, or its diff).
    pub working_file_shown: bool,
    /// No external merge tool was found.
    pub merge_tool_missing: bool,
    /// What the repository's health read said (`app/large_repo.rs`): its sparse checkout is
    /// on, it is a shallow clone, background maintenance runs on it, and why maintenance can't
    /// run (not read yet, or git too old).
    pub sparse_checkout: bool,
    pub shallow: bool,
    pub maintenance_on: bool,
    pub maintenance_unavailable: Option<&'static str>,
    /// A remote branch was fetched (`origin/HEAD` aside), which a local branch can track.
    pub has_remote_branches: bool,
    /// The branch checked out tracks an upstream.
    pub has_upstream: bool,
    /// The current branch's upstream is gone from its remote (`[gone]`).
    pub upstream_gone: bool,
    /// Why *New Tab* opens nothing: the first screen is shown already.
    pub no_new_tab: Option<&'static str>,
    /// A file is open in CtrlGit's own view: *Close* (`Ctrl+W`) closes it before the tab.
    pub file_open: bool,
    /// Why the conflict preview can't run with this git (older than 2.38).
    pub conflict_preview_unavailable: Option<&'static str>,
    /// Messages were written in this repository's commit box before.
    pub has_message_history: bool,
    /// The graph follows only first parents (`ctrlgit.graph.firstParent`).
    pub first_parent: bool,
    /// The graph is shown from a commit down (`app/graph_jump.rs`).
    pub from_a_commit: bool,
    /// Whether this repository uses Git LFS is still being read, on a thread.
    pub lfs_unread: bool,
    /// `git-lfs` was found (once, at the first ask: `ops::is_lfs_installed`).
    pub lfs_installed: bool,
    /// The repository has a pattern of `.gitattributes` with `filter=lfs` (read at most every
    /// two seconds, no process).
    pub uses_lfs: bool,
    /// Why the lines shown can't have their history read (none selected, not committed), or
    /// `None` when they can.
    pub line_history: Option<&'static str>,
    /// Why the file on screen has no blame to toggle.
    pub blame_unavailable: Option<&'static str>,
    /// A blame is on screen.
    pub blame_shown: bool,
    /// Commits selected in the graph (the working-tree row aside), what *Drop Selected
    /// Commits* drops; the working-tree row is among them; one of them is known not to be on
    /// the branch checked out (from the graph's rows, never git).
    pub selected_commits: usize,
    pub worktree_selected: bool,
    pub selection_off_branch: bool,
    /// Why the Performance Report can't start now (`CtrlGitApp::perf_report_blocked`).
    pub perf_report_blocked: Option<&'static str>,
}

/// Why nothing that would end the operation in progress, or start another, runs (decision D32).
const OPERATION_FIRST: &str = "Finish or abort the operation in progress first";

/// Why something that acts on a repository can't run with none open: the palette's reason, and
/// the menus' and buttons' when they are off for it.
pub const NO_REPO: &str = "Open a repository first";

/// The title of *Export … as Archive* while one commit is selected in the graph.
pub const EXPORT_SELECTED_COMMIT_ARCHIVE: &str =
    "Git: Export Selected Commit as Archive (.zip / .tar.gz)…";
/// The title of *Tabs: Close Tab* while a file is open: it closes the file first, as Ctrl+W.
pub const CLOSE_FILE_TITLE: &str = "Tabs: Close File";
/// Why a Pull can't run on the branch checked out.
pub const NO_UPSTREAM: &str = "The current branch has no upstream: Pull From… or Set Upstream…";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaletteCommand {
    Fetch,
    Pull,
    PullMerge,
    PullRebase,
    PullFastForwardOnly,
    PullFrom,
    Push,
    PushTo,
    ForcePush,
    SwitchBranch,
    CreateBranch,
    RenameCurrentBranch,
    DeleteBranch,
    DeleteTag,
    MergeIntoCurrent,
    RebaseCurrentOnto,
    InteractiveRebaseCurrentOnto,
    SetUpstream,
    UnsetUpstream,
    FastForwardToUpstream,
    CleanUpBranches,
    PreviewConflicts,
    DropSelectedCommits,
    OpenCommitOnService,
    CopyCommitLink,
    CreateTag,
    Commit,
    CommitAndPush,
    AmendLastCommit,
    UsePreviousCommitMessage,
    AddCoAuthor,
    StageAll,
    UnstageAll,
    DiscardAll,
    StashSave,
    StashStaged,
    StashPop,
    StashApplyLatest,
    ExportLatestStashPatch,
    DropStash,
    ClearStashes,
    ContinueOperation,
    ContinueWithoutHooks,
    /// The note of a hook that stopped an action: its *Retry without …* button.
    RetryWithoutHooks,
    SkipCommit,
    AbortOperation,
    UndoStashApply,
    OpenHooksFolder,
    BisectStart,
    BisectGood,
    BisectBad,
    BisectSkip,
    BisectStop,
    BisectShow,
    Refresh,
    FindInGraph,
    SearchHistory,
    ShowGraph,
    ShowWorkingChanges,
    ToggleSidebar,
    ToggleInspector,
    ToggleConsole,
    ToggleTerminal,
    ToggleWordWrap,
    ToggleBlame,
    ToggleMarkdownPreview,
    ZoomIn,
    ZoomOut,
    ActualSize,
    PlayStartupAnimation,
    Undo,
    FindInFile,
    Redo,
    OpenRepo,
    OpenRecent,
    OpenRecentHere,
    OpenRecentInBackground,
    ToggleRepositoriesView,
    MoveRepoToCategory,
    CloneRepo,
    InitRepo,
    RevealInFileManager,
    OpenInTerminal,
    OpenInEditor,
    OpenSettings,
    OpenIdentitySettings,
    OpenAccountsSettings,
    OpenSshSettings,
    OpenConfirmationsSettings,
    OpenSubmodulesSettings,
    OpenThemeSettings,
    OpenAiSettings,
    OpenShortcuts,
    ClearPathFilter,
    AddRemote,
    EditRemoteUrl,
    PruneRemotes,
    ToggleCommitSignoff,
    ToggleCommitGpgSign,
    ToggleHexDiff,
    ManageLocallyIgnored,
    ClearAssumeUnchanged,
    ClearSkipWorktree,
    RefreshGitView,
    AddSubmodule,
    SyncAllSubmodules,
    UpdateAllSubmodules,
    EditSubmodule,
    OpenSubmodule,
    DiscardSubmoduleChanges,
    SyncSubmoduleUrl,
    DeinitSubmodule,
    DeleteSubmodule,
    OpenNestedRepository,
    AddNestedAsSubmodule,
    AddWorktree,
    RemoveWorktree,
    PruneWorktrees,
    OpenReflog,
    ApplyPatch,
    ExportWorkingPatch,
    ExportArchive,
    CreatePullRequest,
    CheckoutPullRequest,
    RefreshPullRequests,
    RefreshCiStatus,
    ToggleCiStatus,
    TogglePullRequests,
    TogglePullRequestsAutoLoad,
    ToggleAi,
    ToggleAiAskBeforeSending,
    OpenExternalToolsSettings,
    OpenDiffSettings,
    OpenGeneralSettings,
    OpenGraphSettings,
    OpenEditorSettings,
    ToggleMermaidDiagrams,
    ToggleMaterialFileIcons,
    OpenFileInDiffTool,
    OpenCommitInDiffTool,
    /// Compare's two revisions, every file, as two folders in the diff tool.
    OpenComparisonInDiffTool,
    /// The working-tree file on screen, in CtrlGit's editor.
    EditFileShown,
    /// The working-tree file on screen, in the external editor of Settings.
    OpenFileShownInEditor,
    OpenConflictInMergeTool,
    /// Every conflict of the operation (or of a stash applied) put back as git left it, after
    /// the question of the conflicts panel's *Restart Conflicts*.
    RestartConflicts,
    /// The merge tool's *Reset Output* for the file open in it, after its question.
    ResetMergeToolOutput,
    /// The merge tool's *Use current version* for the file open in it.
    UseCurrentVersionOfConflict,
    /// The merge tool's *Use incoming version* for the file open in it.
    UseIncomingVersionOfConflict,
    /// The merge tool's *Keep base version* for the file open in it.
    KeepBaseVersionOfConflict,
    UnmuteAllBranches,
    ViewLfsLocks,
    LfsPrune,
    LfsPull,
    LfsFetchAll,
    LfsOpenSettings,
    RerereRun,
    RerereToggle,
    AiGenerateCommitMessage,
    NewTab,
    CloseRepoTab,
    NextRepoTab,
    PrevRepoTab,
    SwitchRepoTab,
    OpenCompare,
    TakeFileFromBranch,
    RestoreShownVersion,
    SaveShownVersionAs,
    FindLostCommits,
    ChooseSparseFolders,
    DisableSparseCheckout,
    FetchFullHistory,
    WriteCommitGraph,
    StartMaintenance,
    OpenLargeRepoSettings,
    ToggleFirstParent,
    ShowGraphFromCommit,
    ShowWholeGraph,
    SearchCode,
    ShowLineHistory,
    RangeDiffPrevious,
    RangeDiffUpstream,
    CheckForUpdates,
    /// Measures CtrlGit on the repository open and copies the numbers (`app/perf_report.rs`).
    PerformanceReport,
    /// Reads `config.json` again after it could not be read (`settings.read`, decision Q5).
    RetryReadingSettings,
    /// **Import…** of the Settings footer: the file, then its question (`settings.import`).
    ImportSettings,
}

/// Why nothing of the pull requests runs.
const PULL_REQUESTS_OFF: &str =
    "Pull requests are off: turn them on in Settings → Cloud & Forge Integrations";

/// What a hook's note offers, the title the palette gives it then, and the reason *Continue
/// Without Hooks* gives with nothing in progress, naming that title (interface review 0.33, C8:
/// it named "Git: Retry Without Hooks", which the palette called "Git: Push Without Hooks").
macro_rules! retry {
    ($offer:literal, $title:literal) => {
        (
            $offer,
            $title,
            concat!(
                "Nothing in progress to continue: ",
                $title,
                " runs again what the hook stopped"
            ),
        )
    };
}
const RETRY_TITLES: &[(&str, &str, &str)] = &[
    retry!("Force push without hooks", "Git: Force Push Without Hooks"),
    retry!("Push without hooks", "Git: Push Without Hooks"),
    retry!("Push tag without hooks", "Git: Push Tag Without Hooks"),
    retry!("Push tags without hooks", "Git: Push Tags Without Hooks"),
    retry!("Retry without pre-rebase", "Git: Retry Without pre-rebase"),
    retry!("Retry without any hooks", "Git: Retry Without Any Hooks"),
];

/// The reason of *Continue Without Hooks* after a hook stopped `hook_retry`.
fn retry_reason(hook_retry: Option<&str>) -> &'static str {
    RETRY_TITLES
        .iter()
        .find(|(offer, _, _)| hook_retry == Some(*offer))
        .map_or(
            "Nothing in progress to continue: Git: Retry Without Hooks runs again what the hook stopped",
            |(_, _, reason)| *reason,
        )
}

/// The categories a title starts with, as command palettes write them: "Git: Push".
pub const TITLE_PREFIXES: &[&str] = &[
    "Git: ",
    "Git LFS: ",
    "Bisect: ",
    "File: ",
    "Edit: ",
    "View: ",
    "Tabs: ",
    "Repository: ",
    "Preferences: ",
    "AI: ",
    "Help: ",
];

impl PaletteCommand {
    /// Every command, in the order the list shows them with nothing typed.
    pub const ALL: &'static [PaletteCommand] = &[
        PaletteCommand::Fetch,
        PaletteCommand::Pull,
        PaletteCommand::Push,
        PaletteCommand::Commit,
        PaletteCommand::CommitAndPush,
        PaletteCommand::AmendLastCommit,
        PaletteCommand::UsePreviousCommitMessage,
        PaletteCommand::AddCoAuthor,
        PaletteCommand::StageAll,
        PaletteCommand::UnstageAll,
        PaletteCommand::DiscardAll,
        PaletteCommand::SwitchBranch,
        PaletteCommand::CreateBranch,
        PaletteCommand::RenameCurrentBranch,
        PaletteCommand::DeleteBranch,
        PaletteCommand::DeleteTag,
        PaletteCommand::MergeIntoCurrent,
        PaletteCommand::RebaseCurrentOnto,
        PaletteCommand::InteractiveRebaseCurrentOnto,
        PaletteCommand::SetUpstream,
        PaletteCommand::UnsetUpstream,
        PaletteCommand::FastForwardToUpstream,
        PaletteCommand::CleanUpBranches,
        PaletteCommand::PreviewConflicts,
        PaletteCommand::DropSelectedCommits,
        PaletteCommand::OpenCommitOnService,
        PaletteCommand::CopyCommitLink,
        PaletteCommand::ContinueOperation,
        PaletteCommand::ContinueWithoutHooks,
        PaletteCommand::RetryWithoutHooks,
        PaletteCommand::SkipCommit,
        PaletteCommand::AbortOperation,
        PaletteCommand::UndoStashApply,
        PaletteCommand::OpenHooksFolder,
        PaletteCommand::PullMerge,
        PaletteCommand::PullRebase,
        PaletteCommand::PullFastForwardOnly,
        PaletteCommand::PullFrom,
        PaletteCommand::PushTo,
        PaletteCommand::ForcePush,
        PaletteCommand::CreateTag,
        PaletteCommand::StashSave,
        PaletteCommand::StashStaged,
        PaletteCommand::StashPop,
        PaletteCommand::StashApplyLatest,
        PaletteCommand::ExportLatestStashPatch,
        PaletteCommand::DropStash,
        PaletteCommand::ClearStashes,
        PaletteCommand::CreatePullRequest,
        PaletteCommand::CheckoutPullRequest,
        PaletteCommand::RefreshPullRequests,
        PaletteCommand::RefreshCiStatus,
        PaletteCommand::ToggleCiStatus,
        PaletteCommand::OpenFileInDiffTool,
        PaletteCommand::OpenCommitInDiffTool,
        PaletteCommand::OpenComparisonInDiffTool,
        PaletteCommand::OpenConflictInMergeTool,
        PaletteCommand::RestartConflicts,
        PaletteCommand::ResetMergeToolOutput,
        PaletteCommand::UseCurrentVersionOfConflict,
        PaletteCommand::UseIncomingVersionOfConflict,
        PaletteCommand::KeepBaseVersionOfConflict,
        PaletteCommand::EditFileShown,
        PaletteCommand::OpenFileShownInEditor,
        PaletteCommand::Undo,
        PaletteCommand::Redo,
        PaletteCommand::FindInFile,
        PaletteCommand::Refresh,
        PaletteCommand::FindInGraph,
        PaletteCommand::SearchHistory,
        PaletteCommand::ShowGraph,
        PaletteCommand::ShowWorkingChanges,
        PaletteCommand::OpenCompare,
        PaletteCommand::OpenReflog,
        PaletteCommand::FindLostCommits,
        PaletteCommand::ToggleSidebar,
        PaletteCommand::ToggleInspector,
        PaletteCommand::ToggleConsole,
        PaletteCommand::ToggleTerminal,
        PaletteCommand::ToggleWordWrap,
        PaletteCommand::ToggleBlame,
        PaletteCommand::ToggleMarkdownPreview,
        PaletteCommand::ToggleMermaidDiagrams,
        PaletteCommand::ToggleHexDiff,
        PaletteCommand::ZoomIn,
        PaletteCommand::ZoomOut,
        PaletteCommand::ActualSize,
        PaletteCommand::OpenRepo,
        PaletteCommand::OpenRecent,
        PaletteCommand::OpenRecentHere,
        PaletteCommand::CloneRepo,
        PaletteCommand::InitRepo,
        PaletteCommand::CheckForUpdates,
        PaletteCommand::PerformanceReport,
        PaletteCommand::RevealInFileManager,
        PaletteCommand::OpenInTerminal,
        PaletteCommand::OpenInEditor,
        PaletteCommand::MoveRepoToCategory,
        PaletteCommand::ToggleRepositoriesView,
        PaletteCommand::OpenRecentInBackground,
        PaletteCommand::NewTab,
        PaletteCommand::CloseRepoTab,
        PaletteCommand::NextRepoTab,
        PaletteCommand::PrevRepoTab,
        PaletteCommand::SwitchRepoTab,
        PaletteCommand::OpenSettings,
        PaletteCommand::RetryReadingSettings,
        PaletteCommand::ImportSettings,
        PaletteCommand::OpenIdentitySettings,
        PaletteCommand::OpenAccountsSettings,
        PaletteCommand::OpenSshSettings,
        PaletteCommand::OpenConfirmationsSettings,
        PaletteCommand::OpenSubmodulesSettings,
        PaletteCommand::OpenThemeSettings,
        PaletteCommand::OpenAiSettings,
        PaletteCommand::ToggleAi,
        PaletteCommand::ToggleAiAskBeforeSending,
        PaletteCommand::ToggleMaterialFileIcons,
        PaletteCommand::PlayStartupAnimation,
        PaletteCommand::OpenExternalToolsSettings,
        PaletteCommand::OpenDiffSettings,
        PaletteCommand::OpenGeneralSettings,
        PaletteCommand::OpenGraphSettings,
        PaletteCommand::OpenEditorSettings,
        PaletteCommand::TogglePullRequests,
        PaletteCommand::TogglePullRequestsAutoLoad,
        PaletteCommand::OpenShortcuts,
        PaletteCommand::ToggleCommitSignoff,
        PaletteCommand::ToggleCommitGpgSign,
        PaletteCommand::AiGenerateCommitMessage,
        PaletteCommand::BisectStart,
        PaletteCommand::BisectGood,
        PaletteCommand::BisectBad,
        PaletteCommand::BisectSkip,
        PaletteCommand::BisectStop,
        PaletteCommand::BisectShow,
        PaletteCommand::ClearPathFilter,
        PaletteCommand::UnmuteAllBranches,
        PaletteCommand::ToggleFirstParent,
        PaletteCommand::ShowGraphFromCommit,
        PaletteCommand::ShowWholeGraph,
        PaletteCommand::SearchCode,
        PaletteCommand::ShowLineHistory,
        PaletteCommand::RangeDiffPrevious,
        PaletteCommand::RangeDiffUpstream,
        PaletteCommand::AddRemote,
        PaletteCommand::EditRemoteUrl,
        PaletteCommand::PruneRemotes,
        PaletteCommand::AddWorktree,
        PaletteCommand::RemoveWorktree,
        PaletteCommand::PruneWorktrees,
        PaletteCommand::AddSubmodule,
        PaletteCommand::EditSubmodule,
        PaletteCommand::OpenSubmodule,
        PaletteCommand::DiscardSubmoduleChanges,
        PaletteCommand::SyncSubmoduleUrl,
        PaletteCommand::DeinitSubmodule,
        PaletteCommand::DeleteSubmodule,
        PaletteCommand::OpenNestedRepository,
        PaletteCommand::AddNestedAsSubmodule,
        PaletteCommand::SyncAllSubmodules,
        PaletteCommand::UpdateAllSubmodules,
        PaletteCommand::ManageLocallyIgnored,
        PaletteCommand::ClearAssumeUnchanged,
        PaletteCommand::ClearSkipWorktree,
        PaletteCommand::RefreshGitView,
        PaletteCommand::TakeFileFromBranch,
        PaletteCommand::RestoreShownVersion,
        PaletteCommand::SaveShownVersionAs,
        PaletteCommand::ApplyPatch,
        PaletteCommand::ExportWorkingPatch,
        PaletteCommand::ExportArchive,
        PaletteCommand::ChooseSparseFolders,
        PaletteCommand::DisableSparseCheckout,
        PaletteCommand::FetchFullHistory,
        PaletteCommand::WriteCommitGraph,
        PaletteCommand::StartMaintenance,
        PaletteCommand::OpenLargeRepoSettings,
        PaletteCommand::RerereRun,
        PaletteCommand::RerereToggle,
        PaletteCommand::ViewLfsLocks,
        PaletteCommand::LfsPull,
        PaletteCommand::LfsFetchAll,
        PaletteCommand::LfsPrune,
        PaletteCommand::LfsOpenSettings,
    ];

    /// [`Self::title`], naming the operation in progress for the commands that finish, skip or
    /// abort it ("Git: Continue Drop", "Git: Abort Rebase…"): what is listed is what runs.
    pub fn title_in(&self, context: &PaletteContext) -> std::borrow::Cow<'static, str> {
        // Close does what Ctrl+W does: with a file open, it closes the file first.
        if *self == PaletteCommand::CloseRepoTab && context.file_open {
            return CLOSE_FILE_TITLE.into();
        }
        // One commit selected in the graph: the archive is of it, and the title says so.
        if *self == PaletteCommand::ExportArchive && context.selected_commits == 1 {
            return EXPORT_SELECTED_COMMIT_ARCHIVE.into();
        }
        // What the hook's note offers, in its words (review 2026-11-26, B7).
        if *self == PaletteCommand::RetryWithoutHooks {
            return RETRY_TITLES
                .iter()
                .find(|(offer, _, _)| context.hook_retry == Some(*offer))
                .map_or(self.title(), |(_, title, _)| *title)
                .into();
        }
        let operation = match context.operation.as_deref() {
            // Each word written out: `docs/spec/user_docs.py` reads the titles from them.
            Some("rebase") => match context.rebase_as {
                RebaseAs::Drop => "Drop",
                RebaseAs::CherryPick => "Cherry-pick",
                RebaseAs::Rebase => "Rebase",
            },
            Some("merge") => "Merge",
            Some("cherry-pick") => "Cherry-pick",
            Some("revert") => "Revert",
            Some("am") => "Patch",
            _ => return self.title().into(),
        };
        // A merge is finished by a commit, as the operation panel's "Commit and Merge" says,
        // and has no commit to skip: Skip keeps its general title, dimmed with its reason.
        let merging = operation == "Merge";
        match self {
            PaletteCommand::ContinueOperation if merging => "Git: Commit and Merge".into(),
            PaletteCommand::ContinueWithoutHooks if merging => {
                "Git: Commit and Merge Without Hooks".into()
            }
            PaletteCommand::SkipCommit if merging => self.title().into(),
            PaletteCommand::ContinueOperation => format!("Git: Continue {operation}").into(),
            PaletteCommand::ContinueWithoutHooks => {
                format!("Git: Continue {operation} Without Hooks").into()
            }
            // `git am` stops at a patch, as its dialog says (the targeted review of 0.33,
            // minor 16).
            PaletteCommand::SkipCommit if operation == "Patch" => "Git: Skip Patch…".into(),
            PaletteCommand::SkipCommit => {
                format!("Git: Skip the Commit the {operation} Stopped At…").into()
            }
            PaletteCommand::AbortOperation => format!("Git: Abort {operation}…").into(),
            _ => self.title().into(),
        }
    }

    /// Other words the command is found by, which its title does not use: the name it had
    /// before, or git's own word (interface review 0.33, B1 and E2), each phrase after a ", ".
    /// Empty for most.
    pub fn search_words(&self) -> &'static str {
        match self {
            PaletteCommand::SwitchBranch => "switch, switch to branch", // glossary: old name
            PaletteCommand::ForcePush => "force push current branch",
            PaletteCommand::UnmuteAllBranches => "unmute, mute", // glossary: old name
            PaletteCommand::ViewLfsLocks => "view locked files", // glossary: old name
            // GitLab's name, which its sidebar section and menus use (glossary: pull request).
            PaletteCommand::CreatePullRequest => {
                "create merge request, new merge request, new pull request, merge request"
            }
            PaletteCommand::CheckoutPullRequest => {
                "browse merge requests, check out merge request, merge requests"
            }
            PaletteCommand::RefreshPullRequests => "refresh merge requests, merge requests",
            PaletteCommand::TogglePullRequests => "toggle merge requests, merge requests",
            PaletteCommand::ToggleCiStatus => {
                "toggle ci status of commits and merge requests, ci status merge requests"
            }
            _ => "",
        }
    }

    /// Whether `typed` is one of the phrases of `search_words` whole: the command's old name,
    /// which ranks it as high as a title would. A part of a phrase ("push", "view") does not.
    fn is_an_old_name(&self, typed: &str) -> bool {
        self.search_words()
            .split(", ")
            .any(|phrase| !phrase.is_empty() && phrase == typed)
    }

    pub fn title(&self) -> &'static str {
        match self {
            PaletteCommand::Fetch => "Git: Fetch All Remotes",
            PaletteCommand::Pull => "Git: Pull (as Set in Settings → General)",
            PaletteCommand::PullMerge => "Git: Pull (Merge)",
            PaletteCommand::PullRebase => "Git: Pull (Rebase)",
            PaletteCommand::PullFastForwardOnly => "Git: Pull (Fast-forward Only)",
            PaletteCommand::PullFrom => "Git: Pull From…",
            PaletteCommand::Push => "Git: Push to Remote",
            PaletteCommand::PushTo => "Git: Push To…",
            PaletteCommand::ForcePush => crate::labels::PALETTE_FORCE_PUSH,
            PaletteCommand::SwitchBranch => crate::labels::PALETTE_CHECK_OUT_BRANCH,
            PaletteCommand::CreateBranch => "Git: Create New Branch…",
            PaletteCommand::RenameCurrentBranch => "Git: Rename Current Branch…",
            PaletteCommand::DeleteBranch => "Git: Delete Branch…",
            PaletteCommand::DeleteTag => "Git: Delete Tag…",
            PaletteCommand::MergeIntoCurrent => "Git: Merge Branch into Current…",
            PaletteCommand::RebaseCurrentOnto => "Git: Rebase Current Branch onto…",
            PaletteCommand::InteractiveRebaseCurrentOnto => {
                "Git: Interactive Rebase Current Branch onto…"
            }
            PaletteCommand::SetUpstream => "Git: Set Upstream of Current Branch (no push)…",
            PaletteCommand::UnsetUpstream => "Git: Unset Upstream of Current Branch",
            PaletteCommand::FastForwardToUpstream => "Git: Fast-forward Branch to Its Upstream…",
            PaletteCommand::CleanUpBranches => "Git: Clean Up Merged and Gone Branches…",
            PaletteCommand::PreviewConflicts => {
                "Git: Preview Merge and Rebase Conflicts with Branch…"
            }
            PaletteCommand::DropSelectedCommits => "Git: Drop Selected Commits…",
            PaletteCommand::OpenCommitOnService => {
                "Git: Open Commit on GitHub / GitLab / Bitbucket / Azure DevOps"
            }
            PaletteCommand::CopyCommitLink => "Git: Copy Commit Link (Its Page on the Service)",
            PaletteCommand::CreateTag => "Git: Create New Tag…",
            PaletteCommand::Commit => "Git: Commit Staged Changes",
            PaletteCommand::CommitAndPush => "Git: Commit Staged Changes and Push",
            PaletteCommand::AmendLastCommit => "Git: Amend Last Commit…",
            PaletteCommand::UsePreviousCommitMessage => "Git: Use a Previous Commit Message…",
            PaletteCommand::AddCoAuthor => "Git: Add Co-Author (Co-authored-by)…",
            PaletteCommand::StageAll => "Git: Stage All Changes",
            PaletteCommand::UnstageAll => "Git: Unstage All Changes",
            PaletteCommand::DiscardAll => "Git: Discard All Changes…",
            PaletteCommand::StashSave => "Git: Stash Changes…",
            PaletteCommand::StashStaged => "Git: Stash Staged Changes Only",
            PaletteCommand::StashPop => "Git: Pop Latest Stash",
            PaletteCommand::StashApplyLatest => "Git: Apply Latest Stash",
            PaletteCommand::ExportLatestStashPatch => "Git: Export Latest Stash as Patch…",
            PaletteCommand::DropStash => "Git: Drop Stash…",
            PaletteCommand::ClearStashes => "Git: Clear All Stashes…",
            PaletteCommand::ContinueOperation => {
                "Git: Continue Merge / Rebase / Cherry-pick / Revert"
            }
            PaletteCommand::ContinueWithoutHooks => "Git: Continue Without Hooks",
            PaletteCommand::RetryWithoutHooks => "Git: Retry Without Hooks",
            PaletteCommand::OpenHooksFolder => "Git: Open Hooks Folder",
            PaletteCommand::SkipCommit => "Git: Skip the Commit the Operation Stopped At…",
            PaletteCommand::AbortOperation => "Git: Abort Merge / Rebase / Cherry-pick / Revert…",
            PaletteCommand::UndoStashApply => "Git: Undo Stash Apply…",
            PaletteCommand::BisectStart => "Bisect: Start (the current commit is broken)",
            PaletteCommand::BisectGood => "Bisect: Mark the Commit Checked Out Good",
            PaletteCommand::BisectBad => "Bisect: Mark the Commit Checked Out Bad",
            PaletteCommand::BisectSkip => "Bisect: Skip the Commit Checked Out",
            PaletteCommand::BisectStop => "Bisect: Stop and Go Back",
            PaletteCommand::BisectShow => "Bisect: Show the Bisect View",
            PaletteCommand::Refresh => "View: Refresh Repository",
            PaletteCommand::FindInGraph => "View: Find in Graph",
            PaletteCommand::SearchHistory => "View: Search the Whole History",
            PaletteCommand::ShowGraph => "View: Show the Graph",
            PaletteCommand::ShowWorkingChanges => "View: Show Working Changes",
            PaletteCommand::ToggleSidebar => "View: Toggle Sidebar Panel",
            PaletteCommand::ToggleInspector => "View: Toggle Inspector Panel",
            PaletteCommand::ToggleConsole => "View: Toggle Git Console Drawer",
            PaletteCommand::ToggleTerminal => "View: Toggle Terminal Drawer",
            PaletteCommand::ToggleWordWrap => "View: Toggle Word Wrap",
            PaletteCommand::ToggleBlame => "View: Toggle Git Blame",
            PaletteCommand::ToggleMarkdownPreview => "View: Toggle Markdown Preview",
            PaletteCommand::ZoomIn => "View: Zoom In",
            PaletteCommand::ZoomOut => "View: Zoom Out",
            PaletteCommand::ActualSize => "View: Actual Size",
            PaletteCommand::PlayStartupAnimation => "View: Play Startup Animation",
            PaletteCommand::Undo => "Edit: Undo Git Action",
            PaletteCommand::Redo => "Edit: Redo Git Action",
            PaletteCommand::FindInFile => "Edit: Find in the File Shown",
            PaletteCommand::OpenRepo => "File: Open Repository…",
            PaletteCommand::OpenRecent => "File: Open Recent Repository…",
            PaletteCommand::OpenRecentHere => "File: Open Recent Repository in This Tab…",
            PaletteCommand::OpenRecentInBackground => {
                "Tabs: Open Recent Repository in Background Tab…"
            }
            PaletteCommand::ToggleRepositoriesView => "View: Toggle Repositories View",
            PaletteCommand::MoveRepoToCategory => "File: Move Repository to Category…",
            PaletteCommand::CloneRepo => "File: Clone Repository…",
            PaletteCommand::InitRepo => "File: Create New Repository…",
            // In *Repository* as in the menus (interface review 0.33, C8).
            PaletteCommand::RevealInFileManager => "Repository: Reveal in File Manager",
            PaletteCommand::OpenInTerminal => "Repository: Open in System Terminal",
            PaletteCommand::OpenInEditor => "Repository: Open in External Editor",
            // It closes Settings too, as the other toggles say.
            PaletteCommand::OpenSettings => "Preferences: Toggle Settings",
            PaletteCommand::RetryReadingSettings => "Preferences: Retry Reading the Settings File",
            PaletteCommand::ImportSettings => "Preferences: Import Settings…",
            PaletteCommand::OpenIdentitySettings => {
                "Preferences: Git Identity, Commit Signing and Template"
            }
            PaletteCommand::OpenAccountsSettings => {
                "Preferences: Cloud & Forge Integrations (Accounts, CI Status, Links)"
            }
            PaletteCommand::OpenSshSettings => "Preferences: SSH Keys and Connections",
            PaletteCommand::OpenConfirmationsSettings => "Preferences: Confirmations",
            PaletteCommand::OpenSubmodulesSettings => {
                "Preferences: Submodules & Worktrees (Submodule Status)"
            }
            PaletteCommand::OpenThemeSettings => {
                "Preferences: Color Theme and Appearance (Zoom, Scroll Speed)"
            }
            PaletteCommand::OpenAiSettings => "Preferences: AI Assistant",
            PaletteCommand::OpenShortcuts => "Preferences: Keyboard Shortcuts",
            PaletteCommand::ClearPathFilter => "View: Clear Path Filter from Graph",
            PaletteCommand::AddRemote => "Git: Add Remote…",
            PaletteCommand::EditRemoteUrl => "Git: Edit Remote URL…",
            PaletteCommand::PruneRemotes => "Git: Prune All Remotes",
            PaletteCommand::ToggleCommitSignoff => "Git: Toggle Commit Sign-off (--signoff)",
            PaletteCommand::ToggleCommitGpgSign => "Git: Toggle Commit Signing (GPG / SSH)",
            PaletteCommand::ToggleHexDiff => "View: Toggle Hex Diff Viewer (Binary / Hex)",
            PaletteCommand::ManageLocallyIgnored => {
                "Git: Manage Locally Ignored Files (Assume-Unchanged / Skip-Worktree)…"
            }
            PaletteCommand::ClearAssumeUnchanged => "Git: Clear All Assume-Unchanged Files",
            PaletteCommand::ClearSkipWorktree => "Git: Clear All Skip-Worktree Files",
            PaletteCommand::RefreshGitView => {
                "Git: Repair Git's File Status (git status without its caches)"
            }
            PaletteCommand::AddSubmodule => "Git: Add Submodule…",
            PaletteCommand::SyncAllSubmodules => "Git: Sync All Submodules (git submodule sync)",
            PaletteCommand::UpdateAllSubmodules => {
                "Git: Update All Submodules (git submodule update --init --recursive)"
            }
            PaletteCommand::EditSubmodule => "Git: Edit Submodule…",
            PaletteCommand::DiscardSubmoduleChanges => "Git: Discard Submodule Changes…",
            PaletteCommand::SyncSubmoduleUrl => "Git: Sync Submodule URL with .gitmodules…",
            PaletteCommand::DeleteSubmodule => "Git: Delete Submodule…",
            PaletteCommand::OpenSubmodule => "Git: Open Submodule…",
            PaletteCommand::DeinitSubmodule => "Git: Deinitialize Submodule…",
            PaletteCommand::OpenNestedRepository => "Git: Open Nested Repository…",
            PaletteCommand::AddNestedAsSubmodule => "Git: Add Nested Repository as Submodule…",
            PaletteCommand::AddWorktree => "Git: Add Worktree…",
            PaletteCommand::RemoveWorktree => "Git: Remove Worktree…",
            PaletteCommand::PruneWorktrees => {
                "Git: Prune Worktrees (forget worktrees whose folder was deleted)"
            }
            PaletteCommand::OpenReflog => "View: Open Reflog Explorer",
            PaletteCommand::FindLostCommits => "Git: Find Lost Commits and Dropped Stashes",
            PaletteCommand::OpenCompare => "View: Compare Branches, Tags or Commits",
            PaletteCommand::ApplyPatch => "Git: Apply Patch from File… (git apply / git am)",
            PaletteCommand::ExportWorkingPatch => "Git: Export Working Changes as Patch…",
            PaletteCommand::TakeFileFromBranch => "File: Take File Shown from Branch…",
            PaletteCommand::RestoreShownVersion => "File: Restore Version Shown…",
            PaletteCommand::SaveShownVersionAs => "File: Save Version Shown As…",
            PaletteCommand::ExportArchive => {
                "Git: Export Current Branch as Archive (.zip / .tar.gz)…"
            }
            PaletteCommand::CreatePullRequest => "Git: Create Pull Request…",
            PaletteCommand::CheckoutPullRequest => "Git: Browse & Check Out Pull Requests…",
            PaletteCommand::RefreshPullRequests => "Git: Refresh Pull Requests",
            PaletteCommand::RefreshCiStatus => "Git: Refresh CI Status",
            PaletteCommand::ToggleCiStatus => "View: Toggle CI Status of Commits and Pull Requests",
            PaletteCommand::TogglePullRequests => "View: Toggle Pull Requests",
            PaletteCommand::TogglePullRequestsAutoLoad => {
                "View: Toggle Automatic Loading of Pull Requests"
            }
            PaletteCommand::ToggleAi => "Preferences: Toggle AI Features",
            PaletteCommand::ToggleAiAskBeforeSending => {
                "Preferences: Toggle Ask Before Sending to AI"
            }
            PaletteCommand::OpenExternalToolsSettings => {
                "Preferences: External Tools (Editor, Diff Tool, Merge Tool)"
            }
            PaletteCommand::OpenDiffSettings => {
                "Preferences: Diff, Blame & Merge (Merge Tool, Markdown Preview)"
            }
            // The bin as the system names it (`ctrlgit_core::trash::bin_name`).
            PaletteCommand::OpenGeneralSettings if cfg!(windows) => {
                "Preferences: General (Pull, Fetch, Discard to the Recycle Bin)"
            }
            PaletteCommand::OpenGeneralSettings => {
                "Preferences: General (Pull, Fetch, Discard to the Trash)"
            }
            PaletteCommand::OpenGraphSettings => "Preferences: Graph View",
            PaletteCommand::OpenEditorSettings => "Preferences: Editor & Line Endings",
            PaletteCommand::ToggleMaterialFileIcons => {
                "Preferences: Toggle Material File and Folder Icons"
            }
            PaletteCommand::ToggleMermaidDiagrams => {
                "View: Toggle Mermaid Diagrams in the Markdown Preview"
            }
            PaletteCommand::OpenFileInDiffTool => "Git: Open File in Diff Tool",
            PaletteCommand::OpenCommitInDiffTool => "Git: Open Commit in Diff Tool (Folder Diff)",
            PaletteCommand::OpenComparisonInDiffTool => {
                "Git: Open Comparison in Diff Tool (Folder Diff)"
            }
            PaletteCommand::EditFileShown => "File: Edit File Shown in CtrlGit",
            PaletteCommand::OpenFileShownInEditor => "File: Open File Shown in External Editor",
            PaletteCommand::OpenConflictInMergeTool => "Git: Open Conflict in External Merge Tool",
            PaletteCommand::RestartConflicts => "Git: Restart Conflict Resolution…",
            PaletteCommand::ResetMergeToolOutput => "Git: Reset the Merge Tool's Output…",
            PaletteCommand::UseCurrentVersionOfConflict => {
                "Git: Use Current Version of the Open Conflict"
            }
            PaletteCommand::UseIncomingVersionOfConflict => {
                "Git: Use Incoming Version of the Open Conflict"
            }
            PaletteCommand::KeepBaseVersionOfConflict => {
                "Git: Keep Base Version of the Open Conflict"
            }
            PaletteCommand::UnmuteAllBranches => "View: Show All Hidden Branches, Tags and Stashes",
            PaletteCommand::ViewLfsLocks => crate::labels::PALETTE_MANAGE_LFS_LOCKS,
            PaletteCommand::LfsPrune => {
                "Git LFS: Prune Local LFS Objects (keeps the retention period of Settings)"
            }
            PaletteCommand::LfsPull => "Git LFS: Pull LFS Files for Current Branch (git lfs pull)",
            PaletteCommand::LfsFetchAll => "Git LFS: Fetch All LFS Objects (git lfs fetch --all)",
            PaletteCommand::LfsOpenSettings => "Preferences: Git LFS",
            PaletteCommand::RerereRun => "Git: Apply Recorded Conflict Resolutions (rerere)",
            PaletteCommand::RerereToggle => {
                "Git: Toggle Reuse of Recorded Resolutions (rerere.enabled)"
            }
            PaletteCommand::AiGenerateCommitMessage => "AI: Generate Commit Message",
            PaletteCommand::NewTab => "Tabs: New Tab",
            PaletteCommand::CloseRepoTab => "Tabs: Close Tab",
            PaletteCommand::NextRepoTab => "Tabs: Next Repository Tab",
            PaletteCommand::PrevRepoTab => "Tabs: Previous Repository Tab",
            PaletteCommand::SwitchRepoTab => "Tabs: Switch to Repository Tab…",
            PaletteCommand::ChooseSparseFolders => "Git: Choose Sparse-Checkout Folders…",
            PaletteCommand::DisableSparseCheckout => {
                "Git: Turn Off Sparse Checkout (git sparse-checkout disable)"
            }
            PaletteCommand::FetchFullHistory => "Git: Fetch Full History (git fetch --unshallow)",
            PaletteCommand::WriteCommitGraph => {
                "Git: Write Commit-Graph (git commit-graph write --reachable)"
            }
            PaletteCommand::StartMaintenance => {
                "Git: Start Background Maintenance (git maintenance start)"
            }
            PaletteCommand::OpenLargeRepoSettings => {
                "Preferences: Large Repositories (Speed-Ups, Sparse Checkout)"
            }
            PaletteCommand::ShowGraphFromCommit => "View: Show Graph From the Selected Commit",
            PaletteCommand::ShowWholeGraph => "View: Show the Whole Graph",
            PaletteCommand::ToggleFirstParent => {
                "View: Toggle First-Parent History (git log --first-parent)"
            }
            PaletteCommand::SearchCode => "Git: Search Code at a Commit… (git grep)",
            PaletteCommand::ShowLineHistory => "File: Show History of Selected Lines (git log -L)",
            PaletteCommand::RangeDiffPrevious => {
                "Git: Range-Diff Current Branch with Its Previous Version…"
            }
            PaletteCommand::RangeDiffUpstream => {
                "Git: Range-Diff Current Branch with Its Upstream… (after a force push)"
            }
            PaletteCommand::CheckForUpdates => "Help: Check for Updates (Latest CtrlGit Release)",
            PaletteCommand::PerformanceReport => {
                "Help: Performance Report (Measure CtrlGit on This Repository)"
            }
        }
    }

    /// The window's shortcut for the command, named by [`crate::keys`] as the menus name it.
    pub fn shortcut(&self) -> Option<Shortcut> {
        match self {
            PaletteCommand::Refresh => Some(Shortcut::Refresh),
            PaletteCommand::FindInGraph | PaletteCommand::FindInFile => Some(Shortcut::Find),
            PaletteCommand::ToggleSidebar => Some(Shortcut::ToggleSidebar),
            PaletteCommand::ToggleInspector => Some(Shortcut::ToggleInspector),
            PaletteCommand::ToggleConsole => Some(Shortcut::ToggleConsole),
            PaletteCommand::ToggleTerminal => Some(Shortcut::ToggleTerminal),
            PaletteCommand::ToggleWordWrap => Some(Shortcut::WordWrap),
            PaletteCommand::ToggleMarkdownPreview => Some(Shortcut::MarkdownPreview),
            PaletteCommand::ZoomIn => Some(Shortcut::ZoomIn),
            PaletteCommand::ZoomOut => Some(Shortcut::ZoomOut),
            PaletteCommand::ActualSize => Some(Shortcut::ActualSize),
            PaletteCommand::Undo => Some(Shortcut::Undo),
            PaletteCommand::Redo => Some(Shortcut::Redo),
            PaletteCommand::Commit => Some(Shortcut::Commit),
            PaletteCommand::OpenRepo => Some(Shortcut::OpenRepository),
            PaletteCommand::CloneRepo => Some(Shortcut::CloneRepository),
            PaletteCommand::OpenSettings => Some(Shortcut::Settings),
            PaletteCommand::OpenReflog => Some(Shortcut::Reflog),
            PaletteCommand::NewTab => Some(Shortcut::NewTab),
            PaletteCommand::CloseRepoTab => Some(Shortcut::CloseTab),
            PaletteCommand::NextRepoTab => Some(Shortcut::NextTab),
            PaletteCommand::PrevRepoTab => Some(Shortcut::PreviousTab),
            PaletteCommand::DropSelectedCommits => Some(Shortcut::Delete),
            _ => None,
        }
    }

    /// Why the command can't run now, or `None` when it can.
    pub fn unavailable(&self, c: &PaletteContext) -> Option<&'static str> {
        let why = self.unavailable_as_read(c)?;
        // With the commit checked out unread there is none in what was read, nor a branch at it.
        let of_the_commit = [Self::NO_COMMITS, Self::DETACHED].contains(&why);
        Some(
            match c.unread.contains(&RepoPart::Commit) && of_the_commit {
                true => crate::app::off_for_unread(RepoPart::Commit),
                false => why,
            },
        )
    }

    const DETACHED: &str = "HEAD is not on a branch";
    const NO_COMMITS: &str = "The repository has no commit yet";

    fn unavailable_as_read(&self, c: &PaletteContext) -> Option<&'static str> {
        use PaletteCommand::*;
        const NO_REMOTE: &str = "This repository has no remote";
        const DETACHED: &str = PaletteCommand::DETACHED;
        const NO_COMMITS: &str = PaletteCommand::NO_COMMITS;
        let needs_repo = !matches!(
            self,
            OpenRepo
                | OpenRecent
                | OpenRecentHere
                | CloneRepo
                | InitRepo
                | CheckForUpdates
                | RetryReadingSettings
                | ImportSettings
                | NewTab
                | CloseRepoTab
                | NextRepoTab
                | PrevRepoTab
                | SwitchRepoTab
                | OpenSettings
                | OpenIdentitySettings
                | OpenAccountsSettings
                | OpenSshSettings
                | OpenConfirmationsSettings
                | OpenSubmodulesSettings
                | OpenThemeSettings
                | OpenAiSettings
                | ToggleAi
                | ToggleAiAskBeforeSending
                | ToggleMaterialFileIcons
                | PlayStartupAnimation
                | OpenExternalToolsSettings
                | OpenDiffSettings
                | OpenGeneralSettings
                | OpenGraphSettings
                | OpenEditorSettings
                | TogglePullRequests
                | TogglePullRequestsAutoLoad
                | OpenShortcuts
                | LfsOpenSettings
                | OpenLargeRepoSettings
                | ToggleSidebar
                | ToggleInspector
                | ToggleConsole
                | ToggleWordWrap
                | ZoomIn
                | ZoomOut
                | ActualSize
                | ToggleCiStatus
        );
        if needs_repo && !c.has_repo {
            return Some(NO_REPO);
        }
        // First: "Nothing is staged", "No stashes" are not known to be true.
        let goes_by = crate::app::unread_parts_of_command(*self);
        if let Some(part) = goes_by.iter().find(|part| c.unread.contains(part)) {
            return Some(crate::app::off_for_unread(*part));
        }
        let in_operation = c.operation.is_some();
        match self {
            ViewLfsLocks | LfsPrune | LfsPull | LfsFetchAll if c.lfs_unread => {
                Some("Reading whether this repository uses Git LFS: one moment")
            }
            // Said before git refuses with "'lfs' is not a git command" (interface review 0.33,
            // X15).
            ViewLfsLocks | LfsPrune | LfsPull | LfsFetchAll if !c.lfs_installed => {
                Some("Git LFS is not installed: install it (git-lfs), then restart CtrlGit")
            }
            ViewLfsLocks | LfsPrune | LfsPull | LfsFetchAll if !c.uses_lfs => Some(
                "This repository does not use Git LFS: no .gitattributes has a pattern with filter=lfs, and it has no LFS files",
            ),
            Fetch | PruneRemotes | EditRemoteUrl | CheckoutPullRequest | RefreshPullRequests
                if !c.has_remotes =>
            {
                Some(NO_REMOTE)
            }
            Pull | PullMerge | PullRebase | PullFastForwardOnly | PullFrom | Push | PushTo
            | ForcePush
                if !c.has_remotes =>
            {
                Some(NO_REMOTE)
            }
            Pull | PullMerge | PullRebase | PullFastForwardOnly | Push | PushTo | ForcePush
            | RenameCurrentBranch | CommitAndPush
                if !c.on_branch =>
            {
                Some(DETACHED)
            }
            // git would forget a merge, or merge under a patch's name (decision D32).
            Pull | PullMerge | PullRebase | PullFastForwardOnly | PullFrom if in_operation => {
                Some(OPERATION_FIRST)
            }
            StashSave | StashStaged if c.stash_off => Some(OPERATION_FIRST),
            AmendLastCommit if in_operation && !c.step_applied => Some(OPERATION_FIRST),
            // `git pull` would only say "There is no tracking information for the current
            // branch" after the click (interface review of 0.33, X5).
            Pull | PullMerge | PullRebase | PullFastForwardOnly if !c.has_upstream => {
                Some(NO_UPSTREAM)
            }
            CommitAndPush if !c.has_remotes => Some(NO_REMOTE),
            Commit | CommitAndPush if !c.has_staged => Some("Nothing is staged"),
            AddCoAuthor if !c.has_commits => Some(NO_COMMITS),
            PerformanceReport if c.perf_report_blocked.is_some() => c.perf_report_blocked,
            UsePreviousCommitMessage if !c.has_message_history => {
                Some("No commit message written in this repository yet")
            }
            StageAll if !c.has_unstaged => Some("Every change is staged"),
            UnstageAll | StashStaged if !c.has_staged => Some("Nothing is staged"),
            DiscardAll | StashSave | AiGenerateCommitMessage | ExportWorkingPatch
                if !c.has_staged && !c.has_unstaged =>
            {
                Some("The working tree is clean")
            }
            StashPop | StashApplyLatest | ExportLatestStashPatch | DropStash | ClearStashes
                if !c.has_stashes =>
            {
                Some("No stashes")
            }
            AmendLastCommit
            | SwitchBranch
            | MergeIntoCurrent
            | RebaseCurrentOnto
            | InteractiveRebaseCurrentOnto
            | DeleteBranch
            | CreateTag
            | BisectStart
            | CreateBranch
            | AddWorktree
            | ExportArchive
                if !c.has_commits =>
            {
                Some(NO_COMMITS)
            }
            MergeIntoCurrent | RebaseCurrentOnto | InteractiveRebaseCurrentOnto if !c.on_branch => {
                Some(DETACHED)
            }
            SetUpstream if !c.has_remotes => Some(NO_REMOTE),
            SetUpstream | UnsetUpstream if !c.on_branch => Some(DETACHED),
            SetUpstream if !c.has_remote_branches => {
                Some("No remote branch to track yet: push the branch, or fetch")
            }
            UnsetUpstream if !c.has_upstream => Some("The current branch has no upstream"),
            // Without a remote, Fetch is off too: say why first (the targeted review of 0.33,
            // minor 7).
            FastForwardToUpstream if !c.has_remotes => Some(NO_REMOTE),
            FastForwardToUpstream if !c.behind_upstream => {
                Some("No branch is behind its upstream without commits of its own: Fetch first")
            }
            CleanUpBranches if !c.has_commits => Some(NO_COMMITS),
            PreviewConflicts if !c.has_commits => Some(NO_COMMITS),
            PreviewConflicts if !c.on_branch => Some(DETACHED),
            PreviewConflicts if c.conflict_preview_unavailable.is_some() => {
                c.conflict_preview_unavailable
            }
            PreviewConflicts if !c.other_refs => Some("No other branch"),
            DropSelectedCommits if !c.has_commits => Some(NO_COMMITS),
            DropSelectedCommits if !c.on_branch => Some(DETACHED),
            DropSelectedCommits if in_operation => Some(OPERATION_FIRST),
            // A stash applied in conflict: git refuses the drop (code review of 2026-11-25, M7).
            DropSelectedCommits if c.has_conflicts => Some("Resolve or undo the conflicts first"),
            DropSelectedCommits if c.worktree_selected => {
                Some("The working tree row is selected: select only commits")
            }
            DropSelectedCommits if c.selected_commits == 0 => {
                Some("Select the commits to drop in the graph first")
            }
            DropSelectedCommits if c.selection_off_branch => {
                Some("A selected commit is not on the branch checked out")
            }
            OpenCommitOnService | CopyCommitLink if !c.has_commits => Some(NO_COMMITS),
            OpenCommitOnService | CopyCommitLink if !c.forge_remote => {
                Some("No GitHub, GitLab, Bitbucket or Azure DevOps remote")
            }
            CleanUpBranches if c.local_branches < 2 => {
                Some("No branch to delete but the current one")
            }
            DeleteBranch if c.local_branches < 2 => Some("No branch to delete but the current one"),
            DeleteTag if !c.has_tags => Some("The repository has no tag"),
            // A hook stopped an action with nothing in progress: the way on is to run it again.
            ContinueWithoutHooks if !in_operation && c.hook_retry.is_some() => {
                Some(retry_reason(c.hook_retry))
            }
            ContinueOperation | ContinueWithoutHooks | AbortOperation if !in_operation => {
                Some("No merge, rebase, cherry-pick or revert in progress")
            }
            RetryWithoutHooks if c.hook_retry.is_none() => {
                Some("No action stopped by a hook to run again")
            }
            RetryWithoutHooks if c.git_busy => Some("A Git operation is already running"),
            ContinueOperation | ContinueWithoutHooks if c.has_conflicts => {
                Some("Resolve the conflicts first, then mark them resolved")
            }
            ContinueWithoutHooks | OpenHooksFolder if !c.has_hooks => {
                Some("This repository runs no hooks")
            }
            UndoStashApply if !c.stash_apply_undoable => {
                Some("No stash applied by CtrlGit has its files in conflict")
            }
            SkipCommit
                if !matches!(
                    c.operation.as_deref(),
                    Some("rebase" | "cherry-pick" | "revert" | "am")
                ) =>
            {
                Some("No rebase, cherry-pick or revert stopped at a commit")
            }
            MergeIntoCurrent | RebaseCurrentOnto | InteractiveRebaseCurrentOnto | SwitchBranch
                if in_operation =>
            {
                Some(OPERATION_FIRST)
            }
            // `git rebase --skip` there keeps the commit and throws the changes away.
            SkipCommit if c.step_applied => {
                Some("Nothing to skip: this commit is already in the branch. Continue goes on")
            }
            SkipCommit | ContinueOperation | ContinueWithoutHooks if c.rebase_half_made => {
                Some(crate::inspector::operation_panel::NOTHING_TO_CONTINUE)
            }
            RerereRun if !c.has_conflicts => Some("No conflicts to resolve"),
            BisectStart if c.bisecting => Some("A bisect is already running"),
            BisectStart if in_operation => Some(OPERATION_FIRST),
            BisectGood | BisectBad | BisectSkip | BisectStop if !c.bisecting => {
                Some("No bisect is running")
            }
            BisectGood | BisectBad | BisectSkip | BisectStop if c.bisect_off => {
                Some(OPERATION_FIRST)
            }
            RefreshCiStatus if !c.has_remotes => Some(NO_REMOTE),
            RefreshCiStatus if !c.forge_remote => {
                Some("No GitHub, GitLab, Bitbucket or Azure DevOps remote")
            }
            RefreshCiStatus if !c.ci_status => {
                Some("CI status is off: turn it on in Settings → Cloud & Forge Integrations")
            }
            CreatePullRequest
            | CheckoutPullRequest
            | RefreshPullRequests
            | TogglePullRequestsAutoLoad
                if !c.pull_requests =>
            {
                Some(PULL_REQUESTS_OFF)
            }
            AiGenerateCommitMessage if c.ai_commit_off.is_some() => c.ai_commit_off,
            ToggleAiAskBeforeSending if !c.ai_enabled => {
                Some("AI is off: turn it on in Settings → AI Assistant")
            }
            OpenFileInDiffTool if !c.diff_tool_file => {
                Some("Open the diff of a changed file or of a commit's file first")
            }
            OpenCommitInDiffTool if !c.commit_shown => Some("Select a commit in the graph first"),
            OpenComparisonInDiffTool if !c.compare_shown => {
                Some("Choose the two revisions to compare in Compare first")
            }
            OpenFileInDiffTool | OpenCommitInDiffTool | OpenComparisonInDiffTool
                if c.diff_tool_missing =>
            {
                Some("No diff tool found: choose one in Settings → External Tools")
            }
            FindInFile if !c.find_in_view => {
                Some("No file is shown: open a diff, a file or a conflict first")
            }
            EditFileShown | OpenFileShownInEditor if !c.working_file_shown => {
                Some("Open a file of the working tree first")
            }
            OpenFileShownInEditor if !c.editor_available => {
                Some("No external editor found: choose one in Settings → External Tools")
            }
            OpenCommitInDiffTool | OpenComparisonInDiffTool if c.diff_tool_no_folders => Some(
                "The diff tool compares files, not folders: choose another one in Settings → External Tools",
            ),
            OpenConflictInMergeTool if !c.has_conflicts => Some("No conflicts to resolve"),
            RestartConflicts if !in_operation && !c.has_conflicts => {
                Some("No conflicts to restart")
            }
            RestartConflicts if !c.conflicts_restartable => {
                Some("Nothing resolved yet: no conflict to restart")
            }
            UseCurrentVersionOfConflict | UseIncomingVersionOfConflict
                if !c.open_conflict_sides =>
            {
                Some(
                    "The merge tool offers the current and incoming versions for a binary file, a link, a submodule or a file one side deleted: open one first",
                )
            }
            ResetMergeToolOutput if c.merge_output.is_none() => {
                Some("The merge tool's Output is shown for a text file in conflict: open one first")
            }
            ResetMergeToolOutput if c.merge_output == Some(false) => {
                Some("Nothing picked or typed in the Output since the file was opened")
            }
            KeepBaseVersionOfConflict if !c.open_conflict_base => Some(
                "The merge tool offers the base version for a file one side deleted: open one first",
            ),
            RestartConflicts
            | UseCurrentVersionOfConflict
            | UseIncomingVersionOfConflict
            | KeepBaseVersionOfConflict
                if c.conflict_job.is_some() =>
            {
                Some("A conflict is being resolved or restarted: wait until it is written")
            }
            OpenConflictInMergeTool if c.merge_tool_missing => {
                Some("No merge tool found: choose one in Settings → External Tools")
            }
            CreatePullRequest if !c.on_branch => Some(DETACHED),
            CreatePullRequest if !c.forge_remote => {
                Some("No GitHub, GitLab, Bitbucket or Azure DevOps remote")
            }
            SyncAllSubmodules
            | UpdateAllSubmodules
            | EditSubmodule
            | OpenSubmodule
            | DeinitSubmodule
            | DeleteSubmodule
            | DiscardSubmoduleChanges
            | SyncSubmoduleUrl
                if !c.has_submodules =>
            {
                Some("No submodules")
            }
            DeinitSubmodule if !c.checked_out_submodules => Some("No submodule is checked out"),
            OpenNestedRepository | AddNestedAsSubmodule if !c.nested_repositories => {
                Some("No folder of the changes is a Git repository of its own")
            }
            DiscardSubmoduleChanges if !c.changed_submodules => {
                Some("Every submodule is at its recorded commit with no uncommitted changes")
            }
            SyncSubmoduleUrl if !c.drifting_submodules => {
                Some("Git uses the URL .gitmodules gives for every submodule")
            }
            RemoveWorktree if !c.removable_worktrees => {
                Some("No linked worktree other than the one open")
            }
            Redo if !c.redo_available => Some("Nothing to redo"),
            ClearPathFilter if !c.path_filter => Some("The graph is not filtered by a path"),
            UnmuteAllBranches if !c.anything_hidden => Some("Nothing is hidden in the graph"),
            ToggleHexDiff if !c.diff_shown => Some("Open a file's diff first"),
            ToggleHexDiff if c.image_shown => Some("An image has no hex view"),
            ToggleMarkdownPreview if !c.markdown_file => Some("Open a Markdown file (.md) first"),
            TakeFileFromBranch if !c.file_shown => Some("Open a file first"),
            TakeFileFromBranch if !c.other_refs => Some("No other branch or tag"),
            RestoreShownVersion | SaveShownVersionAs if !c.version_shown => {
                Some("Open a file of a commit, or a commit of a file's history, first")
            }
            NewTab if c.no_new_tab.is_some() => c.no_new_tab,
            // What Ctrl+W does: the file shown first, then the tab (interface review 0.33, X7).
            CloseRepoTab if c.file_open => None,
            CloseRepoTab if c.repo_tabs == 0 => Some("No tab is open"),
            // A repository's tab, as the File menu tests it (`no_new_tab` is none when one is shown).
            CloseRepoTab if c.repo_tabs < 2 && c.no_new_tab.is_none() => Some(crate::app::ONLY_TAB),
            NextRepoTab | PrevRepoTab | SwitchRepoTab if c.repo_tabs < 2 => {
                Some("Only one tab is open")
            }
            OpenRecent | OpenRecentHere if !c.has_recent_repos => Some("No recent repositories"),
            RetryReadingSettings if !c.settings_unread => {
                Some("The settings file was read: the settings are saved")
            }
            ImportSettings if c.settings_unread => {
                Some("The settings file could not be read: retry reading it first")
            }
            OpenRecentInBackground if !c.recent_not_in_tabs => {
                Some("Every recent repository is open in a tab")
            }
            MoveRepoToCategory if !c.other_categories => Some(
                "There is no other category: add one with New Category in the Repositories view",
            ),
            OpenInEditor if !c.editor_available => {
                Some("No external editor found: choose one in Settings → External Tools")
            }
            ChooseSparseFolders | WriteCommitGraph if !c.has_commits => Some(NO_COMMITS),
            DisableSparseCheckout if !c.sparse_checkout => Some("The sparse checkout is off"),
            FetchFullHistory if !c.shallow => Some("This repository has its whole history"),
            FetchFullHistory if !c.has_remotes => Some(NO_REMOTE),
            StartMaintenance if c.maintenance_unavailable.is_some() => c.maintenance_unavailable,
            StartMaintenance if c.maintenance_on => {
                Some("Background maintenance already runs on this repository")
            }
            ToggleFirstParent | ShowGraphFromCommit if !c.has_commits => Some(NO_COMMITS),
            ShowWholeGraph if !c.from_a_commit => Some("The graph is not shown from a commit"),
            SearchCode if !c.has_commits => Some(NO_COMMITS),
            ShowLineHistory if c.line_history.is_some() => c.line_history,
            ToggleBlame if c.blame_unavailable.is_some() => c.blame_unavailable,
            RangeDiffPrevious | RangeDiffUpstream if !c.has_commits => Some(NO_COMMITS),
            RangeDiffPrevious | RangeDiffUpstream if !c.on_branch => Some(DETACHED),
            RangeDiffUpstream if !c.has_upstream => Some("The current branch has no upstream"),
            RangeDiffUpstream if c.upstream_gone => Some(
                "The current branch's upstream is gone from the remote: nothing to compare with",
            ),
            _ => None,
        }
    }

    /// The state of a command that turns something on or off, shown beside it.
    pub fn state(&self, c: &PaletteContext) -> Option<bool> {
        match self {
            PaletteCommand::ToggleCommitSignoff => Some(c.signoff),
            PaletteCommand::ToggleCommitGpgSign => Some(c.sign_commits),
            PaletteCommand::ToggleWordWrap => Some(c.word_wrap),
            PaletteCommand::ToggleBlame => Some(c.blame_shown),
            PaletteCommand::ToggleMarkdownPreview => Some(c.markdown_preview),
            PaletteCommand::ToggleMermaidDiagrams => Some(c.mermaid_diagrams),
            PaletteCommand::ToggleCiStatus => Some(c.ci_status),
            PaletteCommand::TogglePullRequests => Some(c.pull_requests),
            PaletteCommand::TogglePullRequestsAutoLoad => Some(c.pull_requests_auto),
            PaletteCommand::ToggleAi => Some(c.ai_enabled),
            PaletteCommand::ToggleAiAskBeforeSending => Some(c.ai_ask),
            PaletteCommand::ToggleMaterialFileIcons => Some(c.material_file_icons),
            PaletteCommand::ToggleFirstParent => Some(c.first_parent),
            PaletteCommand::ToggleRepositoriesView => Some(c.repositories_view),
            _ => None,
        }
    }

    pub fn icon(&self) -> Codicon {
        use PaletteCommand::*;
        match self {
            Fetch | LfsFetchAll => Codicon::RepoFetch,
            Pull | PullMerge | PullRebase | PullFastForwardOnly | PullFrom => Codicon::RepoPull,
            Push | PushTo | ForcePush | CommitAndPush => Codicon::RepoPush,
            SwitchBranch | CreateBranch | RenameCurrentBranch | DeleteBranch => Codicon::GitBranch,
            MergeIntoCurrent | RerereRun | ContinueOperation | ContinueWithoutHooks => {
                Codicon::GitMerge
            }
            RetryWithoutHooks => Codicon::Refresh,
            OpenHooksFolder => Codicon::FolderOpen,
            RebaseCurrentOnto | InteractiveRebaseCurrentOnto => Codicon::GitCommit,
            SetUpstream | UnsetUpstream => Codicon::Cloud,
            FastForwardToUpstream => Codicon::RepoPull,
            CleanUpBranches => Codicon::Trash,
            PreviewConflicts => Codicon::GitMerge,
            DropSelectedCommits => Codicon::Trash,
            OpenCommitOnService => Codicon::Cloud,
            CopyCommitLink => Codicon::Code,
            CreateTag => Codicon::Tag,
            Commit | AmendLastCommit => Codicon::GitCommit,
            UsePreviousCommitMessage => Codicon::History,
            AddCoAuthor => Codicon::Account,
            StashSave | StashStaged => Codicon::Stash,
            StashPop | StashApplyLatest => Codicon::StashPop,
            ClearStashes | DropStash | DeleteTag => Codicon::Trash,
            StageAll => Codicon::CheckAll,
            UnstageAll | DiscardAll | LfsPrune => Codicon::Discard,
            SkipCommit => Codicon::ArrowDown,
            AbortOperation => Codicon::Close,
            UndoStashApply => Codicon::Discard,
            BisectStart | BisectGood | BisectBad | BisectSkip | BisectStop | BisectShow => {
                Codicon::Search
            }
            Refresh => Codicon::Refresh,
            FindInGraph | FindInFile => Codicon::Search,
            SearchHistory => Codicon::Filter,
            ShowGraph => Codicon::GitCommit,
            ShowWorkingChanges => Codicon::Edit,
            ToggleSidebar => Codicon::LayoutSidebarLeft,
            ToggleInspector => Codicon::LayoutSidebarRight,
            ToggleConsole | ToggleHexDiff => Codicon::Code,
            ToggleTerminal | OpenInTerminal => Codicon::Terminal,
            ToggleWordWrap => Codicon::WordWrap,
            ToggleBlame => Codicon::Blame,
            ToggleMarkdownPreview => Codicon::Eye,
            ZoomIn => Codicon::Plus,
            ZoomOut => Codicon::Minus,
            ActualSize => Codicon::Search,
            PlayStartupAnimation => Codicon::Eye,
            Undo => Codicon::Undo,
            Redo => Codicon::Redo,
            OpenRepo | OpenRecent | OpenRecentHere | RevealInFileManager => Codicon::FolderOpen,
            OpenRecentInBackground | ToggleRepositoriesView => Codicon::Repo,
            MoveRepoToCategory => Codicon::Folder,
            CloneRepo | AddRemote | EditRemoteUrl => Codicon::Cloud,
            InitRepo => Codicon::Repo,
            OpenInEditor => Codicon::Edit,
            OpenSettings | OpenAiSettings | LfsOpenSettings | RerereToggle => Codicon::Settings,
            OpenIdentitySettings | OpenAccountsSettings => Codicon::Account,
            OpenSshSettings => Codicon::Lock,
            OpenConfirmationsSettings | OpenSubmodulesSettings => Codicon::Settings,
            OpenThemeSettings => Codicon::Eye,
            OpenShortcuts => Codicon::Keyboard,
            ClearPathFilter => Codicon::Filter,
            PruneRemotes => Codicon::RepoFetch,
            ToggleCommitSignoff | AiGenerateCommitMessage => Codicon::Edit,
            ToggleCommitGpgSign | ViewLfsLocks => Codicon::Lock,
            ManageLocallyIgnored | UnmuteAllBranches => Codicon::Eye,
            ClearAssumeUnchanged | ClearSkipWorktree | RefreshGitView | SyncAllSubmodules
            | UpdateAllSubmodules | RefreshPullRequests | RefreshCiStatus => Codicon::Refresh,
            ToggleCiStatus | TogglePullRequestsAutoLoad | ToggleAiAskBeforeSending => {
                Codicon::Check
            }
            TogglePullRequests => Codicon::GitFork,
            ToggleAi => Codicon::Edit,
            OpenExternalToolsSettings | OpenDiffSettings => Codicon::Settings,
            OpenGeneralSettings | OpenGraphSettings | OpenEditorSettings => Codicon::Settings,
            ToggleMermaidDiagrams => Codicon::ListTree,
            ToggleMaterialFileIcons => Codicon::File,
            OpenFileInDiffTool | OpenCommitInDiffTool | OpenComparisonInDiffTool => {
                Codicon::DiffSplit
            }
            EditFileShown | OpenFileShownInEditor => Codicon::Edit,
            OpenConflictInMergeTool
            | RestartConflicts
            | ResetMergeToolOutput
            | UseCurrentVersionOfConflict
            | UseIncomingVersionOfConflict
            | KeepBaseVersionOfConflict => Codicon::GitMerge,
            AddSubmodule | AddWorktree | PruneWorktrees | ExportArchive => Codicon::Folder,
            EditSubmodule | AddNestedAsSubmodule => Codicon::Stack,
            OpenSubmodule => Codicon::Repo,
            OpenNestedRepository => Codicon::Repo,
            DiscardSubmoduleChanges => Codicon::Discard,
            SyncSubmoduleUrl => Codicon::Refresh,
            DeleteSubmodule | DeinitSubmodule | RemoveWorktree => Codicon::Trash,
            OpenReflog | FindLostCommits => Codicon::History,
            OpenCompare => Codicon::GitCompare,
            ApplyPatch => Codicon::DiffUnified,
            ExportWorkingPatch | ExportLatestStashPatch => Codicon::DiffSplit,
            TakeFileFromBranch => Codicon::GitBranch,
            RestoreShownVersion => Codicon::History,
            SaveShownVersionAs => Codicon::File,
            CreatePullRequest | CheckoutPullRequest => Codicon::GitFork,
            LfsPull => Codicon::ArrowDown,
            NewTab => Codicon::Add,
            CloseRepoTab => Codicon::Close,
            NextRepoTab => Codicon::ChevronRight,
            PrevRepoTab => Codicon::ArrowLeft,
            SwitchRepoTab => Codicon::Repo,
            ChooseSparseFolders | DisableSparseCheckout => Codicon::ListTree,
            FetchFullHistory => Codicon::RepoFetch,
            WriteCommitGraph | StartMaintenance => Codicon::Refresh,
            OpenLargeRepoSettings => Codicon::Settings,
            ToggleFirstParent => Codicon::GitMerge,
            ShowGraphFromCommit | ShowWholeGraph => Codicon::GitCommit,
            SearchCode => Codicon::Search,
            ShowLineHistory => Codicon::History,
            RangeDiffPrevious | RangeDiffUpstream => Codicon::GitCompare,
            CheckForUpdates => Codicon::ArrowUp,
            PerformanceReport => Codicon::Info,
            RetryReadingSettings => Codicon::Refresh,
            ImportSettings => Codicon::Settings,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    OpenFile(String),
    ExecuteCommand(PaletteCommand),
    /// The second step of a command chose `value` ([`PickItem::value`]).
    Picked(PickKind, String),
}

/// A row of the command list: the command, and why it can't run now (dimmed) or whether it was
/// used lately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandRow {
    pub command: PaletteCommand,
    pub unavailable: Option<&'static str>,
    pub recent: bool,
}

/// How many commands the list remembers as used lately.
const RECENT_COMMANDS: usize = 5;

#[derive(Clone, Debug)]
pub struct CommandPaletteModal {
    pub is_open: bool,
    pub mode: PaletteMode,
    pub query: String,
    pub selected_index: usize,
    pub focus_input: bool,
    pub cached_files: Vec<String>,
    pub last_repo_root: String,
    pub matching_commands: Vec<CommandRow>,
    pub matching_files: Vec<String>,
    pub filter_dirty: bool,
    /// What the window holds now, filled by the app every frame the palette is open.
    pub context: PaletteContext,
    /// The commands run from the palette lately, the last first.
    pub recent: Vec<PaletteCommand>,
    /// The second step: what it picks, its prompt and its rows.
    pub pick_kind: Option<PickKind>,
    pub pick_title: String,
    pub pick_items: Vec<PickItem>,
    pub matching_picks: Vec<usize>,
    /// Why the command chosen can't run, said in the footer.
    pub notice: Option<&'static str>,
    last_query: String,
    /// The pattern of the last file search and every file it matched (indices into
    /// `cached_files`): a longer pattern that starts with it only searches those.
    file_candidates: Option<(String, Vec<usize>)>,
    /// The repository's files being listed on a thread, for `last_repo_root`.
    files_rx: Option<crossbeam_channel::Receiver<(String, Vec<String>)>>,
    /// The repository the palette was opened on, whose files it lists the first time it
    /// searches them in that opening (Ctrl+P, or the `>` of Ctrl+Shift+P taken away); empty once
    /// they are listed, or with no repository.
    files_unlisted: String,
    /// The row and row count the list was last scrolled for, and its scroll offset and
    /// height last frame: the list draws only the rows in view, so a row the arrow keys moved
    /// out of it is brought back from these.
    revealed: Option<(usize, usize)>,
    list_view: (f32, f32),
}

impl Default for CommandPaletteModal {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandPaletteModal {
    pub fn new() -> Self {
        Self {
            is_open: false,
            mode: PaletteMode::Files,
            query: String::new(),
            selected_index: 0,
            focus_input: false,
            cached_files: Vec::new(),
            last_repo_root: String::new(),
            matching_commands: Vec::new(),
            matching_files: Vec::new(),
            filter_dirty: true,
            context: PaletteContext::default(),
            recent: Vec::new(),
            pick_kind: None,
            pick_title: String::new(),
            pick_items: Vec::new(),
            matching_picks: Vec::new(),
            notice: None,
            last_query: String::new(),
            file_candidates: None,
            files_rx: None,
            files_unlisted: String::new(),
            revealed: None,
            list_view: (0.0, 0.0),
        }
    }

    pub fn open(&mut self, mode: PaletteMode, repo_root: &str) {
        self.files_unlisted = if mode == PaletteMode::Pick {
            String::new()
        } else {
            repo_root.to_string()
        };
        if mode == PaletteMode::Files {
            self.list_files();
        }
        self.mode = mode;
        match mode {
            PaletteMode::Files | PaletteMode::Pick => self.query.clear(),
            PaletteMode::Commands => self.query = "> ".to_string(),
        }
        self.reset_list();
        self.is_open = true;
    }

    /// Lists the files of the repository the palette was opened on, once per opening: at the
    /// opening of Ctrl+P, or when the `>` of Ctrl+Shift+P is taken away (the list of the last
    /// Ctrl+P was searched then, or none in a repository where it never opened: the release
    /// review's follow-up of 2026-12-06). Listed again at every opening, so files added since are
    /// found, and on a thread: a repository of 80 000 files takes 37 ms here, far more under an
    /// antivirus. The list of the last opening is searched meanwhile.
    fn list_files(&mut self) {
        let repo_root = std::mem::take(&mut self.files_unlisted);
        if repo_root.is_empty() {
            return;
        }
        if self.last_repo_root != repo_root {
            self.cached_files.clear();
            self.file_candidates = None;
            self.last_repo_root = repo_root.clone();
        }
        let (tx, rx) = crossbeam_channel::bounded(1);
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-palette-files".into())
            .spawn(move || {
                let files = ctrlgit_core::ops::get_repo_files(&repo_root).unwrap_or_default();
                let _ = tx.send((repo_root, files));
            });
        self.files_rx = spawned.is_ok().then_some(rx);
    }

    /// Opens the second step of a command: `title` above the field, `items` to pick from.
    pub fn open_pick(&mut self, kind: PickKind, title: impl Into<String>, items: Vec<PickItem>) {
        self.pick_kind = Some(kind);
        self.pick_title = title.into();
        self.pick_items = items;
        self.open(PaletteMode::Pick, "");
    }

    fn reset_list(&mut self) {
        self.last_query = self.query.clone();
        self.filter_dirty = true;
        self.selected_index = 0;
        self.revealed = None;
        self.focus_input = true;
        self.notice = None;
    }

    /// The window as it is now: a change lists the commands again.
    pub fn set_context(&mut self, context: PaletteContext) {
        if self.context != context {
            self.context = context;
            self.filter_dirty = true;
        }
    }

    /// Whether the repository's files are still being listed.
    pub fn files_loading(&self) -> bool {
        self.files_rx.is_some()
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.files_rx = None;
        self.files_unlisted.clear();
        self.query.clear();
        self.last_query.clear();
        self.matching_commands.clear();
        self.matching_files.clear();
        self.matching_picks.clear();
        self.pick_kind = None;
        self.pick_items.clear();
        self.notice = None;
        self.filter_dirty = true;
        self.selected_index = 0;
    }

    /// Remembers `command` as the last used: the list starts with it next time.
    fn used(&mut self, command: PaletteCommand) {
        self.recent.retain(|c| *c != command);
        self.recent.insert(0, command);
        self.recent.truncate(RECENT_COMMANDS);
    }

    /// The command rows for `pattern`: with nothing typed, what can run now, the commands used
    /// lately first, then what can't, dimmed with its reason (a repository with no remote still
    /// shows Push, and why: interface review of 0.33, C5); with a search, the matches that can
    /// run, then those that can't, dimmed.
    fn command_rows(&self, pattern: &str) -> Vec<CommandRow> {
        let context = &self.context;
        let row = |command: PaletteCommand| CommandRow {
            command,
            unavailable: command.unavailable(context),
            recent: self.recent.contains(&command),
        };
        if pattern.is_empty() {
            let recent = self.recent.iter().copied().map(row);
            let others = PaletteCommand::ALL
                .iter()
                .copied()
                .filter(|command| !self.recent.contains(command))
                .map(row);
            let (mut rows, dimmed): (Vec<_>, Vec<_>) = recent
                .chain(others)
                .partition(|row| row.unavailable.is_none());
            rows.extend(dimmed);
            return rows;
        }
        // Found by what is listed ("continue drop"), and by the general title ("rebase") with
        // the better of the two scores: each ranked as its own title is.
        let listed: Vec<(PaletteCommand, std::borrow::Cow<'static, str>)> = PaletteCommand::ALL
            .iter()
            .map(|&command| (command, command.title_in(context)))
            .collect();
        let mut scored: Vec<(i32, PaletteCommand, std::borrow::Cow<'static, str>)> =
            ctrlgit_core::fuzzy_search(&listed, pattern, |(_, title)| title.as_ref())
                .into_iter()
                .map(|(score, (command, title))| (score, *command, title.clone()))
                .collect();
        let renamed: Vec<(PaletteCommand, std::borrow::Cow<'static, str>)> = listed
            .into_iter()
            .filter(|(command, title)| title.as_ref() != command.title())
            .collect();
        for (score, (command, title)) in
            ctrlgit_core::fuzzy_search(&renamed, pattern, |(command, _)| command.title())
        {
            match scored.iter_mut().find(|(_, found, _)| found == command) {
                Some(found) => found.0 = found.0.max(score),
                None => scored.push((score, *command, title.clone())),
            }
        }
        // And by the other words of `search_words` ("switch", "mute"), which the titles left: one
        // of its phrases typed whole ranks as high as the best title found, since it is the
        // command's old name; a part of one ranks below every title found.
        let best = scored.iter().map(|(score, _, _)| *score).max().unwrap_or(0);
        let lowest = scored.iter().map(|(score, _, _)| *score).min();
        let typed = pattern.trim().to_lowercase();
        let worded: Vec<(PaletteCommand, std::borrow::Cow<'static, str>)> = PaletteCommand::ALL
            .iter()
            .filter(|command| !command.search_words().is_empty())
            .map(|&command| (command, command.title_in(context)))
            .collect();
        for (score, (command, title)) in
            ctrlgit_core::fuzzy_search(&worded, pattern, |(command, _)| command.search_words())
        {
            // A part of them ranks below every title the words matched: "view" finds the View
            // commands first, *Manage LFS Locks* after them; "merge" the merge commands, the
            // pull request ones after them.
            let score = if command.is_an_old_name(&typed) {
                score.max(best)
            } else if let Some(lowest) = lowest {
                score.min(lowest - 1)
            } else {
                score
            };
            match scored.iter_mut().find(|(_, found, _)| found == command) {
                Some(found) => found.0 = found.0.max(score),
                None => scored.push((score, *command, title.clone())),
            }
        }
        scored.sort_by(|(score_a, _, title_a), (score_b, _, title_b)| {
            score_b.cmp(score_a).then_with(|| title_a.cmp(title_b))
        });
        let matches: Vec<CommandRow> = scored
            .into_iter()
            .map(|(_, command, _)| row(command))
            .collect();
        let (mut rows, dimmed): (Vec<_>, Vec<_>) = matches
            .into_iter()
            .partition(|row| row.unavailable.is_none());
        rows.extend(dimmed);
        rows
    }

    fn total_items(&self) -> usize {
        match self.mode {
            PaletteMode::Pick => self.matching_picks.len(),
            _ if self.query.starts_with('>') => self.matching_commands.len(),
            _ => self.matching_files.len(),
        }
    }

    /// The action of row `index`, or `None` for a command that can't run now (its reason goes
    /// to the footer).
    fn choose(&mut self, index: usize) -> Option<PaletteAction> {
        if self.mode == PaletteMode::Pick {
            let item = self.pick_items.get(*self.matching_picks.get(index)?)?;
            return Some(PaletteAction::Picked(self.pick_kind?, item.value.clone()));
        }
        if self.query.starts_with('>') {
            let row = *self.matching_commands.get(index)?;
            if let Some(reason) = row.unavailable {
                self.notice = Some(reason);
                return None;
            }
            self.used(row.command);
            return Some(PaletteAction::ExecuteCommand(row.command));
        }
        self.matching_files
            .get(index)
            .cloned()
            .map(PaletteAction::OpenFile)
    }

    /// Renders the command palette window and returns an action if the user picked one.
    pub fn render(&mut self, ctx: &egui::Context) -> Option<PaletteAction> {
        if !self.is_open {
            return None;
        }

        // The `>` of Ctrl+Shift+P taken away: the files are searched, listed as Ctrl+P lists them.
        if self.mode != PaletteMode::Pick
            && !self.query.starts_with('>')
            && !self.files_unlisted.is_empty()
        {
            self.list_files();
        }
        if let Some(rx) = &self.files_rx {
            match rx.try_recv() {
                Ok((root, files)) => {
                    if root == self.last_repo_root {
                        self.cached_files = files;
                        self.filter_dirty = true;
                        // The candidates of the last search are indices into the list before:
                        // a search of the `>` (commands) takes `filter_dirty` while the list
                        // arrives, and the next file search would narrow those instead of the
                        // new list (the release review of 2026-12-07, minor 25).
                        self.file_candidates = None;
                    }
                    self.files_rx = None;
                }
                Err(crossbeam_channel::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(30));
                }
                Err(crossbeam_channel::TryRecvError::Disconnected) => self.files_rx = None,
            }
        }

        let is_pick = self.mode == PaletteMode::Pick;
        // Determine effective mode based on query prefix
        let is_commands_mode = !is_pick && self.query.starts_with('>');
        let effective_pattern = if is_commands_mode {
            self.query.trim_start_matches('>').trim().to_string()
        } else {
            self.query.trim().to_string()
        };

        // Recompute fuzzy search only when query changes or filter is dirty (avoids per-frame CPU burn)
        if self.query != self.last_query || self.filter_dirty {
            if self.query != self.last_query {
                self.selected_index = 0;
                self.notice = None;
            }
            self.last_query = self.query.clone();
            if is_pick {
                let indices: Vec<usize> = (0..self.pick_items.len()).collect();
                let items = &self.pick_items;
                self.matching_picks =
                    ctrlgit_core::fuzzy_search(&indices, &effective_pattern, |&index| {
                        items[index].label.as_str()
                    })
                    .into_iter()
                    .map(|(_, &index)| index)
                    .collect();
            } else if is_commands_mode {
                self.matching_commands = self.command_rows(&effective_pattern);
                self.matching_files.clear();
            } else {
                let candidates = self
                    .file_candidates
                    .take()
                    .filter(|(previous, _)| {
                        !self.filter_dirty
                            && !previous.is_empty()
                            && effective_pattern.starts_with(previous.as_str())
                    })
                    .map(|(_, matched)| matched);
                let (shown, matched) =
                    search_files(&self.cached_files, candidates, &effective_pattern);
                self.matching_files = shown;
                self.file_candidates = Some((effective_pattern.clone(), matched));
                self.matching_commands.clear();
            }
            self.filter_dirty = false;
        }

        let total_items = self.total_items();

        if total_items > 0 {
            self.selected_index = self.selected_index.min(total_items - 1);
        } else {
            self.selected_index = 0;
        }

        // Keyboard handling
        // Taken from the input before the search box sees them: there ↑ and Page Up moved the
        // caret before "> ", and what was typed next searched files (the targeted review of
        // 0.33, minor 25), with any modifier held: Ctrl+↑ (⌘↑) moves the caret to the start too.
        let take = |key: Key| {
            ctx.input_mut(|i| {
                let before = i.events.len();
                i.events.retain(|event| {
                    !matches!(event, egui::Event::Key { key: k, pressed: true, .. } if *k == key)
                });
                i.events.len() != before
            })
        };
        let key_up = take(Key::ArrowUp);
        let key_down = take(Key::ArrowDown);
        let key_page_up = take(Key::PageUp);
        let key_page_down = take(Key::PageDown);
        let key_enter = ctx.input(|i| i.key_pressed(Key::Enter));
        let key_escape = ctx.input(|i| i.key_pressed(Key::Escape));

        if key_escape {
            self.close();
            return None;
        }

        if key_down && total_items > 0 {
            self.selected_index = (self.selected_index + 1).min(total_items - 1);
        }
        if key_up {
            self.selected_index = self.selected_index.saturating_sub(1);
        }
        if key_page_down && total_items > 0 {
            self.selected_index = (self.selected_index + 10).min(total_items - 1);
        }
        if key_page_up {
            self.selected_index = self.selected_index.saturating_sub(10);
        }

        if key_enter && total_items > 0 && self.selected_index < total_items {
            let action = self.choose(self.selected_index);
            if action.is_some() {
                self.close();
            }
            return action;
        }

        let mut clicked_row = None;
        let screen_rect = ctx.viewport_rect();
        let modal_w = (screen_rect.width() * 0.52)
            .clamp(480.0, 680.0)
            .min(screen_rect.width() - 24.0);

        egui::Window::new("##command_palette_modal")
            .id(egui::Id::unique("command_palette_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 50.0))
            .min_width(modal_w)
            .max_width(modal_w)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_width(modal_w - 2.0 * ui.spacing().window_margin.leftf());
                ui.add_space(4.0);

                if is_pick {
                    ui.label(
                        RichText::new(&self.pick_title)
                            .font(font_small())
                            .color(text_muted()),
                    );
                    ui.add_space(2.0);
                }

                // Top search box
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    paint_codicon(ui.painter(), icon_rect, Codicon::Search, text_muted());

                    let hint = if is_pick {
                        "Type to filter…"
                    } else if is_commands_mode {
                        "Type a command to run…"
                    } else {
                        "Type a file name to open… (type > for commands)"
                    };

                    let edit = egui::TextEdit::singleline(&mut self.query)
                        .id(egui::Id::unique("command_palette_input"))
                        .hint_text(RichText::new(hint).color(text_muted()))
                        .desired_width(ui.available_width());

                    let response = ui.add(edit);
                    if self.focus_input {
                        response.request_focus();
                        // The caret after the query: egui keeps the field's caret between
                        // openings, and after a pick (an empty query) it stood before the "> "
                        // of the next Ctrl+Shift+P, so what was typed searched files.
                        let mut state =
                            egui::TextEdit::load_state(ui.ctx(), response.id).unwrap_or_default();
                        let end = egui::text::CCursor::new(self.query.chars().count());
                        state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::one(end)));
                        state.store(ui.ctx(), response.id);
                        self.focus_input = false;
                    }
                });

                ui.add_space(4.0);
                ui.separator();

                // Results list
                if total_items == 0 {
                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        let empty = if !is_commands_mode && !is_pick && self.files_rx.is_some() {
                            "Loading files…"
                        } else if is_pick && self.pick_items.is_empty() {
                            "Nothing to choose from"
                        } else {
                            "No matching results"
                        };
                        ui.label(RichText::new(empty).color(text_muted()));
                    });
                    ui.add_space(12.0);
                } else {
                    let mut area = egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .auto_shrink([false, false]);
                    let wanted = (self.selected_index, total_items);
                    if self.revealed != Some(wanted) {
                        self.revealed = Some(wanted);
                        let (offset, view_h) = self.list_view;
                        let pitch = ui_px(28.0) + ui.spacing().item_spacing.y;
                        if let Some(offset) = crate::inspector::panel_kit::reveal_row_offset(
                            self.selected_index,
                            pitch,
                            offset,
                            view_h,
                        ) {
                            area = area.vertical_scroll_offset(offset);
                        }
                    }
                    let shown = area.show_rows(ui, ui_px(28.0), total_items, |ui, row_range| {
                        let available_w = ui.available_width();
                        let row_h = ui_px(28.0);
                        for idx in row_range {
                            let is_selected = idx == self.selected_index;
                            let (row_rect, row_resp) =
                                ui.allocate_exact_size(vec2(available_w, row_h), Sense::click());
                            // Painted rows, named for a screen reader: what the row runs or opens.
                            let name: std::borrow::Cow<str> = if is_pick {
                                self.pick_items[self.matching_picks[idx]]
                                    .label
                                    .as_str()
                                    .into()
                            } else if is_commands_mode {
                                self.matching_commands[idx].command.title_in(&self.context)
                            } else {
                                self.matching_files[idx].as_str().into()
                            };
                            let row_resp = crate::icons::accessible(
                                row_resp,
                                egui::Role::Button,
                                Some(is_selected),
                                &name,
                            );
                            paint_row_bg(ui.painter(), row_rect, is_selected, row_resp.hovered());
                            if row_resp.clicked() {
                                clicked_row = Some(idx);
                            }
                            let icon_rect = Rect::from_center_size(
                                pos2(row_rect.left() + 6.0 + ui_px(7.0), row_rect.center().y),
                                vec2(ui_px(14.0), ui_px(14.0)),
                            );
                            let icon_color = if is_selected {
                                text_primary()
                            } else {
                                text_muted()
                            };
                            if is_pick {
                                let item = &self.pick_items[self.matching_picks[idx]];
                                let icon = match self.pick_kind {
                                    Some(
                                        PickKind::OpenRecent
                                        | PickKind::OpenRecentHere
                                        | PickKind::OpenRecentInBackground,
                                    ) => Codicon::Repo,
                                    Some(PickKind::MoveToCategory) => Codicon::Folder,
                                    Some(PickKind::PreviousCommitMessage) => Codicon::History,
                                    Some(PickKind::CoAuthor) => Codicon::Account,
                                    _ => Codicon::GitBranch,
                                };
                                paint_codicon(ui.painter(), icon_rect, icon, icon_color);
                                paint_name_and_detail(ui, row_rect, &item.label, &item.detail);
                            } else if is_commands_mode {
                                let row = self.matching_commands[idx];
                                paint_command_row(
                                    ui,
                                    row_rect,
                                    icon_rect,
                                    row,
                                    &row.command.title_in(&self.context),
                                    row.command.state(&self.context),
                                    is_selected,
                                );
                            } else {
                                let file_path = &self.matching_files[idx];
                                crate::inspector::file_tree::paint_file_icon(
                                    ui.painter(),
                                    icon_rect,
                                    file_path,
                                );
                                // Split into basename and directory
                                let path_obj = Path::new(file_path);
                                let basename = path_obj
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or(file_path);
                                let dir = path_obj
                                    .parent()
                                    .and_then(|p| p.to_str())
                                    .filter(|d| !d.is_empty())
                                    .unwrap_or("");
                                paint_name_and_detail(ui, row_rect, basename, dir);
                            }
                        }
                    });
                    self.list_view = (shown.state.clamped_offset().y, shown.inner_rect.height());
                }

                // Footer
                ui.add_space(2.0);
                ui.separator();
                // The count first, at the right; the reason or the keys get the rest, cut with
                // "…" and whole on hover (interface review 0.33, C2: a long reason could cover
                // the count, at a size of its own).
                let unavailable = if is_commands_mode {
                    self.matching_commands
                        .iter()
                        .filter(|row| row.unavailable.is_some())
                        .count()
                } else {
                    0
                };
                let count_str = footer_count(is_pick, is_commands_mode, total_items, unavailable);
                // The reason of the row selected that can't run, which its row may have no room
                // for, before Enter tries it.
                let selected_reason = if is_commands_mode {
                    self.matching_commands
                        .get(self.selected_index)
                        .and_then(|row| row.unavailable)
                } else {
                    None
                };
                ui.horizontal(|ui| {
                    let (text, color) = match (self.notice, selected_reason) {
                        (Some(reason), _) => (reason, crate::theme::warning()),
                        (None, Some(reason)) => (reason, crate::theme::text_secondary()),
                        (None, None) if is_pick => {
                            ("↑↓ navigate · ↵ select · Esc close", text_dim())
                        }
                        (None, None) => (
                            "↑↓ navigate · ↵ select · Esc close · > commands",
                            text_dim(),
                        ),
                    };
                    let count_w = crate::fit::text_width(ui, &count_str, font_small());
                    let room = (ui.available_width() - count_w - 12.0).max(0.0);
                    let galley = crate::fit::elided(ui, text, font_small(), color, room);
                    let cut =
                        galley.size().x + 0.5 < crate::fit::text_width(ui, text, font_small());
                    let label = ui.add(egui::Label::new(galley));
                    if cut {
                        label.on_hover_text(text);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(count_str)
                                .font(font_small())
                                .color(text_dim()),
                        );
                    });
                });
            });

        let chosen_action = clicked_row.and_then(|row| {
            self.selected_index = row;
            self.choose(row)
        });
        if chosen_action.is_some() {
            self.close();
        }

        chosen_action
    }
}

/// A row's name, and after it a dimmed detail (a file's folder, a branch's remote).
fn paint_name_and_detail(ui: &egui::Ui, row_rect: Rect, name: &str, detail: &str) {
    let galley_name = ui
        .painter()
        .layout_no_wrap(name.to_string(), font_body(), text_primary());
    let name_size = galley_name.size();
    let text_pos = pos2(
        row_rect.left() + ui_px(28.0),
        row_rect.center().y - name_size.y * 0.5,
    );
    ui.painter().galley(text_pos, galley_name, Color32::WHITE);
    if !detail.is_empty() {
        ui.painter().text(
            pos2(text_pos.x + name_size.x + 8.0, row_rect.center().y),
            egui::Align2::LEFT_CENTER,
            detail,
            font_small(),
            text_muted(),
        );
    }
}

/// A command's row: its icon and title, then on the right why it can't run now, or its state
/// (On / Off), its shortcut and "recently used".
fn paint_command_row(
    ui: &egui::Ui,
    row_rect: Rect,
    icon_rect: Rect,
    row: CommandRow,
    title: &str,
    state: Option<bool>,
    is_selected: bool,
) {
    let dimmed = row.unavailable.is_some();
    let icon_color = if dimmed {
        text_dim()
    } else if is_selected {
        text_primary()
    } else {
        text_muted()
    };
    paint_codicon(ui.painter(), icon_rect, row.command.icon(), icon_color);
    // The right side first (the reason, the state, the shortcut), then the title in the room
    // left: both shortened with "…" in a narrow window, never drawn over each other.
    let title_left = row_rect.left() + ui_px(28.0);
    let right = std::cell::Cell::new(row_rect.right() - 8.0);
    let paint_right = |text: &str, color: Color32, max_width: f32| {
        let galley = crate::fit::elided(ui, text, font_small(), color, max_width);
        let left = right.get() - galley.size().x;
        ui.painter().galley(
            pos2(left, row_rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        right.set(left - 10.0);
    };
    let half = (row_rect.width() / 2.0).max(60.0);
    // The title and the shortcut before the reason (interface review 0.33, C2): a long reason
    // cut the title to "Git: Fast-forward Branc…"; the reason takes the room the whole title
    // leaves, and the footer says it whole when the row is chosen.
    if let Some(shortcut) = row.command.shortcut() {
        paint_right(
            &shortcut.label(),
            if dimmed { text_dim() } else { text_muted() },
            half,
        );
    }
    if let Some(reason) = row.unavailable {
        let title_w = crate::fit::text_width(ui, title, font_body());
        let room = right.get() - title_left - title_w - 16.0;
        if room >= ui_px(48.0) {
            paint_right(reason, text_dim(), room);
        }
    } else {
        if let Some(on) = state {
            paint_right(
                if on { "On" } else { "Off" },
                if on { success() } else { text_muted() },
                half,
            );
        }
        if row.recent {
            paint_right("recently used", text_dim(), half);
        }
    }
    crate::fit::paint_elided(
        ui.painter(),
        pos2(title_left, row_rect.center().y),
        egui::Align::Min,
        title,
        font_body(),
        match row.command {
            _ if dimmed => text_dim(),
            // It replaces commits on the remote, as its button's color says.
            PaletteCommand::ForcePush => crate::theme::warning(),
            _ => text_primary(),
        },
        right.get() - title_left,
    );
}

/// The footer's count: "1 command", "12 commands, 3 can't run now", "1 item", "40 files".
fn footer_count(is_pick: bool, is_commands: bool, total: usize, unavailable: usize) -> String {
    let (one, many) = if is_pick {
        ("item", "items")
    } else if is_commands {
        ("command", "commands")
    } else {
        ("file", "files")
    };
    let counted = format!("{total} {}", if total == 1 { one } else { many });
    if unavailable == 0 {
        counted
    } else {
        format!("{counted}, {unavailable} can't run now")
    }
}

/// The best 150 files for `pattern`, and every file it matches. `candidates` are the files a
/// shorter start of `pattern` matched: a file `pattern` matches is among them (it holds the
/// shorter pattern's characters in the same order), so typing one more letter searches what
/// is left instead of every file of a large repository again (docs/reviews/CODE_REVIEW_2026-11.md, 6.5).
fn search_files(
    files: &[String],
    candidates: Option<Vec<usize>>,
    pattern: &str,
) -> (Vec<String>, Vec<usize>) {
    if pattern.is_empty() {
        let shown = files.iter().take(150).cloned().collect();
        return (shown, (0..files.len()).collect());
    }
    let candidates = candidates.unwrap_or_else(|| (0..files.len()).collect());
    let mut scored: Vec<(i32, usize)> = candidates
        .into_iter()
        .filter_map(|index| {
            let file = files.get(index)?;
            ctrlgit_core::fuzzy::fuzzy_match(pattern, file).map(|score| (score, index))
        })
        .collect();
    // As `fuzzy_search`: the best score first, then by name. Only the 150 shown are sorted.
    let order = |(score_a, a): &(i32, usize), (score_b, b): &(i32, usize)| {
        score_b.cmp(score_a).then_with(|| files[*a].cmp(&files[*b]))
    };
    if scored.len() > 150 {
        scored.select_nth_unstable_by(150, order);
    }
    let best = scored.len().min(150);
    scored[..best].sort_by(order);
    let shown = scored
        .iter()
        .take(150)
        .map(|(_, index)| files[*index].clone())
        .collect();
    (shown, scored.into_iter().map(|(_, index)| index).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, RawInput};

    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn app_command_palette__the_footer_counts_in_the_singular_and_says_what_cant_run() {
        assert_eq!(super::footer_count(false, true, 1, 0), "1 command");
        assert_eq!(
            super::footer_count(false, true, 12, 3),
            "12 commands, 3 can't run now"
        );
        assert_eq!(super::footer_count(true, false, 1, 0), "1 item");
        assert_eq!(super::footer_count(false, false, 40, 0), "40 files");
    }

    /// The palette's groups follow the menus, a hook's reason names the command as the palette
    /// lists it, Range-Diff says why with an upstream gone, and the bin is the system's word
    /// (interface review 0.33, C8).
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn app_command_palette__groups_follow_the_menus_and_reasons_name_what_is_listed() {
        assert!(
            PaletteCommand::RevealInFileManager
                .title()
                .starts_with("Repository: ")
        );
        assert!(
            PaletteCommand::OpenInTerminal
                .title()
                .starts_with("Repository: ")
        );
        assert!(
            PaletteCommand::OpenInEditor
                .title()
                .starts_with("Repository: ")
        );
        assert_eq!(
            PaletteCommand::OpenSettings.title(),
            "Preferences: Toggle Settings"
        );
        assert!(
            PaletteCommand::LfsOpenSettings
                .title()
                .starts_with("Preferences: ")
        );
        // The bin is on General since the interface review's D2 (0.33).
        assert!(
            PaletteCommand::OpenGeneralSettings
                .title()
                .contains(ctrlgit_core::trash::bin_name())
        );

        let mut stopped = PaletteContext {
            has_repo: true,
            has_commits: true,
            on_branch: true,
            hook_retry: Some("Push without hooks"),
            ..Default::default()
        };
        let listed = PaletteCommand::RetryWithoutHooks.title_in(&stopped);
        let reason = PaletteCommand::ContinueWithoutHooks
            .unavailable(&stopped)
            .expect("nothing in progress");
        assert!(reason.contains(listed.as_ref()), "{reason} names {listed}");

        stopped.has_upstream = true;
        stopped.upstream_gone = true;
        assert!(
            PaletteCommand::RangeDiffUpstream
                .unavailable(&stopped)
                .is_some_and(|why| why.contains("gone"))
        );
    }

    /// A context where every command can run.
    fn everything() -> PaletteContext {
        PaletteContext {
            perf_report_blocked: None,
            has_repo: true,
            file_shown: true,
            find_in_view: true,
            version_shown: true,
            other_refs: true,
            ci_status: true,
            has_commits: true,
            on_branch: true,
            has_remotes: true,
            forge_remote: true,
            local_branches: 3,
            behind_upstream: true,
            has_staged: true,
            has_unstaged: true,
            has_stashes: true,
            has_tags: true,
            has_submodules: true,
            changed_submodules: true,
            checked_out_submodules: true,
            nested_repositories: true,
            drifting_submodules: true,
            removable_worktrees: true,
            unread: Vec::new(),
            operation: Some("rebase".to_string()),
            stash_off: false,
            step_applied: false,
            rebase_half_made: false,
            rebase_as: Default::default(),
            has_conflicts: false,
            conflicts_restartable: true,
            open_conflict_sides: true,
            open_conflict_base: true,
            merge_output: Some(true),
            conflict_job: None,
            stash_apply_undoable: false,
            has_hooks: true,
            hook_retry: Some("Retry without any hooks"),
            git_busy: false,
            bisecting: false,
            bisect_off: false,
            redo_available: true,
            repo_tabs: 2,
            has_recent_repos: true,
            settings_unread: true,
            recent_not_in_tabs: true,
            repositories_view: true,
            other_categories: true,
            path_filter: true,
            anything_hidden: true,
            diff_shown: true,
            image_shown: false,
            editor_available: true,
            signoff: false,
            sign_commits: false,
            word_wrap: false,
            markdown_file: true,
            markdown_preview: false,
            mermaid_diagrams: true,
            sparse_checkout: true,
            shallow: true,
            maintenance_on: false,
            maintenance_unavailable: None,
            has_remote_branches: true,
            has_upstream: true,
            upstream_gone: false,
            no_new_tab: None,
            file_open: false,
            conflict_preview_unavailable: None,
            has_message_history: true,
            first_parent: false,
            from_a_commit: true,
            line_history: None,
            blame_unavailable: None,
            blame_shown: false,
            selected_commits: 2,
            worktree_selected: false,
            selection_off_branch: false,
            pull_requests: true,
            pull_requests_auto: true,
            ai_enabled: true,
            ai_ask: true,
            material_file_icons: true,
            ai_commit_off: None,
            diff_tool_file: true,
            commit_shown: true,
            diff_tool_missing: false,
            diff_tool_no_folders: false,
            compare_shown: true,
            working_file_shown: true,
            merge_tool_missing: false,
            lfs_unread: false,
            lfs_installed: true,
            uses_lfs: true,
        }
    }

    /// The Git LFS commands say why they can't run before git refuses: without `git-lfs`, and
    /// in a repository that does not use it (interface review 0.33, X15).
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn lfs_pull__the_palette_says_why_the_lfs_commands_cant_run() {
        let lfs = [
            PaletteCommand::ViewLfsLocks,
            PaletteCommand::LfsPrune,
            PaletteCommand::LfsPull,
            PaletteCommand::LfsFetchAll,
        ];
        let context = everything();
        for command in lfs {
            assert_eq!(command.unavailable(&context), None, "{command:?}");
        }
        let missing = PaletteContext {
            lfs_installed: false,
            uses_lfs: false,
            ..everything()
        };
        let unused = PaletteContext {
            uses_lfs: false,
            ..everything()
        };
        let unread = PaletteContext {
            lfs_unread: true,
            ..missing.clone()
        };
        for command in lfs {
            assert!(
                command
                    .unavailable(&unread)
                    .is_some_and(|why| why.starts_with("Reading whether")),
                "{command:?}"
            );
            assert!(
                command
                    .unavailable(&missing)
                    .is_some_and(|why| why.starts_with("Git LFS is not installed")),
                "{command:?}"
            );
            assert!(
                command
                    .unavailable(&unused)
                    .is_some_and(|why| why.contains("does not use Git LFS")),
                "{command:?}"
            );
        }
        assert_eq!(PaletteCommand::LfsOpenSettings.unavailable(&missing), None);
    }

    /// The targeted review of 0.33, minor 16: at a stop of `git am` the palette's Skip speaks of
    /// a patch, as the dialog it opens (*Skip Patch*).
    #[test]
    #[allow(non_snake_case)] // Named after its card (R11.1).
    fn operation_skip__a_patch_of_git_am_is_skipped_as_a_patch() {
        let context = PaletteContext {
            operation: Some("am".into()),
            ..Default::default()
        };
        assert_eq!(
            PaletteCommand::SkipCommit.title_in(&context),
            "Git: Skip Patch…"
        );
    }

    #[test]
    fn the_commands_that_finish_an_operation_name_it() {
        let mut context = everything();
        context.operation = Some("rebase".into());
        assert_eq!(
            PaletteCommand::ContinueOperation.title_in(&context),
            "Git: Continue Rebase"
        );
        context.rebase_as = crate::inspector::operation_panel::RebaseAs::Drop;
        assert_eq!(
            PaletteCommand::ContinueOperation.title_in(&context),
            "Git: Continue Drop"
        );
        assert_eq!(
            PaletteCommand::AbortOperation.title_in(&context),
            "Git: Abort Drop…"
        );
        assert_eq!(
            PaletteCommand::SkipCommit.title_in(&context),
            "Git: Skip the Commit the Drop Stopped At…"
        );
        // A cherry-pick of the graph is a rebase for git, named a cherry-pick (D27).
        context.rebase_as = crate::inspector::operation_panel::RebaseAs::CherryPick;
        assert_eq!(
            PaletteCommand::ContinueOperation.title_in(&context),
            "Git: Continue Cherry-pick"
        );
        assert_eq!(
            PaletteCommand::AbortOperation.title_in(&context),
            "Git: Abort Cherry-pick…"
        );
        context.operation = Some("am".into());
        assert_eq!(
            PaletteCommand::ContinueWithoutHooks.title_in(&context),
            "Git: Continue Patch Without Hooks"
        );
        // A merge is finished by a commit, as its panel says, and has no commit to skip.
        context.operation = Some("merge".into());
        context.rebase_as = crate::inspector::operation_panel::RebaseAs::Rebase;
        assert_eq!(
            PaletteCommand::ContinueOperation.title_in(&context),
            "Git: Commit and Merge"
        );
        assert_eq!(
            PaletteCommand::ContinueWithoutHooks.title_in(&context),
            "Git: Commit and Merge Without Hooks"
        );
        assert_eq!(
            PaletteCommand::SkipCommit.title_in(&context),
            PaletteCommand::SkipCommit.title()
        );
        assert_eq!(
            PaletteCommand::AbortOperation.title_in(&context),
            "Git: Abort Merge…"
        );
        context.operation = None;
        assert_eq!(
            PaletteCommand::ContinueOperation.title_in(&context),
            PaletteCommand::ContinueOperation.title()
        );
        assert_eq!(
            PaletteCommand::Fetch.title_in(&context),
            "Git: Fetch All Remotes"
        );
    }

    /// The old words of a renamed command still find it (interface review 0.33, B1): "switch"
    /// finds Check Out Branch, "mute" and "unmute" Show All Hidden, "view locked files" Manage
    /// LFS Locks; the titles say the names of the glossary.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn app_command_palette__the_old_words_of_a_renamed_command_find_it() {
        let mut palette = CommandPaletteModal::new();
        palette.set_context(PaletteContext {
            operation: None,
            ..everything()
        });
        let found = |pattern: &str, command: PaletteCommand| {
            let rows = palette.command_rows(pattern);
            let at = rows.iter().position(|row| row.command == command);
            assert!(
                at.is_some_and(|at| at < 3),
                "{pattern}: {:?}",
                rows.iter()
                    .take(5)
                    .map(|row| (row.command.title(), row.unavailable))
                    .collect::<Vec<_>>()
            );
            true
        };
        assert!(found("switch", PaletteCommand::SwitchBranch));
        assert!(found("unmute", PaletteCommand::UnmuteAllBranches));
        assert!(found("mute", PaletteCommand::UnmuteAllBranches));
        assert!(found("view locked files", PaletteCommand::ViewLfsLocks));
        // A part of an old name is not one: the words of a title still come first.
        let first = |pattern: &str| palette.command_rows(pattern)[0].command;
        assert_ne!(first("push"), PaletteCommand::ForcePush);
        assert_ne!(first("view"), PaletteCommand::ViewLfsLocks);
        assert_ne!(first("files"), PaletteCommand::ViewLfsLocks);
        assert_ne!(first("branch"), PaletteCommand::ForcePush);
        assert_ne!(first("to"), PaletteCommand::SwitchBranch);
        for command in PaletteCommand::ALL {
            let title = command.title().to_lowercase();
            assert!(
                !title.contains("switch to branch") && !title.contains("mute"),
                "{title}"
            );
        }
    }

    /// GitLab calls them merge requests, and its sidebar section and menus say so: the palette
    /// finds the pull request commands by that name too (account tests 0.33, phase 7).
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn pr_create__the_palette_finds_it_by_gitlabs_name() {
        let mut palette = CommandPaletteModal::new();
        palette.set_context(PaletteContext {
            operation: None,
            ..everything()
        });
        let first = |pattern: &str| palette.command_rows(pattern)[0].command;
        assert_eq!(
            first("create merge request"),
            PaletteCommand::CreatePullRequest
        );
        assert_eq!(
            first("check out merge request"),
            PaletteCommand::CheckoutPullRequest
        );
        assert_eq!(
            first("refresh merge requests"),
            PaletteCommand::RefreshPullRequests
        );
        assert_eq!(
            first("toggle merge requests"),
            PaletteCommand::TogglePullRequests
        );
        // The words of GitLab's own button, and the CI status of its requests (the targeted
        // review of 0.33, minor 13).
        assert_eq!(
            first("new merge request"),
            PaletteCommand::CreatePullRequest
        );
        assert_eq!(first("new pull request"), PaletteCommand::CreatePullRequest);
        assert_eq!(
            first("ci status merge requests"),
            PaletteCommand::ToggleCiStatus
        );
        // "merge" alone finds every command whose title says merge before these.
        let rows = palette.command_rows("merge");
        let at = |command: PaletteCommand| rows.iter().position(|row| row.command == command);
        let first_request = [
            PaletteCommand::CreatePullRequest,
            PaletteCommand::CheckoutPullRequest,
            PaletteCommand::RefreshPullRequests,
            PaletteCommand::TogglePullRequests,
        ]
        .into_iter()
        .filter_map(at)
        .min()
        .expect("the pull request commands are found by \"merge\"");
        for row in &rows[first_request..] {
            assert!(
                !row.command.title().to_lowercase().contains("merge") || row.unavailable.is_some(),
                "{} after the pull request commands",
                row.command.title()
            );
        }
    }

    /// A command renamed for the operation in progress is found by its new title as high as
    /// any title is, and still by its general one.
    #[test]
    fn a_renamed_command_ranks_by_what_is_listed() {
        let mut palette = CommandPaletteModal::new();
        let mut context = everything();
        context.operation = Some("rebase".into());
        context.rebase_as = crate::inspector::operation_panel::RebaseAs::Drop;
        palette.set_context(context);
        let at = |palette: &CommandPaletteModal, pattern: &str| {
            palette
                .command_rows(pattern)
                .iter()
                .position(|row| row.command == PaletteCommand::ContinueOperation)
        };
        assert_eq!(at(&palette, "continue drop"), Some(0));
        assert!(
            at(&palette, "drop").is_some_and(|at| at < 4),
            "{:?}",
            at(&palette, "drop")
        );
        assert!(at(&palette, "continue rebase").is_some_and(|at| at < 3));
    }

    /// Pull requests, the AI and the external tools turned off or missing: their commands say
    /// why, and those of Settings still run.
    #[test]
    fn switched_off_features_and_missing_tools_say_why() {
        let mut off = everything();
        off.pull_requests = false;
        off.ai_enabled = false;
        off.ai_commit_off = Some("AI is off: turn it on in Settings → AI Assistant");
        off.diff_tool_missing = true;
        off.merge_tool_missing = true;
        off.has_conflicts = true;
        for command in [
            PaletteCommand::CreatePullRequest,
            PaletteCommand::CheckoutPullRequest,
            PaletteCommand::RefreshPullRequests,
            PaletteCommand::TogglePullRequestsAutoLoad,
        ] {
            assert_eq!(
                command.unavailable(&off),
                Some(PULL_REQUESTS_OFF),
                "{command:?}"
            );
        }
        assert!(
            PaletteCommand::AiGenerateCommitMessage
                .unavailable(&off)
                .is_some_and(|why| why.starts_with("AI is off"))
        );
        for command in [
            PaletteCommand::OpenFileInDiffTool,
            PaletteCommand::OpenCommitInDiffTool,
            PaletteCommand::OpenConflictInMergeTool,
        ] {
            assert!(
                command
                    .unavailable(&off)
                    .is_some_and(|why| why.contains("Settings → External Tools")),
                "{command:?}"
            );
        }
        for command in [
            PaletteCommand::TogglePullRequests,
            PaletteCommand::ToggleAi,
            PaletteCommand::OpenExternalToolsSettings,
        ] {
            assert_eq!(command.unavailable(&off), None, "{command:?}");
        }
        assert_eq!(PaletteCommand::TogglePullRequests.state(&off), Some(false));
        assert_eq!(PaletteCommand::ToggleAi.state(&everything()), Some(true));
        let mut code = everything();
        code.diff_tool_no_folders = true;
        assert!(
            PaletteCommand::OpenCommitInDiffTool
                .unavailable(&code)
                .is_some()
        );
        assert_eq!(PaletteCommand::OpenFileInDiffTool.unavailable(&code), None);
    }

    fn key(key: Key) -> RawInput {
        RawInput {
            events: vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        }
    }

    /// The rules of `feature-completeness` for the palette: every command once in the list, a
    /// title with a known category and no other command's, and the window's shortcuts named
    /// by `crate::keys`.
    #[test]
    fn every_command_is_listed_once_with_a_category_and_its_own_title() {
        let mut titles = std::collections::HashSet::new();
        let mut listed = std::collections::HashSet::new();
        for command in PaletteCommand::ALL {
            assert!(listed.insert(*command), "{command:?} is listed twice");
            let title = command.title();
            assert!(
                TITLE_PREFIXES
                    .iter()
                    .any(|prefix| title.starts_with(prefix)),
                "'{title}' starts with none of {TITLE_PREFIXES:?}"
            );
            assert!(titles.insert(title), "two commands are called '{title}'");
            assert!(
                !title.contains("..."),
                "'{title}': a command that asks first ends with '…'"
            );
        }
        // `ALL` has every variant: the icon match is exhaustive, and so is this count.
        assert_eq!(PaletteCommand::ALL.len(), listed.len());
    }

    /// *Restart Conflict Resolution* is offered where the banner's button is: with conflicts or
    /// an operation, and something resolved or edited to put back (counter-review of phase 3).
    #[test]
    fn restart_conflicts_is_offered_only_with_something_to_put_back() {
        let mut nothing_resolved = everything();
        nothing_resolved.has_conflicts = true;
        nothing_resolved.conflicts_restartable = false;
        assert_eq!(
            PaletteCommand::RestartConflicts.unavailable(&nothing_resolved),
            Some("Nothing resolved yet: no conflict to restart")
        );
        let mut idle = everything();
        idle.operation = None;
        idle.has_conflicts = false;
        idle.conflicts_restartable = false;
        assert_eq!(
            PaletteCommand::RestartConflicts.unavailable(&idle),
            Some("No conflicts to restart")
        );
        let mut resolved = nothing_resolved.clone();
        resolved.conflicts_restartable = true;
        assert_eq!(
            PaletteCommand::RestartConflicts.unavailable(&resolved),
            None
        );
    }

    /// Every command can run somewhere, and none is offered where it would only fail.
    #[test]
    fn every_command_says_when_it_can_run() {
        let nothing = PaletteContext::default();
        let mut bisecting = everything();
        bisecting.bisecting = true;
        bisecting.operation = None;
        let mut conflicted = everything();
        conflicted.has_conflicts = true;
        let mut idle = everything();
        idle.operation = None;
        // A stash applied here that git left in conflict, no operation in progress.
        let mut stash_conflict = idle.clone();
        stash_conflict.has_conflicts = true;
        stash_conflict.stash_apply_undoable = true;
        for command in PaletteCommand::ALL {
            // `everything()` has a settings file not read (for *Retry*): the settings read too.
            let runs_somewhere = [
                everything(),
                PaletteContext {
                    settings_unread: false,
                    ..everything()
                },
                bisecting.clone(),
                conflicted.clone(),
                idle.clone(),
                stash_conflict.clone(),
            ]
            .iter()
            .any(|context| command.unavailable(context).is_none());
            assert!(runs_somewhere, "{command:?} can never run");
        }
        assert!(
            PaletteCommand::ContinueOperation
                .unavailable(&conflicted)
                .is_some()
        );
        assert!(
            PaletteCommand::UndoStashApply
                .unavailable(&conflicted)
                .is_some(),
            "conflicts that are no stash's of CtrlGit"
        );
        // Without a repository, only what opens one, the window and the settings.
        for command in PaletteCommand::ALL {
            if command.unavailable(&nothing).is_none() {
                assert!(
                    command.title().starts_with("File: ")
                        || command.title().starts_with("View: ")
                        || command.title().starts_with("Tabs: ")
                        || command.title().starts_with("Preferences: ")
                        // Looks at CtrlGit's releases, not at a repository.
                        || matches!(command, PaletteCommand::CheckForUpdates),
                    "{command:?} is offered without a repository"
                );
            }
        }
        assert_eq!(
            PaletteCommand::Push.unavailable(&PaletteContext {
                has_repo: true,
                ..Default::default()
            }),
            Some("This repository has no remote")
        );
        let mut clean = everything();
        clean.operation = None;
        assert!(
            PaletteCommand::ContinueOperation
                .unavailable(&clean)
                .is_some()
        );
        assert!(PaletteCommand::AbortOperation.unavailable(&clean).is_some());
    }

    /// With nothing typed what can run is listed first, the last used first, then what can't,
    /// dimmed with its reason; a search also finds what can't, dimmed at the end, and choosing it
    /// says why instead of running it.
    #[test]
    #[allow(non_snake_case)] // Named after its card (R11.1).
    fn app_command_palette__lists_what_cannot_run_last_and_says_why() {
        let mut modal = CommandPaletteModal::new();
        modal.open(PaletteMode::Commands, "");
        modal.set_context(PaletteContext {
            has_repo: true,
            has_commits: true,
            on_branch: true,
            repo_tabs: 1,
            ..Default::default()
        });
        modal.recent = vec![PaletteCommand::CreateBranch];
        let rows = modal.command_rows("");
        assert_eq!(rows[0].command, PaletteCommand::CreateBranch);
        assert!(rows[0].recent);
        let first_dimmed = rows
            .iter()
            .position(|row| row.unavailable.is_some())
            .expect("what can't run is listed too");
        assert!(
            rows[first_dimmed..]
                .iter()
                .all(|row| row.unavailable.is_some())
        );
        let push = rows
            .iter()
            .find(|row| row.command == PaletteCommand::Push)
            .expect("Push is listed with nothing typed");
        assert_eq!(push.unavailable, Some("This repository has no remote"));
        // Not "Fetch first", with Fetch off too (the targeted review of 0.33, minor 7).
        let fast_forward = rows
            .iter()
            .find(|row| row.command == PaletteCommand::FastForwardToUpstream)
            .expect("listed with nothing typed");
        assert_eq!(
            fast_forward.unavailable,
            Some("This repository has no remote")
        );
        assert_eq!(rows.len(), PaletteCommand::ALL.len());

        let rows = modal.command_rows("push to remote");
        let push = rows
            .iter()
            .position(|row| row.command == PaletteCommand::Push)
            .expect("found by a search");
        assert_eq!(
            rows[push].unavailable,
            Some("This repository has no remote")
        );
        assert!(rows[push..].iter().all(|row| row.unavailable.is_some()));

        modal.query = "> push to remote".to_string();
        modal.matching_commands = rows;
        assert_eq!(modal.choose(push), None);
        assert_eq!(modal.notice, Some("This repository has no remote"));
    }

    /// The second step lists its items, filters them as typed and gives back the value.
    #[test]
    fn a_pick_gives_back_the_value_chosen() {
        let mut modal = CommandPaletteModal::new();
        let item = |label: &str, value: &str| PickItem {
            label: label.into(),
            detail: String::new(),
            value: value.into(),
        };
        modal.open_pick(
            PickKind::SwitchBranch,
            "Switch to branch",
            vec![item("main", "main"), item("feature/x", "feature/x")],
        );
        modal.query = "feat".to_string();
        let ctx = egui::Context::default();
        let mut picked = None;
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let _ = modal.render(ui.ctx());
        });
        output.textures_delta.clear();
        let mut output = ctx.run_ui(key(Key::Enter), |ui| picked = modal.render(ui.ctx()));
        output.textures_delta.clear();
        assert_eq!(
            picked,
            Some(PaletteAction::Picked(
                PickKind::SwitchBranch,
                "feature/x".to_string()
            ))
        );
        assert!(!modal.is_open);
    }

    /// Each letter typed searches the last matches only, and finds what a search of every file
    /// finds, in the same order.
    #[test]
    fn a_longer_pattern_searches_the_last_matches_and_finds_the_same() {
        let files: Vec<String> = (0..3000)
            .map(|i| {
                format!(
                    "src/m{}/{}_{i}.rs",
                    i % 17,
                    ["main", "mod", "lib", "app"][i % 4]
                )
            })
            .chain(["README.md".to_string(), "src/main.rs".to_string()])
            .collect();
        let mut candidates = None;
        let mut last = String::new();
        for pattern in ["m", "ma", "mai", "main", "main_", "main_1", "main_12"] {
            let carried = candidates
                .take()
                .filter(|_| pattern.starts_with(last.as_str()));
            let (shown, matched) = search_files(&files, carried, pattern);
            let full: Vec<String> = ctrlgit_core::fuzzy_search(&files, pattern, |s| s.as_str())
                .into_iter()
                .take(150)
                .map(|(_, s)| s.clone())
                .collect();
            assert_eq!(shown, full, "pattern {pattern}");
            candidates = Some(matched);
            last = pattern.to_string();
        }
        assert!(
            candidates.is_some_and(|m| m.len() < 200),
            "the matches narrow down"
        );
    }

    #[test]
    fn test_modal_open_and_close() {
        let mut modal = CommandPaletteModal::new();
        assert!(!modal.is_open);

        modal.open(PaletteMode::Files, "");
        assert!(modal.is_open);
        assert_eq!(modal.mode, PaletteMode::Files);
        assert_eq!(modal.query, "");

        modal.close();
        assert!(!modal.is_open);
    }

    #[test]
    fn test_commands_mode_prefix() {
        let mut modal = CommandPaletteModal::new();
        modal.open(PaletteMode::Commands, "");
        assert!(modal.is_open);
        assert_eq!(modal.mode, PaletteMode::Commands);
        assert_eq!(modal.query, "> ");
    }

    #[test]
    fn test_navigation_and_selection() {
        let mut modal = CommandPaletteModal::new();
        modal.open(PaletteMode::Commands, "");
        modal.set_context(everything());
        let ctx = egui::Context::default();

        let mut output = ctx.run_ui(key(Key::ArrowDown), |ui| {
            let _ = modal.render(ui.ctx());
        });
        output.textures_delta.clear();

        assert_eq!(modal.selected_index, 1);
    }

    #[test]
    fn test_escape_closes_modal() {
        let mut modal = CommandPaletteModal::new();
        modal.open(PaletteMode::Files, "");
        let ctx = egui::Context::default();

        let mut output = ctx.run_ui(key(Key::Escape), |ui| {
            let action = modal.render(ui.ctx());
            assert!(action.is_none());
        });
        output.textures_delta.clear();

        assert!(!modal.is_open);
    }

    #[test]
    fn test_enter_executes_selected_command() {
        let mut modal = CommandPaletteModal::new();
        modal.open(PaletteMode::Commands, "");
        modal.set_context(everything());
        let ctx = egui::Context::default();

        let mut executed = None;
        let mut output = ctx.run_ui(key(Key::Enter), |ui| {
            executed = modal.render(ui.ctx());
        });
        output.textures_delta.clear();

        assert_eq!(
            executed,
            Some(PaletteAction::ExecuteCommand(PaletteCommand::ALL[0]))
        );
        assert!(!modal.is_open);
        assert_eq!(modal.recent, vec![PaletteCommand::ALL[0]]);
    }

    /// The `>` taken away and a letter typed before the file list arrives (the search narrows
    /// the empty list), then the `>` typed back while the list arrives, then taken away again:
    /// the files of the new list are found, not the candidates of the empty one (the release
    /// review of 2026-12-07, minor 25: *No matching results*).
    #[test]
    fn the_file_list_arriving_during_a_command_search_is_searched_whole() {
        let mut modal = CommandPaletteModal::new();
        modal.set_context(everything());
        modal.is_open = true;
        modal.last_repo_root = "/repo".to_string();
        let ctx = egui::Context::default();
        let frame = |modal: &mut CommandPaletteModal| {
            let mut output = ctx.run_ui(RawInput::default(), |ui| {
                let _ = modal.render(ui.ctx());
            });
            output.textures_delta.clear();
        };
        modal.query = "c".to_string();
        frame(&mut modal);
        assert!(modal.matching_files.is_empty());
        let (tx, rx) = crossbeam_channel::bounded(1);
        tx.send(("/repo".to_string(), vec!["dir/c.txt".to_string()]))
            .unwrap();
        modal.files_rx = Some(rx);
        modal.query = ">c".to_string();
        frame(&mut modal);
        modal.query = "c".to_string();
        frame(&mut modal);
        assert_eq!(modal.matching_files, vec!["dir/c.txt".to_string()]);
    }
}
