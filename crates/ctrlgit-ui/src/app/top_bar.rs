//! The title bar at the top of the window, the primary tabs in it, the zoom control, and the bar of
//! the open repositories under it.

use super::*;

impl CtrlGitApp {
    /// The title bar: the File and Repository menus with the repository › branch crumbs, the
    /// primary tabs, the zoom and the panel toggles.
    pub(super) fn render_top_bar(
        &mut self,
        ui: &mut egui::Ui,
        next_open_repo: &mut Option<String>,
        next_close_tab: &mut Option<usize>,
    ) {
        let ctx = ui.ctx().clone();
        // The title bar is the deepest layer; it has no bottom margin, so the active tab reaches
        // its edge and opens into the chrome below.
        let top_bar_frame = bar_frame(ui.style()).inner_margin(egui::Margin {
            left: 8,
            right: 8,
            top: 4,
            bottom: 0,
        });
        egui::Panel::top("top_menu")
            .frame(top_bar_frame)
            .show_separator_line(false)
            .show(ui, |ui| {
                let avail_w = ui.available_width();

                // Panel toggles and zoom controls live on the right; tools are in the action bar above the graph.
                let zoom_controls_w: f32 = if avail_w >= 560.0 { 96.0 } else { 0.0 };
                let needed_right_w: f32 = 26.0 * 2.0 + 4.0 + zoom_controls_w;
                let right_need_w = needed_right_w.min((avail_w * 0.88).max(180.0));

                // Primary tabs are centred on the window. Not on the graph area: the sidebar and the
                // inspector come and go with what is selected (a diff puts the sidebar aside, Reflog
                // and Settings have no inspector), and the tabs moved with them.
                let stable_tabs_w = self.stable_primary_tabs_width(ui);
                let transient_tabs_w = self.transient_primary_tabs_width(ui);
                let gap = ui.spacing().item_spacing.x;
                let max_left_w = (avail_w - stable_tabs_w - gap * 2.0 - right_need_w).max(0.0);
                // Keep File / Repository and the current branch visible: on a narrow window the tabs
                // move right of the centre rather than push the branch out of view. This depends on
                // the window's width only, never on the selection.
                let min_left_w = 300.0_f32.min(max_left_w);
                let left_w = (avail_w * 0.5 - gap - stable_tabs_w * 0.5)
                    .max(min_left_w)
                    .min(max_left_w);
                // The file tab takes what is left before the right zone, and is clipped past it.
                let tabs_w = (stable_tabs_w + transient_tabs_w)
                    .min((avail_w - left_w - gap * 2.0 - right_need_w).max(stable_tabs_w));

                // A third menu on the bar only where the repository and its branch keep
                // their room beside it.
                let view_menu_on_bar = left_w >= ui_px(330.0);

                let zone_ltr = egui::Layout::left_to_right(egui::Align::Center);
                let zone_rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.horizontal(|ui| {
                    let (bar_rect, _) =
                        ui.allocate_exact_size(vec2(avail_w, TOP_BAR_HEIGHT), Sense::hover());
                    let left_rect = Rect::from_min_size(bar_rect.min, vec2(left_w, TOP_BAR_HEIGHT));
                    let tabs_rect = Rect::from_min_size(
                        pos2(left_rect.right() + gap, bar_rect.top()),
                        vec2(tabs_w, TOP_BAR_HEIGHT),
                    );
                    let right_rect = Rect::from_min_max(
                        pos2(tabs_rect.right() + gap, bar_rect.top()),
                        bar_rect.right_bottom(),
                    );
                    top_bar_zone(ui, left_rect, zone_ltr, |ui| {
                        ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));

                        egui::MenuBar::new().ui(ui, |ui| {
                            // File: where repositories come from and the application itself.
                            // Repository: what to do with the one that is open. Nothing in both.
                            ui.menu_button("File", |ui| {
                                if ui
                                    .add(
                                        egui::Button::new("New Repository Tab…")
                                            .shortcut_text(crate::keys::Shortcut::NewTab.label()),
                                    )
                                    .clicked()
                                {
                                    self.open_repository_dialog();
                                    crate::popup::close(ui);
                                }
                                if ui
                                    .add(egui::Button::new("Open Repository…").shortcut_text(
                                        crate::keys::Shortcut::OpenRepository.label(),
                                    ))
                                    .clicked()
                                {
                                    self.open_repository_dialog();
                                    crate::popup::close(ui);
                                }
                                if self.open_repo_tabs.len() > 1
                                    && ui
                                        .add(
                                            egui::Button::new("Close Repository Tab")
                                                .shortcut_text(
                                                    crate::keys::Shortcut::CloseTab.label(),
                                                ),
                                        )
                                        .clicked()
                                {
                                    if let Some(pos) = self
                                        .open_repo_tabs
                                        .iter()
                                        .position(|r| r == &self.repo_root)
                                    {
                                        *next_close_tab = Some(pos);
                                    }
                                    crate::popup::close(ui);
                                }
                                if ui
                                    .add(egui::Button::new("Clone Repository…").shortcut_text(
                                        crate::keys::Shortcut::CloneRepository.label(),
                                    ))
                                    .clicked()
                                {
                                    self.open_clone_dialog();
                                    crate::popup::close(ui);
                                }
                                let recent: Vec<String> = self
                                    .config
                                    .recent_repos
                                    .iter()
                                    .filter(|path| **path != self.repo_root)
                                    .take(10)
                                    .cloned()
                                    .collect();
                                ui.add_enabled_ui(!recent.is_empty(), |ui| {
                                    ui.menu_button("Open Recent", |ui| {
                                        for path in &recent {
                                            let name = repo_display_name(path);
                                            if ui.button(&name).on_hover_text(path).clicked() {
                                                *next_open_repo = Some(path.clone());
                                                crate::popup::close(ui);
                                            }
                                        }
                                    });
                                });
                                ui.separator();
                                if self.active_tab == AppTab::Settings {
                                    if ui
                                        .add(
                                            egui::Button::new("Exit Settings").shortcut_text("Esc"),
                                        )
                                        .clicked()
                                    {
                                        self.active_tab = AppTab::Graph;
                                        crate::popup::close(ui);
                                    }
                                } else if ui
                                    .add(
                                        egui::Button::new("Settings")
                                            .shortcut_text(crate::keys::Shortcut::Settings.label()),
                                    )
                                    .clicked()
                                {
                                    self.active_tab = AppTab::Settings;
                                    crate::popup::close(ui);
                                }
                                if !view_menu_on_bar {
                                    ui.separator();
                                    ui.menu_button("View", |ui| self.view_menu_entries(ui, &ctx));
                                }
                                ui.separator();
                                if ui
                                    .button("Check for Updates")
                                    .on_hover_text(
                                        "Look for a newer release of CtrlGit on GitHub now",
                                    )
                                    .clicked()
                                {
                                    self.check_for_updates();
                                    crate::popup::close(ui);
                                }
                                if ui.button("Quit").clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });

                            ui.menu_button("Repository", |ui| {
                                if let Some(parent) = self
                                    .repo_state
                                    .as_ref()
                                    .and_then(|r| r.parent_repo.as_ref())
                                {
                                    let parent_root = parent.root.clone();
                                    if ui
                                        .add(
                                            egui::Button::new(format!(
                                                "↖ Return to {}",
                                                parent.name
                                            ))
                                            .shortcut_text(
                                                crate::keys::Shortcut::ReturnToParent.label(),
                                            ),
                                        )
                                        .clicked()
                                    {
                                        *next_open_repo = Some(parent_root);
                                        crate::popup::close(ui);
                                    }
                                    ui.separator();
                                }
                                let has_repo = self.repo_state.is_some();
                                ui.add_enabled_ui(has_repo, |ui| {
                                    // The toolbar's Undo and Redo, with their keys.
                                    if ui
                                        .add(
                                            egui::Button::new("Undo")
                                                .shortcut_text(crate::keys::Shortcut::Undo.label()),
                                        )
                                        .on_hover_text("Undo the last commit, reset or checkout")
                                        .clicked()
                                    {
                                        self.run_undo();
                                        crate::popup::close(ui);
                                    }
                                    if ui
                                        .add_enabled(
                                            self.redo_available,
                                            egui::Button::new("Redo")
                                                .shortcut_text(crate::keys::Shortcut::Redo.label()),
                                        )
                                        .clicked()
                                    {
                                        self.run_redo();
                                        crate::popup::close(ui);
                                    }
                                    ui.separator();
                                    if ui.button("Fetch All Remotes").clicked() {
                                        let prune = self.config.fetch_auto_prune;
                                        self.run_git_action_async(
                                            "Fetch all remotes",
                                            move |root| {
                                                fetch(&root, prune).map_err(|e| e.to_string())
                                            },
                                        );
                                        crate::popup::close(ui);
                                    }
                                    let (pull_mode, options) = self.configured_pull();
                                    if ui.button(pull_mode.label()).clicked() {
                                        self.run_git_action_async(pull_mode.label(), move |root| {
                                            pull(&root, pull_mode, options)
                                                .map_err(|e| e.to_string())
                                        });
                                        crate::popup::close(ui);
                                    }
                                    if ui.button("Push").clicked() {
                                        self.run_git_action_async("Push", |root| {
                                            push(&root, None).map_err(|e| e.to_string())
                                        });
                                        crate::popup::close(ui);
                                    }
                                    if ui
                                        .button("Pull From…")
                                        .on_hover_text(
                                            "Pull a branch of a remote other than the upstream",
                                        )
                                        .clicked()
                                    {
                                        self.open_pull_from();
                                        crate::popup::close(ui);
                                    }
                                    if ui
                                        .button("Push To…")
                                        .on_hover_text(
                                            "Push the current branch to a remote branch you choose",
                                        )
                                        .clicked()
                                    {
                                        self.open_push_to(false);
                                        crate::popup::close(ui);
                                    }
                                    // Where Tower and GitKraken have it: the branches merged or
                                    // gone, listed to tick and delete together.
                                    if ui
                                        .button("Clean Up Branches…")
                                        .on_hover_text(
                                            "Delete the local branches merged into the current one, or whose remote branch is gone",
                                        )
                                        .clicked()
                                    {
                                        self.open_branch_cleanup();
                                        crate::popup::close(ui);
                                    }
                                    ui.separator();
                                    let has_commits =
                                        self.repo_state.as_ref().is_some_and(|r| r.head.is_some());
                                    if ui
                                        .add_enabled(
                                            has_commits,
                                            egui::Button::new("Sparse Checkout…"),
                                        )
                                        .on_hover_text(
                                            "Choose the folders in the working tree (git sparse-checkout)",
                                        )
                                        .clicked()
                                    {
                                        self.open_sparse_checkout();
                                        crate::popup::close(ui);
                                    }
                                    if self.repo_health().is_some_and(|h| h.shallow)
                                        && ui
                                            .button("Fetch Full History")
                                            .on_hover_text(
                                                "A shallow clone: fetch the rest of its history (git fetch --unshallow)",
                                            )
                                            .clicked()
                                    {
                                        self.fetch_full_history();
                                        crate::popup::close(ui);
                                    }
                                    if ui
                                        .button("Large Repository Settings…")
                                        .on_hover_text(
                                            "Commit-graph, git maintenance, file system monitor and untracked cache",
                                        )
                                        .clicked()
                                    {
                                        self.open_large_repo_settings();
                                        crate::popup::close(ui);
                                    }
                                    ui.separator();
                                    if ui.button("Reveal in File Manager").clicked() {
                                        let root = self.repo_root.clone();
                                        self.set_status(format!("Opened '{root}' in file manager"));
                                        let shown = root.clone();
                                        crate::external::open(&ctx, root, move |e| {
                                            format!(
                                                "Could not reveal '{shown}' in file manager: {e}"
                                            )
                                        });
                                        crate::popup::close(ui);
                                    }
                                    if ui.button("Open in Terminal").clicked() {
                                        if let Err(e) = open_terminal(&self.repo_root) {
                                            self.set_status(format!(
                                                "Could not open a terminal: {e}"
                                            ));
                                        }
                                        crate::popup::close(ui);
                                    }
                                    if crate::external_editor::external_entry(ui, |name| {
                                        format!("Open Repository in {name}")
                                    })
                                    .is_some()
                                    {
                                        self.open_repository_in_external_editor();
                                        crate::popup::close(ui);
                                    }
                                    ui.separator();
                                    if ui
                                        .add(
                                            egui::Button::new("Refresh").shortcut_text(
                                                crate::keys::Shortcut::Refresh.label(),
                                            ),
                                        )
                                        .clicked()
                                    {
                                        self.refresh_state();
                                        crate::popup::close(ui);
                                    }
                                });
                            });

                            // View: what the window shows, and the ways to find things in
                            // it. On the bar where it leaves the branch its room, else at
                            // the end of the File menu.
                            if view_menu_on_bar {
                                ui.menu_button("View", |ui| self.view_menu_entries(ui, &ctx));
                            }

                            ui.separator();

                            // Repository › branch, inside the menu bar: egui's MenuBar takes the zone's
                            // whole width, so anything after it was out of view. Both names shorten
                            // with "…" to the room left before the tabs (the full names on hover).
                            let repo_name = self
                                .repo_state
                                .as_ref()
                                .map(|r| r.name.clone())
                                .unwrap_or_else(|| "CtrlGit".to_string());
                            // A rebase leaves HEAD detached: name the branch being rebased. Otherwise a
                            // detached HEAD (as submodules usually are) shows its commit.
                            let current_branch = self
                                .repo_state
                                .as_ref()
                                .and_then(|r| {
                                    r.branch.clone().or_else(|| {
                                        if r.operation.as_deref() == Some("rebase") {
                                            r.operation_detail.as_ref().map(|d| d.source.clone())
                                        } else {
                                            r.head.as_ref().map(|h| {
                                                format!(
                                                    "{} (detached)",
                                                    h.chars().take(7).collect::<String>()
                                                )
                                            })
                                        }
                                    })
                                })
                                .unwrap_or_else(|| "HEAD".to_string());
                            let in_operation = self
                                .repo_state
                                .as_ref()
                                .is_some_and(|r| r.operation.is_some());

                            // In a submodule the first crumb leads back to the main repository. It is
                            // the one visible way back (with Repository > Return, Alt+Up and the
                            // mouse's back button), so it never hides: on a narrow bar it is "↖" alone.
                            if let Some(parent) = self
                                .repo_state
                                .as_ref()
                                .and_then(|r| r.parent_repo.as_ref())
                            {
                                let room = ui.available_width();
                                let label = if room >= 240.0 {
                                    crate::fit::elided(
                                        ui,
                                        &format!("↖ {}", parent.name),
                                        font_small(),
                                        warning(),
                                        (room * 0.3).min(180.0),
                                    )
                                } else {
                                    crate::fit::elided(ui, "↖", font_small(), warning(), 40.0)
                                };
                                let parent_btn = ui.add(tinted_galley_button(label, warning()));
                                let parent_btn = accessible(
                                    parent_btn,
                                    egui::Role::Button,
                                    None,
                                    "Return to the main repository",
                                );
                                if parent_btn
                                    .on_hover_text(format!(
                                        "Return to the main repository {}\n{} ({})",
                                        parent.name,
                                        parent.root,
                                        crate::keys::Shortcut::ReturnToParent.label()
                                    ))
                                    .clicked()
                                {
                                    *next_open_repo = Some(parent.root.clone());
                                }
                                ui.label(
                                    egui::RichText::new("›")
                                        .font(font_small())
                                        .color(text_dim()),
                                );
                            }

                            let room = ui.available_width() - 8.0;
                            if room >= 180.0 {
                                let (r_ic, _) = ui
                                    .allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                                paint_codicon(ui.painter(), r_ic, Codicon::Folder, info());
                                let repo_room = (room * 0.4).min(220.0);
                                let galley = crate::fit::elided(
                                    ui,
                                    &repo_name,
                                    font_small(),
                                    text_bright(),
                                    repo_room,
                                );
                                let repo_btn =
                                    ui.add(egui::Label::new(galley).sense(Sense::click()));
                                if repo_btn.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if repo_btn
                                    .on_hover_text(format!(
                                        "{repo_name}\nOpen the repository manager"
                                    ))
                                    .clicked()
                                {
                                    self.sidebar_state.show_repo_manager =
                                        !self.sidebar_state.show_repo_manager;
                                }
                                ui.label(
                                    egui::RichText::new("›")
                                        .font(font_small())
                                        .color(text_dim()),
                                );
                            }
                            let branch_color = if in_operation { warning() } else { success() };
                            let branch_room = ui.available_width() - 8.0;
                            if let Some(chip) = crate::fit::chip_within(
                                ui,
                                Some(Codicon::GitBranch),
                                &current_branch,
                                branch_color,
                                font_small(),
                                branch_room.min(320.0),
                            ) {
                                chip.on_hover_text(format!("Current branch: {current_branch}"));
                            }
                        });
                    });

                    // Centre Zone: Primary tabs (Graph, Compare, Reflog, Changes), centred on the window
                    top_bar_zone(ui, tabs_rect, zone_ltr, |ui| self.render_primary_tabs(ui));

                    // Right Zone: zoom controls and panel toggles; tools sit in the action bar above the graph.
                    top_bar_zone(ui, right_rect, zone_rtl, |ui| {
                        ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                        if self.active_tab != AppTab::Settings {
                            let is_insp = self.is_inspector_visible();
                            let insp_tt = if is_insp {
                                crate::keys::Shortcut::ToggleInspector.hint("Hide Inspector Panel")
                            } else {
                                crate::keys::Shortcut::ToggleInspector.hint("Show Inspector Panel")
                            };
                            if codicon_icon_toggle_button(
                                ui,
                                Codicon::LayoutSidebarRight,
                                14.0,
                                is_insp,
                                &insp_tt,
                            )
                            .clicked()
                            {
                                self.toggle_inspector();
                            }

                            let is_sb = self.is_sidebar_visible();
                            let sb_tt = if is_sb {
                                crate::keys::Shortcut::ToggleSidebar.hint("Hide Left Sidebar")
                            } else {
                                crate::keys::Shortcut::ToggleSidebar.hint("Show Left Sidebar")
                            };
                            if codicon_icon_toggle_button(
                                ui,
                                Codicon::LayoutSidebarLeft,
                                14.0,
                                is_sb,
                                &sb_tt,
                            )
                            .clicked()
                            {
                                self.toggle_sidebar();
                            }
                        }
                        if ui.available_width() >= 92.0 {
                            if self.active_tab != AppTab::Settings {
                                let (sep_rect, _) =
                                    ui.allocate_exact_size(vec2(6.0, 14.0), Sense::hover());
                                ui.painter().line_segment(
                                    [
                                        pos2(sep_rect.center().x, sep_rect.top() + 1.0),
                                        pos2(sep_rect.center().x, sep_rect.bottom() - 1.0),
                                    ],
                                    Stroke::new(1.0, border_subtle()),
                                );
                            }
                            self.render_zoom_controls(ui);
                        }
                    });
                });
            });
    }

    /// Width of the primary tabs that stay put whatever is selected (Graph, Compare, Reflog,
    /// Bisect while bisecting, Changes while there are changes), mirroring `render_primary_tabs`.
    /// The strip is centred on this width alone, so opening a file, switching to Reflog or
    /// Settings, or hiding a side panel never moves the tabs.
    fn stable_primary_tabs_width(&self, ui: &egui::Ui) -> f32 {
        let mut widths = vec![
            tab_item_width(ui, "Graph", false),
            tab_item_width(ui, "Compare", false),
            tab_item_width(ui, "Reflog", false),
        ];
        if self.repo_state.as_ref().is_some_and(|r| r.bisect.is_some()) {
            widths.push(tab_item_width(ui, "Bisect", false));
        }
        if self
            .repo_state
            .as_ref()
            .is_some_and(|repo| repo.changes > 0)
        {
            widths.push(tab_item_width(ui, "Changes", true));
        }
        let gap = ui.spacing().item_spacing.x * (widths.len().saturating_sub(1)) as f32;
        widths.iter().sum::<f32>() + gap
    }

    /// Width of the tab of the file open in the editor, laid out after the stable tabs.
    fn transient_primary_tabs_width(&self, ui: &egui::Ui) -> f32 {
        match self.editor_file_path.as_ref() {
            Some(path) if self.active_tab != AppTab::Settings => {
                ui.spacing().item_spacing.x + tab_item_width(ui, &editor_tab_label(path), false)
            }
            _ => 0.0,
        }
    }

    fn render_primary_tabs(&mut self, ui: &mut egui::Ui) {
        // Settings shows the same tabs, none active, so entering it moves nothing.
        let in_settings = self.active_tab == AppTab::Settings;
        let bisecting = self.repo_state.as_ref().is_some_and(|r| r.bisect.is_some());
        let bisect_shown =
            !in_settings && bisecting && self.bisect_open && self.active_tab == AppTab::Graph;
        let is_graph = !in_settings
            && self.active_tab == AppTab::Graph
            && self.editor_file_path.is_none()
            && !bisect_shown;
        if render_primary_tab(ui, is_graph, Codicon::GitCommit, "Graph", None) {
            self.active_tab = AppTab::Graph;
            self.bisect_open = false;
            self.inspector_state.selected_file = None;
            self.inspector_state.diff_content = None;
            self.editor_file_path = None;
        }
        if render_compare_tab(ui, self.active_tab == AppTab::Compare) {
            self.active_tab = AppTab::Compare;
        }
        if render_primary_tab(
            ui,
            self.active_tab == AppTab::Reflog,
            Codicon::History,
            "Reflog",
            None,
        ) {
            self.active_tab = AppTab::Reflog;
            self.bisect_open = false;
            self.editor_file_path = None;
            self.load_reflog_if_needed();
        }
        if bisecting && render_primary_tab(ui, bisect_shown, Codicon::Search, "Bisect", None) {
            self.active_tab = AppTab::Graph;
            self.bisect_open = true;
        }

        let changes_count = self
            .repo_state
            .as_ref()
            .map(|repo| repo.changes)
            .unwrap_or(0);
        if changes_count > 0 {
            let is_wip_active = !in_settings
                && self.selected_hashes.contains("WORKTREE")
                && self.active_tab == AppTab::Graph
                && self.editor_file_path.is_none()
                && self.commit_detail.is_none();
            if render_primary_tab(
                ui,
                is_wip_active,
                Codicon::DiffUnified,
                "Changes",
                Some(changes_count),
            ) {
                self.show_working_changes();
            }
        }

        // Last, so that opening or closing a file never shifts the tabs before it.
        if !in_settings
            && let Some(path) = self.editor_file_path.clone()
            && render_primary_tab(
                ui,
                self.active_tab == AppTab::Graph,
                Codicon::File,
                &editor_tab_label(&path),
                None,
            )
        {
            self.editor_file_path = None;
        }
    }

    pub(super) fn render_repo_tabs_bar(
        &mut self,
        ui: &mut egui::Ui,
        next_open_repo: &mut Option<String>,
        next_close_tab: &mut Option<usize>,
    ) {
        let mut close_tab_idx: Option<usize> = None;
        let mut switch_to_tab: Option<String> = None;
        let mut trigger_new_tab = false;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            for (idx, repo_path) in self.open_repo_tabs.iter().enumerate() {
                let is_active = repo_path == &self.repo_root;

                let (repo_name, branch_name, has_changes) = if is_active {
                    let name = self
                        .repo_state
                        .as_ref()
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| repo_display_name(repo_path));
                    let branch = self
                        .repo_state
                        .as_ref()
                        .and_then(|r| r.branch.clone())
                        .unwrap_or_else(|| "HEAD".to_string());
                    let changes = self.repo_state.as_ref().map_or(0, |r| r.changes);
                    (name, branch, changes > 0)
                } else if let Some(cached) = self.repo_cache.iter().find(|c| &c.root == repo_path) {
                    let name = cached.state.name.clone();
                    let branch = cached
                        .state
                        .branch
                        .clone()
                        .unwrap_or_else(|| "HEAD".to_string());
                    let changes = cached.state.changes;
                    (name, branch, changes > 0)
                } else {
                    (repo_display_name(repo_path), String::new(), false)
                };

                let bg_color = if is_active { chrome() } else { bg_secondary() };
                let stroke_color = if is_active { accent() } else { border_subtle() };

                let frame = egui::Frame::new()
                    .fill(bg_color)
                    .stroke(Stroke::new(1.0, stroke_color))
                    .corner_radius(CornerRadius {
                        nw: 4,
                        ne: 4,
                        sw: 2,
                        se: 2,
                    })
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 6,
                        top: 3,
                        bottom: 3,
                    });

                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        let (ic_rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        paint_codicon(
                            ui.painter(),
                            ic_rect,
                            Codicon::Repo,
                            if is_active { accent() } else { text_dim() },
                        );

                        let mut tab_label = repo_name.clone();
                        if has_changes {
                            tab_label.push('*');
                        }
                        if !branch_name.is_empty() {
                            tab_label.push_str(&format!(" ({})", branch_name));
                        }

                        let tab_btn = ui.add(
                            egui::Label::new(
                                egui::RichText::new(&tab_label)
                                    .color(if is_active {
                                        text_bright()
                                    } else {
                                        text_primary()
                                    })
                                    .font(font_small()),
                            )
                            .sense(Sense::click()),
                        );

                        if tab_btn.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if tab_btn.clicked() && !is_active {
                            switch_to_tab = Some(repo_path.clone());
                        }

                        let close_btn = ui.add(
                            egui::Label::new(
                                egui::RichText::new("×")
                                    .color(if is_active {
                                        text_primary()
                                    } else {
                                        text_dim()
                                    })
                                    .font(font_body()),
                            )
                            .sense(Sense::click()),
                        );

                        if close_btn.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if close_btn.clicked() {
                            close_tab_idx = Some(idx);
                        }
                    });
                });
            }

            let plus_btn = ui.add(
                egui::Button::new(egui::RichText::new("+").font(font_body()))
                    .min_size(vec2(22.0, 22.0)),
            );
            if plus_btn
                .on_hover_text(crate::keys::Shortcut::NewTab.hint("Open repository in a new tab"))
                .clicked()
            {
                trigger_new_tab = true;
            }
        });

        if let Some(target) = switch_to_tab {
            *next_open_repo = Some(target);
        }
        if let Some(idx) = close_tab_idx {
            *next_close_tab = Some(idx);
        }
        if trigger_new_tab {
            self.open_repository_dialog();
        }
    }

    /// The entries of the View menu. Every one has a key of its own, shown beside it: the menu
    /// is where the keys are learned.
    fn view_menu_entries(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let entry = |ui: &mut egui::Ui, label: &str, keys: Option<crate::keys::Shortcut>| {
            let button = egui::Button::new(label);
            let button = match keys {
                None => button,
                Some(keys) => button.shortcut_text(keys.label()),
            };
            let clicked = ui.add(button).clicked();
            if clicked {
                crate::popup::close(ui);
            }
            clicked
        };
        if entry(
            ui,
            "Command Palette…",
            Some(crate::keys::Shortcut::CommandPalette),
        ) {
            self.command_palette
                .open(PaletteMode::Commands, &self.repo_root);
        }
        if entry(ui, "Go to File…", Some(crate::keys::Shortcut::GoToFile)) {
            self.command_palette
                .open(PaletteMode::Files, &self.repo_root);
        }
        if entry(ui, "Find in Graph", Some(crate::keys::Shortcut::Find)) {
            self.execute_palette_command(PaletteCommand::FindInGraph);
        }
        if !self.repo_root.is_empty() {
            let mut first_parent = self.first_parent_history();
            if ui
                .add(crate::toggles::CheckBox::new(
                    &mut first_parent,
                    "First-Parent History",
                ))
                .on_hover_text("Only each branch's line and its merges (git log --first-parent)")
                .clicked()
            {
                crate::popup::close(ui);
                self.set_first_parent_history(first_parent);
            }
        }
        ui.separator();
        if entry(
            ui,
            "Left Sidebar",
            Some(crate::keys::Shortcut::ToggleSidebar),
        ) {
            self.toggle_sidebar();
        }
        if entry(
            ui,
            "Inspector Panel",
            Some(crate::keys::Shortcut::ToggleInspector),
        ) {
            self.toggle_inspector();
        }
        if entry(
            ui,
            "Git Console",
            Some(crate::keys::Shortcut::ToggleConsole),
        ) {
            self.execute_palette_command(PaletteCommand::ToggleConsole);
        }
        if entry(ui, "Terminal Drawer", None) {
            self.execute_palette_command(PaletteCommand::ToggleTerminal);
        }
        ui.separator();
        if entry(ui, "Word Wrap", Some(crate::keys::Shortcut::WordWrap)) {
            self.toggle_word_wrap();
        }
        let markdown = self.markdown_preview_possible();
        let preview = ui
            .add_enabled(
                markdown,
                egui::Button::new("Markdown Preview")
                    .shortcut_text(crate::keys::Shortcut::MarkdownPreview.label()),
            )
            .on_disabled_hover_text(markdown_view::MARKDOWN_FIRST);
        if preview.clicked() {
            crate::popup::close(ui);
            self.toggle_markdown_preview();
        }
        ui.separator();
        if entry(ui, "Zoom In", Some(crate::keys::Shortcut::ZoomIn)) {
            let zoom = normalize_zoom_factor(self.config.ui_zoom_factor) + UI_ZOOM_STEP;
            self.set_zoom_factor(ctx, zoom);
        }
        if entry(ui, "Zoom Out", Some(crate::keys::Shortcut::ZoomOut)) {
            let zoom = normalize_zoom_factor(self.config.ui_zoom_factor) - UI_ZOOM_STEP;
            self.set_zoom_factor(ctx, zoom);
        }
        if entry(ui, "Actual Size", Some(crate::keys::Shortcut::ActualSize)) {
            self.set_zoom_factor(ctx, UI_ZOOM_DEFAULT);
        }
        ui.separator();
        if entry(ui, "Keyboard Shortcuts", None) {
            self.settings_state.active_category = crate::settings::SettingsCategory::Shortcuts;
            self.active_tab = AppTab::Settings;
        }
    }

    pub(super) fn set_zoom_factor(&mut self, ctx: &egui::Context, zoom: f32) {
        let zoom = normalize_zoom_factor(zoom);
        self.config.ui_zoom_factor = zoom;
        self.applied_zoom = zoom;
        crate::theme::apply_zoom(ctx, zoom);
        let _ = ctrlgit_core::config::save_config(&self.config);
    }

    /// Compact `- 100% +` zoom control in the top-right bar, styled to match the sidebar toggle
    /// icons beside it. Called inside a right-to-left layout, so `+` is added first, then the
    /// percentage button (click to reset to default), then `-`.
    fn render_zoom_controls(&mut self, ui: &mut egui::Ui) {
        let zoom = normalize_zoom_factor(self.config.ui_zoom_factor);
        let pct = (zoom * 100.0).round() as i32;
        let can_zoom_in = zoom < UI_ZOOM_MAX - 0.005;
        let can_zoom_out = zoom > UI_ZOOM_MIN + 0.005;

        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;

            if codicon_icon_button_enabled(
                ui,
                Codicon::Plus,
                14.0,
                can_zoom_in,
                &crate::keys::Shortcut::ZoomIn.hint("Zoom In"),
            )
            .clicked()
            {
                self.set_zoom_factor(ui.ctx(), zoom + UI_ZOOM_STEP);
            }

            let pct_label = format!("{pct}%");
            let (pct_rect, pct_resp) = ui.allocate_exact_size(vec2(38.0, 20.0), Sense::click());
            if ui.is_rect_visible(pct_rect) {
                let fg = if pct_resp.is_pointer_button_down_on() {
                    ui.visuals().widgets.active.fg_stroke.color
                } else if pct_resp.hovered() {
                    ui.painter().rect_filled(
                        pct_rect,
                        CornerRadius::same(crate::theme::RADIUS),
                        ui.visuals().widgets.hovered.bg_fill,
                    );
                    ui.visuals().widgets.hovered.fg_stroke.color
                } else {
                    ui.visuals().widgets.inactive.fg_stroke.color
                };
                ui.painter().text(
                    pct_rect.center(),
                    Align2::CENTER_CENTER,
                    &pct_label,
                    font_small(),
                    fg,
                );
            }
            let pct_resp = pct_resp.on_hover_text("Reset Zoom (100%)");
            let pct_resp = accessible(pct_resp, egui::Role::Button, None, "Reset Zoom");
            if pct_resp.clicked() {
                self.set_zoom_factor(ui.ctx(), UI_ZOOM_DEFAULT);
            }

            if codicon_icon_button_enabled(
                ui,
                Codicon::Minus,
                14.0,
                can_zoom_out,
                &crate::keys::Shortcut::ZoomOut.hint("Zoom Out"),
            )
            .clicked()
            {
                self.set_zoom_factor(ui.ctx(), zoom - UI_ZOOM_STEP);
            }
        });
    }
}
