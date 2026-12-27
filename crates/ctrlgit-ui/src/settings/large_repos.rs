//! *Large Repositories*, a section of the General page: what the repository open has of
//! git's speed-ups (commit-graph, background maintenance) with the git keys they write, each
//! with its *Apply*; the untracked cache and the file system monitor, which CtrlGit doesn't use
//! and doesn't propose, with their switches (the monitor with where it is set, and turning it on
//! asks first); and the repository's shape (sparse
//! checkout, shallow or partial clone). The state comes from the app's health read
//! ([`SettingsState::repo_health`]); the only git this page runs is the read of where
//! `core.fsmonitor` is set, on a thread, when the section shows again or after a health read.

use super::*;
use ctrlgit_core::ops::{ConfigLevel, ConfigScope, SpeedupAction};

/// What the File System Monitor card says of it (review 2026-11-20, section 6.1).
pub(crate) const FSMONITOR_NOT_USED: &str = "CtrlGit does not use the file system monitor: its status and its commands look at the files themselves. The monitor only speeds up git status run outside CtrlGit, on very large repositories. If its daemon misses a change, git outside CtrlGit does not see it (git adds nothing, a checkout may overwrite it) until a command refreshes the index; CtrlGit's actions do.";

/// What the Untracked Cache card says of it (review 2026-11-20, sections 1.1 and 6.3).
pub(crate) const UNTRACKED_CACHE_NOT_USED: &str = "CtrlGit does not propose it: only git status uses it, and CtrlGit's status looks at the files themselves. Measured on Windows, it made git status no faster on 600 000 files. When it is out of date, git status run outside CtrlGit can list a file that is no longer there and miss a new one, until Repair Git's File Status (Repository menu) or another command rewrites the index.";

/// What "the system configuration" is, said when the monitor is set there (section 6.2).
const FSMONITOR_SYSTEM: &str = "The system configuration belongs to the Git installation CtrlGit runs, not to you: Git for Windows' installer writes core.fsmonitor there when its \"Enable experimental built-in file system monitor\" box is ticked, and a Git chosen in Settings → General → Git executable has a system configuration of its own. CtrlGit leaves that file alone: Turn Off writes false in this repository or in your global configuration, which wins over it.";

/// Reads where `core.fsmonitor` is set, on a thread, for the health read the page has; with
/// `ask_builtin`, the same thread first asks the git CtrlGit runs whether it has the builtin
/// daemon (`git version --build-options`), which Turn On follows.
fn read_fsmonitor_origins(
    state: &mut SettingsState,
    repo_root: &str,
    ask_builtin: bool,
    ctx: &egui::Context,
) {
    let (tx, rx) = crossbeam_channel::bounded(1);
    let (builtin_tx, builtin_rx) = crossbeam_channel::bounded(1);
    let root = repo_root.to_string();
    let reads = state.repo_health_reads;
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("ctrlgit-fsmonitor-origin".into())
        .spawn(move || {
            if ask_builtin {
                let builtin =
                    ctrlgit_core::ops::builtin_fsmonitor(&root).map_err(|e| e.to_string());
                let _ = builtin_tx.send((root.clone(), builtin));
            }
            let origins = ctrlgit_core::ops::config_origins(&root, "core.fsmonitor")
                .map_err(|e| e.to_string());
            let _ = tx.send((root, reads, origins));
            ctx.request_repaint();
        });
    state.fsmonitor_origins_rx = spawned.is_ok().then_some(rx);
    if ask_builtin && spawned.is_ok() {
        state.fsmonitor_builtin_rx = Some(builtin_rx);
    }
}

