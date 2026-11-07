use crate::buttons::*;
use crate::icons::*;
use crate::theme::*;
use ctrlgit_core::config::{
    APP_VERSION, CONFIG_SCHEMA_VERSION, CtrlGitConfig, export_config_to_path, get_config_path,
    import_config_from_path, save_config,
};
use ctrlgit_core::git_exec;
use ctrlgit_core::mergetool::{
    MERGE_TOOL_PRESETS, effective_merge_tool, merge_tool_name, merge_tool_program,
};
use ctrlgit_core::types::RepoState;
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    General,
    Appearance,
    GitIdentity,
    Integrations,
    GraphView,
    SubmodulesWorktrees,
    GitLfs,
    DiffBlame,
    Editor,
    Confirmations,
    AiAssistant,
    Shortcuts,
}

impl SettingsCategory {
    pub fn all() -> &'static [SettingsCategory] {
        &[
            SettingsCategory::General,
            SettingsCategory::Appearance,
            SettingsCategory::GitIdentity,
            SettingsCategory::Integrations,
            SettingsCategory::GraphView,
            SettingsCategory::SubmodulesWorktrees,
            SettingsCategory::GitLfs,
            SettingsCategory::DiffBlame,
            SettingsCategory::Editor,
            SettingsCategory::Confirmations,
            SettingsCategory::AiAssistant,
            SettingsCategory::Shortcuts,
        ]
    }

    pub fn title(&self) -> &'static str {
        match self {
            SettingsCategory::General => "General",
            SettingsCategory::Appearance => "Appearance",
            SettingsCategory::GitIdentity => "Git & Identity",
            SettingsCategory::Integrations => "Cloud & Forge Integrations",
            SettingsCategory::GraphView => "Graph View",
            SettingsCategory::SubmodulesWorktrees => "Submodules & Worktrees",
            SettingsCategory::GitLfs => "Git LFS",
            SettingsCategory::DiffBlame => "Diff & Blame",
            SettingsCategory::Editor => "Editor & Line Endings",
            SettingsCategory::Confirmations => "Confirmations",
            SettingsCategory::AiAssistant => "AI Assistant",
            SettingsCategory::Shortcuts => "Shortcuts (Cheat Sheet)",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            SettingsCategory::General => {
                "Core repository workflows, default actions, and workspace preferences"
            }
            SettingsCategory::Appearance => {
                "Visual theme, panel dimensions, and layout configurations"
            }
            SettingsCategory::GitIdentity => {
                "Git author signatures, email identity, and branch naming conventions"
            }
            SettingsCategory::Integrations => {
                "Connect GitHub, GitLab, and Azure DevOps accounts, manage Personal Access Tokens (PAT), and test connections"
            }
            SettingsCategory::GraphView => {
                "Commit graph pagination, column visibility, and lane color palette"
            }
            SettingsCategory::SubmodulesWorktrees => {
                "Submodule update automation and worktree storage templates"
            }
            SettingsCategory::GitLfs => {
                "Large File Storage (LFS) tracking, auto-prune, and file locks"
            }
            SettingsCategory::DiffBlame => {
                "Comparison diff presentation style and inline git blame behavior"
            }
            SettingsCategory::Editor => {
                "Code font size, tab width, line endings and Git's CRLF conversion"
            }
            SettingsCategory::Confirmations => {
                "Ask before discarding changes, resetting, or deleting stashes"
            }
            SettingsCategory::AiAssistant => {
                "The provider, models and limits of AI commit messages and of Auto-resolve with AI"
            }
            SettingsCategory::Shortcuts => {
                "Comprehensive cheatsheet of keyboard shortcuts and navigation gestures"
            }
        }
    }

    pub fn icon(&self) -> Codicon {
        match self {
            SettingsCategory::General => Codicon::Settings,
            SettingsCategory::Appearance => Codicon::Eye,
            SettingsCategory::GitIdentity => Codicon::Account,
            SettingsCategory::Integrations => Codicon::GitFork,
            SettingsCategory::GraphView => Codicon::GitCommit,
            SettingsCategory::SubmodulesWorktrees => Codicon::GitBranch,
            SettingsCategory::GitLfs => Codicon::Cloud,
            SettingsCategory::DiffBlame => Codicon::DiffUnified,
            SettingsCategory::Editor => Codicon::Code,
            SettingsCategory::Confirmations => Codicon::Warning,
            SettingsCategory::AiAssistant => Codicon::Edit,
            SettingsCategory::Shortcuts => Codicon::Keyboard,
        }
    }
}

/// A Git LFS command the Settings page asks for. The app runs it on its job queue, like the
/// same commands from the palette: each one starts `git lfs`, and most of them go to the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LfsAction {
    Install,
    /// Prune, keeping the objects of the commits of the last so many days.
    Prune(u32),
    Pull,
    FetchAll,
    Track(String),
    Untrack(String),
    /// Unlock a file; `force` takes away someone else's lock.
    Unlock {
        path: String,
        force: bool,
    },
}

impl LfsAction {
    /// What the status bar says while it runs.
    pub fn label(&self) -> String {
        match self {
            Self::Install => "Initializing Git LFS in repository".to_string(),
            Self::Prune(_) => "Pruning local Git LFS objects".to_string(),
            Self::Pull => "Pulling Git LFS files".to_string(),
            Self::FetchAll => "Fetching all Git LFS objects".to_string(),
            Self::Track(pattern) => format!("Tracking '{pattern}' with Git LFS"),
            Self::Untrack(pattern) => format!("Untracking '{pattern}' from Git LFS"),
            Self::Unlock { path, force: false } => format!("Unlocking LFS file '{path}'"),
            Self::Unlock { path, force: true } => format!("Force-unlocking LFS file '{path}'"),
        }
    }

    /// Runs the command in `root` (on a worker thread) and says how it went.
    pub fn run(&self, root: &str) -> Result<String, String> {
        use ctrlgit_core::ops;
        let said = |out: String, empty: &str, prefix: &str| {
            if out.trim().is_empty() {
                empty.to_string()
            } else {
                format!("{prefix}: {}", out.trim())
            }
        };
        match self {
            Self::Install => ops::lfs_install(root)
                .map(|_| "Initialized Git LFS in repository".to_string())
                .map_err(|e| format!("LFS init failed: {e}")),
            Self::Prune(days) => ops::lfs_prune(root, *days)
                .map(|out| {
                    said(
                        out,
                        "LFS cache pruned (no unreferenced objects)",
                        "LFS prune complete",
                    )
                })
                .map_err(|e| format!("LFS prune failed: {e}")),
            Self::Pull => ops::lfs_pull(root)
                .map(|out| said(out, "LFS pull completed", "LFS pull"))
                .map_err(|e| format!("LFS pull failed: {e}")),
            Self::FetchAll => ops::lfs_fetch_all(root)
                .map(|out| said(out, "LFS fetch all completed", "LFS fetch"))
                .map_err(|e| format!("LFS fetch failed: {e}")),
            Self::Track(pattern) => ops::lfs_track(root, pattern)
                .map(|_| format!("Tracking '{pattern}' in Git LFS (.gitattributes)"))
                .map_err(|e| format!("Failed to track '{pattern}': {e}")),
            Self::Untrack(pattern) => ops::lfs_untrack(root, pattern)
                .map(|_| format!("Untracked '{pattern}' from Git LFS"))
                .map_err(|e| format!("Untrack failed: {e}")),
            Self::Unlock { path, force } => ops::lfs_unlock(root, path, *force)
                .map(|_| {
                    if *force {
                        format!("Unlocked '{path}' (forced)")
                    } else {
                        format!("Unlocked '{path}'")
                    }
                })
                .map_err(|e| format!("Unlock failed: {e}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ForgeTab {
    #[default]
    GitHub,
    GitLab,
    AzureDevOps,
    Custom,
}

pub struct SettingsState {
    pub active_category: SettingsCategory,
    pub forge_active_tab: ForgeTab,
    pub forge_test_status: Option<Result<String, String>>,
    pub forge_test_loading: bool,
    pub forge_test_rx: Option<crossbeam_channel::Receiver<Result<String, String>>>,
    pub forge_show_token: bool,
    pub custom_host_input: String,
    pub custom_token_input: String,
    pub search_query: String,
    pub last_saved_time: Option<Instant>,
    pub feedback_message: Option<(String, Instant)>,
    /// *Reset Defaults* was pressed and waits for its confirmation.
    pub confirm_reset: bool,
    /// *Clear All Recent Repositories* was pressed and waits for its confirmation.
    pub confirm_clear_repositories: bool,
    pub git_name_input: String,
    pub git_email_input: String,
    pub clone_folder_input: String,
    pub editor_command_input: String,
    pub merge_tool_input: String,
    /// Which merge tool presets are installed, checked once when Settings opens (it scans PATH).
    pub merge_tools_installed: Vec<bool>,
    /// The configured merge tool's resolved program, for the command being edited.
    pub merge_tool_detected: Option<(String, Option<String>)>,
    /// `core.autocrlf` of the repository and the global config, read once per repository (git
    /// runs a process per read) as `(repo_root, local, global)`.
    pub autocrlf: Option<(String, Option<String>, Option<String>)>,
    pub request_clone_folder_picker: bool,
    pub request_export_settings_picker: bool,
    pub request_import_settings_picker: bool,
    pub git_executable_input: String,
    pub request_git_executable_picker: bool,
    /// **Forget Saved Credentials** was clicked: the app forgets them (`askpass::AskpassServer`).
    pub request_forget_credentials: bool,
    /// Whether the custom git path names a file, checked when the path changes rather than
    /// every frame: `(path, is_file)`.
    pub git_executable_check: Option<(String, bool)>,
    /// The git on PATH, looked up the first time the page shows it rather than every frame
    /// (a PATH search; core keeps only a found one).
    pub system_git: Option<Option<std::path::PathBuf>>,
    pub ai_test_status: Option<Result<String, String>>,
    pub ai_test_loading: bool,
    pub ai_test_rx: Option<crossbeam_channel::Receiver<Result<String, String>>>,
    pub lfs_pattern_input: String,
    pub cached_lfs_state: Option<(String, ctrlgit_core::ops::LfsState)>,
    /// The full LFS state with the server's locks (`git lfs locks` asks the server), read on a
    /// thread: the page shows the local state until it arrives.
    pub lfs_state_rx: Option<crossbeam_channel::Receiver<(String, ctrlgit_core::ops::LfsState)>>,
    /// An LFS command clicked on the page, for the app to queue ([`LfsAction`]).
    pub request_lfs_action: Option<LfsAction>,
    /// LFS commands queued from the page and not answered yet: their buttons wait meanwhile.
    pub lfs_actions_pending: usize,
    /// The lock whose Force Unlock was clicked, waiting for the page's confirmation.
    pub lfs_force_unlock_confirm: Option<String>,
    /// The frame the Git LFS page last showed in: coming back to it reads the state again.
    pub lfs_page_seen_pass: u64,
    pub initialized: bool,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            active_category: SettingsCategory::General,
            forge_active_tab: ForgeTab::GitHub,
            forge_test_status: None,
            forge_test_loading: false,
            forge_test_rx: None,
            forge_show_token: false,
            custom_host_input: String::new(),
            custom_token_input: String::new(),
            search_query: String::new(),
            last_saved_time: None,
            feedback_message: None,
            confirm_reset: false,
            confirm_clear_repositories: false,
            git_name_input: String::new(),
            git_email_input: String::new(),
            clone_folder_input: String::new(),
            editor_command_input: String::new(),
            merge_tool_input: String::new(),
            merge_tools_installed: Vec::new(),
            merge_tool_detected: None,
            autocrlf: None,
            request_clone_folder_picker: false,
            request_export_settings_picker: false,
            request_import_settings_picker: false,
            git_executable_input: String::new(),
            request_forget_credentials: false,
            request_git_executable_picker: false,
            git_executable_check: None,
            system_git: None,
            ai_test_status: None,
            ai_test_loading: false,
            ai_test_rx: None,
            lfs_pattern_input: String::new(),
            cached_lfs_state: None,
            lfs_state_rx: None,
            request_lfs_action: None,
            lfs_actions_pending: 0,
            lfs_force_unlock_confirm: None,
            lfs_page_seen_pass: 0,
            initialized: false,
        }
    }
}

impl SettingsState {
    /// Asks the app to run an LFS command; the page waits for [`Self::lfs_action_done`].
    fn queue_lfs_action(&mut self, action: LfsAction) {
        self.request_lfs_action = Some(action);
        self.lfs_actions_pending += 1;
    }

    /// An LFS command queued from the page has finished: says how, and reads the repository's
    /// LFS state again the next time the page shows it.
    pub fn lfs_action_done(&mut self, action: &LfsAction, result: &Result<String, String>) {
        self.lfs_actions_pending = self.lfs_actions_pending.saturating_sub(1);
        let message = match result {
            Ok(message) | Err(message) => message.clone(),
        };
        self.feedback_message = Some((message, Instant::now()));
        if let (Ok(_), LfsAction::Track(pattern)) = (result, action)
            && self.lfs_pattern_input.trim() == pattern
        {
            self.lfs_pattern_input.clear();
        }
        // Every command can change what the page shows: patterns, locks, files downloaded.
        self.cached_lfs_state = None;
    }

    pub fn sync_inputs_from_config(&mut self, config: &CtrlGitConfig) {
        self.clone_folder_input = config.clone_default_folder.clone();
        self.editor_command_input = config.editor_command.clone();
        self.merge_tool_input = config.merge_tool_command.clone();
        self.merge_tool_detected = None;
        self.git_executable_input = config.git_executable_path.clone();
    }

    pub fn export_settings_to_path(
        &mut self,
        config: &CtrlGitConfig,
        path: &std::path::Path,
    ) -> Result<(), String> {
        match export_config_to_path(config, path) {
            Ok(()) => {
                let msg = format!("Exported settings to {}", path.display());
                self.feedback_message = Some((msg, Instant::now()));
                Ok(())
            }
            Err(err) => {
                let msg = format!("Failed to export settings: {err}");
                self.feedback_message = Some((msg.clone(), Instant::now()));
                Err(msg)
            }
        }
    }

    pub fn import_settings_from_path(
        &mut self,
        ctx: &egui::Context,
        config: &mut CtrlGitConfig,
        path: &std::path::Path,
    ) -> Result<(), String> {
        match import_config_from_path(path, Some(config)) {
            Ok(report) => {
                *config = report.config;
                self.sync_inputs_from_config(config);
                crate::theme::apply_zoom(ctx, config.ui_zoom_factor);
                apply_theme(ctx, &resolve_config_theme(config));
                set_editor_settings(config.editor_font_size, config.editor_tab_size);
                crate::theme::set_ui_font_size(ctx, config.ui_font_size);
                let _ = save_config(config);
                self.last_saved_time = Some(Instant::now());
                let msg = if report.had_warnings {
                    format!(
                        "Imported settings (schema v{}, invalid values repaired)",
                        report.source_schema_version
                    )
                } else {
                    format!(
                        "Imported settings from {} (schema v{})",
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
                        report.source_schema_version
                    )
                };
                self.feedback_message = Some((msg, Instant::now()));
                Ok(())
            }
            Err(err) => {
                let msg = format!("Failed to import settings: {err}");
                self.feedback_message = Some((msg.clone(), Instant::now()));
                Err(msg)
            }
        }
    }
}

/// Renders the left sidebar navigation for the Settings workbench
pub fn render_settings_sidebar(ui: &mut Ui, state: &mut SettingsState, config: &mut CtrlGitConfig) {
    ui.vertical(|ui| {
        // Sidebar Header
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            paint_codicon(ui.painter(), icon_rect, Codicon::Settings, accent());
            ui.label(
                egui::RichText::new("Settings")
                    .font(font_heading())
                    .strong()
                    .color(text_bright()),
            );
        });
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Preferences & Options")
                    .font(font_small())
                    .color(text_muted()),
            );
        });
        ui.add_space(8.0);
        ui.separator();

        // Search Settings Input
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let width = ui.available_width() - 6.0;
            crate::toolbar::filter_field(
                ui,
                &mut state.search_query,
                "🔍 Filter settings...",
                width,
            );
        });
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);

        // Categories List
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for cat in SettingsCategory::all() {
                    let is_selected = state.active_category == *cat;
                    let full_w = ui.available_width() - 8.0;
                    let item_h = 32.0;

                    let (rect, resp) = ui.allocate_exact_size(vec2(full_w, item_h), Sense::click());
                    let hovered = resp.hovered();

                    if ui.is_rect_visible(rect) {
                        let bg = if is_selected {
                            bg_selected()
                        } else if hovered {
                            bg_hover()
                        } else {
                            Color32::TRANSPARENT
                        };

                        if bg != Color32::TRANSPARENT {
                            ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
                        }

                        if is_selected {
                            // Left accent bar
                            let bar_rect = Rect::from_min_max(
                                pos2(rect.left(), rect.top() + 4.0),
                                pos2(rect.left() + 3.0, rect.bottom() - 4.0),
                            );
                            ui.painter()
                                .rect_filled(bar_rect, CornerRadius::same(1), accent());
                        }

                        // Icon
                        let icon_color = if is_selected {
                            info()
                        } else if hovered {
                            text_bright()
                        } else {
                            text_primary()
                        };
                        let icon_rect = Rect::from_min_size(
                            pos2(rect.left() + 10.0, rect.center().y - 7.0),
                            vec2(14.0, 14.0),
                        );
                        paint_codicon(ui.painter(), icon_rect, cat.icon(), icon_color);

                        // Title
                        let text_color = if is_selected || hovered {
                            text_bright()
                        } else {
                            text_primary()
                        };
                        let text_pos = pos2(icon_rect.right() + 8.0, rect.center().y);
                        ui.painter().text(
                            text_pos,
                            Align2::LEFT_CENTER,
                            cat.title(),
                            font_body(),
                            text_color,
                        );
                    }

                    if resp.clicked() {
                        state.active_category = *cat;
                    }
                }

                ui.add_space(20.0);
                ui.separator();
                ui.add_space(8.0);

                // Bottom utilities
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "CtrlGit v{} · Schema v{}",
                            APP_VERSION, CONFIG_SCHEMA_VERSION
                        ))
                        .font(font_small())
                        .color(text_muted()),
                    );
                });
                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    if ui
                        .button("📁 Config Folder")
                        .on_hover_text("Open configuration directory in OS file manager")
                        .clicked()
                    {
                        let config_file = get_config_path();
                        if let Some(parent) = config_file.parent() {
                            let _ = open::that_detached(parent);
                        }
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    if ui
                        .button("📤 Export Settings…")
                        .on_hover_text(
                            "Export all settings and custom themes to a versioned JSON file",
                        )
                        .clicked()
                    {
                        state.request_export_settings_picker = true;
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    if ui
                        .button("📥 Import Settings…")
                        .on_hover_text("Import settings and custom themes from a JSON file")
                        .clicked()
                    {
                        state.request_import_settings_picker = true;
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    if !state.confirm_reset
                        && ui
                            .button("↺ Reset Defaults")
                            .on_hover_text("Reset all application settings to factory defaults")
                            .clicked()
                    {
                        state.confirm_reset = true;
                    }
                });
                // Asked in place: the preferences cannot be brought back.
                let mut reset_now = false;
                if state.confirm_reset {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(
                                "Reset every preference to its default? Repositories, categories, trusted repositories and forge accounts are kept.",
                            )
                            .color(warning()),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        if ui.button("Cancel").clicked() {
                            state.confirm_reset = false;
                        }
                        if ui.button("Reset preferences").clicked() {
                            state.confirm_reset = false;
                            reset_now = true;
                        }
                    });
                }
                if reset_now {
                    *config = ctrlgit_core::config::preferences_reset(config);
                    // The default AI provider's key, if one is saved, as at startup.
                    ctrlgit_core::secrets::fill(config);
                    state.sync_inputs_from_config(config);
                    crate::theme::apply_zoom(ui.ctx(), config.ui_zoom_factor);
                    apply_theme(ui.ctx(), &resolve_config_theme(config));
                    crate::theme::set_ui_font_size(ui.ctx(), config.ui_font_size);
                    let _ = save_config(config);
                    state.last_saved_time = Some(Instant::now());
                    state.feedback_message =
                        Some(("Reset the preferences to their defaults".to_string(), Instant::now()));
                }
            });
    });
}

