use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use crossbeam_channel::{unbounded, Receiver};
use gitardo_core::config::{load_config, GitardoConfig};
use gitardo_core::ops::*;
use gitardo_core::repo::{assemble_repo_state, get_commit_detail};
use gitardo_core::types::{CommitDetail, DiffSource, FileChange, Filter, RepoState, Scope};
use gitardo_core::watcher::{start_watcher, WatcherHandle};

use egui::{pos2, vec2, Align2, CornerRadius, Rect, Sense, Stroke};
use crate::graph::{render_graph_canvas, GraphAction, GraphCanvasState};
use crate::icons::*;
use crate::inspector::diff_view::{render_diff_viewer, DiffMode};
use crate::inspector::{render_inspector, InspectorAction, InspectorState};
use crate::modals::{
    render_cherry_pick_modal, render_preferences_modal, CherryPickModalItem, CherryPickModalState,
    PreferencesModalState,
};
use crate::sidebar::{render_sidebar, SidebarAction, SidebarState};
use crate::theme::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTab {
    Graph,
    Changes,
    Compare,
    Blame,
}

#[derive(Debug, Clone)]
pub enum PromptModal {
    CreateBranch { at: String, name: String },
    CreateTag { at: String, name: String },
    RenameBranch { old: String, new: String },
    RewordCommit { hash: String, message: String },
}

pub struct GitardoApp {
    pub repo_root: String,
    pub repo_state: Option<RepoState>,
    pub commit_limit: usize,
    pub config: GitardoConfig,
    pub selected_hashes: HashSet<String>,
    pub commit_detail: Option<CommitDetail>,

    // Tab Navigation & Filtering
    pub active_tab: AppTab,
    pub search_query: String,
    pub solo_branch: Option<String>,
    pub prompt_modal: Option<PromptModal>,

    // Compare tab state
    pub compare_base: String,
    pub compare_target: String,
    pub compare_diff: Option<String>,

    // Blame tab state
    pub blame_file: String,
    pub blame_output: Option<String>,

    // View states
    pub graph_state: GraphCanvasState,
    pub sidebar_state: SidebarState,
    pub inspector_state: InspectorState,
    pub cherry_pick_modal: CherryPickModalState,
    pub preferences_modal: PreferencesModalState,

    pub status_message: Option<(String, Instant)>,
    pub watcher_rx: Receiver<String>,
    pub _watcher_handle: Option<WatcherHandle>,

    pub is_refreshing: bool,
    pub refresh_tx: crossbeam_channel::Sender<RepoState>,
    pub refresh_rx: crossbeam_channel::Receiver<RepoState>,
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

        let (refresh_tx, refresh_rx) = unbounded();

