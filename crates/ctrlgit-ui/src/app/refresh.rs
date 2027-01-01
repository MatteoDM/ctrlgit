//! Reading the repository again: full and cheap refreshes, the next pages of the history, the
//! automatic fetch, and what the graph hides or shows alone (muted refs, solo).

use super::conflict_opening::{ConflictWanted, OpeningAs};
use super::*;
use crate::graph::canvas::{HELD_BY, PlaceKept};
use crate::graph::full_layout::{FullLayout, LayoutInputs};
use ctrlgit_core::rows::{Rows, Shown};
use std::rc::Rc;
use std::sync::Arc;

/// Set by a test: the thread that reads a page of the history panics.
#[cfg(test)]
pub(super) static PANIC_READING_A_HISTORY_PAGE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

impl CtrlGitApp {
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
    pub(super) fn remember_hidden_refs(&mut self) {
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
        self.save_settings();
    }

    /// Hides in the graph what the open repository hid when it was last shown.
    pub(super) fn restore_hidden_refs(&mut self) {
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
    pub(super) fn forget_vanished_mutes(&mut self, repo: &RepoState) {
        let before = (
            self.muted_branches.len(),
            self.muted_tags.len(),
            self.muted_stashes.len(),
        );
        // One that could not be read is not one that is gone.
        let unread = |kinds: &[&str], name: &str| {
            kinds
                .iter()
                .any(|k| repo.may_be_unread(&format!("{k}{name}")))
        };
        self.muted_branches.retain(|name| {
            repo.branches.iter().any(|b| &b.name == name)
                || repo.remote_branches.iter().any(|b| &b.name == name)
                || unread(&["refs/heads/", "refs/remotes/"], name)
        });
        self.muted_tags.retain(|name| {
            repo.tags.iter().any(|t| &t.name == name) || unread(&["refs/tags/"], name)
        });
        if repo.unread(RepoPart::Stashes).is_none() {
            self.muted_stashes
                .retain(|hash| repo.stashes.iter().any(|s| &s.hash == hash));
        }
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

    /// Keeps the selection on something `new_state` still shows, without moving the graph.
    /// Committing or stashing every change removes the working-tree row: `HEAD` is selected
    /// instead. A selected commit rewritten (reword, amend, rebase) is selected in its new
    /// version; one reset away or a stash dropped gives the selection to the row that took its
    /// place, as a file manager after a deletion, or to none ([`replacements`]).
    ///
    /// It is followed from the rows of before the operation that writes ([`FollowFrom`]), not
    /// from those a refresh read in the middle of it; what such a refresh already took out of the
    /// selection keeps its place for the next one ([`Place`]).
    pub(super) fn follow_vanished_selection(&mut self, new_state: &RepoState) {
        self.note_the_commit_shown();
        let Some(shown) = self.repo_state.as_ref() else {
            return;
        };
        let had_changes = shown.changes > 0 || self.follow_from.had_changes;
        let worktree_only =
            self.selected_hashes.len() == 1 && self.selected_hashes.contains("WORKTREE");
        if worktree_only {
            let all_saved = had_changes
                && new_state.changes == 0
                && new_state.operation.is_none()
                && self.inspector_state.conflict_editor.is_none();
            // Read in the middle of a commit, `HEAD` can still be the commit before: the read
            // at the end says which one is new. A push that follows the commit is no reason to
            // wait, once `HEAD` moved.
            let still_writing = self.repo_work.pending_in(&self.repo_root) > 0
                || (self.git_action_running() && shown.head == new_state.head);
            if all_saved && still_writing {
                self.follow_from.saved = true;
            } else if all_saved && let Some(head) = new_state.head.clone() {
                self.select_commit_in_graph(head);
            }
            return;
        }
        // Nor does a history that can't be read say which commits are gone.
        if new_state
            .unread(RepoPart::History)
            .is_some_and(|unread| !unread.kept)
        {
            return;
        }
        // Another filter shows other commits, and says nothing of those it does not; nor does a
        // read with the funnel on, whose commits follow the history apart (`app/found.rs`).
        // Nor does the graph from a commit down, of the rest of the history.
        if shown.filter != new_state.filter
            || super::found::shows_the_found(new_state)
            || crate::branch_menu::shown_from(shown) != crate::branch_menu::shown_from(new_state)
        {
            self.follow_from.place = None;
            return;
        }
        self.follow_commits_gone(new_state, None);
    }

    /// [`Self::follow_vanished_selection`] of the commits selected: `known_gone`, those the
    /// history has no more when that was read, else what the rows of before and now tell.
    pub(super) fn follow_commits_gone(
        &mut self,
        new_state: &RepoState,
        known_gone: Option<&HashSet<String>>,
    ) {
        let Some(shown) = self.repo_state.as_ref() else {
            return;
        };
        // Of the selection that read left, not of one made since.
        let earlier = match &self.follow_from.place {
            Some((left, place)) if *left == self.selected_hashes => *place,
            _ => {
                self.follow_from.place = None;
                Place::default()
            }
        };
        let old_state = self
            .follow_from
            .rows
            .as_ref()
            .filter(|before| {
                let there = rows_among(&before.rows, &self.selected_hashes);
                before.filter == new_state.filter
                    && self.selected_hashes.iter().all(|hash| {
                        hash == "WORKTREE"
                            || there.contains(hash.as_str())
                            || before.stashes.iter().any(|stash| stash.hash == *hash)
                    })
            })
            .unwrap_or(shown);
        let searching = matches!(new_state.filter, Some(Filter::Message { .. }));
        let there = match self.graph_state.row_index_of(new_state) {
            Some(index) => (self.selected_hashes.iter())
                .filter(|hash| index.contains_key(*hash))
                .map(String::as_str)
                .collect(),
            None => rows_among(&new_state.rows, &self.selected_hashes),
        };
        let listed = |hash: &str| {
            hash == "WORKTREE"
                || there.contains(hash)
                || new_state.stashes.iter().any(|stash| stash.hash == hash)
        };
        // A commit can also fall past the rows loaded, as when commits arrive on top: it is
        // taken for gone when it was a stash, when every commit is loaded, or when the rows
        // reach past where it was (`may_be_past_the_rows`).
        let was_stash = |hash: &str| old_state.stashes.iter().any(|stash| stash.hash == hash);
        let index = self.graph_state.rows_index(old_state);
        let gone_from_history = |hash: &str| {
            if let Some(known) = known_gone {
                return known.contains(hash);
            }
            !new_state.has_more
                || match may_be_past_the_rows(old_state, new_state, index, hash) {
                    Some(past) => !past,
                    None => old_state.head != new_state.head,
                }
        };
        // The graph is on its way to it: a page can come first, and lack it. One it had is followed.
        let gone_to = |hash: &str| {
            let jump = self.graph_jump.as_ref();
            known_gone.is_none()
                && jump.is_some_and(|jump| jump.selected == hash)
                && !old_state.rows.iter().any(|row| row.hash == hash)
        };
        // One the graph said it does not come to, too far down or not in it, is not missed there now.
        let never_there = |hash: &str| {
            let missed = self.graph_not_reached.as_ref();
            known_gone.is_none()
                && missed.is_some_and(|missed| missed.hash.as_deref() == Some(hash))
                && !old_state.rows.iter().any(|row| row.hash == hash)
        };
        let not_there = |hash: &str| {
            was_stash(hash) || !gone_to(hash) && !never_there(hash) && gone_from_history(hash)
        };
        let mut gone: Vec<String> = self
            .selected_hashes
            .iter()
            .filter(|hash| !listed(hash) && not_there(hash))
            .filter(|hash| !self.is_held_elsewhere(hash))
            .cloned()
            .collect();
        if searching {
            // Not found is not gone: a branch clicked in the sidebar, a commit whose branch, found
            // by its name, moved on. Only a stash dropped is, or a commit with a new version.
            let rewritten = |hash: &String| {
                !new_versions(&[(old_state, false)], new_state, std::slice::from_ref(hash))
                    .is_empty()
            };
            gone.retain(|hash| was_stash(hash) || rewritten(hash));
        }
        if gone.is_empty() {
            return;
        }
        let gone_to_it = |jump: &super::graph_jump::Jump| gone.contains(&jump.selected);
        let ends = self.graph_jump.as_ref().is_some_and(gone_to_it);
        // A selection made since, as a rebase can stay stopped for hours, is followed from the
        // rows it was made in. Only its new version may be there already, replayed before the
        // stop: the rows of before, which have the commit and not that one, tell it.
        let made_since =
            !std::ptr::eq(old_state, shown) && self.selected_hashes != self.follow_from.selected;
        self.selected_hashes.retain(|hash| !gone.contains(hash));
        if ends {
            self.graph_jump = None;
            self.graph_state.scroll_to_hash = None;
        }
        let others = !self.selected_hashes.is_empty();
        let both = [(old_state, true), (shown, false)];
        let (olds, rows) = if made_since {
            (&both[..], shown)
        } else {
            (&[(old_state, false)][..], old_state)
        };
        let place = Place::of(rows, &gone).or_higher(earlier);
        let (replaced, rewritten) = replacements(olds, new_state, &gone, others, place);
        self.selected_hashes.extend(replaced);
        if self.merge_picks_unsaved() {
            // The merge tool stays on screen with its picks, over whatever is selected.
            return;
        }
        match self.selected_hashes.len() {
            0 => {
                self.commit_detail = None;
                self.multi_commit_detail = None;
                self.graph_state.last_clicked_hash = None;
            }
            1 => {
                let hash = self
                    .selected_hashes
                    .iter()
                    .next()
                    .cloned()
                    .unwrap_or_default();
                self.graph_state.last_clicked_hash = Some(hash.clone());
                self.select_commit_in_graph(hash);
            }
            // What is left of a multi-selection is shown on its own.
            _ => self.update_commit_selection_details(),
        }
        self.follow_from.place = (!rewritten).then(|| (self.selected_hashes.clone(), place));
    }

    /// Whether what a refresh reads now can be the middle of an operation that writes to the
    /// repository shown: a job or a Git action of CtrlGit, or a rebase, also one of a terminal.
    fn read_in_the_middle(&self, operation: Option<&str>) -> bool {
        operation == Some("rebase") || self.job_running()
    }

    /// Whether a job or a Git action of CtrlGit writes to the repository shown, or waits to.
    fn job_running(&self) -> bool {
        self.git_action_running() || self.repo_work.pending_in(&self.repo_root) > 0
    }

    /// The place kept for the selection is of one job, not of the hours a rebase can stay
    /// stopped: two deletions made meanwhile are two actions.
    fn forget_place_of_ended_job(&mut self) {
        if !self.job_running() {
            self.follow_from.place = None;
        }
    }

    /// Before a working-tree read is applied over the state shown: a commit can have emptied
    /// the list of changes in a read that found `HEAD` still where it was.
    pub(super) fn note_working_read(&mut self, operation: Option<&str>) {
        self.forget_place_of_ended_job();
        if self.read_in_the_middle(operation) {
            self.follow_from.had_changes |= self.repo_state.as_ref().is_some_and(|r| r.changes > 0);
        } else {
            self.forget_follow_from();
        }
    }

    /// A read that found nothing new since the last complete one, which may have been in the
    /// middle of a commit but after git was done: what that one left to this is done here.
    pub(super) fn select_head_once_saved(&mut self, saved: bool) {
        let Some(repo) = self.repo_state.as_ref() else {
            return;
        };
        let ready = saved
            && !self.read_in_the_middle(repo.operation.as_deref())
            && repo.changes == 0
            && repo.operation.is_none()
            && self.inspector_state.conflict_editor.is_none()
            && self.selected_hashes.len() == 1
            && self.selected_hashes.contains("WORKTREE");
        if ready && let Some(head) = repo.head.clone() {
            self.select_commit_in_graph(head);
        }
    }

    /// Takes the state a complete read replaced, `before`: kept to follow the selection from
    /// while the operation that writes goes on, and let go with what was kept once it ended.
    pub(super) fn keep_or_free_replaced(&mut self, before: Option<RepoState>) {
        self.forget_place_of_ended_job();
        let operation = self.repo_state.as_ref().and_then(|r| r.operation.clone());
        if !self.read_in_the_middle(operation.as_deref()) {
            self.forget_follow_from();
            crate::worker::free_on_thread(before);
            return;
        }
        let Some(mut before) = before else {
            return;
        };
        self.follow_from.had_changes |= before.changes > 0;
        if self.follow_from.rows.is_some() {
            crate::worker::free_on_thread(before);
            return;
        }
        let deepest = before
            .rows
            .iter()
            .rposition(|row| self.selected_hashes.contains(&row.hash))
            .map_or(0, |at| at + 1);
        self.follow_from.rows = Some(RepoState {
            rows: before.rows.first_ones(deepest + FOLLOWED_ROWS),
            stashes: std::mem::take(&mut before.stashes),
            head: before.head.take(),
            filter: before.filter.take(),
            ..RepoState::default()
        });
        self.follow_from.selected = self.selected_hashes.clone();
        // The rest is freed on a thread: up to 90 ms on 280 000 rows.
        crate::worker::free_on_thread(before);
    }

    /// Nothing writes any more, or another repository is shown.
    pub(super) fn forget_follow_from(&mut self) {
        let kept = std::mem::take(&mut self.follow_from);
        if kept.rows.is_some() {
            crate::worker::free_on_thread(kept);
        }
    }

    /// Hides the tag in the graph, or shows it again, also while all tags are hidden: then it
    /// is listed as shown instead.
    pub(super) fn toggle_mute_tag(&mut self, tag: String) {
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
    pub(super) fn toggle_mute_stash(&mut self, hash: String, name: &str) {
        let listed = !self.muted_stashes.remove(&hash) && self.muted_stashes.insert(hash);
        if self.hide_stashes != listed {
            self.set_status(format!("Hiding stash '{name}' from graph"));
        } else {
            self.set_status(format!("Showing stash '{name}' in graph"));
        }
        self.sidebar_state.muted_stashes = self.muted_stashes.clone();
        self.refresh_state();
    }

    /// *Refresh*, asked by the user: what can't be read is said again, though the note was dismissed,
    /// and every commit is read again from the repository, the history moved or not.
    pub(crate) fn refresh_asked(&mut self) {
        self.unread_note_dismissed = None;
        self.reads_from_nothing.asked += 1;
        self.graph_funnel.search_again = self.graph_filter_active();
        self.refresh_state();
    }

    pub fn refresh_state(&mut self) {
        self.refresh_state_with_status(true);
    }

    pub(super) fn refresh_state_with_status(&mut self, announce: bool) {
        self.start_refresh(announce, true);
        if self.sidebar_state.forge_provider != ctrlgit_core::ForgeProvider::None {
            self.auto_load_pull_requests();
        }
    }

    /// Cheap refresh for timers, the file watcher and focus changes: rebuilds history only
    /// when refs moved, otherwise just re-reads the working tree.
    pub fn refresh_incremental(&mut self) {
        self.start_refresh(false, false);
    }

    /// Reads the repository as when it is opened, for the *Performance Report* to time it.
    pub(super) fn start_whole_read(&mut self) {
        self.reads_from_nothing.asked += 1;
        self.reads_from_nothing.as_opened = self.reads_from_nothing.asked;
        self.start_refresh(false, true);
    }

    pub(super) fn start_refresh(&mut self, announce: bool, full: bool) {
        if self.repo_root.is_empty() || self.waits_for_trust() {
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
        self.refresh_started_at = Instant::now();
        self.refresh_epoch += 1;
        let epoch = self.refresh_epoch;
        let root = self.repo_root.clone();
        let limit = self.commit_limit;
        self.refresh_limit = limit;
        let config = self.config.clone();
        let tx = self.refresh_tx.clone();
        let mut cursor = if full {
            None
        } else {
            self.refresh_cursor.clone()
        };
        if let Some(cursor) = cursor.as_mut()
            && std::mem::take(&mut self.read_submodules_next)
        {
            cursor.read_submodules_next_time();
        }

        let scope = self.solo_scope();
        let filter = self.history_filter();
        // The commit whose details are shown: whether it is on HEAD's branch is found again
        // for the rows this refresh reads, on its thread.
        let shown = self
            .commit_detail
            .as_ref()
            .map(|detail| detail.hash.clone());
        // The same for the graph search's hits.
        let search = self.graph_search_query();
        self.reads_from_nothing.under_way = self.reads_from_nothing.asked;
        let at_hand = match self.reads_from_nothing.is_due() {
            true => Shown::default(),
            false => self.commits_at_hand(),
        };
        let put_aside = self.graph_funnel.aside.as_ref();
        let put_aside = put_aside.map_or_else(Rows::default, |graph| graph.rows.clone());
        let from_the_disk = self.reads_from_nothing.empties_what_is_kept();
        // An open is of the first rows, wherever the view is.
        let in_view = match self.reads_from_nothing.is_an_open() {
            true => InView::default(),
            false => self.commits_in_view(filter.as_ref(), scope.as_ref()),
        };
        let drawn = self
            .repo_state
            .as_ref()
            .filter(|repo| self.graph_state.rows_index(repo).is_some())
            .map(|repo| (LayoutInputs::of(repo), repo.mailmap.stamp()));

        std::thread::Builder::new()
            .name("ctrlgit-bg-refresh".into())
            .spawn(move || {
                let asked = AskedOfTheRefresh {
                    limit,
                    filter,
                    scope,
                    config,
                    cursor,
                    shown,
                    search,
                    at_hand,
                    drawn,
                    put_aside,
                    from_the_disk,
                    in_view,
                };
                let (res, ahead) = asked.read(&root);
                let _ = tx.send((epoch, root, res, announce, ahead));
            })
            .ok();
    }

    /// Where the view is, when it is scrolled down, and where it is going. Nowhere for another view than
    /// the one shown, whose commits are not to be looked for in it.
    pub(super) fn commits_in_view(&self, filter: Option<&Filter>, scope: Option<&Scope>) -> InView {
        let of_the_same_graph = |repo: &&RepoState| {
            !super::found::shows_the_found(repo)
                && repo.first_parent == self.first_parent_history()
                && ctrlgit_core::repo::shows_what_is_asked(repo, filter, scope)
        };
        let Some(repo) = self.repo_state.as_ref().filter(of_the_same_graph) else {
            return InView::default();
        };
        InView {
            rows: repo.rows.clone(),
            places: self.graph_state.places_kept(repo),
        }
    }

    /// Whether the graph goes on with the very rows and lines it has: `read` is of the history they
    /// are of, and nothing the lines depend on changed, but for the row of the changes, which the graph
    /// follows by itself. They can have a page more by now.
    pub(super) fn keeps_the_graph(&self, read: &RepoState, ahead: &RefreshAhead) -> bool {
        let shown = self.repo_state.as_ref();
        ahead.same_rows
            && shown.is_some_and(|shown| {
                shown.rows.same_history(&read.rows)
                    && LayoutInputs::of(shown).same_but_for_the_changes(&LayoutInputs::of(read))
            })
    }

    /// The history moved while the user scrolled: the view is over commits the refresh did not look for,
    /// and `new` ends before them. They are looked for by another read, one: where the user goes on
    /// scrolling the graph is shown all the same.
    pub(super) fn reads_again_for_the_view(
        &mut self,
        new: &RepoState,
        ahead: &RefreshAhead,
    ) -> bool {
        let read_again = std::mem::take(&mut self.graph_state.read_again_for_the_view);
        let Some(shown) = self.repo_state.as_ref() else {
            return false;
        };
        let moved = !self.reads_from_nothing.is_an_open()
            && !shown.rows.same_history(&new.rows)
            && new.unread(RepoPart::History).is_none()
            && ctrlgit_core::repo::same_graph(shown, new)
            && !super::found::shows_the_found(new);
        // Without a layout there is no index either: it is shown as it is.
        let index = ahead.layout.as_ref().filter(|layout| layout.is_of(new));
        let Some(index) = index.filter(|_| moved && !read_again && !ahead.same_rows) else {
            return false;
        };
        let row_of = |hash: &str| index.hash_to_idx.get(hash).copied();
        let state = &mut self.graph_state;
        state.read_again_for_the_view = !state.can_be_held(shown, new, &ahead.looked_for, row_of);
        state.read_again_for_the_view
    }

    /// The history moved: the commits in view stay where they are in it, under the ones that come.
    pub(super) fn hold_the_view(
        &mut self,
        new: &RepoState,
        layout: Option<&crate::graph::full_layout::FullLayout>,
    ) {
        let Some(shown) = self.repo_state.as_ref() else {
            return;
        };
        #[cfg(test)]
        if crate::graph_faults::has(crate::graph_faults::Fault::ViewPushed) {
            return;
        }
        let same_view =
            ctrlgit_core::repo::same_graph(shown, new) && !super::found::shows_the_found(new);
        if !same_view {
            return;
        }
        // Laid out by the refresh's thread, but for a layout that failed.
        let made;
        let index = match layout.filter(|layout| layout.is_of(new)) {
            Some(layout) => &layout.hash_to_idx,
            None => {
                made = FullLayout::index_of(&new.rows);
                &made
            }
        };
        // On its way to a commit chosen since this was asked, which is past the rows read: gone to as one
        // that is not loaded.
        let chosen = self.selected_hashes.iter().next();
        let past_the_rows = |hash: &&String| {
            self.graph_state.target_scroll_y.is_some()
                && self.selected_hashes.len() == 1
                && new.has_more
                && !index.contains_key(*hash)
                && shown.rows.iter().any(|row| row.hash == **hash)
        };
        if let Some(hash) = chosen.filter(past_the_rows) {
            self.graph_place.once_shown = Some(hash.clone());
        }
        // As the rows are to be drawn: the changes may have been unread, and kept since.
        let wip = match layout.filter(|layout| layout.is_of(new)) {
            Some(layout) => layout.inputs.has_wip,
            None => crate::graph::full_layout::has_wip(new),
        };
        self.graph_state
            .hold_the_view(shown, (new, wip), |hash| index.get(hash).copied());
    }

    /// The commits of the graph, for a refresh not to read them again: those a search has put aside
    /// too. A copy costs the same however many they are.
    fn commits_at_hand(&self) -> Shown {
        let Some(repo) = (self.repo_state.as_ref()).filter(|repo| repo.root == self.repo_root)
        else {
            return Shown::default();
        };
        if super::found::shows_the_found(repo) {
            let aside = self.graph_funnel.aside.as_ref();
            return aside.map_or_else(Shown::default, |graph| Shown {
                rows: graph.rows.clone(),
                has_more: graph.has_more,
                history: graph.history.clone(),
            });
        }
        Shown {
            rows: repo.rows.clone(),
            has_more: repo.has_more,
            history: repo.history.clone(),
        }
    }

    /// Loads `count` more commits into the graph: the history continues where its rows end,
    /// on a background thread, and the page is appended to them. Rows that can only be read
    /// again whole (a history that moved) are, with the larger limit. The
    /// thread also lays the page's lanes out, from where the graph's stand after the last row
    /// ([`lay_out_page`]).
    pub(super) fn load_more_commits(&mut self, count: usize) {
        let busy = self.more_commits_epoch == Some(self.graph_rows_epoch);
        let Some(repo) = self.repo_state.as_mut() else {
            return;
        };
        if !repo.has_more || count == 0 || self.last_read_failed {
            return;
        }
        if super::found::shows_the_found(repo) {
            self.next_page_of_the_found(count);
            return;
        }
        let cursor = if self.is_refreshing || busy {
            None
        } else {
            repo.history.take()
        };
        #[cfg(test)]
        crate::test_trace::note_with_callers(
            "graph",
            format!(
                "{count} more commits asked, {} (rows {}, commit limit {}, refreshing {}, page \
                 in flight {busy}), why: {}",
                if cursor.is_some() {
                    "a page appended"
                } else {
                    "the history read again"
                },
                repo.rows.len(),
                self.commit_limit,
                self.is_refreshing,
                crate::test_trace::take_reason().unwrap_or_else(|| "not the graph".into()),
            ),
        );
        let Some(cursor) = cursor else {
            // From the rows there are: they can be more than the limit, when a commit dated long
            // before its parent brought others with it.
            self.commit_limit = self.commit_limit.max(repo.rows.len()) + count;
            self.refresh_state();
            return;
        };
        let start = self.graph_state.page_start(repo);
        let root = self.repo_root.clone();
        let epoch = self.graph_rows_epoch;
        let tx = self.more_commits_tx.clone();
        self.more_commits_epoch = Some(epoch);
        std::thread::Builder::new()
            .name("ctrlgit-bg-history".into())
            .spawn(move || {
                // A panic is said, and the rows are read again whole, as for a page that
                // cannot be appended (QA43): never a page asked for and never answered.
                let read = repo_work::run_caught(|| {
                    #[cfg(test)]
                    if PANIC_READING_A_HISTORY_PAGE.load(std::sync::atomic::Ordering::Relaxed) {
                        panic!("a bug in the history page");
                    }
                    let page = load_more_history(&root, cursor, count);
                    let layout = lay_out_page(&page, start);
                    (page, layout)
                });
                let _ = tx.send((root, epoch, count, read));
            })
            .ok();
    }

    /// Appends a page of commits loaded by [`Self::load_more_commits`] to the rows it continues.
    pub(super) fn apply_more_commits(&mut self, ctx: &egui::Context) {
        while let Ok((root, epoch, count, read)) = self.more_commits_rx.try_recv() {
            if self.more_commits_epoch == Some(epoch) {
                self.more_commits_epoch = None;
            }
            let late = root != self.repo_root || epoch != self.graph_rows_epoch;
            #[cfg(test)]
            let late = late && !crate::graph_faults::has(crate::graph_faults::Fault::LatePage);
            if late {
                #[cfg(test)]
                crate::test_trace::note(
                    "graph",
                    format!(
                        "page of rows epoch {epoch} dropped (epoch now {})",
                        self.graph_rows_epoch
                    ),
                );
                continue; // the rows were read again meanwhile, with a cursor of their own
            }
            let (page, layout, failed) = match read {
                Ok((page, layout)) => (page, layout, None),
                Err(error) => (HistoryPage::Reload, None, Some(error)),
            };
            let Some(repo) = self.repo_state.as_mut() else {
                continue;
            };
            match page {
                HistoryPage::More {
                    rows,
                    has_more,
                    cursor,
                    cut_short,
                } => {
                    let searched = repo.rows.len();
                    repo.rows.append(rows);
                    let loaded = repo.rows.len();
                    #[cfg(test)]
                    crate::test_trace::note(
                        "graph",
                        format!("page appended: {searched} rows, now {loaded}, more {has_more}"),
                    );
                    // Laid out on the thread that read the page: taken when these rows are
                    // drawn, instead of laying them out on this one.
                    self.graph_state.page_ahead = layout;
                    repo.has_more = has_more;
                    repo.history = cursor;
                    if let Some(unread) = cut_short {
                        repo.rows.cut_short();
                        repo.unread.retain(|known| known.part != RepoPart::History);
                        repo.unread.push(unread);
                    }
                    // At the end of the history the limit stays past the last row, so a commit
                    // made later does not push the oldest one out. A page holds more than the
                    // rows asked for when a child and its parent would otherwise be in two
                    // pages: the limit is at least the rows loaded, what a full read of them reads.
                    self.commit_limit = (self.commit_limit + count).max(loaded);
                    let appended_to = self.graph_rows_epoch;
                    self.graph_rows_epoch = self.graph_rows_epoch.wrapping_add(1);
                    self.inspector_state
                        .rows_appended(appended_to, self.graph_rows_epoch);
                    self.graph_search_rows_appended(appended_to, self.graph_rows_epoch, searched);
                }
                HistoryPage::Reload => {
                    #[cfg(test)]
                    crate::test_trace::note(
                        "graph",
                        format!(
                            "page not appended, the history read again with {} more (commit \
                             limit {}): {}",
                            count,
                            self.commit_limit + count,
                            failed.as_deref().unwrap_or("the rows cannot be continued")
                        ),
                    );
                    self.commit_limit = self.commit_limit.max(repo.rows.len()) + count;
                    self.refresh_state();
                    if let Some(error) = failed {
                        // Said once the rows are read again, instead of *Repository refreshed*.
                        self.status_after_refresh = Some(AfterRead {
                            message: format!("Loading more commits failed: {error}"),
                            root: self.repo_root.clone(),
                            named: false,
                        });
                    }
                }
            }
            self.settle_the_jump();
            ctx.request_repaint();
        }
    }

    /// What the graph walks for the solo setting: the soloed branch and its counterpart, as
    /// known from the loaded refs.
    pub(super) fn solo_scope(&self) -> Option<Scope> {
        if let Some(commit) = self.graph_place.from.clone() {
            return Some(Scope::From { commit });
        }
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
    pub(super) fn set_solo(&mut self, full_ref: Option<String>) {
        // From the solo of a branch that can't be read another may be shown: only its history is unread.
        let needs: &[RepoPart] = match self.solo_ref.is_some() {
            true => &[RepoPart::Commit, RepoPart::Branches],
            false => &[RepoPart::History],
        };
        if full_ref.is_some() && self.refused_unread(needs) {
            return;
        }
        // Asked for what a branch has, not for what comes before one commit.
        self.leave_the_graph_from_a_commit();
        self.solo_ref = full_ref;
        self.refresh_state();
    }

    /// Starts a background `git fetch --all --prune` when the configured interval elapsed.
    pub(super) fn maybe_start_auto_fetch(&mut self, ctx: &egui::Context) {
        let minutes = self.config.auto_fetch_interval_minutes;
        // Not while the Performance Report measures, as the periodic refresh: a fetch writes
        // the remote branches the report promises to leave alone, and its processes would be in
        // the times it takes (the release review of 0.31, I2). Due, it starts when the report
        // ends.
        if minutes == 0
            || self.auto_fetch_running.is_some()
            || self.perf_report.is_some()
            || self.git_action_running()
            || Instant::now() < self.next_auto_fetch
            || !self
                .repo_state
                .as_ref()
                .is_some_and(|repo| !repo.remotes.is_empty())
        {
            return;
        }

        self.auto_fetch_running = Some(self.repo_root.clone());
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
            self.auto_fetch_running = None;
        }
    }

    pub(super) fn refresh_selected_working_diff(&mut self, repo: &RepoState) -> Option<String> {
        if let Some(opening) = self.conflict_opening.as_mut() {
            opening.refreshed = true;
        }
        // The open file is no longer conflicted (operation aborted or skipped, here or from a
        // terminal): there is nothing left to merge, so the editor closes back to the graph.
        if let Some(editor) = self.inspector_state.conflict_editor.as_ref() {
            let path = editor.path.clone();
            // Another conflict is being read in its place: looked at once that ends.
            if self.conflict_opening.is_some() {
                return None;
            }
            // Read while a skip or a continue runs, between its reset and its next stop: the
            // file may be in conflict again in a moment. Decided once the action is done.
            // This repository's only: a job of another one never ends here, nor asks for this
            // read again (0.34 plan, phase 2c).
            if self.git_action_running() || self.repo_work.pending_in(&self.repo_root) > 0 {
                return None;
            }
            if !repo.working.conflicts.iter().any(|file| file.path == path) {
                self.inspector_state.conflict_editor = None;
                self.inspector_state.conflict_editor_step = None;
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
                return None;
            }
            // Still in conflict, at another step (a commit skipped, or continued, that stops on
            // this file again): the conflict shown was the step before's, its picks with it.
            let step = super::conflicts::operation_step_of(repo);
            // Opened as git stopped, before this read: the conflict shown is this one. Opened
            // with no operation (a stash applied in conflict), one begun since on the same file
            // (a merge, a patch, after a reset in a terminal) is another conflict.
            let opened_at_the_stop = self.inspector_state.conflict_editor_step.as_deref()
                == Some(super::conflicts::STEP_READ_NEXT);
            match &self.inspector_state.conflict_editor_step {
                _ if opened_at_the_stop => self.inspector_state.conflict_editor_step = step,
                None if step.is_none() => {}
                shown if step.as_ref() != shown.as_ref() => {
                    self.inspector_state.conflict_editor_step = step.clone();
                    self.open_in_merge_tool_at(
                        ConflictWanted::File(path),
                        OpeningAs {
                            keep_tab: true,
                            replaces: true,
                            ..Default::default()
                        },
                        step,
                    );
                }
                _ => {}
            }
            return None;
        }
        if !self.inspector_state.is_working_tree {
            return None;
        }

        let selected = self.inspector_state.selected_file.as_ref()?;
        // Only marked, while the file view shows the file in place of its diff (a Markdown
        // preview opened from it, Previous / Next File there): no diff is read over it.
        if self.inspector_state.diff_content.is_none() && self.editor_file_path.is_some() {
            return None;
        }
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
        // A repository of its own has no diff, only its panel (read from the state given: the
        // app's may be taken out while this runs).
        if !is_staged && repo.working.is_nested_repository(&file.path) {
            self.diff_loading = false;
            self.diff_error = None;
            self.inspector_state.diff_content = Some("".into());
            return None;
        }
        // The current diff stays visible and is replaced when the new one arrives.
        self.request_file_diff(source, &file, false);
        None
    }

    /// `message`, said again once the repository shown is read (`status_after_refresh`).
    pub(super) fn after_read(&self, message: impl Into<String>) -> AfterRead {
        AfterRead {
            message: message.into(),
            root: self.repo_root.clone(),
            named: false,
        }
    }

    /// The sentence on screen, said again once the repository shown is read, named as it was:
    /// one about another repository (said by [`Self::say_from_elsewhere`]) is never said again
    /// as this one's.
    pub(super) fn screen_after_read(&self) -> Option<AfterRead> {
        let (message, _) = self.status_message.as_ref()?;
        Some(AfterRead {
            message: message.clone(),
            root: self.repo_root.clone(),
            named: self.status_about != self.repo_root,
        })
    }

    pub(super) fn refresh_after_git_action(&mut self) {
        // A pull, a stash, a checkout may bring back what a Stage or Discard took away: the
        // check of those would be a false alarm.
        self.expectations.clear();
        self.expectations_due = false;
        if self.status_after_refresh.is_none() {
            self.status_after_refresh = self.screen_after_read();
        }
        self.drop_refresh_in_flight();
        self.refresh_state();
    }

    /// Ignores the answer of a refresh still running: it may have read the repository before
    /// git finished, and would undo what is shown now (a merge tool just opened on a conflict
    /// that refresh does not list closes, for the next refresh to open it again).
    pub(super) fn drop_refresh_in_flight(&mut self) {
        self.refresh_epoch = self.refresh_epoch.wrapping_add(1);
        self.is_refreshing = false;
    }
}

/// What a refresh reads, on its thread ([`Self::read`]).
pub(super) struct AskedOfTheRefresh {
    pub limit: usize,
    pub filter: Option<Filter>,
    pub scope: Option<Scope>,
    pub config: CtrlGitConfig,
    pub cursor: Option<RefreshCursor>,
    /// The commit whose details are shown, and what *Find* looks for ([`read_ahead`]).
    pub shown: Option<String>,
    pub search: Option<String>,
    /// What need not be read again, and what the graph was drawn from, with the `.mailmap` its search
    /// goes by, when all of it was.
    pub at_hand: Shown,
    pub drawn: Option<(LayoutInputs, u64)>,
    /// The graph's rows while the commits of a search are in their place: shown again if the history can't
    /// be read as it closes ([`CtrlGitApp::put_the_graph_back`]).
    pub put_aside: Rows,
    /// The first read since the user asked for one: from the disk, not from what was read of it before.
    pub from_the_disk: bool,
    /// Where the view is and where it is going: as many rows are read as it takes to be there.
    pub in_view: InView,
}

/// The rows the view was over when a refresh was asked for, and the places in them it goes on from.
#[derive(Default)]
pub(super) struct InView {
    pub rows: Rows,
    pub places: Vec<PlaceKept>,
}

/// One of them, looked for in the rows read.
struct PlaceSought<'a> {
    /// How far under the place each of its commits is.
    commits: HashMap<&'a str, usize>,
    place: PlaceKept,
    /// The first of them that is there: how far under the place it was, and its row.
    found: Option<(usize, usize)>,
}

impl<'a> PlaceSought<'a> {
    fn of(in_view: &'a InView) -> Vec<Self> {
        let sought = |place: &PlaceKept| {
            let below = in_view.rows.iter().skip(place.row).take(HELD_BY);
            let commits = below.enumerate().map(|(past, row)| (&*row.hash, past));
            Self {
                commits: commits.collect(),
                place: *place,
                found: None,
            }
        };
        in_view.places.iter().map(sought).collect()
    }

    /// Looks for it in `rows`, the first of them being the row `at`.
    fn look_in(&mut self, rows: &[Arc<Row>], at: usize) {
        for (row, commit) in rows.iter().enumerate() {
            if matches!(self.found, Some((0, _))) {
                return;
            }
            if let Some(&past) = self.commits.get(&*commit.hash)
                && self.found.is_none_or(|(before, _)| past < before)
            {
                self.found = Some((past, at + row));
            }
        }
    }

    /// Whether the view can be there over `now`, with rows down to its lower edge.
    fn is_in(&self, now: &Shown) -> bool {
        self.found
            .is_some_and(|(past, row)| !now.has_more || self.place.fits(past, row, now.rows.len()))
    }
}

/// How many rows more the whole reads of [`reach_the_view`] bring, one after the other: each is a refresh
/// of its own, and git goes through the history for it.
const WHOLE_READS_FOR_THE_VIEW: [usize; 2] = [MORE_COMMITS_PAGE, 20 * MORE_COMMITS_PAGE];

/// More commits came than there were rows under the view: those it is on are past the rows read, or too
/// near their end for the view to be there, and it would be left over others. The next ones are read
/// until it can, as far as the graph goes to a commit chosen ([`super::graph_jump::reached_rows`]); rows
/// that bring it to no place are not kept. `whole` reads that many rows from the start, over the commits
/// it is given, where a page can't be put after them. Whether there are more than were asked for.
pub(super) fn reach_the_view(
    root: &str,
    (state, cursor): (&mut RepoState, &mut RefreshCursor),
    in_view: &InView,
    whole: &dyn Fn(usize, &Shown) -> Option<(RefreshOutcome, RefreshCursor)>,
) -> bool {
    let still = state.rows.same_history(&in_view.rows) && state.rows.len() >= in_view.rows.len();
    if in_view.places.is_empty() || still || super::found::shows_the_found(state) {
        return false;
    }
    let mut places = PlaceSought::of(in_view);
    let mut look = |rows: &[Arc<Row>], at: usize, now: &Shown| {
        for place in &mut places {
            if at == 0 {
                place.found = None;
            }
            place.look_in(rows, at);
        }
        places.iter().filter(|place| place.is_in(now)).count()
    };
    let mut now = Shown {
        rows: state.rows.clone(),
        has_more: state.has_more,
        history: state.history.clone(),
    };
    let first_read = now.rows.len();
    let most = first_read + super::graph_jump::reached_rows();
    let mut there = look(&state.rows, 0, &now);
    // The whole read `now` goes on from, and both as they were when a place was last found: the other
    // one may be of commits that are gone.
    let mut again: Option<Rc<(RepoState, RefreshCursor)>> = None;
    let mut kept = None;
    let mut whole_reads = 0;
    while there < in_view.places.len() && now.has_more && now.rows.len() < most {
        let Some(from) = now.history.take() else {
            break;
        };
        let had = now.rows.len();
        // Twice what was read on, not twice the rows: a few are missing most of the times.
        let more = (had - first_read).max(MORE_COMMITS_PAGE).min(most - had);
        let found = match load_more_history(root, from.clone(), more) {
            HistoryPage::More {
                rows,
                has_more,
                cursor,
                cut_short: None,
            } => {
                (now.has_more, now.history) = (has_more, cursor);
                now.rows.append(rows);
                look(&now.rows[had..], had, &now)
            }
            HistoryPage::More { .. } => break,
            // The references that keep moving would have it read whole without end.
            HistoryPage::Reload if whole_reads == WHOLE_READS_FOR_THE_VIEW.len() => break,
            HistoryPage::Reload => {
                now.history = Some(from);
                let more = WHOLE_READS_FOR_THE_VIEW[whole_reads].min(most - had);
                whole_reads += 1;
                let Some((RefreshOutcome::Full(read), read_at)) = whole(had + more, &now) else {
                    break;
                };
                if read.unread(RepoPart::History).is_some() || read.rows.len() <= had {
                    break;
                }
                now = Shown {
                    rows: read.rows.clone(),
                    has_more: read.has_more,
                    history: read.history.clone(),
                };
                again = Some(Rc::new((*read, read_at)));
                look(&now.rows, 0, &now)
            }
        };
        if found > there {
            there = found;
            kept = Some((now.clone(), again.clone()));
        }
    }
    drop(again);
    let Some((now, again)) = kept else {
        return false;
    };
    if let Some(again) = again {
        (*state, *cursor) = Rc::try_unwrap(again).unwrap_or_else(|again| (*again).clone());
    }
    (state.rows, state.has_more, state.history) = (now.rows, now.has_more, now.history);
    true
}

/// The reads the user asked for (*Refresh*), which take nothing from the commits at hand: what is
/// damaged since would stay hidden. One is due until a full read begun after it was asked is shown.
#[derive(Default)]
pub struct ReadsFromNothing {
    asked: u64,
    under_way: u64,
    done: u64,
    /// The one of them that is an open timed by the *Performance Report*.
    as_opened: u64,
    /// The last one what was read before was let go for.
    emptied: u64,
}

impl ReadsFromNothing {
    fn is_due(&self) -> bool {
        self.asked > self.done
    }

    fn is_an_open(&self) -> bool {
        self.is_due() && self.as_opened == self.asked
    }

    /// Whether a read about to start is the first since one was asked. With a search on the graph's
    /// commits stay due until it is closed, and what the reads after this one keep is new.
    fn empties_what_is_kept(&mut self) -> bool {
        self.is_due() && std::mem::replace(&mut self.emptied, self.asked) != self.asked
    }

    /// The full read under way is shown.
    pub(super) fn read(&mut self) {
        self.done = self.under_way;
    }

    /// Another repository, read from nothing.
    pub(super) fn forget(&mut self) {
        self.done = self.asked;
        self.under_way = self.asked;
    }
}

impl AskedOfTheRefresh {
    #[cfg_attr(not(test), allow(unused_mut))]
    pub fn read(mut self, root: &str) -> (Option<(RefreshOutcome, RefreshCursor)>, RefreshAhead) {
        // A panic still answers (as a failed refresh): otherwise `is_refreshing` would stay set
        // and the app would never refresh again.
        let mut refused = None;
        if self.from_the_disk {
            ctrlgit_core::git::inproc::read_from_the_disk(root);
        }
        #[cfg(test)]
        crate::graph_faults::spoil_what_is_at_hand(&mut self.at_hand);
        let read = |limit: usize, cursor: Option<&RefreshCursor>, at_hand: &Shown| {
            refresh_what_is_shown(
                root,
                limit,
                self.filter.as_ref(),
                self.scope.as_ref(),
                &self.config,
                cursor,
                at_hand,
            )
        };
        let res = repo_work::run_caught(|| read(self.limit, self.cursor.as_ref(), &self.at_hand))
            .ok()
            .and_then(|read| match read {
                Ok(read) => Some(read),
                Err(ctrlgit_core::AppError::Refused(why)) => {
                    refused = Some(why);
                    None
                }
                Err(error) => {
                    refused = Some(format!("Failed to refresh repository: {error}"));
                    None
                }
            });
        let mut res = res;
        let reached_the_view = match &mut res {
            Some((RefreshOutcome::Full(state), cursor)) => repo_work::run_caught(|| {
                let whole = |limit: usize, at_hand: &Shown| read(limit, None, at_hand).ok();
                reach_the_view(root, (state, cursor), &self.in_view, &whole)
            })
            .unwrap_or(false),
            _ => false,
        };
        #[cfg(test)]
        let res = {
            crate::graph_faults::spoil_the_rows(&mut res, &self.at_hand, self.limit);
            res
        };
        let same_rows = match (&res, &self.drawn) {
            (Some((RefreshOutcome::Full(state), _)), Some((drawn, mailmap))) => {
                state.rows.same_history(&self.at_hand.rows)
                    && state.mailmap.stamp() == *mailmap
                    && drawn.same_but_for_the_changes(&LayoutInputs::of(state))
            }
            _ => false,
        };
        let mut ahead = match same_rows {
            true => RefreshAhead::default(),
            false => {
                let back = match &res {
                    Some((RefreshOutcome::Full(state), _))
                        if state.unread(RepoPart::History).is_some()
                            && !super::found::shows_the_found(state) =>
                    {
                        &self.put_aside
                    }
                    _ => &Rows::default(),
                };
                read_ahead(&res, back, self.shown.as_deref(), self.search.as_deref())
            }
        };
        ahead.same_rows = same_rows;
        ahead.reached_the_view = reached_the_view;
        ahead.looked_for = self.in_view.places.iter().map(|place| place.row).collect();
        ahead.refused = refused;
        (res, ahead)
    }
}

/// A page of commits appended to the graph laid out on the thread that read it, from `start`
/// (where the graph's lanes stood after its last row when the page was asked for): the canvas
/// takes this layout instead of laying the page out on the UI thread when it continues the
/// very lanes and rows it draws (10 ms a page of 500 deep in the Linux kernel's history).
/// With a page that brings the HEAD the working-tree row waits for, every row is laid out again
/// there. `None`, and the canvas lays out itself, when there is no page or no start, or laying it out
/// failed.
pub(super) fn lay_out_page(
    page: &HistoryPage,
    start: Option<crate::graph::full_layout::PageStart>,
) -> Option<crate::graph::full_layout::PageAhead> {
    let (HistoryPage::More { rows, .. }, Some(start)) = (page, start) else {
        return None;
    };
    repo_work::run_caught(|| start.lay_out(rows)).ok()
}

/// What the refresh's thread works out from a whole state read again, so that the frame that
/// shows it does not: on 300 000 rows of the Linux kernel, laying the graph out takes seconds
/// and finding whether a commit is on HEAD's branch 55-145 ms.
#[derive(Default)]
pub struct RefreshAhead {
    /// Why the repository could not be read, when CtrlGit itself refused to (its `.git` is gone).
    pub refused: Option<String>,
    /// The rows are those drawn, and nothing their lines depend on changed but the row of the changes:
    /// all that was made of them stays, and nothing is made again here.
    pub same_rows: bool,
    /// The rows of the places the commits in view were looked for from.
    pub looked_for: Vec<usize>,
    /// More rows than were asked for were read, for the commits in view to be among them: the next
    /// reads are of as many.
    pub reached_the_view: bool,
    /// The graph's rows laid out: the canvas takes this layout instead of laying out every row
    /// on the UI thread, and draws the old rows with theirs until it comes. `None`, and the
    /// canvas lays out itself, when the history was not read again or laying it out failed.
    pub layout: Option<crate::graph::full_layout::FullLayout>,
    /// (commit, HEAD, [`crate::branch_menu::is_ancestor`]'s answer) over the new rows, for the
    /// commit whose details were shown when the refresh started: the details panel's "on
    /// HEAD's branch" for those rows (`InspectorState::cached_on_head`), found in the rows
    /// reachable from HEAD that the layout carries ([`crate::graph::full_layout::FullLayout::head_reachable`]).
    /// `None` when no commit was shown, the panel would not ask (no branch checked out, no
    /// HEAD), or the walk failed: the panel then asks the graph, as for any other commit.
    pub on_head: Option<(String, String, Option<bool>)>,
    /// (query, hits) of the graph search among the new rows, for the query searched (open,
    /// funnel off) when the refresh started: what `update_graph_search` finds for them, 80-160
    /// ms on the UI thread on 120 000-285 000 kernel rows.
    pub search: Option<(String, Vec<String>)>,
}

/// [`RefreshAhead`] for what a refresh read, `back` the rows shown again in place of a history it could
/// not read, if any, `shown` the commit whose details are shown and `search` the graph search's query. The walk of HEAD's history and the search run
/// beside the layout, which takes longer, so the state comes no later.
pub(super) fn read_ahead(
    res: &Option<(RefreshOutcome, RefreshCursor)>,
    back: &Rows,
    shown: Option<&str>,
    search: Option<&str>,
) -> RefreshAhead {
    let Some((RefreshOutcome::Full(state), _)) = res else {
        return RefreshAhead::default();
    };
    let with_them;
    let state: &RepoState = match back.is_empty() {
        true => state,
        false => {
            with_them = RepoState {
                rows: back.clone(),
                ..(**state).clone()
            };
            &with_them
        }
    };
    // The rows' index first: the walk looks commits up in it while the rows are laid out,
    // instead of building a map of every row of its own beside the old and new rows.
    let index = repo_work::run_caught(|| FullLayout::index_of(&state.rows)).ok();
    let (laid_out, reachable, search) = std::thread::scope(|scope| {
        // The rows in HEAD's history, for the graph to tell whether any commit is.
        let walk = state
            .head
            .as_deref()
            .zip(index.as_ref())
            .and_then(|(head, index)| {
                std::thread::Builder::new()
                    .name("ctrlgit-bg-on-head".into())
                    .spawn_scoped(scope, move || {
                        repo_work::run_caught(|| {
                            crate::branch_menu::Reachable::new(&state.rows, head, |hash| {
                                index.get(hash).copied()
                            })
                        })
                        .ok()
                    })
                    .ok()
            });
        let found = search.and_then(|query| {
            std::thread::Builder::new()
                .name("ctrlgit-bg-search".into())
                .spawn_scoped(scope, move || {
                    let asked = CommitSearchQuery::parse(query);
                    let search =
                        || super::graph_search::search_rows(&asked, &state.rows, &state.mailmap);
                    repo_work::run_caught(search)
                        .ok()
                        .map(|hits| (query.to_string(), hits))
                })
                .ok()
        });
        let laid_out = repo_work::run_caught(|| FullLayout::without_index(state)).ok();
        (
            laid_out,
            walk.and_then(|walk| walk.join().ok().flatten()),
            found.and_then(|found| found.join().ok().flatten()),
        )
    });
    let on_head = shown
        .filter(|_| state.branch.is_some())
        .zip(state.head.as_deref())
        .zip(reachable.as_ref().zip(index.as_ref()))
        .and_then(|((hash, head), (reachable, index))| {
            let answer =
                reachable.is_ancestor(&state.rows, hash, |hash| index.get(hash).copied())?;
            Some((hash.to_string(), head.to_string(), answer))
        });
    let layout = laid_out.zip(index).map(|(mut layout, index)| {
        layout.hash_to_idx = index;
        layout.head_reachable = reachable;
        layout
    });
    RefreshAhead {
        refused: None,
        same_rows: false,
        looked_for: Vec::new(),
        reached_the_view: false,
        layout,
        on_head,
        search,
    }
}

/// The rows kept below the deepest commit selected in [`FollowFrom`]: they tell whether a commit
/// is gone or past the rows loaded ([`may_be_past_the_rows`]). A bound, as a rebase stopped at a
/// conflict can stay so for hours over hundreds of thousands of rows.
const FOLLOWED_ROWS: usize = 2_000;

/// The repository as it was shown before an operation that writes to it began, to follow the
/// selection from. A refresh does not wait for the operation: one that lands in the middle of a
/// rebase reads the commits twice, the replayed ones above the old, and one in the middle of a
/// commit can find the changes gone and `HEAD` not moved yet. Followed from those, the selection
/// after a drop fell one row lower.
#[derive(Default)]
pub(super) struct FollowFrom {
    /// The first rows, the stashes and `HEAD` of before; `None` while no read has landed since
    /// the operation began (the state shown is still that one) or when nothing writes.
    pub(super) rows: Option<RepoState>,
    /// What was selected then: of another selection, the place is the one in the rows shown.
    selected: HashSet<String>,
    /// Whether there were changes before, or in a read since.
    pub(super) had_changes: bool,
    /// Whether a complete read found them all saved while the operation still wrote.
    pub(super) saved: bool,
    /// Where the rows were that a read in the middle of a job took out of the selection, and what
    /// it left selected: stashes dropped together go one at a time, and the selection goes to the
    /// row in the place of the first, not of the last one read.
    place: Option<(HashSet<String>, Place)>,
}

/// Which of `hashes` are in `rows`, looked through once however many they are.
fn rows_among<'a>(rows: &[Arc<Row>], hashes: &'a HashSet<String>) -> HashSet<&'a str> {
    let mut found = HashSet::new();
    for row in rows {
        if found.len() == hashes.len() {
            break;
        }
        found.extend(hashes.get(&row.hash).map(String::as_str));
    }
    found
}

/// Where commits gone from the selection were: the first of their rows, and for the stashes the
/// first of their places in the list.
#[derive(Clone, Copy, Default)]
struct Place {
    row: Option<usize>,
    stash: Option<usize>,
}

impl Place {
    fn of(old: &RepoState, gone: &[String]) -> Self {
        let gone: HashSet<&str> = gone.iter().map(String::as_str).collect();
        let is_gone = |hash: &str| gone.contains(hash);
        Self {
            row: old.rows.iter().position(|row| is_gone(&row.hash)),
            stash: old.stashes.iter().position(|stash| is_gone(&stash.hash)),
        }
    }