/// Renders the central settings content area. Returns true if exit was requested.
pub fn render_settings_content(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_state: Option<&RepoState>,
    repo_root: &str,
) -> bool {
    let mut exit_clicked = false;
    let mut changed = false;

    // Initialize local input buffers once
    if !state.initialized {
        if let Some(state_repo) = repo_state {
            state.git_name_input = state_repo.identity.name.clone();
            state.git_email_input = state_repo.identity.email.clone();
        }
        state.clone_folder_input = config.clone_default_folder.clone();
        state.editor_command_input = config.editor_command.clone();
        state.merge_tool_input = config.merge_tool_command.clone();
        state.git_executable_input = config.git_executable_path.clone();
        state.merge_tools_installed = MERGE_TOOL_PRESETS
            .iter()
            .map(|preset| merge_tool_program(preset.command).is_some())
            .collect();
        state.initialized = true;
    }

    ui.vertical(|ui| {
        // Content Top Bar
        ui.add_space(4.0);
        // The buttons first: the title and description shorten in the width they leave.
        crate::fit::row_with_trailing(
            ui,
            "settings_header",
            ui_px(220.0),
            |ui| {
                ui.add_space(12.0);

                // Prominent Exit Settings button in English
                let exit_btn = solid_button("✕ Exit Settings (Esc)", Tone::Accent);

                if ui
                    .add(exit_btn)
                    .on_hover_text("Exit settings and return to repository graph (Esc)")
                    .clicked()
                {
                    exit_clicked = true;
                }

                // Saved status indicator
                if let Some(time) = state.last_saved_time
                    && time.elapsed() < std::time::Duration::from_secs(3)
                {
                    ui.label(
                        egui::RichText::new("✓ Saved")
                            .font(font_small())
                            .color(success())
                            .strong(),
                    );
                }

                // Feedback message toast
                if let Some((ref msg, time)) = state.feedback_message
                    && time.elapsed() < std::time::Duration::from_secs(4)
                {
                    ui.add(
                        egui::Label::new(egui::RichText::new(msg).font(font_small()).color(info()))
                            .truncate(),
                    );
                }
            },
            |ui| {
                ui.add_space(8.0);
                let (icon_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                paint_codicon(
                    ui.painter(),
                    icon_rect,
                    state.active_category.icon(),
                    accent(),
                );

                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Settings › ")
                                .font(font_body())
                                .color(text_muted()),
                        );
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(state.active_category.title())
                                    .font(font_heading())
                                    .strong()
                                    .color(text_bright()),
                            )
                            .truncate(),
                        );
                    });
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(state.active_category.description())
                                .font(font_small())
                                .color(text_muted()),
                        )
                        .truncate(),
                    );
                });
            },
        );

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);

        // Content Body inside vertical scroll area
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(6.0);

                let is_filtering = !state.search_query.trim().is_empty();
                let filter_str = state.search_query.trim().to_lowercase();

                if is_filtering {
                    // Global filtered view across all settings
                    ui.label(
                        egui::RichText::new(format!(
                            "Showing search results for '{}'",
                            state.search_query
                        ))
                        .font(font_body())
                        .color(info()),
                    );
                    ui.add_space(6.0);

                    changed |= render_general_section(ui, config, state, Some(&filter_str));
                    changed |= render_appearance_section(ui, config, Some(&filter_str));
                    changed |= render_git_identity_section(
                        ui,
                        config,
                        state,
                        repo_root,
                        Some(&filter_str),
                    );
                    changed |= render_integrations_section(ui, config, state, Some(&filter_str));
                    changed |= render_graph_view_section(ui, config, Some(&filter_str));
                    changed |= render_submodules_worktrees_section(ui, config, Some(&filter_str));
                    changed |=
                        render_git_lfs_section(ui, config, state, repo_root, Some(&filter_str));
                    changed |= render_diff_blame_section(ui, config, Some(&filter_str));
                    changed |=
                        render_editor_section(ui, config, state, repo_root, Some(&filter_str));
                    changed |= render_confirmations_section(ui, config, Some(&filter_str));
                    changed |= render_ai_assistant_section(
                        ui,
                        config,
                        state,
                        repo_root,
                        Some(&filter_str),
                    );
                    render_shortcuts_section(ui, Some(&filter_str));
                } else {
                    // Category-specific view
                    match state.active_category {
                        SettingsCategory::General => {
                            changed |= render_general_section(ui, config, state, None);
                        }
                        SettingsCategory::Appearance => {
                            changed |= render_appearance_section(ui, config, None);
                        }
                        SettingsCategory::GitIdentity => {
                            changed |=
                                render_git_identity_section(ui, config, state, repo_root, None);
                        }
                        SettingsCategory::Integrations => {
                            changed |= render_integrations_section(ui, config, state, None);
                        }
                        SettingsCategory::GraphView => {
                            changed |= render_graph_view_section(ui, config, None);
                        }
                        SettingsCategory::SubmodulesWorktrees => {
                            changed |= render_submodules_worktrees_section(ui, config, None);
                        }
                        SettingsCategory::GitLfs => {
                            changed |= render_git_lfs_section(ui, config, state, repo_root, None);
                        }
                        SettingsCategory::DiffBlame => {
                            changed |= render_diff_blame_section(ui, config, None);
                        }
                        SettingsCategory::Editor => {
                            changed |= render_editor_section(ui, config, state, repo_root, None);
                        }
                        SettingsCategory::Confirmations => {
                            changed |= render_confirmations_section(ui, config, None);
                        }
                        SettingsCategory::AiAssistant => {
                            changed |=
                                render_ai_assistant_section(ui, config, state, repo_root, None);
                        }
                        SettingsCategory::Shortcuts => {
                            render_shortcuts_section(ui, None);
                        }
                    }
                }

                ui.add_space(30.0);
            });
    });

    if changed {
        let _ = save_config(config);
        state.last_saved_time = Some(Instant::now());
    }

    exit_clicked
}

// ---------------------------------------------------------------------------
// Card & Row Component Builders
// ---------------------------------------------------------------------------

fn card_frame<R>(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.add_space(6.0);
    // Raised out of the content well: the chrome's color.
    let frame = egui::Frame::new()
        .fill(chrome())
        .stroke(Stroke::new(1.0, border_subtle()))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(16, 14));

    frame
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .font(font_heading())
                        .strong()
                        .color(text_bright()),
                );
            });
            if !subtitle.is_empty() {
                ui.label(
                    egui::RichText::new(subtitle)
                        .font(font_small())
                        .color(text_muted()),
                );
            }
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);
            add_contents(ui)
        })
        .inner
}

fn setting_toggle_row(ui: &mut Ui, title: &str, desc: &str, value: &mut bool) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 70.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let resp = ui.checkbox(value, "");
            let resp = crate::icons::accessible(resp, egui::Role::CheckBox, Some(*value), title);
            if resp.changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

fn setting_slider_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 220.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let slider = egui::Slider::new(value, range).suffix(suffix);
            if ui.add(slider).changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

fn setting_u32_slider_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
) -> bool {
    setting_u32_slider_row_scaled(ui, title, desc, value, range, suffix, false)
}

/// [`setting_u32_slider_row`] whose slider is logarithmic when `logarithmic`, for ranges over
/// several orders of magnitude, where a linear one can't pick the small values.
fn setting_u32_slider_row_scaled(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    suffix: &str,
    logarithmic: bool,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 220.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let slider = egui::Slider::new(value, range)
                .suffix(suffix)
                .logarithmic(logarithmic);
            if ui.add(slider).changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

fn setting_text_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut String,
    placeholder: &str,
) -> bool {
    let mut changed = false;
    let total_w = ui.available_width();
    let left_w = (total_w - 280.0).max(120.0);

    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(left_w, 24.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_body())
                            .strong()
                            .color(text_primary()),
                    );
                    if !desc.is_empty() {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(font_small())
                                .color(text_muted()),
                        );
                    }
                });
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let edit = egui::TextEdit::singleline(value)
                .hint_text(placeholder)
                .desired_width(260.0);
            if ui.add(edit).changed() {
                changed = true;
            }
        });
    });
    ui.add_space(6.0);
    changed
}

// ---------------------------------------------------------------------------
// Section Renderers
// ---------------------------------------------------------------------------

/// A list setting edited one entry per line; returns whether the list changed.
fn setting_list_row(
    ui: &mut Ui,
    title: &str,
    desc: &str,
    value: &mut Vec<String>,
    hint: &str,
) -> bool {
    setting_label(ui, title, desc);
    let id = ui.make_persistent_id(("setting_list", title));
    let mut text = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| value.join("\n"));
    let resp = ui.add(
        egui::TextEdit::multiline(&mut text)
            .id(id.with("edit"))
            .hint_text(hint)
            .desired_rows(2)
            .desired_width(f32::INFINITY),
    );
    let mut changed = false;
    if resp.changed() {
        let parsed: Vec<String> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        if parsed != *value {
            *value = parsed;
            changed = true;
        }
    }
    // While typed in, the text keeps its blank lines; otherwise it shows the list as saved.
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    ui.add_space(6.0);
    changed
}

fn matches_filter(filter: Option<&str>, texts: &[&str]) -> bool {
    match filter {
        None => true,
        Some(query) => {
            let q = query.to_lowercase();
            texts.iter().any(|t| t.to_lowercase().contains(&q))
        }
    }
}

fn render_confirmations_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;
    if matches_filter(
        filter,
        &[
            "confirm",
            "confirmation",
            "discard",
            "reset",
            "stash",
            "destructive",
            "ask",
        ],
    ) {
        card_frame(
            ui,
            "Destructive Actions",
            "These actions remove uncommitted work. Each one asks for confirmation unless disabled here",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Discard all changes",
                    "Confirm before reverting every tracked change and deleting untracked files",
                    &mut config.confirm_discard_all,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Discard changes in files",
                    "Confirm before discarding the working-tree changes of selected files",
                    &mut config.confirm_discard_files,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Discard selected lines",
                    "Confirm before discarding the selected lines of a diff",
                    &mut config.confirm_discard_selected_lines,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Hard reset",
                    "Confirm before resetting the current branch with --hard",
                    &mut config.confirm_hard_reset,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Drop stash",
                    "Confirm before permanently removing a stash entry, or several picked together",
                    &mut config.confirm_drop_stash,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Clear all stashes",
                    "Confirm before removing every stash entry",
                    &mut config.confirm_clear_stashes,
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Deleting a tag (Undo can't restore it), several branches at once, or a branch on a remote always asks.",
                    )
                    .font(font_small())
                    .color(text_dim()),
                );
            },
        );
    }
    changed
}

