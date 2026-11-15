//! *General* and *Confirmations*: startup, refresh and fetch, the git used, the merge tool.

use super::*;

pub(super) fn render_confirmations_section(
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
            "trash",
            "recycle bin",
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
                changed |= setting_toggle_row(
                    ui,
                    &format!(
                        "Move discarded files to the {}",
                        ctrlgit_core::trash::bin_name()
                    ),
                    "A discard of files puts what it throws away (the changed and untracked files) in the system's bin first, where you can restore them. A discard of selected lines does not",
                    &mut config.discard_to_trash,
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

pub(super) fn render_general_section(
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
                        let field = ui.add(edit);
                        crate::icons::name_field(ui, &field, "Default clone folder");
                        if field.changed() {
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
                            format!("{} \u{E182}", name)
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
                            ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
                        paint_codicon(ui.painter(), icon_rect, Codicon::Check, success());
                        ui.label(
                            egui::RichText::new(format!("Detected on system: {}", path))
                                .font(font_small())
                                .color(success()),
                        );
                    } else {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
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

    if matches_filter(
        filter,
        &[
            "startup",
            "start",
            "tabs",
            "reopen",
            "restore",
            "session",
            "update",
            "version",
            "release",
            "new version",
        ],
    ) {
        card_frame(
            ui,
            "Startup & Updates",
            "What CtrlGit opens when it starts, and the news of a new version",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Reopen tabs at startup",
                    "Open the repository tabs of the last session again, in their order, with the same one shown. Off, only the last repository opens",
                    &mut config.reopen_tabs_at_startup,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Check for new versions",
                    "Once a day, read the latest release of CtrlGit on GitHub and say in the status bar when a newer one is out, with a link to its page. CtrlGit never updates itself; File > Check for Updates looks now",
                    &mut config.update_check,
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
                                ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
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
                                        .small_button("\u{E4F6}")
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
                        .button("\u{EE52} Export Settings to File…")
                        .on_hover_text("Save all settings and custom themes to a JSON file")
                        .clicked()
                    {
                        state.request_export_settings_picker = true;
                    }
                    if ui
                        .button("\u{E010} Import Settings from File…")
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
pub(super) fn render_git_executable_row(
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
            crate::icons::name_field(ui, &response, "Git executable");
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
                        format!("{} \u{E182}", preset.name)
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
                let (icon_rect, _) =
                    ui.allocate_exact_size(crate::theme::icon_size(), Sense::hover());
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
