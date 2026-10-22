use egui::{Color32, CornerRadius, FontId, Frame, Margin, Stroke, Ui, Vec2, vec2};
use ctrlgit_core::ops::ConflictVersions;

const CONFLICT_ACCENT: Color32 = Color32::from_rgb(100, 230, 222);
const CURRENT_COLOR: Color32 = Color32::from_rgb(64, 190, 200);
const INCOMING_COLOR: Color32 = Color32::from_rgb(230, 186, 62);
const UNRESOLVED_COLOR: Color32 = Color32::from_rgb(214, 84, 140);
const TEXT_COLOR: Color32 = Color32::from_rgb(220, 226, 232);
const PANE_FILL: Color32 = Color32::from_rgb(18, 20, 24);
const FRAME_STROKE: Color32 = Color32::from_rgb(64, 70, 80);
const BLOCK_WIDTH: f32 = 24.0;
const LINE_NUMBER_WIDTH: f32 = 46.0;
const SELECT_WIDTH: f32 = 26.0;
const ORIGIN_WIDTH: f32 = 22.0;
const CELL_GAP: f32 = 8.0;
const HEADER_HEIGHT: f32 = 24.0;
const FRAME_MARGIN: i8 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictPiece {
    Context(String),
    Conflict {
        current: Vec<String>,
        base: Vec<String>,
        incoming: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Current,
    Incoming,
}

/// One line of a conflict side, addressed by its position inside that side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRef {
    pub side: Side,
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConflictEditorState {
    pub path: String,
    pub pieces: Vec<ConflictPiece>,
    pub choices: Vec<Vec<LineRef>>,
    pub completed: Vec<bool>,
    pub active_conflict: usize,
    pub last_scrolled_conflict: Option<usize>,
    focus_request: bool,
    pub proposal: String,
    pub generated_proposal: String,
    pub versions: ConflictVersions,
    pub confirm_abort: bool,
    pub synthetic_conflict: bool,
    pub delete_on_resolution: Option<bool>,
    pub current_label: String,
    pub incoming_label: String,
    pub edit_output: bool,
    pending_pane_y: Option<f32>,
    pending_output_y: Option<f32>,
    needs_pane_sync: Option<f32>,
    pane_scroll_y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictMergeAction {
    Save,
    OpenExternal,
    MarkResolved,
    AbortMerge,
    UseSide(Side),
}

impl ConflictEditorState {
    pub fn new(path: String, versions: ConflictVersions) -> Self {
        let mut pieces = versions
            .working
            .as_deref()
            .map(parse_conflict_pieces)
            .unwrap_or_default();
        let has_text_conflict = pieces
            .iter()
            .any(|piece| matches!(piece, ConflictPiece::Conflict { .. }));
        let synthetic_conflict = !has_text_conflict
            && versions.working_error.is_none()
            && (versions.current.is_some() || versions.incoming.is_some());
        if synthetic_conflict {
            pieces = vec![ConflictPiece::Conflict {
                current: split_lines(versions.current.as_deref()),
                base: Vec::new(),
                incoming: split_lines(versions.incoming.as_deref()),
            }];
        }
        let conflict_count = pieces
            .iter()
            .filter(|piece| matches!(piece, ConflictPiece::Conflict { .. }))
            .count();
        let mut choices = vec![Vec::new(); conflict_count];
        if let (true, Some(first)) = (synthetic_conflict, choices.first_mut()) {
            let count = split_lines(versions.current.as_deref()).len();
            *first = (0..count)
                .map(|index| LineRef {
                    side: Side::Current,
                    index,
                })
                .collect();
        }
        let mut state = Self {
            path,
            pieces,
            choices,
            completed: vec![false; conflict_count],
            active_conflict: 0,
            last_scrolled_conflict: None,
            focus_request: false,
            proposal: String::new(),
            generated_proposal: String::new(),
            versions,
            confirm_abort: false,
            synthetic_conflict,
            delete_on_resolution: None,
            current_label: "Current (ours)".to_string(),
            incoming_label: "Incoming (theirs)".to_string(),
            edit_output: false,
            pending_pane_y: None,
            pending_output_y: None,
            needs_pane_sync: None,
            pane_scroll_y: 0.0,
        };
        state.rebuild_proposal();
        state
    }

    pub fn conflict_count(&self) -> usize {
        self.choices.len()
    }

    pub fn can_save(&self) -> bool {
        self.conflict_count() > 0 && self.completed.iter().all(|completed| *completed)
    }

    fn conflict_sides(&self, conflict: usize) -> Option<(&[String], &[String])> {
        self.pieces
            .iter()
            .filter_map(|piece| match piece {
                ConflictPiece::Conflict {
                    current, incoming, ..
                } => Some((current.as_slice(), incoming.as_slice())),
                ConflictPiece::Context(_) => None,
            })
            .nth(conflict)
    }

    fn side_lines(&self, conflict: usize, side: Side) -> &[String] {
        match (self.conflict_sides(conflict), side) {
            (Some((current, _)), Side::Current) => current,
            (Some((_, incoming)), Side::Incoming) => incoming,
            (None, _) => &[],
        }
    }

    fn line_text(&self, conflict: usize, line: LineRef) -> Option<&str> {
        self.side_lines(conflict, line.side)
            .get(line.index)
            .map(String::as_str)
    }

    fn is_selected(&self, conflict: usize, line: LineRef) -> bool {
        self.choices
            .get(conflict)
            .is_some_and(|choices| choices.contains(&line))
    }

    /// An empty side is represented by its placeholder row, selectable as index 0.
    fn side_fully_chosen(&self, conflict: usize, side: Side) -> bool {
        let count = self.side_lines(conflict, side).len().max(1);
        (0..count).all(|index| self.is_selected(conflict, LineRef { side, index }))
    }

    fn side_all_chosen(&self, side: Side) -> bool {
        self.conflict_count() > 0
            && (0..self.conflict_count()).all(|conflict| self.side_fully_chosen(conflict, side))
    }

    fn choose_side(&mut self, active: usize, side: Side) {
        if active >= self.conflict_count() {
            return;
        }
        let count = self.side_lines(active, side).len().max(1);
        self.choices[active] = (0..count).map(|index| LineRef { side, index }).collect();
        self.completed[active] = true;
        self.delete_on_resolution = if self.synthetic_conflict {
            let side_is_missing = match side {
                Side::Current => self.versions.current.is_none(),
                Side::Incoming => self.versions.incoming.is_none(),
            };
            side_is_missing.then_some(side == Side::Current)
        } else {
            None
        };
        self.rebuild_proposal();
    }

    fn choose_side_everywhere(&mut self, side: Side) {
        for conflict in 0..self.conflict_count() {
            self.choose_side(conflict, side);
        }
    }

    fn toggle_line(&mut self, conflict: usize, line: LineRef) {
        if conflict >= self.conflict_count() {
            return;
        }
        let choices = &mut self.choices[conflict];
        if let Some(position) = choices.iter().position(|choice| *choice == line) {
            choices.remove(position);
        } else {
            choices.push(line);
        }
        self.completed[conflict] = false;
        self.delete_on_resolution = None;
        self.rebuild_proposal();
    }

    fn clear_conflict(&mut self, conflict: usize) {
        if conflict >= self.conflict_count() {
            return;
        }
        self.choices[conflict].clear();
        self.completed[conflict] = false;
        self.delete_on_resolution = None;
        self.rebuild_proposal();
    }

    fn clear_all(&mut self) {
        for conflict in 0..self.conflict_count() {
            self.choices[conflict].clear();
            self.completed[conflict] = false;
        }
        self.delete_on_resolution = None;
        self.rebuild_proposal();
    }

    pub fn rebuild_proposal(&mut self) {
        let mut output = String::new();
        let mut conflict_idx = 0;
        for piece in &self.pieces {
            match piece {
                ConflictPiece::Context(text) => output.push_str(text),
                ConflictPiece::Conflict { .. } => {
                    if let Some(choices) = self.choices.get(conflict_idx) {
                        for choice in choices {
                            if let Some(line) = self.line_text(conflict_idx, *choice) {
                                output.push_str(line);
                            }
                        }
                    }
                    conflict_idx += 1;
                }
            }
        }
        self.proposal = output;
        self.generated_proposal.clone_from(&self.proposal);
    }
}

pub fn parse_conflict_pieces(text: &str) -> Vec<ConflictPiece> {
    let mut pieces = Vec::new();
    let mut context = String::new();
    let mut current = Vec::new();
    let mut base = Vec::new();
    let mut incoming = Vec::new();
    let mut side = None;
    let mut has_base = false;

    for line in text.split_inclusive('\n') {
        let marker = line.trim_end_matches(['\r', '\n']);
        if side.is_none() && marker.starts_with("<<<<<<<") {
            if !context.is_empty() {
                pieces.push(ConflictPiece::Context(std::mem::take(&mut context)));
            }
            side = Some(0_u8);
            has_base = false;
        } else if side == Some(0) && marker.starts_with("|||||||") {
            side = Some(1);
            has_base = true;
        } else if side.is_some() && marker == "=======" {
            side = Some(2);
        } else if side == Some(2) && marker.starts_with(">>>>>>>") {
            pieces.push(ConflictPiece::Conflict {
                current: std::mem::take(&mut current),
                base: if has_base {
                    std::mem::take(&mut base)
                } else {
                    Vec::new()
                },
                incoming: std::mem::take(&mut incoming),
            });
            side = None;
            has_base = false;
        } else if let Some(active_side) = side {
            match active_side {
                0 => current.push(line.to_string()),
                1 => base.push(line.to_string()),
                _ => incoming.push(line.to_string()),
            }
        } else {
            context.push_str(line);
        }
    }

    if side.is_some() {
        context.push_str("<<<<<<< ");
        for line in current {
            context.push_str(&line);
        }
        if has_base {
            context.push_str("||||||| \n");
            for line in base {
                context.push_str(&line);
            }
        }
        context.push_str("=======\n");
        for line in incoming {
            context.push_str(&line);
        }
        if !context.is_empty() {
            pieces.push(ConflictPiece::Context(context));
        }
    } else if !context.is_empty() {
        pieces.push(ConflictPiece::Context(context));
    }

    pieces
}

fn split_lines(text: Option<&str>) -> Vec<String> {
    text.unwrap_or_default()
        .split_inclusive('\n')
        .map(str::to_string)
        .collect()
}

/// A displayed line of one side. Each side keeps its real file numbering.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PaneLine {
    text: String,
    number: usize,
    index_in_conflict: usize,
    block_start: bool,
    placeholder: bool,
}

/// One row shared by both panes. Inside a conflict the shorter side gets empty
/// rows, so the same conflict starts at the same height in A and B.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AlignedRow {
    conflict: Option<usize>,
    current: Option<PaneLine>,
    incoming: Option<PaneLine>,
}

