//! The interactive rebase editor, shown in place of the graph: one row per commit with its
//! action (pick, reword, edit, squash, fixup, drop) and an optional command run after it
//! (`exec`), reordered by dragging or with the keyboard, and the new message of each reworded
//! commit edited in place. Several rows can be selected (Ctrl/Cmd+click, Shift+click,
//! Shift+↑/↓): the action keys, Delete and the action menu of a selected row act on all of them.

use crate::icons::Codicon;
use crate::inspector::commit_info::avatar;
use crate::theme::*;
use ctrlgit_core::interactive_rebase::{PlanCommit, PlanStep, RebaseAction, RebaseTarget};
use egui::{Color32, CornerRadius, Key, Modifiers, RichText, Sense, Stroke, vec2};
use std::collections::HashSet;

/// The outer width of a row's action menu.
const ACTION_BOX_WIDTH: f32 = 88.0;
/// The room after the action menu.
const ACTION_GAP: f32 = 6.0;
const AVATAR_SIZE: f32 = 22.0;
/// The least a subject is given beside the rest of its row; with less, the row takes two lines.
const SUBJECT_MIN_WIDTH: f32 = 120.0;
/// The footer's buttons are at least this wide.
const BUTTON_MIN_WIDTH: f32 = 96.0;
/// Below this width (about 130 points between the sidebar and the inspector at their narrowest,
/// in a window of 470 points: about 930 pixels at CtrlGit's largest zoom) the header says its
/// title and the force push on one line each.
const NARROW_WIDTH: f32 = 200.0;
/// The least height the commits keep, a row on three lines: with less, the header scrolls with
/// them, and the footer stays in the window.
const LIST_MIN_HEIGHT: f32 = 90.0;
const AUTOSQUASH: &str = "\u{E2DE} Autosquash";
const AUTOSQUASH_HOVER: &str = "Automatically arrange and mark fixup! and squash! commits";

const ACTIONS: [RebaseAction; 7] = [
    RebaseAction::Pick,
    RebaseAction::Reword,
    RebaseAction::Edit,
    RebaseAction::Squash,
    RebaseAction::Fixup,
    RebaseAction::FixupUseMessage,
    RebaseAction::Drop,
];

/// What the editor replays, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebaseEditorKind {
    /// Selected commits applied on top of HEAD (`onto` names it: the branch or a short hash).
    CherryPick { onto: String },
    /// The current branch rewritten from `base` (`None`: from its root commit).
    Branch {
        branch: String,
        base: Option<String>,
        base_label: String,
        /// Some rewritten commit is already on a remote branch.
        published: bool,
    },
    /// `branch`'s commits that `onto` (a local or remote branch) lacks replayed onto `tip`, the
    /// commit `onto` pointed at when the plan was read: `git rebase -i <onto>`.
    Onto {
        branch: String,
        onto: String,
        tip: String,
        /// Some rewritten commit is already on a remote branch.
        published: bool,
        /// `branch` was not checked out when the plan was read: Start checks it out first, as
        /// `git rebase -i <onto> <branch>` does.
        checkout: bool,
    },
}

#[derive(Debug, Clone)]
pub struct RebaseEditorRow {
    pub commit: PlanCommit,
    pub action: RebaseAction,
    /// The message a reworded commit gets.
    pub message: String,
    /// A command run once the commit is applied (`exec`); empty for none.
    pub exec: String,
    /// The command box is shown (it stays while empty, until closed).
    pub exec_open: bool,
}

pub struct RebaseEditorState {
    pub kind: RebaseEditorKind,
    /// Newest first, like the graph; the steps run bottom to top.
    pub rows: Vec<RebaseEditorRow>,
    original: Vec<RebaseEditorRow>,
    /// The row with the cursor: where the arrows move from and what Ctrl+↑/↓ moves.
    pub selected: usize,
    /// The commits of a selection of several rows, by hash (rows move); empty when only
    /// [`Self::selected`] is.
    pub marked: HashSet<String>,
    /// Where Shift+click and Shift+↑/↓ stretch the selection from.
    anchor: usize,
    dragging: Option<usize>,
    focus_message: Option<usize>,
    focus_exec: Option<usize>,
    /// A message box had the keyboard focus in the last frame.
    editing_message: bool,
    /// Where each row was drawn in the last frame.
    row_rects: Vec<egui::Rect>,
    /// The arrow keys moved the selection (or the selected row): scroll it into view.
    reveal: bool,
    /// Height of the footer in the last frame: the shortcuts wrap in a narrow window.
    footer_height: f32,
    /// Height of the header the last time it was drawn above the commits.
    header_height: f32,
    /// Width of the footer's buttons in the last frame.
    buttons_width: f32,
    /// The repository's hooks and the operation they run for, said in the header before the
    /// rebase starts (*Hooks run here: pre-rebase, prepare-commit-msg*).
    pub hooks: Option<(
        ctrlgit_core::hooks::RepoHooks,
        ctrlgit_core::hooks::HookedOperation,
    )>,
}

pub enum RebaseEditorAction {
    Start,
    Cancel,
}

impl RebaseEditorState {
    /// `commits` oldest first; those in `reword` start as Reword with their message focused.
    pub fn new(kind: RebaseEditorKind, commits: Vec<PlanCommit>, reword: &HashSet<String>) -> Self {
        let rows: Vec<RebaseEditorRow> = commits
            .into_iter()
            .rev()
            .map(|commit| RebaseEditorRow {
                action: if reword.contains(&commit.hash) {
                    RebaseAction::Reword
                } else {
                    RebaseAction::Pick
                },
                message: commit.message.clone(),
                exec: String::new(),
                exec_open: false,
                commit,
            })
            .collect();
        let first_reword = rows
            .iter()
            .position(|row| row.action == RebaseAction::Reword);
        Self {
            kind,
            original: rows.clone(),
            rows,
            selected: first_reword.unwrap_or(0),
            marked: HashSet::new(),
            anchor: first_reword.unwrap_or(0),
            dragging: None,
            focus_message: first_reword,
            focus_exec: None,
            editing_message: false,
            row_rects: Vec::new(),
            reveal: false,
            footer_height: 64.0,
            header_height: 0.0,
            buttons_width: 480.0,
            hooks: None,
        }
    }

    pub fn target(&self) -> RebaseTarget {
        match &self.kind {
            RebaseEditorKind::CherryPick { .. } => RebaseTarget::OntoHead,
            RebaseEditorKind::Branch { base, .. } => RebaseTarget::Branch { base: base.clone() },
            RebaseEditorKind::Onto {
                branch, onto, tip, ..
            } => RebaseTarget::Onto {
                branch: branch.clone(),
                onto: onto.clone(),
                tip: tip.clone(),
            },
        }
    }

    /// The steps in the order they run (oldest first).
    pub fn steps(&self) -> Vec<PlanStep> {
        self.rows
            .iter()
            .rev()
            .map(|row| PlanStep {
                hash: row.commit.hash.clone(),
                action: row.action,
                message: (row.action == RebaseAction::Reword).then(|| row.message.clone()),
                exec: Some(row.exec.trim().to_string()).filter(|c| !c.is_empty()),
            })
            .collect()
    }

