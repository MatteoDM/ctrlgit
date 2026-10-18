use std::collections::{HashMap, HashSet};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui};
use gitardo_core::types::{Branch, NamedRef, RepoState};
use crate::graph::lanes::{compute_graph_lanes, max_lane_count, GraphRowLayout};
use crate::theme::*;

pub const ROW_HEIGHT: f32 = 28.0;
pub const LANE_WIDTH: f32 = 16.0;
pub const LANE_OFFSET_X: f32 = 14.0;
pub const DOT_RADIUS: f32 = 4.5;

pub enum GraphAction {
    SelectCommit(String),
    ToggleSelectCommit(String),
    SelectRange(String),
    Checkout(String),
    CreateBranchPrompt(String),
    CreateTagPrompt(String),
    Merge(String),
    Rebase(String),
    Reset { hash: String, mode: String },
    BisectGood(String),
    BisectBad(String),
    CherryPick(Vec<String>),
    Revert(Vec<String>),
    CompareCommits { from: String, to: String },
    CopySha(String),
    CopySubject(String),
    OpenWorkingChanges,
    StashChanges,
    StashStaged,
    StageAll,
    UnstageAll,
    DiscardAll,
    LoadMore,
}

#[derive(Default)]
pub struct GraphCanvasState {
    pub layouts: Vec<GraphRowLayout>,
    pub last_repo_root: String,
    pub last_rows_len: usize,
    pub branches_by_hash: HashMap<String, Vec<Branch>>,
    pub remote_branches_by_hash: HashMap<String, Vec<NamedRef>>,
    pub tags_by_hash: HashMap<String, Vec<NamedRef>>,
    pub max_lanes: usize,
    pub last_clicked_index: Option<usize>,
}

impl GraphCanvasState {
    pub fn update_cache(&mut self, repo: &RepoState) {
        if self.last_repo_root != repo.root || self.last_rows_len != repo.rows.len() {
            self.layouts = compute_graph_lanes(&repo.rows);
            self.max_lanes = max_lane_count(&self.layouts);
            self.last_repo_root = repo.root.clone();
            self.last_rows_len = repo.rows.len();

            self.branches_by_hash.clear();
            for b in &repo.branches {
                self.branches_by_hash.entry(b.hash.clone()).or_default().push(b.clone());
            }

            self.remote_branches_by_hash.clear();
            for rb in &repo.remote_branches {
                self.remote_branches_by_hash.entry(rb.hash.clone()).or_default().push(rb.clone());
            }

            self.tags_by_hash.clear();
            for t in &repo.tags {
                self.tags_by_hash.entry(t.hash.clone()).or_default().push(t.clone());
            }
        }
    }
}

