use crate::theme::*;
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};

use egui::CursorIcon;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffMode {
    Unified,
    SideBySide,
}

#[derive(Debug, Clone, Default)]
pub struct DiffSelectionState {
    pub selected_lines: HashSet<(usize, usize)>, // (hunk_idx, line_idx)
    pub drag_start: Option<(usize, usize)>,
    pub is_dragging: bool,
    pub last_clicked: Option<(usize, usize)>,
}

impl DiffSelectionState {
    pub fn clear(&mut self) {
        self.selected_lines.clear();
        self.drag_start = None;
        self.is_dragging = false;
        self.last_clicked = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffAction {
    StageSelectedLines,
    DiscardSelectedLines,
    UnstageSelectedLines,
    ClearSelection,
}

pub fn render_diff_viewer(
    ui: &mut Ui,
    diff_text: &str,
    file_path: &str,
    mode: &mut DiffMode,
    selection_state: &mut DiffSelectionState,
    is_working_tree: bool,
    is_staged: bool,
) -> Option<DiffAction> {
    if diff_text.trim().is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(
                egui::RichText::new("Binary file or no differences.")
                    .font(font_heading())
                    .color(COLOR_TEXT_DIM),
            );
        });
        return None;
    }

    if !ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary)) {
        selection_state.is_dragging = false;
        selection_state.drag_start = None;
    }

    let hunks = parse_diff(diff_text);
    let mut requested_action = None;

    match *mode {
        DiffMode::Unified => {
            let salt = ui.make_persistent_id(("unified_diff_viewer", file_path));
            egui::ScrollArea::both()
                .id_salt(salt)
                .auto_shrink([false, false])
                .scroll_bar_visibility(
                    egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                )
                .show(ui, |ui| {
                    if let Some(act) =
                        render_unified(ui, &hunks, selection_state, is_working_tree, is_staged)
                    {
                        requested_action = Some(act);
                    }
                });
        }
        DiffMode::SideBySide => {
            if let Some(act) = render_side_by_side_viewer(
                ui,
                &hunks,
                file_path,
                selection_state,
                is_working_tree,
                is_staged,
            ) {
                requested_action = Some(act);
            }
        }
    }

    requested_action
}

pub fn render_diff_content(ui: &mut Ui, diff_text: &str, file_path: &str, mode: DiffMode) {
    if diff_text.trim().is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("Binary file or no differences.")
                    .font(font_body())
                    .color(COLOR_TEXT_DIM),
            );
        });
        return;
    }

    let hunks = parse_diff(diff_text);
    let mut dummy_sel = DiffSelectionState::default();
    match mode {
        DiffMode::Unified => {
            let _ = render_unified(ui, &hunks, &mut dummy_sel, false, false);
        }
        DiffMode::SideBySide => {
            render_side_by_side_embedded(ui, &hunks, file_path);
        }
    }
}

pub struct ParsedHunk<'a> {
    pub header: &'a str,
    pub lines: Vec<DiffLine<'a>>,
}

pub enum DiffLine<'a> {
    Context {
        old_num: usize,
        new_num: usize,
        text: &'a str,
    },
    Add {
        new_num: usize,
        text: &'a str,
    },
    Del {
        old_num: usize,
        text: &'a str,
    },
}

pub fn parse_diff(diff_text: &str) -> Vec<ParsedHunk<'_>> {
    let mut hunks = Vec::new();
    let mut current_hunk: Option<ParsedHunk<'_>> = None;
    let mut old_line = 0;
    let mut new_line = 0;

    for line in diff_text.lines() {
        if line.starts_with("diff --git")
            || line.starts_with("index ")
            || line.starts_with("--- ")
            || line.starts_with("+++ ")
            || line.starts_with('\\')
        {
            continue;
        }

        if line.starts_with("@@") {
            if let Some(h) = current_hunk.take() {
                hunks.push(h);
            }
            parse_hunk_numbers(line, &mut old_line, &mut new_line);
            current_hunk = Some(ParsedHunk {
                header: line,
                lines: Vec::new(),
            });
        } else if let Some(ref mut hunk) = current_hunk {
            if line.starts_with('+') {
                new_line += 1;
                hunk.lines.push(DiffLine::Add {
                    new_num: new_line,
                    text: &line[1..],
                });
            } else if line.starts_with('-') {
                old_line += 1;
                hunk.lines.push(DiffLine::Del {
                    old_num: old_line,
                    text: &line[1..],
                });
            } else {
                old_line += 1;
                new_line += 1;
                let text = if line.starts_with(' ') {
                    &line[1..]
                } else {
                    line
                };
                hunk.lines.push(DiffLine::Context {
                    old_num: old_line,
                    new_num: new_line,
                    text,
                });
            }
        }
    }
    if let Some(h) = current_hunk {
        hunks.push(h);
    }
    hunks
}

// Professional GitHub / VS Code diff styling palette
const COLOR_DIFF_BG_CODE: Color32 = Color32::from_rgb(22, 24, 29);
const COLOR_DIFF_BG_GUTTER: Color32 = Color32::from_rgb(17, 19, 23);
const COLOR_DIFF_GUTTER_SEP: Color32 = Color32::from_rgb(44, 49, 58);

const COLOR_DIFF_ADD_CODE_BG: Color32 = Color32::from_rgb(26, 46, 35);
const COLOR_DIFF_ADD_GUTTER_BG: Color32 = Color32::from_rgb(21, 35, 27);
const COLOR_DIFF_ADD_STRIPE: Color32 = Color32::from_rgb(63, 185, 80);
const COLOR_DIFF_ADD_TEXT: Color32 = Color32::from_rgb(230, 252, 235);
const COLOR_DIFF_ADD_SIGN: Color32 = Color32::from_rgb(63, 185, 80);

const COLOR_DIFF_DEL_CODE_BG: Color32 = Color32::from_rgb(52, 28, 33);
const COLOR_DIFF_DEL_GUTTER_BG: Color32 = Color32::from_rgb(42, 23, 27);
const COLOR_DIFF_DEL_STRIPE: Color32 = Color32::from_rgb(248, 81, 73);
const COLOR_DIFF_DEL_TEXT: Color32 = Color32::from_rgb(255, 225, 227);
const COLOR_DIFF_DEL_SIGN: Color32 = Color32::from_rgb(248, 81, 73);

const COLOR_DIFF_CTX_TEXT: Color32 = Color32::from_rgb(205, 217, 229);
const COLOR_DIFF_LINENUM: Color32 = Color32::from_rgb(115, 125, 140);
const COLOR_DIFF_EMPTY_BG: Color32 = Color32::from_rgb(16, 18, 22);

const COLOR_HUNK_BG: Color32 = Color32::from_rgb(26, 35, 52);
const COLOR_HUNK_BORDER: Color32 = Color32::from_rgb(42, 58, 82);
const COLOR_HUNK_TEXT: Color32 = Color32::from_rgb(88, 166, 255);

