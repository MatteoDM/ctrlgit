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

    // Search filter & Collapse All / Expand All toggle
    let mut toggle_all: Option<bool> = None;
    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        paint_codicon(ui.painter(), icon_rect, Codicon::Search, COLOR_TEXT_MUTED);

        let clear_w = if state.filter.is_empty() { 0.0 } else { 22.0 };
        let input_w = (ui.available_width() - 26.0 - clear_w).max(40.0);
        ui.add(egui::TextEdit::singleline(&mut state.filter).desired_width(input_w).hint_text("Filter refs..."));

        if !state.filter.is_empty() {
            if ui.small_button("✕").clicked() {
                state.filter.clear();
            }
        }

        let any_open = state.branches_open || state.remotes_open || state.tags_open || state.submodules_open || state.stashes_open;
        let (btn_icon, tooltip) = if any_open {
            (Codicon::CollapseAll, "Collapse all sections")
        } else {
            (Codicon::ExpandAll, "Expand all sections")
        };
        if codicon_icon_button(ui, btn_icon, 14.0, tooltip).clicked() {
            let new_state = !any_open;
            state.branches_open = new_state;
            state.remotes_open = new_state;
            state.tags_open = new_state;
            state.submodules_open = new_state;
            state.stashes_open = new_state;
            toggle_all = Some(new_state);
        }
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
        let branches_id = ui.make_persistent_id("sidebar_branches_section");
        let mut branches_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), branches_id, state.branches_open);
        if let Some(open) = toggle_all {
            branches_collapsing.set_open(open);
        }
        let (_, _, body_opt) = branches_collapsing.show_header(ui, |ui| {
            ui.label(
                egui::RichText::new(format!("Branches ({})", repo.branches.len()))
                    .font(font_body())
                    .strong(),
            );
        }).body(|ui| {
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
        state.branches_open = body_opt.is_some();

        ui.add_space(6.0);

        // Remote Branches
        if !repo.remote_branches.is_empty() {
            let remotes_id = ui.make_persistent_id("sidebar_remotes_section");
            let mut remotes_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), remotes_id, state.remotes_open);
            if let Some(open) = toggle_all {
                remotes_collapsing.set_open(open);
            }
            let (_, _, body_opt) = remotes_collapsing.show_header(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("Remotes ({})", repo.remote_branches.len()))
                        .font(font_body())
                        .strong(),
                );
            }).body(|ui| {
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
            state.remotes_open = body_opt.is_some();
            ui.add_space(6.0);
        }

        // Submodules with status badges (Green / Yellow)
        if !repo.submodules.is_empty() {
            let submodules_id = ui.make_persistent_id("sidebar_submodules_section");
            let mut submodules_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), submodules_id, state.submodules_open);
            if let Some(open) = toggle_all {
                submodules_collapsing.set_open(open);
            }
            let (_, _, body_opt) = submodules_collapsing.show_header(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("Submodules ({})", repo.submodules.len()))
                        .font(font_body())
                        .strong(),
                );
            }).body(|ui| {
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
            state.submodules_open = body_opt.is_some();
            ui.add_space(6.0);
        }

        // Tags
        if !repo.tags.is_empty() {
            let tags_id = ui.make_persistent_id("sidebar_tags_section");
            let mut tags_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), tags_id, state.tags_open);
            if let Some(open) = toggle_all {
                tags_collapsing.set_open(open);
            }
            let (_, _, body_opt) = tags_collapsing.show_header(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("Tags ({})", repo.tags.len()))
                        .font(font_body())
                        .strong(),
                );
            }).body(|ui| {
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
            state.tags_open = body_opt.is_some();
            ui.add_space(6.0);
        }

        // Stashes
        if !repo.stashes.is_empty() {
            let stashes_id = ui.make_persistent_id("sidebar_stashes_section");
            let mut stashes_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), stashes_id, state.stashes_open);
            if let Some(open) = toggle_all {
                stashes_collapsing.set_open(open);
            }
            let (_, _, body_opt) = stashes_collapsing.show_header(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("Stashes ({})", repo.stashes.len()))
                        .font(font_body())
                        .strong(),
                );
            }).body(|ui| {
                for s in &repo.stashes {
                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if resp.clicked() {
                        requested_action = Some(SidebarAction::SelectCommit(s.hash.clone()));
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
            state.stashes_open = body_opt.is_some();
        }
    });

    requested_action
}