/// Takes the answer of the read of where `core.fsmonitor` is set, and starts one when the
/// section shows again (the configuration may have changed outside CtrlGit), for another
/// repository, or after a health read (an action changed it). Whether the git has the builtin
/// daemon is asked again only when the section shows again or for another repository (the git
/// chosen in Settings → General may have changed meanwhile), not after a health read.
fn keep_fsmonitor_origins_read(
    state: &mut SettingsState,
    repo_root: &str,
    has_health: bool,
    ctx: &egui::Context,
) {
    if let Some(rx) = &state.fsmonitor_origins_rx
        && let Ok(answer) = rx.try_recv()
    {
        state.fsmonitor_origins_rx = None;
        if answer.0 == repo_root {
            state.fsmonitor_origins = Some(answer);
        }
    }
    if let Some(rx) = &state.fsmonitor_builtin_rx
        && let Ok(answer) = rx.try_recv()
    {
        state.fsmonitor_builtin_rx = None;
        if answer.0 == repo_root {
            state.fsmonitor_builtin = Some(answer);
        }
    }
    let pass = ctx.cumulative_pass_nr();
    let reopened = pass > state.fsmonitor_page_seen_pass + 1;
    state.fsmonitor_page_seen_pass = pass;
    let stale = state
        .fsmonitor_origins
        .as_ref()
        .is_none_or(|(root, reads, _)| root != repo_root || *reads != state.repo_health_reads);
    let builtin_stale = state
        .fsmonitor_builtin
        .as_ref()
        .is_none_or(|(root, _)| root != repo_root);
    if has_health && state.fsmonitor_origins_rx.is_none() && (reopened || stale || builtin_stale) {
        let ask_builtin = (reopened || builtin_stale) && state.fsmonitor_builtin_rx.is_none();
        read_fsmonitor_origins(state, repo_root, ask_builtin, ctx);
    }
}

/// A size in bytes, as people read it.
fn size(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    let mib = bytes as f64 / MIB;
    if mib >= 1024.0 {
        format!("{:.1} GiB", mib / 1024.0)
    } else {
        format!("{mib:.0} MiB")
    }
}

/// A configured value, or how git reads its absence.
fn configured(value: Option<&str>, unset: &str) -> String {
    match value {
        Some(value) => format!("set to {value}"),
        None => unset.to_string(),
    }
}

