use crate::branch_menu::{BranchAction, branch_drag_and_drop, local_branch_menu};
use crate::icons::*;
use crate::inspector::file_tree::{
    FolderHeights, RepoTreeAction, TreeNode, expanded_shape, render_repo_tree_node_actions,
};
use crate::theme::*;
use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::types::{NoCommit, RefOnNoCommit, RepoPart, RepoState};
use egui::{Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::collections::HashSet;

/// The row at the top of a section whose list could not be read (`RepoState::unread`), with git's words
/// on hover; the rows under it are the ones last read. Whether it was drawn: the list is then not
/// known to be empty.
fn unread_row(ui: &mut Ui, repo: &RepoState, part: RepoPart) -> bool {
    let Some(unread) = repo.unread(part) else {
        return false;
    };
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui_codicon(ui, Codicon::Warning, ui_px(13.0), warning());
        let text = egui::RichText::new(crate::app::cannot_read(part))
            .font(font_small())
            .color(warning());
        ui.add(egui::Label::new(text).truncate()).on_hover_ui(|ui| {
            ui.label(format!(
                "{}\n\nFix the cause and refresh ({}) to read the list again.",
                unread.why,
                crate::keys::Shortcut::Refresh.label()
            ));
        });
    });
    true
}

/// How many entries a section's header counts: none said for a list never read.
fn listed(repo: &RepoState, part: RepoPart, count: impl Into<Count>) -> Option<Count> {
    let never_read = repo.unread(part).is_some_and(|unread| !unread.kept);
    (!never_read).then(|| count.into())
}

/// How many rows a section has, and how many of them the filter leaves: said on its header, also while
/// it is closed.
#[derive(Clone, Copy)]
struct Count {
    all: usize,
    matching: Option<usize>,
}

impl From<usize> for Count {
    fn from(all: usize) -> Self {
        Self {
            all,
            matching: None,
        }
    }
}

impl Count {
    fn text(self) -> String {
        match self.matching {
            Some(matching) if self.all > 0 => format!("({matching}/{})", self.all),
            _ => format!("({})", self.all),
        }
    }
}

/// What *Filter refs* leaves of each section it filters.
#[derive(Clone, Copy, Default)]
pub struct FilterMatches {
    local: usize,
    remote: usize,
    tags: usize,
    submodules: usize,
    worktrees: usize,
}

impl FilterMatches {
    fn of(repo: &RepoState, filter_lower: &str) -> Self {
        let has = |name: &str| name.to_lowercase().contains(filter_lower);
        Self {
            local: repo.branches.iter().filter(|b| has(&b.name)).count(),
            remote: (repo.remote_branches.iter())
                .filter(|b| has(&b.name))
                .count(),
            tags: repo.tags.iter().filter(|t| has(&t.name)).count()
                + (repo.remote_only_tags.iter())
                    .filter(|t| has(&t.name))
                    .count(),
            submodules: repo.submodules.iter().filter(|s| has(&s.path)).count(),
            worktrees: (repo.worktrees.iter())
                .filter(|wt| has(&worktree_row_name(wt, &worktree_folder(wt))) || has(&wt.path))
                .count(),
        }
    }
}

/// [`FilterMatches`] of a filter over the lists at these places: counted again when either is another,
/// not every frame over every reference.
pub type MatchesKept = (String, [(usize, usize); 6], FilterMatches);

/// The name of a worktree's folder.
fn worktree_folder(wt: &ctrlgit_core::types::Worktree) -> String {
    let folder = std::path::Path::new(&wt.path).file_name();
    folder
        .and_then(|n| n.to_str())
        .unwrap_or(&wt.path)
        .to_string()
}

mod branch_tree;
pub mod keys;

/// The Stashes section's button that looks for lost stashes and commits.
pub const FIND_DROPPED_STASHES: &str = "Find dropped stashes";

pub enum SidebarAction {
    SelectCommit(String),
    /// A remote branch or a tag, by its full name and the commit it is on, unless it is on none
    /// ([`RepoState::on_no_commit`]).
    SelectRef {
        full: String,
        hash: String,
    },
    /// Open the Reflog Explorer on the commits nothing reaches any more.
    FindLostCommits,
    /// The Sparse Checkout window, from the Files tab.
    OpenSparseCheckout,
    /// Replace this file with its version on a branch or tag chosen next.
    TakeFileFromBranch(String),
    /// Lock (`lock`) or unlock a file on the Git LFS server.
    LfsLock {
        path: String,
        lock: bool,
    },
    CheckoutBranch(String),
    CreateBranchPrompt(String),
    CreateTagPrompt(String),
    /// Solo mode on a remote branch (`origin/topic`).
    SoloRemoteBranch(String),
    ExitSolo,
    ToggleMuteBranch(String),
    ToggleMuteAllLocalBranches,
    ToggleMuteAllRemoteBranches,
    ToggleMuteRemoteGroup(String),
    /// The eye of a branch folder (`feature/` in LOCAL, `origin/feature/` in REMOTE): hides
    /// `branches`, or shows them when all are hidden.
    ToggleMuteBranchFolder {
        folder: String,
        branches: Vec<String>,
    },
    ToggleHideTags,
    ToggleHideStashes,
    ToggleMuteTag(String),
    ToggleMuteStash(String),
    MergeBranch(String),
    /// An action on one local branch, from its menu or a drag and drop.
    Branch(BranchAction),
    RebaseOnto(String),
    FastForward(String),
    CopyBranchName(String),
    /// Copy a path relative to the repository (a submodule's).
    /// `full`: the path on the disk, not the one in the repository.
    CopyPath {
        path: String,
        full: bool,
    },
    DeleteRemoteBranch(String),
    CheckoutTag(String),
    ViewTagDetails(String),
    /// Recreate a tag that exists only on a remote.
    FetchRemoteTag {
        remote: String,
        tag: String,
    },
    DeleteRemoteTagPrompt(String),
    /// A tag only a remote has, deleted from that remote (interface review 0.33, B8).
    DeleteRemoteTagFrom {
        tag: String,
        remote: String,
    },
    DeleteTag(String),
    PushTag(String),
    CopyTagName(String),
    UpdateSubmodule {
        path: String,
        recursive: bool,
    },
    AddSubmodulePrompt,
    SyncSubmodule(String),
    SyncAllSubmodules,
    UpdateAllSubmodules,
    DeinitSubmodulePrompt(String),
    OpenSubmodule(String),
    /// *Edit Submodule…*: its URL, branch and path, and its actions, in a dialog.
    EditSubmodule(String),
    /// *Discard Submodule Changes…*: what goes is read first, then asked.
    DiscardSubmodulePrompt(String),
    /// *Delete Submodule…*: `deinit` and `git rm`, asked first.
    DeleteSubmodulePrompt(String),
    /// `git submodule update --init --remote` of one submodule.
    UpdateSubmoduleFromRemote(String),
    RevealPath(String),
    TerminalPath(String),
    EditorPath(String),
    ApplyStash(String),
    /// Take back the apply of this stash, which git left in conflict (`ops::undo_stash_apply`).
    UndoStashApply,
    PopStash(String),
    DropStash(String),
    BranchFromStashPrompt(String),
    /// Export the stash with this hash as a patch file.
    ExportStashPatch(String),
    StashPrompt,
    ClearStashes,
    // Remote Management Actions
    AddRemotePrompt,
    EditRemoteUrlPrompt(String),
    RenameRemotePrompt(String),
    RemoveRemotePrompt(String),
    PruneRemote(String),
    FetchRemote(String),
    // Patch & Archive Actions
    ExportArchive(String),
    // Repo Header & Switcher Actions
    /// Open a repository in a tab of its own (the one it has, or a new one).
    OpenRepo(String),
    /// Open a repository in the current tab, in place of the one shown there.
    OpenRepoHere(String),
    /// Add a repository as a tab without leaving the current one.
    OpenRepoInBackground(String),
    /// Remove a repository from CtrlGit's list (the ✕ of its row, *Remove from CtrlGit*); one
    /// open in a tab is closed too.
    RemoveRepo(String),
    /// Move a repository of the Repositories view to another category.
    MoveRepoToCategory {
        path: String,
        category: String,
    },
    AddRepoPrompt,
    CloneRepoPrompt,
    // Worktree Actions
    OpenWorktree(String),
    /// Open a worktree in the current tab, in place of the repository shown.
    OpenWorktreeHere(String),
    /// Add a worktree as a tab without leaving the current one.
    OpenWorktreeInBackground(String),
    /// *Remove Worktree…*, with its branch (`delete_branch`) and that branch on its remote
    /// (`delete_remote`) ticked as the menu entry chosen says.
    RemoveWorktreePrompt {
        path: String,
        delete_branch: bool,
        delete_remote: bool,
    },
    PruneWorktrees,
    /// Add a worktree checking out this reference (the current branch when `None`).
    AddWorktreePrompt(Option<String>),
    LockWorktreePrompt(String),
    UnlockWorktree(String),
    // Forge / Pull Request Actions
    /// A pull request's number, its source branch and the fork that branch is in (empty for
    /// this repository; [`ctrlgit_core::forge::PullRequestItem::head_repo`]).
    CheckoutPullRequest(u64, String, String),
    RefreshPullRequests,
    /// The `+` of the PULL REQUESTS section: *Create Pull Request* for the branch checked out.
    CreatePullRequestForCurrentBranch,
    /// Show one pull request: the pull requests dialog, filtered to it.
    ShowPullRequest(u64),
    OpenPullRequestsModal,
    ViewPullRequestWeb(String),
    CopyPullRequestUrl(String),
    OpenIntegrationsSettings,
    // File Explorer Actions
    OpenFile(String),
    /// Show a Markdown file of the working tree in the preview.
    PreviewMarkdown(String),
    EditFile(String),
    /// A file of the repository (its path in it), in the external editor of Settings.
    OpenFileExternally(String),
    FilterGraphByPath(String),
    // Rows picked together (Ctrl/Shift+click), from their menu or the Delete key.
    /// The stashes by their commits.
    DropStashes(Vec<String>),
    DeleteBranches(Vec<String>),
    /// *Clean Up Branches…*: the merged and gone ones, listed to tick and delete together.
    CleanUpBranches,
    DeleteTags(Vec<String>),
    PushTags(Vec<String>),
    DeleteRemoteBranches(Vec<String>),
}

/// The sections whose rows can be picked together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickKind {
    Local,
    Remote,
    Tag,
    Stash,
}

impl PickKind {
    /// "3 stashes", "1 branch".
    fn count(self, n: usize) -> String {
        let (one, many) = match self {
            PickKind::Local => ("branch", "branches"),
            PickKind::Remote => ("remote branch", "remote branches"),
            PickKind::Tag => ("tag", "tags"),
            PickKind::Stash => ("stash", "stashes"),
        };
        format!("{n} {}", if n == 1 { one } else { many })
    }
}

/// Rows of one section picked with Ctrl+click (one more or one less) and Shift+click (a run
/// from the last one clicked), to drop or delete them together.
#[derive(Default)]
pub struct Picks {
    pub kind: Option<PickKind>,
    pub names: Vec<String>,
    anchor: Option<String>,
    /// The rows of the sections in the order drawn last frame, and this frame so far: where
    /// a Shift+click run goes.
    order: Vec<(PickKind, String)>,
    drawing: Vec<(PickKind, String)>,
}

impl Picks {
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn clear(&mut self) {
        self.kind = None;
        self.names.clear();
        self.anchor = None;
    }

    pub fn contains(&self, kind: PickKind, name: &str) -> bool {
        self.kind == Some(kind) && self.names.iter().any(|n| n == name)
    }

    /// Notes a row as drawn, in order.
    fn drawn(&mut self, kind: PickKind, name: &str) {
        self.drawing.push((kind, name.to_string()));
    }

    fn next_frame(&mut self) {
        self.order = std::mem::take(&mut self.drawing);
    }

    /// Handles a click on a row: Ctrl (Cmd) adds or removes it, Shift picks the run from the
    /// last one clicked. Returns whether it was such a pick; a plain click drops the picks.
    fn click(&mut self, ui: &Ui, kind: PickKind, name: &str) -> bool {
        let (command, shift) =
            ui.input(|i| (i.modifiers.command || i.modifiers.ctrl, i.modifiers.shift));
        if !command && !shift {
            self.clear();
            self.anchor = Some(name.to_string());
            return false;
        }
        if self.kind != Some(kind) {
            self.names.clear();
            if self
                .anchor
                .as_deref()
                .is_some_and(|a| !self.order.iter().any(|(k, n)| *k == kind && n == a))
            {
                self.anchor = None;
            }
        }
        self.kind = Some(kind);
        if shift {
            let rows: Vec<&String> = self
                .order
                .iter()
                .filter(|(k, _)| *k == kind)
                .map(|(_, n)| n)
                .collect();
            let at = |n: &str| rows.iter().position(|r| r.as_str() == n);
            match (self.anchor.as_deref().and_then(at), at(name)) {
                (Some(a), Some(b)) => {
                    let run = rows[a.min(b)..=a.max(b)].iter().map(|n| n.to_string());
                    if !command {
                        self.names.clear();
                    }
                    for n in run {
                        if !self.names.contains(&n) {
                            self.names.push(n);
                        }
                    }
                }
                _ => {
                    self.names = vec![name.to_string()];
                    self.anchor = Some(name.to_string());
                }
            }
        } else {
            if let Some(pos) = self.names.iter().position(|n| n == name) {
                self.names.remove(pos);
            } else {
                // A Ctrl+click after a plain one picks both, as in a file manager.
                if self.names.is_empty()
                    && let Some(anchor) = self.anchor.clone()
                    && anchor != name
                    && self.order.iter().any(|(k, n)| *k == kind && *n == anchor)
                {
                    self.names.push(anchor);
                }
                self.names.push(name.to_string());
            }
            self.anchor = Some(name.to_string());
        }
        if self.names.is_empty() {
            self.kind = None;
        }
        true
    }

    /// The picked names in the order the section shows them.
    fn ordered(&self) -> Vec<String> {
        let kind = self.kind;
        let at = |name: &String| {
            self.order
                .iter()
                .position(|(k, n)| Some(*k) == kind && n == name)
                .unwrap_or(usize::MAX)
        };
        let mut names = self.names.clone();
        names.sort_by_key(at);
        names
    }

    /// Forgets picked refs that no longer exist (dropped, deleted, renamed).
    fn retain_existing(&mut self, repo: &RepoState) {
        let Some(kind) = self.kind else { return };
        self.names.retain(|name| match kind {
            PickKind::Stash => repo.stashes.iter().any(|s| &s.hash == name),
            PickKind::Local => repo.branches.iter().any(|b| &b.name == name),
            PickKind::Remote => repo.remote_branches.iter().any(|b| &b.name == name),
            PickKind::Tag => repo.tags.iter().any(|t| &t.name == name),
        });
        if self.names.is_empty() {
            self.kind = None;
        }
    }

    /// What the Delete key, or the menu's first entry, does to the picked rows.
    fn delete_action(&self) -> Option<SidebarAction> {
        let names = self.ordered();
        Some(match self.kind? {
            PickKind::Stash => SidebarAction::DropStashes(names),
            PickKind::Local => SidebarAction::DeleteBranches(names),
            PickKind::Tag => SidebarAction::DeleteTags(names),
            PickKind::Remote => SidebarAction::DeleteRemoteBranches(names),
        })
    }

    /// The menu of a picked row while more than one is picked; `None` otherwise, for the row's
    /// own menu.
    fn menu(
        &mut self,
        ui: &mut Ui,
        kind: PickKind,
        name: &str,
        current_branch: Option<&str>,
    ) -> Option<Option<SidebarAction>> {
        if self.names.len() < 2 || !self.contains(kind, name) {
            return None;
        }
        let mut action = None;
        let what = kind.count(self.names.len());
        ui.label(
            egui::RichText::new(format!("{what} picked"))
                .font(font_heading())
                .color(text_bright()),
        );
        ui.separator();
        match kind {
            PickKind::Stash => {
                if ui
                    .button(crate::buttons::danger_item(
                        format!("\u{E4A6} {}", crate::labels::drop_stashes(self.names.len())),
                        true,
                    ))
                    .clicked()
                {
                    action = self.delete_action();
                }
            }
            PickKind::Local => {
                let current = current_branch.filter(|c| self.names.iter().any(|n| n == c));
                let deletable: Vec<String> = self
                    .ordered()
                    .into_iter()
                    .filter(|n| Some(n.as_str()) != current)
                    .collect();
                let label = format!("\u{E4A6} Delete {}", kind.count(deletable.len()));
                let resp = crate::buttons::add_or_why(
                    ui,
                    deletable
                        .is_empty()
                        .then_some("Only the branch checked out is picked, and it is kept"),
                    egui::Button::new(egui::RichText::new(label).color(danger())),
                );
                let resp = match current {
                    Some(c) => resp.on_hover_text(format!("'{c}' is checked out and is kept")),
                    None => resp,
                };
                if resp.clicked() {
                    action = Some(SidebarAction::DeleteBranches(deletable));
                }
            }
            PickKind::Tag => {
                if ui.button(format!("\u{E4C0} Push {what}")).clicked() {
                    action = Some(SidebarAction::PushTags(self.ordered()));
                }
                if ui
                    .button(egui::RichText::new(format!("\u{E4A6} Delete {what}")).color(danger()))
                    .clicked()
                {
                    action = self.delete_action();
                }
            }
            PickKind::Remote => {
                if ui
                    .button(
                        egui::RichText::new(format!("\u{E4A6} Delete {what} on the remote"))
                            .color(danger()),
                    )
                    .clicked()
                {
                    action = self.delete_action();
                }
            }
        }
        ui.separator();
        if ui.button("\u{E1CA} Copy Names").clicked() {
            let names = self.ordered();
            let said = match names.as_slice() {
                [one] => format!("Copied the name: {one}"),
                many => format!("Copied {} names", many.len()),
            };
            crate::buttons::copy_with_status(ui.ctx(), names.join("\n"), said);
            crate::popup::close(ui);
        }
        if ui
            .button(format!(
                "\u{E4F6} {}",
                crate::keys::Shortcut::Escape.hint("Clear Selection")
            ))
            .clicked()
        {
            self.clear();
            crate::popup::close(ui);
        }
        if action.is_some() {
            crate::popup::close(ui);
        }
        Some(action)
    }
}

/// Paints a picked row.
fn paint_picked(ui: &Ui, row_rect: Rect) {
    ui.painter().rect_filled(
        row_rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        bg_selected(),
    );
    ui.painter().rect_stroke(
        row_rect,
        CornerRadius::same(crate::theme::RADIUS_ROW),
        Stroke::new(1.0, accent()),
        egui::StrokeKind::Inside,
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Refs,
    Explorer,
}

#[derive(Clone)]
struct RepoDragPayload {
    path: String,
}

pub struct SidebarState {
    pub tab: SidebarTab,
    /// What the repository list, the files tab and the refs tab are filtered by: one apart
    /// from the others, as they filter different things.
    pub repos_filter: String,
    pub files_filter: String,
    pub refs_filter: String,
    /// What it leaves of each section ([`FilterMatches`]).
    pub filter_matches: Option<MatchesKept>,
    pub muted_branches: HashSet<String>,
    pub muted_tags: HashSet<String>,
    pub muted_stashes: HashSet<String>,
    pub hide_tags: bool,
    pub hide_stashes: bool,
    pub branches_open: bool,
    pub remotes_open: bool,
    pub tags_open: bool,
    pub worktrees_open: bool,
    pub submodules_open: bool,
    pub stashes_open: bool,
    pub pull_requests_open: bool,
    /// The sections (in the order of `SECTION_KEYS`) whose header takes its open state from
    /// the field above when it is next drawn, over what egui remembers of it: set when
    /// `config.json` is read again (*Retry*).
    pub sections_from_config: [bool; 7],
    pub pull_requests: Vec<ctrlgit_core::forge::PullRequestItem>,
    pub pull_requests_loading: bool,
    pub pull_requests_loaded: bool,
    pub pull_requests_error: Option<String>,
    /// The repository is on a Bitbucket server no account of Settings answers for: what that
    /// means for its pull requests, said above them with the button to add one.
    pub pull_requests_account_note: Option<String>,
    pub forge_provider: ctrlgit_core::forge::ForgeProvider,
    pub pull_requests_filter_state: Option<String>,
    pub pull_requests_limit: Option<usize>,
    pub pull_requests_include_drafts: Option<bool>,
    /// The CI status of the branches pushed and of the pull requests, read by the app.
    pub ci: crate::ci_marks::CiMarks,
    /// Why CI status stopped reading (a rate limit, a private repository without an account),
    /// said at the top of the pull requests, with the button that fixes it.
    pub ci_problem: Option<ctrlgit_core::ci_status::CiError>,
    pub show_repo_manager: bool,
    pub collapsed_repo_groups: HashSet<String>,
    pub editing_group: Option<String>,
    /// The category whose deletion is asked about under its row.
    pub confirm_delete_group: Option<String>,
    pub edit_group_buffer: String,
    pub new_group_buffer: String,
    pub show_new_group_row: bool,
    pub new_group_focus: bool,
    pub edit_group_focus: bool,
    /// The repository *Move to Category → New Category…* moves into the category being named.
    pub new_group_for_repo: Option<String>,
    /// The category a repository is dragged over, lit on its header (as of the last frame).
    pub repo_drop_group: Option<String>,
    // File tree caching
    pub repo_files: Vec<String>,
    pub last_repo_root: String,
    /// `repo_files` holds the files of `last_repo_root`.
    pub files_loaded: bool,
    /// Background `git ls-files` for the Files tab, started only when that tab is shown: the
    /// files and their hash, or `None` when a read again found the list as it was (or failed,
    /// and the list on screen stays).
    pub files_loading: Option<crossbeam_channel::Receiver<Option<(Vec<String>, u64)>>>,
    /// The index ([`ctrlgit_core::WorkingState::index_stamp`]) the files were read for: the
    /// list is read again when a refresh sees another one.
    pub files_index: Option<(u64, Option<std::time::SystemTime>)>,
    /// The hash of `repo_files`, for a read again to tell whether anything changed.
    pub files_hash: u64,
    pub selected_file: Option<String>,
    /// The folders of the Files tab the user opened: all closed at first, kept for each
    /// repository while CtrlGit runs (`RepoView`), and never changed by the filter.
    pub expanded_folders: HashSet<String>,
    /// The folders open while the Files tab is filtered: every folder with a match when the
    /// filter changes, then as the user opens and closes them. Emptying the filter shows
    /// `expanded_folders` again, as they were.
    pub filter_folders: HashSet<String>,
    /// The files were read again: the open folders that are gone are forgotten once the list
    /// is in.
    pub prune_folders: bool,
    pub cached_tree: Option<crate::inspector::file_tree::FileTree>,
    pub cached_filter: String,
    pub cached_files_len: usize,
    /// What the Files tab's folders measured, to pass over those out of view.
    pub tree_heights: FolderHeights,
    /// Rows picked together in one section.
    pub picks: Picks,
    /// The arrow keys and Enter, once a row was clicked ([`keys::RowKeys`]).
    pub keys: keys::RowKeys,
    /// No dialog, menu or palette has the keyboard, and no view in the middle that takes the
    /// rows' keys (the rebase editor): set by the app every frame.
    pub keys_free: bool,
    /// The commits selected in the graph, to show which stash is open.
    pub selected_hashes: HashSet<String>,
    /// The sparse checkout is on: the Files tab says only some folders are there. Set by the
    /// app every frame from its health read.
    pub sparse_checkout: bool,
}

impl Default for SidebarState {
    fn default() -> Self {
        Self {
            tab: SidebarTab::Refs,
            repos_filter: String::new(),
            files_filter: String::new(),
            refs_filter: String::new(),
            filter_matches: None,
            muted_branches: HashSet::new(),
            muted_tags: HashSet::new(),
            muted_stashes: HashSet::new(),
            hide_tags: false,
            hide_stashes: false,
            branches_open: true,
            remotes_open: true,
            tags_open: false,
            worktrees_open: true,
            submodules_open: true,
            stashes_open: false,
            pull_requests_open: true,
            sections_from_config: [false; 7],
            pull_requests: Vec::new(),
            pull_requests_loading: false,
            pull_requests_loaded: false,
            pull_requests_error: None,
            pull_requests_account_note: None,
            forge_provider: ctrlgit_core::forge::ForgeProvider::None,
            pull_requests_filter_state: None,
            pull_requests_limit: None,
            pull_requests_include_drafts: None,
            ci: Default::default(),
            ci_problem: None,
            show_repo_manager: false,
            collapsed_repo_groups: HashSet::new(),
            editing_group: None,
            confirm_delete_group: None,
            edit_group_buffer: String::new(),
            new_group_buffer: String::new(),
            show_new_group_row: false,
            new_group_focus: false,
            edit_group_focus: false,
            new_group_for_repo: None,
            repo_drop_group: None,
            repo_files: Vec::new(),
            last_repo_root: String::new(),
            files_loaded: false,
            files_loading: None,
            files_index: None,
            files_hash: 0,
            selected_file: None,
            expanded_folders: HashSet::new(),
            filter_folders: HashSet::new(),
            prune_folders: false,
            cached_tree: None,
            cached_filter: String::new(),
            cached_files_len: 0,
            tree_heights: FolderHeights::default(),
            picks: Picks::default(),
            keys: keys::RowKeys::default(),
            keys_free: true,
            selected_hashes: HashSet::new(),
            sparse_checkout: false,
        }
    }
}

/// Config keys of the collapsible sections, in display order.
const SECTION_KEYS: [&str; 7] = [
    "local",
    "remote",
    "pull_requests",
    "submodules",
    "tags",
    "worktrees",
    "stashes",
];

impl SidebarState {
    /// What the filter of the refs leaves of `repo`'s lists; `None` without one.
    fn matches_of_the_filter(
        &mut self,
        repo: &RepoState,
        filter_lower: &str,
    ) -> Option<FilterMatches> {
        if filter_lower.is_empty() {
            self.filter_matches = None;
            return None;
        }
        fn place<T>(list: &[T]) -> (usize, usize) {
            (list.as_ptr() as usize, list.len())
        }
        let lists = [
            place(&repo.branches),
            place(&repo.remote_branches),
            place(&repo.tags),
            place(&repo.remote_only_tags),
            place(&repo.submodules),
            place(&repo.worktrees),
        ];
        let kept = self.filter_matches.take();
        let kept = kept.filter(|(filter, of, _)| filter == filter_lower && *of == lists);
        let kept = kept.unwrap_or_else(|| {
            let matches = FilterMatches::of(repo, filter_lower);
            (filter_lower.to_string(), lists, matches)
        });
        Some(self.filter_matches.insert(kept).2)
    }

    /// The default state with the sections expanded or collapsed as saved in the config.
    pub fn with_saved_sections(config: &CtrlGitConfig) -> Self {
        let mut state = Self::default();
        state.apply_saved_sections(config);
        state
    }

    fn apply_saved_sections(&mut self, config: &CtrlGitConfig) {
        for (key, open) in SECTION_KEYS.into_iter().zip(self.sections_mut()) {
            if let Some(saved) = config.sidebar_open_sections.get(key) {
                *open = *saved;
            }
        }
    }

    /// The sections as `config` has them, once it is read again (*Retry*): each header is
    /// opened or closed as the file says when it is next drawn. Without it the headers kept
    /// the state of the defaults, and the next frame wrote it over the file's (review of the
    /// 0.34, minor 23).
    pub(crate) fn take_saved_sections(&mut self, config: &CtrlGitConfig) {
        self.apply_saved_sections(config);
        self.sections_from_config = [true; 7];
    }

    fn sections_mut(&mut self) -> [&mut bool; 7] {
        [
            &mut self.branches_open,
            &mut self.remotes_open,
            &mut self.pull_requests_open,
            &mut self.submodules_open,
            &mut self.tags_open,
            &mut self.worktrees_open,
            &mut self.stashes_open,
        ]
    }

    fn sections(&self) -> [bool; 7] {
        [
            self.branches_open,
            self.remotes_open,
            self.pull_requests_open,
            self.submodules_open,
            self.tags_open,
            self.worktrees_open,
            self.stashes_open,
        ]
    }
}

/// Stores the sections' expanded state in the config when the user changed it, so it survives
/// switching repositories and restarting the app. Returns whether the config changed.
fn remember_sections(state: &SidebarState, config: &mut CtrlGitConfig) -> bool {
    let mut changed = false;
    for (key, open) in SECTION_KEYS.into_iter().zip(state.sections()) {
        if config.sidebar_open_sections.get(key) != Some(&open) {
            config.sidebar_open_sections.insert(key.to_string(), open);
            changed = true;
        }
    }
    changed
}

/// The folders the Files tab shows open: those of the filter while it filters, else the user's.
fn shown_folders(state: &mut SidebarState, filtering: bool) -> &mut HashSet<String> {
    if filtering {
        &mut state.filter_folders
    } else {
        &mut state.expanded_folders
    }
}

/// A hash of the Files tab's list, to tell a list read again from the one shown.
fn files_hash(files: &[String]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    files.hash(&mut hasher);
    hasher.finish()
}

/// Forgets the open folders no file of `files` is in any more: once per reading of the list,
/// each folder looked up once (a path's parents are in the set when the path is).
fn retain_existing_folders(open: &mut HashSet<String>, files: &[String]) {
    if open.is_empty() {
        return;
    }
    let mut folders: HashSet<&str> = HashSet::new();
    for file in files {
        let mut end = file.len();
        while let Some(slash) = file[..end].rfind('/') {
            if !folders.insert(&file[..slash]) {
                break;
            }
            end = slash;
        }
    }
    open.retain(|path| folders.contains(path.as_str()));
}

fn toggle_repo_group(state: &mut SidebarState, group_name: &str) {
    if !state.collapsed_repo_groups.remove(group_name) {
        state.collapsed_repo_groups.insert(group_name.to_string());
    }
}

#[derive(Default)]
struct SectionHeaderResponse {
    /// The first of the header's buttons, its `+` in most sections.
    add_clicked: bool,
    /// The second one, left of the first.
    second_clicked: bool,
    title_clicked: bool,
    eye_clicked: bool,
    dropped_payload: Option<crate::branch_menu::BranchDragPayload>,
    /// The title's response, for a menu of the whole section.
    title_response: Option<egui::Response>,
}

/// A button at the right of a section's title: its icon, what it does, and why it can't now.
#[derive(Clone, Copy)]
struct HeaderButton<'a> {
    icon: Codicon,
    tooltip: &'a str,
    disabled: Option<&'a str>,
}

