use crate::icons::{Codicon, paint_codicon};
use crate::theme::*;
use ctrlgit_core::{GitCommandLogEntry, clear_git_command_log, get_git_command_log};
use egui::{Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleTab {
    All,
    Errors,
    /// What the status bar said, kept: each message shows there for a few seconds only.
    Messages,
}

/// How a kept status message is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    Info,
    Success,
    /// Done, with something after it that did not work (a `post-checkout` hook that failed).
    Warning,
    Failure,
}

/// One message of the status bar, as it was said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusNote {
    /// The time of day it was said, `HH:MM:SS`.
    pub time: String,
    pub text: String,
    pub kind: NoteKind,
}

/// How many status messages are kept: the oldest go first.
pub const MESSAGES_KEPT: usize = 200;

#[derive(Debug, Clone)]
pub struct ConsoleDrawerState {
    pub is_open: bool,
    pub height: f32,
    pub active_tab: ConsoleTab,
    pub filter: String,
    pub selected_id: Option<u64>,
    pub auto_scroll: bool,
    pub list_ratio: f32,
    /// The status bar's last messages, oldest first, at most [`MESSAGES_KEPT`].
    pub messages: std::collections::VecDeque<StatusNote>,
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
            messages: std::collections::VecDeque::new(),
        }
    }
}

impl ConsoleDrawerState {
    /// Keeps a message of the status bar. One said again right away (a refresh's, a button
    /// clicked twice) is kept once, with the time it was last said.
    pub fn note(&mut self, time: String, text: &str, kind: NoteKind) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if let Some(last) = self.messages.back_mut()
            && last.text == text
        {
            last.time = time;
            return;
        }
        if self.messages.len() >= MESSAGES_KEPT {
            self.messages.pop_front();
        }
        self.messages.push_back(StatusNote {
            time,
            text: text.to_string(),
            kind,
        });
    }
}

pub fn render_console_drawer(ui: &mut Ui, state: &mut ConsoleDrawerState) {
    if !state.is_open {
        return;
    }

    // The drawer is an `exact_size` bottom panel: if its contents grew taller than
    // the panel, egui would trim the panel from the top, sliding the resize handle
    // under the central panel where it can no longer be grabbed. Lay the contents
    // out in a clipped child that is never reported back to the panel.
    let panel_rect = ui.max_rect();
    let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(panel_rect));
    content_ui.shrink_clip_rect(panel_rect);
    render_console_contents(&mut content_ui, state);
    ui.advance_cursor_after_rect(panel_rect);
}

/// A command that failed, painted red: not one that only stopped on conflicts, which the app
/// shows on its own and the console marks as a warning.
fn is_failure(entry: &GitCommandLogEntry) -> bool {
    !entry.success && !entry.stopped_on_conflicts()
}

#[cfg(test)]
mod note_tests {
    use super::*;

    #[test]
    fn messages_are_kept_once_when_repeated_and_the_oldest_go_first() {
        let mut state = ConsoleDrawerState::default();
        state.note("10:00:00".into(), "  ", NoteKind::Info);
        assert!(state.messages.is_empty(), "nothing said is not kept");

        state.note("10:00:01".into(), "Repository refreshed", NoteKind::Info);
        state.note("10:00:05".into(), "Repository refreshed", NoteKind::Info);
        assert_eq!(state.messages.len(), 1);
        assert_eq!(
            state.messages[0].time, "10:00:05",
            "with the time it was last said"
        );

        state.note(
            "10:00:06".into(),
            "Push failed: no route",
            NoteKind::Failure,
        );
        state.note("10:00:07".into(), "Repository refreshed", NoteKind::Info);
        assert_eq!(
            state.messages.len(),
            3,
            "said again later, it is kept again"
        );

        for i in 0..MESSAGES_KEPT + 10 {
            state.note("11:00:00".into(), &format!("message {i}"), NoteKind::Info);
        }
        assert_eq!(state.messages.len(), MESSAGES_KEPT);
        assert_eq!(
            state.messages.back().map(|note| note.text.as_str()),
            Some(format!("message {}", MESSAGES_KEPT + 9).as_str())
        );
        assert_eq!(
            state.messages.front().map(|note| note.text.as_str()),
            Some("message 10")
        );
    }
}

