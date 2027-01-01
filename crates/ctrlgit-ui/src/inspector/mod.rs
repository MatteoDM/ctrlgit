pub mod blame_view;
pub mod code_editor;
pub mod code_view;
pub mod commit_info;
pub mod conflict_merge;
pub mod diff_view;
pub mod editor_find;
pub mod file_tree;
pub mod history_view;
pub mod hook_note;
pub mod image_diff;
pub mod lfs_reads;
pub mod operation_panel;
pub mod panel_kit;
pub mod reading;
pub mod word_completion;
pub use image_diff::*;
pub mod hex_diff;
pub use hex_diff::*;

use crate::external_editor::EditorChoice;
use crate::icons::*;
use crate::inspector::conflict_merge::ConflictEditorState;
use crate::inspector::diff_view::{DiffMode, DiffSelectionState};
use crate::inspector::file_tree::{
    FileRowAction, FilesOf, FolderFold, TreeNode, fold_all_button, render_commit_tree_node,
    render_working_tree_node,
};
use crate::theme::*;
use ctrlgit_core::types::{CommitDetail, FileChange, RepoPart, RepoState};
use egui::{Align2, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::collections::{HashMap, HashSet};

pub enum InspectorAction {
    SelectFile(FileChange),
    /// Open a commit's file and show it whole, as the commit has it (`history.file-as-committed`).
    OpenFileAsCommitted(FileChange),
    /// Show a Markdown file in the preview: the working tree's, or as the commit shown has it.
    PreviewMarkdown {
        file: FileChange,
        working_tree: bool,
        /// From the Staged list: turning the preview off shows the staged diff.
        staged: bool,
    },
    /// Compare the file in the external diff tool (`git difftool`): of the working tree
    /// (`staged` says which side), or of the commit, stash or range shown (`staged` `None`).
    OpenInDiffTool {
        file: FileChange,
        staged: Option<bool>,
    },
    /// Resolve the conflicted file in the external merge tool of Settings.
    OpenInExternalMergeTool(String),
    /// Show the lists of changed files as a tree, or one path per file.
    SetFileView {
        tree: bool,
    },
    /// Apply, pop or drop the stash shown (its `stash@{n}`), or branch from it.
    ApplyStash(String),
    PopStash(String),
    DropStash(String),
    BranchFromStash(String),
    /// Filter commit graph by path.
    FilterGraphByPath(String),
    SelectWorkingFile {
        file: FileChange,
        is_staged: bool,
    },
    SelectConflictFile(FileChange),
    StageFiles(Vec<String>),
    UnstageFiles(Vec<String>),
    DiscardFiles(Vec<String>),
    /// Open the submodule at this path (from the repository's root) in CtrlGit.
    OpenSubmodule(String),
    /// Open the nested repository listed as this path (`nested/`) in a CtrlGit tab.
    OpenNestedRepository(String),
    /// Add the nested repository listed as this path as a submodule (*Add as Submodule…*).
    AddNestedAsSubmodule(String),
    /// *Discard all* of the unstaged list: what it shows, what is staged kept.
    DiscardAllUnstaged(Vec<FileChange>),
    /// Add a pattern to the repository's `.gitignore`.
    AddToGitignore(String),
    /// Add multiple patterns to the repository's `.gitignore`.
    AddToGitignoreMultiple(Vec<String>),
    SetAssumeUnchanged {
        paths: Vec<String>,
        assume: bool,
    },
    SetSkipWorktree {
        paths: Vec<String>,
        skip: bool,
    },
    ClearAllLocallyIgnored,
    GenerateAiCommitMessage,
    Commit {
        message: String,
        amend: bool,
        signoff: bool,
        gpg_sign: bool,
        /// Push once the commit is made (*Push* ticked beside the commit button).
        push: bool,
    },
    /// *Push* beside the commit button was ticked or unticked: the app keeps the choice.
    PushAfterCommitToggled(bool),
    /// Open Settings on Git & Identity, where the name, the email and the signing key are set.
    OpenIdentitySettings,
    /// *Clear History* in the commit box's menu of previous messages.
    ClearMessageHistory,
    /// The co-author menu opened before the repository's authors were read.
    LoadCoauthors,
    /// Ctrl+Enter in the message while nothing can be committed: the sentence that says why.
    CommitBlocked(&'static str),
    /// Open the Git Console, where the refused commit's whole output is.
    ShowGitConsole,
    /// *Commit without hooks*, after a hook refused the commit: the message, back in the box,
    /// committed again with `--no-verify`.
    CommitWithoutHooks,
    /// *Open Hooks Folder*: the folder of the repository's hooks (`.husky` for husky).
    OpenHooksFolder,
    /// "Always skip hooks when replaying commits…": Settings → Git & Identity.
    OpenHookSettings,
    /// Open the commit's page on the repository's service.
    OpenCommitOnService(String),
    /// Copy the address of the commit's page on the repository's service.
    CopyCommitLink(String),
    /// Open a link of a commit message (`#123`, a Jira key) in the browser.
    OpenLink(String),
    /// The Amend box was ticked or unticked: the app fills in or takes back the last message.
    AmendToggled(bool),
    RewordCommitPrompt {
        hash: String,
    },
    /// Bring one file of the stash shown back into the working tree, the stash kept.
    ApplyStashFile(FileChange),
    /// Bring a file of the commit shown back as the commit has it (`before`: as it was before
    /// the commit), staged.
    RestoreFileVersion {
        file: FileChange,
        before: bool,
    },
    /// Save a file of the commit shown, as the commit has it, somewhere else.
    SaveFileVersionAs(FileChange),
    /// Replace this file of the working tree with its version on a branch or tag chosen next.
    TakeFileFromBranch(String),
    CopyHash(String),
    /// Select this commit in the graph (a parent clicked in the commit details).
    SelectCommit(String),
    /// Finish the in-progress operation; `message` is the merge commit message.
    /// `skip_hooks`: this once without the repository's hooks, after one stopped the replay.
    ContinueOperation {
        kind: String,
        message: Option<String>,
        skip_hooks: bool,
    },
    /// Skip the commit the rebase, cherry-pick or revert stopped at.
    SkipOperation(String),
    /// At a stop of a rebase whose commit is in the branch: what is staged committed with this
    /// message, the rebase left where it is (a commit split in two).
    CommitAtTheStop(String),
    AbortOperation(String),
    /// Stage these conflicted files as they are on disk.
    MarkResolved(Vec<String>),
    /// Restart conflict resolution (`None` = all conflicts of the current commit, `Some` = specific files).
    RestartConflicts(Option<Vec<String>>),
    LfsLockFiles(Vec<String>),
    LfsUnlockFiles(Vec<String>),
    LfsTrackPattern(String),
    LfsUntrackPattern(String),
    OpenLfsLocksModal,
    StashFilesPrompt(Vec<String>),
    QuickStashFiles(Vec<String>),
    /// Edit the file in CtrlGit's own editor.
    OpenInEditor(String),
    /// Open the file in the external editor of Settings.
    OpenInExternalEditor(String),
    RevealInFolder(String),
}

/// The names under which the changes panel keeps whether its sections are open
/// (`disclosure::section_title`), with the repository ([`section_id`]): each repository keeps
/// its own while CtrlGit runs.
pub(crate) const CONFLICTS_SECTION: &str = "inspector-conflicts-section";
pub(crate) const UNSTAGED_SECTION: &str = "inspector-unstaged-section";
pub(crate) const STAGED_SECTION: &str = "inspector-staged-section";
pub(crate) const IGNORED_SECTION: &str = "inspector-locally-ignored-section";

/// The id of section `name` of the changes panel in repository `root`: open until the user
/// closes it in that repository; another repository's choice never reaches it, nor does the
/// choice made before its tab was closed ([`crate::view_state`]).
pub(crate) fn section_id(ctx: &egui::Context, name: &str, root: &str) -> egui::Id {
    egui::Id::unique((name, crate::view_state::of(ctx, root)))
}

pub struct InspectorState {
    pub tree_mode: bool,
    pub diff_mode: DiffMode,
    pub selected_file: Option<FileChange>,
    /// The files selected among the unstaged changes (and the conflicts), and among the staged
    /// ones: a file changed in both is selected in one section only.
    pub selected_files: HashSet<String>,
    pub selected_staged_files: HashSet<String>,
    pub last_clicked_file: Option<String>,
    /// The open file's diff. Shared, so the panel takes it each frame without copying it, and
    /// views can keep what they derive from it for as long as it is the same diff.
    pub diff_content: Option<std::sync::Arc<str>>,
    pub commit_message: String,
    pub commit_description: String,
    pub amend: bool,
    pub signoff: bool,
    pub gpg_sign: bool,
    pub gpg_sign_toggled: bool,
    /// Push after each commit (*Push* beside the commit button, kept in the settings).
    pub push_after_commit: bool,
    /// Put the keyboard in the commit summary at the next frame (a command of the palette).
    pub focus_message: bool,
    /// The last commit's message as Amend filled it in, to take it back when Amend is unticked
    /// and it was not edited.
    pub amend_prefill: Option<(String, String)>,
    /// The commit Amend rewrites is already on a remote branch: a force push will be needed.
    pub amend_published: bool,
    /// The message of the repository's commit template (`commit.template`) the box last
    /// started from, to notice when it changes.
    pub template_offered: Option<String>,
    /// The template as it was put in the box: while the box still holds it unedited, it counts
    /// as empty, and git refuses to commit it.
    pub template_prefill: Option<(String, String)>,
    /// The messages written in the commit box, for each repository (`app/message_history.rs`).
    pub message_history: ctrlgit_core::commit_message::MessageHistory,
    /// Which of the repository's messages ↑ / ↓ brought back (0, the newest); `None`, the
    /// message being written.
    pub history_pos: Option<usize>,
    /// The message being written when ↑ first went back, which ↓ past the newest gives back.
    pub history_draft: (String, String),
    /// The authors offered as co-authors, read once for a repository: (its root, the authors).
    pub coauthors: Option<(String, Vec<ctrlgit_core::commit_message::Author>)>,
    /// The repository whose authors are being read.
    pub coauthors_loading: Option<String>,
    /// What is typed in the co-author menu.
    pub coauthor_query: String,
    pub is_working_tree: bool,
    pub is_staged: bool,
    pub conflict_editor: Option<ConflictEditorState>,
    /// What the reads of the nested repositories' panels found, by path as listed (`nested/`):
    /// why each can be neither added as a submodule nor staged yet (no commit, not trusted), or
    /// `None` when it can. Its row's menu shows those entries off with the reason (code review
    /// 2026-11-25, B21); a row whose panel was not read yet goes by what the refresh found
    /// ([`ctrlgit_core::types::WorkingState::nested_without_commit`]). Set by those reads only,
    /// kept while this repository is shown: the menu reads nothing.
    pub nested_reads: HashMap<String, Option<&'static str>>,
    /// The step of the operation the merge tool's file was read at
    /// (`operation_panel::operation_message_key`): a skip or a continue that stops on the same
    /// file in conflict again is another step, whose conflict the editor reads anew.
    pub conflict_editor_step: Option<String>,
    /// The operation panel's line about git's rerere, read on a thread.
    pub rerere: operation_panel::RerereLine,
    pub diff_selection: DiffSelectionState,
    pub scroll_to_selected: bool,
    pub cached_commit_hash: Option<String>,
    pub cached_commit_tree: Option<crate::inspector::file_tree::FileTree>,
    /// A stash's untracked files as a tree, built with `cached_commit_tree`.
    pub cached_untracked_tree: Option<crate::inspector::file_tree::FileTree>,
    pub cached_multi_key: Option<(String, String, usize)>,
    pub cached_multi_tree: Option<crate::inspector::file_tree::FileTree>,
    /// The files `cached_unstaged_tree` was built from. The whole list, not its length: the
    /// same number of different files (another repository, or one change replacing another)
    /// must rebuild the tree.
    pub cached_unstaged_files: Vec<FileChange>,
    pub cached_unstaged_tree: Option<crate::inspector::file_tree::FileTree>,
    /// The files `cached_staged_tree` was built from.
    pub cached_staged_files: Vec<FileChange>,
    pub cached_staged_tree: Option<crate::inspector::file_tree::FileTree>,
    /// Which folders show open in the trees of a commit's (or a stash's, or two commits')
    /// changed files.
    pub commit_folders: FolderFold,
    /// The same for a stash's untracked files, whose folders can share paths with its changes.
    pub untracked_folders: FolderFold,
    pub unstaged_folders: FolderFold,
    pub staged_folders: FolderFold,
    /// The merge commit message edited in the conflicts panel.
    pub operation_summary: String,
    pub operation_description: String,
    /// Which operation `operation_message` belongs to.
    pub operation_message_key: Option<String>,
    /// Most height of the commit message before it scrolls; the handle below it changes it.
    pub message_height: f32,
    /// Set when the user finished resizing the message, so the app saves the height.
    pub message_height_changed: bool,
    /// The user's links in commit messages (`ctrlgit.forge.autolinks`), kept equal to the
    /// settings by the app.
    pub autolink_rules: Vec<ctrlgit_core::autolinks::AutolinkRule>,
    /// The links of the commit shown, found once per commit, rules and remotes.
    pub commit_links: Option<commit_info::CommitLinks>,
    /// Which rows the repository holds (the app's `graph_rows_epoch`), set before each frame.
    pub rows_epoch: u64,
    /// Whether the commit shown is in the history of HEAD, for (commit, HEAD, `rows_epoch`), as
    /// [`crate::branch_menu::is_ancestor`] answers, asked of the graph
    /// (`GraphCanvasState::is_ancestor`, a lookup in the rows reachable from HEAD while its map
    /// of the rows is theirs): asked once per commit, HEAD and rows. An answer outlives a page
    /// of commits appended ([`Self::rows_appended`]): a known one stays, an unknown one is asked
    /// again once the graph has the page ([`Self::catch_up_on_head`]).
    pub cached_on_head: Option<(String, String, u64, Option<bool>)>,
    /// How many rows there were when [`Self::cached_on_head`] was found: an unknown answer is
    /// asked again only over more rows.
    pub on_head_rows: usize,
    /// The commit message's summary or description had the keyboard last frame.
    pub message_focused: bool,
    /// No dialog, menu or palette is on top, set by the app before each frame: Ctrl+Enter
    /// commits from outside the message only then, and only when no text field has the keyboard.
    pub keys_free: bool,
    /// Settings → AI Assistant turned AI commit messages off (or all of the AI): the commit box
    /// has no *AI Generate*. Set by the app before each frame.
    pub ai_commit_off: bool,
    /// Why *AI Generate* can't send yet, said on it before a click: no model is chosen for an
    /// API that wants one. Set by the app before each frame.
    pub ai_commit_missing: Option<&'static str>,
    /// What git said when it refused the last commit, shown above the commit button until the
    /// next attempt, a commit that works or a click on Dismiss.
    pub commit_error: Option<String>,
    /// How tall that note was drawn last frame: the room the commit box sets aside for it.
    pub commit_error_height: f32,
    /// The hook that refused that commit (`hooks::hook_stop`): the note offers *Commit without
    /// hooks*. Set with every `commit_error`.
    pub commit_hook_stop: Option<ctrlgit_core::hooks::HookStop>,
    /// A commit refused while another repository was shown: its hook is named from the hooks
    /// the next read of the repository finds (`Some(conflicted)` until then;
    /// `CtrlGitApp::settle_hook_notes`).
    pub commit_hook_unread: Option<bool>,
    /// The hook that stopped the operation in progress the last time it went on: the operation
    /// panel's warning, with *Continue without hooks*. Gone when the operation ends, or with
    /// the next Continue.
    pub hook_stop: Option<ctrlgit_core::hooks::HookStop>,
    /// *Dismiss* hid that warning: only the note goes, the step is still the hook's (never
    /// resolved conflicts, code review of 2026-11-25, M5).
    pub hook_note_dismissed: bool,
    /// The height the setup note above the commit button took last frame (no name or email,
    /// SSH signing without a key), reserved under the file lists as the error note's is.
    pub setup_note_height: f32,
    /// The same for the line under Amend saying the last commit is pushed.
    pub amend_note_height: f32,
    /// The height the commit box took when last drawn: the room kept for it.
    pub commit_box_drawn: f32,
}

impl Default for InspectorState {
    fn default() -> Self {
        Self {
            tree_mode: true,
            diff_mode: DiffMode::Unified,
            selected_file: None,
            selected_files: HashSet::new(),
            selected_staged_files: HashSet::new(),
            last_clicked_file: None,
            diff_content: None,
            commit_message: String::new(),
            commit_description: String::new(),
            amend: false,
            signoff: false,
            gpg_sign: false,
            gpg_sign_toggled: false,
            push_after_commit: false,
            focus_message: false,
            amend_prefill: None,
            amend_published: false,
            template_offered: None,
            template_prefill: None,
            message_history: Default::default(),
            history_pos: None,
            history_draft: (String::new(), String::new()),
            coauthors: None,
            coauthors_loading: None,
            coauthor_query: String::new(),
            is_working_tree: false,
            is_staged: false,
            conflict_editor: None,
            conflict_editor_step: None,
            rerere: Default::default(),
            nested_reads: HashMap::new(),
            diff_selection: DiffSelectionState::default(),
            scroll_to_selected: false,
            cached_commit_hash: None,
            cached_commit_tree: None,
            cached_untracked_tree: None,
            cached_multi_key: None,
            cached_multi_tree: None,
            cached_unstaged_files: Vec::new(),
            cached_unstaged_tree: None,
            cached_staged_files: Vec::new(),
            cached_staged_tree: None,
            commit_folders: FolderFold::default(),
            untracked_folders: FolderFold::default(),
            unstaged_folders: FolderFold::default(),
            staged_folders: FolderFold::default(),
            operation_summary: String::new(),
            operation_description: String::new(),
            operation_message_key: None,
            message_height: ctrlgit_core::config::default_commit_message_height(),
            message_height_changed: false,
            autolink_rules: Vec::new(),
            commit_links: None,
            rows_epoch: 0,
            cached_on_head: None,
            on_head_rows: 0,
            message_focused: false,
            keys_free: true,
            ai_commit_off: false,
            ai_commit_missing: None,
            commit_error: None,
            commit_error_height: 0.0,
            commit_hook_stop: None,
            commit_hook_unread: None,
            hook_stop: None,
            hook_note_dismissed: false,
            setup_note_height: 0.0,
            amend_note_height: 0.0,
            commit_box_drawn: 0.0,
        }
    }
}

impl InspectorState {
    /// The rows of `rows_epoch` `from` got a page of commits appended, and are now `to`'s.
    /// Whether the commit shown is in HEAD's history, once known, stays the same: a path from
    /// HEAD through the loaded rows is still there, and a walk that ended inside them reaches
    /// none of the rows appended. An answer the rows could not give (HEAD's history leaves
    /// them) stays unknown until it is asked again over the page ([`Self::catch_up_on_head`]),
    /// once the graph has the page's rows in its map.
    pub fn rows_appended(&mut self, from: u64, to: u64) {
        if let Some((_, _, epoch, _)) = &mut self.cached_on_head
            && *epoch == from
        {
            *epoch = to;
        }
    }

    /// Asks again whether the commit shown is in HEAD's history when the rows of `epoch`,
    /// `rows` of them, did not tell and more rows came since: `is_ancestor` being the graph's
    /// answers, which go on over the rows appended from where HEAD's history left the rows
    /// instead of walking them all again. Whether the answer is now known, for the panel to
    /// be drawn again with it.
    pub fn catch_up_on_head(
        &mut self,
        epoch: u64,
        rows: usize,
        is_ancestor: impl Fn(&str, &str) -> Option<bool>,
    ) -> bool {
        let Some((hash, head, cached_epoch, answer @ None)) = &mut self.cached_on_head else {
            return false;
        };
        if *cached_epoch != epoch || self.on_head_rows >= rows {
            return false;
        }
        self.on_head_rows = rows;
        *answer = is_ancestor(hash, head);
        answer.is_some()
    }

    /// Forgets the files selected in both sections of the working changes.
    pub fn clear_file_selection(&mut self) {
        self.selected_files.clear();
        self.selected_staged_files.clear();
    }

    /// The box still holds the commit template as it was put there: git's "you did not edit
    /// the message".
    pub fn template_untouched(&self) -> bool {
        self.template_prefill
            .as_ref()
            .is_some_and(|(summary, description)| {
                self.commit_message.trim() == summary.trim()
                    && self.commit_description.trim() == description.trim()
            })
    }

    /// Nothing typed: the box is empty or holds the unedited template.
    pub fn message_is_blank(&self) -> bool {
        (self.commit_message.trim().is_empty() && self.commit_description.trim().is_empty())
            || self.template_untouched()
    }

    /// Starts an empty box from the commit template, as `git commit` starts its editor from it.
    /// Not while amending, whose box starts from the last commit's message.
    pub fn fill_from_template(&mut self) {
        let Some(template) = self.template_offered.as_deref() else {
            return;
        };
        if self.amend
            || !self.commit_message.trim().is_empty()
            || !self.commit_description.trim().is_empty()
        {
            return;
        }
        let (summary, description) = panel_kit::split_message(template);
        self.commit_message = summary.clone();
        self.commit_description = description.clone();
        self.template_prefill = Some((summary, description));
    }

    /// ↑ (`older`) or ↓ in the summary: the messages of `root`,
    /// newest first, then back to the one being written. A message brought back and edited is
    /// the one being written from then on.
    pub fn step_history(&mut self, root: &str, older: bool) {
        let messages = self.message_history.messages(root);
        if messages.is_empty() {
            return;
        }
        let shown = (
            self.commit_message.trim().to_string(),
            self.commit_description.trim().to_string(),
        );
        if let Some(pos) = self.history_pos
            && messages
                .get(pos)
                .is_none_or(|message| panel_kit::split_message(message) != shown)
        {
            self.history_pos = None;
        }
        let next = match (self.history_pos, older) {
            (None, false) => return,
            (None, true) => Some(0),
            (Some(pos), true) => Some((pos + 1).min(messages.len() - 1)),
            (Some(0), false) => None,
            (Some(pos), false) => Some(pos - 1),
        };
        if next == self.history_pos {
            return;
        }
        let recalled = next.map(|pos| panel_kit::split_message(&messages[pos]));
        if self.history_pos.is_none() {
            self.history_draft = (
                std::mem::take(&mut self.commit_message),
                std::mem::take(&mut self.commit_description),
            );
        }
        let (summary, description) =
            recalled.unwrap_or_else(|| std::mem::take(&mut self.history_draft));
        self.commit_message = summary;
        self.commit_description = description;
        self.history_pos = next;
    }

    /// Adds `Co-authored-by: <ident>` at the end of the description, in its trailer block.
    pub fn add_coauthor(&mut self, ident: &str) {
        self.commit_description = ctrlgit_core::commit_message::with_trailer(
            &self.commit_description,
            ctrlgit_core::commit_message::CO_AUTHORED_BY,
            ident,
        );
    }

    /// The authors of the repository at `root`, once read.
    pub fn coauthors_of(&self, root: &str) -> Option<&[ctrlgit_core::commit_message::Author]> {
        self.coauthors
            .as_ref()
            .filter(|(read_for, _)| read_for == root)
            .map(|(_, authors)| authors.as_slice())
    }

    /// Puts `message` in the box (from the box's menu or the palette), in place of what is there.
    pub fn recall_message(&mut self, message: &str) {
        let (summary, description) = panel_kit::split_message(message);
        self.commit_message = summary;
        self.commit_description = description;
        self.history_pos = None;
    }

    /// The repository's template is `template` now (read with its identity): an empty box, or
    /// one still holding the previous template, starts from it. Cheap enough for every frame.
    pub fn offer_template(&mut self, template: Option<&str>) {
        if self.template_offered.as_deref() == template {
            return;
        }
        if self.template_untouched() {
            self.commit_message.clear();
            self.commit_description.clear();
        }
        self.template_prefill = None;
        self.template_offered = template.map(str::to_string);
        self.fill_from_template();
    }
}

#[derive(Debug, Clone)]
pub struct MultiCommitDetail {
    pub count: usize,
    /// Two commits compared with each other: `base` is the older one itself, not its parent.
    pub pair: bool,
    pub base: String,
    pub target: String,
    pub files: Vec<FileChange>,
    /// The file list is still being read; a spinner shows in its place.
    pub loading: bool,
}

/// Whether `hash` is in the history of `head` (or past the loaded rows, where that can't be
/// told), asked of `is_ancestor` once for each commit, HEAD and rows.
fn on_head(
    state: &mut InspectorState,
    repo: &RepoState,
    is_ancestor: &dyn Fn(&str, &str) -> Option<bool>,
    hash: &str,
    head: &str,
) -> bool {
    match &state.cached_on_head {
        Some((h, hd, epoch, answer)) if h == hash && hd == head && *epoch == state.rows_epoch => {
            *answer != Some(false)
        }
        _ => {
            let answer = is_ancestor(hash, head);
            state.cached_on_head =
                Some((hash.to_string(), head.to_string(), state.rows_epoch, answer));
            state.on_head_rows = repo.rows.len();
            answer != Some(false)
        }
    }
}

/// A commit's files as trees, for a commit with so many files that building them would cost
/// the frame its details arrive on: built on the thread that read them
/// ([`CommitTrees::of_detail`]), and taken in with the details ([`InspectorState::take_trees`]).
/// The merge `0d21364c6e` of the Linux kernel changes 10 254 files (review 2026-11-18, B18).
pub struct CommitTrees {
    hash: String,
    files: crate::inspector::file_tree::FileTree,
    untracked: Option<crate::inspector::file_tree::FileTree>,
}

impl CommitTrees {
    /// From this many files (a stash's untracked ones included), the trees are built off the
    /// UI thread.
    pub const FILES_OFF_THREAD: usize = 1_000;

    /// `detail`'s files sorted as the panel lists them and, past [`Self::FILES_OFF_THREAD`],
    /// as trees: the work of the frame the details arrive on, for the thread that read them.
    pub fn of_detail(detail: &mut CommitDetail) -> Option<Self> {
        ctrlgit_core::types::sort_files_naturally(&mut detail.files);
        if let Some(untracked) = detail.untracked.as_mut() {
            ctrlgit_core::types::sort_files_naturally(&mut untracked.files);
        }
        let count = detail.files.len() + detail.untracked.as_ref().map_or(0, |u| u.files.len());
        (count >= Self::FILES_OFF_THREAD).then(|| Self {
            hash: detail.hash.clone(),
            files: TreeNode::build_tree(&detail.files),
            untracked: detail
                .untracked
                .as_ref()
                .map(|u| TreeNode::build_tree(&u.files)),
        })
    }
}

impl InspectorState {
    /// The trees of the commit whose details arrive, built where they were read: the panel
    /// draws them instead of building its own.
    pub fn take_trees(&mut self, trees: CommitTrees) {
        self.cached_commit_tree = Some(trees.files);
        self.cached_untracked_tree = trees.untracked;
        self.cached_commit_hash = Some(trees.hash);
    }
}

pub fn render_inspector(
    ui: &mut Ui,
    state: &mut InspectorState,
    repo: &RepoState,
    // Whether one commit is in another's history: the graph's answers
    // (`GraphCanvasState::is_ancestor`).
    is_ancestor: &dyn Fn(&str, &str) -> Option<bool>,
    detail: Option<&CommitDetail>,
    multi_detail: Option<&MultiCommitDetail>,
) -> Option<InspectorAction> {
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            egui::Id::unique("ctrlgit_active_repo_root"),
            repo.root.clone(),
        );
    });
    let mut requested_action = None;

    if let Some(md) = multi_detail {
        // Multi-Commit Selection Mode
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                let avail_w = ui.available_width();
                let right_w = ui_px(120.0);
                let left_w = (avail_w - right_w - ui.spacing().item_spacing.x).max(10.0);

                ui.allocate_ui_with_layout(
                    vec2(left_w, ui_px(24.0)),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.shrink_clip_rect(ui.max_rect());
                        let title = if md.pair {
                            "Comparing 2 Commits".to_string()
                        } else {
                            format!("{} Commits Selected", md.count)
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(title).font(font_heading()).strong(),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.allocate_ui_with_layout(
                    vec2(right_w, ui_px(24.0)),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let range_short = format!(
                            "{}..{}",
                            &md.base[..6.min(md.base.len())],
                            &md.target[..6.min(md.target.len())]
                        );
                        let full_range = format!("{}..{}", md.base, md.target);
                        if codicon_button(ui, Codicon::GitCommit, &range_short)
                            .on_hover_text(format!("Copy commit range: {}", full_range))
                            .clicked()
                        {
                            requested_action = Some(InspectorAction::CopyHash(full_range));
                        }
                    },
                );
            });

            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(if md.pair {
                        format!(
                            "Changes from {} to {}",
                            &md.base[..7.min(md.base.len())],
                            &md.target[..7.min(md.target.len())]
                        )
                    } else {
                        format!(
                            "Comparing changes across {} commits ({}..{})",
                            md.count,
                            &md.base[..7.min(md.base.len())],
                            &md.target[..7.min(md.target.len())]
                        )
                    })
                    .font(font_small())
                    .color(text_muted()),
                )
                .wrap(),
            );

            ui.add_space(8.0);
            ui.separator();

            // The tree of these files as last built; until it is, the button shows.
            let multi_has_folders = state.cached_multi_key.as_ref()
                != Some(&(md.base.clone(), md.target.clone(), md.files.len()))
                || state
                    .cached_multi_tree
                    .as_ref()
                    .is_none_or(TreeNode::has_folders);
            // Changed Files Header with Layout Toggle (Flat List vs Tree View)
            ui.horizontal(|ui| {
                let avail_w = ui.available_width();
                let has_files = !md.files.is_empty();
                let show_compact_diff = avail_w < ui_px(260.0);
                let buttons_w = if has_files {
                    if show_compact_diff {
                        ui_px(74.0)
                    } else {
                        ui_px(108.0)
                    }
                } else {
                    ui_px(48.0)
                };
                // Only where it leaves the title some room: the panel must not grow for it.
                let show_fold = has_files
                    && state.tree_mode
                    && avail_w - buttons_w >= ui_px(90.0)
                    && multi_has_folders;
                let right_w = buttons_w + if show_fold { ui_px(26.0) } else { 0.0 };
                let left_w = (avail_w - right_w - ui.spacing().item_spacing.x).max(10.0);

                ui.allocate_ui_with_layout(
                    vec2(left_w, ui_px(24.0)),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.shrink_clip_rect(ui.max_rect());
                        let label_text = if left_w < 100.0 {
                            format!("Files ({})", md.files.len())
                        } else {
                            format!("Changed Files ({})", md.files.len())
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(label_text).font(font_body()).strong(),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.allocate_ui_with_layout(
                    vec2(right_w, ui_px(24.0)),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if let Some(tree) = crate::toolbar::file_view_toggle(ui, state.tree_mode) {
                            requested_action = Some(InspectorAction::SetFileView { tree });
                        }
                        if show_fold {
                            fold_all_button(ui, &mut [&mut state.commit_folders]);
                        }
                        if has_files {
                            if show_compact_diff {
                                if codicon_icon_button(
                                    ui,
                                    Codicon::DiffUnified,
                                    14.0,
                                    "View diff in center stage",
                                )
                                .clicked()
                                    && let Some(first) = md.files.first()
                                {
                                    requested_action =
                                        Some(InspectorAction::SelectFile(first.clone()));
                                }
                            } else {
                                if codicon_button(ui, Codicon::DiffUnified, "Diff")
                                    .on_hover_text("View diff in center stage")
                                    .clicked()
                                    && let Some(first) = md.files.first()
                                {
                                    requested_action =
                                        Some(InspectorAction::SelectFile(first.clone()));
                                }
                            }
                        }
                    },
                );
            });

            ui.add_space(4.0);

            let selected_path = state.selected_file.as_ref().map(|f| f.path.as_str());

            // Files display (takes full available vertical space in right inspector)
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if md.loading {
                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| ui.spinner());
                    } else if state.tree_mode {
                        let multi_key = (md.base.clone(), md.target.clone(), md.files.len());
                        if state.cached_multi_key.as_ref() != Some(&multi_key)
                            || state.cached_multi_tree.is_none()
                        {
                            state.cached_multi_tree = Some(TreeNode::build_tree(&md.files));
                            state.cached_multi_key = Some(multi_key);
                        }
                        if let Some(ref tree) = state.cached_multi_tree {
                            for node in tree.values() {
                                if let Some(act) = render_commit_tree_node(
                                    ui,
                                    node,
                                    selected_path,
                                    FilesOf::Range,
                                    &mut state.commit_folders,
                                    &mut state.scroll_to_selected,
                                ) {
                                    requested_action = Some(act.into());
                                }
                            }
                        }
                    } else {
                        let keep = state
                            .scroll_to_selected
                            .then(|| {
                                md.files
                                    .iter()
                                    .position(|file| selected_path == Some(&file.path))
                            })
                            .flatten();
                        panel_kit::rows_in_view(
                            ui,
                            md.files.len(),
                            ui_px(20.0),
                            keep,
                            |ui, index| {
                                let file = &md.files[index];
                                let is_selected = selected_path == Some(&file.path);
                                let (row_rect, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), ui_px(20.0)),
                                    Sense::click(),
                                );
                                if is_selected {
                                    paint_azzurrino_selection(ui.painter(), row_rect);
                                    if state.scroll_to_selected {
                                        resp.scroll_to_me(None);
                                        state.scroll_to_selected = false;
                                    }
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(crate::theme::RADIUS_SMALL),
                                        bg_hover(),
                                    );
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }

                                if resp.clicked() {
                                    requested_action =
                                        Some(InspectorAction::SelectFile(file.clone()));
                                }

                                let s_rect = egui::Rect::from_min_size(
                                    egui::pos2(row_rect.left() + 2.0, row_rect.center().y - 8.0),
                                    vec2(16.0, 16.0),
                                );
                                paint_file_status(ui.painter(), s_rect, &file.status);

                                paint_row_path(
                                    ui,
                                    &resp,
                                    row_rect,
                                    24.0,
                                    0.0,
                                    file,
                                    is_selected,
                                    None,
                                );

                                let f_path = file.path.clone();
                                crate::popup::window_sized_context_menu(
                                    &resp,
                                    ("range-file", &file.path),
                                    |ui| {
                                        if ui.button("Open in CtrlGit").clicked() {
                                            requested_action =
                                                Some(InspectorAction::SelectFile(file.clone()));
                                            crate::popup::close(ui);
                                        }
                                        match crate::external_editor::file_menu_entries(ui) {
                                            Some(EditorChoice::BuiltIn) => {
                                                requested_action = Some(
                                                    InspectorAction::OpenInEditor(f_path.clone()),
                                                );
                                            }
                                            Some(EditorChoice::External) => {
                                                requested_action =
                                                    Some(InspectorAction::OpenInExternalEditor(
                                                        f_path.clone(),
                                                    ));
                                            }
                                            None => {}
                                        }
                                        if crate::markdown::preview_entry(ui, &f_path) {
                                            requested_action =
                                                Some(InspectorAction::PreviewMarkdown {
                                                    file: file.clone(),
                                                    working_tree: false,
                                                    staged: false,
                                                });
                                        }
                                        if crate::external_editor::diff_tool_entry(
                                            ui,
                                            crate::external_editor::OPEN_IN_DIFF_TOOL,
                                            None,
                                        ) {
                                            requested_action =
                                                Some(InspectorAction::OpenInDiffTool {
                                                    file: file.clone(),
                                                    staged: None,
                                                });
                                        }
                                        if ui
                                            .button(crate::labels::REVEAL_IN_FILE_MANAGER)
                                            .clicked()
                                        {
                                            requested_action = Some(
                                                InspectorAction::RevealInFolder(f_path.clone()),
                                            );
                                            crate::popup::close(ui);
                                        }
                                        ui.separator();
                                        if ui
                                    .button(format!("Filter Graph by '{}'", f_path))
                                    .on_hover_text(
                                        "Show only commits modifying this file in the commit graph",
                                    )
                                    .clicked()
                                {
                                    requested_action =
                                        Some(InspectorAction::FilterGraphByPath(f_path.clone()));
                                    crate::popup::close(ui);
                                }
                                        ui.separator();
                                        crate::buttons::copy_path_items(ui, &f_path);
                                    },
                                );
                            },
                        );
                    }
                });
        });

        return requested_action;
    }

    if let Some(d) = detail {
        // Commit Details Mode
        ui.vertical(|ui| {
            // Buttons first, right to left, taking what they need; the title truncates in the rest.
            ui.horizontal(|ui| {
                let is_head = repo.head.as_deref() == Some(&d.hash);
                let compact = ui.available_width() < 300.0;
                let on_branch = repo.branch.is_some()
                    && repo
                        .head
                        .as_deref()
                        .is_some_and(|head| on_head(state, repo, is_ancestor, &d.hash, head));
                let stash = repo.stashes.iter().find(|stash| stash.hash == d.hash);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    // A stash: what can be done with it, and which one it is.
                    if let Some(stash) = stash {
                        let r = &stash.r#ref;
                        // An icon: its name says the action, the color is the icon's.
                        if codicon_icon_button(
                            ui,
                            Codicon::Discard,
                            14.0,
                            crate::labels::DROP_STASH,
                        )
                        .on_hover_text(format!("{} ({r})", crate::labels::DROP_STASH_DOES))
                        .clicked()
                        {
                            requested_action = Some(InspectorAction::DropStash(r.clone()));
                        }
                        if codicon_icon_button(
                            ui,
                            Codicon::GitBranch,
                            14.0,
                            crate::labels::BRANCH_FROM_STASH,
                        )
                        .clicked()
                        {
                            requested_action = Some(InspectorAction::BranchFromStash(r.clone()));
                        }
                        let pop = if compact {
                            codicon_icon_button(
                                ui,
                                Codicon::StashPop,
                                14.0,
                                crate::labels::POP_STASH,
                            )
                        } else {
                            codicon_button(ui, Codicon::StashPop, crate::labels::POP_STASH)
                        }
                        .on_hover_text(format!("{} ({r})", crate::labels::POP_STASH_DOES));
                        if pop.clicked() {
                            requested_action = Some(InspectorAction::PopStash(r.clone()));
                        }
                        let apply = if compact {
                            codicon_icon_button(
                                ui,
                                Codicon::Check,
                                14.0,
                                crate::labels::APPLY_STASH,
                            )
                        } else {
                            codicon_button(ui, Codicon::Check, crate::labels::APPLY_STASH)
                        }
                        .on_hover_text(format!("{} ({r})", crate::labels::APPLY_STASH_DOES));
                        if apply.clicked() {
                            requested_action = Some(InspectorAction::ApplyStash(r.clone()));
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                            paint_codicon(ui.painter(), icon_rect, Codicon::Stash, purple());
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(r)
                                        .font(font_heading())
                                        .strong()
                                        .color(purple()),
                                )
                                .truncate(),
                            )
                            .on_hover_text(format!("{r}: {}", stash.message));
                        });
                        return;
                    }
                    let short_sha = &d.hash[..7.min(d.hash.len())];
                    let copy = if compact {
                        codicon_icon_button(ui, Codicon::GitCommit, 14.0, "Copy full commit SHA")
                    } else {
                        codicon_button(ui, Codicon::GitCommit, short_sha)
                            .on_hover_text("Copy full SHA")
                    };
                    if copy.clicked() {
                        requested_action = Some(InspectorAction::CopyHash(d.hash.clone()));
                    }

                    // Reword: any commit of the checked-out branch (older ones go through a rebase).
                    if is_head || on_branch {
                        let reword = if compact {
                            codicon_icon_button(ui, Codicon::Edit, 14.0, "Edit commit message")
                        } else {
                            codicon_button(ui, Codicon::Edit, "Reword")
                                .on_hover_text("Edit commit message")
                        };
                        if reword.clicked() {
                            requested_action = Some(InspectorAction::RewordCommitPrompt {
                                hash: d.hash.clone(),
                            });
                        }
                    }

                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let title = if ui.available_width() < 110.0 {
                            "Commit"
                        } else {
                            "Commit Details"
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(title).font(font_heading()).strong(),
                            )
                            .truncate(),
                        );
                    });
                });
            });

            if let Some(action) = commit_info::render_commit_info(ui, state, repo, d) {
                requested_action = Some(action);
            }

            ui.add_space(8.0);
            ui.separator();

            // The trees of these files as last built; until they are, the button shows.
            let commit_has_folders = state.cached_commit_hash.as_deref() != Some(d.hash.as_str())
                || state
                    .cached_commit_tree
                    .as_ref()
                    .is_none_or(TreeNode::has_folders)
                || state
                    .cached_untracked_tree
                    .as_ref()
                    .is_some_and(TreeNode::has_folders);
            // Changed Files Header with Layout Toggle (Flat List vs Tree View)
            ui.horizontal(|ui| {
                let avail_w = ui.available_width();
                let first_file = d
                    .files
                    .first()
                    .or_else(|| d.untracked.as_ref().and_then(|u| u.files.first()));
                let has_files = first_file.is_some();
                let show_compact_diff = avail_w < ui_px(260.0);
                let buttons_w = if has_files {
                    if show_compact_diff {
                        ui_px(74.0)
                    } else {
                        ui_px(108.0)
                    }
                } else {
                    ui_px(48.0)
                };
                // Only where it leaves the title some room: the panel must not grow for it.
                let show_fold = has_files
                    && state.tree_mode
                    && avail_w - buttons_w >= ui_px(90.0)
                    && commit_has_folders;
                let right_w = buttons_w + if show_fold { ui_px(26.0) } else { 0.0 };
                let left_w = (avail_w - right_w - ui.spacing().item_spacing.x).max(10.0);

                ui.allocate_ui_with_layout(
                    vec2(left_w, ui_px(24.0)),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.shrink_clip_rect(ui.max_rect());
                        // A stash's untracked files count too: a stash of only those has no
                        // changed files.
                        let count =
                            d.files.len() + d.untracked.as_ref().map_or(0, |u| u.files.len());
                        let label_text = if left_w < 100.0 {
                            format!("Files ({count})")
                        } else {
                            format!("Changed Files ({count})")
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(label_text).font(font_body()).strong(),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.allocate_ui_with_layout(
                    vec2(right_w, ui_px(24.0)),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if let Some(tree) = crate::toolbar::file_view_toggle(ui, state.tree_mode) {
                            requested_action = Some(InspectorAction::SetFileView { tree });
                        }
                        if show_fold {
                            fold_all_button(
                                ui,
                                &mut [&mut state.commit_folders, &mut state.untracked_folders],
                            );
                        }
                        if has_files {
                            if show_compact_diff {
                                if codicon_icon_button(
                                    ui,
                                    Codicon::DiffUnified,
                                    14.0,
                                    "View diff in center stage",
                                )
                                .clicked()
                                    && let Some(first) = first_file
                                {
                                    requested_action =
                                        Some(InspectorAction::SelectFile(first.clone()));
                                }
                            } else {
                                if codicon_button(ui, Codicon::DiffUnified, "Diff")
                                    .on_hover_text("View diff in center stage")
                                    .clicked()
                                    && let Some(first) = first_file
                                {
                                    requested_action =
                                        Some(InspectorAction::SelectFile(first.clone()));
                                }
                            }
                        }
                    },
                );
            });

            ui.add_space(4.0);

            let selected_path = state.selected_file.as_ref().map(|f| f.path.as_str());
            let files_of = if repo.stashes.iter().any(|stash| stash.hash == d.hash) {
                FilesOf::Stash
            } else {
                FilesOf::Commit {
                    has_parent: !d.parents.is_empty(),
                }
            };

            // Files display (takes full available vertical space in right inspector)
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if state.tree_mode {
                        if state.cached_commit_hash.as_deref() != Some(&d.hash)
                            || state.cached_commit_tree.is_none()
                        {
                            state.cached_commit_tree = Some(TreeNode::build_tree(&d.files));
                            state.cached_untracked_tree =
                                d.untracked.as_ref().map(|u| TreeNode::build_tree(&u.files));
                            state.cached_commit_hash = Some(d.hash.clone());
                        }
                        if let Some(ref tree) = state.cached_commit_tree {
                            for node in tree.values() {
                                if let Some(action) = render_commit_tree_node(
                                    ui,
                                    node,
                                    selected_path,
                                    files_of,
                                    &mut state.commit_folders,
                                    &mut state.scroll_to_selected,
                                ) {
                                    requested_action = Some(action.into());
                                }
                            }
                        }
                        if let Some(ref tree) = state.cached_untracked_tree {
                            untracked_files_heading(ui, d);
                            // Its folders can share names with the changed files' ones.
                            ui.push_id("stash_untracked_tree", |ui| {
                                for node in tree.values() {
                                    if let Some(action) = render_commit_tree_node(
                                        ui,
                                        node,
                                        selected_path,
                                        files_of,
                                        &mut state.untracked_folders,
                                        &mut state.scroll_to_selected,
                                    ) {
                                        requested_action = Some(action.into());
                                    }
                                }
                            });
                        }
                    } else {
                        let selected = state.selected_file.as_ref();
                        let mut list = |ui: &mut Ui, files: &[FileChange]| {
                            let keep = state
                                .scroll_to_selected
                                .then(|| files.iter().position(|f| is_file(selected, f)))
                                .flatten();
                            panel_kit::rows_in_view(
                                ui,
                                files.len(),
                                ui_px(20.0),
                                keep,
                                |ui, index| {
                                    if let Some(action) = commit_file_row(
                                        ui,
                                        &files[index],
                                        selected,
                                        files_of,
                                        &mut state.scroll_to_selected,
                                    ) {
                                        requested_action = Some(action.into());
                                    }
                                },
                            );
                        };
                        list(ui, &d.files);
                        if let Some(untracked) = &d.untracked {
                            untracked_files_heading(ui, d);
                            list(ui, &untracked.files);
                        }
                    }
                });
        });
    } else if let Some(kind) = repo.operation.clone() {
        // A merge, rebase, cherry-pick or revert is in progress: its conflicts and how to finish it.
        requested_action = operation_panel::render_operation_panel(ui, state, repo, &kind);
    } else {
        // Working Directory / WIP changes mode (right toolbar)
        ui.vertical(|ui| {
            // The trees as last built; until they are, the Collapse All button shows.
            let wip_has_folders = [
                (&repo.working.unstaged, &state.cached_unstaged_tree),
                (&repo.working.staged, &state.cached_staged_tree),
            ]
            .iter()
            .any(|(files, tree)| !files.is_empty() && tree.as_ref().is_none_or(TreeNode::has_folders));
            // Header Bar ("3 file changes on b-6" + view switcher)
            ui.horizontal(|ui| {
                let avail_w = ui.available_width();
                let total_changes = repo.working.unstaged.len() + repo.working.staged.len();
                let buttons_w = ui_px(52.0);
                // Only where it leaves the title some room: the panel must not grow for it.
                let show_fold = state.tree_mode && total_changes > 0 && avail_w - buttons_w >= ui_px(90.0) && wip_has_folders;
                let right_w = buttons_w + if show_fold { ui_px(26.0) } else { 0.0 };
                let left_w = (avail_w - right_w - ui.spacing().item_spacing.x).max(10.0);

                let branch_name = repo.branch.as_deref().unwrap_or("HEAD");

                ui.allocate_ui_with_layout(
                    vec2(left_w, ui_px(24.0)),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.shrink_clip_rect(ui.max_rect());
                        let (badge_rect, _) =
                            ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        ui.painter().rect_filled(
                            badge_rect,
                            CornerRadius::same(crate::theme::RADIUS_ROW),
                            purple().linear_multiply(0.25),
                        );
                        ui.painter().rect_stroke(
                            badge_rect,
                            CornerRadius::same(crate::theme::RADIUS_ROW),
                            Stroke::new(1.0, purple()),
                            egui::epaint::StrokeKind::Inside,
                        );
                        paint_codicon(
                            ui.painter(),
                            badge_rect,
                            Codicon::DiffUnified,
                            purple(),
                        );

                        let never_read = (repo.unread(RepoPart::Changes)).is_some_and(|unread| !unread.kept);
                        let title_text = if never_read {
                            format!("Changes on {branch_name}")
                        } else if left_w < ui_px(110.0) {
                            format!("{} changes", total_changes)
                        } else {
                            // A submodule with work inside is no file of this repository.
                            let file = if repo.working.work_inside_submodules.is_empty() {
                                "file "
                            } else {
                                ""
                            };
                            format!(
                                "{} {file}change{} on {}",
                                total_changes,
                                if total_changes == 1 { "" } else { "s" },
                                branch_name
                            )
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(title_text)
                                    .font(font_body())
                                    .strong()
                                    .color(text_bright()),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.allocate_ui_with_layout(
                    vec2(right_w, ui_px(24.0)),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        if let Some(tree) = crate::toolbar::file_view_toggle(ui, state.tree_mode) {
                            requested_action = Some(InspectorAction::SetFileView { tree });
                        }
                        if show_fold {
                            fold_all_button(
                                ui,
                                &mut [&mut state.unstaged_folders, &mut state.staged_folders],
                            );
                        }
                    },
                );
            });

            ui.add_space(4.0);
            ui.separator();

            let selected_path = state.selected_file.as_ref().map(|f| f.path.as_str());
            // A file changed in both sections is selected in the one it was clicked in.
            let staged_selected_path = selected_path.filter(|_| state.is_staged);
            let unstaged_selected_path = selected_path.filter(|_| !state.is_staged);

            // Reserve enough height for a readable summary and multi-line description.
            let commit_box_h = ui_px(184.0)
                + if state.commit_error.is_some() {
                    state.commit_error_height.max(ui_px(60.0)) + 6.0
                } else {
                    0.0
                }
                + if setup_note(repo, state).is_some() {
                    state.setup_note_height.max(ui_px(24.0))
                } else {
                    0.0
                }
                + if state.amend && state.amend_published {
                    state.amend_note_height.max(ui_px(16.0))
                } else {
                    0.0
                };
            // With the separator above the box (10): what the last frame measured wins.
            let commit_box_h = (commit_box_h + 10.0).max(state.commit_box_drawn);
            let files_area_h =
                (ui.available_height() - commit_box_h - ui.spacing().item_spacing.y).max(60.0);

            // Files Scroll Area: UNSTAGED FIRST, STAGED SECOND
            egui::ScrollArea::vertical()
                .id_salt("inspector_wip_files_scroll")
                .auto_shrink([false, false])
                .max_height(files_area_h)
                .show(ui, |ui| {
                    // The buttons at the end of the rows, and the sections' own, stay left of
                    // the scroll bar, in the same place with few files or many.
                    panel_kit::keep_clear_of_scroll_bar(ui);
                    // Why every button of the lists is off, asked once for all their rows.
                    let off = commit_unread(repo).map(CommitBlocked::explanation);
                    if let Some(unread) = repo.unread(RepoPart::Changes) {
                        let text = crate::app::cannot_read(RepoPart::Changes);
                        panel_kit::empty_note(ui, Some((Codicon::Warning, warning())), &text);
                        if !unread.kept {
                            // Never read: no list, and no "(0)", which is not known.
                            return;
                        }
                        panel_kit::empty_note(ui, None, "Listed as last read");
                    }
                    if !repo.working.conflicts.is_empty() {
                        let reveal = state.scroll_to_selected
                            && selected_path.is_some_and(|path| {
                                repo.working.conflicts.iter().any(|file| file.path == path)
                            });
                        let conflicts_open = ui
                            .horizontal(|ui| {
                                crate::disclosure::section_title(
                                    ui,
                                    section_id(ui.ctx(), CONFLICTS_SECTION, &repo.root),
                                    egui::RichText::new(format!(
                                        "Conflicts ({})",
                                        repo.working.conflicts.len()
                                    ))
                                    .font(font_body())
                                    .strong(),
                                    conflict(),
                                    true,
                                    reveal,
                                )
                            })
                            .inner;
                        // Closed, its rows are not drawn.
                        let shown = if conflicts_open { repo.working.conflicts.len() } else { 0 };
                        if reveal && !conflicts_open {
                            state.scroll_to_selected = false;
                        }
                        let keep = None;
                        panel_kit::rows_in_view(ui, shown, crate::theme::list_row_h(), keep, |ui, index| {
                            let file = &repo.working.conflicts[index];
                            let is_selected = selected_path == Some(file.path.as_str());
                            let (row_rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), crate::theme::list_row_h()),
                                Sense::click(),
                            );
                            if is_selected {
                                paint_azzurrino_selection(ui.painter(), row_rect);
                            } else if response.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(crate::theme::RADIUS_SMALL),
                                    bg_hover(),
                                );
                            }
                            if response.clicked() {
                                requested_action =
                                    Some(InspectorAction::SelectConflictFile(file.clone()));
                            }
                            crate::popup::window_sized_context_menu(&response, ("conflict-file", &file.path), |ui| {
                                if ui
                                    .button(crate::labels::OPEN_IN_MERGE_TOOL)
                                    .on_hover_text("Resolve it in CtrlGit's 3-way merge tool")
                                    .clicked()
                                {
                                    requested_action =
                                        Some(InspectorAction::SelectConflictFile(file.clone()));
                                    crate::popup::close(ui);
                                }
                                if crate::external_editor::merge_tool_entry(ui) {
                                    requested_action = Some(
                                        InspectorAction::OpenInExternalMergeTool(file.path.clone()),
                                    );
                                }
                                match crate::external_editor::file_menu_entries(ui) {
                                    Some(EditorChoice::BuiltIn) => {
                                        requested_action =
                                            Some(InspectorAction::OpenInEditor(file.path.clone()));
                                    }
                                    Some(EditorChoice::External) => {
                                        requested_action = Some(
                                            InspectorAction::OpenInExternalEditor(file.path.clone()),
                                        );
                                    }
                                    None => {}
                                }
                                if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
                                    requested_action =
                                        Some(InspectorAction::RevealInFolder(file.path.clone()));
                                    crate::popup::close(ui);
                                }
                                if ui
                                    .button("Mark resolved")
                                    .on_hover_text("Stage the file as it is now on disk")
                                    .clicked()
                                {
                                    requested_action =
                                        Some(InspectorAction::MarkResolved(vec![file.path.clone()]));
                                    crate::popup::close(ui);
                                }
                                ui.separator();
                                crate::buttons::copy_path_items(ui, &file.path);
                            });

                            let badge_rect = Rect::from_min_size(
                                pos2(row_rect.left() + 3.0, row_rect.center().y - 8.0),
                                vec2(18.0, 16.0),
                            );
                            paint_file_status(ui.painter(), badge_rect, "C");
                            paint_row_path(ui, &response, row_rect, 26.0, 0.0, file, is_selected, None);
                        });
                        ui.add_space(4.0);
                        ui.separator();
                    }

                    // Section 1: Unstaged Changes Header
                    let reveal = state.scroll_to_selected
                        && unstaged_selected_path.is_some_and(|path| {
                            repo.working.unstaged.iter().any(|file| file.path == path)
                        });
                    let mut unstaged_open = true;
                    ui.horizontal(|ui| {
                        let unstaged_count = repo.working.unstaged.len();
                        let avail_w = ui.available_width();

                        let unstaged_selected: Vec<String> = if unstaged_count > 0
                            && !state.selected_files.is_empty()
                        {
                            repo.working
                                .unstaged
                                .iter()
                                .filter(|f| state.selected_files.contains(&f.path))
                                .map(|f| f.path.clone())
                                .collect()
                        } else {
                            Vec::new()
                        };
                        let has_multi_selection = unstaged_selected.len() > 1;

                        // The widest labels whose buttons leave room for the title, measured.
                        let n = unstaged_selected.len();
                        let selection = |stage: &str, discard: &str| {
                            if has_multi_selection {
                                vec![format!("{stage} ({n})"), format!("{discard} ({n})")]
                            } else {
                                Vec::new()
                            }
                        };
                        let full = || vec!["Stage all".to_string(), "Discard all".to_string()];
                        let medium = || vec!["Stage all".to_string(), "Discard".to_string()];
                        let icons = || vec!["\u{E3D4} All".to_string(), "\u{E4F6} All".to_string()];
                        let buttons = if unstaged_count > 0 {
                            HeaderButtons::first_fitting(
                                ui,
                                vec![
                                    HeaderButtons::new(full(), selection("Stage", "Discard")),
                                    HeaderButtons::new(medium(), selection("Stage", "Discard")),
                                    HeaderButtons::new(icons(), selection("Stage", "Discard")),
                                    HeaderButtons::new(icons(), selection("+", "\u{E4F6}")),
                                    // Too narrow for the selection's own: its right-click menu
                                    // and Space act on it.
                                    HeaderButtons::new(icons(), Vec::new()),
                                ],
                                "Unstaged",
                                unstaged_count,
                                avail_w,
                            )
                        } else {
                            HeaderButtons::new(Vec::new(), Vec::new())
                        };

                        // The title in what the buttons leave, shortened to fit, then the
                        // buttons on the right (`panel_kit::header_row`).
                        unstaged_open = panel_kit::header_row(
                            ui,
                            crate::theme::list_row_h(),
                            buttons.size(ui),
                            |ui| {
                                let title = section_title(
                                    ui,
                                    "Unstaged",
                                    unstaged_count,
                                    ui.available_width(),
                                );
                                crate::disclosure::section_title(
                                    ui,
                                    section_id(ui.ctx(), UNSTAGED_SECTION, &repo.root),
                                    egui::RichText::new(title).font(font_body()).strong(),
                                    warning(),
                                    true,
                                    reveal,
                                )
                            },
                            |ui| {
                                let [stage_all_label, discard_all_label] = buttons.tinted.as_slice() else {
                                    return;
                                };
                                if off.is_some() {
                                    ui.disable();
                                }
                                if let [sel_label, disc_label] = buttons.small.as_slice() {
                                    if ui
                                        .small_button(sel_label)
                                        .on_hover_text("Stage selected files")
                                        .clicked()
                                    {
                                        requested_action = Some(InspectorAction::StageFiles(
                                            unstaged_selected.clone(),
                                        ));
                                    }

                                    if ui
                                        .small_button(disc_label)
                                        .on_hover_text("Discard selected files")
                                        .clicked()
                                    {
                                        requested_action = Some(InspectorAction::DiscardFiles(
                                            unstaged_selected,
                                        ));
                                    }
                                }

                                // The one button here that throws work away is the one in the
                                // danger colour; it asks before doing it.
                                if panel_kit::section_button(ui, discard_all_label, danger(), true)
                                    .on_hover_text("Discard every unstaged change and delete untracked files; what is staged is kept…")
.on_disabled_hover_text(off.unwrap_or_default())
                                    .clicked()
                                {
                                    // The list as it is, copied on the click, not every frame.
                                    requested_action = Some(InspectorAction::DiscardAllUnstaged(
                                        repo.working.unstaged.clone(),
                                    ));
                                }

                                if panel_kit::section_button(ui, stage_all_label, success(), true)
                                    .on_hover_text("Stage all unstaged files into index")
.on_disabled_hover_text(off.unwrap_or_default())
                                    .clicked()
                                {
                                    // Every path, made on the click, not every frame.
                                    let all_unstaged = repo
                                        .working
                                        .unstaged
                                        .iter()
                                        .map(|f| f.path.clone())
                                        .collect();
                                    requested_action =
                                        Some(InspectorAction::StageFiles(all_unstaged));
                                }
                            },
                        );
                    });

                    ui.add_space(2.0);

                    if !unstaged_open {
                        // Closed: only its header, as the sidebar's sections. Closed with the
                        // file stepped to in it, by a click: the click wins.
                        if reveal {
                            state.scroll_to_selected = false;
                        }
                    } else if repo.working.unstaged.is_empty() {
                        if repo.working.staged.is_empty() {
                            panel_kit::empty_note(
                                ui,
                                Some((Codicon::Check, success())),
                                "Working tree clean",
                            );
                        } else {
                            panel_kit::empty_note(ui, None, "Every change is staged");
                        }
                    } else if state.tree_mode {
                        if state.cached_unstaged_files != repo.working.unstaged
                            || state.cached_unstaged_tree.is_none()
                        {
                            state.cached_unstaged_tree =
                                Some(TreeNode::build_tree(&repo.working.unstaged));
                            state.cached_unstaged_files = repo.working.unstaged.clone();
                        }
                        if let Some(ref tree) = state.cached_unstaged_tree {
                            for node in tree.values() {
                                let (file, act) = render_working_tree_node(
                                    ui,
                                    node,
                                    off,
                                    unstaged_selected_path,
                                    &mut state.selected_files,
                                    &mut state.last_clicked_file,
                                    &repo.working.unstaged,
                                    false,
                                    &repo.working.assume_unchanged,
                                    &repo.working.skip_worktree,
                                    &mut state.unstaged_folders,
                                    &mut state.scroll_to_selected,
                                    SubmoduleRows::of(repo, Some(&state.nested_reads))
                                        .with_diff_shown(
                                            state.selected_file.as_ref().filter(|_| !state.is_staged),
                                            state.diff_content.as_deref(),
                                        ),
                                );
                                if let Some(a) = act {
                                    requested_action = Some(a);
                                } else if let Some(f) = file {
                                    requested_action = Some(InspectorAction::SelectWorkingFile {
                                        file: f,
                                        is_staged: false,
                                    });
                                }
                            }
                        }
                    } else {
                        let keep = state.scroll_to_selected.then(|| repo.working.unstaged.iter().position(|file| state.selected_files.contains(&file.path) || unstaged_selected_path == Some(&file.path))).flatten();
                        panel_kit::rows_in_view(ui, repo.working.unstaged.len(), ui_px(20.0), keep, |ui, index| {
                            let file = &repo.working.unstaged[index];
                            let is_selected = state.selected_files.contains(&file.path)
                                || unstaged_selected_path == Some(&file.path);
                            let (row_rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), ui_px(20.0)),
                                Sense::click(),
                            );
                            if is_selected {
                                paint_azzurrino_selection(ui.painter(), row_rect);
                                if state.scroll_to_selected {
                                    resp.scroll_to_me(None);
                                    state.scroll_to_selected = false;
                                }
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(crate::theme::RADIUS_SMALL),
                                    bg_hover(),
                                );
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }

                            if resp.clicked() {
                                let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                                let is_shift = ui.input(|i| i.modifiers.shift);
                                if let (true, Some(anchor)) = (is_shift, state.last_clicked_file.as_ref()) {
                                    let unstaged_paths: Vec<&str> = repo
                                        .working
                                        .unstaged
                                        .iter()
                                        .map(|f| f.path.as_str())
                                        .collect();
                                    if let (Some(a_idx), Some(c_idx)) = (
                                        unstaged_paths.iter().position(|p| *p == anchor),
                                        unstaged_paths
                                            .iter()
                                            .position(|p| *p == file.path.as_str()),
                                    ) {
                                        let (min, max) = (a_idx.min(c_idx), a_idx.max(c_idx));
                                        for path in &unstaged_paths[min..=max] {
                                            state.selected_files.insert(path.to_string());
                                        }
                                    } else {
                                        state.selected_files.insert(file.path.clone());
                                    }
                                } else if is_ctrl {
                                    if state.selected_files.contains(&file.path) {
                                        state.selected_files.remove(&file.path);
                                    } else {
                                        state.selected_files.insert(file.path.clone());
                                        state.last_clicked_file = Some(file.path.clone());
                                    }
                                } else {
                                    state.selected_files.clear();
                                    state.selected_files.insert(file.path.clone());
                                    state.last_clicked_file = Some(file.path.clone());
                                }
                                requested_action = Some(InspectorAction::SelectWorkingFile {
                                    file: file.clone(),
                                    is_staged: false,
                                });
                            }

                            // A double click is the row's + button, for a hand already on it.
                            let twice = crate::double_click::on(&resp, ("changed file", false, file.path.as_str()));
                            if twice && ui.input(|i| i.modifiers.is_none()) {
                                requested_action =
                                    Some(InspectorAction::StageFiles(vec![file.path.clone()]));
                            }

                            if resp.secondary_clicked()
                                && !state.selected_files.contains(&file.path)
                            {
                                state.selected_files.clear();
                                state.selected_files.insert(file.path.clone());
                                state.last_clicked_file = Some(file.path.clone());
                                requested_action = Some(InspectorAction::SelectWorkingFile {
                                    file: file.clone(),
                                    is_staged: false,
                                });
                            }

                            let f_path = file.path.clone();
                            crate::popup::window_sized_context_menu(&resp, ("working-file", false, &file.path), |ui| {
                                if repo.working.is_work_inside_submodule(&f_path) {
                                    if let Some(action) = work_inside_submodule_menu(ui, &f_path) {
                                        requested_action = Some(action);
                                    }
                                    return;
                                }
                                // A repository of its own, alone: its own menu. In a selection of
                                // several, the files' menu (Stage asks first, Discard keeps it).
                                if repo.working.is_nested_repository(&f_path)
                                    && !(state.selected_files.len() > 1
                                        && state.selected_files.contains(&f_path))
                                {
                                    let blocked = SubmoduleRows::of(repo, Some(&state.nested_reads))
                                        .nested_blocked(&f_path);
                                    if let Some(action) = nested_repository_menu(ui, &f_path, blocked) {
                                        requested_action = Some(action);
                                    }
                                    return;
                                }
                                // Made only while the menu shows: every row drawn made it, a pass
                                // over the whole list per row.
                                let unstaged_selected: Vec<String> = repo
                                    .working
                                    .unstaged
                                    .iter()
                                    .filter(|f| state.selected_files.contains(&f.path))
                                    .map(|f| f.path.clone())
                                    .collect();
                                let multi = unstaged_selected.len() > 1
                                    && state.selected_files.contains(&f_path);
                                let stash_targets = if multi {
                                    unstaged_selected.clone()
                                } else {
                                    vec![f_path.clone()]
                                };
                                // A gitlink's row is a repository's commit, no file: the file entries are off (review
                                // 2026-11-26, B23).
                                let rows = SubmoduleRows::of(repo, None).with_diff_shown(
                                    state.selected_file.as_ref().filter(|_| !state.is_staged),
                                    state.diff_content.as_deref(),
                                );
                                // In a selection, one gitlink among the files turns them off too.
                                let gitlink = if multi {
                                    unstaged_selected.iter().any(|path| rows.gitlink(path))
                                } else {
                                    rows.gitlink(&f_path)
                                };
                                if multi {
                                    if ui
                                        .button(format!(
                                            "Stage {} Selected Files",
                                            unstaged_selected.len()
                                        ))
                                        .clicked()
                                    {
                                        requested_action = Some(InspectorAction::StageFiles(
                                            unstaged_selected.clone(),
                                        ));
                                        crate::popup::close(ui);
                                    }
                                    if ui
                                        .button(crate::buttons::danger_item(
                                            format!("Discard Changes in {} Selected Files…", unstaged_selected.len()),
                                            true,
                                        ))
                                        .clicked()
                                    {
                                        requested_action = Some(InspectorAction::DiscardFiles(
                                            unstaged_selected.clone(),
                                        ));
                                        crate::popup::close(ui);
                                    }
                                } else {
                                    if ui.button("Stage File").clicked() {
                                        requested_action =
                                            Some(InspectorAction::StageFiles(vec![f_path.clone()]));
                                        crate::popup::close(ui);
                                    }
                                    if ui
                                        .button(crate::buttons::danger_item("Discard Changes...", true))
                                        .clicked()
                                    {
                                        requested_action =
                                            Some(InspectorAction::DiscardFiles(vec![
                                                f_path.clone(),
                                            ]));
                                        crate::popup::close(ui);
                                    }
                                }
                                ui.separator();
                                if gitlink
                                    && let Some(picked) = crate::inspector::gitlink_row_entries(ui, &f_path, multi)
                                    {
                                        requested_action = Some(picked);
                                    }
                                crate::buttons::ui_or_why(ui, gitlink.then_some(crate::inspector::SUBMODULE_FILES), |ui| {
                                    let stash_prompt_label = if multi {
                                        format!("Stash {} Selected Files…", stash_targets.len())
                                    } else {
                                        "Stash File…".to_string()
                                    };
                                    if ui.button(stash_prompt_label).clicked() {
                                        requested_action = Some(InspectorAction::StashFilesPrompt(stash_targets.clone()));
                                        crate::popup::close(ui);
                                    }
                                    let quick_stash_label = if multi {
                                        format!("Quick Stash {} Selected Files", stash_targets.len())
                                    } else {
                                        "Quick Stash File".to_string()
                                    };
                                    if ui.button(quick_stash_label).clicked() {
                                        requested_action = Some(InspectorAction::QuickStashFiles(stash_targets));
                                        crate::popup::close(ui);
                                    }
                                    if !multi && file_tree::take_from_branch_entry(ui) {
                                        requested_action =
                                            Some(InspectorAction::TakeFileFromBranch(f_path.clone()));
                                    }
                                    ui.separator();
                                    match crate::external_editor::file_menu_entries(ui) {
                                        Some(EditorChoice::BuiltIn) => {
                                            requested_action = Some(InspectorAction::OpenInEditor(f_path.clone()));
                                        }
                                        Some(EditorChoice::External) => {
                                            requested_action = Some(InspectorAction::OpenInExternalEditor(f_path.clone()));
                                        }
                                        None => {}
                                    }
                                    if !multi && crate::markdown::preview_entry(ui, &f_path) {
                                        requested_action = Some(InspectorAction::PreviewMarkdown {
                                            file: file.clone(),
                                            working_tree: true,
                                            staged: false,
                                        });
                                    }
                                    if !multi
                                        && crate::external_editor::diff_tool_entry(
                                            ui,
                                            crate::external_editor::OPEN_IN_DIFF_TOOL,
                                            diff_tool_blocked(file, false),
                                        )
                                    {
                                        requested_action = Some(InspectorAction::OpenInDiffTool {
                                            file: file.clone(),
                                            staged: Some(false),
                                        });
                                    }
                                });
                                if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
                                    requested_action = Some(InspectorAction::RevealInFolder(f_path.clone()));
                                    crate::popup::close(ui);
                                }
                                if ui
                                    .button(format!("Filter Graph by '{}'", f_path))
                                    .on_hover_text("Show only commits modifying this file in the commit graph")
                                    .clicked()
                                {
                                    requested_action = Some(InspectorAction::FilterGraphByPath(f_path.clone()));
                                    crate::popup::close(ui);
                                }
                                ui.separator();
                                crate::buttons::ui_or_why(ui, gitlink.then_some(crate::inspector::SUBMODULE_FILES), |ui| {
                                    render_gitignore_menu(
                                        ui,
                                        &f_path,
                                        &unstaged_selected,
                                        &mut requested_action,
                                    );
                                    ui.separator();
                                    render_local_ignore_menu(
                                        ui,
                                        &f_path,
                                        &unstaged_selected,
                                        &repo.working.unstaged,
                                        false,
                                        &repo.working.assume_unchanged,
                                        &repo.working.skip_worktree,
                                        &mut requested_action,
                                    );
                                    render_lfs_menu(ui, &repo.root, &f_path, &unstaged_selected, &mut requested_action);
                                });
                                ui.separator();
                                crate::buttons::copy_path_items(ui, &f_path);
                            });

                            let s_rect = Rect::from_min_size(
                                pos2(row_rect.left() + 3.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            paint_file_status(ui.painter(), s_rect, &file.status);

                            // File path text; a submodule with work inside says it, as git does.
                            let hint = SubmoduleRows::of(repo, None).hint(&file.path);
                            paint_row_path(ui, &resp, row_rect, 22.0, 44.0, file, is_selected, hint);

                            // Discard (✕) and Stage (+) buttons
                            let disc_rect = Rect::from_min_size(
                                pos2(row_rect.right() - 38.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            let disc_resp = row_action_button(
                                ui,
                                disc_rect,
                                Codicon::Discard,
                                danger(),
                                "Discard changes…",
                                &file.path,
                                off,
                            );
                            if disc_resp.clicked() {
                                requested_action =
                                    Some(InspectorAction::DiscardFiles(vec![file.path.clone()]));
                            }

                            let plus_rect = Rect::from_min_size(
                                pos2(row_rect.right() - 18.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            let plus_resp = row_action_button(
                                ui,
                                plus_rect,
                                Codicon::Plus,
                                success(),
                                "Stage",
                                &file.path,
                                off,
                            );
                            if plus_resp.clicked() {
                                requested_action =
                                    Some(InspectorAction::StageFiles(vec![file.path.clone()]));
                            }
                        });
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(4.0);

                    // Section 2: Staged Changes Header
                    let reveal = state.scroll_to_selected
                        && staged_selected_path.is_some_and(|path| {
                            repo.working.staged.iter().any(|file| file.path == path)
                        });
                    let mut staged_open = true;
                    ui.horizontal(|ui| {
                        let staged_count = repo.working.staged.len();
                        let avail_w = ui.available_width();

                        let staged_selected: Vec<String> = if staged_count > 0
                            && !state.selected_staged_files.is_empty()
                        {
                            repo.working
                                .staged
                                .iter()
                                .filter(|f| state.selected_staged_files.contains(&f.path))
                                .map(|f| f.path.clone())
                                .collect()
                        } else {
                            Vec::new()
                        };
                        let has_multi_selection = staged_selected.len() > 1;

                        // The widest labels whose buttons leave room for the title, measured.
                        let n = staged_selected.len();
                        let selection = |label: &str| {
                            if has_multi_selection {
                                vec![format!("{label} ({n})")]
                            } else {
                                Vec::new()
                            }
                        };
                        let buttons = if staged_count > 0 {
                            HeaderButtons::first_fitting(
                                ui,
                                vec![
                                    HeaderButtons::new(vec!["Unstage all".into()], selection("Unstage")),
                                    HeaderButtons::new(vec!["- All".into()], selection("Unstage")),
                                    HeaderButtons::new(vec!["- All".into()], selection("Sel")),
                                    HeaderButtons::new(vec!["- All".into()], Vec::new()),
                                ],
                                "Staged",
                                staged_count,
                                avail_w,
                            )
                        } else {
                            HeaderButtons::new(Vec::new(), Vec::new())
                        };

                        // The title in what the buttons leave, shortened to fit, then the
                        // buttons on the right (`panel_kit::header_row`).
                        staged_open = panel_kit::header_row(
                            ui,
                            crate::theme::list_row_h(),
                            buttons.size(ui),
                            |ui| {
                                let title = section_title(
                                    ui,
                                    "Staged",
                                    staged_count,
                                    ui.available_width(),
                                );
                                crate::disclosure::section_title(
                                    ui,
                                    section_id(ui.ctx(), STAGED_SECTION, &repo.root),
                                    egui::RichText::new(title).font(font_body()).strong(),
                                    success(),
                                    true,
                                    reveal,
                                )
                            },
                            |ui| {
                                let [unstage_all_label] = buttons.tinted.as_slice() else {
                                    return;
                                };
                                if off.is_some() {
                                    ui.disable();
                                }
                                if let [sel_label] = buttons.small.as_slice()
                                    && ui
                                        .small_button(sel_label)
                                        .on_hover_text("Unstage selected files")
                                        .clicked()
                                {
                                    requested_action =
                                        Some(InspectorAction::UnstageFiles(staged_selected));
                                }

                                // Unstaging loses nothing: the changes go back to the list
                                // above. Never the danger colour, which is Discard's.
                                if panel_kit::section_button(ui, unstage_all_label, warning(), true)
                                    .on_hover_text("Unstage every staged file: the changes stay in the working tree")
.on_disabled_hover_text(off.unwrap_or_default())
                                    .clicked()
                                {
                                    // Every path, made on the click, not every frame.
                                    let all_staged = repo
                                        .working
                                        .staged
                                        .iter()
                                        .map(|f| f.path.clone())
                                        .collect();
                                    requested_action =
                                        Some(InspectorAction::UnstageFiles(all_staged));
                                }
                            },
                        );
                    });

                    ui.add_space(2.0);

                    if !staged_open {
                        // Closed: only its header.
                        if reveal {
                            state.scroll_to_selected = false;
                        }
                    } else if repo.working.staged.is_empty() {
                        // The next step while there is something to stage; nothing to add
                        // to "Working tree clean" above otherwise.
                        if !repo.working.unstaged.is_empty() {
                            panel_kit::empty_note(
                                ui,
                                None,
                                "Nothing staged: + on a file adds it to the commit",
                            );
                        }
                    } else if state.tree_mode {
                        if state.cached_staged_files != repo.working.staged
                            || state.cached_staged_tree.is_none()
                        {
                            state.cached_staged_tree =
                                Some(TreeNode::build_tree(&repo.working.staged));
                            state.cached_staged_files = repo.working.staged.clone();
                        }
                        if let Some(ref tree) = state.cached_staged_tree {
                            for node in tree.values() {
                                let (file, act) = render_working_tree_node(
                                    ui,
                                    node,
                                    off,
                                    staged_selected_path,
                                    &mut state.selected_staged_files,
                                    &mut state.last_clicked_file,
                                    &repo.working.staged,
                                    true,
                                    &repo.working.assume_unchanged,
                                    &repo.working.skip_worktree,
                                    &mut state.staged_folders,
                                    &mut state.scroll_to_selected,
                                    SubmoduleRows::staged(repo).with_diff_shown(
                                        state.selected_file.as_ref().filter(|_| state.is_staged),
                                        state.diff_content.as_deref(),
                                    ),
                                );
                                if let Some(a) = act {
                                    requested_action = Some(a);
                                } else if let Some(f) = file {
                                    requested_action = Some(InspectorAction::SelectWorkingFile {
                                        file: f,
                                        is_staged: true,
                                    });
                                }
                            }
                        }
                    } else {
                        let keep = state.scroll_to_selected.then(|| repo.working.staged.iter().position(|file| state.selected_staged_files.contains(&file.path) || staged_selected_path == Some(&file.path))).flatten();
                        panel_kit::rows_in_view(ui, repo.working.staged.len(), ui_px(20.0), keep, |ui, index| {
                            let file = &repo.working.staged[index];
                            let is_selected = state.selected_staged_files.contains(&file.path)
                                || staged_selected_path == Some(&file.path);
                            let (row_rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), ui_px(20.0)),
                                Sense::click(),
                            );
                            if is_selected {
                                paint_azzurrino_selection(ui.painter(), row_rect);
                                if state.scroll_to_selected {
                                    resp.scroll_to_me(None);
                                    state.scroll_to_selected = false;
                                }
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(crate::theme::RADIUS_SMALL),
                                    bg_hover(),
                                );
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }

                            if resp.clicked() {
                                let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                                let is_shift = ui.input(|i| i.modifiers.shift);
                                if let (true, Some(anchor)) = (is_shift, state.last_clicked_file.as_ref()) {
                                    let staged_paths: Vec<&str> = repo
                                        .working
                                        .staged
                                        .iter()
                                        .map(|f| f.path.as_str())
                                        .collect();
                                    if let (Some(a_idx), Some(c_idx)) = (
                                        staged_paths.iter().position(|p| *p == anchor),
                                        staged_paths.iter().position(|p| *p == file.path.as_str()),
                                    ) {
                                        let (min, max) = (a_idx.min(c_idx), a_idx.max(c_idx));
                                        // The Staged list has its own selection.
                                        for path in &staged_paths[min..=max] {
                                            state.selected_staged_files.insert(path.to_string());
                                        }
                                    } else {
                                        state.selected_staged_files.insert(file.path.clone());
                                    }
                                } else if is_ctrl {
                                    if state.selected_staged_files.contains(&file.path) {
                                        state.selected_staged_files.remove(&file.path);
                                    } else {
                                        state.selected_staged_files.insert(file.path.clone());
                                        state.last_clicked_file = Some(file.path.clone());
                                    }
                                } else {
                                    state.selected_staged_files.clear();
                                    state.selected_staged_files.insert(file.path.clone());
                                    state.last_clicked_file = Some(file.path.clone());
                                }
                                requested_action = Some(InspectorAction::SelectWorkingFile {
                                    file: file.clone(),
                                    is_staged: true,
                                });
                            }

                            // A double click is the row's − button.
                            let twice = crate::double_click::on(&resp, ("changed file", true, file.path.as_str()));
                            if twice && ui.input(|i| i.modifiers.is_none()) {
                                requested_action =
                                    Some(InspectorAction::UnstageFiles(vec![file.path.clone()]));
                            }

                            if resp.secondary_clicked()
                                && !state.selected_staged_files.contains(&file.path)
                            {
                                state.selected_staged_files.clear();
                                state.selected_staged_files.insert(file.path.clone());
                                state.last_clicked_file = Some(file.path.clone());
                                requested_action = Some(InspectorAction::SelectWorkingFile {
                                    file: file.clone(),
                                    is_staged: true,
                                });
                            }

                            let f_path = file.path.clone();
                            crate::popup::window_sized_context_menu(&resp, ("working-file", true, &file.path), |ui| {
                                // Made only while the menu shows: every row drawn made it, a pass
                                // over the whole list per row.
                                let staged_selected: Vec<String> = repo
                                    .working
                                    .staged
                                    .iter()
                                    .filter(|f| state.selected_staged_files.contains(&f.path))
                                    .map(|f| f.path.clone())
                                    .collect();
                                let multi = staged_selected.len() > 1
                                    && state.selected_staged_files.contains(&f_path);
                                let stash_targets = if multi {
                                    staged_selected.clone()
                                } else {
                                    vec![f_path.clone()]
                                };
                                let rows = SubmoduleRows::staged(repo).with_diff_shown(
                                    state.selected_file.as_ref().filter(|_| state.is_staged),
                                    state.diff_content.as_deref(),
                                );
                                // In a selection, one gitlink among the files turns them off too.
                                let gitlink = if multi {
                                    staged_selected.iter().any(|path| rows.gitlink(path))
                                } else {
                                    rows.gitlink(&f_path)
                                };
                                if multi {
                                    if ui
                                        .button(format!(
                                            "Unstage {} Selected Files",
                                            staged_selected.len()
                                        ))
                                        .clicked()
                                    {
                                        requested_action = Some(InspectorAction::UnstageFiles(
                                            staged_selected.clone(),
                                        ));
                                        crate::popup::close(ui);
                                    }
                                } else if ui.button("Unstage File").clicked() {
                                    requested_action =
                                        Some(InspectorAction::UnstageFiles(vec![
                                            f_path.clone(),
                                        ]));
                                    crate::popup::close(ui);
                                }
                                ui.separator();
                                if gitlink
                                    && let Some(picked) = crate::inspector::gitlink_row_entries(ui, &f_path, multi)
                                    {
                                        requested_action = Some(picked);
                                    }
                                crate::buttons::ui_or_why(ui, gitlink.then_some(crate::inspector::SUBMODULE_FILES), |ui| {
                                    let stash_prompt_label = if multi {
                                        format!("Stash {} Selected Files…", stash_targets.len())
                                    } else {
                                        "Stash File…".to_string()
                                    };
                                    if ui.button(stash_prompt_label).clicked() {
                                        requested_action = Some(InspectorAction::StashFilesPrompt(stash_targets.clone()));
                                        crate::popup::close(ui);
                                    }
                                    let quick_stash_label = if multi {
                                        format!("Quick Stash {} Selected Files", stash_targets.len())
                                    } else {
                                        "Quick Stash File".to_string()
                                    };
                                    if ui.button(quick_stash_label).clicked() {
                                        requested_action = Some(InspectorAction::QuickStashFiles(stash_targets));
                                        crate::popup::close(ui);
                                    }
                                    if !multi && file_tree::take_from_branch_entry(ui) {
                                        requested_action =
                                            Some(InspectorAction::TakeFileFromBranch(f_path.clone()));
                                    }
                                    ui.separator();
                                    match crate::external_editor::file_menu_entries(ui) {
                                        Some(EditorChoice::BuiltIn) => {
                                            requested_action = Some(InspectorAction::OpenInEditor(f_path.clone()));
                                        }
                                        Some(EditorChoice::External) => {
                                            requested_action = Some(InspectorAction::OpenInExternalEditor(f_path.clone()));
                                        }
                                        None => {}
                                    }
                                    if !multi && crate::markdown::preview_entry(ui, &f_path) {
                                        requested_action = Some(InspectorAction::PreviewMarkdown {
                                            file: file.clone(),
                                            working_tree: true,
                                            staged: true,
                                        });
                                    }
                                    if !multi
                                        && crate::external_editor::diff_tool_entry(
                                            ui,
                                            crate::external_editor::OPEN_IN_DIFF_TOOL,
                                            diff_tool_blocked(file, true),
                                        )
                                    {
                                        requested_action = Some(InspectorAction::OpenInDiffTool {
                                            file: file.clone(),
                                            staged: Some(true),
                                        });
                                    }
                                });
                                if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
                                    requested_action = Some(InspectorAction::RevealInFolder(f_path.clone()));
                                    crate::popup::close(ui);
                                }
                                if ui
                                    .button(format!("Filter Graph by '{}'", f_path))
                                    .on_hover_text("Show only commits modifying this file in the commit graph")
                                    .clicked()
                                {
                                    requested_action = Some(InspectorAction::FilterGraphByPath(f_path.clone()));
                                    crate::popup::close(ui);
                                }
                                ui.separator();
                                crate::buttons::ui_or_why(ui, gitlink.then_some(crate::inspector::SUBMODULE_FILES), |ui| {
                                    render_local_ignore_menu(
                                        ui,
                                        &f_path,
                                        &staged_selected,
                                        &repo.working.staged,
                                        true,
                                        &repo.working.assume_unchanged,
                                        &repo.working.skip_worktree,
                                        &mut requested_action,
                                    );
                                    render_lfs_menu(ui, &repo.root, &f_path, &staged_selected, &mut requested_action);
                                });
                                ui.separator();
                                crate::buttons::copy_path_items(ui, &f_path);
                            });

                            let s_rect = Rect::from_min_size(
                                pos2(row_rect.left() + 3.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            paint_file_status(ui.painter(), s_rect, &file.status);

                            // File path text
                            paint_row_path(ui, &resp, row_rect, 22.0, 24.0, file, is_selected, None);

                            // Unstage button (-)
                            let btn_rect = Rect::from_min_size(
                                pos2(row_rect.right() - 20.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            let btn_resp = row_action_button(
                                ui,
                                btn_rect,
                                Codicon::Minus,
                                text_muted(),
                                "Unstage",
                                &file.path,
                                off,
                            );
                            if btn_resp.clicked() {
                                requested_action =
                                    Some(InspectorAction::UnstageFiles(vec![file.path.clone()]));
                            }
                        });
                    }
                    let ignored_count = repo.working.assume_unchanged.len() + repo.working.skip_worktree.len();
                    if ignored_count > 0 {
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);

                        // The title in what the button leaves, then the button on the right: a
                        // row wider than the panel makes egui move the panel's left edge, and the
                        // graph is then drawn over the inspector.
                        let restore_all = "Restore all";
                        let ignored_open = panel_kit::header_row(
                            ui,
                            crate::theme::list_row_h(),
                            panel_kit::buttons_size(ui, &[], &[restore_all]),
                            |ui| {
                                let title = format!("Locally Ignored Files ({})", ignored_count);
                                crate::disclosure::section_title(
                                    ui,
                                    section_id(ui.ctx(), IGNORED_SECTION, &repo.root),
                                    egui::RichText::new(title).font(font_body()).strong(),
                                    purple(),
                                    true,
                                    false,
                                )
                            },
                            |ui| {
                                if off.is_some() {
                                    ui.disable();
                                }
                                if ui
                                    .small_button(restore_all)
                                    .on_hover_text("Restore normal tracking for all locally ignored files")
                                    .clicked()
                                {
                                    requested_action = Some(InspectorAction::ClearAllLocallyIgnored);
                                }
                            },
                        );

                        ui.add_space(2.0);

                        // Only the rows in view are drawn: a monorepo can mark 100 000 files.
                        let assumed = repo.working.assume_unchanged.len();
                        let shown = if ignored_open { ignored_count } else { 0 };
                        panel_kit::rows_in_view(ui, shown, crate::theme::list_row_h(), None, |ui, index| {
                            let (path, is_assumed) = match repo.working.assume_unchanged.get(index) {
                                Some(path) => (path, true),
                                None => (&repo.working.skip_worktree[index - assumed], false),
                            };
                            let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), crate::theme::list_row_h()), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                            }

                            let (badge, badge_fill, badge_text) = if is_assumed {
                                ("assumed", crate::theme::tint(purple(), 35), purple())
                            } else {
                                ("skipped", crate::theme::tint(warning(), 35), warning())
                            };
                            let b_rect = Rect::from_min_size(pos2(row_rect.left() + 4.0, row_rect.center().y - 8.0), vec2(58.0, 16.0));
                            ui.painter().rect_filled(b_rect, CornerRadius::same(crate::theme::RADIUS_ROW), badge_fill);
                            ui.painter().text(b_rect.center(), Align2::CENTER_CENTER, badge, font_small(), badge_text);

                            // A long path stops before the button, its whole text on hover.
                            let x_rect = Rect::from_min_size(pos2(row_rect.right() - 20.0, row_rect.center().y - 8.0), vec2(16.0, 16.0));
                            let text_clip = Rect::from_min_max(row_rect.min, pos2(x_rect.left() - 4.0, row_rect.max.y));
                            let path_rect = ui.painter().with_clip_rect(text_clip.intersect(ui.clip_rect())).text(
                                pos2(row_rect.left() + 68.0, row_rect.center().y),
                                Align2::LEFT_CENTER,
                                path,
                                font_small(),
                                text_primary(),
                            );
                            if path_rect.right() > text_clip.right() {
                                resp.on_hover_text(path);
                            }

                            let x_resp = row_action_button(
                                ui,
                                x_rect,
                                Codicon::Close,
                                text_muted(),
                                "Restore normal tracking",
                                path,
                                off,
                            );
                            if x_resp.clicked() {
                                let paths = vec![path.clone()];
                                requested_action = Some(if is_assumed {
                                    InspectorAction::SetAssumeUnchanged { paths, assume: false }
                                } else {
                                    InspectorAction::SetSkipWorktree { paths, skip: false }
                                });
                            }
                        });
                    }
                });

            // Where the files end: the separator and the box below take the rest.
            let below_files = ui.cursor().top();
            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);

            // Pinned Bottom Commit Box (commit panel action area)
            let drawn_box = ui.vertical(|commit_ui| {
                let staged_count = repo.working.staged.len();
                let blocked = commit_unread(repo).or_else(|| commit_blocked(
                    &state.commit_message,
                    staged_count,
                    repo.working.unstaged.len(),
                    state.amend,
                    state.template_untouched(),
                ));
                let can_commit = blocked.is_none();

                let full_msg =
                    panel_kit::full_message(&state.commit_message, &state.commit_description);

                // Ctrl+Enter commits from the message, or from nowhere in particular; never from
                // another text field or a dialog, whose own Enter it is.
                let keys_here = state.message_focused
                    || (state.keys_free && !commit_ui.ctx().egui_wants_keyboard_input());
                if keys_here
                    && commit_ui.input(|i| {
                        (i.modifiers.command || i.modifiers.ctrl)
                            && i.key_pressed(egui::Key::Enter)
                    })
                {
                    match blocked {
                        None => {
                            requested_action = Some(InspectorAction::Commit {
                                message: full_msg.clone(),
                                amend: state.amend,
                                signoff: state.signoff,
                                gpg_sign: state.gpg_sign,
                                push: state.push_after_commit && can_push_now(repo),
                            });
                            state.commit_message.clear();
                            state.commit_description.clear();
                            state.commit_error = None;
                        }
                        // The keys did nothing: say why, where the button's label may be out
                        // of sight (the message box scrolled, the panel narrow).
                        Some(reason) if state.message_focused => {
                            requested_action =
                                Some(InspectorAction::CommitBlocked(reason.explanation()));
                        }
                        Some(_) => {}
                    }
                }

                // Header row: Commit Message + AI Assistant + Amend. The title shortens in the
                // room the buttons leave (a large interface text, a narrow inspector).
                crate::fit::row_with_trailing(
                    commit_ui,
                    "commit_box_header",
                    ui_px(60.0),
                    |ui| {
                        if !state.ai_commit_off
                            && ui.add_enabled(state.ai_commit_missing.is_none(), egui::Button::new("\u{E6A2} AI Generate"))
                            .on_hover_text("Sends the staged changes, or the others if nothing is staged, to the recipient named in Settings → AI Assistant")
                            .on_disabled_hover_text(state.ai_commit_missing.unwrap_or_default())
                            .clicked()
                        {
                            requested_action = Some(InspectorAction::GenerateAiCommitMessage);
                        }
                        if ui.add(crate::toggles::CheckBox::new(&mut state.amend, "Amend")).changed() {
                            requested_action = Some(InspectorAction::AmendToggled(state.amend));
                        }
                        if let Some(action) = previous_messages_menu(ui, state, &repo.root) {
                            requested_action = Some(action);
                        }
                        if let Some(action) = coauthors_menu(ui, state, repo) {
                            requested_action = Some(action);
                        }
                    },
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new("Commit Message")
                                    .font(font_body())
                                    .strong()
                                    .color(text_primary()),
                            )
                            .truncate(),
                        );
                    },
                );
                if state.amend && state.amend_published {
                    let top = commit_ui.cursor().top();
                    commit_ui.label(
                        egui::RichText::new(if state.push_after_commit {
                            "The last commit is already pushed: the push will ask to replace it on the remote (force push with lease)."
                        } else {
                            "The last commit is already pushed: amending it will need a force push."
                        })
                        .font(font_small())
                        .color(warning()),
                    );
                    state.amend_note_height = commit_ui.cursor().top() - top;
                }

                commit_ui.add_space(2.0);

                let editor = panel_kit::message_editor(
                    commit_ui,
                    "wip_commit_message",
                    &mut state.commit_message,
                    &mut state.commit_description,
                    &commit_message_hint(),
                    std::mem::take(&mut state.focus_message),
                );
                state.message_focused = editor.focused;
                if let Some(older) = editor.history_step {
                    state.step_history(&repo.root, older);
                }

                commit_ui.add_space(4.0);

                // Until ticked or unticked here, the box says what git will do: `commit.gpgSign`.
                if !state.gpg_sign_toggled {
                    state.gpg_sign = repo.identity.sign_commits;
                }
                // Commit options row: Sign-off, signing, and Push after the commit
                commit_ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
                    ui.add(crate::toggles::CheckBox::new(&mut state.signoff, "Sign-off"))
                        .on_hover_text("Append 'Signed-off-by: Author <email>' trailer to commit message (--signoff)");
                    if ui.add(crate::toggles::CheckBox::new(&mut state.gpg_sign, "Sign"))
                        .on_hover_text(signing_hint(&repo.identity))
                        .changed()
                    {
                        state.gpg_sign_toggled = true;
                    }
                    let push = ui
                        .add_enabled(
                            can_push_now(repo),
                            crate::toggles::CheckBox::new(&mut state.push_after_commit, "Push"),
                        )
                        .on_hover_text("Push the branch after each commit, as Push does: a push the remote refuses offers Pull first")
                        .on_disabled_hover_text("Push needs a remote and a branch checked out");
                    if push.changed() {
                        requested_action = Some(InspectorAction::PushAfterCommitToggled(
                            state.push_after_commit,
                        ));
                    }
                });
                // Said before the commit, not after git refuses it.
                state.setup_note_height = 0.0;
                if let Some((text, button)) = setup_note(repo, state) {
                    let top = commit_ui.cursor().top();
                    commit_ui.add_space(4.0);
                    commit_ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(text)
                                .font(font_small())
                                .color(warning()),
                        );
                        if ui.small_button(button).clicked() {
                            requested_action = Some(InspectorAction::OpenIdentitySettings);
                        }
                    });
                    state.setup_note_height = commit_ui.cursor().top() - top;
                }

                commit_ui.add_space(6.0);

                if let Some(error) = state.commit_error.clone() {
                    let note = commit_error_note(commit_ui, &error, state.commit_hook_stop.as_ref());
                    state.commit_error_height = note.height;
                    match note.clicked {
                        Some(CommitErrorClick::ShowOutput) => {
                            requested_action = Some(InspectorAction::ShowGitConsole);
                        }
                        Some(CommitErrorClick::Dismiss) => state.commit_error = None,
                        Some(CommitErrorClick::WithoutHooks) => {
                            requested_action = Some(InspectorAction::CommitWithoutHooks);
                        }
                        Some(CommitErrorClick::OpenHooksFolder) => {
                            requested_action = Some(InspectorAction::OpenHooksFolder);
                        }
                        None => {}
                    }
                    commit_ui.add_space(6.0);
                }

                // Full-width commit button
                let btn_text = if let Some(reason) = blocked {
                    reason.label().to_string()
                } else if state.amend {
                    if state.push_after_commit && can_push_now(repo) && state.amend_published {
                        // The push asks to replace the remote's version first.
                        "Amend Last Commit and Push…".to_string()
                    } else if state.push_after_commit && can_push_now(repo) {
                        "Amend Last Commit and Push".to_string()
                    } else {
                        "Amend Last Commit".to_string()
                    }
                } else {
                    format!(
                        "Commit {}changes to {} file{}",
                        if state.push_after_commit && can_push_now(repo) {
                            "and push "
                        } else {
                            ""
                        },
                        staged_count,
                        if staged_count == 1 { "" } else { "s" }
                    )
                };

                let width = commit_ui.available_width();
                let commit_button =
                    panel_kit::primary_button(commit_ui, &btn_text, can_commit, width);
                let commit_button = match blocked {
                    Some(reason) => commit_button.on_disabled_hover_text(reason.explanation()),
                    None => commit_button.on_hover_text(crate::keys::Shortcut::Commit.hint("Commit the staged changes")),
                };
                if commit_button.clicked() {
                    requested_action = Some(InspectorAction::Commit {
                        message: full_msg,
                        amend: state.amend,
                        signoff: state.signoff,
                        gpg_sign: state.gpg_sign,
                        push: state.push_after_commit && can_push_now(repo),
                    });
                    state.commit_message.clear();
                    state.commit_description.clear();
                    state.commit_error = None;
                }
            });
            // What it took this frame, with the separator above it and the spacing between
            // them: the next frame keeps that room for it, whatever wraps (the header's buttons
            // under the title in a narrow inspector, a large text).
            state.commit_box_drawn = drawn_box.response.rect.bottom() - below_files;
        });
    }

    requested_action
}

