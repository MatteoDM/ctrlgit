use std::collections::{HashMap, HashSet};
use egui::{pos2, vec2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui};
use gitardo_core::types::{Branch, NamedRef, RepoState};
use crate::graph::lanes::{compute_graph_lanes, RowLayout};
use crate::theme::*;

pub const ROW_HEIGHT: f32 = 28.0;
pub const LANE_WIDTH: f32 = 18.0;
pub const LANE_OFFSET_X: f32 = 16.0;
pub const DOT_RADIUS: f32 = 4.5;

pub enum GraphAction {
    SelectCommit(String),
    ToggleSelectCommit(String),
    Checkout(String),
    CreateBranch(String),
    CreateTag(String),
    CherryPick(Vec<String>),
    Revert(Vec<String>),
    CopySha(String),
    LoadMore,
}

pub struct GraphCanvasState {
    pub layouts: Vec<RowLayout>,
    pub last_repo_root: String,
    pub last_rows_len: usize,
}

impl Default for GraphCanvasState {
    fn default() -> Self {
        Self {
            layouts: Vec::new(),
            last_repo_root: String::new(),
            last_rows_len: 0,
        }
    }
}

pub fn render_graph_canvas(
    ui: &mut Ui,
    state: &mut GraphCanvasState,
    repo: &RepoState,
    selected_hashes: &HashSet<String>,
) -> Option<GraphAction> {
    let mut requested_action = None;

    // Recompute lanes if repo or commit count changed
    if state.last_repo_root != repo.root || state.last_rows_len != repo.rows.len() {
        state.layouts = compute_graph_lanes(&repo.rows);
        state.last_repo_root = repo.root.clone();
        state.last_rows_len = repo.rows.len();
    }

    // Index branches and tags by commit hash
    let mut branches_by_hash: HashMap<&str, Vec<&Branch>> = HashMap::new();
    for b in &repo.branches {
        branches_by_hash.entry(b.hash.as_str()).or_default().push(b);
    }

    let mut remote_branches_by_hash: HashMap<&str, Vec<&NamedRef>> = HashMap::new();
    for rb in &repo.remote_branches {
        remote_branches_by_hash.entry(rb.hash.as_str()).or_default().push(rb);
    }

    let mut tags_by_hash: HashMap<&str, Vec<&NamedRef>> = HashMap::new();
    for t in &repo.tags {
        tags_by_hash.entry(t.hash.as_str()).or_default().push(t);
    }

    let max_col = state.layouts.iter().map(|l| l.col).max().unwrap_or(0);
    let graph_col_width = ((max_col + 2) as f32 * LANE_WIDTH + LANE_OFFSET_X).max(60.0);

    // Toolbar Header
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        ui.label(egui::RichText::new("Commits").font(font_heading()).strong());

        if let Some(ref branch) = repo.branch {
            let badge_resp = ui.colored_label(
                COLOR_ACCENT_GREEN,
                format!("✓ {}", branch),
            );
            badge_resp.on_hover_text("Current active branch");
        }

        ui.label(
            egui::RichText::new(format!("({} commits)", repo.rows.len()))
                .color(COLOR_TEXT_DIM)
                .font(font_small()),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if repo.has_more {
                if ui.button("Load More").clicked() {
                    requested_action = Some(GraphAction::LoadMore);
                }
            }
        });
    });

    ui.add_space(6.0);
    ui.separator();

    // Table Header
    ui.horizontal(|ui| {
        ui.style_mut().spacing.item_spacing = vec2(8.0, 0.0);
        ui.allocate_ui(vec2(graph_col_width, 20.0), |ui| {
            ui.label(egui::RichText::new("Graph").color(COLOR_TEXT_DIM).font(font_small()));
        });
        ui.label(egui::RichText::new("Description").color(COLOR_TEXT_DIM).font(font_small()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.allocate_ui(vec2(70.0, 20.0), |ui| {
                ui.label(egui::RichText::new("Commit").color(COLOR_TEXT_DIM).font(font_small()));
            });
            ui.allocate_ui(vec2(90.0, 20.0), |ui| {
                ui.label(egui::RichText::new("Date").color(COLOR_TEXT_DIM).font(font_small()));
            });
            ui.allocate_ui(vec2(130.0, 20.0), |ui| {
                ui.label(egui::RichText::new("Author").color(COLOR_TEXT_DIM).font(font_small()));
            });
        });
    });

    ui.separator();

    // Scrollable Commit List
    let num_rows = repo.rows.len();

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, ROW_HEIGHT, num_rows, |ui, row_range| {
            for row_idx in row_range {
                if row_idx >= repo.rows.len() || row_idx >= state.layouts.len() {
                    continue;
                }

                let row = &repo.rows[row_idx];
                let layout = &state.layouts[row_idx];
                let is_selected = selected_hashes.contains(&row.hash);

                let (rect, resp) = ui.allocate_exact_size(
                    vec2(ui.available_width(), ROW_HEIGHT),
                    Sense::click(),
                );

                // Background highlight on hover / select
                let bg_color = if is_selected {
                    COLOR_BG_ACTIVE
                } else if resp.hovered() {
                    COLOR_BG_HOVER
                } else {
                    Color32::TRANSPARENT
                };

                if bg_color != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rect, CornerRadius::same(3), bg_color);
                }

                // Handle clicks and multi-selection
                if resp.clicked() {
                    if ui.input(|i| i.modifiers.command || i.modifiers.ctrl) {
                        requested_action = Some(GraphAction::ToggleSelectCommit(row.hash.clone()));
                    } else {
                        requested_action = Some(GraphAction::SelectCommit(row.hash.clone()));
                    }
                }

                // Context Menu
                resp.context_menu(|ui| {
                    ui.set_min_width(180.0);
                    if ui.button("Checkout Commit").clicked() {
                        requested_action = Some(GraphAction::Checkout(row.hash.clone()));
                        ui.close();
                    }
                    if ui.button("Create Branch Here...").clicked() {
                        requested_action = Some(GraphAction::CreateBranch(row.hash.clone()));
                        ui.close();
                    }
                    if ui.button("Create Tag Here...").clicked() {
                        requested_action = Some(GraphAction::CreateTag(row.hash.clone()));
                        ui.close();
                    }
                    ui.separator();
                    let selection: Vec<String> = if is_selected && selected_hashes.len() > 1 {
                        selected_hashes.iter().cloned().collect()
                    } else {
                        vec![row.hash.clone()]
                    };
                    if ui.button(format!("Cherry-Pick {} commit(s)...", selection.len())).clicked() {
                        requested_action = Some(GraphAction::CherryPick(selection.clone()));
                        ui.close();
                    }
                    if ui.button(format!("Revert {} commit(s)...", selection.len())).clicked() {
                        requested_action = Some(GraphAction::Revert(selection));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Copy Commit Hash (SHA)").clicked() {
                        requested_action = Some(GraphAction::CopySha(row.hash.clone()));
                        ui.close();
                    }
                });

                // Paint the graph lane segment
                let painter = ui.painter();
                let y_top = rect.top();
                let y_center = rect.center().y;
                let y_bottom = rect.bottom();

                // 1. Pass-through lines
                for &pt_col in &layout.passthrough_lanes {
                    let x = rect.left() + LANE_OFFSET_X + pt_col as f32 * LANE_WIDTH;
                    let col_color = lane_color(pt_col);
                    painter.line_segment(
                        [pos2(x, y_top), pos2(x, y_bottom)],
                        Stroke::new(2.0, col_color),
                    );
                }

                // 2. Top incoming lines to commit
                for line in &layout.top_lines {
                    let from_x = rect.left() + LANE_OFFSET_X + line.from_col as f32 * LANE_WIDTH;
                    let to_x = rect.left() + LANE_OFFSET_X + line.to_col as f32 * LANE_WIDTH;
                    let stroke_color = lane_color(line.color_idx);
                    if line.from_col == line.to_col {
                        painter.line_segment(
                            [pos2(from_x, y_top), pos2(to_x, y_center)],
                            Stroke::new(2.0, stroke_color),
                        );
                    } else {
                        // Smooth cubic curve
                        let p1 = pos2(from_x, y_top);
                        let p2 = pos2(from_x, y_top + 8.0);
                        let p3 = pos2(to_x, y_center - 8.0);
                        let p4 = pos2(to_x, y_center);
                        painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                            [p1, p2, p3, p4],
                            false,
                            Color32::TRANSPARENT,
                            Stroke::new(2.0, stroke_color),
                        ));
                    }
                }

                // 3. Bottom outgoing lines to parents
                for line in &layout.bottom_lines {
                    let from_x = rect.left() + LANE_OFFSET_X + line.from_col as f32 * LANE_WIDTH;
                    let to_x = rect.left() + LANE_OFFSET_X + line.to_col as f32 * LANE_WIDTH;
                    let stroke_color = lane_color(line.color_idx);
                    if line.from_col == line.to_col {
                        painter.line_segment(
                            [pos2(from_x, y_center), pos2(to_x, y_bottom)],
                            Stroke::new(2.0, stroke_color),
                        );
                    } else {
                        let p1 = pos2(from_x, y_center);
                        let p2 = pos2(from_x, y_center + 8.0);
                        let p3 = pos2(to_x, y_bottom - 8.0);
                        let p4 = pos2(to_x, y_bottom);
                        painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                            [p1, p2, p3, p4],
                            false,
                            Color32::TRANSPARENT,
                            Stroke::new(2.0, stroke_color),
                        ));
                    }
                }

                // 4. Commit Dot
                let dot_x = rect.left() + LANE_OFFSET_X + layout.col as f32 * LANE_WIDTH;
                let dot_center = pos2(dot_x, y_center);
                let dot_color = lane_color(layout.color_idx);

                if is_selected {
                    // Halo around selected dot
                    painter.circle_filled(dot_center, DOT_RADIUS + 3.0, COLOR_ACCENT_BLUE.linear_multiply(0.5));
                }

                if layout.is_merge {
                    // Hollow/ring circle for merge commit
                    painter.circle_filled(dot_center, DOT_RADIUS, COLOR_BG_PANEL);
                    painter.circle_stroke(dot_center, DOT_RADIUS, Stroke::new(2.5, dot_color));
                } else {
                    painter.circle_filled(dot_center, DOT_RADIUS, dot_color);
                }

                // Paint Text Columns: Description + Branch/Tag Chips, Author, Date, Hash
                let content_rect = Rect::from_min_max(
                    pos2(rect.left() + graph_col_width, rect.top()),
                    rect.max,
                );

                ui.scope_builder(egui::UiBuilder::new().max_rect(content_rect), |ui| {
                    ui.horizontal(|ui| {
                        ui.style_mut().spacing.item_spacing = vec2(6.0, 0.0);

                        // Branch chips
                        if let Some(branches) = branches_by_hash.get(row.hash.as_str()) {
                            for b in branches {
                                let chip_color = if b.current { COLOR_ACCENT_GREEN } else { COLOR_ACCENT_BLUE };
                                let (c_rect, _) = ui.allocate_exact_size(
                                    vec2(b.name.len() as f32 * 7.5 + 16.0, 18.0),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(c_rect, CornerRadius::same(3), chip_color.linear_multiply(0.25));
                                ui.painter().rect_stroke(c_rect, CornerRadius::same(3), Stroke::new(1.0, chip_color), egui::epaint::StrokeKind::Inside);
                                ui.painter().text(
                                    c_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    &b.name,
                                    font_small(),
                                    Color32::WHITE,
                                );
                            }
                        }

                        // Remote branch chips
                        if let Some(r_branches) = remote_branches_by_hash.get(row.hash.as_str()) {
                            for rb in r_branches {
                                let (c_rect, _) = ui.allocate_exact_size(
                                    vec2(rb.name.len() as f32 * 7.0 + 14.0, 18.0),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(c_rect, CornerRadius::same(3), COLOR_TEXT_MUTED.linear_multiply(0.2));
                                ui.painter().rect_stroke(c_rect, CornerRadius::same(3), Stroke::new(1.0, COLOR_TEXT_MUTED), egui::epaint::StrokeKind::Inside);
                                ui.painter().text(
                                    c_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    &rb.name,
                                    font_small(),
                                    COLOR_TEXT_PRIMARY,
                                );
                            }
                        }

                        // Tag chips
                        if let Some(tags) = tags_by_hash.get(row.hash.as_str()) {
                            for t in tags {
                                let (c_rect, _) = ui.allocate_exact_size(
                                    vec2(t.name.len() as f32 * 7.0 + 14.0, 18.0),
                                    Sense::hover(),
                                );
                                ui.painter().rect_filled(c_rect, CornerRadius::same(3), COLOR_ACCENT_YELLOW.linear_multiply(0.2));
                                ui.painter().rect_stroke(c_rect, CornerRadius::same(3), Stroke::new(1.0, COLOR_ACCENT_YELLOW), egui::epaint::StrokeKind::Inside);
                                ui.painter().text(
                                    c_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    &t.name,
                                    font_small(),
                                    COLOR_ACCENT_YELLOW,
                                );
                            }
                        }

                        // Subject
                        let subject_text = if is_selected {
                            egui::RichText::new(&row.subject).strong().color(Color32::WHITE)
                        } else {
                            egui::RichText::new(&row.subject).color(COLOR_TEXT_PRIMARY)
                        };
                        ui.label(subject_text);

                        // Right-aligned metadata
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            // SHA
                            let short_sha = &row.hash[..7.min(row.hash.len())];
                            let sha_label = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(short_sha).font(font_code()).color(COLOR_TEXT_DIM),
                                )
                                .sense(Sense::click()),
                            );
                            if sha_label.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if sha_label.clicked() {
                                requested_action = Some(GraphAction::CopySha(row.hash.clone()));
                            }

                            // Date
                            let date_str = chrono::DateTime::from_timestamp(row.date, 0)
                                .map(|dt| dt.format("%Y-%m-%d").to_string())
                                .unwrap_or_default();
                            ui.label(egui::RichText::new(date_str).font(font_small()).color(COLOR_TEXT_MUTED));

                            // Author
                            ui.label(
                                egui::RichText::new(&row.author)
                                    .font(font_small())
                                    .color(COLOR_TEXT_MUTED),
                            );
                        });
                    });
                });
            }
        });

    requested_action
}