fn render_general_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &[
            "performance",
            "speed",
            "fast",
            "gix",
            "gitoxide",
            "in-process",
            "windows",
            "antivirus",
            "backend",
            "git executable",
            "git path",
            "binary",
            "browse",
        ],
    ) {
        card_frame(
            ui,
            "Performance",
            "How CtrlGit reads your repository and which git it runs",
            |ui| {
                changed |= render_git_backend_row(ui, config);
                ui.add_space(4.0);
                changed |= render_git_executable_row(ui, config, state);
            },
        );
    }

    // Pull defaults card
    if matches_filter(
        filter,
        &[
            "pull",
            "rebase",
            "merge",
            "autostash",
            "git pull",
            "fast-forward",
            "pull.rebase",
        ],
    ) {
        card_frame(
            ui,
            "Pull Defaults",
            "Configure default options when pulling commits from remote branches",
            |ui| {
                setting_label(
                    ui,
                    "Pull mode",
                    "How Pull brings in the remote's commits. As configured in Git follows pull.rebase, pull.ff and branch.<name>.rebase, and merges when none is set",
                );
                ui.horizontal_wrapped(|ui| {
                    for (value, label) in [
                        ("gitConfig", "As configured in Git"),
                        ("merge", "Merge"),
                        ("rebase", "Rebase"),
                        ("ffOnly", "Fast-forward only"),
                    ] {
                        changed |= ui
                            .radio_value(&mut config.pull_mode, value.to_string(), label)
                            .changed();
                    }
                });
                ui.add_space(6.0);
                changed |= setting_toggle_row(
                    ui,
                    "Pull with autostash (--autostash)",
                    "Automatically stash dirty working tree changes before rebase and restore them after pull finishes",
                    &mut config.pull_autostash,
                );
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "checkout",
            "switch",
            "branch",
            "create branch",
            "autostash",
            "stash",
            "uncommitted",
            "changes",
        ],
    ) {
        card_frame(
            ui,
            "Checkout",
            "What switching branches does with uncommitted changes",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Checkout with autostash",
                    "When uncommitted changes would be overwritten, stash them, check out (or create) the branch and apply them back there. Off, the checkout is refused as with git",
                    &mut config.checkout_autostash,
                );
            },
        );
    }

    if matches_filter(
        filter,
        &["refresh", "repository", "working tree", "diff", "interval"],
    ) {
        card_frame(
            ui,
            "Repository Refresh",
            "Automatically refresh repository status and the selected working-tree diff",
            |ui| {
                changed |= setting_u32_slider_row(
                    ui,
                    "Refresh interval",
                    "Seconds between refreshes; lower values update changes faster but use more resources",
                    &mut config.repository_refresh_interval_seconds,
                    1..=60,
                    " seconds",
                );
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "fetch",
            "remote",
            "background",
            "auto",
            "interval",
            "origin",
            "prune",
            "auto-prune",
            "stale",
            "deleted",
        ],
    ) {
        card_frame(
            ui,
            "Remote Updates",
            "Fetch every remote in the background so ahead/behind counts and remote branches stay current",
            |ui| {
                changed |= setting_u32_slider_row(
                    ui,
                    "Automatic fetch interval",
                    "Minutes between background fetches of every remote; 0 turns them off. Remotes that need a password are skipped",
                    &mut config.auto_fetch_interval_minutes,
                    0..=60,
                    " min",
                );
                changed |= setting_toggle_row(
                    ui,
                    "Auto-Prune",
                    "Every fetch and pull removes the remote branches deleted on the remote (--prune). Off, git's fetch.prune decides",
                    &mut config.fetch_auto_prune,
                );
            },
        );
    }

    // Clone & Workspace card
    if matches_filter(
        filter,
        &["clone", "folder", "submodules", "background", "workspace"],
    ) {
        card_frame(
            ui,
            "Clone & Workspace Defaults",
            "Default repository locations and clone operation behavior",
            |ui| {
                let total_w = ui.available_width();
                let left_w = (total_w - 350.0).max(120.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(left_w, 24.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("Default clone directory")
                                        .font(font_body())
                                        .strong()
                                        .color(text_primary()),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Base parent folder used when cloning new repositories",
                                    )
                                    .font(font_small())
                                    .color(text_muted()),
                                );
                            });
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button("Browse…")
                            .on_hover_text(
                                "Choose the default clone folder with the system file dialog",
                            )
                            .clicked()
                        {
                            state.request_clone_folder_picker = true;
                        }
                        let edit = egui::TextEdit::singleline(&mut state.clone_folder_input)
                            .hint_text("/home/user/Work")
                            .desired_width(240.0);
                        if ui.add(edit).changed() {
                            config.clone_default_folder = state.clone_folder_input.clone();
                            changed = true;
                        }
                    });
                });
                ui.add_space(6.0);
                changed |= setting_toggle_row(
                    ui,
                    "Recurse submodules on clone (--recurse-submodules)",
                    "Automatically clone and initialize nested git submodules recursively",
                    &mut config.clone_recurse_submodules,
                );
            },
        );
    }

    // External Code Editor card
    if matches_filter(
        filter,
        &[
            "editor", "vscode", "code", "cursor", "ide", "open in", "external",
        ],
    ) {
        card_frame(
            ui,
            "External Code Editor",
            "Configure external code editor or IDE for opening repositories",
            |ui| {
                // Preset quick-select buttons
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Quick presets:")
                            .font(font_small())
                            .color(text_muted()),
                    );
                    let presets = [
                        ("VS Code", "code"),
                        ("Cursor", "cursor"),
                        ("Zed", "zed"),
                        ("Sublime", "subl"),
                        ("IntelliJ", "idea"),
                    ];
                    for (name, cmd) in presets {
                        let is_active = state.editor_command_input.trim() == cmd;
                        let is_avail = ctrlgit_core::is_editor_available(cmd);
                        let label = if is_avail {
                            format!("{} ✓", name)
                        } else {
                            name.to_string()
                        };
                        let text_color = if is_active {
                            info()
                        } else if is_avail {
                            text_primary()
                        } else {
                            text_muted()
                        };
                        let btn = egui::Button::new(
                            egui::RichText::new(label)
                                .font(font_small())
                                .color(text_color),
                        )
                        .fill(if is_active {
                            bg_selected()
                        } else {
                            Color32::TRANSPARENT
                        });
                        let hover_text = if is_avail {
                            format!("Use {} (detected on your system)", name)
                        } else {
                            format!("Use {}", name)
                        };
                        if ui.add(btn).on_hover_text(hover_text).clicked() {
                            state.editor_command_input = cmd.to_string();
                            config.editor_command = cmd.to_string();
                            changed = true;
                        }
                    }
                });
                ui.add_space(4.0);

                if setting_text_row(
                    ui,
                    "Editor executable command",
                    "Executable name in PATH or full path to binary, with any arguments; quote a path with spaces (e.g. 'code', 'zed', '\"C:\\Program Files\\Sublime Text\\subl.exe\" -n')",
                    &mut state.editor_command_input,
                    "code",
                ) {
                    config.editor_command = state.editor_command_input.clone();
                    changed = true;
                }

                // Detection status feedback
                let detected = ctrlgit_core::get_editor_detected_path(&state.editor_command_input);
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    if let Some(ref path) = detected {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        paint_codicon(ui.painter(), icon_rect, Codicon::Check, success());
                        ui.label(
                            egui::RichText::new(format!("Detected on system: {}", path))
                                .font(font_small())
                                .color(success()),
                        );
                    } else {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        paint_codicon(ui.painter(), icon_rect, Codicon::Warning, warning());
                        ui.label(
                            egui::RichText::new("Executable not detected in system PATH")
                                .font(font_small())
                                .color(warning()),
                        );
                    }
                });
                ui.add_space(8.0);

                changed |= setting_toggle_row(
                    ui,
                    "Auto-open in editor when opening repository",
                    "Automatically launch the configured editor whenever a repository is opened in CtrlGit",
                    &mut config.auto_open_in_editor,
                );
            },
        );
    }

    // External merge tool card
    if matches_filter(
        filter,
        &[
            "merge",
            "tool",
            "merge tool",
            "mergetool",
            "conflict",
            "3-way",
            "meld",
            "kdiff3",
            "beyond",
            "p4merge",
            "vscode",
            "external",
        ],
    ) {
        changed |= render_merge_tool_card(ui, config, state);
    }

    // Safety and Prompts
    if matches_filter(
        filter,
        &[
            "confirm",
            "cherry-pick",
            "prompt",
            "safety",
            "command preview",
        ],
    ) {
        card_frame(
            ui,
            "Prompts & Confirmations",
            "Safeguards for potentially destructive or complex actions",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Prompt before cherry-pick",
                    "Review the commits in the interactive cherry-pick editor before applying them; off applies them right away",
                    &mut config.cherry_pick_prompt_confirmation,
                );
            },
        );
    }

    // Recent Repositories Management
    if matches_filter(
        filter,
        &["recent", "repositories", "history", "clear", "group"],
    ) {
        card_frame(
            ui,
            "Recent Repositories",
            "Manage previously opened git repositories list",
            |ui| {
                if config.recent_repos.is_empty() {
                    ui.label(
                        egui::RichText::new("No recent repositories recorded.")
                            .font(font_small())
                            .color(text_muted()),
                    );
                } else {
                    let mut remove_repo = None;
                    for (idx, repo_path) in config.recent_repos.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            paint_codicon(ui.painter(), icon_rect, Codicon::Folder, text_muted());
                            ui.label(
                                egui::RichText::new(repo_path)
                                    .font(font_small())
                                    .color(text_primary()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .small_button("✕")
                                        .on_hover_text("Remove from recent list")
                                        .clicked()
                                    {
                                        remove_repo = Some(idx);
                                    }
                                },
                            );
                        });
                        ui.add_space(2.0);
                    }

                    if let Some(idx) = remove_repo {
                        let path = config.recent_repos.remove(idx);
                        config.remove_repo(&path);
                        changed = true;
                    }

                    ui.add_space(8.0);
                    if !state.confirm_clear_repositories
                        && ui.button("Clear All Recent Repositories").clicked()
                    {
                        state.confirm_clear_repositories = true;
                    }
                    if state.confirm_clear_repositories {
                        let question = if config.repo_groups.is_empty() {
                            "Remove every repository from CtrlGit's list? The folders stay on disk."
                                .to_string()
                        } else {
                            format!(
                                "Remove every repository from CtrlGit's list, and its {} categories? The folders stay on disk.",
                                config.repo_groups.len()
                            )
                        };
                        ui.label(egui::RichText::new(question).color(warning()));
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                state.confirm_clear_repositories = false;
                            }
                            if ui.button("Clear the list").clicked() {
                                state.confirm_clear_repositories = false;
                                config.recent_repos.clear();
                                config.repo_groups.clear();
                                changed = true;
                            }
                        });
                    }
                }
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "export",
            "import",
            "backup",
            "restore",
            "version",
            "schema",
            "portability",
            "settings",
            "config",
            "json",
        ],
    ) {
        card_frame(
            ui,
            "Settings Backup & Portability",
            "Export or import your full configuration, including all 3 custom theme slots, with automatic schema migration and version hardening",
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Schema v{} · CtrlGit v{}",
                            CONFIG_SCHEMA_VERSION, APP_VERSION
                        ))
                        .font(font_small())
                        .strong()
                        .color(info()),
                    );
                    ui.label(
                        egui::RichText::new(format!("({})", get_config_path().display()))
                            .font(font_small())
                            .color(text_muted()),
                    );
                });
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "Exported settings files are version-stamped and forward/backward compatible: \
                         unknown keys from newer releases are preserved, legacy keys are migrated automatically, \
                         and out-of-range values are safely clamped on load.",
                    )
                    .font(font_small())
                    .color(text_muted()),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .button("📤 Export Settings to File…")
                        .on_hover_text("Save all settings and custom themes to a JSON file")
                        .clicked()
                    {
                        state.request_export_settings_picker = true;
                    }
                    if ui
                        .button("📥 Import Settings from File…")
                        .on_hover_text("Load settings and custom themes from a JSON file")
                        .clicked()
                    {
                        state.request_import_settings_picker = true;
                    }
                });
            },
        );
    }

    changed
}

/// Read backend: the built-in gitoxide reader for reads with git for the rest, or git for all.
fn render_git_backend_row(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    let mut changed = false;
    setting_label(
        ui,
        "Read backend",
        "The built-in reader reads the history, branches, status, commit details and diffs inside \
         CtrlGit instead of starting git for each: same results, much faster where every git command \
         is slow (e.g. Windows with antivirus). Writes always run git.",
    );
    ui.horizontal(|ui| {
        for (value, label, hover) in [
            (
                true,
                "Built-in fast reader (gitoxide) + git",
                "Reads in process, everything else through git",
            ),
            (
                false,
                "Git only",
                "Start git for every read and write, like the command line",
            ),
        ] {
            if ui
                .radio_value(&mut config.git_in_process_reads, value, label)
                .on_hover_text(hover)
                .changed()
            {
                changed = true;
            }
        }
    });
    ui.add_space(6.0);
    changed
}

/// Which `git` CtrlGit starts: the one on PATH, or one picked by the user.
fn render_git_executable_row(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
) -> bool {
    let mut changed = false;
    setting_label(
        ui,
        "Git executable",
        "The git program CtrlGit starts for every command that is not read in process",
    );
    ui.horizontal(|ui| {
        for (value, label, hover) in [
            (false, "System git (PATH)", "Use the git found on PATH"),
            (true, "Custom", "Use the git executable chosen below"),
        ] {
            if ui
                .radio_value(&mut config.git_use_custom_executable, value, label)
                .on_hover_text(hover)
                .changed()
            {
                changed = true;
            }
        }
    });

    if config.git_use_custom_executable {
        ui.horizontal(|ui| {
            let edit = egui::TextEdit::singleline(&mut state.git_executable_input)
                .hint_text(if cfg!(windows) {
                    r"C:\Program Files\Git\cmd\git.exe"
                } else {
                    "/usr/local/bin/git"
                })
                .desired_width((ui.available_width() - 90.0).clamp(160.0, 480.0));
            let response = ui.add(edit);
            // Used once confirmed (Enter, or the field left), not at every key: git commands
            // in the background would run a half-typed path.
            if !response.has_focus() && state.git_executable_input != config.git_executable_path {
                config.git_executable_path = state.git_executable_input.clone();
                changed = true;
            }
            if ui
                .button("Browse…")
                .on_hover_text("Choose the git executable with the system file dialog")
                .clicked()
            {
                state.request_git_executable_picker = true;
            }
        });
        let path = state.git_executable_input.trim();
        let pending = path != config.git_executable_path.trim();
        if path.is_empty() {
            setting_status(ui, false, "No path yet: the git on PATH is used");
        } else {
            // One file system probe per edit, not per frame.
            if state
                .git_executable_check
                .as_ref()
                .is_none_or(|(checked, _)| checked != path)
            {
                state.git_executable_check =
                    Some((path.to_string(), std::path::Path::new(path).is_file()));
            }
            let is_file = state
                .git_executable_check
                .as_ref()
                .is_some_and(|(_, is_file)| *is_file);
            match (is_file, pending) {
                (true, false) => setting_status(ui, true, &format!("Will run {path}")),
                (true, true) => setting_status(ui, true, &format!("Press Enter to run {path}")),
                (false, _) => {
                    setting_status(ui, false, "No file at this path: git commands will fail")
                }
            }
        }
    } else {
        let system_git = state
            .system_git
            .get_or_insert_with(|| ctrlgit_core::git::exec::find_system_git().ok());
        match system_git {
            Some(path) => setting_status(ui, true, &format!("Will run {}", path.display())),
            None => setting_status(ui, false, "git was not found on PATH"),
        }
    }
    ui.add_space(6.0);
    changed
}

/// The day order and the clock of the graph's Date column, with how a commit made now looks.
fn render_date_format_rows(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    let mut changed = false;
    ui.add_space(4.0);
    setting_label(
        ui,
        "Date format",
        "How the Date column writes a commit's day",
    );
    ui.horizontal_wrapped(|ui| {
        for (value, label) in [
            ("yyyy-mm-dd", "yyyy-mm-dd"),
            ("dd/mm/yyyy", "dd/mm/yyyy"),
            ("mm/dd/yyyy", "mm/dd/yyyy"),
        ] {
            changed |= ui
                .radio_value(&mut config.graph_date_format, value.to_string(), label)
                .changed();
        }
    });
    ui.add_space(4.0);
    setting_label(
        ui,
        "Time",
        "The time after the day, in this computer's time zone",
    );
    ui.horizontal_wrapped(|ui| {
        for (value, label) in [
            ("none", "No time"),
            ("24h", "24-hour (HH:mm)"),
            ("12h", "12-hour (hh:mm AM/PM)"),
        ] {
            changed |= ui
                .radio_value(&mut config.graph_time_format, value.to_string(), label)
                .changed();
        }
    });
    let pattern = crate::graph::canvas::commit_date_pattern(
        &config.graph_date_format,
        &config.graph_time_format,
    );
    ui.label(
        egui::RichText::new(format!(
            "Example: {}",
            chrono::Local::now().format(&pattern)
        ))
        .font(font_small())
        .color(text_muted()),
    );
    changed
}

