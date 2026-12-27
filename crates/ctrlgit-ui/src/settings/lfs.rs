//! *Git LFS*: the repository's LFS state, its patterns, locks and commands.

use super::*;

/// Reads the repository's LFS state on a thread: its patterns first (`.gitattributes`, no
/// process), then the whole of it with the locks, which ask the server.
fn refresh_lfs_state(state: &mut SettingsState, repo_root: &str, ctx: &egui::Context) {
    state.lfs_state_stale = false;
    let (tx, rx) = crossbeam_channel::bounded(2);
    let root = repo_root.to_string();
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("ctrlgit-lfs-state".into())
        .spawn(move || {
            let local = ctrlgit_core::ops::get_lfs_local_state(&root);
            let _ = tx.send(LfsRead::Patterns(local));
            ctx.request_repaint();
            let lfs = ctrlgit_core::ops::get_lfs_state(&root);
            let _ = tx.send(LfsRead::Whole(lfs));
            ctx.request_repaint();
        });
    state.lfs_state_rx = spawned.is_ok().then(|| (repo_root.to_string(), rx));
}

/// What the thread of [`refresh_lfs_state`] read so far.
pub enum LfsRead {
    Patterns(ctrlgit_core::ops::LfsState),
    Whole(ctrlgit_core::ops::LfsState),
}

/// Takes what the thread of [`refresh_lfs_state`] read since the last frame.
fn take_lfs_state(state: &mut SettingsState, repo_root: &str) {
    while let Some((root, rx)) = &state.lfs_state_rx {
        // Of a repository left, whose server may take a minute more: not waited for.
        if root != repo_root {
            state.lfs_state_rx = None;
            return;
        }
        let read = match rx.try_recv() {
            Ok(read) => read,
            Err(crossbeam_channel::TryRecvError::Empty) => return,
            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                state.lfs_state_rx = None;
                return;
            }
        };
        if matches!(read, LfsRead::Whole(_)) {
            state.lfs_state_rx = None;
        }
        let lfs = match read {
            LfsRead::Whole(whole) => whole,
            // What the server and git said last stays shown until they answer again.
            LfsRead::Patterns(local) => match state.cached_lfs_state.take() {
                Some((shown, last)) if shown == repo_root => ctrlgit_core::ops::LfsState {
                    locks: last.locks,
                    filters_configured: last.filters_configured,
                    files: last.files,
                    files_not_downloaded: last.files_not_downloaded,
                    ..local
                },
                _ => local,
            },
        };
        state.cached_lfs_state = Some((repo_root.to_string(), lfs));
    }
}

