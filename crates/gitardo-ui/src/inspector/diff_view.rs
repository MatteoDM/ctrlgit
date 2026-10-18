use egui::{pos2, vec2, Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui};
use crate::theme::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffMode {
    Unified,
    SideBySide,
}

pub fn render_diff_viewer(
    ui: &mut Ui,
    diff_text: &str,
    file_path: &str,
    mode: &mut DiffMode,
) {
    if diff_text.trim().is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(egui::RichText::new("Binary file or no differences.").font(font_heading()).color(COLOR_TEXT_DIM));
        });
        return;
    }

    let hunks = parse_diff(diff_text);
    match *mode {
        DiffMode::Unified => {
            let salt = ui.make_persistent_id(("unified_diff_viewer", file_path));
            egui::ScrollArea::both()
                .id_salt(salt)
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    render_unified(ui, &hunks);
                });
        }
        DiffMode::SideBySide => {
            render_side_by_side_viewer(ui, &hunks, file_path);
        }
    }
}

pub fn render_diff_content(
    ui: &mut Ui,
    diff_text: &str,
    mode: DiffMode,
) {
    if diff_text.trim().is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Binary file or no differences.").font(font_body()).color(COLOR_TEXT_DIM));
        });
        return;
    }

    let hunks = parse_diff(diff_text);
    match mode {
        DiffMode::Unified => render_unified(ui, &hunks),
        DiffMode::SideBySide => {
            let avail_h = ui.available_height();
            if avail_h.is_finite() && avail_h < 50_000.0 {
                render_side_by_side_viewer(ui, &hunks, "");
            } else {
                render_side_by_side_embedded(ui, &hunks);
            }
        }
    }
}

pub struct ParsedHunk<'a> {
    pub header: &'a str,
    pub lines: Vec<DiffLine<'a>>,
}

