use crate::app::{AppTab, CtrlGitApp};
use crate::icons::*;
use crate::theme::*;
use ctrlgit_core::types::ReflogEntry;
use egui::{Align, Align2, CornerRadius, Layout, Rect, Sense, pos2, vec2};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The entry of the Ref picker that lists the commits nothing reaches any more
/// (`ops::lost_commits`) instead of a reflog.
pub const LOST_COMMITS: &str = "Lost commits";

/// What the list of lost commits says once its search ended before it finished (**Cancel**, a
/// failure): never that nothing is lost.
pub const LOST_SEARCH_UNFINISHED: &str =
    "The search did not finish, so nothing is listed. Reload to search again.";

/// Said of a search in a repository git found damaged: it lists what git named.
const MAY_BE_MISSING: &str = "but some may be missing";

/// What such a search says when git named none, never that nothing is lost.
fn nothing_lost_but(why: &str) -> String {
    format!("None found, {MAY_BE_MISSING}: {why}")
}

/// A search for lost commits running on its thread, which `cancel` stops.
#[derive(Debug, Clone)]
pub struct LostRead {
    pub root: String,
    pub rx: crossbeam_channel::Receiver<ctrlgit_core::AppResult<ctrlgit_core::ops::LostSearch>>,
    pub cancel: Arc<AtomicBool>,
}

/// Lost commits as rows of the list: the commit's date and author, `stash` or `commit` as
/// their kind, the whole hash as the selector that identifies the row.
fn lost_entries(commits: Vec<ctrlgit_core::ops::LostCommit>) -> Vec<ReflogEntry> {
    commits
        .into_iter()
        .map(|commit| ReflogEntry {
            selector: commit.hash.clone(),
            short_hash: commit.hash.chars().take(7).collect(),
            action: match (commit.stash, &commit.tag) {
                (true, _) => "stash",
                (false, Some(_)) => "tag",
                (false, None) => "commit",
            }
            .to_string(),
            message: match commit.tag {
                // The tag itself, with its message, and not only a name at its commit.
                Some((name, id)) => format!(
                    "{} (deleted tag '{name}': git tag {} {} brings it back)",
                    commit.subject,
                    ctrlgit_core::ops::shell_word(&name),
                    &id[..id.len().min(10)]
                ),
                None => commit.subject,
            },
            timestamp: commit.date,
            author_name: commit.author,
            full_hash: commit.hash,
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct ReflogState {
    pub entries: Vec<ReflogEntry>,
    pub selected_ref: String,
    pub filter: String,
    pub last_filter: String,
    pub filtered_indices: Vec<usize>,
    /// The entry selected, by its selector (`HEAD@{3}`): several entries can be one commit.
    pub selected: Option<String>,
    pub selected_hash: Option<String>,
    /// The row an arrow key moved the selection to, to scroll into view: the list draws only
    /// the rows in view, so a row out of it can't bring itself there.
    pub reveal_row: Option<usize>,
    /// The list's scroll offset and height last frame.
    pub list_view: (f32, f32),
    pub dirty: bool,
    /// What the entries were read for: the reference and where HEAD and it pointed then. A
    /// commit, checkout or reset changes it, so the list follows them without a read per frame.
    pub loaded_key: Option<String>,
    /// The search for lost commits, while it runs.
    pub lost: Option<LostRead>,
    /// The last search for lost commits ended before it finished (stopped, or failed): the
    /// empty list says so, never that nothing is lost.
    pub lost_unfinished: bool,
    /// Why the last search may have missed some (`LostSearch::incomplete`).
    pub lost_incomplete: Option<String>,
}

impl ReflogState {
    /// The list shows lost commits, not a reflog.
    pub fn showing_lost(&self) -> bool {
        self.selected_ref == LOST_COMMITS
    }

    /// Stops a search for lost commits still running.
    pub fn stop_lost_search(&mut self) {
        if let Some(read) = self.lost.take() {
            read.cancel.store(true, Ordering::Relaxed);
            self.lost_unfinished = true;
        }
    }
}

impl Default for ReflogState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            selected_ref: "HEAD".to_string(),
            filter: String::new(),
            last_filter: String::new(),
            filtered_indices: Vec::new(),
            selected: None,
            selected_hash: None,
            reveal_row: None,
            list_view: (0.0, 0.0),
            dirty: true,
            loaded_key: None,
            lost: None,
            lost_unfinished: false,
            lost_incomplete: None,
        }
    }
}

pub enum ReflogAction {
    /// An entry: its selector and its commit.
    SelectCommit(String, String),
    ViewInGraph(String),
    /// The graph from the entry's commit down.
    ShowGraphFrom(String),
    Checkout(String),
    CreateBranch {
        hash: String,
        name: String,
    },
    Reset {
        hash: String,
        mode: &'static str,
    },
    CopyHash(String),
    CopySelector(String),
    ExportPatch(String),
    ExportArchive(String),
    /// Put a lost stash back in the stash list, with its message.
    RestoreStash {
        hash: String,
        message: String,
    },
    /// Stop the search for lost commits.
    CancelLostSearch,
    Refresh,
    /// Say in the status bar why a gesture does nothing here.
    Explain(String),
}

