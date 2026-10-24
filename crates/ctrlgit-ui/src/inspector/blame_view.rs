use crate::app::render_tab_item;
use crate::icons::*;
use crate::theme::*;
use egui::{Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};
use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::types::{BlameLine, FileBlameResult};

const COLOR_BLAME_BG_GUTTER: Color32 = Color32::from_rgb(17, 19, 23);
const COLOR_BLAME_GUTTER_SEP: Color32 = Color32::from_rgb(44, 49, 58);
const COLOR_BLAME_CODE_BG: Color32 = Color32::from_rgb(22, 24, 29);
const COLOR_BLAME_TEXT: Color32 = Color32::from_rgb(205, 217, 229);
const COLOR_BLAME_LINENUM: Color32 = Color32::from_rgb(115, 125, 140);
const COLOR_BLAME_HASH: Color32 = Color32::from_rgb(88, 166, 255);
const COLOR_BLAME_HASH_HOVER: Color32 = Color32::from_rgb(120, 190, 255);
const COLOR_BLAME_AUTHOR: Color32 = Color32::from_rgb(160, 170, 185);
const COLOR_BLAME_DATE: Color32 = Color32::from_rgb(100, 110, 125);

/// Central File Editor / Viewer supporting full code inspection and interactive Git Blame toggle
pub fn render_file_editor_view(
    ui: &mut Ui,
    repo_root: &str,
    file_path: &str,
    content: &str,
    blame_result: Option<&FileBlameResult>,
    is_blame_active: bool,
    blame_allowed: bool,
    blame_heat: Option<BlameHeat>,
    on_toggle_blame: &mut bool,
    on_close: &mut bool,
    on_select_commit: &mut Option<String>,
) -> Option<String> {
    let full_path = std::path::Path::new(repo_root).join(file_path);
    let total_lines = content.lines().count();
    let mut external_open_error = None;

    ui.vertical(|ui| {
        // Top Toolbar
        let total_w = ui.available_width();
        let right_w = 260.0;
        let left_w = (total_w - right_w - 10.0).max(60.0);

        ui.horizontal(|ui| {
            // Left: Back button, File Icon & Path, Line Count
            ui.allocate_ui_with_layout(
                vec2(left_w, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    if render_tab_item(ui, false, Codicon::GitCommit, "Graph (Esc)", None) {
                        *on_close = true;
                    }

                    ui.add_space(6.0);
                    let (f_icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    let ext = file_path.rsplit('.').next().unwrap_or("");
                    let icon_color = match ext {
                        "rs" => Color32::from_rgb(222, 106, 54),
                        "toml" | "yaml" | "yml" | "json" => Color32::from_rgb(203, 166, 247),
                        "md" | "txt" => Color32::from_rgb(137, 180, 250),
                        "ts" | "tsx" | "js" | "jsx" => Color32::from_rgb(249, 226, 175),
                        _ => Color32::from_rgb(160, 165, 180),
                    };
                    paint_codicon(ui.painter(), f_icon_rect, Codicon::File, icon_color);

                    ui.label(
                        egui::RichText::new(file_path)
                            .font(font_heading())
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        egui::RichText::new(format!("({} lines)", total_lines))
                            .font(font_small())
                            .color(COLOR_TEXT_DIM),
                    );
                },
            );

            // Right: Blame Toggle, External Editor, Close Button
            ui.allocate_ui_with_layout(
                vec2(right_w, 28.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if codicon_icon_button(ui, Codicon::Close, 14.0, "Close Editor (Esc)").clicked()
                    {
                        *on_close = true;
                    }

                    ui.separator();

                    if codicon_icon_button(
                        ui,
                        Codicon::FolderOpen,
                        14.0,
                        "Open in External Editor / System Application",
                    )
                    .clicked()
                    {
                        if let Err(error) = open::that_detached(&full_path) {
                            external_open_error =
                                Some(format!("Could not open file externally: {}", error));
                        }
                    }

                    // Hidden when blame is turned off in Settings.
                    if blame_allowed {
                        ui.separator();

                        // Blame Toggle Button with active highlight
                        if codicon_icon_toggle_button(
                            ui,
                            Codicon::Search,
                            14.0,
                            is_blame_active,
                            "Toggle Git Blame",
                        )
                        .clicked()
                        {
                            *on_toggle_blame = true;
                        }
                        let blame_btn = ui.add(
                            egui::Button::new(
                                egui::RichText::new(if is_blame_active {
                                    "Hide Blame"
                                } else {
                                    "Show Blame"
                                })
                                .font(font_small())
                                .color(if is_blame_active {
                                    COLOR_ACCENT_CYAN
                                } else {
                                    COLOR_TEXT_MUTED
                                })
                                .strong(),
                            )
                            .fill(if is_blame_active {
                                COLOR_BG_SELECTED
                            } else {
                                Color32::TRANSPARENT
                            }),
                        );
                        if blame_btn.clicked() {
                            *on_toggle_blame = true;
                        }
                    }
                },
            );
        });

        ui.separator();

        // Editor Body
        if is_blame_active {
            if let Some(blame) = blame_result {
                render_interactive_blame(ui, file_path, blame, blame_heat, on_select_commit);
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        egui::RichText::new("Loading Git Blame annotations...")
                            .font(font_body())
                            .color(COLOR_TEXT_DIM),
                    );
                });
            }
        } else {
            render_clean_code(ui, file_path, content);
        }
    });

    external_open_error
}

