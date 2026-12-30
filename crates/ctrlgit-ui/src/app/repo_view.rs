//! What belongs to one repository rather than to the window: its searches and filters, the
//! folders open in its trees, the commit being written (and the refusal of the last one), the
//! comparison, what its hooks stopped. Each repository keeps its own for as long as CtrlGit
//! runs, as its terminals do (`terminal.rs`), so what was typed in one never shows in another.
//!
//! The rest stays shared on purpose: the repository list's filter (it lists all of them), the
//! console (one log of every repository), Settings, panels and column widths.

use super::{AppTab, CtrlGitApp};
use crate::inspector::code_view::{CodeViewState, FindState};
use crate::inspector::file_tree::FolderFold;
use crate::sidebar::SidebarTab;
use std::collections::{HashMap, HashSet};

/// How a repository was left. The default is a repository seen for the first time.
pub(super) struct RepoView {
    active_tab: AppTab,
    bisect_open: bool,
    search_query: String,
    graph_search_open: bool,
    graph_search_filter: bool,
    graph_path_filter: Option<String>,
    solo_ref: Option<String>,
    /// The commit the graph was shown from (`app/graph_jump.rs`).
    place: super::graph_jump::GraphPlace,
    /// How many of the commits a search found were listed.
    found_listed: usize,
    graph_scroll_y: f32,
    /// How far the lanes were scrolled sideways (`GraphCanvasState::graph_scroll_x`).
    graph_scroll_x: f32,
    /// The commit at the top of the graph and how far into its row (`GraphCanvasState::top_row`).
    graph_top: Option<(String, f32)>,
    /// The commits the graph had loaded: as many are read again on the return.
    commit_limit: usize,
    /// The commits selected in the graph (or the uncommitted changes), and the one clicked
    /// last, which Shift+click extends from: selected again on the return, as other GUIs with
    /// tabs keep them (review 2026-11-18, B17).
    selection: HashSet<String>,
    last_clicked: Option<String>,
    chosen: super::graph_search::ChosenCommit,
    commit_message: String,
    commit_description: String,
    amend: bool,
    amend_prefill: Option<(String, String)>,
    amend_published: bool,
    signoff: bool,
    template_offered: Option<String>,
    template_prefill: Option<(String, String)>,
    sidebar_tab: SidebarTab,
    /// The folders opened in the Files tab (`SidebarState::expanded_folders`).
    files_open_folders: HashSet<String>,
    /// The folders opened and closed in the changes panel and in a commit's files
    /// (`InspectorState`): each repository keeps its own.
    folds: [FolderFold; 4],
    files_filter: String,
    refs_filter: String,
    compare_base: String,
    compare_target: String,
    compare_files_filter: String,
    compare_collapsed_files: HashSet<String>,
    compare_closed_folders: HashSet<String>,
    reflog_ref: String,
    reflog_filter: String,
    file_encodings: HashMap<String, String>,
    /// The last commit refused, with the hook that refused it (`InspectorState::commit_error`,
    /// `commit_hook_stop`, `commit_hook_unread`): its note and *Commit without hooks* wait for
    /// the return (code review of 2026-11-25, B11).
    commit_error: Option<String>,
    commit_hook_stop: Option<ctrlgit_core::hooks::HookStop>,
    commit_hook_unread: Option<bool>,
    /// The hook that stopped the operation in progress, and whether its note was dismissed
    /// (`InspectorState::hook_stop`): the operation panel still says it on the return (M4).
    hook_stop: Option<ctrlgit_core::hooks::HookStop>,
    hook_note_dismissed: bool,
    /// The note above the graph of a hook that stopped an action of this repository (B10).
    hook_notice: Option<super::hooks::HookNotice>,
    /// An action of it a hook may have stopped while another repository was shown: said on the
    /// return (`CtrlGitApp::keep_hook_stop_unread`).
    hook_unread: Option<super::hooks::UnreadHookStop>,
    /// The stop of an operation already shown when the repository was left
    /// (`CtrlGitApp::last_auto_opened_conflict_key`), with the file the merge tool showed then:
    /// back at the same stop, a merge tool closed stays closed and one open comes back on that
    /// file (decision D3 of Matteo, 14/12/2026).
    conflict_stop: Option<(String, Option<String>)>,
}

