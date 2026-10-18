pub mod diff_view;
pub mod file_tree;

use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui};
use gitardo_core::types::{CommitDetail, FileChange, RepoState};
use crate::icons::*;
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
                    if codicon_button(ui, Codicon::GitCommit, short_sha).on_hover_text("Copy full SHA").clicked() {
                        requested_action = Some(InspectorAction::CopyHash(d.hash.clone()));
                    }

                    // Reword button if this is HEAD
                    if repo.head.as_deref() == Some(&d.hash) {
                        if codicon_button(ui, Codicon::Refresh, "Reword").on_hover_text("Edit commit message").clicked() {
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
                    if codicon_icon_button(ui, Codicon::ListFlat, 14.0, "Flat View").clicked() {
                        state.tree_mode = false;
                    }
                    if codicon_icon_button(ui, Codicon::ListTree, 14.0, "Tree View").clicked() {
                        state.tree_mode = true;
                    }
                    if !d.files.is_empty() {
                        if codicon_button(ui, Codicon::DiffUnified, "Diff").on_hover_text("View diff in center stage").clicked() {
                            if let Some(first) = d.files.first() {
                                requested_action = Some(InspectorAction::SelectFile(first.clone()));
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
        // Working Directory / WIP changes mode (GitKraken-Style Right Toolbar)
        ui.vertical(|ui| {
            // Header Bar
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Working Changes").font(font_heading()).strong().color(Color32::WHITE));
                if let Some(ref br) = repo.branch {
                    let branch_label = format!("on {}", br);
                    let (b_rect, _) = ui.allocate_exact_size(vec2(branch_label.len() as f32 * 6.5 + 14.0, 18.0), Sense::hover());
                    ui.painter().rect_filled(b_rect, CornerRadius::same(3), COLOR_BG_TERTIARY);
                    ui.painter().text(b_rect.center(), Align2::CENTER_CENTER, branch_label, font_small(), COLOR_ACCENT_CYAN);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if codicon_icon_button(ui, Codicon::ListFlat, 14.0, "Flat View").clicked() {
                        state.tree_mode = false;
                    }
                    if codicon_icon_button(ui, Codicon::ListTree, 14.0, "Tree View").clicked() {
                        state.tree_mode = true;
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
                            ui.label(
                                egui::RichText::new(format!("Staged Changes ({})", staged_count))
                                    .font(font_body())
                                    .color(COLOR_SUCCESS)
                                    .strong(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if staged_count > 0 {
                                    let all_staged: Vec<String> = repo.working.staged.iter().map(|f| f.path.clone()).collect();
                                    if ui.button(egui::RichText::new("Unstage All").font(font_small())).clicked() {
                                        requested_action = Some(InspectorAction::UnstageFiles(all_staged));
                                    }
                                }
                            });
                        });

                        ui.add_space(2.0);

                        if repo.working.staged.is_empty() {
                            ui.label(egui::RichText::new("  (No staged changes)").font(font_small()).color(COLOR_TEXT_DIM));
                        } else if state.tree_mode {
                            let tree = TreeNode::build_tree(&repo.working.staged);
                            for node in tree.values() {
                                if let Some(file) = render_tree_node(ui, node, selected_path) {
                                    requested_action = Some(InspectorAction::SelectFile(file));
                                }
                            }
                        } else {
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
                            ui.label(
                                egui::RichText::new(format!("Unstaged Changes ({})", unstaged_count))
                                    .font(font_body())
                                    .color(COLOR_WARNING)
                                    .strong(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if unstaged_count > 0 {
                                    let all_unstaged: Vec<String> = repo.working.unstaged.iter().map(|f| f.path.clone()).collect();
                                    if ui.button(egui::RichText::new("Stage All").font(font_small())).clicked() {
                                        requested_action = Some(InspectorAction::StageFiles(all_unstaged));
                                    }
                                    if ui.button(egui::RichText::new("Discard All").font(font_small())).on_hover_text("Discard all working tree modifications").clicked() {
                                        requested_action = Some(InspectorAction::DiscardAll);
                                    }
                                }
                            });
                        });

                        ui.add_space(2.0);

                        if repo.working.unstaged.is_empty() {
                            ui.label(egui::RichText::new("  (No unstaged changes)").font(font_small()).color(COLOR_TEXT_DIM));
                        } else if state.tree_mode {
                            let tree = TreeNode::build_tree(&repo.working.unstaged);
                            for node in tree.values() {
                                if let Some(file) = render_tree_node(ui, node, selected_path) {
                                    requested_action = Some(InspectorAction::SelectFile(file));
                                }
                            }
                        } else {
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
                    ui.checkbox(&mut state.amend, "Amend");

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn_text = if state.amend {
                            "Amend Last Commit".to_string()
                        } else if repo.working.staged.is_empty() {
                            "Stage Changes to Commit".to_string()
                        } else if let Some(ref br) = repo.branch {
                            format!("Commit to '{}' ({})", br, repo.working.staged.len())
                        } else {
                            format!("Commit Changes ({})", repo.working.staged.len())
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