/// The label of the entry that puts a lost stash back in the list.
pub const RESTORE_STASH: &str = "Restore to Stash List";

impl CtrlGitApp {
    /// Opens the Reflog Explorer on the lost commits and looks for them again.
    pub(crate) fn find_lost_commits(&mut self) {
        self.active_tab = AppTab::Reflog;
        self.bisect_open = false;
        self.leave_file_view();
        self.reflog_state.selected_ref = LOST_COMMITS.to_string();
        self.reflog_state.dirty = true;
        self.load_reflog_if_needed();
    }

    /// Reads the reflog when it was never read, a refresh was asked, or the reference or HEAD
    /// moved since. An empty reflog or a failed read is remembered too: never a read per frame.
    pub fn load_reflog_if_needed(&mut self) {
        // No repository open: nothing to read, and git would only say so in red (F1).
        if self.repo_root.is_empty() {
            return;
        }
        if self.reflog_state.showing_lost() {
            self.load_lost_commits_if_needed();
            return;
        }
        self.reflog_state.stop_lost_search();
        let target = self.reflog_state.selected_ref.trim();
        let target_ref = if target.is_empty() { "HEAD" } else { target }.to_string();
        let key = match &self.repo_state {
            Some(repo) => {
                let tip = repo
                    .branches
                    .iter()
                    .find(|b| b.name == target_ref)
                    .map(|b| b.hash.as_str());
                format!(
                    "{}\0{target_ref}\0{}\0{}\0{}",
                    self.repo_root,
                    repo.head.as_deref().unwrap_or(""),
                    repo.branch.as_deref().unwrap_or(""),
                    tip.unwrap_or("")
                )
            }
            None => format!("{}\0{target_ref}", self.repo_root),
        };
        if !self.reflog_state.dirty && self.reflog_state.loaded_key.as_deref() == Some(key.as_str())
        {
            return;
        }
        self.reflog_state.dirty = false;
        self.reflog_state.loaded_key = Some(key.clone());
        // Read on a thread: up to 1,000 entries (`app/click_reads.rs`).
        self.read_then(
            "reflog",
            move |root| ctrlgit_core::ops::read_reflog(root, Some(&target_ref), 1000),
            move |app, read| {
                // Another reference was picked, or HEAD moved, while it read: that read follows.
                if app.reflog_state.loaded_key.as_deref() != Some(key.as_str()) {
                    return;
                }
                app.show_reflog_entries(read);
            },
        );
    }

    /// Looks for lost commits when the list was never read for this repository or a refresh was
    /// asked: `git fsck` walks the whole history, so never on its own after that.
    fn load_lost_commits_if_needed(&mut self) {
        let key = format!("{}\0{LOST_COMMITS}", self.repo_root);
        if !self.reflog_state.dirty && self.reflog_state.loaded_key.as_deref() == Some(key.as_str())
        {
            return;
        }
        self.reflog_state.dirty = false;
        self.reflog_state.loaded_key = Some(key);
        self.reflog_state.stop_lost_search();
        self.reflog_state.lost_unfinished = false;
        self.reflog_state.lost_incomplete = None;
        self.reflog_state.entries.clear();
        self.reflog_state.last_filter.clear();
        self.reflog_state.filtered_indices.clear();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let (root, stop, repaint) = (self.repo_root.clone(), cancel.clone(), self.repaint.clone());
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-lost-commits".to_string())
            .spawn(move || {
                let found = ctrlgit_core::ops::lost_commits(&root, &stop);
                let _ = tx.send(found);
                repaint.request_repaint();
            });
        match spawned {
            Ok(_) => {
                self.reflog_state.lost = Some(LostRead {
                    root: self.repo_root.clone(),
                    rx,
                    cancel,
                })
            }
            Err(e) => {
                // Not searched: the list must not say nothing is lost.
                self.reflog_state.lost_unfinished = true;
                self.set_status(format!("Could not look for lost commits: {e}"))
            }
        }
    }

