pub mod diff_view;
pub mod file_tree;
pub mod blame_view;

use std::collections::HashSet;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui};
use gitardo_core::types::{CommitDetail, FileChange, RepoState};
use crate::icons::*;
use crate::inspector::diff_view::DiffMode;
use crate::inspector::file_tree::{render_tree_node, render_working_tree_node, TreeNode};
use crate::theme::*;

pub enum InspectorAction {
    SelectFile(FileChange),
    StageFiles(Vec<String>),
    UnstageFiles(Vec<String>),
    DiscardFiles(Vec<String>),
    DiscardAll,
    Commit { message: String, amend: bool },
    RewordCommitPrompt { hash: String, current_msg: String },
    CopyHash(String),
}

pub struct InspectorState {
    pub tree_mode: bool,
    pub diff_mode: DiffMode,
    pub selected_file: Option<FileChange>,
    pub selected_files: HashSet<String>,
    pub last_clicked_file: Option<String>,
    pub diff_content: Option<String>,
    pub commit_message: String,
    pub amend: bool,
}

impl Default for InspectorState {
    fn default() -> Self {
        Self {
            tree_mode: true,
            diff_mode: DiffMode::Unified,
            selected_file: None,
            selected_files: HashSet::new(),
            last_clicked_file: None,
            diff_content: None,
            commit_message: String::new(),
            amend: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MultiCommitDetail {
    pub count: usize,
    pub base: String,
    pub target: String,
    pub files: Vec<FileChange>,
}

pub fn render_inspector(
    ui: &mut Ui,
    state: &mut InspectorState,
    repo: &RepoState,
    detail: Option<&CommitDetail>,
    multi_detail: Option<&MultiCommitDetail>,
) -> Option<InspectorAction> {
    let mut requested_action = None;

    if let Some(md) = multi_detail {
        // Multi-Commit Selection Mode
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                let avail_w = ui.available_width();
                let right_w = 120.0;
                let left_w = (avail_w - right_w - 4.0).max(10.0);

                ui.allocate_ui_with_layout(vec2(left_w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_clip_rect(ui.max_rect());
                    let title = format!("{} Commits Selected", md.count);
                    ui.add(egui::Label::new(egui::RichText::new(title).font(font_heading()).strong()).truncate());
                });

                ui.allocate_ui_with_layout(vec2(right_w, 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let range_short = format!("{}..{}", &md.base[..6.min(md.base.len())], &md.target[..6.min(md.target.len())]);
                    let full_range = format!("{}..{}", md.base, md.target);
                    if codicon_button(ui, Codicon::GitCommit, &range_short).on_hover_text(format!("Copy commit range: {}", full_range)).clicked() {
                        requested_action = Some(InspectorAction::CopyHash(full_range));
                    }
                });
            });

            ui.add_space(4.0);
            ui.add(egui::Label::new(
                egui::RichText::new(format!(
                    "Comparing changes across {} commits ({}..{})",
                    md.count,
                    &md.base[..7.min(md.base.len())],
                    &md.target[..7.min(md.target.len())]
                ))
                .font(font_small())
                .color(COLOR_TEXT_MUTED)
            ).wrap());

            ui.add_space(8.0);
            ui.separator();

            // Changed Files Header with Layout Toggle (Flat List vs Tree View)
            ui.horizontal(|ui| {
                let avail_w = ui.available_width();
                let has_files = !md.files.is_empty();
                let show_compact_diff = avail_w < 260.0;
                let right_w = if has_files {
                    if show_compact_diff { 74.0 } else { 108.0 }
                } else {
                    48.0
                };
                let left_w = (avail_w - right_w - 4.0).max(10.0);

                ui.allocate_ui_with_layout(vec2(left_w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_clip_rect(ui.max_rect());
                    let label_text = if left_w < 100.0 {
                        format!("Files ({})", md.files.len())
                    } else {
                        format!("Changed Files ({})", md.files.len())
                    };
                    ui.add(egui::Label::new(egui::RichText::new(label_text).font(font_body()).strong()).truncate());
                });

                ui.allocate_ui_with_layout(vec2(right_w, 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_tree = state.tree_mode;
                    if codicon_icon_toggle_button(ui, Codicon::ListTree, 14.0, is_tree, "Tree View").clicked() {
                        state.tree_mode = true;
                    }
                    if codicon_icon_toggle_button(ui, Codicon::ListFlat, 14.0, !is_tree, "Flat View").clicked() {
                        state.tree_mode = false;
                    }
                    if has_files {
                        if show_compact_diff {
                            if codicon_icon_button(ui, Codicon::DiffUnified, 14.0, "View diff in center stage").clicked() {
                                if let Some(first) = md.files.first() {
                                    requested_action = Some(InspectorAction::SelectFile(first.clone()));
                                }
                            }
                        } else {
                            if codicon_button(ui, Codicon::DiffUnified, "Diff").on_hover_text("View diff in center stage").clicked() {
                                if let Some(first) = md.files.first() {
                                    requested_action = Some(InspectorAction::SelectFile(first.clone()));
                                }
                            }
                        }
                    }
                });
            });

            ui.add_space(4.0);

            let selected_path = state.selected_file.as_ref().map(|f| f.path.as_str());

            // Files display (takes full available vertical space in right inspector)
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if state.tree_mode {
                        let tree = TreeNode::build_tree(&md.files);
                        for node in tree.values() {
                            if let Some(file) = render_tree_node(ui, node, selected_path) {
                                requested_action = Some(InspectorAction::SelectFile(file));
                            }
                        }
                    } else {
                        for file in &md.files {
                            let is_selected = selected_path == Some(&file.path);
                            let status_color = match file.status.as_str() {
                                "A" => COLOR_SUCCESS,
                                "D" => COLOR_DANGER,
                                "M" => COLOR_WARNING,
                                "R" => COLOR_ACCENT_PURPLE,
                                _ => COLOR_TEXT_MUTED,
                            };

                            let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
                            if is_selected {
                                paint_azzurrino_selection(ui.painter(), row_rect);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(row_rect, CornerRadius::same(2), COLOR_BG_HOVER);
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }

                            if resp.clicked() {
                                requested_action = Some(InspectorAction::SelectFile(file.clone()));
                            }

                            let s_rect = egui::Rect::from_min_size(
                                egui::pos2(row_rect.left() + 2.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            ui.painter().rect_filled(s_rect, CornerRadius::same(2), status_color.linear_multiply(0.2));
                            ui.painter().rect_stroke(s_rect, CornerRadius::same(2), Stroke::new(1.0, status_color), egui::epaint::StrokeKind::Inside);
                            ui.painter().text(s_rect.center(), egui::Align2::CENTER_CENTER, &file.status, font_small(), status_color);

                            let text_clip = ui.painter().with_clip_rect(egui::Rect::from_min_max(
                                egui::pos2(row_rect.left() + 24.0, row_rect.top()),
                                row_rect.max,
                            ));
                            let text_color = if is_selected { Color32::WHITE } else { COLOR_TEXT_PRIMARY };
                            text_clip.text(
                                egui::pos2(row_rect.left() + 24.0, row_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                &file.path,
                                font_small(),
                                text_color,
                            );

                            let f_path = file.path.clone();
                            resp.context_menu(|ui| {
                                if ui.button("Open in Gitardo").clicked() {
                                    requested_action = Some(InspectorAction::SelectFile(file.clone()));
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button("Copy File Path").clicked() {
                                    ui.ctx().copy_text(f_path.clone());
                                    ui.close();
                                }
                            });
                        }
                    }
                });
        });

        return requested_action;
    }

    if let Some(d) = detail {
        // Commit Details Mode
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                let avail_w = ui.available_width();
                let is_head = repo.head.as_deref() == Some(&d.hash);
                let right_w = if is_head {
                    if avail_w < 260.0 { 60.0 } else { 145.0 }
                } else {
                    75.0
                };
                let left_w = (avail_w - right_w - 4.0).max(10.0);

                ui.allocate_ui_with_layout(vec2(left_w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_clip_rect(ui.max_rect());
                    let title = if left_w < 100.0 { "Commit" } else { "Commit Details" };
                    ui.add(egui::Label::new(egui::RichText::new(title).font(font_heading()).strong()).truncate());
                });

                ui.allocate_ui_with_layout(vec2(right_w, 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let short_sha = &d.hash[..7.min(d.hash.len())];
                    if codicon_button(ui, Codicon::GitCommit, short_sha).on_hover_text("Copy full SHA").clicked() {
                        requested_action = Some(InspectorAction::CopyHash(d.hash.clone()));
                    }

                    // Reword button if this is HEAD
                    if is_head {
                        if avail_w < 260.0 {
                            if codicon_icon_button(ui, Codicon::Refresh, 14.0, "Reword commit message").clicked() {
                                requested_action = Some(InspectorAction::RewordCommitPrompt {
                                    hash: d.hash.clone(),
                                    current_msg: d.subject.clone(),
                                });
                            }
                        } else {
                            if codicon_button(ui, Codicon::Refresh, "Reword").on_hover_text("Edit commit message").clicked() {
                                requested_action = Some(InspectorAction::RewordCommitPrompt {
                                    hash: d.hash.clone(),
                                    current_msg: d.subject.clone(),
                                });
                            }
                        }
                    }
                });
            });

