//! *General* and *Confirmations*: startup, refresh and fetch, the git used.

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
            "branch",
            "delete",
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
                    "Discard All Changes",
                    "Confirm before reverting every tracked change and deleting untracked files",
                    Key::App("ctrlgit.confirm.discardAll"),
                    &mut config.confirm_discard_all,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Discard Changes in Files",
                    "Confirm before discarding the working-tree changes of selected files",
                    Key::App("ctrlgit.confirm.discardFiles"),
                    &mut config.confirm_discard_files,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Discard Selected Lines",
                    "Confirm before discarding the selected lines of a diff",
                    Key::App("ctrlgit.confirm.discardSelectedLines"),
                    &mut config.confirm_discard_selected_lines,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Hard Reset",
                    "Confirm before resetting the current branch with --hard. When off, a reset that would throw away uncommitted work is refused instead",
                    Key::App("ctrlgit.confirm.hardReset"),
                    &mut config.confirm_hard_reset,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Drop Stash",
                    "Confirm before permanently removing a stash entry, or several picked together",
                    Key::App("ctrlgit.confirm.dropStash"),
                    &mut config.confirm_drop_stash,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Clear All Stashes",
                    "Confirm before removing every stash entry",
                    Key::App("ctrlgit.confirm.clearStashes"),
                    &mut config.confirm_clear_stashes,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Delete Branch",
                    "Confirm before deleting a local branch. Git deletes only a branch whose commits are merged; one that is not asks again before Force Delete",
                    Key::App("ctrlgit.confirm.deleteBranch"),
                    &mut config.confirm_delete_branch,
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
                    Key::App("ctrlgit.pull.mode"),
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
                    "Stash the uncommitted changes before a pull, by merge or by rebase, and apply them again after it. When git's autostash would delete a file it does not save (an untracked or ignored file where the last commit has a file), the pull asks first",
                    Key::App("ctrlgit.pull.autostash"),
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
            "Check Out",
            "What switching branches does with uncommitted changes",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Check Out with Autostash",
                    "When uncommitted changes would be overwritten, stash them, check out (or create) the branch and apply them back there. Off, the checkout is refused as with git",
                    Key::App("ctrlgit.checkout.autostash"),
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
                    Key::App("ctrlgit.repository.refreshIntervalSeconds"),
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
                    Key::App("ctrlgit.fetch.autoIntervalMinutes"),
                    &mut config.auto_fetch_interval_minutes,
                    0..=60,
                    " min",
                );
                changed |= setting_toggle_row(
                    ui,
                    "Auto-Prune",
                    "Every fetch and pull removes the remote branches deleted on the remote (--prune). Off, git's fetch.prune decides",
                    Key::App("ctrlgit.fetch.autoPrune"),
                    &mut config.fetch_auto_prune,
                );
                changed |= render_fetch_button_row(ui, config);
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
                                title_label(
                                    ui,
                                    "Default clone directory",
                                    Key::App("ctrlgit.clone.defaultFolder"),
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
                    Key::App("ctrlgit.clone.recurseSubmodules"),
                    &mut config.clone_recurse_submodules,
                );
            },
        );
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
                    Key::App("ctrlgit.cherryPick.promptConfirmation"),
                    &mut config.cherry_pick_prompt_confirmation,
                );
            },
        );
    }

    if matches_filter(
        filter,
        &["discard", "trash", "recycle bin", "bin", "restore", "undo"],
    ) {
        card_frame(
            ui,
            "Discarded Files",
            "Where the changes a discard or a Hard Reset throws away go",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    &format!(
                        "Move discarded files to the {}",
                        ctrlgit_core::trash::bin_name()
                    ),
                    "A discard of files puts what it throws away (the changed and untracked files) in the system's bin first, where you can restore them, and so do a Hard Reset, keeping one side of a conflict and restarting conflicts (the file as it was). A discard of selected lines does not",
                    Key::App("ctrlgit.discard.moveToTrash"),
                    &mut config.discard_to_trash,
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
                    Key::App("ctrlgit.startup.reopenTabs"),
                    &mut config.reopen_tabs_at_startup,
                );
                changed |= setting_toggle_row(
                    ui,
                    "Check for new versions",
                    "Once a day, read the latest release of CtrlGit on GitHub and say in the status bar when a newer one is out, with a link to its page. CtrlGit never updates itself; Help → Check for Updates looks now",
                    Key::App("ctrlgit.updates.check"),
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
        keyed_card_frame(
            ui,
            "Recent Repositories",
            "The repositories opened before, as the Repositories view lists them with their categories",
            Key::Apps(&["ctrlgit.recentRepos", "ctrlgit.repoGroups"]),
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
                            // The button first, the path in what it leaves: cut with "…",
                            // whole on hover.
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
                                    ui.with_layout(
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(repo_path)
                                                        .font(font_small())
                                                        .color(text_primary()),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );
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
        Key::App("ctrlgit.git.inProcessReads"),
    );
    ui.horizontal_wrapped(|ui| {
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
        Key::Apps(&[
            "ctrlgit.git.useCustomExecutable",
            "ctrlgit.git.executablePath",
        ]),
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
            key_tooltip(response.clone(), Key::App("ctrlgit.git.executablePath"));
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
        use crate::tool_probe::{Probe, get};
        match get(ui.ctx(), &Probe::SystemGit) {
            Some(Ok(git)) => setting_status(ui, true, &format!("Will run {}", git.path)),
            Some(Err(_)) => setting_status(ui, false, "git was not found on PATH"),
            None => setting_status(ui, true, "Looking for git on PATH…"),
        }
    }
    ui.add_space(6.0);
    changed
}

/// `ctrlgit.toolbar.fetchAction`: what the action bar's Fetch button runs, as its arrow chooses
/// (interface review 0.33, D2: the arrow's choice was on no page).
fn render_fetch_button_row(ui: &mut Ui, config: &mut CtrlGitConfig) -> bool {
    use crate::app::ToolbarFetchMode;
    let title = "Fetch button";
    let desc = "What the action bar's Fetch button runs; the arrow beside it chooses the same";
    if !row_shown(title, desc) {
        return false;
    }
    let mut changed = false;
    setting_label(ui, title, desc, Key::App("ctrlgit.toolbar.fetchAction"));
    let current = ToolbarFetchMode::from_config(&config.toolbar_fetch_action);
    ui.horizontal_wrapped(|ui| {
        for mode in ToolbarFetchMode::ALL {
            if ui.radio(mode == current, mode.menu_label()).clicked() && mode != current {
                config.toolbar_fetch_action = mode.config_value().to_string();
                changed = true;
            }
        }
    });
    ui.add_space(6.0);
    changed
}
