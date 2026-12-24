//! The title bar at the top of the window, the primary tabs in it, the Settings gear and the panel
//! toggles, and the bar of the open repositories under it.

use super::*;

impl CtrlGitApp {
    /// The title bar: the File and Repository menus with the repository › branch crumbs, the
    /// primary tabs, the Settings gear and the panel toggles.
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

                // The Settings gear and the panel toggles live on the right; tools are in the action
                // bar above the graph, the zoom in the status bar.
                // Three icon buttons and the rule between the toggles and the gear, with the gaps
                // between them: as wide as the zone was drawn last frame, or this estimate on the
                // first one. A fixed guess that left out the gaps cut the gear in half on a narrow
                // window (review 2026-11-25, M20).
                let icon_w = crate::theme::ui_px(14.0) + 6.0;
                let gap = ui.spacing().item_spacing.x;
                let needed_right_w = if self.top_bar_right_w > 0.0 {
                    self.top_bar_right_w
                } else {
                    icon_w * 3.0 + 6.0 + gap * 3.0
                };
                let right_need_w = needed_right_w.min((avail_w * 0.88).max(180.0));

                // Primary tabs are centred on the window. Not on the graph area: the sidebar and the
                // inspector come and go with what is selected (a diff puts the sidebar aside, Reflog
                // and Settings have no inspector), and the tabs moved with them.
                let stable_tabs_w = self.stable_primary_tabs_width(ui);
                let transient_tabs_w = self.transient_primary_tabs_width(ui);
                let max_left_w = (avail_w - stable_tabs_w - gap * 2.0 - right_need_w).max(0.0);
                // Keep File / Repository and the current branch visible: on a narrow window the tabs
                // move right of the centre rather than push the branch out of view. This depends on
                // the window's width only, never on the selection.
                // The four menus too, beside the branch shortened, where the window holds them
                // with the tabs moved right (interface review 0.33, A1).
                let menus_w = menu_titles_width(ui);
                let branch_least = ui_px(100.0);
                let min_left_w = (menus_w[3] + branch_least).max(300.0).min(max_left_w);
                let left_w = (avail_w * 0.5 - gap - stable_tabs_w * 0.5)
                    .max(min_left_w)
                    .min(max_left_w);
                // The file tab takes what is left before the right zone, and is clipped past it;
                // in a window too narrow for all the tabs they give up their room first, never
                // the gear and the toggles.
                let tabs_w = (stable_tabs_w + transient_tabs_w)
                    .min((avail_w - left_w - gap * 2.0 - right_need_w).max(0.0));