impl<'a> HeaderButton<'a> {
    /// The `+` that adds one more of the section's items.
    fn add(tooltip: &'a str) -> Self {
        Self {
            icon: Codicon::Add,
            tooltip,
            disabled: None,
        }
    }
}

/// "pull requests" as a button says it: "Pull Requests".
fn title_case(words: &str) -> String {
    words
        .split(' ')
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The LOCAL section's menu entry that deletes the merged and gone branches together.
pub const CLEAN_UP_BRANCHES: &str = "\u{E4A6} Clean Up Branches...";

/// Remote branch `name` (`origin/fix/a`) without its remote `remote`: `fix/a`.
fn name_in_remote<'a>(remote: &str, name: &'a str) -> &'a str {
    match name
        .strip_prefix(remote)
        .and_then(|rest| rest.strip_prefix('/'))
    {
        Some(rest) => rest,
        None => name.split_once('/').map_or(name, |(_, rest)| rest),
    }
}

/// How far each level of a branch tree is indented.
const TREE_INDENT: f32 = 14.0;

/// Draws a branch tree, `branch` drawing each branch's row with its label and indent. Folders
/// are rows of their own, open until clicked (each repository, `root`, keeping its own), with how many branches they hold and an eye that
/// hides or shows all of them in the graph. `open` opens or closes every folder (expand or
/// collapse all). While `filter` (the refs filter, lowercase) is not empty every folder with a
/// match shows open, and a click opens or closes it for that filter only, never changing what it
/// shows once the filter is cleared (the targeted review of 0.32, minor 9). Returns the path of
/// the folder whose eye was clicked, with its branches' full names.
#[allow(clippy::too_many_arguments)]
fn show_branch_tree<'a, T>(
    ui: &mut Ui,
    nodes: &[branch_tree::Node<'a, T>],
    depth: usize,
    root: &str,
    id_scope: &str,
    open: Option<bool>,
    filter: &str,
    muted: &HashSet<String>,
    full_name: &dyn Fn(&T) -> String,
    branch: &mut dyn FnMut(&mut Ui, &'a T, &'a str, f32),
) -> Option<(String, Vec<String>)> {
    let indent = depth as f32 * TREE_INDENT;
    let mut eye_clicked = None;
    let draw_all = keys::draw_every_row(ui);
    for node in nodes {
        let (name, path, children) = match node {
            branch_tree::Node::Branch { label, item } => {
                // Every branch row is 22 points tall: one out of view only takes its place, so
                // thousands of branches cost what the rows on screen cost.
                if draw_all
                    || !crate::inspector::panel_kit::skip_offscreen_row(
                        ui,
                        crate::theme::list_row_h(),
                    )
                {
                    branch(ui, item, label, indent);
                } else {
                    keys::note_skipped(ui);
                }
                continue;
            }
            branch_tree::Node::Folder {
                name,
                path,
                children,
            } => (name, path, children),
        };
        let id = ui.make_persistent_id((
            "sidebar_branch_folder",
            crate::view_state::of(ui.ctx(), root),
            id_scope,
            path.as_str(),
        ));
        // While filtering: open unless clicked closed during this filter (the filter's hash
        // with it, so a new filter starts open again), apart from the state kept.
        let while_filtering = id.with("while_filtering");
        let filtering = !filter.is_empty();
        let filter_key = {
            use std::hash::{Hash as _, Hasher as _};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            filter.hash(&mut hasher);
            hasher.finish()
        };
        let mut is_open = if filtering {
            ui.ctx()
                .data_mut(|d| d.get_temp::<(u64, bool)>(while_filtering))
                .filter(|(key, _)| *key == filter_key)
                .is_none_or(|(_, open)| open)
        } else {
            ui.ctx().data_mut(|d| *d.get_persisted_mut_or(id, true))
        };
        if let Some(open) = open {
            is_open = open;
            // Expand or collapse all, while filtering too, is kept for after it.
            ui.ctx().data_mut(|d| d.insert_persisted(id, open));
        }
        // The names of every branch inside are made only when they are needed (a folder of
        // thousands of branches is drawn every frame).
        let count = node.branch_count();
        let all_muted = !muted.is_empty()
            && node
                .branches()
                .into_iter()
                .all(|b| muted.contains(&full_name(b)));

        let (row_rect, resp) = ui.allocate_exact_size(
            vec2(ui.available_width(), crate::theme::list_row_h()),
            Sense::click(),
        );
        let resp = crate::icons::accessible(
            resp,
            egui::Role::Button,
            Some(is_open),
            &format!("Branch folder {path}"),
        );
        let eye_rect = Rect::from_min_size(
            pos2(row_rect.right() - 22.0, row_rect.top()),
            vec2(22.0, row_rect.height()),
        );
        let eye_resp = ui.interact(eye_rect, id.with("eye"), Sense::click());
        if eye_resp.clicked() {
            let names = node.branches().into_iter().map(full_name).collect();
            eye_clicked = Some((path.clone(), names));
        } else if resp.clicked() && !eye_resp.hovered() {
            is_open = !is_open;
        }
        if filtering {
            ui.ctx()
                .data_mut(|d| d.insert_temp(while_filtering, (filter_key, is_open)));
        } else {
            // The filter cleared: the next one starts open again.
            ui.ctx().data_mut(|d| {
                d.insert_persisted(id, is_open);
                d.remove_temp::<(u64, bool)>(while_filtering);
            });
        }
        if resp.hovered() {
            ui.painter().rect_filled(
                row_rect,
                CornerRadius::same(crate::theme::RADIUS_ROW),
                bg_hover(),
            );
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        let shown_open = is_open;
        let painter = ui.painter();
        let left = row_rect.left() + indent;
        let chevron_rect = Rect::from_min_size(
            pos2(left + 2.0, row_rect.center().y - 6.0),
            vec2(12.0, 12.0),
        );
        let chevron = if shown_open {
            Codicon::ChevronDown
        } else {
            Codicon::ChevronRight
        };
        // Lit under the pointer, as every arrow that opens and closes something.
        let chevron_color = if resp.hovered() {
            text_primary()
        } else {
            text_dim()
        };
        paint_codicon(painter, chevron_rect, chevron, chevron_color);
        let icon_rect = Rect::from_min_size(
            pos2(
                left + 16.0,
                row_rect.center().y - crate::theme::icon_px() / 2.0,
            ),
            crate::theme::icon_size(),
        );
        let folder = if shown_open {
            Codicon::FolderOpen
        } else {
            Codicon::Folder
        };
        let color = if all_muted {
            text_muted()
        } else {
            text_secondary()
        };
        paint_codicon(painter, icon_rect, folder, color);

        let count_text = count.to_string();
        let count_w = crate::fit::text_width(ui, &count_text, font_small()) + 4.0;
        painter.text(
            pos2(row_rect.right() - 26.0, row_rect.center().y),
            Align2::RIGHT_CENTER,
            &count_text,
            font_small(),
            text_dim(),
        );
        let label_left = left + 34.0;
        let label_right = row_rect.right() - 26.0 - count_w - 4.0;
        crate::fit::paint_elided(
            &painter.with_clip_rect(Rect::from_min_max(
                pos2(label_left, row_rect.top()),
                pos2(label_right, row_rect.bottom()),
            )),
            pos2(label_left, row_rect.center().y),
            egui::Align::Min,
            name,
            font_body(),
            if all_muted {
                text_muted()
            } else {
                text_primary()
            },
            (label_right - label_left).max(0.0),
        );

        if all_muted || resp.hovered() || eye_resp.hovered() {
            let (eye_icon, eye_color, tooltip) = if all_muted {
                (
                    Codicon::EyeClosed,
                    warning(),
                    format!("The branches in '{path}' are hidden in graph. Click to show them."),
                )
            } else {
                (
                    Codicon::Eye,
                    text_muted(),
                    format!("Click to hide the branches in '{path}' from graph"),
                )
            };
            if eye_resp.hovered() {
                painter.rect_filled(
                    eye_rect.shrink(2.0),
                    CornerRadius::same(crate::theme::RADIUS_ROW),
                    bg_hover(),
                );
            }
            let eye_icon_rect = Rect::from_center_size(eye_rect.center(), vec2(13.0, 13.0));
            paint_codicon(
                painter,
                eye_icon_rect,
                eye_icon,
                if eye_resp.hovered() {
                    warning()
                } else {
                    eye_color
                },
            );
            eye_resp.on_hover_text(tooltip);
        }
        resp.on_hover_text(format!("{path}/ — {count} branch(es)"));

        if shown_open
            && let Some(clicked) = show_branch_tree(
                ui,
                children,
                depth + 1,
                root,
                id_scope,
                open,
                filter,
                muted,
                full_name,
                branch,
            )
        {
            eye_clicked = Some(clicked);
        }
    }
    eye_clicked
}

fn render_collapsing_section_header(
    ui: &mut Ui,
    icon: Codicon,
    title: &str,
    count: Option<Count>,
    buttons: &[HeaderButton],
    eye_state: Option<(bool, &'static str, &'static str)>,
) -> SectionHeaderResponse {
    let avail_w = ui.available_width();
    let button_w = ui_px(18.0);
    let has_eye = eye_state.is_some();
    let eye_w = if has_eye { ui_px(18.0) } else { 0.0 };
    let spacing = ui.spacing().item_spacing.x;
    // No count for a list not read yet: "(0)" would say it is empty.
    let count_text = count.map_or_else(String::new, Count::text);
    let compact = avail_w < 190.0;
    // Narrow, the count takes the title's place at the left: no room for it at the right.
    let count_w = if compact {
        0.0
    } else {
        crate::fit::text_width(ui, &count_text, font_small()) + 4.0
    };
    let right_total_w = count_w
        + buttons.len() as f32 * (button_w + spacing)
        + if has_eye { eye_w + spacing } else { 0.0 }
        + 10.0;
    let left_w = (avail_w - right_total_w).max(20.0);

    let mut response = SectionHeaderResponse::default();

    let left = ui.allocate_ui_with_layout(
        vec2(left_w, ui_px(18.0)),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (icon_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
            paint_codicon(ui.painter(), icon_rect, icon, text_muted());
            if compact {
                ui.label(
                    egui::RichText::new(count_text.clone())
                        .font(font_small())
                        .color(text_muted()),
                )
                .on_hover_text(title);
            } else {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(title)
                            .font(font_small())
                            .strong()
                            .color(text_secondary()),
                    )
                    .truncate(),
                );
            }
        },
    );

    let title_resp = crate::icons::accessible(
        ui.interact(
            left.response.rect,
            ui.make_persistent_id(("sidebar_section_title", title)),
            Sense::click_and_drag(),
        ),
        egui::Role::Button,
        None,
        &format!("{title} section"),
    );
    if title_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.title_clicked = title_resp.clicked();
    response.title_response = Some(title_resp.clone());
    if title == "LOCAL" {
        let droppable = |payload: &crate::branch_menu::BranchDragPayload| payload.remote;
        if title_resp
            .dnd_hover_payload::<crate::branch_menu::BranchDragPayload>()
            .is_some_and(|p| droppable(&p))
        {
            ui.painter().rect_stroke(
                left.response.rect,
                CornerRadius::same(crate::theme::RADIUS_ROW),
                Stroke::new(2.0, accent()),
                egui::epaint::StrokeKind::Inside,
            );
        }
        if let Some(payload) = title_resp
            .dnd_release_payload::<crate::branch_menu::BranchDragPayload>()
            .filter(|p| droppable(p))
        {
            response.dropped_payload = Some((*payload).clone());
        }
    }

    ui.allocate_ui_with_layout(
        vec2(right_total_w, ui_px(18.0)),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if let Some((muted, unmuted_tooltip, muted_tooltip)) = eye_state {
                let (eye_icon, eye_tooltip) = if muted {
                    (Codicon::EyeClosed, muted_tooltip)
                } else {
                    (Codicon::Eye, unmuted_tooltip)
                };
                if codicon_icon_button(ui, eye_icon, 12.0, eye_tooltip).clicked() {
                    response.eye_clicked = true;
                }
            }
            for (index, button) in buttons.iter().enumerate() {
                let enabled = button.disabled.is_none();
                let hover = button.disabled.unwrap_or(button.tooltip);
                let clicked =
                    codicon_icon_button_enabled(ui, button.icon, 11.0, enabled, hover).clicked();
                // Named by what it does even when disabled, with the reason in its hover.
                if clicked && enabled {
                    match index {
                        0 => response.add_clicked = true,
                        _ => response.second_clicked = true,
                    }
                }
            }
            if !compact {
                ui.label(
                    egui::RichText::new(count_text)
                        .font(font_small())
                        .color(text_muted()),
                );
            }
        },
    );

    response
}

/// The menu of a category of the Repositories view. `repos`: how many it holds.
fn category_menu(
    ui: &mut Ui,
    state: &mut SidebarState,
    group: &str,
    repos: usize,
    to_delete: &mut Option<String>,
) {
    if ui.button("\u{E3B4} Rename Category").clicked() {
        state.editing_group = Some(group.to_string());
        state.edit_group_buffer = group.to_string();
        state.edit_group_focus = true;
        crate::popup::close(ui);
    }
    // A category with repositories asks first and says where they go (interface review 0.33,
    // B4); an empty one goes at once.
    let label = if repos == 0 {
        "\u{E4A6} Delete Category"
    } else {
        "\u{E4A6} Delete Category…"
    };
    if ui.button(label).clicked() {
        if repos == 0 {
            *to_delete = Some(group.to_string());
        } else {
            state.confirm_delete_group = Some(group.to_string());
        }
        crate::popup::close(ui);
    }
}

/// Asks under a category's row before it is deleted: `Some(true)` to delete, `Some(false)` to
/// keep it.
fn delete_category_question(ui: &mut Ui, group: &str, repos: usize, heir: &str) -> Option<bool> {
    let what = if repos == 1 {
        "Its repository moves".to_string()
    } else {
        format!("Its {repos} repositories move")
    };
    crate::buttons::inline_question(
        ui,
        &format!(
            "Delete the category '{group}'? {what} to '{heir}'; nothing is removed from disk."
        ),
        "Delete Category",
    )
}

/// What the menu of a repository's row in the Repositories view asked for.
enum RepoMenuChoice {
    Open(SidebarAction),
    MoveTo(String),
    NewCategory,
    Reveal,
    Terminal,
    Editor,
    CopyPath,
    Remove,
}

/// The menu of a repository's row in the Repositories view, from a right click or its `…`.
/// `others` are the categories it can move to.
fn repo_menu(ui: &mut Ui, path: &str, others: &[&str]) -> Option<RepoMenuChoice> {
    let mut choice = None;
    if ui
        .button("\u{E256} Open")
        .on_hover_text("Open it in this tab, in place of the repository shown (click)")
        .clicked()
    {
        choice = Some(RepoMenuChoice::Open(SidebarAction::OpenRepoHere(
            path.to_string(),
        )));
    }
    if ui
        .button("\u{E3D4} Open in New Tab")
        .on_hover_text("Open it in a tab of its own (double click)")
        .clicked()
    {
        choice = Some(RepoMenuChoice::Open(SidebarAction::OpenRepo(
            path.to_string(),
        )));
    }
    if ui
        .button("\u{E0E4} Open in Background Tab")
        .on_hover_text("Add its tab and stay here (middle click)")
        .clicked()
    {
        choice = Some(RepoMenuChoice::Open(SidebarAction::OpenRepoInBackground(
            path.to_string(),
        )));
    }
    ui.separator();
    ui.menu_button("\u{E25A} Move to Category", |ui| {
        for name in others {
            if ui.button(*name).clicked() {
                choice = Some(RepoMenuChoice::MoveTo(name.to_string()));
            }
        }
        if !others.is_empty() {
            ui.separator();
        }
        if ui.button("New Category…").clicked() {
            choice = Some(RepoMenuChoice::NewCategory);
        }
    });
    ui.separator();
    if ui
        .button(format!(
            "\u{E24A} {}",
            crate::labels::REVEAL_IN_FILE_MANAGER
        ))
        .clicked()
    {
        choice = Some(RepoMenuChoice::Reveal);
    }
    if ui.button("\u{EAE8} Open in Terminal").clicked() {
        choice = Some(RepoMenuChoice::Terminal);
    }
    if crate::external_editor::external_entry(ui, |name| format!("\u{E34C} Open in {name}"))
        .is_some()
    {
        choice = Some(RepoMenuChoice::Editor);
    }
    if ui.button("\u{E1CA} Copy Path").clicked() {
        choice = Some(RepoMenuChoice::CopyPath);
    }
    ui.separator();
    if ui
        .button("\u{E4F6} Remove from CtrlGit")
        .on_hover_text("Take it off this list; the folder stays on disk")
        .clicked()
    {
        choice = Some(RepoMenuChoice::Remove);
    }
    if choice.is_some() {
        crate::popup::close(ui);
    }
    choice
}

/// A name typed beside two buttons, *confirm* and *Cancel*: the buttons are laid out first,
/// from the right, and the field takes the width left, so the row never runs past its column.
/// Returns whether each button was clicked, and the field.
/// The line under a category's name field when another category has that name (review
/// 2026-11-18, M26).
fn category_name_taken_note(ui: &mut Ui, name: &str) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(format!("A category named '{}' exists", name.trim()))
                .font(font_small())
                .color(crate::theme::danger()),
        )
        .truncate(),
    );
}

fn name_field_row(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    confirm: &str,
) -> (bool, bool, egui::Response) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let cancel = codicon_icon_button(ui, Codicon::Close, 14.0, "Cancel").clicked();
            let confirmed = codicon_icon_button(ui, Codicon::Check, 14.0, confirm).clicked();
            let field = ui
                .with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let field = ui.add(
                        egui::TextEdit::singleline(text)
                            .desired_width(ui.available_width().max(40.0))
                            .hint_text(hint),
                    );
                    crate::icons::name_field(ui, &field, hint);
                    field
                })
                .inner;
            (confirmed, cancel, field)
        })
        .inner
    })
    .inner
}

