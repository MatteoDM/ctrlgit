//! Very large repositories: what the repository open has of git's speed-ups and its shape
//! (sparse, shallow, partial), read on a thread when it opens and after an action changes them;
//! the note above the graph that proposes the speed-ups it lacks, once; the Sparse Checkout
//! window; *Fetch Full History* of a shallow clone.

use super::*;
use crate::modals::sparse_checkout::{SparseCheckoutAction, SparseCheckoutWindow, SparseTree};
use ctrlgit_core::ops::{RepoHealth, SpeedupAction};

/// What the app knows of the repository's health, and the window of its sparse checkout.
#[derive(Default)]
pub struct LargeRepo {
    /// The last health read, for [`RepoHealth::root`].
    pub health: Option<RepoHealth>,
    /// The root the read running (or done) was started for.
    asked_for: String,
    /// The read running.
    answer: Option<Receiver<Option<RepoHealth>>>,
    /// Read again at the next frame (an action changed it).
    stale: bool,
    /// The Sparse Checkout window, while open.
    pub sparse_window: Option<SparseCheckoutWindow>,
    /// A sparse clone that just finished: its window opens once it is the repository open.
    pub sparse_after_clone: Option<String>,
}

/// `path` as the app compares working trees: `/` for `\`, without `\\?\`, no trailing `/`,
/// lowercase where file names don't tell case apart.
fn same_path(a: &str, b: &str) -> bool {
    let norm = |path: &str| {
        let path = path.replace('\\', "/");
        let path = path
            .strip_prefix("//?/")
            .unwrap_or(&path)
            .trim_end_matches('/');
        if cfg!(any(windows, target_os = "macos")) {
            path.to_lowercase()
        } else {
            path.to_string()
        }
    };
    norm(a) == norm(b)
}

impl CtrlGitApp {
    /// The health of the repository open, once read.
    pub(crate) fn repo_health(&self) -> Option<&RepoHealth> {
        self.large_repo
            .health
            .as_ref()
            .filter(|health| !self.repo_root.is_empty() && health.root == self.repo_root)
    }

    /// Reads the health again: an action changed the configuration, the sparse checkout or
    /// the history.
    pub(crate) fn recheck_repo_health(&mut self) {
        self.large_repo.stale = true;
    }

    /// Starts the read when another repository is open or an action asked for it (a
    /// comparison a frame), and takes its answer. It waits for the git check, whose version
    /// says what git can do: no second `git --version`.
    pub(super) fn keep_repo_health_checked(&mut self) {
        if let Some(answer) = self
            .large_repo
            .answer
            .as_ref()
            .and_then(|rx| rx.try_recv().ok())
        {
            self.large_repo.answer = None;
            if let Some(health) = answer.filter(|h| h.root == self.large_repo.asked_for) {
                self.settings_state.repo_health = Some(health.clone());
                self.large_repo.health = Some(health);
            }
        }
        if let Some(path) = self.large_repo.sparse_after_clone.clone()
            && self.repo_state.is_some()
            && same_path(&path, &self.repo_root)
        {
            self.large_repo.sparse_after_clone = None;
            self.open_sparse_checkout();
        }
        if self.repo_root.is_empty() || self.large_repo.answer.is_some() {
            return;
        }
        let version = match &self.git_check.installation {
            Some(ctrlgit_core::ops::GitInstallation::Ready { version })
            | Some(ctrlgit_core::ops::GitInstallation::Old { version }) => {
                ctrlgit_core::ops::parse_git_version(version)
            }
            Some(ctrlgit_core::ops::GitInstallation::Missing { .. }) => return,
            None => return,
        };
        if self.large_repo.asked_for == self.repo_root && !self.large_repo.stale {
            return;
        }
        self.large_repo.stale = false;
        self.large_repo.asked_for = self.repo_root.clone();
        let root = self.repo_root.clone();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let repaint = self.repaint.clone();
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-repo-health".into())
            .spawn(move || {
                let health = ctrlgit_core::ops::repo_health(&root, version)
                    .map_err(|e| log::debug!("repository health of {root}: {e}"))
                    .ok();
                let _ = tx.send(health);
                repaint.request_repaint();
            });
        self.large_repo.answer = spawned.is_ok().then_some(rx);
    }

    /// Runs a speed-up on the repository's queue; the health is read again once it is done.
    pub(crate) fn run_speedup(&mut self, action: SpeedupAction) {
        let label = action.label();
        self.queue_local_job(&label, Some(JobFollowUp::RepoLayout), move |root| {
            action.run(root).map_err(|e| e.to_string())
        });
    }

    /// Turns on the file system monitor and the untracked cache for this repository, those
    /// of the two that are off.
    pub(crate) fn enable_fsmonitor(&mut self) {
        use ctrlgit_core::ops::Speedup;
        let wanted: Vec<Speedup> = match self.repo_health() {
            Some(health) if health.fsmonitor_unavailable().is_none() => [
                (!health.fsmonitor_on()).then_some(Speedup::FsMonitor),
                (!health.untracked_cache_on()).then_some(Speedup::UntrackedCache),
            ]
            .into_iter()
            .flatten()
            .collect(),
            Some(health) => {
                let reason = health.fsmonitor_unavailable().unwrap_or_default();
                self.set_status(reason);
                return;
            }
            // Not read yet: git's version and the platform decide, so nothing is written.
            None => {
                self.set_status("Reading the repository's speed-ups: try again in a moment");
                return;
            }
        };
        self.run_speedup(SpeedupAction::All(wanted));
    }

