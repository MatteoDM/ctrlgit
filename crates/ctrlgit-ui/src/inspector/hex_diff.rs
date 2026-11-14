//! Hex Dump Diff Viewer for binary files in CtrlGit.
//! Renders side-by-side (split) and unified hex dump views with 16 columns of bytes,
//! hex offset addresses, and ASCII/printable columns with byte-level change highlighting.

use crate::inspector::code_view::char_width;
use crate::theme::{
    bg_secondary, border_subtle, danger, diff_add_code_bg, diff_add_text, diff_del_code_bg,
    diff_del_text, editor_row_height, font_code, font_small, success, text_dim, text_muted,
    text_primary, text_secondary, warning,
};
use ctrlgit_core::hex_diff::{
    ByteDiffKind, HexDiffResult, HexRow, UnifiedHexRow, compute_hex_diff, format_ascii_char,
    format_byte_hex, format_byte_size, format_hex_offset,
};
use egui::{
    Align2, Color32, CornerRadius, FontId, Rect, ScrollArea, Sense, Stroke, Ui, pos2, vec2,
};

/// UI State for the Hex Diff Viewer.
#[derive(Default)]
pub struct HexDiffUiState {
    pub current_key: Option<String>,
    pub diff_result: HexDiffResult,
    pub jump_offset_str: String,
    /// The diff being read and computed on a thread ([`Self::load`]), with its key.
    pending: Option<(String, crossbeam_channel::Receiver<HexDiffResult>)>,
}

impl HexDiffUiState {
    /// Resets cached diff results so the next frame recomputes.
    pub fn reset_cache(&mut self) {
        self.current_key = None;
        self.diff_result = HexDiffResult::default();
        self.pending = None;
    }

    /// Whether the diff shown, or being read, is that of `key`.
    pub fn is_for(&self, key: &str) -> bool {
        self.current_key.as_deref() == Some(key)
            || self.pending.as_ref().is_some_and(|(k, _)| k == key)
    }

    pub fn is_loading(&self) -> bool {
        self.pending.is_some()
    }

    /// Reads both versions (`read`: a `git show` each, or the disk) and compares them on a
    /// thread, never on the UI thread; [`Self::poll`] takes the answer, a newer key drops it.
    pub fn load<F>(&mut self, ctx: &egui::Context, key: String, read: F)
    where
        F: FnOnce() -> (Option<Vec<u8>>, Option<Vec<u8>>) + Send + 'static,
    {
        self.reset_cache();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-hex-diff".into())
            .spawn(move || {
                let (old, new) = read();
                let _ = tx.send(compute_hex_diff(old.as_deref(), new.as_deref()));
                ctx.request_repaint();
            });
        match spawned {
            Ok(_) => self.pending = Some((key, rx)),
            Err(_) => self.current_key = Some(key),
        }
    }

    /// Takes the diff [`Self::load`] computed, once it is ready.
    pub fn poll(&mut self) {
        let Some((_, rx)) = &self.pending else { return };
        let Ok(result) = rx.try_recv() else { return };
        let Some((key, _)) = self.pending.take() else {
            return;
        };
        self.diff_result = result;
        self.current_key = Some(key);
    }

    /// Updates the diff result if the key changed.
    pub fn update_diff(&mut self, key: String, old_bytes: Option<&[u8]>, new_bytes: Option<&[u8]>) {
        if self.current_key.as_deref() == Some(&key) {
            return;
        }
        self.pending = None;
        self.current_key = Some(key);
        self.diff_result = compute_hex_diff(old_bytes, new_bytes);
    }

