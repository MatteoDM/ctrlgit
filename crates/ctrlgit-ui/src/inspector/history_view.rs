//! A file's history: the commits that changed the file,
//! newest first and followed across renames, beside the file's diff in the one selected.

use super::commit_info::avatar;
use super::diff_view::{
    DiffAction, DiffMode, DiffSelectionState, DiffViewOptions, render_diff_viewer,
};
use super::file_tree::{RESTORE_VERSION, SAVE_VERSION_AS};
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
/// How many more frames a jump to the selected row is set again when it did not hold.
const JUMP_RETRIES: u8 = 8;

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
    /// A line history (`git log -L`): the lines (1-based, inclusive) as `start` has them.
    pub lines: Option<(u32, u32)>,
    /// Its diff of the lines in each commit, beside `entries`.
    pub line_diffs: Vec<Arc<str>>,
    /// Scroll the list to the selected row on the next frame.
    reveal: bool,
    /// Scroll the list to the selected row wherever it is: one that isn't drawn can't reveal
    /// itself, as the commit opened from can be anywhere in the list.
    jump: bool,
    /// Frames the jump was set again because the row was not in view after it.
    jump_retries: u8,
    /// The list's scroll offset and height last frame, to bring a row stepped to with the
    /// arrow keys into view: the list draws only the rows in view.
    list_view: (f32, f32),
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
            lines: None,
            line_diffs: Vec::new(),
            reveal: true,
            jump: true,
            jump_retries: 0,
            list_view: (0.0, 0.0),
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

    /// Adds commits of a line history, with their diffs of the lines.
    pub fn append_lines(&mut self, new: Vec<ctrlgit_core::ops::LineHistoryEntry>) {
        let mut entries = Vec::with_capacity(new.len());
        for line in new {
            self.line_diffs.push(Arc::from(line.diff.as_str()));
            entries.push(line.entry);
        }
        self.append(entries);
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
    /// Bring the file back as this commit has it, at its path then.
    RestoreVersion { rev: String, path: String },
    /// Save the file as this commit has it somewhere else.
    SaveVersionAs { rev: String, path: String },
    /// Show the history of the lines selected in the diff (`git log -L`).
    ShowLineHistory,
}