fn aligned_rows(state: &ConflictEditorState) -> Vec<AlignedRow> {
    let mut rows = Vec::new();
    let mut conflict_index = 0;
    let mut current_number = 0;
    let mut incoming_number = 0;
    for piece in &state.pieces {
        match piece {
            ConflictPiece::Context(text) => {
                for line in text.split_inclusive('\n') {
                    current_number += 1;
                    incoming_number += 1;
                    rows.push(AlignedRow {
                        conflict: None,
                        current: Some(PaneLine {
                            text: line.to_string(),
                            number: current_number,
                            index_in_conflict: 0,
                            block_start: false,
                            placeholder: false,
                        }),
                        incoming: Some(PaneLine {
                            text: line.to_string(),
                            number: incoming_number,
                            index_in_conflict: 0,
                            block_start: false,
                            placeholder: false,
                        }),
                    });
                }
            }
            ConflictPiece::Conflict {
                current, incoming, ..
            } => {
                let height = current.len().max(incoming.len()).max(1);
                for index in 0..height {
                    let block_start = index == 0;
                    let current_line = match current.get(index) {
                        Some(text) => {
                            current_number += 1;
                            Some(PaneLine {
                                text: text.clone(),
                                number: current_number,
                                index_in_conflict: index,
                                block_start,
                                placeholder: false,
                            })
                        }
                        None if block_start => Some(PaneLine {
                            text: String::new(),
                            number: 0,
                            index_in_conflict: 0,
                            block_start,
                            placeholder: true,
                        }),
                        None => None,
                    };
                    let incoming_line = match incoming.get(index) {
                        Some(text) => {
                            incoming_number += 1;
                            Some(PaneLine {
                                text: text.clone(),
                                number: incoming_number,
                                index_in_conflict: index,
                                block_start,
                                placeholder: false,
                            })
                        }
                        None if block_start => Some(PaneLine {
                            text: String::new(),
                            number: 0,
                            index_in_conflict: 0,
                            block_start,
                            placeholder: true,
                        }),
                        None => None,
                    };
                    rows.push(AlignedRow {
                        conflict: Some(conflict_index),
                        current: current_line,
                        incoming: incoming_line,
                    });
                }
                conflict_index += 1;
            }
        }
    }
    rows
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Common,
    Side(Side),
    Unresolved(usize),
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OutputRow {
    origin: Origin,
    text: String,
}

/// Output rows plus the first output row of every conflict, used for focus.
fn output_rows(state: &ConflictEditorState) -> (Vec<OutputRow>, Vec<usize>) {
    if state.proposal != state.generated_proposal {
        let rows = split_lines(Some(&state.proposal))
            .into_iter()
            .map(|text| OutputRow {
                origin: Origin::Manual,
                text,
            })
            .collect();
        return (rows, Vec::new());
    }
    let mut rows = Vec::new();
    let mut starts = Vec::new();
    let mut conflict_index = 0;
    for piece in &state.pieces {
        match piece {
            ConflictPiece::Context(text) => {
                for line in text.split_inclusive('\n') {
                    rows.push(OutputRow {
                        origin: Origin::Common,
                        text: line.to_string(),
                    });
                }
            }
            ConflictPiece::Conflict { .. } => {
                starts.push(rows.len());
                let choices = state
                    .choices
                    .get(conflict_index)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                if choices.is_empty() {
                    rows.push(OutputRow {
                        origin: Origin::Unresolved(conflict_index),
                        text: String::new(),
                    });
                }
                for choice in choices {
                    if let Some(text) = state.line_text(conflict_index, *choice) {
                        rows.push(OutputRow {
                            origin: Origin::Side(choice.side),
                            text: text.to_string(),
                        });
                    }
                }
                conflict_index += 1;
            }
        }
    }
    (rows, starts)
}

#[derive(Default)]
struct PaneEvents {
    toggle_line: Option<(usize, LineRef)>,
    block: Option<(usize, Side, bool)>,
    take_all: Option<(Side, bool)>,
}

struct PaneSpec<'a> {
    side: Side,
    label: &'a str,
    color: Color32,
    width: f32,
    height: f32,
    row_height: f32,
    content_width: f32,
    enabled: bool,
    active: usize,
    apply_y: Option<f32>,
}

