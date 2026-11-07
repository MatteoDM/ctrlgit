//! A file's history, as GitKraken's File History shows it: the commits that changed the file,
//! newest first and followed across renames, beside the file's diff in the one selected.

use super::commit_info::avatar;
use super::diff_view::{DiffMode, DiffSelectionState, DiffViewOptions, render_diff_viewer};
use super::image_diff::is_image_path;
use crate::theme::*;
use ctrlgit_core::types::{FileHistoryEntry, FileHistoryStart};
use egui::{Key, Modifiers, Sense, Ui, vec2};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long the first diff waits for the commit it was opened from to come along, instead of
/// reading the newest commit's diff for an instant.
pub const VIEWED_COMMIT_WAIT: Duration = Duration::from_millis(250);

/// The history of one file, as it is read, and the diff of the commit selected in it. Dropping
/// it ends the reading.
pub struct FileHistoryState {
    pub path: String,
    /// The commit whose diff it was opened from, selected in the list; `None` from the working
    /// tree or the file view, which see the history of `HEAD`.
    pub at: Option<String>,
    /// Where it is read from, once known.
    pub start: Option<FileHistoryStart>,
    /// The commits read so far; `None` until the first one, or the end of the reading. In an
    /// `Arc` for the frames to look at it without copying it.
    pub entries: Option<Result<Arc<Vec<FileHistoryEntry>>, String>>,
    /// Git is still walking the history.
    pub loading: bool,
    pub selected: usize,
    /// The selected commit's diff of the file: (commit, diff or why there is none); `None`
    /// while it is read.
    pub diff: Option<(String, Result<Arc<str>, String>)>,
    pub diff_selection: DiffSelectionState,
    /// This reading of the history, so that the answers of an earlier one are dropped.
    pub request: u64,
    /// The same for the diff of the selected commit.
    pub diff_request: u64,
    /// Ends the reading.
    pub cancel: Arc<AtomicBool>,
    /// Scroll the list to the selected row on the next frame.
    reveal: bool,
    /// Scroll the list to the selected row wherever it is: one that isn't drawn can't reveal
    /// itself, as the commit opened from can be anywhere in the list.
    jump: bool,
    /// `at` is still to be found, and the user hasn't chosen another commit meanwhile.
    awaiting_viewed: bool,
    /// How far `at` was looked for.
    searched: usize,
    /// A diff was asked for.
    diff_started: bool,
    opened: Instant,
}

impl Drop for FileHistoryState {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl FileHistoryState {
    pub fn new(path: &str, at: Option<String>, request: u64) -> Self {
        let awaiting_viewed = at.is_some();
        Self {
            path: path.to_string(),
            at,
            start: None,
            entries: None,
            loading: true,
            selected: 0,
            diff: None,
            diff_selection: DiffSelectionState::default(),
            request,
            diff_request: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            reveal: true,
            jump: true,
            awaiting_viewed,
            searched: 0,
            diff_started: false,
            opened: Instant::now(),
        }
    }

    /// The entry selected, once it is read.
    pub fn selected_entry(&self) -> Option<&FileHistoryEntry> {
        self.entries.as_ref()?.as_ref().ok()?.get(self.selected)
    }

    /// Adds commits that were read.
    pub fn append(&mut self, new: Vec<FileHistoryEntry>) {
        match &mut self.entries {
            Some(Ok(entries)) => Arc::make_mut(entries).extend(new),
            _ => self.entries = Some(Ok(Arc::new(new))),
        }
    }

    /// The reading ended. An error after some commits is for the caller to tell.
    pub fn finish(&mut self, result: Result<(), String>) -> Option<String> {
        self.loading = false;
        match (result, &self.entries) {
            (Err(error), Some(Ok(entries))) if !entries.is_empty() => return Some(error),
            (Err(error), _) => self.entries = Some(Err(error)),
            (Ok(()), None) => self.entries = Some(Ok(Arc::default())),
            (Ok(()), Some(_)) => {}
        }
        None
    }

    /// Moves the selection to the commit opened from once it comes along. True when the
    /// selected commit's diff is to be read: a commit that shows up after it gets there.
    pub fn settle(&mut self) -> bool {
        let Some(Ok(entries)) = &self.entries else {
            return false;
        };
        if self.awaiting_viewed {
            let viewed = entries[self.searched..]
                .iter()
                .position(|e| Some(&e.hash) == self.at.as_ref());
            if let Some(found) = viewed {
                self.selected = self.searched + found;
                self.awaiting_viewed = false;
                self.diff_started = true;
                self.reveal = true;
                self.jump = true;
                return true;
            }
            self.searched = entries.len();
        }
        if self.diff_started || entries.is_empty() || self.waits_for_viewed() {
            return false;
        }
        self.diff_started = true;
        true
    }