    /// The higher of the two, in the rows and in the list.
    fn or_higher(self, other: Self) -> Self {
        let higher = |a: Option<usize>, b: Option<usize>| a.into_iter().chain(b).min();
        Self {
            row: higher(self.row, other.row),
            stash: higher(self.stash, other.stash),
        }
    }

    /// The row now there; for stashes the graph does not show, the stash now there in the list.
    /// `None` when there is none.
    fn taken_by(self, new: &RepoState) -> Option<String> {
        match (self.row, self.stash) {
            (Some(at), _) => new.rows.get(at).map(|row| row.hash.clone()),
            (None, Some(at)) => new.stashes.get(at).map(|stash| stash.hash.clone()),
            (None, None) => None,
        }
    }
}

/// Whether the commit `hash`, a row of `old` that `new`'s rows do not list, can still be past
/// the end of them: none of the rows that came after it in `old` is in `new`, as when commits
/// arrive on top and push the rows read down. One of them in `new` puts its place inside the
/// rows: it is gone (its branch deleted, reset away). `None` when `old` has nothing to tell by:
/// `hash` is not in its rows, or is its last one. `index` is `old`'s rows' (the graph's), when
/// it has one: the deepest row of `new` it knows tells at once.
fn may_be_past_the_rows(
    old: &RepoState,
    new: &RepoState,
    index: Option<&HashMap<String, usize>>,
    hash: &str,
) -> Option<bool> {
    let at = match index {
        Some(index) => *index.get(hash)?,
        None => old.rows.iter().position(|row| row.hash == hash)?,
    };
    let after = old.rows.get(at + 1..).filter(|after| !after.is_empty())?;
    let covered = match index {
        Some(index) => new
            .rows
            .iter()
            .rev()
            .find_map(|row| index.get(&row.hash))
            .is_some_and(|&deepest| deepest > at),
        None => {
            let later: HashSet<&str> = after.iter().map(|row| row.hash.as_str()).collect();
            new.rows.iter().any(|row| later.contains(row.hash.as_str()))
        }
    };
    Some(!covered)
}

/// What the selected commits `gone` from the rows of `olds` leave selected in `new`: each one
/// rewritten (reword, amend, rebase) in its new version, a commit they did not list with its
/// author, email and author date, the nearest to where it was. A new commit with the subject of
/// another commit gone from the rows is that one's new version, not this one's: after a drop of
/// commits made in the same second, the commits above them, replayed, are not taken for the
/// dropped ones (review 2026-11-25, B18). When none was rewritten and
/// nothing else stays selected (`others`), the row now in their `place`, as a file manager after
/// a deletion, or for a stash the graph does not show the stash now in its place in the list;
/// nothing when there is none. Also says whether one was rewritten. Runs only when the selection
/// vanished: the scans over the rows are no per-refresh cost.
fn replacements(
    olds: &[(&RepoState, bool)],
    new: &RepoState,
    gone: &[String],
    others: bool,
    place: Place,
) -> (Vec<String>, bool) {
    let found = new_versions(olds, new, gone);
    if !found.is_empty() {
        return (found, true);
    }
    let taken = if others { None } else { place.taken_by(new) };
    (taken.into_iter().collect(), false)
}

/// The new version in `new` of each commit of `gone` that was rewritten, as [`replacements`]
/// tells it, from the first of `olds` that does; with `true`, only one with the same subject.
fn new_versions(olds: &[(&RepoState, bool)], new: &RepoState, gone: &[String]) -> Vec<String> {
    let listed: HashSet<&str> = new.rows.iter().map(|row| row.hash.as_str()).collect();
    let vanished: Vec<Vec<&Row>> = olds
        .iter()
        .map(|(old, _)| {
            old.rows
                .iter()
                .filter(|row| !listed.contains(row.hash.as_str()))
                .map(|row| &**row)
                .collect()
        })
        .collect();
    let mut found: Vec<String> = Vec::new();
    for hash in gone {
        let version = olds
            .iter()
            .zip(&vanished)
            .find_map(|((old, same_subject), vanished)| {
                let position = |hash: &str| old.rows.iter().position(|row| row.hash == hash);
                let at = position(hash)?;
                let was = &old.rows[at];
                if old.stashes.iter().any(|stash| stash.hash == *hash) {
                    return None;
                }
                // Commits alike in everything the rows say keep their order.
                let alike = |row: &Row| {
                    (&row.subject, row.date, &row.author, &row.email)
                        == (&was.subject, was.date, &was.author, &was.email)
                };
                let before: Vec<&&Row> = vanished.iter().filter(|row| alike(row)).collect();
                let now: Vec<&Row> = new
                    .rows
                    .iter()
                    .filter(|row| alike(row) && position(&row.hash).is_none())
                    .map(|row| &**row)
                    .collect();
                if before.len() > 1
                    && before.len() == now.len()
                    && let Some(nth) = before.iter().position(|row| row.hash == *hash)
                {
                    return Some(now[nth].hash.clone());
                }
                new.rows
                    .iter()
                    .enumerate()
                    .filter(|(_, row)| {
                        row.date == was.date
                            && row.author == was.author
                            && row.email == was.email
                            && !found.contains(&row.hash)
                            && position(&row.hash).is_none()
                            && (row.subject == was.subject
                                || !same_subject
                                    && !vanished.iter().any(|other| {
                                        other.hash != was.hash
                                            && other.subject == row.subject
                                            && other.date == row.date
                                            && other.author == row.author
                                            && other.email == row.email
                                    }))
                    })
                    .min_by_key(|(index, row)| (row.subject != was.subject, index.abs_diff(at)))
                    .map(|(_, row)| row.hash.clone())
            });
        found.extend(version);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use ctrlgit_core::types::Row;

    /// What is selected when no read landed in the middle.
    fn replacements(
        old: &RepoState,
        new: &RepoState,
        gone: &[String],
        others: bool,
    ) -> Vec<String> {
        super::replacements(&[(old, false)], new, gone, others, Place::of(old, gone)).0
    }

    fn row(hash: &str, parents: &[&str]) -> Arc<Row> {
        Arc::new(Row {
            hash: hash.to_string(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            author: "".into(),
            email: "".into(),
            date: 0,
            subject: String::new(),
            description: String::new(),
            walked_at: Default::default(),
        })
    }

    /// Two commits of the same subject and second, the first replayed before a rebase stopped (it
    /// is among the rows shown then), the second after: each is followed to its own new version.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn graph_select_commit__two_commits_alike_are_followed_each_to_its_own_version() {
        let state = |hashes: &[&str]| RepoState {
            rows: hashes
                .iter()
                .map(|hash| {
                    Arc::new(Row {
                        date: i64::from(["onto", "later", "base"].contains(hash)),
                        ..(*row(hash, &[])).clone()
                    })
                })
                .collect(),
            ..RepoState::default()
        };
        let before = state(&["later", "second", "first", "base"]);
        let stopped = state(&["first2", "onto", "later", "second", "first", "base"]);
        let after = state(&["second2", "first2", "onto", "base"]);
        let gone = |hash: &str| vec![hash.to_string()];
        let followed =
            |hash: &str| new_versions(&[(&before, true), (&stopped, false)], &after, &gone(hash));
        assert_eq!(followed("first"), ["first2"]);
        assert_eq!(followed("second"), ["second2"]);
    }

    #[test]
    fn a_full_state_read_again_comes_with_whether_the_commit_shown_is_on_head() {
        // HEAD `c` on `b`, `d` a side branch off `a`, `x` past the rows read.
        let state = || RepoState {
            rows: vec![
                row("c", &["b"]),
                row("d", &["a"]),
                row("b", &["a", "x"]),
                Arc::new(Row {
                    subject: "a".to_string(),
                    ..(*row("a", &[])).clone()
                }),
            ]
            .into(),
            head: Some("c".into()),
            branch: Some("main".into()),
            ..RepoState::default()
        };
        let full = |state: RepoState| {
            Some((
                RefreshOutcome::Full(Box::new(state)),
                RefreshCursor::default(),
            ))
        };
        let res = full(state());
        for (shown, answer) in [("a", Some(true)), ("d", None), ("c", Some(true))] {
            let ahead = read_ahead(&res, &Rows::default(), Some(shown), None);
            let (hash, head, found) = ahead.on_head.as_ref().expect("walked");
            assert_eq!((hash.as_str(), head.as_str()), (shown, "c"));
            assert_eq!(*found, answer, "{shown}");
            // The rows in HEAD's history go with the layout, for the graph's answers.
            let reachable = ahead
                .layout
                .as_ref()
                .and_then(|l| l.head_reachable.as_ref());
            assert!(reachable.is_some_and(|r| r.is_from("c") && r.rows_walked() == 4));
            let Some((RefreshOutcome::Full(state), _)) = &res else {
                unreachable!()
            };
            assert_eq!(
                crate::branch_menu::is_ancestor(state, shown, "c"),
                answer,
                "what the details panel walks: {shown}"
            );
            assert!(ahead.layout.is_some(), "laid out too");
        }

        // The graph search's hits among the rows read again: what it finds searching them.
        let ahead = read_ahead(&res, &Rows::default(), None, Some("a"));
        assert_eq!(ahead.search, Some(("a".to_string(), vec!["a".to_string()])));
        let Some((RefreshOutcome::Full(read), _)) = &res else {
            unreachable!()
        };
        assert_eq!(
            super::super::graph_search::search_rows(
                &CommitSearchQuery::parse("a"),
                &read.rows,
                &read.mailmap
            ),
            ["a"]
        );

        // Nothing to walk: no commit shown, no branch (the panel does not ask), no HEAD, no
        // rows read again.
        assert_eq!(read_ahead(&res, &Rows::default(), None, None).on_head, None);
        let detached = full(RepoState {
            branch: None,
            ..state()
        });
        assert_eq!(
            read_ahead(&detached, &Rows::default(), Some("a"), None).on_head,
            None
        );
        let unborn = full(RepoState {
            head: None,
            ..state()
        });
        assert_eq!(
            read_ahead(&unborn, &Rows::default(), Some("a"), None).on_head,
            None
        );
        let unchanged = Some((RefreshOutcome::Unchanged, RefreshCursor::default()));
        let ahead = read_ahead(&unchanged, &Rows::default(), Some("a"), Some("a"));
        assert!(ahead.on_head.is_none() && ahead.layout.is_none() && ahead.search.is_none());
    }

    /// A selected commit gone from the rows: rewritten, its new version; otherwise the row now
    /// in its place, or none past the last row; a stash the graph does not show, the stash now
    /// in its place in the list (docs/reviews/PIANO_UI_2026-11-17.md, point 16).
    #[test]
    fn a_vanished_selection_goes_to_the_new_version_or_to_the_row_in_its_place() {
        let dated = |hash: &str, date: i64| {
            Arc::new(Row {
                author: "Ada".into(),
                email: "ada@example.invalid".into(),
                date,
                ..(*row(hash, &[])).clone()
            })
        };
        let stash = |hash: &str| ctrlgit_core::types::Stash {
            r#ref: String::new(),
            hash: hash.into(),
            parent_hash: None,
            snapshot_parents: Vec::new(),
            message: String::new(),
            date: 0,
        };
        let state = |rows: Vec<Arc<Row>>, stashes: Vec<&str>| RepoState {
            rows: rows.into(),
            stashes: stashes.into_iter().map(stash).collect(),
            ..RepoState::default()
        };
        let gone = |hashes: &[&str]| hashes.iter().map(|h| h.to_string()).collect::<Vec<_>>();
        let old = state(
            vec![
                dated("d", 4),
                dated("s", 9),
                dated("c", 3),
                dated("b", 2),
                dated("a", 1),
            ],
            vec!["s", "t"],
        );

        // `c` reworded: `c2` and `d2` replace `c` and `d`, the new `c2` is found by its author
        // and date wherever it went.
        let reworded = state(
            vec![
                dated("d2", 4),
                dated("s", 9),
                dated("b", 2),
                dated("c2", 3),
                dated("a", 1),
            ],
            vec!["s", "t"],
        );
        assert_eq!(replacements(&old, &reworded, &gone(&["c"]), false), ["c2"]);
        assert_eq!(
            replacements(&old, &reworded, &gone(&["c", "d"]), true),
            ["c2", "d2"]
        );

        // The stash `s` dropped: `c` took its row. Nothing rewritten while others stay
        // selected: nothing added.
        let dropped = state(
            vec![dated("d", 4), dated("c", 3), dated("b", 2), dated("a", 1)],
            vec!["t"],
        );
        assert_eq!(replacements(&old, &dropped, &gone(&["s"]), false), ["c"]);
        assert!(replacements(&old, &dropped, &gone(&["s"]), true).is_empty());

        // `d` and `c` reset away, together: the row where the first of them was.
        let reset = state(
            vec![dated("s", 9), dated("b", 2), dated("a", 1)],
            vec!["s", "t"],
        );
        assert_eq!(replacements(&old, &reset, &gone(&["c", "d"]), false), ["s"]);

        // The last row gone: none takes its place.
        let shorter = state(
            vec![dated("d", 4), dated("s", 9), dated("c", 3)],
            vec!["s", "t"],
        );
        assert!(replacements(&old, &shorter, &gone(&["b", "a"]), false).is_empty());

        // `t`, a stash the graph does not show, dropped: the stash after it in the list, none
        // when it was the last.
        let listed = state(old.rows.to_vec(), vec!["s", "u"]);
        assert_eq!(replacements(&old, &listed, &gone(&["t"]), false), ["u"]);
        let last = state(old.rows.to_vec(), vec!["s"]);
        assert!(replacements(&old, &last, &gone(&["t"]), false).is_empty());
    }

    /// Two stashes the graph does not show dropped together, a read landing between the two: the
    /// place in the list is the one of the first, as for the rows.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn graph_select_commit__a_place_kept_from_a_read_in_the_middle_wins_when_it_is_higher() {
        let state = |stashes: &[&str]| RepoState {
            rows: vec![row("b", &["a"]), row("a", &[])].into(),
            stashes: stashes
                .iter()
                .map(|hash| ctrlgit_core::types::Stash {
                    r#ref: String::new(),
                    hash: hash.to_string(),
                    parent_hash: None,
                    snapshot_parents: Vec::new(),
                    message: String::new(),
                    date: 0,
                })
                .collect(),
            ..RepoState::default()
        };
        let before = state(&["s", "t", "u", "v"]);
        let after = state(&["u", "v"]);
        let gone = |hash: &str| vec![hash.to_string()];
        let (first, second) = (
            Place::of(&before, &gone("s")),
            Place::of(&before, &gone("t")),
        );
        let taken =
            |place| super::replacements(&[(&before, false)], &after, &gone("t"), false, place).0;
        assert_eq!(taken(second), ["v"], "the place of the second alone");
        assert_eq!(taken(second.or_higher(first)), ["u"]);
        assert_eq!(taken(first.or_higher(second)), ["u"]);
        // A row counts before a place in the list.
        let row = Place::of(&before, &gone("a"));
        assert_eq!(taken(second.or_higher(row)), ["a"]);
    }

    /// Commits made in the same second (a script, a rebase): `e` and `c` dropped, `f` and `d`
    /// above them replayed as `f2` and `d2`. Those are the new versions of `f` and `d`, not of
    /// the commits dropped: the row now where the first one dropped was is selected, alone.
    /// A reword in the same second still finds its commit under its new subject.
    #[test]
    fn a_drop_of_commits_made_in_the_same_second_selects_the_row_in_their_place() {
        let at = |hash: &str, subject: &str| {
            Arc::new(Row {
                subject: subject.into(),
                date: 7,
                ..(*row(hash, &[])).clone()
            })
        };
        let state = |rows: Vec<Arc<Row>>| RepoState {
            rows: rows.into(),
            ..RepoState::default()
        };
        let gone = |hashes: &[&str]| hashes.iter().map(|h| h.to_string()).collect::<Vec<_>>();
        let old = state(vec![
            at("f", "sixth"),
            at("e", "fifth"),
            at("d", "fourth"),
            at("c", "third"),
            at("b", "second"),
        ]);
        let dropped = state(vec![
            at("f2", "sixth"),
            at("d2", "fourth"),
            at("b", "second"),
        ]);
        assert_eq!(
            replacements(&old, &dropped, &gone(&["e", "c"]), false),
            ["d2"]
        );
        assert!(replacements(&old, &dropped, &gone(&["e", "c"]), true).is_empty());

        // `d` reworded: `d2` under its new subject, `f2` the new `f`.
        let reworded = state(vec![
            at("f2", "sixth"),
            at("e2", "fifth"),
            at("d2", "fourth, said better"),
            at("c", "third"),
            at("b", "second"),
        ]);
        assert_eq!(replacements(&old, &reworded, &gone(&["d"]), false), ["d2"]);
        assert_eq!(
            replacements(&old, &reworded, &gone(&["f", "d"]), false),
            ["f2", "d2"]
        );
    }
}