/// A setting's title and description on their own lines, for rows whose controls sit below.
fn setting_label(ui: &mut Ui, title: &str, desc: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(font_body())
            .strong()
            .color(text_primary()),
    );
    ui.label(
        egui::RichText::new(desc)
            .font(font_small())
            .color(text_muted()),
    );
    ui.add_space(2.0);
}

/// A small ✓ or ⚠ line under a setting, saying what it resolves to.
fn setting_status(ui: &mut Ui, ok: bool, text: &str) {
    let (icon, color) = if ok {
        (Codicon::Check, success())
    } else {
        (Codicon::Warning, warning())
    };
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        paint_codicon(ui.painter(), icon_rect, icon, color);
        // Without wrapping, a long note widens the whole page and pushes its fields out of the window.
        ui.add(egui::Label::new(egui::RichText::new(text).font(font_small()).color(color)).wrap());
    });
}

/// Where the tokens and keys typed on this page are kept: the system's keychain, or this
/// session only when it can't be reached.
fn secrets_storage_status(ui: &mut Ui) {
    match ctrlgit_core::secrets::status() {
        ctrlgit_core::secrets::SecretsStatus::Keychain => setting_status(
            ui,
            true,
            "Saved in the system keychain (Secret Service, Keychain or Credential Manager), never in config.json",
        ),
        ctrlgit_core::secrets::SecretsStatus::Loading => {
            ui.label(
                egui::RichText::new("Reading the system keychain…")
                    .font(font_small())
                    .color(text_dim()),
            );
        }
        ctrlgit_core::secrets::SecretsStatus::SessionOnly(why) => setting_status(
            ui,
            false,
            &format!(
                "The system keychain can't be used ({why}): kept in memory for this session only"
            ),
        ),
    }
}

/// Presets with their install status, the editable command, and what it resolves to.
fn render_merge_tool_card(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
) -> bool {
    let mut changed = false;
    card_frame(
        ui,
        "Merge Tool",
        "External 3-way merge tool used by \"Open in merge tool\" in the conflict editor",
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("Presets:")
                        .font(font_small())
                        .color(text_muted()),
                );
                for (index, preset) in MERGE_TOOL_PRESETS.iter().enumerate() {
                    let installed = state
                        .merge_tools_installed
                        .get(index)
                        .copied()
                        .unwrap_or(false);
                    let active = state.merge_tool_input.trim() == preset.command;
                    let label = if installed {
                        format!("{} ✓", preset.name)
                    } else {
                        preset.name.to_string()
                    };
                    let color = if active {
                        info()
                    } else if installed {
                        text_primary()
                    } else {
                        text_muted()
                    };
                    let button = egui::Button::new(
                        egui::RichText::new(label).font(font_small()).color(color),
                    )
                    .fill(if active {
                        bg_selected()
                    } else {
                        Color32::TRANSPARENT
                    });
                    let hover = if installed {
                        format!("Use {} (installed)\n{}", preset.name, preset.command)
                    } else {
                        format!(
                            "Use {} (not found on this system)\n{}",
                            preset.name, preset.command
                        )
                    };
                    if ui.add(button).on_hover_text(hover).clicked() {
                        state.merge_tool_input = preset.command.to_string();
                        config.merge_tool_command = preset.command.to_string();
                        state.merge_tool_detected = None;
                        changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            if setting_text_row(
                ui,
                "Merge tool command",
                "Program and arguments; $BASE, $LOCAL (A, checked out), $REMOTE (B, incoming) and $MERGED (the file to write) are replaced by the files. Leave empty to use the first installed preset.",
                &mut state.merge_tool_input,
                "code --wait --merge $LOCAL $REMOTE $BASE $MERGED",
            ) {
                config.merge_tool_command = state.merge_tool_input.trim().to_string();
                state.merge_tool_detected = None;
                changed = true;
            }

            // What will actually run, resolved once per change of the command.
            let input = state.merge_tool_input.trim().to_string();
            if state
                .merge_tool_detected
                .as_ref()
                .map(|(command, _)| command)
                != Some(&input)
            {
                let resolved = effective_merge_tool(&input)
                    .and_then(|command| merge_tool_program(&command).map(|path| (command, path)))
                    .map(|(command, path)| {
                        format!("{} → {}", merge_tool_name(&command), path.display())
                    });
                state.merge_tool_detected = Some((input.clone(), resolved));
            }
            let resolved = state
                .merge_tool_detected
                .as_ref()
                .and_then(|(_, resolved)| resolved.clone());
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                let (icon_rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                match &resolved {
                    Some(resolved) => {
                        paint_codicon(ui.painter(), icon_rect, Codicon::Check, success());
                        let prefix = if input.is_empty() {
                            "Using the first installed preset: "
                        } else {
                            "Will run "
                        };
                        ui.label(
                            egui::RichText::new(format!("{prefix}{resolved}"))
                                .font(font_small())
                                .color(success()),
                        );
                    }
                    None => {
                        paint_codicon(ui.painter(), icon_rect, Codicon::Warning, warning());
                        ui.label(
                            egui::RichText::new(if input.is_empty() {
                                "No preset is installed: pick one above or type a command"
                            } else {
                                "This program was not found in PATH"
                            })
                            .font(font_small())
                            .color(warning()),
                        );
                    }
                }
            });
            if !input.is_empty() && !["$MERGED"].iter().all(|p| input.contains(p)) {
                ui.label(
                    egui::RichText::new(
                        "The command has no $MERGED: the tool will not know which file to write.",
                    )
                    .font(font_small())
                    .color(warning()),
                );
            }
        },
    );
    changed
}

fn render_appearance_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &[
            "theme", "dark", "light", "palette", "colors", "custom", "preset", "lane",
        ],
    ) {
        card_frame(
            ui,
            "Theme",
            "Pick a color theme, or make your own: CtrlGit keeps it whatever the system's light or dark mode",
            |ui| {
                changed |= crate::theme_picker::render_theme_picker(ui, config);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Graph lanes")
                            .font(font_small())
                            .color(text_muted()),
                    );
                    for i in 0..16 {
                        let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(3), lane_color(i));
                    }
                });
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "sidebar",
            "inspector",
            "width",
            "layout",
            "panel",
            "size",
            "zoom",
            "scale",
            "font",
            "text",
        ],
    ) {
        card_frame(
            ui,
            "Panel Sizing & Dimensions",
            "Adjust default workbench layout widths, visibility, splitter positions, and UI scale",
            |ui| {
                let zoom_range =
                    ctrlgit_core::config::UI_ZOOM_MIN..=ctrlgit_core::config::UI_ZOOM_MAX;
                let mut zoom_percent = (config
                    .ui_zoom_factor
                    .clamp(*zoom_range.start(), *zoom_range.end())
                    * 100.0)
                    .round();
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2((ui.available_width() - 220.0).max(120.0), 24.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("Interface Zoom")
                                        .font(font_body())
                                        .strong()
                                        .color(text_primary()),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Scale of the whole window at startup; each Ctrl+ / Ctrl- step is 10%",
                                    )
                                    .font(font_small())
                                    .color(text_muted()),
                                );
                            });
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let response = ui.add(
                            egui::Slider::new(
                                &mut zoom_percent,
                                *zoom_range.start() * 100.0..=*zoom_range.end() * 100.0,
                            )
                            .step_by(10.0)
                            .suffix("%"),
                        );
                        if response.changed() {
                            let rounded = (zoom_percent / 10.0).round() / 10.0;
                            config.ui_zoom_factor = rounded;
                            crate::theme::apply_zoom(ui.ctx(), rounded);
                            changed = true;
                        }
                    });
                });
                ui.add_space(6.0);
                // The zoom scales everything; this balances the interface's text against the
                // code's (Editor → Font size).
                if setting_slider_row(
                    ui,
                    "Interface Font Size",
                    "Text of toolbars, lists, panels and menus, apart from the code (Editor → Font size)",
                    &mut config.ui_font_size,
                    ctrlgit_core::config::UI_FONT_SIZE_RANGE,
                    " px",
                ) {
                    config.ui_font_size = (config.ui_font_size * 2.0).round() / 2.0;
                    crate::theme::set_ui_font_size(ui.ctx(), config.ui_font_size);
                    changed = true;
                }
                ui.add_space(6.0);
                changed |= setting_toggle_row(
                    ui,
                    "Show Left Sidebar",
                    "Display the left sidebar for branches, remotes, tags, and stashes (Ctrl+Shift+B)",
                    &mut config.show_sidebar,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Hide Left Sidebar in Conflict View",
                    "Automatically hide the left sidebar while resolving conflicts in the merge editor to maximize horizontal space",
                    &mut config.conflicts_hide_sidebar,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Hide Left Sidebar in File Views",
                    "Hide the left sidebar while a diff, a file, its history or a comparison fills the centre; it comes back with the graph (Esc)",
                    &mut config.diff_hide_sidebar,
                );
                changed |= setting_slider_row(
                    ui,
                    "Left Sidebar Default Width",
                    "Initial width of the left navigation sidebar (branches, worktrees, remotes)",
                    &mut config.sidebar_width,
                    140.0..=600.0,
                    " px",
                );
                ui.add_space(6.0);
                changed |= setting_toggle_row(
                    ui,
                    "Show Right Inspector",
                    "Display the right inspector panel for commit details and file diffs (Ctrl+B)",
                    &mut config.show_inspector,
                );
                changed |= setting_slider_row(
                    ui,
                    "Right Inspector Default Width",
                    "Initial width of the right inspector panel (commit details, working changes)",
                    &mut config.inspector_width,
                    200.0..=750.0,
                    " px",
                );
            },
        );
    }

    if matches_filter(filter, &["stash", "toolbar", "scm", "quick actions"]) {
        card_frame(
            ui,
            "Git Action Bar",
            "Control presence of the one-click stash action below the main toolbar",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Show Stash quick button in toolbar",
                    "Display the one-click quick stash button in the Git action bar",
                    &mut config.scm_stash_buttons,
                );
            },
        );
    }

    changed
}

fn render_git_identity_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &[
            "identity",
            "user.name",
            "user.email",
            "author",
            "signature",
            "git config",
        ],
    ) {
        card_frame(
            ui,
            "Repository Git Author Identity",
            "Configure the author name and email attached to your commits",
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Author Name:")
                            .strong()
                            .color(text_primary()),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.git_name_input).desired_width(260.0),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Author Email:")
                            .strong()
                            .color(text_primary()),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.git_email_input).desired_width(260.0),
                    );
                });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    if !repo_root.is_empty()
                        && ui
                            .button("Apply to Current Repository")
                            .on_hover_text(
                                "Execute git config user.name and user.email for this repository",
                            )
                            .clicked()
                    {
                        let _ =
                            git_exec(repo_root, &["config", "user.name", &state.git_name_input]);
                        let _ =
                            git_exec(repo_root, &["config", "user.email", &state.git_email_input]);
                        state.feedback_message = Some((
                            "Updated repository git identity".to_string(),
                            Instant::now(),
                        ));
                        changed = true;
                    }
                    if ui
                        .button("Apply Globally (--global)")
                        .on_hover_text("Execute git config --global user.name and user.email")
                        .clicked()
                    {
                        let root = if repo_root.is_empty() { "." } else { repo_root };
                        let _ = git_exec(
                            root,
                            &["config", "--global", "user.name", &state.git_name_input],
                        );
                        let _ = git_exec(
                            root,
                            &["config", "--global", "user.email", &state.git_email_input],
                        );
                        state.feedback_message =
                            Some(("Updated global git identity".to_string(), Instant::now()));
                        changed = true;
                    }
                });
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "credentials",
            "credential",
            "password",
            "token",
            "keychain",
            "keyring",
            "https",
            "login",
            "azure",
        ],
    ) {
        card_frame(
            ui,
            "Credentials",
            "User names and passwords (or tokens) of HTTPS remotes, asked in a dialog when no credential helper of yours answers",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Save credentials in the system keychain",
                    "What a remote accepted is saved in the Secret Service, Keychain or Credential Manager and not asked again, until the remote refuses it. Off: remembered while CtrlGit is open",
                    &mut config.git_save_credentials,
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .button("Forget Saved Credentials")
                        .on_hover_text("Forget the credentials CtrlGit saved in the keychain and those of this session: the next command asks again")
                        .clicked()
                    {
                        state.request_forget_credentials = true;
                    }
                });
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "hooks",
            "hook",
            "no-verify",
            "rebase",
            "cherry-pick",
            "revert",
            "jira",
            "commit-msg",
        ],
    ) {
        card_frame(
            ui,
            "Git Hooks",
            "The repository's hooks run as they do with git",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Skip hooks when replaying commits",
                    "Run rebase, cherry-pick and revert without the repository's hooks, for hooks that fail on a detached HEAD or on another branch's issue id. A replay a hook stopped can also go on once with Continue without hooks",
                    &mut config.git_skip_hooks_when_replaying,
                );
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "trust",
            "trusted",
            "security",
            "hooks",
            "hook",
            "filter",
            "fsmonitor",
            "untrusted",
            "repositories",
        ],
    ) {
        card_frame(
            ui,
            "Trusted Repositories",
            "A repository whose own settings or hooks run commands (a filter, core.fsmonitor, a hook) opens only once you trust it: Git would run them as soon as CtrlGit reads it",
            |ui| {
                if config.trusted_repositories.is_empty() {
                    setting_status(
                        ui,
                        true,
                        "None yet. Repositories without such commands open directly and are not listed.",
                    );
                }
                let mut forget = None;
                for (index, key) in config.trusted_repositories.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui
                            .small_button("Forget")
                            .on_hover_text("Ask again before opening this repository")
                            .clicked()
                        {
                            forget = Some(index);
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(key.as_str())
                                    .font(font_small())
                                    .color(text_primary()),
                            )
                            .wrap(),
                        );
                    });
                }
                if let Some(index) = forget {
                    config.trusted_repositories.remove(index);
                    changed = true;
                }
            },
        );
    }

    changed
}