/// The clock button of the commit box's header: the messages written before in this repository,
/// newest first, to put one back in the box, and *Clear History*.
fn previous_messages_menu(
    ui: &mut Ui,
    state: &mut InspectorState,
    root: &str,
) -> Option<InspectorAction> {
    let count = state.message_history.messages(root).len();
    let button = crate::icons::codicon_icon_button_enabled(
        ui,
        Codicon::History,
        14.0,
        count > 0,
        "Previous Commit Messages (↑ / ↓ in the summary)",
    )
    .on_disabled_hover_text("No commit message written in this repository yet");
    let mut action = None;
    egui::Popup::menu(&button).show(|ui| {
        ui.set_max_width(ui_px(420.0));
        let mut chosen = None;
        for message in state.message_history.messages(root) {
            let (summary, _) = panel_kit::split_message(message);
            // The whole message on hover: the row shows its summary.
            let item = ui
                .add(egui::Button::new(summary).truncate())
                .on_hover_text(message.as_str());
            if item.clicked() {
                chosen = Some(message.clone());
            }
        }
        if let Some(message) = chosen {
            state.recall_message(&message);
            state.focus_message = true;
            crate::popup::close(ui);
        }
        ui.separator();
        if ui
            .button("Clear History")
            .on_hover_text("Forget the messages written in this repository")
            .clicked()
        {
            action = Some(InspectorAction::ClearMessageHistory);
            crate::popup::close(ui);
        }
    });
    action
}