    /// Whether the plan differs from the one the editor opened with (order, actions, messages).
    pub fn is_modified(&self) -> bool {
        self.rows.len() != self.original.len()
            || self.rows.iter().zip(&self.original).any(|(row, original)| {
                row.commit.hash != original.commit.hash
                    || row.action != original.action
                    || row.message != original.message
                    || row.exec.trim() != original.exec.trim()
            })
    }

    pub fn reset(&mut self) {
        self.rows = self.original.clone();
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.marked.clear();
        self.anchor = self.selected;
    }

    /// Sets the commits of `hashes` to Drop, as the plan the editor opens with (Reset comes
    /// back to it), and selects them: *Review in Rebase Editor…* of *Drop Commits*.
    pub fn preset_drops(&mut self, hashes: &HashSet<String>) {
        self.preset(hashes, RebaseAction::Drop);
    }

    /// Sets the commits of `hashes` but the oldest to Squash, which melds each into the one
    /// before it and so all into the oldest, as the plan the editor opens with, and selects
    /// them: *Squash N Commits…* of the graph's menu.
    pub fn preset_squash(&mut self, hashes: &HashSet<String>) {
        // The rows are newest first: the oldest is the last of them.
        let oldest = self
            .rows
            .iter()
            .rev()
            .find(|row| hashes.contains(&row.commit.hash))
            .map(|row| row.commit.hash.clone());
        let squashed: HashSet<String> = hashes
            .iter()
            .filter(|hash| Some(*hash) != oldest.as_ref())
            .cloned()
            .collect();
        self.preset(&squashed, RebaseAction::Squash);
    }

    /// Sets the commits of `hashes` to `action` in the plan the editor opens with, and selects
    /// them.
    fn preset(&mut self, hashes: &HashSet<String>, action: RebaseAction) {
        for row in self.rows.iter_mut().chain(self.original.iter_mut()) {
            if hashes.contains(&row.commit.hash) {
                row.action = action;
            }
        }
        let chosen: Vec<usize> = (0..self.rows.len())
            .filter(|&index| hashes.contains(&self.rows[index].commit.hash))
            .collect();
        if let Some(&first) = chosen.first() {
            self.selected = first;
            self.anchor = first;
            self.reveal = true;
        }
        self.marked = if chosen.len() > 1 {
            chosen
                .iter()
                .map(|&index| self.rows[index].commit.hash.clone())
                .collect()
        } else {
            HashSet::new()
        };
    }

    /// The rows the action keys, Delete and the action menu act on: those of a selection of
    /// several, or the one with the cursor.
    pub fn selection(&self) -> Vec<usize> {
        if self.marked.is_empty() {
            return (self.selected < self.rows.len())
                .then_some(self.selected)
                .into_iter()
                .collect();
        }
        (0..self.rows.len())
            .filter(|&index| self.marked.contains(&self.rows[index].commit.hash))
            .collect()
    }

    fn is_selected(&self, index: usize) -> bool {
        if self.marked.is_empty() {
            index == self.selected
        } else {
            self.rows
                .get(index)
                .is_some_and(|row| self.marked.contains(&row.commit.hash))
        }
    }

    /// Selects row `index` alone.
    fn select_only(&mut self, index: usize) {
        self.marked.clear();
        self.selected = index;
        self.anchor = index;
    }

    /// Ctrl/Cmd+click: adds row `index` to the selection, or takes it out.
    fn toggle_selected(&mut self, index: usize) {
        if index >= self.rows.len() {
            return;
        }
        if self.marked.is_empty()
            && let Some(row) = self.rows.get(self.selected)
        {
            self.marked.insert(row.commit.hash.clone());
        }
        let hash = self.rows[index].commit.hash.clone();
        if !self.marked.remove(&hash) {
            self.marked.insert(hash);
        }
        self.selected = index;
        self.anchor = index;
        if self.marked.len() == 1 {
            // One row left: the cursor's, as a plain click.
            let only = self.selection();
            self.marked.clear();
            if let Some(&row) = only.first() {
                self.selected = row;
                self.anchor = row;
            }
        }
    }

    /// Shift+click, Shift+↑/↓: the rows from the anchor to `index`.
    fn select_range(&mut self, index: usize) {
        if index >= self.rows.len() {
            return;
        }
        let anchor = self.anchor.min(self.rows.len() - 1);
        let (from, to) = (anchor.min(index), anchor.max(index));
        self.marked = self.rows[from..=to]
            .iter()
            .map(|row| row.commit.hash.clone())
            .collect();
        if self.marked.len() == 1 {
            self.marked.clear();
        }
        self.selected = index;
    }

    /// Sets `action` on every selected row (a squash or fixup only where it can meld).
    pub fn set_action_on_selection(&mut self, action: RebaseAction) {
        for index in self.selection() {
            self.set_action(index, action);
        }
    }

    /// How many commits the plan drops.
    pub fn dropped(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| row.action == RebaseAction::Drop)
            .count()
    }

    /// Rearranges rows applying git autosquash rules (`fixup!`, `squash!`).
    pub fn apply_autosquash(&mut self) {
        let commits_oldest_first: Vec<ctrlgit_core::PlanCommit> =
            self.rows.iter().rev().map(|r| r.commit.clone()).collect();
        let steps = ctrlgit_core::interactive_rebase::apply_autosquash(&commits_oldest_first);
        let mut new_rows = Vec::with_capacity(steps.len());
        for step in steps {
            if let Some(existing) = self
                .rows
                .iter()
                .find(|r| r.commit.hash == step.hash)
                .cloned()
            {
                new_rows.push(RebaseEditorRow {
                    action: step.action,
                    message: existing.message,
                    exec: existing.exec,
                    exec_open: existing.exec_open,
                    commit: existing.commit,
                });
            }
        }
        new_rows.reverse();
        self.rows = new_rows;
    }

    /// Shows or hides the command run after row `index`; hiding it drops the command.
    pub fn toggle_exec(&mut self, index: usize) {
        if let Some(row) = self.rows.get_mut(index) {
            row.exec_open = !row.exec_open;
            if row.exec_open {
                self.focus_exec = Some(index);
            } else {
                row.exec.clear();
            }
        }
    }

    pub fn set_action(&mut self, index: usize, action: RebaseAction) {
        if action.melds() && !self.can_squash(index) {
            return;
        }
        if let Some(row) = self.rows.get_mut(index) {
            if action == RebaseAction::Reword && row.action != RebaseAction::Reword {
                self.focus_message = Some(index);
            }
            row.action = action;
        }
    }

    /// Whether row `index` has an older kept commit below it to be squashed into.
    fn can_squash(&self, index: usize) -> bool {
        self.rows
            .iter()
            .skip(index + 1)
            .any(|row| row.action != RebaseAction::Drop)
    }

    fn move_row(&mut self, from: usize, to: usize) {
        if from >= self.rows.len() || to >= self.rows.len() || from == to {
            return;
        }
        let row = self.rows.remove(from);
        self.rows.insert(to, row);
        self.select_only(to);
        // A squash or fixup that ended up with nothing below it becomes a pick.
        for index in 0..self.rows.len() {
            if self.rows[index].action.melds() && !self.can_squash(index) {
                self.rows[index].action = RebaseAction::Pick;
            }
        }
    }

    fn title(&self) -> &'static str {
        match self.kind {
            RebaseEditorKind::CherryPick { .. } => "Interactive Cherry-Pick",
            RebaseEditorKind::Branch { .. } | RebaseEditorKind::Onto { .. } => "Interactive Rebase",
        }
    }

    fn start_label(&self) -> &'static str {
        match self.kind {
            RebaseEditorKind::CherryPick { .. } => "Start Cherry-Pick",
            RebaseEditorKind::Branch { .. } | RebaseEditorKind::Onto { .. } => "Start Rebase",
        }
    }
}