fn render_editor_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &[
            "editor",
            "font",
            "size",
            "tab",
            "indent",
            "code",
            "monospace",
        ],
    ) {
        card_frame(
            ui,
            "Code Display",
            "Text of the diff viewer, blame view and conflict editor",
            |ui| {
                changed |= setting_slider_row(
                    ui,
                    "Font size",
                    "Size of code text; rows grow with larger sizes (the interface's is under Appearance)",
                    &mut config.editor_font_size,
                    ctrlgit_core::config::EDITOR_FONT_SIZE_RANGE,
                    " px",
                );
                changed |= setting_u32_slider_row(
                    ui,
                    "Tab size",
                    "Columns a tab character advances to",
                    &mut config.editor_tab_size,
                    1..=8,
                    "",
                );
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "line ending",
            "eol",
            "crlf",
            "lf",
            "newline",
            "conflict",
            "save",
        ],
    ) {
        card_frame(
            ui,
            "Line Endings of Saved Files",
            "Applied when CtrlGit writes a file, such as a resolved conflict",
            |ui| {
                ui.horizontal(|ui| {
                    for (value, label, hover) in [
                        (
                            "auto",
                            "Keep the file's",
                            "Use the line endings the file already has",
                        ),
                        ("lf", "LF", "Unix, macOS and most repositories"),
                        ("crlf", "CRLF", "Windows"),
                    ] {
                        if ui
                            .radio_value(&mut config.editor_line_ending, value.to_string(), label)
                            .on_hover_text(hover)
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "autocrlf",
            "core.autocrlf",
            "crlf",
            "line ending",
            "eol",
            "git config",
            "windows",
        ],
    ) {
        if state
            .autocrlf
            .as_ref()
            .is_none_or(|(root, ..)| root != repo_root)
        {
            let local = (!repo_root.is_empty())
                .then(|| ctrlgit_core::ops::get_autocrlf(repo_root, false))
                .flatten();
            let global = ctrlgit_core::ops::get_autocrlf(repo_root, true);
            state.autocrlf = Some((repo_root.to_string(), local, global));
        }
        let (_, local, global) = state.autocrlf.clone().unwrap_or_default();
        card_frame(
            ui,
            "Git Line Ending Conversion (core.autocrlf)",
            "How Git converts line endings between the repository and your files",
            |ui| {
                ui.label(
                    egui::RichText::new(
                        "true: CRLF in your files, LF in the repository (usual on Windows).  \
                         input: LF in the repository, files left as they are (usual on macOS and Linux).  \
                         false: no conversion.",
                    )
                    .font(font_small())
                    .color(text_muted()),
                );
                ui.add_space(6.0);
                let mut apply = |ui: &mut Ui, global_scope: bool, current: &Option<String>| {
                    let mut selected = current.clone();
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(if global_scope {
                                "All repositories (--global):"
                            } else {
                                "This repository:"
                            })
                            .strong()
                            .color(text_primary()),
                        );
                        for (value, label) in [
                            (None, "Not set"),
                            (Some("true"), "true"),
                            (Some("input"), "input"),
                            (Some("false"), "false"),
                        ] {
                            ui.radio_value(&mut selected, value.map(str::to_string), label);
                        }
                    });
                    if selected != *current {
                        let root = if repo_root.is_empty() { "." } else { repo_root };
                        let message = match ctrlgit_core::ops::set_autocrlf(
                            root,
                            global_scope,
                            selected.as_deref(),
                        ) {
                            Ok(()) => format!(
                                "core.autocrlf {} {}",
                                if global_scope {
                                    "globally"
                                } else {
                                    "in this repository"
                                },
                                selected
                                    .as_deref()
                                    .map_or("removed".to_string(), |v| format!("set to {v}"))
                            ),
                            Err(e) => format!("Could not change core.autocrlf: {e}"),
                        };
                        state.feedback_message = Some((message, Instant::now()));
                        state.autocrlf = None;
                    }
                };
                if !repo_root.is_empty() {
                    apply(ui, false, &local);
                }
                apply(ui, true, &global);
                ui.label(
                    egui::RichText::new(
                        "The repository setting wins over the global one. It changes how files are checked out \
                         and committed from now on; files already in your folder are not rewritten.",
                    )
                    .font(font_small())
                    .color(text_muted()),
                );
            },
        );
    }

    changed
}

fn render_graph_view_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &["graph", "commits", "history", "load", "limit", "pagination"],
    ) {
        card_frame(
            ui,
            "Commit History Loading",
            "Control number of commits fetched and drawn in the graph canvas",
            |ui| {
                changed |= setting_u32_slider_row_scaled(
                    ui,
                    "Initial Commits to Load",
                    "Maximum number of commits parsed and rendered on repository open",
                    &mut config.initial_load_commits,
                    50..=50_000,
                    " commits",
                    true,
                );
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "column",
            "author",
            "date",
            "time",
            "format",
            "clock",
            "12h",
            "24h",
            "am/pm",
            "sha",
            "hash",
            "visibility",
            "width",
            "branch",
            "tag",
            "label",
            "ref",
        ],
    ) {
        card_frame(
            ui,
            "Graph Table Columns",
            "Toggle and resize individual table columns in the graph view",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Show Branch / Tag Column",
                    "Each commit's branches and tags in a column left of the graph; off, they come before the commit message",
                    &mut config.show_refs,
                );
                if config.show_refs {
                    changed |= setting_slider_row(
                        ui,
                        "Branch / Tag Column Width",
                        "Narrower, a commit's first label is shortened, then shown as its icon; hover it for all of them",
                        &mut config.refs_width,
                        30.0..=600.0,
                        " px",
                    );
                }

                ui.add_space(4.0);
                changed |= setting_toggle_row(
                    ui,
                    "Show Author Column",
                    "Display the commit author name column next to the commit message",
                    &mut config.show_author,
                );
                if config.show_author {
                    changed |= setting_slider_row(
                        ui,
                        "Author Column Width",
                        "Width allocated for the commit author text",
                        &mut config.author_width,
                        80.0..=300.0,
                        " px",
                    );
                }

                ui.add_space(4.0);
                changed |= setting_toggle_row(
                    ui,
                    "Show Date Column",
                    "Display the relative or formatted commit date column",
                    &mut config.show_date,
                );
                if config.show_date {
                    changed |= setting_slider_row(
                        ui,
                        "Date Column Width",
                        "Width allocated for the commit date text",
                        &mut config.date_width,
                        60.0..=220.0,
                        " px",
                    );
                    changed |= render_date_format_rows(ui, config);
                }

                ui.add_space(4.0);
                changed |= setting_toggle_row(
                    ui,
                    "Show Commit SHA Column",
                    "Display the abbreviated 7-character commit hash column",
                    &mut config.show_sha,
                );
                if config.show_sha {
                    changed |= setting_slider_row(
                        ui,
                        "SHA Column Width",
                        "Width allocated for the commit hash badge",
                        &mut config.sha_width,
                        50.0..=160.0,
                        " px",
                    );
                }
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "avatar",
            "avatars",
            "picture",
            "photo",
            "profile",
            "gravatar",
            "gitkraken",
            "author",
            "initials",
            "privacy",
            "offline",
        ],
    ) {
        card_frame(
            ui,
            "Author Avatars",
            "Who wrote each commit at a glance, as in GitKraken",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Avatars in the graph",
                    "Draw each commit as its author's round avatar in a ring of the lane's colour; merge commits stay small dots",
                    &mut config.graph_avatars,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Download profile pictures",
                    "Show the picture the author set on Gravatar (or their GitHub account for GitHub's private addresses). Off, avatars show initials and no email address leaves this computer",
                    &mut config.avatars_download,
                );
            },
        );
    }

    if matches_filter(filter, &["branch", "color", "label", "lane"]) {
        card_frame(
            ui,
            "Branch & Lane Styling",
            "Visual decoration for branch heads and graph lines",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Dynamic Branch Label Colors",
                    "Match the background of branch tags to the color of their respective graph lane",
                    &mut config.graph_branch_label_colors,
                );
            },
        );
    }

    changed
}

fn render_submodules_worktrees_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &[
            "submodule",
            "submodules",
            "recurse",
            "checkout",
            "background",
        ],
    ) {
        card_frame(
            ui,
            "Git Submodules Automation",
            "Behavior when switching branches and working with nested repositories",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Update submodules after checkout",
                    "Run git submodule update on the initialised submodules after a checkout. Off, git does it itself when submodule.recurse is set",
                    &mut config.submodules_update_after_checkout,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Recursive submodule updates (--recursive)",
                    "Update nested submodules recursively across all tree levels",
                    &mut config.submodules_recurse,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Show submodule status badges",
                    "Display dirty / modified status badges next to submodules in the sidebar",
                    &mut config.submodules_show_status_badges,
                );
            },
        );
    }

    if matches_filter(
        filter,
        &["worktree", "worktrees", "linked", "folder", "pattern"],
    ) {
        card_frame(
            ui,
            "Git Worktrees Storage",
            "Templates and defaults for managing linked worktrees",
            |ui| {
                changed |= setting_text_row(
                    ui,
                    "Worktree folder pattern template",
                    "Destination directory template when creating new linked worktrees",
                    &mut config.worktrees_folder,
                    "${repo}.worktrees",
                );
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "worktree",
            "worktrees",
            "copy",
            "link",
            "env",
            "node_modules",
            "files",
            "folders",
        ],
    ) {
        card_frame(
            ui,
            "Files for New Worktrees",
            "Untracked files git leaves out of a new worktree, brought from the main one when it is created",
            |ui| {
                changed |= setting_list_row(
                    ui,
                    "Copy files and folders",
                    "One path per line, relative to the main worktree (e.g. .env, config/local.json): copied into each new worktree",
                    &mut config.worktrees_copy_files,
                    ".env",
                );
                changed |= setting_list_row(
                    ui,
                    "Link folders",
                    "One folder per line (e.g. node_modules): linked, not copied, so every worktree shares it. On Windows this needs Developer Mode",
                    &mut config.worktrees_link_folders,
                    "node_modules",
                );
            },
        );
    }

    changed
}

/// Shows the repository's LFS patterns at once (`.gitattributes`, no process) and reads the
/// locks, which ask the server, on a thread.
fn refresh_lfs_state(state: &mut SettingsState, repo_root: &str, ctx: &egui::Context) {
    let mut local = ctrlgit_core::ops::get_lfs_local_state(repo_root);
    // What the server and git said last stays shown until they answer again.
    if let Some((root, last)) = state.cached_lfs_state.take()
        && root == repo_root
    {
        local = ctrlgit_core::ops::LfsState {
            locks: last.locks,
            filters_configured: last.filters_configured,
            files: last.files,
            files_not_downloaded: last.files_not_downloaded,
            ..local
        };
    }
    state.cached_lfs_state = Some((repo_root.to_string(), local));
    let (tx, rx) = crossbeam_channel::bounded(1);
    let root = repo_root.to_string();
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("ctrlgit-lfs-state".into())
        .spawn(move || {
            let lfs = ctrlgit_core::ops::get_lfs_state(&root);
            let _ = tx.send((root, lfs));
            ctx.request_repaint();
        });
    state.lfs_state_rx = spawned.is_ok().then_some(rx);
}

fn render_git_lfs_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if let Some(rx) = &state.lfs_state_rx
        && let Ok((root, lfs)) = rx.try_recv()
    {
        state.lfs_state_rx = None;
        if root == repo_root {
            state.cached_lfs_state = Some((root, lfs));
        }
    }
    // Locks and downloads change elsewhere too: the page reads them again each time it opens.
    let pass = ui.ctx().cumulative_pass_nr();
    let reopened = pass > state.lfs_page_seen_pass + 1;
    state.lfs_page_seen_pass = pass;
    if !repo_root.is_empty()
        && state.lfs_state_rx.is_none()
        && (reopened || state.cached_lfs_state.as_ref().map(|(r, _)| r.as_str()) != Some(repo_root))
    {
        refresh_lfs_state(state, repo_root, ui.ctx());
    }
    let local_lfs = state
        .cached_lfs_state
        .as_ref()
        .map(|(_, s)| s.clone())
        .unwrap_or_default();
    let reading = state.lfs_state_rx.is_some();
    // One LFS command at a time from this page: they run on the app's job queue.
    // Every action runs `git lfs`: without it they would only fail.
    let idle = state.lfs_actions_pending == 0 && ctrlgit_core::ops::is_lfs_installed();
    let mut clicked: Option<LfsAction> = None;
    if state.lfs_actions_pending > 0 {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(egui::RichText::new("Running a Git LFS command…").color(text_muted()));
        });
        ui.add_space(4.0);
    }

    if matches_filter(
        filter,
        &[
            "lfs",
            "large file",
            "git-lfs",
            "storage",
            "binary",
            "install",
            "download",
            "pointer",
        ],
    ) {
        card_frame(
            ui,
            "Git LFS System Status & Repository Setup",
            "Git Large File Storage (LFS) manages audio, video, datasets and large binaries without repo bloat",
            |ui| {
                let lfs_installed = ctrlgit_core::ops::is_lfs_installed();
                ui.horizontal_wrapped(|ui| {
                    if lfs_installed {
                        ui.label(egui::RichText::new("✓ git-lfs is installed").color(success()).strong());
                    } else {
                        ui.label(egui::RichText::new("⚠ git-lfs binary was not found on PATH. Install Git LFS (https://git-lfs.com) to track files.").color(warning()).strong());
                    }
                });
                ui.add_space(4.0);

                if repo_root.is_empty() {
                    return;
                }
                let filters_missing = lfs_installed && local_lfs.filters_configured == Some(false);
                ui.horizontal_wrapped(|ui| {
                    if local_lfs.has_lfs_attributes {
                        ui.label(egui::RichText::new("✓ Git LFS is configured in this repository (.gitattributes)").color(info()));
                    } else {
                        ui.label(egui::RichText::new("Git LFS is not yet active in this repository: track a pattern below to start.").color(text_muted()));
                    }
                });
                if filters_missing {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "⚠ Git doesn't run the LFS filter here (git lfs install was never run): tracked files would be committed whole and checked out as pointers.",
                        )
                        .color(warning()),
                    );
                }
                if lfs_installed && (filters_missing || !local_lfs.has_lfs_attributes) {
                    ui.add_space(2.0);
                    if ui
                        .add_enabled(idle, egui::Button::new("Initialize Git LFS in Repository"))
                        .on_hover_text("Runs git lfs install --local: sets up the LFS filter and hooks for this repository")
                        .clicked()
                    {
                        clicked = Some(LfsAction::Install);
                    }
                }
                if local_lfs.files > 0 {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} LFS file{} in the checked-out commit",
                                local_lfs.files,
                                if local_lfs.files == 1 { "" } else { "s" }
                            ))
                            .color(text_dim()),
                        );
                        if local_lfs.files_not_downloaded > 0 {
                            ui.label(
                                egui::RichText::new(format!(
                                    "· {} not downloaded (only pointers in the working tree)",
                                    local_lfs.files_not_downloaded
                                ))
                                .color(warning()),
                            );
                            if ui
                                .add_enabled(idle, egui::Button::new("⬇ Download Them"))
                                .on_hover_text("Downloads the LFS files of the checked-out commit (git lfs pull)")
                                .clicked()
                            {
                                clicked = Some(LfsAction::Pull);
                            }
                        }
                    });
                }
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "lfs",
            "prune",
            "cache",
            "auto-prune",
            "pull",
            "fetch",
            "clean",
            "retention",
            "days",
        ],
    ) {
        card_frame(
            ui,
            "LFS Cache Management & Auto-Prune (GitKraken Parity)",
            "Control automatic cleanup of unreferenced local LFS binaries and manual cache maintenance",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Auto-prune old LFS objects",
                    "After a background fetch or a pull, delete the local LFS objects the retention period no longer keeps",
                    &mut config.lfs_auto_prune,
                );
                changed |= setting_u32_slider_row(
                    ui,
                    "Prune retention period (days)",
                    "Pruning keeps the LFS objects of recent history: the commits of the this-many days before each branch's latest commit (on branches changed in that time), the checked-out commit and commits not pushed yet",
                    &mut config.lfs_prune_older_than_days,
                    1..=180,
                    " days",
                );

                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Manual Cache Maintenance:")
                        .font(font_small())
                        .color(text_muted()),
                );
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    let keep = config.lfs_prune_older_than_days;
                    if ui
                        .add_enabled(idle, egui::Button::new("🧹 Prune LFS Cache Now"))
                        .on_hover_text(format!(
                            "Deletes local LFS objects not needed by the checked-out commit, unpushed commits or the commits of the last {keep} days (git lfs prune)"
                        ))
                        .clicked()
                    {
                        if repo_root.is_empty() {
                            state.feedback_message = Some(("No repository open".to_string(), Instant::now()));
                        } else {
                            clicked = Some(LfsAction::Prune(keep));
                        }
                    }

                    if ui.add_enabled(idle, egui::Button::new("⬇ Pull LFS Files")).on_hover_text("Downloads Git LFS objects for the currently checked-out commit").clicked() {
                        if repo_root.is_empty() {
                            state.feedback_message = Some(("No repository open".to_string(), Instant::now()));
                        } else {
                            clicked = Some(LfsAction::Pull);
                        }
                    }

                    if ui.add_enabled(idle, egui::Button::new("📦 Fetch All LFS Objects")).on_hover_text("Downloads all Git LFS objects for all branches and references").clicked() {
                        if repo_root.is_empty() {
                            state.feedback_message = Some(("No repository open".to_string(), Instant::now()));
                        } else {
                            clicked = Some(LfsAction::FetchAll);
                        }
                    }
                });
            },
        );
    }

    if matches_filter(filter, &["lfs", "track", "pattern", "filter", "attributes"]) {
        card_frame(
            ui,
            "Tracked File Patterns (.gitattributes)",
            "Manage file extensions and glob patterns automatically stored in Git LFS",
            |ui| {
                if repo_root.is_empty() {
                    ui.label(
                        egui::RichText::new(
                            "Open a repository to view and manage tracked file patterns.",
                        )
                        .color(text_muted()),
                    );
                } else {
                    // local_lfs is read from cached_lfs_state
                    if local_lfs.tracked_patterns.is_empty() {
                        ui.label(
                            egui::RichText::new(
                                "No file patterns currently tracked by Git LFS in this repo.",
                            )
                            .color(text_muted()),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(format!(
                                "Currently tracking {} pattern(s):",
                                local_lfs.tracked_patterns.len()
                            ))
                            .font(font_small())
                            .color(text_dim()),
                        );
                        ui.add_space(4.0);
                        let mut to_untrack = None;
                        for pattern in &local_lfs.tracked_patterns {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(pattern).strong().color(accent()));
                                if ui
                                    .add_enabled(idle, egui::Button::new("Untrack").small())
                                    .on_hover_text(format!("Stop tracking '{pattern}' in Git LFS"))
                                    .clicked()
                                {
                                    to_untrack = Some(pattern.clone());
                                }
                            });
                        }
                        if let Some(pat) = to_untrack {
                            clicked = Some(LfsAction::Untrack(pat));
                        }
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Track pattern:")
                                .font(font_body())
                                .color(text_primary()),
                        );
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut state.lfs_pattern_input)
                                .hint_text("e.g. *.psd, *.zip, models/*.onnx")
                                .desired_width(200.0),
                        );
                        let add_clicked = ui
                            .add_enabled(idle, egui::Button::new("+ Track Pattern"))
                            .clicked()
                            || (idle
                                && resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                        if add_clicked && !state.lfs_pattern_input.trim().is_empty() {
                            clicked =
                                Some(LfsAction::Track(state.lfs_pattern_input.trim().to_string()));
                        }
                    });
                }
            },
        );
    }

    if matches_filter(
        filter,
        &["lfs", "lock", "locks", "unlock", "concurrency", "force"],
    ) {
        card_frame(
            ui,
            "Git LFS File Locks",
            "Lock binary files to prevent merge conflicts in multi-user teams",
            |ui| {
                if repo_root.is_empty() {
                    ui.label(
                        egui::RichText::new("Open a repository to view active LFS locks.")
                            .color(text_muted()),
                    );
                    return;
                }
                ui.horizontal(|ui| {
                    if reading {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new("Reading the locks from the server…")
                                .color(text_muted()),
                        );
                    } else if local_lfs.locks.is_empty() {
                        ui.label(
                            egui::RichText::new("No active file locks in this repository.")
                                .color(text_muted()),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} file(s) locked on the server:",
                                local_lfs.locks.len()
                            ))
                            .font(font_small())
                            .color(text_dim()),
                        );
                    }
                    if !reading
                        && ui
                            .add_enabled(
                                local_lfs.has_lfs_attributes,
                                egui::Button::new("↻ Refresh").small(),
                            )
                            .on_hover_text("Ask the LFS server again (git lfs locks)")
                            .clicked()
                    {
                        refresh_lfs_state(state, repo_root, ui.ctx());
                    }
                });
                ui.label(
                    egui::RichText::new("Lock a file from its context menu in the file lists (Git LFS… → Lock LFS File).")
                        .font(font_small())
                        .color(text_muted()),
                );
                if local_lfs.locks.is_empty() {
                    return;
                }
                ui.add_space(4.0);
                for lock in &local_lfs.locks {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(&lock.path).strong().color(text_primary()));
                        ui.label(egui::RichText::new(lfs_lock_owner_text(lock)).font(font_small()).color(text_muted()));
                        if lock.ours != Some(false)
                            && ui
                                .add_enabled(idle, egui::Button::new("Unlock").small())
                                .on_hover_text("Release your lock on the server (git lfs unlock)")
                                .clicked()
                        {
                            clicked = Some(LfsAction::Unlock { path: lock.path.clone(), force: false });
                        }
                        if lock.ours != Some(true) {
                            if state.lfs_force_unlock_confirm.as_deref() == Some(lock.path.as_str()) {
                                let whose = if lock.owner.is_empty() { "the".to_string() } else { format!("{}'s", lock.owner) };
                                ui.label(egui::RichText::new(format!("Take {whose} lock away?")).color(warning()));
                                if ui
                                    .add_enabled(idle, egui::Button::new(egui::RichText::new("Force Unlock").color(danger())).small())
                                    .on_hover_text("git lfs unlock --force: changes they are making can then conflict with yours")
                                    .clicked()
                                {
                                    state.lfs_force_unlock_confirm = None;
                                    clicked = Some(LfsAction::Unlock { path: lock.path.clone(), force: true });
                                }
                                if ui.add(egui::Button::new("Cancel").small()).clicked() {
                                    state.lfs_force_unlock_confirm = None;
                                }
                            } else if ui
                                .add_enabled(idle, egui::Button::new("Force Unlock…").small())
                                .on_hover_text("Take the lock away from whoever holds it (git lfs unlock --force); asks first")
                                .clicked()
                            {
                                state.lfs_force_unlock_confirm = Some(lock.path.clone());
                            }
                        }
                    });
                }
            },
        );
    }

    if let Some(action) = clicked {
        state.queue_lfs_action(action);
    }

    changed
}

