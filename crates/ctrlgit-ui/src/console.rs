use crate::icons::{Codicon, paint_codicon};
use crate::theme::*;
use egui::{Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};
use ctrlgit_core::{GitCommandLogEntry, clear_git_command_log, get_git_command_log};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleTab {
    All,
    Errors,
}

#[derive(Debug, Clone)]
pub struct ConsoleDrawerState {
    pub is_open: bool,
    pub height: f32,
    pub active_tab: ConsoleTab,
    pub filter: String,
    pub selected_id: Option<u64>,
    pub auto_scroll: bool,
    pub list_ratio: f32,
}

impl Default for ConsoleDrawerState {
    fn default() -> Self {
        Self {
            is_open: false,
            height: 250.0,
            active_tab: ConsoleTab::All,
            filter: String::new(),
            selected_id: None,
            auto_scroll: true,
            list_ratio: 0.45,
        }
    }
}

pub fn render_console_drawer(ui: &mut Ui, state: &mut ConsoleDrawerState) {
    if !state.is_open {
        return;
    }

    let all_logs = get_git_command_log();
    let error_count = all_logs
        .iter()
        .filter(|e| !e.success || !e.stderr.trim().is_empty())
        .count();

    // Top Resize Drag Handle
    let handle_h = 6.0;
    let top_handle_rect =
        Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), handle_h));
    let handle_resp = ui.interact(
        top_handle_rect,
        ui.make_persistent_id("console_resize_handle"),
        Sense::click_and_drag(),
    );
    if handle_resp.hovered() || handle_resp.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        ui.painter().line_segment(
            [
                pos2(top_handle_rect.left(), top_handle_rect.center().y),
                pos2(top_handle_rect.right(), top_handle_rect.center().y),
            ],
            Stroke::new(2.5, COLOR_ACCENT),
        );
    } else {
        ui.painter().line_segment(
            [
                pos2(top_handle_rect.left(), top_handle_rect.center().y),
                pos2(top_handle_rect.right(), top_handle_rect.center().y),
            ],
            Stroke::new(1.0, COLOR_BORDER),
        );
    }
    if handle_resp.dragged() {
        let delta_y = handle_resp.drag_delta().y;
        state.height = (state.height - delta_y).clamp(140.0, 700.0);
    }
    if handle_resp.double_clicked() {
        state.height = 250.0;
    }

    ui.add_space(4.0);

    ui.vertical(|ui| {
        // Toolbar
        ui.horizontal(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            paint_codicon(ui.painter(), icon_rect, Codicon::Terminal, COLOR_ACCENT);

            ui.label(
                egui::RichText::new("Git Console & Diagnostics")
                    .font(font_body())
                    .strong()
                    .color(COLOR_TEXT_BRIGHT),
            );

            ui.add_space(10.0);

            // Tab 1: All
            let all_label = format!("All ({})", all_logs.len());
            let is_all = state.active_tab == ConsoleTab::All;
            let all_btn = ui.add(
                egui::Button::new(
                    egui::RichText::new(all_label)
                        .font(font_small())
                        .color(if is_all {
                            COLOR_TEXT_BRIGHT
                        } else {
                            COLOR_TEXT_MUTED
                        })
                        .strong(),
                )
                .fill(if is_all {
                    COLOR_BG_SELECTED
                } else {
                    COLOR_BG_TERTIARY
                })
                .corner_radius(CornerRadius::same(3)),
            );
            if all_btn.clicked() {
                state.active_tab = ConsoleTab::All;
            }

            // Tab 2: Errors
            let err_label = format!("Errors & Warnings ({})", error_count);
            let is_err = state.active_tab == ConsoleTab::Errors;
            let err_color = if error_count > 0 {
                COLOR_DANGER
            } else if is_err {
                COLOR_TEXT_BRIGHT
            } else {
                COLOR_TEXT_MUTED
            };
            let err_fill = if is_err {
                if error_count > 0 {
                    Color32::from_rgb(60, 20, 24)
                } else {
                    COLOR_BG_SELECTED
                }
            } else if error_count > 0 {
                Color32::from_rgb(45, 18, 22)
            } else {
                COLOR_BG_TERTIARY
            };
            let err_btn = ui.add(
                egui::Button::new(
                    egui::RichText::new(err_label)
                        .font(font_small())
                        .color(err_color)
                        .strong(),
                )
                .fill(err_fill)
                .corner_radius(CornerRadius::same(3)),
            );
            if err_btn.clicked() {
                state.active_tab = ConsoleTab::Errors;
            }

            ui.add_space(8.0);

            // Search filter with clear button
            let filter_resp = ui.add(
                egui::TextEdit::singleline(&mut state.filter)
                    .hint_text("Filter command or output...")
                    .desired_width(200.0),
            );
            if !state.filter.is_empty() {
                if ui.small_button("✕").on_hover_text("Clear filter").clicked() {
                    state.filter.clear();
                }
            }
            let _ = filter_resp;

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Close button
                let close_btn = ui.add(
                    egui::Button::new(
                        egui::RichText::new("✕")
                            .font(font_small())
                            .color(COLOR_TEXT_MUTED),
                    )
                    .fill(Color32::TRANSPARENT),
                );
                if close_btn
                    .on_hover_text("Close Console (Ctrl+` or Ctrl+J)")
                    .clicked()
                {
                    state.is_open = false;
                }

                // Clear button
                if ui
                    .button(egui::RichText::new("Clear Log").font(font_small()))
                    .clicked()
                {
                    clear_git_command_log();
                    state.selected_id = None;
                }

                // Copy all button
                if ui
                    .button(egui::RichText::new("Copy Log").font(font_small()))
                    .clicked()
                {
                    let mut full_text = String::new();
                    for entry in &all_logs {
                        full_text.push_str(&format!(
                            "[{}] {} ({}ms)\n",
                            entry.timestamp_str, entry.command, entry.duration_ms
                        ));
                        if !entry.stderr.is_empty() {
                            full_text.push_str(&format!("STDERR: {}\n", entry.stderr));
                        }
                        if !entry.stdout.is_empty() {
                            full_text.push_str(&format!("STDOUT: {}\n", entry.stdout));
                        }
                    }
                    ui.ctx().copy_text(full_text);
                }
            });
        });

        ui.separator();

        // Filter items
        let filter_lower = state.filter.trim().to_lowercase();
        let filtered_entries: Vec<GitCommandLogEntry> = all_logs
            .into_iter()
            .filter(|entry| match state.active_tab {
                ConsoleTab::All => true,
                ConsoleTab::Errors => !entry.success || !entry.stderr.trim().is_empty(),
            })
            .filter(|entry| {
                if filter_lower.is_empty() {
                    return true;
                }
                entry.command.to_lowercase().contains(&filter_lower)
                    || entry.stderr.to_lowercase().contains(&filter_lower)
                    || entry.stdout.to_lowercase().contains(&filter_lower)
                    || entry.timestamp_str.contains(&filter_lower)
            })
            .collect();

        if filtered_entries.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(if state.active_tab == ConsoleTab::Errors {
                        "No git errors recorded. Everything running smoothly!"
                    } else {
                        "No git commands executed yet or none match filter."
                    })
                    .font(font_body())
                    .color(COLOR_TEXT_MUTED),
                );
            });
            return;
        }

        // If no selection yet, select the last executed command
        if state.selected_id.is_none() {
            if let Some(last) = filtered_entries.last() {
                state.selected_id = Some(last.id);
            }
        }

        // Split view: Left = Master Command Table, Right = Output / Details Inspector
        let avail_w = ui.available_width();
        let avail_h = ui.available_height().max(60.0);
        let left_w = (avail_w * state.list_ratio).clamp(320.0, (avail_w - 300.0).max(320.0));
        let right_w = (avail_w - left_w - 6.0).max(200.0);

        ui.horizontal(|ui| {
            // Left Pane: Commands list table with headers
            ui.allocate_ui_with_layout(
                vec2(left_w, avail_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |left_ui| {
                    let header_h = 20.0;
                    let (h_rect, _) =
                        left_ui.allocate_exact_size(vec2(left_w, header_h), Sense::hover());
                    left_ui
                        .painter()
                        .rect_filled(h_rect, CornerRadius::same(2), COLOR_BG_TERTIARY);

                    // Column definitions
                    let col_status_w = 26.0;
                    let col_time_w = 76.0;
                    let col_dur_w = 54.0;
                    let col_cmd_x = h_rect.left() + col_status_w + col_time_w + col_dur_w + 6.0;

                    left_ui.painter().text(
                        pos2(h_rect.left() + 4.0, h_rect.center().y),
                        Align2::LEFT_CENTER,
                        "Stat",
                        font_small(),
                        COLOR_TEXT_MUTED,
                    );
                    left_ui.painter().text(
                        pos2(h_rect.left() + col_status_w + 4.0, h_rect.center().y),
                        Align2::LEFT_CENTER,
                        "Time",
                        font_small(),
                        COLOR_TEXT_MUTED,
                    );
                    left_ui.painter().text(
                        pos2(
                            h_rect.left() + col_status_w + col_time_w + 4.0,
                            h_rect.center().y,
                        ),
                        Align2::LEFT_CENTER,
                        "Duration",
                        font_small(),
                        COLOR_TEXT_MUTED,
                    );
                    left_ui.painter().text(
                        pos2(col_cmd_x, h_rect.center().y),
                        Align2::LEFT_CENTER,
                        "Command",
                        font_small(),
                        COLOR_TEXT_MUTED,
                    );
                    left_ui.painter().line_segment(
                        [
                            pos2(h_rect.left(), h_rect.bottom()),
                            pos2(h_rect.right(), h_rect.bottom()),
                        ],
                        Stroke::new(1.0, COLOR_BORDER),
                    );

                    let row_height = 22.0;
                    let num_rows = filtered_entries.len();

                    egui::ScrollArea::vertical()
                        .id_salt("console_commands_list")
                        .auto_shrink([false, false])
                        .show_rows(left_ui, row_height, num_rows, |ui, row_range| {
                            for idx in row_range {
                                let entry = &filtered_entries[idx];
                                let is_selected = state.selected_id == Some(entry.id);

                                let (row_rect, resp) = ui.allocate_exact_size(
                                    vec2(left_w - 4.0, row_height),
                                    Sense::click(),
                                );

                                let bg_color = if is_selected {
                                    COLOR_BG_SELECTED
                                } else if resp.hovered() {
                                    COLOR_BG_HOVER
                                } else if !entry.success {
                                    Color32::from_rgba_unmultiplied(248, 81, 73, 24)
                                } else {
                                    Color32::TRANSPARENT
                                };

                                if bg_color != Color32::TRANSPARENT {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(2),
                                        bg_color,
                                    );
                                }

                                // Column 1: Status Icon (Check / Error)
                                let icon_r = Rect::from_min_size(
                                    pos2(row_rect.left() + 4.0, row_rect.center().y - 6.0),
                                    vec2(12.0, 12.0),
                                );
                                if entry.success {
                                    paint_codicon(
                                        ui.painter(),
                                        icon_r,
                                        Codicon::Check,
                                        COLOR_SUCCESS,
                                    );
                                } else {
                                    paint_codicon(
                                        ui.painter(),
                                        icon_r,
                                        Codicon::Error,
                                        COLOR_DANGER,
                                    );
                                }

                                // Column 2: Timestamp
                                ui.painter().text(
                                    pos2(row_rect.left() + col_status_w + 4.0, row_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &entry.timestamp_str,
                                    font_small(),
                                    COLOR_TEXT_MUTED,
                                );

                                // Column 3: Duration badge
                                let dur_str = format!("{}ms", entry.duration_ms);
                                let dur_color = if entry.duration_ms > 1000 {
                                    COLOR_WARNING
                                } else {
                                    COLOR_TEXT_DIM
                                };
                                ui.painter().text(
                                    pos2(
                                        row_rect.left() + col_status_w + col_time_w + 4.0,
                                        row_rect.center().y,
                                    ),
                                    Align2::LEFT_CENTER,
                                    dur_str,
                                    font_small(),
                                    dur_color,
                                );

                                // Column 4: Command text (strictly clipped inside the left table pane!)
                                let cmd_clip_rect = Rect::from_min_max(
                                    pos2(col_cmd_x, row_rect.top()),
                                    pos2(row_rect.right() - 4.0, row_rect.bottom()),
                                );
                                let text_clip = ui.painter().with_clip_rect(cmd_clip_rect);
                                text_clip.text(
                                    pos2(col_cmd_x, row_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &entry.command,
                                    font_code(),
                                    if is_selected {
                                        COLOR_TEXT_BRIGHT
                                    } else if !entry.success {
                                        COLOR_DANGER
                                    } else {
                                        COLOR_TEXT_PRIMARY
                                    },
                                );

                                if resp.clicked() {
                                    state.selected_id = Some(entry.id);
                                }
                            }
                        });
                },
            );

            // Resizable Splitter
            let (sep_rect, sep_resp) =
                ui.allocate_exact_size(vec2(6.0, avail_h), Sense::click_and_drag());
            if sep_resp.hovered() || sep_resp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                ui.painter().line_segment(
                    [
                        pos2(sep_rect.center().x, sep_rect.top()),
                        pos2(sep_rect.center().x, sep_rect.bottom()),
                    ],
                    Stroke::new(2.5, COLOR_ACCENT),
                );
            } else {
                ui.painter().line_segment(
                    [
                        pos2(sep_rect.center().x, sep_rect.top()),
                        pos2(sep_rect.center().x, sep_rect.bottom()),
                    ],
                    Stroke::new(1.0, COLOR_BORDER),
                );
            }
            if sep_resp.dragged() {
                let delta = sep_resp.drag_delta().x;
                state.list_ratio = ((left_w + delta) / avail_w).clamp(0.25, 0.75);
            }

            // Right Pane: Selected Command Output & Diagnostics
            ui.allocate_ui_with_layout(
                vec2(right_w, avail_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |right_ui| {
                    let selected_entry = state
                        .selected_id
                        .and_then(|id| filtered_entries.iter().find(|e| e.id == id))
                        .or_else(|| filtered_entries.last());

                    if let Some(entry) = selected_entry {
                        right_ui.vertical(|ui| {
                            // Header bar with status badge, duration, copy
                            ui.horizontal(|ui| {
                                let (status_bg, status_fg, status_text) = if entry.success {
                                    (
                                        Color32::from_rgb(26, 46, 35),
                                        COLOR_SUCCESS,
                                        format!(
                                            "✔ Success (exit {})",
                                            entry.exit_code.unwrap_or(0)
                                        ),
                                    )
                                } else {
                                    (
                                        Color32::from_rgb(52, 28, 33),
                                        COLOR_DANGER,
                                        format!(
                                            "✘ Failed (exit {})",
                                            entry.exit_code.unwrap_or(-1)
                                        ),
                                    )
                                };

                                let (badge_rect, _) =
                                    ui.allocate_exact_size(vec2(130.0, 20.0), Sense::hover());
                                ui.painter().rect_filled(
                                    badge_rect,
                                    CornerRadius::same(3),
                                    status_bg,
                                );
                                ui.painter().rect_stroke(
                                    badge_rect,
                                    CornerRadius::same(3),
                                    Stroke::new(1.0, status_fg),
                                    egui::epaint::StrokeKind::Inside,
                                );
                                ui.painter().text(
                                    badge_rect.center(),
                                    Align2::CENTER_CENTER,
                                    status_text,
                                    font_small(),
                                    status_fg,
                                );

                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(format!("• {}ms", entry.duration_ms))
                                        .font(font_small())
                                        .color(COLOR_TEXT_MUTED),
                                );
                                ui.label(
                                    egui::RichText::new(format!("• {}", entry.timestamp_str))
                                        .font(font_small())
                                        .color(COLOR_TEXT_MUTED),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .button(
                                                egui::RichText::new("Copy Command")
                                                    .font(font_small()),
                                            )
                                            .clicked()
                                        {
                                            ui.ctx().copy_text(entry.command.clone());
                                        }
                                    },
                                );
                            });

                            ui.add_space(4.0);

                            // Working directory & Command card
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Cwd:")
                                            .font(font_small())
                                            .strong()
                                            .color(COLOR_TEXT_MUTED),
                                    );
                                    ui.label(
                                        egui::RichText::new(&entry.repo_path)
                                            .font(font_small())
                                            .color(COLOR_TEXT_PRIMARY),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Cmd:")
                                            .font(font_small())
                                            .strong()
                                            .color(COLOR_TEXT_MUTED),
                                    );
                                    ui.label(
                                        egui::RichText::new(&entry.command)
                                            .font(font_code())
                                            .strong()
                                            .color(COLOR_ACCENT_CYAN),
                                    );
                                });
                            });

                            ui.add_space(4.0);

                            // Stdout / Stderr scrollable viewport
                            egui::ScrollArea::both()
                                .id_salt("console_output_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if !entry.stderr.trim().is_empty() {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(
                                                    "STDERR (Errors & Diagnostics):",
                                                )
                                                .font(font_small())
                                                .color(COLOR_DANGER)
                                                .strong(),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .button(
                                                            egui::RichText::new("Copy STDERR")
                                                                .font(font_small()),
                                                        )
                                                        .clicked()
                                                    {
                                                        ui.ctx().copy_text(entry.stderr.clone());
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(2.0);
                                        egui::Frame::new()
                                            .fill(Color32::from_rgb(26, 18, 20))
                                            .stroke(Stroke::new(1.0, Color32::from_rgb(70, 30, 36)))
                                            .corner_radius(CornerRadius::same(3))
                                            .inner_margin(egui::Margin::same(6))
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::TextEdit::multiline(
                                                        &mut entry.stderr.as_str(),
                                                    )
                                                    .id_salt("console_stderr_text")
                                                    .font(font_code())
                                                    .text_color(COLOR_DANGER)
                                                    .desired_width(ui.available_width()),
                                                );
                                            });
                                        ui.add_space(8.0);
                                    }

                                    if !entry.stdout.trim().is_empty() {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new("STDOUT (Standard Output):")
                                                    .font(font_small())
                                                    .color(COLOR_TEXT_MUTED)
                                                    .strong(),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .button(
                                                            egui::RichText::new("Copy STDOUT")
                                                                .font(font_small()),
                                                        )
                                                        .clicked()
                                                    {
                                                        ui.ctx().copy_text(entry.stdout.clone());
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(2.0);
                                        egui::Frame::new()
                                            .fill(Color32::from_rgb(18, 20, 24))
                                            .stroke(Stroke::new(1.0, Color32::from_rgb(45, 50, 60)))
                                            .corner_radius(CornerRadius::same(3))
                                            .inner_margin(egui::Margin::same(6))
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::TextEdit::multiline(
                                                        &mut entry.stdout.as_str(),
                                                    )
                                                    .id_salt("console_stdout_text")
                                                    .font(font_code())
                                                    .text_color(COLOR_TEXT_PRIMARY)
                                                    .desired_width(ui.available_width()),
                                                );
                                            });
                                    } else if entry.stderr.trim().is_empty() {
                                        ui.centered_and_justified(|ui| {
                                            ui.add_space(20.0);
                                            ui.label(
                                                egui::RichText::new(
                                                    "(Command completed with no text output)",
                                                )
                                                .font(font_small())
                                                .color(COLOR_TEXT_DIM),
                                            );
                                        });
                                    }
                                });
                        });
                    }
                },
            );
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ctrlgit_core::log_git_command;
    use std::path::Path;

    #[test]
    fn test_render_console_drawer_no_clashes() {
        // Seed log entries: one with stderr, one with stdout, one with both
        log_git_command(
            Path::new("/home/test/repo"),
            &["checkout", "feature-branch"],
            35,
            true,
            Some(0),
            "Switched to branch 'feature-branch'\n",
            "Switched to branch 'feature-branch'\n",
        );

        let ctx = egui::Context::default();
        let mut state = ConsoleDrawerState {
            is_open: true,
            height: 300.0,
            active_tab: ConsoleTab::All,
            filter: String::new(),
            selected_id: None,
            auto_scroll: true,
            list_ratio: 0.45,
        };

        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_height(400.0);
            ui.set_width(800.0);
            render_console_drawer(ui, &mut state);
        });
        output.textures_delta.clear();
    }
}