/// How many authors the co-author menu lists at once.
const COAUTHORS_LISTED: usize = 8;

/// The person button of the commit box's header: the repository's authors, found as a name or an
/// email is typed, each added as a `Co-authored-by` trailer;
/// `Name <email>` typed by hand is added too. The authors are read on a thread the first
/// time the menu opens in a repository.
fn coauthors_menu(
    ui: &mut Ui,
    state: &mut InspectorState,
    repo: &RepoState,
) -> Option<InspectorAction> {
    let button = crate::icons::codicon_icon_button(
        ui,
        Codicon::Account,
        14.0,
        "Add a Co-Author (Co-authored-by)",
    );
    let mut action = None;
    let opened = button.clicked();
    if opened {
        state.coauthor_query.clear();
        if state.coauthors_of(&repo.root).is_none()
            && state.coauthors_loading.as_deref() != Some(repo.root.as_str())
        {
            action = Some(InspectorAction::LoadCoauthors);
        }
    }
    egui::Popup::menu(&button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(ui_px(320.0));
            let field = ui.add(
                egui::TextEdit::singleline(&mut state.coauthor_query)
                    .hint_text("Name or email, or Name <email>")
                    .desired_width(f32::INFINITY),
            );
            crate::icons::name_field(ui, &field, "Co-author");
            if opened {
                field.request_focus();
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let typed = ctrlgit_core::commit_message::typed_ident(&state.coauthor_query);
            let mut chosen = None;
            let mut first = None;
            match state.coauthors_of(&repo.root) {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("Reading the repository's authors…")
                                .font(font_small())
                                .color(text_muted()),
                        );
                    });
                }
                Some(authors) => {
                    let found = ctrlgit_core::commit_message::matching_authors(
                        authors,
                        &state.coauthor_query,
                        &repo.identity.email,
                        COAUTHORS_LISTED,
                    );
                    for author in &found {
                        let ident = author.ident();
                        let row = ui
                            .add(egui::Button::new(ident.as_str()).truncate())
                            .on_hover_text(format!(
                                "{} commit{} among the last {} read",
                                author.commits,
                                if author.commits == 1 { "" } else { "s" },
                                ctrlgit_core::commit_message::AUTHORS_COMMITS_READ
                            ));
                        if row.clicked() {
                            chosen = Some(ident.clone());
                        }
                        first.get_or_insert(ident);
                    }
                    if found.is_empty() && typed.is_none() {
                        ui.label(
                            egui::RichText::new("No author matches: type Name <email>")
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                }
            }
            if let Some(typed) = &typed
                && first.as_deref() != Some(typed.as_str())
                && ui.button(format!("Add {typed}")).clicked()
            {
                chosen = Some(typed.clone());
            }
            if enter && chosen.is_none() {
                chosen = first.or(typed);
            }
            if let Some(ident) = chosen {
                state.add_coauthor(&ident);
                state.coauthor_query.clear();
                crate::popup::close(ui);
            }
        });
    action
}

