use crate::icons::*;
use crate::inspector::file_tree::{TreeNode, render_repo_tree_node};
use crate::theme::*;
use egui::{Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, pos2, vec2};
use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::types::RepoState;
use std::collections::HashSet;

pub enum SidebarAction {
    SelectCommit(String),
    CheckoutBranch(String),
    DeleteBranch(String),
    ForceDeleteBranchPrompt(String),
    RenameBranchPrompt(String),
    CreateBranchPrompt(String),
    CreateTagPrompt(String),
    SoloBranch(String),
    MergeBranch(String),
    BranchDrop { source: String, target: String },
    RebaseOnto(String),
    FastForward(String),
    ForcePushBranchPrompt(String),
    PullBranch,
    PushBranch,
    CopyBranchName(String),
    DeleteRemoteBranch(String),
    CheckoutTag(String),
    /// Recreate a tag that exists only on a remote.
    FetchRemoteTag { remote: String, tag: String },
    DeleteRemoteTagPrompt(String),
    DeleteTag(String),
    PushTag(String),
    CopyTagName(String),
    UpdateSubmodule { path: String, recursive: bool },
    OpenSubmodule(String),
    OpenParentRepo(String),
    RevealPath(String),
    TerminalPath(String),
    EditorPath(String),
    ApplyStash(String),
    PopStash(String),
    DropStash(String),
    BranchFromStashPrompt(String),
    StashPrompt,
    ClearStashes,
    ResolveConflicts,
    // Repo Header & Switcher Actions
    OpenRepo(String),
    AddRepoPrompt,
    CloneRepoPrompt,
    // Worktree Actions
    OpenWorktree(String),
    AddWorktreePrompt,
    RemoveWorktree { path: String, force: bool },
    LockWorktreePrompt(String),
    UnlockWorktree(String),
    PruneWorktrees,
    // File Explorer Actions
    OpenFile(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Refs,
    Explorer,
}

#[derive(Clone)]
struct RepoDragPayload {
    path: String,
}

pub struct SidebarState {
    pub tab: SidebarTab,
    pub filter: String,
    pub branches_open: bool,
    pub remotes_open: bool,
    pub tags_open: bool,
    pub worktrees_open: bool,
    pub submodules_open: bool,
    pub stashes_open: bool,
    pub show_repo_manager: bool,
    pub collapsed_repo_groups: HashSet<String>,
    pub editing_group: Option<String>,
    pub edit_group_buffer: String,
    pub new_group_buffer: String,
    pub show_new_group_row: bool,
    pub new_group_focus: bool,
    pub edit_group_focus: bool,
    // File tree caching
    pub repo_files: Vec<String>,
    pub last_repo_root: String,
    /// `repo_files` holds the files of `last_repo_root`.
    pub files_loaded: bool,
    /// Background `git ls-files` for the Files tab, started only when that tab is shown.
    pub files_loading: Option<crossbeam_channel::Receiver<Vec<String>>>,
    pub selected_file: Option<String>,
    pub expanded_folders: HashSet<String>,
    pub explorer_initialized: bool,
    pub cached_tree: Option<std::collections::BTreeMap<String, TreeNode>>,
    pub cached_filter: String,
    pub cached_files_len: usize,
}

impl Default for SidebarState {
    fn default() -> Self {
        Self {
            tab: SidebarTab::Refs,
            filter: String::new(),
            branches_open: true,
            remotes_open: true,
            tags_open: false,
            worktrees_open: true,
            submodules_open: true,
            stashes_open: false,
            show_repo_manager: false,
            collapsed_repo_groups: HashSet::new(),
            editing_group: None,
            edit_group_buffer: String::new(),
            new_group_buffer: String::new(),
            show_new_group_row: false,
            new_group_focus: false,
            edit_group_focus: false,
            repo_files: Vec::new(),
            last_repo_root: String::new(),
            files_loaded: false,
            files_loading: None,
            selected_file: None,
            expanded_folders: HashSet::new(),
            explorer_initialized: false,
            cached_tree: None,
            cached_filter: String::new(),
            cached_files_len: 0,
        }
    }
}

/// Config keys of the collapsible sections, in display order.
const SECTION_KEYS: [&str; 6] = ["local", "remote", "submodules", "tags", "worktrees", "stashes"];

impl SidebarState {
    /// The default state with the sections expanded or collapsed as saved in the config.
    pub fn with_saved_sections(config: &CtrlGitConfig) -> Self {
        let mut state = Self::default();
        state.apply_saved_sections(config);
        state
    }

    fn apply_saved_sections(&mut self, config: &CtrlGitConfig) {
        for (key, open) in SECTION_KEYS.into_iter().zip(self.sections_mut()) {
            if let Some(saved) = config.sidebar_open_sections.get(key) {
                *open = *saved;
            }
        }
    }

    fn sections_mut(&mut self) -> [&mut bool; 6] {
        [
            &mut self.branches_open,
            &mut self.remotes_open,
            &mut self.submodules_open,
            &mut self.tags_open,
            &mut self.worktrees_open,
            &mut self.stashes_open,
        ]
    }