/// Clean code viewer with sticky line numbers and horizontal scrolling
pub fn render_clean_code(ui: &mut Ui, file_path: &str, content: &str) {
    let lines: Vec<&str> = content.lines().collect();
    let max_len = lines.iter().map(|l| l.len()).max().unwrap_or(40);

    let row_height = editor_row_height();
    let gutter_w = 54.0;
    let content_w = (max_len as f32 * 8.0 + gutter_w + 60.0).max(ui.available_width());

    let salt = ui.scope_id().with("clean_code_scroll").with(file_path);
    egui::ScrollArea::both()
        .id_salt(salt)
        .auto_shrink([false, false])
        .scroll_bar_visibility(
            egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            for (idx, line) in lines.iter().enumerate() {
                let line_num = idx + 1;
                let (row_rect, _) =
                    ui.allocate_exact_size(vec2(content_w, row_height), Sense::hover());
                let draw_bottom = row_rect.bottom() + 0.5;

                let view_left = ui.clip_rect().left();
                let view_right = ui.clip_rect().right();

                // 1. Row background
                let full_row =
                    Rect::from_min_max(row_rect.min, pos2(row_rect.right(), draw_bottom));
                ui.painter()
                    .rect_filled(full_row, CornerRadius::ZERO, COLOR_BLAME_CODE_BG);

                // 2. Code text (scrolled)
                let code_start_x = row_rect.left() + gutter_w + 14.0;
                let code_clip = Rect::from_min_max(
                    pos2(view_left + gutter_w, row_rect.top()),
                    pos2(view_right, draw_bottom),
                );
                let text_painter = ui.painter().with_clip_rect(code_clip);
                let clean_text = expand_tabs(line);
                text_painter.text(
                    pos2(code_start_x, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    clean_text,
                    font_editor(),
                    COLOR_BLAME_TEXT,
                );

                // 3. Sticky line number gutter
                let gutter_rect = Rect::from_min_max(
                    pos2(view_left, row_rect.top()),
                    pos2(view_left + gutter_w, draw_bottom),
                );
                ui.painter()
                    .rect_filled(gutter_rect, CornerRadius::ZERO, COLOR_BLAME_BG_GUTTER);

                ui.painter().text(
                    pos2(view_left + 42.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    line_num.to_string(),
                    font_editor(),
                    COLOR_BLAME_LINENUM,
                );

                ui.painter().line_segment(
                    [
                        pos2(view_left + gutter_w, row_rect.top()),
                        pos2(view_left + gutter_w, draw_bottom),
                    ],
                    Stroke::new(1.0, COLOR_BLAME_GUTTER_SEP),
                );
            }
        });
}

/// The blame age heat-map (`ctrlgit.fileBlame.age.*`): a stripe at the left of each blamed line,
/// from the recent colour for today's lines to the old one for lines older than `old_after_days`.
#[derive(Debug, Clone, Copy)]
pub struct BlameHeat {
    pub recent: Color32,
    pub old: Color32,
    pub old_after_days: u32,
    /// Unix seconds the ages are measured from.
    pub now: i64,
}

impl BlameHeat {
    /// The heat-map the settings ask for, `None` when it is turned off.
    pub fn from_config(config: &CtrlGitConfig) -> Option<Self> {
        if !config.file_blame_age_enabled {
            return None;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |age| age.as_secs() as i64);
        Some(Self {
            recent: parse_hex_color(&config.file_blame_age_recent_color)
                .unwrap_or(Color32::from_rgb(0xe5, 0x53, 0x4b)),
            old: parse_hex_color(&config.file_blame_age_old_color)
                .unwrap_or(Color32::from_rgb(0x31, 0x6d, 0xca)),
            old_after_days: config.file_blame_age_old_after_days.max(1),
            now,
        })
    }

    /// The stripe colour of a blamed line; lines not committed yet count as new.
    pub fn color(&self, line: &BlameLine) -> Color32 {
        let age_days = if line.committed {
            (self.now - line.date).max(0) as f32 / 86_400.0
        } else {
            0.0
        };
        let t = (age_days / self.old_after_days as f32).clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Color32::from_rgb(
            mix(self.recent.r(), self.old.r()),
            mix(self.recent.g(), self.old.g()),
            mix(self.recent.b(), self.old.b()),
        )
    }
}

/// `#rrggbb` (the `#` optional) as a colour.
fn parse_hex_color(text: &str) -> Option<Color32> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    Some(Color32::from_rgb(channel(0)?, channel(2)?, channel(4)?))
}

