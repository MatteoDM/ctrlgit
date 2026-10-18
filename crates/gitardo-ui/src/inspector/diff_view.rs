use egui::{vec2, Color32, CornerRadius, Ui};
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
    // Toolbar header
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(file_path).font(font_body()).strong());
        
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.selectable_value(mode, DiffMode::SideBySide, "Side-by-Side");
            ui.selectable_value(mode, DiffMode::Unified, "Unified");
            ui.label(egui::RichText::new("Mode:").font(font_small()).color(COLOR_TEXT_DIM));
        });
    });

    ui.separator();

    if diff_text.trim().is_empty() {
        ui.label(egui::RichText::new("Binary file or no differences.").font(font_small()).color(COLOR_TEXT_DIM));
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
            ui.painter().rect_filled(
                ui.available_rect_before_wrap(),
                CornerRadius::ZERO,
                Color32::from_rgb(31, 35, 53),
            );
            ui.label(egui::RichText::new(line).font(font_code()).color(COLOR_ACCENT_CYAN));
            continue;
        }

        let is_add = line.starts_with('+');
        let is_del = line.starts_with('-');

        let (bg_color, text_color, l_old, l_new) = if is_add {
            new_line_num += 1;
            (
                Color32::from_rgb(28, 48, 36),
                COLOR_ACCENT_GREEN,
                String::new(),
                new_line_num.to_string(),
            )
        } else if is_del {
            old_line_num += 1;
            (
                Color32::from_rgb(52, 31, 40),
                COLOR_ACCENT_RED,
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

        ui.horizontal(|ui| {
            ui.style_mut().spacing.item_spacing = vec2(4.0, 0.0);

            // Old line number
            ui.allocate_ui(vec2(36.0, 18.0), |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(&l_old).font(font_code()).color(COLOR_TEXT_DIM));
                });
            });

            // New line number
            ui.allocate_ui(vec2(36.0, 18.0), |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(&l_new).font(font_code()).color(COLOR_TEXT_DIM));
                });
            });

            // Content
            let resp = ui.label(egui::RichText::new(line).font(font_code()).color(text_color));
            if bg_color != Color32::TRANSPARENT {
                ui.painter().rect_filled(resp.rect, CornerRadius::ZERO, bg_color);
            }
        });
    }
}

fn render_side_by_side(ui: &mut Ui, diff_text: &str) {
    let half_width = (ui.available_width() - 30.0) / 2.0;

    ui.horizontal(|ui| {
        // Left Column (Old)
        ui.allocate_ui(vec2(half_width, ui.available_height()), |ui| {
            ui.label(egui::RichText::new("Original").font(font_small()).strong().color(COLOR_TEXT_MUTED));
            ui.separator();
            for line in diff_text.lines() {
                if line.starts_with('+') && !line.starts_with("+++") {
                    // Added line not in original
                    ui.label(egui::RichText::new("~").font(font_code()).color(COLOR_TEXT_DIM));
                } else if line.starts_with('-') && !line.starts_with("---") {
                    ui.label(egui::RichText::new(line).font(font_code()).color(COLOR_ACCENT_RED));
                } else if !line.starts_with("diff") && !line.starts_with("index") && !line.starts_with("@@") {
                    ui.label(egui::RichText::new(line).font(font_code()).color(COLOR_TEXT_PRIMARY));
                }
            }
        });

        ui.separator();

        // Right Column (New)
        ui.allocate_ui(vec2(half_width, ui.available_height()), |ui| {
            ui.label(egui::RichText::new("Modified").font(font_small()).strong().color(COLOR_TEXT_MUTED));
            ui.separator();
            for line in diff_text.lines() {
                if line.starts_with('-') && !line.starts_with("---") {
                    // Removed line not in modified
                    ui.label(egui::RichText::new("~").font(font_code()).color(COLOR_TEXT_DIM));
                } else if line.starts_with('+') && !line.starts_with("+++") {
                    ui.label(egui::RichText::new(line).font(font_code()).color(COLOR_ACCENT_GREEN));
                } else if !line.starts_with("diff") && !line.starts_with("index") && !line.starts_with("@@") {
                    ui.label(egui::RichText::new(line).font(font_code()).color(COLOR_TEXT_PRIMARY));
                }
            }
        });
    });
}

fn parse_hunk_numbers(line: &str, old_num: &mut usize, new_num: &mut usize) {
    // Format: @@ -old_start,old_count +new_start,new_count @@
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
