use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use crossbeam_channel::{unbounded, Receiver};
use gitardo_core::config::{load_config, GitardoConfig};
use gitardo_core::ops::*;
use gitardo_core::repo::{assemble_repo_state, get_commit_detail};
use gitardo_core::types::{CommitDetail, DiffSource, RepoState};
use gitardo_core::watcher::{start_watcher, WatcherHandle};

use crate::graph::{render_graph_canvas, GraphAction, GraphCanvasState};
use crate::inspector::{render_inspector, InspectorAction, InspectorState};
use crate::modals::{
    render_cherry_pick_modal, render_preferences_modal, CherryPickModalItem, CherryPickModalState,
    PreferencesModalState,
};
use crate::sidebar::{render_sidebar, SidebarAction, SidebarState};
use crate::theme::*;

pub struct GitardoApp {
    pub repo_root: String,
    pub repo_state: Option<RepoState>,
    pub commit_limit: usize,
    pub config: GitardoConfig,
    pub selected_hashes: HashSet<String>,
    pub commit_detail: Option<CommitDetail>,

    pub graph_state: GraphCanvasState,
    pub sidebar_state: SidebarState,
    pub inspector_state: InspectorState,
    pub cherry_pick_modal: CherryPickModalState,
    pub preferences_modal: PreferencesModalState,

    pub status_message: Option<(String, Instant)>,
    pub watcher_rx: Receiver<String>,
    pub _watcher_handle: Option<WatcherHandle>,
}

impl GitardoApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_repo: Option<PathBuf>) -> Self {
        configure_theme(&cc.egui_ctx);

        let config = load_config();
        let limit = config.initial_load_commits as usize;

        let root_str = initial_repo
            .and_then(|p| p.canonicalize().ok())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| {
                std::env::current_dir()
                    .map(|d| d.to_string_lossy().to_string())
                    .unwrap_or_default()
            });

        let (tx, rx) = unbounded();
        let watcher_handle = if !root_str.is_empty() {
            start_watcher(&root_str, tx).ok()
        } else {
            None
        };

        let repo_state = if !root_str.is_empty() {
            assemble_repo_state(&root_str, limit, None, None, &config).ok()
        } else {
            None
        };

        Self {
            repo_root: root_str,
            repo_state,
            commit_limit: limit,
            config,
            selected_hashes: HashSet::new(),
            commit_detail: None,

            graph_state: GraphCanvasState::default(),
            sidebar_state: SidebarState::default(),
            inspector_state: InspectorState::default(),
            cherry_pick_modal: CherryPickModalState::default(),
            preferences_modal: PreferencesModalState::default(),

            status_message: None,
            watcher_rx: rx,
            _watcher_handle: watcher_handle,
        }
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), Instant::now()));
    }

    pub fn refresh_state(&mut self) {
        if self.repo_root.is_empty() {
            return;
        }
        if let Ok(state) = assemble_repo_state(
            &self.repo_root,
            self.commit_limit,
            None,
            None,
            &self.config,
        ) {
            self.repo_state = Some(state);
            self.set_status("Repository refreshed");
        }
    }

    pub fn open_repository(&mut self, path: String) {
        self.repo_root = path.clone();
        self.selected_hashes.clear();
        self.commit_detail = None;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;

        let (tx, rx) = unbounded();
        self._watcher_handle = start_watcher(&path, tx).ok();
        self.watcher_rx = rx;

        self.refresh_state();
    }

    fn select_commit(&mut self, hash: String) {
        self.selected_hashes.clear();
        self.selected_hashes.insert(hash.clone());

        if let Ok(detail) = get_commit_detail(&self.repo_root, &hash) {
            self.commit_detail = detail;
            self.inspector_state.selected_file = None;
            self.inspector_state.diff_content = None;
        }
    }
}