    /// The first diff is held back for the commit opened from.
    pub fn waits_for_viewed(&self) -> bool {
        self.awaiting_viewed
            && !self.diff_started
            && self.loading
            && self.opened.elapsed() < VIEWED_COMMIT_WAIT
    }

    /// The user went to another commit, which stays selected whatever is read next.
    fn select(&mut self, index: usize) {
        self.selected = index;
        self.awaiting_viewed = false;
        self.diff_started = true;
    }
}

/// What the history view asks the app for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryAction {
    /// Read the diff of the entry now selected.
    LoadDiff,
    /// Show this commit in the graph.
    ShowCommit(String),
    /// Read the history from this reference instead.
    ReadFrom(String),
}

/// A reference's name as the graph shows it.
fn branch_name(reference: &str) -> &str {
    reference
        .strip_prefix("refs/heads/")
        .or_else(|| reference.strip_prefix("refs/remotes/"))
        .unwrap_or(reference)
}

fn relative_date(seconds: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let ago = (now - seconds).max(0);
    match ago {
        0..=59 => "just now".to_string(),
        60..=3599 => format!("{} min ago", ago / 60),
        3600..=86_399 => format!("{} h ago", ago / 3600),
        86_400..=2_591_999 => format!("{} days ago", ago / 86_400),
        _ => chrono::DateTime::from_timestamp(seconds, 0)
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
    }
}

/// Says what the history is read from when it isn't `HEAD`, where the choice is not obvious, and
/// lets another branch that holds the commit be chosen.
fn render_history_source(ui: &mut Ui, state: &FileHistoryState) -> Option<String> {
    let start = state.start.as_ref()?;
    match &start.branches[..] {
        [] if start.rev == "HEAD" => None,
        [] => {
            let short = &start.rev[..7.min(start.rev.len())];
            ui.label(
                egui::RichText::new(format!("up to {short}"))
                    .font(font_small())
                    .color(text_dim()),
            )
            .on_hover_text("No branch holds this commit: the history is the one it has behind it");
            None
        }
        [branch] => {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("on {}", branch_name(branch)))
                        .font(font_small())
                        .color(text_dim()),
                )
                .truncate(),
            );
            None
        }
        branches => {
            let mut chosen = None;
            let combo = egui::ComboBox::from_id_salt("file_history_branch")
                .selected_text(egui::RichText::new(branch_name(&start.rev)).font(font_small()))
                .truncate()
                .show_ui(ui, |ui| {
                    for branch in branches {
                        if ui
                            .selectable_label(*branch == start.rev, branch_name(branch))
                            .clicked()
                            && *branch != start.rev
                        {
                            chosen = Some(branch.clone());
                        }
                    }
                });
            combo
                .response
                .on_hover_text("The history is read from this branch: others hold the commit too");
            chosen
        }
    }
}