    /// The note of a large repository that lacks git's speed-ups, above the graph: what it
    /// lacks, *Speed Up* for all of it, *Settings…* for each one, *Dismiss* for good.
    pub(super) fn render_speedup_note(&mut self, ui: &mut egui::Ui) {
        let Some(health) = self.repo_health() else {
            return;
        };
        let suggestions = health.suggestions();
        if suggestions.is_empty()
            || self
                .config
                .speedup_note_dismissed
                .iter()
                .any(|path| same_path(path, &self.repo_root))
        {
            return;
        }
        let what: Vec<&str> = suggestions.iter().map(|s| s.label()).collect();
        let tone = info();
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(tone.gamma_multiply(0.10))
            .stroke(Stroke::new(1.0, tone.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                    paint_codicon(ui.painter(), icon_rect, Codicon::Info, tone);
                    ui.label(
                        egui::RichText::new("This repository is large: Git can be faster here")
                            .font(font_body())
                            .strong()
                            .color(text_bright()),
                    );
                });
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!(
                            "It has no {}. They make git log, git status and the graph faster on \
                             large repositories, as Scalar sets them up.",
                            what.join(", no ")
                        ))
                        .font(font_small())
                        .color(text_muted()),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(solid_button("Speed Up", Tone::Accent))
                        .on_hover_text("Turn them on for this repository")
                        .clicked()
                    {
                        self.run_speedup(SpeedupAction::All(suggestions.clone()));
                    }
                    if ui.button("Settings…").clicked() {
                        self.open_large_repo_settings();
                    }
                    if ui
                        .button("Dismiss")
                        .on_hover_text(
                            "Not again for this repository: Settings → Git & Identity keeps \
                             every action",
                        )
                        .clicked()
                    {
                        self.config
                            .speedup_note_dismissed
                            .push(self.repo_root.clone());
                        let _ = ctrlgit_core::config::save_config(&self.config);
                    }
                });
            });
    }

    /// Settings, on the Git & Identity page scrolled to its Large Repositories section.
    pub(crate) fn open_large_repo_settings(&mut self) {
        self.open_settings_page(crate::settings::SettingsCategory::GitIdentity);
        self.settings_state.scroll_to_large_repos = true;
    }

    /// Opens the Sparse Checkout window and reads, on a thread, the sparse checkout and the
    /// folders of `HEAD` it chooses from.
    pub(crate) fn open_sparse_checkout(&mut self) {
        if self.repo_root.is_empty() {
            return;
        }
        self.large_repo.sparse_window = Some(SparseCheckoutWindow::new(self.repo_root.clone()));
        self.read_then(
            "folders of the sparse checkout",
            |root| {
                let state = ctrlgit_core::ops::sparse_checkout(root).map_err(|e| e.to_string())?;
                let folders =
                    ctrlgit_core::ops::tree_folders(root, "HEAD").map_err(|e| e.to_string())?;
                Ok::<_, String>(SparseTree::new(state, folders))
            },
            |app, loaded| {
                if let Some(window) = app.large_repo.sparse_window.as_mut() {
                    window.set_loaded(loaded);
                }
            },
        );
    }

    /// Draws the Sparse Checkout window when open, and queues what it asks for.
    pub(super) fn render_sparse_window(&mut self, ctx: &egui::Context) {
        let Some(window) = self.large_repo.sparse_window.as_mut() else {
            return;
        };
        if window.root != self.repo_root {
            self.large_repo.sparse_window = None;
            return;
        }
        let (action, close) = window.render(ctx);
        if close {
            self.large_repo.sparse_window = None;
        }
        match action {
            Some(SparseCheckoutAction::Apply(folders)) => {
                let count = folders.len();
                self.queue_local_job(
                    "Changing the sparse checkout",
                    Some(JobFollowUp::RepoLayout),
                    move |root| {
                        ctrlgit_core::ops::sparse_checkout_set(root, &folders)
                            .map(|left| {
                                let done = match count {
                                    0 => "Sparse checkout: only the files at the top".to_string(),
                                    1 => "Sparse checkout: 1 folder checked out".to_string(),
                                    n => format!("Sparse checkout: {n} folders checked out"),
                                };
                                match left {
                                    // git keeps a changed file outside the folders: said, or
                                    // it would seem the folders were not applied.
                                    Some(paths) => format!(
                                        "{done}; kept because they have changes: {paths} (commit, stash or discard them, then apply again)"
                                    ),
                                    None => done,
                                }
                            })
                            .map_err(|e| format!("Could not change the sparse checkout: {e}"))
                    },
                );
            }
            Some(SparseCheckoutAction::Disable) => self.disable_sparse_checkout(),
            None => {}
        }
    }

    /// Turns the sparse checkout off: every file back in the working tree.
    pub(crate) fn disable_sparse_checkout(&mut self) {
        self.queue_local_job(
            "Turning off the sparse checkout",
            Some(JobFollowUp::RepoLayout),
            |root| {
                ctrlgit_core::ops::sparse_checkout_disable(root)
                    .map(|()| "Sparse checkout turned off: every file is back".to_string())
                    .map_err(|e| format!("Could not turn off the sparse checkout: {e}"))
            },
        );
    }

    /// Fetches the rest of a shallow clone's history, as a fetch does (network, cancellable).
    pub(crate) fn fetch_full_history(&mut self) {
        self.run_git_action_async("Fetch full history", |root| {
            ctrlgit_core::ops::fetch_full_history(&root)
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
    }

    /// The sparse checkout, the history or a speed-up changed: the files list and the health
    /// are read again.
    pub(super) fn after_repo_layout_changed(&mut self) {
        self.recheck_repo_health();
        self.sidebar_state.files_loaded = false;
        self.sidebar_state.files_loading = None;
        self.sidebar_state.cached_tree = None;
        self.sidebar_state.explorer_initialized = false;
    }
}