    /// Renders the hex diff viewer.
    pub fn render(&mut self, ui: &mut Ui, file_path: &str, is_split: bool) {
        self.poll();
        if self.is_loading() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    egui::RichText::new("Reading both versions…")
                        .font(font_small())
                        .color(text_dim()),
                );
            });
            return;
        }
        ui.vertical(|ui| {
            // Stats summary header
            render_hex_stats_bar(ui, file_path, &self.diff_result);
            ui.add_space(4.0);

            let char_w = char_width(ui).max(7.0);
            let row_h = editor_row_height().max(20.0);
            let font = font_code();

            // Column titles header
            render_hex_column_headers(ui, char_w, is_split, &font);
            ui.separator();

            // Virtual scroll area for high performance
            if is_split {
                let total_rows = self.diff_result.split_rows.len();
                ScrollArea::vertical()
                    .id_salt(("hex_diff_split_scroll", file_path))
                    .auto_shrink([false, false])
                    .show_rows(ui, row_h, total_rows, |ui, row_range| {
                        let avail_w = ui.available_width();
                        let half_w = ((avail_w - 16.0) * 0.5).max(380.0);
                        let left_x = ui.cursor().min.x.max(8.0);
                        let mid_x = left_x + half_w;

                        for idx in row_range {
                            let pair = &self.diff_result.split_rows[idx];
                            let (row_rect, _) =
                                ui.allocate_exact_size(vec2(avail_w, row_h), Sense::hover());
                            let painter = ui.painter();

                            // Subtle zebra background for alternate rows
                            if idx % 2 == 1 {
                                painter.rect_filled(
                                    row_rect,
                                    CornerRadius::ZERO,
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 3),
                                );
                            }

                            // Left side (Old version)
                            let left_rect = Rect::from_min_size(
                                pos2(left_x, row_rect.top()),
                                vec2(half_w, row_h),
                            );
                            if let Some(old_row) = &pair.old {
                                paint_hex_row(painter, left_rect, old_row, char_w, &font, true);
                            } else {
                                paint_gap_row(painter, left_rect, &font);
                            }

                            // Center vertical divider
                            painter.line_segment(
                                [pos2(mid_x, row_rect.top()), pos2(mid_x, row_rect.bottom())],
                                Stroke::new(1.0, border_subtle()),
                            );

                            // Right side (New version)
                            let right_rect = Rect::from_min_size(
                                pos2(mid_x + 8.0, row_rect.top()),
                                vec2(half_w, row_h),
                            );
                            if let Some(new_row) = &pair.new {
                                paint_hex_row(painter, right_rect, new_row, char_w, &font, false);
                            } else {
                                paint_gap_row(painter, right_rect, &font);
                            }
                        }
                    });
            } else {
                let total_rows = self.diff_result.unified_rows.len();
                ScrollArea::vertical()
                    .id_salt(("hex_diff_unified_scroll", file_path))
                    .auto_shrink([false, false])
                    .show_rows(ui, row_h, total_rows, |ui, row_range| {
                        let avail_w = ui.available_width();
                        for idx in row_range {
                            let item = &self.diff_result.unified_rows[idx];
                            let (row_rect, _) =
                                ui.allocate_exact_size(vec2(avail_w, row_h), Sense::hover());
                            let painter = ui.painter();

                            match item {
                                UnifiedHexRow::Unchanged(row) => {
                                    if idx % 2 == 1 {
                                        painter.rect_filled(
                                            row_rect,
                                            CornerRadius::ZERO,
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 3),
                                        );
                                    }
                                    paint_unified_hex_row(
                                        painter, row_rect, row, " ", char_w, &font, None,
                                    );
                                }
                                UnifiedHexRow::Removed(row) => {
                                    painter.rect_filled(
                                        row_rect,
                                        CornerRadius::ZERO,
                                        diff_del_code_bg(),
                                    );
                                    paint_unified_hex_row(
                                        painter,
                                        row_rect,
                                        row,
                                        "-",
                                        char_w,
                                        &font,
                                        Some(danger()),
                                    );
                                }
                                UnifiedHexRow::Added(row) => {
                                    painter.rect_filled(
                                        row_rect,
                                        CornerRadius::ZERO,
                                        diff_add_code_bg(),
                                    );
                                    paint_unified_hex_row(
                                        painter,
                                        row_rect,
                                        row,
                                        "+",
                                        char_w,
                                        &font,
                                        Some(success()),
                                    );
                                }
                            }
                        }
                    });
            }
        });
    }
}