                // View and Help go into File only when their titles don't fit beside the branch
                // shortened: the repository's name goes, and the branch shortens, first. Measured
                // on the titles as drawn: a guess of the room the crumbs want folded them with the
                // bar half empty, under 1550 px (interface review 0.33, A1).
                let view_menu_on_bar = left_w >= menus_w[2] + branch_least;
                let help_menu_on_bar = left_w >= menus_w[3] + branch_least;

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
                                // Ctrl+T opens a tab with the first screen, Ctrl+O the
                                // folder dialog; Ctrl+W closes the file shown, else the tab
                                // (interface review 0.33, C4 and X7).
                                if crate::buttons::add_or_why(
                                    ui,
                                    super::why_no_new_tab(&self.open_repo_tabs, &self.repo_root),
                                    egui::Button::new("New Tab")
                                        .shortcut_text(crate::keys::Shortcut::NewTab.label()),
                                )
                                .clicked()
                                {
                                    self.open_new_tab();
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
                                let close_label = if self.editor_file_path.is_some() {
                                    "Close File"
                                } else {
                                    "Close Tab"
                                };
                                let tab = self
                                    .open_repo_tabs
                                    .iter()
                                    .position(|r| r == &self.repo_root);
                                let why = match tab {
                                    _ if self.editor_file_path.is_some() => None,
                                    None => Some("No tab is open"),
                                    Some(_)
                                        if self.open_repo_tabs.len() == 1
                                            && !self.repo_root.is_empty() =>
                                    {
                                        Some(super::ONLY_TAB)
                                    }
                                    Some(_) => None,
                                };
                                if crate::buttons::add_or_why(
                                    ui,
                                    why,
                                    egui::Button::new(close_label)
                                        .shortcut_text(crate::keys::Shortcut::CloseTab.label()),
                                )
                                .clicked()
                                {
                                    self.close_view_or_tab(next_close_tab);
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
                                if ui.button("Create New Repository…").clicked() {
                                    self.open_init_dialog();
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
                                crate::buttons::ui_or_why(
                                    ui,
                                    recent.is_empty().then_some("No other repository opened before"),
                                    |ui| {
                                    ui.menu_button("Open Recent", |ui| {
                                        for path in &recent {
                                            let name = repo_display_name(path);
                                            if ui.button(&name).on_hover_text(path).clicked() {
                                                *next_open_repo = Some(path.clone());
                                                crate::popup::close(ui);
                                            }
                                        }
                                    });
                                    },
                                );
                                ui.separator();
                                if self.active_tab == AppTab::Settings {
                                    if ui
                                        .add(
                                            egui::Button::new("Exit Settings")
                                                .shortcut_text(crate::keys::Shortcut::Escape.label()),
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
                                if !help_menu_on_bar {
                                    if view_menu_on_bar {
                                        ui.separator();
                                    }
                                    ui.menu_button("Help", |ui| self.help_menu_entries(ui));
                                }
                                ui.separator();
                                if ui
                                    .add(
                                        egui::Button::new("Quit")
                                            .shortcut_text(crate::keys::Shortcut::Quit.label()),
                                    )
                                    .clicked()
                                {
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
                                // Every entry runs its palette command, by the same code, and
                                // is off with the palette's reason when it can't run now: the
                                // reason comes before the click, not in red after it
                                // (interface review of 0.33, A5, A7, X5).
                                let context = self.palette_context();
                                let run = &mut None;
                                let entry = |ui: &mut egui::Ui,
                                             run: &mut Option<PaletteCommand>,
                                             command: PaletteCommand,
                                             label: &str,
                                             keys: Option<crate::keys::Shortcut>,
                                             hover: Option<&str>| {
                                    if command_entry(ui, &context, command, label, keys, hover) {
                                        *run = Some(command);
                                    }
                                };
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::Undo,
                                    "Undo",
                                    Some(crate::keys::Shortcut::Undo),
                                    Some(UNDO_DOES),
                                );
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::Redo,
                                    "Redo",
                                    Some(crate::keys::Shortcut::Redo),
                                    None,
                                );
                                ui.separator();
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::Fetch,
                                    "Fetch All Remotes",
                                    None,
                                    None,
                                );
                                let (pull_mode, _) = self.configured_pull();
                                entry(ui, run, PaletteCommand::Pull, pull_mode.label(), None, None);
                                // As the toolbar's button: a branch with no upstream is
                                // published, its upstream set by the push.
                                let publishes = self.repo_state.as_ref().is_some_and(|repo| {
                                    repo.branches
                                        .iter()
                                        .find(|branch| branch.current)
                                        .is_some_and(|branch| branch.upstream.is_none())
                                });
                                if publishes {
                                    entry(
                                        ui,
                                        run,
                                        PaletteCommand::Push,
                                        "Publish",
                                        None,
                                        Some("Push the current branch and set its upstream"),
                                    );
                                } else {
                                    entry(ui, run, PaletteCommand::Push, "Push", None, None);
                                }
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::PullFrom,
                                    "Pull From…",
                                    None,
                                    Some("Pull a branch of a remote other than the upstream"),
                                );
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::PushTo,
                                    "Push To…",
                                    None,
                                    Some("Push the current branch to a remote branch you choose"),
                                );
                                // Apart from the pushes of every day, in the warning's color
                                // (X12): it can take commits off the remote branch.
                                ui.separator();
                                let why = PaletteCommand::ForcePush.unavailable(&context);
                                let force = ui
                                    .add_enabled(
                                        why.is_none(),
                                        egui::Button::new(
                                            egui::RichText::new(crate::labels::FORCE_PUSH)
                                                .color(warning()),
                                        ),
                                    )
                                    .on_hover_text(
                                        "Push the current branch over the remote one, dropping the commits only the remote has (with lease, or --force)",
                                    )
                                    .on_disabled_hover_text(why.unwrap_or_default());
                                if force.clicked() {
                                    *run = Some(PaletteCommand::ForcePush);
                                    crate::popup::close(ui);
                                }
                                // Where git clients usually have it: the branches merged or
                                // gone, listed to tick and delete together.
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::CleanUpBranches,
                                    "Clean Up Branches…",
                                    None,
                                    Some(
                                        "Delete the local branches merged into the current one, or whose remote branch is gone",
                                    ),
                                );
                                ui.separator();
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::ChooseSparseFolders,
                                    "Sparse Checkout…",
                                    None,
                                    Some("Choose the folders in the working tree (git sparse-checkout)"),
                                );
                                if self.repo_health().is_some_and(|h| h.shallow) {
                                    entry(
                                        ui,
                                        run,
                                        PaletteCommand::FetchFullHistory,
                                        "Fetch Full History",
                                        None,
                                        Some(
                                            "A shallow clone: fetch the rest of its history (git fetch --unshallow)",
                                        ),
                                    );
                                }
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::OpenLargeRepoSettings,
                                    "Large Repository Settings…",
                                    None,
                                    Some(
                                        "Commit-graph and git maintenance; the untracked cache and the file system monitor, which CtrlGit does not use, to turn on or off by hand",
                                    ),
                                );
                                // A repair that rewrites the index, beside the other upkeep: not
                                // a second Refresh (interface review of 0.33, A6).
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::RefreshGitView,
                                    REPAIR_GIT_FILE_STATUS,
                                    None,
                                    Some(
                                        "Rewrite the index from the files, without git's untracked cache and file system monitor: for git status (also in a terminal) listing files that are not there, or missing some",
                                    ),
                                );
                                ui.separator();
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::RevealInFileManager,
                                    crate::labels::REVEAL_IN_FILE_MANAGER,
                                    None,
                                    None,
                                );
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::OpenInTerminal,
                                    "Open in Terminal",
                                    None,
                                    None,
                                );
                                if self.repo_root.is_empty() {
                                    entry(
                                        ui,
                                        run,
                                        PaletteCommand::OpenInEditor,
                                        "Open Repository in External Editor",
                                        None,
                                        None,
                                    );
                                } else if crate::external_editor::external_entry(ui, |name| {
                                    format!("Open Repository in {name}")
                                })
                                .is_some()
                                {
                                    *run = Some(PaletteCommand::OpenInEditor);
                                    crate::popup::close(ui);
                                }
                                ui.separator();
                                entry(
                                    ui,
                                    run,
                                    PaletteCommand::Refresh,
                                    "Refresh",
                                    Some(crate::keys::Shortcut::Refresh),
                                    None,
                                );
                                if let Some(command) = run.take() {
                                    self.execute_palette_command(command);
                                }
                            });

                            // View: what the window shows, and the ways to find things in
                            // it. On the bar where it leaves the branch its room, else at
                            // the end of the File menu.
                            if view_menu_on_bar {
                                ui.menu_button("View", |ui| self.view_menu_entries(ui, &ctx));
                            }
                            if help_menu_on_bar {
                                ui.menu_button("Help", |ui| self.help_menu_entries(ui));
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
                            // the one visible way back (with Repository > Return, Alt+Left and the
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
                                let does = if self.repositories_view_shown() {
                                    "Hide the Repositories view"
                                } else {
                                    "Show the Repositories view"
                                };
                                if repo_btn
                                    .on_hover_text(format!("{repo_name}\n{does}"))
                                    .clicked()
                                {
                                    self.toggle_repositories_view();
                                }
                                if self.repo_state.is_some() {
                                    ui.label(
                                        egui::RichText::new("›")
                                            .font(font_small())
                                            .color(text_dim()),
                                    );
                                }
                            }
                            // No repository read (none open, the first screen): no branch, not
                            // a "HEAD" that is no repository's.
                            let branch_color = if in_operation { warning() } else { success() };
                            let branch_room = ui.available_width() - 8.0;
                            if self.repo_state.is_some()
                                && let Some(chip) = crate::fit::chip_within(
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

                    // Right Zone: the Settings gear, then the panel toggles at the edge.
                    let right_drawn = top_bar_zone(ui, right_rect, zone_rtl, |ui| {
                        ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
                        if self.active_tab == AppTab::Settings {
                            // Settings has no panels to toggle: their room stays, so the gear
                            // beside them doesn't move under the pointer that just clicked it.
                            ui.allocate_exact_size(vec2(icon_w * 2.0 + gap, icon_w), Sense::hover());
                        } else {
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
                        // The toggles change the layout, the gear goes to another page: a rule
                        // between them.
                        let (sep_rect, _) = ui.allocate_exact_size(vec2(6.0, 14.0), Sense::hover());
                        ui.painter().line_segment(
                            [
                                pos2(sep_rect.center().x, sep_rect.top() + 1.0),
                                pos2(sep_rect.center().x, sep_rect.bottom() - 1.0),
                            ],
                            Stroke::new(1.0, border_subtle()),
                        );
                        let in_settings = self.active_tab == AppTab::Settings;
                        let gear_tt = if in_settings {
                            crate::keys::Shortcut::Settings.hint("Exit Settings")
                        } else {
                            crate::keys::Shortcut::Settings.hint("Settings")
                        };
                        if codicon_icon_toggle_button(
                            ui,
                            Codicon::Settings,
                            14.0,
                            in_settings,
                            &gear_tt,
                        )
                        .clicked()
                        {
                            // As Ctrl+, does: in and out again.
                            self.active_tab = if in_settings {
                                AppTab::Graph
                            } else {
                                AppTab::Settings
                            };
                        }
                        ui.min_rect().width()
                    });
                    // Measured once drawn: the font, the zoom or Settings changed it. The next
                    // frame lays the bar out again with it.
                    if (right_drawn - self.top_bar_right_w).abs() > 0.5 {
                        self.top_bar_right_w = right_drawn;
                        ctx.request_repaint();
                    }
                });
            });
    }

    /// Width of the primary tabs that stay put whatever is selected (Graph, Compare, Reflog,
    /// Bisect while bisecting, Changes while there are changes), mirroring `render_primary_tabs`.
    /// The strip is centred on this width alone, so opening a file, switching to Reflog or
    /// Settings, or hiding a side panel never moves the tabs.
    fn stable_primary_tabs_width(&self, ui: &egui::Ui) -> f32 {
        let mut widths = vec![
            tab_item_width(ui, "Graph", None),
            tab_item_width(ui, "Compare", None),
            tab_item_width(ui, "Reflog", None),
        ];
        if self.repo_state.as_ref().is_some_and(|r| r.bisect.is_some()) {
            widths.push(tab_item_width(ui, "Bisect", None));
        }
        // With its count as drawn: the strip moves only when the count gains or loses a digit.
        if let Some(changes) = self
            .repo_state
            .as_ref()
            .map(|repo| repo.changes)
            .filter(|changes| *changes > 0)
        {
            widths.push(tab_item_width(ui, "Changes", Some(changes)));
        }
        let gap = ui.spacing().item_spacing.x * (widths.len().saturating_sub(1)) as f32;
        widths.iter().sum::<f32>() + gap
    }

    /// Width of the tab of the file open in the editor, laid out after the stable tabs.
    fn transient_primary_tabs_width(&self, ui: &egui::Ui) -> f32 {
        match self.editor_file_path.as_ref() {
            Some(path) if self.active_tab != AppTab::Settings => {
                ui.spacing().item_spacing.x + tab_item_width(ui, &editor_tab_label(path), None)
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
        if render_primary_tab_hover(
            ui,
            is_graph,
            Codicon::GitCommit,
            "Graph",
            "The commit graph (View → Graph)",
        ) {
            self.show_graph_tab();
        }
        if render_compare_tab(ui, self.active_tab == AppTab::Compare) {
            self.active_tab = AppTab::Compare;
        }
        if render_primary_tab_hover(
            ui,
            self.active_tab == AppTab::Reflog,
            Codicon::History,
            "Reflog",
            &crate::keys::Shortcut::Reflog.hint(REFLOG_EXPLORER),
        ) {
            self.execute_palette_command(PaletteCommand::OpenReflog);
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
            self.leave_file_view();
        }
    }

    /// The Help menu: the keyboard shortcuts, the Performance Report of the repository open, and
    /// the look for a newer CtrlGit.
    fn help_menu_entries(&mut self, ui: &mut egui::Ui) {
        if ui.button("Keyboard Shortcuts").clicked() {
            self.execute_palette_command(PaletteCommand::OpenShortcuts);
            crate::popup::close(ui);
        }
        ui.separator();
        let blocked = if self.repo_state.is_none() {
            Some("Open a repository first")
        } else {
            self.perf_report_blocked()
        };
        let entry = ui
            .add_enabled(blocked.is_none(), egui::Button::new("Performance Report"))
            .on_hover_text(
                "Measure CtrlGit on this repository (open, status, scrolling, clicks) and copy \
                 the numbers to paste in a chat; nothing in the repository is changed",
            );
        let entry = match blocked {
            Some(why) => entry.on_disabled_hover_text(why),
            None => entry,
        };
        if entry.clicked() {
            self.start_perf_report();
            crate::popup::close(ui);
        }
        ui.separator();
        if ui
            .button("Check for Updates")
            .on_hover_text("Look for a newer release of CtrlGit on GitHub now")
            .clicked()
        {
            self.check_for_updates();
            crate::popup::close(ui);
        }
    }

    /// The Graph tab, its click and *View → Graph*: the graph, no file or diff over it. With picks
    /// not saved the merge tool stays, or comes back from another tab ([`Self::merge_picks_stay`]).
    fn show_graph_tab(&mut self) {
        if self.merge_picks_stay() {
            return;
        }
        self.active_tab = AppTab::Graph;
        self.bisect_open = false;
        self.inspector_state.selected_file = None;
        self.inspector_state.diff_content = None;
        self.leave_file_view();
    }

    /// The entries of the View menu. Every one has a key of its own, shown beside it: the menu
    /// is where the keys are learned.
    fn view_menu_entries(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // What is shown or on is ticked (interface review 0.33, A4): every entry that turns
        // something on and off is a check box, with its key.
        let check =
            |ui: &mut egui::Ui, on: bool, label: &str, keys: Option<crate::keys::Shortcut>| {
                let mut on = on;
                let mut check = crate::toggles::CheckBox::new(&mut on, label);
                if let Some(keys) = keys {
                    check = check.shortcut(keys.label());
                }
                let clicked = ui.add(check).clicked();
                if clicked {
                    crate::popup::close(ui);
                }
                clicked
            };
        // The primary tabs first, as the title bar has them (interface review 0.33, X11).
        let in_settings = self.active_tab == AppTab::Settings;
        let graph_shown =
            !in_settings && self.active_tab == AppTab::Graph && self.editor_file_path.is_none();
        if check(ui, graph_shown, "Graph", None) {
            self.show_graph_tab();
        }
        if check(ui, self.active_tab == AppTab::Compare, "Compare", None) {
            self.execute_palette_command(PaletteCommand::OpenCompare);
        }
        if check(
            ui,
            self.active_tab == AppTab::Reflog,
            REFLOG_EXPLORER,
            Some(crate::keys::Shortcut::Reflog),
        ) {
            if self.active_tab == AppTab::Reflog {
                self.show_graph_tab();
            } else {
                self.execute_palette_command(PaletteCommand::OpenReflog);
            }
        }
        ui.separator();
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
        if check(
            ui,
            self.is_sidebar_visible(),
            "Left Sidebar",
            Some(crate::keys::Shortcut::ToggleSidebar),
        ) {
            self.toggle_sidebar();
        }
        if check(
            ui,
            self.is_inspector_visible(),
            "Inspector Panel",
            Some(crate::keys::Shortcut::ToggleInspector),
        ) {
            self.toggle_inspector();
        }
        if check(
            ui,
            self.console_state.is_open,
            "Git Console",
            Some(crate::keys::Shortcut::ToggleConsole),
        ) {
            self.execute_palette_command(PaletteCommand::ToggleConsole);
        }
        if check(
            ui,
            self.terminal_state.is_open,
            "Terminal Drawer",
            Some(crate::keys::Shortcut::ToggleTerminal),
        ) {
            self.execute_palette_command(PaletteCommand::ToggleTerminal);
        }
        ui.separator();
        if check(
            ui,
            self.config.diff_word_wrap,
            "Word Wrap",
            Some(crate::keys::Shortcut::WordWrap),
        ) {
            self.toggle_word_wrap();
        }
        let markdown = self.markdown_preview_possible();
        // Ticked while the preview is on screen, as the eye is lit (review 2026-11-25, B13).
        let mut shown = self.markdown_preview_visible();
        let preview = ui
            .add_enabled(
                markdown,
                crate::toggles::CheckBox::new(&mut shown, "Markdown Preview")
                    .shortcut(crate::keys::Shortcut::MarkdownPreview.label()),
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
        if entry(ui, "Play Startup Animation", None) {
            self.execute_palette_command(PaletteCommand::PlayStartupAnimation);
        }
        // *Keyboard Shortcuts* is in Help alone, where references go (interface review 0.33,
        // A2): with View folded into File it was there twice.
    }

    pub(super) fn set_zoom_factor(&mut self, ctx: &egui::Context, zoom: f32) {
        let zoom = normalize_zoom_factor(zoom);
        self.config.ui_zoom_factor = zoom;
        self.applied_zoom = zoom;
        crate::theme::apply_zoom(ctx, zoom);
        self.save_settings();
    }
}

/// The Reflog's one name, in *View*, the tab's tooltip, the palette and the Shortcuts page
/// (interface review 0.33, X11: it had four).
pub(crate) const REFLOG_EXPLORER: &str = "Reflog Explorer";

/// The width the menu bar's titles take, *File* and *Repository*, then with *View*, then with
/// *Help*: each title as `MenuBar` draws it (the button's font and padding), with the spacing
/// between them and before the crumbs' separator. A layout of four short words, kept by egui.
fn menu_titles_width(ui: &egui::Ui) -> [f32; 4] {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let padding = ui.spacing().button_padding.x * 2.0;
    let spacing = ui.spacing().item_spacing.x;
    let mut widths = [0.0; 4];
    let mut total = spacing + 4.0;
    for (i, title) in ["File", "Repository", "View", "Help"]
        .into_iter()
        .enumerate()
    {
        total += crate::fit::text_width(ui, title, font.clone()) + padding + spacing;
        widths[i] = total;
    }
    widths
}

/// The name of the repair of the index (`refresh_git_view`), in the *Repository* menu, the
/// palette and the note above the graph: *Refresh Git's View*, beside F5's *Refresh*, did not say
/// it was one (interface review of 0.33, A6).
pub(crate) const REPAIR_GIT_FILE_STATUS: &str = "Repair Git's File Status";

/// An entry of a menu of the bar that stands for palette `command`: off with the palette's
/// reason when it can't run now (`PaletteCommand::unavailable`), so the reason is said before
/// the click rather than as git's error after it (interface review of 0.33, A5, A7). Whether it
/// was clicked; the menu is closed then.
pub(super) fn command_entry(
    ui: &mut egui::Ui,
    context: &crate::modals::command_palette::PaletteContext,
    command: PaletteCommand,
    label: &str,
    keys: Option<crate::keys::Shortcut>,
    hover: Option<&str>,
) -> bool {
    let why = command.unavailable(context);
    // A force push in the warning's color wherever it is listed (interface review 0.33, B2).
    let button = if command == PaletteCommand::ForcePush {
        egui::Button::new(crate::buttons::warning_item(label, why.is_none()))
    } else {
        egui::Button::new(label)
    };
    let button = match keys {
        Some(keys) => button.shortcut_text(keys.label()),
        None => button,
    };
    let mut response = ui.add_enabled(why.is_none(), button);
    if let Some(hover) = hover {
        response = response.on_hover_text(hover);
    }
    if let Some(why) = why {
        response = response.on_disabled_hover_text(why);
    }
    let clicked = response.clicked();
    if clicked {
        crate::popup::close(ui);
    }
    clicked
}
