//! What is on screen about one repository, and what showing another one does with it (the
//! restructuring's leftovers, phase 1b: `docs/reviews/PIANO_RISTRUTTURAZIONE_RESIDUI.md`).
//!
//! Every window, menu and question about a repository closes when another repository is shown,
//! and the status bar names what asked something ([`CtrlGitApp::close_what_is_about_the_repository_left`]).
//! A window with the repository it is about says it through [`RepoWindow`]: its root, and what
//! the status bar says when a switch closes it.
//!
//! What keeps one from being forgotten: the switch names **every field** of [`CtrlGitApp`] in
//! one pattern without `..`, and so do [`SettingsState`](crate::settings::SettingsState) and
//! [`LargeRepo`](super::large_repo::LargeRepo), which hold windows of their own. A field added
//! to any of them does not compile until it is put among what a switch closes, or among the
//! rest with the reason it stays. The pattern costs nothing when it runs: it only borrows.
//!
//! What it does not see: the inside of the other states it names whole (the inspector, the
//! sidebar, the graph, the palette…) and what egui keeps in its memory. A question about the
//! repository added there goes in this registry by hand; a window of its own belongs in a
//! field of the app.

use super::code_search::CodeSearch;
use super::range_diff::RangeDiff;
use super::*;
use crate::modals::create_pull_request::{CreatePrPhase, CreatePullRequestWindow};
use crate::modals::sparse_checkout::SparseCheckoutWindow;

/// What the status bar says of a window a switch closed.
pub(super) enum Closed {
    /// It asked something, not answered: named in "Closed … unanswered: about …".
    Unanswered(String),
    /// What goes on after the close (a request already sent): a sentence of its own, said
    /// after the names.
    After(String),
    /// Nothing: its work was done.
    Silently,
}

/// A window of the app about one repository, kept in an `Option` of [`CtrlGitApp`] while open.
pub(super) trait RepoWindow {
    /// The repository it is about: the only one its actions run on.
    fn root(&self) -> &str;
    /// What the status bar says when showing another repository closes it.
    fn closed(&self) -> Closed;
}

impl RepoWindow for BranchDropMenu {
    fn root(&self) -> &str {
        &self.root
    }

    fn closed(&self) -> Closed {
        Closed::Unanswered(format!("the menu '{}' → '{}'", self.source, self.target))
    }
}

impl RepoWindow for CreatePullRequestWindow {
    fn root(&self) -> &str {
        &self.root
    }

    fn closed(&self) -> Closed {
        let title = format!("Create {}", self.item_name());
        let item = self.item_name().to_lowercase();
        match &self.phase {
            CreatePrPhase::Done(_) => Closed::Silently,
            CreatePrPhase::Editing => Closed::Unanswered(format!("'{title}'")),
            // Not unanswered: what was sent may still be done (review 2026-11-26, phase 9b's
            // counter-review).
            CreatePrPhase::Creating => Closed::After(format!(
                "{title} was closed while its request was on its way: the server may still \
                 create the {item}, so look for it there"
            )),
            CreatePrPhase::Publishing => Closed::After(format!(
                "{title} was closed: the push of '{}' goes on, but no {item} will be created",
                self.head.label()
            )),
        }
    }
}

impl RepoWindow for CodeSearch {
    fn root(&self) -> &str {
        &self.root
    }

    fn closed(&self) -> Closed {
        Closed::Unanswered("'Search Code'".to_string())
    }
}

impl RepoWindow for RangeDiff {
    fn root(&self) -> &str {
        &self.root
    }

    fn closed(&self) -> Closed {
        Closed::Unanswered("'Range-Diff'".to_string())
    }
}

impl RepoWindow for SparseCheckoutWindow {
    fn root(&self) -> &str {
        &self.root
    }

    fn closed(&self) -> Closed {
        Closed::Unanswered("'Sparse Checkout'".to_string())
    }
}

/// What a switch closed, in the order closed, for the status bar.
#[derive(Default)]
struct Said {
    /// What an action of the repository left said, waiting for its read, which won't come now
    /// (`status_after_refresh`): said first, naming that repository unless it names one.
    waiting: Option<AfterRead>,
    /// The status bar's last sentence about the repository left, still on screen: said again,
    /// naming it, unless a sentence was waiting, which would have replaced it, or the
    /// Performance Report it was telling about stopped.
    shown: Option<String>,
    /// A Performance Report was stopped: said in a sentence of its own.
    report_stopped: bool,
    names: Vec<String>,
    after: Vec<String>,
}

