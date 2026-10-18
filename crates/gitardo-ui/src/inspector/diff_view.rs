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
            match mode {
                DiffMode::Unified => render_unified(ui, diff_text),
                DiffMode::SideBySide => render_side_by_side(ui, diff_text),
            }
        });
}

fn render_unified(ui: &mut Ui, diff_text: &str) {
    let mut old_line_num = 0;
    let mut new_line_num = 0;

    for line in diff_text.lines() {
        if line.starts_with("diff --git") || line.starts_with("index ") || line.starts_with("--- ") || line.starts_with("+++ ") {
            continue;
        }

        if line.starts_with("@@") {
            // Parse hunk header @@ -a,b +c,d @@
            parse_hunk_numbers(line, &mut old_line_num, &mut new_line_num);
            let (h_rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(400.0), 22.0), Sense::hover());
            ui.painter().rect_filled(h_rect, CornerRadius::same(2), Color32::from_rgb(32, 42, 60));
            ui.painter().text(
                pos2(h_rect.left() + 10.0, h_rect.center().y),
                Align2::LEFT_CENTER,
                line,
                font_code(),
                COLOR_ACCENT_CYAN,
            );
            continue;
        }

        let is_add = line.starts_with('+');
        let is_del = line.starts_with('-');

        let (bg_color, text_color, l_old, l_new) = if is_add {
            new_line_num += 1;
            (
                Color32::from_rgb(24, 46, 32),
                COLOR_SUCCESS,
                String::new(),
                new_line_num.to_string(),
            )
        } else if is_del {
            old_line_num += 1;
            (
                Color32::from_rgb(52, 28, 36),
                COLOR_DANGER,
                old_line_num.to_string(),
                String::new(),
            )
        } else {
            old_line_num += 1;
            new_line_num += 1;
            (
                Color32::TRANSPARENT,
                COLOR_TEXT_PRIMARY,
                old_line_num.to_string(),
                new_line_num.to_string(),
            )
        };

        let row_height = 20.0;
        let row_width = ui.available_width().max(600.0);
        let (row_rect, _) = ui.allocate_exact_size(vec2(row_width, row_height), Sense::hover());

        // Full width background
        if bg_color != Color32::TRANSPARENT {
            ui.painter().rect_filled(row_rect, CornerRadius::ZERO, bg_color);
        }

        // Gutter line numbers
        if !l_old.is_empty() {
            ui.painter().text(
                pos2(row_rect.left() + 42.0, row_rect.center().y),
                Align2::RIGHT_CENTER,
                &l_old,
                font_code(),
                COLOR_TEXT_MUTED,
            );
        }
        if !l_new.is_empty() {
            ui.painter().text(
                pos2(row_rect.left() + 84.0, row_rect.center().y),
                Align2::RIGHT_CENTER,
                &l_new,
                font_code(),
                COLOR_TEXT_MUTED,
            );
        }

        // Vertical separator line between gutter and code
        ui.painter().line_segment(
            [pos2(row_rect.left() + 90.0, row_rect.top()), pos2(row_rect.left() + 90.0, row_rect.bottom())],
            Stroke::new(1.0, COLOR_BORDER_SUBTLE),
        );

        // Code content
        let text_x = row_rect.left() + 96.0;
        let text_painter = ui.painter().with_clip_rect(Rect::from_min_max(pos2(text_x, row_rect.top()), row_rect.max));
        text_painter.text(
            pos2(text_x, row_rect.center().y),
            Align2::LEFT_CENTER,
            line,
            font_code(),
            text_color,
        );
    }
}

fn render_side_by_side(ui: &mut Ui, diff_text: &str) {
    let half_width = (ui.available_width() - 20.0) / 2.0;

    ui.horizontal(|ui| {
        // Left Column (Original)
        ui.allocate_ui(vec2(half_width, ui.available_height()), |ui| {
            ui.label(egui::RichText::new("Original (Before)").font(font_small()).strong().color(COLOR_TEXT_MUTED));
            ui.separator();
            for line in diff_text.lines() {
                if line.starts_with('+') && !line.starts_with("+++") {
                    let (row_rect, _) = ui.allocate_exact_size(vec2(half_width, 19.0), Sense::hover());
                    ui.painter().rect_filled(row_rect, CornerRadius::ZERO, Color32::from_rgba_premultiplied(30, 30, 30, 100));
                    ui.painter().text(pos2(row_rect.left() + 8.0, row_rect.center().y), Align2::LEFT_CENTER, "~", font_code(), COLOR_TEXT_DIM);
                } else if line.starts_with('-') && !line.starts_with("---") {
                    let (row_rect, _) = ui.allocate_exact_size(vec2(half_width, 19.0), Sense::hover());
                    ui.painter().rect_filled(row_rect, CornerRadius::ZERO, Color32::from_rgb(52, 28, 36));
                    ui.painter().text(pos2(row_rect.left() + 8.0, row_rect.center().y), Align2::LEFT_CENTER, line, font_code(), COLOR_DANGER);
                } else if !line.starts_with("diff") && !line.starts_with("index") && !line.starts_with("@@") && !line.starts_with("---") && !line.starts_with("+++") {
                    let (row_rect, _) = ui.allocate_exact_size(vec2(half_width, 19.0), Sense::hover());
                    ui.painter().text(pos2(row_rect.left() + 8.0, row_rect.center().y), Align2::LEFT_CENTER, line, font_code(), COLOR_TEXT_PRIMARY);
                }
            }
        });

        ui.separator();

        // Right Column (Modified)
        ui.allocate_ui(vec2(half_width, ui.available_height()), |ui| {
            ui.label(egui::RichText::new("Modified (After)").font(font_small()).strong().color(COLOR_TEXT_MUTED));
            ui.separator();
            for line in diff_text.lines() {
                if line.starts_with('-') && !line.starts_with("---") {
                    let (row_rect, _) = ui.allocate_exact_size(vec2(half_width, 19.0), Sense::hover());
                    ui.painter().rect_filled(row_rect, CornerRadius::ZERO, Color32::from_rgba_premultiplied(30, 30, 30, 100));
                    ui.painter().text(pos2(row_rect.left() + 8.0, row_rect.center().y), Align2::LEFT_CENTER, "~", font_code(), COLOR_TEXT_DIM);
                } else if line.starts_with('+') && !line.starts_with("+++") {
                    let (row_rect, _) = ui.allocate_exact_size(vec2(half_width, 19.0), Sense::hover());
                    ui.painter().rect_filled(row_rect, CornerRadius::ZERO, Color32::from_rgb(24, 46, 32));
                    ui.painter().text(pos2(row_rect.left() + 8.0, row_rect.center().y), Align2::LEFT_CENTER, line, font_code(), COLOR_SUCCESS);
                } else if !line.starts_with("diff") && !line.starts_with("index") && !line.starts_with("@@") && !line.starts_with("---") && !line.starts_with("+++") {
                    let (row_rect, _) = ui.allocate_exact_size(vec2(half_width, 19.0), Sense::hover());
                    ui.painter().text(pos2(row_rect.left() + 8.0, row_rect.center().y), Align2::LEFT_CENTER, line, font_code(), COLOR_TEXT_PRIMARY);
                }
            }
        });
    });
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