pub(super) fn render_git_lfs_section(
    ui: &mut Ui,
    config: &mut CtrlGitConfig,
    state: &mut SettingsState,
    repo_root: &str,
    filter: Option<&str>,
) -> bool {
    let mut changed = false;

    // Without a repository (the search draws every page hidden, D5) the rows only: nothing is
    // read, and a read in flight is left for the page drawn.
    if !repo_root.is_empty() {
        take_lfs_state(state, repo_root);
        // Locks and downloads change elsewhere too: the page reads them again each time it
        // opens.
        let pass = ui.ctx().cumulative_pass_nr();
        let reopened = pass > state.lfs_page_seen_pass + 1;
        state.lfs_page_seen_pass = pass;
        if state.lfs_state_rx.is_none()
            && (reopened
                || state.lfs_state_stale
                || state.cached_lfs_state.as_ref().map(|(r, _)| r.as_str()) != Some(repo_root))
        {
            refresh_lfs_state(state, repo_root, ui.ctx());
        }
    }
    let shown_lfs = state
        .cached_lfs_state
        .as_ref()
        .filter(|(root, _)| root == repo_root)
        .map(|(_, s)| s.clone());
    // Until the patterns are read, nothing is said of them.
    let patterns_read = shown_lfs.is_some();
    let local_lfs = shown_lfs.unwrap_or_default();
    let reading = state.lfs_state_rx.is_some();
    // One LFS command at a time from this page: they run on the app's job queue.
    // Every action runs `git lfs`: without it they would only fail.
    // Looked for on a thread, once: `None` until then.
    let lfs_installed_now = crate::inspector::lfs_reads::installed(ui.ctx());
    let idle = state.lfs_actions_pending == 0 && lfs_installed_now == Some(true);
    // Said on every button it turns off (interface review of 0.33, A7).
    let lfs_why = if lfs_installed_now.is_none() {
        Some("Looking for git-lfs")
    } else if lfs_installed_now == Some(false) {
        Some("Git LFS is not installed")
    } else if state.lfs_actions_pending > 0 {
        Some("A Git LFS command is running: wait for it")
    } else {
        None
    };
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
                let lfs_installed = lfs_installed_now == Some(true);
                ui.horizontal_wrapped(|ui| {
                    if lfs_installed_now.is_none() {
                        ui.label(egui::RichText::new("Looking for git-lfs…").color(text_muted()));
                    } else if lfs_installed {
                        ui.label(egui::RichText::new("\u{E182} git-lfs is installed").color(success()).strong());
                    } else {
                        ui.label(egui::RichText::new("\u{E4E0} git-lfs binary was not found on PATH. Install Git LFS (https://git-lfs.com) to track files.").color(warning()).strong());
                    }
                });
                ui.add_space(4.0);

                if repo_root.is_empty() {
                    return;
                }
                if !patterns_read {
                    ui.label(
                        egui::RichText::new("Reading this repository's Git LFS patterns…")
                            .color(text_muted()),
                    );
                    return;
                }
                let filters_missing = lfs_installed && local_lfs.filters_configured == Some(false);
                ui.horizontal_wrapped(|ui| {
                    if local_lfs.has_lfs_attributes {
                        ui.label(egui::RichText::new("\u{E182} Git LFS is configured in this repository (.gitattributes)").color(info()));
                    } else {
                        ui.label(egui::RichText::new("Git LFS is not yet active in this repository: track a pattern below to start.").color(text_muted()));
                    }
                });
                if filters_missing {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "\u{E4E0} Git doesn't run the LFS filter here (git lfs install was never run): tracked files would be committed whole and checked out as pointers.",
                        )
                        .color(warning()),
                    );
                }
                if lfs_installed && (filters_missing || !local_lfs.has_lfs_attributes) {
                    ui.add_space(2.0);
                    if crate::buttons::add_or_why(ui, lfs_why, egui::Button::new("Initialize Git LFS in Repository"))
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
                            // One button pulls them, under Manual Cache Maintenance (interface
                            // review 0.33, D2: a second button here did the same).
                            ui.label(
                                egui::RichText::new(format!(
                                    "· {} not downloaded (only pointers in the working tree): Pull LFS Files below downloads them",
                                    local_lfs.files_not_downloaded
                                ))
                                .color(warning()),
                            );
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
            "LFS Cache Management & Auto-Prune",
            "Control automatic cleanup of unreferenced local LFS binaries and manual cache maintenance",
            |ui| {
                changed |= setting_toggle_row(
                    ui,
                    "Auto-prune old LFS objects",
                    "After a background fetch or a pull, delete the local LFS objects the retention period no longer keeps",
                    Key::App("ctrlgit.lfs.autoPrune"),
                    &mut config.lfs_auto_prune,
                );
                changed |= setting_u32_slider_row(
                    ui,
                    "Prune retention period (days)",
                    "Pruning keeps the LFS objects of recent history: the commits of the this-many days before each branch's latest commit (on branches changed in that time), the checked-out commit and commits not pushed yet; and any the server does not have",
                    Key::App("ctrlgit.lfs.pruneOlderThanDays"),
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
                    if crate::buttons::add_or_why(ui, lfs_why, egui::Button::new("\u{EC54} Prune LFS Cache Now"))
                        .on_hover_text(format!(
                            "Deletes local LFS objects not needed by the checked-out commit, unpushed commits or the commits of the last {keep} days, each once the server says it has it (git lfs prune --verify-remote)"
                        ))
                        .clicked()
                    {
                        if repo_root.is_empty() {
                            state.feedback_message = Some(("No repository open".to_string(), Instant::now()));
                        } else {
                            clicked = Some(LfsAction::Prune(keep));
                        }
                    }

                    if crate::buttons::add_or_why(ui, lfs_why, egui::Button::new("\u{E20C} Pull LFS Files")).on_hover_text("Downloads the LFS files of the checked-out commit (git lfs pull)").clicked() {
                        if repo_root.is_empty() {
                            state.feedback_message = Some(("No repository open".to_string(), Instant::now()));
                        } else {
                            clicked = Some(LfsAction::Pull);
                        }
                    }

                    if crate::buttons::add_or_why(ui, lfs_why, egui::Button::new("\u{E00C} Fetch All LFS Objects")).on_hover_text("Downloads all Git LFS objects for all branches and references").clicked() {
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
                } else if !patterns_read {
                    ui.label(egui::RichText::new("Reading the patterns…").color(text_muted()));
                } else {
                    if local_lfs.tracked_patterns.is_empty() {
                        ui.label(
                            egui::RichText::new(
                                if local_lfs.has_lfs_attributes {
                                    "The patterns Git LFS tracks here are in .git/info/attributes or in the .gitattributes of folders: edit them there."
                                } else {
                                    "No file patterns currently tracked by Git LFS in this repo."
                                },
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
                                if crate::buttons::add_or_why(
                                    ui,
                                    lfs_why,
                                    egui::Button::new("Untrack").small(),
                                )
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
                    // Wrapped: the label, the field and the button ran past a narrow window.
                    ui.horizontal_wrapped(|ui| {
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
                        crate::icons::name_field(ui, &resp, "Track pattern");
                        let add_clicked = crate::buttons::add_or_why(
                            ui,
                            lfs_why,
                            egui::Button::new("\u{E3D4} Track Pattern"),
                        )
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
                ui.horizontal_wrapped(|ui| {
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
                        && crate::buttons::add_or_why(
                            ui,
                            (!local_lfs.has_lfs_attributes)
                                .then_some("No file of this repository is tracked by Git LFS"),
                            egui::Button::new("\u{E094} Refresh").small(),
                        )
                        .on_hover_text("Ask the LFS server again (git lfs locks)")
                        .clicked()
                    {
                        refresh_lfs_state(state, repo_root, ui.ctx());
                    }
                });
                ui.label(
                    egui::RichText::new("Lock a file from its context menu in the file lists (Git LFS → Lock LFS File).")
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
                            && crate::buttons::add_or_why(ui, lfs_why, egui::Button::new("Unlock").small())
                                .on_hover_text("Release your lock on the server (git lfs unlock)")
                                .clicked()
                        {
                            clicked = Some(LfsAction::Unlock { path: lock.path.clone(), force: false });
                        }
                        if lock.ours != Some(true) {
                            if state.lfs_force_unlock_confirm.as_deref() == Some(lock.path.as_str()) {
                                let whose = if lock.owner.is_empty() { "the".to_string() } else { format!("{}'s", lock.owner) };
                                ui.label(egui::RichText::new(format!("Take {whose} lock away?")).color(warning()));
                                if crate::buttons::add_or_why(ui, lfs_why, egui::Button::new(egui::RichText::new("Force Unlock").color(danger())).small())
                                    .on_hover_text("git lfs unlock --force: changes they are making can then conflict with yours")
                                    .clicked()
                                {
                                    state.lfs_force_unlock_confirm = None;
                                    clicked = Some(LfsAction::Unlock { path: lock.path.clone(), force: true });
                                }
                                if ui.add(egui::Button::new("Cancel").small()).clicked() {
                                    state.lfs_force_unlock_confirm = None;
                                }
                            } else if crate::buttons::add_or_why(ui, lfs_why, egui::Button::new("Force Unlock…").small())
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