impl eframe::App for GitardoApp {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut should_refresh = false;
        while let Ok(_changed_path) = self.watcher_rx.try_recv() {
            should_refresh = true;
        }
        if should_refresh {
            self.refresh_state();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Top Menu Bar
        egui::Panel::top("top_menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Open Repository...").clicked() {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            self.open_repository(folder.to_string_lossy().to_string());
                        }
                        ui.close();
                    }
                    if ui.button("Preferences...").clicked() {
                        self.preferences_modal.is_open = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Quit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });

                ui.menu_button("Repository", |ui| {
                    if ui.button("Fetch All").clicked() {
                        let _ = fetch(&self.repo_root);
                        self.refresh_state();
                        ui.close();
                    }
                    if ui.button("Pull").clicked() {
                        let _ = pull(&self.repo_root, None);
                        self.refresh_state();
                        ui.close();
                    }
                    if ui.button("Push").clicked() {
                        let _ = push(&self.repo_root, None);
                        self.refresh_state();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Refresh (F5)").clicked() {
                        self.refresh_state();
                        ui.close();
                    }
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("⚙").on_hover_text("Preferences").clicked() {
                        self.preferences_modal.is_open = true;
                    }
                    if ui.button("⟳").on_hover_text("Refresh repository").clicked() {
                        self.refresh_state();
                    }
                });
            });
        });

        // Bottom Status Bar
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&self.repo_root).font(font_small()).color(COLOR_TEXT_DIM));

                if let Some(ref state) = self.repo_state {
                    if let Some(ref branch) = state.branch {
                        ui.label(egui::RichText::new(format!("| {}", branch)).font(font_small()).color(COLOR_ACCENT_GREEN));
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some((ref msg, time)) = self.status_message {
                        if time.elapsed() < Duration::from_secs(5) {
                            ui.label(egui::RichText::new(msg).font(font_small()).color(COLOR_ACCENT_CYAN));
                        }
                    }
                });
            });
        });

        let mut next_open_repo = None;

        // Left Sidebar
        egui::Panel::left("sidebar_panel")
            .resizable(true)
            .default_size(220.0)
            .show(ui, |ui| {
                if let Some(ref repo) = self.repo_state {
                    if let Some(action) = render_sidebar(ui, &mut self.sidebar_state, repo) {
                        match action {
                            SidebarAction::CheckoutBranch(branch) => {
                                let update_sub = self.config.submodules_update_on_checkout;
                                let recurse_sub = self.config.submodules_recurse;
                                match checkout(&self.repo_root, &branch, update_sub, recurse_sub) {
                                    Ok(_) => {
                                        self.set_status(format!("Checked out {}", branch));
                                        self.refresh_state();
                                    }
                                    Err(e) => self.set_status(format!("Error: {}", e)),
                                }
                            }
                            SidebarAction::DeleteBranch(name) => {
                                let _ = delete_branch(&self.repo_root, &name, false);
                                self.refresh_state();
                            }
                            SidebarAction::RenameBranch { old, new } => {
                                let _ = rename_branch(&self.repo_root, &old, &new);
                                self.refresh_state();
                            }
                            SidebarAction::DeleteRemoteBranch(name) => {
                                let _ = delete_remote_branch(&self.repo_root, &name);
                                self.refresh_state();
                            }
                            SidebarAction::CheckoutTag(hash) => {
                                self.select_commit(hash);
                            }
                            SidebarAction::DeleteTag(name) => {
                                let _ = delete_tag(&self.repo_root, &name);
                                self.refresh_state();
                            }
                            SidebarAction::UpdateSubmodule { path, recursive } => {
                                let _ = update_submodules(&self.repo_root, Some(&[path]), recursive);
                                self.refresh_state();
                            }
                            SidebarAction::OpenSubmodule(full_path) => {
                                next_open_repo = Some(full_path);
                            }
                            SidebarAction::OpenParentRepo(parent_root) => {
                                next_open_repo = Some(parent_root);
                            }
                            SidebarAction::ApplyStash(r) => {
                                let _ = stash_apply(&self.repo_root, &r);
                                self.refresh_state();
                            }
                            SidebarAction::PopStash(r) => {
                                let _ = stash_pop(&self.repo_root, &r);
                                self.refresh_state();
                            }
                            SidebarAction::DropStash(r) => {
                                let _ = stash_drop(&self.repo_root, &r);
                                self.refresh_state();
                            }
                        }
                    }
                } else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(30.0);
                        ui.label(egui::RichText::new("No repository opened").color(COLOR_TEXT_DIM));
                        if ui.button("Open Folder...").clicked() {
                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                next_open_repo = Some(folder.to_string_lossy().to_string());
                            }
                        }
                    });
                }
            });

        if let Some(p) = next_open_repo {
            self.open_repository(p);
        }

        // Right Inspector Panel
        egui::Panel::right("inspector_panel")
            .resizable(true)
            .default_size(320.0)
            .show(ui, |ui| {
                if let Some(ref repo) = self.repo_state {
                    if let Some(action) = render_inspector(
                        ui,
                        &mut self.inspector_state,
                        repo,
                        self.commit_detail.as_ref(),
                    ) {
                        match action {
                            InspectorAction::SelectFile(file) => {
                                self.inspector_state.selected_file = Some(file.clone());
                                let diff_source = if let Some(ref d) = self.commit_detail {
                                    DiffSource::Commit {
                                        hash: d.hash.clone(),
                                        parent: d.parents.first().cloned(),
                                    }
                                } else {
                                    DiffSource::Worktree
                                };
                                if let Ok(diff) = get_file_diff(&self.repo_root, &diff_source, &file.path, &file.status) {
                                    self.inspector_state.diff_content = Some(diff);
                                }
                            }
                            InspectorAction::StageFiles(paths) => {
                                let _ = stage_files(&self.repo_root, &paths);
                                self.refresh_state();
                            }
                            InspectorAction::UnstageFiles(paths) => {
                                let _ = unstage_files(&self.repo_root, &paths);
                                self.refresh_state();
                            }
                            InspectorAction::DiscardFiles(paths) => {
                                let _ = discard_files(&self.repo_root, &paths);
                                self.refresh_state();
                            }
                            InspectorAction::Commit { message, amend } => {
                                match commit_changes(&self.repo_root, &message, amend) {
                                    Ok(_) => {
                                        self.set_status("Changes committed");
                                        self.refresh_state();
                                    }
                                    Err(e) => self.set_status(format!("Commit failed: {}", e)),
                                }
                            }
                            InspectorAction::CopyHash(hash) => {
                                ui.ctx().copy_text(hash.clone());
                                self.set_status(format!("Copied {}", hash));
                            }
                        }
                    }
                }
            });

        // Central Panel: Graph View
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(ref repo) = self.repo_state {
                if let Some(action) = render_graph_canvas(
                    ui,
                    &mut self.graph_state,
                    repo,
                    &self.selected_hashes,
                ) {
                    match action {
                        GraphAction::SelectCommit(hash) => {
                            self.select_commit(hash);
                        }
                        GraphAction::ToggleSelectCommit(hash) => {
                            if self.selected_hashes.contains(&hash) {
                                self.selected_hashes.remove(&hash);
                            } else {
                                self.selected_hashes.insert(hash);
                            }
                        }
                        GraphAction::Checkout(hash) => {
                            let _ = checkout(&self.repo_root, &hash, false, false);
                            self.refresh_state();
                        }
                        GraphAction::CreateBranch(hash) => {
                            let _ = create_branch(&self.repo_root, "feature-branch", &hash, true);
                            self.refresh_state();
                        }
                        GraphAction::CreateTag(hash) => {
                            let _ = create_tag(&self.repo_root, "new-tag", &hash, None);
                            self.refresh_state();
                        }
                        GraphAction::CherryPick(hashes) => {
                            let mut items = Vec::new();
                            for h in &hashes {
                                let subject = repo
                                    .rows
                                    .iter()
                                    .find(|r| &r.hash == h)
                                    .map(|r| r.subject.clone())
                                    .unwrap_or_default();
                                items.push(CherryPickModalItem {
                                    hash: h.clone(),
                                    subject: subject.clone(),
                                    action: "pick".to_string(),
                                    message: subject,
                                });
                            }
                            self.cherry_pick_modal.items = items;
                            self.cherry_pick_modal.is_open = true;
                        }
                        GraphAction::Revert(hashes) => {
                            let _ = revert_multiple(&self.repo_root, &hashes);
                            self.refresh_state();
                        }
                        GraphAction::CopySha(hash) => {
                            ui.ctx().copy_text(hash.clone());
                            self.set_status(format!("Copied {}", hash));
                        }
                        GraphAction::LoadMore => {
                            self.commit_limit += 100;
                            self.refresh_state();
                        }
                    }
                }
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label(egui::RichText::new("Open a Git repository to start").font(font_heading()).color(COLOR_TEXT_DIM));
                });
            }
        });

        // Modals
        if let Some(items) = render_cherry_pick_modal(&ctx, &mut self.cherry_pick_modal) {
            match interactive_cherry_pick(&self.repo_root, &items) {
                Ok(_) => {
                    self.set_status("Cherry-pick completed");
                    self.refresh_state();
                }
                Err(e) => self.set_status(format!("Cherry-pick failed: {}", e)),
            }
        }

        render_preferences_modal(&ctx, &mut self.preferences_modal, &mut self.config);
    }
}