/// The Messages tab: the status bar's messages, oldest first and the newest in view, each
/// with its time and whole, however long (a failure's lines too).
fn render_messages(ui: &mut Ui, state: &ConsoleDrawerState) {
    let filter = state.filter.trim().to_lowercase();
    let shown: Vec<&StatusNote> = state
        .messages
        .iter()
        .filter(|note| filter.is_empty() || note.text.to_lowercase().contains(&filter))
        .collect();
    if shown.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(
                egui::RichText::new(if state.messages.is_empty() {
                    "Nothing said yet: what the status bar tells is kept here."
                } else {
                    "No message matches the filter."
                })
                .font(font_body())
                .color(text_muted()),
            );
        });
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("console_messages")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for note in shown {
                let (icon, color) = match note.kind {
                    NoteKind::Failure => (Codicon::Error, danger()),
                    NoteKind::Success => (Codicon::Check, success()),
                    NoteKind::Warning => (Codicon::Warning, warning()),
                    NoteKind::Info => (Codicon::Info, text_muted()),
                };
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&note.time)
                                .font(font_code())
                                .color(text_muted()),
                        )
                        .selectable(false),
                    );
                    let (icon_rect, _) =
                        ui.allocate_exact_size(vec2(ui_px(13.0), ui_px(16.0)), Sense::hover());
                    paint_codicon(
                        ui.painter(),
                        Rect::from_center_size(icon_rect.center(), vec2(ui_px(13.0), ui_px(13.0))),
                        icon,
                        color,
                    );
                    ui.add(
                        egui::Label::new(egui::RichText::new(&note.text).font(font_small()).color(
                            if note.kind == NoteKind::Failure {
                                danger()
                            } else {
                                text_primary()
                            },
                        ))
                        .wrap(),
                    );
                });
            }
        });
}

/// The console's height: never less than this, its resize handle and tabs in view.
pub const MIN_HEIGHT: f32 = 140.0;
/// Nor more than this, however tall the window.
const MAX_HEIGHT: f32 = 700.0;
/// What it leaves at least to the panels above it: the sidebar's header, buttons, filter and a
/// few rows, the graph's first rows.
const MIN_HEIGHT_ABOVE: f32 = 260.0;

/// The tallest the console may be where `available` is the height from the bars at the top of
/// the window to the status bar: a console made tall in a big window shrinks with the window
/// instead of covering what is above it.
pub fn max_height(available: f32) -> f32 {
    (available - MIN_HEIGHT_ABOVE).clamp(MIN_HEIGHT, MAX_HEIGHT)
}