impl Said {
    fn add(&mut self, closed: Closed) {
        match closed {
            Closed::Unanswered(name) => self.names.push(name),
            Closed::After(sentence) => self.after.push(sentence),
            Closed::Silently => {}
        }
    }

    /// "Closed 'A', 'B' unanswered: about <left>", then what goes on after; `None` when
    /// nothing was closed that asked something.
    fn sentence(self, left: &str) -> Option<String> {
        let mut said = Vec::new();
        let named = |message: &str| format!("{message} (in {})", repo_display_name(left));
        if let Some(waiting) = &self.waiting {
            said.push(if waiting.named {
                waiting.message.clone()
            } else {
                named(&waiting.message)
            });
        }
        if let Some(shown) = self
            .shown
            .filter(|_| self.waiting.is_none() && !self.report_stopped)
        {
            said.push(named(&shown));
        }
        if self.report_stopped {
            said.push(PERF_REPORT_STOPPED.to_string());
        }
        if !self.names.is_empty() {
            said.push(format!(
                "Closed {} unanswered: about {}",
                self.names.join(", "),
                repo_display_name(left)
            ));
        }
        said.extend(self.after);
        (!said.is_empty()).then(|| said.join("; "))
    }
}

/// Takes the window in `slot` if it is about another repository than `next`, and notes what
/// to say of it.
fn take_left<W: RepoWindow>(slot: &mut Option<W>, next: &str, said: &mut Said) -> Option<W> {
    let window = slot.take_if(|window| window.root() != next)?;
    said.add(window.closed());
    Some(window)
}