/// Who holds an LFS lock and since when, as the lock lists show it.
pub(crate) fn lfs_lock_owner_text(lock: &ctrlgit_core::ops::LfsLock) -> String {
    let owner = match (lock.owner.as_str(), lock.ours) {
        ("", Some(true)) => "you".to_string(),
        ("", _) => "unknown owner".to_string(),
        (owner, Some(true)) => format!("{owner} (you)"),
        (owner, _) => owner.to_string(),
    };
    let since = lock
        .locked_at
        .get(..10)
        .map(|day| format!(", since {day}"))
        .unwrap_or_default();
    format!("locked by {owner}{since}")
}

fn render_diff_blame_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    if matches_filter(
        filter,
        &[
            "diff",
            "unified",
            "side-by-side",
            "compare",
            "context",
            "wrap",
            "word wrap",
            "lines",
            "whitespace",
            "trim",
            "tree",
            "path",
            "flat",
            "file list",
            "changed files",
        ],
    ) {
        let mut show_trim_whitespace = !config.diff_ignore_trim_whitespace;
        card_frame(
            ui,
            "Diff Viewer Defaults",
            "Presentation style for file changes and commit comparisons",
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Default Diff Presentation:")
                            .strong()
                            .color(text_primary()),
                    );
                    if ui
                        .radio_value(&mut config.diff_style, "unified".to_string(), "Unified")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .radio_value(
                            &mut config.diff_style,
                            "side-by-side".to_string(),
                            "Side-by-Side (Split)",
                        )
                        .changed()
                    {
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Default File List:")
                            .strong()
                            .color(text_primary()),
                    );
                    changed |= ui
                        .radio_value(&mut config.files_tree_view, true, "Tree")
                        .changed();
                    changed |= ui
                        .radio_value(&mut config.files_tree_view, false, "Path")
                        .changed();
                });
                ui.add_space(6.0);
                changed |= setting_toggle_row(
                    ui,
                    "Word wrap",
                    "Wrap long lines in the diff and file views and in Compare instead of scrolling sideways (Alt+Z)",
                    &mut config.diff_word_wrap,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Show leading/trailing whitespace differences",
                    "Off hides changes that are only whitespace at the start or end of lines, as VS Code does (staging single lines then needs it on)",
                    &mut show_trim_whitespace,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Collapse unchanged regions",
                    "Show 5 lines around each change; off shows the whole file with its changes",
                    &mut config.flow_diff_collapse_unchanged,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Auto-resolve trivial conflicts",
                    "Pre-select a side in the conflict editor when both sides agree or only one side changed (saved only when you save)",
                    &mut config.conflicts_auto_resolve,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Hide left sidebar during conflict resolution",
                    "Automatically collapse the left navigation sidebar while the conflict merge editor is open",
                    &mut config.conflicts_hide_sidebar,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Hide left sidebar in file views",
                    "Collapse the left navigation sidebar while a diff, a file, its history or a comparison fills the centre",
                    &mut config.diff_hide_sidebar,
                );
            },
        );
        config.diff_ignore_trim_whitespace = !show_trim_whitespace;
    }

    if matches_filter(filter, &["blame", "author", "age", "heatmap", "whitespace"]) {
        card_frame(
            ui,
            "Git Blame Annotations",
            "Settings for inline line blame and author attribution",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Enable inline file blame",
                    "Show the blame toggle in the diff and file views",
                    &mut config.blame_enabled,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Ignore whitespace and moves in blame (-w -M)",
                    "Ignore trivial whitespace changes and moved lines when tracing commit origin",
                    &mut config.blame_ignore_whitespace_and_moves,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Blame age heat-map color scale",
                    "Color-code commit lines according to recency (recent commits red/amber, older blue)",
                    &mut config.file_blame_age_enabled,
                );
                if config.file_blame_age_enabled {
                    changed |= setting_u32_slider_row(
                        ui,
                        "Blame old age threshold",
                        "Days after which a commit line is considered old in the heat-map",
                        &mut config.file_blame_age_old_after_days,
                        30..=3650,
                        " days",
                    );
                }
            },
        );
    }

    changed
}

// ---------------------------------------------------------------------------
// Shortcuts Cheat Sheet Section
// ---------------------------------------------------------------------------

struct ShortcutDef {
    keys: &'static str,
    action: &'static str,
    context: &'static str,
    description: &'static str,
}

const SHORTCUTS: &[ShortcutDef] = &[
    ShortcutDef {
        keys: "Ctrl + ,",
        action: "Open / Exit Settings",
        context: "Global",
        description: "Toggle full-workbench application preferences and configuration",
    },
    ShortcutDef {
        keys: "Ctrl + O",
        action: "Open Repository",
        context: "Global",
        description: "Choose a repository folder with the system file dialog",
    },
    ShortcutDef {
        keys: "Ctrl + Shift + O",
        action: "Clone Repository",
        context: "Global",
        description: "Clone a remote repository from its URL, with progress and cancel",
    },
    ShortcutDef {
        keys: "Ctrl + P",
        action: "Quick File Open",
        context: "Global",
        description: "Fuzzy-find and open any tracked repository file in the built-in viewer/editor",
    },
    ShortcutDef {
        keys: "Ctrl + Shift + P",
        action: "Command Palette",
        context: "Global",
        description: "Search and execute Git operations, view toggles, and repository commands",
    },
    ShortcutDef {
        keys: "Ctrl + T  ·  Ctrl + W",
        action: "New / Close Repository Tab",
        context: "Global",
        description: "Open another repository in a new top-bar tab, or close the active tab",
    },
    ShortcutDef {
        keys: "Ctrl + Tab  /  Ctrl + Shift + Tab",
        action: "Switch Repository Tab",
        context: "Global",
        description: "Cycle forward or backward through open repository tabs",
    },
    ShortcutDef {
        keys: "Ctrl + H",
        action: "Toggle Reflog Timeline",
        context: "Global",
        description: "Open or close the Git Reflog recovery timeline to inspect and restore previous HEAD states",
    },
    ShortcutDef {
        keys: "Ctrl + B  ·  Ctrl + Shift + B",
        action: "Toggle Inspector / Sidebar",
        context: "Global",
        description: "Show or hide the right-hand Inspector panel (Ctrl+B) or left-hand Sidebar (Ctrl+Shift+B)",
    },
    ShortcutDef {
        keys: "F5",
        action: "Refresh Repository",
        context: "Global",
        description: "Reload git status, branches, worktrees, and commit history from disk",
    },
    ShortcutDef {
        keys: "Ctrl + Z",
        action: "Undo Git Action",
        context: "Global",
        description: "Revert the most recent staging, commit, or branch action",
    },
    ShortcutDef {
        keys: "Ctrl + Shift + Z  /  Ctrl + Y",
        action: "Redo Git Action",
        context: "Global",
        description: "Restore what the last Undo reverted",
    },
    ShortcutDef {
        keys: "Ctrl + F",
        action: "Find",
        context: "Diff / File / Merge tool / Graph",
        description: "In a diff, a file or the merge tool: the find bar (match case, whole word, regular expression, Enter / Shift+Enter); elsewhere: search commits by message, author or SHA, as in GitKraken",
    },
    ShortcutDef {
        keys: "↑ / ↓  ·  Page Up / Page Down  ·  Home / End",
        action: "Move Through Commits",
        context: "Graph",
        description: "Select the previous or next commit, a page further, or the first or last row",
    },
    ShortcutDef {
        keys: "Ctrl + +  /  Ctrl + -  /  Ctrl + 0",
        action: "Zoom In / Out / Reset",
        context: "Global",
        description: "Scale the whole window by 10% steps, or back to 100%",
    },
    ShortcutDef {
        keys: "Ctrl + `  /  Ctrl + J",
        action: "Toggle Git Console",
        context: "Global",
        description: "Open or close bottom drawer with git command output and logs",
    },
    ShortcutDef {
        keys: "Escape",
        action: "Exit / Cancel / Return",
        context: "Global",
        description: "Exit Settings, close center diff preview, dismiss modals, or clear multi-selection",
    },
    ShortcutDef {
        keys: "Mouse Back",
        action: "Back to Graph",
        context: "Diff / Settings",
        description: "Return directly to commit graph (Thumb / Extra button 1)",
    },
    ShortcutDef {
        keys: "Alt + Left",
        action: "Back to Graph",
        context: "Diff",
        description: "Navigate back from center diff viewer to graph canvas",
    },
    ShortcutDef {
        keys: "Alt + Z",
        action: "Toggle Word Wrap",
        context: "Diff / File / Compare",
        description: "Wrap long lines instead of scrolling sideways",
    },
    ShortcutDef {
        keys: "Up  /  Down",
        action: "Navigate Files / Lists / Commits",
        context: "Global / Inspector / Reflog",
        description: "Step through files in Inspector and Diff preview, entries in Reflog, categories in Settings, or commits in Graph",
    },
    ShortcutDef {
        keys: "Alt + Up  /  Alt + Down",
        action: "Previous / Next File",
        context: "Diff / Compare / File View",
        description: "Step directly to the previous or next changed file across diff viewer, file viewer, and compare streams",
    },
    ShortcutDef {
        keys: "Shift + F7  /  F7",
        action: "Previous / Next Change",
        context: "Diff / Compare / Merge Tool",
        description: "Jump to the previous or next block of changed lines; in Compare it goes on through the following files, in the merge tool through the conflicts, also from the Output and the find bar",
    },
    ShortcutDef {
        keys: "Drag  ·  Shift + Arrows  ·  Double-Click",
        action: "Select Text",
        context: "Diff / File",
        description: "Select text as in an editor (a line from its number); its other occurrences are highlighted and marked in the overview ruler; right-click to stage, unstage or discard the lines it touches, or copy it",
    },
    ShortcutDef {
        keys: "Ctrl + C  ·  Ctrl + A",
        action: "Copy / Select All",
        context: "Diff / File",
        description: "Copy the selected text, or select the whole side",
    },
    ShortcutDef {
        keys: "Ctrl + Click",
        action: "Toggle Multi-Selection",
        context: "Graph / Files / Sidebar",
        description: "Select multiple commits for combined compare, files for bulk staging/discarding, or stashes, branches and tags to drop or delete together",
    },
    ShortcutDef {
        keys: "Shift + Click",
        action: "Range Selection",
        context: "Graph / Files / Sidebar",
        description: "Select a contiguous range of commits, files, or sidebar stashes, branches and tags",
    },
    ShortcutDef {
        keys: "Delete",
        action: "Drop / Delete Picked Refs",
        context: "Sidebar",
        description: "Drop the stashes, or delete the branches or tags, picked with Ctrl/Shift + Click (asks first); Esc drops the picks",
    },
    ShortcutDef {
        keys: "Right-Click",
        action: "Context Menu",
        context: "Sidebar / Graph / Files",
        description: "Open contextual actions for branches, tags, commits, submodules, or worktrees",
    },
    ShortcutDef {
        keys: "G / B / S",
        action: "Bisect: Good / Bad / Skip",
        context: "Bisect",
        description: "Answer for the commit being tested while the Bisect view is open",
    },
    ShortcutDef {
        keys: "Double-Click",
        action: "Reset Splitter Width",
        context: "Splitters",
        description: "Reset left sidebar or right inspector splitters to standard default width",
    },
];