/// Interactive Git Blame Viewer with sticky blame annotations, clickable commit hashes, and tooltips
pub fn render_interactive_blame(
    ui: &mut Ui,
    file_path: &str,
    blame: &FileBlameResult,
    heat: Option<BlameHeat>,
    on_select_commit: &mut Option<String>,
) {
    let lines_count = blame.lines.len().max(blame.content.len());
    let max_len = blame.content.iter().map(|l| l.len()).max().unwrap_or(40);

    let row_height = editor_row_height();
    let line_num_w = 42.0;
    let hash_w = 64.0;
    let date_w = 78.0;
    let author_w = 110.0;
    let blame_gutter_w = line_num_w + hash_w + date_w + author_w + 14.0;

    let content_w = (max_len as f32 * 8.0 + blame_gutter_w + 60.0).max(ui.available_width());

    let salt = ui
        .scope_id()
        .with("interactive_blame_scroll")
        .with(file_path);
    egui::ScrollArea::both()
        .id_salt(salt)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            let mut prev_hash = String::new();

            for idx in 0..lines_count {
                let line_num = idx + 1;
                let code_text = blame.content.get(idx).map(|s| s.as_str()).unwrap_or("");
                let blame_line = blame.lines.get(idx);

                let (row_rect, _) = ui.allocate_exact_size(vec2(content_w, row_height), Sense::hover());
                let draw_bottom = row_rect.bottom() + 0.5;

                let view_left = ui.clip_rect().left();
                let view_right = ui.clip_rect().right();

                // 1. Row background
                let full_row = Rect::from_min_max(row_rect.min, pos2(row_rect.right(), draw_bottom));
                ui.painter().rect_filled(full_row, CornerRadius::ZERO, COLOR_BLAME_CODE_BG);

                // 2. Code text (scrolled)
                let code_start_x = row_rect.left() + blame_gutter_w + 14.0;
                let code_clip = Rect::from_min_max(pos2(view_left + blame_gutter_w, row_rect.top()), pos2(view_right, draw_bottom));
                let text_painter = ui.painter().with_clip_rect(code_clip);
                let clean_text = expand_tabs(code_text);
                text_painter.text(
                    pos2(code_start_x, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    clean_text,
                    font_editor(),
                    COLOR_BLAME_TEXT,
                );

                // 3. Sticky Blame Gutter
                let gutter_rect = Rect::from_min_max(pos2(view_left, row_rect.top()), pos2(view_left + blame_gutter_w, draw_bottom));
                ui.painter().rect_filled(gutter_rect, CornerRadius::ZERO, COLOR_BLAME_BG_GUTTER);
                if let (Some(heat), Some(line)) = (heat, blame_line) {
                    let stripe = Rect::from_min_max(
                        pos2(view_left, row_rect.top()),
                        pos2(view_left + 3.0, draw_bottom),
                    );
                    ui.painter().rect_filled(stripe, CornerRadius::ZERO, heat.color(line));
                }

                // Line number
                ui.painter().text(
                    pos2(view_left + line_num_w - 6.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    line_num.to_string(),
                    font_editor(),
                    COLOR_BLAME_LINENUM,
                );

                // Subtle separator between line number and blame annotations
                ui.painter().line_segment(
                    [pos2(view_left + line_num_w, row_rect.top()), pos2(view_left + line_num_w, draw_bottom)],
                    Stroke::new(1.0, COLOR_BLAME_GUTTER_SEP.linear_multiply(0.6)),
                );

                // Blame Annotation Fields
                if let Some(b) = blame_line {
                    let is_same_commit = !prev_hash.is_empty() && prev_hash == b.hash;
                    let short_hash = if b.hash.len() >= 7 { &b.hash[..7] } else { &b.hash };

                    let hash_x = view_left + line_num_w + 6.0;
                    let hash_rect = Rect::from_min_size(pos2(hash_x, row_rect.top() + 2.0), vec2(hash_w - 4.0, row_height - 4.0));
                    let hash_resp = ui.interact(hash_rect, ui.scope_id().with(("blame_hash", idx)), Sense::click());

                    if hash_resp.hovered() {
                        ui.painter().rect_filled(hash_rect, CornerRadius::same(2), COLOR_BG_HOVER);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if hash_resp.clicked() {
                        *on_select_commit = Some(b.hash.clone());
                    }

                    let hash_color = if hash_resp.hovered() {
                        COLOR_BLAME_HASH_HOVER
                    } else if is_same_commit {
                        COLOR_BLAME_HASH.linear_multiply(0.35)
                    } else {
                        COLOR_BLAME_HASH
                    };

                    ui.painter().text(
                        pos2(hash_x, row_rect.center().y),
                        Align2::LEFT_CENTER,
                        short_hash,
                        font_editor(),
                        hash_color,
                    );

                    // Formatted relative or ISO date
                    let date_str = format_blame_date(b.date);
                    let date_x = view_left + line_num_w + hash_w + 6.0;
                    ui.painter().text(
                        pos2(date_x, row_rect.center().y),
                        Align2::LEFT_CENTER,
                        date_str,
                        font_small(),
                        if is_same_commit { COLOR_BLAME_DATE.linear_multiply(0.4) } else { COLOR_BLAME_DATE },
                    );

                    // Author name (clipped)
                    let author_x = date_x + date_w;
                    let author_clip = Rect::from_min_max(pos2(author_x, row_rect.top()), pos2(author_x + author_w, draw_bottom));
                    let a_painter = ui.painter().with_clip_rect(author_clip);
                    a_painter.text(
                        pos2(author_x, row_rect.center().y),
                        Align2::LEFT_CENTER,
                        &b.author,
                        font_small(),
                        if is_same_commit { COLOR_BLAME_AUTHOR.linear_multiply(0.4) } else { COLOR_BLAME_AUTHOR },
                    );

                    // Hover tooltip on the whole blame cell
                    let blame_cell_rect = Rect::from_min_max(pos2(view_left + line_num_w, row_rect.top()), pos2(view_left + blame_gutter_w, draw_bottom));
                    let cell_resp = ui.interact(blame_cell_rect, ui.scope_id().with(("blame_cell", idx)), Sense::hover());
                    let tooltip_text = format!(
                        "Commit: {}\nAuthor: {}\nDate: {}\nMessage: {}\n\n(Click commit to view in Graph)",
                        b.hash,
                        b.author,
                        format_full_date(b.date),
                        b.summary
                    );
                    cell_resp.on_hover_text(tooltip_text);

                    prev_hash = b.hash.clone();
                }

                // Gutter divider separating blame from code
                ui.painter().line_segment(
                    [pos2(view_left + blame_gutter_w, row_rect.top()), pos2(view_left + blame_gutter_w, draw_bottom)],
                    Stroke::new(1.0, COLOR_BLAME_GUTTER_SEP),
                );
            }
        });
}

fn format_blame_date(ts: i64) -> String {
    if ts == 0 {
        return "Not committed".to_string();
    }
    let now = chrono::Utc::now().timestamp();
    let diff = now.saturating_sub(ts);
    if diff < 60 {
        format!("{}s ago", diff)
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else if diff < 86400 * 30 {
        format!("{}d ago", diff / 86400)
    } else if diff < 86400 * 365 {
        format!("{}mo ago", diff / (86400 * 30))
    } else {
        format!("{}y ago", diff / (86400 * 365))
    }
}

fn format_full_date(ts: i64) -> String {
    if ts == 0 {
        return "Working tree".to_string();
    }
    if let Some(dt) = chrono::DateTime::from_timestamp(ts, 0) {
        dt.format("%Y-%m-%d %H:%M:%S UTC").to_string()
    } else {
        ts.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(date: i64, committed: bool) -> BlameLine {
        BlameLine {
            hash: "abc".into(),
            author: "A".into(),
            date,
            summary: String::new(),
            committed,
            previous: None,
        }
    }

    #[test]
    fn heat_map_follows_the_age_settings() {
        let mut config = CtrlGitConfig::default();
        config.file_blame_age_recent_color = "#ff0000".into();
        config.file_blame_age_old_color = "0000ff".into();
        config.file_blame_age_old_after_days = 10;
        let mut heat = BlameHeat::from_config(&config).expect("on by default");
        heat.now = 100 * 86_400;
        assert_eq!(heat.color(&line(heat.now, true)), Color32::from_rgb(255, 0, 0));
        assert_eq!(heat.color(&line(heat.now - 5 * 86_400, true)), Color32::from_rgb(128, 0, 128));
        assert_eq!(heat.color(&line(0, true)), Color32::from_rgb(0, 0, 255));
        assert_eq!(heat.color(&line(0, false)), Color32::from_rgb(255, 0, 0), "not committed yet");

        config.file_blame_age_recent_color = "not a colour".into();
        let fallback = BlameHeat::from_config(&config).expect("heat-map");
        assert_eq!(fallback.recent, Color32::from_rgb(0xe5, 0x53, 0x4b));

        config.file_blame_age_enabled = false;
        assert!(BlameHeat::from_config(&config).is_none());
    }
}