pub fn render_unified(
    ui: &mut Ui,
    hunks: &[ParsedHunk],
    selection_state: &mut DiffSelectionState,
    is_working_tree: bool,
    is_staged: bool,
) -> Option<DiffAction> {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let mut requested_action = None;

    let mut flat_map: Vec<(usize, usize)> = Vec::new();
    // Index of each hunk's first line in `flat_map`, so a line's flat position is a lookup
    // instead of a scan (the scan made drag-selection quadratic in the diff length).
    let mut hunk_offsets: Vec<usize> = Vec::with_capacity(hunks.len());
    for (h_idx, hunk) in hunks.iter().enumerate() {
        hunk_offsets.push(flat_map.len());
        for (l_idx, _) in hunk.lines.iter().enumerate() {
            flat_map.push((h_idx, l_idx));
        }
    }
    let flat_index = |(h, l): (usize, usize)| hunk_offsets.get(h).map(|offset| offset + l);
    // Only rows inside the viewport get widgets and text; the rest is plain space.
    let visible = ui.clip_rect();

    let row_height = 22.0;
    let max_line_len = hunks
        .iter()
        .flat_map(|h| &h.lines)
        .map(|l| match l {
            DiffLine::Context { text, .. }
            | DiffLine::Add { text, .. }
            | DiffLine::Del { text, .. } => text.len(),
        })
        .max()
        .unwrap_or(40);
    let gutter_w = 96.0;
    let min_width = (max_line_len as f32 * 8.0 + gutter_w + 60.0).max(ui.available_width());

    for (hunk_idx, hunk) in hunks.iter().enumerate() {
        if hunk_idx > 0 {
            ui.add_space(10.0);
        } else {
            ui.add_space(4.0);
        }

        // Hunk Header Banner
        let (h_rect, _) = ui.allocate_exact_size(vec2(min_width, 24.0), Sense::hover());
        let view_left = ui.clip_rect().left();
        let view_right = ui.clip_rect().right();
        let h_draw_rect = Rect::from_min_max(
            pos2(view_left, h_rect.top()),
            pos2(view_right, h_rect.bottom()),
        );
        ui.painter()
            .rect_filled(h_draw_rect, CornerRadius::same(3), COLOR_HUNK_BG);
        ui.painter().rect_stroke(
            h_draw_rect,
            CornerRadius::same(3),
            Stroke::new(1.0, COLOR_HUNK_BORDER),
            egui::epaint::StrokeKind::Inside,
        );
        ui.painter().text(
            pos2(view_left + 10.0, h_rect.center().y),
            Align2::LEFT_CENTER,
            hunk.header,
            font_code(),
            COLOR_HUNK_TEXT,
        );

        ui.add_space(2.0);

        for (line_idx, line) in hunk.lines.iter().enumerate() {
            let row_top = ui.cursor().min.y;
            if row_top + row_height < visible.top() || row_top > visible.bottom() {
                ui.add_space(row_height);
                continue;
            }
            let (gutter_bg, code_bg, stripe_color, text_color, l_old, l_new, prefix) = match line {
                DiffLine::Add { new_num, .. } => (
                    COLOR_DIFF_ADD_GUTTER_BG,
                    COLOR_DIFF_ADD_CODE_BG,
                    Some(COLOR_DIFF_ADD_STRIPE),
                    COLOR_DIFF_ADD_TEXT,
                    String::new(),
                    new_num.to_string(),
                    "+",
                ),
                DiffLine::Del { old_num, .. } => (
                    COLOR_DIFF_DEL_GUTTER_BG,
                    COLOR_DIFF_DEL_CODE_BG,
                    Some(COLOR_DIFF_DEL_STRIPE),
                    COLOR_DIFF_DEL_TEXT,
                    old_num.to_string(),
                    String::new(),
                    "-",
                ),
                DiffLine::Context {
                    old_num, new_num, ..
                } => (
                    COLOR_DIFF_BG_GUTTER,
                    COLOR_DIFF_BG_CODE,
                    None,
                    COLOR_DIFF_CTX_TEXT,
                    old_num.to_string(),
                    new_num.to_string(),
                    " ",
                ),
            };

            let text = match line {
                DiffLine::Add { text, .. }
                | DiffLine::Del { text, .. }
                | DiffLine::Context { text, .. } => *text,
            };

            let (row_rect, row_resp) = ui.allocate_exact_size(
                vec2(min_width, row_height),
                if is_working_tree {
                    Sense::click_and_drag()
                } else {
                    Sense::hover()
                },
            );
            let draw_bottom = row_rect.bottom() + 0.5;
            let view_left = ui.clip_rect().left();
            let view_right = ui.clip_rect().right();

            let is_selected = is_working_tree
                && selection_state
                    .selected_lines
                    .contains(&(hunk_idx, line_idx));

            if is_working_tree {
                if row_resp.hovered() && !is_selected {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }

                if row_resp.clicked() {
                    let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                    let is_shift = ui.input(|i| i.modifiers.shift);
                    if is_shift && selection_state.last_clicked.is_some() {
                        let anchor = selection_state.last_clicked.unwrap();
                        if let (Some(a_idx), Some(c_idx)) =
                            (flat_index(anchor), flat_index((hunk_idx, line_idx)))
                        {
                            let min = a_idx.min(c_idx);
                            let max = a_idx.max(c_idx);
                            for idx in min..=max {
                                selection_state.selected_lines.insert(flat_map[idx]);
                            }
                        }
                    } else if is_ctrl {
                        if selection_state
                            .selected_lines
                            .contains(&(hunk_idx, line_idx))
                        {
                            selection_state.selected_lines.remove(&(hunk_idx, line_idx));
                        } else {
                            selection_state.selected_lines.insert((hunk_idx, line_idx));
                            selection_state.last_clicked = Some((hunk_idx, line_idx));
                        }
                    } else {
                        selection_state.selected_lines.clear();
                        selection_state.selected_lines.insert((hunk_idx, line_idx));
                        selection_state.last_clicked = Some((hunk_idx, line_idx));
                    }
                }

                if row_resp.drag_started() {
                    let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                    if !is_ctrl
                        && !selection_state
                            .selected_lines
                            .contains(&(hunk_idx, line_idx))
                    {
                        selection_state.selected_lines.clear();
                    }
                    selection_state.selected_lines.insert((hunk_idx, line_idx));
                    selection_state.drag_start = Some((hunk_idx, line_idx));
                    selection_state.last_clicked = Some((hunk_idx, line_idx));
                    selection_state.is_dragging = true;
                }

                if selection_state.is_dragging {
                    if let Some(hover_pos) = ui.input(|i| i.pointer.hover_pos()) {
                        if hover_pos.y >= row_rect.top() && hover_pos.y <= row_rect.bottom() {
                            if let Some(anchor) = selection_state.drag_start {
                                if let (Some(a_idx), Some(c_idx)) =
                                    (flat_index(anchor), flat_index((hunk_idx, line_idx)))
                                {
                                    let min = a_idx.min(c_idx);
                                    let max = a_idx.max(c_idx);
                                    for idx in min..=max {
                                        selection_state.selected_lines.insert(flat_map[idx]);
                                    }
                                }
                            }
                        }
                    }
                }

                if row_resp.secondary_clicked()
                    && !selection_state
                        .selected_lines
                        .contains(&(hunk_idx, line_idx))
                {
                    selection_state.selected_lines.clear();
                    selection_state.selected_lines.insert((hunk_idx, line_idx));
                    selection_state.last_clicked = Some((hunk_idx, line_idx));
                }

                row_resp.context_menu(|ui| {
                    let sel_changes_count = selection_state
                        .selected_lines
                        .iter()
                        .filter(|&&(h, l)| {
                            if let Some(hunk) = hunks.get(h) {
                                if let Some(line) = hunk.lines.get(l) {
                                    return matches!(
                                        line,
                                        DiffLine::Add { .. } | DiffLine::Del { .. }
                                    );
                                }
                            }
                            false
                        })
                        .count();

                    if is_staged {
                        let label = if sel_changes_count > 0 {
                            format!("Unstage Selected Lines ({})", sel_changes_count)
                        } else {
                            "Unstage Selected Lines".to_string()
                        };
                        if ui
                            .add_enabled(sel_changes_count > 0, egui::Button::new(label))
                            .clicked()
                        {
                            requested_action = Some(DiffAction::UnstageSelectedLines);
                            ui.close();
                        }
                    } else {
                        let stage_label = if sel_changes_count > 0 {
                            format!("Stage Selected Lines ({})", sel_changes_count)
                        } else {
                            "Stage Selected Lines".to_string()
                        };
                        if ui
                            .add_enabled(sel_changes_count > 0, egui::Button::new(stage_label))
                            .clicked()
                        {
                            requested_action = Some(DiffAction::StageSelectedLines);
                            ui.close();
                        }

                        let discard_label = if sel_changes_count > 0 {
                            format!("Discard Selected Lines ({})...", sel_changes_count)
                        } else {
                            "Discard Selected Lines...".to_string()
                        };
                        if ui
                            .add_enabled(sel_changes_count > 0, egui::Button::new(discard_label))
                            .clicked()
                        {
                            requested_action = Some(DiffAction::DiscardSelectedLines);
                            ui.close();
                        }
                    }

                    if !selection_state.selected_lines.is_empty() {
                        ui.separator();
                        if ui.button("Deselect All (Esc)").clicked() {
                            requested_action = Some(DiffAction::ClearSelection);
                            ui.close();
                        }
                    }
                });
            }

            // 1. Paint entire code background across content width
            let full_row = Rect::from_min_max(row_rect.min, pos2(row_rect.right(), draw_bottom));
            if is_selected {
                paint_azzurrino_selection(ui.painter(), full_row);
            } else {
                ui.painter()
                    .rect_filled(full_row, CornerRadius::ZERO, code_bg);
                if is_working_tree && row_resp.hovered() {
                    ui.painter().rect_filled(
                        full_row,
                        CornerRadius::ZERO,
                        Color32::from_white_alpha(10),
                    );
                }
            }

            // 2. Draw code text in content coordinates (scrolled)
            let code_start_x = row_rect.left() + gutter_w + 14.0;
            let code_clip = Rect::from_min_max(
                pos2(view_left + gutter_w, row_rect.top()),
                pos2(view_right, draw_bottom),
            );
            let text_painter = ui.painter().with_clip_rect(code_clip);
            let clean_text = text.replace('\t', "    ");
            let effective_text_color = if is_selected {
                Color32::WHITE
            } else {
                text_color
            };
            text_painter.text(
                pos2(code_start_x, row_rect.center().y),
                Align2::LEFT_CENTER,
                clean_text,
                font_code(),
                effective_text_color,
            );

            // 3. Paint sticky gutter background pinned at view_left
            let gutter_rect = Rect::from_min_max(
                pos2(view_left, row_rect.top()),
                pos2(view_left + gutter_w, draw_bottom),
            );
            if is_selected {
                ui.painter().rect_filled(
                    gutter_rect,
                    CornerRadius::ZERO,
                    COLOR_SELECTION_AZZURRINO_BG.linear_multiply(0.85),
                );
            } else {
                ui.painter()
                    .rect_filled(gutter_rect, CornerRadius::ZERO, gutter_bg);
            }

            // 4. Accent stripe on left edge of changed rows
            if is_selected {
                let stripe_rect = Rect::from_min_max(
                    pos2(view_left, row_rect.top()),
                    pos2(view_left + 3.0, draw_bottom),
                );
                ui.painter().rect_filled(
                    stripe_rect,
                    CornerRadius::ZERO,
                    COLOR_SELECTION_AZZURRINO_STRIPE,
                );
            } else if let Some(stripe) = stripe_color {
                let stripe_rect = Rect::from_min_max(
                    pos2(view_left, row_rect.top()),
                    pos2(view_left + 3.0, draw_bottom),
                );
                ui.painter()
                    .rect_filled(stripe_rect, CornerRadius::ZERO, stripe);
            }

            // 5. Gutter Line Numbers (old line number, new line number)
            let effective_linenum_color = if is_selected {
                Color32::from_rgb(175, 215, 255)
            } else {
                COLOR_DIFF_LINENUM
            };
            if !l_old.is_empty() {
                ui.painter().text(
                    pos2(view_left + 38.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    &l_old,
                    font_code(),
                    effective_linenum_color,
                );
            }
            if !l_new.is_empty() {
                ui.painter().text(
                    pos2(view_left + 80.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    &l_new,
                    font_code(),
                    effective_linenum_color,
                );
            }

            // 6. Gutter vertical divider line
            ui.painter().line_segment(
                [
                    pos2(view_left + gutter_w, row_rect.top()),
                    pos2(view_left + gutter_w, draw_bottom),
                ],
                Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
            );

            // 7. Margin Marker (+ / -)
            let sign_color = if is_selected {
                Color32::WHITE
            } else if prefix == "+" {
                COLOR_DIFF_ADD_SIGN
            } else if prefix == "-" {
                COLOR_DIFF_DEL_SIGN
            } else {
                Color32::TRANSPARENT
            };
            if prefix != " " {
                ui.painter().text(
                    pos2(view_left + 88.0, row_rect.center().y),
                    Align2::CENTER_CENTER,
                    prefix,
                    font_code(),
                    sign_color,
                );
            }
        }
    }

    requested_action
}

pub struct SplitSide<'a> {
    pub num: usize,
    pub text: &'a str,
    pub is_change: bool,
    pub hunk_idx: usize,
    pub line_idx: usize,
}

pub struct SplitRow<'a> {
    pub left: Option<SplitSide<'a>>,
    pub right: Option<SplitSide<'a>>,
}