fn render_shortcuts_section(ui: &mut Ui, filter: Option<&str>) {
    card_frame(
        ui,
        "Keyboard & Navigation Shortcuts",
        "Quick reference cheatsheet for productivity shortcuts",
        |ui| {
            egui::Grid::new("settings_shortcuts_grid")
                .num_columns(3)
                .spacing(vec2(16.0, 8.0))
                .striped(false)
                .show(ui, |ui| {
                    // Header row
                    ui.label(
                        egui::RichText::new("SHORTCUT KEY")
                            .font(font_small())
                            .strong()
                            .color(text_muted()),
                    );
                    ui.label(
                        egui::RichText::new("SCOPE")
                            .font(font_small())
                            .strong()
                            .color(text_muted()),
                    );
                    ui.label(
                        egui::RichText::new("ACTION & DESCRIPTION")
                            .font(font_small())
                            .strong()
                            .color(text_muted()),
                    );
                    ui.end_row();

                    // Rows
                    for sc in SHORTCUTS {
                        if !matches_filter(
                            filter,
                            &[sc.keys, sc.action, sc.context, sc.description],
                        ) {
                            continue;
                        }

                        // Column 1: Key chips
                        render_key_chips(ui, sc.keys);

                        // Column 2: Scope badge (properly sized to text)
                        render_scope_badge(ui, sc.context);

                        // Column 3: Action + description
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(sc.action)
                                    .font(font_body())
                                    .strong()
                                    .color(text_primary()),
                            );
                            ui.label(
                                egui::RichText::new(format!("— {}", sc.description))
                                    .font(font_small())
                                    .color(text_muted()),
                            );
                        });
                        ui.end_row();
                    }
                });
        },
    );
}

fn render_scope_badge(ui: &mut Ui, context: &str) {
    let font = font_small();
    let text_w = ui
        .painter()
        .layout_no_wrap(context.to_string(), font.clone(), info())
        .size()
        .x;
    let badge_w = (text_w + 14.0).max(56.0);
    let (badge_rect, _) = ui.allocate_exact_size(vec2(badge_w, 18.0), Sense::hover());
    ui.painter()
        .rect_filled(badge_rect, CornerRadius::same(3), bg_hover());
    ui.painter().rect_stroke(
        badge_rect,
        CornerRadius::same(3),
        Stroke::new(1.0, border()),
        egui::epaint::StrokeKind::Inside,
    );
    ui.painter().text(
        badge_rect.center(),
        Align2::CENTER_CENTER,
        context,
        font,
        info(),
    );
}

fn render_key_chips(ui: &mut Ui, keys_str: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 0.0);
        let tokens: Vec<&str> = keys_str.split_whitespace().collect();
        for tok in tokens {
            if tok == "+" || tok == "/" {
                ui.label(
                    egui::RichText::new(tok)
                        .font(font_small())
                        .color(text_muted()),
                );
            } else {
                let text_w = ui
                    .painter()
                    .layout_no_wrap(tok.to_string(), font_small(), Color32::WHITE)
                    .size()
                    .x;
                let (rect, _) = ui.allocate_exact_size(vec2(text_w + 10.0, 18.0), Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(3), bg_tertiary());
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(3),
                    Stroke::new(1.0, border()),
                    egui::epaint::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    tok,
                    font_small(),
                    text_bright(),
                );
            }
        }
    });
}

fn render_ai_assistant_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;
    if !matches_filter(
        filter,
        &[
            "ai",
            "assistant",
            "commit",
            "copilot",
            "codex",
            "claude",
            "gemini",
            "ollama",
            "antigravity",
            "byok",
            "llm",
            "model",
            "token",
            "key",
            "conflict",
            "merge",
            "instructions",
            "rules",
            "limit",
            "size",
            "kb",
            "timeout",
            "temperature",
            "diff",
            "endpoint",
        ],
    ) {
        return false;
    }

    card_frame(
        ui,
        "AI Provider & Model",
        "Who gets what is sent, for commit messages and for conflicts alike",
        |ui| {
            // Provider selector
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("Provider")
                        .strong()
                        .color(text_primary()),
                );
                ui.add_space(12.0);
                for p in ctrlgit_core::AiProvider::all() {
                    let selected = config.ai.provider == *p;
                    if ui.selectable_label(selected, p.display_name()).clicked() {
                        config.ai.provider = *p;
                        // Each provider has its own key: a key is never sent to another.
                        config.ai.api_key = ctrlgit_core::secrets::ai_key(*p);
                        config.ai.model = p.default_model().to_string();
                        // A model's name means nothing to another provider.
                        config.ai.conflict_model = String::new();
                        config.ai.endpoint = p.default_endpoint().to_string();
                        state.ai_test_status = None;
                        changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            match config.ai.recipient_note() {
                Ok(note) => setting_status(ui, true, &note),
                Err(refusal) => setting_status(ui, false, &refusal),
            }
            ui.add_space(8.0);

            if config.ai.takes_model() {
                // Model name
                changed |= setting_text_row(
                    ui,
                    "Model Identifier",
                    "The model of commit messages, and of conflicts unless they have their own (e.g. gemini-2.5-flash, sonnet, haiku, gpt-4o-mini, llama3)",
                    &mut config.ai.model,
                    config.ai.provider.default_model(),
                );
                let presets = config.ai.provider.preset_models();
                if presets.len() > 1 {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("Quick Presets:")
                                .font(font_small())
                                .color(text_dim()),
                        );
                        for &preset in presets {
                            let is_curr = config.ai.model.trim() == preset;
                            if ui
                                .selectable_label(
                                    is_curr,
                                    egui::RichText::new(preset).font(font_small()).monospace(),
                                )
                                .clicked()
                                && !is_curr
                            {
                                config.ai.model = preset.to_string();
                                state.ai_test_status = None;
                                changed = true;
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            } else {
                ui.label(
                    egui::RichText::new("This CLI uses its own default model")
                        .font(font_small())
                        .color(text_dim()),
                );
                ui.add_space(4.0);
            }

            // Endpoint URL: a CLI has none. Custom keeps it, as `cli://agy` is written there.
            if config.ai.provider == ctrlgit_core::AiProvider::Custom || config.ai.uses_endpoint() {
                changed |= setting_text_row(
                    ui,
                    "API Endpoint URL",
                    "Base URL of the provider (e.g. http://127.0.0.1:11434 for Ollama, https://api.openai.com/v1, or custom proxy)",
                    &mut config.ai.endpoint,
                    "http://127.0.0.1:11434",
                );
            }

            // API Key
            if config.ai.provider.requires_api_key() {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("API Key / Secret Token")
                                .font(font_body())
                                .color(text_primary()),
                        );
                        let env_note = config
                            .ai
                            .provider
                            .env_var_key()
                            .map(|k| format!(" (or via {k} env var)"))
                            .unwrap_or_default();
                        ui.label(
                            egui::RichText::new(format!(
                                "Authentication key for API access{env_note}"
                            ))
                            .font(font_small())
                            .color(text_dim()),
                        );
                    });
                    let mut key_input = config.ai.api_key.clone();
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut key_input)
                            .password(true)
                            .hint_text("sk-...")
                            .desired_width(280.0),
                    );
                    if response.changed() {
                        config.ai.api_key = key_input;
                        state.ai_test_status = None;
                        changed = true;
                    }
                });
                if !config.ai.effective_api_key().is_empty()
                    && config.ai.api_key.is_empty()
                    && let Some(var) = config.ai.provider.env_var_key()
                {
                    ui.label(
                        egui::RichText::new(format!("✓ Using detected {var} from environment"))
                            .font(font_small())
                            .color(success()),
                    );
                }
                secrets_storage_status(ui);
                ui.add_space(6.0);
            }

            // Connection Test & Feedback
            ui.add_space(6.0);

            if let Some(ref rx) = state.ai_test_rx
                && let Ok(res) = rx.try_recv()
            {
                state.ai_test_status = Some(res);
                state.ai_test_loading = false;
                state.ai_test_rx = None;
            }

            ui.horizontal(|ui| {
                if state.ai_test_loading {
                    ui.add_enabled(false, egui::Button::new("Testing..."));
                    ui.spinner();
                    ui.label(egui::RichText::new("Connecting to provider...").font(font_small()).color(text_dim()));
                } else {
                    let test_btn = ui.button("⚡ Test Connection")
                        .on_hover_text("Send a lightweight ping request to verify provider endpoint & authentication");
                    if test_btn.clicked() {
                        let (tx, rx) = crossbeam_channel::bounded(1);
                        state.ai_test_loading = true;
                        state.ai_test_status = None;
                        state.ai_test_rx = Some(rx);
                        let ai_config = config.ai.clone();
                        let ctx = ui.ctx().clone();
                        std::thread::Builder::new()
                            .name("ctrlgit-ai-test".into())
                            .spawn(move || {
                                let res = ctrlgit_core::ai::test_ai_connection(&ai_config);
                                let _ = tx.send(res);
                                ctx.request_repaint();
                            })
                            .ok();
                    }
                }
                if let Some(res) = &state.ai_test_status {
                    match res {
                        Ok(msg) => {
                            setting_status(ui, true, msg);
                        }
                        Err(err) => {
                            setting_status(ui, false, err);
                        }
                    }
                }
            });
        },
    );

    card_frame(
        ui,
        "Commit Messages",
        "What AI Generate sends, and how it asks",
        |ui| {
            // The choices under the label and wrapped, so a narrow window keeps the page (and the
            // sliders right-aligned below) inside the panel.
            setting_label(
                ui,
                "Commit Message Convention",
                "Structure and formatting rules applied to generated commit message",
            );
            ui.horizontal_wrapped(|ui| {
                for s in ctrlgit_core::AiPromptStyle::all() {
                    let selected = config.ai.prompt_style == *s;
                    if ui.selectable_label(selected, s.display_name()).clicked() && !selected {
                        config.ai.prompt_style = *s;
                        changed = true;
                    }
                }
            });
            ui.add_space(8.0);
            changed |= setting_u32_slider_row_scaled(
                ui,
                "Diff Sent, at Most",
                "A longer diff is cut there and the AI is told it was, with the list of files whole. It goes with no confirmation",
                &mut config.ai.commit_max_diff_kb,
                ctrlgit_core::ai::AI_COMMIT_DIFF_KB_RANGE,
                " KB",
                true,
            );
            changed |= setting_u32_slider_row_scaled(
                ui,
                "Wait for an Answer",
                "Also what Test Connection waits. This request cannot be cancelled",
                &mut config.ai.commit_timeout_seconds,
                ctrlgit_core::ai::AI_COMMIT_TIMEOUT_SECONDS_RANGE,
                " s",
                true,
            );
            // A CLI takes neither, and Anthropic's API is not told a temperature.
            if config.ai.uses_endpoint() {
                changed |= setting_u32_slider_row(
                    ui,
                    "Max Response Tokens",
                    "For the commit message. Conflicts ask for what their length needs",
                    &mut config.ai.max_tokens,
                    50..=4000,
                    " tokens",
                );
                if config.ai.provider != ctrlgit_core::AiProvider::Claude {
                    changed |= setting_slider_row(
                        ui,
                        "Temperature",
                        "Lower values are more repeatable. Conflicts never go above 0.2",
                        &mut config.ai.temperature,
                        0.0..=1.0,
                        "",
                    );
                }
            }
        },
    );

    card_frame(
        ui,
        "Merge Conflicts",
        "What Auto-resolve with AI sends and keeps in mind. The confirmation shows it all before anything goes",
        |ui| {
            if config.ai.takes_model() {
                let conflict_model = config.ai.conflict_model_name();
                changed |= setting_text_row(
                    ui,
                    "Model for Conflicts",
                    "Conflicts are harder than commit messages. Empty: the Model Identifier, or a stronger one if that is the provider's small default",
                    &mut config.ai.conflict_model,
                    &conflict_model,
                );
                ui.add_space(4.0);
            }
            changed |= setting_u32_slider_row_scaled(
                ui,
                "Text Sent, at Most",
                "For the conflicts of one file, both sides and the lines around them. Above it nothing goes. They go in requests of about 20 KB, one after the other",
                &mut config.ai.conflict_max_kb,
                ctrlgit_core::ai::AI_CONFLICT_KB_RANGE,
                " KB",
                true,
            );
            changed |= setting_u32_slider_row_scaled(
                ui,
                "Wait for Each Request",
                "After this long it stops: the answers that came back stay, the other conflicts stay open. A model on this computer can need more",
                &mut config.ai.conflict_timeout_seconds,
                ctrlgit_core::ai::AI_CONFLICT_TIMEOUT_SECONDS_RANGE,
                " s",
                true,
            );
            ui.add_space(8.0);
            let hint = "Prefer the newer API. Keep imports sorted.";
            setting_label(
                ui,
                "Instructions for All Repositories",
                "What the AI has to keep in mind on every conflict. Up to 2000 characters",
            );
            changed |= ui
                .add(
                    egui::TextEdit::multiline(&mut config.ai.conflict_instructions)
                        .hint_text(hint)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                )
                .changed();
            if !repo_root.is_empty() {
                ui.add_space(8.0);
                setting_label(
                    ui,
                    "Instructions for This Repository",
                    "Added to the ones above. Kept in your settings: no branch can change them",
                );
                let mut own = config
                    .ai_repository_instructions
                    .get(repo_root)
                    .cloned()
                    .unwrap_or_default();
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut own)
                            .hint_text(hint)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    if own.trim().is_empty() {
                        config.ai_repository_instructions.remove(repo_root);
                    } else {
                        config
                            .ai_repository_instructions
                            .insert(repo_root.to_string(), own);
                    }
                    changed = true;
                }
            }
        },
    );

    changed
}

