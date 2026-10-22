pub mod blame_view;
pub mod conflict_merge;
pub mod diff_view;
pub mod file_tree;
pub mod operation_panel;
pub mod panel_kit;

use crate::icons::*;
use crate::inspector::conflict_merge::ConflictEditorState;
use crate::inspector::diff_view::{DiffMode, DiffSelectionState};
use crate::inspector::file_tree::{TreeNode, render_tree_node, render_working_tree_node};
use crate::theme::*;
use egui::{Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};
use ctrlgit_core::types::{CommitDetail, FileChange, RepoState};
use std::collections::HashSet;

pub enum InspectorAction {
    SelectFile(FileChange),
    SelectWorkingFile { file: FileChange, is_staged: bool },
    SelectConflictFile(FileChange),
    StageFiles(Vec<String>),
    UnstageFiles(Vec<String>),
    DiscardFiles(Vec<String>),
    DiscardAll,
    Commit { message: String, amend: bool },
    RewordCommitPrompt { hash: String, current_msg: String },
    CopyHash(String),
    /// Finish the in-progress operation; `message` is the merge commit message.
    ContinueOperation { kind: String, message: Option<String> },
    AbortOperation(String),
    /// Stage these conflicted files as they are on disk.
    MarkResolved(Vec<String>),
}

pub struct InspectorState {
    pub tree_mode: bool,
    pub diff_mode: DiffMode,
    pub selected_file: Option<FileChange>,
    pub selected_files: HashSet<String>,
    pub last_clicked_file: Option<String>,
    pub diff_content: Option<String>,
    pub commit_message: String,
    pub commit_description: String,
    pub amend: bool,
    pub is_working_tree: bool,
    pub is_staged: bool,
    pub conflict_editor: Option<ConflictEditorState>,
    pub diff_selection: DiffSelectionState,
    pub cached_commit_hash: Option<String>,
    pub cached_commit_tree: Option<std::collections::BTreeMap<String, TreeNode>>,
    pub cached_multi_key: Option<(String, String, usize)>,
    pub cached_multi_tree: Option<std::collections::BTreeMap<String, TreeNode>>,
    pub cached_unstaged_len: usize,
    pub cached_unstaged_tree: Option<std::collections::BTreeMap<String, TreeNode>>,
    pub cached_staged_len: usize,
    pub cached_staged_tree: Option<std::collections::BTreeMap<String, TreeNode>>,
    /// The merge commit message edited in the conflicts panel.
    pub operation_summary: String,
    pub operation_description: String,
    /// Which operation `operation_message` belongs to.
    pub operation_message_key: Option<String>,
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
            commit_description: String::new(),
            amend: false,
            is_working_tree: false,
            is_staged: false,
            conflict_editor: None,
            diff_selection: DiffSelectionState::default(),
            cached_commit_hash: None,
            cached_commit_tree: None,
            cached_multi_key: None,
            cached_multi_tree: None,
            cached_unstaged_len: usize::MAX,
            cached_unstaged_tree: None,
            cached_staged_len: usize::MAX,
            cached_staged_tree: None,
            operation_summary: String::new(),
            operation_description: String::new(),
            operation_message_key: None,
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