impl Default for RepoView {
    fn default() -> Self {
        Self {
            active_tab: AppTab::Graph,
            bisect_open: false,
            search_query: String::new(),
            graph_search_open: false,
            graph_search_filter: false,
            graph_path_filter: None,
            solo_ref: None,
            place: Default::default(),
            found_listed: 0,
            graph_scroll_y: 0.0,
            graph_scroll_x: 0.0,
            graph_top: None,
            commit_limit: 0,
            selection: HashSet::new(),
            last_clicked: None,
            chosen: Default::default(),
            commit_message: String::new(),
            commit_description: String::new(),
            amend: false,
            amend_prefill: None,
            amend_published: false,
            signoff: false,
            template_offered: None,
            template_prefill: None,
            sidebar_tab: SidebarTab::Refs,
            files_open_folders: HashSet::new(),
            folds: Default::default(),
            files_filter: String::new(),
            refs_filter: String::new(),
            compare_base: DEFAULT_COMPARE_BASE.to_string(),
            compare_target: DEFAULT_COMPARE_TARGET.to_string(),
            compare_files_filter: String::new(),
            compare_collapsed_files: HashSet::new(),
            compare_closed_folders: HashSet::new(),
            reflog_ref: "HEAD".to_string(),
            reflog_filter: String::new(),
            file_encodings: HashMap::new(),
            commit_error: None,
            commit_hook_stop: None,
            commit_hook_unread: None,
            hook_stop: None,
            hook_note_dismissed: false,
            hook_notice: None,
            hook_unread: None,
            conflict_stop: None,
        }
    }
}

pub(super) const DEFAULT_COMPARE_BASE: &str = "HEAD~1";
pub(super) const DEFAULT_COMPARE_TARGET: &str = "HEAD";

impl CtrlGitApp {
    /// Keeps how the open repository looks for the return to it, with `top`, the commit at the
    /// top of its graph, then shows `next` as it was left. Runs while switching, before the
    /// new repository is read: the read depends on the filters restored here, and on the
    /// commits to read, which it returns (0 for a repository not seen yet), and the selection
    /// it was left with, to give back once the switch has cleared the one of the repository
    /// left ([`Self::restore_selection`]).
    pub(super) fn swap_repo_view(
        &mut self,
        next: &str,
        top: Option<(String, f32)>,
    ) -> (usize, (HashSet<String>, Option<String>)) {
        let mut left = self.take_repo_view();
        left.graph_top = top;
        // The new tab's first screen has no view to keep.
        if !self.repo_root.is_empty() {
            self.repo_views.insert(self.repo_root.clone(), left);
        }
        let mut view = self.repo_views.remove(next).unwrap_or_default();
        let commit_limit = view.commit_limit;
        let selection = (
            std::mem::take(&mut view.selection),
            view.last_clicked.take(),
        );
        self.put_repo_view(view);
        (commit_limit, selection)
    }

    /// Selects again what was selected when the repository was left, without moving the graph:
    /// one commit's details are read at once; the uncommitted changes are listed; several
    /// commits, which are shown from their rows, and whether any of them went meanwhile wait
    /// for the repository's state ([`Self::settle_restored_selection`]).
    pub(super) fn restore_selection(
        &mut self,
        (selection, last_clicked): (HashSet<String>, Option<String>),
    ) {
        if selection.is_empty() {
            return;
        }
        self.selected_hashes = selection;
        self.graph_state.last_clicked_hash = last_clicked;
        self.restored_selection_pending = true;
        if self.selected_hashes.len() == 1 {
            let hash = self
                .selected_hashes
                .iter()
                .next()
                .cloned()
                .unwrap_or_default();
            if hash == "WORKTREE" {
                self.inspector_state.is_working_tree = true;
            } else {
                self.load_commit_detail_view(&hash);
            }
        }
    }