    /// Each frame of the view: the lost commits found, once the search ends.
    fn poll_lost_commits(&mut self) {
        let Some(read) = self.reflog_state.lost.as_ref() else {
            return;
        };
        let found = match read.rx.try_recv() {
            Ok(found) => found,
            Err(crossbeam_channel::TryRecvError::Empty) => return,
            Err(crossbeam_channel::TryRecvError::Disconnected) => Err(
                ctrlgit_core::AppError::General("the search stopped".to_string()),
            ),
        };
        let same_repo = read.root == self.repo_root;
        self.reflog_state.lost = None;
        if !same_repo || !self.reflog_state.showing_lost() {
            return;
        }
        match found {
            Err(e) if ctrlgit_core::git::exec::is_cancelled(&e.to_string()) => {
                self.reflog_state.lost_unfinished = true;
                self.set_status("Stopped looking for lost commits");
            }
            Err(e) => {
                self.reflog_state.entries.clear();
                self.reflog_state.lost_unfinished = true;
                self.set_status(format!("Could not look for lost commits: {e}"));
            }
            Ok(found) => {
                let count = found.commits.len();
                self.show_reflog_entries(Ok(lost_entries(found.commits)));
                self.reflog_state.lost_incomplete = found.incomplete;
                if let Some(why) = self.reflog_state.lost_incomplete.as_deref() {
                    let message = match count {
                        0 => nothing_lost_but(why),
                        1 => format!("Found 1 lost commit, {MAY_BE_MISSING}: {why}"),
                        n => format!("Found {n} lost commits, {MAY_BE_MISSING}: {why}"),
                    };
                    self.set_status(message);
                    return;
                }
                self.set_status(match count {
                    0 => "No lost commits: every commit is on a branch, a tag, a stash or a reflog"
                        .to_string(),
                    1 => "Found 1 lost commit".to_string(),
                    n => format!("Found {n} lost commits"),
                });
            }
        }
    }

    fn show_reflog_entries(&mut self, read: ctrlgit_core::AppResult<Vec<ReflogEntry>>) {
        // The filter's indices point into the old entries.
        self.reflog_state.last_filter.clear();
        self.reflog_state.filtered_indices.clear();
        // New entries renumber the old ones: the selection follows its entry, not its number.
        let was_selected = self.reflog_state.selected.as_ref().and_then(|selector| {
            let entry = self
                .reflog_state
                .entries
                .iter()
                .find(|e| &e.selector == selector)?;
            Some((
                entry.full_hash.clone(),
                entry.timestamp,
                entry.message.clone(),
            ))
        });
        match read {
            Ok(entries) => {
                self.reflog_state.selected = was_selected.and_then(|(hash, at, message)| {
                    let same = |e: &&ReflogEntry| {
                        e.full_hash == hash && e.timestamp == at && e.message == message
                    };
                    entries.iter().find(same).map(|e| e.selector.clone())
                });
                self.reflog_state.entries = entries;
            }
            Err(e) => {
                self.reflog_state.entries.clear();
                self.set_status(format!("Failed to load reflog: {e}"));
            }
        }
    }