/// What is missing for git to make the commit as asked, said above the commit button with the
/// button that sets it up: no name or email, SSH signing without a key, or a commit template
/// that can't be read (git's own commit refuses to start then).
fn setup_note(repo: &RepoState, state: &InspectorState) -> Option<(String, &'static str)> {
    if repo.unread(RepoPart::Settings).is_some() {
        // The name is not known to be missing: the note above the graph says what is wrong.
        None
    } else if repo.identity.name.trim().is_empty() || repo.identity.email.trim().is_empty() {
        Some((
            "Git doesn't know your name and email yet: commits will be refused.".to_string(),
            "Set Name and Email…",
        ))
    } else if state.gpg_sign && signing_needs_a_key(&repo.identity) {
        Some((
            "Signing with SSH needs a key: none is set.".to_string(),
            "Choose a Signing Key…",
        ))
    } else if let Some(Err(error)) = repo
        .identity
        .commit_template
        .as_ref()
        .map(|template| &template.message)
    {
        Some((
            format!("Commit template (commit.template): {error}"),
            "Commit Template Settings…",
        ))
    } else {
        None
    }
}

/// Whether *Push* beside the commit button can push: a remote, and a branch checked out.
pub(crate) fn can_push_now(repo: &RepoState) -> bool {
    !repo.remotes.is_empty() && repo.branch.is_some()
}

