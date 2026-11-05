//! A file's history, as GitKraken's File History shows it: the commits that changed the file,
//! newest first and followed across renames, beside the file's diff in the one selected.

use super::commit_info::avatar;
use super::diff_view::{DiffMode, DiffSelectionState, DiffViewOptions, render_diff_viewer};
use crate::theme::*;
use ctrlgit_core::types::FileHistoryEntry;
use egui::{Key, Modifiers, Sense, Ui, vec2};
use std::sync::Arc;

/// At most this many commits are listed.
pub const HISTORY_LIMIT: usize = 2000;

/// The history of one file and the diff of the commit selected in it.
pub struct FileHistoryState {
    pub path: String,
    /// The commit whose diff it was opened from, selected in the list; `None` from the working
    /// tree or the file view, which see the history of `HEAD`.
    pub at: Option<String>,
    /// `None` while git reads it.
    pub entries: Option<Result<Vec<FileHistoryEntry>, String>>,
    pub selected: usize,
    /// The selected commit's diff of the file: (commit, diff or why there is none); `None`
    /// while it is read.
    pub diff: Option<(String, Result<Arc<str>, String>)>,
    pub diff_selection: DiffSelectionState,
    /// Bumped by each request, so that late answers are dropped.
    pub request: u64,
    /// Scroll the list to the selected row on the next frame.
    reveal: bool,
    /// Scroll the list to the selected row wherever it is: one that isn't drawn can't reveal
    /// itself, as the commit opened from can be anywhere in the list.
    jump: bool,
}

impl FileHistoryState {
    pub fn new(path: &str, at: Option<String>) -> Self {
        Self {
            path: path.to_string(),
            at,
            entries: None,
            selected: 0,
            diff: None,
            diff_selection: DiffSelectionState::default(),
            request: 0,
            reveal: true,
            jump: true,
        }
    }

    /// Takes the history as read, with the commit it was opened from selected.
    pub fn set_entries(&mut self, entries: Result<Vec<FileHistoryEntry>, String>) {
        let viewed = entries.as_ref().ok().and_then(|e| e.iter().position(|entry| Some(&entry.hash) == self.at.as_ref()));
        self.selected = viewed.unwrap_or(0);
        self.entries = Some(entries);
    }

    /// The entry selected, once the history is read.
    pub fn selected_entry(&self) -> Option<&FileHistoryEntry> {
        self.entries.as_ref()?.as_ref().ok()?.get(self.selected)
    }
}

/// What the history view asks the app for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryAction {
    /// Read the diff of the entry now selected.
    LoadDiff,
    /// Show this commit in the graph.
    ShowCommit(String),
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

/// Draws the history: the commits on the left, the selected one's diff of the file on the
/// right. `↑`/`↓` move through the commits; a double click shows one in the graph.
pub fn render_file_history(
    ui: &mut Ui,
    state: &mut FileHistoryState,
    mode: &mut DiffMode,
    options: DiffViewOptions,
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
                ui.label(egui::RichText::new(format!("Git could not read the history of '{}'.", state.path)).font(font_heading()).color(danger()));
                ui.label(egui::RichText::new(error).font(font_small()).color(text_muted()));
            });
            return None;
        }
        Some(Ok(entries)) if entries.is_empty() => {
            ui.vertical_centered(|ui| {
                ui.add_space(40.0);
                ui.label(egui::RichText::new("No commit has this file yet.").font(font_body()).color(text_muted()));
            });
            return None;
        }
        Some(Ok(entries)) => entries.clone(),
    };

    if !ui.ctx().egui_wants_keyboard_input() {
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) && state.selected + 1 < entries.len() {
                state.selected += 1;
                state.reveal = true;
                action = Some(HistoryAction::LoadDiff);
            } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) && state.selected > 0 {
                state.selected -= 1;
                state.reveal = true;
                action = Some(HistoryAction::LoadDiff);
            }
        });
    }

    let available = ui.available_rect_before_wrap();
    let list_w = (available.width() * 0.32).clamp(220.0, 420.0);
    let list_rect = egui::Rect::from_min_size(available.min, vec2(list_w, available.height()));
    let diff_rect = egui::Rect::from_min_max(egui::pos2(list_rect.right() + 1.0, available.top()), available.max);
    ui.painter().vline(list_rect.right() + 0.5, available.y_range(), egui::Stroke::new(1.0, diff_gutter_sep()));

    ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
        ui.label(
            egui::RichText::new(format!(
                "{} commit{}{}",
                entries.len(),
                if entries.len() == 1 { "" } else { "s" },
                if entries.len() >= HISTORY_LIMIT { " (the most recent)" } else { "" }
            ))
            .font(font_small())
            .color(text_dim()),
        );
        let row_h = ui_px(44.0);
        let mut list = egui::ScrollArea::vertical().id_salt(("file_history_list", &state.path)).auto_shrink([false, false]);
        if std::mem::take(&mut state.jump) {
            list = list.vertical_scroll_offset(state.selected as f32 * (row_h + ui.spacing().item_spacing.y));
        }
        list.show_rows(
            ui,
            row_h,
            entries.len(),
            |ui, rows| {
                for index in rows {
                    let entry = &entries[index];
                    let selected = index == state.selected;
                    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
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
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(8.0, 4.0))));
                    child.horizontal(|ui| {
                        avatar(ui, &entry.author, &entry.email, 26.0);
                        ui.vertical(|ui| {
                            ui.add(egui::Label::new(egui::RichText::new(&entry.subject).font(font_body()).color(if selected { text_bright() } else { text_primary() })).truncate().selectable(false));
                            let mut details = format!("{} · {} · {}", &entry.hash[..7.min(entry.hash.len())], entry.author, relative_date(entry.date));
                            if let Some(old) = &entry.old_path {
                                let how = if entry.status == "C" { "copied" } else { "renamed" };
                                details = format!("{details} · {how} from {old}");
                            }
                            ui.add(egui::Label::new(egui::RichText::new(details).font(font_small()).color(text_dim())).truncate().selectable(false));
                        });
                    });
                    let response = response.on_hover_text(format!("{}\n{}\nDouble-click to show it in the graph", entry.hash, entry.subject));
                    if response.clicked() && !selected {
                        state.selected = index;
                        action = Some(HistoryAction::LoadDiff);
                    }
                    if response.double_clicked() {
                        action = Some(HistoryAction::ShowCommit(entry.hash.clone()));
                    }
                }
            },
        );
    });

    ui.scope_builder(egui::UiBuilder::new().max_rect(diff_rect), |ui| {
        let Some(entry) = entries.get(state.selected) else { return };
        match &state.diff {
            Some((hash, Ok(diff))) if *hash == entry.hash => {
                let diff = diff.clone();
                // The diff of a commit: nothing to stage.
                render_diff_viewer(ui, &diff, &entry.path, mode, &mut state.diff_selection, false, false, options);
            }
            Some((hash, Err(error))) if *hash == entry.hash => {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.label(egui::RichText::new(error).font(font_small()).color(text_muted()));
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