    fn sections(&self) -> [bool; 6] {
        [
            self.branches_open,
            self.remotes_open,
            self.submodules_open,
            self.tags_open,
            self.worktrees_open,
            self.stashes_open,
        ]
    }
}

/// Stores the sections' expanded state in the config when the user changed it, so it survives
/// switching repositories and restarting the app. Returns whether the config changed.
fn remember_sections(state: &SidebarState, config: &mut CtrlGitConfig) -> bool {
    let mut changed = false;
    for (key, open) in SECTION_KEYS.into_iter().zip(state.sections()) {
        if config.sidebar_open_sections.get(key) != Some(&open) {
            config.sidebar_open_sections.insert(key.to_string(), open);
            changed = true;
        }
    }
    changed
}

fn toggle_repo_group(state: &mut SidebarState, group_name: &str) {
    if !state.collapsed_repo_groups.remove(group_name) {
        state.collapsed_repo_groups.insert(group_name.to_string());
    }
}

#[derive(Default)]
struct SectionHeaderResponse {
    add_clicked: bool,
    title_clicked: bool,
}

fn render_collapsing_section_header(
    ui: &mut Ui,
    icon: Codicon,
    title: &str,
    count: usize,
    add_tooltip: Option<&str>,
) -> SectionHeaderResponse {
    let avail_w = ui.available_width();
    let compact = avail_w < 190.0;
    let has_add = add_tooltip.is_some();
    let add_w = if has_add { 18.0 } else { 0.0 };
    let count_text = format!("({})", count);
    let count_w = count_text.len() as f32 * 7.0 + 4.0;
    let right_total_w = count_w + add_w + 4.0;
    let left_w = (avail_w - right_total_w).max(20.0);

    let mut response = SectionHeaderResponse::default();

    let left = ui.allocate_ui_with_layout(
        vec2(left_w, 18.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (icon_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
            paint_codicon(ui.painter(), icon_rect, icon, COLOR_TEXT_MUTED);
            if compact {
                ui.label(
                    egui::RichText::new(count_text.clone())
                        .font(font_small())
                        .color(COLOR_TEXT_MUTED),
                )
                .on_hover_text(title);
            } else {
                ui.label(
                    egui::RichText::new(title)
                        .font(font_small())
                        .strong()
                        .color(COLOR_TEXT_SECONDARY),
                );
            }
        },
    );

    let title_resp = crate::icons::accessible(
        ui.interact(
            left.response.rect,
            ui.make_persistent_id(("sidebar_section_title", title)),
            Sense::click(),
        ),
        egui::Role::Button,
        None,
        &format!("{title} section"),
    );
    if title_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    response.title_clicked = title_resp.clicked();

    ui.allocate_ui_with_layout(
        vec2(right_total_w, 18.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if let Some(tooltip) = add_tooltip {
                if codicon_icon_button(ui, Codicon::Add, 11.0, tooltip).clicked() {
                    response.add_clicked = true;
                }
            }
            if !compact {
                ui.label(
                    egui::RichText::new(count_text)
                        .font(font_small())
                        .color(COLOR_TEXT_MUTED),
                );
            }
        },
    );

    response
}

pub fn render_sidebar(
    ui: &mut Ui,
    state: &mut SidebarState,
    repo: &RepoState,
    config: &mut CtrlGitConfig,
) -> Option<SidebarAction> {
    let mut requested_action = None;
    let sections_before = state.sections();

    ui.add_space(4.0);

    // Repository header
    ui.horizontal(|ui| {
        let avail_w = ui.available_width();
        let compact = avail_w < 220.0;
        let show_parent = !state.show_repo_manager && repo.parent_repo.is_some();
        let right_w = if state.show_repo_manager {
            26.0
        } else if show_parent {
            if compact { 30.0 } else { 70.0 }
        } else {
            0.0
        };
        let add_btn_w = 24.0;
        let title_w = (avail_w - right_w - add_btn_w - 8.0).max(10.0);

        ui.allocate_ui_with_layout(
            vec2(title_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_clip_rect(ui.max_rect());
                let title_label = if state.show_repo_manager {
                    egui::RichText::new(if compact { "Repos" } else { "Repositories" })
                        .font(font_heading())
                        .strong()
                        .color(COLOR_ACCENT)
                } else {
                    egui::RichText::new(&repo.name)
                        .font(font_heading())
                        .strong()
                };
                let title_resp = ui.add(
                    egui::Label::new(title_label)
                        .sense(Sense::click())
                        .truncate(),
                );
                if title_resp
                    .on_hover_text(if state.show_repo_manager {
                        "Back to repository view"
                    } else {
                        "Switch repository / Manage projects"
                    })
                    .clicked()
                {
                    state.show_repo_manager = !state.show_repo_manager;
                }
            },
        );

        // [+] button to add/link other repositories
        if codicon_icon_button(ui, Codicon::Add, 14.0, "Add or Link Repository").clicked() {
            requested_action = Some(SidebarAction::AddRepoPrompt);
        }

        if right_w > 0.0 {
            ui.allocate_ui_with_layout(
                vec2(right_w, 24.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if state.show_repo_manager {
                        if codicon_icon_button(ui, Codicon::ArrowLeft, 14.0, "Back to repository")
                            .clicked()
                        {
                            state.show_repo_manager = false;
                        }
                    } else if let Some(ref parent) = repo.parent_repo {
                        let parent_tooltip = format!(
                            "Return to main repository: {} (Alt+Up or Alt+Left)",
                            parent.name
                        );
                        let clicked = if compact {
                            codicon_icon_button(ui, Codicon::ArrowLeft, 14.0, &parent_tooltip)
                                .clicked()
                        } else {
                            ui.add(
                                egui::Button::new(
                                    egui::RichText::new("↖ Main")
                                        .font(font_small())
                                        .color(COLOR_WARNING)
                                        .strong(),
                                )
                                .fill(COLOR_WARNING.linear_multiply(0.15))
                                .stroke(egui::Stroke::new(1.0, COLOR_WARNING.linear_multiply(0.4))),
                            )
                            .on_hover_text(parent_tooltip)
                            .clicked()
                        };
                        if clicked {
                            requested_action =
                                Some(SidebarAction::OpenParentRepo(parent.root.clone()));
                        }
                    }
                },
            );
        }
    });

    // If Repo Manager mode is active, render Projects & Repositories Manager
    if state.show_repo_manager {
        ui.add_space(6.0);
        let compact_manager_actions = ui.available_width() < 290.0;
        ui.horizontal_wrapped(|ui| {
            let add_repo_clicked = if compact_manager_actions {
                codicon_icon_button(ui, Codicon::Add, 14.0, "Add repository").clicked()
            } else {
                ui.button("+ Add Repo")
                    .on_hover_text("Link an existing git repository")
                    .clicked()
            };
            if add_repo_clicked {
                requested_action = Some(SidebarAction::AddRepoPrompt);
            }

            let clone_clicked = if compact_manager_actions {
                codicon_icon_button(ui, Codicon::RepoFetch, 14.0, "Clone repository").clicked()
            } else {
                ui.button("⬇ Clone Repo")
                    .on_hover_text("Clone a remote repository from URL")
                    .clicked()
            };
            if clone_clicked {
                requested_action = Some(SidebarAction::CloneRepoPrompt);
            }

            let new_category_clicked = if compact_manager_actions {
                codicon_icon_button(ui, Codicon::Folder, 14.0, "Create category").clicked()
            } else {
                ui.button("+ New Category")
                    .on_hover_text("Create a new project category")
                    .clicked()
            };
            if new_category_clicked {
                state.show_new_group_row = true;
                state.new_group_buffer.clear();
                state.new_group_focus = true;
            }
        });

        if state.show_new_group_row {
            ui.add_space(4.0);
            ui.group(|ui| {
                ui.label(
                    egui::RichText::new("New Category Name:")
                        .font(font_small())
                        .color(COLOR_TEXT_DIM),
                );
                ui.horizontal(|ui| {
                    let action_width = 44.0;
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut state.new_group_buffer)
                            .desired_width((ui.available_width() - action_width).max(40.0))
                            .hint_text("Category name"),
                    );
                    if state.new_group_focus {
                        r.request_focus();
                        state.new_group_focus = false;
                    }
                    let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    if ui.button("✔").clicked()
                        || (enter_pressed && (r.has_focus() || r.lost_focus()))
                    {
                        if !state.new_group_buffer.trim().is_empty() {
                            config.add_group(state.new_group_buffer.trim());
                            let _ = ctrlgit_core::config::save_config(config);
                            state.show_new_group_row = false;
                        }
                    }
                    if ui.button("✕").clicked() || (esc_pressed && r.has_focus()) {
                        state.show_new_group_row = false;
                    }
                });
            });
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
            paint_codicon(ui.painter(), icon_rect, Codicon::Search, COLOR_TEXT_MUTED);
            let clear_w = if state.filter.is_empty() { 0.0 } else { 22.0 };
            let input_w = (ui.available_width() - 26.0 - clear_w).max(40.0);
            ui.add(
                egui::TextEdit::singleline(&mut state.filter)
                    .desired_width(input_w)
                    .hint_text("Filter repos..."),
            );
            if !state.filter.is_empty() && ui.small_button("✕").clicked() {
                state.filter.clear();
            }
        });

        ui.add_space(6.0);
        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| {
            let filter_lower = state.filter.to_lowercase();
            let mut group_to_delete = None;
            let mut group_rename = None;
            let mut repo_to_remove = None;
            let mut repo_to_move = None;

            if config.repo_groups.is_empty() {
                config.repo_groups.push(ctrlgit_core::config::RepoGroup {
                    name: "Repositories".to_string(),
                    repos: config.recent_repos.clone(),
                });
            }

            for group in &config.repo_groups {
                let is_editing = state.editing_group.as_deref() == Some(&group.name);
                let mut is_collapsed = state.collapsed_repo_groups.contains(&group.name);
                let mut dropped_repo = None;
                let mut toggle_group = false;

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if is_editing {
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut state.edit_group_buffer)
                                .desired_width(120.0),
                        );
                        if state.edit_group_focus {
                            r.request_focus();
                            state.edit_group_focus = false;
                        }
                        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if ui.button("✔").clicked()
                            || (enter_pressed && (r.has_focus() || r.lost_focus()))
                        {
                            if !state.edit_group_buffer.trim().is_empty() {
                                group_rename = Some((
                                    group.name.clone(),
                                    state.edit_group_buffer.trim().to_string(),
                                ));
                            }
                            state.editing_group = None;
                        }
                        if ui.button("✕").clicked() || (esc_pressed && r.has_focus()) {
                            state.editing_group = None;
                        }
                    } else {
                        let avail_w = ui.available_width();
                        let right_w = 20.0;
                        let left_w = (avail_w - right_w - 4.0).max(10.0);

                        ui.allocate_ui_with_layout(
                            vec2(left_w, 20.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_clip_rect(ui.max_rect());
                                let drop_response = ui.interact(
                                    ui.max_rect(),
                                    ui.scope_id().with(("repo_group_drop", group.name.clone())),
                                    Sense::click_and_drag(),
                                );
                                let is_drop_target = drop_response
                                    .dnd_hover_payload::<RepoDragPayload>()
                                    .is_some();
                                if is_drop_target {
                                    ui.painter().rect_filled(
                                        ui.max_rect(),
                                        CornerRadius::same(3),
                                        COLOR_ACCENT.linear_multiply(0.18),
                                    );
                                }
                                if let Some(payload) =
                                    drop_response.dnd_release_payload::<RepoDragPayload>()
                                {
                                    if !group.repos.contains(&payload.path) {
                                        dropped_repo = Some(payload.path.clone());
                                    }
                                }
                                if drop_response.clicked() {
                                    toggle_group = true;
                                }
                                let (chevron_rect, _) =
                                    ui.allocate_exact_size(vec2(12.0, 14.0), Sense::hover());
                                paint_codicon(
                                    ui.painter(),
                                    chevron_rect,
                                    if is_collapsed {
                                        Codicon::ChevronRight
                                    } else {
                                        Codicon::ChevronDown
                                    },
                                    COLOR_TEXT_MUTED,
                                );
                                let (icon_rect, _) =
                                    ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                paint_codicon(
                                    ui.painter(),
                                    icon_rect,
                                    Codicon::Folder,
                                    COLOR_ACCENT_CYAN,
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&group.name)
                                            .font(font_body())
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .truncate(),
                                );
                                ui.label(
                                    egui::RichText::new(format!("({})", group.repos.len()))
                                        .font(font_small())
                                        .color(COLOR_TEXT_MUTED),
                                );
                            },
                        );