/// Draws the history: the commits on the left, the selected one's diff of the file on the
/// right. `↑`/`↓` move through the commits; a double click shows one in the graph.
pub fn render_file_history(
    ui: &mut Ui,
    state: &mut FileHistoryState,
    mode: &mut DiffMode,
    options: DiffViewOptions,
    image_diff: &mut dyn FnMut(&mut Ui, &FileHistoryEntry),
) -> Option<HistoryAction> {
    let mut action = None;
    let entries = match &state.entries {
        None => {
            ui.centered_and_justified(|ui| ui.spinner());
            return None;
        }
        Some(Err(error)) => {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label(
                    egui::RichText::new(format!(
                        "Git could not read the history of '{}'.",
                        state.path
                    ))
                    .font(font_heading())
                    .color(danger()),
                );
                ui.label(
                    egui::RichText::new(error)
                        .font(font_small())
                        .color(text_muted()),
                );
            });
            return None;
        }
        Some(Ok(entries)) if entries.is_empty() => {
            if state.loading {
                ui.centered_and_justified(|ui| ui.spinner());
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.label(
                        egui::RichText::new("No commit has this file yet.")
                            .font(font_body())
                            .color(text_muted()),
                    );
                });
            }
            return None;
        }
        Some(Ok(entries)) => Arc::clone(entries),
    };

    if !ui.ctx().egui_wants_keyboard_input() {
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) && state.selected + 1 < entries.len()
            {
                state.select(state.selected + 1);
                state.reveal = true;
                action = Some(HistoryAction::LoadDiff);
            } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) && state.selected > 0 {
                state.select(state.selected - 1);
                state.reveal = true;
                action = Some(HistoryAction::LoadDiff);
            }
        });
    }

    let available = ui.available_rect_before_wrap();
    let list_w = (available.width() * 0.32).clamp(220.0, 420.0);
    let list_rect = egui::Rect::from_min_size(available.min, vec2(list_w, available.height()));
    let diff_rect = egui::Rect::from_min_max(
        egui::pos2(list_rect.right() + 1.0, available.top()),
        available.max,
    );
    ui.painter().vline(
        list_rect.right() + 0.5,
        available.y_range(),
        egui::Stroke::new(1.0, diff_gutter_sep()),
    );

    ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
        ui.horizontal(|ui| {
            let count = format!(
                "{} commit{}",
                entries.len(),
                if entries.len() == 1 { "" } else { "s" }
            );
            ui.label(
                egui::RichText::new(count)
                    .font(font_small())
                    .color(text_dim()),
            );
            if state.loading {
                ui.add(egui::Spinner::new().size(ui_px(12.0)))
                    .on_hover_text("Reading the rest of the history");
            }
            if let Some(chosen) = render_history_source(ui, state) {
                action = Some(HistoryAction::ReadFrom(chosen));
            }
        });
        let row_h = ui_px(44.0);
        let mut list = egui::ScrollArea::vertical()
            .id_salt(("file_history_list", &state.path))
            .auto_shrink([false, false]);
        if std::mem::take(&mut state.jump) {
            list = list.vertical_scroll_offset(
                state.selected as f32 * (row_h + ui.spacing().item_spacing.y),
            );
        }
        list.show_rows(ui, row_h, entries.len(), |ui, rows| {
            for index in rows {
                let entry = &entries[index];
                let selected = index == state.selected;
                let (rect, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
                if state.reveal && selected {
                    response.scroll_to_me(None);
                    state.reveal = false;
                }
                let fill = if selected {
                    bg_selected()
                } else if response.hovered() {
                    bg_hover()
                } else {
                    egui::Color32::TRANSPARENT
                };
                ui.painter().rect_filled(rect, 0.0, fill);
                let mut child =
                    ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 4.0))));
                child.horizontal(|ui| {
                    avatar(ui, &entry.author, &entry.email, 26.0);
                    ui.vertical(|ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&entry.subject).font(font_body()).color(
                                    if selected {
                                        text_bright()
                                    } else {
                                        text_primary()
                                    },
                                ),
                            )
                            .truncate()
                            .selectable(false),
                        );
                        let mut details = format!(
                            "{} · {} · {}",
                            &entry.hash[..7.min(entry.hash.len())],
                            entry.author,
                            relative_date(entry.date)
                        );
                        if let Some(old) = &entry.old_path {
                            let how = if entry.status == "C" {
                                "copied"
                            } else {
                                "renamed"
                            };
                            details = format!("{details} · {how} from {old}");
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(details)
                                    .font(font_small())
                                    .color(text_dim()),
                            )
                            .truncate()
                            .selectable(false),
                        );
                    });
                });
                let response = response.on_hover_text(format!(
                    "{}\n{}\nDouble-click to show it in the graph",
                    entry.hash, entry.subject
                ));
                if response.clicked() && !selected {
                    state.select(index);
                    action = Some(HistoryAction::LoadDiff);
                }
                if response.double_clicked() {
                    action = Some(HistoryAction::ShowCommit(entry.hash.clone()));
                }
            }
        });
    });

    ui.scope_builder(egui::UiBuilder::new().max_rect(diff_rect), |ui| {
        let Some(entry) = entries.get(state.selected) else {
            return;
        };
        if is_image_path(&entry.path) {
            if state.waits_for_viewed() {
                ui.centered_and_justified(|ui| ui.spinner());
            } else {
                image_diff(ui, entry);
            }
            return;
        }
        match &state.diff {
            Some((hash, Ok(diff))) if *hash == entry.hash => {
                let diff = diff.clone();
                // The diff of a commit: nothing to stage.
                render_diff_viewer(
                    ui,
                    &diff,
                    &entry.path,
                    mode,
                    &mut state.diff_selection,
                    false,
                    false,
                    options,
                );
            }
            Some((hash, Err(error))) if *hash == entry.hash => {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.label(
                        egui::RichText::new(error)
                            .font(font_small())
                            .color(text_muted()),
                    );
                });
            }
            _ => {
                ui.centered_and_justified(|ui| ui.spinner());
            }
        }
    });
    ui.advance_cursor_after_rect(available);
    action
}