pub fn render_conflict_merge(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    merge_in_progress: bool,
) -> Option<ConflictMergeAction> {
    let mut action = None;
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Merge conflict")
                    .strong()
                    .color(CONFLICT_ACCENT),
            );
            let count = state.conflict_count();
            if count == 0 {
                ui.label(if state.versions.working_error.is_some() {
                    "Non-text conflict"
                } else {
                    "No conflict markers detected in this file."
                });
            } else {
                ui.label(format!(
                    "{} conflict{}",
                    count,
                    if count == 1 { "" } else { "s" }
                ));
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Open externally").clicked() {
                action = Some(ConflictMergeAction::OpenExternal);
            }
            if ui.button("Stage external resolution").clicked() {
                action = Some(ConflictMergeAction::MarkResolved);
            }
            if ui
                .add_enabled(state.can_save(), egui::Button::new("Save"))
                .clicked()
            {
                action = Some(ConflictMergeAction::Save);
            }
            if merge_in_progress && ui.button("Abort merge…").clicked() {
                state.confirm_abort = true;
            }
        });
        if state.confirm_abort {
            ui.horizontal(|ui| {
                ui.colored_label(
                    Color32::YELLOW,
                    "Abort this merge and discard its conflict-resolution state?",
                );
                if ui.button("Confirm abort").clicked() {
                    state.confirm_abort = false;
                    action = Some(ConflictMergeAction::AbortMerge);
                }
                if ui.button("Keep merge").clicked() {
                    state.confirm_abort = false;
                }
            });
        }
        ui.separator();
        if state.conflict_count() == 0 {
            if let Some(error) = state.versions.working_error.as_deref() {
                ui.colored_label(Color32::YELLOW, error);
                ui.label("Choose which version to keep; this stages and resolves the conflict immediately:");
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(format!("Use current version ({})", state.current_label))
                        .clicked()
                    {
                        action = Some(ConflictMergeAction::UseSide(Side::Current));
                    }
                    if ui
                        .button(format!("Use incoming version ({})", state.incoming_label))
                        .clicked()
                    {
                        action = Some(ConflictMergeAction::UseSide(Side::Incoming));
                    }
                });
            }
            return;
        }

        let manual_override = state.proposal != state.generated_proposal;
        if manual_override {
            state.delete_on_resolution = None;
            ui.horizontal(|ui| {
                ui.colored_label(
                    Color32::YELLOW,
                    "Output edited manually. Source selections are paused to protect those edits.",
                );
                if ui.button("Restore from A/B selections").clicked() {
                    state.rebuild_proposal();
                }
            });
        }
        let selections_enabled = !manual_override;

        let rows = aligned_rows(state);
        let (output, output_starts) = output_rows(state);
        // `show_rows` spaces rows by height + item spacing, so offsets must use that pitch.
        // Rows are stacked with no vertical gap so that conflict fills stay contiguous.
        let pane_pitch = pane_row_height(ui);
        let output_pitch = monospace_row_height(ui);
        let panes_height = (ui.available_height() * 0.5).clamp(160.0, 560.0);
        let active = state.active_conflict;
        if state.focus_request || state.last_scrolled_conflict != Some(active) {
            state.focus_request = false;
            state.last_scrolled_conflict = Some(active);
            state.pending_pane_y = rows
                .iter()
                .position(|row| row.conflict == Some(active))
                .map(|row| (row as f32 * pane_pitch - panes_height * 0.3).max(0.0));
            state.pending_output_y = output_starts
                .get(active)
                .map(|row| (*row as f32 * output_pitch - panes_height * 0.3).max(0.0));
        }

        let mut events = PaneEvents::default();
        render_panes(
            ui,
            state,
            &rows,
            panes_height,
            selections_enabled,
            &mut events,
        );
        if let Some((conflict, line)) = events.toggle_line {
            state.active_conflict = conflict;
            state.last_scrolled_conflict = Some(conflict);
            state.toggle_line(conflict, line);
        }
        if let Some((conflict, side, on)) = events.block {
            state.active_conflict = conflict;
            state.last_scrolled_conflict = Some(conflict);
            if on {
                state.choose_side(conflict, side);
            } else {
                state.clear_conflict(conflict);
            }
        }
        if let Some((side, on)) = events.take_all {
            if on {
                state.choose_side_everywhere(side);
            } else {
                state.clear_all();
            }
        }

        let active = state.active_conflict;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(selections_enabled, egui::Button::new("Clear selections"))
                .clicked()
            {
                state.clear_conflict(active);
            }
            let done = state.completed[active];
            if ui
                .button(if done {
                    "Mark as needing review"
                } else {
                    "Mark conflict resolved"
                })
                .clicked()
            {
                state.completed[active] = !done;
            }
        });

        ui.separator();
        let total = state.conflict_count();
        ui.horizontal(|ui| {
            let reviewed = state.completed.iter().filter(|done| **done).count();
            ui.label(
                egui::RichText::new(format!("Output · {reviewed} of {total} conflicts reviewed"))
                    .strong(),
            );
            if ui
                .add_enabled(total > 0, egui::Button::new("▲"))
                .on_hover_text("Previous conflict")
                .clicked()
            {
                state.active_conflict = state.active_conflict.saturating_sub(1);
                state.focus_request = true;
                ui.ctx().request_repaint();
            }
            ui.label(format!("conflict {} of {}", active + 1, total));
            if ui
                .add_enabled(total > 0, egui::Button::new("▼"))
                .on_hover_text("Next conflict")
                .clicked()
            {
                state.active_conflict = (state.active_conflict + 1).min(total.saturating_sub(1));
                state.focus_request = true;
                ui.ctx().request_repaint();
            }
            ui.toggle_value(&mut state.edit_output, "Edit output");
            if ui.button("Reset").clicked() {
                state.clear_all();
            }
        });

        let output_height = ui.available_height().max(140.0);
        let scroll_y = state.pending_output_y.take();
        Frame::new()
            .fill(PANE_FILL)
            .stroke(Stroke::new(1.0, FRAME_STROKE))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(FRAME_MARGIN))
            .show(ui, |ui| {
                let inner_height = (output_height - 2.0 * f32::from(FRAME_MARGIN) - 2.0).max(100.0);
                if state.edit_output {
                    let output_width = ui.available_width();
                    egui::ScrollArea::vertical()
                        .id_salt("merge-output-edit")
                        .auto_shrink([false, false])
                        .max_height(inner_height)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut state.proposal)
                                    .code_editor()
                                    .min_size(vec2(output_width, inner_height))
                                    .desired_width(f32::INFINITY),
                            );
                        });
                } else {
                    render_output_rows(ui, &output, inner_height, scroll_y);
                }
            });
    });

    action
}