                        if let Some(path) = dropped_repo.take() {
                            repo_to_move = Some((path, group.name.clone()));
                        }
                        if toggle_group {
                            toggle_repo_group(state, &group.name);
                            is_collapsed = !is_collapsed;
                        }

                        ui.allocate_ui_with_layout(
                            vec2(right_w, 20.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                let (opt_rect, opt_resp) =
                                    ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                                paint_codicon(
                                    ui.painter(),
                                    opt_rect,
                                    Codicon::Ellipsis,
                                    COLOR_TEXT_MUTED,
                                );
                                opt_resp.context_menu(|ui| {
                                    if ui.button("✏ Rename Category").clicked() {
                                        state.editing_group = Some(group.name.clone());
                                        state.edit_group_buffer = group.name.clone();
                                        state.edit_group_focus = true;
                                        ui.close();
                                    }
                                    if ui.button("🗑 Delete Category").clicked() {
                                        group_to_delete = Some(group.name.clone());
                                        ui.close();
                                    }
                                });
                            },
                        );
                    }
                });

                if is_collapsed {
                    continue;
                }

                for repo_path in &group.repos {
                    let base_name = std::path::Path::new(repo_path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(repo_path);

                    if !filter_lower.is_empty()
                        && !base_name.to_lowercase().contains(&filter_lower)
                        && !repo_path.to_lowercase().contains(&filter_lower)
                    {
                        continue;
                    }

                    let is_current = repo.root == *repo_path;
                    let (row_rect, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 26.0),
                        Sense::click_and_drag(),
                    );
                    resp.dnd_set_drag_payload(RepoDragPayload {
                        path: repo_path.clone(),
                    });

                    if is_current {
                        ui.painter().rect_filled(
                            row_rect,
                            CornerRadius::same(3),
                            COLOR_BG_SELECTED,
                        );
                    } else if resp.hovered() {
                        ui.painter()
                            .rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if resp.clicked() {
                        requested_action = Some(SidebarAction::OpenRepo(repo_path.clone()));
                        state.show_repo_manager = false;
                    }

                    // Right X button to remove repo
                    let del_btn_rect = Rect::from_min_size(
                        pos2(row_rect.right() - 20.0, row_rect.center().y - 8.0),
                        vec2(16.0, 16.0),
                    );
                    let del_resp = ui.allocate_rect(del_btn_rect, Sense::click());
                    if del_resp.clicked() {
                        repo_to_remove = Some(repo_path.clone());
                    }

                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 6.0, row_rect.center().y - 7.0),
                        vec2(14.0, 14.0),
                    );
                    paint_codicon(
                        painter,
                        icon_rect,
                        Codicon::Repo,
                        if is_current {
                            COLOR_ACCENT_CYAN
                        } else {
                            COLOR_TEXT_MUTED
                        },
                    );

                    if del_resp.hovered() {
                        painter.rect_filled(del_btn_rect, CornerRadius::same(2), COLOR_BG_ACTIVE);
                    }
                    painter.text(
                        del_btn_rect.center(),
                        Align2::CENTER_CENTER,
                        "✕",
                        font_small(),
                        if del_resp.hovered() {
                            COLOR_DANGER
                        } else {
                            COLOR_TEXT_MUTED
                        },
                    );

                    let badges = if is_current {
                        vec![RowBadge::new("Active", "●", COLOR_SUCCESS)]
                    } else {
                        Vec::new()
                    };
                    paint_row_label_and_badges(
                        painter,
                        row_rect,
                        20.0,
                        base_name,
                        font_body(),
                        if is_current { Color32::WHITE } else { COLOR_TEXT_PRIMARY },
                        &badges,
                    );

                    let path_owned = repo_path.clone();
                    let current_grp = group.name.clone();
                    let all_groups: Vec<String> =
                        config.repo_groups.iter().map(|g| g.name.clone()).collect();
                    resp.context_menu(|ui| {
                        if ui.button("Open Repository").clicked() {
                            requested_action = Some(SidebarAction::OpenRepo(path_owned.clone()));
                            state.show_repo_manager = false;
                            ui.close();
                        }
                        ui.menu_button("Move to Category...", |ui| {
                            for g_name in &all_groups {
                                if *g_name != current_grp {
                                    if ui.button(g_name).clicked() {
                                        repo_to_move = Some((path_owned.clone(), g_name.clone()));
                                        ui.close();
                                    }
                                }
                            }
                        });
                        ui.separator();
                        if ui.button("📁 Reveal in File Manager").clicked() {
                            requested_action = Some(SidebarAction::RevealPath(path_owned.clone()));
                            ui.close();
                        }
                        if ui.button("💻 Open in Terminal").clicked() {
                            requested_action =
                                Some(SidebarAction::TerminalPath(path_owned.clone()));
                            ui.close();
                        }
                        if ctrlgit_core::is_editor_available(&config.editor_command) {
                            let ed_name = if config.editor_command.trim().is_empty() {
                                "Editor"
                            } else {
                                config.editor_command.trim()
                            };
                            if ui.button(format!("📝 Open in {}", ed_name)).clicked() {
                                requested_action =
                                    Some(SidebarAction::EditorPath(path_owned.clone()));
                                ui.close();
                            }
                        }
                        if ui.button("📋 Copy Path").clicked() {
                            ui.ctx().copy_text(path_owned.clone());
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("✕ Remove from CtrlGit").clicked() {
                            repo_to_remove = Some(path_owned.clone());
                            ui.close();
                        }
                    });
                }
            }

            if let Some(r) = repo_to_remove {
                config.remove_repo(&r);
                let _ = ctrlgit_core::config::save_config(config);
            }
            if let Some((r, target)) = repo_to_move {
                config.move_repo_to_group(&r, &target);
                let _ = ctrlgit_core::config::save_config(config);
            }
            if let Some((old, new)) = group_rename {
                config.rename_group(&old, &new);
                let _ = ctrlgit_core::config::save_config(config);
            }
            if let Some(del) = group_to_delete {
                config.remove_group(&del);
                let _ = ctrlgit_core::config::save_config(config);
            }
        });

        return requested_action;
    }

    // Prominent quick button to return to main repo if inside a submodule
    if let Some(ref parent) = repo.parent_repo {
        ui.add_space(2.0);
        let return_btn = ui.add(
            egui::Button::new(
                egui::RichText::new(format!("↖ Return to {}", parent.name))
                    .font(font_small())
                    .color(COLOR_WARNING)
                    .strong(),
            )
            .fill(COLOR_WARNING.linear_multiply(0.12))
            .stroke(egui::Stroke::new(1.0, COLOR_WARNING.linear_multiply(0.35)))
            .min_size(vec2(ui.available_width(), 26.0)),
        );
        if return_btn
            .on_hover_text(format!(
                "Return to main repository: {}\nPath: {} (Alt+Up or Alt+Left)",
                parent.name, parent.root
            ))
            .clicked()
        {
            requested_action = Some(SidebarAction::OpenParentRepo(parent.root.clone()));
        }
        ui.add_space(4.0);
    }

    // Mode switcher: Git Refs vs Files (VS Code style)
    ui.add_space(2.0);
    if state.last_repo_root != repo.root {
        // Listing every tracked file is slow on large repositories (especially on Windows), so
        // it is not done on every repository switch: the Files tab loads it in the background.
        state.repo_files.clear();
        state.files_loaded = false;
        state.files_loading = None;
        state.last_repo_root = repo.root.clone();
        state.expanded_folders.clear();
        state.explorer_initialized = false;
        state.cached_tree = None;
    }
    ui.horizontal(|ui| {
        let avail_w = ui.available_width();
        let btn_w = ((avail_w - 6.0) * 0.5).max(30.0);
        let compact_tabs = avail_w < 220.0;
        let refs_count = repo.branches.len()
            + repo.remote_branches.len()
            + repo.submodules.len()
            + repo.tags.len()
            + repo.worktrees.len()
            + repo.stashes.len();
        let files_count = state.repo_files.len();
        let is_refs = state.tab == SidebarTab::Refs;
        let is_explorer = state.tab == SidebarTab::Explorer;

        let refs_label = if compact_tabs {
            format!("({refs_count})")
        } else if btn_w < 65.0 {
            "Refs".to_string()
        } else {
            "Git Refs".to_string()
        };
        let (refs_rect, refs_resp) = ui.allocate_exact_size(vec2(btn_w, 22.0), Sense::click());
        let refs_bg = if is_refs {
            COLOR_BG_SELECTED
        } else if refs_resp.hovered() {
            COLOR_BG_HOVER
        } else {
            Color32::TRANSPARENT
        };
        ui.painter()
            .rect_filled(refs_rect, CornerRadius::same(3), refs_bg);
        let icon_rect = Rect::from_min_size(
            pos2(refs_rect.left() + 6.0, refs_rect.center().y - 7.0),
            vec2(14.0, 14.0),
        );
        paint_codicon(
            ui.painter(),
            icon_rect,
            Codicon::GitBranch,
            if is_refs {
                COLOR_ACCENT
            } else {
                COLOR_TEXT_MUTED
            },
        );
        if compact_tabs {
            ui.painter().text(
                pos2(refs_rect.right() - 5.0, refs_rect.center().y),
                Align2::RIGHT_CENTER,
                &refs_label,
                font_small(),
                if is_refs {
                    COLOR_TEXT_BRIGHT
                } else {
                    COLOR_TEXT_MUTED
                },
            );
        } else if btn_w >= 45.0 {
            ui.painter().text(
                pos2(refs_rect.left() + 24.0, refs_rect.center().y),
                Align2::LEFT_CENTER,
                &refs_label,
                font_small(),
                if is_refs {
                    COLOR_TEXT_BRIGHT
                } else {
                    COLOR_TEXT_MUTED
                },
            );
        }
        if refs_resp.clicked() {
            state.tab = SidebarTab::Refs;
        }

        let (exp_rect, exp_resp) = ui.allocate_exact_size(vec2(btn_w, 22.0), Sense::click());
        let exp_bg = if is_explorer {
            COLOR_BG_SELECTED
        } else if exp_resp.hovered() {
            COLOR_BG_HOVER
        } else {
            Color32::TRANSPARENT
        };
        ui.painter()
            .rect_filled(exp_rect, CornerRadius::same(3), exp_bg);
        let icon_rect = Rect::from_min_size(
            pos2(exp_rect.left() + 6.0, exp_rect.center().y - 7.0),
            vec2(14.0, 14.0),
        );
        paint_codicon(
            ui.painter(),
            icon_rect,
            Codicon::Folder,
            if is_explorer {
                COLOR_ACCENT
            } else {
                COLOR_TEXT_MUTED
            },
        );
        if compact_tabs {
            ui.painter().text(
                pos2(exp_rect.right() - 5.0, exp_rect.center().y),
                Align2::RIGHT_CENTER,
                format!("({files_count})"),
                font_small(),
                if is_explorer {
                    COLOR_TEXT_BRIGHT
                } else {
                    COLOR_TEXT_MUTED
                },
            );
        } else if btn_w >= 45.0 {
            ui.painter().text(
                pos2(exp_rect.left() + 24.0, exp_rect.center().y),
                Align2::LEFT_CENTER,
                "Files",
                font_small(),
                if is_explorer {
                    COLOR_TEXT_BRIGHT
                } else {
                    COLOR_TEXT_MUTED
                },
            );
        }
        if exp_resp.clicked() {
            state.tab = SidebarTab::Explorer;
        }
    });

    if state.tab == SidebarTab::Explorer {
        ui.add_space(4.0);

        if let Some(files) = state.files_loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            state.repo_files = files;
            state.files_loaded = true;
            state.files_loading = None;
            state.cached_tree = None;
        }
        if !state.files_loaded && state.files_loading.is_none() {
            let (tx, rx) = crossbeam_channel::bounded(1);
            let root = repo.root.clone();
            let ctx = ui.ctx().clone();
            let spawned = std::thread::Builder::new()
                .name("ctrlgit-list-files".into())
                .spawn(move || {
                    let _ = tx.send(ctrlgit_core::get_repo_files(&root).unwrap_or_default());
                    ctx.request_repaint();
                });
            if spawned.is_ok() {
                state.files_loading = Some(rx);
            }
        }

        let filter_lower = state.filter.to_lowercase();
        let needs_rebuild = state.cached_tree.is_none()
            || state.cached_filter != filter_lower
            || state.cached_files_len != state.repo_files.len();

        if needs_rebuild {
            let matched_files: Vec<String> = state
                .repo_files
                .iter()
                .filter(|f| filter_lower.is_empty() || f.to_lowercase().contains(&filter_lower))
                .cloned()
                .collect();
            let new_tree = TreeNode::build_tree_from_paths(&matched_files);
            state.cached_tree = Some(new_tree);
            state.cached_filter = filter_lower.clone();
            state.cached_files_len = state.repo_files.len();
        }

        // Auto-initialize top-level folders on first load
        if !state.explorer_initialized && state.files_loaded {
            if let Some(ref tree) = state.cached_tree {
                for node in tree.values() {
                    if let TreeNode::Folder { path, .. } = node {
                        state.expanded_folders.insert(path.clone());
                    }
                }
            }
            state.explorer_initialized = true;
        }

        let mut collapse_all_clicked = false;
        let mut expand_all_clicked = false;
        let mut reload_clicked = false;

        ui.horizontal(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
            paint_codicon(ui.painter(), icon_rect, Codicon::Search, COLOR_TEXT_MUTED);

            let clear_w = if state.filter.is_empty() { 0.0 } else { 20.0 };
            let buttons_w = 66.0;
            let input_w = (ui.available_width() - 24.0 - clear_w - buttons_w).max(40.0);
            ui.add(
                egui::TextEdit::singleline(&mut state.filter)
                    .desired_width(input_w)
                    .hint_text("Filter files..."),
            );

            if !state.filter.is_empty() {
                if ui.small_button("✕").clicked() {
                    state.filter.clear();
                }
            }

            if codicon_icon_button(ui, Codicon::CollapseAll, 14.0, "Collapse all folders").clicked()
            {
                collapse_all_clicked = true;
            }

            if codicon_icon_button(ui, Codicon::ExpandAll, 14.0, "Expand all folders").clicked() {
                expand_all_clicked = true;
            }

            if codicon_icon_button(ui, Codicon::Refresh, 14.0, "Reload files").clicked() {
                reload_clicked = true;
            }
        });

        if collapse_all_clicked {
            state.expanded_folders.clear();
        }
        if expand_all_clicked {
            if let Some(ref tree) = state.cached_tree {
                let all_folders = TreeNode::collect_all_folder_paths(tree);
                state.expanded_folders = all_folders.into_iter().collect();
            }
        }
        if reload_clicked {
            state.files_loaded = false;
            state.files_loading = None;
            state.expanded_folders.clear();
            state.explorer_initialized = false;
            state.cached_tree = None;
        }
        if !state.files_loaded {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.spinner();
                ui.label(egui::RichText::new("Loading files…").font(font_small()).color(COLOR_TEXT_DIM));
            });
        }

        ui.add_space(4.0);
        ui.separator();

        if let Some(ref tree) = state.cached_tree {
            let is_filtering = !filter_lower.is_empty();
            if is_filtering && needs_rebuild {
                let all_matching_folders = TreeNode::collect_all_folder_paths(tree);
                for f in all_matching_folders {
                    state.expanded_folders.insert(f);
                }
            }

            let is_empty = tree.is_empty();
            egui::ScrollArea::vertical()
                .id_salt("sidebar_explorer_scroll")
                .show(ui, |ui| {
                    if is_empty {
                        ui.add_space(20.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("No files found")
                                    .color(COLOR_TEXT_DIM)
                                    .font(font_small()),
                            );
                        });
                    } else {
                        for node in tree.values() {
                            if let Some(path) = render_repo_tree_node(
                                ui,
                                node,
                                state.selected_file.as_deref(),
                                &mut state.expanded_folders,
                                0,
                            ) {
                                state.selected_file = Some(path.clone());
                                requested_action = Some(SidebarAction::OpenFile(path));
                            }
                        }
                    }
                });
        }

        return requested_action;
    }

    ui.add_space(4.0);

    // Search filter & Collapse All / Expand All toggle
    let mut toggle_all: Option<bool> = None;

    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        paint_codicon(ui.painter(), icon_rect, Codicon::Search, COLOR_TEXT_MUTED);

        let clear_w = if state.filter.is_empty() { 0.0 } else { 22.0 };
        let input_w = (ui.available_width() - 26.0 - clear_w).max(40.0);
        ui.add(
            egui::TextEdit::singleline(&mut state.filter)
                .desired_width(input_w)
                .hint_text("Filter refs..."),
        );

        if !state.filter.is_empty() {
            if ui.small_button("✕").clicked() {
                state.filter.clear();
            }
        }

        let any_open = state.branches_open
            || state.remotes_open
            || state.tags_open
            || state.worktrees_open
            || state.submodules_open
            || state.stashes_open;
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
            state.worktrees_open = new_state;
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
                    // Truncated: a long name would widen the scroll content and push every row's
                    // badges past the sidebar's right edge.
                    ui.add(egui::Label::new(egui::RichText::new(active).font(font_body()).color(COLOR_ACCENT_GREEN).strong()).truncate())
                        .on_hover_text(active);
                });
            });
            ui.add_space(4.0);
        }

        if !repo.conflict_files.is_empty() || repo.operation.as_deref() == Some("merge") {
            let conflict_count = repo.conflict_files.len();
            let label = if conflict_count > 0 {
                format!("⚠ Resolve conflicts ({conflict_count})")
            } else {
                "↪ Finish merge".to_string()
            };
            let button = ui.add(
                egui::Button::new(
                    egui::RichText::new(label)
                        .font(font_body())
                        .strong()
                        .color(COLOR_WARNING),
                )
                .fill(COLOR_WARNING.linear_multiply(0.14))
                .min_size(vec2(ui.available_width(), 28.0)),
            );
            if button.clicked() {
                requested_action = Some(SidebarAction::ResolveConflicts);
            }
            ui.add_space(4.0);
        }

        // Local Branches (GitKraken: LOCAL)
        let mut add_branch_clicked = false;
        let branches_id = ui.make_persistent_id("sidebar_branches_section");
        let mut branches_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), branches_id, state.branches_open);
        if let Some(open) = toggle_all {
            branches_collapsing.set_open(open);
        }
        let mut branches_title_clicked = false;
        let mut branches_header = branches_collapsing.show_header(ui, |ui| {
            let header = render_collapsing_section_header(ui, Codicon::GitBranch, "LOCAL", repo.branches.len(), Some("Create branch..."));
            add_branch_clicked |= header.add_clicked;
            branches_title_clicked = header.title_clicked;
        });
        if branches_title_clicked {
            branches_header.toggle();
        }
        let (_, _, body_opt) = branches_header.body(|ui| {
            for b in &repo.branches {
                if !filter_lower.is_empty() && !b.name.to_lowercase().contains(&filter_lower) {
                    continue;
                }

                let is_current = b.current;
                let text_color = if is_current { COLOR_ACCENT_GREEN } else { COLOR_TEXT_PRIMARY };
                let branch_name = b.name.clone();
                let current_branch = repo.branch.clone();

                let (row_rect, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click_and_drag());
                resp.dnd_set_drag_payload(branch_name.clone());
                let dropped_source = resp.dnd_release_payload::<String>();
                if let Some(source) = dropped_source.as_ref() {
                    if source.as_str() != branch_name {
                        requested_action = Some(SidebarAction::BranchDrop {
                            source: source.as_str().to_string(),
                            target: branch_name.clone(),
                        });
                    }
                }
                if is_current {
                    ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_ACCENT_GREEN.linear_multiply(0.12));
                }
                if resp.hovered() {
                    ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }

                if resp.clicked() && dropped_source.is_none() {
                    requested_action = Some(SidebarAction::SelectCommit(b.hash.clone()));
                }

                if resp.double_clicked() && !is_current && dropped_source.is_none() {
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

                let (tracking_label, tracking_compact, tracking_color, tracking_tooltip) = match &b.upstream {
                    Some(up) if up.gone => (
                        "GONE".to_string(),
                        "!".to_string(),
                        COLOR_WARNING,
                        format!("Upstream {} no longer exists. Push to recreate it.", up.name),
                    ),
                    Some(up) => {
                        let label = match (up.ahead, up.behind) {
                            (0, 0) => "SYNC".to_string(),
                            (ahead, 0) => format!("↑{}", ahead),
                            (0, behind) => format!("↓{}", behind),
                            (ahead, behind) => format!("↑{} ↓{}", ahead, behind),
                        };
                        let compact = match (up.ahead, up.behind) {
                            (0, 0) => "✓".to_string(),
                            (ahead, behind) if ahead > 0 && behind > 0 => format!("↑{ahead}↓{behind}"),
                            _ => label.clone(),
                        };
                        let tooltip = format!(
                            "Local branch: {}\nUpstream: {}\n{} commit(s) to push\n{} commit(s) to pull",
                            b.name, up.name, up.ahead, up.behind
                        );
                        let color = if up.ahead > 0 {
                            COLOR_ACCENT_GREEN
                        } else if up.behind > 0 {
                            COLOR_ACCENT_CYAN
                        } else {
                            COLOR_TEXT_MUTED
                        };
                        (label, compact, color, tooltip)
                    }
                    None => (
                        "LOCAL".to_string(),
                        "L".to_string(),
                        COLOR_TEXT_MUTED,
                        format!(
                            "Local branch: {}\nNo upstream is configured. Push will set one using the default remote.",
                            b.name
                        ),
                    ),
                };

                let branch_row = crate::icons::accessible(resp.clone(), egui::Role::Button, Some(is_current), &format!("Local branch {}", b.name)).on_hover_text(format!(
                    "{}\nDrag this branch onto another local branch for merge, fast-forward, rebase, or checkout actions.",
                    tracking_tooltip
                ));
                paint_row_label_and_badges(
                    painter,
                    row_rect,
                    0.0,
                    &branch_name,
                    font_body(),
                    text_color,
                    &[RowBadge::new(tracking_label, tracking_compact, tracking_color)],
                );

                // Context Menu on ENTIRE row
                branch_row.context_menu(|ui| {
                    ui.set_min_width(220.0);
                    if is_current {
                        if ui.button("⬇ Pull (fast-forward)").clicked() {
                            requested_action = Some(SidebarAction::PullBranch);
                            ui.close();
                        }
                        let push_label = b.upstream.as_ref().map_or_else(
                            || "⬆ Push and set upstream".to_string(),
                            |upstream| format!("⬆ Push to {}", upstream.name),
                        );
                        if ui.button(push_label).clicked() {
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
                        if ui.button("Force Push branch...").clicked() {
                            requested_action = Some(SidebarAction::ForcePushBranchPrompt(branch_name.clone()));
                            ui.close();
                        }
                        ui.separator();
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
                            if ui.button(format!("⏩ Fast-forward '{}' to '{}'", current, branch_name)).on_hover_text("Fast-forward merge into current branch (--ff-only)").clicked() {
                                requested_action = Some(SidebarAction::FastForward(branch_name.clone()));
                                ui.close();
                            }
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
                        if ui.button("🗑 Delete Branch").on_hover_text("Safely delete branch (git branch -d). If unmerged, prompts for force-delete.").clicked() {
                            requested_action = Some(SidebarAction::DeleteBranch(branch_name.clone()));
                            ui.close();
                        }
                        if ui.button(egui::RichText::new("🗑 Force Delete (-D)...").color(COLOR_DANGER)).on_hover_text("Open confirmation to force delete branch and discard unmerged commits").clicked() {
                            requested_action = Some(SidebarAction::ForceDeleteBranchPrompt(branch_name.clone()));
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
        if add_branch_clicked {
            requested_action = Some(SidebarAction::CreateBranchPrompt(repo.branch.clone().unwrap_or_else(|| "HEAD".to_string())));
        }

        ui.add_space(6.0);

        // Remote Branches (GitKraken: REMOTE)
        if !repo.remote_branches.is_empty() {
            let remotes_id = ui.make_persistent_id("sidebar_remotes_section");
            let mut remotes_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), remotes_id, state.remotes_open);
            if let Some(open) = toggle_all {
                remotes_collapsing.set_open(open);
            }
            let mut remotes_title_clicked = false;
            let mut remotes_header = remotes_collapsing.show_header(ui, |ui| {
                let header = render_collapsing_section_header(ui, Codicon::Cloud, "REMOTE", repo.remote_branches.len(), None);
                remotes_title_clicked = header.title_clicked;
            });
            if remotes_title_clicked {
                remotes_header.toggle();
            }
            let (_, _, body_opt) = remotes_header.body(|ui| {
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
                        if let Some(ref current) = current_branch {
                            let short_name = if let Some(idx) = rb_name.find('/') { &rb_name[idx + 1..] } else { &rb_name };
                            if short_name == current {
                                if ui.button(format!("⏩ Fast-forward '{}' to '{}'", current, rb_name)).on_hover_text("Align local branch with remote commits (--ff-only)").clicked() {
                                    requested_action = Some(SidebarAction::FastForward(rb_name.clone()));
                                    ui.close();
                                }
                            }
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

        // Submodules with status badges (GitKraken: SUBMODULES)
        if !repo.submodules.is_empty() {
            let submodules_id = ui.make_persistent_id("sidebar_submodules_section");
            let mut submodules_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), submodules_id, state.submodules_open);
            if let Some(open) = toggle_all {
                submodules_collapsing.set_open(open);
            }
            let mut submodules_title_clicked = false;
            let mut submodules_header = submodules_collapsing.show_header(ui, |ui| {
                let header = render_collapsing_section_header(ui, Codicon::Folder, "SUBMODULES", repo.submodules.len(), None);
                submodules_title_clicked = header.title_clicked;
            });
            if submodules_title_clicked {
                submodules_header.toggle();
            }
            let (_, _, body_opt) = submodules_header.body(|ui| {
                for sub in &repo.submodules {
                    if !filter_lower.is_empty() && !sub.path.to_lowercase().contains(&filter_lower) {
                        continue;
                    }

                    let is_uninitialized = sub.head.is_none();
                    let is_diverged = sub.ahead.unwrap_or(0) != 0 || sub.behind.unwrap_or(0) != 0 || sub.changes.unwrap_or(0) > 0;
                    let badge_color = if sub.conflicted {
                        COLOR_WARNING
                    } else if is_uninitialized {
                        COLOR_TEXT_MUTED
                    } else if is_diverged {
                        COLOR_ACCENT_YELLOW
                    } else {
                        COLOR_ACCENT_GREEN
                    };
                    let badge_text = if sub.conflicted {
                        "⚠ conflict".to_string()
                    } else if is_uninitialized {
                        "uninitialized".to_string()
                    } else if is_diverged {
                        match (sub.ahead.unwrap_or(0), sub.behind.unwrap_or(0)) {
                            (ahead, behind) if ahead > 0 && behind > 0 => {
                                format!("↑{ahead} ↓{behind}")
                            }
                            (ahead, _) if ahead > 0 => format!("↑{ahead}"),
                            (_, behind) if behind > 0 => format!("↓{behind}"),
                            _ => "modified".to_string(),
                        }
                    } else {
                        "synced".to_string()
                    };
                    let badge_compact = if sub.conflicted {
                        "⚠".to_string()
                    } else if is_uninitialized {
                        "–".to_string()
                    } else if is_diverged {
                        match (sub.ahead.unwrap_or(0), sub.behind.unwrap_or(0)) {
                            (0, 0) => "M".to_string(),
                            (ahead, behind) if ahead > 0 && behind > 0 => format!("↑{ahead}↓{behind}"),
                            _ => badge_text.clone(),
                        }
                    } else {
                        "✓".to_string()
                    };

                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    let tooltip = if sub.conflicted {
                        format!("{} has an unresolved gitlink conflict in the parent repository", sub.path)
                    } else if let (Some(ahead), Some(behind)) = (sub.ahead, sub.behind) {
                        format!(
                            "{}\n{} commit(s) ahead of the recorded commit\n{} commit(s) behind the recorded commit",
                            sub.path, ahead, behind
                        )
                    } else {
                        format!("Submodule: {}", sub.path)
                    };
                    let resp = resp.on_hover_text(tooltip);
                    if resp.hovered() {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    let sub_full_path = std::path::Path::new(&repo.root).join(&sub.path).to_string_lossy().to_string();
                    if resp.double_clicked() || resp.clicked() {
                        requested_action = Some(SidebarAction::OpenSubmodule(sub_full_path.clone()));
                    }

                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0, row_rect.center().y - 7.0),
                        vec2(14.0, 14.0),
                    );
                    paint_codicon(painter, icon_rect, Codicon::Folder, COLOR_ACCENT);

                    paint_row_label_and_badges(
                        painter,
                        row_rect,
                        0.0,
                        &sub.name,
                        font_body(),
                        COLOR_TEXT_PRIMARY,
                        &[RowBadge::new(badge_text, badge_compact, badge_color).outlined()],
                    );

                    let sub_path = sub.path.clone();
                    resp.context_menu(|ui| {
                        ui.set_min_width(220.0);
                        if ui.button("Open Submodule in CtrlGit").clicked() {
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
                        if ctrlgit_core::is_editor_available(&config.editor_command) {
                            let ed_name = if config.editor_command.trim().is_empty() { "Editor" } else { config.editor_command.trim() };
                            if ui.button(format!("Open in {}", ed_name)).clicked() {
                                requested_action = Some(SidebarAction::EditorPath(sub_full_path.clone()));
                                ui.close();
                            }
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

        // Tags (GitKraken: TAGS): local tags, then tags that exist only on a remote.
        if !repo.tags.is_empty() || !repo.remote_only_tags.is_empty() {
            let mut add_tag_clicked = false;
            let tags_id = ui.make_persistent_id("sidebar_tags_section");
            let mut tags_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), tags_id, state.tags_open);
            if let Some(open) = toggle_all {
                tags_collapsing.set_open(open);
            }
            let mut tags_title_clicked = false;
            let mut tags_header = tags_collapsing.show_header(ui, |ui| {
                let header = render_collapsing_section_header(ui, Codicon::Tag, "TAGS", repo.tags.len() + repo.remote_only_tags.len(), Some("Create tag..."));
                add_tag_clicked |= header.add_clicked;
                tags_title_clicked = header.title_clicked;
            });
            if tags_title_clicked {
                tags_header.toggle();
            }
            let (_, _, body_opt) = tags_header.body(|ui| {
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

                for t in &repo.remote_only_tags {
                    if !filter_lower.is_empty() && !t.name.to_lowercase().contains(&filter_lower) {
                        continue;
                    }

                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    let remotes = t.remotes.join(", ");
                    let resp = resp.on_hover_text(format!(
                        "'{}' exists only on {} (deleted locally or never fetched).\nDouble-click to restore it, right-click for more",
                        t.name, remotes
                    ));
                    let resp = crate::icons::accessible(resp, egui::Role::Button, None, &format!("Remote tag {}", t.name));
                    if resp.hovered() {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        requested_action = Some(SidebarAction::SelectCommit(t.hash.clone()));
                    }

                    let first_remote = t.remotes.first().cloned().unwrap_or_else(|| "origin".to_string());
                    if resp.double_clicked() {
                        requested_action = Some(SidebarAction::FetchRemoteTag {
                            remote: first_remote.clone(),
                            tag: t.name.clone(),
                        });
                    }

                    let dim = COLOR_WARNING.linear_multiply(0.6);
                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0, row_rect.center().y - 7.0),
                        vec2(14.0, 14.0),
                    );
                    paint_codicon(painter, icon_rect, Codicon::Cloud, dim);
                    paint_row_label_and_badges(
                        painter,
                        row_rect,
                        0.0,
                        &t.name,
                        font_small(),
                        dim,
                        &[RowBadge::new(remotes.clone(), "☁", COLOR_TEXT_DIM).fill(Color32::TRANSPARENT)],
                    );

                    let tag_name = t.name.clone();
                    let on_origin = t.remotes.iter().any(|remote| remote == "origin");
                    resp.context_menu(|ui| {
                        ui.set_min_width(220.0);
                        if ui.button(format!("⬇ Restore Tag from {}", first_remote)).clicked() {
                            requested_action = Some(SidebarAction::FetchRemoteTag {
                                remote: first_remote.clone(),
                                tag: tag_name.clone(),
                            });
                            ui.close();
                        }
                        if ui.button("📋 Copy Tag Name").clicked() {
                            requested_action = Some(SidebarAction::CopyTagName(tag_name.clone()));
                            ui.close();
                        }
                        if on_origin {
                            ui.separator();
                            if ui.button(egui::RichText::new("🗑 Delete Tag from origin...").color(COLOR_DANGER)).clicked() {
                                requested_action = Some(SidebarAction::DeleteRemoteTagPrompt(tag_name.clone()));
                                ui.close();
                            }
                        }
                    });
                }
            });
            state.tags_open = body_opt.is_some();
            if add_tag_clicked {
                requested_action = Some(SidebarAction::CreateTagPrompt(repo.branch.clone().unwrap_or_else(|| "HEAD".to_string())));
            }
            ui.add_space(6.0);
        }

        // Worktrees (GitKraken: WORKTREES)
        {
            let mut add_wt_clicked = false;
            let worktrees_id = ui.make_persistent_id("sidebar_worktrees_section");
            let mut worktrees_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), worktrees_id, state.worktrees_open);
            if let Some(open) = toggle_all {
                worktrees_collapsing.set_open(open);
            }
            let mut worktrees_title_clicked = false;
            let mut worktrees_header = worktrees_collapsing.show_header(ui, |ui| {
                let header = render_collapsing_section_header(ui, Codicon::GitFork, "WORKTREES", repo.worktrees.len(), Some("Add worktree..."));
                add_wt_clicked |= header.add_clicked;
                worktrees_title_clicked = header.title_clicked;
            });
            if worktrees_title_clicked {
                worktrees_header.toggle();
            }
            let (_, _, body_opt) = worktrees_header.body(|ui| {
                if repo.worktrees.is_empty() {
                    ui.label(egui::RichText::new("  (No worktrees)").font(font_small()).color(COLOR_TEXT_DIM));
                }
                for wt in &repo.worktrees {
                    let display_name = wt.branch.clone().unwrap_or_else(|| {
                        std::path::Path::new(&wt.path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or(&wt.path)
                            .to_string()
                    });

                    if !filter_lower.is_empty()
                        && !display_name.to_lowercase().contains(&filter_lower)
                        && !wt.path.to_lowercase().contains(&filter_lower)
                    {
                        continue;
                    }

                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(row_rect, CornerRadius::same(3), COLOR_BG_HOVER);
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if resp.clicked() {
                        if !wt.hash.is_empty() {
                            requested_action = Some(SidebarAction::SelectCommit(wt.hash.clone()));
                        }
                    }

                    if resp.double_clicked() {
                        requested_action = Some(SidebarAction::OpenWorktree(wt.path.clone()));
                    }

                    let painter = ui.painter();
                    let icon_rect = Rect::from_min_size(
                        pos2(row_rect.left() + 4.0, row_rect.center().y - 7.0),
                        vec2(14.0, 14.0),
                    );
                    paint_codicon(painter, icon_rect, Codicon::GitFork, COLOR_ACCENT_CYAN);

                    let mut badges = Vec::new();
                    if wt.locked.is_some() {
                        badges.push(RowBadge::new("locked", "🔒", COLOR_WARNING));
                    }
                    if wt.current {
                        badges.push(RowBadge::new("current", "●", COLOR_SUCCESS));
                    } else if wt.main {
                        badges.push(
                            RowBadge::new("main", "M", COLOR_TEXT_MUTED).fill(COLOR_BG_TERTIARY),
                        );
                    }
                    paint_row_label_and_badges(
                        painter,
                        row_rect,
                        0.0,
                        &display_name,
                        font_small(),
                        if wt.current { COLOR_ACCENT_GREEN } else { COLOR_TEXT_PRIMARY },
                        &badges,
                    );

                    let wt_path = wt.path.clone();
                    let wt_hash = wt.hash.clone();
                    let is_main = wt.main;
                    let is_locked = wt.locked.is_some();
                    resp.context_menu(|ui| {
                        ui.set_min_width(200.0);
                        if ui.button("📂 Open Worktree in CtrlGit").clicked() {
                            requested_action = Some(SidebarAction::OpenWorktree(wt_path.clone()));
                            ui.close();
                        }
                        if !wt_hash.is_empty() {
                            if ui.button("● Select Commit in Graph").clicked() {
                                requested_action = Some(SidebarAction::SelectCommit(wt_hash.clone()));
                                ui.close();
                            }
                        }
                        ui.separator();
                        if is_locked {
                            if ui.button("🔓 Unlock Worktree").clicked() {
                                requested_action = Some(SidebarAction::UnlockWorktree(wt_path.clone()));
                                ui.close();
                            }
                        } else {
                            if ui.button("🔒 Lock Worktree...").clicked() {
                                requested_action = Some(SidebarAction::LockWorktreePrompt(wt_path.clone()));
                                ui.close();
                            }
                        }
                        if !is_main {
                            if ui.button("🗑 Remove Worktree").clicked() {
                                requested_action = Some(SidebarAction::RemoveWorktree { path: wt_path.clone(), force: false });
                                ui.close();
                            }
                            if ui.button("⚠ Force Remove Worktree").clicked() {
                                requested_action = Some(SidebarAction::RemoveWorktree { path: wt_path.clone(), force: true });
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button("📁 Reveal in File Manager").clicked() {
                            requested_action = Some(SidebarAction::RevealPath(wt_path.clone()));
                            ui.close();
                        }
                        if ui.button("💻 Open in Terminal").clicked() {
                            requested_action = Some(SidebarAction::TerminalPath(wt_path.clone()));
                            ui.close();
                        }
                        if ctrlgit_core::is_editor_available(&config.editor_command) {
                            let ed_name = if config.editor_command.trim().is_empty() { "Editor" } else { config.editor_command.trim() };
                            if ui.button(format!("📝 Open in {}", ed_name)).clicked() {
                                requested_action = Some(SidebarAction::EditorPath(wt_path.clone()));
                                ui.close();
                            }
                        }
                        if ui.button("📋 Copy Worktree Path").clicked() {
                            ui.ctx().copy_text(wt_path.clone());
                            ui.close();
                        }
                    });
                }
            });
            state.worktrees_open = body_opt.is_some();
            if add_wt_clicked {
                requested_action = Some(SidebarAction::AddWorktreePrompt);
            }
            ui.add_space(6.0);
        }

        // Keep the section visible even when empty so users can discover stash actions.
        let stashes_id = ui.make_persistent_id("sidebar_stashes_section");
        let mut stashes_collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), stashes_id, state.stashes_open);
        if let Some(open) = toggle_all {
            stashes_collapsing.set_open(open);
        }
        let mut add_stash_clicked = false;
        let mut stashes_title_clicked = false;
        let mut stashes_header = stashes_collapsing.show_header(ui, |ui| {
            let header = render_collapsing_section_header(ui, Codicon::Stash, "STASHES", repo.stashes.len(), Some("Stash changes..."));
            add_stash_clicked |= header.add_clicked;
            stashes_title_clicked = header.title_clicked;
        });
        if stashes_title_clicked {
            stashes_header.toggle();
        }
        let (_, _, body_opt) = stashes_header.body(|ui| {
            if repo.stashes.is_empty() {
                ui.label(egui::RichText::new("No stashes").font(font_small()).color(COLOR_TEXT_MUTED));
            } else {
                for s in &repo.stashes {
                    let (row_rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                    let resp = crate::icons::accessible(resp, egui::Role::Button, None, &format!("Stash {}", s.r#ref));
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
                        ui.label(egui::RichText::new(format!("Stash: {}", s.r#ref)).font(font_heading()).color(COLOR_ACCENT_PURPLE));
                        ui.label(egui::RichText::new(&s.message).font(font_small()).color(COLOR_TEXT_DIM));
                        ui.separator();
                        if ui.button("📥 Apply Stash (keep in list)").clicked() {
                            requested_action = Some(SidebarAction::ApplyStash(s.r#ref.clone()));
                            ui.close();
                        }
                        if ui.button("🍿 Pop Stash (apply & delete)").clicked() {
                            requested_action = Some(SidebarAction::PopStash(s.r#ref.clone()));
                            ui.close();
                        }
                        if ui.button("🌿 Branch from Stash...").clicked() {
                            requested_action = Some(SidebarAction::BranchFromStashPrompt(s.r#ref.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button(egui::RichText::new("🗑 Drop Stash").color(COLOR_DANGER)).clicked() {
                            requested_action = Some(SidebarAction::DropStash(s.r#ref.clone()));
                            ui.close();
                        }
                    });
                }
            }
            ui.separator();
            let clear_enabled = !repo.stashes.is_empty();
            if ui.add_enabled(clear_enabled, egui::Button::new("Clear all stashes").small()).clicked() {
                requested_action = Some(SidebarAction::ClearStashes);
            }
        });
        if add_stash_clicked {
            requested_action = Some(SidebarAction::StashPrompt);
        }
        state.stashes_open = body_opt.is_some();
    });


    if state.sections() != sections_before && remember_sections(state, config) {
        let _ = ctrlgit_core::config::save_config(config);
    }

    requested_action
}


// ---------------------------------------------------------------------------
// Row layout: icon on the left, badges pinned to the right, label in between.
// ---------------------------------------------------------------------------

/// Left edge of a row's label, after its 14px icon.
const ROW_LABEL_X: f32 = 24.0;
/// Label width kept before badges switch to their compact text.
const MIN_LABEL_WIDTH: f32 = 28.0;
const BADGE_GAP: f32 = 4.0;
const BADGE_PADDING: f32 = 10.0;

/// A status badge at the right of a sidebar row. `compact` is shown when the row is too narrow
/// for `full` (e.g. `SYNC` -> `✓`), so the badge never overlaps the icon or the label.
pub(crate) struct RowBadge {
    pub full: String,
    pub compact: String,
    pub color: Color32,
    pub fill: Color32,
    pub outlined: bool,
}

impl RowBadge {
    pub(crate) fn new(full: impl Into<String>, compact: impl Into<String>, color: Color32) -> Self {
        Self {
            full: full.into(),
            compact: compact.into(),
            color,
            fill: color.linear_multiply(0.18),
            outlined: false,
        }
    }

    pub(crate) fn outlined(mut self) -> Self {
        self.outlined = true;
        self
    }

    pub(crate) fn fill(mut self, fill: Color32) -> Self {
        self.fill = fill;
        self
    }
}

/// Decides how the badges fit in `available` px: whether they use their compact text and how
/// many leading badges must be dropped. The label shrinks first, down to `MIN_LABEL_WIDTH`,
/// then badges go compact, then the label may vanish, and only then badges are dropped
/// (leftmost first; the rightmost is the most important).
fn fit_badges(available: f32, full: &[f32], compact: &[f32]) -> (bool, usize) {
    let total = |widths: &[f32]| widths.iter().map(|w| w + BADGE_GAP).sum::<f32>();
    if total(full) + MIN_LABEL_WIDTH <= available {
        return (false, 0);
    }
    if total(compact) + MIN_LABEL_WIDTH <= available || total(compact) <= available {
        return (true, 0);
    }
    let mut first = 0;
    while first < compact.len() && total(&compact[first..]) > available {
        first += 1;
    }
    (true, first)
}

/// Paints a row's label and right-aligned badges. `right_reserved` is space already used at the
/// right edge (e.g. a remove button). The label is ellipsized instead of being cut mid-glyph.
pub(crate) fn paint_row_label_and_badges(
    painter: &egui::Painter,
    row_rect: Rect,
    right_reserved: f32,
    label: &str,
    label_font: egui::FontId,
    label_color: Color32,
    badges: &[RowBadge],
) {
    let left = row_rect.left() + ROW_LABEL_X;
    let right = row_rect.right() - 4.0 - right_reserved;
    let available = (right - left).max(0.0);
    let measure = |text: &str| {
        painter
            .layout_no_wrap(text.to_owned(), font_small(), Color32::WHITE)
            .size()
            .x
            + BADGE_PADDING
    };
    let full: Vec<f32> = badges.iter().map(|b| measure(&b.full)).collect();
    let compact: Vec<f32> = badges.iter().map(|b| measure(&b.compact)).collect();
    let (use_compact, first) = fit_badges(available, &full, &compact);

    let mut x = right;
    for index in (first..badges.len()).rev() {
        let badge = &badges[index];
        let (text, width) = if use_compact {
            (&badge.compact, compact[index])
        } else {
            (&badge.full, full[index])
        };
        let rect = Rect::from_min_size(pos2(x - width, row_rect.center().y - 8.0), vec2(width, 16.0));
        painter.rect_filled(rect, CornerRadius::same(3), badge.fill);
        if badge.outlined {
            painter.rect_stroke(
                rect,
                CornerRadius::same(3),
                Stroke::new(1.0, badge.color),
                egui::epaint::StrokeKind::Inside,
            );
        }
        painter.text(rect.center(), Align2::CENTER_CENTER, text, font_small(), badge.color);
        x -= width + BADGE_GAP;
    }

    let label_width = x - left;
    if label_width >= 8.0 {
        let mut job = egui::text::LayoutJob::single_section(
            label.to_owned(),
            egui::TextFormat::simple(label_font, label_color),
        );
        job.wrap = egui::text::TextWrapping {
            max_width: label_width,
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        let galley = painter.layout_job(job);
        let top = row_rect.center().y - galley.size().y / 2.0;
        painter.galley(pos2(left, top), galley, label_color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges_keep_their_place_and_the_label_gives_way_first() {
        let full = [40.0, 50.0];
        let compact = [16.0, 16.0];
        let total_full = 40.0 + 50.0 + 2.0 * BADGE_GAP;
        // Wide row: full badges, label keeps at least MIN_LABEL_WIDTH.
        assert_eq!(fit_badges(total_full + MIN_LABEL_WIDTH, &full, &compact), (false, 0));
        // Narrower: compact badges before the label disappears.
        assert_eq!(fit_badges(total_full + MIN_LABEL_WIDTH - 1.0, &full, &compact), (true, 0));
        // Room for both compact badges only: label hidden, badges stay.
        assert_eq!(fit_badges(40.0, &full, &compact), (true, 0));
        // Room for one: the leftmost badge is dropped, the rightmost stays.
        assert_eq!(fit_badges(25.0, &full, &compact), (true, 1));
        assert_eq!(fit_badges(0.0, &full, &compact), (true, 2));
    }

    /// Paints one row at `width` and returns every text with its screen rectangle.
    fn paint_row(width: f32, label: &str, badges: &[RowBadge]) -> Vec<(String, Rect, bool)> {
        let ctx = egui::Context::default();
        let row_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 22.0));
        let mut output = ctx.run_ui(Default::default(), |ui| {
            paint_row_label_and_badges(
                ui.painter(),
                row_rect,
                0.0,
                label,
                font_body(),
                COLOR_TEXT_PRIMARY,
                badges,
            );
        });
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.text().to_owned(),
                    Rect::from_min_size(text.pos, text.galley.rect.size()),
                    text.galley.elided,
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn narrow_rows_ellipsize_the_name_and_keep_badges_inside() {
        let long_name = "feature/a-really-long-branch-name-that-cannot-fit";
        for width in [260.0, 140.0, 90.0, 60.0] {
            let texts = paint_row(
                width,
                long_name,
                &[RowBadge::new("SYNC", "✓", COLOR_TEXT_MUTED)],
            );
            let badge = texts
                .iter()
                .find(|(text, _, _)| text == "SYNC" || text == "✓")
                .unwrap_or_else(|| panic!("badge missing at width {width}: {texts:?}"));
            assert!(badge.1.right() <= width, "badge leaves the row at {width}");
            assert!(badge.1.left() >= ROW_LABEL_X, "badge covers the icon at {width}");
            if let Some(label) = texts.iter().find(|(text, _, _)| text.starts_with("feature")) {
                assert!(label.2, "label is ellipsized at {width}");
                assert!(label.1.right() <= badge.1.left(), "label overlaps the badge at {width}");
            }
        }
        let wide = paint_row(260.0, long_name, &[RowBadge::new("SYNC", "✓", COLOR_TEXT_MUTED)]);
        assert!(wide.iter().any(|(text, _, _)| text == "SYNC"), "full badge on a wide row");
        let narrow = paint_row(60.0, long_name, &[RowBadge::new("SYNC", "✓", COLOR_TEXT_MUTED)]);
        assert!(narrow.iter().any(|(text, _, _)| text == "✓"), "compact badge on a narrow row");
    }

    #[test]
    fn section_state_round_trips_through_the_config() {
        let mut config = CtrlGitConfig::default();
        let defaults = SidebarState::with_saved_sections(&config);
        assert!(defaults.branches_open && !defaults.tags_open && !defaults.stashes_open);

        let mut state = SidebarState::default();
        state.branches_open = false;
        state.submodules_open = false;
        state.stashes_open = true;
        assert!(remember_sections(&state, &mut config));
        assert!(!remember_sections(&state, &mut config), "nothing to save the second time");
        assert_eq!(config.sidebar_open_sections.get("local"), Some(&false));
        assert_eq!(config.sidebar_open_sections.get("stashes"), Some(&true));

        let restored = SidebarState::with_saved_sections(&config);
        assert_eq!(restored.sections(), state.sections());
    }

    #[test]
    fn repository_category_can_be_collapsed_and_expanded_again() {
        let mut state = SidebarState::default();
        toggle_repo_group(&mut state, "Work");
        assert!(state.collapsed_repo_groups.contains("Work"));

        toggle_repo_group(&mut state, "Work");
        assert!(!state.collapsed_repo_groups.contains("Work"));
    }
}
