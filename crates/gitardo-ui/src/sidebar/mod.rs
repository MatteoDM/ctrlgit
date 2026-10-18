use egui::{vec2, CornerRadius, CursorIcon, Sense, Stroke, Ui};
use gitardo_core::types::RepoState;
use crate::theme::*;

pub enum SidebarAction {
    CheckoutBranch(String),
    DeleteBranch(String),
    RenameBranch { old: String, new: String },
    MergeBranch(String),
    RebaseOnto(String),
    PullBranch,
    PushBranch,
    CopyBranchName(String),
    DeleteRemoteBranch(String),
    CheckoutTag(String),
    DeleteTag(String),
    CopyTagName(String),
    UpdateSubmodule { path: String, recursive: bool },
    OpenSubmodule(String),
    OpenParentRepo(String),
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
        ui.label(egui::RichText::new("🔍").font(font_small()));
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

                let row_resp = ui.horizontal(|ui| {
                    let icon = if is_current { "✓" } else { " " };
                    ui.label(egui::RichText::new(icon).color(COLOR_ACCENT_GREEN).strong());
                    
                    let label = ui.add(
                        egui::Label::new(
                            egui::RichText::new(&b.name).color(text_color).strong(),
                        )
                        .sense(Sense::click()),
                    );

                    if label.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if label.double_clicked() && !is_current {
                        requested_action = Some(SidebarAction::CheckoutBranch(b.name.clone()));
                    }

                    // Upstream status
                    if let Some(ref up) = b.upstream {
                        if up.ahead > 0 || up.behind > 0 {
                            let status = format!("↑{} ↓{}", up.ahead, up.behind);
                            ui.label(egui::RichText::new(status).font(font_small()).color(COLOR_ACCENT_YELLOW));
                        }
                    }

                    label
                });

                let branch_name = b.name.clone();
                let current_branch = repo.branch.clone();

                row_resp.inner.context_menu(|ui| {
                    ui.set_min_width(210.0);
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
                        if ui.button("Copy Branch Name").clicked() {
                            requested_action = Some(SidebarAction::CopyBranchName(branch_name.clone()));
                            ui.close();
                        }
                    } else {
                        if ui.button("Checkout Branch").clicked() {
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
                        if ui.button("Delete Branch").clicked() {
                            requested_action = Some(SidebarAction::DeleteBranch(branch_name.clone()));
                            ui.close();
                        }
                        if ui.button("Copy Branch Name").clicked() {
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

                    let label = ui.add(
                        egui::Label::new(
                            egui::RichText::new(&rb.name).font(font_small()).color(COLOR_TEXT_MUTED),
                        )
                        .sense(Sense::click()),
                    );

                    if label.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if label.double_clicked() {
                        requested_action = Some(SidebarAction::CheckoutBranch(rb.name.clone()));
                    }

                    let rb_name = rb.name.clone();
                    let current_branch = repo.branch.clone();

                    label.context_menu(|ui| {
                        ui.set_min_width(210.0);
                        if ui.button("Checkout as Local Branch").clicked() {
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
                        if ui.button("Delete Remote Branch").clicked() {
                            requested_action = Some(SidebarAction::DeleteRemoteBranch(rb_name.clone()));
                            ui.close();
                        }
                        if ui.button("Copy Branch Name").clicked() {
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

                    ui.horizontal(|ui| {
                        let label = ui.add(
                            egui::Label::new(
                                egui::RichText::new(&sub.name).font(font_body()).strong(),
                            )
                            .sense(Sense::click()),
                        );

                        if label.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }

                        if label.double_clicked() {
                            let sub_full_path = std::path::Path::new(&repo.root).join(&sub.path).to_string_lossy().to_string();
                            requested_action = Some(SidebarAction::OpenSubmodule(sub_full_path));
                        }

                        // Status badge
                        let (b_rect, _) = ui.allocate_exact_size(vec2(badge_text.len() as f32 * 6.5 + 10.0, 16.0), Sense::hover());
                        ui.painter().rect_filled(b_rect, CornerRadius::same(3), badge_color.linear_multiply(0.2));
                        ui.painter().rect_stroke(b_rect, CornerRadius::same(3), Stroke::new(1.0, badge_color), egui::epaint::StrokeKind::Inside);
                        ui.painter().text(b_rect.center(), egui::Align2::CENTER_CENTER, &badge_text, font_small(), badge_color);

                        label.context_menu(|ui| {
                            if ui.button("Open Submodule in Gitardo").clicked() {
                                let sub_full_path = std::path::Path::new(&repo.root).join(&sub.path).to_string_lossy().to_string();
                                requested_action = Some(SidebarAction::OpenSubmodule(sub_full_path));
                                ui.close();
                            }
                            if ui.button("Update Submodule (Recursive)").clicked() {
                                requested_action = Some(SidebarAction::UpdateSubmodule { path: sub.path.clone(), recursive: true });
                                ui.close();
                            }
                        });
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

                    let label = ui.add(
                        egui::Label::new(
                            egui::RichText::new(&t.name).font(font_small()).color(COLOR_ACCENT_YELLOW),
                        )
                        .sense(Sense::click()),
                    );

                    if label.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if label.clicked() {
                        requested_action = Some(SidebarAction::CheckoutTag(t.hash.clone()));
                    }

                    let tag_name = t.name.clone();
                    label.context_menu(|ui| {
                        ui.set_min_width(180.0);
                        if ui.button("Checkout Tag").clicked() {
                            requested_action = Some(SidebarAction::CheckoutTag(t.hash.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Delete Tag").clicked() {
                            requested_action = Some(SidebarAction::DeleteTag(tag_name.clone()));
                            ui.close();
                        }
                        if ui.button("Copy Tag Name").clicked() {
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
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&s.r#ref).font(font_small()).color(COLOR_ACCENT_PURPLE));
                        ui.label(egui::RichText::new(&s.message).font(font_small()).color(COLOR_TEXT_PRIMARY));
                    })
                    .response
                    .context_menu(|ui| {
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