    /// The selection given back on the return, once the repository's state is in: what is
    /// gone from it is dropped (a commit not in the rows when every commit is loaded, a stash
    /// dropped, the changes committed meanwhile), and several commits are shown together.
    /// A commit past the rows loaded stays selected, as it does on a refresh.
    pub(super) fn settle_restored_selection(&mut self) {
        if !std::mem::take(&mut self.restored_selection_pending) {
            return;
        }
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let before = self.selected_hashes.len();
        let stashes: HashSet<&str> = repo.stashes.iter().map(|s| s.hash.as_str()).collect();
        // The rows are looked through only for a commit that may be gone.
        let rows: HashSet<&str> = if self
            .selected_hashes
            .iter()
            .any(|hash| hash != "WORKTREE" && !stashes.contains(hash.as_str()))
        {
            repo.rows.iter().map(|row| row.hash.as_str()).collect()
        } else {
            HashSet::new()
        };
        let changes = repo.changes > 0 || repo.operation.is_some();
        let held: HashSet<String> = (self.selected_hashes.iter())
            .filter(|hash| self.is_held_elsewhere(hash))
            .cloned()
            .collect();
        self.selected_hashes.retain(|hash| match hash.as_str() {
            "WORKTREE" => changes,
            // Not among the commits a filter shows is not gone.
            hash => {
                stashes.contains(hash)
                    || rows.contains(hash)
                    || repo.has_more
                    || repo.filter.is_some()
                    || held.contains(hash)
            }
        });
        if self.selected_hashes.len() != before || self.selected_hashes.len() > 1 {
            if self.selected_hashes.is_empty() {
                self.graph_state.last_clicked_hash = None;
            }
            self.update_commit_selection_details();
        }
    }

    fn take_repo_view(&mut self) -> RepoView {
        let chosen = self.take_the_chosen();
        let found_listed = match self.graph_filter_active() {
            true => self.listed_of_the_found(),
            false => 0,
        };
        let inspector = &mut self.inspector_state;
        // The place in the history of its messages does not follow to the next one.
        inspector.history_pos = None;
        let sidebar = &mut self.sidebar_state;
        RepoView {
            active_tab: self.active_tab,
            bisect_open: self.bisect_open,
            search_query: std::mem::take(&mut self.search_query),
            graph_search_open: self.graph_search_open,
            graph_search_filter: self.graph_search_filter,
            graph_path_filter: self.graph_path_filter.take(),
            solo_ref: self.solo_ref.take(),
            place: std::mem::take(&mut self.graph_place),
            found_listed,
            graph_scroll_y: self.graph_state.current_scroll_y,
            graph_scroll_x: self.graph_state.graph_scroll_x,
            graph_top: None,
            commit_limit: self.commit_limit,
            selection: std::mem::take(&mut self.selected_hashes),
            last_clicked: self.graph_state.last_clicked_hash.take(),
            chosen,
            commit_message: std::mem::take(&mut inspector.commit_message),
            commit_description: std::mem::take(&mut inspector.commit_description),
            amend: inspector.amend,
            amend_prefill: inspector.amend_prefill.take(),
            amend_published: inspector.amend_published,
            signoff: inspector.signoff,
            template_offered: inspector.template_offered.take(),
            template_prefill: inspector.template_prefill.take(),
            sidebar_tab: sidebar.tab,
            files_open_folders: std::mem::take(&mut sidebar.expanded_folders),
            folds: [
                &mut inspector.commit_folders,
                &mut inspector.untracked_folders,
                &mut inspector.unstaged_folders,
                &mut inspector.staged_folders,
            ]
            .map(|fold| std::mem::take(fold).without_heights()),
            files_filter: std::mem::take(&mut sidebar.files_filter),
            refs_filter: std::mem::take(&mut sidebar.refs_filter),
            compare_base: std::mem::take(&mut self.compare_base),
            compare_target: std::mem::take(&mut self.compare_target),
            compare_files_filter: std::mem::take(&mut self.compare_files_filter),
            compare_collapsed_files: std::mem::take(&mut self.compare_collapsed_files),
            compare_closed_folders: std::mem::take(&mut self.compare_closed_folders),
            reflog_ref: std::mem::take(&mut self.reflog_state.selected_ref),
            reflog_filter: std::mem::take(&mut self.reflog_state.filter),
            file_encodings: std::mem::take(&mut self.file_encodings),
            // A refused commit, a hook's stop and its note are this repository's: kept for the
            // return, never shown in the next one.
            commit_error: inspector.commit_error.take(),
            commit_hook_stop: inspector.commit_hook_stop.take(),
            commit_hook_unread: inspector.commit_hook_unread.take(),
            hook_stop: inspector.hook_stop.take(),
            hook_note_dismissed: std::mem::take(&mut inspector.hook_note_dismissed),
            hook_notice: self.hook_notice.take(),
            hook_unread: self.hook_unread.take(),
            // A return not read yet keeps what it was left with.
            conflict_stop: self.conflict_stop_left.take().or_else(|| {
                self.last_auto_opened_conflict_key.clone().map(|stop| {
                    // The one being read would have been open in a moment.
                    let file = self
                        .conflict_being_opened()
                        .or(self
                            .inspector_state
                            .conflict_editor
                            .as_ref()
                            .map(|editor| editor.path.as_str()))
                        .map(str::to_string);
                    (stop, file)
                })
            }),
        }
    }