fn action_color(action: RebaseAction) -> Color32 {
    match action {
        RebaseAction::Pick => success(),
        RebaseAction::Reword => warning(),
        RebaseAction::Edit => info(),
        RebaseAction::Squash | RebaseAction::Fixup | RebaseAction::FixupUseMessage => purple(),
        RebaseAction::Drop => danger(),
    }
}

/// A branch's or commit's name in the header, on one line: it goes to the next row when the
/// rest of this one is too short for it, and a name longer than the header (`band_width`) is
/// shortened with "…", shown whole on hover.
fn chip(ui: &mut egui::Ui, text: &str, color: Color32, band_width: f32) {
    // The frame's padding around the name.
    const PADDING: f32 = 14.0;
    let needed = crate::fit::text_width(ui, text, font_body()) + PADDING;
    // What is left of this row (`available_width` is the whole row's in a wrapping layout).
    let left = ui.available_size_before_wrap().x;
    if needed > left && left < band_width * 0.6 {
        ui.end_row();
    }
    let room = (ui.available_size_before_wrap().x.min(band_width) - PADDING).max(24.0);
    let shown = crate::fit::shortened(ui, text, font_body(), room);
    let response = egui::Frame::new()
        .fill(color.linear_multiply(0.25))
        .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW))
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(&shown).font(font_body()).color(text_bright()))
                    .extend(),
            );
        })
        .response;
    if shown != text {
        response.on_hover_text(text);
    }
}

/// A footer button at least `min_width` wide.
fn outlined_button(
    ui: &mut egui::Ui,
    label: &str,
    color: Color32,
    enabled: bool,
    min_width: f32,
) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).font(font_body()).color(text_primary()))
            .fill(bg_secondary())
            .stroke(Stroke::new(1.0, color))
            .min_size(vec2(min_width, 28.0)),
    )
}

/// The editor's keys, one a line for a hover, each named by [`Shortcut`].
fn shortcut_list() -> String {
    use crate::keys::Shortcut as K;
    let key = |shortcut: K, what: &str| format!("{} {what}", shortcut.label());
    [
        key(K::RebasePick, "Pick"),
        key(K::RebaseReword, "Reword"),
        key(K::RebaseEdit, "Edit"),
        key(K::RebaseSquash, "Squash"),
        key(K::RebaseFixup, "Fixup"),
        key(K::RebaseFixupMessage, "Fixup -C"),
        format!("{} / Delete / Backspace Drop", K::RebaseDrop.label()),
        key(K::RebaseExec, "Run command after"),
        key(K::RebaseMoveUp, "Move Up"),
        key(K::RebaseMoveDown, "Move Down"),
        format!(
            "{} Select several",
            crate::keys::platform_text("Ctrl/Shift + Click")
        ),
        "Drag a row to reorder".to_string(),
    ]
    .join("   ")
}