pub fn build_split_rows<'a>(hunk_idx: usize, lines: &[DiffLine<'a>]) -> Vec<SplitRow<'a>> {
    let mut rows = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        match &lines[i] {
            DiffLine::Context {
                old_num,
                new_num,
                text,
            } => {
                rows.push(SplitRow {
                    left: Some(SplitSide {
                        num: *old_num,
                        text,
                        is_change: false,
                        hunk_idx,
                        line_idx: i,
                    }),
                    right: Some(SplitSide {
                        num: *new_num,
                        text,
                        is_change: false,
                        hunk_idx,
                        line_idx: i,
                    }),
                });
                i += 1;
            }
            DiffLine::Del { .. } => {
                let mut dels = Vec::new();
                while i < lines.len() {
                    if let DiffLine::Del { old_num, text } = &lines[i] {
                        dels.push((*old_num, *text, i));
                        i += 1;
                    } else {
                        break;
                    }
                }
                let mut adds = Vec::new();
                while i < lines.len() {
                    if let DiffLine::Add { new_num, text } = &lines[i] {
                        adds.push((*new_num, *text, i));
                        i += 1;
                    } else {
                        break;
                    }
                }

                let max_len = dels.len().max(adds.len());
                for k in 0..max_len {
                    let left = dels.get(k).map(|(num, text, l_idx)| SplitSide {
                        num: *num,
                        text,
                        is_change: true,
                        hunk_idx,
                        line_idx: *l_idx,
                    });
                    let right = adds.get(k).map(|(num, text, l_idx)| SplitSide {
                        num: *num,
                        text,
                        is_change: true,
                        hunk_idx,
                        line_idx: *l_idx,
                    });
                    rows.push(SplitRow { left, right });
                }
            }
            DiffLine::Add { new_num, text } => {
                rows.push(SplitRow {
                    left: None,
                    right: Some(SplitSide {
                        num: *new_num,
                        text,
                        is_change: true,
                        hunk_idx,
                        line_idx: i,
                    }),
                });
                i += 1;
            }
        }
    }

    rows
}

/// Dedicated Side-by-Side viewer with a single unified vertical scroll container,
/// rock-solid 50/50 scaling with resizable divider, and independent per-column horizontal slides.
fn render_side_by_side_viewer(
    ui: &mut Ui,
    hunks: &[ParsedHunk],
    file_path: &str,
    selection_state: &mut DiffSelectionState,
    is_working_tree: bool,
    is_staged: bool,
) -> Option<DiffAction> {
    let avail_w = ui.available_width().max(300.0);
    let avail_h = ui.available_height().max(100.0);
    let mut requested_action = None;

    let split_id = ui.make_persistent_id(("diff_split_ratio", file_path));
    let split_ratio: f32 = ui.data(|d| d.get_temp(split_id)).unwrap_or(0.5);

    let divider_w = 6.0;
    let content_w = (avail_w - divider_w).max(200.0);
    let left_w = (content_w * split_ratio)
        .round()
        .clamp(80.0, content_w - 80.0);
    let right_w = (content_w - left_w).max(80.0);
    let gutter_w = 58.0;

    let all_split_rows: Vec<Vec<SplitRow>> = hunks
        .iter()
        .enumerate()
        .map(|(h_idx, h)| build_split_rows(h_idx, &h.lines))
        .collect();
    let left_max_len = all_split_rows
        .iter()
        .flat_map(|rows| rows.iter())
        .filter_map(|r| r.left.as_ref().map(|l| l.text.replace('\t', "    ").len()))
        .max()
        .unwrap_or(20);
    let right_max_len = all_split_rows
        .iter()
        .flat_map(|rows| rows.iter())
        .filter_map(|r| r.right.as_ref().map(|l| l.text.replace('\t', "    ").len()))
        .max()
        .unwrap_or(20);

    let left_code_avail_w = (left_w - gutter_w - 16.0).max(10.0);
    let right_code_avail_w = (right_w - gutter_w - 16.0).max(10.0);
    let left_max_code_w = left_max_len as f32 * 7.8 + 20.0;
    let right_max_code_w = right_max_len as f32 * 7.8 + 20.0;

    let left_max_scroll = (left_max_code_w - left_code_avail_w).max(0.0);
    let right_max_scroll = (right_max_code_w - right_code_avail_w).max(0.0);

    let left_scroll_id = ui.make_persistent_id(("diff_left_scroll_x", file_path));
    let right_scroll_id = ui.make_persistent_id(("diff_right_scroll_x", file_path));
    let mut left_scroll_x: f32 = ui.data(|d| d.get_temp(left_scroll_id)).unwrap_or(0.0);
    let mut right_scroll_x: f32 = ui.data(|d| d.get_temp(right_scroll_id)).unwrap_or(0.0);

    left_scroll_x = left_scroll_x.clamp(0.0, left_max_scroll);
    right_scroll_x = right_scroll_x.clamp(0.0, right_max_scroll);

    // Independent horizontal scrolling via mouse wheel / trackpad
    let scroll_delta = ui.input(|i| i.smooth_scroll_delta);
    let shift = ui.input(|i| i.modifiers.shift);
    let h_delta = if scroll_delta.x.abs() > 0.001 {
        scroll_delta.x
    } else if shift && scroll_delta.y.abs() > 0.001 {
        scroll_delta.y
    } else {
        0.0
    };

    let start_pos = ui.cursor().min;
    if h_delta.abs() > 0.001 {
        if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
            if pos.y >= start_pos.y && pos.y <= start_pos.y + avail_h {
                if pos.x >= start_pos.x && pos.x < start_pos.x + left_w {
                    left_scroll_x = (left_scroll_x - h_delta).clamp(0.0, left_max_scroll);
                    ui.data_mut(|d| d.insert_temp(left_scroll_id, left_scroll_x));
                } else if pos.x >= start_pos.x + left_w + divider_w
                    && pos.x <= start_pos.x + avail_w
                {
                    right_scroll_x = (right_scroll_x - h_delta).clamp(0.0, right_max_scroll);
                    ui.data_mut(|d| d.insert_temp(right_scroll_id, right_scroll_x));
                }
            }
        }
    }

    let show_slides = left_max_scroll > 0.0 || right_max_scroll > 0.0;
    let slide_bar_h = if show_slides { 14.0 } else { 0.0 };
    let scroll_area_h = (avail_h - slide_bar_h).max(50.0);

    let scroll_id = ui.make_persistent_id(("side_by_side_v_scroll", file_path));

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

        egui::ScrollArea::vertical()
            .id_salt(scroll_id)
            .auto_shrink([false, false])
            .max_height(scroll_area_h)
            .scroll_bar_visibility(
                egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
            )
            .show(ui, |ui| {
                if let Some(act) = render_split_diff_table(
                    ui,
                    hunks,
                    &all_split_rows,
                    avail_w,
                    left_w,
                    right_w,
                    divider_w,
                    gutter_w,
                    left_scroll_x,
                    right_scroll_x,
                    selection_state,
                    is_working_tree,
                    is_staged,
                ) {
                    requested_action = Some(act);
                }
            });

        if show_slides {
            render_slide_bar(
                ui,
                file_path,
                avail_w,
                left_w,
                right_w,
                divider_w,
                gutter_w,
                left_max_scroll,
                right_max_scroll,
                left_max_code_w,
                right_max_code_w,
                left_code_avail_w,
                right_code_avail_w,
                &mut left_scroll_x,
                &mut right_scroll_x,
                left_scroll_id,
                right_scroll_id,
            );
        }
    });

    // Central resizable divider handle across full viewer height
    let div_center_x = start_pos.x + left_w + divider_w * 0.5;
    let div_interact_rect = Rect::from_min_max(
        pos2(div_center_x - 5.0, start_pos.y),
        pos2(div_center_x + 5.0, start_pos.y + avail_h),
    );
    let div_resp = ui.interact(div_interact_rect, split_id, Sense::click_and_drag());
    if div_resp.hovered() || div_resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
        ui.painter().line_segment(
            [
                pos2(div_center_x, start_pos.y),
                pos2(div_center_x, start_pos.y + avail_h),
            ],
            Stroke::new(2.0, COLOR_ACCENT),
        );
    }
    if div_resp.dragged() {
        let delta = div_resp.drag_delta().x;
        let new_ratio = ((left_w + delta) / content_w).clamp(0.15, 0.85);
        ui.data_mut(|d| d.insert_temp(split_id, new_ratio));
        ui.ctx().request_repaint();
    }
    if div_resp.double_clicked() {
        ui.data_mut(|d| d.insert_temp(split_id, 0.5));
        ui.ctx().request_repaint();
    }

    requested_action
}