/// What *Sign* does with the configuration as it is: which key, or how git finds one.
fn signing_hint(identity: &ctrlgit_core::types::Identity) -> String {
    let format = identity.signing_format.as_str();
    let what = match format {
        "ssh" => "SSH",
        "x509" => "X.509",
        _ => "GPG",
    };
    let key = identity.signing_key.trim();
    let key = if key.is_empty() {
        if format == "ssh" {
            "but no key is set: choose one in Settings".to_string()
        } else {
            "with the key matching your email".to_string()
        }
    } else {
        format!("with the key {key}")
    };
    format!(
        "Sign the commit using {what}, {key} (-S). Set in Settings → Git & Identity → Commit Signing"
    )
}

/// SSH signing has no key to fall back on: git refuses to sign without `user.signingKey`.
pub(crate) fn signing_needs_a_key(identity: &ctrlgit_core::types::Identity) -> bool {
    identity.signing_format == "ssh" && identity.signing_key.trim().is_empty()
}

/// The hint of the empty commit summary: "Summary (Ctrl+Enter to commit)".
pub fn commit_message_hint() -> String {
    format!(
        "Summary ({} to commit)",
        crate::keys::Shortcut::Commit.label()
    )
}

/// What to do about a commit git refused, for the failures that have one plain answer. Git's
/// own words (always English: `git::exec::english_messages`) follow it in the note.
pub(crate) fn commit_failure_hint(error: &str) -> Option<&'static str> {
    let said = |words: &[&str]| words.iter().any(|word| error.contains(word));
    if said(&[
        "Please tell me who you are",
        "empty ident name",
        "unable to auto-detect email address",
    ]) {
        Some(
            "Git doesn't know who you are yet: set your name and email in Settings → Git & Identity.",
        )
    } else if said(&["gpg failed to sign", "No secret key", "error: gpg"]) {
        Some(
            "The commit could not be signed: check the signing key in Settings → Git & Identity → Commit Signing, or untick Sign.",
        )
    } else if said(&[
        "nothing to commit",
        "no changes added to commit",
        "nothing added to commit",
    ]) {
        Some("Nothing was staged when git ran: stage the files again.")
    } else if said(&["pre-commit", "commit-msg", "prepare-commit-msg", " hook "]) {
        Some("A hook of this repository stopped the commit. Your message is back in the box.")
    } else {
        None
    }
}