                ui.allocate_ui_with_layout(
                    vec2(left_w, 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_clip_rect(ui.max_rect());
                        let title = format!("{} Commits Selected", md.count);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(title).font(font_heading()).strong(),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.allocate_ui_with_layout(
                    vec2(right_w, 24.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let range_short = format!(
                            "{}..{}",
                            &md.base[..6.min(md.base.len())],
                            &md.target[..6.min(md.target.len())]
                        );
                        let full_range = format!("{}..{}", md.base, md.target);
                        if codicon_button(ui, Codicon::GitCommit, &range_short)
                            .on_hover_text(format!("Copy commit range: {}", full_range))
                            .clicked()
                        {
                            requested_action = Some(InspectorAction::CopyHash(full_range));
                        }
                    },
                );
            });

            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!(
                        "Comparing changes across {} commits ({}..{})",
                        md.count,
                        &md.base[..7.min(md.base.len())],
                        &md.target[..7.min(md.target.len())]
                    ))
                    .font(font_small())
                    .color(COLOR_TEXT_MUTED),
                )
                .wrap(),
            );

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

                ui.allocate_ui_with_layout(
                    vec2(left_w, 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_clip_rect(ui.max_rect());
                        let label_text = if left_w < 100.0 {
                            format!("Files ({})", md.files.len())
                        } else {
                            format!("Changed Files ({})", md.files.len())
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(label_text).font(font_body()).strong(),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.allocate_ui_with_layout(
                    vec2(right_w, 24.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let is_tree = state.tree_mode;
                        if codicon_icon_toggle_button(
                            ui,
                            Codicon::ListTree,
                            14.0,
                            is_tree,
                            "Tree View",
                        )
                        .clicked()
                        {
                            state.tree_mode = true;
                        }
                        if codicon_icon_toggle_button(
                            ui,
                            Codicon::ListFlat,
                            14.0,
                            !is_tree,
                            "Flat View",
                        )
                        .clicked()
                        {
                            state.tree_mode = false;
                        }
                        if has_files {
                            if show_compact_diff {
                                if codicon_icon_button(
                                    ui,
                                    Codicon::DiffUnified,
                                    14.0,
                                    "View diff in center stage",
                                )
                                .clicked()
                                {
                                    if let Some(first) = md.files.first() {
                                        requested_action =
                                            Some(InspectorAction::SelectFile(first.clone()));
                                    }
                                }
                            } else {
                                if codicon_button(ui, Codicon::DiffUnified, "Diff")
                                    .on_hover_text("View diff in center stage")
                                    .clicked()
                                {
                                    if let Some(first) = md.files.first() {
                                        requested_action =
                                            Some(InspectorAction::SelectFile(first.clone()));
                                    }
                                }
                            }
                        }
                    },
                );
            });

            ui.add_space(4.0);

            let selected_path = state.selected_file.as_ref().map(|f| f.path.as_str());

            // Files display (takes full available vertical space in right inspector)
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if state.tree_mode {
                        let multi_key = (md.base.clone(), md.target.clone(), md.files.len());
                        if state.cached_multi_key.as_ref() != Some(&multi_key)
                            || state.cached_multi_tree.is_none()
                        {
                            state.cached_multi_tree = Some(TreeNode::build_tree(&md.files));
                            state.cached_multi_key = Some(multi_key);
                        }
                        if let Some(ref tree) = state.cached_multi_tree {
                            for node in tree.values() {
                                if let Some(file) = render_tree_node(ui, node, selected_path) {
                                    requested_action = Some(InspectorAction::SelectFile(file));
                                }
                            }
                        }
                    } else {
                        for file in &md.files {
                            let is_selected = selected_path == Some(&file.path);
                            let status_color = match file.status.as_str() {
                                "C" => Color32::from_rgb(100, 230, 222),
                                "A" => COLOR_SUCCESS,
                                "D" => COLOR_DANGER,
                                "M" => COLOR_WARNING,
                                "R" => COLOR_ACCENT_PURPLE,
                                _ => COLOR_TEXT_MUTED,
                            };

                            let (row_rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 20.0),
                                Sense::click(),
                            );
                            if is_selected {
                                paint_azzurrino_selection(ui.painter(), row_rect);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(2),
                                    COLOR_BG_HOVER,
                                );
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }

                            if resp.clicked() {
                                requested_action = Some(InspectorAction::SelectFile(file.clone()));
                            }

                            let s_rect = egui::Rect::from_min_size(
                                egui::pos2(row_rect.left() + 2.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            ui.painter().rect_filled(
                                s_rect,
                                CornerRadius::same(2),
                                status_color.linear_multiply(0.2),
                            );
                            ui.painter().rect_stroke(
                                s_rect,
                                CornerRadius::same(2),
                                Stroke::new(1.0, status_color),
                                egui::epaint::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                s_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                &file.status,
                                font_small(),
                                status_color,
                            );

                            let text_clip = ui.painter().with_clip_rect(egui::Rect::from_min_max(
                                egui::pos2(row_rect.left() + 24.0, row_rect.top()),
                                row_rect.max,
                            ));
                            let text_color = if is_selected {
                                Color32::WHITE
                            } else {
                                COLOR_TEXT_PRIMARY
                            };
                            text_clip.text(
                                egui::pos2(row_rect.left() + 24.0, row_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                &file.path,
                                font_small(),
                                text_color,
                            );

                            let f_path = file.path.clone();
                            resp.context_menu(|ui| {
                                if ui.button("Open in CtrlGit").clicked() {
                                    requested_action =
                                        Some(InspectorAction::SelectFile(file.clone()));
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
                let compact = avail_w < 300.0;
                let right_w = if compact {
                    if is_head { 48.0 } else { 24.0 }
                } else if is_head {
                    160.0
                } else {
                    75.0
                };
                let left_w = (avail_w - right_w - 4.0).max(10.0);

                ui.allocate_ui_with_layout(
                    vec2(left_w, 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_clip_rect(ui.max_rect());
                        let title = if left_w < 100.0 {
                            "Commit"
                        } else {
                            "Commit Details"
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(title).font(font_heading()).strong(),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.allocate_ui_with_layout(
                    vec2(right_w, 24.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if compact {
                            if codicon_icon_button(
                                ui,
                                Codicon::GitCommit,
                                14.0,
                                "Copy full commit SHA",
                            )
                            .clicked()
                            {
                                requested_action = Some(InspectorAction::CopyHash(d.hash.clone()));
                            }
                        } else {
                            let short_sha = &d.hash[..7.min(d.hash.len())];
                            if codicon_button(ui, Codicon::GitCommit, short_sha)
                                .on_hover_text("Copy full SHA")
                                .clicked()
                            {
                                requested_action = Some(InspectorAction::CopyHash(d.hash.clone()));
                            }
                        }

                        // Reword button if this is HEAD
                        if is_head {
                            if compact {
                                if codicon_icon_button(
                                    ui,
                                    Codicon::Edit,
                                    14.0,
                                    "Reword commit message",
                                )
                                .clicked()
                                {
                                    requested_action = Some(InspectorAction::RewordCommitPrompt {
                                        hash: d.hash.clone(),
                                        current_msg: d.subject.clone(),
                                    });
                                }
                            } else {
                                if codicon_button(ui, Codicon::Edit, "Reword")
                                    .on_hover_text("Edit commit message")
                                    .clicked()
                                {
                                    requested_action = Some(InspectorAction::RewordCommitPrompt {
                                        hash: d.hash.clone(),
                                        current_msg: d.subject.clone(),
                                    });
                                }
                            }
                        }
                    },
                );
            });

            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(&d.subject)
                        .font(font_body())
                        .strong()
                        .color(Color32::WHITE),
                )
                .wrap(),
            );

            if !d.body.trim().is_empty() {
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&d.body)
                            .font(font_small())
                            .color(COLOR_TEXT_MUTED),
                    )
                    .wrap(),
                );
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Author:")
                        .font(font_small())
                        .color(COLOR_TEXT_DIM),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("{} <{}>", d.author, d.email))
                            .font(font_small())
                            .color(COLOR_TEXT_PRIMARY),
                    )
                    .truncate(),
                );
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

                ui.allocate_ui_with_layout(
                    vec2(left_w, 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_clip_rect(ui.max_rect());
                        let label_text = if left_w < 100.0 {
                            format!("Files ({})", d.files.len())
                        } else {
                            format!("Changed Files ({})", d.files.len())
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(label_text).font(font_body()).strong(),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.allocate_ui_with_layout(
                    vec2(right_w, 24.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let is_tree = state.tree_mode;
                        if codicon_icon_toggle_button(
                            ui,
                            Codicon::ListTree,
                            14.0,
                            is_tree,
                            "Tree View",
                        )
                        .clicked()
                        {
                            state.tree_mode = true;
                        }
                        if codicon_icon_toggle_button(
                            ui,
                            Codicon::ListFlat,
                            14.0,
                            !is_tree,
                            "Flat View",
                        )
                        .clicked()
                        {
                            state.tree_mode = false;
                        }
                        if has_files {
                            if show_compact_diff {
                                if codicon_icon_button(
                                    ui,
                                    Codicon::DiffUnified,
                                    14.0,
                                    "View diff in center stage",
                                )
                                .clicked()
                                {
                                    if let Some(first) = d.files.first() {
                                        requested_action =
                                            Some(InspectorAction::SelectFile(first.clone()));
                                    }
                                }
                            } else {
                                if codicon_button(ui, Codicon::DiffUnified, "Diff")
                                    .on_hover_text("View diff in center stage")
                                    .clicked()
                                {
                                    if let Some(first) = d.files.first() {
                                        requested_action =
                                            Some(InspectorAction::SelectFile(first.clone()));
                                    }
                                }
                            }
                        }
                    },
                );
            });

            ui.add_space(4.0);

            let selected_path = state.selected_file.as_ref().map(|f| f.path.as_str());

            // Files display (takes full available vertical space in right inspector)
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if state.tree_mode {
                        if state.cached_commit_hash.as_deref() != Some(&d.hash)
                            || state.cached_commit_tree.is_none()
                        {
                            state.cached_commit_tree = Some(TreeNode::build_tree(&d.files));
                            state.cached_commit_hash = Some(d.hash.clone());
                        }
                        if let Some(ref tree) = state.cached_commit_tree {
                            for node in tree.values() {
                                if let Some(file) = render_tree_node(ui, node, selected_path) {
                                    requested_action = Some(InspectorAction::SelectFile(file));
                                }
                            }
                        }
                    } else {
                        for file in &d.files {
                            let is_selected = selected_path == Some(&file.path);
                            let status_color = match file.status.as_str() {
                                "C" => Color32::from_rgb(100, 230, 222),
                                "A" => COLOR_SUCCESS,
                                "D" => COLOR_DANGER,
                                "M" => COLOR_WARNING,
                                "R" => COLOR_ACCENT_PURPLE,
                                _ => COLOR_TEXT_MUTED,
                            };

                            let (row_rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 20.0),
                                Sense::click(),
                            );
                            if is_selected {
                                paint_azzurrino_selection(ui.painter(), row_rect);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(2),
                                    COLOR_BG_HOVER,
                                );
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }

                            if resp.clicked() {
                                requested_action = Some(InspectorAction::SelectFile(file.clone()));
                            }

                            let s_rect = egui::Rect::from_min_size(
                                egui::pos2(row_rect.left() + 2.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            ui.painter().rect_filled(
                                s_rect,
                                CornerRadius::same(2),
                                status_color.linear_multiply(0.2),
                            );
                            ui.painter().rect_stroke(
                                s_rect,
                                CornerRadius::same(2),
                                Stroke::new(1.0, status_color),
                                egui::epaint::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                s_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                &file.status,
                                font_small(),
                                status_color,
                            );

                            let text_clip = ui.painter().with_clip_rect(egui::Rect::from_min_max(
                                egui::pos2(row_rect.left() + 24.0, row_rect.top()),
                                row_rect.max,
                            ));
                            let text_color = if is_selected {
                                Color32::WHITE
                            } else {
                                COLOR_TEXT_PRIMARY
                            };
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
    } else if let Some(kind) = repo.operation.clone() {
        // A merge, rebase, cherry-pick or revert is in progress: its conflicts and how to finish it.
        requested_action = operation_panel::render_operation_panel(ui, state, repo, &kind);
    } else {
        // Working Directory / WIP changes mode (GitKraken-Style Right Toolbar)
        ui.vertical(|ui| {
            // Header Bar (GitKraken: "3 file changes on b-6" + view switcher)
            ui.horizontal(|ui| {
                let avail_w = ui.available_width();
                let is_compact = avail_w < 270.0;
                let right_w = if is_compact { 52.0 } else { 116.0 };
                let left_w = (avail_w - right_w - 4.0).max(10.0);

                let total_changes = repo.working.unstaged.len() + repo.working.staged.len();
                let branch_name = repo.branch.as_deref().unwrap_or("HEAD");

                ui.allocate_ui_with_layout(
                    vec2(left_w, 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_clip_rect(ui.max_rect());
                        let (badge_rect, _) =
                            ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        ui.painter().rect_filled(
                            badge_rect,
                            CornerRadius::same(3),
                            COLOR_ACCENT_PURPLE.linear_multiply(0.25),
                        );
                        ui.painter().rect_stroke(
                            badge_rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0, COLOR_ACCENT_PURPLE),
                            egui::epaint::StrokeKind::Inside,
                        );
                        paint_codicon(
                            ui.painter(),
                            badge_rect,
                            Codicon::DiffUnified,
                            COLOR_ACCENT_PURPLE,
                        );

                        let title_text = if left_w < 110.0 {
                            format!("{} changes", total_changes)
                        } else {
                            format!(
                                "{} file change{} on {}",
                                total_changes,
                                if total_changes == 1 { "" } else { "s" },
                                branch_name
                            )
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(title_text)
                                    .font(font_body())
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.allocate_ui_with_layout(
                    vec2(right_w, 24.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let is_tree = state.tree_mode;
                        if is_compact {
                            if codicon_icon_toggle_button(
                                ui,
                                Codicon::ListTree,
                                14.0,
                                is_tree,
                                "Tree View",
                            )
                            .clicked()
                            {
                                state.tree_mode = true;
                            }
                            if codicon_icon_toggle_button(
                                ui,
                                Codicon::ListFlat,
                                14.0,
                                !is_tree,
                                "Flat View",
                            )
                            .clicked()
                            {
                                state.tree_mode = false;
                            }
                        } else {
                            let tree_btn = ui.add(
                                egui::Button::new(
                                    egui::RichText::new("🌴 Tree").font(font_small()).color(
                                        if is_tree {
                                            COLOR_TEXT_BRIGHT
                                        } else {
                                            COLOR_TEXT_MUTED
                                        },
                                    ),
                                )
                                .fill(if is_tree {
                                    COLOR_BG_SELECTED
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(CornerRadius::same(3)),
                            );
                            if tree_btn.clicked() {
                                state.tree_mode = true;
                            }

                            let list_btn = ui.add(
                                egui::Button::new(
                                    egui::RichText::new("≡ Path").font(font_small()).color(
                                        if !is_tree {
                                            COLOR_TEXT_BRIGHT
                                        } else {
                                            COLOR_TEXT_MUTED
                                        },
                                    ),
                                )
                                .fill(if !is_tree {
                                    COLOR_BG_SELECTED
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(CornerRadius::same(3)),
                            );
                            if list_btn.clicked() {
                                state.tree_mode = false;
                            }
                        }
                    },
                );
            });

            ui.add_space(4.0);
            ui.separator();

            let selected_path = state.selected_file.as_ref().map(|f| f.path.as_str());

            // Reserve enough height for a readable summary and multi-line description.
            let commit_box_h = 184.0;
            let files_area_h = (ui.available_height() - commit_box_h - 10.0).max(60.0);

            // Files Scroll Area: UNSTAGED FIRST, STAGED SECOND (GitKraken Layout)
            egui::ScrollArea::vertical()
                .id_salt("inspector_wip_files_scroll")
                .auto_shrink([false, false])
                .max_height(files_area_h)
                .show(ui, |ui| {
                    if !repo.working.conflicts.is_empty() {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "▼ Conflicts ({})",
                                    repo.working.conflicts.len()
                                ))
                                .font(font_body())
                                .strong()
                                .color(Color32::from_rgb(100, 230, 222)),
                            );
                        });
                        for file in &repo.working.conflicts {
                            let is_selected = selected_path == Some(file.path.as_str());
                            let (row_rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 22.0),
                                Sense::click(),
                            );
                            if is_selected {
                                paint_azzurrino_selection(ui.painter(), row_rect);
                            } else if response.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(2),
                                    COLOR_BG_HOVER,
                                );
                            }
                            if response.clicked() || response.secondary_clicked() {
                                requested_action =
                                    Some(InspectorAction::SelectConflictFile(file.clone()));
                            }

                            let badge_rect = Rect::from_min_size(
                                pos2(row_rect.left() + 3.0, row_rect.center().y - 8.0),
                                vec2(18.0, 16.0),
                            );
                            let conflict_color = Color32::from_rgb(100, 230, 222);
                            ui.painter().rect_filled(
                                badge_rect,
                                CornerRadius::same(3),
                                conflict_color.linear_multiply(0.18),
                            );
                            ui.painter().rect_stroke(
                                badge_rect,
                                CornerRadius::same(3),
                                Stroke::new(1.0, conflict_color),
                                egui::epaint::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                badge_rect.center(),
                                Align2::CENTER_CENTER,
                                "C",
                                font_small(),
                                conflict_color,
                            );
                            let text_clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                pos2(row_rect.left() + 26.0, row_rect.top()),
                                row_rect.max,
                            ));
                            text_clip.text(
                                pos2(row_rect.left() + 26.0, row_rect.center().y),
                                Align2::LEFT_CENTER,
                                &file.path,
                                font_small(),
                                if is_selected {
                                    Color32::WHITE
                                } else {
                                    COLOR_TEXT_PRIMARY
                                },
                            );
                        }
                        ui.add_space(4.0);
                        ui.separator();
                    }

                    // Section 1: Unstaged Changes Header
                    ui.horizontal(|ui| {
                        let unstaged_count = repo.working.unstaged.len();
                        let avail_w = ui.available_width();

                        let unstaged_selected: Vec<String> = if unstaged_count > 0 {
                            repo.working
                                .unstaged
                                .iter()
                                .filter(|f| state.selected_files.contains(&f.path))
                                .map(|f| f.path.clone())
                                .collect()
                        } else {
                            Vec::new()
                        };
                        let has_multi_selection = unstaged_selected.len() > 1;

                        let is_narrow = avail_w < 270.0;
                        let is_medium = avail_w < 360.0;

                        let stage_all_label = if is_narrow { "+ All" } else { "Stage all" };
                        let discard_all_label = if is_narrow {
                            "✕ All"
                        } else if is_medium {
                            "Discard"
                        } else {
                            "Discard all"
                        };

                        let mut needed_right_w = 0.0;
                        if unstaged_count > 0 {
                            needed_right_w += stage_all_label.len() as f32 * 7.2 + 18.0;
                            needed_right_w += discard_all_label.len() as f32 * 7.2 + 18.0;
                            needed_right_w += 6.0;

                            if has_multi_selection {
                                let count_str = unstaged_selected.len().to_string();
                                if is_narrow {
                                    needed_right_w +=
                                        (count_str.len() as f32 + 3.0) * 7.2 * 2.0 + 32.0;
                                } else {
                                    needed_right_w += (count_str.len() as f32 + 8.0) * 7.2 + 16.0;
                                    needed_right_w += (count_str.len() as f32 + 10.0) * 7.2 + 16.0;
                                }
                                needed_right_w += 6.0;
                            }
                        }

                        let right_w = needed_right_w.min(avail_w - 70.0);
                        let left_w = (avail_w - right_w - 4.0).max(10.0);

                        ui.allocate_ui_with_layout(
                            vec2(left_w, 22.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                let title = if left_w < 90.0 {
                                    format!("▼ ({})", unstaged_count)
                                } else if left_w < 135.0 {
                                    format!("▼ Unstaged ({})", unstaged_count)
                                } else {
                                    format!("▼ Unstaged Files ({})", unstaged_count)
                                };
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(title)
                                            .font(font_body())
                                            .color(COLOR_WARNING)
                                            .strong(),
                                    )
                                    .truncate(),
                                );
                            },
                        );

                        if unstaged_count > 0 {
                            ui.allocate_ui_with_layout(
                                vec2(right_w, 22.0),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let all_unstaged: Vec<String> = repo
                                        .working
                                        .unstaged
                                        .iter()
                                        .map(|f| f.path.clone())
                                        .collect();

                                    let stage_all_btn = egui::Button::new(
                                        egui::RichText::new(stage_all_label)
                                            .font(font_small())
                                            .color(COLOR_SUCCESS)
                                            .strong(),
                                    )
                                    .fill(COLOR_SUCCESS.linear_multiply(0.12))
                                    .stroke(Stroke::new(1.0, COLOR_SUCCESS))
                                    .corner_radius(CornerRadius::same(3));

                                    if ui
                                        .add(stage_all_btn)
                                        .on_hover_text("Stage all unstaged files into index")
                                        .clicked()
                                    {
                                        requested_action =
                                            Some(InspectorAction::StageFiles(all_unstaged));
                                    }

                                    if ui
                                        .small_button(discard_all_label)
                                        .on_hover_text("Discard all working tree modifications")
                                        .clicked()
                                    {
                                        requested_action = Some(InspectorAction::DiscardAll);
                                    }

                                    if has_multi_selection {
                                        let disc_label = if is_narrow {
                                            format!("✕ ({})", unstaged_selected.len())
                                        } else {
                                            format!("Discard ({})", unstaged_selected.len())
                                        };
                                        if ui
                                            .small_button(disc_label)
                                            .on_hover_text("Discard selected files")
                                            .clicked()
                                        {
                                            requested_action = Some(InspectorAction::DiscardFiles(
                                                unstaged_selected.clone(),
                                            ));
                                        }

                                        let sel_label = if is_narrow {
                                            format!("+ ({})", unstaged_selected.len())
                                        } else {
                                            format!("Stage ({})", unstaged_selected.len())
                                        };
                                        if ui
                                            .small_button(sel_label)
                                            .on_hover_text("Stage selected files")
                                            .clicked()
                                        {
                                            requested_action = Some(InspectorAction::StageFiles(
                                                unstaged_selected,
                                            ));
                                        }
                                    }
                                },
                            );
                        }
                    });

                    ui.add_space(2.0);

                    if repo.working.unstaged.is_empty() {
                        ui.label(
                            egui::RichText::new("  (No unstaged changes)")
                                .font(font_small())
                                .color(COLOR_TEXT_DIM),
                        );
                    } else if state.tree_mode {
                        if state.cached_unstaged_len != repo.working.unstaged.len()
                            || state.cached_unstaged_tree.is_none()
                        {
                            state.cached_unstaged_tree =
                                Some(TreeNode::build_tree(&repo.working.unstaged));
                            state.cached_unstaged_len = repo.working.unstaged.len();
                        }
                        if let Some(ref tree) = state.cached_unstaged_tree {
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
                                if let Some(a) = act {
                                    requested_action = Some(a);
                                } else if let Some(f) = file {
                                    requested_action = Some(InspectorAction::SelectWorkingFile {
                                        file: f,
                                        is_staged: false,
                                    });
                                }
                            }
                        }
                    } else {
                        for file in &repo.working.unstaged {
                            let is_selected = state.selected_files.contains(&file.path)
                                || selected_path == Some(&file.path);
                            let (row_rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 20.0),
                                Sense::click(),
                            );
                            if is_selected {
                                paint_azzurrino_selection(ui.painter(), row_rect);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(2),
                                    COLOR_BG_HOVER,
                                );
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }

                            if resp.clicked() {
                                let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                                let is_shift = ui.input(|i| i.modifiers.shift);
                                if is_shift && state.last_clicked_file.is_some() {
                                    let anchor = state.last_clicked_file.as_ref().unwrap();
                                    let unstaged_paths: Vec<&str> = repo
                                        .working
                                        .unstaged
                                        .iter()
                                        .map(|f| f.path.as_str())
                                        .collect();
                                    if let (Some(a_idx), Some(c_idx)) = (
                                        unstaged_paths.iter().position(|p| *p == anchor),
                                        unstaged_paths
                                            .iter()
                                            .position(|p| *p == file.path.as_str()),
                                    ) {
                                        let (min, max) = (a_idx.min(c_idx), a_idx.max(c_idx));
                                        for idx in min..=max {
                                            state
                                                .selected_files
                                                .insert(unstaged_paths[idx].to_string());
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
                                requested_action = Some(InspectorAction::SelectWorkingFile {
                                    file: file.clone(),
                                    is_staged: false,
                                });
                            }

                            if resp.secondary_clicked()
                                && !state.selected_files.contains(&file.path)
                            {
                                state.selected_files.clear();
                                state.selected_files.insert(file.path.clone());
                                state.last_clicked_file = Some(file.path.clone());
                                requested_action = Some(InspectorAction::SelectWorkingFile {
                                    file: file.clone(),
                                    is_staged: false,
                                });
                            }

                            let f_path = file.path.clone();
                            let unstaged_selected: Vec<String> = repo
                                .working
                                .unstaged
                                .iter()
                                .filter(|f| state.selected_files.contains(&f.path))
                                .map(|f| f.path.clone())
                                .collect();
                            resp.context_menu(|ui| {
                                if unstaged_selected.len() > 1
                                    && state.selected_files.contains(&f_path)
                                {
                                    if ui
                                        .button(format!(
                                            "Stage {} Selected Files",
                                            unstaged_selected.len()
                                        ))
                                        .clicked()
                                    {
                                        requested_action = Some(InspectorAction::StageFiles(
                                            unstaged_selected.clone(),
                                        ));
                                        ui.close();
                                    }
                                    if ui
                                        .button(format!(
                                            "Discard Changes in {} Selected Files...",
                                            unstaged_selected.len()
                                        ))
                                        .clicked()
                                    {
                                        requested_action = Some(InspectorAction::DiscardFiles(
                                            unstaged_selected.clone(),
                                        ));
                                        ui.close();
                                    }
                                } else {
                                    if ui.button("Stage File").clicked() {
                                        requested_action =
                                            Some(InspectorAction::StageFiles(vec![f_path.clone()]));
                                        ui.close();
                                    }
                                    if ui.button("Discard Changes...").clicked() {
                                        requested_action =
                                            Some(InspectorAction::DiscardFiles(vec![
                                                f_path.clone(),
                                            ]));
                                        ui.close();
                                    }
                                }
                                ui.separator();
                                if ui.button("Copy File Path").clicked() {
                                    ui.ctx().copy_text(f_path.clone());
                                    ui.close();
                                }
                            });

                            // Clean GitKraken status indicator
                            let (status_symbol, status_color) = match file.status.as_str() {
                                "C" => ("C", Color32::from_rgb(100, 230, 222)),
                                "A" => ("+", COLOR_SUCCESS),
                                "D" => ("-", COLOR_DANGER),
                                "M" => ("●", COLOR_WARNING),
                                "R" => ("→", COLOR_ACCENT_PURPLE),
                                _ => ("•", COLOR_TEXT_MUTED),
                            };

                            let s_rect = Rect::from_min_size(
                                pos2(row_rect.left() + 4.0, row_rect.center().y - 8.0),
                                vec2(14.0, 16.0),
                            );
                            ui.painter().text(
                                s_rect.center(),
                                Align2::CENTER_CENTER,
                                status_symbol,
                                font_body(),
                                status_color,
                            );

                            // File path text
                            let text_clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                pos2(row_rect.left() + 22.0, row_rect.top()),
                                pos2(row_rect.right() - 44.0, row_rect.bottom()),
                            ));
                            text_clip.text(
                                pos2(row_rect.left() + 22.0, row_rect.center().y),
                                Align2::LEFT_CENTER,
                                &file.path,
                                font_small(),
                                if is_selected {
                                    Color32::WHITE
                                } else {
                                    COLOR_TEXT_PRIMARY
                                },
                            );

                            // Discard (✕) and Stage (+) buttons
                            let disc_rect = Rect::from_min_size(
                                pos2(row_rect.right() - 38.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            let disc_resp = ui.allocate_rect(disc_rect, Sense::click());
                            if disc_resp.hovered() {
                                ui.painter().rect_filled(
                                    disc_rect,
                                    CornerRadius::same(2),
                                    COLOR_BG_ACTIVE,
                                );
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            paint_codicon(ui.painter(), disc_rect, Codicon::Discard, COLOR_DANGER);
                            if disc_resp.clicked() {
                                requested_action =
                                    Some(InspectorAction::DiscardFiles(vec![file.path.clone()]));
                            }

                            let plus_rect = Rect::from_min_size(
                                pos2(row_rect.right() - 18.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            let plus_resp = ui.allocate_rect(plus_rect, Sense::click());
                            if plus_resp.hovered() {
                                ui.painter().rect_filled(
                                    plus_rect,
                                    CornerRadius::same(2),
                                    COLOR_BG_ACTIVE,
                                );
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            paint_codicon(ui.painter(), plus_rect, Codicon::Plus, COLOR_SUCCESS);
                            if plus_resp.clicked() {
                                requested_action =
                                    Some(InspectorAction::StageFiles(vec![file.path.clone()]));
                            }
                        }
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(4.0);

                    // Section 2: Staged Changes Header
                    ui.horizontal(|ui| {
                        let staged_count = repo.working.staged.len();
                        let avail_w = ui.available_width();

                        let staged_selected: Vec<String> = if staged_count > 0 {
                            repo.working
                                .staged
                                .iter()
                                .filter(|f| state.selected_files.contains(&f.path))
                                .map(|f| f.path.clone())
                                .collect()
                        } else {
                            Vec::new()
                        };
                        let has_multi_selection = staged_selected.len() > 1;

                        let is_narrow = avail_w < 270.0;
                        let unstage_all_label = if is_narrow { "- All" } else { "Unstage all" };

                        let mut needed_staged_right_w = 0.0;
                        if staged_count > 0 {
                            needed_staged_right_w += unstage_all_label.len() as f32 * 7.2 + 18.0;
                            if has_multi_selection {
                                let count_str = staged_selected.len().to_string();
                                let sel_str_len = if is_narrow {
                                    count_str.len() + 3
                                } else {
                                    count_str.len() + 10
                                };
                                needed_staged_right_w += sel_str_len as f32 * 7.2 + 18.0;
                                needed_staged_right_w += 6.0;
                            }
                        }

                        let right_w = needed_staged_right_w.min(avail_w - 70.0);
                        let left_w = (avail_w - right_w - 4.0).max(10.0);

                        ui.allocate_ui_with_layout(
                            vec2(left_w, 22.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                let title = if left_w < 90.0 {
                                    format!("▼ ({})", staged_count)
                                } else if left_w < 135.0 {
                                    format!("▼ Staged ({})", staged_count)
                                } else {
                                    format!("▼ Staged Files ({})", staged_count)
                                };
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(title)
                                            .font(font_body())
                                            .color(COLOR_SUCCESS)
                                            .strong(),
                                    )
                                    .truncate(),
                                );
                            },
                        );

                        if staged_count > 0 {
                            ui.allocate_ui_with_layout(
                                vec2(right_w, 22.0),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let all_staged: Vec<String> = repo
                                        .working
                                        .staged
                                        .iter()
                                        .map(|f| f.path.clone())
                                        .collect();

                                    let unstage_all_btn = egui::Button::new(
                                        egui::RichText::new(unstage_all_label)
                                            .font(font_small())
                                            .color(COLOR_DANGER)
                                            .strong(),
                                    )
                                    .fill(COLOR_DANGER.linear_multiply(0.12))
                                    .stroke(Stroke::new(1.0, COLOR_DANGER))
                                    .corner_radius(CornerRadius::same(3));

                                    if ui
                                        .add(unstage_all_btn)
                                        .on_hover_text("Unstage all staged files")
                                        .clicked()
                                    {
                                        requested_action =
                                            Some(InspectorAction::UnstageFiles(all_staged));
                                    }

                                    if has_multi_selection {
                                        let sel_label = if is_narrow {
                                            format!("Sel ({})", staged_selected.len())
                                        } else {
                                            format!("Unstage ({})", staged_selected.len())
                                        };
                                        if ui
                                            .small_button(sel_label)
                                            .on_hover_text("Unstage selected files")
                                            .clicked()
                                        {
                                            requested_action = Some(InspectorAction::UnstageFiles(
                                                staged_selected,
                                            ));
                                        }
                                    }
                                },
                            );
                        }
                    });

                    ui.add_space(2.0);

                    if repo.working.staged.is_empty() {
                        ui.label(
                            egui::RichText::new("  (No staged changes)")
                                .font(font_small())
                                .color(COLOR_TEXT_DIM),
                        );
                    } else if state.tree_mode {
                        if state.cached_staged_len != repo.working.staged.len()
                            || state.cached_staged_tree.is_none()
                        {
                            state.cached_staged_tree =
                                Some(TreeNode::build_tree(&repo.working.staged));
                            state.cached_staged_len = repo.working.staged.len();
                        }
                        if let Some(ref tree) = state.cached_staged_tree {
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
                                if let Some(a) = act {
                                    requested_action = Some(a);
                                } else if let Some(f) = file {
                                    requested_action = Some(InspectorAction::SelectWorkingFile {
                                        file: f,
                                        is_staged: true,
                                    });
                                }
                            }
                        }
                    } else {
                        for file in &repo.working.staged {
                            let is_selected = state.selected_files.contains(&file.path)
                                || selected_path == Some(&file.path);
                            let (row_rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 20.0),
                                Sense::click(),
                            );
                            if is_selected {
                                paint_azzurrino_selection(ui.painter(), row_rect);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::same(2),
                                    COLOR_BG_HOVER,
                                );
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }

                            if resp.clicked() {
                                let is_ctrl = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
                                let is_shift = ui.input(|i| i.modifiers.shift);
                                if is_shift && state.last_clicked_file.is_some() {
                                    let anchor = state.last_clicked_file.as_ref().unwrap();
                                    let staged_paths: Vec<&str> = repo
                                        .working
                                        .staged
                                        .iter()
                                        .map(|f| f.path.as_str())
                                        .collect();
                                    if let (Some(a_idx), Some(c_idx)) = (
                                        staged_paths.iter().position(|p| *p == anchor),
                                        staged_paths.iter().position(|p| *p == file.path.as_str()),
                                    ) {
                                        let (min, max) = (a_idx.min(c_idx), a_idx.max(c_idx));
                                        for idx in min..=max {
                                            state
                                                .selected_files
                                                .insert(staged_paths[idx].to_string());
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
                                requested_action = Some(InspectorAction::SelectWorkingFile {
                                    file: file.clone(),
                                    is_staged: true,
                                });
                            }

                            if resp.secondary_clicked()
                                && !state.selected_files.contains(&file.path)
                            {
                                state.selected_files.clear();
                                state.selected_files.insert(file.path.clone());
                                state.last_clicked_file = Some(file.path.clone());
                                requested_action = Some(InspectorAction::SelectWorkingFile {
                                    file: file.clone(),
                                    is_staged: true,
                                });
                            }

                            let f_path = file.path.clone();
                            let staged_selected: Vec<String> = repo
                                .working
                                .staged
                                .iter()
                                .filter(|f| state.selected_files.contains(&f.path))
                                .map(|f| f.path.clone())
                                .collect();
                            resp.context_menu(|ui| {
                                if staged_selected.len() > 1
                                    && state.selected_files.contains(&f_path)
                                {
                                    if ui
                                        .button(format!(
                                            "Unstage {} Selected Files",
                                            staged_selected.len()
                                        ))
                                        .clicked()
                                    {
                                        requested_action = Some(InspectorAction::UnstageFiles(
                                            staged_selected.clone(),
                                        ));
                                        ui.close();
                                    }
                                } else {
                                    if ui.button("Unstage File").clicked() {
                                        requested_action =
                                            Some(InspectorAction::UnstageFiles(vec![
                                                f_path.clone(),
                                            ]));
                                        ui.close();
                                    }
                                }
                                if ui.button("Copy File Path").clicked() {
                                    ui.ctx().copy_text(f_path.clone());
                                    ui.close();
                                }
                            });

                            // Clean GitKraken status indicator
                            let (status_symbol, status_color) = match file.status.as_str() {
                                "C" => ("C", Color32::from_rgb(100, 230, 222)),
                                "A" => ("+", COLOR_SUCCESS),
                                "D" => ("-", COLOR_DANGER),
                                "M" => ("●", COLOR_WARNING),
                                "R" => ("→", COLOR_ACCENT_PURPLE),
                                _ => ("•", COLOR_TEXT_MUTED),
                            };

                            let s_rect = Rect::from_min_size(
                                pos2(row_rect.left() + 4.0, row_rect.center().y - 8.0),
                                vec2(14.0, 16.0),
                            );
                            ui.painter().text(
                                s_rect.center(),
                                Align2::CENTER_CENTER,
                                status_symbol,
                                font_body(),
                                status_color,
                            );

                            // File path text
                            let text_clip = ui.painter().with_clip_rect(Rect::from_min_max(
                                pos2(row_rect.left() + 22.0, row_rect.top()),
                                pos2(row_rect.right() - 24.0, row_rect.bottom()),
                            ));
                            text_clip.text(
                                pos2(row_rect.left() + 22.0, row_rect.center().y),
                                Align2::LEFT_CENTER,
                                &file.path,
                                font_small(),
                                if is_selected {
                                    Color32::WHITE
                                } else {
                                    COLOR_TEXT_PRIMARY
                                },
                            );

                            // Unstage button (-)
                            let btn_rect = Rect::from_min_size(
                                pos2(row_rect.right() - 20.0, row_rect.center().y - 8.0),
                                vec2(16.0, 16.0),
                            );
                            let btn_resp = ui.allocate_rect(btn_rect, Sense::click());
                            if btn_resp.hovered() {
                                ui.painter().rect_filled(
                                    btn_rect,
                                    CornerRadius::same(2),
                                    COLOR_BG_ACTIVE,
                                );
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            paint_codicon(ui.painter(), btn_rect, Codicon::Minus, COLOR_TEXT_MUTED);
                            if btn_resp.clicked() {
                                requested_action =
                                    Some(InspectorAction::UnstageFiles(vec![file.path.clone()]));
                            }
                        }
                    }
                });

            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);

            // Pinned Bottom Commit Box (GitKraken Commit Panel Action Area)
            ui.vertical(|commit_ui| {
                let staged_count = repo.working.staged.len();
                let can_commit =
                    !state.commit_message.trim().is_empty() && (staged_count > 0 || state.amend);

                let full_msg = if state.commit_description.trim().is_empty() {
                    state.commit_message.trim().to_string()
                } else {
                    format!(
                        "{}\n\n{}",
                        state.commit_message.trim(),
                        state.commit_description.trim()
                    )
                };

                // Ctrl+Enter to commit shortcut
                if commit_ui.input(|i| {
                    (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Enter)
                }) && can_commit
                {
                    requested_action = Some(InspectorAction::Commit {
                        message: full_msg.clone(),
                        amend: state.amend,
                    });
                    state.commit_message.clear();
                    state.commit_description.clear();
                }

                // Header row: Commit Message + Amend checkbox
                commit_ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Commit Message")
                            .font(font_body())
                            .strong()
                            .color(COLOR_TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.checkbox(&mut state.amend, "Amend");
                    });
                });

                commit_ui.add_space(2.0);

                // Summary input
                commit_ui.add_sized(
                    vec2(commit_ui.available_width(), 30.0),
                    egui::TextEdit::singleline(&mut state.commit_message)
                        .hint_text("Summary (Ctrl+Enter to commit)"),
                );

                commit_ui.add_space(3.0);

                // Description input
                commit_ui.add(
                    egui::TextEdit::multiline(&mut state.commit_description)
                        .desired_rows(4)
                        .desired_width(commit_ui.available_width())
                        .hint_text("Description"),
                );

                commit_ui.add_space(6.0);

                // GitKraken Full-Width Commit Button
                let btn_text = if !can_commit {
                    "Type a message to commit".to_string()
                } else if state.amend {
                    "Amend Last Commit".to_string()
                } else {
                    format!(
                        "Commit changes to {} file{}",
                        staged_count,
                        if staged_count == 1 { "" } else { "s" }
                    )
                };

                let commit_btn = egui::Button::new(
                    egui::RichText::new(btn_text)
                        .font(font_body())
                        .strong()
                        .color(if can_commit {
                            Color32::WHITE
                        } else {
                            COLOR_TEXT_MUTED
                        }),
                )
                .fill(if can_commit {
                    Color32::from_rgb(35, 134, 54)
                } else {
                    COLOR_BG_TERTIARY
                })
                .stroke(if can_commit {
                    Stroke::new(1.0, Color32::from_rgb(46, 160, 67))
                } else {
                    Stroke::new(1.0, COLOR_BORDER)
                })
                .corner_radius(CornerRadius::same(4))
                .min_size(vec2(commit_ui.available_width(), 32.0));

                if commit_ui.add_enabled(can_commit, commit_btn).clicked() {
                    requested_action = Some(InspectorAction::Commit {
                        message: full_msg,
                        amend: state.amend,
                    });
                    state.commit_message.clear();
                    state.commit_description.clear();
                }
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

    #[test]
    fn test_wip_rendering_layout() {
        let ctx = egui::Context::default();
        let mut state = InspectorState::default();
        let mut repo = RepoState::default();
        for i in 0..30 {
            repo.working.unstaged.push(FileChange {
                path: format!("file_{}.rs", i),
                status: "M".to_string(),
                old_path: None,
            });
        }

        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_height(800.0);
            let act = render_inspector(ui, &mut state, &repo, None, None);
            assert!(act.is_none());
        });
        output.textures_delta.clear();
    }
}