/// Renders the summary metadata bar above the hex dump.
fn render_hex_stats_bar(ui: &mut Ui, _file_path: &str, stats: &HexDiffResult) {
    ui.horizontal(|ui| {
        ui.add_space(4.0);

        // File size transition badge
        let old_str = format_byte_size(stats.old_len);
        let new_str = format_byte_size(stats.new_len);
        let size_label = if stats.old_len == stats.new_len {
            format!("Size: {new_str}")
        } else {
            let delta = stats.new_len as isize - stats.old_len as isize;
            let delta_sign = if delta >= 0 { "+" } else { "" };
            let delta_str = format_byte_size(delta.unsigned_abs());
            format!("{old_str} → {new_str} ({delta_sign}{delta_str})")
        };
        render_chip(ui, &size_label, bg_secondary(), text_secondary());
        if stats.truncated {
            render_chip(
                ui,
                &format!(
                    "Showing the first {}",
                    format_byte_size(ctrlgit_core::hex_diff::HEX_DIFF_MAX_BYTES)
                ),
                bg_secondary(),
                warning(),
            );
        }

        // Byte differences badges
        if stats.modified_bytes > 0 {
            let mod_label = format!("~{} Modified B", stats.modified_bytes);
            render_chip(
                ui,
                &mod_label,
                Color32::from_rgba_unmultiplied(220, 160, 60, 40),
                warning(),
            );
        }
        if stats.added_bytes > 0 {
            let add_label = format!("+{} Added B", stats.added_bytes);
            render_chip(
                ui,
                &add_label,
                Color32::from_rgba_unmultiplied(46, 160, 67, 40),
                success(),
            );
        }
        if stats.removed_bytes > 0 {
            let del_label = format!("-{} Removed B", stats.removed_bytes);
            render_chip(
                ui,
                &del_label,
                Color32::from_rgba_unmultiplied(248, 81, 73, 40),
                danger(),
            );
        }
        if stats.modified_bytes == 0 && stats.added_bytes == 0 && stats.removed_bytes == 0 {
            render_chip(
                ui,
                "Binary files identical (0 differences)",
                bg_secondary(),
                text_dim(),
            );
        }
    });
}

/// Renders a small metadata chip/badge.
fn render_chip(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    let padding = vec2(8.0, 3.0);
    let font = font_small();
    let text_size = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), fg)
        .size();
    let (rect, _) = ui.allocate_exact_size(text_size + padding * 2.0, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
}

/// Renders column header labels above hex columns.
fn render_hex_column_headers(ui: &mut Ui, char_w: f32, is_split: bool, font: &FontId) {
    let avail_w = ui.available_width();
    let h = 18.0;
    let (rect, _) = ui.allocate_exact_size(vec2(avail_w, h), Sense::hover());
    let painter = ui.painter();

    let half_w = ((avail_w - 16.0) * 0.5).max(380.0);
    let left_x = rect.left().max(8.0);
    let mid_x = left_x + half_w;

    let draw_header_side = |x: f32, label: &str| {
        let center_y = rect.center().y;
        // Offset
        painter.text(
            pos2(x + 4.0, center_y),
            Align2::LEFT_CENTER,
            "OFFSET",
            font.clone(),
            text_muted(),
        );
        // Header title
        painter.text(
            pos2(x + char_w * 10.0, center_y),
            Align2::LEFT_CENTER,
            label,
            font.clone(),
            text_dim(),
        );
        // Hex columns 00..0F
        let hex_start = x + char_w * 18.0;
        let mut hx = hex_start;
        for b in 0..16 {
            let label = format!("{:02X}", b);
            painter.text(
                pos2(hx, center_y),
                Align2::LEFT_CENTER,
                label,
                font.clone(),
                text_muted(),
            );
            hx += char_w * 3.0;
            if b == 7 {
                hx += char_w * 1.5;
            }
        }
        // ASCII header
        let ascii_start = hx + char_w * 1.5;
        painter.text(
            pos2(ascii_start, center_y),
            Align2::LEFT_CENTER,
            "ASCII / TEXT",
            font.clone(),
            text_muted(),
        );
    };

    if is_split {
        draw_header_side(left_x, "[BEFORE]");
        draw_header_side(mid_x + 8.0, "[AFTER]");
    } else {
        draw_header_side(left_x, "[DIFF]");
    }
}