#[cfg(test)]
mod commit_failure_tests {
    use super::commit_failure_hint;

    #[test]
    fn the_common_refusals_come_with_what_to_do() {
        let identity = "Commit failed: Author identity unknown\n\n*** Please tell me who you are.";
        assert!(commit_failure_hint(identity).is_some_and(|hint| hint.contains("Git & Identity")));
        let signing = "Commit failed: error: gpg failed to sign the data\nfatal: failed to write commit object";
        assert!(commit_failure_hint(signing).is_some_and(|hint| hint.contains("signed")));
        let hook =
            "Commit failed: subject must reference a ticket\nhint: the 'commit-msg' hook failed";
        assert!(commit_failure_hint(hook).is_some_and(|hint| hint.contains("hook")));
        let nothing = "Commit failed: nothing to commit, working tree clean";
        assert!(commit_failure_hint(nothing).is_some_and(|hint| hint.contains("staged")));
        // A path or a word that only contains "hook" is not a hook.
        assert_eq!(
            commit_failure_hint("Commit failed: error: unable to write src/webhooks/index.ts"),
            None
        );
        // What has no plain answer is left to git's own words.
        assert_eq!(
            commit_failure_hint("Commit failed: fatal: unable to write new index file"),
            None
        );
        // A disk failure while writing the commit is not a signing problem.
        assert_eq!(
            commit_failure_hint("Commit failed: fatal: failed to write commit object"),
            None
        );
    }
}

enum CommitErrorClick {
    ShowOutput,
    Dismiss,
    WithoutHooks,
    OpenHooksFolder,
}

struct CommitErrorNote {
    height: f32,
    clicked: Option<CommitErrorClick>,
}

/// The refused commit, above the commit button: what to do when it is known, git's words
/// (scrolling past a few lines, so a hook's long output never pushes the button away), the
/// way to the whole output and a way to put the note away.
fn commit_error_note(
    ui: &mut Ui,
    error: &str,
    hook: Option<&ctrlgit_core::hooks::HookStop>,
) -> CommitErrorNote {
    let mut clicked = None;
    // A hook's refusal is said as every hook note is, in the warning colour, with the hook's
    // own last lines; git's other refusals in the error colour, with git's words.
    let tint = if hook.is_some() { warning() } else { danger() };
    let frame = egui::Frame::new()
        .fill(mix(bg_primary(), tint, 0.10))
        .stroke(Stroke::new(1.0, mix(bg_primary(), tint, 0.45)))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(stop) = hook {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!(
                            "{} stopped the commit. Your message is back in the box.",
                            stop.who()
                        ))
                        .font(font_small())
                        .strong()
                        .color(text_primary()),
                    )
                    .wrap(),
                );
                ui.add_space(2.0);
            } else if let Some(hint) = commit_failure_hint(error) {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(hint)
                            .font(font_small())
                            .color(text_primary()),
                    )
                    .wrap(),
                );
                ui.add_space(2.0);
            }
            egui::ScrollArea::vertical()
                .id_salt("commit_error_text")
                .max_height(ui_px(46.0))
                .show(ui, |ui| match hook.filter(|stop| !stop.tail.is_empty()) {
                    Some(stop) => {
                        // One line each, as in every hook note: the whole line on hover.
                        for line in &stop.tail {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(line)
                                        .font(font_code())
                                        .color(text_primary()),
                                )
                                .truncate(),
                            )
                            .on_hover_text(line);
                        }
                    }
                    None => {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(error.trim())
                                    .font(font_small())
                                    .color(danger()),
                            )
                            .wrap(),
                        );
                    }
                });
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(stop) = hook {
                    let skipped = if stop.needs_all_hooks_off() {
                        "every hook of the repository"
                    } else {
                        "the pre-commit and commit-msg hooks (git commit --no-verify)"
                    };
                    if ui
                        .add(crate::buttons::tinted_button(
                            "Commit without hooks",
                            warning(),
                        ))
                        .on_hover_text(format!(
                            "Commit this message again, this once without {skipped}. \
                             The hooks stay in the repository."
                        ))
                        .clicked()
                    {
                        clicked = Some(CommitErrorClick::WithoutHooks);
                    }
                    if ui
                        .small_button("Open Hooks Folder")
                        .on_hover_text(
                            "Open the folder of this repository's hooks, to read or change them",
                        )
                        .clicked()
                    {
                        clicked = Some(CommitErrorClick::OpenHooksFolder);
                    }
                }
                if ui
                    .small_button("Show Output")
                    .on_hover_text(
                        "Open the Git Console, with everything git and its hooks printed",
                    )
                    .clicked()
                {
                    clicked = Some(CommitErrorClick::ShowOutput);
                }
                if ui.small_button("Dismiss").clicked() {
                    clicked = Some(CommitErrorClick::Dismiss);
                }
            });
        });
    CommitErrorNote {
        height: frame.response.rect.height(),
        clicked,
    }
}

/// Why the working changes can't be committed as they are, so the button and the keys can say
/// which of the two steps is missing instead of always asking for a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommitBlocked {
    /// No change at all, staged or not.
    NothingToCommit,
    /// Changes, none of them staged.
    NothingStaged,
    /// Something to commit, no summary line.
    NoSummary,
    /// The message is the commit template, unedited: git refuses it.
    TemplateUntouched,
    /// What is staged, or on which commit, could not be read.
    Unread(RepoPart),
}

impl CommitBlocked {
    /// The disabled button's text: the next step, in the button's own words.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::NothingToCommit => "Nothing to commit",
            Self::NothingStaged => "Stage files to commit",
            Self::NoSummary => "Write a summary to commit",
            Self::TemplateUntouched => "Edit the template to commit",
            Self::Unread(RepoPart::Changes) => "Can't read the changes",
            Self::Unread(RepoPart::Operation) => "Can't read the operation",
            Self::Unread(_) => "Can't read the commit checked out",
        }
    }

    /// The same as a sentence, for the tooltip and the status bar.
    pub(crate) fn explanation(self) -> &'static str {
        match self {
            Self::Unread(part) => crate::app::off_for_unread(part),
            Self::NothingToCommit => {
                "Nothing to commit: the working tree is clean. Tick Amend to change the last commit."
            }
            Self::NothingStaged => {
                "Nothing is staged: stage the files that belong in this commit (+ on a row, or Stage all)."
            }
            Self::NoSummary => "The commit needs a summary: write one in the first line.",
            Self::TemplateUntouched => {
                "The message is still the commit template (commit.template): git refuses a commit whose template was not edited."
            }
        }
    }
}

/// The commit box off because what it goes by could not be read (`RepoState::unread`).
pub(crate) fn commit_unread(repo: &RepoState) -> Option<CommitBlocked> {
    crate::app::unread_parts_of_command(crate::modals::PaletteCommand::Commit)
        .iter()
        .find(|part| repo.unread(**part).is_some())
        .map(|part| CommitBlocked::Unread(*part))
}

/// What keeps the commit box from committing, if anything. What is staged comes first: a
/// message typed over an empty index is the case the button used to explain wrongly.
pub(crate) fn commit_blocked(
    summary: &str,
    staged: usize,
    unstaged: usize,
    amend: bool,
    template_untouched: bool,
) -> Option<CommitBlocked> {
    if staged == 0 && !amend {
        Some(if unstaged == 0 {
            CommitBlocked::NothingToCommit
        } else {
            CommitBlocked::NothingStaged
        })
    } else if summary.trim().is_empty() {
        Some(CommitBlocked::NoSummary)
    } else if template_untouched && !amend {
        Some(CommitBlocked::TemplateUntouched)
    } else {
        None
    }
}

#[cfg(test)]
mod commit_blocked_tests {
    use super::*;

    #[test]
    fn the_commit_box_names_the_step_that_is_missing() {
        // Files first: a message over an empty index is not what is missing.
        assert_eq!(
            commit_blocked("A message", 0, 3, false, false),
            Some(CommitBlocked::NothingStaged)
        );
        assert_eq!(
            commit_blocked("", 0, 3, false, false),
            Some(CommitBlocked::NothingStaged)
        );
        assert_eq!(
            commit_blocked("A message", 0, 0, false, false),
            Some(CommitBlocked::NothingToCommit)
        );
        assert_eq!(
            commit_blocked("  ", 2, 0, false, false),
            Some(CommitBlocked::NoSummary)
        );
        assert_eq!(commit_blocked("A message", 2, 1, false, false), None);
        // Amending needs nothing staged, only a message.
        assert_eq!(commit_blocked("Reworded", 0, 0, true, false), None);
        assert_eq!(
            commit_blocked("", 0, 0, true, false),
            Some(CommitBlocked::NoSummary)
        );
        // The template as it was put in the box: git's "you did not edit the message". Amend
        // starts from the last commit's message, not from the template.
        assert_eq!(
            commit_blocked("feat: ", 2, 0, false, true),
            Some(CommitBlocked::TemplateUntouched)
        );
        assert_eq!(commit_blocked("feat: ", 0, 0, true, true), None);
        for reason in [
            CommitBlocked::NothingToCommit,
            CommitBlocked::NothingStaged,
            CommitBlocked::NoSummary,
            CommitBlocked::TemplateUntouched,
        ] {
            assert!(reason.label().ends_with("commit"), "{reason:?}");
            assert!(reason.explanation().len() > reason.label().len());
        }
    }
}