        Self {
            repo_root: root_str,
            repo_state,
            commit_limit: limit,
            config,
            selected_hashes: HashSet::new(),
            commit_detail: None,

            active_tab: AppTab::Graph,
            search_query: String::new(),
            solo_branch: None,
            prompt_modal: None,

            compare_base: "HEAD~1".to_string(),
            compare_target: "HEAD".to_string(),
            compare_diff: None,

            blame_file: String::new(),
            blame_output: None,

            graph_state: GraphCanvasState::default(),
            sidebar_state: SidebarState::default(),
            inspector_state: InspectorState::default(),
            cherry_pick_modal: CherryPickModalState::default(),
            preferences_modal: PreferencesModalState::default(),

            status_message: None,
            watcher_rx: rx,
            _watcher_handle: watcher_handle,

            is_refreshing: false,
            refresh_tx,
            refresh_rx,
        }
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), Instant::now()));
    }

    pub fn refresh_state(&mut self) {
        if self.repo_root.is_empty() || self.is_refreshing {
            return;
        }
        self.is_refreshing = true;
        let root = self.repo_root.clone();
        let limit = self.commit_limit;
        let config = self.config.clone();
        let tx = self.refresh_tx.clone();

        let scope = self.solo_branch.as_ref().map(|b| {
            Scope::Refs {
                refs: vec![format!("refs/heads/{}", b)],
            }
        });
        let filter = if !self.search_query.trim().is_empty() {
            Some(Filter::Message {
                query: self.search_query.trim().to_string(),
            })
        } else {
            None
        };

        std::thread::Builder::new()
            .name("gitardo-bg-refresh".into())
            .spawn(move || {
                if let Ok(state) = assemble_repo_state(&root, limit, filter.as_ref(), scope.as_ref(), &config) {
                    let _ = tx.send(state);
                }
            })
            .ok();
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
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut should_refresh = false;
        while let Ok(_changed_path) = self.watcher_rx.try_recv() {
            should_refresh = true;
        }
        if should_refresh {
            self.refresh_state();
        }

        while let Ok(new_state) = self.refresh_rx.try_recv() {
            self.is_refreshing = false;
            self.repo_state = Some(new_state);
            self.set_status("Repository refreshed");
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Keyboard Shortcuts
        if ui.input(|i| (i.modifiers.command || i.modifiers.ctrl) && i.key_pressed(egui::Key::Z)) {
            match undo(&self.repo_root) {
                Ok(msg) => self.set_status(msg),
                Err(e) => self.set_status(format!("Undo failed: {}", e)),
            }
            self.refresh_state();
        }
        if ui.input(|i| i.key_pressed(egui::Key::F5)) {
            self.refresh_state();
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.prompt_modal.is_some() {
                self.prompt_modal = None;
            } else if self.inspector_state.selected_file.is_some() {
                self.inspector_state.selected_file = None;
                self.inspector_state.diff_content = None;
            } else if self.selected_hashes.len() > 1 {
                self.selected_hashes.clear();
                if let Some(ref d) = self.commit_detail {
                    self.selected_hashes.insert(d.hash.clone());
                }
            }
        }

        // Top Toolbar & Menu Bar (GitKraken Layout)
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

                ui.separator();

                // Tab Navigation (GitKraken Codicon Tabs)
                let changes_count = self.repo_state.as_ref().map(|r| r.changes).unwrap_or(0);

                if render_tab_item(ui, self.active_tab == AppTab::Graph, Codicon::GitCommit, "Graph", None) {
                    self.active_tab = AppTab::Graph;
                }
                if render_tab_item(ui, self.active_tab == AppTab::Changes, Codicon::DiffUnified, "Changes", Some(changes_count)) {
                    self.active_tab = AppTab::Changes;
                }
                if render_tab_item(ui, self.active_tab == AppTab::Compare, Codicon::GitCompare, "Compare", None) {
                    self.active_tab = AppTab::Compare;
                }
                if render_tab_item(ui, self.active_tab == AppTab::Blame, Codicon::Search, "Blame", None) {
                    self.active_tab = AppTab::Blame;
                }

                // Search Box with Codicon and instant enter/refresh
                ui.add_space(8.0);
                let (search_icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                paint_codicon(ui.painter(), search_icon_rect, Codicon::Search, COLOR_TEXT_MUTED);

                let search_resp = ui.add(
                    egui::TextEdit::singleline(&mut self.search_query)
                        .desired_width(170.0)
                        .hint_text("Filter commits..."),
                );
                if search_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.refresh_state();
                }

                // Right-aligned Git Action Buttons (Vector Codicons)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if codicon_icon_button(ui, Codicon::Settings, 14.0, "Preferences").clicked() {
                        self.preferences_modal.is_open = true;
                    }
                    if codicon_icon_button(ui, Codicon::Refresh, 14.0, "Refresh (F5)").clicked() {
                        self.refresh_state();
                    }
                    ui.separator();
                    if codicon_button(ui, Codicon::Undo, "Undo").on_hover_text("Undo last action (Ctrl+Z)").clicked() {
                        match undo(&self.repo_root) {
                            Ok(msg) => self.set_status(msg),
                            Err(e) => self.set_status(format!("Undo failed: {}", e)),
                        }
                        self.refresh_state();
                    }
                    if codicon_button(ui, Codicon::Stash, "Stash").on_hover_text("Quick Stash All").clicked() {
                        let _ = stash_push(&self.repo_root, None, false, Some("Gitardo quick stash"));
                        self.set_status("Stashed working directory");
                        self.refresh_state();
                    }
                    if codicon_button(ui, Codicon::RepoPush, "Push").on_hover_text("Push to remote").clicked() {
                        match push(&self.repo_root, None) {
                            Ok(_) => self.set_status("Pushed successfully"),
                            Err(e) => self.set_status(format!("Push failed: {}", e)),
                        }
                        self.refresh_state();
                    }
                    if codicon_button(ui, Codicon::RepoPull, "Pull").on_hover_text("Pull latest commits").clicked() {
                        match pull(&self.repo_root, None) {
                            Ok(_) => self.set_status("Pulled successfully"),
                            Err(e) => self.set_status(format!("Pull failed: {}", e)),
                        }
                        self.refresh_state();
                    }
                    if codicon_button(ui, Codicon::RepoFetch, "Fetch").on_hover_text("Fetch all remotes").clicked() {
                        match fetch(&self.repo_root) {
                            Ok(_) => self.set_status("Fetched all remotes"),
                            Err(e) => self.set_status(format!("Fetch failed: {}", e)),
                        }
                        self.refresh_state();
                    }
                });
            });
        });

        // Solo Mode & Filter Banner
        if self.solo_branch.is_some() || !self.search_query.trim().is_empty() {
            egui::Panel::top("filter_banner").show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(ref solo) = self.solo_branch {
                        ui.label(egui::RichText::new("🎯 Solo Mode:").strong().color(COLOR_ACCENT_CYAN));
                        ui.label(egui::RichText::new(format!("Only history of '{}'", solo)).color(COLOR_TEXT_PRIMARY));
                        if ui.small_button("✕ Exit Solo Mode").clicked() {
                            self.solo_branch = None;
                            self.refresh_state();
                        }
                        ui.separator();
                    }
                    if !self.search_query.trim().is_empty() {
                        ui.label(egui::RichText::new("🔍 Filter:").strong().color(COLOR_ACCENT_YELLOW));
                        let count = self.repo_state.as_ref().map(|r| r.rows.len()).unwrap_or(0);
                        ui.label(egui::RichText::new(format!("\"{}\" ({} commits)", self.search_query.trim(), count)).color(COLOR_TEXT_PRIMARY));
                        if ui.small_button("✕ Clear Filter").clicked() {
                            self.search_query.clear();
                            self.refresh_state();
                        }
                    }
                });
            });
        }

        // Git Bisect Banner
        enum BisectBannerAction {
            Good,
            Bad,
            Abort,
        }
        let mut bisect_action = None;

        if let Some(ref repo) = self.repo_state {
            if let Some(ref bisect) = repo.bisect {
                egui::Panel::top("bisect_banner").show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("🔀 Git Bisect Active").strong().color(COLOR_WARNING));
                        if let Some(ref bad) = bisect.bad {
                            ui.label(egui::RichText::new(format!("Bad: {}", &bad[..7.min(bad.len())])).font(font_small()).color(COLOR_DANGER));
                        }
                        if !bisect.good.is_empty() {
                            let good_str = bisect.good.iter().map(|g| &g[..7.min(g.len())]).collect::<Vec<_>>().join(", ");
                            ui.label(egui::RichText::new(format!("Good: {}", good_str)).font(font_small()).color(COLOR_SUCCESS));
                        }
                        if let Some(steps) = bisect.suspects {
                            ui.label(egui::RichText::new(format!("(~{} steps left)", steps)).font(font_small()).color(COLOR_TEXT_MUTED));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("⏹ Abort Bisect").clicked() {
                                bisect_action = Some(BisectBannerAction::Abort);
                            }
                            if ui.button("✗ Mark Bad").clicked() {
                                bisect_action = Some(BisectBannerAction::Bad);
                            }
                            if ui.button("✓ Mark Good").clicked() {
                                bisect_action = Some(BisectBannerAction::Good);
                            }
                        });
                    });
                });
            }
        }

        if let Some(act) = bisect_action {
            match act {
                BisectBannerAction::Abort => {
                    let _ = bisect_reset(&self.repo_root);
                    self.set_status("Bisect aborted");
                    self.refresh_state();
                }
                BisectBannerAction::Bad => {
                    let _ = bisect_bad(&self.repo_root, None);
                    self.set_status("Marked commit as bad");
                    self.refresh_state();
                }
                BisectBannerAction::Good => {
                    let _ = bisect_good(&self.repo_root, None);
                    self.set_status("Marked commit as good");
                    self.refresh_state();
                }
            }
        }

        // Bottom Status Bar
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&self.repo_root).font(font_small()).color(COLOR_TEXT_DIM));

                if let Some(ref state) = self.repo_state {
                    if let Some(ref branch) = state.branch {
                        ui.separator();
                        let (icon_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                        paint_codicon(ui.painter(), icon_rect, Codicon::GitBranch, COLOR_SUCCESS);
                        ui.label(egui::RichText::new(branch).font(font_small()).color(COLOR_SUCCESS).strong());
                    }
                    if let Some(ref parent) = state.parent_repo {
                        ui.separator();
                        let (icon_rect, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                        paint_codicon(ui.painter(), icon_rect, Codicon::Folder, COLOR_WARNING);
                        ui.label(egui::RichText::new(format!("Submodule of {}", parent.name)).font(font_small()).color(COLOR_WARNING));
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some((ref msg, time)) = self.status_message {
                        if time.elapsed() < Duration::from_secs(5) {
                            ui.label(egui::RichText::new(msg).font(font_small()).color(COLOR_INFO));
                        }
                    }
                });
            });
        });

        let mut next_open_repo = None;

        // Left Sidebar (Branches, Remotes, Submodules, Tags, Stashes)
        egui::Panel::left("sidebar_panel")
            .resizable(true)
            .default_size(240.0)
            .show(ui, |ui| {
                if let Some(ref repo) = self.repo_state {
                    if let Some(action) = render_sidebar(ui, &mut self.sidebar_state, repo) {
                        match action {
                            SidebarAction::SelectCommit(hash) => {
                                self.select_commit(hash);
                                self.active_tab = AppTab::Graph;
                            }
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
                            SidebarAction::RenameBranchPrompt(old) => {
                                self.prompt_modal = Some(PromptModal::RenameBranch { old, new: String::new() });
                            }
                            SidebarAction::CreateBranchPrompt(at) => {
                                self.prompt_modal = Some(PromptModal::CreateBranch { at, name: String::new() });
                            }
                            SidebarAction::CreateTagPrompt(at) => {
                                self.prompt_modal = Some(PromptModal::CreateTag { at, name: String::new() });
                            }
                            SidebarAction::SoloBranch(branch) => {
                                self.solo_branch = Some(branch);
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
                            SidebarAction::PushTag(name) => {
                                match push_tag(&self.repo_root, &name) {
                                    Ok(_) => self.set_status(format!("Pushed tag '{}'", name)),
                                    Err(e) => self.set_status(format!("Push tag failed: {}", e)),
                                }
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
                            SidebarAction::RevealPath(path) => {
                                let _ = open::that(&path);
                            }
                            SidebarAction::TerminalPath(path) => {
                                let _ = open::that(&path);
                            }
                            SidebarAction::MergeBranch(branch) => {
                                match merge(&self.repo_root, &branch) {
                                    Ok(_) => {
                                        self.set_status(format!("Merged '{}'", branch));
                                        self.refresh_state();
                                    }
                                    Err(e) => self.set_status(format!("Merge failed: {}", e)),
                                }
                            }
                            SidebarAction::RebaseOnto(branch) => {
                                match rebase(&self.repo_root, &branch, None) {
                                    Ok(_) => {
                                        self.set_status(format!("Rebased onto '{}'", branch));
                                        self.refresh_state();
                                    }
                                    Err(e) => self.set_status(format!("Rebase failed: {}", e)),
                                }
                            }
                            SidebarAction::PullBranch => {
                                match pull(&self.repo_root, None) {
                                    Ok(_) => {
                                        self.set_status("Pulled latest changes");
                                        self.refresh_state();
                                    }
                                    Err(e) => self.set_status(format!("Pull failed: {}", e)),
                                }
                            }
                            SidebarAction::PushBranch => {
                                match push(&self.repo_root, None) {
                                    Ok(_) => {
                                        self.set_status("Pushed to remote");
                                        self.refresh_state();
                                    }
                                    Err(e) => self.set_status(format!("Push failed: {}", e)),
                                }
                            }
                            SidebarAction::CopyBranchName(name) => {
                                ui.ctx().copy_text(name.clone());
                                self.set_status(format!("Copied branch name: {}", name));
                            }
                            SidebarAction::CopyTagName(name) => {
                                ui.ctx().copy_text(name.clone());
                                self.set_status(format!("Copied tag name: {}", name));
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

        // Main Center Content based on Active Tab
        match self.active_tab {
            AppTab::Graph => {
                // Right Inspector Panel
                egui::Panel::right("inspector_panel")
                    .resizable(true)
                    .default_size(340.0)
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
                                            let is_staged = self.repo_state.as_ref().map(|r| r.working.staged.iter().any(|f| f.path == file.path)).unwrap_or(false);
                                            if is_staged {
                                                DiffSource::Staged
                                            } else {
                                                DiffSource::Unstaged
                                            }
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
                                    InspectorAction::DiscardAll => {
                                        let _ = discard_all(&self.repo_root);
                                        self.set_status("Discarded all working tree changes");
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
                                    InspectorAction::RewordCommitPrompt { hash, current_msg } => {
                                        self.prompt_modal = Some(PromptModal::RewordCommit { hash, message: current_msg });
                                    }
                                    InspectorAction::CopyHash(hash) => {
                                        ui.ctx().copy_text(hash.clone());
                                        self.set_status(format!("Copied {}", hash));
                                    }
                                }
                            }
                        }
                    });

                // Central View: Center-Stage Diff Viewer OR Graph Canvas
                egui::CentralPanel::default().show(ui, |ui| {
                    if let (Some(file), Some(diff)) = (&self.inspector_state.selected_file, &self.inspector_state.diff_content) {
                        let mut close_diff = false;
                        ui.vertical(|ui| {
                            // Center-Stage Diff Top Bar
                            ui.horizontal(|ui| {
                                if codicon_button(ui, Codicon::GitCommit, "Back to Graph").on_hover_text("Return to commit graph (Esc)").clicked() {
                                    close_diff = true;
                                }
                                ui.separator();

                                let status_color = match file.status.as_str() {
                                    "A" => COLOR_SUCCESS,
                                    "D" => COLOR_DANGER,
                                    "M" => COLOR_WARNING,
                                    "R" => COLOR_ACCENT_PURPLE,
                                    _ => COLOR_TEXT_MUTED,
                                };
                                let (b_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                ui.painter().rect_filled(b_rect, CornerRadius::same(3), status_color.linear_multiply(0.2));
                                ui.painter().rect_stroke(b_rect, CornerRadius::same(3), Stroke::new(1.0, status_color), egui::epaint::StrokeKind::Inside);
                                ui.painter().text(b_rect.center(), Align2::CENTER_CENTER, &file.status, font_small(), status_color);

                                ui.label(egui::RichText::new(&file.path).font(font_heading()).strong());

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if codicon_icon_button(ui, Codicon::Close, 14.0, "Close diff (Esc)").clicked() {
                                        close_diff = true;
                                    }
                                    ui.separator();
                                    if codicon_icon_button(ui, Codicon::DiffSplit, 14.0, "Side-by-Side Diff").clicked() {
                                        self.inspector_state.diff_mode = DiffMode::SideBySide;
                                    }
                                    if codicon_icon_button(ui, Codicon::DiffUnified, 14.0, "Unified Diff").clicked() {
                                        self.inspector_state.diff_mode = DiffMode::Unified;
                                    }
                                    ui.label(egui::RichText::new("Mode:").font(font_small()).color(COLOR_TEXT_DIM));
                                });
                            });
                            ui.separator();

                            // Diff Viewer Full Width/Height Body
                            render_diff_viewer(ui, diff, &file.path, &mut self.inspector_state.diff_mode);
                        });

                        if close_diff {
                            self.inspector_state.selected_file = None;
                            self.inspector_state.diff_content = None;
                        }
                    } else if let Some(ref repo) = self.repo_state {
                        let branch_colors = self.config.graph_branch_label_colors;
                        if let Some(action) = render_graph_canvas(
                            ui,
                            &mut self.graph_state,
                            repo,
                            &self.selected_hashes,
                            branch_colors,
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
                                GraphAction::SelectRange(hash) => {
                                    if let Some(start_idx) = self.graph_state.last_clicked_index {
                                        if let Some(end_idx) = repo.rows.iter().position(|r| r.hash == hash) {
                                            let (min, max) = (start_idx.min(end_idx), start_idx.max(end_idx));
                                            for idx in min..=max {
                                                if let Some(r) = repo.rows.get(idx) {
                                                    self.selected_hashes.insert(r.hash.clone());
                                                }
                                            }
                                        }
                                    }
                                    self.select_commit(hash);
                                }
                                GraphAction::Checkout(hash) => {
                                    let _ = checkout(&self.repo_root, &hash, false, false);
                                    self.refresh_state();
                                }
                                GraphAction::CreateBranchPrompt(hash) => {
                                    self.prompt_modal = Some(PromptModal::CreateBranch { at: hash, name: String::new() });
                                }
                                GraphAction::CreateTagPrompt(hash) => {
                                    self.prompt_modal = Some(PromptModal::CreateTag { at: hash, name: String::new() });
                                }
                                GraphAction::CompareCommits { from, to } => {
                                    self.compare_base = from.clone();
                                    self.compare_target = to.clone();
                                    self.active_tab = AppTab::Compare;
                                    if let Ok(diff) = get_compare_diff(&self.repo_root, &from, &to) {
                                        self.compare_diff = Some(diff);
                                    }
                                }
                                GraphAction::StashChanges => {
                                    let _ = stash_push(&self.repo_root, None, false, Some("Gitardo quick stash"));
                                    self.set_status("Stashed uncommitted changes");
                                    self.refresh_state();
                                }
                                GraphAction::StashStaged => {
                                    let _ = stash_push(&self.repo_root, None, true, Some("Gitardo staged stash"));
                                    self.set_status("Stashed staged changes");
                                    self.refresh_state();
                                }
                                GraphAction::StageAll => {
                                    let _ = stage_all(&self.repo_root);
                                    self.set_status("Staged all changes");
                                    self.refresh_state();
                                }
                                GraphAction::UnstageAll => {
                                    let _ = unstage_all(&self.repo_root);
                                    self.set_status("Unstaged all changes");
                                    self.refresh_state();
                                }
                                GraphAction::DiscardAll => {
                                    let _ = discard_all(&self.repo_root);
                                    self.set_status("Discarded all working tree changes");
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
                                GraphAction::Merge(hash) => {
                                    match merge(&self.repo_root, &hash) {
                                        Ok(_) => {
                                            self.set_status(format!("Merged commit {}", &hash[..7.min(hash.len())]));
                                            self.refresh_state();
                                        }
                                        Err(e) => self.set_status(format!("Merge failed: {}", e)),
                                    }
                                }
                                GraphAction::Rebase(hash) => {
                                    match rebase(&self.repo_root, &hash, None) {
                                        Ok(_) => {
                                            self.set_status(format!("Rebased onto {}", &hash[..7.min(hash.len())]));
                                            self.refresh_state();
                                        }
                                        Err(e) => self.set_status(format!("Rebase failed: {}", e)),
                                    }
                                }
                                GraphAction::Reset { hash, mode } => {
                                    match reset(&self.repo_root, &hash, &mode) {
                                        Ok(_) => {
                                            self.set_status(format!("Reset ({}) to {}", mode, &hash[..7.min(hash.len())]));
                                            self.refresh_state();
                                        }
                                        Err(e) => self.set_status(format!("Reset failed: {}", e)),
                                    }
                                }
                                GraphAction::BisectGood(hash) => {
                                    match bisect_good(&self.repo_root, Some(&hash)) {
                                        Ok(_) => {
                                            self.set_status(format!("Marked {} as good", &hash[..7.min(hash.len())]));
                                            self.refresh_state();
                                        }
                                        Err(e) => self.set_status(format!("Bisect good failed: {}", e)),
                                    }
                                }
                                GraphAction::BisectBad(hash) => {
                                    match bisect_bad(&self.repo_root, Some(&hash)) {
                                        Ok(_) => {
                                            self.set_status(format!("Marked {} as bad", &hash[..7.min(hash.len())]));
                                            self.refresh_state();
                                        }
                                        Err(e) => self.set_status(format!("Bisect bad failed: {}", e)),
                                    }
                                }
                                GraphAction::CopySubject(subject) => {
                                    ui.ctx().copy_text(subject);
                                    self.set_status("Copied commit message");
                                }
                                GraphAction::CopySha(hash) => {
                                    ui.ctx().copy_text(hash.clone());
                                    self.set_status(format!("Copied {}", hash));
                                }
                                GraphAction::OpenWorkingChanges => {
                                    self.selected_hashes.clear();
                                    self.selected_hashes.insert("WORKTREE".to_string());
                                    self.commit_detail = None;
                                    self.inspector_state.selected_file = None;
                                    self.inspector_state.diff_content = None;
                                }
                                GraphAction::LoadMore => {
                                    if !self.is_refreshing && repo.has_more {
                                        self.commit_limit += 100;
                                        self.refresh_state();
                                    }
                                }
                            }
                        }
                    } else {
                        ui.centered_and_justified(|ui| {
                            ui.label(egui::RichText::new("Open a Git repository to start").font(font_heading()).color(COLOR_TEXT_DIM));
                        });
                    }
                });
            }
            AppTab::Changes => {
                // GitKraken-Style Staging Workspace
                egui::CentralPanel::default().show(ui, |ui| {
                    if let Some(ref repo) = self.repo_state {
                        let staged = repo.working.staged.clone();
                        let unstaged = repo.working.unstaged.clone();

                        enum ChangesAction {
                            Commit { message: String, amend: bool },
                            StageAll,
                            UnstageAll,
                            Stage(String),
                            Unstage(String),
                            Discard(String),
                            SelectDiff(FileChange, DiffSource),
                        }

                        let mut action: Option<ChangesAction> = None;
                        let selected_file_path = self.inspector_state.selected_file.as_ref().map(|x| x.path.clone());

                        ui.columns(2, |columns| {
                            // Left column: Staged & Unstaged lists + Commit Box
                            let left_ui = &mut columns[0];
                            left_ui.vertical(|ui| {
                                ui.heading("Working Changes");
                                ui.separator();

                                // Commit Box
                                ui.group(|ui| {
                                    ui.label(egui::RichText::new("Commit Message").font(font_small()).color(COLOR_TEXT_MUTED));
                                    ui.add(
                                        egui::TextEdit::multiline(&mut self.inspector_state.commit_message)
                                            .desired_rows(3)
                                            .hint_text("Commit summary..."),
                                    );
                                    ui.horizontal(|ui| {
                                        ui.checkbox(&mut self.inspector_state.amend, "Amend");
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            let can_commit = !self.inspector_state.commit_message.trim().is_empty()
                                                && (!staged.is_empty() || self.inspector_state.amend);
                                            if ui.add_enabled(can_commit, egui::Button::new("Commit Changes")).clicked() {
                                                action = Some(ChangesAction::Commit {
                                                    message: self.inspector_state.commit_message.clone(),
                                                    amend: self.inspector_state.amend,
                                                });
                                                self.inspector_state.commit_message.clear();
                                            }
                                        });
                                    });
                                });

                                ui.add_space(8.0);

                                // Staged Files
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(format!("Staged Changes ({})", staged.len())).strong().color(COLOR_SUCCESS));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if !staged.is_empty() && ui.button("Unstage All").clicked() {
                                            action = Some(ChangesAction::UnstageAll);
                                        }
                                    });
                                });

                                egui::ScrollArea::vertical().id_salt("staged_scroll").max_height(180.0).show(ui, |ui| {
                                    for f in &staged {
                                        ui.horizontal(|ui| {
                                            ui.colored_label(COLOR_SUCCESS, &f.status);
                                            if ui.selectable_label(selected_file_path.as_deref() == Some(&f.path), &f.path).clicked() {
                                                action = Some(ChangesAction::SelectDiff(f.clone(), DiffSource::Staged));
                                            }
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.small_button("-").on_hover_text("Unstage").clicked() {
                                                    action = Some(ChangesAction::Unstage(f.path.clone()));
                                                }
                                            });
                                        });
                                    }
                                });

                                ui.add_space(8.0);
                                ui.separator();

                                // Unstaged Files
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(format!("Unstaged Changes ({})", unstaged.len())).strong().color(COLOR_WARNING));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if !unstaged.is_empty() && ui.button("Stage All").clicked() {
                                            action = Some(ChangesAction::StageAll);
                                        }
                                    });
                                });

                                egui::ScrollArea::vertical().id_salt("unstaged_scroll").show(ui, |ui| {
                                    for f in &unstaged {
                                        ui.horizontal(|ui| {
                                            ui.colored_label(COLOR_WARNING, &f.status);
                                            if ui.selectable_label(selected_file_path.as_deref() == Some(&f.path), &f.path).clicked() {
                                                action = Some(ChangesAction::SelectDiff(f.clone(), DiffSource::Unstaged));
                                            }
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.small_button("✕").on_hover_text("Discard").clicked() {
                                                    action = Some(ChangesAction::Discard(f.path.clone()));
                                                }
                                                if ui.small_button("+").on_hover_text("Stage").clicked() {
                                                    action = Some(ChangesAction::Stage(f.path.clone()));
                                                }
                                            });
                                        });
                                    }
                                });
                            });

                            // Right column: Diff View
                            let right_ui = &mut columns[1];
                            right_ui.vertical(|ui| {
                                if let Some(ref sel) = self.inspector_state.selected_file {
                                    let diff_text = self.inspector_state.diff_content.as_deref().unwrap_or("");
                                    render_diff_viewer(ui, diff_text, &sel.path, &mut self.inspector_state.diff_mode);
                                } else {
                                    ui.centered_and_justified(|ui| {
                                        ui.label(egui::RichText::new("Select a file to view diff").color(COLOR_TEXT_DIM));
                                    });
                                }
                            });
                        });

                        if let Some(act) = action {
                            match act {
                                ChangesAction::Commit { message, amend } => {
                                    let _ = commit_changes(&self.repo_root, &message, amend);
                                    self.set_status("Committed");
                                    self.refresh_state();
                                }
                                ChangesAction::StageAll => {
                                    let _ = stage_all(&self.repo_root);
                                    self.refresh_state();
                                }
                                ChangesAction::UnstageAll => {
                                    let _ = unstage_all(&self.repo_root);
                                    self.refresh_state();
                                }
                                ChangesAction::Stage(path) => {
                                    let _ = stage_files(&self.repo_root, &[path]);
                                    self.refresh_state();
                                }
                                ChangesAction::Unstage(path) => {
                                    let _ = unstage_files(&self.repo_root, &[path]);
                                    self.refresh_state();
                                }
                                ChangesAction::Discard(path) => {
                                    let _ = discard_files(&self.repo_root, &[path]);
                                    self.refresh_state();
                                }
                                ChangesAction::SelectDiff(f, source) => {
                                    self.inspector_state.selected_file = Some(f.clone());
                                    if let Ok(diff) = get_file_diff(&self.repo_root, &source, &f.path, &f.status) {
                                        self.inspector_state.diff_content = Some(diff);
                                    }
                                }
                            }
                        }
                    }
                });
            }
            AppTab::Compare => {
                // Branch / Commit Comparison View
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label("Base Ref:");
                            ui.text_edit_singleline(&mut self.compare_base);
                            ui.label("Target Ref:");
                            ui.text_edit_singleline(&mut self.compare_target);

                            if ui.button("⇄ Compare Revisions").clicked() {
                                match get_compare_diff(&self.repo_root, &self.compare_base, &self.compare_target) {
                                    Ok(diff) => self.compare_diff = Some(diff),
                                    Err(e) => self.set_status(format!("Compare failed: {}", e)),
                                }
                            }
                        });

                        ui.separator();

                        if let Some(ref diff) = self.compare_diff {
                            render_diff_viewer(ui, diff, "Comparison Diff", &mut self.inspector_state.diff_mode);
                        } else {
                            ui.centered_and_justified(|ui| {
                                ui.label(egui::RichText::new("Select Base and Target refs and click Compare").color(COLOR_TEXT_DIM));
                            });
                        }
                    });
                });
            }
            AppTab::Blame => {
                // Interactive Git Blame View
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label("File Path:");
                            ui.text_edit_singleline(&mut self.blame_file);
                            if ui.button("Browse...").clicked() {
                                if let Some(f) = rfd::FileDialog::new().set_directory(&self.repo_root).pick_file() {
                                    if let Ok(rel) = f.strip_prefix(&self.repo_root) {
                                        self.blame_file = rel.to_string_lossy().to_string();
                                    } else {
                                        self.blame_file = f.to_string_lossy().to_string();
                                    }
                                }
                            }
                            if ui.button("Run Blame").clicked() && !self.blame_file.is_empty() {
                                match get_blame(&self.repo_root, &self.blame_file) {
                                    Ok(out) => self.blame_output = Some(out),
                                    Err(e) => self.set_status(format!("Blame failed: {}", e)),
                                }
                            }
                        });

                        ui.separator();

                        if let Some(ref blame) = self.blame_output {
                            egui::ScrollArea::both().show(ui, |ui| {
                                ui.label(egui::RichText::new(blame).font(font_code()));
                            });
                        } else {
                            ui.centered_and_justified(|ui| {
                                ui.label(egui::RichText::new("Enter a file path and click Run Blame").color(COLOR_TEXT_DIM));
                            });
                        }
                    });
                });
            }
        }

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

        if let Some(msg) = render_prompt_modal(&ctx, &mut self.prompt_modal, &self.repo_root) {
            self.set_status(msg);
            self.refresh_state();
        }

        render_preferences_modal(&ctx, &mut self.preferences_modal, &mut self.config);
    }
}