/// The menu of a commit in a file's history: show it, bring the file back as it has it (not
/// when the commit deleted the file), save that version elsewhere. A commit from before a
/// rename has the file under its name then, which the entries say: git restores it there.
fn history_row_menu(
    ui: &mut Ui,
    entry: &FileHistoryEntry,
    path_now: &str,
) -> Option<HistoryAction> {
    let mut action = None;
    if ui.button("Show in Graph").clicked() {
        action = Some(HistoryAction::ShowCommit(entry.hash.clone()));
        crate::popup::close(ui);
    }
    // A merge lists no change of its own (empty status), but has the file all the same.
    if entry.status.starts_with('D') {
        return action;
    }
    ui.separator();
    let restore = if entry.path == path_now {
        RESTORE_VERSION.to_string()
    } else {
        format!("{RESTORE_VERSION} as '{}'", entry.path)
    };
    if ui
        .button(restore)
        .on_hover_text("Bring the file back as this commit has it, staged; its uncommitted changes are replaced")
        .clicked()
    {
        action = Some(HistoryAction::RestoreVersion {
            rev: entry.hash.clone(),
            path: entry.path.clone(),
        });
        crate::popup::close(ui);
    }
    if ui
        .button(SAVE_VERSION_AS)
        .on_hover_text("Save the file as this commit has it to another place; nothing in the repository changes")
        .clicked()
    {
        action = Some(HistoryAction::SaveVersionAs {
            rev: entry.hash.clone(),
            path: entry.path.clone(),
        });
        crate::popup::close(ui);
    }
    if ui.button("Copy Commit Hash").clicked() {
        crate::buttons::copy_with_status(
            ui.ctx(),
            entry.hash.clone(),
            format!("Copied the commit hash: {}", entry.hash),
        );
        crate::popup::close(ui);
    }
    action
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
                        egui::RichText::new(if state.lines.is_some() {
                            "No commit changed these lines."
                        } else {
                            "No commit has this file yet."
                        })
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
            let mut count = format!(
                "{} commit{}",
                entries.len(),
                if entries.len() == 1 { "" } else { "s" }
            );
            match state.lines {
                Some((start, end)) if start == end => count.push_str(&format!(" of line {start}")),
                Some((start, end)) => count.push_str(&format!(" of lines {start}–{end}")),
                None => {}
            }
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
        let row_step = row_h + ui.spacing().item_spacing.y;
        let jumped = std::mem::take(&mut state.jump);
        if jumped {
            // A jump set past last frame's end (the commit opened from, in a batch read after
            // the first rows) must not spring back towards it: on a slow frame it went all the
            // way back. Only on the frames that jump: a trackpad still bounces at the edges.
            ui.spacing_mut().scroll.kinetic.rubber_band = false;
            list = list.vertical_scroll_offset(state.selected as f32 * row_step);
        } else if std::mem::take(&mut state.reveal) {
            let (offset, view_h) = state.list_view;
            if let Some(offset) =
                super::panel_kit::reveal_row_offset(state.selected, row_step, offset, view_h)
            {
                list = list.vertical_scroll_offset(offset);
            }
        }
        let shown = list.show_rows(ui, row_h, entries.len(), |ui, rows| {
            for index in rows {
                let entry = &entries[index];
                let selected = index == state.selected;
                let (rect, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click());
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
                crate::popup::context_menu(&response, ("file-history", &entry.hash), |ui| {
                    if let Some(chosen) = history_row_menu(ui, entry, &state.path) {
                        action = Some(chosen);
                    }
                });
            }
        });
        // egui can still move an offset set this frame: a scroll animation running toward
        // another row goes on, and a list that grew this frame is held to last frame's bounds
        // (seen on Windows under load: the list left at the top). Set again until the row is in
        // view, a few frames at most, so it never fights the user's own scrolling.
        state.list_view = (shown.state.clamped_offset().y, shown.inner_rect.height());
        if jumped {
            let top = shown.state.clamped_offset().y;
            let row_top = state.selected as f32 * row_step;
            let in_view =
                row_top + 1.0 >= top && row_top + row_h <= top + shown.inner_rect.height() + 1.0;
            if in_view || state.jump_retries >= JUMP_RETRIES {
                state.jump_retries = 0;
            } else {
                state.jump_retries += 1;
                state.jump = true;
                ui.ctx().request_repaint();
            }
        }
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
                match render_diff_viewer(
                    ui,
                    &diff,
                    &entry.path,
                    mode,
                    &mut state.diff_selection,
                    false,
                    false,
                    options,
                ) {
                    Some(DiffAction::ShowLineHistory) => {
                        action = Some(HistoryAction::ShowLineHistory);
                    }
                    Some(DiffAction::ClearSelection) => state.diff_selection.clear_selection(),
                    _ => {}
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(number: usize) -> FileHistoryEntry {
        FileHistoryEntry {
            hash: format!("{number:040x}"),
            parents: Vec::new(),
            author: "A".into(),
            email: "a@example.invalid".into(),
            date: 1_700_000_000 + number as i64,
            subject: format!("step {number}"),
            status: "M".into(),
            path: "long.txt".into(),
            old_path: None,
        }
    }

    /// The texts a frame painted. Each frame lasts a second, as on a machine too busy to draw:
    /// egui's scrolling moves by how long a frame took.
    fn painted(ctx: &egui::Context, state: &mut FileHistoryState) -> Vec<String> {
        let mut mode = DiffMode::Unified;
        let options = DiffViewOptions {
            word_wrap: false,
            ignore_trim_whitespace: false,
            whitespace_only_hidden: false,
            ..Default::default()
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(1200.0, 700.0),
            )),
            time: Some(ctx.input(|i| i.time) + 1.0),
            predicted_dt: 1.0,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            render_file_history(ui, state, &mut mode, options, &mut |_, _| {});
        });
        output.textures_delta.clear();
        fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(text) => out.push(text.galley.text().to_string()),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in &output.shapes {
            texts(&clipped.shape, &mut out);
        }
        out
    }

    /// The commit a history was opened from can come in a later batch than the first rows. The
    /// jump to it was set while the list's scroll area still had the bounds of the rows before,
    /// and egui's rubber band pulled it back to them, the more the longer the frame: on a busy
    /// machine the list stayed at the first rows (`e2e_a_commit_deep_in_the_history_is_brought_into_view`
    /// failed so under a full parallel run on Windows).
    #[test]
    fn the_commit_opened_from_is_brought_into_view_when_it_comes_in_a_later_batch() {
        let ctx = egui::Context::default();
        // Newest first: "step 59" at the top, "step 0" (the commit opened from) at the bottom.
        let mut state = FileHistoryState::new("long.txt", Some(entry(0).hash), 1);
        state.append((30..60).rev().map(entry).collect());
        state.settle();
        for _ in 0..3 {
            painted(&ctx, &mut state);
        }
        state.append((0..30).rev().map(entry).collect());
        assert!(state.settle(), "the commit opened from is found");
        assert_eq!(state.selected, 59);
        let mut shown = Vec::new();
        for _ in 0..3 {
            shown = painted(&ctx, &mut state);
        }
        let row = |subject: &str| shown.iter().any(|text| text == subject);
        assert!(row("step 0") && !row("step 59"), "{shown:?}");
    }
}