fn render_integrations_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;
    if !matches_filter(
        filter,
        &[
            "integration",
            "integrations",
            "forge",
            "github",
            "gitlab",
            "azure",
            "devops",
            "cloud",
            "token",
            "pat",
            "account",
            "enterprise",
            "remote",
            "pull",
            "request",
            "pr",
            "mr",
            "review",
        ],
    ) {
        return false;
    }

    // Check for asynchronous test connection response
    if let Some(ref rx) = state.forge_test_rx
        && let Ok(res) = rx.try_recv()
    {
        state.forge_test_status = Some(res);
        state.forge_test_loading = false;
        state.forge_test_rx = None;
    }

    card_frame(
        ui,
        "Cloud & Forge Accounts",
        "Manage credentials, Personal Access Tokens (PAT), and connection endpoints for GitHub, GitLab, and Azure DevOps",
        |ui| {
            // Horizontal Tab Selector
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in [
                    (ForgeTab::GitHub, "GitHub"),
                    (ForgeTab::GitLab, "GitLab"),
                    (ForgeTab::AzureDevOps, "Azure DevOps"),
                    (ForgeTab::Custom, "Custom / Enterprise"),
                ] {
                    let is_active = state.forge_active_tab == tab;
                    let resp = ui.selectable_label(is_active, egui::RichText::new(label).strong());
                    if resp.clicked() && !is_active {
                        state.forge_active_tab = tab;
                        state.forge_test_status = None;
                    }
                }
            });
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            match state.forge_active_tab {
                ForgeTab::GitHub => {
                    let (cfg, test_prov, token_url, scope_info) = (
                        &mut config.integrations.github,
                        ctrlgit_core::ForgeProvider::GitHub,
                        "https://github.com/settings/tokens/new?scopes=repo,read:org,workflow&description=CtrlGit",
                        "Requires 'repo' (Full control of private repositories) and 'read:org' scopes.",
                    );
                    changed |= render_forge_account_form(
                        ui,
                        state,
                        cfg,
                        test_prov,
                        "GitHub Account & Token",
                        "github.com",
                        token_url,
                        scope_info,
                    );
                }
                ForgeTab::GitLab => {
                    let host = if config.integrations.gitlab.host.trim().is_empty() {
                        "gitlab.com"
                    } else {
                        config.integrations.gitlab.host.trim()
                    };
                    let token_url =
                        format!("https://{host}/-/user_settings/personal_access_tokens");
                    let (cfg, test_prov, scope_info) = (
                        &mut config.integrations.gitlab,
                        ctrlgit_core::ForgeProvider::GitLab,
                        "Requires 'api' and 'read_repository' scopes.",
                    );
                    changed |= render_forge_account_form(
                        ui,
                        state,
                        cfg,
                        test_prov,
                        "GitLab Account & Token",
                        "gitlab.com",
                        &token_url,
                        scope_info,
                    );
                }
                ForgeTab::AzureDevOps => {
                    let (cfg, test_prov, token_url, scope_info) = (
                        &mut config.integrations.azure_devops,
                        ctrlgit_core::ForgeProvider::AzureDevOps,
                        "https://dev.azure.com",
                        "Requires 'Code (Read & write)' or Full Access personal access token.",
                    );
                    changed |= render_forge_account_form(
                        ui,
                        state,
                        cfg,
                        test_prov,
                        "Azure DevOps Account & Token",
                        "dev.azure.com",
                        token_url,
                        scope_info,
                    );
                }
                ForgeTab::Custom => {
                    changed |= render_custom_hosts_form(ui, config, state);
                }
            }
        },
    );

    changed
}

fn render_forge_account_form(
    ui: &mut Ui,
    state: &mut SettingsState,
    account: &mut ctrlgit_core::config::ForgeAccountConfig,
    provider: ctrlgit_core::ForgeProvider,
    section_title: &str,
    default_host: &str,
    token_url: &str,
    scope_info: &str,
) -> bool {
    let mut changed = false;

    // Header info & status badge
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(section_title)
                .font(font_heading())
                .color(text_primary()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if account.enabled && !account.token.trim().is_empty() {
                ui.label(
                    egui::RichText::new("✓ Configured")
                        .font(font_small())
                        .color(success())
                        .strong(),
                );
            } else if !account.enabled {
                ui.label(
                    egui::RichText::new("Disabled")
                        .font(font_small())
                        .color(text_dim()),
                );
            } else {
                ui.label(
                    egui::RichText::new("No token set")
                        .font(font_small())
                        .color(text_dim()),
                );
            }
        });
    });
    ui.add_space(4.0);

    // Toggle enabled
    changed |= setting_toggle_row(
        ui,
        "Enable Integration",
        "Enable Pull Requests, remote repository exploration, and automatic authentication for this provider",
        &mut account.enabled,
    );
    ui.add_space(4.0);

    let (host_desc, user_desc, user_placeholder) = match provider {
        ctrlgit_core::ForgeProvider::AzureDevOps => (
            "Cloud domain with org (dev.azure.com/my-org) or Azure DevOps Server / TFS URL (http://server:8080/tfs)",
            "Organization name (cloud) or Collection name (e.g. DefaultCollection)",
            "organization or collection",
        ),
        ctrlgit_core::ForgeProvider::GitLab => (
            "Domain of the GitLab server (gitlab.com or custom on-premises instance)",
            "Your GitLab username or group (optional)",
            "username",
        ),
        _ => (
            "Domain of the forge server (default cloud domain or custom on-premises instance)",
            "Your account username or organization on this service (optional)",
            "username",
        ),
    };

    // Host
    changed |= setting_text_row(
        ui,
        "Host / Server Domain",
        host_desc,
        &mut account.host,
        default_host,
    );
    ui.add_space(4.0);

    // Username
    changed |= setting_text_row(
        ui,
        "Account Username / Organization",
        user_desc,
        &mut account.username,
        user_placeholder,
    );
    ui.add_space(4.0);

    // Personal Access Token
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("Personal Access Token (PAT)")
                    .font(font_body())
                    .color(text_primary()),
            );
            ui.label(
                egui::RichText::new(scope_info)
                    .font(font_small())
                    .color(text_dim()),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let toggle_btn = if state.forge_show_token {
                "Hide"
            } else {
                "Show"
            };
            if ui
                .small_button(toggle_btn)
                .on_hover_text("Toggle token visibility")
                .clicked()
            {
                state.forge_show_token = !state.forge_show_token;
            }
            let response = ui.add(
                egui::TextEdit::singleline(&mut account.token)
                    .password(!state.forge_show_token)
                    .hint_text("Paste Personal Access Token...")
                    .desired_width(280.0),
            );
            if response.changed() {
                state.forge_test_status = None;
                changed = true;
            }
        });
    });
    secrets_storage_status(ui);
    ui.add_space(4.0);

    // Link to generate token
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        if ui
            .button("🌐 Generate New Token in Browser...")
            .on_hover_text(format!("Open {token_url}"))
            .clicked()
        {
            let _ = open::that_detached(token_url);
        }
    });
    ui.add_space(8.0);

    // Preferred protocol
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("Preferred Remote Protocol")
                    .font(font_body())
                    .color(text_primary()),
            );
            ui.label(
                egui::RichText::new("Protocol used when cloning or setting up new remotes")
                    .font(font_small())
                    .color(text_dim()),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let is_ssh = account.preferred_protocol == "ssh";
            let is_https = !is_ssh;
            if ui
                .selectable_label(is_https, "HTTPS (with token)")
                .clicked()
                && !is_https
            {
                account.preferred_protocol = "https".to_string();
                changed = true;
            }
            if ui.selectable_label(is_ssh, "SSH (with keys)").clicked() && !is_ssh {
                account.preferred_protocol = "ssh".to_string();
                changed = true;
            }
        });
    });
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(8.0);

    // Test Connection Button & Status Feedback
    ui.horizontal(|ui| {
        if state.forge_test_loading {
            ui.add_enabled(false, egui::Button::new("Testing Connection..."));
            ui.spinner();
            ui.label(
                egui::RichText::new("Connecting to forge API...")
                    .font(font_small())
                    .color(text_dim()),
            );
        } else {
            let has_token = !account.token.trim().is_empty();
            let test_btn = ui
                .add_enabled(has_token, egui::Button::new("⚡ Test Connection"))
                .on_hover_text(
                    "Send an authenticated ping request to verify token and permissions",
                );

            if test_btn.clicked() {
                let (tx, rx) = crossbeam_channel::bounded(1);
                state.forge_test_loading = true;
                state.forge_test_status = None;
                state.forge_test_rx = Some(rx);
                let host = if account.host.trim().is_empty() {
                    default_host.to_string()
                } else {
                    account.host.clone()
                };
                let username = account.username.clone();
                let token = account.token.clone();
                let ctx = ui.ctx().clone();
                std::thread::Builder::new()
                    .name("ctrlgit-forge-test".into())
                    .spawn(move || {
                        let res = ctrlgit_core::forge::test_forge_connection(
                            provider,
                            &host,
                            Some(&username),
                            &token,
                        );
                        let _ = tx.send(res);
                        ctx.request_repaint();
                    })
                    .ok();
            }

            if has_token
                && ui
                    .button("🗑 Clear Token")
                    .on_hover_text("Remove saved token")
                    .clicked()
            {
                account.token.clear();
                state.forge_test_status = None;
                changed = true;
            }
        }

        if let Some(res) = &state.forge_test_status {
            match res {
                Ok(msg) => {
                    setting_status(ui, true, msg);
                }
                Err(err) => {
                    setting_status(ui, false, err);
                }
            }
        }
    });

    changed
}

fn render_custom_hosts_form(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
) -> bool {
    let mut changed = false;

    ui.label(
        egui::RichText::new("Custom / On-Premises Git Hosts")
            .font(font_heading())
            .color(text_primary()),
    );
    ui.label(egui::RichText::new("Add custom self-hosted Git enterprise domains (e.g. git.company.com, tfs.internal.corp)").font(font_small()).color(text_dim()));
    secrets_storage_status(ui);
    ui.add_space(8.0);

    // List existing custom hosts
    let mut remove_idx = None;
    for (idx, host_cfg) in config.integrations.custom_hosts.iter_mut().enumerate() {
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&host_cfg.host).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("✕ Remove").clicked() {
                        remove_idx = Some(idx);
                    }
                    let enabled_lbl = if host_cfg.enabled {
                        "Enabled"
                    } else {
                        "Disabled"
                    };
                    if ui.selectable_label(host_cfg.enabled, enabled_lbl).clicked() {
                        host_cfg.enabled = !host_cfg.enabled;
                        changed = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("PAT:")
                        .font(font_small())
                        .color(text_dim()),
                );
                let mut tok = host_cfg.token.clone();
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut tok)
                            .password(true)
                            .desired_width(240.0),
                    )
                    .changed()
                {
                    host_cfg.token = tok;
                    changed = true;
                }
            });
        });
        ui.add_space(4.0);
    }
    if let Some(idx) = remove_idx {
        config.integrations.custom_hosts.remove(idx);
        changed = true;
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut state.custom_host_input)
                .hint_text("git.company.com")
                .desired_width(180.0),
        );
        ui.add(
            egui::TextEdit::singleline(&mut state.custom_token_input)
                .password(true)
                .hint_text("Personal Access Token")
                .desired_width(200.0),
        );
        if ui.button("+ Add Host").clicked() && !state.custom_host_input.trim().is_empty() {
            config
                .integrations
                .custom_hosts
                .push(ctrlgit_core::config::ForgeAccountConfig {
                    enabled: true,
                    host: state.custom_host_input.trim().to_string(),
                    token: state.custom_token_input.trim().to_string(),
                    username: String::new(),
                    preferred_protocol: "https".to_string(),
                });
            state.custom_host_input.clear();
            state.custom_token_input.clear();
            changed = true;
        }
    });

    ui.add_space(16.0);
    card_frame(
        ui,
        "Pull Requests & Code Review Display",
        "Configure default display filters and limits for pull requests and merge requests in the sidebar",
        |ui| {
            // Default Status Filter
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Default Status Filter")
                            .font(font_body())
                            .color(text_primary()),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Default state shown in the sidebar PULL REQUESTS section on startup",
                        )
                        .font(font_small())
                        .color(text_dim()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (val, label) in [
                        ("closed", "Closed"),
                        ("merged", "Merged"),
                        ("all", "All"),
                        ("open", "Open (Active)"),
                    ] {
                        let is_active = config.integrations.pr_state_filter.to_lowercase() == val;
                        if ui.selectable_label(is_active, label).clicked() && !is_active {
                            config.integrations.pr_state_filter = val.to_string();
                            changed = true;
                        }
                    }
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            // Sidebar Display Limit
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Sidebar Display Limit")
                            .font(font_body())
                            .color(text_primary()),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Maximum number of pull requests displayed before showing 'Show more'",
                        )
                        .font(font_small())
                        .color(text_dim()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (lim, label) in [
                        (0, "All (No limit)"),
                        (100, "100"),
                        (50, "50"),
                        (25, "25"),
                        (10, "10"),
                    ] {
                        let is_active = config.integrations.pr_sidebar_limit == lim;
                        if ui.selectable_label(is_active, label).clicked() && !is_active {
                            config.integrations.pr_sidebar_limit = lim;
                            changed = true;
                        }
                    }
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            // Include Drafts
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Include Draft Pull Requests")
                            .font(font_body())
                            .color(text_primary()),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Include work-in-progress draft pull requests in the list",
                        )
                        .font(font_small())
                        .color(text_dim()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut drafts = config.integrations.pr_include_drafts;
                    if ui.checkbox(&mut drafts, "").changed() {
                        config.integrations.pr_include_drafts = drafts;
                        changed = true;
                    }
                });
            });
        },
    );

    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_git_on_path_is_looked_up_once_not_every_frame() {
        let ctx = egui::Context::default();
        let mut config = CtrlGitConfig::default();
        let mut state = SettingsState::default();
        let mut frame = |state: &mut SettingsState| {
            let mut texts = Vec::new();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                render_git_executable_row(ui, &mut config, state);
            });
            output.textures_delta.clear();
            for clipped in &output.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    texts.push(text.galley.text().to_string());
                }
            }
            texts
        };
        frame(&mut state);
        let found = state
            .system_git
            .clone()
            .expect("looked up on the first frame");
        assert_eq!(found, ctrlgit_core::git::exec::find_system_git().ok());
        // What the page shows comes from that answer from then on: say git went missing.
        state.system_git = Some(None);
        for _ in 0..3 {
            let texts = frame(&mut state);
            assert!(
                texts.iter().any(|t| t == "git was not found on PATH"),
                "{texts:?}"
            );
        }
    }

    #[test]
    fn test_settings_categories_coverage() {
        let all = SettingsCategory::all();
        assert_eq!(all.len(), 12);
        assert!(all.contains(&SettingsCategory::Integrations));
        for cat in all {
            assert!(!cat.title().is_empty());
            assert!(!cat.description().is_empty());
        }
    }

    #[test]
    fn test_matches_filter() {
        assert!(matches_filter(None, &["rebase", "pull"]));
        assert!(matches_filter(Some("rebase"), &["rebase", "pull"]));
        assert!(matches_filter(Some("REBASE"), &["rebase", "pull"]));
        assert!(!matches_filter(Some("cherry"), &["rebase", "pull"]));
    }

    #[test]
    fn test_shortcuts_definitions() {
        assert!(!SHORTCUTS.is_empty());
        for sc in SHORTCUTS {
            assert!(!sc.keys.is_empty());
            assert!(!sc.action.is_empty());
            assert!(!sc.description.is_empty());
        }
    }

    #[test]
    fn test_integrations_pull_request_setting_filter_and_defaults() {
        assert!(matches_filter(
            Some("pull"),
            &[
                "integration",
                "integrations",
                "forge",
                "github",
                "gitlab",
                "azure",
                "devops",
                "cloud",
                "token",
                "pat",
                "account",
                "enterprise",
                "remote",
                "pull",
                "request",
                "pr",
                "mr",
                "review",
            ]
        ));
        assert!(matches_filter(
            Some("review"),
            &[
                "integration",
                "integrations",
                "forge",
                "github",
                "gitlab",
                "azure",
                "devops",
                "cloud",
                "token",
                "pat",
                "account",
                "enterprise",
                "remote",
                "pull",
                "request",
                "pr",
                "mr",
                "review",
            ]
        ));
        let config = CtrlGitConfig::default();
        assert_eq!(config.integrations.pr_state_filter, "open");
        assert_eq!(config.integrations.pr_sidebar_limit, 25);
        assert!(config.integrations.pr_include_drafts);
    }

    #[test]
    fn test_editor_setting_filter_and_defaults() {
        assert!(matches_filter(
            Some("vscode"),
            &["editor", "vscode", "code"]
        ));
        assert!(matches_filter(
            Some("editor"),
            &["editor", "vscode", "code"]
        ));
        let config = CtrlGitConfig::default();
        assert_eq!(config.editor_command, "code");
        assert!(!config.auto_open_in_editor);
    }
}