/// Why a file of the working tree can't go to the diff tool: `git difftool` compares tracked
/// files, and an untracked one is not in the index yet.
pub(crate) fn diff_tool_blocked(file: &FileChange, staged: bool) -> Option<&'static str> {
    (!staged && file.status.starts_with('?'))
        .then_some("An untracked file has no other version to compare: stage it first")
}

impl From<FileRowAction> for InspectorAction {
    fn from(action: FileRowAction) -> Self {
        match action {
            FileRowAction::Open(file) => InspectorAction::SelectFile(file),
            FileRowAction::OpenThisVersion(file) => InspectorAction::OpenFileAsCommitted(file),
            FileRowAction::OpenInDiffTool(file) => {
                InspectorAction::OpenInDiffTool { file, staged: None }
            }
            FileRowAction::OpenInEditor(path) => InspectorAction::OpenInEditor(path),
            FileRowAction::OpenInExternalEditor(path) => {
                InspectorAction::OpenInExternalEditor(path)
            }
            FileRowAction::RevealInFolder(path) => InspectorAction::RevealInFolder(path),
            FileRowAction::ApplyFromStash(file) => InspectorAction::ApplyStashFile(file),
            FileRowAction::FilterGraph(path) => InspectorAction::FilterGraphByPath(path),
            FileRowAction::RestoreVersion { file, before } => {
                InspectorAction::RestoreFileVersion { file, before }
            }
            FileRowAction::SaveVersionAs(file) => InspectorAction::SaveFileVersionAs(file),
            FileRowAction::PreviewMarkdown(file) => InspectorAction::PreviewMarkdown {
                file,
                working_tree: false,
                staged: false,
            },
        }
    }
}

/// What the unstaged rows of the submodules and of the nested repositories say: the
/// submodules, the paths listed only for the work inside them, and the untracked folders that
/// are repositories of their own. Empty for the staged list.
#[derive(Clone, Copy, Default)]
pub struct SubmoduleRows<'a> {
    pub submodules: &'a [ctrlgit_core::types::Submodule],
    pub work_inside: &'a [String],
    pub nested: &'a [String],
    /// The nested repositories without a commit, as the refresh found them.
    pub nested_without_commit: &'a [String],
    /// [`InspectorState::nested_reads`].
    pub nested_reads: Option<&'a HashMap<String, Option<&'static str>>>,
    /// The submodules declared, which are gitlinks in the index ([`SubmoduleRows::gitlink`]);
    /// the staged list has these alone.
    pub declared: &'a [ctrlgit_core::types::Submodule],
    /// The row selected, when its diff is a gitlink's (an embedded repository's too, which
    /// nothing else names): told once a frame by its diff's header.
    pub gitlink_shown: Option<&'a str>,
}

/// What a row that is a repository says beside its name: its icon, its words after the name,
/// and what its tooltip says it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowMark {
    pub icon: Codicon,
    pub words: &'static str,
    nested: bool,
}

impl RowMark {
    /// The row's tooltip.
    pub fn tooltip(&self, path: &str) -> String {
        if self.nested {
            format!(
                "{path}: a Git repository of its own, not a submodule. Git does not look inside \
                 it; open it to see its changes."
            )
        } else {
            format!("{path}: submodule ({})", self.words)
        }
    }
}

/// Why a nested repository with no commit can be neither staged nor added as a submodule.
pub(crate) const NESTED_NO_COMMIT_YET: &str =
    "It has no commit yet: open it and commit there first";

/// The words a nested repository's row says after its name.
pub const NESTED_REPOSITORY_WORDS: &str = "Git repository";

/// Why a submodule's row offers no stash, ignore or LFS entry: those act on files, and its files
/// are in the submodule (interface review of 0.33, A7).
pub const SUBMODULE_FILES: &str = "A submodule: open it to stash, ignore or lock its files";

impl<'a> SubmoduleRows<'a> {
    /// The unstaged list's, from the state shown.
    pub fn of(
        repo: &'a RepoState,
        nested_reads: Option<&'a HashMap<String, Option<&'static str>>>,
    ) -> Self {
        Self {
            submodules: &repo.submodules,
            work_inside: &repo.working.work_inside_submodules,
            nested: &repo.working.nested_repositories,
            nested_without_commit: &repo.working.nested_without_commit,
            nested_reads,
            declared: &repo.submodules,
            gitlink_shown: None,
        }
    }

    /// The staged list's: only what tells its gitlink rows.
    pub fn staged(repo: &'a RepoState) -> Self {
        Self {
            declared: &repo.submodules,
            ..Self::default()
        }
    }

    /// With the row selected, `selected`, whose diff `diff` is on screen: a gitlink when that
    /// diff says so ([`ctrlgit_core::ops::is_gitlink_diff`], a look at its header).
    pub fn with_diff_shown(mut self, selected: Option<&'a FileChange>, diff: Option<&str>) -> Self {
        self.gitlink_shown = selected
            .filter(|_| diff.is_some_and(ctrlgit_core::ops::is_gitlink_diff))
            .map(|file| file.path.as_str());
        self
    }

    /// Whether the row of `path` is a gitlink, a repository's commit recorded here (a
    /// submodule's entry, an embedded repository's): no file of its own, so the file entries
    /// of its menu are off (review 2026-11-26, B23).
    pub fn gitlink(&self, path: &str) -> bool {
        self.gitlink_shown == Some(path) || self.declared.iter().any(|sub| sub.path == path)
    }

    /// Why the nested repository `path` can be neither added as a submodule nor staged yet: as
    /// its panel's last read found ([`InspectorState::nested_reads`]), else as the refresh found
    /// (no commit yet; whether it runs commands of its own takes its panel's read). In memory.
    pub fn nested_blocked(&self, path: &str) -> Option<&'static str> {
        match self.nested_reads.and_then(|reads| reads.get(path)) {
            Some(read) => *read,
            None => self
                .nested_without_commit
                .iter()
                .any(|p| p == path)
                .then_some(NESTED_NO_COMMIT_YET),
        }
    }

    /// What the row of `path` says after its name: a submodule's state in `git status`'s words
    /// ("modified content", "new commits"), or that a folder is a Git repository of its own. A
    /// walk of the submodules and nested repositories (a handful) for a row drawn, nothing
    /// allocated.
    pub fn hint(&self, path: &str) -> Option<RowMark> {
        if self.nested.iter().any(|p| p == path) {
            return Some(RowMark {
                icon: Codicon::Repo,
                words: NESTED_REPOSITORY_WORDS,
                nested: true,
            });
        }
        self.submodules
            .iter()
            .find(|sub| sub.path == path)
            .and_then(|sub| sub.git_status_words())
            .map(|words| RowMark {
                icon: Codicon::Stack,
                words,
                nested: false,
            })
    }

    /// Whether `path` is an untracked folder that is a Git repository of its own.
    pub fn nested(&self, path: &str) -> bool {
        self.nested.iter().any(|p| p == path)
    }

    /// Whether `path` is listed only for the work inside its submodule.
    pub fn inside_only(&self, path: &str) -> bool {
        self.work_inside
            .binary_search_by(|p| p.as_str().cmp(path))
            .is_ok()
    }
}

/// The first entries of the menu of a gitlink's row: it opens as the repository it is, and
/// its file entries below are off, as said.
/// In a selection of several (`multi`), only that a repository's commit is among them.
pub(crate) fn gitlink_row_entries(ui: &mut Ui, path: &str, multi: bool) -> Option<InspectorAction> {
    let mut action = None;
    if !multi
        && ui
            .button(format!("{} Open Repository", Codicon::Folder.glyph()))
            .on_hover_text("Open the repository whose commit this row records in CtrlGit")
            .clicked()
    {
        action = Some(InspectorAction::OpenSubmodule(path.to_string()));
        crate::popup::close(ui);
    }
    ui.label(
        egui::RichText::new(if multi {
            "A repository's commit is selected: no file actions"
        } else {
            "A repository's commit, not a file: no file actions"
        })
        .font(font_small())
        .color(text_muted()),
    );
    action
}

/// The right-click menu of a row listed only for the work inside its submodule: that work is
/// committed or discarded in the submodule, so the file actions (stage, stash, ignore, edit)
/// don't apply; the folder's do.
pub(crate) fn work_inside_submodule_menu(ui: &mut Ui, path: &str) -> Option<InspectorAction> {
    let mut action = None;
    if ui
        .button(format!("{} Open Submodule", Codicon::Folder.glyph()))
        .on_hover_text("Open the submodule in CtrlGit, to commit its changes there")
        .clicked()
    {
        action = Some(InspectorAction::OpenSubmodule(path.to_string()));
        crate::popup::close(ui);
    }
    if ui
        .button(
            egui::RichText::new(format!(
                "{} Discard Submodule Changes\u{2026}",
                Codicon::Discard.glyph()
            ))
            .color(danger()),
        )
        .clicked()
    {
        action = Some(InspectorAction::DiscardFiles(vec![path.to_string()]));
        crate::popup::close(ui);
    }
    ui.separator();
    if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
        action = Some(InspectorAction::RevealInFolder(path.to_string()));
        crate::popup::close(ui);
    }
    crate::buttons::copy_path_items(ui, path);
    action
}

/// The right-click menu of an untracked folder that is a Git repository of its own (`nested/`):
/// it is opened, added as a submodule, staged as git would (an embedded repository, asked
/// first) or ignored; the file actions (edit, stash, history, discard, which never deletes a
/// repository) don't apply. `blocked`: why it can be neither added nor staged yet (no commit,
/// not trusted), when its panel's read found it; those two entries are then off, with why.
pub(crate) fn nested_repository_menu(
    ui: &mut Ui,
    path: &str,
    blocked: Option<&'static str>,
) -> Option<InspectorAction> {
    let mut action = None;
    if ui
        .button(format!("{} Open Repository", Codicon::Repo.glyph()))
        .on_hover_text("Open this repository in a CtrlGit tab, to see and commit its changes")
        .clicked()
    {
        action = Some(InspectorAction::OpenNestedRepository(path.to_string()));
        crate::popup::close(ui);
    }
    if ui
        .add_enabled(
            blocked.is_none(),
            egui::Button::new(format!(
                "{} Add as Submodule\u{2026}",
                Codicon::Stack.glyph()
            )),
        )
        .on_hover_text(
            "Record it as a submodule (git submodule add): this repository keeps its commit and \
             the URL it is cloned from",
        )
        .on_disabled_hover_text(blocked.unwrap_or_default())
        .clicked()
    {
        action = Some(InspectorAction::AddNestedAsSubmodule(path.to_string()));
        crate::popup::close(ui);
    }
    ui.separator();
    if ui
        .add_enabled(
            blocked.is_none(),
            egui::Button::new("Stage as Embedded Repository\u{2026}"),
        )
        .on_hover_text("What git add does: records its commit only, after asking")
        .on_disabled_hover_text(blocked.unwrap_or_default())
        .clicked()
    {
        action = Some(InspectorAction::StageFiles(vec![path.to_string()]));
        crate::popup::close(ui);
    }
    let pattern = ctrlgit_core::gitignore_path_pattern(path, true);
    if ui
        .button(format!("Add '{pattern}' to .gitignore"))
        .clicked()
    {
        action = Some(InspectorAction::AddToGitignore(pattern));
        crate::popup::close(ui);
    }
    ui.separator();
    if ui.button(crate::labels::REVEAL_IN_FILE_MANAGER).clicked() {
        action = Some(InspectorAction::RevealInFolder(path.to_string()));
        crate::popup::close(ui);
    }
    crate::buttons::copy_path_items(ui, path);
    action
}

/// A section's titles, longest first: "Unstaged Files (n)", "Unstaged (n)", "(n)". Each is
/// drawn after the section's arrow (`disclosure::section_title`).
fn section_titles(name: &str, count: usize) -> [String; 3] {
    [
        format!("{name} Files ({count})"),
        format!("{name} ({count})"),
        format!("({count})"),
    ]
}

/// How wide a section's title is drawn with its arrow, measured.
fn titled_width(ui: &Ui, title: &str) -> f32 {
    crate::disclosure::arrow_width(ui) + crate::fit::text_width(ui, title, font_body())
}

/// The longest of a section's titles that fits `width` with its arrow, measured: the title
/// beside its buttons.
fn section_title(ui: &Ui, name: &str, count: usize, width: f32) -> String {
    let [full, medium, short] = section_titles(name, count);
    [full, medium]
        .into_iter()
        .find(|title| titled_width(ui, title) <= width)
        .unwrap_or(short)
}

/// The labels of a section header's buttons: its tinted ones (`panel_kit::section_button`), then
/// the small ones of a selection. `words`: the tinted ones say what they do in words, not with an
/// icon or a sign ("Discard", not ✕; "Unstage all", not "- All").
struct HeaderButtons {
    tinted: Vec<String>,
    small: Vec<String>,
    words: bool,
}

impl HeaderButtons {
    fn new(tinted: Vec<String>, small: Vec<String>) -> Self {
        let words = tinted
            .iter()
            .all(|label| label.chars().next().is_some_and(char::is_alphabetic));
        Self {
            tinted,
            small,
            words,
        }
    }

    /// How wide the buttons are laid out side by side, the spacing between them included, and
    /// how tall the tallest is (`panel_kit::buttons_size`).
    fn size(&self, ui: &Ui) -> egui::Vec2 {
        let tinted: Vec<&str> = self.tinted.iter().map(String::as_str).collect();
        let small: Vec<&str> = self.small.iter().map(String::as_str).collect();
        panel_kit::buttons_size(ui, &tinted, &small)
    }

    /// How wide the buttons are laid out side by side, the spacing between them included.
    fn width(&self, ui: &Ui) -> f32 {
        self.size(ui).x
    }

    /// The buttons of a header `width` wide beside the title of section `name`, from `sets`
    /// (widest first, the last one the set that gives way: a selection's buttons left out). The
    /// first in words that leaves room for the arrow and "Unstaged Files (n)", else for the arrow
    /// and "Unstaged (n)"; else the first that leaves room for the arrow and "(n)"; else the last
    /// set. The title then takes what
    /// is left (`section_title`).
    fn first_fitting(ui: &Ui, mut sets: Vec<Self>, name: &str, count: usize, width: f32) -> Self {
        let fallback = sets.pop().expect("a set of labels to fall back on");
        let gap = ui.spacing().item_spacing.x;
        let widths: Vec<f32> = sets.iter().map(|set| set.width(ui)).collect();
        let rooms: Vec<f32> = section_titles(name, count)
            .iter()
            .map(|title| width - titled_width(ui, title) - gap)
            .collect();
        let fits = |index: usize, room: f32| widths[index] <= room;
        let in_words = rooms[..2]
            .iter()
            .find_map(|&room| (0..sets.len()).find(|&i| sets[i].words && fits(i, room)));
        let any = || (0..sets.len()).find(|&i| fits(i, rooms[2]));
        match in_words.or_else(any) {
            Some(index) => sets.swap_remove(index),
            None => fallback,
        }
    }
}

/// The path of a flat list's row, between `left` and `right` from the row's edges: the folders
/// quieter than the file's name, which stays whole when the path has to be shortened. `suffix`:
/// what a submodule's or a nested repository's row says after it, with its icon.
#[allow(clippy::too_many_arguments)]
fn paint_row_path(
    ui: &Ui,
    resp: &egui::Response,
    row_rect: Rect,
    left: f32,
    right: f32,
    file: &FileChange,
    is_selected: bool,
    suffix: Option<RowMark>,
) {
    // The file's icon (a submodule's or a repository's), then its path.
    let icon = crate::theme::icon_px();
    let icon_rect = Rect::from_center_size(
        pos2(row_rect.left() + left + icon / 2.0, row_rect.center().y),
        crate::theme::icon_size(),
    );
    if let Some(mark) = suffix {
        crate::icons::paint_codicon(ui.painter(), icon_rect, mark.icon, accent());
    } else {
        file_tree::paint_file_icon(ui.painter(), icon_rect, &file.path);
    }
    let left = left + icon + 6.0;
    let path = file.display_path();
    if let Some(mark) = suffix {
        // A nested repository's path is shown without its slash: the words say what it is.
        let shown = if mark.nested {
            path.trim_end_matches('/')
        } else {
            &path
        };
        crate::fit::paint_name_and_suffix(
            ui.painter(),
            row_rect.left() + left,
            row_rect.center().y,
            row_rect.right() - right,
            shown,
            font_small(),
            if is_selected {
                text_bright()
            } else {
                text_primary()
            },
            mark.words,
            font_small(),
            text_muted(),
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &*path));
        if resp.hovered() {
            resp.clone().on_hover_text(mark.tooltip(&path));
        }
        return;
    }
    let shortened = crate::fit::paint_path(
        ui.painter(),
        row_rect.left() + left,
        row_rect.center().y,
        row_rect.width() - left - right,
        &path,
        font_small(),
        text_muted(),
        if is_selected {
            text_bright()
        } else {
            text_primary()
        },
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &*path));
    if shortened {
        resp.clone().on_hover_text(&*path);
    }
}

/// Whether `file` is the `selected` one of a commit's files.
fn is_file(selected: Option<&FileChange>, file: &FileChange) -> bool {
    selected.is_some_and(|s| s.path == file.path && s.status == file.status)
}

/// One file of the commit details' flat list, what the list belongs to in `of`; returns what
/// a click or its menu asked for. Drawn by `panel_kit::rows_in_view`, which leaves out the rows
/// out of view.
fn commit_file_row(
    ui: &mut Ui,
    file: &FileChange,
    selected: Option<&FileChange>,
    of: FilesOf,
    scroll_to_selected: &mut bool,
) -> Option<FileRowAction> {
    let is_selected = is_file(selected, file);
    let (row_rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), ui_px(20.0)), Sense::click());
    if is_selected {
        paint_azzurrino_selection(ui.painter(), row_rect);
        if *scroll_to_selected {
            resp.scroll_to_me(None);
            *scroll_to_selected = false;
        }
    } else if resp.hovered() {
        ui.painter().rect_filled(
            row_rect,
            CornerRadius::same(crate::theme::RADIUS_SMALL),
            bg_hover(),
        );
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let s_rect = egui::Rect::from_min_size(
        egui::pos2(row_rect.left() + 2.0, row_rect.center().y - 8.0),
        vec2(16.0, 16.0),
    );
    paint_file_status(ui.painter(), s_rect, &file.status);

    paint_row_path(ui, &resp, row_rect, 24.0, 0.0, file, is_selected, None);
    let mut action = resp.clicked().then(|| FileRowAction::Open(file.clone()));
    crate::popup::window_sized_context_menu(&resp, ("commit-file", &file.path), |ui| {
        file_tree::commit_file_menu(ui, file, of, &mut action)
    });
    action
}

/// Heading above a stash's untracked files (saved by `git stash -u` in its third parent), which
/// `git stash apply` restores as untracked files.
fn untracked_files_heading(ui: &mut Ui, d: &CommitDetail) {
    let count = d.untracked.as_ref().map_or(0, |u| u.files.len());
    ui.add_space(6.0);
    ui.label(egui::RichText::new(format!("Untracked Files ({count})")).font(font_small()).strong())
        .on_hover_text("Files that were not tracked by Git when the stash was saved; applying the stash restores them");
    ui.add_space(2.0);
}

