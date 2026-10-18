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
    _file_path: &str,
    mode: &mut DiffMode,
) {
    if diff_text.trim().is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.label(egui::RichText::new("Binary file or no differences.").font(font_heading()).color(COLOR_TEXT_DIM));
        });
        return;
    }

    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            render_diff_content(ui, diff_text, *mode);
        });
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
        DiffMode::SideBySide => render_side_by_side(ui, &hunks),
    }
}

struct ParsedHunk<'a> {
    header: &'a str,
    lines: Vec<DiffLine<'a>>,
}

enum DiffLine<'a> {
    Context { old_num: usize, new_num: usize, text: &'a str },
    Add { new_num: usize, text: &'a str },
    Del { old_num: usize, text: &'a str },
}

fn parse_diff(diff_text: &str) -> Vec<ParsedHunk<'_>> {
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

fn render_unified(ui: &mut Ui, hunks: &[ParsedHunk]) {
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
    let min_width = (max_line_len as f32 * 7.6 + 130.0).max(ui.available_width());

    for (hunk_idx, hunk) in hunks.iter().enumerate() {
        if hunk_idx > 0 {
            ui.add_space(10.0);
        } else {
            ui.add_space(4.0);
        }

        // Hunk Header Banner
        let (h_rect, _) = ui.allocate_exact_size(vec2(min_width, 24.0), Sense::hover());
        ui.painter().rect_filled(h_rect, CornerRadius::same(3), COLOR_HUNK_BG);
        ui.painter().rect_stroke(h_rect, CornerRadius::same(3), Stroke::new(1.0, COLOR_HUNK_BORDER), egui::epaint::StrokeKind::Inside);
        ui.painter().text(
            pos2(h_rect.left() + 10.0, h_rect.center().y),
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
            let gutter_w = 92.0;
            let draw_bottom = row_rect.bottom() + 0.5;
            let gutter_rect = Rect::from_min_max(row_rect.min, pos2(row_rect.left() + gutter_w, draw_bottom));
            let code_rect = Rect::from_min_max(pos2(row_rect.left() + gutter_w, row_rect.top()), pos2(row_rect.right(), draw_bottom));

            // Paint backgrounds
            ui.painter().rect_filled(gutter_rect, CornerRadius::ZERO, gutter_bg);
            ui.painter().rect_filled(code_rect, CornerRadius::ZERO, code_bg);

            // Left accent stripe on changed rows
            if let Some(stripe) = stripe_color {
                let stripe_rect = Rect::from_min_max(row_rect.min, pos2(row_rect.left() + 3.0, draw_bottom));
                ui.painter().rect_filled(stripe_rect, CornerRadius::ZERO, stripe);
            }

            // Gutter Line Numbers
            if !l_old.is_empty() {
                ui.painter().text(
                    pos2(row_rect.left() + 40.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    &l_old,
                    font_code(),
                    COLOR_DIFF_LINENUM,
                );
            }
            if !l_new.is_empty() {
                ui.painter().text(
                    pos2(row_rect.left() + 84.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    &l_new,
                    font_code(),
                    COLOR_DIFF_LINENUM,
                );
            }

            // Continuous vertical divider line between gutter and code
            ui.painter().line_segment(
                [pos2(row_rect.left() + gutter_w, row_rect.top()), pos2(row_rect.left() + gutter_w, draw_bottom)],
                Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
            );

            // Margin Marker (+ / -)
            let sign_color = if prefix == "+" {
                COLOR_DIFF_ADD_SIGN
            } else if prefix == "-" {
                COLOR_DIFF_DEL_SIGN
            } else {
                Color32::TRANSPARENT
            };
            if prefix != " " {
                ui.painter().text(
                    pos2(row_rect.left() + 102.0, row_rect.center().y),
                    Align2::CENTER_CENTER,
                    prefix,
                    font_code(),
                    sign_color,
                );
            }

            // Code text
            let text_x = row_rect.left() + 114.0;
            let text_painter = ui.painter().with_clip_rect(Rect::from_min_max(pos2(text_x, row_rect.top()), row_rect.max));
            let clean_text = text.replace('\t', "    ");
            text_painter.text(
                pos2(text_x, row_rect.center().y),
                Align2::LEFT_CENTER,
                clean_text,
                font_code(),
                text_color,
            );
        }
    }
}

struct SplitSide<'a> {
    num: usize,
    text: &'a str,
    is_change: bool,
}

struct SplitRow<'a> {
    left: Option<SplitSide<'a>>,
    right: Option<SplitSide<'a>>,
}

fn build_split_rows<'a>(lines: &[DiffLine<'a>]) -> Vec<SplitRow<'a>> {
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

