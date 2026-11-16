//! The CI status of the commits on screen: the branch tips and HEAD of the graph, the pushed
//! branches of the sidebar, the pull requests. The views list what they drew
//! ([`crate::ci_marks::CiMarks::wanted`]); once a frame this takes those lists, asks the cache
//! which are due ([`CiCache::due`]) and reads at most [`BATCH`] of them on one thread at a time,
//! with the token the pull request list uses. The answers come back over a channel tagged with
//! a generation, so a batch of another repository, or one stopped because CI status was turned
//! off, is dropped.

use super::*;
use ctrlgit_core::ci_status::{CiCache, CiError, CiStatus};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How many commits one thread reads, one after another, before the next batch is chosen
/// again from what is on screen then.
const BATCH: usize = 8;
/// The pause between two batches.
const BETWEEN_BATCHES: Duration = Duration::from_secs(1);

pub(crate) enum CiMessage {
    Read {
        generation: u64,
        sha: String,
        result: Result<CiStatus, CiError>,
    },
    Done {
        generation: u64,
        authenticated: bool,
        provider: ctrlgit_core::ForgeProvider,
    },
}

/// What the app holds of the CI status: the cache, the thread reading and its channel.
pub struct CiReader {
    pub cache: CiCache,
    tx: crossbeam_channel::Sender<CiMessage>,
    rx: crossbeam_channel::Receiver<CiMessage>,
    /// Bumped when a batch is dropped (another repository, CI status turned off, asked again).
    generation: u64,
    cancel: Option<Arc<AtomicBool>>,
    in_flight: bool,
    last_batch_end: Option<Instant>,
    /// The cache's version the views were last given.
    shown_version: u64,
    /// The accounts of Settings the cache was read with: adding one reads again what stopped.
    seen_accounts: Option<ctrlgit_core::config::IntegrationsConfig>,
    /// Tests read nothing from a server: the batches the app started, which a test answers with
    /// [`CiReader::answer`] and [`CiReader::finish`].
    #[cfg(test)]
    pub(crate) asked: Vec<Vec<String>>,
}

impl Default for CiReader {
    fn default() -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        Self {
            cache: CiCache::default(),
            tx,
            rx,
            generation: 0,
            cancel: None,
            in_flight: false,
            last_batch_end: None,
            shown_version: u64::MAX,
            seen_accounts: None,
            #[cfg(test)]
            asked: Vec::new(),
        }
    }
}

impl CiReader {
    /// Stops the batch running; its answers are dropped.
    fn stop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.generation = self.generation.wrapping_add(1);
        self.in_flight = false;
    }

    /// What the server answered for `sha` in the batch running (tests).
    #[cfg(test)]
    pub(crate) fn answer(&self, sha: &str, result: Result<CiStatus, CiError>) {
        let _ = self.tx.send(CiMessage::Read {
            generation: self.generation,
            sha: sha.to_string(),
            result,
        });
    }

    /// The batch running ended (tests).
    #[cfg(test)]
    pub(crate) fn finish(&self, authenticated: bool) {
        self.finish_on(authenticated, ctrlgit_core::ForgeProvider::GitHub);
    }

    /// The batch running on `provider` ended (tests).
    #[cfg(test)]
    pub(crate) fn finish_on(&self, authenticated: bool, provider: ctrlgit_core::ForgeProvider) {
        let _ = self.tx.send(CiMessage::Done {
            generation: self.generation,
            authenticated,
            provider,
        });
    }
}

impl CtrlGitApp {
    /// Whether the CI status is shown: the setting is on and a remote is on a service that has it.
    pub(crate) fn ci_status_enabled(&self) -> bool {
        self.config.forge_ci_status
            && self.repo_state.is_some()
            && self.sidebar_state.forge_provider.reads_ci_status()
    }