/// `keys_free`: no dialog, palette, menu or list (an action box's) is on top, whose keys these
/// are; the editor's own keys wait for it.
pub fn render_rebase_editor(
    ui: &mut egui::Ui,
    state: &mut RebaseEditorState,
    keys_free: bool,
) -> Option<RebaseEditorAction> {
    let mut result = None;
    if keys_free {
        handle_keys(ui, state, &mut result);
    }
    state.editing_message = false;
    let width = ui.available_width();

    // Header: what is replayed onto what. Where it and the footer would leave the commits
    // less than `LIST_MIN_HEIGHT` (a window about 400 points high at CtrlGit's largest zoom), it
    // scrolls with them, and the footer's buttons stay in the window.
    let header_scrolls =
        ui.available_height() < state.header_height + state.footer_height + LIST_MIN_HEIGHT;
    if !header_scrolls {
        let top = ui.cursor().top();
        chrome_band(ui, |ui| render_header(ui, state));
        ui.add_space(8.0);
        let height = ui.cursor().top() - top;
        if (height - state.header_height).abs() > 0.5 {
            state.header_height = height;
            ui.ctx().request_repaint();
        }
    }

    let list_height = (ui.available_height() - state.footer_height).max(80.0);
    let mut row_rects = Vec::with_capacity(state.rows.len());
    let mut drag_target = None;
    egui::ScrollArea::vertical()
        .id_salt("rebase_editor_rows")
        .max_height(list_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // "+ exec" stays left of the scroll bar (review 2026-12-01b, B13).
            crate::inspector::panel_kit::keep_clear_of_scroll_bar(ui);
            if header_scrolls {
                egui::Frame::new()
                    .fill(chrome())
                    .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| render_header(ui, state));
                ui.add_space(8.0);
            }
            let widths = RowWidths::measure(ui);
            for index in 0..state.rows.len() {
                let rect = render_row(ui, state, index, &widths);
                if state.reveal && index == state.selected {
                    state.reveal = false;
                    ui.scroll_to_rect(rect, None);
                }
                row_rects.push(rect);
            }
            if let (Some(from), Some(pointer)) = (state.dragging, ui.ctx().pointer_interact_pos()) {
                let to = row_rects
                    .iter()
                    .position(|rect| pointer.y < rect.center().y)
                    .unwrap_or(row_rects.len())
                    .min(row_rects.len().saturating_sub(1));
                if let Some(rect) = row_rects.get(to) {
                    let y = if to > from { rect.bottom() } else { rect.top() };
                    ui.painter()
                        .hline(rect.x_range(), y, Stroke::new(2.0, selection_border()));
                }
                drag_target = Some((from, to));
            }
        });
    state.row_rects = row_rects;
    if state.dragging.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if ui.input(|input| !input.pointer.any_down()) {
            state.dragging = None;
            if let Some((from, to)) = drag_target {
                state.move_row(from, to);
            }
        }
    }

    // Footer: Autosquash / Reset / Cancel / Start on the right. The shortcuts wrap in the width
    // left of them, or, when that is too narrow (the inspector open in a laptop window), take
    // a row of their own above them: on one line the buttons covered them.
    let problem = ctrlgit_core::validate_rebase_steps(&state.steps(), &state.target());
    let footer_top = ui.cursor().top();
    ui.add_space(6.0);
    // The editor's width, even if something above ran wider.
    let total = ui.available_width().min(width);
    // Where even the buttons are wider than the editor (about 250 points between the sidebar
    // and the inspector in a small window) they wrap, right-aligned: on one line they ran past
    // its left edge. The shortcuts are then one line, listed on hover: as a paragraph they took
    // a third of the editor's height, leaving the commits a row and a half.
    let button_widths = [state.start_label(), "Cancel", "Reset", AUTOSQUASH].map(|label| {
        crate::fit::button_width(ui, crate::fit::text_width(ui, label, font_body()))
            .max(BUTTON_MIN_WIDTH)
    });
    let buttons_needed = button_widths.iter().sum::<f32>() + 3.0 * ui.spacing().item_spacing.x;
    let wrapped = total < buttons_needed;
    // Narrower still (about 130 points in a window of 470), where Start and Cancel can't share
    // a line: Reset and Autosquash go in a menu beside Cancel, two lines of buttons instead of
    // four, which took the commits' room in a window 400 points high.
    let compact = total < button_widths[0] + button_widths[1] + ui.spacing().item_spacing.x;
    let list = shortcut_list();
    // One a line, for a hover.
    let shortcut_list = list.replace("   ", "\n");
    let shortcuts = |ui: &mut egui::Ui| {
        if let Some(problem) = &problem {
            ui.add(
                egui::Label::new(RichText::new(problem).font(font_small()).color(warning())).wrap(),
            );
        }
        if compact {
            // In the menu beside Cancel.
            return;
        }
        if wrapped {
            ui.add(
                egui::Label::new(
                    RichText::new("Shortcuts: hover to list them")
                        .font(font_small())
                        .color(text_muted()),
                )
                .truncate(),
            )
            .on_hover_text(&shortcut_list);
            return;
        }
        ui.label(
            RichText::new("Shortcuts:")
                .font(font_small())
                .color(text_muted()),
        );
        ui.add(
            egui::Label::new(
                RichText::new(&list)
                    .font(font_small())
                    .color(text_secondary()),
            )
            .wrap(),
        );
    };
    let beside = total - state.buttons_width - 12.0 >= 420.0;
    if !beside {
        shortcuts(ui);
        ui.add_space(4.0);
    }
    let layout = egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(wrapped);
    ui.allocate_ui_with_layout(vec2(total, 0.0), layout, |ui| {
        ui.set_min_width(total);
        {
            let (right, top) = (ui.cursor().right(), ui.cursor().top());
            let start = outlined_button(
                ui,
                state.start_label(),
                success(),
                problem.is_none(),
                BUTTON_MIN_WIDTH,
            );
            if start.clicked() {
                result = Some(RebaseEditorAction::Start);
            }
            // Its own width when compact, so that the menu fits beside it.
            let cancel_width = if compact { 0.0 } else { BUTTON_MIN_WIDTH };
            if outlined_button(ui, "Cancel", danger(), true, cancel_width).clicked() {
                result = Some(RebaseEditorAction::Cancel);
            }
            if compact {
                let more = egui::Button::new(
                    RichText::new(Codicon::Ellipsis.glyph().to_string())
                        .font(font_body())
                        .color(text_primary()),
                )
                .fill(bg_secondary())
                .stroke(Stroke::new(1.0, accent()))
                .min_size(vec2(28.0, 28.0));
                let (response, _) =
                    egui::containers::menu::MenuButton::from_button(more).ui(ui, |ui| {
                        if ui.button("Reset").clicked() {
                            state.reset();
                            crate::popup::close(ui);
                        }
                        if ui
                            .button(AUTOSQUASH)
                            .on_hover_text(AUTOSQUASH_HOVER)
                            .clicked()
                        {
                            state.apply_autosquash();
                            crate::popup::close(ui);
                        }
                        ui.separator();
                        ui.label(
                            RichText::new("Shortcuts: hover to list them")
                                .font(font_small())
                                .color(text_muted()),
                        )
                        .on_hover_text(&shortcut_list);
                    });
                response.on_hover_text("Reset, Autosquash and the keyboard shortcuts");
            } else {
                if outlined_button(ui, "Reset", accent(), true, BUTTON_MIN_WIDTH).clicked() {
                    state.reset();
                }
                if outlined_button(ui, AUTOSQUASH, accent(), true, BUTTON_MIN_WIDTH)
                    .on_hover_text(AUTOSQUASH_HOVER)
                    .clicked()
                {
                    state.apply_autosquash();
                }
            }
            // Measured on one line only: wrapped, the cursor is on the last of their lines.
            if (ui.cursor().top() - top).abs() < 0.5 {
                state.buttons_width = right - ui.cursor().right();
            }
            if beside {
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), shortcuts);
            }
        }
    });
    let footer_height = ui.cursor().top() - footer_top + 4.0;
    if (footer_height - state.footer_height).abs() > 0.5 {
        state.footer_height = footer_height;
        ui.ctx().request_repaint();
    }
    result
}

/// The header: the title, what is replayed onto what, and what the rebase will do besides
/// (check out the branch, need a force push, run hooks, drop commits).
fn render_header(ui: &mut egui::Ui, state: &RebaseEditorState) {
    ui.set_width(ui.available_width());
    let band_width = ui.available_width();
    ui.horizontal_wrapped(|ui| {
        let title = egui::Label::new(
            RichText::new(state.title())
                .font(font_heading())
                .strong()
                .color(text_bright()),
        );
        // On one line, whole on hover, where it would take two.
        ui.add(if band_width < NARROW_WIDTH {
            title.truncate()
        } else {
            title
        });
        ui.add_space(12.0);
        match &state.kind {
            RebaseEditorKind::CherryPick { onto } => {
                let count = state.rows.len();
                ui.label(
                    RichText::new(format!(
                        "Applying {count} commit{} onto",
                        if count == 1 { "" } else { "s" }
                    ))
                    .color(text_secondary()),
                );
                chip(ui, onto, info(), band_width);
            }
            RebaseEditorKind::Branch {
                branch, base_label, ..
            } => {
                ui.label(RichText::new("Rebasing").color(text_secondary()));
                chip(ui, branch, info(), band_width);
                ui.label(RichText::new("onto").color(text_secondary()));
                chip(ui, base_label, purple(), band_width);
            }
            RebaseEditorKind::Onto { branch, onto, .. } => {
                ui.label(RichText::new("Rebasing").color(text_secondary()));
                chip(ui, branch, info(), band_width);
                ui.label(RichText::new("onto").color(text_secondary()));
                chip(ui, onto, purple(), band_width);
            }
        }
    });
    if let RebaseEditorKind::Onto {
        branch,
        checkout: true,
        ..
    } = &state.kind
    {
        // On one line, the name shortened with "…" (it is whole in the chip above, on
        // hover): wrapped, a long name took four lines of a small window's editor.
        let room =
            ui.available_width() - crate::fit::text_width(ui, "Checks out '' first.", font_small());
        let shown = crate::fit::shortened(ui, branch, font_small(), room.max(24.0));
        let line = ui.add(
            egui::Label::new(
                RichText::new(format!("Checks out '{shown}' first."))
                    .font(font_small())
                    .color(text_secondary()),
            )
            .truncate(),
        );
        if shown != *branch {
            line.on_hover_text(format!("Checks out '{branch}' first."));
        }
    }
    if let RebaseEditorKind::Branch {
        published: true, ..
    }
    | RebaseEditorKind::Onto {
        published: true, ..
    } = state.kind
    {
        const PUBLISHED: &str =
            "Some of these commits are already on a remote: the branch will need a force push.";
        if band_width < NARROW_WIDTH {
            // On one line, whole on hover: wrapped, it took six lines of a narrow editor.
            ui.add(
                egui::Label::new(
                    RichText::new("Needs a force push: already on a remote")
                        .font(font_small())
                        .color(warning()),
                )
                .truncate(),
            )
            .on_hover_text(PUBLISHED);
        } else {
            ui.label(RichText::new(PUBLISHED).font(font_small()).color(warning()));
        }
    }
    // Not when *Skip hooks when replaying commits* runs it without them.
    if let Some((hooks, operation)) = &state.hooks
        && !ctrlgit_core::git::exec::skip_hooks_when_replaying()
    {
        crate::inspector::hook_note::hooks_run_here(ui, hooks, *operation);
    }
    let dropped = state.dropped();
    if dropped > 0 {
        ui.label(
            RichText::new(if dropped == 1 {
                "1 commit will be dropped".to_string()
            } else {
                format!("{dropped} commits will be dropped")
            })
            .font(font_small())
            .color(danger()),
        );
    }
}

