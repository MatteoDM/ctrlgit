//! *Large Repositories*, a section of the Git & Identity page: what the repository open has of git's speed-ups (commit-graph,
//! background maintenance, file system monitor, untracked cache) with the git keys they write,
//! each with its *Apply*; and its shape (sparse checkout, shallow or partial clone). The state
//! comes from the app's health read ([`SettingsState::repo_health`]): nothing here runs git or
//! looks at the disk.

use super::*;
use ctrlgit_core::ops::{ConfigScope, SpeedupAction};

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
                        setting_status(ui, false, &format!("It has no {}", what.join(", no ")));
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
            "objects/info/commit-graph: git log and the graph walk it instead of opening every commit",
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

    let config_card = |ui: &mut Ui,
                       title: &str,
                       subtitle: &str,
                       key: &str,
                       value: Option<&str>,
                       on: bool,
                       unavailable: Option<&str>,
                       make: &dyn Fn(ConfigScope, bool) -> SpeedupAction,
                       clicked: &mut Option<SpeedupAction>| {
        card_frame(ui, title, subtitle, |ui| {
            if let Some(reason) = unavailable {
                setting_status(ui, false, reason);
                return;
            }
            setting_status(
                ui,
                on,
                &format!("{key} {}", configured(value, "not set: off")),
            );
            ui.horizontal_wrapped(|ui| {
                if !on && ui.button("Turn On for This Repository").clicked() {
                    *clicked = Some(make(ConfigScope::Repository, true));
                }
                if ui
                    .button("Turn On Globally (--global)")
                    .on_hover_text(format!("git config --global {key} true"))
                    .clicked()
                {
                    *clicked = Some(make(ConfigScope::Global, true));
                }
                if on && ui.button("Turn Off for This Repository").clicked() {
                    *clicked = Some(make(ConfigScope::Repository, false));
                }
            });
        });
    };

    if matches_filter(
        filter,
        &[
            "fsmonitor",
            "file system monitor",
            "core.fsmonitor",
            "status",
            "watch",
        ],
    ) {
        config_card(
            ui,
            "File System Monitor",
            "core.fsmonitor: git's daemon tells git status what changed instead of it looking at every file (Windows and macOS)",
            "core.fsmonitor",
            health.fsmonitor.as_deref(),
            health.fsmonitor_on(),
            health.fsmonitor_unavailable(),
            &|scope, on| SpeedupAction::FsMonitor { scope, on },
            &mut clicked,
        );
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
        config_card(
            ui,
            "Untracked Cache",
            "core.untrackedCache: git status remembers which folders hold untracked files",
            "core.untrackedCache",
            health.untracked_cache.as_deref(),
            health.untracked_cache_on(),
            None,
            &|scope, on| SpeedupAction::UntrackedCache { scope, on },
            &mut clicked,
        );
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