    fn put_repo_view(&mut self, view: RepoView) {
        // Settings is not a repository's: it stays open over the switch.
        if self.active_tab != AppTab::Settings {
            self.active_tab = view.active_tab;
        }
        self.bisect_open = view.bisect_open;
        self.search_query = view.search_query;
        self.graph_search_open = view.graph_search_open;
        self.graph_search_filter = view.graph_search_filter;
        self.graph_search_focus = false;
        self.graph_search_hits.clear();
        self.graph_search_current = None;
        // The hits are found again without selecting the first: the commit in view stays.
        self.graph_search_key = Some((
            self.search_query.trim().to_string(),
            self.graph_rows_epoch.wrapping_sub(1),
        ));
        self.graph_search_unsearched = None;
        self.graph_search_ahead = None;
        self.graph_state.search_matches = None;
        self.graph_path_filter = view.graph_path_filter;
        self.forget_the_jump();
        self.graph_place = view.place;
        self.restore_the_search(view.chosen);
        self.graph_funnel.listed_before = view.found_listed;
        self.solo_ref = view.solo_ref;
        self.graph_state.current_scroll_y = view.graph_scroll_y;
        self.graph_state.pending_scroll_y = Some(view.graph_scroll_y);
        self.graph_state.pending_top = view.graph_top;
        self.graph_state.pending_top_of_the_whole = false;
        // Clamped to the lanes of this repository's rows once they are drawn.
        self.graph_state.graph_scroll_x = view.graph_scroll_x;
        self.graph_state.lanes_in_view = 0;
        self.graph_state.reveal_lane_of_row = None;
        self.graph_state.target_scroll_y = None;
        self.graph_state.scroll_to_hash = None;

        let inspector = &mut self.inspector_state;
        inspector.commit_message = view.commit_message;
        inspector.commit_description = view.commit_description;
        inspector.amend = view.amend;
        inspector.amend_prefill = view.amend_prefill;
        inspector.amend_published = view.amend_published;
        inspector.signoff = view.signoff;
        inspector.template_offered = view.template_offered;
        inspector.template_prefill = view.template_prefill;
        inspector.commit_error = view.commit_error;
        inspector.commit_hook_stop = view.commit_hook_stop;
        inspector.commit_hook_unread = view.commit_hook_unread;
        // Forgotten by the first read that finds no operation in progress (`settle_hook_notes`).
        inspector.hook_stop = view.hook_stop;
        inspector.hook_note_dismissed = view.hook_note_dismissed;
        // One note per repository: another's is never shown here (`render_hook_banner`).
        self.hook_notice = view.hook_notice;
        // Settled by the first read of it (`settle_hook_notes`).
        self.hook_unread = view.hook_unread;
        // Settled by the first read of it (`maybe_auto_open_conflict_view`).
        self.conflict_stop_left = view.conflict_stop;

        self.sidebar_state.tab = view.sidebar_tab;
        self.sidebar_state.expanded_folders = view.files_open_folders;
        let [commit, untracked, unstaged, staged] = view.folds;
        let inspector = &mut self.inspector_state;
        inspector.commit_folders = commit;
        inspector.untracked_folders = untracked;
        inspector.unstaged_folders = unstaged;
        inspector.staged_folders = staged;
        self.sidebar_state.files_filter = view.files_filter;
        self.sidebar_state.refs_filter = view.refs_filter;

        self.compare_base = view.compare_base;
        self.compare_target = view.compare_target;
        self.compare_base_open = false;
        self.compare_target_open = false;
        self.compare_files_filter = view.compare_files_filter;
        self.compare_collapsed_files = view.compare_collapsed_files;
        self.compare_closed_folders = view.compare_closed_folders;

        // A search for lost commits of the repository left stops: nobody sees its list, and
        // `git fsck` would walk the whole history for it (M1, plan 0.34 phase 2).
        self.reflog_state.stop_lost_search();
        self.reflog_state = super::reflog_view::ReflogState {
            selected_ref: view.reflog_ref,
            filter: view.reflog_filter,
            ..Default::default()
        };

        self.file_encodings = view.file_encodings;

        // The searches in a file close with the file: none of them is there to come back to.
        self.editor_view = CodeViewState::default();
        self.diff_file_view = CodeViewState::default();
        self.inspector_state.diff_selection.view.find = FindState::default();
    }

