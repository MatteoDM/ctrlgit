//! The right panel while a merge, rebase, cherry-pick or revert is in progress: what is being
//! merged, the files still in conflict and those already resolved, the commit message, and the
//! buttons that finish or abort the operation.

use crate::icons::*;
use crate::inspector::panel_kit::*;
use crate::inspector::{InspectorAction, InspectorState};
use crate::theme::*;
use ctrlgit_core::types::{FileChange, RepoState};
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};

const CONFLICT_COLOR: Color32 = Color32::from_rgb(100, 230, 222);

/// Title, subtitle and the label of the finishing button for `kind`.
pub fn operation_texts(repo: &RepoState, kind: &str) -> (String, String, String) {
    let detail = repo.operation_detail.as_ref();
    let source = detail.map(|d| d.source.as_str()).unwrap_or("?");
    let target = detail.map(|d| d.target.as_str()).unwrap_or("?");
    match kind {
        "merge" => (
            "Merge Conflicts".to_string(),
            format!("Merging {source} into {target}"),
            "Commit and Merge".to_string(),
        ),
        "rebase" => (
            "Rebase Conflicts".to_string(),
            format!("Rebasing {source} onto {target}"),
            "Continue Rebase".to_string(),
        ),
        "revert" => (
            "Revert Conflicts".to_string(),
            format!("Reverting {source} on {target}"),
            "Continue Revert".to_string(),
        ),
        _ => (
            "Cherry-pick Conflicts".to_string(),
            format!("Picking {source} onto {target}"),
            "Continue Cherry-pick".to_string(),
        ),
    }
}

/// One file row: badge, path, selection highlight. Returns the row's response.
fn file_row(ui: &mut Ui, file: &FileChange, badge: &str, color: Color32, selected: bool) -> egui::Response {
    let (row, response) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
    if selected {
        paint_azzurrino_selection(ui.painter(), row);
    } else if response.hovered() {
        ui.painter().rect_filled(row, CornerRadius::same(2), COLOR_BG_HOVER);
    }
    let badge_rect = Rect::from_min_size(pos2(row.left() + 3.0, row.center().y - 8.0), vec2(18.0, 16.0));
    ui.painter().rect_filled(badge_rect, CornerRadius::same(3), color.linear_multiply(0.18));
    ui.painter().rect_stroke(
        badge_rect,
        CornerRadius::same(3),
        Stroke::new(1.0, color),
        egui::epaint::StrokeKind::Inside,
    );
    ui.painter().text(badge_rect.center(), Align2::CENTER_CENTER, badge, font_small(), color);
    let clipped = ui.painter().with_clip_rect(Rect::from_min_max(pos2(row.left() + 26.0, row.top()), row.max));
    crate::fit::paint_elided_clipped(
        &clipped,
        pos2(row.left() + 26.0, row.center().y),
        &file.path,
        font_small(),
        if selected { Color32::WHITE } else { COLOR_TEXT_PRIMARY },
    );
    accessible(response, egui::Role::Button, Some(selected), &format!("{badge} {}", file.path))
        .on_hover_text(&file.path)
}