pub fn render_sidebar(
    ui: &mut Ui,
    state: &mut SidebarState,
    repo: &RepoState,
    // Whether one commit is in another's history: the graph's answers
    // (`GraphCanvasState::is_ancestor`), for the branches' menus.
    ancestry: &dyn Fn(&str, &str) -> Option<bool>,
    config: &mut CtrlGitConfig,
) -> Option<SidebarAction> {
    let mut requested_action = None;
    let sections_before = state.sections();
    let area = ui.max_rect();
    state.keys.begin(ui, state.keys_free, area);
    state.keys.publish(ui);
    state.picks.next_frame();
    state.picks.retain_existing(repo);
    // Delete acts on the rows picked together (asking first); Esc drops them (see `CtrlGitApp::ui`).
    if !state.picks.is_empty()
        && state.keys_free
        && !ui.ctx().egui_wants_keyboard_input()
        && ui.input(crate::keys::delete_pressed)
    {
        requested_action = state.picks.delete_action();
    }

    ui.add_space(4.0);

    // Repository header. In the Repositories view: back on the left of the title, and no `+`
    // (its *Add Repo* button adds one); in a repository's view: its name and the `+`.
    ui.horizontal(|ui| {
        // "Repos" only where the sidebar is narrow, as before the back arrow moved here.
        let compact = ui.available_width() < 220.0;
        if state.show_repo_manager
            && codicon_icon_button(ui, Codicon::ArrowLeft, 14.0, "Back to repository").clicked()
        {
            state.show_repo_manager = false;
        }
        let avail_w = ui.available_width();
        let add_btn_w = if state.show_repo_manager {
            0.0
        } else {
            ui_px(14.0) + 6.0 + ui.spacing().item_spacing.x
        };
        let title_w = (avail_w - add_btn_w).max(10.0);

        ui.allocate_ui_with_layout(
            vec2(title_w, ui_px(24.0)),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.shrink_clip_rect(ui.max_rect());
                let title_label = if state.show_repo_manager {
                    egui::RichText::new(if compact { "Repos" } else { "Repositories" })
                        .font(font_heading())
                        .strong()
                        .color(accent())
                } else {
                    egui::RichText::new(&repo.name)
                        .font(font_heading())
                        .strong()
                };
                let title_resp = ui.add(
                    egui::Label::new(title_label)
                        .sense(Sense::click())
                        .truncate(),
                );
                if title_resp
                    .on_hover_text(if state.show_repo_manager {
                        "Back to repository view"
                    } else {
                        "Switch repository / Manage projects"
                    })
                    .clicked()
                {
                    state.show_repo_manager = !state.show_repo_manager;
                }
            },
        );

        // [+] button to add/link other repositories
        if !state.show_repo_manager
            && codicon_icon_button(ui, Codicon::Add, 14.0, "Add or Link Repository").clicked()
        {
            requested_action = Some(SidebarAction::AddRepoPrompt);
        }
    });

    // If Repo Manager mode is active, render Projects & Repositories Manager
    if state.show_repo_manager {
        ui.add_space(6.0);
        let compact_manager_actions = ui.available_width() < 290.0;
        ui.horizontal_wrapped(|ui| {
            let add_repo_clicked = if compact_manager_actions {
                codicon_icon_button(ui, Codicon::Add, 14.0, "Add repository").clicked()
            } else {
                ui.button("\u{E3D4} Add Repo")
                    .on_hover_text("Link an existing git repository")
                    .clicked()
            };
            if add_repo_clicked {
                requested_action = Some(SidebarAction::AddRepoPrompt);
            }

            let clone_clicked = if compact_manager_actions {
                codicon_icon_button(ui, Codicon::RepoFetch, 14.0, "Clone repository").clicked()
            } else {
                ui.button("\u{E20C} Clone Repo")
                    .on_hover_text("Clone a remote repository from URL")
                    .clicked()
            };
            if clone_clicked {
                requested_action = Some(SidebarAction::CloneRepoPrompt);
            }

            let new_category_clicked = if compact_manager_actions {
                codicon_icon_button(ui, Codicon::Folder, 14.0, "Create category").clicked()
            } else {
                ui.button("\u{E3D4} New Category")
                    .on_hover_text("Create a new project category")
                    .clicked()
            };
            if new_category_clicked {
                state.new_group_for_repo = None;
                state.show_new_group_row = true;
                state.new_group_buffer.clear();
                state.new_group_focus = true;
            }
        });

        if state.show_new_group_row {
            ui.add_space(4.0);
            ui.group(|ui| {
                ui.label(
                    egui::RichText::new("New Category Name:")
                        .font(font_small())
                        .color(text_dim()),
                );
                let (create, cancel, r) = name_field_row(
                    ui,
                    &mut state.new_group_buffer,
                    "Category name",
                    "Create Category",
                );
                if state.new_group_focus {
                    r.request_focus();
                    state.new_group_focus = false;
                }
                let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
                let taken = config.group_name_taken(&state.new_group_buffer, None);
                if taken {
                    category_name_taken_note(ui, &state.new_group_buffer);
                }
                if (create || (enter_pressed && (r.has_focus() || r.lost_focus()))) && taken {
                    // The field stays open, with what was typed, to choose another name.
                    r.request_focus();
                } else if (create || (enter_pressed && (r.has_focus() || r.lost_focus())))
                    && !state.new_group_buffer.trim().is_empty()
                {
                    let name = state.new_group_buffer.trim().to_string();
                    config.add_group(&name);
                    crate::settings::save_settings(config);
                    state.show_new_group_row = false;
                    // From *Move to Category → New Category…*: the repository goes into it.
                    if let Some(path) = state.new_group_for_repo.take() {
                        requested_action = Some(SidebarAction::MoveRepoToCategory {
                            path,
                            category: name,
                        });
                    }
                }
                if cancel || (esc_pressed && (r.has_focus() || r.lost_focus())) {
                    state.show_new_group_row = false;
                    state.new_group_for_repo = None;
                }
            });
        }

        ui.add_space(6.0);
        crate::toolbar::filter_row(ui, &mut state.repos_filter, "Filter repos...", |_| {});

        ui.add_space(6.0);
        ui.separator();

        // As wide as the panel whatever the rows' width: a scroll area that shrinks to its
        // content would take the scroll bar's lane with it.
        let list = egui::ScrollArea::vertical().auto_shrink([false, true]);
        list.show(ui, |ui| {
            // The buttons at the right end of the rows and headers stay left of the scroll bar
            // (review 2026-12-01b, B13).
            crate::inspector::panel_kit::keep_clear_of_scroll_bar(ui);
            let filter_lower = state.repos_filter.to_lowercase();
            let mut group_to_delete = None;
            let mut group_rename = None;
            let mut repo_to_remove = None;
            let mut repo_to_move = None;
            let mut drop_group_now = None;

            if config.repo_groups.is_empty() {
                config.repo_groups.push(ctrlgit_core::config::RepoGroup {
                    name: "Repositories".to_string(),
                    repos: config.recent_repos.clone(),
                });
            }

            for group in &config.repo_groups {
                let is_editing = state.editing_group.as_deref() == Some(&group.name);
                let rename_taken = is_editing
                    && config.group_name_taken(&state.edit_group_buffer, Some(&group.name));
                let mut is_collapsed = state.collapsed_repo_groups.contains(&group.name);
                let mut dropped_repo = None;
                let mut toggle_group = false;
                let repos = group.repos.len();

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if is_editing {
                        let (rename, cancel, r) = name_field_row(
                            ui,
                            &mut state.edit_group_buffer,
                            "Category name",
                            "Rename Category",
                        );
                        if state.edit_group_focus {
                            r.request_focus();
                            state.edit_group_focus = false;
                        }
                        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if rename || (enter_pressed && (r.has_focus() || r.lost_focus())) {
                            if rename_taken {
                                // The field stays open, with what was typed, to choose
                                // another name.
                                r.request_focus();
                            } else {
                                if !state.edit_group_buffer.trim().is_empty() {
                                    group_rename = Some((
                                        group.name.clone(),
                                        state.edit_group_buffer.trim().to_string(),
                                    ));
                                }
                                state.editing_group = None;
                            }
                        }
                        if cancel || (esc_pressed && (r.has_focus() || r.lost_focus())) {
                            state.editing_group = None;
                        }
                    } else {
                        let avail_w = ui.available_width();
                        let right_w = ui_px(14.0) + 6.0;
                        let left_w = (avail_w - right_w - 4.0).max(10.0);

                        let row =
                            ui.allocate_ui_with_layout(
                                vec2(left_w, ui_px(20.0)),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.shrink_clip_rect(ui.max_rect());
                                    let drop_response = ui.interact(
                                        ui.max_rect(),
                                        ui.scope_id().with(("repo_group_drop", group.name.clone())),
                                        Sense::click_and_drag(),
                                    );
                                    let hovered_payload = drop_response
                                        .dnd_hover_payload::<RepoDragPayload>()
                                        .filter(|payload| !group.repos.contains(&payload.path));
                                    if hovered_payload.is_some() {
                                        drop_group_now = Some(group.name.clone());
                                    }
                                    let is_drop_target = hovered_payload.is_some()
                                        || (state.repo_drop_group.as_deref() == Some(&group.name)
                                            && egui::DragAndDrop::has_payload_of_type::<
                                                RepoDragPayload,
                                            >(
                                                ui.ctx()
                                            ));
                                    if is_drop_target {
                                        ui.painter().rect_filled(
                                            ui.max_rect(),
                                            CornerRadius::same(crate::theme::RADIUS_ROW),
                                            accent().linear_multiply(0.18),
                                        );
                                    }
                                    if let Some(payload) =
                                        drop_response.dnd_release_payload::<RepoDragPayload>()
                                        && !group.repos.contains(&payload.path)
                                    {
                                        dropped_repo = Some(payload.path.clone());
                                    }
                                    if drop_response.clicked() {
                                        toggle_group = true;
                                    }
                                    // The whole row opens and closes the category: a hand
                                    // over it and the chevron lit, as over a folder's row.
                                    if drop_response.hovered() {
                                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                    }
                                    let (chevron_rect, _) =
                                        ui.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
                                    paint_codicon(
                                        ui.painter(),
                                        chevron_rect,
                                        if is_collapsed {
                                            Codicon::ChevronRight
                                        } else {
                                            Codicon::ChevronDown
                                        },
                                        if drop_response.hovered() {
                                            text_primary()
                                        } else {
                                            text_muted()
                                        },
                                    );
                                    let (icon_rect, _) = ui.allocate_exact_size(
                                        crate::theme::icon_size(),
                                        Sense::hover(),
                                    );
                                    paint_codicon(ui.painter(), icon_rect, Codicon::Folder, info());
                                    // Not selectable: a click on the name is a click on the row.
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&group.name)
                                                .font(font_body())
                                                .strong()
                                                .color(text_bright()),
                                        )
                                        .selectable(false)
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(format!("({})", group.repos.len()))
                                                .font(font_small())
                                                .color(text_muted()),
                                        )
                                        .selectable(false),
                                    );
                                    drop_response
                                },
                            );

                        if let Some(path) = dropped_repo.take() {
                            repo_to_move = Some((path, group.name.clone()));
                        }
                        if toggle_group {
                            toggle_repo_group(state, &group.name);
                            is_collapsed = !is_collapsed;
                        }

                        // The `…` opens the category's menu with either button, and so does a
                        // right click on its row.
                        let options = ui
                            .allocate_ui_with_layout(
                                vec2(right_w, ui_px(20.0)),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    codicon_icon_button(
                                        ui,
                                        Codicon::Ellipsis,
                                        14.0,
                                        &format!("Category Options: {}", group.name),
                                    )
                                },
                            )
                            .inner;
                        // Its own id: the context menu below closes its popup on a left click.
                        egui::Popup::menu(&options)
                            .id(options.id.with("category_menu"))
                            .show(|ui| {
                                category_menu(ui, state, &group.name, repos, &mut group_to_delete);
                            });
                        crate::popup::context_menu(
                            &options,
                            ("category-button", &group.name),
                            |ui| {
                                category_menu(ui, state, &group.name, repos, &mut group_to_delete);
                            },
                        );
                        crate::popup::context_menu(&row.inner, ("category", &group.name), |ui| {
                            category_menu(ui, state, &group.name, repos, &mut group_to_delete);
                        });
                    }
                });
                if rename_taken && state.editing_group.is_some() {
                    category_name_taken_note(ui, &state.edit_group_buffer);
                }
                if state.confirm_delete_group.as_deref() == Some(group.name.as_str()) {
                    // Where `remove_group` puts them: the first category left, or a new one.
                    let heir = config
                        .repo_groups
                        .iter()
                        .find(|other| other.name != group.name)
                        .map_or("Repositories", |other| other.name.as_str());
                    match delete_category_question(ui, &group.name, repos, heir) {
                        Some(true) => {
                            group_to_delete = Some(group.name.clone());
                            state.confirm_delete_group = None;
                        }
                        Some(false) => state.confirm_delete_group = None,
                        None => {}
                    }
                }

                if is_collapsed {
                    continue;
                }

                for repo_path in &group.repos {
                    let base_name = std::path::Path::new(repo_path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(repo_path);

                    if !filter_lower.is_empty()
                        && !base_name.to_lowercase().contains(&filter_lower)
                        && !repo_path.to_lowercase().contains(&filter_lower)
                    {
                        continue;
                    }

                    let is_current = repo.root == *repo_path;
                    let (row_rect, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), ui_px(26.0)),
                        Sense::click_and_drag(),
                    );
                    // Rows scrolled out of the view cost their place only.
                    if !ui.is_rect_visible(row_rect) {
                        continue;
                    }
                    resp.dnd_set_drag_payload(RepoDragPayload {
                        path: repo_path.clone(),
                    });
                    // A repository of another category dropped on a row moves into this one.
                    let dragged_in = resp
                        .dnd_hover_payload::<RepoDragPayload>()
                        .filter(|payload| !group.repos.contains(&payload.path));
                    if dragged_in.is_some() {
                        drop_group_now = Some(group.name.clone());
                    }
                    if let Some(payload) = resp.dnd_release_payload::<RepoDragPayload>()
                        && !group.repos.contains(&payload.path)
                    {
                        repo_to_move = Some((payload.path.clone(), group.name.clone()));
                    }

                    if is_current {
                        ui.painter().rect_filled(
                            row_rect,
                            CornerRadius::same(crate::theme::RADIUS_ROW),
                            bg_selected(),
                        );
                    } else if resp.hovered() {
                        ui.painter().rect_filled(
                            row_rect,
                            CornerRadius::same(crate::theme::RADIUS_ROW),
                            bg_hover(),
                        );
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if dragged_in.is_some() {
                        ui.painter().rect_filled(
                            row_rect,
                            CornerRadius::same(crate::theme::RADIUS_ROW),
                            accent().linear_multiply(0.18),
                        );
                    }

                    // A click opens the repository in a new tab, at once (or goes to its tab
                    // when it has one), as Matteo asked on 2026-11-18: it used to replace the
                    // repository shown, after the time of a double click; *Open* in the row's
                    // menu still does that. A middle click adds a tab behind this one, staying
                    // here.
                    if resp.clicked() || resp.double_clicked() {
                        requested_action = Some(SidebarAction::OpenRepo(repo_path.clone()));
                        state.show_repo_manager = false;
                    } else if resp.middle_clicked() {
                        requested_action =
                            Some(SidebarAction::OpenRepoInBackground(repo_path.clone()));
                    }

                    // `…` and ✕ at the right end, drawn while the pointer is on the row (or
                    // the row's menu is open); always there to click and to be named.
                    let size = ui_px(16.0);
                    let del_btn_rect = Rect::from_min_size(
                        pos2(
                            row_rect.right() - size - 4.0,
                            row_rect.center().y - size / 2.0,
                        ),
                        vec2(size, size),
                    );
                    let menu_btn_rect = del_btn_rect.translate(vec2(-size - 2.0, 0.0));
                    let menu_btn = crate::icons::accessible(
                        ui.interact(
                            menu_btn_rect,
                            ui.scope_id().with(("repo_row_menu", repo_path)),
                            Sense::click(),
                        ),
                        egui::accesskit::Role::Button,
                        None,
                        &format!("Repository Options: {base_name}"),
                    )
                    .on_hover_text("Options");
                    let del_resp = crate::icons::accessible(
                        ui.interact(
                            del_btn_rect,
                            ui.scope_id().with(("repo_row_remove", repo_path)),
                            Sense::click(),
                        ),
                        egui::accesskit::Role::Button,
                        None,
                        &format!("Remove {base_name} from CtrlGit"),
                    )
                    .on_hover_text("Remove from CtrlGit (the folder stays on disk)");
                    if del_resp.clicked() {
                        repo_to_remove = Some(repo_path.clone());
                    }

                    // Its own id: the context menu below closes its popup on a left click.
                    let menu_id = menu_btn.id.with("repo_menu");
                    let mut choice = None;
                    let others = || -> Vec<&str> {
                        config
                            .repo_groups
                            .iter()
                            .map(|g| g.name.as_str())
                            .filter(|name| *name != group.name)
                            .collect()
                    };
                    egui::Popup::menu(&menu_btn).id(menu_id).show(|ui| {
                        choice = repo_menu(ui, repo_path, &others());
                    });
                    crate::popup::context_menu(&menu_btn, ("repository-button", repo_path), |ui| {
                        choice = repo_menu(ui, repo_path, &others());
                    });
                    crate::popup::context_menu(&resp, ("repository", repo_path), |ui| {
                        choice = repo_menu(ui, repo_path, &others());
                    });
                    let menu_open = egui::Popup::is_id_open(ui.ctx(), menu_id)
                        || crate::popup::context_menu_open(
                            ui.ctx(),
                            ("repository-button", repo_path),
                        )
                        || crate::popup::context_menu_open(ui.ctx(), ("repository", repo_path));
                    let show_buttons = menu_open
                        || (ui.rect_contains_pointer(row_rect)
                            && !egui::DragAndDrop::has_payload_of_type::<RepoDragPayload>(
                                ui.ctx(),
                            ));

                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(
                            row_rect.left() + 6.0,
                            row_rect.center().y - crate::theme::icon_px() / 2.0,
                        ),
                        crate::theme::icon_size(),
                    );
                    paint_codicon(
                        painter,
                        icon_rect,
                        Codicon::Repo,
                        if is_current { info() } else { text_muted() },
                    );
                    if show_buttons {
                        for (button, rect, icon, hot) in [
                            (&menu_btn, menu_btn_rect, Codicon::Ellipsis, text_bright()),
                            (&del_resp, del_btn_rect, Codicon::Close, danger()),
                        ] {
                            if button.hovered() {
                                painter.rect_filled(
                                    rect,
                                    CornerRadius::same(crate::theme::RADIUS_SMALL),
                                    bg_active(),
                                );
                            }
                            paint_codicon(
                                painter,
                                rect.shrink(2.0),
                                icon,
                                if button.hovered() { hot } else { text_muted() },
                            );
                        }
                    }

                    let badges = if is_current {
                        vec![RowBadge::new("Active", "●", success())]
                    } else {
                        Vec::new()
                    };
                    paint_row_label_and_badges(
                        painter,
                        row_rect,
                        // The room of the two buttons, kept when they are hidden: the badge
                        // does not move under the pointer.
                        2.0 * size + 8.0,
                        base_name,
                        font_body(),
                        if is_current {
                            text_bright()
                        } else {
                            text_primary()
                        },
                        &badges,
                    );

                    match choice {
                        None => {}
                        Some(RepoMenuChoice::Open(action)) => {
                            if !matches!(action, SidebarAction::OpenRepoInBackground(_)) {
                                state.show_repo_manager = false;
                            }
                            requested_action = Some(action);
                        }
                        Some(RepoMenuChoice::MoveTo(category)) => {
                            repo_to_move = Some((repo_path.clone(), category));
                        }
                        Some(RepoMenuChoice::NewCategory) => {
                            state.show_new_group_row = true;
                            state.new_group_buffer.clear();
                            state.new_group_focus = true;
                            state.new_group_for_repo = Some(repo_path.clone());
                        }
                        Some(RepoMenuChoice::Reveal) => {
                            requested_action = Some(SidebarAction::RevealPath(repo_path.clone()));
                        }
                        Some(RepoMenuChoice::Terminal) => {
                            requested_action = Some(SidebarAction::TerminalPath(repo_path.clone()));
                        }
                        Some(RepoMenuChoice::Editor) => {
                            requested_action = Some(SidebarAction::EditorPath(repo_path.clone()));
                        }
                        Some(RepoMenuChoice::CopyPath) => crate::buttons::copy_with_status(
                            ui.ctx(),
                            repo_path.clone(),
                            format!("Copied the repository's path: {repo_path}"),
                        ),
                        Some(RepoMenuChoice::Remove) => repo_to_remove = Some(repo_path.clone()),
                    }
                }
            }
            state.repo_drop_group = drop_group_now;

            if let Some(r) = repo_to_remove {
                requested_action = Some(SidebarAction::RemoveRepo(r));
            }
            if let Some((path, category)) = repo_to_move {
                requested_action = Some(SidebarAction::MoveRepoToCategory { path, category });
            }
            if let Some((old, new)) = group_rename {
                config.rename_group(&old, &new);
                crate::settings::save_settings(config);
            }
            if let Some(del) = group_to_delete {
                config.remove_group(&del);
                crate::settings::save_settings(config);
            }
        });

        return requested_action;
    }

    // Mode switcher: Refs vs Files
    ui.add_space(2.0);
    if state.last_repo_root != repo.root {
        // Listing every tracked file is slow on large repositories (especially on Windows), so
        // it is not done on every repository switch: the Files tab loads it in the background.
        state.repo_files.clear();
        state.files_loaded = false;
        state.files_loading = None;
        state.last_repo_root = repo.root.clone();
        // The folders opened stay: the app gives each repository its own on the switch; those
        // gone since it was left are forgotten once its files are in.
        state.prune_folders = true;
        state.cached_tree = None;
    }
    ui.horizontal(|ui| {
        let avail_w = ui.available_width();
        let btn_w = ((avail_w - 6.0) * 0.5).max(30.0);
        let compact_tabs = avail_w < 220.0;
        let refs_count = repo.branches.len()
            + repo.remote_branches.len()
            + repo.submodules.len()
            + repo.tags.len()
            + repo.worktrees.len()
            + repo.stashes.len();
        let files_count = state.repo_files.len();
        let is_refs = state.tab == SidebarTab::Refs;
        let is_explorer = state.tab == SidebarTab::Explorer;

        let refs_label = if compact_tabs {
            format!("({refs_count})")
        } else {
            "Refs".to_string()
        };
        let (refs_rect, refs_resp) =
            ui.allocate_exact_size(vec2(btn_w, crate::theme::list_row_h()), Sense::click());
        let refs_bg = if is_refs {
            bg_selected()
        } else if refs_resp.hovered() {
            bg_hover()
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(
            refs_rect,
            CornerRadius::same(crate::theme::RADIUS_ROW),
            refs_bg,
        );
        let icon_rect = Rect::from_min_size(
            pos2(
                refs_rect.left() + 6.0,
                refs_rect.center().y - crate::theme::icon_px() / 2.0,
            ),
            crate::theme::icon_size(),
        );
        paint_codicon(
            ui.painter(),
            icon_rect,
            Codicon::GitBranch,
            if is_refs { accent() } else { text_muted() },
        );
        if compact_tabs {
            ui.painter().text(
                pos2(refs_rect.right() - 5.0, refs_rect.center().y),
                Align2::RIGHT_CENTER,
                &refs_label,
                font_small(),
                if is_refs { text_bright() } else { text_muted() },
            );
        } else if btn_w >= 45.0 {
            ui.painter().text(
                pos2(refs_rect.left() + 24.0, refs_rect.center().y),
                Align2::LEFT_CENTER,
                &refs_label,
                font_small(),
                if is_refs { text_bright() } else { text_muted() },
            );
        }
        if refs_resp.clicked() {
            state.tab = SidebarTab::Refs;
        }

        let (exp_rect, exp_resp) =
            ui.allocate_exact_size(vec2(btn_w, crate::theme::list_row_h()), Sense::click());
        let exp_bg = if is_explorer {
            bg_selected()
        } else if exp_resp.hovered() {
            bg_hover()
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(
            exp_rect,
            CornerRadius::same(crate::theme::RADIUS_ROW),
            exp_bg,
        );
        let icon_rect = Rect::from_min_size(
            pos2(
                exp_rect.left() + 6.0,
                exp_rect.center().y - crate::theme::icon_px() / 2.0,
            ),
            crate::theme::icon_size(),
        );
        paint_codicon(
            ui.painter(),
            icon_rect,
            Codicon::Folder,
            if is_explorer { accent() } else { text_muted() },
        );
        if compact_tabs {
            ui.painter().text(
                pos2(exp_rect.right() - 5.0, exp_rect.center().y),
                Align2::RIGHT_CENTER,
                format!("({files_count})"),
                font_small(),
                if is_explorer {
                    text_bright()
                } else {
                    text_muted()
                },
            );
        } else if btn_w >= 45.0 {
            ui.painter().text(
                pos2(exp_rect.left() + 24.0, exp_rect.center().y),
                Align2::LEFT_CENTER,
                "Files",
                font_small(),
                if is_explorer {
                    text_bright()
                } else {
                    text_muted()
                },
            );
        }
        if exp_resp.clicked() {
            state.tab = SidebarTab::Explorer;
        }
    });

    if state.tab == SidebarTab::Explorer {
        ui.add_space(4.0);

        let received = state.files_loading.as_ref().map(|rx| rx.try_recv());
        match received {
            Some(Ok(Some((files, hash)))) => {
                state.repo_files = files;
                state.files_hash = hash;
                state.files_loaded = true;
                state.files_loading = None;
                state.cached_tree = None;
                if std::mem::take(&mut state.prune_folders) {
                    retain_existing_folders(&mut state.expanded_folders, &state.repo_files);
                }
            }
            // Read again and found as it was, or the thread is gone: the list on screen stays.
            Some(Ok(None) | Err(crossbeam_channel::TryRecvError::Disconnected)) => {
                state.files_loaded = true;
                state.files_loading = None;
                state.prune_folders = false;
            }
            Some(Err(crossbeam_channel::TryRecvError::Empty)) | None => {}
        }
        // Read again, in the background, when the index changed since the list was read (a
        // commit, checkout, pull or `git rm` adding or removing files): the tree stays on screen
        // meanwhile, and is built again only if the list differs. The refresh reads the index's
        // size and time anyway; nothing is read here.
        let index = repo.working.index_stamp;
        let read_again =
            state.files_loaded && state.files_loading.is_none() && state.files_index != index;
        if (!state.files_loaded || read_again) && state.files_loading.is_none() {
            let (tx, rx) = crossbeam_channel::bounded(1);
            let root = repo.root.clone();
            let ctx = ui.ctx().clone();
            let previous = read_again.then_some(state.files_hash);
            let spawned = std::thread::Builder::new()
                .name("ctrlgit-list-files".into())
                .spawn(move || {
                    let read = match ctrlgit_core::get_repo_files(&root) {
                        Ok(files) => {
                            let hash = files_hash(&files);
                            (previous != Some(hash)).then_some((files, hash))
                        }
                        // A read again that fails keeps the list shown.
                        Err(_) if previous.is_some() => None,
                        Err(_) => Some((Vec::new(), files_hash(&[]))),
                    };
                    let _ = tx.send(read);
                    ctx.request_repaint();
                });
            if spawned.is_ok() {
                state.files_index = index;
                state.files_loading = Some(rx);
                if read_again {
                    // As Reload Files: the open folders gone with the files are forgotten.
                    state.prune_folders = true;
                }
            }
        }

        let filter_lower = state.files_filter.to_lowercase();
        let needs_rebuild = state.cached_tree.is_none()
            || state.cached_filter != filter_lower
            || state.cached_files_len != state.repo_files.len();

        if needs_rebuild {
            let matched_files: Vec<String> = state
                .repo_files
                .iter()
                .filter(|f| filter_lower.is_empty() || f.to_lowercase().contains(&filter_lower))
                .cloned()
                .collect();
            let new_tree = TreeNode::build_tree_from_paths(&matched_files);
            state.cached_tree = Some(new_tree);
            state.cached_filter = filter_lower.clone();
            state.cached_files_len = state.repo_files.len();
        }

        let is_filtering = !filter_lower.is_empty();
        if is_filtering && needs_rebuild {
            // Every folder with a match shows open; the user's own stay as they are.
            state.filter_folders = state
                .cached_tree
                .as_ref()
                .map(|tree| {
                    TreeNode::collect_all_folder_paths(tree)
                        .into_iter()
                        .collect()
                })
                .unwrap_or_default();
        }

        let mut toggle_folders = false;
        let mut reload_clicked = false;

        // Laid out right to left: the reload at the end of the row, as in the other lists.
        let folders_open = !shown_folders(state, is_filtering).is_empty();
        let has_folders = state
            .cached_tree
            .as_ref()
            .is_some_and(TreeNode::has_folders);
        crate::toolbar::filter_row(ui, &mut state.files_filter, "Filter files...", |ui| {
            if codicon_icon_button(ui, Codicon::Refresh, 14.0, "Reload Files").clicked() {
                reload_clicked = true;
            }
            if crate::toolbar::fold_all_button_enabled(ui, folders_open, "Folders", has_folders) {
                toggle_folders = true;
            }
        });

        if toggle_folders {
            let all = match &state.cached_tree {
                Some(tree) if !folders_open => TreeNode::collect_all_folder_paths(tree)
                    .into_iter()
                    .collect(),
                _ => HashSet::new(),
            };
            *shown_folders(state, is_filtering) = all;
        }
        if state.sparse_checkout {
            // Wrapped: in a narrow sidebar the button goes under the words, never out of sight.
            ui.horizontal_wrapped(|ui| {
                ui.add_space(6.0);
                let (icon_rect, _) =
                    ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                paint_codicon(ui.painter(), icon_rect, Codicon::ListTree, text_muted());
                ui.label(
                    egui::RichText::new("Sparse checkout: some folders only")
                        .font(font_small())
                        .color(text_muted()),
                );
                if ui
                    .small_button("Choose Folders…")
                    .on_hover_text("Which folders are in the working tree (git sparse-checkout)")
                    .clicked()
                {
                    requested_action = Some(SidebarAction::OpenSparseCheckout);
                }
            });
        }
        if reload_clicked {
            state.files_loaded = false;
            state.files_loading = None;
            state.prune_folders = true;
            state.cached_tree = None;
        }
        if !state.files_loaded {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.spinner();
                ui.label(
                    egui::RichText::new("Loading files…")
                        .font(font_small())
                        .color(text_dim()),
                );
            });
        }

        ui.add_space(4.0);
        ui.separator();

        if let Some(ref tree) = state.cached_tree {
            let is_empty = tree.is_empty();
            egui::ScrollArea::vertical()
                .id_salt("sidebar_explorer_scroll")
                .show(ui, |ui| {
                    if is_empty {
                        ui.add_space(20.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("No files found")
                                    .color(text_dim())
                                    .font(font_small()),
                            );
                        });
                    } else {
                        // Whether a file is tracked is read in its menu, from git's attributes
                        // (a `.gitattributes` of a folder too: the targeted review of 0.33, I4).
                        let lfs = (crate::inspector::lfs_reads::installed(ui.ctx()) == Some(true))
                            .then_some(state.last_repo_root.as_str());
                        let open_folders = if is_filtering {
                            &mut state.filter_folders
                        } else {
                            &mut state.expanded_folders
                        };
                        state
                            .tree_heights
                            .shape(ui, expanded_shape(open_folders), false);
                        for node in tree.values() {
                            if let Some(action) = render_repo_tree_node_actions(
                                ui,
                                node,
                                state.selected_file.as_deref(),
                                open_folders,
                                &mut state.tree_heights,
                                0,
                                lfs,
                            ) {
                                match action {
                                    RepoTreeAction::OpenFile(path) => {
                                        state.selected_file = Some(path.clone());
                                        requested_action = Some(SidebarAction::OpenFile(path));
                                    }
                                    RepoTreeAction::EditFile(path) => {
                                        state.selected_file = Some(path.clone());
                                        requested_action = Some(SidebarAction::EditFile(path));
                                    }
                                    RepoTreeAction::PreviewMarkdown(path) => {
                                        state.selected_file = Some(path.clone());
                                        requested_action =
                                            Some(SidebarAction::PreviewMarkdown(path));
                                    }
                                    RepoTreeAction::OpenExternally(path) => {
                                        requested_action =
                                            Some(SidebarAction::OpenFileExternally(path));
                                    }
                                    RepoTreeAction::RevealInFolder(path) => {
                                        requested_action = Some(SidebarAction::RevealPath(path));
                                    }
                                    RepoTreeAction::FilterGraph(path) => {
                                        requested_action =
                                            Some(SidebarAction::FilterGraphByPath(path));
                                    }
                                    RepoTreeAction::LfsLock(path, lock) => {
                                        requested_action =
                                            Some(SidebarAction::LfsLock { path, lock });
                                    }
                                    RepoTreeAction::TakeFromBranch(path) => {
                                        requested_action =
                                            Some(SidebarAction::TakeFileFromBranch(path));
                                    }
                                }
                            }
                        }
                    }
                });
        }

        return requested_action;
    }

    ui.add_space(4.0);

    // Search filter & Collapse All / Expand All toggle
    let mut toggle_all: Option<bool> = None;

    let any_open = state.branches_open
        || state.remotes_open
        || state.pull_requests_open
        || state.tags_open
        || state.worktrees_open
        || state.submodules_open
        || state.stashes_open;
    crate::toolbar::filter_row(ui, &mut state.refs_filter, "Filter refs...", |ui| {
        if crate::toolbar::fold_all_button(ui, any_open, "Sections") {
            toggle_all = Some(!any_open);
        }
    });
    if let Some(open) = toggle_all {
        state.branches_open = open;
        state.remotes_open = open;
        state.pull_requests_open = open;
        state.tags_open = open;
        state.worktrees_open = open;
        state.submodules_open = open;
        state.stashes_open = open;
    }

    ui.add_space(6.0);
    ui.separator();

    let filter_lower = state.refs_filter.to_lowercase();
    let matches = state.matches_of_the_filter(repo, &filter_lower);
    let count = |all: usize, of: fn(&FilterMatches) -> usize| Count {
        all,
        matching: matches.as_ref().map(of),
    };

    // As wide as the panel whatever the rows' width: a scroll area that shrinks to its content
    // would take the scroll bar's lane with it.
    let list = egui::ScrollArea::vertical().auto_shrink([false, true]);
    list.show(ui, |ui| {
        // The sections' buttons and the rows' eyes and menus stay left of the scroll bar
        // (review 2026-12-01b, B13).
        crate::inspector::panel_kit::keep_clear_of_scroll_bar(ui);
        // Active Branch summary
        if let Some(ref active) = repo.branch {
            ui.add_space(4.0);
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                    paint_codicon(ui.painter(), icon_rect, Codicon::GitBranch, success());
                    ui.label(egui::RichText::new("Active:").font(font_small()).color(text_dim()));
                    // Truncated: a long name would widen the scroll content and push every row's
                    // badges past the sidebar's right edge.
                    ui.add(egui::Label::new(egui::RichText::new(active).font(font_body()).color(success()).strong()).truncate())
                        .on_hover_text(active);
                });
            });
            ui.add_space(4.0);
        }

        // Local Branches (LOCAL)
        let mut add_branch_clicked = false;
        let branches_id = ui.make_persistent_id("sidebar_branches_section");
        let mut branches_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), branches_id, state.branches_open);
        if let Some(open) = toggle_all {
            branches_collapsing.set_open(open);
        }
        if std::mem::take(&mut state.sections_from_config[0]) {
            branches_collapsing.set_open(state.branches_open);
        }
        let mut branches_title_clicked = false;
        let all_local_muted = !repo.branches.is_empty()
            && repo.branches.iter().all(|b| state.muted_branches.contains(&b.name));
        let eye_state = Some((
            all_local_muted,
            "Hide all local branches in graph",
            "Show all local branches in graph",
        ));
        let mut branches_header = branches_collapsing.show_header(ui, |ui| {
            let header = render_collapsing_section_header(
                ui,
                Codicon::GitBranch,
                "LOCAL",
                listed(repo, RepoPart::Branches, count(repo.branches.len(), |m| m.local)),
                &[HeaderButton::add("Create branch...")],
                eye_state,
            );
            add_branch_clicked |= header.add_clicked;
            branches_title_clicked = header.title_clicked;
            if header.eye_clicked {
                requested_action = Some(SidebarAction::ToggleMuteAllLocalBranches);
            }
            if let Some(source) = header.dropped_payload {
                requested_action = Some(SidebarAction::Branch(BranchAction::Dropped {
                    source,
                    target: crate::branch_menu::BranchDragPayload {
                        name: "LOCAL".to_string(),
                        remote: false,
                        section: true,
                    },
                }));
            }
            if let Some(title) = header.title_response {
                crate::popup::context_menu(&title, "local-branches-header", |ui| {
                    let clean_up = ui.button(CLEAN_UP_BRANCHES).on_hover_text(
                        "Delete together the branches merged into the one checked out, or whose remote branch is gone: listed first, to tick",
                    );
                    if clean_up.clicked() {
                        requested_action = Some(SidebarAction::CleanUpBranches);
                        crate::popup::close(ui);
                    }
                });
            }
        });
        if branches_title_clicked {
            branches_header.toggle();
        }
        let (arrow, _, body_opt) = branches_header.body(|ui| {
            unread_row(ui, repo, RepoPart::Branches);
            let shown = repo.branches.iter().filter(|b| filter_lower.is_empty() || b.name.to_lowercase().contains(&filter_lower));
            let tree = branch_tree::build(shown, |b| b.name.as_str());
            let folder_eye = show_branch_tree(ui, &tree, 0, &repo.root, "local", toggle_all, &filter_lower, &state.muted_branches, &|b| b.name.clone(), &mut |ui, b, label, indent| {
                let is_current = b.current;
                let is_muted = state.muted_branches.contains(&b.name);
                let text_color = if is_muted {
                    text_muted()
                } else if is_current {
                    success()
                } else {
                    text_primary()
                };
                let branch_name = b.name.clone();

                let (row_rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), crate::theme::list_row_h()), Sense::click_and_drag());
                let dropped_source = branch_drag_and_drop(ui, &resp, row_rect, &branch_name, false);
                if let Some(source) = dropped_source.clone() {
                    requested_action = Some(SidebarAction::Branch(BranchAction::Dropped {
                        source,
                        target: crate::branch_menu::BranchDragPayload {
                            name: branch_name.clone(),
                            remote: false,
                            section: false,
                        },
                    }));
                }
                if is_current {
                    ui.painter().rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_ROW), success().linear_multiply(0.12));
                }
                if resp.hovered() {
                    ui.painter().rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }

                // Generous 22x22 hit box allocated unconditionally on every frame
                let eye_rect = Rect::from_min_size(
                    pos2(row_rect.right() - 22.0, row_rect.top()),
                    vec2(22.0, row_rect.height()),
                );
                let eye_resp = ui.interact(
                    eye_rect,
                    ui.make_persistent_id((b.name.as_str(), "mute_toggle")),
                    Sense::click(),
                );
                if eye_resp.clicked() {
                    requested_action = Some(SidebarAction::ToggleMuteBranch(b.name.clone()));
                }

                state.picks.drawn(PickKind::Local, &b.name);
                if state.picks.contains(PickKind::Local, &b.name) {
                    paint_picked(ui, row_rect);
                }
                if resp.clicked()
                    && dropped_source.is_none()
                    && !eye_resp.clicked()
                    && !eye_resp.hovered()
                    && !state.picks.click(ui, PickKind::Local, &b.name)
                {
                    requested_action = Some(SidebarAction::SelectCommit(b.hash.clone()));
                }

                let twice = crate::double_click::on(&resp, ("branch", b.name.as_str()));
                if twice && !is_current && dropped_source.is_none() && !eye_resp.hovered() {
                    requested_action = Some(SidebarAction::CheckoutBranch(branch_name.clone()));
                }
                match state.keys.row(ui, egui::Id::unique(("sidebar-local", b.name.as_str())), &resp) {
                    Some(keys::RowAsk::Select) => {
                        requested_action = Some(SidebarAction::SelectCommit(b.hash.clone()));
                    }
                    Some(keys::RowAsk::Activate) if !is_current => {
                        requested_action = Some(SidebarAction::CheckoutBranch(branch_name.clone()));
                    }
                    _ => {}
                }

                // Render row content
                let painter = ui.painter();
                let icon_rect = Rect::from_min_size(
                    pos2(row_rect.left() + 4.0 + indent, row_rect.center().y - crate::theme::icon_px() / 2.0),
                    crate::theme::icon_size(),
                );
                if is_current {
                    paint_codicon(painter, icon_rect, Codicon::Check, success());
                } else {
                    paint_codicon(painter, icon_rect, Codicon::GitBranch, if is_muted { text_muted() } else { text_secondary() });
                }

                let (tracking_label, tracking_compact, tracking_color, tracking_tooltip) = match &b.upstream {
                    Some(up) if up.gone => (
                        "GONE".to_string(),
                        "!".to_string(),
                        warning(),
                        format!("Upstream {} no longer exists. Push to recreate it.", up.name),
                    ),
                    Some(up) => {
                        let label = match (up.ahead, up.behind) {
                            (0, 0) => "SYNC".to_string(),
                            (ahead, 0) => format!("↑{}", ahead),
                            (0, behind) => format!("↓{}", behind),
                            (ahead, behind) => format!("↑{} ↓{}", ahead, behind),
                        };
                        let compact = match (up.ahead, up.behind) {
                            (0, 0) => "\u{E182}".to_string(),
                            (ahead, behind) if ahead > 0 && behind > 0 => format!("↑{ahead}↓{behind}"),
                            _ => label.clone(),
                        };
                        let tooltip = format!(
                            "Local branch: {}\nUpstream: {}\n{} commit(s) to push\n{} commit(s) to pull",
                            b.name, up.name, up.ahead, up.behind
                        );
                        // Diverged is the state that needs a decision: not the green of
                        // "only to push".
                        let color = if up.ahead > 0 && up.behind > 0 {
                            warning()
                        } else if up.ahead > 0 {
                            success()
                        } else if up.behind > 0 {
                            info()
                        } else {
                            text_muted()
                        };
                        (label, compact, color, tooltip)
                    }
                    None => (
                        "LOCAL".to_string(),
                        "L".to_string(),
                        text_muted(),
                        format!(
                            "Local branch: {}\nNo upstream is configured. Push will set one using the default remote.",
                            b.name
                        ),
                    ),
                };

                // The CI status of the branch once pushed: its tip is the upstream's commit.
                let ci = match &b.upstream {
                    Some(up) if !up.gone && up.ahead == 0 => state.ci.status(&b.hash).filter(|s| s.state.is_some()),
                    _ => None,
                };
                let ci_w = if ci.is_some() { crate::theme::icon_px() + 6.0 } else { 0.0 };
                let branch_row = crate::icons::accessible(resp.clone(), egui::Role::Button, Some(is_current), &format!("Local branch {}", b.name)).on_hover_text(format!(
                    "{}\n{}Drag it onto another local branch to merge, fast-forward, rebase or check out.",
                    tracking_tooltip,
                    if is_current { "" } else { "Double-click to check it out. " }
                ));
                // Reserve 24.0px so badges NEVER overlap the eye button (and the CI mark)!
                paint_row_label_and_badges(
                    painter,
                    row_rect.with_min_x(row_rect.left() + indent),
                    24.0 + ci_w,
                    label,
                    font_body(),
                    text_color,
                    &[RowBadge::new(tracking_label, tracking_compact, if is_muted { text_muted() } else { tracking_color })],
                );

                let show_eye = is_muted || resp.hovered() || eye_resp.hovered();
                if show_eye {
                    let (eye_icon, eye_color, eye_tooltip) = if is_muted {
                        (Codicon::EyeClosed, warning(), format!("Branch '{}' is hidden in graph. Click to unhide.", b.name))
                    } else {
                        (Codicon::Eye, text_muted(), format!("Click to hide branch '{}' from graph", b.name))
                    };
                    if eye_resp.hovered() {
                        painter.rect_filled(eye_rect.shrink(2.0), CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                    }
                    let icon_rect = Rect::from_center_size(eye_rect.center(), vec2(13.0, 13.0));
                    paint_codicon(painter, icon_rect, eye_icon, if eye_resp.hovered() { warning() } else { eye_color });
                    eye_resp.on_hover_text(eye_tooltip);
                }
                if let Some(ci) = &ci {
                    let m_rect = Rect::from_center_size(
                        pos2(row_rect.right() - 26.0 - ci_w / 2.0, row_rect.center().y),
                        vec2(ci_w - 2.0, row_rect.height() - 2.0),
                    );
                    crate::ci_marks::mark(
                        ui,
                        m_rect,
                        egui::Id::unique(("sidebar-local-ci", b.name.as_str())),
                        ci,
                        &format!("branch {}", b.name),
                    );
                }
                // Context Menu on ENTIRE row
                crate::popup::window_sized_context_menu(&branch_row, ("local-branch", &b.name), |ui| {
                    if let Some(action) = state.picks.menu(ui, PickKind::Local, &b.name, repo.branch.as_deref()) {
                        if action.is_some() {
                            requested_action = action;
                        }
                        return;
                    }
                    if let Some(action) = local_branch_menu(ui, repo, ancestry, b) {
                        requested_action = Some(SidebarAction::Branch(action));
                    }
                });
            });
            if let Some((folder, branches)) = folder_eye {
                requested_action = Some(SidebarAction::ToggleMuteBranchFolder { folder, branches });
            }
        });
        crate::disclosure::hand_over(&arrow);
        state.branches_open = body_opt.is_some();
        if add_branch_clicked {
            requested_action = Some(SidebarAction::CreateBranchPrompt(repo.branch.clone().unwrap_or_else(|| "HEAD".to_string())));
        }

        ui.add_space(6.0);

        // Remote Branches & Remotes (REMOTE)
        // Shown without remotes too: its header is where the first one is added.
        {
            let mut add_remote_clicked = false;
            let remotes_id = ui.make_persistent_id("sidebar_remotes_section");
            let mut remotes_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), remotes_id, state.remotes_open);
            if let Some(open) = toggle_all {
                remotes_collapsing.set_open(open);
            }
            if std::mem::take(&mut state.sections_from_config[1]) {
                remotes_collapsing.set_open(state.remotes_open);
            }
            let mut remotes_title_clicked = false;
            let mut remotes_header = remotes_collapsing.show_header(ui, |ui| {
                let all_remote_muted = !repo.remote_branches.is_empty()
                    && repo.remote_branches.iter().all(|rb| state.muted_branches.contains(&rb.name));
                let eye_state = Some((
                    all_remote_muted,
                    "Hide all remote branches in graph",
                    "Show all remote branches in graph",
                ));
                let header = render_collapsing_section_header(
                    ui,
                    Codicon::Cloud,
                    "REMOTE",
                    listed(repo, RepoPart::Branches, count(repo.remote_branches.len(), |m| m.remote)),
                    &[HeaderButton::add("Add remote...")],
                    eye_state,
                );
                add_remote_clicked |= header.add_clicked;
                remotes_title_clicked = header.title_clicked;
                if header.eye_clicked {
                    requested_action = Some(SidebarAction::ToggleMuteAllRemoteBranches);
                }
            });
            if remotes_title_clicked {
                remotes_header.toggle();
            }
            let (arrow, _, body_opt) = remotes_header.body(|ui| {
                let unread = unread_row(ui, repo, RepoPart::Remotes)
                    || unread_row(ui, repo, RepoPart::Branches);
                let mut remotes_list = repo.remotes.clone();
                for rb in &repo.remote_branches {
                    if let Some(idx) = rb.name.find('/') {
                        let r = &rb.name[..idx];
                        if !remotes_list.iter().any(|existing| existing == r) {
                            remotes_list.push(r.to_string());
                        }
                    }
                }

                if remotes_list.is_empty() && !unread {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("No remotes configured.").font(font_small()).color(text_dim()));
                        if ui.button(egui::RichText::new("\u{E3D4} Add").font(font_small())).clicked() {
                            requested_action = Some(SidebarAction::AddRemotePrompt);
                        }
                    });
                } else {
                    for r_name in &remotes_list {
                        let remote_branches: Vec<&ctrlgit_core::types::NamedRef> = repo
                            .remote_branches
                            .iter()
                            .filter(|rb| {
                                ctrlgit_core::ops::split_remote_branch(&remotes_list, &rb.name)
                                    .is_some_and(|(r, _)| r == *r_name)
                                    || (rb.name.starts_with(r_name) && rb.name.chars().nth(r_name.len()) == Some('/'))
                            })
                            .collect();

                        if !filter_lower.is_empty()
                            && !remote_branches.iter().any(|rb| rb.name.to_lowercase().contains(&filter_lower))
                            && !r_name.to_lowercase().contains(&filter_lower)
                        {
                            continue;
                        }

                        let r_detail = repo.remote_details.iter().find(|d| d.name == *r_name);
                        let tooltip = match r_detail {
                            Some(d) => {
                                let mut tip = format!("Remote '{}'", r_name);
                                if let Some(ref fetch) = d.fetch_url {
                                    tip.push_str(&format!("
Fetch: {fetch}"));
                                }
                                if let Some(ref push) = d.push_url
                                    && Some(push) != d.fetch_url.as_ref() {
                                        tip.push_str(&format!("
Push:  {push}"));
                                    }
                                tip
                            }
                            None => format!("Remote '{}'", r_name),
                        };

                        let group_id = ui.make_persistent_id(("sidebar_remote_group", crate::view_state::of(ui.ctx(), &repo.root), r_name.as_str()));
                        let mut group_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), group_id, true);
                        if let Some(open) = toggle_all {
                            group_collapsing.set_open(open);
                        }

                        let r_name_clone = r_name.clone();
                        let remote_open = group_collapsing.is_open();
                        // A click on the row opens or closes it, as on a branch folder; one on
                        // its eye only hides its branches.
                        let mut toggle_remote = false;

                        let mut group_header = group_collapsing.show_header(ui, |ui| {
                            let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ui_px(20.0)), Sense::click_and_drag());
                            let resp = crate::icons::accessible(resp, egui::Role::Button, Some(remote_open), &format!("Remote {r_name_clone}"));
                            let droppable = |payload: &crate::branch_menu::BranchDragPayload| !payload.remote;
                            if resp
                                .dnd_hover_payload::<crate::branch_menu::BranchDragPayload>()
                                .is_some_and(|p| droppable(&p))
                            {
                                ui.painter().rect_stroke(
                                    row_rect,
                                    CornerRadius::same(crate::theme::RADIUS_ROW),
                                    Stroke::new(2.0, accent()),
                                    egui::epaint::StrokeKind::Inside,
                                );
                            }
                            if let Some(payload) = resp
                                .dnd_release_payload::<crate::branch_menu::BranchDragPayload>()
                                .filter(|p| droppable(p))
                            {
                                requested_action = Some(SidebarAction::Branch(BranchAction::Dropped {
                                    source: (*payload).clone(),
                                    target: crate::branch_menu::BranchDragPayload {
                                        name: r_name_clone.clone(),
                                        remote: true,
                                        section: true,
                                    },
                                }));
                            }
                            if resp.hovered() {
                                ui.painter().rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                            }

                            let painter = ui.painter();
                            let icon_rect = Rect::from_min_size(
                                pos2(row_rect.left() + 2.0, row_rect.center().y - 6.0),
                                vec2(12.0, 12.0),
                            );
                            paint_codicon(painter, icon_rect, Codicon::Cloud, accent());

                            let count = remote_branches.len();
                            let count_text = count.to_string();
                            let count_w = crate::fit::text_width(ui, &count_text, font_small()) + 4.0;

                            let all_this_remote_muted = !remote_branches.is_empty()
                                && remote_branches.iter().all(|rb| state.muted_branches.contains(&rb.name));

                            let eye_rect = Rect::from_min_size(
                                pos2(row_rect.right() - 22.0, row_rect.top()),
                                vec2(22.0, row_rect.height()),
                            );
                            let eye_resp = ui.interact(
                                eye_rect,
                                ui.make_persistent_id((r_name_clone.as_str(), "remote_group_eye")),
                                Sense::click(),
                            );
                            if eye_resp.clicked() {
                                requested_action = Some(SidebarAction::ToggleMuteRemoteGroup(r_name_clone.clone()));
                            } else if resp.clicked() && !eye_resp.hovered() {
                                toggle_remote = true;
                            }

                            let show_remote_eye = all_this_remote_muted || resp.hovered() || eye_resp.hovered();
                            if show_remote_eye {
                                let (icon, color, tooltip) = if all_this_remote_muted {
                                    (
                                        Codicon::EyeClosed,
                                        warning(),
                                        format!("All branches of '{r_name_clone}' are hidden in graph. Click to show."),
                                    )
                                } else {
                                    (
                                        Codicon::Eye,
                                        text_muted(),
                                        format!("Click to hide all branches of '{r_name_clone}' from graph"),
                                    )
                                };
                                if eye_resp.hovered() {
                                    painter.rect_filled(eye_rect.shrink(2.0), CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                                }
                                let icon_rect = Rect::from_center_size(eye_rect.center(), vec2(13.0, 13.0));
                                paint_codicon(painter, icon_rect, icon, if eye_resp.hovered() { warning() } else { color });
                                eye_resp.on_hover_text(tooltip);
                            }

                            // Branch count badge placed safely before the eye button
                            painter.text(
                                pos2(row_rect.right() - 26.0, row_rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                &count_text,
                                font_small(),
                                text_dim(),
                            );

                            let label_rect = Rect::from_min_max(
                                pos2(row_rect.left() + 18.0, row_rect.top()),
                                pos2(row_rect.right() - 26.0 - count_w - 4.0, row_rect.bottom()),
                            );
                            crate::fit::paint_elided(
                                &ui.painter().with_clip_rect(label_rect),
                                pos2(row_rect.left() + 18.0, row_rect.center().y),
                                egui::Align::Min,
                                &r_name_clone,
                                font_body(),
                                if all_this_remote_muted { text_muted() } else { text_primary() },
                                label_rect.width(),
                            );

                            let resp = resp.on_hover_text(tooltip);
                            crate::popup::window_sized_context_menu(&resp, ("remote", &r_name_clone), |ui| {
                                ui.set_min_width(200.0);
                                ui.label(egui::RichText::new(format!("Remote: {r_name_clone}")).font(font_small()).color(text_dim()));
                                ui.separator();
                                if ui.button(format!("Fetch '{r_name_clone}'")).clicked() {
                                    requested_action = Some(SidebarAction::FetchRemote(r_name_clone.clone()));
                                    crate::popup::close(ui);
                                }
                                if ui.button(format!("Prune Stale Branches ('{r_name_clone}')")).clicked() {
                                    requested_action = Some(SidebarAction::PruneRemote(r_name_clone.clone()));
                                    crate::popup::close(ui);
                                }
                                ui.separator();
                                if ui.button("Edit Remote URL...").clicked() {
                                    requested_action = Some(SidebarAction::EditRemoteUrlPrompt(r_name_clone.clone()));
                                    crate::popup::close(ui);
                                }
                                if ui.button("Rename Remote...").clicked() {
                                    requested_action = Some(SidebarAction::RenameRemotePrompt(r_name_clone.clone()));
                                    crate::popup::close(ui);
                                }
                                if ui
                                    .button(crate::buttons::danger_item("Remove Remote...", true))
                                    .clicked()
                                {
                                    requested_action = Some(SidebarAction::RemoveRemotePrompt(r_name_clone.clone()));
                                    crate::popup::close(ui);
                                }
                                if let Some(detail) = r_detail
                                    && let Some(ref fetch) = detail.fetch_url {
                                        ui.separator();
                                        if ui.button("Copy Remote URL").clicked() {
                                            crate::buttons::copy_with_status(
                                                ui.ctx(),
                                                fetch.clone(),
                                                format!("Copied the remote's URL: {fetch}"),
                                            );
                                            crate::popup::close(ui);
                                        }
                                    }
                            });
                        });

                        if toggle_remote {
                            group_header.toggle();
                        }
                        let (arrow, _, _) = group_header.body(|ui| {
                            if remote_branches.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.add_space(20.0);
                                    ui.label(egui::RichText::new("(no branches fetched)").font(font_small()).color(text_dim()));
                                    if ui.button(egui::RichText::new("Fetch").font(font_small())).clicked() {
                                        requested_action = Some(SidebarAction::FetchRemote(r_name_clone.clone()));
                                    }
                                });
                            } else {
                                let shown = remote_branches
                                    .iter()
                                    .copied()
                                    .filter(|rb| filter_lower.is_empty() || rb.name.to_lowercase().contains(&filter_lower));
                                let tree = branch_tree::build(shown, |rb| name_in_remote(r_name, &rb.name));
                                let scope = format!("remote/{r_name}");
                                let folder_eye = show_branch_tree(ui, &tree, 0, &repo.root, &scope, toggle_all, &filter_lower, &state.muted_branches, &|rb| rb.name.clone(), &mut |ui, rb, label, indent| {
                                    let rb_name = rb.name.clone();

                                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), crate::theme::list_row_h()), Sense::click_and_drag());
                                    let resp = crate::icons::accessible(resp, egui::Role::Button, None, &format!("Remote branch {rb_name}"));
                                    let dropped_source = branch_drag_and_drop(ui, &resp, row_rect, &rb_name, true);
                                    if let Some(source) = dropped_source {
                                        requested_action = Some(SidebarAction::Branch(BranchAction::Dropped {
                                            source,
                                            target: crate::branch_menu::BranchDragPayload {
                                                name: rb_name.clone(),
                                                remote: true,
                                                section: false,
                                            },
                                        }));
                                    }
                                    if resp.hovered() {
                                        ui.painter().rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                    }

                                    let is_muted = state.muted_branches.contains(&rb_name);
                                    let eye_rect = Rect::from_min_size(
                                        pos2(row_rect.right() - 22.0, row_rect.top()),
                                        vec2(22.0, row_rect.height()),
                                    );
                                    let eye_resp = ui.interact(
                                        eye_rect,
                                        ui.make_persistent_id((rb_name.as_str(), "remote_mute_toggle")),
                                        Sense::click(),
                                    );
                                    if eye_resp.clicked() {
                                        requested_action = Some(SidebarAction::ToggleMuteBranch(rb_name.clone()));
                                    }

                                    state.picks.drawn(PickKind::Remote, &rb_name);
                                    if state.picks.contains(PickKind::Remote, &rb_name) {
                                        paint_picked(ui, row_rect);
                                    }
                                    let select = || SidebarAction::SelectRef {
                                        full: format!("refs/remotes/{rb_name}"),
                                        hash: rb.hash.clone(),
                                    };
                                    if resp.clicked()
                                        && !eye_resp.clicked()
                                        && !eye_resp.hovered()
                                        && !state.picks.click(ui, PickKind::Remote, &rb_name)
                                    {
                                        requested_action = Some(select());
                                    }

                                    // In full when a local branch has its name, which git takes first.
                                    let checkout = || SidebarAction::CheckoutBranch(crate::branch_menu::branch_revision(repo, &rb_name, true));
                                    if crate::double_click::on(&resp, ("remote branch", rb_name.as_str())) && !eye_resp.hovered() {
                                        requested_action = Some(checkout());
                                    }
                                    match state.keys.row(ui, egui::Id::unique(("sidebar-remote", rb_name.as_str())), &resp) {
                                        Some(keys::RowAsk::Select) => {
                                            requested_action = Some(select());
                                        }
                                        Some(keys::RowAsk::Activate) => {
                                            requested_action = Some(checkout());
                                        }
                                        None => {}
                                    }

                                    let painter = ui.painter();
                                    let icon_rect = Rect::from_min_size(
                                        pos2(row_rect.left() + 16.0 + indent, row_rect.center().y - crate::theme::icon_px() / 2.0),
                                        crate::theme::icon_size(),
                                    );
                                    paint_codicon(painter, icon_rect, Codicon::Cloud, if is_muted { text_muted() } else { text_secondary() });

                                    let label_left = row_rect.left() + 34.0 + indent;
                                    let text_clip = painter.with_clip_rect(Rect::from_min_max(
                                        pos2(label_left, row_rect.top()),
                                        pos2(row_rect.right() - 24.0, row_rect.bottom()),
                                    ));
                                    crate::fit::paint_elided(
                                        &text_clip,
                                        pos2(label_left, row_rect.center().y),
                                        egui::Align::Min,
                                        label,
                                        font_small(),
                                        if is_muted { text_muted() } else { text_secondary() },
                                        row_rect.right() - 24.0 - label_left,
                                    );

                                    let show_eye = is_muted || resp.hovered() || eye_resp.hovered();
                                    if show_eye {
                                        let (eye_icon, eye_color, eye_tooltip) = if is_muted {
                                            (Codicon::EyeClosed, warning(), format!("Remote branch '{rb_name}' is hidden in graph. Click to unhide."))
                                        } else {
                                            (Codicon::Eye, text_muted(), format!("Click to hide remote branch '{rb_name}' from graph"))
                                        };
                                        if eye_resp.hovered() {
                                            painter.rect_filled(eye_rect.shrink(2.0), CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                                        }
                                        let icon_rect = Rect::from_center_size(eye_rect.center(), vec2(13.0, 13.0));
                                        paint_codicon(painter, icon_rect, eye_icon, if eye_resp.hovered() { warning() } else { eye_color });
                                        eye_resp.on_hover_text(eye_tooltip);
                                    }
                                    let resp = resp.on_hover_text(&rb_name);
                                    crate::popup::window_sized_context_menu(&resp, ("remote-branch", &rb_name),|ui| {
                                        ui.set_min_width(220.0);
                                        if let Some(action) = state.picks.menu(ui, PickKind::Remote, &rb_name, None) {
                                            if action.is_some() {
                                                requested_action = action;
                                            }
                                            return;
                                        }
                                        let muted = state.muted_branches.contains(&rb_name);
                                        if let Some(action) = crate::branch_menu::remote_branch_menu(ui, repo, ancestry, &rb_name, &rb.hash, muted) {
                                            requested_action = Some(match action {
                                                // The sidebar keeps its own set of muted branches.
                                                BranchAction::ToggleMute(name) => SidebarAction::ToggleMuteBranch(name),
                                                action => SidebarAction::Branch(action),
                                            });
                                        }
                                        ui.separator();
                                        if ui.button(egui::RichText::new("\u{E4A6} Delete Remote Branch").color(danger())).clicked() {
                                            requested_action = Some(SidebarAction::DeleteRemoteBranch(rb_name.clone()));
                                            crate::popup::close(ui);
                                        }
                                    });
                                });
                                if let Some((folder, branches)) = folder_eye {
                                    requested_action = Some(SidebarAction::ToggleMuteBranchFolder { folder: format!("{r_name}/{folder}"), branches });
                                }
                            }
                        });
                        crate::disclosure::hand_over(&arrow);
                    }
                }
            });
            crate::disclosure::hand_over(&arrow);
            state.remotes_open = body_opt.is_some();
            if add_remote_clicked {
                requested_action = Some(SidebarAction::AddRemotePrompt);
            }
            ui.add_space(6.0);
        }

        // Pull Requests / Merge Requests (PULL REQUESTS / MERGE REQUESTS)
        if config.pull_requests_enabled
            && (state.forge_provider != ctrlgit_core::forge::ForgeProvider::None || !state.pull_requests.is_empty())
        {
            let active_state = state
                .pull_requests_filter_state
                .as_deref()
                .unwrap_or(config.integrations.pr_state_filter.as_str());
            let active_include_drafts = state
                .pull_requests_include_drafts
                .unwrap_or(config.integrations.pr_include_drafts);
            let base_limit = state
                .pull_requests_limit
                .unwrap_or(config.integrations.pr_sidebar_limit);
            let active_limit = if base_limit == 0 { usize::MAX } else { base_limit };

            let active_state_lower = active_state.to_lowercase();
            let total_loaded = state.pull_requests.len();

            let matching_prs: Vec<&ctrlgit_core::forge::PullRequestItem> = state.pull_requests.iter().filter(|pr| {
                let matches_state = match active_state_lower.as_str() {
                    "open" => matches!(pr.state, ctrlgit_core::forge::PullRequestState::Open),
                    "merged" => matches!(pr.state, ctrlgit_core::forge::PullRequestState::Merged),
                    "closed" => matches!(pr.state, ctrlgit_core::forge::PullRequestState::Closed),
                    _ => true,
                };
                if !matches_state {
                    return false;
                }
                if !active_include_drafts && pr.is_draft {
                    return false;
                }
                ctrlgit_core::forge::pull_request_matches(pr, filter_lower.trim())
            }).collect();

            let mut refresh_prs_clicked = false;
            let prs_id = ui.make_persistent_id("sidebar_pull_requests_section");
            let mut prs_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                prs_id,
                state.pull_requests_open,
            );
            if let Some(open) = toggle_all {
                prs_collapsing.set_open(open);
            }
            if std::mem::take(&mut state.sections_from_config[2]) {
                prs_collapsing.set_open(state.pull_requests_open);
            }
            let mut prs_title_clicked = false;
            let is_gitlab = state.forge_provider == ctrlgit_core::forge::ForgeProvider::GitLab;
            let section_title = if is_gitlab { "MERGE REQUESTS" } else { "PULL REQUESTS" };
            let item_label = if is_gitlab { "merge requests" } else { "pull requests" };
            // GitLab's words: merge requests; numbered `!12` there and on Azure DevOps.
            let request_term = state.forge_provider.item_name();
            let number_sign = state.forge_provider.number_sign();

            // Read on request only: nothing listed yet, which "(0)" would call an empty list.
            let not_loaded = !config.pull_requests_auto_load
                && !state.pull_requests_loaded
                && !state.pull_requests_loading
                && state.pull_requests_error.is_none()
                && state.pull_requests.is_empty();
            let create_label = format!("Create {request_term}");
            let create_tip = match repo.branch.as_deref().filter(|_| repo.head.is_some()) {
                Some(branch) => format!("Create a {} for '{branch}'…", request_term.to_lowercase()),
                None => String::new(),
            };
            // Said on the `+` before it is clicked: the window needs a branch to propose.
            let create_blocked = if repo.head.is_none() {
                Some(format!("{create_label}: the repository has no commit yet"))
            } else if repo.branch.is_none() {
                Some(format!("{create_label}: HEAD is not on a branch; check out a branch first"))
            } else {
                None
            };
            let refresh_tip = format!("Refresh {item_label}");
            let mut create_pr_clicked = false;
            let mut prs_header = prs_collapsing.show_header(ui, |ui| {
                let header = render_collapsing_section_header(
                    ui,
                    Codicon::GitFork,
                    section_title,
                    (!not_loaded).then(|| matching_prs.len().into()),
                    &[
                        HeaderButton {
                            icon: Codicon::Add,
                            tooltip: if create_tip.is_empty() { &create_label } else { &create_tip },
                            disabled: create_blocked.as_deref(),
                        },
                        HeaderButton {
                            icon: Codicon::Refresh,
                            tooltip: &refresh_tip,
                            disabled: None,
                        },
                    ],
                    None,
                );
                create_pr_clicked |= header.add_clicked;
                refresh_prs_clicked |= header.second_clicked;
                prs_title_clicked = header.title_clicked;
                // What acts on the whole list, on its header rather than on each row (interface
                // review 0.33, B6).
                if let Some(title) = header.title_response {
                    crate::popup::context_menu(&title, "pull-requests-header", |ui| {
                        if ui.button(format!("\u{E30C} Browse All {request_term}s…")).clicked() {
                            requested_action = Some(SidebarAction::OpenPullRequestsModal);
                            crate::popup::close(ui);
                        }
                        if ui.button(format!("\u{E094} Refresh {request_term}s")).clicked() {
                            requested_action = Some(SidebarAction::RefreshPullRequests);
                            crate::popup::close(ui);
                        }
                        ui.separator();
                        if ui.button(format!("\u{E272} {request_term} & Cloud Settings…")).clicked() {
                            requested_action = Some(SidebarAction::OpenIntegrationsSettings);
                            crate::popup::close(ui);
                        }
                    });
                }
            });
            if refresh_prs_clicked {
                requested_action = Some(SidebarAction::RefreshPullRequests);
            }
            if create_pr_clicked {
                requested_action = Some(SidebarAction::CreatePullRequestForCurrentBranch);
            }
            if prs_title_clicked {
                prs_header.toggle();
            }
            let (arrow, _, body_opt) = prs_header.body(|ui| {
                // A note, then on the line under it the button that fixes it: after a note of
                // several lines, egui put the button on the note's last line, over it where that
                // line was long, depending on the sidebar's width.
                if let Some(note) = &state.pull_requests_account_note {
                    // Said before the list fails, with the page that fixes it.
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(egui::RichText::new(note).font(font_small()).color(warning())).wrap());
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        if ui.small_button("Add Account…").on_hover_text("Settings → Cloud & Forge Integrations").clicked() {
                            requested_action = Some(SidebarAction::OpenIntegrationsSettings);
                        }
                    });
                }
                if let Some(problem) = &state.ci_problem {
                    // Said where the marks would be, with the page that fixes it.
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(egui::RichText::new(problem.message()).font(font_small()).color(warning())).wrap());
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        let fix = if matches!(problem, ctrlgit_core::ci_status::CiError::NeedsAccount(_)) { "Add Account…" } else { "Accounts…" };
                        if ui.small_button(fix).on_hover_text("Settings → Cloud & Forge Integrations").clicked() {
                            requested_action = Some(SidebarAction::OpenIntegrationsSettings);
                        }
                    });
                }
                if not_loaded {
                    // Settings → Load automatically is off: nothing was asked of the server.
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new("Not loaded yet").font(font_small()).color(text_dim()));
                        if ui
                            .small_button(format!("Load {}", title_case(item_label)))
                            .on_hover_text(format!("Read the {item_label} from the server now; Settings → Cloud & Forge Integrations loads them automatically"))
                            .clicked()
                        {
                            requested_action = Some(SidebarAction::RefreshPullRequests);
                        }
                    });
                } else if state.pull_requests_loading {
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        ui.spinner();
                        ui.label(egui::RichText::new("Loading...").font(font_small()).color(text_dim()));
                    });
                } else if let Some(err) = &state.pull_requests_error {
                    // Wrapped, not cut: the first line says what to do (sign in, install the CLI).
                    let clean_line = err.lines().find(|l| !l.trim().is_empty()).unwrap_or(err.as_str()).trim();
                    let err_short: String = if clean_line.chars().count() > 160 {
                        let mut s: String = clean_line.chars().take(160).collect();
                        s.push('…');
                        s
                    } else {
                        clean_line.to_string()
                    };
                    let lower = err.to_lowercase();
                    let hint = if lower.contains("gh auth") || lower.contains("github cli") {
                        Some("Run 'gh auth login' in a terminal, then Retry.")
                    } else if lower.contains("glab") {
                        Some("Run 'glab auth login' in a terminal, then Retry.")
                    } else {
                        None
                    };
                    // One piece a row, each wrapped in the sidebar's width: wrapped labels side
                    // by side in a wrapping row were drawn over each other (review 2026-11-18,
                    // M29).
                    let tip = hint.unwrap_or(
                        "Check the network and the account in Settings → Cloud & Forge Integrations, then Retry.",
                    );
                    egui::Frame::new()
                        .inner_margin(egui::Margin { left: 6, ..Default::default() })
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(egui::RichText::new(format!("\u{E4E0} {err_short}")).font(font_small()).color(danger())).wrap())
                                .on_hover_text(format!("Error loading {item_label}:\n{err}\n\n{tip}"));
                            if let Some(hint) = hint {
                                ui.add(egui::Label::new(egui::RichText::new(hint).font(font_small()).color(text_dim())).wrap());
                            }
                            if ui.small_button("\u{E094} Retry").clicked() {
                                requested_action = Some(SidebarAction::RefreshPullRequests);
                            }
                        });
                } else if state.pull_requests.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(format!("  (No {item_label})")).font(font_small()).color(text_dim()));
                        if ui.small_button("\u{E094}").on_hover_text("Refresh pull requests").clicked() {
                            requested_action = Some(SidebarAction::RefreshPullRequests);
                        }
                    });
                } else {
                    // Quick Filter Pills Toolbar
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(4.0);
                        for (st, label) in [("open", "Open"), ("all", "All"), ("merged", "Merged"), ("closed", "Closed")] {
                            let is_selected = active_state_lower == st;
                            let btn_resp = if is_selected {
                                ui.add(
                                    egui::Button::new(
                                        egui::RichText::new(label)
                                            .font(font_small())
                                            .strong()
                                            .color(accent()),
                                    )
                                    .small()
                                    .fill(accent().gamma_multiply(0.18)),
                                )
                            } else {
                                ui.add(
                                    egui::Button::new(
                                        egui::RichText::new(label)
                                            .font(font_small())
                                            .color(text_dim()),
                                    )
                                    .small()
                                    .fill(egui::Color32::TRANSPARENT),
                                )
                            };
                            if btn_resp.clicked() {
                                state.pull_requests_filter_state = Some(st.to_string());
                            }
                        }

                        let draft_selected = active_include_drafts;
                        let draft_label = if draft_selected { "Drafts \u{E182}" } else { "Drafts" };
                        let draft_color = if draft_selected { text_secondary() } else { text_dim() };
                        let draft_btn = ui.add(
                            egui::Button::new(egui::RichText::new(draft_label).font(font_small()).color(draft_color))
                                .small()
                                .fill(if draft_selected { bg_secondary() } else { egui::Color32::TRANSPARENT }),
                        ).on_hover_text("Toggle display of work-in-progress draft pull requests");
                        if draft_btn.clicked() {
                            state.pull_requests_include_drafts = Some(!active_include_drafts);
                        }
                    });
                    ui.add_space(2.0);

                    if matching_prs.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(format!("(No {} {item_label})", active_state_lower))
                                    .font(font_small())
                                    .color(text_dim()),
                            );
                            if active_state_lower != "all"
                                && ui.small_button(format!("Show all ({total_loaded})")).clicked() {
                                    state.pull_requests_filter_state = Some("all".to_string());
                                }
                            if ui.small_button("\u{E094}").on_hover_text("Refresh pull requests").clicked() {
                                requested_action = Some(SidebarAction::RefreshPullRequests);
                            }
                        });
                    } else {
                        let visible_count = matching_prs.len().min(active_limit);
                        for pr in matching_prs.iter().take(active_limit) {
                            let (row_rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), crate::theme::list_row_h()),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.painter().rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }

                            if crate::double_click::on(&resp, ("pull request", pr.number)) {
                                requested_action = Some(SidebarAction::CheckoutPullRequest(pr.number, pr.head_ref.clone(), pr.head_repo.clone()));
                            } else if resp.clicked() {
                                requested_action = Some(SidebarAction::ShowPullRequest(pr.number));
                            }

                            let tooltip = format!(
                                "{number_sign}{}: {}
Author: {}
Branch: {} → {}
State: {}{}
Updated: {}

Click for details, double-click to check out
Right-click for options",
                                pr.number,
                                pr.title,
                                pr.author,
                                pr.head_ref,
                                pr.base_ref,
                                pr.state.label(),
                                if pr.is_draft { " (draft)" } else { "" },
                                pr.updated_at
                            );
                            let resp = resp.on_hover_text(tooltip);

                            let icon_rect = Rect::from_min_size(
                                pos2(row_rect.left() + 6.0, row_rect.center().y - 6.0),
                                vec2(12.0, 12.0),
                            );
                            let icon_color = if pr.is_draft {
                                text_muted()
                            } else {
                                match pr.state {
                                    ctrlgit_core::forge::PullRequestState::Open => success(),
                                    ctrlgit_core::forge::PullRequestState::Merged => purple(),
                                    ctrlgit_core::forge::PullRequestState::Closed => danger(),
                                }
                            };
                            paint_codicon(ui.painter(), icon_rect, Codicon::GitFork, icon_color);

                            let ci = state.ci.status(&pr.head_sha).filter(|s| s.state.is_some());
                            let ci_w = if ci.is_some() { crate::theme::icon_px() + 6.0 } else { 0.0 };
                            let label_rect = Rect::from_min_max(
                                pos2(row_rect.left() + 22.0, row_rect.top()),
                                pos2(row_rect.right() - 4.0 - ci_w, row_rect.bottom()),
                            );
                            let pr_text = if pr.is_draft {
                                format!("{number_sign}{}: {} (draft)", pr.number, pr.title)
                            } else {
                                format!("{number_sign}{}: {}", pr.number, pr.title)
                            };
                            crate::fit::paint_elided(
                                &ui.painter().with_clip_rect(label_rect),
                                pos2(row_rect.left() + 22.0, row_rect.center().y),
                                egui::Align::Min,
                                &pr_text,
                                font_small(),
                                text_primary(),
                                label_rect.width(),
                            );
                            if let Some(ci) = &ci {
                                let m_rect = Rect::from_center_size(
                                    pos2(row_rect.right() - 4.0 - ci_w / 2.0, row_rect.center().y),
                                    vec2(ci_w - 2.0, row_rect.height() - 2.0),
                                );
                                crate::ci_marks::mark(
                                    ui,
                                    m_rect,
                                    egui::Id::unique(("sidebar-pr-ci", pr.number)),
                                    ci,
                                    &format!("{request_term} {number_sign}{}", pr.number),
                                );
                            }

                            let pr_num = pr.number;
                            let pr_url = pr.url.clone();
                            let pr_head = pr.head_ref.clone();
                            let pr_title = pr.title.clone();
                            crate::popup::context_menu(&resp, ("pull-request", pr_num), |ui| {
                                ui.set_min_width(220.0);
                                if crate::buttons::add_or_why(
                                    ui,
                                    crate::branch_menu::checkout_off(repo).as_deref(),
                                    egui::Button::new(format!("\u{E182} Check Out {request_term} {number_sign}{pr_num}")),
                                ).clicked() {
                                    requested_action = Some(SidebarAction::CheckoutPullRequest(pr_num, pr_head.clone(), pr.head_repo.clone()));
                                    crate::popup::close(ui);
                                }
                                if !pr_url.is_empty() {
                                    if ui.button("\u{E288} Open in Browser").clicked() {
                                        requested_action = Some(SidebarAction::ViewPullRequestWeb(pr_url.clone()));
                                        crate::popup::close(ui);
                                    }
                                    ui.separator();
                                    if ui.button(format!("\u{E1CA} Copy {request_term} URL")).clicked() {
                                        requested_action = Some(SidebarAction::CopyPullRequestUrl(pr_url.clone()));
                                        crate::popup::close(ui);
                                    }
                                }
                                if ui.button(format!("\u{E1CA} Copy Branch Name ({pr_head})")).clicked() {
                                    let said = format!("Copied the branch name: {pr_head}");
                                    crate::buttons::copy_with_status(ui.ctx(), pr_head, said);
                                    crate::popup::close(ui);
                                }
                                if ui.button("\u{E1CA} Copy Title").clicked() {
                                    let said = format!("Copied the title: {pr_title}");
                                    crate::buttons::copy_with_status(ui.ctx(), pr_title, said);
                                    crate::popup::close(ui);
                                }
                            });
                        }

                        if matching_prs.len() > active_limit {
                            ui.add_space(4.0);
                            // Wrapped and shortened when narrow: a row wider than the sidebar widens
                            // the scroll content and pushes every later row's badges past the edge.
                            ui.horizontal_wrapped(|ui| {
                                ui.add_space(8.0);
                                let remaining = matching_prs.len().saturating_sub(active_limit);
                                let next_chunk = remaining.min(25);
                                let more_text = if ui.available_width() < ui_px(200.0) {
                                    format!("\u{E3D4} {next_chunk} more")
                                } else {
                                    format!("\u{E3D4} Show {next_chunk} more ({visible_count} of {})", matching_prs.len())
                                };
                                let more_btn = ui.small_button(more_text)
                                    .on_hover_text(format!("Show next {next_chunk} pull requests ({visible_count} of {} shown)", matching_prs.len()));
                                if more_btn.clicked() {
                                    state.pull_requests_limit = Some(active_limit + 25);
                                }
                                let browse_btn = ui.small_button("\u{E30C} Browse All...").on_hover_text("Open full search & filter modal");
                                if browse_btn.clicked() {
                                    requested_action = Some(SidebarAction::OpenPullRequestsModal);
                                }
                            });
                        }
                    }
                }
            });
            crate::disclosure::hand_over(&arrow);
            state.pull_requests_open = body_opt.is_some();
            ui.add_space(6.0);
        }

        // Submodules with status badges (SUBMODULES)
        {
            let mut add_submodule_clicked = false;
            let submodules_id = ui.make_persistent_id("sidebar_submodules_section");
            let mut submodules_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), submodules_id, state.submodules_open);
            if let Some(open) = toggle_all {
                submodules_collapsing.set_open(open);
            }
            if std::mem::take(&mut state.sections_from_config[3]) {
                submodules_collapsing.set_open(state.submodules_open);
            }
            let mut submodules_title_clicked = false;
            let mut submodules_header = submodules_collapsing.show_header(ui, |ui| {
                let header = render_collapsing_section_header(ui, Codicon::Stack, "SUBMODULES", listed(repo, RepoPart::Submodules, count(repo.submodules.len(), |m| m.submodules)), &[HeaderButton::add("Add submodule...")], None);
                add_submodule_clicked |= header.add_clicked;
                submodules_title_clicked = header.title_clicked;
            });
            if add_submodule_clicked {
                requested_action = Some(SidebarAction::AddSubmodulePrompt);
            }
            if submodules_title_clicked {
                submodules_header.toggle();
            }
            let (arrow, _, body_opt) = submodules_header.body(|ui| {
                if !unread_row(ui, repo, RepoPart::Submodules) && repo.submodules.is_empty() {
                    ui.label(egui::RichText::new("  (No submodules)").font(font_small()).color(text_dim()));
                }
                for sub in &repo.submodules {
                    if !filter_lower.is_empty() && !sub.path.to_lowercase().contains(&filter_lower) {
                        continue;
                    }
                    let show_status = config.submodules_show_status_badges;
                    let sub_full_path = std::path::Path::new(&repo.root).join(&sub.path).to_string_lossy().to_string();
                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), crate::theme::list_row_h()), Sense::click());
                    let resp = crate::icons::accessible(
                        resp,
                        egui::accesskit::Role::Button,
                        None,
                        &format!("Submodule {}", sub.path),
                    )
                    // Built only while hovered: a few strings per submodule, not every frame.
                    .on_hover_ui(|ui| {
                        ui.label(submodule_tooltip(sub, show_status));
                    });

                    // The row's own menu button, as a right click: the same entries.
                    let size = crate::theme::icon_px() + 4.0;
                    let menu_btn_rect = Rect::from_min_size(
                        pos2(row_rect.right() - size - 2.0, row_rect.center().y - size / 2.0),
                        vec2(size, size),
                    );
                    let menu_btn = crate::icons::accessible(
                        ui.interact(menu_btn_rect, ui.scope_id().with(("submodule_row_menu", &sub.path)), Sense::click()),
                        egui::accesskit::Role::Button,
                        None,
                        &format!("Submodule actions: {}", sub.path),
                    )
                    .on_hover_text("Submodule actions");
                    let menu_id = menu_btn.id.with("submodule_menu");
                    let mut chosen = None;
                    egui::Popup::menu(&menu_btn).id(menu_id).show(|ui| {
                        chosen = crate::popup::within_window(ui, |ui| submodule_menu(ui, sub, &sub_full_path, config));
                    });
                    crate::popup::window_sized_context_menu(&resp, ("submodule", &sub.path), |ui| {
                        chosen = submodule_menu(ui, sub, &sub_full_path, config);
                    });
                    let menu_open = egui::Popup::is_id_open(ui.ctx(), menu_id)
                        || crate::popup::context_menu_open(ui.ctx(), ("submodule", &sub.path));

                    if resp.hovered() || menu_open {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                    }
                    if resp.clicked() || resp.double_clicked() {
                        requested_action = Some(SidebarAction::OpenSubmodule(sub_full_path.clone()));
                    }
                    if let Some(keys::RowAsk::Activate) = state.keys.row(ui, egui::Id::unique(("sidebar-submodule", sub.path.as_str())), &resp) {
                        requested_action = Some(SidebarAction::OpenSubmodule(sub_full_path.clone()));
                    }

                    let painter = ui.painter();
                    let icon_px = crate::theme::icon_px();
                    let icon_rect = |x: f32| Rect::from_min_size(
                        pos2(row_rect.left() + x, row_rect.center().y - icon_px / 2.0),
                        crate::theme::icon_size(),
                    );
                    let mut label_x = ROW_LABEL_X;
                    if show_status {
                        let (icon, color) = submodule_status_icon(sub);
                        paint_codicon(painter, icon_rect(4.0), icon, color);
                        paint_codicon(painter, icon_rect(4.0 + icon_px + 4.0), Codicon::Stack, text_secondary());
                        label_x += icon_px + 4.0;
                    } else {
                        paint_codicon(painter, icon_rect(4.0), Codicon::Stack, accent());
                    }
                    let show_button = menu_open || ui.rect_contains_pointer(row_rect);
                    if show_button {
                        if menu_btn.hovered() {
                            painter.rect_filled(menu_btn_rect, CornerRadius::same(crate::theme::RADIUS_SMALL), bg_active());
                        }
                        paint_codicon(
                            painter,
                            menu_btn_rect.shrink(2.0),
                            Codicon::DotsVertical,
                            if menu_btn.hovered() { text_bright() } else { text_muted() },
                        );
                    }
                    let badges = if show_status {
                        submodule_badges(sub)
                    } else {
                        submodule_url_badge(sub).into_iter().collect()
                    };
                    paint_row_label_and_badges_from(
                        painter,
                        row_rect,
                        label_x,
                        // The button's room, kept when it is hidden: the badges don't move.
                        size + 2.0,
                        (&sub.path, None),
                        font_body(),
                        if sub.initialized { text_primary() } else { text_muted() },
                        &badges,
                    );
                    if let Some(action) = chosen {
                        requested_action = Some(action);
                    }
                }
                if !repo.submodules.is_empty() {
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(8.0);
                        if ui.small_button("Sync all").on_hover_text("Synchronize submodule remote URLs (git submodule sync)").clicked() {
                            requested_action = Some(SidebarAction::SyncAllSubmodules);
                        }
                        if ui.small_button("Update all").on_hover_text("Update all submodules recursively (git submodule update --init --recursive)").clicked() {
                            requested_action = Some(SidebarAction::UpdateAllSubmodules);
                        }
                    });
                }
            });
            crate::disclosure::hand_over(&arrow);
            state.submodules_open = body_opt.is_some();
            ui.add_space(6.0);
        }

        // Tags (TAGS): local tags, then tags that exist only on a remote.
        if !repo.tags.is_empty() || !repo.remote_only_tags.is_empty() {
            let mut add_tag_clicked = false;
            let tags_id = ui.make_persistent_id("sidebar_tags_section");
            let mut tags_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), tags_id, state.tags_open);
            if let Some(open) = toggle_all {
                tags_collapsing.set_open(open);
            }
            if std::mem::take(&mut state.sections_from_config[4]) {
                tags_collapsing.set_open(state.tags_open);
            }
            let mut tags_title_clicked = false;
            let any_tag_muted = state.hide_tags || !state.muted_tags.is_empty();
            let eye_state = Some((
                any_tag_muted,
                "Hide all tags in graph",
                "Show all tags in graph",
            ));
            let mut tags_header = tags_collapsing.show_header(ui, |ui| {
                let header = render_collapsing_section_header(
                    ui,
                    Codicon::Tag,
                    "TAGS",
                    listed(repo, RepoPart::Branches, count(repo.tags.len() + repo.remote_only_tags.len(), |m| m.tags)),
                    &[HeaderButton::add("Create tag...")],
                    eye_state,
                );
                add_tag_clicked |= header.add_clicked;
                tags_title_clicked = header.title_clicked;
                if header.eye_clicked {
                    requested_action = Some(SidebarAction::ToggleHideTags);
                }
            });
            if tags_title_clicked {
                tags_header.toggle();
            }
            let (arrow, _, body_opt) = tags_header.body(|ui| {
                unread_row(ui, repo, RepoPart::Branches);
                let draw_all = state.keys.needs_every_row();
                for t in &repo.tags {
                    if !filter_lower.is_empty() && !t.name.to_lowercase().contains(&filter_lower) {
                        continue;
                    }

                    if !draw_all && crate::inspector::panel_kit::skip_offscreen_row(ui, crate::theme::list_row_h()) {
                        keys::note_skipped(ui);
                        continue;
                    }
                    let is_muted = state.hide_tags != state.muted_tags.contains(&t.name);

                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), crate::theme::list_row_h()), Sense::click());
                    let eye_rect = Rect::from_center_size(
                        pos2(row_rect.right() - 12.0, row_rect.center().y),
                        vec2(22.0, 22.0),
                    );
                    let eye_resp = ui.interact(
                        eye_rect,
                        ui.make_persistent_id((t.name.as_str(), "tag_mute_toggle")),
                        Sense::click(),
                    );
                    if eye_resp.clicked() {
                        requested_action = Some(SidebarAction::ToggleMuteTag(t.name.clone()));
                    }

                    if resp.hovered() {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    state.picks.drawn(PickKind::Tag, &t.name);
                    if state.picks.contains(PickKind::Tag, &t.name) {
                        paint_picked(ui, row_rect);
                    }
                    let select = || SidebarAction::SelectRef {
                        full: format!("refs/tags/{}", t.name),
                        hash: t.hash.clone(),
                    };
                    if resp.clicked()
                        && !eye_resp.clicked()
                        && !eye_resp.hovered()
                        && !state.picks.click(ui, PickKind::Tag, &t.name)
                    {
                        requested_action = Some(select());
                    }

                    if crate::double_click::on(&resp, ("tag", t.name.as_str())) && !eye_resp.hovered() {
                        requested_action = Some(SidebarAction::CheckoutTag(t.name.clone()));
                    }
                    match state.keys.row(ui, egui::Id::unique(("sidebar-tag", t.name.as_str())), &resp) {
                        Some(keys::RowAsk::Select) => {
                            requested_action = Some(select());
                        }
                        Some(keys::RowAsk::Activate) => {
                            requested_action = Some(SidebarAction::CheckoutTag(t.name.clone()));
                        }
                        None => {}
                    }

                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0, row_rect.center().y - crate::theme::icon_px() / 2.0),
                        crate::theme::icon_size(),
                    );
                    paint_codicon(painter, icon_rect, Codicon::Tag, if is_muted { text_muted() } else { warning() });

                    // A cloud when a remote has it on the same commit, a warning when one has
                    // it on another, as on its label in the graph: from the list read after the
                    // last fetch, pull or clone, never here.
                    let on_remotes = repo.tags_on_remotes.get(&t.name);
                    let mark = on_remotes.and_then(crate::graph::canvas::tag_mark);
                    let text_right = row_rect.right() - if mark.is_some() { 44.0 } else { 24.0 };
                    if let Some(mark) = mark {
                        let mark_rect = Rect::from_center_size(
                            pos2(row_rect.right() - 34.0, row_rect.center().y),
                            crate::theme::icon_size(),
                        );
                        paint_codicon(painter, mark_rect, mark, if is_muted { text_muted() } else { warning() });
                    }
                    let text_clip = painter.with_clip_rect(Rect::from_min_max(
                        pos2(row_rect.left() + 24.0, row_rect.top()),
                        pos2(text_right, row_rect.bottom()),
                    ));
                    crate::fit::paint_elided(
                        &text_clip,
                        pos2(row_rect.left() + 24.0, row_rect.center().y),
                        egui::Align::Min,
                        &t.name,
                        font_small(),
                        if is_muted { text_muted() } else { warning() },
                        text_right - (row_rect.left() + 24.0),
                    );
                    let resp = match on_remotes.and_then(|on| crate::graph::canvas::tag_on_remotes_said(&t.name, on)) {
                        Some(said) if !eye_resp.hovered() => resp.on_hover_text(said),
                        _ => resp,
                    };

                    let show_eye = is_muted || resp.hovered() || eye_resp.hovered();
                    if show_eye {
                        let (eye_icon, eye_color, eye_tooltip) = if is_muted {
                            (Codicon::EyeClosed, warning(), format!("Tag '{}' is hidden in graph. Click to unhide.", t.name))
                        } else {
                            (Codicon::Eye, text_muted(), format!("Click to hide tag '{}' from graph", t.name))
                        };
                        if eye_resp.hovered() {
                            painter.rect_filled(eye_rect.shrink(2.0), CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                        }
                        let icon_rect = Rect::from_center_size(eye_rect.center(), vec2(13.0, 13.0));
                        paint_codicon(painter, icon_rect, eye_icon, if eye_resp.hovered() { warning() } else { eye_color });
                        eye_resp.on_hover_text(eye_tooltip);
                    }

                    let tag_name = t.name.clone();
                    let tag_hash = t.hash.clone();
                    crate::popup::window_sized_context_menu(&resp, ("tag", &t.name), |ui| {
                        if let Some(action) = state.picks.menu(ui, PickKind::Tag, &tag_name, None) {
                            if action.is_some() {
                                requested_action = action;
                            }
                            return;
                        }
                        ui.set_min_width(200.0);
                        // What needs a commit is off on a tag of a folder; on one of a file, also
                        // what needs the files of one.
                        let on = repo.on_no_commit(&format!("refs/tags/{tag_name}"));
                        let no_commit = on.map(RefOnNoCommit::said);
                        let no_files = (no_commit.as_deref())
                            .filter(|_| on.is_some_and(|on| on.names != NoCommit::Folder));
                        if ui.button("ℹ View Tag Details…").clicked() {
                            requested_action = Some(SidebarAction::ViewTagDetails(tag_name.clone()));
                            crate::popup::close(ui);
                        }
                        ui.separator();
                        if crate::buttons::add_or_why(
                            ui,
                            no_commit.clone().or_else(|| crate::branch_menu::checkout_off(repo)).as_deref(),
                            egui::Button::new(format!("\u{E182} {}", crate::labels::CHECK_OUT_TAG)),
                        ).clicked() {
                            requested_action = Some(SidebarAction::CheckoutTag(tag_name.clone()));
                            crate::popup::close(ui);
                        }
                        let branch_here = egui::Button::new("\u{E3D4} Create Branch Here…");
                        if crate::buttons::add_or_why(ui, no_commit.as_deref(), branch_here).clicked() {
                            requested_action = Some(SidebarAction::CreateBranchPrompt(tag_hash.clone()));
                            crate::popup::close(ui);
                        }
                        ui.separator();
                        if ui.button("\u{E4C0} Push Tag to Remote").clicked() {
                            requested_action = Some(SidebarAction::PushTag(tag_name.clone()));
                            crate::popup::close(ui);
                        }
                        // What changed since the tag, on the branch checked out.
                        if let Some(current) = repo.branch.as_deref()
                            && crate::buttons::add_or_why(
                                ui,
                                no_files,
                                egui::Button::new(format!("\u{E0A0} Compare with '{current}'")),
                            )
                            .clicked()
                        {
                            requested_action = Some(SidebarAction::Branch(BranchAction::Compare {
                                base: crate::branch_menu::tag_revision(repo, &tag_name),
                                head: crate::branch_menu::branch_revision(repo, current, false),
                            }));
                            crate::popup::close(ui);
                        }
                        let export = egui::Button::new("\u{E00C} Export Tag as Archive…");
                        if crate::buttons::add_or_why(ui, no_files, export).clicked() {
                            requested_action = Some(SidebarAction::ExportArchive(crate::branch_menu::tag_revision(repo, &tag_name)));
                            crate::popup::close(ui);
                        }
                        if ui.button("\u{E1CA} Copy Tag Name").clicked() {
                            requested_action = Some(SidebarAction::CopyTagName(tag_name.clone()));
                            crate::popup::close(ui);
                        }
                        // The rarest last but for deleting (interface review 0.33, B6).
                        ui.separator();
                        if ui.button(crate::labels::hide_in_graph("Tag", &tag_name, is_muted)).clicked() {
                            requested_action = Some(SidebarAction::ToggleMuteTag(tag_name.clone()));
                            crate::popup::close(ui);
                        }
                        ui.separator();
                        if ui.button(crate::buttons::danger_item("\u{E4A6} Delete Tag…", true)).clicked() {
                            requested_action = Some(SidebarAction::DeleteTag(tag_name.clone()));
                            crate::popup::close(ui);
                        }
                        if ui.button(crate::buttons::danger_item("\u{E4A6} Delete Tag from Remote…", true)).clicked() {
                            requested_action = Some(SidebarAction::DeleteRemoteTagPrompt(tag_name.clone()));
                            crate::popup::close(ui);
                        }
                    });
                }

                let draw_all = state.keys.needs_every_row();
                for t in &repo.remote_only_tags {
                    if !filter_lower.is_empty() && !t.name.to_lowercase().contains(&filter_lower) {
                        continue;
                    }

                    if !draw_all && crate::inspector::panel_kit::skip_offscreen_row(ui, crate::theme::list_row_h()) {
                        keys::note_skipped(ui);
                        continue;
                    }
                    let is_muted = state.hide_tags != state.muted_tags.contains(&t.name);

                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), crate::theme::list_row_h()), Sense::click());
                    let remotes = t.remotes.join(", ");
                    let resp = resp.on_hover_text(format!(
                        "'{}' exists only on {} (deleted locally or never fetched).\nDouble-click to restore it, right-click for more",
                        t.name, remotes
                    ));
                    let resp = crate::icons::accessible(resp, egui::Role::Button, None, &format!("Remote tag {}", t.name));
                    let eye_rect = Rect::from_center_size(
                        pos2(row_rect.right() - 12.0, row_rect.center().y),
                        vec2(22.0, 22.0),
                    );
                    let eye_resp = ui.interact(
                        eye_rect,
                        ui.make_persistent_id((t.name.as_str(), "remote_tag_mute_toggle")),
                        Sense::click(),
                    );
                    if eye_resp.clicked() {
                        requested_action = Some(SidebarAction::ToggleMuteTag(t.name.clone()));
                    }

                    if resp.hovered() {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() && !eye_resp.clicked() && !eye_resp.hovered() {
                        requested_action = Some(SidebarAction::SelectCommit(t.hash.clone()));
                    }

                    let first_remote = t.remotes.first().cloned().unwrap_or_else(|| "origin".to_string());
                    if crate::double_click::on(&resp, ("remote tag", t.name.as_str())) && !eye_resp.hovered() {
                        requested_action = Some(SidebarAction::FetchRemoteTag {
                            remote: first_remote.clone(),
                            tag: t.name.clone(),
                        });
                    }

                    let dim = warning().linear_multiply(0.6);
                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0, row_rect.center().y - crate::theme::icon_px() / 2.0),
                        crate::theme::icon_size(),
                    );
                    paint_codicon(painter, icon_rect, Codicon::Cloud, if is_muted { text_muted() } else { dim });
                    paint_row_label_and_badges(
                        painter,
                        row_rect,
                        24.0,
                        &t.name,
                        font_small(),
                        if is_muted { text_muted() } else { dim },
                        &[RowBadge::new(remotes.clone(), "\u{E1AA}", text_dim()).fill(Color32::TRANSPARENT)],
                    );

                    let show_eye = is_muted || resp.hovered() || eye_resp.hovered();
                    if show_eye {
                        let (eye_icon, eye_color, eye_tooltip) = if is_muted {
                            (Codicon::EyeClosed, warning(), format!("Remote tag '{}' is hidden in graph. Click to unhide.", t.name))
                        } else {
                            (Codicon::Eye, text_muted(), format!("Click to hide remote tag '{}' from graph", t.name))
                        };
                        if eye_resp.hovered() {
                            painter.rect_filled(eye_rect.shrink(2.0), CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                        }
                        let icon_rect = Rect::from_center_size(eye_rect.center(), vec2(13.0, 13.0));
                        paint_codicon(painter, icon_rect, eye_icon, if eye_resp.hovered() { warning() } else { eye_color });
                        eye_resp.on_hover_text(eye_tooltip);
                    }

                    let tag_name = t.name.clone();
                    let tag_remotes = t.remotes.clone();
                    crate::popup::window_sized_context_menu(&resp, ("remote-only-tag", &t.name), |ui| {
                        ui.set_min_width(220.0);
                        if ui.button(format!("\u{E20C} Restore Tag from {}", first_remote)).clicked() {
                            requested_action = Some(SidebarAction::FetchRemoteTag {
                                remote: first_remote.clone(),
                                tag: tag_name.clone(),
                            });
                            crate::popup::close(ui);
                        }
                        if ui.button("\u{E1CA} Copy Tag Name").clicked() {
                            requested_action = Some(SidebarAction::CopyTagName(tag_name.clone()));
                            crate::popup::close(ui);
                        }
                        ui.separator();
                        if ui.button(crate::labels::hide_in_graph("Tag", &tag_name, is_muted)).clicked() {
                            requested_action = Some(SidebarAction::ToggleMuteTag(tag_name.clone()));
                            crate::popup::close(ui);
                        }
                        // From each remote that has it, whatever its name (interface review 0.33, B8).
                        if !tag_remotes.is_empty() {
                            ui.separator();
                        }
                        for remote in &tag_remotes {
                            if ui.button(crate::buttons::danger_item(format!("\u{E4A6} Delete Tag from '{remote}'…"), true)).clicked() {
                                requested_action = Some(SidebarAction::DeleteRemoteTagFrom {
                                    tag: tag_name.clone(),
                                    remote: remote.clone(),
                                });
                                crate::popup::close(ui);
                            }
                        }
                    });
                }
            });
            crate::disclosure::hand_over(&arrow);
            state.tags_open = body_opt.is_some();
            if add_tag_clicked {
                requested_action = Some(SidebarAction::CreateTagPrompt(repo.branch.clone().unwrap_or_else(|| "HEAD".to_string())));
            }
            ui.add_space(6.0);
        }

        // Worktrees (WORKTREES)
        {
            let mut add_wt_clicked = false;
            let worktrees_id = ui.make_persistent_id("sidebar_worktrees_section");
            let mut worktrees_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), worktrees_id, state.worktrees_open);
            if let Some(open) = toggle_all {
                worktrees_collapsing.set_open(open);
            }
            if std::mem::take(&mut state.sections_from_config[5]) {
                worktrees_collapsing.set_open(state.worktrees_open);
            }
            let mut worktrees_title_clicked = false;
            let mut worktrees_header = worktrees_collapsing.show_header(ui, |ui| {
                let count = listed(repo, RepoPart::Worktrees, count(repo.worktrees.len(), |m| m.worktrees));
                let header = render_collapsing_section_header(ui, Codicon::Tree, "WORKTREES", count, &[HeaderButton::add("Add worktree...")], None);
                add_wt_clicked |= header.add_clicked;
                worktrees_title_clicked = header.title_clicked;
                // Prune acts on every worktree whose folder is gone: on the section's header
                // (interface review 0.33, B6), and still on the row of such a worktree.
                if let Some(title) = header.title_response {
                    crate::popup::context_menu(&title, "worktrees-header", |ui| {
                        let why = (!repo.worktrees.iter().any(|wt| wt.prunable))
                            .then_some("No worktree has lost its folder: there is nothing to prune");
                        if crate::buttons::add_or_why(ui, why, egui::Button::new("\u{E4A6} Prune Worktrees\u{2026}"))
                            .on_hover_text("Forget the worktrees whose folder is gone (git worktree prune)")
                            .clicked()
                        {
                            requested_action = Some(SidebarAction::PruneWorktrees);
                            crate::popup::close(ui);
                        }
                    });
                }
            });
            if worktrees_title_clicked {
                worktrees_header.toggle();
            }
            let (arrow, _, body_opt) = worktrees_header.body(|ui| {
                if !unread_row(ui, repo, RepoPart::Worktrees) && repo.worktrees.is_empty() {
                    ui.label(egui::RichText::new("  (No worktrees)").font(font_small()).color(text_dim()));
                }
                for wt in &repo.worktrees {
                    let folder = worktree_folder(wt);
                    let display_name = worktree_row_name(wt, &folder);

                    if !filter_lower.is_empty()
                        && !display_name.to_lowercase().contains(&filter_lower)
                        && !wt.path.to_lowercase().contains(&filter_lower)
                    {
                        continue;
                    }

                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), crate::theme::list_row_h()), Sense::click());
                    let resp = crate::icons::accessible(
                        resp,
                        egui::accesskit::Role::Button,
                        None,
                        &format!("Worktree {display_name}"),
                    );
                    let resp = resp.on_hover_ui(|ui| {
                        ui.label(worktree_tooltip(wt));
                    });

                    let size = crate::theme::icon_px() + 4.0;
                    let menu_btn_rect = Rect::from_min_size(
                        pos2(row_rect.right() - size - 2.0, row_rect.center().y - size / 2.0),
                        vec2(size, size),
                    );
                    let menu_btn = crate::icons::accessible(
                        ui.interact(menu_btn_rect, ui.scope_id().with(("worktree_row_menu", &wt.path)), Sense::click()),
                        egui::accesskit::Role::Button,
                        None,
                        &format!("Worktree actions: {display_name}"),
                    )
                    .on_hover_text("Worktree actions");
                    // Looked up only while a menu is open: a pass over the branches.
                    let has_upstream = || {
                        wt.branch.as_ref().is_some_and(|name| {
                            repo.branches
                                .iter()
                                .find(|b| &b.name == name)
                                .and_then(|b| b.upstream.as_ref())
                                // One of another name is everyone's (`origin/develop`): the dialog
                                // offers it, not ticked.
                                .is_some_and(|u| !u.gone && !u.remote.is_empty() && &u.branch == name)
                        })
                    };
                    let menu_id = menu_btn.id.with("worktree_menu");
                    let mut chosen = None;
                    egui::Popup::menu(&menu_btn).id(menu_id).show(|ui| {
                        chosen = crate::popup::within_window(ui, |ui| worktree_menu(ui, wt, has_upstream(), config));
                    });
                    crate::popup::window_sized_context_menu(&resp, ("worktree", &wt.path), |ui| {
                        chosen = worktree_menu(ui, wt, has_upstream(), config);
                    });
                    let menu_open = egui::Popup::is_id_open(ui.ctx(), menu_id)
                        || crate::popup::context_menu_open(ui.ctx(), ("worktree", &wt.path));

                    if wt.current {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_ROW), success().linear_multiply(0.18));
                    }
                    if resp.hovered() || menu_open {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                    }

                    if resp.clicked()
                        && !wt.hash.is_empty() {
                            requested_action = Some(SidebarAction::SelectCommit(wt.hash.clone()));
                        }

                    if crate::double_click::on(&resp, ("worktree", wt.path.as_str())) && !wt.current {
                        requested_action = Some(SidebarAction::OpenWorktree(wt.path.clone()));
                    }
                    match state.keys.row(ui, egui::Id::unique(("sidebar-worktree", wt.path.as_str())), &resp) {
                        Some(keys::RowAsk::Select) if !wt.hash.is_empty() => {
                            requested_action = Some(SidebarAction::SelectCommit(wt.hash.clone()));
                        }
                        Some(keys::RowAsk::Activate) if !wt.current => {
                            requested_action = Some(SidebarAction::OpenWorktree(wt.path.clone()));
                        }
                        _ => {}
                    }

                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0, row_rect.center().y - crate::theme::icon_px() / 2.0),
                        crate::theme::icon_size(),
                    );
                    let icon_color = if wt.current {
                        success()
                    } else if wt.prunable {
                        text_muted()
                    } else {
                        info()
                    };
                    paint_codicon(painter, icon_rect, if wt.main { Codicon::House } else { Codicon::Tree }, icon_color);
                    if menu_open || ui.rect_contains_pointer(row_rect) {
                        if menu_btn.hovered() {
                            painter.rect_filled(menu_btn_rect, CornerRadius::same(crate::theme::RADIUS_SMALL), bg_active());
                        }
                        paint_codicon(
                            painter,
                            menu_btn_rect.shrink(2.0),
                            Codicon::DotsVertical,
                            if menu_btn.hovered() { text_bright() } else { text_muted() },
                        );
                    }

                    let mut badges = Vec::new();
                    if let Some(operation) = &wt.operation {
                        badges.push(RowBadge::new(format!("\u{E4E0} {operation}"), "\u{E4E0}", warning()).outlined());
                    }
                    if wt.prunable {
                        badges.push(RowBadge::new("missing", "?", warning()));
                    }
                    if wt.locked.is_some() {
                        badges.push(RowBadge::new("locked", "\u{E308}", warning()));
                    }
                    if wt.current {
                        badges.push(RowBadge::new("current", "\u{25CF}", success()));
                    }
                    paint_row_label_and_badges_from(
                        painter,
                        row_rect,
                        ROW_LABEL_X,
                        size + 2.0,
                        (&display_name, (folder != display_name).then_some(folder.as_str())),
                        font_small(),
                        if wt.current { success() } else { text_primary() },
                        &badges,
                    );
                    if let Some(action) = chosen {
                        requested_action = Some(action);
                    }
                }
            });
            crate::disclosure::hand_over(&arrow);
            state.worktrees_open = body_opt.is_some();
            if add_wt_clicked {
                requested_action = Some(SidebarAction::AddWorktreePrompt(None));
            }
            ui.add_space(6.0);
        }

        // Keep the section visible even when empty so users can discover stash actions.
        let stashes_id = ui.make_persistent_id("sidebar_stashes_section");
        let mut stashes_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), stashes_id, state.stashes_open);
        if let Some(open) = toggle_all {
            stashes_collapsing.set_open(open);
        }
        if std::mem::take(&mut state.sections_from_config[6]) {
            stashes_collapsing.set_open(state.stashes_open);
        }
        let mut add_stash_clicked = false;
        let no_stash = crate::branch_menu::stash_off(repo);
        let mut stashes_title_clicked = false;
        let any_stash_muted = state.hide_stashes || !state.muted_stashes.is_empty();
        let eye_state = Some((
            any_stash_muted,
            "Hide all stashes in graph",
            "Show all stashes in graph",
        ));
        let mut stashes_header = stashes_collapsing.show_header(ui, |ui| {
            let header = render_collapsing_section_header(
                ui,
                Codicon::Stash,
                "STASHES",
                listed(repo, RepoPart::Stashes, repo.stashes.len()),
                &[HeaderButton {
                    disabled: no_stash.as_deref(),
                    ..HeaderButton::add("Stash changes...")
                }],
                eye_state,
            );
            add_stash_clicked |= header.add_clicked;
            stashes_title_clicked = header.title_clicked;
            if header.eye_clicked {
                requested_action = Some(SidebarAction::ToggleHideStashes);
            }
        });
        if stashes_title_clicked {
            stashes_header.toggle();
        }
        let (arrow, _, body_opt) = stashes_header.body(|ui| {
            let unread = unread_row(ui, repo, RepoPart::Stashes);
            if repo.stashes.is_empty() {
                if !unread {
                    ui.label(egui::RichText::new("No stashes").font(font_small()).color(text_muted()));
                }
            } else {
                // Two stashes with the same title (an autostash left in the list and a new one)
                // show the short id of their commit, which the status names them by (code review
                // 2026-11-26, B17).
                let mut titles: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
                for s in &repo.stashes {
                    *titles.entry(ctrlgit_core::types::split_stash_message(&s.message).0).or_default() += 1;
                }
                for s in &repo.stashes {
                    let is_muted = state.hide_stashes != (state.muted_stashes.contains(&s.r#ref) || state.muted_stashes.contains(&s.hash));
                    let short_id = &s.hash[..s.hash.len().min(7)];

                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), crate::theme::list_row_h()), Sense::click());
                    let resp = crate::icons::accessible(resp, egui::Role::Button, None, &format!("Stash {}", s.r#ref));

                    let eye_rect = Rect::from_center_size(
                        pos2(row_rect.right() - 12.0, row_rect.center().y),
                        vec2(22.0, 22.0),
                    );
                    let eye_resp = ui.interact(
                        eye_rect,
                        ui.make_persistent_id((s.r#ref.as_str(), "stash_mute_toggle")),
                        Sense::click(),
                    );
                    if eye_resp.clicked() {
                        requested_action = Some(SidebarAction::ToggleMuteStash(s.hash.clone()));
                    }

                    state.picks.drawn(PickKind::Stash, &s.hash);
                    if state.picks.contains(PickKind::Stash, &s.hash) {
                        paint_picked(ui, row_rect);
                    } else {
                        // The stash open in the inspector stays marked under the pointer.
                        paint_row_bg(
                            ui.painter(),
                            row_rect,
                            state.selected_hashes.contains(&s.hash),
                            resp.hovered(),
                        );
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if resp.clicked()
                        && !eye_resp.clicked()
                        && !eye_resp.hovered()
                        && !state.picks.click(ui, PickKind::Stash, &s.hash)
                    {
                        requested_action = Some(SidebarAction::SelectCommit(s.hash.clone()));
                    }
                    if let Some(keys::RowAsk::Select | keys::RowAsk::Activate) =
                        state.keys.row(ui, egui::Id::unique(("sidebar-stash", s.r#ref.as_str())), &resp)
                    {
                        requested_action = Some(SidebarAction::SelectCommit(s.hash.clone()));
                    }

                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0, row_rect.center().y - crate::theme::icon_px() / 2.0),
                        crate::theme::icon_size(),
                    );
                    paint_codicon(painter, icon_rect, Codicon::Stash, if is_muted { text_muted() } else { purple() });

                    let text_clip = painter.with_clip_rect(Rect::from_min_max(
                        pos2(row_rect.left() + 24.0, row_rect.top()),
                        pos2(row_rect.right() - 24.0, row_rect.bottom()),
                    ));
                    let (title, tail) = ctrlgit_core::types::split_stash_message(&s.message);
                    let mut text_right = row_rect.right() - 24.0;
                    if titles.get(title).is_some_and(|count| *count > 1) {
                        // At the right end, before the title is shortened: always seen.
                        let id = painter.layout_no_wrap(short_id.to_string(), font_small(), text_dim());
                        let left = text_right - id.size().x;
                        text_clip.galley(pos2(left, row_rect.center().y - id.size().y / 2.0), id, text_dim());
                        text_right = left - 6.0;
                    }
                    crate::fit::paint_title_and_tail(
                        &text_clip,
                        row_rect.left() + 24.0,
                        row_rect.center().y,
                        text_right,
                        title,
                        tail,
                        font_small(),
                        if is_muted { text_muted() } else { text_primary() },
                        text_dim(),
                    );

                    let show_eye = is_muted || resp.hovered() || eye_resp.hovered();
                    if show_eye {
                        let (eye_icon, eye_color, eye_tooltip) = if is_muted {
                            (Codicon::EyeClosed, warning(), format!("Stash '{}' is hidden in graph. Click to unhide.", s.r#ref))
                        } else {
                            (Codicon::Eye, text_muted(), format!("Click to hide stash '{}' from graph", s.r#ref))
                        };
                        if eye_resp.hovered() {
                            painter.rect_filled(eye_rect.shrink(2.0), CornerRadius::same(crate::theme::RADIUS_ROW), bg_hover());
                        }
                        let icon_rect = Rect::from_center_size(eye_rect.center(), vec2(13.0, 13.0));
                        paint_codicon(painter, icon_rect, eye_icon, if eye_resp.hovered() { warning() } else { eye_color });
                        eye_resp.on_hover_text(eye_tooltip);
                    }

                    let stash_ref = s.r#ref.clone();
                    let stash_hash = s.hash.clone();
                    let resp = resp.on_hover_text(format!(
                        "{} ({short_id}): {}\n{} to pick several, then {} to drop them",
                        s.r#ref,
                        s.message,
                        crate::keys::platform_text("Ctrl + Click or Shift + Click"),
                        crate::keys::Shortcut::Delete.label()
                    ));
                    crate::popup::window_sized_context_menu(&resp, ("stash", &s.hash), |ui| {
                        if let Some(action) = state.picks.menu(ui, PickKind::Stash, &s.hash, None) {
                            if action.is_some() {
                                requested_action = action;
                            }
                            return;
                        }
                        ui.label(egui::RichText::new(format!("Stash: {}", s.r#ref)).font(font_heading()).color(purple()));
                        ui.label(egui::RichText::new(&s.message).font(font_small()).color(text_dim()));
                        ui.separator();
                        if ui.button(format!("\u{E010} {}", crate::labels::APPLY_STASH)).on_hover_text(crate::labels::APPLY_STASH_DOES).clicked() {
                            requested_action = Some(SidebarAction::ApplyStash(s.r#ref.clone()));
                            crate::popup::close(ui);
                        }
                        if ui.button(format!("\u{EE54} {}", crate::labels::POP_STASH)).on_hover_text(crate::labels::POP_STASH_DOES).clicked() {
                            requested_action = Some(SidebarAction::PopStash(s.r#ref.clone()));
                            crate::popup::close(ui);
                        }
                        // Applied here and left in conflict: its apply can be taken back.
                        if repo.stash_applied.as_ref().is_some_and(|applied| {
                            applied.stash == s.hash && repo.head.as_deref() == Some(applied.head.as_str())
                        }) && ui
                            .button(egui::RichText::new("\u{E4A6} Undo Stash Apply…").color(danger()))
                            .on_hover_text("Put its files back as in HEAD, dropping what you resolved of its conflicts; the stash stays in the list")
                            .clicked()
                        {
                            requested_action = Some(SidebarAction::UndoStashApply);
                            crate::popup::close(ui);
                        }
                        if ui.button(format!("\u{E278} {}", crate::labels::BRANCH_FROM_STASH)).clicked() {
                            requested_action = Some(SidebarAction::BranchFromStashPrompt(s.r#ref.clone()));
                            crate::popup::close(ui);
                        }
                        if ui
                            .button(format!("\u{EE52} {}", crate::labels::EXPORT_STASH_AS_PATCH))
                            .on_hover_text("Save its changes, untracked files included, as a patch file to apply to a working tree")
                            .clicked()
                        {
                            requested_action = Some(SidebarAction::ExportStashPatch(s.hash.clone()));
                            crate::popup::close(ui);
                        }
                        // The rarest last but for dropping (interface review 0.33, B6).
                        ui.separator();
                        if ui.button(crate::labels::hide_in_graph("Stash", &stash_ref, is_muted)).clicked() {
                            requested_action = Some(SidebarAction::ToggleMuteStash(stash_hash.clone()));
                            crate::popup::close(ui);
                        }
                        ui.separator();
                        if ui.button(crate::buttons::danger_item(format!("\u{E4A6} {}", crate::labels::DROP_STASH), true)).on_hover_text(crate::labels::DROP_STASH_DOES).clicked() {
                            requested_action = Some(SidebarAction::DropStash(s.r#ref.clone()));
                            crate::popup::close(ui);
                        }
                    });
                }
            }
            ui.separator();
            let clear_enabled = !repo.stashes.is_empty();
            if crate::buttons::add_or_why(
                ui,
                (!clear_enabled).then_some("No stashes"),
                egui::Button::new(crate::buttons::danger_item(
                    crate::labels::CLEAR_ALL_STASHES,
                    clear_enabled,
                ))
                    .small(),
            )
            .clicked()
            {
                requested_action = Some(SidebarAction::ClearStashes);
            }
            // On a line of its own: beside Clear, a narrow sidebar cut it off.
            if ui
                .add(egui::Button::new(FIND_DROPPED_STASHES).small())
                .on_hover_text("Look for stashes dropped or cleared, and commits nothing reaches any more, to bring them back")
                .clicked()
            {
                requested_action = Some(SidebarAction::FindLostCommits);
            }
        });
        if add_stash_clicked {
            requested_action = Some(SidebarAction::StashPrompt);
        }
        crate::disclosure::hand_over(&arrow);
        state.stashes_open = body_opt.is_some();
    });

    if state.sections() != sections_before && remember_sections(state, config) {
        crate::settings::save_settings(config);
    }

    state.keys.end();
    requested_action
}

// ---------------------------------------------------------------------------
// Submodule rows: status, badges, tooltip and menu.
// ---------------------------------------------------------------------------

/// The icon before a submodule's own: what needs attention first. Not checked out, its
/// recorded commit not fetched, or an operation or conflict: a warning; uncommitted work
/// inside: the orange arrows; git using another URL than `.gitmodules` gives: a warning; else a
/// green check.
pub(crate) fn submodule_status_icon(sub: &ctrlgit_core::types::Submodule) -> (Codicon, Color32) {
    if sub.conflicted || sub.operation.is_some() {
        (Codicon::Warning, danger())
    } else if !sub.initialized || sub.recorded_missing {
        (Codicon::Warning, warning())
    } else if sub.is_dirty() {
        (Codicon::Refresh, warning())
    } else if sub.url_drift.as_ref().is_some_and(|d| d.needs_sync()) {
        (Codicon::Warning, warning())
    } else {
        (Codicon::Check, success())
    }
}

/// The badges at the right of a submodule's row: an operation or conflict in progress, then
/// how far its HEAD is from the recorded commit (`1↑`, `2↓`, `1↑ 2↓`, `?` when that commit is
/// not fetched).
pub(crate) fn submodule_badges(sub: &ctrlgit_core::types::Submodule) -> Vec<RowBadge> {
    let mut badges = Vec::new();
    if let Some(operation) = &sub.operation {
        badges
            .push(RowBadge::new(format!("\u{E4E0} {operation}"), "\u{E4E0}", warning()).outlined());
    } else if sub.conflicted {
        badges.push(RowBadge::new("\u{E4E0} conflict", "\u{E4E0}", danger()).outlined());
    }
    if sub.recorded_missing {
        badges.push(RowBadge::new("? not fetched", "?", warning()));
    } else if let Some(text) = ahead_behind_text(sub.ahead.unwrap_or(0), sub.behind.unwrap_or(0)) {
        badges.push(RowBadge::new(text.clone(), text, warning()));
    }
    badges.extend(submodule_url_badge(sub));
    badges
}

/// `URL ≠` when this repository uses another URL than `.gitmodules` gives for it: shown with
/// *Show submodule status* off too (read with the submodules anyway, and it decides where
/// updates clone from). The submodule's remote alone set elsewhere (a fork) is only said.
pub(crate) fn submodule_url_badge(sub: &ctrlgit_core::types::Submodule) -> Option<RowBadge> {
    sub.url_drift
        .as_ref()
        .is_some_and(|d| d.needs_sync())
        .then(|| RowBadge::new("URL \u{2260}", "\u{2260}", warning()).outlined())
}

/// What differs between the URL `.gitmodules` gives and the ones git uses, and what *Sync URL*
/// does about it: a sentence per line, empty when nothing differs.
pub(crate) fn submodule_url_drift_lines(sub: &ctrlgit_core::types::Submodule) -> Vec<String> {
    let Some(drift) = &sub.url_drift else {
        return Vec::new();
    };
    let mut lines = vec![if drift.needs_sync() {
        format!(
            "Git uses another URL than .gitmodules gives ({})",
            drift.declared
        )
    } else {
        format!(
            "Its remote fetches from another URL than .gitmodules gives ({}): fine if on purpose, as a fork to push to",
            drift.declared
        )
    }];
    if let Some(configured) = &drift.configured {
        lines.push(format!(
            "This repository's submodule.{}.url (what an update clones from): {configured}",
            sub.name
        ));
    }
    if let Some((remote, url)) = &drift.remote {
        lines.push(format!(
            "The submodule's remote '{remote}' (what a fetch in it uses): {url}"
        ));
    }
    lines.push(format!(
        "Sync URL (git submodule sync) sets {} to the .gitmodules URL",
        if drift.configured.is_some() && drift.remote.is_some() {
            "both"
        } else {
            "it"
        }
    ));
    lines
}

/// `1↑`, `2↓` or `1↑ 2↓`; nothing at 0 and 0.
pub(crate) fn ahead_behind_text(ahead: i32, behind: i32) -> Option<String> {
    match (ahead, behind) {
        (0, 0) => None,
        (ahead, 0) => Some(format!("{ahead}\u{2191}")),
        (0, behind) => Some(format!("{behind}\u{2193}")),
        (ahead, behind) => Some(format!("{ahead}\u{2191} {behind}\u{2193}")),
    }
}

/// A commit's short form.
fn short(hash: &str) -> &str {
    &hash[..7.min(hash.len())]
}

/// What a submodule's row tells on hover: where it is, against what, and what to do.
pub(crate) fn submodule_tooltip(sub: &ctrlgit_core::types::Submodule, show_status: bool) -> String {
    let mut lines = vec![format!("Submodule {}", sub.path)];
    if sub.name != sub.path {
        lines.push(format!("Name: {}", sub.name));
    }
    if !sub.url.is_empty() {
        lines.push(format!("URL: {}", sub.url));
    }
    lines.extend(submodule_url_drift_lines(sub));
    if let Some(operation) = &sub.operation {
        lines.push(format!(
            "A {operation} is in progress in it: open it to continue or abort it. Until then its HEAD is an unfinished commit; don't commit it in the parent."
        ));
    } else if sub.conflicted {
        lines.push("Its commit is in conflict in this repository: pick one and stage it.".into());
    }
    if !sub.initialized {
        lines.push("Not checked out yet: Initialize clones it at the recorded commit.".into());
        return lines.join("\n");
    }
    match (sub.recorded.as_deref(), sub.head.as_deref()) {
        (Some(recorded), Some(head)) if recorded == head => {
            lines.push(format!("At the recorded commit {}", short(recorded)));
        }
        (recorded, head) => {
            if let Some(recorded) = recorded {
                lines.push(format!("Recorded: {}", short(recorded)));
            }
            if let Some(staged) = sub.staged.as_deref() {
                lines.push(format!("Staged: {}", short(staged)));
            }
            if let Some(head) = head {
                lines.push(format!(
                    "Checked out: {}{}",
                    short(head),
                    sub.head_branch
                        .as_deref()
                        .map(|b| format!(" ({b})"))
                        .unwrap_or_default()
                ));
            }
        }
    }
    if sub.recorded_missing {
        lines.push("The recorded commit is not in the submodule: fetch in it, then update.".into());
    } else {
        match (sub.ahead.unwrap_or(0), sub.behind.unwrap_or(0)) {
            (0, 0) => {}
            (ahead, behind) => lines.push(format!(
                "{ahead} commit(s) ahead and {behind} behind the recorded commit"
            )),
        }
    }
    if show_status {
        match (sub.changes, sub.untracked) {
            (None, _) => lines.push(match sub.ignore.as_deref() {
                // A default of `none` or `untracked` looks inside: then it could not be read.
                Some(ignore) if sub.ignore_is_default && matches!(ignore, "dirty" | "all") => {
                    format!("Uncommitted changes not checked (diff.ignoreSubmodules = {ignore})")
                }
                Some(ignore) if !sub.ignore_is_default && matches!(ignore, "dirty" | "all") => {
                    format!(
                        "Uncommitted changes not checked (submodule.{}.ignore = {ignore})",
                        sub.name
                    )
                }
                _ => "Uncommitted changes could not be read".into(),
            }),
            (Some(0), None | Some(0)) => lines.push("No uncommitted changes".into()),
            (Some(changes), untracked) => {
                let mut text = format!("{changes} changed file(s)");
                if let Some(untracked) = untracked.filter(|u| *u > 0) {
                    text.push_str(&format!(", {untracked} untracked"));
                }
                lines.push(format!("Uncommitted: {text}"));
            }
        }
    }
    lines.join("\n")
}

/// The entries of a submodule's menu (its right click and its `⋮` button): open, update,
/// edit, the paths, then what discards or deletes, in red.
fn submodule_menu(
    ui: &mut egui::Ui,
    sub: &ctrlgit_core::types::Submodule,
    full_path: &str,
    config: &ctrlgit_core::config::CtrlGitConfig,
) -> Option<SidebarAction> {
    ui.set_min_width(240.0);
    // Shared with the entries built by hand (Sync URL), which a `&mut` would keep out.
    let chosen = std::cell::Cell::new(None);
    let entry = |ui: &mut egui::Ui,
                 enabled: bool,
                 label: &str,
                 why: Option<&str>,
                 action: SidebarAction| {
        let button = ui.add_enabled(enabled, egui::Button::new(label));
        let button = match why {
            Some(why) => button.on_disabled_hover_text(why),
            None => button,
        };
        if button.clicked() {
            chosen.set(Some(action));
            crate::popup::close(ui);
        }
    };
    // A red entry, which deletes or discards: last, after a separator.
    let danger_entry = |ui: &mut egui::Ui,
                        enabled: bool,
                        label: &str,
                        why: Option<&str>,
                        action: SidebarAction| {
        let button = ui.add_enabled(
            enabled,
            egui::Button::new(crate::buttons::danger_item(label, enabled)),
        );
        let button = match why {
            Some(why) => button.on_disabled_hover_text(why),
            None => button,
        };
        if button.clicked() {
            chosen.set(Some(action));
            crate::popup::close(ui);
        }
    };
    let name = &sub.path;
    let has_changes = sub.initialized && (sub.is_dirty() || sub.is_moved());
    // Not checked out, opening it clones it first (`git submodule update --init`): said.
    entry(
        ui,
        true,
        if sub.initialized {
            "\u{E256} Open This Submodule"
        } else {
            "\u{E256} Initialize and Open This Submodule"
        },
        None,
        SidebarAction::OpenSubmodule(full_path.to_string()),
    );
    let update_label = if sub.initialized {
        format!("\u{E094} Update {name}")
    } else {
        format!("\u{E20C} Initialize {name}")
    };
    // Moved to another commit, a merge in it is forgotten and a rebase loses commits.
    let no_update = sub.operation.as_deref().map(|kind| {
        format!(
            "{} is in progress in it: open it and Continue or Abort it first",
            ctrlgit_core::ops::an_operation(kind)
        )
    });
    entry(
        ui,
        no_update.is_none(),
        &update_label,
        no_update.as_deref(),
        SidebarAction::UpdateSubmodule {
            path: sub.path.clone(),
            recursive: config.submodules_recurse,
        },
    );
    entry(
        ui,
        no_update.is_none(),
        &format!("\u{E1AC} Update {name} from Its Remote Branch"),
        no_update.as_deref(),
        SidebarAction::UpdateSubmoduleFromRemote(sub.path.clone()),
    );
    entry(
        ui,
        true,
        &format!("\u{E3B4} Edit {name}\u{2026}"),
        None,
        SidebarAction::EditSubmodule(sub.path.clone()),
    );
    let sync = ui
        .add(egui::Button::new(if sub.url_drift.as_ref().is_some_and(|d| d.needs_sync()) {
            egui::RichText::new("\u{E094} Sync URL (git submodule sync)").color(warning())
        } else {
            egui::RichText::new("\u{E094} Sync URL (git submodule sync)")
        }))
        .on_hover_text(if sub.url_drift.is_some() {
            submodule_url_drift_lines(sub).join("\n")
        } else {
            "Copy the URL of .gitmodules into this repository's configuration and the submodule's remote".to_string()
        });
    if sync.clicked() {
        chosen.set(Some(SidebarAction::SyncSubmodule(sub.path.clone())));
        crate::popup::close(ui);
    }
    ui.separator();
    entry(
        ui,
        sub.initialized,
        crate::labels::REVEAL_IN_FILE_MANAGER,
        Some("Not checked out"),
        SidebarAction::RevealPath(full_path.to_string()),
    );
    entry(
        ui,
        sub.initialized,
        "Open in Terminal",
        Some("Not checked out"),
        SidebarAction::TerminalPath(full_path.to_string()),
    );
    if ctrlgit_core::is_editor_available(&config.editor_command) {
        let ed_name = ctrlgit_core::ops::editor_display_name(&config.editor_command);
        entry(
            ui,
            sub.initialized,
            &format!("Open in {ed_name}"),
            Some("Not checked out"),
            SidebarAction::EditorPath(full_path.to_string()),
        );
    }
    entry(
        ui,
        true,
        "\u{E1CA} Copy Relative Path",
        None,
        SidebarAction::CopyPath {
            path: sub.path.clone(),
            full: false,
        },
    );
    entry(
        ui,
        true,
        "\u{E1CA} Copy Full Path",
        None,
        SidebarAction::CopyPath {
            path: full_path.to_string(),
            full: true,
        },
    );
    // What takes work or the submodule away, last (interface review 0.33, X10).
    ui.separator();
    danger_entry(
        ui,
        sub.initialized,
        "Deinitialize Submodule\u{2026}",
        Some("Not checked out"),
        SidebarAction::DeinitSubmodulePrompt(sub.path.clone()),
    );
    danger_entry(
        ui,
        has_changes,
        "\u{E08A} Discard Submodule Changes\u{2026}",
        Some(if sub.initialized {
            "Nothing to discard: it is at the recorded commit with no uncommitted changes"
        } else {
            "Not checked out"
        }),
        SidebarAction::DiscardSubmodulePrompt(sub.path.clone()),
    );
    danger_entry(
        ui,
        true,
        "\u{E4A6} Delete This Submodule\u{2026}",
        None,
        SidebarAction::DeleteSubmodulePrompt(sub.path.clone()),
    );
    chosen.into_inner()
}

/// What a worktree's row says: its branch, or the branch a rebase or a bisect there holds while
/// its HEAD is detached (`topic (being rebased)`: git counts it as checked out there), else the
/// commit it is detached at, else its folder.
fn worktree_row_name(wt: &ctrlgit_core::types::Worktree, folder: &str) -> String {
    let own = wt
        .held_branches
        .iter()
        .find(|held| held.by.refuses_checkout());
    match (&wt.branch, own) {
        (Some(branch), _) => branch.clone(),
        (None, Some(held)) => format!("{} ({})", held.name, held.by.being()),
        (None, None) if wt.hash.is_empty() => folder.to_string(),
        (None, None) => format!("detached at {}", short(&wt.hash)),
    }
}

/// What a worktree's row tells on hover.
fn worktree_tooltip(wt: &ctrlgit_core::types::Worktree) -> String {
    let mut lines = vec![wt.path.clone()];
    if wt.main {
        lines.push("The main worktree".into());
    }
    if wt.current {
        lines.push("Open here".into());
    }
    if let Some(operation) = &wt.operation {
        lines.push(format!(
            "A {operation} is in progress in this worktree: open it to continue or abort it"
        ));
    }
    if let Some(reason) = &wt.locked {
        lines.push(if reason.is_empty() {
            "Locked".to_string()
        } else {
            format!("Locked: {reason}")
        });
    }
    if wt.prunable {
        lines.push("Its folder is gone: Prune Worktrees forgets it".into());
    }
    // The branches its rebase moves at its end (`--update-refs`): git refuses to move or delete
    // them elsewhere until then.
    let moved: Vec<&str> = wt
        .held_branches
        .iter()
        .filter(|held| !held.by.refuses_checkout())
        .map(|held| held.name.as_str())
        .collect();
    if !moved.is_empty() {
        lines.push(format!(
            "Its rebase moves {} at its end: they can't be moved or deleted elsewhere until then",
            moved.join(", ")
        ));
    }
    lines.join("\n")
}

/// The entries of a worktree's menu (its right click and its `⋮` button): open, remove (alone,
/// with its branch, with its branch here and on its remote), lock, then the folder's. The one
/// open here and the main one can't be removed.
fn worktree_menu(
    ui: &mut egui::Ui,
    wt: &ctrlgit_core::types::Worktree,
    has_upstream: bool,
    config: &ctrlgit_core::config::CtrlGitConfig,
) -> Option<SidebarAction> {
    ui.set_min_width(260.0);
    let mut chosen = None;
    // `danger`: red, for what deletes (interface review 0.33, X2).
    let mut entry_as = |ui: &mut egui::Ui, label: &str, danger: bool, action: SidebarAction| {
        let clicked = if danger {
            ui.button(crate::buttons::danger_item(label, true))
                .clicked()
        } else {
            ui.button(label).clicked()
        };
        if clicked {
            chosen = Some(action);
            crate::popup::close(ui);
        }
    };
    let path = || wt.path.clone();
    if wt.prunable {
        entry_as(
            ui,
            "\u{E4A6} Prune Worktrees\u{2026}",
            false,
            SidebarAction::PruneWorktrees,
        );
    } else if !wt.current {
        entry_as(
            ui,
            "\u{E256} Open This Worktree",
            false,
            SidebarAction::OpenWorktreeHere(path()),
        );
        entry_as(
            ui,
            "\u{E3D4} Open Worktree in New Tab",
            false,
            SidebarAction::OpenWorktree(path()),
        );
        entry_as(
            ui,
            "\u{E0E4} Open in Background Tab",
            false,
            SidebarAction::OpenWorktreeInBackground(path()),
        );
    }
    if !wt.main && !wt.current && !wt.prunable {
        ui.separator();
        let remove = |delete_branch, delete_remote| SidebarAction::RemoveWorktreePrompt {
            path: path(),
            delete_branch,
            delete_remote,
        };
        entry_as(
            ui,
            "\u{E4A6} Remove This Worktree\u{2026}",
            true,
            remove(false, false),
        );
        if let Some(branch) = &wt.branch {
            entry_as(
                ui,
                &format!("Remove Worktree and Delete '{branch}'\u{2026}"),
                true,
                remove(true, false),
            );
            if has_upstream {
                entry_as(
                    ui,
                    &format!("Remove Worktree and Delete '{branch}' (Local & Remote)\u{2026}"),
                    true,
                    remove(true, true),
                );
            }
        }
    }
    if !wt.main && !wt.prunable {
        ui.separator();
        if wt.locked.is_some() {
            entry_as(
                ui,
                "\u{E306} Unlock This Worktree",
                false,
                SidebarAction::UnlockWorktree(path()),
            );
        } else {
            entry_as(
                ui,
                "\u{E308} Lock This Worktree\u{2026}",
                false,
                SidebarAction::LockWorktreePrompt(path()),
            );
        }
    }
    if !wt.prunable {
        ui.separator();
        if !wt.hash.is_empty() {
            entry_as(
                ui,
                "\u{25CF} Select Commit in Graph",
                false,
                SidebarAction::SelectCommit(wt.hash.clone()),
            );
        }
        entry_as(
            ui,
            &format!("\u{E24A} {}", crate::labels::REVEAL_IN_FILE_MANAGER),
            false,
            SidebarAction::RevealPath(path()),
        );
        entry_as(
            ui,
            "\u{EAE8} Open in Terminal",
            false,
            SidebarAction::TerminalPath(path()),
        );
        if ctrlgit_core::is_editor_available(&config.editor_command) {
            let ed_name = ctrlgit_core::ops::editor_display_name(&config.editor_command);
            entry_as(
                ui,
                &format!("\u{E34C} Open in {ed_name}"),
                false,
                SidebarAction::EditorPath(path()),
            );
        }
    }
    if ui.button("\u{E1CA} Copy Worktree Path").clicked() {
        crate::buttons::copy_with_status(
            ui.ctx(),
            wt.path.clone(),
            format!("Copied the worktree's path: {}", wt.path),
        );
        crate::popup::close(ui);
    }
    chosen
}

// ---------------------------------------------------------------------------
// Row layout: icon on the left, badges pinned to the right, label in between.
// ---------------------------------------------------------------------------

/// Left edge of a row's label, after its 14px icon.
const ROW_LABEL_X: f32 = 24.0;
/// Label width kept before badges switch to their compact text.
const MIN_LABEL_WIDTH: f32 = 28.0;
const BADGE_GAP: f32 = 4.0;
const BADGE_PADDING: f32 = 10.0;

/// A status badge at the right of a sidebar row. `compact` is shown when the row is too narrow
/// for `full` (e.g. `SYNC` -> `✓`), so the badge never overlaps the icon or the label.
pub(crate) struct RowBadge {
    pub full: String,
    pub compact: String,
    pub color: Color32,
    pub fill: Color32,
    pub outlined: bool,
}

impl RowBadge {
    pub(crate) fn new(full: impl Into<String>, compact: impl Into<String>, color: Color32) -> Self {
        Self {
            full: full.into(),
            compact: compact.into(),
            color,
            fill: color.linear_multiply(0.18),
            outlined: false,
        }
    }

    pub(crate) fn outlined(mut self) -> Self {
        self.outlined = true;
        self
    }

    pub(crate) fn fill(mut self, fill: Color32) -> Self {
        self.fill = fill;
        self
    }
}

/// Decides how the badges fit in `available` px: whether they use their compact text and how
/// many leading badges must be dropped. The label shrinks first, down to `MIN_LABEL_WIDTH`,
/// then badges go compact, then the label may vanish, and only then badges are dropped
/// (leftmost first; the rightmost is the most important).
fn fit_badges(available: f32, full: &[f32], compact: &[f32]) -> (bool, usize) {
    let total = |widths: &[f32]| widths.iter().map(|w| w + BADGE_GAP).sum::<f32>();
    if total(full) + MIN_LABEL_WIDTH <= available {
        return (false, 0);
    }
    if total(compact) + MIN_LABEL_WIDTH <= available || total(compact) <= available {
        return (true, 0);
    }
    let mut first = 0;
    while first < compact.len() && total(&compact[first..]) > available {
        first += 1;
    }
    (true, first)
}

/// Paints a row's label and right-aligned badges. `right_reserved` is space already used at the
/// right edge (e.g. a remove button). The label is ellipsized instead of being cut mid-glyph.
pub(crate) fn paint_row_label_and_badges(
    painter: &egui::Painter,
    row_rect: Rect,
    right_reserved: f32,
    label: &str,
    label_font: egui::FontId,
    label_color: Color32,
    badges: &[RowBadge],
) {
    paint_row_label_and_badges_from(
        painter,
        row_rect,
        ROW_LABEL_X,
        right_reserved,
        (label, None),
        label_font,
        label_color,
        badges,
    );
}

/// [`paint_row_label_and_badges`] with the label starting `label_x` px into the row (after two
/// icons: a submodule's status and its own), and a dimmed detail after it (a worktree's folder),
/// shortened together with it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_row_label_and_badges_from(
    painter: &egui::Painter,
    row_rect: Rect,
    label_x: f32,
    right_reserved: f32,
    (label, detail): (&str, Option<&str>),
    label_font: egui::FontId,
    label_color: Color32,
    badges: &[RowBadge],
) {
    let left = row_rect.left() + label_x;
    let right = row_rect.right() - 4.0 - right_reserved;
    let available = (right - left).max(0.0);
    let measure = |text: &str| {
        painter
            .layout_no_wrap(text.to_owned(), font_small(), Color32::WHITE)
            .size()
            .x
            + BADGE_PADDING
    };
    let full: Vec<f32> = badges.iter().map(|b| measure(&b.full)).collect();
    let compact: Vec<f32> = badges.iter().map(|b| measure(&b.compact)).collect();
    let (use_compact, first) = fit_badges(available, &full, &compact);

    let mut x = right;
    for index in (first..badges.len()).rev() {
        let badge = &badges[index];
        let (text, width) = if use_compact {
            (&badge.compact, compact[index])
        } else {
            (&badge.full, full[index])
        };
        let rect = Rect::from_min_size(
            pos2(x - width, row_rect.center().y - 8.0),
            vec2(width, 16.0),
        );
        painter.rect_filled(
            rect,
            CornerRadius::same(crate::theme::RADIUS_ROW),
            badge.fill,
        );
        if badge.outlined {
            painter.rect_stroke(
                rect,
                CornerRadius::same(crate::theme::RADIUS_ROW),
                Stroke::new(1.0, badge.color),
                egui::epaint::StrokeKind::Inside,
            );
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            font_small(),
            badge.color,
        );
        x -= width + BADGE_GAP;
    }

    let label_width = x - left;
    if label_width >= 8.0 {
        let mut job = egui::text::LayoutJob::single_section(
            label.to_owned(),
            egui::TextFormat::simple(label_font, label_color),
        );
        if let Some(detail) = detail {
            job.append(
                &format!("  {} {detail}", Codicon::Folder.glyph()),
                0.0,
                egui::TextFormat::simple(font_small(), text_muted()),
            );
        }
        job.wrap = egui::text::TextWrapping {
            max_width: label_width,
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        let galley = painter.layout_job(job);
        let top = row_rect.center().y - galley.size().y / 2.0;
        painter.galley(pos2(left, top), galley, label_color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A worktree whose rebase or bisect holds a branch, HEAD detached there, is named after that
    /// branch, not "detached"; the branches its rebase moves at its end (`--update-refs`) are in
    /// its tooltip.
    #[test]
    #[allow(non_snake_case)]
    fn worktree_branch_held__the_worktree_row_names_the_branch_it_holds() {
        use ctrlgit_core::types::{HeldBranch, HeldBy, Worktree};
        let mut wt = Worktree {
            path: "/work/side".into(),
            hash: "0123456789abcdef0123456789abcdef01234567".into(),
            branch: None,
            current: false,
            main: false,
            prunable: false,
            changes: None,
            locked: None,
            operation: Some("rebase".into()),
            held_branches: Vec::new(),
        };
        assert_eq!(worktree_row_name(&wt, "side"), "detached at 0123456");
        wt.held_branches = vec![
            HeldBranch {
                name: "low".into(),
                by: HeldBy::UpdateRefs,
            },
            HeldBranch {
                name: "top".into(),
                by: HeldBy::Rebase,
            },
        ];
        assert_eq!(worktree_row_name(&wt, "side"), "top (being rebased)");
        assert!(
            worktree_tooltip(&wt).contains("Its rebase moves low at its end"),
            "{}",
            worktree_tooltip(&wt)
        );
    }

    #[test]
    fn test_pull_request_sidebar_state_and_filter_matching() {
        let state = SidebarState::default();
        assert!(state.pull_requests_filter_state.is_none());
        assert!(state.pull_requests_limit.is_none());
        assert!(state.pull_requests_include_drafts.is_none());

        let pr_open = ctrlgit_core::forge::PullRequestItem {
            number: 101,
            title: "Fix crash on startup".to_string(),
            author: "alice".to_string(),
            head_ref: "feature/fix-crash".to_string(),
            base_ref: "main".to_string(),
            state: ctrlgit_core::forge::PullRequestState::Open,
            is_draft: false,
            url: "https://dev.azure.com/org/proj/_git/repo/pullrequest/101".to_string(),
            updated_at: "2026-11-01".to_string(),
            head_sha: String::new(),
            head_repo: String::new(),
        };

        let pr_draft = ctrlgit_core::forge::PullRequestItem {
            number: 102,
            title: "WIP: New UI layout".to_string(),
            author: "bob".to_string(),
            head_ref: "feature/wip-ui".to_string(),
            base_ref: "main".to_string(),
            state: ctrlgit_core::forge::PullRequestState::Open,
            is_draft: true,
            url: "https://dev.azure.com/org/proj/_git/repo/pullrequest/102".to_string(),
            updated_at: "2026-11-01".to_string(),
            head_sha: String::new(),
            head_repo: String::new(),
        };

        let pr_merged = ctrlgit_core::forge::PullRequestItem {
            number: 100,
            title: "Merge old release".to_string(),
            author: "charlie".to_string(),
            head_ref: "release/1.0".to_string(),
            base_ref: "main".to_string(),
            state: ctrlgit_core::forge::PullRequestState::Merged,
            is_draft: false,
            url: "https://dev.azure.com/org/proj/_git/repo/pullrequest/100".to_string(),
            updated_at: "2026-10-15".to_string(),
            head_sha: String::new(),
            head_repo: String::new(),
        };

        let prs = [pr_open.clone(), pr_draft.clone(), pr_merged.clone()];

        let open_prs: Vec<_> = prs
            .iter()
            .filter(|pr| matches!(pr.state, ctrlgit_core::forge::PullRequestState::Open))
            .collect();
        assert_eq!(open_prs.len(), 2);

        let open_no_drafts: Vec<_> = prs
            .iter()
            .filter(|pr| {
                matches!(pr.state, ctrlgit_core::forge::PullRequestState::Open) && !pr.is_draft
            })
            .collect();
        assert_eq!(open_no_drafts.len(), 1);
        assert_eq!(open_no_drafts[0].number, 101);

        let merged_prs: Vec<_> = prs
            .iter()
            .filter(|pr| matches!(pr.state, ctrlgit_core::forge::PullRequestState::Merged))
            .collect();
        assert_eq!(merged_prs.len(), 1);
        assert_eq!(merged_prs[0].number, 100);
    }

    #[test]
    fn badges_keep_their_place_and_the_label_gives_way_first() {
        let full = [40.0, 50.0];
        let compact = [16.0, 16.0];
        let total_full = 40.0 + 50.0 + 2.0 * BADGE_GAP;
        // Wide row: full badges, label keeps at least MIN_LABEL_WIDTH.
        assert_eq!(
            fit_badges(total_full + MIN_LABEL_WIDTH, &full, &compact),
            (false, 0)
        );
        // Narrower: compact badges before the label disappears.
        assert_eq!(
            fit_badges(total_full + MIN_LABEL_WIDTH - 1.0, &full, &compact),
            (true, 0)
        );
        // Room for both compact badges only: label hidden, badges stay.
        assert_eq!(fit_badges(40.0, &full, &compact), (true, 0));
        // Room for one: the leftmost badge is dropped, the rightmost stays.
        assert_eq!(fit_badges(25.0, &full, &compact), (true, 1));
        assert_eq!(fit_badges(0.0, &full, &compact), (true, 2));
    }

    /// Paints one row at `width` and returns every text with its screen rectangle.
    fn paint_row(width: f32, label: &str, badges: &[RowBadge]) -> Vec<(String, Rect, bool)> {
        let ctx = egui::Context::default();
        let row_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, crate::theme::list_row_h()));
        let mut output = ctx.run_ui(Default::default(), |ui| {
            paint_row_label_and_badges(
                ui.painter(),
                row_rect,
                0.0,
                label,
                font_body(),
                text_primary(),
                badges,
            );
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.text().to_owned(),
                    Rect::from_min_size(text.pos, text.galley.rect.size()),
                    text.galley.elided,
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn narrow_rows_ellipsize_the_name_and_keep_badges_inside() {
        let long_name = "feature/a-really-long-branch-name-that-cannot-fit";
        for width in [260.0, 140.0, 90.0, 60.0] {
            let texts = paint_row(
                width,
                long_name,
                &[RowBadge::new("SYNC", "\u{E182}", text_muted())],
            );
            let badge = texts
                .iter()
                .find(|(text, _, _)| text == "SYNC" || text == "\u{E182}")
                .unwrap_or_else(|| panic!("badge missing at width {width}: {texts:?}"));
            assert!(badge.1.right() <= width, "badge leaves the row at {width}");
            assert!(
                badge.1.left() >= ROW_LABEL_X,
                "badge covers the icon at {width}"
            );
            if let Some(label) = texts
                .iter()
                .find(|(text, _, _)| text.starts_with("feature"))
            {
                assert!(label.2, "label is ellipsized at {width}");
                assert!(
                    label.1.right() <= badge.1.left(),
                    "label overlaps the badge at {width}"
                );
            }
        }
        let wide = paint_row(
            260.0,
            long_name,
            &[RowBadge::new("SYNC", "\u{E182}", text_muted())],
        );
        assert!(
            wide.iter().any(|(text, _, _)| text == "SYNC"),
            "full badge on a wide row"
        );
        let narrow = paint_row(
            60.0,
            long_name,
            &[RowBadge::new("SYNC", "\u{E182}", text_muted())],
        );
        assert!(
            narrow.iter().any(|(text, _, _)| text == "\u{E182}"),
            "compact badge on a narrow row"
        );
    }

    /// The sidebar drew every branch and tag row every frame, on screen or not: 17.6 ms a frame
    /// with 9 399 refs. Rows out of view only take their place now, so a frame draws what fits
    /// in the panel, however many refs the repository has.
    #[test]
    fn thousands_of_refs_draw_only_the_rows_in_view() {
        let mut repo = RepoState {
            root: "/repo".into(),
            branch: Some("main".into()),
            ..Default::default()
        };
        let hash = "0123456789abcdef0123456789abcdef01234567".to_string();
        repo.branches = (0..5_000)
            .map(|i| ctrlgit_core::types::Branch {
                name: format!("team/user{}/topic-{i:05}", i % 50),
                hash: hash.clone(),
                current: false,
                upstream: None,
            })
            .collect();
        repo.tags = (0..5_000)
            .map(|i| ctrlgit_core::types::NamedRef {
                name: format!("release-{i:05}"),
                hash: hash.clone(),
            })
            .collect();
        let ctx = egui::Context::default();
        let mut state = SidebarState {
            tags_open: true,
            ..Default::default()
        };
        let mut config = CtrlGitConfig::default();
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(280.0, 900.0))),
            ..Default::default()
        };
        let mut shapes = 0;
        let mut labels = Vec::new();
        for _ in 0..3 {
            let mut output = ctx.run_ui(input(), |ui| {
                render_sidebar(
                    ui,
                    &mut state,
                    &repo,
                    &|a, d| crate::branch_menu::is_ancestor(&repo, a, d),
                    &mut config,
                );
            });
            output.textures_delta.clear();
            shapes = output.shapes.len();
            labels = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) => Some(text.galley.text().to_string()),
                    _ => None,
                })
                .collect();
        }
        assert!(
            labels.iter().any(|label| label.starts_with("topic-")),
            "the first branches are drawn: {labels:?}"
        );
        assert!(
            !labels.iter().any(|label| label == "release-04999"),
            "the last tag is far out of view"
        );
        assert!(shapes < 600, "{shapes} shapes for 10 000 refs");
    }

    #[test]
    fn section_state_round_trips_through_the_config() {
        let mut config = CtrlGitConfig::default();
        let defaults = SidebarState::with_saved_sections(&config);
        assert!(defaults.branches_open && !defaults.tags_open && !defaults.stashes_open);

        let state = SidebarState {
            branches_open: false,
            submodules_open: false,
            stashes_open: true,
            ..Default::default()
        };
        assert!(remember_sections(&state, &mut config));
        assert!(
            !remember_sections(&state, &mut config),
            "nothing to save the second time"
        );
        assert_eq!(config.sidebar_open_sections.get("local"), Some(&false));
        assert_eq!(config.sidebar_open_sections.get("stashes"), Some(&true));

        let restored = SidebarState::with_saved_sections(&config);
        assert_eq!(restored.sections(), state.sections());
    }

    #[test]
    fn repository_category_can_be_collapsed_and_expanded_again() {
        let mut state = SidebarState::default();
        toggle_repo_group(&mut state, "Work");
        assert!(state.collapsed_repo_groups.contains("Work"));

        toggle_repo_group(&mut state, "Work");
        assert!(!state.collapsed_repo_groups.contains("Work"));
    }
}