    /// Once a frame: takes the answers, gives the views what is known and starts the next batch
    /// of what they drew. Nothing here asks the network or the disk.
    pub(super) fn ci_status_logic(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let enabled = self.ci_status_enabled();
        while let Ok(message) = self.ci.rx.try_recv() {
            match message {
                CiMessage::Read {
                    generation,
                    sha,
                    result,
                } if generation == self.ci.generation => {
                    self.ci.cache.record(&sha, result, now);
                }
                CiMessage::Done {
                    generation,
                    authenticated,
                    provider,
                } if generation == self.ci.generation => {
                    self.ci.in_flight = false;
                    self.ci.cancel = None;
                    self.ci.last_batch_end = Some(now);
                    // GitHub and Bitbucket Cloud allow 60 requests an hour without a token.
                    self.ci.cache.set_budget(if authenticated {
                        None
                    } else {
                        ctrlgit_core::ci_status::unauthenticated_reads_per_hour(provider)
                    });
                }
                _ => {}
            }
        }
        self.graph_state.ci.enabled = enabled;
        self.sidebar_state.ci.enabled = enabled;
        if !enabled {
            // The setting turned off forgets everything. A repository still loading (the
            // first frames of a tab opened for the first time) or one on a service without CI
            // stops the batch only: the statuses of the others are kept for the way back.
            if !self.config.forge_ci_status {
                if !self.ci.cache.is_empty()
                    || self.ci.in_flight
                    || self.ci.cache.problem().is_some()
                {
                    self.ci.stop();
                    self.ci.cache.clear();
                }
            } else if self.ci.in_flight {
                self.ci.stop();
            }
            self.graph_state.ci.wanted = Vec::new();
            self.sidebar_state.ci.wanted = Vec::new();
        } else {
            if self.ci.cache.set_root(&self.repo_root) {
                self.ci.stop();
                self.ci.last_batch_end = None;
            }
            if self.ci.seen_accounts.as_ref() != Some(&self.config.integrations) {
                if self.ci.seen_accounts.is_some() {
                    self.ci.cache.resume(now);
                }
                self.ci.seen_accounts = Some(self.config.integrations.clone());
            }
        }

        if self.ci.cache.version() != self.ci.shown_version {
            self.ci.shown_version = self.ci.cache.version();
            let statuses = Arc::new(self.ci.cache.snapshot());
            self.graph_state.ci.statuses = statuses.clone();
            self.sidebar_state.ci.statuses = statuses;
            let problem = self.ci.cache.problem().cloned();
            if problem.is_some() && problem != self.sidebar_state.ci_problem {
                self.set_status(format!(
                    "CI status: {}",
                    problem.as_ref().map_or("", |p| p.message())
                ));
            }
            self.sidebar_state.ci_problem = problem;
            ctx.request_repaint();
        }
        if !enabled {
            return;
        }

        // What the pull requests, the sidebar and the graph drew, in that order.
        let mut wanted = std::mem::take(&mut self.sidebar_state.ci.wanted);
        wanted.append(&mut std::mem::take(&mut self.graph_state.ci.wanted));
        if wanted.is_empty() {
            return;
        }
        // A status still running is read again later: come back then, even with no input.
        ctx.request_repaint_after(Duration::from_secs(15));
        let rested = self
            .ci
            .last_batch_end
            .is_none_or(|end| now.duration_since(end) >= BETWEEN_BATCHES);
        if self.ci.in_flight || !rested {
            return;
        }
        let due = self.ci.cache.due(&wanted, now, BATCH);
        if !due.is_empty() {
            self.start_ci_batch(due);
        }
    }

    /// Reads the CI status of `shas` on a thread, one after the other; a rate limit or a
    /// repository that needs an account ends the batch.
    fn start_ci_batch(&mut self, shas: Vec<String>) {
        #[cfg(test)]
        {
            self.ci.asked.push(shas);
            self.ci.in_flight = true;
            return;
        }
        #[cfg_attr(test, allow(unreachable_code))]
        let root = self.repo_root.clone();
        let generation = self.ci.generation;
        let cancel = Arc::new(AtomicBool::new(false));
        let tx = self.ci.tx.clone();
        let repaint = self.repaint.clone();
        let stop = cancel.clone();
        let started = std::thread::Builder::new()
            .name("ctrlgit-ci-status".into())
            .spawn(move || {
                // The remote and how to sign the requests: a read of git's config, of the
                // settings and of the keychain, here.
                let info = ctrlgit_core::detect_repo_forge_info(&root);
                let access = info.as_ref().map(|info| {
                    ctrlgit_core::ci_status::CiAccess::for_remote(info).with_cancel(stop.clone())
                });
                if let (Some(info), Some(access)) = (&info, &access) {
                    for sha in shas {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let result =
                            ctrlgit_core::ci_status::read_ci_status_with(info, &sha, access, &stop);
                        let ends = matches!(
                            result,
                            Err(CiError::RateLimited(_) | CiError::NeedsAccount(_))
                        );
                        let _ = tx.send(CiMessage::Read {
                            generation,
                            sha,
                            result,
                        });
                        repaint.request_repaint();
                        if ends {
                            break;
                        }
                    }
                }
                let _ = tx.send(CiMessage::Done {
                    generation,
                    authenticated: access.as_ref().is_some_and(|a| a.is_signed_in()),
                    provider: info.map_or(ctrlgit_core::ForgeProvider::None, |i| i.provider),
                });
                repaint.request_repaint();
            });
        if started.is_ok() {
            self.ci.cancel = Some(cancel);
            self.ci.in_flight = true;
        }
    }

    /// `Git: Refresh CI Status`: reads again every status that can still change, after a rate
    /// limit or once an account was added, with the GitHub CLI's token asked again.
    pub(super) fn refresh_ci_status(&mut self) {
        ctrlgit_core::ci_status::forget_cli_tokens();
        self.ci.stop();
        self.ci.cache.resume(Instant::now());
        self.ci.last_batch_end = None;
        self.set_status("Reading the CI status again…");
    }

    /// `View: Toggle CI Status`: the setting of Settings → Cloud & Forge Integrations.
    pub(super) fn toggle_ci_status(&mut self) {
        self.config.forge_ci_status = !self.config.forge_ci_status;
        let _ = ctrlgit_core::config::save_config(&self.config);
        self.set_status(if self.config.forge_ci_status {
            "CI status shown"
        } else {
            "CI status hidden"
        });
    }
}