pub enum DiffLine<'a> {
    Context { old_num: usize, new_num: usize, text: &'a str },
    Add { new_num: usize, text: &'a str },
    Del { old_num: usize, text: &'a str },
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
                let text = if line.starts_with(' ') { &line[1..] } else { line };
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

pub fn render_unified(ui: &mut Ui, hunks: &[ParsedHunk]) {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

    let row_height = 22.0;
    let max_line_len = hunks
        .iter()
        .flat_map(|h| &h.lines)
        .map(|l| match l {
            DiffLine::Context { text, .. } | DiffLine::Add { text, .. } | DiffLine::Del { text, .. } => text.len(),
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
        let h_draw_rect = Rect::from_min_max(pos2(view_left, h_rect.top()), pos2(view_right, h_rect.bottom()));
        ui.painter().rect_filled(h_draw_rect, CornerRadius::same(3), COLOR_HUNK_BG);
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

        for line in &hunk.lines {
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
                DiffLine::Context { old_num, new_num, .. } => (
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
                DiffLine::Add { text, .. } | DiffLine::Del { text, .. } | DiffLine::Context { text, .. } => *text,
            };

            let (row_rect, _) = ui.allocate_exact_size(vec2(min_width, row_height), Sense::hover());
            let draw_bottom = row_rect.bottom() + 0.5;
            let view_left = ui.clip_rect().left();
            let view_right = ui.clip_rect().right();

            // 1. Paint entire code background across content width
            let full_row = Rect::from_min_max(row_rect.min, pos2(row_rect.right(), draw_bottom));
            ui.painter().rect_filled(full_row, CornerRadius::ZERO, code_bg);

            // 2. Draw code text in content coordinates (scrolled)
            let code_start_x = row_rect.left() + gutter_w + 14.0;
            let code_clip = Rect::from_min_max(pos2(view_left + gutter_w, row_rect.top()), pos2(view_right, draw_bottom));
            let text_painter = ui.painter().with_clip_rect(code_clip);
            let clean_text = text.replace('\t', "    ");
            text_painter.text(
                pos2(code_start_x, row_rect.center().y),
                Align2::LEFT_CENTER,
                clean_text,
                font_code(),
                text_color,
            );

            // 3. Paint sticky gutter background pinned at view_left
            let gutter_rect = Rect::from_min_max(pos2(view_left, row_rect.top()), pos2(view_left + gutter_w, draw_bottom));
            ui.painter().rect_filled(gutter_rect, CornerRadius::ZERO, gutter_bg);

            // 4. Accent stripe on left edge of changed rows
            if let Some(stripe) = stripe_color {
                let stripe_rect = Rect::from_min_max(pos2(view_left, row_rect.top()), pos2(view_left + 3.0, draw_bottom));
                ui.painter().rect_filled(stripe_rect, CornerRadius::ZERO, stripe);
            }

            // 5. Gutter Line Numbers (old line number, new line number)
            if !l_old.is_empty() {
                ui.painter().text(
                    pos2(view_left + 38.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    &l_old,
                    font_code(),
                    COLOR_DIFF_LINENUM,
                );
            }
            if !l_new.is_empty() {
                ui.painter().text(
                    pos2(view_left + 80.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    &l_new,
                    font_code(),
                    COLOR_DIFF_LINENUM,
                );
            }

            // 6. Gutter vertical divider line
            ui.painter().line_segment(
                [pos2(view_left + gutter_w, row_rect.top()), pos2(view_left + gutter_w, draw_bottom)],
                Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
            );

            // 7. Margin Marker (+ / -)
            let sign_color = if prefix == "+" {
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
}

pub struct SplitSide<'a> {
    pub num: usize,
    pub text: &'a str,
    pub is_change: bool,
}

pub struct SplitRow<'a> {
    pub left: Option<SplitSide<'a>>,
    pub right: Option<SplitSide<'a>>,
}

pub fn build_split_rows<'a>(lines: &[DiffLine<'a>]) -> Vec<SplitRow<'a>> {
    let mut rows = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        match &lines[i] {
            DiffLine::Context { old_num, new_num, text } => {
                rows.push(SplitRow {
                    left: Some(SplitSide { num: *old_num, text, is_change: false }),
                    right: Some(SplitSide { num: *new_num, text, is_change: false }),
                });
                i += 1;
            }
            DiffLine::Del { .. } => {
                let mut dels = Vec::new();
                while i < lines.len() {
                    if let DiffLine::Del { old_num, text } = &lines[i] {
                        dels.push((*old_num, *text));
                        i += 1;
                    } else {
                        break;
                    }
                }
                let mut adds = Vec::new();
                while i < lines.len() {
                    if let DiffLine::Add { new_num, text } = &lines[i] {
                        adds.push((*new_num, *text));
                        i += 1;
                    } else {
                        break;
                    }
                }

                let max_len = dels.len().max(adds.len());
                for k in 0..max_len {
                    let left = dels.get(k).map(|(num, text)| SplitSide {
                        num: *num,
                        text,
                        is_change: true,
                    });
                    let right = adds.get(k).map(|(num, text)| SplitSide {
                        num: *num,
                        text,
                        is_change: true,
                    });
                    rows.push(SplitRow { left, right });
                }
            }
            DiffLine::Add { new_num, text } => {
                rows.push(SplitRow {
                    left: None,
                    right: Some(SplitSide { num: *new_num, text, is_change: true }),
                });
                i += 1;
            }
        }
    }

    rows
}

/// Dedicated Side-by-Side viewer with two synchronized panes, independent horizontal scrolling per column,
/// and a resizable central divider.
fn render_side_by_side_viewer(ui: &mut Ui, hunks: &[ParsedHunk], file_path: &str) {
    let avail_w = ui.available_width().max(300.0);
    let avail_h = ui.available_height().max(100.0);

    let split_id = ui.scope_id().with("diff_split_ratio").with(file_path);
    let mut split_ratio: f32 = ui.data(|d| d.get_temp(split_id)).unwrap_or(0.5);

    let divider_w = 6.0;
    let content_w = (avail_w - divider_w).max(200.0);
    let left_col_w = (content_w * split_ratio).round().clamp(80.0, content_w - 80.0);
    let right_col_w = (content_w - left_col_w).max(80.0);

    let all_split_rows: Vec<Vec<SplitRow>> = hunks.iter().map(|h| build_split_rows(&h.lines)).collect();
    let left_max_len = all_split_rows
        .iter()
        .flat_map(|rows| rows.iter())
        .filter_map(|r| r.left.as_ref().map(|l| l.text.len()))
        .max()
        .unwrap_or(30);
    let right_max_len = all_split_rows
        .iter()
        .flat_map(|rows| rows.iter())
        .filter_map(|r| r.right.as_ref().map(|l| l.text.len()))
        .max()
        .unwrap_or(30);

    let gutter_w = 58.0;
    let left_content_w = (left_max_len as f32 * 8.0 + gutter_w + 50.0).max(left_col_w);
    let right_content_w = (right_max_len as f32 * 8.0 + gutter_w + 50.0).max(right_col_w);

    let v_sync_id = ui.scope_id().with("diff_v_sync").with(file_path);
    let mut sync_v: f32 = ui.data(|d| d.get_temp(v_sync_id)).unwrap_or(0.0);

    let left_id = ui.make_persistent_id(("split_left_pane", file_path));
    let right_id = ui.make_persistent_id(("split_right_pane", file_path));

    let last_right_id = ui.scope_id().with("diff_last_right_y").with(file_path);
    let last_right_y: f32 = ui.data(|d| d.get_temp(last_right_id)).unwrap_or(0.0);
    if let Some(right_state) = egui::scroll_area::State::load(ui.ctx(), right_id) {
        let right_y = right_state.clamped_offset().y;
        if (right_y - last_right_y).abs() > 0.01 {
            sync_v = right_y;
            ui.data_mut(|d| d.insert_temp(last_right_id, right_y));
        }
    }

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

        // Left Pane (independent horizontal scroll, synchronized vertical scroll)
        let left_out = egui::ScrollArea::both()
            .id_salt(left_id)
            .auto_shrink([false, false])
            .max_width(left_col_w)
            .max_height(avail_h)
            .vertical_scroll_offset(sync_v)
            .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                render_column_content(ui, hunks, &all_split_rows, true, left_content_w, gutter_w);
            });

        let left_v = left_out.state.clamped_offset().y;
        if (left_v - sync_v).abs() > 0.01 {
            sync_v = left_v;
        }

        // Draggable Resizable Divider
        let (div_rect, div_resp) = ui.allocate_exact_size(vec2(divider_w, avail_h), Sense::click_and_drag());
        if div_resp.hovered() || div_resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
        }
        if div_resp.dragged() {
            let delta = div_resp.drag_delta().x;
            split_ratio = ((left_col_w + delta) / content_w).clamp(0.15, 0.85);
            ui.data_mut(|d| d.insert_temp(split_id, split_ratio));
        }
        let div_color = if div_resp.hovered() || div_resp.dragged() {
            COLOR_ACCENT
        } else {
            COLOR_DIFF_GUTTER_SEP
        };
        ui.painter().rect_filled(div_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
        ui.painter().line_segment(
            [pos2(div_rect.center().x, div_rect.top()), pos2(div_rect.center().x, div_rect.bottom())],
            Stroke::new(1.0, div_color),
        );

        // Right Pane (independent horizontal scroll, synchronized vertical scroll)
        let right_out = egui::ScrollArea::both()
            .id_salt(right_id)
            .auto_shrink([false, false])
            .max_width(right_col_w)
            .max_height(avail_h)
            .vertical_scroll_offset(sync_v)
            .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                render_column_content(ui, hunks, &all_split_rows, false, right_content_w, gutter_w);
            });

        let right_v = right_out.state.clamped_offset().y;
        ui.data_mut(|d| d.insert_temp(last_right_id, right_v));
        if (right_v - sync_v).abs() > 0.01 {
            sync_v = right_v;
            ui.ctx().request_repaint();
        }

        ui.data_mut(|d| d.insert_temp(v_sync_id, sync_v));
    });
}