/// Paints an individual 16-byte hex row (used in side-by-side mode).
fn paint_hex_row(
    painter: &egui::Painter,
    rect: Rect,
    row: &HexRow,
    char_w: f32,
    font: &FontId,
    is_old_side: bool,
) {
    let center_y = rect.center().y;
    let base_x = rect.left().max(8.0) + 4.0;

    // 1. Offset column (e.g. `00000010:`)
    let offset_str = format_hex_offset(row.offset);
    painter.text(
        pos2(base_x, center_y),
        Align2::LEFT_CENTER,
        offset_str,
        font.clone(),
        text_dim(),
    );

    // 2. Hex bytes columns (16 bytes, grouped into two blocks of 8)
    let hex_start_x = base_x + char_w * 11.0;
    let mut curr_x = hex_start_x;

    for (i, hex_byte) in row.bytes.iter().enumerate() {
        let (fg, bg) = match hex_byte.kind {
            ByteDiffKind::Unchanged => {
                let color = if hex_byte.byte == 0 {
                    text_dim()
                } else {
                    text_primary()
                };
                (color, None)
            }
            ByteDiffKind::Modified => {
                if is_old_side {
                    (
                        danger(),
                        Some(Color32::from_rgba_unmultiplied(248, 81, 73, 45)),
                    )
                } else {
                    (
                        success(),
                        Some(Color32::from_rgba_unmultiplied(46, 160, 67, 45)),
                    )
                }
            }
            ByteDiffKind::Added => (
                diff_add_text(),
                Some(Color32::from_rgba_unmultiplied(46, 160, 67, 50)),
            ),
            ByteDiffKind::Removed => (
                diff_del_text(),
                Some(Color32::from_rgba_unmultiplied(248, 81, 73, 50)),
            ),
        };

        let byte_str = format_byte_hex(hex_byte.byte);
        let byte_rect = Rect::from_min_size(
            pos2(curr_x - 1.0, rect.top() + 2.0),
            vec2(char_w * 2.2, rect.height() - 4.0),
        );

        if let Some(bg_color) = bg {
            painter.rect_filled(
                byte_rect,
                CornerRadius::same(crate::theme::RADIUS_SMALL),
                bg_color,
            );
        }

        painter.text(
            pos2(curr_x, center_y),
            Align2::LEFT_CENTER,
            byte_str,
            font.clone(),
            fg,
        );

        curr_x += char_w * 3.0;
        if i == 7 {
            curr_x += char_w * 1.5; // Extra gap between byte 7 and 8
        }
    }

    // 3. ASCII column
    let ascii_start_x = hex_start_x + char_w * 51.5;
    painter.text(
        pos2(ascii_start_x - char_w * 1.0, center_y),
        Align2::LEFT_CENTER,
        "|",
        font.clone(),
        border_subtle(),
    );

    let mut ascii_x = ascii_start_x;
    for hex_byte in &row.bytes {
        let (fg, bg) = match hex_byte.kind {
            ByteDiffKind::Unchanged => {
                let color = if hex_byte.byte == 0 {
                    text_dim()
                } else {
                    text_secondary()
                };
                (color, None)
            }
            ByteDiffKind::Modified => {
                if is_old_side {
                    (
                        danger(),
                        Some(Color32::from_rgba_unmultiplied(248, 81, 73, 40)),
                    )
                } else {
                    (
                        success(),
                        Some(Color32::from_rgba_unmultiplied(46, 160, 67, 40)),
                    )
                }
            }
            ByteDiffKind::Added => (
                diff_add_text(),
                Some(Color32::from_rgba_unmultiplied(46, 160, 67, 45)),
            ),
            ByteDiffKind::Removed => (
                diff_del_text(),
                Some(Color32::from_rgba_unmultiplied(248, 81, 73, 45)),
            ),
        };

        let ch = format_ascii_char(hex_byte.byte);
        let ch_rect = Rect::from_min_size(
            pos2(ascii_x - 0.5, rect.top() + 2.0),
            vec2(char_w + 1.0, rect.height() - 4.0),
        );

        if let Some(bg_color) = bg {
            painter.rect_filled(
                ch_rect,
                CornerRadius::same(crate::theme::RADIUS_SMALL),
                bg_color,
            );
        }

        painter.text(
            pos2(ascii_x, center_y),
            Align2::LEFT_CENTER,
            ch.to_string(),
            font.clone(),
            fg,
        );

        ascii_x += char_w;
    }

    painter.text(
        pos2(ascii_x + 1.0, center_y),
        Align2::LEFT_CENTER,
        "|",
        font.clone(),
        border_subtle(),
    );
}

/// Paints a blank/gap row placeholder when one side has an insertion/deletion.
fn paint_gap_row(painter: &egui::Painter, rect: Rect, font: &FontId) {
    painter.text(
        pos2(rect.left().max(8.0) + 4.0, rect.center().y),
        Align2::LEFT_CENTER,
        "--------:",
        font.clone(),
        text_dim(),
    );
    painter.text(
        pos2(rect.left().max(8.0) + 100.0, rect.center().y),
        Align2::LEFT_CENTER,
        "· · · · · · · ·   · · · · · · · ·",
        font.clone(),
        text_dim(),
    );
}