fn render_prompt_modal(
    ctx: &egui::Context,
    modal: &mut Option<PromptModal>,
    repo_root: &str,
) -> Option<String> {
    let mut status_update = None;
    let mut close = false;

    if let Some(m) = modal.as_mut() {
        let title = match m {
            PromptModal::CreateBranch { .. } => "Create Branch",
            PromptModal::CreateTag { .. } => "Create Tag",
            PromptModal::RenameBranch { .. } => "Rename Branch",
            PromptModal::RewordCommit { .. } => "Reword Commit",
        };

        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_min_width(320.0);
                match m {
                    PromptModal::CreateBranch { at, name } => {
                        let short_at = &at[..7.min(at.len())];
                        ui.label(egui::RichText::new(format!("Create new branch starting at {}", short_at)).color(COLOR_TEXT_DIM));
                        ui.add_space(6.0);
                        ui.label("Branch name:");
                        let text_resp = ui.text_edit_singleline(name);
                        text_resp.request_focus();
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !name.trim().is_empty() {
                            match create_branch(repo_root, name.trim(), at, true) {
                                Ok(_) => status_update = Some(format!("Created and checked out '{}'", name.trim())),
                                Err(e) => status_update = Some(format!("Error: {}", e)),
                            }
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let valid = !name.trim().is_empty();
                                if ui.add_enabled(valid, egui::Button::new("Create & Checkout")).clicked() {
                                    match create_branch(repo_root, name.trim(), at, true) {
                                        Ok(_) => status_update = Some(format!("Created and checked out '{}'", name.trim())),
                                        Err(e) => status_update = Some(format!("Error: {}", e)),
                                    }
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::CreateTag { at, name } => {
                        let short_at = &at[..7.min(at.len())];
                        ui.label(egui::RichText::new(format!("Create tag at {}", short_at)).color(COLOR_TEXT_DIM));
                        ui.add_space(6.0);
                        ui.label("Tag name:");
                        let text_resp = ui.text_edit_singleline(name);
                        text_resp.request_focus();
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !name.trim().is_empty() {
                            match create_tag(repo_root, name.trim(), at, None) {
                                Ok(_) => status_update = Some(format!("Created tag '{}'", name.trim())),
                                Err(e) => status_update = Some(format!("Error: {}", e)),
                            }
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let valid = !name.trim().is_empty();
                                if ui.add_enabled(valid, egui::Button::new("Create Tag")).clicked() {
                                    match create_tag(repo_root, name.trim(), at, None) {
                                        Ok(_) => status_update = Some(format!("Created tag '{}'", name.trim())),
                                        Err(e) => status_update = Some(format!("Error: {}", e)),
                                    }
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RenameBranch { old, new } => {
                        ui.label(egui::RichText::new(format!("Rename branch '{}'", old)).color(COLOR_TEXT_DIM));
                        ui.add_space(6.0);
                        ui.label("New name:");
                        let text_resp = ui.text_edit_singleline(new);
                        text_resp.request_focus();
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !new.trim().is_empty() {
                            match rename_branch(repo_root, old, new.trim()) {
                                Ok(_) => status_update = Some(format!("Renamed '{}' to '{}'", old, new.trim())),
                                Err(e) => status_update = Some(format!("Error: {}", e)),
                            }
                            close = true;
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let valid = !new.trim().is_empty();
                                if ui.add_enabled(valid, egui::Button::new("Rename Branch")).clicked() {
                                    match rename_branch(repo_root, old, new.trim()) {
                                        Ok(_) => status_update = Some(format!("Renamed '{}' to '{}'", old, new.trim())),
                                        Err(e) => status_update = Some(format!("Error: {}", e)),
                                    }
                                    close = true;
                                }
                            });
                        });
                    }
                    PromptModal::RewordCommit { hash, message } => {
                        let short_hash = &hash[..7.min(hash.len())];
                        ui.label(egui::RichText::new(format!("Reword HEAD commit {}", short_hash)).color(COLOR_TEXT_DIM));
                        ui.add_space(6.0);
                        ui.label("Commit message:");
                        ui.add(egui::TextEdit::multiline(message).desired_rows(4));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let valid = !message.trim().is_empty();
                                if ui.add_enabled(valid, egui::Button::new("Save Message")).clicked() {
                                    match reword_commit(repo_root, hash, message.trim()) {
                                        Ok(_) => status_update = Some("Reworded commit message".to_string()),
                                        Err(e) => status_update = Some(format!("Reword failed: {}", e)),
                                    }
                                    close = true;
                                }
                            });
                        });
                    }
                }
            });
    }

    if close {
        *modal = None;
    }

    status_update
}