    /// A commit of `root`, not shown, that git refused with `error`: its message waits in that
    /// repository's box (after what was typed there since, as for the repository shown), with
    /// the refusal's note; the hook that refused it is named on the return, from the hooks the
    /// refresh reads then (`check_hook`: whether files were in conflict; `None` when it ran
    /// without hooks).
    pub(super) fn keep_refused_commit(
        &mut self,
        root: &str,
        (summary, description): (String, String),
        error: String,
        check_hook: Option<bool>,
    ) {
        // A tab closed meanwhile keeps nothing (its view went with it).
        if !self.open_repo_tabs.iter().any(|tab| tab == root) {
            return;
        }
        let view = self.repo_views.entry(root.to_string()).or_default();
        let untouched = view.template_prefill.as_ref().is_some_and(|(s, d)| {
            view.commit_message.trim() == s.trim() && view.commit_description.trim() == d.trim()
        });
        if untouched
            || (view.commit_message.trim().is_empty() && view.commit_description.trim().is_empty())
        {
            view.commit_message = summary;
            view.commit_description = description;
        } else {
            let refused = crate::inspector::panel_kit::full_message(&summary, &description);
            if !view.commit_description.is_empty() {
                view.commit_description.push_str("\n\n");
            }
            view.commit_description.push_str(&refused);
        }
        view.commit_error = Some(error);
        view.commit_hook_stop = None;
        view.commit_hook_unread = check_hook;
    }

    /// The note above the graph kept for the return to `root` goes ([`Self::forget_hook_notice`]),
    /// with a stop not yet said.
    pub(super) fn forget_kept_hook_notice(&mut self, root: &str) {
        if let Some(view) = self.repo_views.get_mut(root) {
            view.hook_notice = None;
            view.hook_unread = None;
        }
    }

    /// An action of `root`, not shown, that a hook may have stopped: said on the return. A tab
    /// closed meanwhile keeps nothing.
    pub(super) fn keep_unread_hook_stop(
        &mut self,
        root: &str,
        unread: super::hooks::UnreadHookStop,
    ) {
        if !self.open_repo_tabs.iter().any(|tab| tab == root) {
            return;
        }
        let view = self.repo_views.entry(root.to_string()).or_default();
        view.hook_notice = None;
        view.hook_unread = Some(unread);
    }

    /// The message generated for a repository left meanwhile waits there, unless one was written.
    pub(super) fn keep_generated_message(
        &mut self,
        root: &str,
        summary: String,
        description: String,
    ) {
        let view = self.repo_views.entry(root.to_string()).or_default();
        if view.commit_message.trim().is_empty() && view.commit_description.trim().is_empty() {
            view.commit_message = summary;
            view.commit_description = description;
        }
    }
}