/// Paints a unified hex row with indicator `+`, `-`, or ` `.
fn paint_unified_hex_row(
    painter: &egui::Painter,
    rect: Rect,
    row: &HexRow,
    indicator: &str,
    char_w: f32,
    font: &FontId,
    override_color: Option<Color32>,
) {
    let center_y = rect.center().y;
    let base_x = rect.left().max(8.0) + 4.0;

    // Indicator
    let ind_color = override_color.unwrap_or_else(text_dim);
    painter.text(
        pos2(base_x, center_y),
        Align2::LEFT_CENTER,
        indicator,
        font.clone(),
        ind_color,
    );

    // Offset
    let offset_str = format_hex_offset(row.offset);
    painter.text(
        pos2(base_x + char_w * 2.0, center_y),
        Align2::LEFT_CENTER,
        offset_str,
        font.clone(),
        ind_color,
    );

    // Hex bytes
    let hex_start_x = base_x + char_w * 13.0;
    let mut curr_x = hex_start_x;

    for (i, hex_byte) in row.bytes.iter().enumerate() {
        let (fg, bg) = if let Some(c) = override_color {
            (c, None)
        } else {
            match hex_byte.kind {
                ByteDiffKind::Unchanged => {
                    let color = if hex_byte.byte == 0 {
                        text_dim()
                    } else {
                        text_primary()
                    };
                    (color, None)
                }
                ByteDiffKind::Modified => (
                    warning(),
                    Some(Color32::from_rgba_unmultiplied(220, 160, 60, 40)),
                ),
                ByteDiffKind::Added => (
                    diff_add_text(),
                    Some(Color32::from_rgba_unmultiplied(46, 160, 67, 50)),
                ),
                ByteDiffKind::Removed => (
                    diff_del_text(),
                    Some(Color32::from_rgba_unmultiplied(248, 81, 73, 50)),
                ),
            }
        };

        let byte_str = format_byte_hex(hex_byte.byte);
        let byte_rect = Rect::from_min_size(
            pos2(curr_x - 1.0, rect.top() + 2.0),
            vec2(char_w * 2.2, rect.height() - 4.0),
        );

        if let Some(bg_color) = bg {
            painter.rect_filled(
                byte_rect,
                CornerRadius::same(crate::theme::RADIUS_SMALL),
                bg_color,
            );
        }

        painter.text(
            pos2(curr_x, center_y),
            Align2::LEFT_CENTER,
            byte_str,
            font.clone(),
            fg,
        );

        curr_x += char_w * 3.0;
        if i == 7 {
            curr_x += char_w * 1.5;
        }
    }

    // ASCII
    let ascii_start_x = hex_start_x + char_w * 51.5;
    painter.text(
        pos2(ascii_start_x - char_w * 1.0, center_y),
        Align2::LEFT_CENTER,
        "|",
        font.clone(),
        border_subtle(),
    );

    let mut ascii_x = ascii_start_x;
    for hex_byte in &row.bytes {
        let fg = override_color.unwrap_or_else(|| {
            if hex_byte.kind == ByteDiffKind::Unchanged {
                if hex_byte.byte == 0 {
                    text_dim()
                } else {
                    text_secondary()
                }
            } else {
                match hex_byte.kind {
                    ByteDiffKind::Modified => warning(),
                    ByteDiffKind::Added => diff_add_text(),
                    ByteDiffKind::Removed => diff_del_text(),
                    _ => text_secondary(),
                }
            }
        });

        let ch = format_ascii_char(hex_byte.byte);
        painter.text(
            pos2(ascii_x, center_y),
            Align2::LEFT_CENTER,
            ch.to_string(),
            font.clone(),
            fg,
        );
        ascii_x += char_w;
    }

    painter.text(
        pos2(ascii_x + 1.0, center_y),
        Align2::LEFT_CENTER,
        "|",
        font.clone(),
        border_subtle(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hex_diff_ui_rendering() {
        let ctx = egui::Context::default();
        let mut state = HexDiffUiState::default();
        let old = b"Hello Binary World\x00\x01\x02\x03";
        let new = b"Hello Binary WORLD\x00\x09\x02\x03";
        state.update_diff("test_key".into(), Some(old), Some(new));

        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_height(600.0);
            ui.set_width(1000.0);
            state.render(ui, "data.bin", true);
            state.render(ui, "data.bin", false);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn both_versions_are_read_and_compared_on_a_thread() {
        let ctx = egui::Context::default();
        let mut state = HexDiffUiState::default();
        state.load(&ctx, "key".into(), || {
            (Some(b"abcd".to_vec()), Some(b"abXde".to_vec()))
        });
        assert!(state.is_for("key") && state.is_loading());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while state.is_loading() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
            state.poll();
        }
        assert_eq!(state.current_key.as_deref(), Some("key"));
        assert_eq!(
            (state.diff_result.old_len, state.diff_result.new_len),
            (4, 5)
        );
    }
}