fn handle_keys(
    ui: &egui::Ui,
    state: &mut RebaseEditorState,
    result: &mut Option<RebaseEditorAction>,
) {
    if ui.ctx().egui_wants_keyboard_input() || state.rows.is_empty() {
        return;
    }
    let selected = state.selected.min(state.rows.len() - 1);
    let last = state.rows.len() - 1;
    ui.input_mut(|input| {
        if input.consume_key(Modifiers::COMMAND, Key::ArrowUp) && selected > 0 {
            state.move_row(selected, selected - 1);
            state.reveal = true;
        } else if input.consume_key(Modifiers::COMMAND, Key::ArrowDown) {
            state.move_row(selected, selected + 1);
            state.reveal = true;
        } else if input.consume_key(Modifiers::SHIFT, Key::ArrowUp) {
            if state.marked.is_empty() {
                state.anchor = selected;
            }
            state.select_range(selected.saturating_sub(1));
            state.reveal = true;
        } else if input.consume_key(Modifiers::SHIFT, Key::ArrowDown) {
            if state.marked.is_empty() {
                state.anchor = selected;
            }
            state.select_range((selected + 1).min(last));
            state.reveal = true;
        } else if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
            state.select_only(selected.saturating_sub(1));
            state.reveal = true;
        } else if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
            state.select_only((selected + 1).min(last));
            state.reveal = true;
        } else if input.consume_key(Modifiers::NONE, Key::Delete)
            || input.consume_key(Modifiers::NONE, Key::Backspace)
        {
            state.set_action_on_selection(RebaseAction::Drop);
        } else if input.consume_key(Modifiers::NONE, Key::Escape) {
            // egui drops the focus of a text box on Escape before this runs: that Escape only
            // leaves the message, it does not throw the whole plan away.
            if !state.editing_message {
                *result = Some(RebaseEditorAction::Cancel);
            }
        } else {
            for (key, action) in [
                (Key::P, RebaseAction::Pick),
                (Key::R, RebaseAction::Reword),
                (Key::E, RebaseAction::Edit),
                (Key::S, RebaseAction::Squash),
                (Key::F, RebaseAction::Fixup),
                (Key::C, RebaseAction::FixupUseMessage),
                (Key::D, RebaseAction::Drop),
            ] {
                if input.consume_key(Modifiers::NONE, key) {
                    state.set_action_on_selection(action);
                }
            }
            if input.consume_key(Modifiers::NONE, Key::X) {
                state.toggle_exec(selected);
            }
        }
    });
}

/// How wide the parts of a row are, to lay it out on one, two or three lines. Measured once a
/// frame, for every row.
struct RowWidths {
    /// What a row puts beside its subject on one line: the handle, the action, the avatar, the
    /// short hash (monospaced: any seven characters) and *+ exec*, with their spacing.
    beside_subject: f32,
    /// The handle, the action and *+ exec*: the first of two lines.
    first_line: f32,
    /// The avatar, the short hash and *+ exec*.
    author_and_exec: f32,
}

impl RowWidths {
    fn measure(ui: &egui::Ui) -> Self {
        let spacing = ui.spacing().item_spacing.x;
        let handle = crate::fit::text_width(ui, "⠿", font_body());
        let author = AVATAR_SIZE + crate::fit::text_width(ui, "0000000", font_code());
        let exec = crate::fit::button_width(ui, crate::fit::text_width(ui, "+ exec", font_small()));
        Self {
            beside_subject: handle
                + ACTION_BOX_WIDTH
                + 2.0
                + ACTION_GAP
                + author
                + exec
                + 6.0 * spacing,
            first_line: handle + ACTION_BOX_WIDTH + 2.0 + exec + 3.0 * spacing,
            author_and_exec: author + exec + 3.0 * spacing,
        }
    }
}

