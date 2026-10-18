pub mod diff_view;
pub mod file_tree;

use egui::{vec2, Color32, CornerRadius, CursorIcon, Sense, Stroke, Ui};
use gitardo_core::types::{CommitDetail, FileChange, RepoState};
use crate::inspector::diff_view::DiffMode;
use crate::inspector::file_tree::{render_tree_node, TreeNode};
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
            diff_content: None,
            commit_message: String::new(),
            amend: false,
        }
    }
}

pub fn render_inspector(
    ui: &mut Ui,
    state: &mut InspectorState,
    repo: &RepoState,
    detail: Option<&CommitDetail>,
) -> Option<InspectorAction> {
    let mut requested_action = None;

    if let Some(d) = detail {
        // Commit Details Mode
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Commit Details").font(font_heading()).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let short_sha = &d.hash[..7.min(d.hash.len())];
                    if ui.button(format!("📋 {}", short_sha)).on_hover_text("Copy full SHA").clicked() {
                        requested_action = Some(InspectorAction::CopyHash(d.hash.clone()));
                    }

                    // Reword button if this is HEAD
                    if repo.head.as_deref() == Some(&d.hash) {
                        if ui.button("✏ Reword").on_hover_text("Edit commit message").clicked() {
                            requested_action = Some(InspectorAction::RewordCommitPrompt {
                                hash: d.hash.clone(),
                                current_msg: d.subject.clone(),
                            });
                        }
                    }
                });
            });

            ui.add_space(4.0);
            ui.label(egui::RichText::new(&d.subject).font(font_body()).strong().color(Color32::WHITE));

            if !d.body.trim().is_empty() {
                ui.add_space(2.0);
                ui.label(egui::RichText::new(&d.body).font(font_small()).color(COLOR_TEXT_MUTED));
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Author:").font(font_small()).color(COLOR_TEXT_DIM));
                ui.label(egui::RichText::new(format!("{} <{}>", d.author, d.email)).font(font_small()).color(COLOR_TEXT_PRIMARY));
            });

            ui.add_space(8.0);
            ui.separator();

            // Changed Files Header with Layout Toggle (Flat List vs Tree View)
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("Changed Files ({})", d.files.len()))
                        .font(font_body())
                        .strong(),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.selectable_label(state.tree_mode, "Tree").clicked() {
                        state.tree_mode = true;
                    }
                    if ui.selectable_label(!state.tree_mode, "Flat").clicked() {
                        state.tree_mode = false;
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
                                ui.painter().rect_filled(row_rect, CornerRadius::same(2), COLOR_BG_SELECTED);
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
        // Working Directory / WIP changes mode
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Working Changes").font(font_heading()).strong());
                ui.label(
                    egui::RichText::new(format!("({} changes)", repo.changes))
                        .font(font_small())
                        .color(COLOR_TEXT_DIM),
                );
            });

            ui.add_space(6.0);
            ui.separator();

            // Commit Box
            ui.group(|ui| {
                ui.label(egui::RichText::new("Commit Message").font(font_small()).color(COLOR_TEXT_MUTED));
                ui.add(
                    egui::TextEdit::multiline(&mut state.commit_message)
                        .desired_rows(3)
                        .hint_text("Commit message (e.g. fix: resolve issue)"),
                );
                ui.horizontal(|ui| {
                    ui.checkbox(&mut state.amend, "Amend");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_commit = !state.commit_message.trim().is_empty() && (!repo.working.staged.is_empty() || state.amend);
                        if ui.add_enabled(can_commit, egui::Button::new("Commit")).clicked() {
                            requested_action = Some(InspectorAction::Commit {
                                message: state.commit_message.clone(),
                                amend: state.amend,
                            });
                            state.commit_message.clear();
                        }
                    });
                });
            });

            ui.add_space(6.0);

            let selected_path = state.selected_file.as_ref().map(|f| f.path.as_str());

            // Staged Files Header
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("Staged Changes ({})", repo.working.staged.len()))
                        .font(font_body())
                        .color(COLOR_ACCENT_GREEN)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !repo.working.staged.is_empty() {
                        let all_staged: Vec<String> = repo.working.staged.iter().map(|f| f.path.clone()).collect();
                        if ui.button("Unstage All").clicked() {
                            requested_action = Some(InspectorAction::UnstageFiles(all_staged));
                        }
                    }
                });
            });

            egui::ScrollArea::vertical()
                .id_salt("inspector_staged_scroll")
                .max_height(160.0)
                .show(ui, |ui| {
                    for file in &repo.working.staged {
                        let is_selected = selected_path == Some(&file.path);
                        let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
                        if is_selected {
                            ui.painter().rect_filled(row_rect, CornerRadius::same(2), COLOR_BG_SELECTED);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(row_rect, CornerRadius::same(2), COLOR_BG_HOVER);
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }

                        if resp.clicked() {
                            requested_action = Some(InspectorAction::SelectFile(file.clone()));
                        }

                        let f_path = file.path.clone();
                        resp.context_menu(|ui| {
                            if ui.button("Unstage File").clicked() {
                                requested_action = Some(InspectorAction::UnstageFiles(vec![f_path.clone()]));
                                ui.close();
                            }
                            if ui.button("Copy File Path").clicked() {
                                ui.ctx().copy_text(f_path.clone());
                                ui.close();
                            }
                        });

                        // Badge
                        let s_rect = egui::Rect::from_min_size(
                            egui::pos2(row_rect.left() + 2.0, row_rect.center().y - 8.0),
                            vec2(16.0, 16.0),
                        );
                        ui.painter().rect_filled(s_rect, CornerRadius::same(2), COLOR_SUCCESS.linear_multiply(0.2));
                        ui.painter().rect_stroke(s_rect, CornerRadius::same(2), Stroke::new(1.0, COLOR_SUCCESS), egui::epaint::StrokeKind::Inside);
                        ui.painter().text(s_rect.center(), egui::Align2::CENTER_CENTER, &file.status, font_small(), COLOR_SUCCESS);

                        // File path text
                        let text_clip = ui.painter().with_clip_rect(egui::Rect::from_min_max(
                            egui::pos2(row_rect.left() + 24.0, row_rect.top()),
                            egui::pos2(row_rect.right() - 24.0, row_rect.bottom()),
                        ));
                        text_clip.text(
                            egui::pos2(row_rect.left() + 24.0, row_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            &file.path,
                            font_small(),
                            if is_selected { Color32::WHITE } else { COLOR_TEXT_PRIMARY },
                        );

                        // Unstage button
                        let btn_rect = egui::Rect::from_min_size(
                            egui::pos2(row_rect.right() - 20.0, row_rect.center().y - 8.0),
                            vec2(16.0, 16.0),
                        );
                        let btn_resp = ui.allocate_rect(btn_rect, Sense::click());
                        if btn_resp.hovered() {
                            ui.painter().rect_filled(btn_rect, CornerRadius::same(2), COLOR_BG_ACTIVE);
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        ui.painter().text(btn_rect.center(), egui::Align2::CENTER_CENTER, "−", font_small(), COLOR_TEXT_MUTED);
                        if btn_resp.clicked() {
                            requested_action = Some(InspectorAction::UnstageFiles(vec![file.path.clone()]));
                        }
                    }
                });

            ui.add_space(6.0);
            ui.separator();

            // Unstaged Files Header
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("Unstaged Changes ({})", repo.working.unstaged.len()))
                        .font(font_body())
                        .color(COLOR_ACCENT_YELLOW)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !repo.working.unstaged.is_empty() {
                        let all_unstaged: Vec<String> = repo.working.unstaged.iter().map(|f| f.path.clone()).collect();
                        if ui.button("Stage All").clicked() {
                            requested_action = Some(InspectorAction::StageFiles(all_unstaged));
                        }
                        if ui.button("Discard All").on_hover_text("Discard all working tree modifications").clicked() {
                            requested_action = Some(InspectorAction::DiscardAll);
                        }
                    }
                });
            });

            egui::ScrollArea::vertical()
                .id_salt("inspector_unstaged_scroll")
                .show(ui, |ui| {
                    for file in &repo.working.unstaged {
                        let is_selected = selected_path == Some(&file.path);
                        let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
                        if is_selected {
                            ui.painter().rect_filled(row_rect, CornerRadius::same(2), COLOR_BG_SELECTED);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(row_rect, CornerRadius::same(2), COLOR_BG_HOVER);
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }

                        if resp.clicked() {
                            requested_action = Some(InspectorAction::SelectFile(file.clone()));
                        }

                        let f_path = file.path.clone();
                        resp.context_menu(|ui| {
                            if ui.button("Stage File").clicked() {
                                requested_action = Some(InspectorAction::StageFiles(vec![f_path.clone()]));
                                ui.close();
                            }
                            if ui.button("Discard Changes...").clicked() {
                                requested_action = Some(InspectorAction::DiscardFiles(vec![f_path.clone()]));
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Copy File Path").clicked() {
                                ui.ctx().copy_text(f_path.clone());
                                ui.close();
                            }
                        });

                        // Badge
                        let s_rect = egui::Rect::from_min_size(
                            egui::pos2(row_rect.left() + 2.0, row_rect.center().y - 8.0),
                            vec2(16.0, 16.0),
                        );
                        ui.painter().rect_filled(s_rect, CornerRadius::same(2), COLOR_WARNING.linear_multiply(0.2));
                        ui.painter().rect_stroke(s_rect, CornerRadius::same(2), Stroke::new(1.0, COLOR_WARNING), egui::epaint::StrokeKind::Inside);
                        ui.painter().text(s_rect.center(), egui::Align2::CENTER_CENTER, &file.status, font_small(), COLOR_WARNING);

                        // File path text
                        let text_clip = ui.painter().with_clip_rect(egui::Rect::from_min_max(
                            egui::pos2(row_rect.left() + 24.0, row_rect.top()),
                            egui::pos2(row_rect.right() - 44.0, row_rect.bottom()),
                        ));
                        text_clip.text(
                            egui::pos2(row_rect.left() + 24.0, row_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            &file.path,
                            font_small(),
                            if is_selected { Color32::WHITE } else { COLOR_TEXT_PRIMARY },
                        );

                        // Discard (✕) and Stage (+) buttons
                        let disc_rect = egui::Rect::from_min_size(
                            egui::pos2(row_rect.right() - 38.0, row_rect.center().y - 8.0),
                            vec2(16.0, 16.0),
                        );
                        let disc_resp = ui.allocate_rect(disc_rect, Sense::click());
                        if disc_resp.hovered() {
                            ui.painter().rect_filled(disc_rect, CornerRadius::same(2), COLOR_BG_ACTIVE);
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        ui.painter().text(disc_rect.center(), egui::Align2::CENTER_CENTER, "✕", font_small(), COLOR_DANGER);
                        if disc_resp.clicked() {
                            requested_action = Some(InspectorAction::DiscardFiles(vec![file.path.clone()]));
                        }

                        let plus_rect = egui::Rect::from_min_size(
                            egui::pos2(row_rect.right() - 18.0, row_rect.center().y - 8.0),
                            vec2(16.0, 16.0),
                        );
                        let plus_resp = ui.allocate_rect(plus_rect, Sense::click());
                        if plus_resp.hovered() {
                            ui.painter().rect_filled(plus_rect, CornerRadius::same(2), COLOR_BG_ACTIVE);
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        ui.painter().text(plus_rect.center(), egui::Align2::CENTER_CENTER, "+", font_small(), COLOR_SUCCESS);
                        if plus_resp.clicked() {
                            requested_action = Some(InspectorAction::StageFiles(vec![file.path.clone()]));
                        }
                    }
                });
        });
    }

    requested_action
}
