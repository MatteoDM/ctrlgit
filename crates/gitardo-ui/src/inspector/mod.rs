pub mod diff_view;
pub mod file_tree;

use egui::{vec2, Color32, CornerRadius, CursorIcon, Sense, Ui};
use gitardo_core::types::{CommitDetail, FileChange, RepoState};
use crate::inspector::diff_view::{render_diff_viewer, DiffMode};
use crate::inspector::file_tree::{render_tree_node, TreeNode};
use crate::theme::*;

pub enum InspectorAction {
    SelectFile(FileChange),
    StageFiles(Vec<String>),
    UnstageFiles(Vec<String>),
    DiscardFiles(Vec<String>),
    Commit { message: String, amend: bool },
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

            // Files display
            ui.allocate_ui(vec2(ui.available_width(), 160.0), |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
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
                                "A" => COLOR_ACCENT_GREEN,
                                "D" => COLOR_ACCENT_RED,
                                "M" => COLOR_ACCENT_YELLOW,
                                "R" => COLOR_ACCENT_PURPLE,
                                _ => COLOR_TEXT_MUTED,
                            };

                            ui.horizontal(|ui| {
                                let (s_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                                ui.painter().rect_filled(s_rect, CornerRadius::same(2), status_color.linear_multiply(0.2));
                                ui.painter().text(s_rect.center(), egui::Align2::CENTER_CENTER, &file.status, font_small(), status_color);

                                let label_text = if is_selected {
                                    egui::RichText::new(&file.path).strong().color(Color32::WHITE)
                                } else {
                                    egui::RichText::new(&file.path).color(COLOR_TEXT_PRIMARY)
                                };

                                let resp = ui.add(egui::Label::new(label_text).sense(Sense::click()));
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    requested_action = Some(InspectorAction::SelectFile(file.clone()));
                                }
                            });
                        }
                    }
                });
            });

            // Diff Viewer for selected file
            if let Some(ref selected_file) = state.selected_file {
                ui.add_space(6.0);
                ui.separator();
                let diff_text = state.diff_content.as_deref().unwrap_or("");
                render_diff_viewer(ui, diff_text, &selected_file.path, &mut state.diff_mode);
            }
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

            // Staged Files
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

            for file in &repo.working.staged {
                ui.horizontal(|ui| {
                    ui.colored_label(COLOR_ACCENT_GREEN, &file.status);
                    ui.label(egui::RichText::new(&file.path).font(font_small()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("-").on_hover_text("Unstage file").clicked() {
                            requested_action = Some(InspectorAction::UnstageFiles(vec![file.path.clone()]));
                        }
                    });
                });
            }

            ui.add_space(6.0);
            ui.separator();

            // Unstaged Files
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
                    }
                });
            });

            for file in &repo.working.unstaged {
                ui.horizontal(|ui| {
                    ui.colored_label(COLOR_ACCENT_YELLOW, &file.status);
                    ui.label(egui::RichText::new(&file.path).font(font_small()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("+").on_hover_text("Stage file").clicked() {
                            requested_action = Some(InspectorAction::StageFiles(vec![file.path.clone()]));
                        }
                    });
                });
            }
        });
    }

    requested_action
}