fn render_side_by_side(ui: &mut Ui, hunks: &[ParsedHunk]) {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

    let row_height = 22.0;
    let avail_w = ui.available_width();
    let total_width = avail_w.max(680.0);
    let divider_w = 4.0;
    let half_width = (total_width - divider_w) * 0.5;
    let gutter_w = 46.0;

    for (hunk_idx, hunk) in hunks.iter().enumerate() {
        if hunk_idx > 0 {
            ui.add_space(10.0);
        } else {
            ui.add_space(4.0);
        }

        // Hunk Header
        let (h_rect, _) = ui.allocate_exact_size(vec2(total_width, 24.0), Sense::hover());
        ui.painter().rect_filled(h_rect, CornerRadius::same(3), COLOR_HUNK_BG);
        ui.painter().rect_stroke(h_rect, CornerRadius::same(3), Stroke::new(1.0, COLOR_HUNK_BORDER), egui::epaint::StrokeKind::Inside);
        ui.painter().text(
            pos2(h_rect.left() + 10.0, h_rect.center().y),
            Align2::LEFT_CENTER,
            hunk.header,
            font_code(),
            COLOR_HUNK_TEXT,
        );

        ui.add_space(2.0);

        let split_rows = build_split_rows(&hunk.lines);

        for row in split_rows {
            let (row_rect, _) = ui.allocate_exact_size(vec2(total_width, row_height), Sense::hover());
            let painter = ui.painter();
            let draw_bottom = row_rect.bottom() + 0.5;

            // Left Column (Before)
            let left_rect = Rect::from_min_max(row_rect.min, pos2(row_rect.left() + half_width, draw_bottom));
            let left_gutter_rect = Rect::from_min_max(left_rect.min, pos2(left_rect.left() + gutter_w, draw_bottom));
            let left_code_rect = Rect::from_min_max(pos2(left_rect.left() + gutter_w, left_rect.top()), pos2(left_rect.right(), draw_bottom));

            if let Some(left) = row.left {
                if left.is_change {
                    painter.rect_filled(left_gutter_rect, CornerRadius::ZERO, COLOR_DIFF_DEL_GUTTER_BG);
                    painter.rect_filled(left_code_rect, CornerRadius::ZERO, COLOR_DIFF_DEL_CODE_BG);
                    let stripe = Rect::from_min_max(left_rect.min, pos2(left_rect.left() + 3.0, draw_bottom));
                    painter.rect_filled(stripe, CornerRadius::ZERO, COLOR_DIFF_DEL_STRIPE);
                } else {
                    painter.rect_filled(left_gutter_rect, CornerRadius::ZERO, COLOR_DIFF_BG_GUTTER);
                    painter.rect_filled(left_code_rect, CornerRadius::ZERO, COLOR_DIFF_BG_CODE);
                }

                // Line Number
                painter.text(
                    pos2(left_rect.left() + 40.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    left.num.to_string(),
                    font_code(),
                    COLOR_DIFF_LINENUM,
                );

                // Gutter divider
                painter.line_segment(
                    [pos2(left_rect.left() + gutter_w, left_rect.top()), pos2(left_rect.left() + gutter_w, draw_bottom)],
                    Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
                );

                // Sign '-' on changed lines
                if left.is_change {
                    painter.text(
                        pos2(left_rect.left() + 54.0, row_rect.center().y),
                        Align2::CENTER_CENTER,
                        "-",
                        font_code(),
                        COLOR_DIFF_DEL_SIGN,
                    );
                }

                // Text
                let text_x = left_rect.left() + if left.is_change { 64.0 } else { 54.0 };
                let text_color = if left.is_change { COLOR_DIFF_DEL_TEXT } else { COLOR_DIFF_CTX_TEXT };
                let text_painter = painter.with_clip_rect(Rect::from_min_max(pos2(text_x, row_rect.top()), row_rect.max));
                let clean_text = left.text.replace('\t', "    ");
                text_painter.text(
                    pos2(text_x, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    clean_text,
                    font_code(),
                    text_color,
                );
            } else {
                // Empty left side (addition in right)
                painter.rect_filled(left_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
            }

            // Center Column Divider
            let divider_x = row_rect.left() + half_width;
            let divider_rect = Rect::from_min_max(pos2(divider_x, row_rect.top()), pos2(divider_x + divider_w, draw_bottom));
            painter.rect_filled(divider_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
            painter.line_segment(
                [pos2(divider_x + 2.0, row_rect.top()), pos2(divider_x + 2.0, draw_bottom)],
                Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
            );

            // Right Column (After)
            let right_rect = Rect::from_min_max(pos2(divider_x + divider_w, row_rect.top()), pos2(row_rect.right(), draw_bottom));
            let right_gutter_rect = Rect::from_min_max(right_rect.min, pos2(right_rect.left() + gutter_w, draw_bottom));
            let right_code_rect = Rect::from_min_max(pos2(right_rect.left() + gutter_w, right_rect.top()), pos2(right_rect.right(), draw_bottom));

            if let Some(right) = row.right {
                if right.is_change {
                    painter.rect_filled(right_gutter_rect, CornerRadius::ZERO, COLOR_DIFF_ADD_GUTTER_BG);
                    painter.rect_filled(right_code_rect, CornerRadius::ZERO, COLOR_DIFF_ADD_CODE_BG);
                    let stripe = Rect::from_min_max(right_rect.min, pos2(right_rect.left() + 3.0, draw_bottom));
                    painter.rect_filled(stripe, CornerRadius::ZERO, COLOR_DIFF_ADD_STRIPE);
                } else {
                    painter.rect_filled(right_gutter_rect, CornerRadius::ZERO, COLOR_DIFF_BG_GUTTER);
                    painter.rect_filled(right_code_rect, CornerRadius::ZERO, COLOR_DIFF_BG_CODE);
                }

                // Line Number
                painter.text(
                    pos2(right_rect.left() + 40.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    right.num.to_string(),
                    font_code(),
                    COLOR_DIFF_LINENUM,
                );

                // Gutter divider
                painter.line_segment(
                    [pos2(right_rect.left() + gutter_w, right_rect.top()), pos2(right_rect.left() + gutter_w, draw_bottom)],
                    Stroke::new(1.0, COLOR_DIFF_GUTTER_SEP),
                );

                // Sign '+' on changed lines
                if right.is_change {
                    painter.text(
                        pos2(right_rect.left() + 54.0, row_rect.center().y),
                        Align2::CENTER_CENTER,
                        "+",
                        font_code(),
                        COLOR_DIFF_ADD_SIGN,
                    );
                }

                // Text
                let text_x = right_rect.left() + if right.is_change { 64.0 } else { 54.0 };
                let text_color = if right.is_change { COLOR_DIFF_ADD_TEXT } else { COLOR_DIFF_CTX_TEXT };
                let text_painter = painter.with_clip_rect(Rect::from_min_max(pos2(text_x, row_rect.top()), row_rect.max));
                let clean_text = right.text.replace('\t', "    ");
                text_painter.text(
                    pos2(text_x, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    clean_text,
                    font_code(),
                    text_color,
                );
            } else {
                // Empty right side (deletion in left)
                painter.rect_filled(right_rect, CornerRadius::ZERO, COLOR_DIFF_EMPTY_BG);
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
