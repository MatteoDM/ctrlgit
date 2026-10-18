use egui::{pos2, vec2, Align2, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui};
use gitardo_core::types::RepoState;
use crate::icons::*;
use crate::theme::*;

pub enum SidebarAction {
    SelectCommit(String),
    CheckoutBranch(String),
    DeleteBranch(String),
    RenameBranchPrompt(String),
    CreateBranchPrompt(String),
    CreateTagPrompt(String),
    SoloBranch(String),
    MergeBranch(String),
    RebaseOnto(String),
    PullBranch,
    PushBranch,
    CopyBranchName(String),
    DeleteRemoteBranch(String),
    CheckoutTag(String),
    DeleteTag(String),
    PushTag(String),
    CopyTagName(String),
    UpdateSubmodule { path: String, recursive: bool },
    OpenSubmodule(String),
    OpenParentRepo(String),
    RevealPath(String),
    TerminalPath(String),
    ApplyStash(String),
    PopStash(String),
    DropStash(String),
}

pub struct SidebarState {
    pub filter: String,
    pub branches_open: bool,
    pub remotes_open: bool,
    pub tags_open: bool,
    pub submodules_open: bool,
    pub stashes_open: bool,
}

impl Default for SidebarState {
    fn default() -> Self {
        Self {
            filter: String::new(),
            branches_open: true,
            remotes_open: true,
            tags_open: false,
            submodules_open: true,
            stashes_open: false,
        }
    }
}