fn monospace_char_width(ui: &Ui) -> f32 {
    let font: FontId = egui::TextStyle::Monospace.resolve(ui.style());
    ui.painter()
        .layout_no_wrap("M".to_string(), font, Color32::WHITE)
        .size()
        .x
}

fn monospace_row_height(ui: &Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Monospace) + 4.0
}

/// Pane rows must be at least as tall as the block checkbox, or the rows below it drift out of line.
fn pane_row_height(ui: &Ui) -> f32 {
    monospace_row_height(ui).max(ui.spacing().interact_size.y)
}

/// Allocates a cell of exactly `width` x `height`. `allocate_ui_with_layout` alone
/// only reserves the width its content uses, which breaks column alignment.
fn fixed_cell<R>(
    ui: &mut Ui,
    width: f32,
    height: f32,
    layout: egui::Layout,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.allocate_ui_with_layout(vec2(width, height), layout, |ui| {
        ui.set_min_width(width);
        add_contents(ui)
    })
    .inner
}

fn render_panes(
    ui: &mut Ui,
    state: &mut ConflictEditorState,
    rows: &[AlignedRow],
    height: f32,
    selections_enabled: bool,
    events: &mut PaneEvents,
) {
    let row_height = pane_row_height(ui);
    let char_width = monospace_char_width(ui);
    let longest = rows
        .iter()
        .flat_map(|row| [row.current.as_ref(), row.incoming.as_ref()])
        .flatten()
        .map(|line| line.text.trim_end().chars().count())
        .max()
        .unwrap_or(0) as f32;
    let fixed_width = BLOCK_WIDTH + LINE_NUMBER_WIDTH + SELECT_WIDTH + 12.0;
    let width = ((ui.available_width() - CELL_GAP) / 2.0).max(0.0);
    let inner_width = (width - 2.0 * f32::from(FRAME_MARGIN) - 2.0).max(0.0);
    let content_width = inner_width.max(longest * char_width + fixed_width);
    let apply_y = match state.pending_pane_y.take() {
        Some(y) => {
            // A pending focus supersedes any stale sync, which would otherwise scroll back.
            state.needs_pane_sync = None;
            Some(y)
        }
        None => state.needs_pane_sync.take(),
    };
    let active = state.active_conflict;
    let labels = (state.current_label.clone(), state.incoming_label.clone());

    let mut offsets = (Vec2::ZERO, Vec2::ZERO);
    ui.horizontal_top(|ui| {
        let left = PaneSpec {
            side: Side::Current,
            label: &labels.0,
            color: CURRENT_COLOR,
            width,
            height,
            row_height,
            content_width,
            enabled: selections_enabled,
            active,
            apply_y,
        };
        offsets.0 = render_pane(ui, state, rows, &left, events);
        ui.add_space(CELL_GAP);
        let right = PaneSpec {
            side: Side::Incoming,
            label: &labels.1,
            color: INCOMING_COLOR,
            ..left
        };
        offsets.1 = render_pane(ui, state, rows, &right, events);
    });

    // Both panes scroll together: whichever moved last drives the other one.
    let (left, right) = offsets;
    let previous = state.pane_scroll_y;
    let left_moved = (left.y - previous).abs() > 0.5;
    let driver = if left_moved { left.y } else { right.y };
    if (left.y - right.y).abs() > 0.5 {
        state.needs_pane_sync = Some(driver);
    }
    state.pane_scroll_y = driver;
}