/// Embedded Side-by-Side renderer for use inside outer vertical scroll areas (e.g. Compare View consecutive diffs).
fn render_side_by_side_embedded(ui: &mut Ui, hunks: &[ParsedHunk], file_path: &str) {
    let avail_w = ui.available_width().max(300.0);
    let split_id = ui.make_persistent_id(("embedded_split_ratio", file_path));
    let split_ratio: f32 = ui.data(|d| d.get_temp(split_id)).unwrap_or(0.5);

    let divider_w = 6.0;
    let content_w = (avail_w - divider_w).max(200.0);
    let left_w = (content_w * split_ratio)
        .round()
        .clamp(80.0, content_w - 80.0);
    let right_w = (content_w - left_w).max(80.0);
    let gutter_w = 58.0;

    let all_split_rows: Vec<Vec<SplitRow>> = hunks
        .iter()
        .enumerate()
        .map(|(h_idx, h)| build_split_rows(h_idx, &h.lines))
        .collect();
    let left_max_len = all_split_rows
        .iter()
        .flat_map(|rows| rows.iter())
        .filter_map(|r| r.left.as_ref().map(|l| l.text.replace('\t', "    ").len()))
        .max()
        .unwrap_or(20);
    let right_max_len = all_split_rows
        .iter()
        .flat_map(|rows| rows.iter())
        .filter_map(|r| r.right.as_ref().map(|l| l.text.replace('\t', "    ").len()))
        .max()
        .unwrap_or(20);

    let left_code_avail_w = (left_w - gutter_w - 16.0).max(10.0);
    let right_code_avail_w = (right_w - gutter_w - 16.0).max(10.0);
    let left_max_code_w = left_max_len as f32 * 7.8 + 20.0;
    let right_max_code_w = right_max_len as f32 * 7.8 + 20.0;

    let left_max_scroll = (left_max_code_w - left_code_avail_w).max(0.0);
    let right_max_scroll = (right_max_code_w - right_code_avail_w).max(0.0);

    let left_scroll_id = ui.make_persistent_id(("embedded_left_scroll", file_path));
    let right_scroll_id = ui.make_persistent_id(("embedded_right_scroll", file_path));
    let mut left_scroll_x: f32 = ui.data(|d| d.get_temp(left_scroll_id)).unwrap_or(0.0);
    let mut right_scroll_x: f32 = ui.data(|d| d.get_temp(right_scroll_id)).unwrap_or(0.0);

    left_scroll_x = left_scroll_x.clamp(0.0, left_max_scroll);
    right_scroll_x = right_scroll_x.clamp(0.0, right_max_scroll);

    let scroll_delta = ui.input(|i| i.smooth_scroll_delta);
    let shift = ui.input(|i| i.modifiers.shift);
    let h_delta = if scroll_delta.x.abs() > 0.001 {
        scroll_delta.x
    } else if shift && scroll_delta.y.abs() > 0.001 {
        scroll_delta.y
    } else {
        0.0
    };

    let start_pos = ui.cursor().min;
    if h_delta.abs() > 0.001 {
        if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
            if pos.x >= start_pos.x && pos.x < start_pos.x + left_w {
                left_scroll_x = (left_scroll_x - h_delta).clamp(0.0, left_max_scroll);
                ui.data_mut(|d| d.insert_temp(left_scroll_id, left_scroll_x));
            } else if pos.x >= start_pos.x + left_w + divider_w && pos.x <= start_pos.x + avail_w {
                right_scroll_x = (right_scroll_x - h_delta).clamp(0.0, right_max_scroll);
                ui.data_mut(|d| d.insert_temp(right_scroll_id, right_scroll_x));
            }
        }
    }

    let mut dummy_sel = DiffSelectionState::default();
    let _ = render_split_diff_table(
        ui,
        hunks,
        &all_split_rows,
        avail_w,
        left_w,
        right_w,
        divider_w,
        gutter_w,
        left_scroll_x,
        right_scroll_x,
        &mut dummy_sel,
        false,
        false,
    );

    let show_slides = left_max_scroll > 0.0 || right_max_scroll > 0.0;
    if show_slides {
        render_slide_bar(
            ui,
            file_path,
            avail_w,
            left_w,
            right_w,
            divider_w,
            gutter_w,
            left_max_scroll,
            right_max_scroll,
            left_max_code_w,
            right_max_code_w,
            left_code_avail_w,
            right_code_avail_w,
            &mut left_scroll_x,
            &mut right_scroll_x,
            left_scroll_id,
            right_scroll_id,
        );
    }
}