    pub(super) fn render_reflog_view(&mut self, ui: &mut egui::Ui) {
        // The branch a reset from an entry moves, and whether an operation is stopped (when a
        // detached HEAD can be reset too, as from the graph).
        let current_branch: Option<String> = self
            .repo_state
            .as_ref()
            .and_then(|repo| repo.branch.clone());
        let operation_stopped = self
            .repo_state
            .as_ref()
            .is_some_and(|repo| repo.operation.is_some());
        let no_reset = self
            .repo_state
            .as_ref()
            .and_then(|repo| crate::branch_menu::off_but_at_an_applied_step(repo, "reset"));
        let no_checkout = self
            .repo_state
            .as_ref()
            .and_then(crate::branch_menu::checkout_off);
        self.load_reflog_if_needed();
        self.poll_lost_commits();
        let lost = self.reflog_state.showing_lost();

        let mut requested_action: Option<ReflogAction> = None;

        ui.vertical(|ui| {
            // Reflog Control Bar
            chrome_band(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), crate::theme::ui_px(28.0)),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_codicon(ui.painter(), icon_rect, Codicon::History, accent());
                            ui.label(
                                egui::RichText::new("Reflog Explorer")
                                    .font(font_body())
                                    .strong()
                                    .color(text_bright()),
                            );
                            ui.separator();

                            ui.label(
                                egui::RichText::new("Ref:")
                                    .font(font_small())
                                    .color(text_muted()),
                            );

                            let mut ref_changed = false;
                            egui::ComboBox::from_id_salt("reflog_ref_combo")
                                .selected_text(&self.reflog_state.selected_ref)
                                .width(160.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(
                                            &mut self.reflog_state.selected_ref,
                                            "HEAD".to_string(),
                                            "HEAD (Global)",
                                        )
                                        .clicked()
                                    {
                                        ref_changed = true;
                                    }
                                    if ui
                                        .selectable_value(
                                            &mut self.reflog_state.selected_ref,
                                            LOST_COMMITS.to_string(),
                                            "Lost Commits (unreachable)",
                                        )
                                        .on_hover_text(
                                            "Commits no branch, tag, stash or reflog reaches any more, such as dropped stashes (git fsck)",
                                        )
                                        .clicked()
                                    {
                                        ref_changed = true;
                                    }
                                    ui.separator();
                                    if let Some(repo) = &self.repo_state {
                                        for b in &repo.branches {
                                            if ui
                                                .selectable_value(
                                                    &mut self.reflog_state.selected_ref,
                                                    b.name.clone(),
                                                    &b.name,
                                                )
                                                .clicked()
                                            {
                                                ref_changed = true;
                                            }
                                        }
                                    }
                                });
                            if ref_changed {
                                self.reflog_state.dirty = true;
                                self.load_reflog_if_needed();
                            }

                            ui.separator();

                            ui.label(
                                egui::RichText::new("Filter:")
                                    .font(font_small())
                                    .color(text_muted()),
                            );
                            crate::toolbar::filter_field(
                                ui,
                                &mut self.reflog_state.filter,
                                "Filter reflog...",
                                240.0,
                            );

                            let total_count = self.reflog_state.entries.len();
                            if lost && self.reflog_state.lost.is_some() {
                                ui.add(egui::Spinner::new().size(crate::theme::ui_px(12.0)));
                                ui.label(
                                    egui::RichText::new("Searching the repository…")
                                        .font(font_small())
                                        .color(text_muted()),
                                );
                                if ui.small_button("Cancel").clicked() {
                                    requested_action = Some(ReflogAction::CancelLostSearch);
                                }
                            } else {
                                ui.label(
                                    egui::RichText::new(if lost && self.reflog_state.lost_unfinished {
                                        "stopped".to_string()
                                    } else if lost && self.reflog_state.lost_incomplete.is_some() {
                                        format!("{total_count} lost, maybe more")
                                    } else if lost {
                                        format!("{total_count} lost")
                                    } else {
                                        format!("{total_count} entries")
                                    })
                                    .font(font_small())
                                    .color(text_muted()),
                                );
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (ref_rect, ref_resp) =
                                    ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                                if ref_resp.hovered() {
                                    ui.painter().rect_filled(
                                        ref_rect,
                                        CornerRadius::same(crate::theme::RADIUS_ROW),
                                        bg_hover(),
                                    );
                                }
                                paint_codicon(
                                    ui.painter(),
                                    ref_rect,
                                    Codicon::Refresh,
                                    text_muted(),
                                );
                                if ref_resp.on_hover_text("Reload Reflog").clicked() {
                                    requested_action = Some(ReflogAction::Refresh);
                                }
                            });
                        },
                    );
                });
            });

            // Column Widths & Layout (dynamically sized based on selected ref to prevent any text overlaps)
            let sel_sample = format!("{}@{{99}}", self.reflog_state.selected_ref);
            let sel_w =
                (crate::fit::text_width(ui, &sel_sample, font_small()) + 16.0).clamp(84.0, 180.0);
            let act_w = 115.0_f32;
            let hash_w = 70.0_f32;
            let author_w = 120.0_f32;
            let time_w = 95.0_f32;

            // Column Header Band
            let header_bg = bg_secondary();
            let (h_rect, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), crate::theme::list_row_h()),
                Sense::hover(),
            );
            ui.painter()
                .rect_filled(h_rect, CornerRadius::ZERO, header_bg);

            let sel_start = h_rect.left() + 6.0;
            let act_start = sel_start + sel_w + 8.0;
            let hash_start = act_start + act_w + 10.0;
            let msg_start = hash_start + hash_w + 12.0;

            let author_x = (h_rect.right() - author_w - 6.0).max(msg_start + 180.0);
            let time_x = (author_x - time_w - 8.0).max(msg_start + 80.0);

            ui.painter().text(
                pos2(sel_start + 4.0, h_rect.center().y),
                Align2::LEFT_CENTER,
                if lost { "STATE" } else { "SELECTOR" },
                font_small(),
                text_muted(),
            );
            ui.painter().text(
                pos2(act_start + 4.0, h_rect.center().y),
                Align2::LEFT_CENTER,
                if lost { "KIND" } else { "ACTION" },
                font_small(),
                text_muted(),
            );
            ui.painter().text(
                pos2(hash_start, h_rect.center().y),
                Align2::LEFT_CENTER,
                "COMMIT",
                font_small(),
                text_muted(),
            );
            ui.painter().text(
                pos2(msg_start, h_rect.center().y),
                Align2::LEFT_CENTER,
                "MESSAGE",
                font_small(),
                text_muted(),
            );
            ui.painter().text(
                pos2(time_x, h_rect.center().y),
                Align2::LEFT_CENTER,
                "TIME",
                font_small(),
                text_muted(),
            );
            ui.painter().text(
                pos2(author_x, h_rect.center().y),
                Align2::LEFT_CENTER,
                "AUTHOR",
                font_small(),
                text_muted(),
            );

            ui.separator();

            // List of reflog entries (cached indices to eliminate per-frame allocations)
            let is_filter_empty = self.reflog_state.filter.is_empty();
            if !is_filter_empty && self.reflog_state.filter != self.reflog_state.last_filter {
                let filter_lower = self.reflog_state.filter.to_lowercase();
                self.reflog_state.filtered_indices = self
                    .reflog_state
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| {
                        e.selector.to_lowercase().contains(&filter_lower)
                            || e.action.to_lowercase().contains(&filter_lower)
                            || e.message.to_lowercase().contains(&filter_lower)
                            || e.short_hash.to_lowercase().contains(&filter_lower)
                            || e.author_name.to_lowercase().contains(&filter_lower)
                    })
                    .map(|(i, _)| i)
                    .collect();
                self.reflog_state.last_filter = self.reflog_state.filter.clone();
            } else if is_filter_empty && !self.reflog_state.last_filter.is_empty() {
                self.reflog_state.filtered_indices.clear();
                self.reflog_state.last_filter.clear();
            }

            let is_typing = ui.ctx().text_edit_focused();
            if !is_typing {
                let (step_up, step_down) = ui.input(|i| {
                    (
                        (i.modifiers.is_none() || i.modifiers.alt)
                            && i.key_pressed(egui::Key::ArrowUp),
                        (i.modifiers.is_none() || i.modifiers.alt)
                            && i.key_pressed(egui::Key::ArrowDown),
                    )
                });
                let enter_pressed =
                    ui.input(|i| i.modifiers.is_none() && i.key_pressed(egui::Key::Enter));
                if step_up || step_down {
                    let total = if is_filter_empty {
                        self.reflog_state.entries.len()
                    } else {
                        self.reflog_state.filtered_indices.len()
                    };
                    if total > 0 {
                        let current_idx =
                            self.reflog_state.selected.as_ref().and_then(|selector| {
                                if is_filter_empty {
                                    self.reflog_state
                                        .entries
                                        .iter()
                                        .position(|e| &e.selector == selector)
                                } else {
                                    self.reflog_state.filtered_indices.iter().position(|&idx| {
                                        self.reflog_state
                                            .entries
                                            .get(idx)
                                            .is_some_and(|e| &e.selector == selector)
                                    })
                                }
                            });
                        let next_idx = match current_idx {
                            Some(idx) => {
                                if step_down {
                                    (idx + 1).min(total - 1)
                                } else {
                                    idx.saturating_sub(1)
                                }
                            }
                            None => {
                                if step_down {
                                    0
                                } else {
                                    total - 1
                                }
                            }
                        };
                        let entry_idx = if is_filter_empty {
                            next_idx
                        } else {
                            self.reflog_state.filtered_indices[next_idx]
                        };
                        if let Some(entry) = self.reflog_state.entries.get(entry_idx) {
                            requested_action = Some(ReflogAction::SelectCommit(
                                entry.selector.clone(),
                                entry.full_hash.clone(),
                            ));
                            self.reflog_state.reveal_row = Some(next_idx);
                        }
                    }
                } else if enter_pressed
                    && !lost
                    && let Some(hash) = self.reflog_state.selected_hash.clone()
                {
                    requested_action = Some(ReflogAction::ViewInGraph(hash));
                }
            }

            let total_rows = if is_filter_empty {
                self.reflog_state.entries.len()
            } else {
                self.reflog_state.filtered_indices.len()
            };

            if total_rows == 0 {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    let not_sure = (lost && self.reflog_state.entries.is_empty())
                        .then(|| self.reflog_state.lost_incomplete.as_deref().map(nothing_lost_but))
                        .flatten();
                    ui.label(
                        egui::RichText::new(if lost && self.reflog_state.lost.is_some() {
                            "Looking for commits nothing reaches any more…"
                        } else if let Some(not_sure) = not_sure.as_deref() {
                            not_sure
                        } else if lost && self.reflog_state.lost_unfinished {
                            LOST_SEARCH_UNFINISHED
                        } else if lost && self.reflog_state.entries.is_empty() {
                            "No lost commits: every commit is on a branch, a tag, a stash or a reflog. Commits only a reflog holds are listed under HEAD and the branches; those a remote branch had before a force push, in a terminal: git reflog origin/<branch>."
                        } else if self.reflog_state.entries.is_empty() {
                            "No reflog entries found for this reference."
                        } else {
                            "No reflog entries match the current filter."
                        })
                        .font(font_body())
                        .color(text_muted()),
                    );
                });
            } else {
                let row_height = ui_px(26.0);

                let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
                if let Some(row) = self.reflog_state.reveal_row.take() {
                    let (offset, view_h) = self.reflog_state.list_view;
                    let pitch = row_height + ui.spacing().item_spacing.y;
                    if let Some(offset) =
                        crate::inspector::panel_kit::reveal_row_offset(row, pitch, offset, view_h)
                    {
                        area = area.vertical_scroll_offset(offset);
                    }
                }
                let shown = area.show_rows(ui, row_height, total_rows, |ui, row_range| {
                    let now = chrono::Utc::now().timestamp();
                    for idx in row_range {
                        let entry = if is_filter_empty {
                            &self.reflog_state.entries[idx]
                        } else {
                            &self.reflog_state.entries[self.reflog_state.filtered_indices[idx]]
                        };
                        let (row_rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), row_height),
                            Sense::click(),
                        );
                        let is_selected =
                            self.reflog_state.selected.as_deref() == Some(&entry.selector);
                        let is_hovered = resp.hovered();

                        if is_selected {
                            ui.painter().rect_filled(
                                row_rect,
                                CornerRadius::same(crate::theme::RADIUS_ROW),
                                bg_active(),
                            );
                        } else if is_hovered {
                            ui.painter().rect_filled(
                                row_rect,
                                CornerRadius::same(crate::theme::RADIUS_ROW),
                                bg_hover(),
                            );
                        }

                        let sel_start = row_rect.left() + 6.0;
                        let act_start = sel_start + sel_w + 8.0;
                        let hash_start = act_start + act_w + 10.0;
                        let msg_start = hash_start + hash_w + 12.0;

                        let author_x = (row_rect.right() - author_w - 6.0).max(msg_start + 180.0);
                        let time_x = (author_x - time_w - 8.0).max(msg_start + 80.0);

                        // 1. Selector chip (e.g. HEAD@{0} or branch@{0})
                        let sel_rect = Rect::from_min_size(
                            pos2(sel_start, row_rect.center().y - 8.0),
                            vec2(sel_w, 16.0),
                        );
                        ui.painter().rect_filled(
                            sel_rect,
                            CornerRadius::same(crate::theme::RADIUS_ROW),
                            crate::theme::tint(purple(), 30),
                        );
                        let sel_clip = ui
                            .painter()
                            .with_clip_rect(sel_rect.intersect(ui.clip_rect()));
                        crate::fit::paint_elided(
                            &sel_clip,
                            pos2(sel_rect.left() + 5.0, sel_rect.center().y),
                            Align::Min,
                            // A lost commit has no selector: its whole hash only names the row.
                            if lost { "lost" } else { &entry.selector },
                            font_small(),
                            purple(),
                            sel_w - 10.0,
                        );

                        // 2. Action badge
                        let act_rect = Rect::from_min_size(
                            pos2(act_start, row_rect.center().y - 8.0),
                            vec2(act_w, 16.0),
                        );
                        let act_lower = entry.action.to_lowercase();
                        let fg_color = if act_lower.starts_with("commit") {
                            success()
                        } else if act_lower.starts_with("checkout") {
                            info()
                        } else if act_lower.starts_with("merge") {
                            purple()
                        } else if act_lower.starts_with("rebase")
                            || act_lower.starts_with("cherry-pick")
                        {
                            warning()
                        } else if act_lower.starts_with("reset") {
                            danger()
                        } else if ["pull", "fetch", "branch"]
                            .iter()
                            .any(|action| act_lower.starts_with(action))
                        {
                            accent()
                        } else {
                            text_muted()
                        };
                        let bg_color = crate::theme::tint(fg_color, 35);
                        ui.painter().rect_filled(
                            act_rect,
                            CornerRadius::same(crate::theme::RADIUS_ROW),
                            bg_color,
                        );
                        let act_clip = ui
                            .painter()
                            .with_clip_rect(act_rect.intersect(ui.clip_rect()));
                        crate::fit::paint_elided(
                            &act_clip,
                            pos2(act_rect.left() + 5.0, act_rect.center().y),
                            Align::Min,
                            &entry.action,
                            font_small(),
                            fg_color,
                            act_w - 10.0,
                        );

                        // 3. Short hash
                        let hash_clip = ui.painter().with_clip_rect(
                            Rect::from_min_size(
                                pos2(hash_start, row_rect.top()),
                                vec2(hash_w, row_height),
                            )
                            .intersect(ui.clip_rect()),
                        );
                        crate::fit::paint_elided(
                            &hash_clip,
                            pos2(hash_start, row_rect.center().y),
                            Align::Min,
                            &entry.short_hash,
                            font_small(),
                            text_muted(),
                            hash_w,
                        );

                        // Columns on right: Time and Author
                        let time_clip = ui.painter().with_clip_rect(
                            Rect::from_min_size(
                                pos2(time_x, row_rect.top()),
                                vec2(time_w, row_height),
                            )
                            .intersect(ui.clip_rect()),
                        );
                        crate::fit::paint_elided(
                            &time_clip,
                            pos2(time_x, row_rect.center().y),
                            Align::Min,
                            &crate::inspector::commit_info::relative_age(entry.timestamp, now),
                            font_small(),
                            text_dim(),
                            time_w,
                        );

                        let author_clip = ui.painter().with_clip_rect(
                            Rect::from_min_size(
                                pos2(author_x, row_rect.top()),
                                vec2(author_w, row_height),
                            )
                            .intersect(ui.clip_rect()),
                        );
                        crate::fit::paint_elided(
                            &author_clip,
                            pos2(author_x, row_rect.center().y),
                            Align::Min,
                            &entry.author_name,
                            font_small(),
                            text_muted(),
                            author_w,
                        );

                        // 4. Message
                        let msg_max_w = (time_x - 10.0 - msg_start).max(0.0);
                        if msg_max_w > 0.0 {
                            let msg_clip = ui.painter().with_clip_rect(
                                Rect::from_min_max(
                                    pos2(msg_start, row_rect.top()),
                                    pos2(time_x - 10.0, row_rect.bottom()),
                                )
                                .intersect(ui.clip_rect()),
                            );
                            crate::fit::paint_elided_clipped(
                                &msg_clip,
                                pos2(msg_start, row_rect.center().y),
                                &entry.message,
                                font_small(),
                                if is_selected {
                                    text_bright()
                                } else {
                                    text_primary()
                                },
                            );
                        }

                        if resp.clicked() {
                            requested_action = Some(ReflogAction::SelectCommit(
                                entry.selector.clone(),
                                entry.full_hash.clone(),
                            ));
                        }
                        if resp.double_clicked() && !lost {
                            requested_action =
                                Some(ReflogAction::ViewInGraph(entry.full_hash.clone()));
                        } else if resp.double_clicked() {
                            // Not in the graph, which shows what branches and tags reach.
                            requested_action = Some(ReflogAction::Explain(
                                "A lost commit is not in the graph: right-click it and Create Branch at this Entry… to bring it back".to_string(),
                            ));
                        }

                        let full_h = entry.full_hash.clone();
                        let short_h = entry.short_hash.clone();
                        let sel_text = entry.selector.clone();
                        let lost_stash = lost && entry.action == "stash";
                        let message = entry.message.clone();

                        // Kept by the entry: a new one arrives at the top and moves the rows.
                        let key = ("reflog", &entry.full_hash, entry.timestamp, &entry.message);
                        crate::popup::context_menu(&resp, key, |ui| {
                            ui.set_min_width(220.0);
                            if lost_stash
                                && ui
                                    .button(RESTORE_STASH)
                                    .on_hover_text("Put this stash back at the top of the stash list (git stash store)")
                                    .clicked()
                            {
                                requested_action = Some(ReflogAction::RestoreStash {
                                    hash: full_h.clone(),
                                    message: message.clone(),
                                });
                                crate::popup::close(ui);
                            }
                            if !lost && ui.button("View in Commit Graph").clicked() {
                                requested_action = Some(ReflogAction::ViewInGraph(full_h.clone()));
                                crate::popup::close(ui);
                            }
                            if ui
                                .button(super::graph_jump::SHOW_GRAPH_FROM_HERE)
                                .on_hover_text(super::graph_jump::FROM_HERE_HOVER)
                                .clicked()
                            {
                                requested_action = Some(ReflogAction::ShowGraphFrom(full_h.clone()));
                                crate::popup::close(ui);
                            }
                            if crate::buttons::add_or_why(ui, no_checkout.as_deref(), egui::Button::new(crate::labels::CHECK_OUT_COMMIT))
                                .on_hover_text(format!("Check out {short_h}, with no branch"))
                                .clicked()
                            {
                                requested_action = Some(ReflogAction::Checkout(full_h.clone()));
                                crate::popup::close(ui);
                            }
                            if ui.button("Create Branch at this Entry...").clicked() {
                                requested_action = Some(ReflogAction::CreateBranch {
                                    hash: full_h.clone(),
                                    name: String::new(),
                                });
                                crate::popup::close(ui);
                            }
                            ui.separator();
                            // As from the graph: the branch checked out moves, and with none
                            // (HEAD detached) the reset is off and says why (B1, B6).
                            let reset_why = no_reset.as_deref().or(
                                (current_branch.is_none() && !operation_stopped)
                                    .then_some("HEAD is detached: check out a branch to reset it"),
                            );
                            crate::buttons::ui_or_why(ui, reset_why, |ui| {
                                ui.menu_button(
                                    crate::labels::reset_to_this_entry(
                                        current_branch.as_deref().unwrap_or("HEAD"),
                                    ),
                                    |ui| {
                                        if ui.button(crate::labels::SOFT_RESET).clicked() {
                                            requested_action = Some(ReflogAction::Reset {
                                                hash: full_h.clone(),
                                                mode: "soft",
                                            });
                                            crate::popup::close(ui);
                                        }
                                        if ui.button(crate::labels::MIXED_RESET).clicked() {
                                            requested_action = Some(ReflogAction::Reset {
                                                hash: full_h.clone(),
                                                mode: "mixed",
                                            });
                                            crate::popup::close(ui);
                                        }
                                        if ui
                                            .button(crate::buttons::danger_item(
                                                crate::labels::HARD_RESET,
                                                true,
                                            ))
                                            .clicked()
                                        {
                                            requested_action = Some(ReflogAction::Reset {
                                                hash: full_h.clone(),
                                                mode: "hard",
                                            });
                                            crate::popup::close(ui);
                                        }
                                    },
                                );
                            });
                            ui.separator();
                            if ui.button("Export Entry as Patch...").clicked() {
                                requested_action = Some(ReflogAction::ExportPatch(full_h.clone()));
                                crate::popup::close(ui);
                            }
                            if ui.button("Export Entry as Archive...").clicked() {
                                requested_action =
                                    Some(ReflogAction::ExportArchive(full_h.clone()));
                                crate::popup::close(ui);
                            }
                            ui.separator();
                            if ui.button("Copy Commit Hash").clicked() {
                                requested_action = Some(ReflogAction::CopyHash(full_h.clone()));
                                crate::popup::close(ui);
                            }
                            if !lost && ui.button("Copy Reflog Selector").clicked() {
                                requested_action =
                                    Some(ReflogAction::CopySelector(sel_text.clone()));
                                crate::popup::close(ui);
                            }
                        });
                    }
                });
                self.reflog_state.list_view =
                    (shown.state.clamped_offset().y, shown.inner_rect.height());
            }
        });

        let requested_action = requested_action.filter(|act| {
            let moves = matches!(act, ReflogAction::Checkout(_) | ReflogAction::Reset { .. });
            !moves || !self.refused_unread(crate::app::MOVES)
        });
        if let Some(act) = requested_action {
            match act {
                ReflogAction::SelectCommit(selector, hash) => {
                    self.reflog_state.selected = Some(selector);
                    self.reflog_state.selected_hash = Some(hash.clone());
                    // The graph goes there once it is on screen: the arrows pass by hundreds.
                    self.select_commit_in_graph(hash.clone());
                    self.go_to_once_shown(hash);
                }
                ReflogAction::ViewInGraph(hash) => {
                    self.reflog_state.selected_hash = Some(hash.clone());
                    self.show_in_graph(hash);
                }
                ReflogAction::ShowGraphFrom(hash) => {
                    self.reflog_state.selected_hash = Some(hash.clone());
                    self.show_graph_from(hash);
                }
                ReflogAction::Checkout(hash) => {
                    self.checkout_branch(&hash);
                }
                ReflogAction::CreateBranch { hash, name } => {
                    // A lost commit a branch is made at is found again: it leaves the list, as
                    // one put back in the stash list does (Reload lists it again if the branch
                    // is not made).
                    let lost_view = self
                        .reflog_state
                        .loaded_key
                        .as_deref()
                        .is_some_and(|key| key.ends_with(LOST_COMMITS));
                    if lost_view {
                        self.reflog_state
                            .entries
                            .retain(|entry| entry.full_hash != hash);
                        self.reflog_state.last_filter.clear();
                        self.reflog_state.filtered_indices.clear();
                    }
                    self.open_dialog(
                        self.repo_root.clone(),
                        crate::app::PromptModal::CreateBranch { at: hash, name },
                    );
                }
                ReflogAction::Reset { hash, mode: "hard" } => {
                    self.request_destructive(crate::app::DestructiveAction::HardReset { hash });
                }
                ReflogAction::Reset { hash, mode } => {
                    self.queue_local_job("Resetting", None, move |root| {
                        ctrlgit_core::ops::reset(root, &hash, mode)
                            .map(|_| format!("Reset ({mode}) to {}", &hash[..7.min(hash.len())]))
                            .map_err(|e| format!("Reset failed: {e}"))
                    });
                }
                ReflogAction::Explain(text) => self.set_status(text),
                ReflogAction::CopyHash(hash) => {
                    ui.ctx().copy_text(hash.clone());
                    self.set_status(format!("Copied the commit hash: {hash}"));
                }
                ReflogAction::CopySelector(sel) => {
                    ui.ctx().copy_text(sel.clone());
                    self.set_status(format!("Copied the reflog selector: {sel}"));
                }
                ReflogAction::ExportPatch(hash) => {
                    self.open_export_commit_patch_prompt(&hash, "reflog entry");
                }
                ReflogAction::ExportArchive(hash) => {
                    self.open_export_archive_prompt(&hash);
                }
                ReflogAction::RestoreStash { hash, message } => {
                    // Found again: no longer lost, whatever the list read before.
                    self.reflog_state
                        .entries
                        .retain(|entry| entry.full_hash != hash);
                    self.reflog_state.last_filter.clear();
                    self.reflog_state.filtered_indices.clear();
                    let label = format!("Restoring stash '{message}'");
                    self.queue_local_job(&label, None, move |root| {
                        ctrlgit_core::ops::stash_store(root, &hash, &message)
                            .map(|()| format!("Restored stash '{message}' as stash@{{0}}"))
                            .map_err(|e| format!("Could not restore the stash: {e}"))
                    });
                }
                ReflogAction::CancelLostSearch => {
                    self.reflog_state.stop_lost_search();
                    self.set_status("Stopped looking for lost commits");
                }
                ReflogAction::Refresh => {
                    self.reflog_state.dirty = true;
                    self.load_reflog_if_needed();
                }
            }
        }
    }
}