/// Embedded Side-by-Side renderer for use inside outer vertical scroll areas (e.g. Compare View consecutive diffs).
/// Each column has its own horizontal scrollbar with sticky line numbers.
fn render_side_by_side_embedded(ui: &mut Ui, hunks: &[ParsedHunk]) {
    let all_split_rows: Vec<Vec<SplitRow>> = hunks.iter().map(|h| build_split_rows(&h.lines)).collect();
    let left_max_len = all_split_rows
        .iter()
        .flat_map(|rows| rows.iter())
        .filter_map(|r| r.left.as_ref().map(|l| l.text.len()))
        .max()
        .unwrap_or(30);
    let right_max_len = all_split_rows
        .iter()
        .flat_map(|rows| rows.iter())
        .filter_map(|r| r.right.as_ref().map(|l| l.text.len()))
        .max()
        .unwrap_or(30);

    let avail_w = ui.available_width().max(300.0);
    let divider_w = 4.0;
    let half_w = ((avail_w - divider_w) * 0.5).max(120.0);
    let gutter_w = 58.0;

    let left_content_w = (left_max_len as f32 * 8.0 + gutter_w + 50.0).max(half_w);
    let right_content_w = (right_max_len as f32 * 8.0 + gutter_w + 50.0).max(half_w);

    let total_rows: usize = all_split_rows.iter().map(|r| r.len()).sum();
    let total_hunks = hunks.len();
    let total_content_h = (total_rows as f32 * 22.0) + (total_hunks as f32 * (24.0 + 2.0 + 10.0)).max(22.0);

    let salt_base = ui.scope_id().with("embedded_split_diff");

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

        // Left Pane (horizontal scroll only)
        egui::ScrollArea::horizontal()
            .id_salt(salt_base.with("left"))
            .auto_shrink([false, true])
            .max_width(half_w)
            .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                render_column_content(ui, hunks, &all_split_rows, true, left_content_w, gutter_w);
            });

        // Center divider line
        let (div_rect, _) = ui.allocate_exact_size(vec2(divider_w, total_content_h), Sense::hover());
        ui.painter().rect_filled(div_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
        ui.painter().line_segment(
            [pos2(div_rect.center().x, div_rect.top()), pos2(div_rect.center().x, div_rect.bottom())],
            Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
        );

        // Right Pane (horizontal scroll only)
        egui::ScrollArea::horizontal()
            .id_salt(salt_base.with("right"))
            .auto_shrink([false, true])
            .max_width(half_w)
            .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                render_column_content(ui, hunks, &all_split_rows, false, right_content_w, gutter_w);
            });
    });
}