fn render_console_contents(ui: &mut Ui, state: &mut ConsoleDrawerState) {
    let all_logs = get_git_command_log();
    let error_count = all_logs.iter().filter(|e| e.needs_attention()).count();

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
            Stroke::new(2.5, accent()),
        );
    } else {
        ui.painter().line_segment(
            [
                pos2(top_handle_rect.left(), top_handle_rect.center().y),
                pos2(top_handle_rect.right(), top_handle_rect.center().y),
            ],
            Stroke::new(1.0, border()),
        );
    }
    if handle_resp.dragged() {
        let delta_y = handle_resp.drag_delta().y;
        state.height = (state.height - delta_y).clamp(MIN_HEIGHT, MAX_HEIGHT);
    }
    if handle_resp.double_clicked() {
        state.height = 250.0;
    }

    ui.add_space(4.0);

    ui.vertical(|ui| {
        // The tab as the frame started: the buttons on the right act on what it shows.
        let on_messages = state.active_tab == ConsoleTab::Messages;
        let mut clear_messages = false;
        // Toolbar: the buttons on the right first, the title, tabs and filter in what is left.
        crate::fit::row_with_trailing(
            ui,
            "console_toolbar",
            ui_px(320.0),
            |ui| {
                // Close button
                let close_btn = ui.add(
                    egui::Button::new(
                        egui::RichText::new("\u{E4F6}")
                            .font(font_small())
                            .color(text_muted()),
                    )
                    .fill(Color32::TRANSPARENT),
                );
                if close_btn
                    .on_hover_text(crate::keys::Shortcut::ToggleConsole.hint("Close Console"))
                    .clicked()
                {
                    state.is_open = false;
                }

                // Clear button
                if ui
                    .button(egui::RichText::new("Clear Log").font(font_small()))
                    .clicked()
                {
                    if on_messages {
                        clear_messages = true;
                    } else {
                        clear_git_command_log();
                        state.selected_id = None;
                    }
                }

                // Copy all button
                if ui
                    .button(egui::RichText::new("Copy Log").font(font_small()))
                    .clicked()
                {
                    let mut full_text = String::new();
                    if on_messages {
                        for note in &state.messages {
                            full_text.push_str(&format!("[{}] {}\n", note.time, note.text));
                        }
                    }
                    let commands: &[GitCommandLogEntry] = if on_messages {
                        &[]
                    } else {
                        &all_logs
                    };
                    for entry in commands {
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
                    crate::buttons::copy_with_status(ui.ctx(), full_text, "Copied the log".to_string());
                }
            },
            |ui| {
                let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                paint_codicon(ui.painter(), icon_rect, Codicon::Terminal, accent());

                ui.add(
                    egui::Label::new(
                        egui::RichText::new("Git Console")
                            .font(font_body())
                            .strong()
                            .color(text_bright()),
                    )
                    .truncate(),
                );

                ui.add_space(10.0);

                // Tab 1: All
                let all_label = format!("All ({})", all_logs.len());
                let is_all = state.active_tab == ConsoleTab::All;
                let all_btn = ui.add(
                    egui::Button::new(
                        egui::RichText::new(all_label)
                            .font(font_small())
                            .color(if is_all { text_bright() } else { text_muted() })
                            .strong(),
                    )
                    .fill(if is_all { bg_selected() } else { bg_tertiary() })
                    .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW)),
                );
                if all_btn.clicked() {
                    state.active_tab = ConsoleTab::All;
                }

                // Tab 2: Errors
                let err_label = format!("Errors & Warnings ({})", error_count);
                let is_err = state.active_tab == ConsoleTab::Errors;
                let err_color = if error_count > 0 {
                    danger()
                } else if is_err {
                    text_bright()
                } else {
                    text_muted()
                };
                let err_fill = if is_err {
                    if error_count > 0 {
                        mix(bg_primary(), danger(), 0.2)
                    } else {
                        bg_selected()
                    }
                } else if error_count > 0 {
                    mix(bg_primary(), danger(), 0.12)
                } else {
                    bg_tertiary()
                };
                let err_btn = ui.add(
                    egui::Button::new(
                        egui::RichText::new(err_label)
                            .font(font_small())
                            .color(err_color)
                            .strong(),
                    )
                    .fill(err_fill)
                    .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW)),
                );
                if err_btn.clicked() {
                    state.active_tab = ConsoleTab::Errors;
                }

                // Tab 3: what the status bar said
                let is_messages = state.active_tab == ConsoleTab::Messages;
                let messages_btn = ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(format!("Messages ({})", state.messages.len()))
                                .font(font_small())
                                .color(if is_messages {
                                    text_bright()
                                } else {
                                    text_muted()
                                })
                                .strong(),
                        )
                        .fill(if is_messages {
                            bg_selected()
                        } else {
                            bg_tertiary()
                        })
                        .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW)),
                    )
                    .on_hover_text("What the status bar said, kept: each message shows there for a few seconds");
                if messages_btn.clicked() {
                    state.active_tab = ConsoleTab::Messages;
                }

                ui.add_space(8.0);

                // Search filter with clear button
                let width = ui_px(230.0).min(ui.available_width()).max(60.0);
                crate::toolbar::filter_field(
                    ui,
                    &mut state.filter,
                    "Filter command or output...",
                    width,
                );
            },
        );

        if clear_messages {
            state.messages.clear();
        }

        ui.separator();

        if state.active_tab == ConsoleTab::Messages {
            render_messages(ui, state);
            return;
        }

        // Filter items
        let filter_lower = state.filter.trim().to_lowercase();
        let filtered_entries: Vec<GitCommandLogEntry> = all_logs
            .into_iter()
            .filter(|entry| match state.active_tab {
                ConsoleTab::All | ConsoleTab::Messages => true,
                ConsoleTab::Errors => entry.needs_attention(),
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
                    .color(text_muted()),
                );
            });
            return;
        }

        // If no selection yet, select the last executed command
        if state.selected_id.is_none()
            && let Some(last) = filtered_entries.last()
        {
            state.selected_id = Some(last.id);
        }

        // Split view: Left = Master Command Table, Right = Output / Details Inspector
        let avail_w = ui.available_width();
        let avail_h = ui.available_height().max(60.0);
        let left_w = (avail_w * state.list_ratio).clamp(320.0, (avail_w - 300.0).max(320.0));
        // The splitter and the spacing on both sides of it come out of the right pane's width.
        let right_w = (avail_w - left_w - 6.0 - 2.0 * ui.spacing().item_spacing.x).max(200.0);

        ui.horizontal(|ui| {
            // Left Pane: Commands list table with headers
            ui.allocate_ui_with_layout(
                vec2(left_w, avail_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |left_ui| {
                    let header_h = ui_px(20.0);
                    let (h_rect, _) =
                        left_ui.allocate_exact_size(vec2(left_w, header_h), Sense::hover());
                    left_ui
                        .painter()
                        .rect_filled(h_rect, CornerRadius::same(crate::theme::RADIUS_SMALL), bg_tertiary());

                    // Columns as wide as the text they hold: `HH:MM:SS.mmm` and up to five-digit
                    // milliseconds at the interface's font size.
                    let col_status_w =
                        crate::fit::text_width(left_ui, "Stat", font_small()).max(16.0) + 8.0;
                    let col_time_w = crate::fit::text_width(left_ui, "00:00:00.000", font_small())
                        .max(crate::fit::text_width(left_ui, "Time", font_small()))
                        + 12.0;
                    let col_dur_w = crate::fit::text_width(left_ui, "Duration", font_small())
                        .max(crate::fit::text_width(left_ui, "00000ms", font_small()))
                        + 12.0;
                    let col_cmd_x = h_rect.left() + col_status_w + col_time_w + col_dur_w + 6.0;

                    left_ui.painter().text(
                        pos2(h_rect.left() + 4.0, h_rect.center().y),
                        Align2::LEFT_CENTER,
                        "Stat",
                        font_small(),
                        text_muted(),
                    );
                    left_ui.painter().text(
                        pos2(h_rect.left() + col_status_w + 4.0, h_rect.center().y),
                        Align2::LEFT_CENTER,
                        "Time",
                        font_small(),
                        text_muted(),
                    );
                    left_ui.painter().text(
                        pos2(
                            h_rect.left() + col_status_w + col_time_w + 4.0,
                            h_rect.center().y,
                        ),
                        Align2::LEFT_CENTER,
                        "Duration",
                        font_small(),
                        text_muted(),
                    );
                    left_ui.painter().text(
                        pos2(col_cmd_x, h_rect.center().y),
                        Align2::LEFT_CENTER,
                        "Command",
                        font_small(),
                        text_muted(),
                    );
                    left_ui.painter().line_segment(
                        [
                            pos2(h_rect.left(), h_rect.bottom()),
                            pos2(h_rect.right(), h_rect.bottom()),
                        ],
                        Stroke::new(1.0, border()),
                    );

                    let row_height = crate::theme::list_row_h();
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
                                    bg_selected()
                                } else if resp.hovered() {
                                    bg_hover()
                                } else if is_failure(entry) {
                                    danger().gamma_multiply(0.1)
                                } else {
                                    Color32::TRANSPARENT
                                };

                                if bg_color != Color32::TRANSPARENT {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        CornerRadius::same(crate::theme::RADIUS_SMALL),
                                        bg_color,
                                    );
                                }

                                // Column 1: Status Icon (Check / Error)
                                let icon_r = Rect::from_min_size(
                                    pos2(row_rect.left() + 4.0, row_rect.center().y - 6.0),
                                    vec2(12.0, 12.0),
                                );
                                if entry.has_warning() || entry.stopped_on_conflicts() {
                                    paint_codicon(
                                        ui.painter(),
                                        icon_r,
                                        Codicon::Warning,
                                        warning(),
                                    );
                                } else if entry.success {
                                    paint_codicon(ui.painter(), icon_r, Codicon::Check, success());
                                } else {
                                    paint_codicon(ui.painter(), icon_r, Codicon::Error, danger());
                                }

                                // Column 2: Timestamp
                                ui.painter().text(
                                    pos2(row_rect.left() + col_status_w + 4.0, row_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &entry.timestamp_str,
                                    font_small(),
                                    text_muted(),
                                );

                                // Column 3: Duration badge
                                let dur_str = format!("{}ms", entry.duration_ms);
                                let dur_color = if entry.duration_ms > 1000 {
                                    warning()
                                } else {
                                    text_dim()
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
                                        text_bright()
                                    } else if is_failure(entry) {
                                        danger()
                                    } else {
                                        text_primary()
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
                    Stroke::new(2.5, accent()),
                );
            } else {
                ui.painter().line_segment(
                    [
                        pos2(sep_rect.center().x, sep_rect.top()),
                        pos2(sep_rect.center().x, sep_rect.bottom()),
                    ],
                    Stroke::new(1.0, border()),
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
                            // Header bar with status badge, duration, copy: the button first,
                            // the badge and times in the width it leaves.
                            crate::fit::row_with_trailing(
                                ui,
                                "console_detail_header",
                                ui_px(160.0),
                                |ui| {
                                    if ui
                                        .button(
                                            egui::RichText::new("Copy Command").font(font_small()),
                                        )
                                        .clicked()
                                    {
                                        crate::buttons::copy_with_status(ui.ctx(), entry.command.clone(), "Copied the command".to_string());
                                    }
                                },
                                |ui| {
                                    let (status_bg, status_fg, status_text) =
                                        if entry.stopped_on_conflicts() {
                                            (
                                                mix(diff_code_bg(), warning(), 0.15),
                                                warning(),
                                                format!(
                                                    "\u{E4E0} Stopped on conflicts (exit {})",
                                                    entry.exit_code.unwrap_or(1)
                                                ),
                                            )
                                        } else if entry.success {
                                            (
                                                diff_add_code_bg(),
                                                success(),
                                                format!(
                                                    "\u{E182} Success (exit {})",
                                                    entry.exit_code.unwrap_or(0)
                                                ),
                                            )
                                        } else {
                                            (
                                                diff_del_code_bg(),
                                                danger(),
                                                format!(
                                                    "\u{E4F6} Failed (exit {})",
                                                    entry.exit_code.unwrap_or(-1)
                                                ),
                                            )
                                        };

                                    let badge_w =
                                        crate::fit::text_width(ui, &status_text, font_small())
                                            + 16.0;
                                    let (badge_rect, _) = ui.allocate_exact_size(
                                        vec2(badge_w, ui_px(20.0)),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        badge_rect,
                                        CornerRadius::same(crate::theme::RADIUS_ROW),
                                        status_bg,
                                    );
                                    ui.painter().rect_stroke(
                                        badge_rect,
                                        CornerRadius::same(crate::theme::RADIUS_ROW),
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
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(format!(
                                                "• {}ms",
                                                entry.duration_ms
                                            ))
                                            .font(font_small())
                                            .color(text_muted()),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(format!(
                                                "• {}",
                                                entry.timestamp_str
                                            ))
                                            .font(font_small())
                                            .color(text_muted()),
                                        )
                                        .truncate(),
                                    );
                                },
                            );

                            ui.add_space(4.0);

                            // Working directory & Command card
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Cwd:")
                                            .font(font_small())
                                            .strong()
                                            .color(text_muted()),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&entry.repo_path)
                                                .font(font_small())
                                                .color(text_primary()),
                                        )
                                        .truncate(),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Cmd:")
                                            .font(font_small())
                                            .strong()
                                            .color(text_muted()),
                                    );
                                    ui.label(
                                        egui::RichText::new(&entry.command)
                                            .font(font_code())
                                            .strong()
                                            .color(info()),
                                    );
                                });
                            });

                            ui.add_space(4.0);

                            // Stdout / Stderr scrollable viewport
                            egui::ScrollArea::both()
                                .id_salt("console_output_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    // The Copy buttons stay left of the scroll bar (review
                                    // 2026-12-01b, B13).
                                    crate::inspector::panel_kit::keep_clear_of_scroll_bar(ui);
                                    // A command that worked writes its news on stderr too: not in red.
                                    let (stderr_title, stderr_tone) = if entry.has_warning() {
                                        ("STDERR (Warnings):", warning())
                                    } else if entry.success || entry.stopped_on_conflicts() {
                                        ("STDERR (Messages):", text_muted())
                                    } else {
                                        ("STDERR (Errors & Diagnostics):", danger())
                                    };
                                    if !entry.stderr.trim().is_empty() {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(stderr_title)
                                                    .font(font_small())
                                                    .color(stderr_tone)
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
                                                        crate::buttons::copy_with_status(ui.ctx(), entry.stderr.clone(), "Copied the command's STDERR".to_string());
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(2.0);
                                        egui::Frame::new()
                                            .fill(mix(diff_code_bg(), stderr_tone, 0.05))
                                            .stroke(Stroke::new(
                                                1.0,
                                                mix(diff_code_bg(), stderr_tone, 0.3),
                                            ))
                                            .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW))
                                            .inner_margin(egui::Margin::same(6))
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::TextEdit::multiline(
                                                        &mut entry.stderr.as_str(),
                                                    )
                                                    .id_salt("console_stderr_text")
                                                    .font(font_code())
                                                    .text_color(if stderr_tone == text_muted() {
                                                        text_primary()
                                                    } else {
                                                        stderr_tone
                                                    })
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
                                                    .color(text_muted())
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
                                                        crate::buttons::copy_with_status(ui.ctx(), entry.stdout.clone(), "Copied the command's STDOUT".to_string());
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(2.0);
                                        egui::Frame::new()
                                            .fill(diff_code_bg())
                                            .stroke(Stroke::new(1.0, diff_gutter_sep()))
                                            .corner_radius(CornerRadius::same(crate::theme::RADIUS_ROW))
                                            .inner_margin(egui::Margin::same(6))
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::TextEdit::multiline(
                                                        &mut entry.stdout.as_str(),
                                                    )
                                                    .id_salt("console_stdout_text")
                                                    .font(font_code())
                                                    .text_color(text_primary())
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
                                                .color(text_dim()),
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
            messages: Default::default(),
        };

        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_height(400.0);
            ui.set_width(800.0);
            render_console_drawer(ui, &mut state);
        });
        output.textures_delta.clear();
    }
}