impl CtrlGitApp {
    /// The repository shown leaves the screen for `next` (empty when none follows yet): what
    /// is about it closes, and the status bar names what asked something. Every dialog is
    /// about the repository it was opened in: one of the repository left closes, whatever it
    /// is, and so do the ones waiting behind it ([`Self::close_dialogs_left`]). So do the
    /// app's own menus and windows that act on it (review 2026-11-26, R11), and the questions
    /// of the Settings page, which stays open over the switch. The windows with a root also
    /// refuse to act on another repository by themselves; what has none (the palette, the
    /// questions of Settings) is about the repository shown and closes at every switch.
    /// Returns the sentence naming them, for the caller to say.
    pub(super) fn close_what_is_about_the_repository_left(&mut self, next: &str) -> Option<String> {
        let left = self.repo_root.clone();
        let ctx = self.repaint.clone();
        // Before the view is kept with the tab of the repository left: given back as the report
        // found it.
        let mut said = Said {
            report_stopped: self.stop_perf_report_for_switch(),
            ..Said::default()
        };
        said.names.extend(self.close_dialogs_left(next));
        let CtrlGitApp {
            // About the repository shown, closed below.
            branch_drop_menu,
            command_palette,
            take_file_path,
            upstream_of,
            create_pr,
            // Where *Create Pull Request* keeps what was typed in it, for when it opens again.
            create_pr_kept,
            code_search,
            range_diff,
            // The Performance Report measures the repository shown: stopped above, the view given
            // back (its finished window names no repository and stays).
            perf_report: _,
            measure_only,
            perf_report_window: _,
            perf_sidebar_rect: _,
            perf_inspector_rect: _,
            perf_pointer_gone: _,
            // The system's mouse settings, the same for every repository.
            system_wheel: _,
            pixel_gesture: _,
            large_repo,
            settings_state,
            // The keyboard cursor of the sidebar is on a row of the repository left, named only
            // by its text (`main`): kept, `Enter` checked out the branch of that name here.
            sidebar_state,
            // The bisect view read for the repository left: shown here until this one's came,
            // and a Good or Bad then marked one of its commits here. Read again for this one
            // (`sync_bisect_view`, whose key names the repository).
            bisect_view,
            // A *Save* of the merge tool waiting for a conflict's version being kept: its picks
            // were said not saved when leaving (`unsaved_work`), and it would save the file of
            // the same path here (the release review of 2026-12-07, minor 21).
            merge_save_queued,
            // The answer to *File Changed on Disk* of the repository left: it would write or read
            // again the file of the same path here.
            conflict_changed_answer,
            // What the repository left said, waiting for its read: said now, naming it.
            status_after_refresh,
            // The status bar's sentence about the repository left, still on screen: said again
            // naming it, never as this one's (its last words stayed under the next repository
            // for 5 to 15 seconds, as if about it).
            status_message,
            status_about,
            // The dialogs, closed above by `close_dialogs_left`; one set aside while an answer
            // is applied is dropped by `apply_answer` if the answer switched.
            prompt_modal: _,
            prompt_modal_root: _,
            prompt_modal_instance: _,
            dialog_numbers: _,
            answer_under_dialog: _,
            pending_modal: _,
            // About a repository, but not closed: each checks its own when its answer comes.
            // The system's file dialogs cannot be closed: a place chosen for *Save This Version
            // As…* once another repository is shown saves nothing (`restore_file.rs`), a file
            // or folder picked goes only to the dialog that asked (R13), and *Test Patch*
            // answers only while its repository is shown (`read_then`). Git's question to a
            // command still running is answered for that command, which goes on.
            save_version_pick: _,
            file_pick_asker: _,
            folder_pick_asker: _,
            patch_check: _,
            askpass_dialog: _,
            // The rest is not a window over the view, or is closed with it. Each group says why it
            // stays as it is.
            // The view of the repository shown, kept for the return by `swap_repo_view` (`RepoView`)
            // and given back by it; `repo_views` is that store, by root.
            active_tab: _,
            conflict_stop_left: _,
            search_query: _,
            graph_search_open: _,
            graph_search_filter: _,
            graph_path_filter: _,
            solo_ref: _,
            compare_base: _,
            compare_target: _,
            compare_files_filter: _,
            compare_collapsed_files: _,
            compare_closed_folders: _,
            file_encodings: _,
            bisect_open: _,
            hook_notice: _,
            hook_unread: _,
            repo_views: _,
            // Kept for the return by `swap_repo_view`, and what of it is about the repository left
            // reset by `open_repository_now` (the selection given back by `restore_selection`, the graph's
            // caches, the inspector's file, diff and merge tool).
            commit_limit: _,
            refresh_limit: _,
            selected_hashes: _,
            reflog_state: _,
            graph_state: _,
            inspector_state: _,
            last_auto_opened_conflict_key: _,
            // Reset or replaced by `open_repository_now` and what it calls (`clear_compare_diffs`,
            // `forget_pull_requests`, `restore_hidden_refs`, which gives back the hidden refs the
            // config keeps by root), or by `swap_repo_view`.
            repo_root: _,
            repo_state: _,
            restored_selection_pending: _,
            commit_detail: _,
            multi_commit_detail: _,
            multi_detail_rows: _,
            graph_search_hits: _,
            graph_search_current: _,
            graph_search_key: _,
            graph_search_unsearched: _,
            graph_search_ahead: _,
            graph_rows_epoch: _,
            graph_search_focus: _,
            graph_funnel: _,
            // Kept with the view of the repository left (`repo_view.rs`).
            graph_place: _,
            graph_jump: _,
            graph_not_reached: _,
            muted_branches: _,
            muted_tags: _,
            muted_stashes: _,
            hide_tags: _,
            hide_stashes: _,
            discard_submodules_read: _,
            compare_error: _,
            compare_files: _,
            compare_index: _,
            compare_revs: _,
            compare_list: _,
            compare_editing: _,
            compare_last_key: _,
            compare_epoch: _,
            compare_files_loading: _,
            compare_image: _,
            compare_stream: _,
            compare_base_open: _,
            compare_target_open: _,
            compare_diff_cache: _,
            compare_whitespace_only: _,
            compare_diff_bytes: _,
            compare_diff_epoch: _,
            compare_diff_pending: _,
            compare_diff_wanted: _,
            compare_queue: _,
            compare_previews: _,
            compare_preview_bytes: _,
            compare_preview_pending: _,
            compare_preview_wanted: _,
            compare_preview_queue: _,
            editor_file_path: _,
            editor_file_content: _,
            editor_file_text: _,
            editor_reading: _,
            editor_blame: _,
            editor_edit_mode: _,
            editor_revision_read: _,
            diff_blame: _,
            diff_file_mode: _,
            diff_file_snapshot: _,
            diff_history_active: _,
            editor_history_active: _,
            file_history: _,
            editors: _,
            editor_open_error: _,
            diff_file_view: _,
            editor_view: _,
            rebase_editor: _,
            watcher_tx: _,
            watcher_rx: _,
            _watcher_handle: _,
            is_refreshing: _,
            refresh_epoch: _,
            reads_from_nothing: _,
            refresh_started_at: _,
            working_read_at: _,
            follow_from: _,
            last_periodic_refresh: _,
            refresh_cursor: _,
            pending_full_refresh: _,
            last_read_failed: _,
            press: _,
            image_diff_state: _,
            hex_diff_state: _,
            hex_diff_override: _,
            active_diff_source: _,
            pull_requests_epoch: _,
            next_auto_fetch: _,
            auto_fetch_failing: _,
            stop_shown_at_once: _,
            conflict_sidebar_override: _,
            conflict_inspector_override: _,
            redo_available: _,
            ai_generating: _,
            // Let go on the first frame without the file or code view the switch closes, or by the
            // next file opened.
            editor_revision: _,
            preview_back: _,
            markdown: _,
            code_sidebar_override: _,
            files_inspector_override: _,
            // Answers of reads and jobs: each carries its root, a request id or an epoch the switch
            // bumps, and one for another repository is dropped (or applied there, by its root).
            compare_tx: _,
            compare_rx: _,
            history_requests: _,
            history_tx: _,
            history_rx: _,
            file_reads_asked: _,
            bisect_request_id: _,
            bisect_tx: _,
            bisect_rx: _,
            multi_files_tx: _,
            multi_files_rx: _,
            multi_files_request_id: _,
            refresh_tx: _,
            refresh_rx: _,
            more_commits_tx: _,
            more_commits_rx: _,
            more_commits_epoch: _,
            diff_tx: _,
            diff_rx: _,
            diff_request_id: _,
            diff_loading: _,
            diff_close_if_empty: _,
            commit_detail_tx: _,
            commit_detail_rx: _,
            commit_detail_request_id: _,
            commit_detail_loading: _,
            open_first_file_on_detail: _,
            local_result_rx: _,
            merge_tool_tx: _,
            merge_tool_rx: _,
            diff_tool_tx: _,
            diff_tool_rx: _,
            auto_fetch_tx: _,
            auto_fetch_rx: _,
            git_action_tx: _,
            git_action_rx: _,
            pull_requests_tx: _,
            pull_requests_rx: _,
            ai_commit_tx: _,
            ai_commit_rx: _,
            ai_conflicts_tx: _,
            ai_conflicts_rx: _,
            ai_conflicts_request: _,
            signature_tx: _,
            signature_rx: _,
            signature_in_flight: _,
            lfs_locks_tx: _,
            lfs_locks_rx: _,
            tag_detail_tx: _,
            tag_detail_rx: _,
            reword_impact_tx: _,
            reword_impact_rx: _,
            read_answers_tx: _,
            read_answers_rx: _,
            clone_dest_pick_tx: _,
            clone_dest_pick_rx: _,
            patch_file_pick_tx: _,
            patch_file_pick_rx: _,
            ci: _,
            // By repository: a map keyed by root (or by folder, Git directory, `(root, name)`), or a
            // value naming its root, compared where it is used.
            reads_in_flight: _,
            auto_fetch_running: _,
            nested_panel: _,
            large_files_shown: _,
            repo_cache: _,
            repo_work: _,
            git_actions: _,
            operation_messages: _,
            trust_checked: _,
            nested_answers: _,
            git_view_note_dismissed: _,
            unread_note_dismissed: _,
            stash_apply_root: _,
            picked_commits: _,
            commands_to_ask: _,
            expectations: _,
            expectations_due: _,
            before_writes: _,
            half_done: _,
            half_done_due: _,
            retryable: _,
            hooks_off: _,
            last_push: _,
            put_back_due: _,
            autostashes_seen: _,
            bisect_view_key: _,
            tab_to_replace: _,
            trust_check: _,
            trust_at_startup: _,
            trust_unsaved_asked: _,
            startup_warnings: _,
            asked_at_startup: _,
            terminal_state: _,
            // About what is open, read only while it is (the file, the diff, the dialog the switch
            // closes) and written again by the next read or opening before it is used.
            compare_selected_file: _,
            compare_edit_error: _,
            editor_file_stamp: _,
            preview_origin: _,
            diff_encoding: _,
            diff_has_invalid_utf8: _,
            diff_bytes: _,
            diff_lines_off: _,
            diff_error: _,
            diff_too_large: _,
            diff_whitespace_hidden: _,
            binary_diff_seen: _,
            editor_encoding: _,
            editor_has_invalid_text: _,
            editor_from_files: _,
            guard_reads: _,
            // Written and read within a frame or a call (or a counter for the tests and the benchmark).
            push_without_hooks_next: _,
            compare_list_view: _,
            compare_list_reveal: _,
            shown_editor: _,
            back_keys_taken: _,
            merge_save_keyed: _,
            views_open: _,
            inspector_hovered: _,
            side_panels: _,
            code_view_settled: _,
            blame_jump_commit: _,
            graph_search_rows_searched: _,
            // A way of viewing or a choice the next file follows, in any repository, on purpose.
            editor_blame_active: _,
            editor_preview: _,
            diff_blame_active: _,
            mermaid_setting_seen: _,
            blame_options: _,
            // The window's and the app's, the same for every repository: the settings, the console,
            // the tabs, the window, the pickers and channels of Settings and *Open Repository*, the
            // clone (which opens its own folder), the update check.
            config: _,
            picked_folder_waiting: _,
            clone_repo_modal: _,
            console_state: _,
            keychain_given_up_said: _,
            focus_regained_at: _,
            last_refresh_interval_seconds: _,
            open_repo_tabs: _,
            detail_reader: _,
            diff_reader: _,
            repaint: _,
            git_check: _,
            askpass: _,
            retries_skipped: _,
            graph_columns_unsaved: _,
            diff_collapse_unchanged: _,
            window_focused: _,
            read_submodules_next: _,
            pull_requests_settings_seen: _,
            quit_confirmed: _,
            quit_when_idle: _,
            quit_without_messages: _,
            applied_theme: _,
            applied_accounts: _,
            applied_zoom: _,
            window_state: _,
            top_bar_right_w: _,
            tab_bar: _,
            folder_pick_tx: _,
            folder_pick_rx: _,
            clone_res_tx: _,
            clone_res_rx: _,
            export_settings_pick_tx: _,
            export_settings_pick_rx: _,
            import_settings_pick_tx: _,
            import_settings_pick_rx: _,
            git_executable_pick_tx: _,
            git_executable_pick_rx: _,
            credentials_forgotten_tx: _,
            credentials_forgotten_rx: _,
            reads_pending: _,
            update_check: _,
            splash: _,
            // Every repository's local jobs, for quitting and the repaint: one repository's are
            // counted by `repo_work`.
            local_jobs_pending: _,
            // By repository: the job's answer clears its entry, in whichever repository.
            conflict_jobs: _,
            conflicts_marking: _,
            // The conflict being read is the repository left's: forgotten with the merge tool
            // (`forget_conflict_opening`), once the view to come back to has its file.
            conflict_opening: _,
            conflict_read: _,
            conflict_openings: _,
            // Set to nothing with the rerere line it is read for (`repo_tabs.rs`).
            rerere_reading: _,
            // Compared with the epoch of the refresh that lands.
            refresh_quiet_epoch: _,
        } = self;
        sidebar_state.keys = Default::default();
        *bisect_view = None;
        *merge_save_queued = None;
        *conflict_changed_answer = None;
        said.waiting =
            status_after_refresh.take_if(|waiting| !left.is_empty() && waiting.root == left);
        said.shown = status_message
            .as_ref()
            .filter(|shown| {
                !left.is_empty() && *status_about == left && super::status_bar::still_shown(shown)
            })
            .map(|(message, _)| message.clone());
        take_left(branch_drop_menu, next, &mut said);
        if command_palette.is_open {
            // Its lists (the files, a pick's branches) are the repository left's.
            if command_palette.mode == PaletteMode::Pick {
                said.names.push(format!("'{}'", command_palette.pick_title));
            }
            command_palette.close();
        }
        // What the palette's pick was asked for.
        *take_file_path = None;
        *upstream_of = None;
        if let Some(window) = take_left(create_pr, next, &mut said) {
            window
                .cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            super::create_pull_request::keep_text(window, create_pr_kept);
        }
        if let Some(search) = take_left(code_search, next, &mut said) {
            super::code_search::put_away(search, &ctx);
        }
        take_left(range_diff, next, &mut said);
        *measure_only = None;
        take_left(large_repo.window_about_a_repository(), next, &mut said);
        said.names
            .extend(settings_state.close_what_is_about_the_repository_left());
        // A menu of egui (a row's context menu) is drawn from the repository left.
        egui::Popup::close_all(&ctx);
        said.sentence(&left)
    }
}
