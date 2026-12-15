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
    /// A Performance Report was stopped: said first, in a sentence of its own.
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
            // The rest is not a window over the view: the window's own (Settings, the
            // console, the repository list, the channels of the threads), the view of the
            // repository shown, which `swap_repo_view` keeps for the return and
            // `open_repository_now` resets (the merge tool and the interactive rebase plan
            // too, once `unsaved_work` asked), or what is kept with the repository it is
            // about and checked against it.
            repo_root: _,
            repo_state: _,
            commit_limit: _,
            config: _,
            selected_hashes: _,
            restored_selection_pending: _,
            commit_detail: _,
            multi_commit_detail: _,
            active_tab: _,
            reflog_state: _,
            search_query: _,
            graph_search_open: _,
            graph_search_filter: _,
            graph_search_hits: _,
            graph_search_current: _,
            graph_search_key: _,
            graph_search_unsearched: _,
            graph_search_rows_searched: _,
            graph_search_ahead: _,
            graph_rows_epoch: _,
            graph_search_focus: _,
            graph_path_filter: _,
            solo_ref: _,
            muted_branches: _,
            muted_tags: _,
            muted_stashes: _,
            hide_tags: _,
            hide_stashes: _,
            reads_in_flight: _,
            picked_folder_waiting: _,
            nested_panel: _,
            discard_submodules_read: _,
            compare_base: _,
            compare_target: _,
            compare_error: _,
            compare_base_open: _,
            compare_target_open: _,
            compare_files: _,
            compare_selected_file: _,
            compare_last_key: _,
            compare_files_filter: _,
            compare_diff_cache: _,
            compare_whitespace_only: _,
            compare_diff_bytes: _,
            compare_tx: _,
            compare_rx: _,
            compare_epoch: _,
            compare_diff_epoch: _,
            compare_revs: _,
            compare_index: _,
            compare_files_loading: _,
            compare_diff_pending: _,
            compare_diff_wanted: _,
            compare_queue: _,
            compare_previews: _,
            compare_preview_bytes: _,
            compare_preview_pending: _,
            compare_preview_wanted: _,
            compare_preview_queue: _,
            compare_image: _,
            compare_stream: _,
            compare_collapsed_files: _,
            compare_closed_folders: _,
            compare_list: _,
            compare_list_view: _,
            compare_list_reveal: _,
            compare_editing: _,
            compare_edit_error: _,
            editor_file_path: _,
            editor_file_content: _,
            editor_file_stamp: _,
            editor_blame_result: _,
            editor_blame_active: _,
            shown_editor: _,
            editor_edit_mode: _,
            editor_preview: _,
            editor_revision: _,
            editor_revision_read: _,
            preview_back: _,
            back_keys_taken: _,
            preview_origin: _,
            markdown: _,
            mermaid_setting_seen: _,
            diff_blame_active: _,
            diff_blame_result: _,
            diff_blame_source: _,
            diff_file_mode: _,
            editors: _,
            editor_open_error: _,
            diff_file_snapshot: _,
            diff_file_view: _,
            diff_history_active: _,
            editor_history_active: _,
            file_history: _,
            history_requests: _,
            history_tx: _,
            history_rx: _,
            file_encodings: _,
            diff_encoding: _,
            diff_has_invalid_utf8: _,
            diff_error: _,
            diff_too_large: _,
            large_diffs_shown: _,
            views_open: _,
            diff_whitespace_hidden: _,
            editor_view: _,
            editor_encoding: _,
            editor_has_invalid_text: _,
            blame_tx: _,
            blame_rx: _,
            bisect_open: _,
            bisect_view: _,
            bisect_view_key: _,
            bisect_request_id: _,
            bisect_tx: _,
            bisect_rx: _,
            blame_request_id: _,
            blame_options: _,
            multi_files_tx: _,
            multi_files_rx: _,
            multi_files_request_id: _,
            blame_jump_commit: _,
            graph_state: _,
            sidebar_state: _,
            inspector_state: _,
            inspector_hovered: _,
            side_panels: _,
            rebase_editor: _,
            preferences_modal: _,
            clone_repo_modal: _,
            console_state: _,
            terminal_state: _,
            status_message: _,
            keychain_given_up_said: _,
            watcher_tx: _,
            watcher_rx: _,
            _watcher_handle: _,
            is_refreshing: _,
            refresh_epoch: _,
            refresh_started_at: _,
            working_read_at: _,
            focus_regained_at: _,
            last_periodic_refresh: _,
            last_refresh_interval_seconds: _,
            refresh_tx: _,
            refresh_rx: _,
            refresh_cursor: _,
            pending_full_refresh: _,
            more_commits_tx: _,
            more_commits_rx: _,
            more_commits_epoch: _,
            repo_cache: _,
            repo_views: _,
            open_repo_tabs: _,
            tab_to_replace: _,
            diff_tx: _,
            diff_rx: _,
            diff_request_id: _,
            diff_loading: _,
            diff_close_if_empty: _,
            image_diff_state: _,
            hex_diff_state: _,
            hex_diff_override: _,
            binary_diff_seen: _,
            active_diff_source: _,
            repo_work: _,
            local_result_rx: _,
            local_jobs_pending: _,
            // By repository: the job's answer clears its entry, in whichever repository.
            conflict_jobs: _,
            // The refresh of the window's own repository.
            refresh_quiet_epoch: _,
            commit_detail_tx: _,
            commit_detail_rx: _,
            commit_detail_request_id: _,
            detail_reader: _,
            diff_reader: _,
            commit_detail_loading: _,
            open_first_file_on_detail: _,
            repaint: _,
            git_check: _,
            git_view_note_dismissed: _,
            askpass: _,
            retries_skipped: _,
            graph_columns_unsaved: _,
            diff_collapse_unchanged: _,
            window_focused: _,
            read_submodules_next: _,
            merge_tool_tx: _,
            merge_tool_rx: _,
            diff_tool_tx: _,
            pull_requests_settings_seen: _,
            pull_requests_epoch: _,
            diff_tool_rx: _,
            auto_fetch_tx: _,
            auto_fetch_rx: _,
            auto_fetch_running: _,
            next_auto_fetch: _,
            auto_fetch_failing: _,
            git_action_tx: _,
            git_action_rx: _,
            git_actions: _,
            quit_confirmed: _,
            quit_when_idle: _,
            operation_messages: _,
            trust_checked: _,
            nested_answers: _,
            trust_check: _,
            trust_at_startup: _,
            last_auto_opened_conflict_key: _,
            conflict_stop_left: _,
            stop_shown_at_once: _,
            stash_apply_root: _,
            conflict_sidebar_override: _,
            conflict_inspector_override: _,
            code_sidebar_override: _,
            code_view_settled: _,
            editor_from_files: _,
            files_inspector_override: _,
            redo_available: _,
            picked_commits: _,
            applied_theme: _,
            applied_accounts: _,
            applied_zoom: _,
            window_state: _,
            top_bar_right_w: _,
            tab_bar: _,
            status_after_refresh: _,
            expectations: _,
            expectations_due: _,
            before_writes: _,
            half_done: _,
            hook_notice: _,
            hook_unread: _,
            retryable: _,
            hooks_off: _,
            last_push: _,
            push_without_hooks_next: _,
            half_done_due: _,
            put_back_due: _,
            folder_pick_tx: _,
            folder_pick_rx: _,
            clone_dest_pick_tx: _,
            clone_dest_pick_rx: _,
            clone_res_tx: _,
            clone_res_rx: _,
            patch_file_pick_tx: _,
            patch_file_pick_rx: _,
            export_settings_pick_tx: _,
            export_settings_pick_rx: _,
            import_settings_pick_tx: _,
            import_settings_pick_rx: _,
            git_executable_pick_tx: _,
            git_executable_pick_rx: _,
            credentials_forgotten_tx: _,
            credentials_forgotten_rx: _,
            pull_requests_tx: _,
            pull_requests_rx: _,
            ai_generating: _,
            ai_commit_tx: _,
            ai_commit_rx: _,
            ai_conflicts_tx: _,
            ai_conflicts_rx: _,
            ai_conflicts_request: _,
            merge_save_queued: _,
            signature_tx: _,
            signature_rx: _,
            signature_in_flight: _,
            ci: _,
            lfs_locks_tx: _,
            lfs_locks_rx: _,
            tag_detail_tx: _,
            tag_detail_rx: _,
            reword_impact_tx: _,
            reword_impact_rx: _,
            read_answers_tx: _,
            read_answers_rx: _,
            reads_pending: _,
            guard_reads: _,
            update_check: _,
            splash: _,
        } = self;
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