            ui.add_space(4.0);
            ui.add(egui::Label::new(egui::RichText::new(&d.subject).font(font_body()).strong().color(Color32::WHITE)).wrap());

            if !d.body.trim().is_empty() {
                ui.add_space(2.0);
                ui.add(egui::Label::new(egui::RichText::new(&d.body).font(font_small()).color(COLOR_TEXT_MUTED)).wrap());
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Author:").font(font_small()).color(COLOR_TEXT_DIM));
                ui.add(egui::Label::new(egui::RichText::new(format!("{} <{}>", d.author, d.email)).font(font_small()).color(COLOR_TEXT_PRIMARY)).truncate());
            });

            ui.add_space(8.0);
            ui.separator();

            // Changed Files Header with Layout Toggle (Flat List vs Tree View)
            ui.horizontal(|ui| {
                let avail_w = ui.available_width();
                let has_files = !d.files.is_empty();
                let show_compact_diff = avail_w < 260.0;
                let right_w = if has_files {
                    if show_compact_diff { 74.0 } else { 108.0 }
                } else {
                    48.0
                };
                let left_w = (avail_w - right_w - 4.0).max(10.0);

                ui.allocate_ui_with_layout(vec2(left_w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_clip_rect(ui.max_rect());
                    let label_text = if left_w < 100.0 {
                        format!("Files ({})", d.files.len())
                    } else {
                        format!("Changed Files ({})", d.files.len())
                    };
                    ui.add(egui::Label::new(egui::RichText::new(label_text).font(font_body()).strong()).truncate());
                });

                ui.allocate_ui_with_layout(vec2(right_w, 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_tree = state.tree_mode;
                    if codicon_icon_toggle_button(ui, Codicon::ListTree, 14.0, is_tree, "Tree View").clicked() {
                        state.tree_mode = true;
                    }
                    if codicon_icon_toggle_button(ui, Codicon::ListFlat, 14.0, !is_tree, "Flat View").clicked() {
                        state.tree_mode = false;
                    }
                    if has_files {
                        if show_compact_diff {
                            if codicon_icon_button(ui, Codicon::DiffUnified, 14.0, "View diff in center stage").clicked() {
                                if let Some(first) = d.files.first() {
                                    requested_action = Some(InspectorAction::SelectFile(first.clone()));
                                }
                            }
                        } else {
                            if codicon_button(ui, Codicon::DiffUnified, "Diff").on_hover_text("View diff in center stage").clicked() {
                                if let Some(first) = d.files.first() {
                                    requested_action = Some(InspectorAction::SelectFile(first.clone()));
                                }
                            }
                        }
                    }
                });
            });

            ui.add_space(4.0);

            let selected_path = state.selected_file.as_ref().map(|f| f.path.as_str());

            // Files display (takes full available vertical space in right inspector)
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if state.tree_mode {
                        let tree = TreeNode::build_tree(&d.files);
                        for node in tree.values() {
                            if let Some(file) = render_tree_node(ui, node, selected_path) {
                                requested_action = Some(InspectorAction::SelectFile(file));
                            }
                        }
                    } else {
                        for file in &d.files {
                            let is_selected = selected_path == Some(&file.path);
                            let status_color = match file.status.as_str() {
                                "A" => COLOR_SUCCESS,
                                "D" => COLOR_DANGER,
                                "M" => COLOR_WARNING,
                                "R" => COLOR_ACCENT_PURPLE,
                                _ => COLOR_TEXT_MUTED,
                            };

                            let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
                            if is_selected {
                                paint_azzurrino_selection(ui.painter(), row_rect);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(row_rect, CornerRadius::same(2), COLOR_BG_HOVER);
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }

                            if resp.clicked() {
                                requested_action = Some(InspectorAction::SelectFile(file.clone()));
                            }

                            let s_rect = egui::Rect::from_min_size(
                                egui::pos2(row_rect.left() + 2.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            ui.painter().rect_filled(s_rect, CornerRadius::same(2), status_color.linear_multiply(0.2));
                            ui.painter().rect_stroke(s_rect, CornerRadius::same(2), Stroke::new(1.0, status_color), egui::epaint::StrokeKind::Inside);
                            ui.painter().text(s_rect.center(), egui::Align2::CENTER_CENTER, &file.status, font_small(), status_color);

                            let text_clip = ui.painter().with_clip_rect(egui::Rect::from_min_max(
                                egui::pos2(row_rect.left() + 24.0, row_rect.top()),
                                row_rect.max,
                            ));
                            let text_color = if is_selected { Color32::WHITE } else { COLOR_TEXT_PRIMARY };
                            text_clip.text(
                                egui::pos2(row_rect.left() + 24.0, row_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                &file.path,
                                font_small(),
                                text_color,
                            );
                        }
                    }
                });
        });
    } else {
        // Working Directory / WIP changes mode (GitKraken-Style Right Toolbar)
        ui.vertical(|ui| {
            // Header Bar
            ui.horizontal(|ui| {
                let avail_w = ui.available_width();
                let right_w = 48.0;
                let left_w = (avail_w - right_w - 4.0).max(10.0);

                ui.allocate_ui_with_layout(vec2(left_w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_clip_rect(ui.max_rect());
                    let title_str = if left_w < 115.0 { "Changes" } else { "Working Changes" };
                    let title_resp = ui.add(egui::Label::new(
                        egui::RichText::new(title_str).font(font_heading()).strong().color(Color32::WHITE)
                    ).truncate());

                    if let Some(ref br) = repo.branch {
                        let used_w = title_resp.rect.width();
                        let remaining = left_w - used_w - 6.0;
                        if remaining >= 45.0 {
                            let pill_w = remaining.min(130.0);
                            let (b_rect, resp) = ui.allocate_exact_size(vec2(pill_w, 18.0), Sense::hover());
                            ui.painter().rect_filled(b_rect, CornerRadius::same(3), COLOR_BG_TERTIARY);

                            let text_clip = ui.painter().with_clip_rect(b_rect.shrink(2.0));
                            let branch_display = format!("on {}", br);
                            text_clip.text(
                                b_rect.center(),
                                Align2::CENTER_CENTER,
                                branch_display,
                                font_small(),
                                COLOR_ACCENT_CYAN,
                            );
                            resp.on_hover_text(format!("Current branch: {}", br));
                        }
                    }
                });

                ui.allocate_ui_with_layout(vec2(right_w, 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_tree = state.tree_mode;
                    if codicon_icon_toggle_button(ui, Codicon::ListTree, 14.0, is_tree, "Tree View").clicked() {
                        state.tree_mode = true;
                    }
                    if codicon_icon_toggle_button(ui, Codicon::ListFlat, 14.0, !is_tree, "Flat View").clicked() {
                        state.tree_mode = false;
                    }
                });
            });

            ui.add_space(4.0);
            ui.separator();

            let selected_path = state.selected_file.as_ref().map(|f| f.path.as_str());

            // Pinned Bottom Commit Box height calculation
            let commit_box_h = 138.0;
            let files_area_h = (ui.available_height() - commit_box_h - 10.0).max(120.0);

            // Files Scroll Area (Staged + Unstaged)
            ui.allocate_ui_with_layout(vec2(ui.available_width(), files_area_h), egui::Layout::top_down(egui::Align::LEFT), |files_ui| {
                egui::ScrollArea::vertical()
                    .id_salt("inspector_wip_files_scroll")
                    .auto_shrink([false, false])
                    .show(files_ui, |ui| {
                        // Section 1: Staged Changes Header
                        ui.horizontal(|ui| {
                            let staged_count = repo.working.staged.len();
                            let avail_w = ui.available_width();

                            let staged_selected: Vec<String> = if staged_count > 0 {
                                repo.working.staged.iter().filter(|f| state.selected_files.contains(&f.path)).map(|f| f.path.clone()).collect()
                            } else {
                                Vec::new()
                            };
                            let has_multi_selection = staged_selected.len() > 1;

                            let is_compact = avail_w < 280.0;
                            let right_w = if staged_count > 0 {
                                if has_multi_selection {
                                    if is_compact { 110.0 } else { 150.0 }
                                } else {
                                    if is_compact { 65.0 } else { 80.0 }
                                }
                            } else {
                                0.0
                            };
                            let left_w = (avail_w - right_w - 4.0).max(10.0);

                            ui.allocate_ui_with_layout(vec2(left_w, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_clip_rect(ui.max_rect());
                                let title = if left_w < 95.0 {
                                    format!("Staged ({})", staged_count)
                                } else {
                                    format!("Staged Changes ({})", staged_count)
                                };
                                ui.add(egui::Label::new(
                                    egui::RichText::new(title).font(font_body()).color(COLOR_SUCCESS).strong()
                                ).truncate());
                            });

                            if staged_count > 0 {
                                ui.allocate_ui_with_layout(vec2(right_w, 22.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let all_staged: Vec<String> = repo.working.staged.iter().map(|f| f.path.clone()).collect();

                                    let unstage_all_label = if is_compact { "All" } else { "Unstage All" };
                                    if ui.small_button(unstage_all_label).on_hover_text("Unstage all files").clicked() {
                                        requested_action = Some(InspectorAction::UnstageFiles(all_staged));
                                    }

                                    if has_multi_selection {
                                        let sel_label = if is_compact {
                                            format!("Sel ({})", staged_selected.len())
                                        } else {
                                            format!("Unstage ({})", staged_selected.len())
                                        };
                                        if ui.small_button(sel_label).on_hover_text("Unstage selected files").clicked() {
                                            requested_action = Some(InspectorAction::UnstageFiles(staged_selected));
                                        }
                                    }
                                });
                            }
                        });

                        ui.add_space(2.0);

                        if repo.working.staged.is_empty() {
                            ui.label(egui::RichText::new("  (No staged changes)").font(font_small()).color(COLOR_TEXT_DIM));
                        } else if state.tree_mode {
                            let tree = TreeNode::build_tree(&repo.working.staged);
                            for node in tree.values() {
                                let (file, act) = render_working_tree_node(
                                    ui,
                                    node,
                                    selected_path,
                                    &mut state.selected_files,
                                    &mut state.last_clicked_file,
                                    &repo.working.staged,
                                    true,
                                );
                                if let Some(f) = file {
                                    requested_action = Some(InspectorAction::SelectFile(f));
                                }
                                if let Some(a) = act {
                                    requested_action = Some(a);
                                }
                            }
                        } else {
                            for file in &repo.working.staged {
                                let is_selected = state.selected_files.contains(&file.path) || selected_path == Some(&file.path);
                                let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
                                if is_selected {
                                    paint_azzurrino_selection(ui.painter(), row_rect);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(row_rect, CornerRadius::same(2), COLOR_BG_HOVER);
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }

                                if resp.clicked() {
                                    let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                                    let is_shift = ui.input(|i| i.modifiers.shift);
                                    if is_shift && state.last_clicked_file.is_some() {
                                        let anchor = state.last_clicked_file.as_ref().unwrap();
                                        let staged_paths: Vec<&str> = repo.working.staged.iter().map(|f| f.path.as_str()).collect();
                                        if let (Some(a_idx), Some(c_idx)) = (staged_paths.iter().position(|p| *p == anchor), staged_paths.iter().position(|p| *p == file.path.as_str())) {
                                            let (min, max) = (a_idx.min(c_idx), a_idx.max(c_idx));
                                            for idx in min..=max {
                                                state.selected_files.insert(staged_paths[idx].to_string());
                                            }
                                        } else {
                                            state.selected_files.insert(file.path.clone());
                                        }
                                    } else if is_ctrl {
                                        if state.selected_files.contains(&file.path) {
                                            state.selected_files.remove(&file.path);
                                        } else {
                                            state.selected_files.insert(file.path.clone());
                                            state.last_clicked_file = Some(file.path.clone());
                                        }
                                    } else {
                                        state.selected_files.clear();
                                        state.selected_files.insert(file.path.clone());
                                        state.last_clicked_file = Some(file.path.clone());
                                    }
                                    requested_action = Some(InspectorAction::SelectFile(file.clone()));
                                }

                                if resp.secondary_clicked() && !state.selected_files.contains(&file.path) {
                                    state.selected_files.clear();
                                    state.selected_files.insert(file.path.clone());
                                    state.last_clicked_file = Some(file.path.clone());
                                    requested_action = Some(InspectorAction::SelectFile(file.clone()));
                                }

                                let f_path = file.path.clone();
                                let staged_selected: Vec<String> = repo.working.staged.iter().filter(|f| state.selected_files.contains(&f.path)).map(|f| f.path.clone()).collect();
                                resp.context_menu(|ui| {
                                    if staged_selected.len() > 1 && state.selected_files.contains(&f_path) {
                                        if ui.button(format!("Unstage {} Selected Files", staged_selected.len())).clicked() {
                                            requested_action = Some(InspectorAction::UnstageFiles(staged_selected.clone()));
                                            ui.close();
                                        }
                                    } else {
                                        if ui.button("Unstage File").clicked() {
                                            requested_action = Some(InspectorAction::UnstageFiles(vec![f_path.clone()]));
                                            ui.close();
                                        }
                                    }
                                    if ui.button("Copy File Path").clicked() {
                                        ui.ctx().copy_text(f_path.clone());
                                        ui.close();
                                    }
                                });

                                // Badge
                                let s_rect = Rect::from_min_size(
                                    pos2(row_rect.left() + 2.0, row_rect.center().y - 8.0),
                                    vec2(16.0, 16.0),
                                );
                                ui.painter().rect_filled(s_rect, CornerRadius::same(2), COLOR_SUCCESS.linear_multiply(0.2));
                                ui.painter().rect_stroke(s_rect, CornerRadius::same(2), Stroke::new(1.0, COLOR_SUCCESS), egui::epaint::StrokeKind::Inside);
                                ui.painter().text(s_rect.center(), Align2::CENTER_CENTER, &file.status, font_small(), COLOR_SUCCESS);

                                // File path text
                                let text_clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                    pos2(row_rect.left() + 24.0, row_rect.top()),
                                    pos2(row_rect.right() - 24.0, row_rect.bottom()),
                                ));
                                text_clip.text(
                                    pos2(row_rect.left() + 24.0, row_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &file.path,
                                    font_small(),
                                    if is_selected { Color32::WHITE } else { COLOR_TEXT_PRIMARY },
                                );

                                // Unstage button (-)
                                let btn_rect = Rect::from_min_size(
                                    pos2(row_rect.right() - 20.0, row_rect.center().y - 8.0),
                                    vec2(16.0, 16.0),
                                );
                                let btn_resp = ui.allocate_rect(btn_rect, Sense::click());
                                if btn_resp.hovered() {
                                    ui.painter().rect_filled(btn_rect, CornerRadius::same(2), COLOR_BG_ACTIVE);
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                paint_codicon(ui.painter(), btn_rect, Codicon::Minus, COLOR_TEXT_MUTED);
                                if btn_resp.clicked() {
                                    requested_action = Some(InspectorAction::UnstageFiles(vec![file.path.clone()]));
                                }
                            }
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);

                        // Section 2: Unstaged Changes Header
                        ui.horizontal(|ui| {
                            let unstaged_count = repo.working.unstaged.len();
                            let avail_w = ui.available_width();

                            let unstaged_selected: Vec<String> = if unstaged_count > 0 {
                                repo.working.unstaged.iter().filter(|f| state.selected_files.contains(&f.path)).map(|f| f.path.clone()).collect()
                            } else {
                                Vec::new()
                            };
                            let has_multi_selection = unstaged_selected.len() > 1;

                            let is_compact = avail_w < 300.0;
                            let right_w = if unstaged_count > 0 {
                                if has_multi_selection {
                                    if is_compact { 165.0 } else { 245.0 }
                                } else {
                                    if is_compact { 85.0 } else { 125.0 }
                                }
                            } else {
                                0.0
                            };
                            let left_w = (avail_w - right_w - 4.0).max(10.0);

                            ui.allocate_ui_with_layout(vec2(left_w, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_clip_rect(ui.max_rect());
                                let title = if left_w < 100.0 {
                                    format!("Unstaged ({})", unstaged_count)
                                } else {
                                    format!("Unstaged Changes ({})", unstaged_count)
                                };
                                ui.add(egui::Label::new(
                                    egui::RichText::new(title).font(font_body()).color(COLOR_WARNING).strong()
                                ).truncate());
                            });

                            if unstaged_count > 0 {
                                ui.allocate_ui_with_layout(vec2(right_w, 22.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let all_unstaged: Vec<String> = repo.working.unstaged.iter().map(|f| f.path.clone()).collect();

                                    let discard_all_label = if is_compact { "Discard" } else { "Discard All" };
                                    if ui.small_button(discard_all_label).on_hover_text("Discard all working tree modifications").clicked() {
                                        requested_action = Some(InspectorAction::DiscardAll);
                                    }

                                    let stage_all_label = if is_compact { "Stage" } else { "Stage All" };
                                    if ui.small_button(stage_all_label).on_hover_text("Stage all unstaged files").clicked() {
                                        requested_action = Some(InspectorAction::StageFiles(all_unstaged));
                                    }

                                    if has_multi_selection {
                                        let disc_label = if is_compact {
                                            format!("✕ ({})", unstaged_selected.len())
                                        } else {
                                            format!("Discard ({})", unstaged_selected.len())
                                        };
                                        if ui.small_button(disc_label).on_hover_text("Discard selected files").clicked() {
                                            requested_action = Some(InspectorAction::DiscardFiles(unstaged_selected.clone()));
                                        }

                                        let sel_label = if is_compact {
                                            format!("+ ({})", unstaged_selected.len())
                                        } else {
                                            format!("Stage ({})", unstaged_selected.len())
                                        };
                                        if ui.small_button(sel_label).on_hover_text("Stage selected files").clicked() {
                                            requested_action = Some(InspectorAction::StageFiles(unstaged_selected));
                                        }
                                    }
                                });
                            }
                        });

                        ui.add_space(2.0);

                        if repo.working.unstaged.is_empty() {
                            ui.label(egui::RichText::new("  (No unstaged changes)").font(font_small()).color(COLOR_TEXT_DIM));
                        } else if state.tree_mode {
                            let tree = TreeNode::build_tree(&repo.working.unstaged);
                            for node in tree.values() {
                                let (file, act) = render_working_tree_node(
                                    ui,
                                    node,
                                    selected_path,
                                    &mut state.selected_files,
                                    &mut state.last_clicked_file,
                                    &repo.working.unstaged,
                                    false,
                                );
                                if let Some(f) = file {
                                    requested_action = Some(InspectorAction::SelectFile(f));
                                }
                                if let Some(a) = act {
                                    requested_action = Some(a);
                                }
                            }
                        } else {
                            for file in &repo.working.unstaged {
                                let is_selected = state.selected_files.contains(&file.path) || selected_path == Some(&file.path);
                                let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
                                if is_selected {
                                    paint_azzurrino_selection(ui.painter(), row_rect);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(row_rect, CornerRadius::same(2), COLOR_BG_HOVER);
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }

                                if resp.clicked() {
                                    let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                                    let is_shift = ui.input(|i| i.modifiers.shift);
                                    if is_shift && state.last_clicked_file.is_some() {
                                        let anchor = state.last_clicked_file.as_ref().unwrap();
                                        let unstaged_paths: Vec<&str> = repo.working.unstaged.iter().map(|f| f.path.as_str()).collect();
                                        if let (Some(a_idx), Some(c_idx)) = (unstaged_paths.iter().position(|p| *p == anchor), unstaged_paths.iter().position(|p| *p == file.path.as_str())) {
                                            let (min, max) = (a_idx.min(c_idx), a_idx.max(c_idx));
                                            for idx in min..=max {
                                                state.selected_files.insert(unstaged_paths[idx].to_string());
                                            }
                                        } else {
                                            state.selected_files.insert(file.path.clone());
                                        }
                                    } else if is_ctrl {
                                        if state.selected_files.contains(&file.path) {
                                            state.selected_files.remove(&file.path);
                                        } else {
                                            state.selected_files.insert(file.path.clone());
                                            state.last_clicked_file = Some(file.path.clone());
                                        }
                                    } else {
                                        state.selected_files.clear();
                                        state.selected_files.insert(file.path.clone());
                                        state.last_clicked_file = Some(file.path.clone());
                                    }
                                    requested_action = Some(InspectorAction::SelectFile(file.clone()));
                                }

                                if resp.secondary_clicked() && !state.selected_files.contains(&file.path) {
                                    state.selected_files.clear();
                                    state.selected_files.insert(file.path.clone());
                                    state.last_clicked_file = Some(file.path.clone());
                                    requested_action = Some(InspectorAction::SelectFile(file.clone()));
                                }

                                let f_path = file.path.clone();
                                let unstaged_selected: Vec<String> = repo.working.unstaged.iter().filter(|f| state.selected_files.contains(&f.path)).map(|f| f.path.clone()).collect();
                                resp.context_menu(|ui| {
                                    if unstaged_selected.len() > 1 && state.selected_files.contains(&f_path) {
                                        if ui.button(format!("Stage {} Selected Files", unstaged_selected.len())).clicked() {
                                            requested_action = Some(InspectorAction::StageFiles(unstaged_selected.clone()));
                                            ui.close();
                                        }
                                        if ui.button(format!("Discard Changes in {} Selected Files...", unstaged_selected.len())).clicked() {
                                            requested_action = Some(InspectorAction::DiscardFiles(unstaged_selected.clone()));
                                            ui.close();
                                        }
                                    } else {
                                        if ui.button("Stage File").clicked() {
                                            requested_action = Some(InspectorAction::StageFiles(vec![f_path.clone()]));
                                            ui.close();
                                        }
                                        if ui.button("Discard Changes...").clicked() {
                                            requested_action = Some(InspectorAction::DiscardFiles(vec![f_path.clone()]));
                                            ui.close();
                                        }
                                    }
                                    ui.separator();
                                    if ui.button("Copy File Path").clicked() {
                                        ui.ctx().copy_text(f_path.clone());
                                        ui.close();
                                    }
                                });

                                // Badge
                                let s_rect = Rect::from_min_size(
                                    pos2(row_rect.left() + 2.0, row_rect.center().y - 8.0),
                                    vec2(16.0, 16.0),
                                );
                                ui.painter().rect_filled(s_rect, CornerRadius::same(2), COLOR_WARNING.linear_multiply(0.2));
                                ui.painter().rect_stroke(s_rect, CornerRadius::same(2), Stroke::new(1.0, COLOR_WARNING), egui::epaint::StrokeKind::Inside);
                                ui.painter().text(s_rect.center(), Align2::CENTER_CENTER, &file.status, font_small(), COLOR_WARNING);

                                // File path text
                                let text_clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                    pos2(row_rect.left() + 24.0, row_rect.top()),
                                    pos2(row_rect.right() - 44.0, row_rect.bottom()),
                                ));
                                text_clip.text(
                                    pos2(row_rect.left() + 24.0, row_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &file.path,
                                    font_small(),
                                    if is_selected { Color32::WHITE } else { COLOR_TEXT_PRIMARY },
                                );

                                // Discard (✕) and Stage (+) buttons
                                let disc_rect = Rect::from_min_size(
                                    pos2(row_rect.right() - 38.0, row_rect.center().y - 8.0),
                                    vec2(16.0, 16.0),
                                );
                                let disc_resp = ui.allocate_rect(disc_rect, Sense::click());
                                if disc_resp.hovered() {
                                    ui.painter().rect_filled(disc_rect, CornerRadius::same(2), COLOR_BG_ACTIVE);
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                paint_codicon(ui.painter(), disc_rect, Codicon::Discard, COLOR_DANGER);
                                if disc_resp.clicked() {
                                    requested_action = Some(InspectorAction::DiscardFiles(vec![file.path.clone()]));
                                }

                                let plus_rect = Rect::from_min_size(
                                    pos2(row_rect.right() - 18.0, row_rect.center().y - 8.0),
                                    vec2(16.0, 16.0),
                                );
                                let plus_resp = ui.allocate_rect(plus_rect, Sense::click());
                                if plus_resp.hovered() {
                                    ui.painter().rect_filled(plus_rect, CornerRadius::same(2), COLOR_BG_ACTIVE);
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                paint_codicon(ui.painter(), plus_rect, Codicon::Plus, COLOR_SUCCESS);
                                if plus_resp.clicked() {
                                    requested_action = Some(InspectorAction::StageFiles(vec![file.path.clone()]));
                                }
                            }
                        }
                    });
            });

            ui.add_space(4.0);
            ui.separator();

            // Pinned Bottom Commit Box (GitKraken Commit Panel Action Area)
            ui.allocate_ui_with_layout(vec2(ui.available_width(), commit_box_h), egui::Layout::top_down(egui::Align::LEFT), |commit_ui| {
                let can_commit = !state.commit_message.trim().is_empty() && (!repo.working.staged.is_empty() || state.amend);

                // Ctrl+Enter to commit shortcut
                if commit_ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter)) && can_commit {
                    requested_action = Some(InspectorAction::Commit {
                        message: state.commit_message.clone(),
                        amend: state.amend,
                    });
                    state.commit_message.clear();
                }

                commit_ui.add(
                    egui::TextEdit::multiline(&mut state.commit_message)
                        .desired_rows(3)
                        .desired_width(commit_ui.available_width())
                        .hint_text("Commit message summary & description (Ctrl+Enter to commit)..."),
                );

                commit_ui.add_space(4.0);

                commit_ui.horizontal(|ui| {
                    let avail_w = ui.available_width();
                    let is_compact = avail_w < 260.0;
                    let amend_w = 65.0;
                    let btn_w = (avail_w - amend_w - 6.0).max(40.0);

                    ui.allocate_ui_with_layout(vec2(amend_w, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.checkbox(&mut state.amend, "Amend");
                    });

                    ui.allocate_ui_with_layout(vec2(btn_w, 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let count = repo.working.staged.len();
                        let btn_text = if state.amend {
                            if is_compact { "Amend".to_string() } else { "Amend Last Commit".to_string() }
                        } else if count == 0 {
                            if is_compact { "Stage & Commit".to_string() } else { "Stage Changes to Commit".to_string() }
                        } else if let Some(ref br) = repo.branch {
                            if btn_w < 150.0 {
                                format!("Commit ({})", count)
                            } else if btn_w < 220.0 {
                                let short_br = if br.len() > 10 { format!("{}…", &br[..9]) } else { br.clone() };
                                format!("Commit to '{}' ({})", short_br, count)
                            } else {
                                format!("Commit to '{}' ({})", br, count)
                            }
                        } else {
                            format!("Commit ({})", count)
                        };

                        let btn = ui.add_enabled(
                            can_commit,
                            egui::Button::new(
                                egui::RichText::new(btn_text)
                                    .font(font_body())
                                    .color(if can_commit { Color32::WHITE } else { COLOR_TEXT_MUTED })
                                    .strong(),
                            )
                            .fill(if can_commit { Color32::from_rgb(35, 134, 54) } else { COLOR_BG_TERTIARY })
                            .corner_radius(CornerRadius::same(3))
                            .min_size(vec2(btn_w, 24.0)),
                        );

                        if btn.clicked() {
                            requested_action = Some(InspectorAction::Commit {
                                message: state.commit_message.clone(),
                                amend: state.amend,
                            });
                            state.commit_message.clear();
                        }
                    });
                });
            });
        });
    }

    requested_action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_multi_commit_detail_rendering() {
        let ctx = egui::Context::default();
        let mut state = InspectorState::default();
        let repo = RepoState::default();
        let multi_detail = MultiCommitDetail {
            count: 3,
            base: "abc123456789".to_string(),
            target: "def987654321".to_string(),
            files: vec![
                FileChange {
                    path: "crates/core/src/ops.rs".to_string(),
                    status: "M".to_string(),
                    old_path: None,
                },
                FileChange {
                    path: "crates/ui/src/app.rs".to_string(),
                    status: "M".to_string(),
                    old_path: None,
                },
            ],
        };

        let mut output = ctx.run_ui(Default::default(), |ui| {
            let act = render_inspector(ui, &mut state, &repo, None, Some(&multi_detail));
            assert!(act.is_none());
        });
        output.textures_delta.clear();
    }
}