pub(super) fn render_large_repos_section(
    ui: &mut Ui,
    state: &mut SettingsState,
    repo_root: &str,
    filter: Option<&str>,
) {
    let health = state
        .repo_health
        .clone()
        .filter(|health| !repo_root.is_empty() && health.root == repo_root);
    let mut clicked: Option<SpeedupAction> = None;
    keep_fsmonitor_origins_read(state, repo_root, health.is_some(), &ui.ctx().clone());
    // Where the section starts in the page: the page scrolls there when it is asked for.
    if filter.is_none() {
        state.large_repos_at = Some(ui.cursor().min.y - ui.max_rect().top());
    }

    if matches_filter(
        filter,
        &[
            "large repository",
            "performance",
            "speed",
            "slow",
            "scalar",
            "size",
        ],
    ) {
        card_frame(
            ui,
            "Large Repositories",
            "How large the repository open is, and what makes git fast on it",
            |ui| match &health {
                None if repo_root.is_empty() => {
                    setting_status(ui, false, "Open a repository to see what it has")
                }
                None => setting_status(ui, false, "Reading the repository…"),
                Some(health) => {
                    let suggestions = health.suggestions();
                    ui.label(
                        egui::RichText::new(format!(
                            "{} files tracked, {} of packed history{}",
                            health.index_entries,
                            size(health.packed_bytes),
                            if health.is_large() {
                                ": a large repository"
                            } else {
                                ""
                            }
                        ))
                        .font(font_small())
                        .color(text_secondary()),
                    );
                    if suggestions.is_empty() {
                        setting_status(
                            ui,
                            true,
                            if health.is_large() {
                                "Nothing to propose: it has what makes git fast, or you chose otherwise"
                            } else {
                                "Not large: the speed-ups below are optional here"
                            },
                        );
                    } else {
                        let what: Vec<&str> = suggestions.iter().map(|s| s.label()).collect();
                        setting_status(ui, false, &format!("It lacks {}", what.join(" and ")));
                        if ui
                            .add(solid_button("Turn Them All On", Tone::Accent))
                            .on_hover_text("For this repository, as the note above the graph does")
                            .clicked()
                        {
                            clicked = Some(SpeedupAction::All(suggestions));
                        }
                    }
                }
            },
        );
    }

    let Some(health) = health else {
        return;
    };

    if matches_filter(
        filter,
        &[
            "commit-graph",
            "commit graph",
            "core.commitGraph",
            "log",
            "history",
        ],
    ) {
        card_frame(
            ui,
            "Commit-Graph",
            "objects/info/commit-graph: git log and a file's history walk it instead of opening every commit; the graph reads the commits themselves",
            |ui| {
                setting_status(
                    ui,
                    health.commit_graph,
                    &if health.commit_graph {
                        "Written".to_string()
                    } else {
                        format!(
                            "Not written (core.commitGraph {})",
                            configured(health.commit_graph_config.as_deref(), "not set: on")
                        )
                    },
                );
                if ui
                    .button("Write Commit-Graph Now")
                    .on_hover_text("git commit-graph write --reachable --changed-paths")
                    .clicked()
                {
                    clicked = Some(SpeedupAction::WriteCommitGraph);
                }
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "maintenance",
            "git maintenance",
            "maintenance.repo",
            "gc",
            "prefetch",
            "background",
        ],
    ) {
        card_frame(
            ui,
            "Background Maintenance",
            "git maintenance start: keeps the commit-graph, the packs and a prefetch of the remotes up to date, scheduled by the system (maintenance.repo)",
            |ui| {
                if let Some(reason) = health.maintenance_unavailable() {
                    setting_status(ui, false, reason);
                    return;
                }
                setting_status(
                    ui,
                    health.maintenance,
                    if health.maintenance {
                        "Runs on this repository"
                    } else {
                        "Not registered for this repository"
                    },
                );
                ui.horizontal_wrapped(|ui| {
                    if !health.maintenance
                        && ui
                            .button("Start for This Repository")
                            .on_hover_text(
                                "git maintenance start: registers it in your global configuration and schedules the tasks",
                            )
                            .clicked()
                    {
                        clicked = Some(SpeedupAction::StartMaintenance);
                    }
                    if health.maintenance
                        && ui
                            .button("Stop for This Repository")
                            .on_hover_text("git maintenance unregister")
                            .clicked()
                    {
                        clicked = Some(SpeedupAction::StopMaintenance);
                    }
                });
            },
        );
    }

    if matches_filter(
        filter,
        &[
            "fsmonitor",
            "file system monitor",
            "core.fsmonitor",
            "status",
            "watch",
            "watchman",
            "daemon",
        ],
    ) {
        render_fsmonitor_card(ui, state, repo_root, &health, &mut clicked);
    }

    if matches_filter(
        filter,
        &[
            "untracked cache",
            "core.untrackedCache",
            "untracked",
            "status",
        ],
    ) {
        render_untracked_cache_card(ui, &health, &mut clicked);
    }

    if matches_filter(
        filter,
        &[
            "sparse checkout",
            "sparse-checkout",
            "shallow",
            "partial clone",
            "unshallow",
            "folders",
        ],
    ) {
        card_frame(
            ui,
            "Sparse Checkout and History",
            "Only some folders in the working tree (core.sparseCheckout), the history cut at some commits (a shallow clone), file contents downloaded when needed (a partial clone)",
            |ui| {
                setting_status(
                    ui,
                    true,
                    if health.sparse {
                        "Sparse checkout: only some folders are in the working tree"
                    } else {
                        "Every folder is in the working tree"
                    },
                );
                if ui
                    .button("Choose Folders…")
                    .on_hover_text("The Sparse Checkout window: git sparse-checkout set --cone")
                    .clicked()
                {
                    state.request_open_sparse = true;
                }
                ui.add_space(4.0);
                setting_status(
                    ui,
                    !health.shallow,
                    if health.shallow {
                        "A shallow clone: the history stops at some commits"
                    } else {
                        "The whole history is here"
                    },
                );
                if health.shallow
                    && ui
                        .button("Fetch Full History")
                        .on_hover_text("git fetch --unshallow")
                        .clicked()
                {
                    state.request_fetch_full_history = true;
                }
                if health.partial {
                    ui.add_space(4.0);
                    setting_status(
                        ui,
                        true,
                        "A partial clone: git downloads file contents the first time they are needed (remote.<name>.promisor)",
                    );
                }
            },
        );
    }

    if let Some(action) = clicked {
        state.request_speedup = Some(action);
    }
}

/// The Untracked Cache card: on or off, why CtrlGit no longer proposes it, and its switches,
/// to turn it on or off by hand. CtrlGit never changes it by itself.
fn render_untracked_cache_card(
    ui: &mut Ui,
    health: &ctrlgit_core::ops::RepoHealth,
    clicked: &mut Option<SpeedupAction>,
) {
    const KEY: &str = "core.untrackedCache";
    let on = health.untracked_cache_on();
    card_frame(
        ui,
        "Untracked Cache",
        "core.untrackedCache: git status remembers which folders hold untracked files",
        |ui| {
            let status = match (health.untracked_cache.as_deref(), health.many_files) {
                (Some(value), _) => format!("{}: {KEY} = {value}", if on { "On" } else { "Off" }),
                (None, true) => format!("On: feature.manyFiles turns it on ({KEY} is not set)"),
                (None, false) => format!("Off: {KEY} is not set"),
            };
            // Neither state is a problem: nothing to warn about, whichever it is.
            setting_status(ui, true, &status);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(UNTRACKED_CACHE_NOT_USED)
                        .font(font_small())
                        .color(text_secondary()),
                )
                .wrap(),
            );
            ui.horizontal_wrapped(|ui| {
                if !on && ui.button("Turn On for This Repository").clicked() {
                    *clicked = Some(SpeedupAction::UntrackedCache {
                        scope: ConfigScope::Repository,
                        on: true,
                    });
                }
                if !on
                    && ui
                        .button("Turn On Globally (--global)")
                        .on_hover_text(format!("git config --global {KEY} true"))
                        .clicked()
                {
                    *clicked = Some(SpeedupAction::UntrackedCache {
                        scope: ConfigScope::Global,
                        on: true,
                    });
                }
                if on && ui.button("Turn Off for This Repository").clicked() {
                    *clicked = Some(SpeedupAction::UntrackedCache {
                        scope: ConfigScope::Repository,
                        on: false,
                    });
                }
            });
        },
    );
}