/// The files a menu of a file list acts on: the selection when the file clicked is in it and it
/// has several, else the file clicked (interface review 0.33, B6).
fn menu_targets<'a>(file_path: &str, selected: &'a [String]) -> std::borrow::Cow<'a, [String]> {
    if selected.len() > 1 && selected.iter().any(|p| p == file_path) {
        selected.into()
    } else {
        vec![file_path.to_string()].into()
    }
}

/// Context submenu for Git LFS file locking and pattern tracking. Lock and Unlock act on the
/// files selected that Git LFS tracks as git's attributes say ([`lfs_reads::tracked`]), and show
/// only when there is one (interface review 0.33, B6 and X15; the targeted review of 0.33, I4).
/// *Track* is not offered for a file LFS tracks already.
pub fn render_lfs_menu(
    ui: &mut Ui,
    root: &str,
    file_path: &str,
    selected: &[String],
    requested_action: &mut Option<InspectorAction>,
) {
    if root.is_empty() {
        return;
    }
    // Both read on a thread, from the moment the file's menu opens: what is not known yet is not
    // drawn, and comes with the answer.
    let Some(lfs) = lfs_reads::local_state(ui.ctx(), root) else {
        return;
    };
    if lfs.installed || lfs.has_lfs_attributes {
        let tracked = lfs_reads::tracked(ui.ctx(), root, &menu_targets(file_path, selected));
        ui.menu_button(crate::labels::GIT_LFS_SUBMENU, |ui| {
            let known = tracked.is_some();
            let tracked = tracked.as_deref().map_or(&[][..], Vec::as_slice);
            if !tracked.is_empty() {
                let (lock, unlock) = if tracked.len() == 1 {
                    (
                        crate::labels::LOCK_LFS_FILE.to_string(),
                        crate::labels::UNLOCK_LFS_FILE.to_string(),
                    )
                } else {
                    (
                        crate::labels::lock_lfs_files(tracked.len()),
                        crate::labels::unlock_lfs_files(tracked.len()),
                    )
                };
                if ui
                    .button(format!("\u{E308} {lock}"))
                    .on_hover_text(
                        "Lock on the LFS server, so that no one else can push changes to it",
                    )
                    .clicked()
                {
                    *requested_action = Some(InspectorAction::LfsLockFiles(tracked.to_vec()));
                    crate::popup::close(ui);
                }
                if ui
                    .button(format!("\u{E306} {unlock}"))
                    .on_hover_text("Release your lock on the LFS server")
                    .clicked()
                {
                    *requested_action = Some(InspectorAction::LfsUnlockFiles(tracked.to_vec()));
                    crate::popup::close(ui);
                }
            }
            if let Some(ext) = std::path::Path::new(file_path)
                .extension()
                .and_then(|e| e.to_str())
            {
                let pat = format!("*.{ext}");
                if lfs.tracked_patterns.iter().any(|p| p == &pat) {
                    if ui.button(format!("Untrack '{pat}' from Git LFS")).clicked() {
                        lfs_reads::read_again(ui.ctx());
                        *requested_action = Some(InspectorAction::LfsUntrackPattern(pat));
                        crate::popup::close(ui);
                    }
                } else if known
                    && !tracked.iter().any(|path| path == file_path)
                    && ui.button(format!("Track '{pat}' with Git LFS")).clicked()
                {
                    lfs_reads::read_again(ui.ctx());
                    *requested_action = Some(InspectorAction::LfsTrackPattern(pat));
                    crate::popup::close(ui);
                }
            }
            ui.separator();
            if ui
                .button(format!("\u{E1CA} {}", crate::labels::MANAGE_LFS_LOCKS))
                .clicked()
            {
                *requested_action = Some(InspectorAction::OpenLfsLocksModal);
                crate::popup::close(ui);
            }
        });
    }
}

/// Context submenu to assume-unchanged or skip-worktree on files: the files selected, or the one
/// clicked (interface review 0.33, B6). An entry undoes a flag when every one of them has it.
/// Only the files the index has: `git update-index` refuses the whole command for a file it
/// lacks (an untracked file, a deletion staged), marking none; the title counts the others, and
/// with none the submenu is not drawn (the targeted review of 0.33, minor 28). `files` is the
/// list the menu is in, the staged one when `staged`.
#[allow(clippy::too_many_arguments)]
pub fn render_local_ignore_menu(
    ui: &mut Ui,
    file_path: &str,
    selected: &[String],
    files: &[ctrlgit_core::FileChange],
    staged: bool,
    assume_unchanged: &[String],
    skip_worktree: &[String],
    requested_action: &mut Option<InspectorAction>,
) {
    let picked = menu_targets(file_path, selected);
    let not_in_index: std::collections::HashSet<&str> = files
        .iter()
        .filter(|f| {
            if staged {
                f.status == "D"
            } else {
                f.status == "?"
            }
        })
        .map(|f| f.path.as_str())
        .collect();
    let paths: Vec<String> = picked
        .iter()
        .filter(|path| !not_in_index.contains(path.as_str()))
        .cloned()
        .collect();
    if paths.is_empty() {
        return;
    }
    // Sets: a selection of thousands of files against as many flagged ones, every frame the
    // menu is open.
    let has_all = |flagged: &[String]| {
        let flagged: std::collections::HashSet<&str> = flagged.iter().map(String::as_str).collect();
        paths.iter().all(|path| flagged.contains(path.as_str()))
    };
    let is_assumed = has_all(assume_unchanged);
    let is_skipped = has_all(skip_worktree);
    let title = if paths.len() > 1 {
        format!("Local Ignore: {} Files", paths.len())
    } else if picked.len() > 1 {
        "Local Ignore: 1 File".to_string()
    } else {
        "Local Ignore (update-index)".to_string()
    };

    ui.menu_button(title, |ui| {
        if !is_assumed {
            if ui
                .button("Assume Unchanged (--assume-unchanged)")
                .on_hover_text("Ignore local modifications without changing .gitignore")
                .clicked()
            {
                *requested_action = Some(InspectorAction::SetAssumeUnchanged {
                    paths: paths.clone(),
                    assume: true,
                });
                crate::popup::close(ui);
            }
        } else if ui
            .button("Stop Assuming Unchanged (--no-assume-unchanged)")
            .on_hover_text("Track local changes again")
            .clicked()
        {
            *requested_action = Some(InspectorAction::SetAssumeUnchanged {
                paths: paths.clone(),
                assume: false,
            });
            crate::popup::close(ui);
        }

        if !is_skipped {
            if ui
                .button("Skip Worktree (--skip-worktree)")
                .on_hover_text("Tell git not to update these files from the working tree")
                .clicked()
            {
                *requested_action = Some(InspectorAction::SetSkipWorktree {
                    paths: paths.clone(),
                    skip: true,
                });
                crate::popup::close(ui);
            }
        } else if ui
            .button("Stop Skipping Worktree (--no-skip-worktree)")
            .on_hover_text("Update these files from the working tree again")
            .clicked()
        {
            *requested_action = Some(InspectorAction::SetSkipWorktree {
                paths: paths.clone(),
                skip: false,
            });
            crate::popup::close(ui);
        }
    });
}

/// Context submenu to add file, extension, or directory patterns to `.gitignore`.
pub fn render_gitignore_menu(
    ui: &mut Ui,
    file_path: &str,
    selected_files: &[String],
    requested_action: &mut Option<InspectorAction>,
) {
    if selected_files.len() > 1 && selected_files.contains(&file_path.to_string()) {
        ui.menu_button("Add to .gitignore", |ui| {
            if ui
                .button(format!("Add {} Selected Files", selected_files.len()))
                .clicked()
            {
                let patterns: Vec<String> = selected_files
                    .iter()
                    .map(|p| ctrlgit_core::gitignore_path_pattern(p, false))
                    .collect();
                *requested_action = Some(InspectorAction::AddToGitignoreMultiple(patterns));
                crate::popup::close(ui);
            }
        });
    } else {
        let opts = ctrlgit_core::GitignoreOptions::for_path(file_path);
        ui.menu_button("Add to .gitignore", |ui| {
            if ui.button(format!("File '{}'", opts.file_pattern)).clicked() {
                *requested_action =
                    Some(InspectorAction::AddToGitignore(opts.file_pattern.clone()));
                crate::popup::close(ui);
            }
            if let Some(ext) = &opts.ext_pattern
                && ui.button(format!("All '{}' Files", ext)).clicked()
            {
                *requested_action = Some(InspectorAction::AddToGitignore(ext.clone()));
                crate::popup::close(ui);
            }
            if let Some(dir) = &opts.dir_pattern
                && ui.button(format!("Directory '{}'", dir)).clicked()
            {
                *requested_action = Some(InspectorAction::AddToGitignore(dir.clone()));
                crate::popup::close(ui);
            }
            if let Some(top_dir) = &opts.top_dir_pattern
                && Some(top_dir) != opts.dir_pattern.as_ref()
                && ui.button(format!("Top Directory '{}'", top_dir)).clicked()
            {
                *requested_action = Some(InspectorAction::AddToGitignore(top_dir.clone()));
                crate::popup::close(ui);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 2026-11-18, B18: a commit's files arrive sorted, and from
    /// `CommitTrees::FILES_OFF_THREAD` files with their trees, which the panel then draws
    /// instead of building them on the frame the details arrive.
    #[test]
    fn a_commit_with_many_files_comes_with_its_trees() {
        let detail = |files: usize| CommitDetail {
            hash: format!("c{files}"),
            parents: Vec::new(),
            author: "".into(),
            email: "".into(),
            date: 0,
            subject: String::new(),
            committer: String::new(),
            committer_email: String::new(),
            commit_date: 0,
            body: String::new(),
            files: (0..files)
                .rev()
                .map(|i| FileChange {
                    status: "M".to_string(),
                    path: format!("dir{}/file{i}.txt", i % 7),
                    old_path: None,
                })
                .collect(),
            untracked: None,
            signature_status: Default::default(),
            signer: None,
            key: None,
        };
        let mut few = detail(3);
        assert!(CommitTrees::of_detail(&mut few).is_none());
        let paths: Vec<&str> = few.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            ["dir0/file0.txt", "dir1/file1.txt", "dir2/file2.txt"]
        );

        let mut many = detail(CommitTrees::FILES_OFF_THREAD);
        let trees = CommitTrees::of_detail(&mut many).expect("built where read");
        let mut state = InspectorState::default();
        state.take_trees(trees);
        assert_eq!(
            state.cached_commit_hash.as_deref(),
            Some(many.hash.as_str())
        );
        let tree = state.cached_commit_tree.as_ref().unwrap();
        assert_eq!(tree.len(), 7, "one folder per directory");
        let files: usize = tree
            .values()
            .map(|node| match node {
                TreeNode::Folder { file_count, .. } => *file_count,
                TreeNode::File { .. } => 1,
            })
            .sum();
        assert_eq!(files, CommitTrees::FILES_OFF_THREAD);
    }

    #[test]
    fn whether_the_commit_is_on_head_follows_the_commit_head_and_rows() {
        use ctrlgit_core::types::Row;
        let row = |hash: &str, parents: &[&str]| {
            std::sync::Arc::new(Row {
                hash: hash.into(),
                parents: parents.iter().map(|p| p.to_string()).collect(),
                author: "".into(),
                email: "".into(),
                date: 0,
                subject: String::new(),
                description: String::new(),
                walked_at: Default::default(),
            })
        };
        let mut repo = RepoState {
            rows: vec![
                row("c", &["b"]),
                row("d", &["a"]),
                row("b", &["a"]),
                row("a", &[]),
            ]
            .into(),
            ..RepoState::default()
        };
        // What the panel asks: whatever walks the rows (here, `is_ancestor` itself).
        let on_head = |state: &mut InspectorState, repo: &RepoState, hash: &str, head: &str| {
            on_head(
                state,
                repo,
                &|a, d| crate::branch_menu::is_ancestor(repo, a, d),
                hash,
                head,
            )
        };
        let mut state = InspectorState::default();
        assert!(on_head(&mut state, &repo, "a", "b"));
        assert!(!on_head(&mut state, &repo, "d", "b"));
        assert!(on_head(&mut state, &repo, "d", "d"), "another HEAD");

        // Rows read again (b rewritten on top of d): the answer is found again.
        assert!(!on_head(&mut state, &repo, "d", "b"));
        std::sync::Arc::make_mut(&mut repo.rows.edit()[2]).parents = vec!["d".into()];
        assert!(
            !on_head(&mut state, &repo, "d", "b"),
            "found once for the same rows"
        );
        state.rows_epoch += 1;
        assert!(on_head(&mut state, &repo, "d", "b"));
    }

    #[test]
    fn whether_the_commit_is_on_head_is_kept_or_asked_again_over_rows_appended() {
        use crate::branch_menu::Ancestry;
        use crate::graph::full_layout::FullLayout;
        use ctrlgit_core::types::Row;
        use std::cell::Cell;
        let row = |hash: &str, parents: &[&str]| {
            std::sync::Arc::new(Row {
                hash: hash.into(),
                parents: parents.iter().map(|p| p.to_string()).collect(),
                author: "".into(),
                email: "".into(),
                date: 0,
                subject: String::new(),
                description: String::new(),
                walked_at: Default::default(),
            })
        };
        // HEAD `c` on `b`, `d` a side branch off `a`; the first page holds `c` and `d`.
        let all = [
            row("c", &["b"]),
            row("d", &["a"]),
            row("b", &["a"]),
            row("a", &[]),
        ];
        // The panel's state and the graph's answers over the first page.
        let first_page = |state: &mut InspectorState, ancestry: &mut Ancestry| {
            *state = InspectorState::default();
            *ancestry = Ancestry::default();
            RepoState {
                rows: all[..2].to_vec().into(),
                head: Some("c".into()),
                ..RepoState::default()
            }
        };
        // A page appended: the panel told, the graph's answers too (as its map is extended).
        let append = |state: &mut InspectorState, ancestry: &mut Ancestry, repo: &mut RepoState| {
            repo.rows.append(all[2..].to_vec());
            state.rows_appended(state.rows_epoch, state.rows_epoch + 1);
            state.rows_epoch += 1;
            ancestry.rows_appended();
        };
        let asked = Cell::new(0);
        // What the graph answers, with its map of the rows.
        let graph = |ancestry: &Ancestry, repo: &RepoState, a: &str, d: &str| {
            asked.set(asked.get() + 1);
            let index = FullLayout::index_of(&repo.rows);
            ancestry.is_ancestor(&repo.rows, repo.head.as_deref(), &index, a, d)
        };
        let on_head =
            |state: &mut InspectorState, ancestry: &Ancestry, repo: &RepoState, hash: &str| {
                on_head(state, repo, &|a, d| graph(ancestry, repo, a, d), hash, "c")
            };
        let walked = |repo: &RepoState, hash: &str| {
            crate::branch_menu::is_ancestor(repo, hash, "c") != Some(false)
        };
        let mut state = InspectorState::default();
        let mut ancestry = Ancestry::default();

        // Known from the first page: `b` is HEAD's parent. Kept, and what walking the
        // longer rows answers.
        let mut repo = first_page(&mut state, &mut ancestry);
        assert!(on_head(&mut state, &ancestry, &repo, "b"));
        append(&mut state, &mut ancestry, &mut repo);
        assert_eq!(state.cached_on_head.as_ref().unwrap().2, state.rows_epoch);
        let before = asked.get();
        assert_eq!(
            on_head(&mut state, &ancestry, &repo, "b"),
            walked(&repo, "b")
        );
        assert_eq!(asked.get(), before, "not asked again");

        // Not known from the first page (HEAD's history leaves it at `b`): shown as on HEAD
        // until the rows tell. Asked again once a page is appended, where the rows reachable
        // from HEAD go on over the page instead of walking them all again.
        let mut repo = first_page(&mut state, &mut ancestry);
        assert!(on_head(&mut state, &ancestry, &repo, "d"));
        assert_eq!(state.cached_on_head.as_ref().unwrap().3, None);
        assert_eq!(ancestry.walks(), 1);
        let before = asked.get();
        assert!(
            !state.catch_up_on_head(state.rows_epoch, repo.rows.len(), |a, d| graph(
                &ancestry, &repo, a, d
            )),
            "not asked again over the same rows"
        );
        assert_eq!(asked.get(), before);
        append(&mut state, &mut ancestry, &mut repo);
        assert!(on_head(&mut state, &ancestry, &repo, "d"), "still unknown");
        assert!(
            !state.catch_up_on_head(state.rows_epoch + 1, repo.rows.len(), |a, d| graph(
                &ancestry, &repo, a, d
            ))
        );
        assert!(
            state.catch_up_on_head(state.rows_epoch, repo.rows.len(), |a, d| graph(
                &ancestry, &repo, a, d
            ))
        );
        assert!(
            !on_head(&mut state, &ancestry, &repo, "d"),
            "found by going on"
        );
        assert_eq!(state.cached_on_head.as_ref().unwrap().3, Some(false));
        assert_eq!(ancestry.walks(), 1, "the rows were not walked again");
        assert!(
            !state.catch_up_on_head(state.rows_epoch, repo.rows.len() + 1, |a, d| graph(
                &ancestry, &repo, a, d
            )),
            "known"
        );

        // Known not to be on HEAD once the rows hold all of HEAD's history: kept over the
        // next page.
        state.rows_appended(state.rows_epoch, state.rows_epoch + 1);
        state.rows_epoch += 1;
        assert_eq!(state.cached_on_head.as_ref().unwrap().2, state.rows_epoch);
        assert!(!on_head(&mut state, &ancestry, &repo, "d"));

        // An answer is kept only for the rows it was found in.
        state.rows_appended(state.rows_epoch + 1, state.rows_epoch + 2);
        assert_ne!(
            state.cached_on_head.as_ref().unwrap().2,
            state.rows_epoch + 2
        );
    }

    #[test]
    fn test_multi_commit_detail_rendering() {
        let ctx = egui::Context::default();
        let mut state = InspectorState::default();
        let repo = RepoState::default();
        let multi_detail = MultiCommitDetail {
            count: 3,
            pair: false,
            base: "abc123456789".to_string(),
            target: "def987654321".to_string(),
            files: vec![
                FileChange {
                    path: "crates/core/src/ops.rs".to_string(),
                    status: "M".to_string(),
                    old_path: None,
                },
                FileChange {
                    path: "crates/ui/src/app.rs".to_string(),
                    status: "M".to_string(),
                    old_path: None,
                },
            ],
            loading: false,
        };

        let mut output = ctx.run_ui(Default::default(), |ui| {
            let act = render_inspector(
                ui,
                &mut state,
                &repo,
                &|_, _| None,
                None,
                Some(&multi_detail),
            );
            assert!(act.is_none());
        });
        output.textures_delta.clear();
    }

    #[test]
    fn test_wip_rendering_layout() {
        let ctx = egui::Context::default();
        let mut state = InspectorState::default();
        let mut repo = RepoState::default();
        for i in 0..30 {
            repo.working.unstaged.push(FileChange {
                path: format!("file_{}.rs", i),
                status: "M".to_string(),
                old_path: None,
            });
        }

        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_height(800.0);
            let act = render_inspector(ui, &mut state, &repo, &|_, _| None, None, None);
            assert!(act.is_none());
        });
        output.textures_delta.clear();
    }
}