fn render_pane(
    ui: &mut Ui,
    state: &ConflictEditorState,
    rows: &[AlignedRow],
    spec: &PaneSpec<'_>,
    events: &mut PaneEvents,
) -> Vec2 {
    let mut offset = Vec2::ZERO;
    let frame = Frame::new()
        .fill(PANE_FILL)
        .stroke(Stroke::new(1.0, spec.color.linear_multiply(0.8)))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(FRAME_MARGIN));
    ui.allocate_ui_with_layout(
        vec2(spec.width, spec.height),
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            frame.show(ui, |ui| {
                ui.set_width(spec.width - 2.0 * f32::from(FRAME_MARGIN) - 2.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                render_pane_header(ui, state, spec, events);
                let scroll_height =
                    (spec.height - HEADER_HEIGHT - 2.0 * f32::from(FRAME_MARGIN) - 4.0).max(60.0);
                let mut scroll = egui::ScrollArea::both()
                    .id_salt(("merge-pane", spec.label))
                    .auto_shrink([false, false])
                    .max_height(scroll_height);
                if let Some(y) = spec.apply_y {
                    scroll = scroll.vertical_scroll_offset(y);
                }
                let output = scroll.show_rows(ui, spec.row_height, rows.len(), |ui, range| {
                    ui.set_min_width(spec.content_width);
                    for index in range {
                        let row = &rows[index];
                        let line = match spec.side {
                            Side::Current => row.current.as_ref(),
                            Side::Incoming => row.incoming.as_ref(),
                        };
                        fixed_cell(
                            ui,
                            spec.content_width,
                            spec.row_height,
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| pane_cell(ui, state, spec, row.conflict, line, events),
                        );
                    }
                });
                offset = output.state.clamped_offset();
            });
        },
    );
    offset
}

fn render_pane_header(
    ui: &mut Ui,
    state: &ConflictEditorState,
    spec: &PaneSpec<'_>,
    events: &mut PaneEvents,
) {
    ui.horizontal(|ui| {
        let mut on = state.side_all_chosen(spec.side);
        if ui
            .add_enabled(spec.enabled, egui::Checkbox::without_text(&mut on))
            .on_hover_text("Take every conflict from this side")
            .changed()
        {
            events.take_all = Some((spec.side, on));
        }
        let letter = match spec.side {
            Side::Current => "A",
            Side::Incoming => "B",
        };
        ui.label(
            egui::RichText::new(letter)
                .strong()
                .monospace()
                .color(spec.color),
        );
        ui.label(egui::RichText::new(spec.label).strong().color(spec.color));
    });
}

fn pane_cell(
    ui: &mut Ui,
    state: &ConflictEditorState,
    spec: &PaneSpec<'_>,
    conflict: Option<usize>,
    line: Option<&PaneLine>,
    events: &mut PaneEvents,
) {
    // Every column has an exact width, so the default gap would shift text on rows that show a checkbox.
    ui.spacing_mut().item_spacing.x = 0.0;
    if let Some(conflict) = conflict {
        let strength = if conflict == spec.active { 0.16 } else { 0.07 };
        ui.painter().rect_filled(
            ui.max_rect(),
            CornerRadius::same(0),
            spec.color.linear_multiply(strength),
        );
    }
    let Some(line) = line else {
        return;
    };

    let line_ref = LineRef {
        side: spec.side,
        index: line.index_in_conflict,
    };
    let selected = conflict.is_some_and(|conflict| state.is_selected(conflict, line_ref));
    if selected {
        ui.painter().rect_filled(
            ui.max_rect(),
            CornerRadius::same(0),
            spec.color.linear_multiply(0.28),
        );
    }

    match (line.block_start, conflict) {
        (true, Some(conflict)) => {
            let mut on = state.side_fully_chosen(conflict, spec.side);
            let response = fixed_cell(
                ui,
                BLOCK_WIDTH,
                spec.row_height,
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| ui.add_enabled(spec.enabled, egui::Checkbox::without_text(&mut on)),
            );
            if response.changed() {
                events.block = Some((conflict, spec.side, on));
            }
        }
        _ => ui.add_space(BLOCK_WIDTH),
    }

    fixed_cell(
        ui,
        LINE_NUMBER_WIDTH,
        spec.row_height,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            let number = if line.placeholder {
                String::new()
            } else {
                format!("{:>4} ", line.number)
            };
            ui.label(egui::RichText::new(number).monospace().color(Color32::GRAY));
        },
    );

    match conflict {
        Some(conflict) => {
            let (label, hover) = if selected {
                ("✓", "Remove this line from the resolution")
            } else {
                ("＋", "Add this line to the resolution")
            };
            let fill = if selected {
                spec.color.linear_multiply(0.45)
            } else {
                spec.color.linear_multiply(0.12)
            };
            let response = ui
                .add_enabled(
                    spec.enabled,
                    egui::Button::new(label)
                        .min_size(vec2(SELECT_WIDTH, spec.row_height))
                        .fill(fill)
                        .stroke(Stroke::new(1.0, spec.color)),
                )
                .on_hover_text(hover);
            if response.clicked() {
                events.toggle_line = Some((conflict, line_ref));
            }
        }
        None => {
            ui.add_space(SELECT_WIDTH);
        }
    }

    if line.placeholder {
        ui.label(
            egui::RichText::new("(no lines on this side)")
                .italics()
                .color(Color32::GRAY),
        );
        return;
    }

    let text = line.text.trim_end_matches(['\r', '\n']);
    let color = if selected { Color32::WHITE } else { TEXT_COLOR };
    ui.add(egui::Label::new(egui::RichText::new(text).monospace().color(color)).extend());
}