fn render_split_diff_table(
    ui: &mut Ui,
    hunks: &[ParsedHunk],
    all_split_rows: &[Vec<SplitRow>],
    row_w: f32,
    left_w: f32,
    right_w: f32,
    divider_w: f32,
    gutter_w: f32,
    left_scroll_x: f32,
    right_scroll_x: f32,
    selection_state: &mut DiffSelectionState,
    is_working_tree: bool,
    is_staged: bool,
) -> Option<DiffAction> {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let row_height = 22.0;
    let mut requested_action = None;

    let mut flat_map: Vec<(usize, usize)> = Vec::new();
    for (h_idx, hunk) in hunks.iter().enumerate() {
        for (l_idx, _) in hunk.lines.iter().enumerate() {
            flat_map.push((h_idx, l_idx));
        }
    }

    for (hunk_idx, hunk) in hunks.iter().enumerate() {
        if hunk_idx > 0 {
            ui.add_space(10.0);
        } else {
            ui.add_space(4.0);
        }

        // Hunk Header Banner across full row width
        let (h_rect, _) = ui.allocate_exact_size(vec2(row_w, 24.0), Sense::hover());
        let h_clip = h_rect.intersect(ui.clip_rect());
        if h_clip.is_positive() {
            ui.painter()
                .rect_filled(h_rect, CornerRadius::same(3), COLOR_HUNK_BG);
            ui.painter().rect_stroke(
                h_rect,
                CornerRadius::same(3),
                Stroke::new(1.0, COLOR_HUNK_BORDER),
                egui::epaint::StrokeKind::Inside,
            );
            ui.painter().with_clip_rect(h_clip).text(
                pos2(h_rect.left() + 10.0, h_rect.center().y),
                Align2::LEFT_CENTER,
                hunk.header,
                font_code(),
                COLOR_HUNK_TEXT,
            );
        }

        ui.add_space(2.0);

        let split_rows = &all_split_rows[hunk_idx];
        for row in split_rows {
            let (row_rect, _) = ui.allocate_exact_size(vec2(row_w, row_height), Sense::hover());

            // View frustum culling: skip rendering commands for off-screen rows
            if row_rect.bottom() < ui.clip_rect().top() || row_rect.top() > ui.clip_rect().bottom()
            {
                continue;
            }

            let draw_bottom = row_rect.bottom() + 0.5;
            let left_rect = Rect::from_min_max(
                row_rect.left_top(),
                pos2(row_rect.left() + left_w, draw_bottom),
            );
            let div_rect = Rect::from_min_max(
                pos2(row_rect.left() + left_w, row_rect.top()),
                pos2(row_rect.left() + left_w + divider_w, draw_bottom),
            );
            let right_rect = Rect::from_min_max(
                pos2(row_rect.left() + left_w + divider_w, row_rect.top()),
                pos2(row_rect.left() + left_w + divider_w + right_w, draw_bottom),
            );

            let hover_pos = ui.input(|i| i.pointer.hover_pos());

            // 1. Render Left Cell
            if let Some(left) = &row.left {
                let is_selected = is_working_tree
                    && selection_state
                        .selected_lines
                        .contains(&(left.hunk_idx, left.line_idx));
                let left_id = ui.make_persistent_id(("split_left", left.hunk_idx, left.line_idx));
                let left_resp = ui.interact(
                    left_rect,
                    left_id,
                    if is_working_tree {
                        Sense::click_and_drag()
                    } else {
                        Sense::hover()
                    },
                );

                if is_working_tree {
                    if left_resp.hovered() && !is_selected {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if left_resp.clicked() {
                        let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                        let is_shift = ui.input(|i| i.modifiers.shift);
                        if is_shift && selection_state.last_clicked.is_some() {
                            let anchor = selection_state.last_clicked.unwrap();
                            if let (Some(a_idx), Some(c_idx)) = (
                                flat_map.iter().position(|&x| x == anchor),
                                flat_map
                                    .iter()
                                    .position(|&x| x == (left.hunk_idx, left.line_idx)),
                            ) {
                                let min = a_idx.min(c_idx);
                                let max = a_idx.max(c_idx);
                                for idx in min..=max {
                                    selection_state.selected_lines.insert(flat_map[idx]);
                                }
                            }
                        } else if is_ctrl {
                            if selection_state
                                .selected_lines
                                .contains(&(left.hunk_idx, left.line_idx))
                            {
                                selection_state
                                    .selected_lines
                                    .remove(&(left.hunk_idx, left.line_idx));
                            } else {
                                selection_state
                                    .selected_lines
                                    .insert((left.hunk_idx, left.line_idx));
                                selection_state.last_clicked = Some((left.hunk_idx, left.line_idx));
                            }
                        } else {
                            selection_state.selected_lines.clear();
                            selection_state
                                .selected_lines
                                .insert((left.hunk_idx, left.line_idx));
                            selection_state.last_clicked = Some((left.hunk_idx, left.line_idx));
                        }
                    }

                    if left_resp.drag_started() {
                        let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                        if !is_ctrl
                            && !selection_state
                                .selected_lines
                                .contains(&(left.hunk_idx, left.line_idx))
                        {
                            selection_state.selected_lines.clear();
                        }
                        selection_state
                            .selected_lines
                            .insert((left.hunk_idx, left.line_idx));
                        selection_state.drag_start = Some((left.hunk_idx, left.line_idx));
                        selection_state.last_clicked = Some((left.hunk_idx, left.line_idx));
                        selection_state.is_dragging = true;
                    }

                    if selection_state.is_dragging {
                        if let Some(pos) = hover_pos {
                            if pos.y >= left_rect.top()
                                && pos.y <= left_rect.bottom()
                                && pos.x >= left_rect.left()
                                && pos.x <= left_rect.right()
                            {
                                if let Some(anchor) = selection_state.drag_start {
                                    if let (Some(a_idx), Some(c_idx)) = (
                                        flat_map.iter().position(|&x| x == anchor),
                                        flat_map
                                            .iter()
                                            .position(|&x| x == (left.hunk_idx, left.line_idx)),
                                    ) {
                                        let min = a_idx.min(c_idx);
                                        let max = a_idx.max(c_idx);
                                        for idx in min..=max {
                                            selection_state.selected_lines.insert(flat_map[idx]);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if left_resp.secondary_clicked()
                        && !selection_state
                            .selected_lines
                            .contains(&(left.hunk_idx, left.line_idx))
                    {
                        selection_state.selected_lines.clear();
                        selection_state
                            .selected_lines
                            .insert((left.hunk_idx, left.line_idx));
                        selection_state.last_clicked = Some((left.hunk_idx, left.line_idx));
                    }

                    left_resp.context_menu(|ui| {
                        let sel_changes_count = selection_state
                            .selected_lines
                            .iter()
                            .filter(|&&(h, l)| {
                                if let Some(hunk) = hunks.get(h) {
                                    if let Some(line) = hunk.lines.get(l) {
                                        return matches!(
                                            line,
                                            DiffLine::Add { .. } | DiffLine::Del { .. }
                                        );
                                    }
                                }
                                false
                            })
                            .count();

                        if is_staged {
                            let label = if sel_changes_count > 0 {
                                format!("Unstage Selected Lines ({})", sel_changes_count)
                            } else {
                                "Unstage Selected Lines".to_string()
                            };
                            if ui
                                .add_enabled(sel_changes_count > 0, egui::Button::new(label))
                                .clicked()
                            {
                                requested_action = Some(DiffAction::UnstageSelectedLines);
                                ui.close();
                            }
                        } else {
                            let stage_label = if sel_changes_count > 0 {
                                format!("Stage Selected Lines ({})", sel_changes_count)
                            } else {
                                "Stage Selected Lines".to_string()
                            };
                            if ui
                                .add_enabled(sel_changes_count > 0, egui::Button::new(stage_label))
                                .clicked()
                            {
                                requested_action = Some(DiffAction::StageSelectedLines);
                                ui.close();
                            }

                            let discard_label = if sel_changes_count > 0 {
                                format!("Discard Selected Lines ({})...", sel_changes_count)
                            } else {
                                "Discard Selected Lines...".to_string()
                            };
                            if ui
                                .add_enabled(
                                    sel_changes_count > 0,
                                    egui::Button::new(discard_label),
                                )
                                .clicked()
                            {
                                requested_action = Some(DiffAction::DiscardSelectedLines);
                                ui.close();
                            }
                        }

                        if !selection_state.selected_lines.is_empty() {
                            ui.separator();
                            if ui.button("Deselect All (Esc)").clicked() {
                                requested_action = Some(DiffAction::ClearSelection);
                                ui.close();
                            }
                        }
                    });
                }

                let (gutter_bg, code_bg, stripe_color, text_color, sign, sign_color) =
                    if left.is_change {
                        (
                            COLOR_DIFF_DEL_GUTTER_BG,
                            COLOR_DIFF_DEL_CODE_BG,
                            Some(COLOR_DIFF_DEL_STRIPE),
                            COLOR_DIFF_DEL_TEXT,
                            "-",
                            COLOR_DIFF_DEL_SIGN,
                        )
                    } else {
                        (
                            COLOR_DIFF_BG_GUTTER,
                            COLOR_DIFF_BG_CODE,
                            None,
                            COLOR_DIFF_CTX_TEXT,
                            "",
                            Color32::TRANSPARENT,
                        )
                    };

                if is_selected {
                    paint_azzurrino_selection(ui.painter(), left_rect);
                } else {
                    ui.painter()
                        .rect_filled(left_rect, CornerRadius::ZERO, code_bg);
                    if let Some(pos) = hover_pos {
                        if pos.y >= left_rect.top()
                            && pos.y <= left_rect.bottom()
                            && pos.x >= left_rect.left()
                            && pos.x <= left_rect.right()
                        {
                            ui.painter().rect_filled(
                                left_rect,
                                CornerRadius::ZERO,
                                Color32::from_white_alpha(7),
                            );
                        }
                    }
                }

                // Scrolled and strictly clipped code text
                let left_code_clip = Rect::from_min_max(
                    pos2(left_rect.left() + gutter_w, left_rect.top()),
                    pos2(left_rect.right(), draw_bottom),
                )
                .intersect(ui.clip_rect());

                if left_code_clip.is_positive() {
                    let text_x = left_rect.left() + gutter_w + 10.0 - left_scroll_x;
                    let clean_text = left
                        .text
                        .trim_end_matches(['\r', '\n'])
                        .replace('\t', "    ");
                    let effective_text_color = if is_selected {
                        Color32::WHITE
                    } else {
                        text_color
                    };
                    ui.painter().with_clip_rect(left_code_clip).text(
                        pos2(text_x, left_rect.center().y),
                        Align2::LEFT_CENTER,
                        clean_text,
                        font_code(),
                        effective_text_color,
                    );
                }

                // Sticky Gutter on left
                let gutter_rect = Rect::from_min_max(
                    left_rect.min,
                    pos2(left_rect.left() + gutter_w, draw_bottom),
                );
                if is_selected {
                    ui.painter().rect_filled(
                        gutter_rect,
                        CornerRadius::ZERO,
                        COLOR_SELECTION_AZZURRINO_BG.linear_multiply(0.85),
                    );
                } else {
                    ui.painter()
                        .rect_filled(gutter_rect, CornerRadius::ZERO, gutter_bg);
                }

                if is_selected {
                    let stripe_rect = Rect::from_min_max(
                        left_rect.min,
                        pos2(left_rect.left() + 3.0, draw_bottom),
                    );
                    ui.painter().rect_filled(
                        stripe_rect,
                        CornerRadius::ZERO,
                        COLOR_SELECTION_AZZURRINO_STRIPE,
                    );
                } else if let Some(stripe) = stripe_color {
                    let stripe_rect = Rect::from_min_max(
                        left_rect.min,
                        pos2(left_rect.left() + 3.0, draw_bottom),
                    );
                    ui.painter()
                        .rect_filled(stripe_rect, CornerRadius::ZERO, stripe);
                }

                let effective_linenum_color = if is_selected {
                    Color32::from_rgb(175, 215, 255)
                } else {
                    COLOR_DIFF_LINENUM
                };

                ui.painter().text(
                    pos2(left_rect.left() + 38.0, left_rect.center().y),
                    Align2::RIGHT_CENTER,
                    left.num.to_string(),
                    font_code(),
                    effective_linenum_color,
                );

                let effective_sign_color = if is_selected {
                    Color32::WHITE
                } else {
                    sign_color
                };

                if !sign.is_empty() {
                    ui.painter().text(
                        pos2(left_rect.left() + 48.0, left_rect.center().y),
                        Align2::CENTER_CENTER,
                        sign,
                        font_code(),
                        effective_sign_color,
                    );
                }

                ui.painter().line_segment(
                    [
                        pos2(left_rect.left() + gutter_w, left_rect.top()),
                        pos2(left_rect.left() + gutter_w, draw_bottom),
                    ],
                    Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
                );
            } else {
                ui.painter()
                    .rect_filled(left_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
                let gutter_rect = Rect::from_min_max(
                    left_rect.min,
                    pos2(left_rect.left() + gutter_w, draw_bottom),
                );
                ui.painter()
                    .rect_filled(gutter_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
                ui.painter().line_segment(
                    [
                        pos2(left_rect.left() + gutter_w, left_rect.top()),
                        pos2(left_rect.left() + gutter_w, draw_bottom),
                    ],
                    Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
                );
            }

            // 2. Render Divider
            ui.painter()
                .rect_filled(div_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
            ui.painter().line_segment(
                [
                    pos2(div_rect.center().x, div_rect.top()),
                    pos2(div_rect.center().x, draw_bottom),
                ],
                Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
            );

            // 3. Render Right Cell
            if let Some(right) = &row.right {
                let is_selected = is_working_tree
                    && selection_state
                        .selected_lines
                        .contains(&(right.hunk_idx, right.line_idx));
                let right_id =
                    ui.make_persistent_id(("split_right", right.hunk_idx, right.line_idx));
                let right_resp = ui.interact(
                    right_rect,
                    right_id,
                    if is_working_tree {
                        Sense::click_and_drag()
                    } else {
                        Sense::hover()
                    },
                );

                if is_working_tree {
                    if right_resp.hovered() && !is_selected {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if right_resp.clicked() {
                        let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                        let is_shift = ui.input(|i| i.modifiers.shift);
                        if is_shift && selection_state.last_clicked.is_some() {
                            let anchor = selection_state.last_clicked.unwrap();
                            if let (Some(a_idx), Some(c_idx)) = (
                                flat_map.iter().position(|&x| x == anchor),
                                flat_map
                                    .iter()
                                    .position(|&x| x == (right.hunk_idx, right.line_idx)),
                            ) {
                                let min = a_idx.min(c_idx);
                                let max = a_idx.max(c_idx);
                                for idx in min..=max {
                                    selection_state.selected_lines.insert(flat_map[idx]);
                                }
                            }
                        } else if is_ctrl {
                            if selection_state
                                .selected_lines
                                .contains(&(right.hunk_idx, right.line_idx))
                            {
                                selection_state
                                    .selected_lines
                                    .remove(&(right.hunk_idx, right.line_idx));
                            } else {
                                selection_state
                                    .selected_lines
                                    .insert((right.hunk_idx, right.line_idx));
                                selection_state.last_clicked =
                                    Some((right.hunk_idx, right.line_idx));
                            }
                        } else {
                            selection_state.selected_lines.clear();
                            selection_state
                                .selected_lines
                                .insert((right.hunk_idx, right.line_idx));
                            selection_state.last_clicked = Some((right.hunk_idx, right.line_idx));
                        }
                    }

                    if right_resp.drag_started() {
                        let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                        if !is_ctrl
                            && !selection_state
                                .selected_lines
                                .contains(&(right.hunk_idx, right.line_idx))
                        {
                            selection_state.selected_lines.clear();
                        }
                        selection_state
                            .selected_lines
                            .insert((right.hunk_idx, right.line_idx));
                        selection_state.drag_start = Some((right.hunk_idx, right.line_idx));
                        selection_state.last_clicked = Some((right.hunk_idx, right.line_idx));
                        selection_state.is_dragging = true;
                    }

                    if selection_state.is_dragging {
                        if let Some(pos) = hover_pos {
                            if pos.y >= right_rect.top()
                                && pos.y <= right_rect.bottom()
                                && pos.x >= right_rect.left()
                                && pos.x <= right_rect.right()
                            {
                                if let Some(anchor) = selection_state.drag_start {
                                    if let (Some(a_idx), Some(c_idx)) = (
                                        flat_map.iter().position(|&x| x == anchor),
                                        flat_map
                                            .iter()
                                            .position(|&x| x == (right.hunk_idx, right.line_idx)),
                                    ) {
                                        let min = a_idx.min(c_idx);
                                        let max = a_idx.max(c_idx);
                                        for idx in min..=max {
                                            selection_state.selected_lines.insert(flat_map[idx]);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if right_resp.secondary_clicked()
                        && !selection_state
                            .selected_lines
                            .contains(&(right.hunk_idx, right.line_idx))
                    {
                        selection_state.selected_lines.clear();
                        selection_state
                            .selected_lines
                            .insert((right.hunk_idx, right.line_idx));
                        selection_state.last_clicked = Some((right.hunk_idx, right.line_idx));
                    }

                    right_resp.context_menu(|ui| {
                        let sel_changes_count = selection_state
                            .selected_lines
                            .iter()
                            .filter(|&&(h, l)| {
                                if let Some(hunk) = hunks.get(h) {
                                    if let Some(line) = hunk.lines.get(l) {
                                        return matches!(
                                            line,
                                            DiffLine::Add { .. } | DiffLine::Del { .. }
                                        );
                                    }
                                }
                                false
                            })
                            .count();

                        if is_staged {
                            let label = if sel_changes_count > 0 {
                                format!("Unstage Selected Lines ({})", sel_changes_count)
                            } else {
                                "Unstage Selected Lines".to_string()
                            };
                            if ui
                                .add_enabled(sel_changes_count > 0, egui::Button::new(label))
                                .clicked()
                            {
                                requested_action = Some(DiffAction::UnstageSelectedLines);
                                ui.close();
                            }
                        } else {
                            let stage_label = if sel_changes_count > 0 {
                                format!("Stage Selected Lines ({})", sel_changes_count)
                            } else {
                                "Stage Selected Lines".to_string()
                            };
                            if ui
                                .add_enabled(sel_changes_count > 0, egui::Button::new(stage_label))
                                .clicked()
                            {
                                requested_action = Some(DiffAction::StageSelectedLines);
                                ui.close();
                            }

                            let discard_label = if sel_changes_count > 0 {
                                format!("Discard Selected Lines ({})...", sel_changes_count)
                            } else {
                                "Discard Selected Lines...".to_string()
                            };
                            if ui
                                .add_enabled(
                                    sel_changes_count > 0,
                                    egui::Button::new(discard_label),
                                )
                                .clicked()
                            {
                                requested_action = Some(DiffAction::DiscardSelectedLines);
                                ui.close();
                            }
                        }

                        if !selection_state.selected_lines.is_empty() {
                            ui.separator();
                            if ui.button("Deselect All (Esc)").clicked() {
                                requested_action = Some(DiffAction::ClearSelection);
                                ui.close();
                            }
                        }
                    });
                }

                let (gutter_bg, code_bg, stripe_color, text_color, sign, sign_color) =
                    if right.is_change {
                        (
                            COLOR_DIFF_ADD_GUTTER_BG,
                            COLOR_DIFF_ADD_CODE_BG,
                            Some(COLOR_DIFF_ADD_STRIPE),
                            COLOR_DIFF_ADD_TEXT,
                            "+",
                            COLOR_DIFF_ADD_SIGN,
                        )
                    } else {
                        (
                            COLOR_DIFF_BG_GUTTER,
                            COLOR_DIFF_BG_CODE,
                            None,
                            COLOR_DIFF_CTX_TEXT,
                            "",
                            Color32::TRANSPARENT,
                        )
                    };

                if is_selected {
                    paint_azzurrino_selection(ui.painter(), right_rect);
                } else {
                    ui.painter()
                        .rect_filled(right_rect, CornerRadius::ZERO, code_bg);
                    if let Some(pos) = hover_pos {
                        if pos.y >= right_rect.top()
                            && pos.y <= right_rect.bottom()
                            && pos.x >= right_rect.left()
                            && pos.x <= right_rect.right()
                        {
                            ui.painter().rect_filled(
                                right_rect,
                                CornerRadius::ZERO,
                                Color32::from_white_alpha(7),
                            );
                        }
                    }
                }

                // Scrolled and strictly clipped code text
                let right_code_clip = Rect::from_min_max(
                    pos2(right_rect.left() + gutter_w, right_rect.top()),
                    pos2(right_rect.right(), draw_bottom),
                )
                .intersect(ui.clip_rect());

                if right_code_clip.is_positive() {
                    let text_x = right_rect.left() + gutter_w + 10.0 - right_scroll_x;
                    let clean_text = right
                        .text
                        .trim_end_matches(['\r', '\n'])
                        .replace('\t', "    ");
                    let effective_text_color = if is_selected {
                        Color32::WHITE
                    } else {
                        text_color
                    };
                    ui.painter().with_clip_rect(right_code_clip).text(
                        pos2(text_x, right_rect.center().y),
                        Align2::LEFT_CENTER,
                        clean_text,
                        font_code(),
                        effective_text_color,
                    );
                }

                // Sticky Gutter on right
                let gutter_rect = Rect::from_min_max(
                    right_rect.min,
                    pos2(right_rect.left() + gutter_w, draw_bottom),
                );
                if is_selected {
                    ui.painter().rect_filled(
                        gutter_rect,
                        CornerRadius::ZERO,
                        COLOR_SELECTION_AZZURRINO_BG.linear_multiply(0.85),
                    );
                } else {
                    ui.painter()
                        .rect_filled(gutter_rect, CornerRadius::ZERO, gutter_bg);
                }

                if is_selected {
                    let stripe_rect = Rect::from_min_max(
                        right_rect.min,
                        pos2(right_rect.left() + 3.0, draw_bottom),
                    );
                    ui.painter().rect_filled(
                        stripe_rect,
                        CornerRadius::ZERO,
                        COLOR_SELECTION_AZZURRINO_STRIPE,
                    );
                } else if let Some(stripe) = stripe_color {
                    let stripe_rect = Rect::from_min_max(
                        right_rect.min,
                        pos2(right_rect.left() + 3.0, draw_bottom),
                    );
                    ui.painter()
                        .rect_filled(stripe_rect, CornerRadius::ZERO, stripe);
                }

                let effective_linenum_color = if is_selected {
                    Color32::from_rgb(175, 215, 255)
                } else {
                    COLOR_DIFF_LINENUM
                };

                ui.painter().text(
                    pos2(right_rect.left() + 38.0, right_rect.center().y),
                    Align2::RIGHT_CENTER,
                    right.num.to_string(),
                    font_code(),
                    effective_linenum_color,
                );

                let effective_sign_color = if is_selected {
                    Color32::WHITE
                } else {
                    sign_color
                };

                if !sign.is_empty() {
                    ui.painter().text(
                        pos2(right_rect.left() + 48.0, right_rect.center().y),
                        Align2::CENTER_CENTER,
                        sign,
                        font_code(),
                        effective_sign_color,
                    );
                }

                ui.painter().line_segment(
                    [
                        pos2(right_rect.left() + gutter_w, right_rect.top()),
                        pos2(right_rect.left() + gutter_w, draw_bottom),
                    ],
                    Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
                );
            } else {
                ui.painter()
                    .rect_filled(right_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
                let gutter_rect = Rect::from_min_max(
                    right_rect.min,
                    pos2(right_rect.left() + gutter_w, draw_bottom),
                );
                ui.painter()
                    .rect_filled(gutter_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
                ui.painter().line_segment(
                    [
                        pos2(right_rect.left() + gutter_w, right_rect.top()),
                        pos2(right_rect.left() + gutter_w, draw_bottom),
                    ],
                    Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
                );
            }
        }
    }

    requested_action
}

fn render_slide_bar(
    ui: &mut Ui,
    file_path: &str,
    row_w: f32,
    left_w: f32,
    right_w: f32,
    divider_w: f32,
    gutter_w: f32,
    left_max_scroll: f32,
    right_max_scroll: f32,
    left_max_code_w: f32,
    right_max_code_w: f32,
    left_code_avail_w: f32,
    right_code_avail_w: f32,
    left_scroll_x: &mut f32,
    right_scroll_x: &mut f32,
    left_scroll_id: egui::Id,
    right_scroll_id: egui::Id,
) {
    let slide_bar_h = 14.0;
    let (bar_rect, _) = ui.allocate_exact_size(vec2(row_w, slide_bar_h), Sense::hover());
    let bar_top = bar_rect.top();
    let bar_bottom = bar_rect.bottom();
    let bar_left = bar_rect.left();

    // Background track & top border
    ui.painter()
        .rect_filled(bar_rect, CornerRadius::ZERO, Color32::from_rgb(18, 20, 24));
    ui.painter().line_segment(
        [pos2(bar_left, bar_top), pos2(bar_rect.right(), bar_top)],
        Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
    );

    // Left Column Slide Area
    let left_gutter_corner = Rect::from_min_max(
        pos2(bar_left, bar_top),
        pos2(bar_left + gutter_w, bar_bottom),
    );
    ui.painter()
        .rect_filled(left_gutter_corner, CornerRadius::ZERO, COLOR_DIFF_BG_GUTTER);
    ui.painter().line_segment(
        [
            pos2(bar_left + gutter_w, bar_top),
            pos2(bar_left + gutter_w, bar_bottom),
        ],
        Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
    );

    let left_track_rect = Rect::from_min_max(
        pos2(bar_left + gutter_w, bar_top),
        pos2(bar_left + left_w, bar_bottom),
    );
    if left_max_scroll > 0.0 {
        let track_w = left_track_rect.width();
        let view_ratio = (left_code_avail_w / left_max_code_w).clamp(0.08, 0.95);
        let thumb_w = (track_w * view_ratio).clamp(24.0, track_w);
        let travel = (track_w - thumb_w).max(1.0);
        let thumb_offset = (*left_scroll_x / left_max_scroll) * travel;
        let thumb_rect = Rect::from_min_size(
            pos2(left_track_rect.left() + thumb_offset, bar_top + 2.5),
            vec2(thumb_w, bar_rect.height() - 5.0),
        );

        let slide_resp = ui.interact(
            left_track_rect,
            ui.make_persistent_id(("diff_left_slide_track", file_path)),
            Sense::click_and_drag(),
        );
        if slide_resp.hovered() || slide_resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if slide_resp.dragged() {
            let dx = slide_resp.drag_delta().x;
            *left_scroll_x =
                (*left_scroll_x + dx * (left_max_scroll / travel)).clamp(0.0, left_max_scroll);
            ui.data_mut(|d| d.insert_temp(left_scroll_id, *left_scroll_x));
        }
        if slide_resp.clicked() {
            if let Some(pos) = slide_resp.interact_pointer_pos() {
                let target_x = (pos.x - left_track_rect.left() - thumb_w * 0.5).clamp(0.0, travel);
                *left_scroll_x = (target_x / travel * left_max_scroll).clamp(0.0, left_max_scroll);
                ui.data_mut(|d| d.insert_temp(left_scroll_id, *left_scroll_x));
            }
        }

        let thumb_color = if slide_resp.dragged() {
            Color32::from_rgb(130, 140, 165)
        } else if slide_resp.hovered() {
            Color32::from_rgb(95, 105, 125)
        } else {
            Color32::from_rgb(60, 68, 82)
        };
        ui.painter()
            .rect_filled(thumb_rect, CornerRadius::same(3), thumb_color);
    }

    // Divider corner
    let div_bottom_rect = Rect::from_min_max(
        pos2(bar_left + left_w, bar_top),
        pos2(bar_left + left_w + divider_w, bar_bottom),
    );
    ui.painter()
        .rect_filled(div_bottom_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
    ui.painter().line_segment(
        [
            pos2(div_bottom_rect.center().x, bar_top),
            pos2(div_bottom_rect.center().x, bar_bottom),
        ],
        Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
    );

    // Right Column Slide Area
    let right_gutter_corner = Rect::from_min_max(
        pos2(bar_left + left_w + divider_w, bar_top),
        pos2(bar_left + left_w + divider_w + gutter_w, bar_bottom),
    );
    ui.painter().rect_filled(
        right_gutter_corner,
        CornerRadius::ZERO,
        COLOR_DIFF_BG_GUTTER,
    );
    ui.painter().line_segment(
        [
            pos2(bar_left + left_w + divider_w + gutter_w, bar_top),
            pos2(bar_left + left_w + divider_w + gutter_w, bar_bottom),
        ],
        Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
    );

    let right_track_rect = Rect::from_min_max(
        pos2(bar_left + left_w + divider_w + gutter_w, bar_top),
        pos2(bar_left + left_w + divider_w + right_w, bar_bottom),
    );
    if right_max_scroll > 0.0 {
        let track_w = right_track_rect.width();
        let view_ratio = (right_code_avail_w / right_max_code_w).clamp(0.08, 0.95);
        let thumb_w = (track_w * view_ratio).clamp(24.0, track_w);
        let travel = (track_w - thumb_w).max(1.0);
        let thumb_offset = (*right_scroll_x / right_max_scroll) * travel;
        let thumb_rect = Rect::from_min_size(
            pos2(right_track_rect.left() + thumb_offset, bar_top + 2.5),
            vec2(thumb_w, bar_rect.height() - 5.0),
        );

        let slide_resp = ui.interact(
            right_track_rect,
            ui.make_persistent_id(("diff_right_slide_track", file_path)),
            Sense::click_and_drag(),
        );
        if slide_resp.hovered() || slide_resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if slide_resp.dragged() {
            let dx = slide_resp.drag_delta().x;
            *right_scroll_x =
                (*right_scroll_x + dx * (right_max_scroll / travel)).clamp(0.0, right_max_scroll);
            ui.data_mut(|d| d.insert_temp(right_scroll_id, *right_scroll_x));
        }
        if slide_resp.clicked() {
            if let Some(pos) = slide_resp.interact_pointer_pos() {
                let target_x = (pos.x - right_track_rect.left() - thumb_w * 0.5).clamp(0.0, travel);
                *right_scroll_x =
                    (target_x / travel * right_max_scroll).clamp(0.0, right_max_scroll);
                ui.data_mut(|d| d.insert_temp(right_scroll_id, *right_scroll_x));
            }
        }

        let thumb_color = if slide_resp.dragged() {
            Color32::from_rgb(130, 140, 165)
        } else if slide_resp.hovered() {
            Color32::from_rgb(95, 105, 125)
        } else {
            Color32::from_rgb(60, 68, 82)
        };
        ui.painter()
            .rect_filled(thumb_rect, CornerRadius::same(3), thumb_color);
    }
}

fn parse_hunk_numbers(line: &str, old_num: &mut usize, new_num: &mut usize) {
    if let Some(start) = line.find('-') {
        if let Some(space) = line[start + 1..].find(' ') {
            let old_part = &line[start + 1..start + 1 + space];
            let num = old_part.split(',').next().unwrap_or("0");
            *old_num = num.parse::<usize>().unwrap_or(1).saturating_sub(1);
        }
    }
    if let Some(start) = line.find('+') {
        if let Some(space) = line[start + 1..].find(' ') {
            let new_part = &line[start + 1..start + 1 + space];
            let num = new_part.split(',').next().unwrap_or("0");
            *new_num = num.parse::<usize>().unwrap_or(1).saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_view_draws_only_the_rows_in_view() {
        let mut diff = String::from("diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,6000 +1,6000 @@\n");
        for i in 0..6000 {
            diff.push_str(&format!("-old line {i}\n+new line {i}\n"));
        }
        let ctx = egui::Context::default();
        let mut selection = DiffSelectionState::default();
        let mut mode = DiffMode::Unified;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            render_diff_viewer(ui, &diff, "f.rs", &mut mode, &mut selection, true, false);
        });
        output.textures_delta.clear();
        let texts = output
            .shapes
            .iter()
            .filter(|clipped| matches!(clipped.shape, egui::Shape::Text(_)))
            .count();
        // 800px of 22px rows is ~36 rows with a few texts each; 12,000 rows would be thousands.
        assert!(texts < 400, "{texts} text shapes for a 12,000-line diff");
    }

    #[test]
    fn test_parse_diff_and_split_rows() {
        let diff = r#"diff --git a/src/main.rs b/src/main.rs
index 1234567..89abcdef 100644
--- a/src/main.rs
+++ b/src/main.rs
@@ -1,4 +1,5 @@
 fn main() {
-    let old_var = 42;
+    let new_var = 100;
+    let extra_line = "this is a very long line of code that requires horizontal scrolling to be fully readable";
 }
"#;

        let hunks = parse_diff(diff);
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].lines.len(), 5);

        let split_rows = build_split_rows(0, &hunks[0].lines);
        assert_eq!(split_rows.len(), 4);

        // Row 0: Context `fn main() {`
        assert!(split_rows[0].left.is_some());
        assert!(split_rows[0].right.is_some());
        assert_eq!(split_rows[0].left.as_ref().unwrap().is_change, false);

        // Row 1: Modified line (old_var on left, new_var on right)
        assert!(split_rows[1].left.is_some());
        assert!(split_rows[1].right.is_some());
        assert_eq!(split_rows[1].left.as_ref().unwrap().is_change, true);
        assert_eq!(split_rows[1].right.as_ref().unwrap().is_change, true);
        assert_eq!(
            split_rows[1].left.as_ref().unwrap().text,
            "    let old_var = 42;"
        );
        assert_eq!(
            split_rows[1].right.as_ref().unwrap().text,
            "    let new_var = 100;"
        );

        // Row 2: Addition (extra_line on right, empty on left)
        assert!(split_rows[2].left.is_none());
        assert!(split_rows[2].right.is_some());
        assert_eq!(split_rows[2].right.as_ref().unwrap().is_change, true);
        assert!(
            split_rows[2]
                .right
                .as_ref()
                .unwrap()
                .text
                .contains("horizontal scrolling")
        );

        // Row 3: Context `}`
        assert!(split_rows[3].left.is_some());
        assert!(split_rows[3].right.is_some());
        assert_eq!(split_rows[3].left.as_ref().unwrap().is_change, false);
    }

    #[test]
    fn test_side_by_side_metrics_and_column_bounds() {
        let diff = r#"@@ -1,2 +1,2 @@
-short
+	let very_long_line_with_tabs = "this is a long string that definitely overflows regular column bounds and needs horizontal scrolling!";
"#;
        let hunks = parse_diff(diff);
        let split_rows = build_split_rows(0, &hunks[0].lines);
        assert_eq!(split_rows.len(), 1);

        let left_max_len = split_rows
            .iter()
            .filter_map(|r| r.left.as_ref().map(|l| l.text.replace('\t', "    ").len()))
            .max()
            .unwrap_or(0);
        let right_max_len = split_rows
            .iter()
            .filter_map(|r| r.right.as_ref().map(|l| l.text.replace('\t', "    ").len()))
            .max()
            .unwrap_or(0);

        assert_eq!(left_max_len, 5); // "short"
        assert!(right_max_len > 100); // Expanded tab + long string

        let gutter_w: f32 = 58.0;
        let col_w: f32 = 300.0;
        let left_code_avail_w = (col_w - gutter_w - 16.0).max(10.0);
        let right_code_avail_w = (col_w - gutter_w - 16.0).max(10.0);

        let left_max_code_w = left_max_len as f32 * 7.8 + 20.0;
        let right_max_code_w = right_max_len as f32 * 7.8 + 20.0;

        let left_max_scroll = (left_max_code_w - left_code_avail_w).max(0.0);
        let right_max_scroll = (right_max_code_w - right_code_avail_w).max(0.0);

        assert_eq!(left_max_scroll, 0.0); // Left doesn't overflow
        assert!(right_max_scroll > 500.0); // Right overflows and needs slide
    }
}