/// One commit row; returns its rect for drag-and-drop.
fn render_row(
    ui: &mut egui::Ui,
    state: &mut RebaseEditorState,
    index: usize,
    widths: &RowWidths,
) -> egui::Rect {
    let selected = state.is_selected(index);
    let can_squash = state.can_squash(index);
    let row = &state.rows[index];
    let action = row.action;
    let fill = if selected {
        bg_selected()
    } else if index.is_multiple_of(2) {
        bg_secondary()
    } else {
        bg_primary()
    };
    let mut new_action = None;
    let mut toggle_exec = false;
    let mut select = false;
    let focus_message = state.focus_message == Some(index);

    // The whole row can be dragged. Its sense is registered below the widgets it contains,
    // so the action menu still gets its clicks.
    let row_ui = egui::UiBuilder::new()
        .id_salt(("rebase_row", index))
        .sense(Sense::click_and_drag());
    let response = ui.scope_builder(row_ui, |ui| {
        egui::Frame::new()
            .fill(fill)
            .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let handle = |ui: &mut egui::Ui| {
                    ui.add(
                        egui::Label::new(RichText::new("⠿").color(text_muted()))
                            .selectable(false),
                    );
                };
                let action_box = |ui: &mut egui::Ui, new_action: &mut Option<RebaseAction>| {
                    egui::Frame::new()
                        .stroke(Stroke::new(1.0, action_color(action)))
                        .corner_radius(CornerRadius::same(4))
                        .show(ui, |ui| {
                            egui::ComboBox::from_id_salt(("rebase_action", index))
                                .selected_text(
                                    RichText::new(action.label()).color(action_color(action)),
                                )
                                .width(ACTION_BOX_WIDTH)
                                .show_ui(ui, |ui| {
                                    for option in ACTIONS {
                                        let enabled = !option.melds() || can_squash;
                                        let button = egui::Button::selectable(
                                            action == option,
                                            RichText::new(option.label())
                                                .color(action_color(option)),
                                        );
                                        if ui
                                            .add_enabled(enabled, button)
                                            .on_disabled_hover_text(
                                                "Commits are applied from the bottom up: there \
                                                 is no kept commit below this one to combine it \
                                                 with.",
                                            )
                                            .clicked()
                                        {
                                            *new_action = Some(option);
                                        }
                                    }
                                });
                        });
                };
                let hash = &row.commit.hash[..7.min(row.commit.hash.len())];
                let author = |ui: &mut egui::Ui| {
                    avatar(ui, &row.commit.author, &row.commit.email, AVATAR_SIZE);
                    ui.add(
                        egui::Label::new(RichText::new(hash).font(font_code()).color(text_muted()))
                            .selectable(false),
                    );
                };
                let (prefix, color) = match action {
                    RebaseAction::Drop => ("", text_dim()),
                    RebaseAction::Squash
                    | RebaseAction::Fixup
                    | RebaseAction::FixupUseMessage => ("↳ ", text_secondary()),
                    _ if selected => ("", text_bright()),
                    _ => ("", text_primary()),
                };
                let mut subject = RichText::new(format!("{prefix}{}", row.commit.subject()))
                    .font(font_body())
                    .color(color);
                if action == RebaseAction::Drop {
                    subject = subject.strikethrough();
                }
                let subject_label = |ui: &mut egui::Ui| {
                    let subject = ui.add(egui::Label::new(subject).truncate().selectable(false));
                    match action {
                        RebaseAction::Squash => {
                            subject.on_hover_text("Combined with the commit below; both messages are kept");
                        }
                        RebaseAction::Fixup => {
                            subject.on_hover_text("Combined with the commit below, whose message is kept");
                        }
                        RebaseAction::FixupUseMessage => {
                            subject.on_hover_text("Combined with the commit below, taking this commit's message instead (git's fixup -C, what an amend! commit asks for; its amend! line is left out)");
                        }
                        RebaseAction::Edit => {
                            subject.on_hover_text("The rebase stops after this commit so you can amend it; then Continue");
                        }
                        _ => {}
                    }
                };
                let exec_open = row.exec_open;
                let exec_text = if exec_open { "− exec" } else { "+ exec" };
                let exec_toggle = |ui: &mut egui::Ui, toggle_exec: &mut bool| {
                    let toggle = egui::Button::new(
                        RichText::new(exec_text)
                            .font(font_small())
                            .color(if exec_open { info() } else { text_muted() }),
                    )
                    .frame(false);
                    if ui
                        .add(toggle)
                        .on_hover_text("Run a shell command once this commit is applied (X); the rebase stops if it fails")
                        .clicked()
                    {
                        *toggle_exec = true;
                    }
                };
                // On one line when the subject keeps some room beside the rest; otherwise (the
                // sidebar and the inspector open in a small window leave the editor about 250
                // points) the commit goes on a second line, below the action and the toggle,
                // and the subject is shortened in what that line leaves. Narrower still (about
                // 130 points in a window of 470), the toggle goes below the action, beside the
                // commit or else beside the subject, which then has a line of its own.
                let room = ui.available_width();
                if room >= widths.beside_subject + SUBJECT_MIN_WIDTH {
                    ui.horizontal(|ui| {
                        handle(ui);
                        action_box(ui, &mut new_action);
                        ui.add_space(ACTION_GAP);
                        author(ui);
                        // The command toggle first, on the right, so a long subject is shortened.
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            exec_toggle(ui, &mut toggle_exec);
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                subject_label,
                            );
                        });
                    });
                } else if room >= widths.first_line {
                    ui.horizontal(|ui| {
                        handle(ui);
                        action_box(ui, &mut new_action);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            exec_toggle(ui, &mut toggle_exec);
                        });
                    });
                    ui.horizontal(|ui| {
                        author(ui);
                        subject_label(ui);
                    });
                } else {
                    let exec_beside_author = room >= widths.author_and_exec;
                    ui.horizontal(|ui| {
                        handle(ui);
                        action_box(ui, &mut new_action);
                    });
                    ui.horizontal(|ui| {
                        author(ui);
                        if exec_beside_author {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| exec_toggle(ui, &mut toggle_exec),
                            );
                        }
                    });
                    ui.horizontal(|ui| {
                        if exec_beside_author {
                            subject_label(ui);
                            return;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            exec_toggle(ui, &mut toggle_exec);
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                subject_label,
                            );
                        });
                    });
                }
            });
    });

    let row_response = response.response.on_hover_cursor(egui::CursorIcon::Grab);
    let rect = row_response.rect;
    let mut click_modifiers = None;
    if row_response.clicked() {
        click_modifiers = Some(ui.input(|input| input.modifiers));
    }
    let drag_started = row_response.drag_started();

    if action == RebaseAction::Reword {
        egui::Frame::new()
            .fill(fill)
            .inner_margin(egui::Margin {
                left: 40,
                right: 8,
                top: 0,
                bottom: 6,
            })
            .show(ui, |ui| {
                ui.label(
                    RichText::new("New message:")
                        .font(font_small())
                        .color(warning()),
                );
                let edit = ui.add(
                    egui::TextEdit::multiline(&mut state.rows[index].message)
                        .id_salt(("rebase_message", index))
                        .font(font_code())
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                if focus_message {
                    edit.request_focus();
                    state.focus_message = None;
                }
                if edit.gained_focus() {
                    select = true;
                }
                if edit.has_focus() {
                    state.editing_message = true;
                }
            });
    }
    if state.rows[index].exec_open {
        egui::Frame::new()
            .fill(fill)
            .inner_margin(egui::Margin {
                left: 40,
                right: 8,
                top: 0,
                bottom: 6,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("exec").font(font_code()).color(info()));
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut state.rows[index].exec)
                            .id_salt(("rebase_exec", index))
                            .font(font_code())
                            .hint_text("command run after this commit, e.g. cargo test")
                            .desired_width(f32::INFINITY),
                    );
                    if state.focus_exec == Some(index) {
                        edit.request_focus();
                        state.focus_exec = None;
                    }
                    if edit.gained_focus() {
                        select = true;
                    }
                    if edit.has_focus() {
                        state.editing_message = true;
                    }
                });
            });
    }
    ui.add_space(2.0);

    if toggle_exec {
        state.select_only(index);
        state.toggle_exec(index);
    }
    match click_modifiers {
        Some(modifiers) if modifiers.shift => state.select_range(index),
        Some(modifiers) if modifiers.command || modifiers.ctrl => state.toggle_selected(index),
        Some(_) => state.select_only(index),
        None if select && !state.is_selected(index) => state.select_only(index),
        None => {}
    }
    if drag_started {
        state.dragging = Some(index);
        state.select_only(index);
    }
    if let Some(action) = new_action {
        // The menu of a row of the selection sets every selected row; another row's, its own.
        if state.is_selected(index) {
            state.selected = index;
            state.set_action_on_selection(action);
        } else {
            state.select_only(index);
            state.set_action(index, action);
        }
    }
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(hash: &str, message: &str) -> PlanCommit {
        PlanCommit {
            hash: hash.into(),
            author: "Ada Lovelace".into(),
            email: "ada@example.invalid".into(),
            date: 0,
            message: message.into(),
        }
    }

    fn editor(reword: &[&str]) -> RebaseEditorState {
        RebaseEditorState::new(
            RebaseEditorKind::CherryPick {
                onto: "main".into(),
            },
            vec![
                commit("a", "oldest"),
                commit("b", "middle"),
                commit("c", "newest"),
            ],
            &reword.iter().map(|hash| hash.to_string()).collect(),
        )
    }

    #[test]
    fn a_changed_plan_is_modified_until_reset() {
        let mut state = editor(&["b"]);
        assert!(
            !state.is_modified(),
            "rewords asked for when opening are not the user's edits"
        );
        state.set_action(0, RebaseAction::Drop);
        assert!(state.is_modified());
        state.reset();
        assert!(!state.is_modified());
        state.rows[1].message.push_str(" edited");
        assert!(state.is_modified());
    }

    #[test]
    fn rows_are_newest_first_and_steps_oldest_first_with_reworded_messages() {
        let mut state = editor(&["b"]);
        assert_eq!(
            state
                .rows
                .iter()
                .map(|r| r.commit.hash.as_str())
                .collect::<Vec<_>>(),
            ["c", "b", "a"]
        );
        assert_eq!(state.selected, 1, "the first reworded commit is selected");
        state.rows[1].message = "middle, reworded".into();
        let steps = state.steps();
        assert_eq!(
            steps.iter().map(|s| s.hash.as_str()).collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
        assert_eq!(steps[1].action, RebaseAction::Reword);
        assert_eq!(steps[1].message.as_deref(), Some("middle, reworded"));
        assert_eq!(steps[0].message, None);
    }

    #[test]
    fn squash_needs_a_kept_commit_below_and_moving_keeps_that_true() {
        let mut state = editor(&[]);
        state.set_action(2, RebaseAction::Squash);
        assert_eq!(
            state.rows[2].action,
            RebaseAction::Pick,
            "the oldest cannot be squashed"
        );
        state.set_action(0, RebaseAction::Squash);
        assert_eq!(state.rows[0].action, RebaseAction::Squash);
        state.move_row(0, 2);
        assert_eq!(state.rows[2].commit.hash, "c");
        assert_eq!(
            state.rows[2].action,
            RebaseAction::Pick,
            "a squash moved to the bottom is a pick"
        );
        assert_eq!(state.selected, 2);
        state.reset();
        assert_eq!(state.rows[0].commit.hash, "c");
    }

    /// Runs one frame of the editor with `key` pressed.
    fn press(
        ctx: &egui::Context,
        state: &mut RebaseEditorState,
        key: Key,
        modifiers: Modifiers,
    ) -> Option<RebaseEditorAction> {
        let mut action = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1000.0, 700.0),
                )),
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    action = render_rebase_editor(ui, state, true);
                });
            },
        );
        output.textures_delta.clear();
        action
    }

    /// Runs one frame of the editor with `events`.
    fn frame(ctx: &egui::Context, state: &mut RebaseEditorState, events: Vec<egui::Event>) {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1000.0, 700.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    render_rebase_editor(ui, state, true);
                });
            },
        );
        output.textures_delta.clear();
    }

    fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn a_row_is_dragged_by_its_subject_and_dropped_above_another() {
        let ctx = egui::Context::default();
        let mut state = editor(&[]);
        frame(&ctx, &mut state, Vec::new());
        assert_eq!(state.row_rects.len(), 3);
        // Grab the oldest row on its subject, away from the action menu, and drop it on top.
        let bottom = state.row_rects[2];
        let start = egui::pos2(bottom.center().x, bottom.center().y);
        let target = egui::pos2(start.x, state.row_rects[0].top() + 2.0);
        frame(&ctx, &mut state, vec![egui::Event::PointerMoved(start)]);
        frame(&ctx, &mut state, vec![button(start, true)]);
        for step in 1..=5 {
            let pos = start + (target - start) * (step as f32 / 5.0);
            frame(&ctx, &mut state, vec![egui::Event::PointerMoved(pos)]);
            assert_eq!(state.dragging, Some(2), "dragging after step {step}");
        }
        frame(&ctx, &mut state, vec![button(target, false)]);
        frame(&ctx, &mut state, Vec::new());
        assert_eq!(state.dragging, None);
        assert_eq!(
            state
                .rows
                .iter()
                .map(|r| r.commit.hash.as_str())
                .collect::<Vec<_>>(),
            ["a", "c", "b"]
        );
        assert_eq!(state.selected, 0, "the moved row stays selected");
    }

    #[test]
    fn clicking_the_action_menu_opens_it_instead_of_selecting_the_row() {
        let ctx = egui::Context::default();
        let mut state = editor(&[]);
        frame(&ctx, &mut state, Vec::new());
        state.selected = 2;
        // The menu sits right after the drag mark at the start of the row.
        let row = state.row_rects[0];
        let menu = egui::pos2(row.left() + 70.0, row.center().y);
        frame(&ctx, &mut state, vec![egui::Event::PointerMoved(menu)]);
        frame(&ctx, &mut state, vec![button(menu, true)]);
        frame(&ctx, &mut state, vec![button(menu, false)]);
        frame(&ctx, &mut state, Vec::new());
        assert!(egui::Popup::is_any_open(&ctx), "the action menu opened");
        assert_eq!(state.dragging, None);
    }

    #[test]
    fn keyboard_changes_actions_and_order_of_the_selected_row() {
        let ctx = egui::Context::default();
        let mut state = editor(&[]);
        press(&ctx, &mut state, Key::D, Modifiers::NONE);
        assert_eq!(state.rows[0].action, RebaseAction::Drop);
        press(&ctx, &mut state, Key::ArrowDown, Modifiers::COMMAND);
        assert_eq!(state.rows[1].commit.hash, "c");
        assert_eq!(state.selected, 1);
        press(&ctx, &mut state, Key::ArrowDown, Modifiers::NONE);
        press(&ctx, &mut state, Key::R, Modifiers::NONE);
        assert_eq!(state.rows[2].action, RebaseAction::Reword);
    }

    #[test]
    fn fixup_taking_this_commits_message_is_chosen_with_c() {
        let ctx = egui::Context::default();
        let mut state = editor(&[]);
        press(&ctx, &mut state, Key::C, Modifiers::NONE);
        assert_eq!(state.rows[0].action, RebaseAction::FixupUseMessage);
        assert_eq!(state.steps()[2].action, RebaseAction::FixupUseMessage);
        press(&ctx, &mut state, Key::ArrowDown, Modifiers::NONE);
        press(&ctx, &mut state, Key::ArrowDown, Modifiers::NONE);
        // As a fixup, the oldest commit has nothing below it to meld into.
        press(&ctx, &mut state, Key::C, Modifiers::NONE);
        assert_eq!(state.rows[2].action, RebaseAction::Pick);
    }

    #[test]
    fn fixup_edit_and_a_command_are_chosen_with_the_keyboard() {
        let ctx = egui::Context::default();
        let mut state = editor(&[]);
        press(&ctx, &mut state, Key::F, Modifiers::NONE);
        assert_eq!(state.rows[0].action, RebaseAction::Fixup);
        press(&ctx, &mut state, Key::ArrowDown, Modifiers::NONE);
        press(&ctx, &mut state, Key::ArrowDown, Modifiers::NONE);
        // The oldest commit has nothing below it to be fixed up into.
        press(&ctx, &mut state, Key::F, Modifiers::NONE);
        assert_eq!(state.rows[2].action, RebaseAction::Pick);
        press(&ctx, &mut state, Key::E, Modifiers::NONE);
        assert_eq!(state.rows[2].action, RebaseAction::Edit);
        press(&ctx, &mut state, Key::X, Modifiers::NONE);
        assert!(state.rows[2].exec_open);
        state.rows[2].exec = " make test ".into();
        let steps = state.steps();
        assert_eq!(steps[0].action, RebaseAction::Edit);
        assert_eq!(steps[0].exec.as_deref(), Some("make test"));
        assert_eq!(steps[2].action, RebaseAction::Fixup);
        assert!(state.is_modified());
        // Moving the fixup to the bottom turns it into a pick.
        state.move_row(0, 2);
        assert_eq!(state.rows[2].action, RebaseAction::Pick);
    }

    #[test]
    fn rows_selected_with_shift_and_the_arrows_are_dropped_together_with_delete() {
        let ctx = egui::Context::default();
        let mut state = editor(&[]);
        press(&ctx, &mut state, Key::ArrowDown, Modifiers::SHIFT);
        assert_eq!(state.selection(), [0, 1]);
        press(&ctx, &mut state, Key::Delete, Modifiers::NONE);
        let actions: Vec<RebaseAction> = state.rows.iter().map(|r| r.action).collect();
        assert_eq!(
            actions,
            [RebaseAction::Drop, RebaseAction::Drop, RebaseAction::Pick]
        );
        assert_eq!(state.dropped(), 2);
        // An action key sets every selected row too.
        press(&ctx, &mut state, Key::P, Modifiers::NONE);
        assert_eq!(state.dropped(), 0);
        press(&ctx, &mut state, Key::D, Modifiers::NONE);
        assert_eq!(state.dropped(), 2);
        // A plain arrow leaves one row selected.
        press(&ctx, &mut state, Key::ArrowDown, Modifiers::NONE);
        assert_eq!(state.selection(), [2]);
        press(&ctx, &mut state, Key::Backspace, Modifiers::NONE);
        assert_eq!(state.dropped(), 3);
    }

    /// One frame with a click at `pos`, `modifiers` held.
    fn click_with(
        ctx: &egui::Context,
        state: &mut RebaseEditorState,
        pos: egui::Pos2,
        modifiers: Modifiers,
    ) {
        for events in [
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::ModifiersChanged(modifiers),
            ],
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers,
            }],
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers,
            }],
            vec![egui::Event::ModifiersChanged(Modifiers::NONE)],
        ] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1000.0, 700.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        render_rebase_editor(ui, state, true);
                    });
                },
            );
            output.textures_delta.clear();
        }
    }

    #[test]
    fn ctrl_and_shift_click_select_rows_that_the_keys_set_together() {
        let ctx = egui::Context::default();
        let mut state = editor(&[]);
        frame(&ctx, &mut state, Vec::new());
        let on_subject = |state: &RebaseEditorState, index: usize| {
            let rect = state.row_rects[index];
            egui::pos2(rect.center().x, rect.center().y)
        };
        // Where a row is now: the header grows a line once a commit is dropped.
        let (top, bottom) = (0, 2);
        let pos = on_subject(&state, top);
        click_with(&ctx, &mut state, pos, Modifiers::NONE);
        assert_eq!(state.selection(), [0]);
        let pos = on_subject(&state, bottom);
        click_with(&ctx, &mut state, pos, Modifiers::COMMAND);
        assert_eq!(state.selection(), [0, 2], "not the row between them");
        press(&ctx, &mut state, Key::Delete, Modifiers::NONE);
        let actions: Vec<RebaseAction> = state.rows.iter().map(|r| r.action).collect();
        assert_eq!(
            actions,
            [RebaseAction::Drop, RebaseAction::Pick, RebaseAction::Drop]
        );
        // Ctrl+click on a selected row takes it out; one left is a plain selection.
        let pos = on_subject(&state, bottom);
        click_with(&ctx, &mut state, pos, Modifiers::COMMAND);
        assert_eq!(state.selection(), [0]);
        assert!(state.marked.is_empty());
        let pos = on_subject(&state, bottom);
        click_with(&ctx, &mut state, pos, Modifiers::SHIFT);
        assert_eq!(state.selection(), [0, 1, 2], "the run from the row clicked");
        press(&ctx, &mut state, Key::P, Modifiers::NONE);
        assert_eq!(state.dropped(), 0);
        let pos = on_subject(&state, top);
        click_with(&ctx, &mut state, pos, Modifiers::NONE);
        assert_eq!(state.selection(), [0]);
    }

    #[test]
    fn commits_preset_to_drop_are_selected_and_reset_comes_back_to_them() {
        let mut state = editor(&[]);
        state.preset_drops(&["a".to_string(), "c".to_string()].into_iter().collect());
        assert_eq!(state.dropped(), 2);
        assert_eq!(state.selection(), [0, 2]);
        assert!(!state.is_modified(), "the plan asked for is not an edit");
        state.set_action_on_selection(RebaseAction::Pick);
        assert!(state.is_modified());
        state.reset();
        assert_eq!(state.dropped(), 2);
        let steps = state.steps();
        assert_eq!(steps[0].action, RebaseAction::Drop);
        assert_eq!(steps[1].action, RebaseAction::Pick);
    }

    #[test]
    fn escape_in_a_message_only_leaves_it_and_a_second_escape_cancels() {
        let ctx = egui::Context::default();
        let mut state = editor(&["b"]);
        // The first frame focuses the reworded commit's message.
        assert!(press(&ctx, &mut state, Key::F1, Modifiers::NONE).is_none());
        assert!(ctx.egui_wants_keyboard_input(), "the message is focused");
        assert!(
            press(&ctx, &mut state, Key::Escape, Modifiers::NONE).is_none(),
            "Escape while typing a message keeps the plan"
        );
        assert!(
            !ctx.egui_wants_keyboard_input(),
            "the message lost the focus"
        );
        assert!(matches!(
            press(&ctx, &mut state, Key::Escape, Modifiers::NONE),
            Some(RebaseEditorAction::Cancel)
        ));
    }
}