pub fn render_graph_canvas(
    ui: &mut Ui,
    state: &mut GraphCanvasState,
    repo: &RepoState,
    selected_hashes: &HashSet<String>,
    branch_label_colors: bool,
) -> Option<GraphAction> {
    let mut requested_action = None;

    // Cache layouts & hash lookups (zero per-frame allocations)
    state.update_cache(repo);

    let graph_col_width = ((state.max_lanes.max(1) + 1) as f32 * LANE_WIDTH + LANE_OFFSET_X).clamp(48.0, 320.0);

    // Table Header
    let avail_header_w = ui.available_width();
    ui.horizontal(|ui| {
        ui.style_mut().spacing.item_spacing = vec2(8.0, 0.0);
        ui.allocate_ui(vec2(graph_col_width, 22.0), |ui| {
            ui.label(egui::RichText::new("Graph").color(COLOR_TEXT_DIM).font(font_small()).strong());
        });
        ui.label(egui::RichText::new("Description").color(COLOR_TEXT_DIM).font(font_small()).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if avail_header_w >= 360.0 {
                ui.allocate_ui(vec2(68.0, 22.0), |ui| {
                    ui.label(egui::RichText::new("Commit").color(COLOR_TEXT_DIM).font(font_small()).strong());
                });
            }
            if avail_header_w >= 500.0 {
                ui.allocate_ui(vec2(85.0, 22.0), |ui| {
                    ui.label(egui::RichText::new("Date").color(COLOR_TEXT_DIM).font(font_small()).strong());
                });
            }
            if avail_header_w >= 660.0 {
                ui.allocate_ui(vec2(130.0, 22.0), |ui| {
                    ui.label(egui::RichText::new("Author").color(COLOR_TEXT_DIM).font(font_small()).strong());
                });
            }
        });
    });

    ui.separator();

    let has_wip = repo.changes > 0;
    let extra_wip_rows = if has_wip { 1 } else { 0 };
    let num_rows = repo.rows.len() + extra_wip_rows;

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, ROW_HEIGHT, num_rows, |ui, row_range| {
            // Infinite scroll: auto-load more commits when nearing the end
            if repo.has_more && num_rows > 15 && row_range.end >= num_rows - 15 {
                requested_action = Some(GraphAction::LoadMore);
            }

            for virtual_row_idx in row_range {
                // If has_wip and virtual_row_idx == 0 -> Render WIP Uncommitted Changes Row
                if has_wip && virtual_row_idx == 0 {
                    let is_wip_selected = selected_hashes.contains("WORKTREE");
                    let (rect, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), ROW_HEIGHT),
                        Sense::click(),
                    );

                    let bg_color = if is_wip_selected {
                        COLOR_BG_SELECTED
                    } else if resp.hovered() {
                        COLOR_BG_HOVER
                    } else {
                        Color32::TRANSPARENT
                    };

                    if bg_color != Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, CornerRadius::same(3), bg_color);
                    }

                    if resp.clicked() {
                        requested_action = Some(GraphAction::OpenWorkingChanges);
                    }

                    // WIP Row Context Menu
                    resp.context_menu(|ui| {
                        ui.set_min_width(210.0);
                        if ui.button("📦 Stash changes...").clicked() {
                            requested_action = Some(GraphAction::StashChanges);
                            ui.close();
                        }
                        if !repo.working.staged.is_empty() {
                            if ui.button("📦 Stash staged changes...").clicked() {
                                requested_action = Some(GraphAction::StashStaged);
                                ui.close();
                            }
                        }
                        ui.separator();
                        if !repo.working.unstaged.is_empty() {
                            if ui.button("➕ Stage all changes").clicked() {
                                requested_action = Some(GraphAction::StageAll);
                                ui.close();
                            }
                        }
                        if !repo.working.staged.is_empty() {
                            if ui.button("➖ Unstage all changes").clicked() {
                                requested_action = Some(GraphAction::UnstageAll);
                                ui.close();
                            }
                        }
                        ui.separator();
                        if repo.changes > 0 {
                            if ui.button("🗑 Discard all changes...").clicked() {
                                requested_action = Some(GraphAction::DiscardAll);
                                ui.close();
                            }
                        }
                    });

                    // Paint WIP Node on first lane
                    let painter = ui.painter();
                    let y_mid = rect.center().y;
                    let dot_x = rect.left() + LANE_OFFSET_X;
                    let dot_center = pos2(dot_x, y_mid);

                    // Outgoing dashed line to HEAD commit below
                    painter.line_segment(
                        [dot_center, pos2(dot_x, rect.bottom())],
                        Stroke::new(2.0, COLOR_SUCCESS),
                    );

                    // WIP hollow circle
                    painter.circle_filled(dot_center, DOT_RADIUS + 1.0, COLOR_BG_PRIMARY);
                    painter.circle_stroke(dot_center, DOT_RADIUS + 1.0, Stroke::new(2.0, COLOR_SUCCESS));

                    // WIP Badge
                    let badge_x = rect.left() + graph_col_width + 4.0;
                    let badge_rect = Rect::from_min_size(pos2(badge_x, y_mid - 9.0), vec2(42.0, 18.0));
                    let wip_painter = painter.with_clip_rect(rect);
                    wip_painter.rect_filled(badge_rect, CornerRadius::same(3), COLOR_SUCCESS.linear_multiply(0.2));
                    wip_painter.rect_stroke(badge_rect, CornerRadius::same(3), Stroke::new(1.0, COLOR_SUCCESS), egui::epaint::StrokeKind::Inside);
                    wip_painter.text(badge_rect.center(), Align2::CENTER_CENTER, "WIP", font_small(), COLOR_SUCCESS);

                    let max_wip_x = rect.right() - 10.0;
                    if badge_x + 50.0 < max_wip_x {
                        let label_text = format!("Uncommitted Changes ({} files modified)", repo.changes);
                        let text_painter = wip_painter.with_clip_rect(Rect::from_min_max(
                            pos2(badge_x + 50.0, rect.top()),
                            pos2(max_wip_x, rect.bottom()),
                        ));
                        text_painter.text(pos2(badge_x + 50.0, y_mid), Align2::LEFT_CENTER, &label_text, font_body(), COLOR_TEXT_BRIGHT);
                    }

                    continue;
                }

                let row_idx = virtual_row_idx - extra_wip_rows;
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

                // Row background highlight
                let bg_color = if is_selected {
                    COLOR_BG_SELECTED
                } else if resp.hovered() {
                    COLOR_BG_HOVER
                } else {
                    Color32::TRANSPARENT
                };

                if bg_color != Color32::TRANSPARENT {
                    ui.painter().rect_filled(rect, CornerRadius::same(3), bg_color);
                }

                // Click and Multi-Selection on ENTIRE row
                if resp.clicked() {
                    let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                    let is_shift = ui.input(|i| i.modifiers.shift);

                    if is_ctrl {
                        requested_action = Some(GraphAction::ToggleSelectCommit(row.hash.clone()));
                        state.last_clicked_index = Some(row_idx);
                    } else if is_shift && state.last_clicked_index.is_some() {
                        requested_action = Some(GraphAction::SelectRange(row.hash.clone()));
                    } else {
                        requested_action = Some(GraphAction::SelectCommit(row.hash.clone()));
                        state.last_clicked_index = Some(row_idx);
                    }
                }

                // Full Context Menu on ENTIRE row
                resp.context_menu(|ui| {
                    ui.set_min_width(220.0);
                    if ui.button("Checkout Commit").clicked() {
                        requested_action = Some(GraphAction::Checkout(row.hash.clone()));
                        ui.close();
                    }
                    if ui.button("+ Create Branch Here...").clicked() {
                        requested_action = Some(GraphAction::CreateBranchPrompt(row.hash.clone()));
                        ui.close();
                    }
                    if ui.button("🏷 Create Tag Here...").clicked() {
                        requested_action = Some(GraphAction::CreateTagPrompt(row.hash.clone()));
                        ui.close();
                    }
                    ui.separator();
                    if let Some(ref current) = repo.branch {
                        if ui.button(format!("Merge into '{}'", current)).clicked() {
                            requested_action = Some(GraphAction::Merge(row.hash.clone()));
                            ui.close();
                        }
                        if ui.button(format!("Rebase '{}' onto this", current)).clicked() {
                            requested_action = Some(GraphAction::Rebase(row.hash.clone()));
                            ui.close();
                        }
                    }
                    ui.menu_button("Reset current branch to this...", |ui| {
                        if ui.button("Soft (keep staged changes)").clicked() {
                            requested_action = Some(GraphAction::Reset { hash: row.hash.clone(), mode: "soft".into() });
                            ui.close();
                        }
                        if ui.button("Mixed (keep unstaged changes)").clicked() {
                            requested_action = Some(GraphAction::Reset { hash: row.hash.clone(), mode: "mixed".into() });
                            ui.close();
                        }
                        if ui.button("Hard (discard all changes)").clicked() {
                            requested_action = Some(GraphAction::Reset { hash: row.hash.clone(), mode: "hard".into() });
                            ui.close();
                        }
                    });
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
                        requested_action = Some(GraphAction::Revert(selection.clone()));
                        ui.close();
                    }
                    if selected_hashes.len() == 2 {
                        let list: Vec<String> = selected_hashes.iter().cloned().collect();
                        if ui.button("⇄ Compare these two commits").clicked() {
                            requested_action = Some(GraphAction::CompareCommits {
                                from: list[0].clone(),
                                to: list[1].clone(),
                            });
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.menu_button("Git Bisect", |ui| {
                        if ui.button("Mark as Good").clicked() {
                            requested_action = Some(GraphAction::BisectGood(row.hash.clone()));
                            ui.close();
                        }
                        if ui.button("Mark as Bad").clicked() {
                            requested_action = Some(GraphAction::BisectBad(row.hash.clone()));
                            ui.close();
                        }
                    });
                    ui.separator();
                    if ui.button("Copy Commit Hash (SHA)").clicked() {
                        requested_action = Some(GraphAction::CopySha(row.hash.clone()));
                        ui.close();
                    }
                    if ui.button("Copy Commit Message").clicked() {
                        requested_action = Some(GraphAction::CopySubject(row.subject.clone()));
                        ui.close();
                    }
                });

                // --- Direct Painting: 100% Native GPU Painter ---
                let painter = ui.painter();
                let y_top = rect.top();
                let y_mid = rect.center().y;
                let y_bottom = rect.bottom();

                let lane_x = |lane: usize| -> f32 {
                    rect.left() + LANE_OFFSET_X + lane as f32 * LANE_WIDTH
                };

                // 1. Top Lines (incoming curves & pass-throughs)
                for line in &layout.top {
                    let from_x = lane_x(line.from);
                    let to_x = lane_x(line.to);
                    let stroke = Stroke::new(2.0, lane_color(line.color));

                    if line.from == line.to {
                        painter.line_segment([pos2(from_x, y_top), pos2(to_x, y_mid)], stroke);
                    } else {
                        // Smooth S-Curve: M(from, 0) C(from, mid), (to, 0), (to, mid)
                        let p1 = pos2(from_x, y_top);
                        let p2 = pos2(from_x, y_mid);
                        let p3 = pos2(to_x, y_top);
                        let p4 = pos2(to_x, y_mid);
                        painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                            [p1, p2, p3, p4],
                            false,
                            Color32::TRANSPARENT,
                            stroke,
                        ));
                    }
                }

                // 2. Bottom Lines (outgoing curves to parents & pass-throughs)
                for line in &layout.bottom {
                    let from_x = lane_x(line.from);
                    let to_x = lane_x(line.to);
                    let stroke = Stroke::new(2.0, lane_color(line.color));

                    if line.from == line.to {
                        painter.line_segment([pos2(from_x, y_mid), pos2(to_x, y_bottom)], stroke);
                    } else {
                        // Smooth S-Curve: M(from, mid) C(from, height), (to, mid), (to, height)
                        let p1 = pos2(from_x, y_mid);
                        let p2 = pos2(from_x, y_bottom);
                        let p3 = pos2(to_x, y_mid);
                        let p4 = pos2(to_x, y_bottom);
                        painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                            [p1, p2, p3, p4],
                            false,
                            Color32::TRANSPARENT,
                            stroke,
                        ));
                    }
                }

                // 3. Commit Dot
                let dot_x = lane_x(layout.col);
                let dot_center = pos2(dot_x, y_mid);
                let dot_color = lane_color(layout.color);

                if is_selected {
                    // Halo on selected node
                    painter.circle_filled(dot_center, DOT_RADIUS + 3.5, COLOR_ACCENT.linear_multiply(0.45));
                }

                if layout.is_merge {
                    // Distinct hollow node for merge commits
                    painter.circle_filled(dot_center, DOT_RADIUS + 0.5, COLOR_BG_PRIMARY);
                    painter.circle_stroke(dot_center, DOT_RADIUS + 0.5, Stroke::new(2.5, dot_color));
                } else {
                    painter.circle_filled(dot_center, DOT_RADIUS, dot_color);
                }

                // --- 4. Right Metadata (Author, Date, SHA) ---
                let available_w = rect.width();
                let meta_right_x = rect.right() - 8.0;
                let mut right_cursor = meta_right_x;

                let row_painter = painter.with_clip_rect(rect);

                // Short SHA (visible if available width >= 360px)
                if available_w >= 360.0 {
                    let short_sha = &row.hash[..7.min(row.hash.len())];
                    row_painter.text(pos2(right_cursor, y_mid), Align2::RIGHT_CENTER, short_sha, font_code(), COLOR_TEXT_DIM);
                    right_cursor -= 68.0;
                }

                // Date (visible if available width >= 500px)
                if available_w >= 500.0 {
                    let date_str = chrono::DateTime::from_timestamp(row.date, 0)
                        .map(|dt| dt.format("%Y-%m-%d").to_string())
                        .unwrap_or_default();
                    row_painter.text(pos2(right_cursor, y_mid), Align2::RIGHT_CENTER, &date_str, font_small(), COLOR_TEXT_MUTED);
                    right_cursor -= 85.0;
                }

                // Author (visible if available width >= 660px)
                if available_w >= 660.0 {
                    let author_w = 120.0;
                    let author_clip_x = right_cursor;
                    let author_painter = row_painter.with_clip_rect(Rect::from_min_max(
                        pos2(author_clip_x - author_w, rect.top()),
                        pos2(author_clip_x + 5.0, rect.bottom()),
                    ));
                    author_painter.text(pos2(author_clip_x, y_mid), Align2::RIGHT_CENTER, &row.author, font_small(), COLOR_TEXT_MUTED);
                    right_cursor -= author_w + 10.0;
                }

                // --- 5. Middle Content: Branch Chips + Subject ---
                let mut content_x = rect.left() + graph_col_width + 4.0;
                let max_content_x = (right_cursor - 8.0).max(content_x);

                // Branch Chips
                if let Some(branches) = state.branches_by_hash.get(row.hash.as_str()) {
                    for b in branches {
                        let chip_color = if branch_label_colors {
                            dot_color
                        } else if b.current {
                            COLOR_SUCCESS
                        } else {
                            COLOR_ACCENT
                        };

                        let label_text = if b.current { format!("● {}", b.name) } else { b.name.clone() };
                        let chip_width = label_text.len() as f32 * 7.0 + 14.0;
                        if content_x + chip_width + 30.0 < max_content_x {
                            let c_rect = Rect::from_min_size(pos2(content_x, y_mid - 9.0), vec2(chip_width, 18.0));
                            row_painter.rect_filled(c_rect, CornerRadius::same(3), chip_color.linear_multiply(0.2));
                            row_painter.rect_stroke(c_rect, CornerRadius::same(3), Stroke::new(1.0, chip_color), egui::epaint::StrokeKind::Inside);
                            row_painter.text(c_rect.center(), Align2::CENTER_CENTER, &label_text, font_small(), Color32::WHITE);
                            content_x += chip_width + 5.0;
                        }
                    }
                }

                // Remote Branch Chips
                if let Some(r_branches) = state.remote_branches_by_hash.get(row.hash.as_str()) {
                    for rb in r_branches {
                        let chip_width = rb.name.len() as f32 * 6.5 + 12.0;
                        if content_x + chip_width + 30.0 < max_content_x {
                            let c_rect = Rect::from_min_size(pos2(content_x, y_mid - 9.0), vec2(chip_width, 18.0));
                            row_painter.rect_filled(c_rect, CornerRadius::same(3), COLOR_TEXT_MUTED.linear_multiply(0.18));
                            row_painter.rect_stroke(c_rect, CornerRadius::same(3), Stroke::new(1.0, COLOR_TEXT_MUTED), egui::epaint::StrokeKind::Inside);
                            row_painter.text(c_rect.center(), Align2::CENTER_CENTER, &rb.name, font_small(), COLOR_TEXT_PRIMARY);
                            content_x += chip_width + 5.0;
                        }
                    }
                }

                // Tag Chips
                if let Some(tags) = state.tags_by_hash.get(row.hash.as_str()) {
                    for t in tags {
                        let chip_width = t.name.len() as f32 * 6.5 + 12.0;
                        if content_x + chip_width + 30.0 < max_content_x {
                            let c_rect = Rect::from_min_size(pos2(content_x, y_mid - 9.0), vec2(chip_width, 18.0));
                            row_painter.rect_filled(c_rect, CornerRadius::same(3), COLOR_WARNING.linear_multiply(0.2));
                            row_painter.rect_stroke(c_rect, CornerRadius::same(3), Stroke::new(1.0, COLOR_WARNING), egui::epaint::StrokeKind::Inside);
                            row_painter.text(c_rect.center(), Align2::CENTER_CENTER, &t.name, font_small(), COLOR_WARNING);
                            content_x += chip_width + 5.0;
                        }
                    }
                }

                // Subject Text (strictly clipped to available width without overlapping metadata)
                if content_x < max_content_x {
                    let subject_color = if is_selected {
                        COLOR_TEXT_BRIGHT
                    } else {
                        COLOR_TEXT_PRIMARY
                    };
                    let subject_painter = row_painter.with_clip_rect(Rect::from_min_max(
                        pos2(content_x, rect.top()),
                        pos2(max_content_x, rect.bottom()),
                    ));
                    subject_painter.text(pos2(content_x, y_mid), Align2::LEFT_CENTER, &row.subject, font_body(), subject_color);
                }
            }
        });

    requested_action
}