fn render_tab_item(ui: &mut egui::Ui, active: bool, icon: Codicon, label: &str, badge: Option<usize>) -> bool {
    let padding = vec2(8.0, 4.0);
    let icon_size = 14.0;
    let font = font_body();
    let text_size = ui.painter().layout_no_wrap(label.to_string(), font.clone(), egui::Color32::WHITE).size();
    let has_badge = badge.map(|c| c > 0).unwrap_or(false);
    let badge_w = if has_badge { 24.0 } else { 0.0 };

    let total_w = icon_size + 6.0 + text_size.x + badge_w + padding.x * 2.0;
    let total_h = 24.0;

    let (rect, resp) = ui.allocate_exact_size(vec2(total_w, total_h), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let (bg, fg) = if active {
            (COLOR_BG_SELECTED, COLOR_TEXT_BRIGHT)
        } else if resp.hovered() {
            (COLOR_BG_HOVER, COLOR_TEXT_PRIMARY)
        } else {
            (egui::Color32::TRANSPARENT, COLOR_TEXT_MUTED)
        };

        if active || resp.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(3), bg);
        }

        let icon_rect = Rect::from_min_size(
            pos2(rect.left() + padding.x, rect.center().y - icon_size * 0.5),
            vec2(icon_size, icon_size),
        );
        paint_codicon(ui.painter(), icon_rect, icon, if active { COLOR_ACCENT } else { fg });

        let text_pos = pos2(icon_rect.right() + 6.0, rect.center().y);
        ui.painter().text(text_pos, Align2::LEFT_CENTER, label, font, fg);

        if let Some(count) = badge {
            if count > 0 {
                let count_str = count.to_string();
                let b_rect = Rect::from_min_size(
                    pos2(rect.right() - padding.x - 20.0, rect.center().y - 8.0),
                    vec2(20.0, 16.0),
                );
                ui.painter().rect_filled(b_rect, CornerRadius::same(8), COLOR_ACCENT);
                ui.painter().text(b_rect.center(), Align2::CENTER_CENTER, &count_str, font_small(), egui::Color32::WHITE);
            }
        }
    }
    resp.clicked()
}