fn render_output_rows(ui: &mut Ui, rows: &[OutputRow], height: f32, scroll_y: Option<f32>) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let row_height = monospace_row_height(ui);
    let char_width = monospace_char_width(ui);
    let longest = rows
        .iter()
        .map(|row| row.text.trim_end().chars().count())
        .max()
        .unwrap_or(0) as f32;
    let content_width =
        (longest * char_width + ORIGIN_WIDTH + LINE_NUMBER_WIDTH + 24.0).max(ui.available_width());

    let mut scroll = egui::ScrollArea::both()
        .id_salt("merge-output-rows")
        .auto_shrink([false, false])
        .max_height(height);
    if let Some(y) = scroll_y {
        scroll = scroll.vertical_scroll_offset(y);
    }
    scroll.show_rows(ui, row_height, rows.len(), |ui, range| {
        ui.set_min_width(content_width);
        for index in range {
            let row = &rows[index];
            let (fill, marker, marker_color, text, text_color) = match row.origin {
                Origin::Common | Origin::Manual => (
                    None,
                    "",
                    Color32::GRAY,
                    row.text.trim_end_matches(['\r', '\n']).to_string(),
                    TEXT_COLOR,
                ),
                Origin::Side(Side::Current) => (
                    Some(CURRENT_COLOR.linear_multiply(0.14)),
                    "A",
                    CURRENT_COLOR,
                    row.text.trim_end_matches(['\r', '\n']).to_string(),
                    TEXT_COLOR,
                ),
                Origin::Side(Side::Incoming) => (
                    Some(INCOMING_COLOR.linear_multiply(0.14)),
                    "B",
                    INCOMING_COLOR,
                    row.text.trim_end_matches(['\r', '\n']).to_string(),
                    TEXT_COLOR,
                ),
                Origin::Unresolved(conflict) => (
                    Some(UNRESOLVED_COLOR.linear_multiply(0.18)),
                    "!",
                    UNRESOLVED_COLOR,
                    format!(
                        "Conflict {} is unresolved: choose lines from A or B",
                        conflict + 1
                    ),
                    UNRESOLVED_COLOR,
                ),
            };
            fixed_cell(
                ui,
                content_width,
                row_height,
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    if let Some(fill) = fill {
                        ui.painter()
                            .rect_filled(ui.max_rect(), CornerRadius::same(0), fill);
                    }
                    fixed_cell(
                        ui,
                        ORIGIN_WIDTH,
                        row_height,
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new(marker)
                                    .strong()
                                    .monospace()
                                    .color(marker_color),
                            );
                        },
                    );
                    fixed_cell(
                        ui,
                        LINE_NUMBER_WIDTH,
                        row_height,
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            let number = if matches!(row.origin, Origin::Unresolved(_)) {
                                String::new()
                            } else {
                                format!("{:>4} ", index + 1)
                            };
                            ui.label(egui::RichText::new(number).monospace().color(Color32::GRAY));
                        },
                    );
                    ui.add(
                        egui::Label::new(egui::RichText::new(text).monospace().color(text_color))
                            .extend(),
                    );
                },
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versions(working: &str) -> ConflictVersions {
        ConflictVersions {
            base: None,
            current: None,
            incoming: None,
            working: Some(working.into()),
            working_error: None,
        }
    }

    fn line(side: Side, index: usize) -> LineRef {
        LineRef { side, index }
    }

    #[test]
    fn parses_multiple_conflicts_and_keeps_context() {
        let pieces = parse_conflict_pieces(
            "before\n<<<<<<< ours\ncurrent\n||||||| base\nbase\n=======\nincoming\n>>>>>>> theirs\nafter\n",
        );
        assert_eq!(
            pieces,
            vec![
                ConflictPiece::Context("before\n".into()),
                ConflictPiece::Conflict {
                    current: vec!["current\n".into()],
                    base: vec!["base\n".into()],
                    incoming: vec!["incoming\n".into()],
                },
                ConflictPiece::Context("after\n".into()),
            ]
        );
    }

    #[test]
    fn selected_lines_are_assembled_in_click_order_around_context() {
        let mut state = ConflictEditorState::new(
            "file.txt".into(),
            versions("keep\n<<<<<<< ours\nleft\n=======\nright\n>>>>>>> theirs\ntail\n"),
        );
        assert!(!state.can_save());
        state.toggle_line(0, line(Side::Incoming, 0));
        state.toggle_line(0, line(Side::Current, 0));
        assert_eq!(state.proposal, "keep\nright\nleft\ntail\n");
        assert!(!state.can_save());
        state.completed[0] = true;
        assert!(state.can_save());
    }

    #[test]
    fn toggling_a_line_twice_removes_it_and_reopens_review() {
        let mut state = ConflictEditorState::new(
            "file.txt".into(),
            versions("before\n<<<<<<< ours\nours\n=======\ntheirs\n>>>>>>> theirs\nafter\n"),
        );
        let theirs = line(Side::Incoming, 0);
        state.toggle_line(0, theirs);
        assert_eq!(state.proposal, "before\ntheirs\nafter\n");
        state.completed[0] = true;
        state.toggle_line(0, theirs);
        assert_eq!(state.proposal, "before\nafter\n");
        assert!(!state.completed[0]);
    }

    #[test]
    fn uses_index_versions_for_conflicts_without_text_markers() {
        let versions = ConflictVersions {
            base: Some("base\n".into()),
            current: Some("ours\n".into()),
            incoming: Some("theirs\n".into()),
            working: Some("ours\n".into()),
            working_error: None,
        };
        let state = ConflictEditorState::new("file.txt".into(), versions);
        assert_eq!(state.conflict_count(), 1);
        assert_eq!(state.choices[0], vec![line(Side::Current, 0)]);
        assert!(!state.completed[0]);
        assert_eq!(state.proposal, "ours\n");
    }

    #[test]
    fn each_side_keeps_its_own_numbering_around_a_shared_block() {
        let state = ConflictEditorState::new(
            "file.txt".into(),
            versions(
                "before\n<<<<<<< ours\nours\n=======\ntheirs\n>>>>>>> theirs\nunchanged\nafter\n",
            ),
        );
        let rows = aligned_rows(&state);
        let current: Vec<_> = rows
            .iter()
            .filter_map(|row| row.current.as_ref())
            .map(|line| (line.number, line.text.as_str()))
            .collect();
        assert_eq!(
            current,
            vec![
                (1, "before\n"),
                (2, "ours\n"),
                (3, "unchanged\n"),
                (4, "after\n"),
            ]
        );
        assert_eq!(rows[1].conflict, Some(0));
        assert!(
            rows[1]
                .current
                .as_ref()
                .is_some_and(|line| line.block_start)
        );
        assert_eq!(rows[1].incoming.as_ref().map(|line| line.number), Some(2));
    }

    #[test]
    fn shorter_side_gets_empty_rows_so_blocks_start_at_the_same_row() {
        let state = ConflictEditorState::new(
            "file.txt".into(),
            versions("<<<<<<< ours\na\nb\n=======\nc\n>>>>>>> theirs\nend\n"),
        );
        let rows = aligned_rows(&state);

        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[0].current.as_ref().map(|l| l.text.as_str()),
            Some("a\n")
        );
        assert_eq!(
            rows[0].incoming.as_ref().map(|l| l.text.as_str()),
            Some("c\n")
        );
        assert_eq!(
            rows[1].current.as_ref().map(|l| l.text.as_str()),
            Some("b\n")
        );
        assert!(rows[1].incoming.is_none());
        assert_eq!(rows[2].conflict, None);
    }

    #[test]
    fn empty_side_shows_a_placeholder_on_the_block_start_row() {
        let state = ConflictEditorState::new(
            "file.txt".into(),
            versions("<<<<<<< ours\n=======\nc\n>>>>>>> theirs\n"),
        );
        let rows = aligned_rows(&state);

        assert!(
            rows[0]
                .current
                .as_ref()
                .is_some_and(|line| line.placeholder)
        );
        assert!(
            rows[0]
                .incoming
                .as_ref()
                .is_some_and(|line| !line.placeholder)
        );
    }

    #[test]
    fn empty_side_can_be_chosen_as_a_resolution() {
        let mut state = ConflictEditorState::new(
            "file.txt".into(),
            versions("before\n<<<<<<< ours\nours\n=======\n>>>>>>> theirs\nafter\n"),
        );
        assert!(!state.side_fully_chosen(0, Side::Incoming));

        state.choose_side(0, Side::Incoming);
        assert!(state.side_fully_chosen(0, Side::Incoming));
        assert!(state.completed[0]);
        assert_eq!(state.proposal, "before\nafter\n");
        let (rows, _) = output_rows(&state);
        assert!(
            rows.iter()
                .all(|row| !matches!(row.origin, Origin::Unresolved(_)))
        );

        state.toggle_line(0, line(Side::Incoming, 0));
        assert!(!state.side_fully_chosen(0, Side::Incoming));
        assert!(!state.completed[0]);
        let (rows, _) = output_rows(&state);
        assert_eq!(rows[1].origin, Origin::Unresolved(0));
    }

    #[test]
    fn block_checkbox_rows_keep_the_pane_row_pitch_and_column() {
        let mut text = String::from("top\n");
        for index in 0..4 {
            text +=
                &format!("<<<<<<< ours\na{index}\n=======\nb{index}\n>>>>>>> theirs\nmid{index}\n");
        }
        text += "end\n";
        let mut state = ConflictEditorState::new("file.txt".into(), versions(&text));
        let ctx = egui::Context::default();
        let mut output = None;
        let mut row_height = 0.0;
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1440.0, 900.0),
                )),
                ..Default::default()
            };
            let mut rendered = ctx.run_ui(input, |ui| {
                row_height = pane_row_height(ui);
                render_conflict_merge(ui, &mut state, false);
            });
            rendered.textures_delta.clear();
            output = Some(rendered);
        }
        let output = output.expect("rendered at least once");
        let texts = |predicate: &dyn Fn(&str) -> bool| {
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(shape) if predicate(&shape.galley.job.text) => {
                        Some((shape.pos, shape.galley.rect.center()))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let output_heading_y = texts(&|text| text.starts_with("Output"))
            .first()
            .map(|(pos, _)| pos.y)
            .expect("output heading rendered");
        // Top-left corner of a text in the left pane.
        let left_pos = |label: &str| {
            texts(&|text| text == label)
                .into_iter()
                .find(|(pos, center)| center.x < 720.0 && pos.y < output_heading_y)
                .unwrap_or_else(|| panic!("left pane row not rendered: {label}"))
                .0
        };
        // Rows: top, then four conflicts each followed by one context row, then end.
        let labels = [
            "top", "a0", "mid0", "a1", "mid1", "a2", "mid2", "a3", "mid3", "end",
        ];
        let positions: Vec<egui::Pos2> = labels.iter().map(|label| left_pos(label)).collect();
        let pitches: Vec<f32> = positions
            .windows(2)
            .map(|pair| pair[1].y - pair[0].y)
            .collect();
        let (min, max) = pitches
            .iter()
            .fold((f32::MAX, f32::MIN), |(min, max), pitch| {
                (min.min(*pitch), max.max(*pitch))
            });
        // Text is positioned on whole pixels, so allow rounding; a row gap would add ~3px per row.
        assert!(
            max - min < 0.75,
            "block checkbox rows must share the pane row pitch: {pitches:?}"
        );
        assert!(
            pitches
                .iter()
                .all(|pitch| (pitch - row_height).abs() < 0.75),
            "pane rows must be stacked without gaps: pitches={pitches:?}, row height={row_height}"
        );

        // A block checkbox must not push its row's text sideways.
        let top_x = positions[0].x;
        for (label, position) in labels.iter().zip(&positions) {
            assert!(
                (position.x - top_x).abs() < 0.5,
                "text in {label} must start in the same column: x={} expected {top_x}",
                position.x
            );
        }
    }

    #[test]
    fn output_marks_origin_and_reports_conflict_start_rows() {
        let mut state = ConflictEditorState::new(
            "file.txt".into(),
            versions("a\n<<<<<<< ours\nleft\n=======\nright\n>>>>>>> theirs\nz\n"),
        );
        let (rows, starts) = output_rows(&state);
        assert_eq!(rows[1].origin, Origin::Unresolved(0));
        assert_eq!(starts, vec![1]);

        state.choose_side(0, Side::Incoming);
        let (rows, _) = output_rows(&state);
        assert_eq!(
            rows.iter().map(|row| row.origin).collect::<Vec<_>>(),
            vec![Origin::Common, Origin::Side(Side::Incoming), Origin::Common]
        );
    }

    #[test]
    fn take_all_and_clear_update_every_conflict() {
        let mut state = ConflictEditorState::new(
            "file.txt".into(),
            versions(
                "<<<<<<< ours\none\n=======\nuno\n>>>>>>> theirs\nmid\n<<<<<<< ours\ntwo\n=======\ndos\n>>>>>>> theirs\n",
            ),
        );
        state.choose_side_everywhere(Side::Current);
        assert_eq!(state.proposal, "one\nmid\ntwo\n");
        assert!(state.completed.iter().all(|done| *done));
        assert!(state.side_all_chosen(Side::Current));

        state.clear_all();
        assert_eq!(state.proposal, "mid\n");
        assert!(state.completed.iter().all(|done| !*done));
    }

    #[test]
    fn synthesizes_conflict_when_one_side_deleted_the_file() {
        let versions = ConflictVersions {
            base: Some("base\n".into()),
            current: None,
            incoming: Some("theirs\n".into()),
            working: None,
            working_error: None,
        };
        let mut state = ConflictEditorState::new("file.txt".into(), versions);

        assert!(state.synthetic_conflict);
        assert_eq!(state.conflict_count(), 1);
        assert!(state.choices[0].is_empty());
        assert_eq!(
            state.side_lines(0, Side::Incoming),
            &["theirs\n".to_string()]
        );
        assert!(state.side_lines(0, Side::Current).is_empty());
        state.choose_side(0, Side::Current);
        assert_eq!(state.delete_on_resolution, Some(true));
        assert!(state.completed[0]);
    }

    #[test]
    fn focus_follows_the_active_conflict() {
        let mut state = ConflictEditorState::new(
            "file.txt".into(),
            versions(
                "a\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\nb\n<<<<<<< ours\nz\n=======\nw\n>>>>>>> theirs\nc\n",
            ),
        );
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            render_conflict_merge(ui, &mut state, false);
        });
        output.textures_delta.clear();
        assert_eq!(state.last_scrolled_conflict, Some(0));

        state.active_conflict = 1;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            render_conflict_merge(ui, &mut state, false);
        });
        output.textures_delta.clear();
        assert_eq!(state.last_scrolled_conflict, Some(1));
        assert!(state.pending_pane_y.is_none());
        assert!(state.pending_output_y.is_none());
    }

    #[test]
    fn navigation_refocuses_even_when_the_index_does_not_change() {
        let mut state = ConflictEditorState::new(
            "file.txt".into(),
            versions("a\n<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\nb\n"),
        );
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            render_conflict_merge(ui, &mut state, false);
        });
        output.textures_delta.clear();

        state.focus_request = true;
        state.pane_scroll_y = 400.0;
        state.needs_pane_sync = Some(120.0);
        let mut output = ctx.run_ui(Default::default(), |ui| {
            render_conflict_merge(ui, &mut state, false);
        });
        output.textures_delta.clear();
        assert!(!state.focus_request);
        assert!(state.needs_pane_sync.is_none());
        assert_eq!(state.last_scrolled_conflict, Some(0));
    }

    #[test]
    fn renders_binary_conflict_without_text_markers() {
        let versions = ConflictVersions {
            base: None,
            current: None,
            incoming: None,
            working: None,
            working_error: Some("Binary file".into()),
        };
        let mut state = ConflictEditorState::new("image.png".into(), versions);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            assert!(render_conflict_merge(ui, &mut state, false).is_none());
        });
        output.textures_delta.clear();
    }
}