pub fn render_operation_panel(
    ui: &mut Ui,
    state: &mut InspectorState,
    repo: &RepoState,
    kind: &str,
) -> Option<InspectorAction> {
    let mut action = None;
    let (title, subtitle, finish_label) = operation_texts(repo, kind);
    let conflicts = &repo.working.conflicts;
    let selected_path = state.selected_file.as_ref().map(|f| f.path.clone());

    // The message git prepared, kept while the same operation is shown so edits survive refreshes.
    let message_key = repo
        .operation_detail
        .as_ref()
        .map(|d| format!("{}:{}:{}:{}", d.kind, d.source, d.target, d.commit.as_deref().unwrap_or("")))
        .unwrap_or_else(|| kind.to_string());
    if state.operation_message_key.as_deref() != Some(message_key.as_str()) {
        state.operation_message_key = Some(message_key);
        let message = repo
            .operation_detail
            .as_ref()
            .and_then(|d| d.message.clone())
            .unwrap_or_default();
        (state.operation_summary, state.operation_description) = split_message(&message);
    }

    // Header: warning, title, what is being merged.
    ui.horizontal(|ui| {
        let (icon, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
        paint_codicon(ui.painter(), icon, Codicon::Warning, COLOR_WARNING);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(&title).font(font_heading()).strong());
            ui.add(
                egui::Label::new(egui::RichText::new(&subtitle).font(font_small()).color(COLOR_TEXT_DIM))
                    .truncate(),
            )
            .on_hover_text(&subtitle);
        });
    });
    ui.add_space(4.0);
    ui.separator();

    // The finishing area sits in its own bottom panel, so it always gets its height and the
    // file lists take what is left.
    egui::Panel::bottom("operation_panel_actions")
        .frame(egui::Frame::NONE.inner_margin(egui::Margin { top: 6, bottom: 4, ..Default::default() }))
        .show_separator_line(true)
        .show(ui, |ui| {
            // Merges get a new commit; a rebase, cherry-pick or revert stop replays a commit whose
            // message can be edited here before continuing.
            let replayed = repo.operation_detail.as_ref().and_then(|d| d.commit.clone());
            let heading = match (kind, &replayed) {
                ("merge", _) | (_, None) => "Commit Message".to_string(),
                (_, Some(commit)) => format!("Message of commit {commit}"),
            };
            ui.label(egui::RichText::new(heading).font(font_body()).strong().color(COLOR_TEXT_PRIMARY))
                .on_hover_text(if kind == "merge" {
                    "Message of the merge commit"
                } else {
                    "Message of the commit being replayed; edit it before continuing"
                });
            ui.add_space(2.0);
            message_editor(
                ui,
                "operation_commit_message",
                &mut state.operation_summary,
                &mut state.operation_description,
                if kind == "merge" { "Merge commit summary" } else { "Commit summary" },
            );
            ui.add_space(6.0);
            let spacing = ui.spacing().item_spacing.x;
            let half = ((ui.available_width() - spacing) / 2.0).max(60.0);
            ui.horizontal(|ui| {
                let can_finish = conflicts.is_empty() && !state.operation_summary.trim().is_empty();
                let finish = primary_button(ui, &finish_label, can_finish, half).on_disabled_hover_text(
                    if conflicts.is_empty() {
                        "Write a commit summary first"
                    } else {
                        "Resolve every conflicted file first"
                    },
                );
                if finish.clicked() {
                    let message = Some(full_message(&state.operation_summary, &state.operation_description));
                    action = Some(InspectorAction::ContinueOperation {
                        kind: kind.to_string(),
                        message,
                    });
                }
                let abort_label = format!("Abort {}", title.split(' ').next().unwrap_or("Operation"));
                if danger_button(ui, &abort_label, half)
                    .on_hover_text("Stop and return to the state before it started")
                    .clicked()
                {
                    action = Some(InspectorAction::AbortOperation(kind.to_string()));
                }
            });
        });

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("operation_panel_files")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    section_header(ui, "Conflicted Files", conflicts.len(), CONFLICT_COLOR, |ui| {
                        let mark_all = section_button(ui, "Mark all resolved", COLOR_WARNING, !conflicts.is_empty())
                            .on_hover_text("Stage every conflicted file as it is now on disk (after resolving it in another tool)");
                        if mark_all.clicked() {
                            action = Some(InspectorAction::MarkResolved(
                                conflicts.iter().map(|file| file.path.clone()).collect(),
                            ));
                        }
                    });
                    if conflicts.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("✓ All conflicts resolved. {finish_label} to finish."))
                                .font(font_small())
                                .color(COLOR_SUCCESS),
                        );
                    }
                    for file in conflicts {
                        let selected = selected_path.as_deref() == Some(file.path.as_str());
                        let response = file_row(ui, file, "C", CONFLICT_COLOR, selected);
                        if response.clicked() {
                            action = Some(InspectorAction::SelectConflictFile(file.clone()));
                        }
                        response.context_menu(|ui| {
                            if ui.button("Open in merge tool").clicked() {
                                action = Some(InspectorAction::SelectConflictFile(file.clone()));
                                ui.close();
                            }
                            if ui
                                .button("Mark resolved")
                                .on_hover_text("Stage the file as it is now on disk")
                                .clicked()
                            {
                                action = Some(InspectorAction::MarkResolved(vec![file.path.clone()]));
                                ui.close();
                            }
                        });
                    }

                    ui.add_space(8.0);
                    section_header(ui, "Resolved Files", repo.working.staged.len(), COLOR_SUCCESS, |_| {});
                    if repo.working.staged.is_empty() {
                        ui.label(egui::RichText::new("(none yet)").font(font_small()).color(COLOR_TEXT_DIM));
                    }
                    for file in &repo.working.staged {
                        let selected = selected_path.as_deref() == Some(file.path.as_str()) && state.is_staged;
                        if file_row(ui, file, &file.status, COLOR_SUCCESS, selected).clicked() {
                            action = Some(InspectorAction::SelectWorkingFile {
                                file: file.clone(),
                                is_staged: true,
                            });
                        }
                    }

                    if !repo.working.unstaged.is_empty() {
                        ui.add_space(8.0);
                        section_header(ui, "Unstaged Files", repo.working.unstaged.len(), COLOR_WARNING, |ui| {
                            if section_button(ui, "Stage all", COLOR_SUCCESS, true)
                                .on_hover_text("Stage these changes so they are part of the result")
                                .clicked()
                            {
                                action = Some(InspectorAction::StageFiles(
                                    repo.working.unstaged.iter().map(|file| file.path.clone()).collect(),
                                ));
                            }
                        });
                        for file in &repo.working.unstaged {
                            let selected = selected_path.as_deref() == Some(file.path.as_str()) && !state.is_staged;
                            if file_row(ui, file, &file.status, COLOR_WARNING, selected).clicked() {
                                action = Some(InspectorAction::SelectWorkingFile {
                                    file: file.clone(),
                                    is_staged: false,
                                });
                            }
                        }
                    }
                });
        });
    action
}