pub fn render_sidebar(
    ui: &mut Ui,
    state: &mut SidebarState,
    repo: &RepoState,
) -> Option<SidebarAction> {
    let mut requested_action = None;

    ui.add_space(4.0);

    // Repository header
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(&repo.name).font(font_heading()).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(ref parent) = repo.parent_repo {
                if ui.button("↖ Main Repo").on_hover_text("Return to superproject").clicked() {
                    requested_action = Some(SidebarAction::OpenParentRepo(parent.root.clone()));
                }
            }
        });
    });

    ui.add_space(6.0);

    // Search filter
    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        paint_codicon(ui.painter(), icon_rect, Codicon::Search, COLOR_TEXT_MUTED);
        ui.text_edit_singleline(&mut state.filter);
    });

    ui.add_space(6.0);
    ui.separator();

    let filter_lower = state.filter.to_lowercase();

    egui::ScrollArea::vertical().show(ui, |ui| {
        // Active Branch summary
        if let Some(ref active) = repo.branch {
            ui.add_space(4.0);
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    paint_codicon(ui.painter(), icon_rect, Codicon::GitBranch, COLOR_ACCENT_GREEN);
                    ui.label(egui::RichText::new("Active:").font(font_small()).color(COLOR_TEXT_DIM));
                    ui.label(egui::RichText::new(active).font(font_body()).color(COLOR_ACCENT_GREEN).strong());
                });
            });
            ui.add_space(4.0);
        }

        // Local Branches
        egui::CollapsingHeader::new(
            egui::RichText::new(format!("Branches ({})", repo.branches.len()))
                .font(font_body())
                .strong(),
        )
        .default_open(state.branches_open)
        .show(ui, |ui| {
            for b in &repo.branches {
                if !filter_lower.is_empty() && !b.name.to_lowercase().contains(&filter_lower) {
                    continue;
                }

                let is_current = b.current;
                let text_color = if is_current { COLOR_ACCENT_GREEN } else { COLOR_TEXT_PRIMARY };
                let branch_name = b.name.clone();
                let current_branch = repo.branch.clone();

                let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }

                if resp.clicked() {
                    requested_action = Some(SidebarAction::SelectCommit(b.hash.clone()));
                }

                if resp.double_clicked() && !is_current {
                    requested_action = Some(SidebarAction::CheckoutBranch(branch_name.clone()));
                }

                // Render row content
                let painter = ui.painter();
                let icon_rect = Rect::from_min_size(
                    pos2(row_rect.left() + 4.0, row_rect.center().y - 7.0),
                    vec2(14.0, 14.0),
                );
                if is_current {
                    paint_codicon(painter, icon_rect, Codicon::Check, COLOR_ACCENT_GREEN);
                } else {
                    paint_codicon(painter, icon_rect, Codicon::GitBranch, COLOR_TEXT_MUTED);
                }

                let text_x = row_rect.left() + 24.0;
                let mut text_max_x = row_rect.right() - 8.0;

                // Upstream status indicator
                if let Some(ref up) = b.upstream {
                    if up.ahead > 0 || up.behind > 0 {
                        let status_str = format!("↑{} ↓{}", up.ahead, up.behind);
                        let up_w = status_str.len() as f32 * 7.0;
                        text_max_x -= up_w + 4.0;
                        painter.text(
                            pos2(row_rect.right() - 4.0, row_rect.center().y),
                            Align2::RIGHT_CENTER,
                            &status_str,
                            font_small(),
                            COLOR_ACCENT_YELLOW,
                        );
                    }
                }

                let text_clip = painter.with_clip_rect(Rect::from_min_max(
                    pos2(text_x, row_rect.top()),
                    pos2(text_max_x, row_rect.bottom()),
                ));
                text_clip.text(
                    pos2(text_x, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    &branch_name,
                    font_body(),
                    text_color,
                );

                // Context Menu on ENTIRE row
                resp.context_menu(|ui| {
                    ui.set_min_width(220.0);
                    if is_current {
                        if ui.button("⬇ Pull (fast-forward)").clicked() {
                            requested_action = Some(SidebarAction::PullBranch);
                            ui.close();
                        }
                        if ui.button("⬆ Push to Remote").clicked() {
                            requested_action = Some(SidebarAction::PushBranch);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("+ Create Branch Here...").clicked() {
                            requested_action = Some(SidebarAction::CreateBranchPrompt(branch_name.clone()));
                            ui.close();
                        }
                        if ui.button("🏷 Create Tag Here...").clicked() {
                            requested_action = Some(SidebarAction::CreateTagPrompt(branch_name.clone()));
                            ui.close();
                        }
                        if ui.button("🎯 Solo this Branch in Graph").clicked() {
                            requested_action = Some(SidebarAction::SoloBranch(branch_name.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("✏ Rename Branch...").clicked() {
                            requested_action = Some(SidebarAction::RenameBranchPrompt(branch_name.clone()));
                            ui.close();
                        }
                        if ui.button("📋 Copy Branch Name").clicked() {
                            requested_action = Some(SidebarAction::CopyBranchName(branch_name.clone()));
                            ui.close();
                        }
                    } else {
                        if ui.button("✓ Checkout Branch").clicked() {
                            requested_action = Some(SidebarAction::CheckoutBranch(branch_name.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if let Some(ref current) = current_branch {
                            if ui.button(format!("Merge '{}' into '{}'", branch_name, current)).clicked() {
                                requested_action = Some(SidebarAction::MergeBranch(branch_name.clone()));
                                ui.close();
                            }
                            if ui.button(format!("Rebase '{}' onto '{}'", current, branch_name)).clicked() {
                                requested_action = Some(SidebarAction::RebaseOnto(branch_name.clone()));
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button("+ Create Branch Here...").clicked() {
                            requested_action = Some(SidebarAction::CreateBranchPrompt(branch_name.clone()));
                            ui.close();
                        }
                        if ui.button("🏷 Create Tag Here...").clicked() {
                            requested_action = Some(SidebarAction::CreateTagPrompt(branch_name.clone()));
                            ui.close();
                        }
                        if ui.button("🎯 Solo this Branch in Graph").clicked() {
                            requested_action = Some(SidebarAction::SoloBranch(branch_name.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("✏ Rename Branch...").clicked() {
                            requested_action = Some(SidebarAction::RenameBranchPrompt(branch_name.clone()));
                            ui.close();
                        }
                        if ui.button("🗑 Delete Branch").clicked() {
                            requested_action = Some(SidebarAction::DeleteBranch(branch_name.clone()));
                            ui.close();
                        }
                        if ui.button("📋 Copy Branch Name").clicked() {
                            requested_action = Some(SidebarAction::CopyBranchName(branch_name.clone()));
                            ui.close();
                        }
                    }
                });
            }
        });

        ui.add_space(6.0);

        // Remote Branches
        if !repo.remote_branches.is_empty() {
            egui::CollapsingHeader::new(
                egui::RichText::new(format!("Remotes ({})", repo.remote_branches.len()))
                    .font(font_body())
                    .strong(),
            )
            .default_open(state.remotes_open)
            .show(ui, |ui| {
                for rb in &repo.remote_branches {
                    if !filter_lower.is_empty() && !rb.name.to_lowercase().contains(&filter_lower) {
                        continue;
                    }

                    let rb_name = rb.name.clone();
                    let current_branch = repo.branch.clone();

                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if resp.clicked() {
                        requested_action = Some(SidebarAction::SelectCommit(rb.hash.clone()));
                    }

                    if resp.double_clicked() {
                        requested_action = Some(SidebarAction::CheckoutBranch(rb_name.clone()));
                    }

                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0, row_rect.center().y - 7.0),
                        vec2(14.0, 14.0),
                    );
                    paint_codicon(painter, icon_rect, Codicon::Cloud, COLOR_TEXT_MUTED);

                    let text_clip = painter.with_clip_rect(Rect::from_min_max(
                        pos2(row_rect.left() + 24.0, row_rect.top()),
                        pos2(row_rect.right() - 8.0, row_rect.bottom()),
                    ));
                    text_clip.text(
                        pos2(row_rect.left() + 24.0, row_rect.center().y),
                        Align2::LEFT_CENTER,
                        &rb_name,
                        font_small(),
                        COLOR_TEXT_MUTED,
                    );

                    resp.context_menu(|ui| {
                        ui.set_min_width(220.0);
                        if ui.button("✓ Checkout as Local Branch").clicked() {
                            requested_action = Some(SidebarAction::CheckoutBranch(rb_name.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if let Some(ref current) = current_branch {
                            if ui.button(format!("Merge '{}' into '{}'", rb_name, current)).clicked() {
                                requested_action = Some(SidebarAction::MergeBranch(rb_name.clone()));
                                ui.close();
                            }
                            if ui.button(format!("Rebase '{}' onto '{}'", current, rb_name)).clicked() {
                                requested_action = Some(SidebarAction::RebaseOnto(rb_name.clone()));
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button("🎯 Solo this Branch in Graph").clicked() {
                            requested_action = Some(SidebarAction::SoloBranch(rb_name.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("🗑 Delete Remote Branch").clicked() {
                            requested_action = Some(SidebarAction::DeleteRemoteBranch(rb_name.clone()));
                            ui.close();
                        }
                        if ui.button("📋 Copy Branch Name").clicked() {
                            requested_action = Some(SidebarAction::CopyBranchName(rb_name.clone()));
                            ui.close();
                        }
                    });
                }
            });
            ui.add_space(6.0);
        }

        // Submodules with status badges (Green / Yellow)
        if !repo.submodules.is_empty() {
            egui::CollapsingHeader::new(
                egui::RichText::new(format!("Submodules ({})", repo.submodules.len()))
                    .font(font_body())
                    .strong(),
            )
            .default_open(state.submodules_open)
            .show(ui, |ui| {
                for sub in &repo.submodules {
                    if !filter_lower.is_empty() && !sub.path.to_lowercase().contains(&filter_lower) {
                        continue;
                    }

                    let is_diverged = sub.ahead.unwrap_or(0) != 0 || sub.behind.unwrap_or(0) != 0 || sub.changes.unwrap_or(0) > 0;
                    let badge_color = if is_diverged { COLOR_ACCENT_YELLOW } else { COLOR_ACCENT_GREEN };
                    let badge_text = if is_diverged {
                        format!("diverged (+{}/-{})", sub.ahead.unwrap_or(0), sub.behind.unwrap_or(0))
                    } else {
                        "synced".to_string()
                    };

                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    let sub_full_path = std::path::Path::new(&repo.root).join(&sub.path).to_string_lossy().to_string();
                    if resp.double_clicked() {
                        requested_action = Some(SidebarAction::OpenSubmodule(sub_full_path.clone()));
                    }

                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0, row_rect.center().y - 7.0),
                        vec2(14.0, 14.0),
                    );
                    paint_codicon(painter, icon_rect, Codicon::Folder, COLOR_ACCENT);

                    let badge_w = badge_text.len() as f32 * 6.5 + 10.0;
                    let b_rect = Rect::from_min_size(
                        pos2(row_rect.right() - badge_w - 4.0, row_rect.center().y - 8.0),
                        vec2(badge_w, 16.0),
                    );
                    painter.rect_filled(b_rect, CornerRadius::same(3), badge_color.linear_multiply(0.2));
                    painter.rect_stroke(b_rect, CornerRadius::same(3), Stroke::new(1.0, badge_color), egui::epaint::StrokeKind::Inside);
                    painter.text(b_rect.center(), Align2::CENTER_CENTER, &badge_text, font_small(), badge_color);

                    let text_clip = painter.with_clip_rect(Rect::from_min_max(
                        pos2(row_rect.left() + 24.0, row_rect.top()),
                        pos2(b_rect.left() - 4.0, row_rect.bottom()),
                    ));
                    text_clip.text(
                        pos2(row_rect.left() + 24.0, row_rect.center().y),
                        Align2::LEFT_CENTER,
                        &sub.name,
                        font_body(),
                        COLOR_TEXT_PRIMARY,
                    );

                    let sub_path = sub.path.clone();
                    resp.context_menu(|ui| {
                        ui.set_min_width(220.0);
                        if ui.button("Open Submodule in Gitardo").clicked() {
                            requested_action = Some(SidebarAction::OpenSubmodule(sub_full_path.clone()));
                            ui.close();
                        }
                        if ui.button("Update Submodule (Recursive)").clicked() {
                            requested_action = Some(SidebarAction::UpdateSubmodule { path: sub_path.clone(), recursive: true });
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Show in File Manager").clicked() {
                            requested_action = Some(SidebarAction::RevealPath(sub_full_path.clone()));
                            ui.close();
                        }
                        if ui.button("Open in Terminal").clicked() {
                            requested_action = Some(SidebarAction::TerminalPath(sub_full_path.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Copy Relative Path").clicked() {
                            requested_action = Some(SidebarAction::CopyBranchName(sub_path.clone()));
                            ui.close();
                        }
                    });
                }
            });
            ui.add_space(6.0);
        }

        // Tags
        if !repo.tags.is_empty() {
            egui::CollapsingHeader::new(
                egui::RichText::new(format!("Tags ({})", repo.tags.len()))
                    .font(font_body())
                    .strong(),
            )
            .default_open(state.tags_open)
            .show(ui, |ui| {
                for t in &repo.tags {
                    if !filter_lower.is_empty() && !t.name.to_lowercase().contains(&filter_lower) {
                        continue;
                    }

                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if resp.clicked() {
                        requested_action = Some(SidebarAction::SelectCommit(t.hash.clone()));
                    }

                    if resp.double_clicked() {
                        requested_action = Some(SidebarAction::CheckoutTag(t.hash.clone()));
                    }

                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0, row_rect.center().y - 7.0),
                        vec2(14.0, 14.0),
                    );
                    paint_codicon(painter, icon_rect, Codicon::Tag, COLOR_WARNING);

                    let text_clip = painter.with_clip_rect(Rect::from_min_max(
                        pos2(row_rect.left() + 24.0, row_rect.top()),
                        pos2(row_rect.right() - 8.0, row_rect.bottom()),
                    ));
                    text_clip.text(
                        pos2(row_rect.left() + 24.0, row_rect.center().y),
                        Align2::LEFT_CENTER,
                        &t.name,
                        font_small(),
                        COLOR_WARNING,
                    );

                    let tag_name = t.name.clone();
                    let tag_hash = t.hash.clone();
                    resp.context_menu(|ui| {
                        ui.set_min_width(200.0);
                        if ui.button("✓ Checkout Tag (detached)").clicked() {
                            requested_action = Some(SidebarAction::CheckoutTag(tag_hash.clone()));
                            ui.close();
                        }
                        if ui.button("+ Create Branch Here...").clicked() {
                            requested_action = Some(SidebarAction::CreateBranchPrompt(tag_hash.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("⬆ Push Tag to Remote").clicked() {
                            requested_action = Some(SidebarAction::PushTag(tag_name.clone()));
                            ui.close();
                        }
                        if ui.button("🗑 Delete Tag").clicked() {
                            requested_action = Some(SidebarAction::DeleteTag(tag_name.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("📋 Copy Tag Name").clicked() {
                            requested_action = Some(SidebarAction::CopyTagName(tag_name.clone()));
                            ui.close();
                        }
                    });
                }
            });
            ui.add_space(6.0);
        }

        // Stashes
        if !repo.stashes.is_empty() {
            egui::CollapsingHeader::new(
                egui::RichText::new(format!("Stashes ({})", repo.stashes.len()))
                    .font(font_body())
                    .strong(),
            )
            .default_open(state.stashes_open)
            .show(ui, |ui| {
                for s in &repo.stashes {
                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0, row_rect.center().y - 7.0),
                        vec2(14.0, 14.0),
                    );
                    paint_codicon(painter, icon_rect, Codicon::Stash, COLOR_ACCENT_PURPLE);

                    let text_clip = painter.with_clip_rect(Rect::from_min_max(
                        pos2(row_rect.left() + 24.0, row_rect.top()),
                        pos2(row_rect.right() - 8.0, row_rect.bottom()),
                    ));
                    text_clip.text(
                        pos2(row_rect.left() + 24.0, row_rect.center().y),
                        Align2::LEFT_CENTER,
                        &format!("{} - {}", s.r#ref, s.message),
                        font_small(),
                        COLOR_TEXT_PRIMARY,
                    );

                    resp.context_menu(|ui| {
                        if ui.button("Apply Stash").clicked() {
                            requested_action = Some(SidebarAction::ApplyStash(s.r#ref.clone()));
                            ui.close();
                        }
                        if ui.button("Pop Stash").clicked() {
                            requested_action = Some(SidebarAction::PopStash(s.r#ref.clone()));
                            ui.close();
                        }
                        if ui.button("Drop Stash").clicked() {
                            requested_action = Some(SidebarAction::DropStash(s.r#ref.clone()));
                            ui.close();
                        }
                    });
                }
            });
        }
    });

    requested_action
}