/// The File System Monitor card: on or off, the value and where it comes from, what it means
/// for git outside CtrlGit, Turn Off (no question: it risks nothing) and Turn On (after the
/// warning and "Turn it on anyway?"). CtrlGit never changes it by itself.
fn render_fsmonitor_card(
    ui: &mut Ui,
    state: &mut SettingsState,
    repo_root: &str,
    health: &ctrlgit_core::ops::RepoHealth,
    clicked: &mut Option<SpeedupAction>,
) {
    let on = health.fsmonitor_on();
    if on {
        state.fsmonitor_confirm = None;
    }
    let origins = state
        .fsmonitor_origins
        .as_ref()
        .filter(|(root, _, _)| root == repo_root)
        .map(|(_, _, origins)| origins.clone());
    card_frame(
        ui,
        "File System Monitor",
        "core.fsmonitor: git's daemon, or a hook such as Watchman, tells git status what changed instead of it looking at every file",
        |ui| {
            let status = match health.fsmonitor.as_deref() {
                Some(value) => format!(
                    "{}: core.fsmonitor = {value}",
                    if on { "On" } else { "Off" }
                ),
                None => "Off: core.fsmonitor is not set".to_string(),
            };
            setting_status(ui, !on, &status);
            let line = |ui: &mut Ui, text: &str| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(text)
                            .font(font_small())
                            .color(text_secondary()),
                    )
                    .wrap(),
                );
            };
            let mut level = None;
            match &origins {
                None => line(ui, "Reading where it is set…"),
                Some(Err(error)) => {
                    line(ui, &format!("Where it is set could not be read: {error}"))
                }
                Some(Ok(origins)) if origins.is_empty() => {
                    line(ui, "Set nowhere: git's default is off")
                }
                Some(Ok(origins)) => {
                    let mut shown = origins.iter().rev();
                    if let Some(last) = shown.next() {
                        level = Some(last.level);
                        line(
                            ui,
                            &format!("Set in {} ({})", last.level.label(), last.file),
                        );
                    }
                    for origin in shown {
                        line(
                            ui,
                            &format!(
                                "Also set to {} in {} ({}): the value above wins",
                                origin.value,
                                origin.level.label(),
                                origin.file
                            ),
                        );
                    }
                    if origins.iter().any(|o| o.level == ConfigLevel::System) {
                        line(ui, FSMONITOR_SYSTEM);
                    }
                }
            }
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(FSMONITOR_NOT_USED)
                        .font(font_small())
                        .color(text_muted()),
                )
                .wrap(),
            );
            ui.add_space(4.0);
            if on {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button("Turn Off for This Repository")
                        .on_hover_text("git config --local core.fsmonitor false")
                        .clicked()
                    {
                        *clicked = Some(SpeedupAction::FsMonitor {
                            scope: ConfigScope::Repository,
                            on: false,
                        });
                    }
                    // From the global or the system configuration: off for every repository.
                    if matches!(level, Some(ConfigLevel::Global | ConfigLevel::System))
                        && ui
                            .button("Turn Off Globally")
                            .on_hover_text(
                                "git config --global core.fsmonitor false: every repository of yours",
                            )
                            .clicked()
                    {
                        *clicked = Some(SpeedupAction::FsMonitor {
                            scope: ConfigScope::Global,
                            on: false,
                        });
                    }
                });
                return;
            }
            // Whether the git CtrlGit runs has the builtin daemon: asked when the page opened.
            match state
                .fsmonitor_builtin
                .as_ref()
                .filter(|(root, _)| root == repo_root)
                .map(|(_, builtin)| builtin)
            {
                Some(Ok(true)) => {}
                Some(Ok(false)) => {
                    line(
                        ui,
                        &format!("Turning it on: {}", ctrlgit_core::ops::NO_BUILTIN_FSMONITOR),
                    );
                    return;
                }
                Some(Err(error)) => {
                    line(
                        ui,
                        &format!(
                            "Turning it on: whether this Git has the builtin file system monitor could not be read: {error}"
                        ),
                    );
                    return;
                }
                // Not asked yet: nothing is offered that git might not do.
                None => return,
            }
            match state.fsmonitor_confirm {
                None => {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button("Turn On for This Repository…")
                            .on_hover_text(
                                "git config --local core.fsmonitor true, after a warning",
                            )
                            .clicked()
                        {
                            state.fsmonitor_confirm = Some(ConfigScope::Repository);
                        }
                        if ui
                            .button("Turn On Globally…")
                            .on_hover_text(
                                "git config --global core.fsmonitor true, after a warning",
                            )
                            .clicked()
                        {
                            state.fsmonitor_confirm = Some(ConfigScope::Global);
                        }
                    });
                }
                Some(scope) => {
                    let where_ = match scope {
                        ConfigScope::Repository => "in this repository",
                        ConfigScope::Global => "in every repository and submodule of yours",
                    };
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!(
                                "git outside CtrlGit will trust the monitor {where_}: if its daemon misses a change, git does not see it, git add adds nothing and a checkout may overwrite the change."
                            ))
                            .font(font_small())
                            .color(warning()),
                        )
                        .wrap(),
                    );
                    ui.label(
                        egui::RichText::new("Turn it on anyway?")
                            .font(font_small())
                            .strong()
                            .color(warning()),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(egui::RichText::new("Turn On").color(warning()))
                            .on_hover_text(match scope {
                                ConfigScope::Repository => "git config --local core.fsmonitor true",
                                ConfigScope::Global => "git config --global core.fsmonitor true",
                            })
                            .clicked()
                        {
                            state.fsmonitor_confirm = None;
                            *clicked = Some(SpeedupAction::FsMonitor { scope, on: true });
                        }
                        if ui.button("Cancel").clicked() {
                            state.fsmonitor_confirm = None;
                        }
                    });
                }
            }
        },
    );
}