fn render_column_content(
    ui: &mut Ui,
    hunks: &[ParsedHunk],
    all_split_rows: &[Vec<SplitRow>],
    is_left: bool,
    content_w: f32,
    gutter_w: f32,
) {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let row_height = 22.0;

    for (hunk_idx, hunk) in hunks.iter().enumerate() {
        if hunk_idx > 0 {
            ui.add_space(10.0);
        } else {
            ui.add_space(4.0);
        }

        // Hunk Header Banner (allocated content_w, pinned across visible view)
        let (h_rect, _) = ui.allocate_exact_size(vec2(content_w, 24.0), Sense::hover());
        let view_left = ui.clip_rect().left();
        let view_right = ui.clip_rect().right();
        let h_draw_rect = Rect::from_min_max(pos2(view_left, h_rect.top()), pos2(view_right, h_rect.bottom()));
        ui.painter().rect_filled(h_draw_rect, CornerRadius::same(3), COLOR_HUNK_BG);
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

        let split_rows = &all_split_rows[hunk_idx];
        for row in split_rows {
            let side_opt = if is_left { &row.left } else { &row.right };
            let (row_rect, _) = ui.allocate_exact_size(vec2(content_w, row_height), Sense::hover());
            let draw_bottom = row_rect.bottom() + 0.5;

            let view_left = ui.clip_rect().left();
            let view_right = ui.clip_rect().right();

            if let Some(side) = side_opt {
                let (gutter_bg, code_bg, stripe_color, text_color, sign, sign_color) = if side.is_change {
                    if is_left {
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
                            COLOR_DIFF_ADD_GUTTER_BG,
                            COLOR_DIFF_ADD_CODE_BG,
                            Some(COLOR_DIFF_ADD_STRIPE),
                            COLOR_DIFF_ADD_TEXT,
                            "+",
                            COLOR_DIFF_ADD_SIGN,
                        )
                    }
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

                // 1. Paint row background across entire content width
                let full_row = Rect::from_min_max(row_rect.min, pos2(row_rect.right(), draw_bottom));
                ui.painter().rect_filled(full_row, CornerRadius::ZERO, code_bg);

                // 2. Draw code text starting after gutter in content coordinates
                let code_start_x = row_rect.left() + gutter_w + 14.0;
                let code_clip = Rect::from_min_max(pos2(view_left + gutter_w, row_rect.top()), pos2(view_right, draw_bottom));
                let text_painter = ui.painter().with_clip_rect(code_clip);
                let clean_text = side.text.replace('\t', "    ");
                text_painter.text(
                    pos2(code_start_x, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    clean_text,
                    font_code(),
                    text_color,
                );

                // 3. Draw sticky gutter background pinned at view_left
                let gutter_rect = Rect::from_min_max(pos2(view_left, row_rect.top()), pos2(view_left + gutter_w, draw_bottom));
                ui.painter().rect_filled(gutter_rect, CornerRadius::ZERO, gutter_bg);

                // 4. Accent stripe on left border of changed lines
                if let Some(stripe) = stripe_color {
                    let stripe_rect = Rect::from_min_max(pos2(view_left, row_rect.top()), pos2(view_left + 3.0, draw_bottom));
                    ui.painter().rect_filled(stripe_rect, CornerRadius::ZERO, stripe);
                }

                // 5. Line number
                ui.painter().text(
                    pos2(view_left + 38.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    side.num.to_string(),
                    font_code(),
                    COLOR_DIFF_LINENUM,
                );

                // 6. Sign marker (+ / -)
                if !sign.is_empty() {
                    ui.painter().text(
                        pos2(view_left + 48.0, row_rect.center().y),
                        Align2::CENTER_CENTER,
                        sign,
                        font_code(),
                        sign_color,
                    );
                }

                // 7. Gutter vertical divider line
                ui.painter().line_segment(
                    [pos2(view_left + gutter_w, row_rect.top()), pos2(view_left + gutter_w, draw_bottom)],
                    Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
                );
            } else {
                // Empty row on this side
                let full_row = Rect::from_min_max(row_rect.min, pos2(row_rect.right(), draw_bottom));
                ui.painter().rect_filled(full_row, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);

                let gutter_rect = Rect::from_min_max(pos2(view_left, row_rect.top()), pos2(view_left + gutter_w, draw_bottom));
                ui.painter().rect_filled(gutter_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
                ui.painter().line_segment(
                    [pos2(view_left + gutter_w, row_rect.top()), pos2(view_left + gutter_w, draw_bottom)],
                    Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
                );
            }
        }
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

        let split_rows = build_split_rows(&hunks[0].lines);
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
        assert_eq!(split_rows[1].left.as_ref().unwrap().text, "    let old_var = 42;");
        assert_eq!(split_rows[1].right.as_ref().unwrap().text, "    let new_var = 100;");

        // Row 2: Addition (extra_line on right, empty on left)
        assert!(split_rows[2].left.is_none());
        assert!(split_rows[2].right.is_some());
        assert_eq!(split_rows[2].right.as_ref().unwrap().is_change, true);
        assert!(split_rows[2].right.as_ref().unwrap().text.contains("horizontal scrolling"));

        // Row 3: Context `}`
        assert!(split_rows[3].left.is_some());
        assert!(split_rows[3].right.is_some());
        assert_eq!(split_rows[3].left.as_ref().unwrap().is_change, false);
    }
}

