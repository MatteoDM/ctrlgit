//! The notice of a new version of CtrlGit (`ctrlgit_core::update_check`): the latest release on
//! GitHub, read on a thread — when the window opens if the last look is a day old, then once a
//! day while it stays open, and when asked (*Help → Check for Updates*). A newer release is said
//! in the status bar, with a link to its page; CtrlGit never updates itself.

use super::*;
use ctrlgit_core::config::APP_VERSION;
use ctrlgit_core::update_check::{self, Release};

/// How often CtrlGit looks by itself, across restarts (`ctrlgit.updates.lastCheck`).
const ONE_DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// What reads the latest release: GitHub's API, or a stand-in in tests.
pub(crate) type FetchRelease = fn() -> Result<Release, String>;

pub(crate) struct UpdateCheck {
    /// Looks by itself: only in the window [`CtrlGitApp::new`] opens, never in a test, which
    /// must not reach GitHub.
    pub(crate) automatic: bool,
    pub(crate) fetch: FetchRelease,
    /// When to look next by itself; set at the first frame from the last look's time.
    next: Option<Instant>,
    /// The read running: whether it was asked, and where its answer comes.
    pending: Option<(bool, crossbeam_channel::Receiver<Result<Release, String>>)>,
    /// The newer release known, said in the status bar.
    pub(crate) available: Option<Release>,
}

impl UpdateCheck {
    /// The release known from the last look, if it is newer than this CtrlGit.
    pub(super) fn from_config(config: &CtrlGitConfig) -> Self {
        Self {
            automatic: false,
            fetch: update_check::latest_release,
            next: None,
            pending: None,
            available: config
                .update_latest
                .clone()
                .filter(|latest| update_check::is_newer(&latest.version, APP_VERSION)),
        }
    }
}

/// Seconds since 1970, as `ctrlgit.updates.lastCheck` keeps them.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl CtrlGitApp {
    /// Each frame: takes the answer of a read, and starts the daily one when it is time. No
    /// disk and no network here: an `Instant` compared, a channel looked at.
    pub(super) fn tick_update_check(&mut self) {
        self.take_update_answer();
        if !self.update_check.automatic
            || !self.config.update_check
            || self.update_check.pending.is_some()
        {
            return;
        }
        let now = Instant::now();
        let next = match self.update_check.next {
            Some(next) => next,
            None => {
                let since =
                    Duration::from_secs(unix_now().saturating_sub(self.config.update_last_check));
                let next = now + ONE_DAY.saturating_sub(since);
                self.update_check.next = Some(next);
                next
            }
        };
        if now >= next {
            self.start_update_check(false);
        }
    }

    /// *Check for Updates*: looks now, whatever the setting and the last look, and says what
    /// it found in the status bar.
    pub fn check_for_updates(&mut self) {
        if let Some((asked, _)) = self.update_check.pending.as_mut() {
            *asked = true;
        } else {
            self.start_update_check(true);
        }
        self.set_status("Checking for a new version of CtrlGit…");
    }

    fn start_update_check(&mut self, asked: bool) {
        let (tx, rx) = crossbeam_channel::bounded(1);
        let (fetch, repaint) = (self.update_check.fetch, self.repaint.clone());
        let spawned = std::thread::Builder::new()
            .name("ctrlgit-update-check".into())
            .spawn(move || {
                let _ = tx.send(fetch());
                repaint.request_repaint();
            });
        if let Err(error) = spawned {
            if asked {
                self.set_status_named(format!("Could not check for a new version: {error}"));
            }
            return;
        }
        self.update_check.pending = Some((asked, rx));
        self.update_check.next = Some(Instant::now() + ONE_DAY);
        // A failed look counts too: GitHub is asked at most once a day.
        self.config.update_last_check = unix_now();
    }

    fn take_update_answer(&mut self) {
        let Some((asked, rx)) = &self.update_check.pending else {
            return;
        };
        let asked = *asked;
        let answer = match rx.try_recv() {
            Ok(answer) => answer,
            Err(crossbeam_channel::TryRecvError::Empty) => return,
            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                Err("the check stopped before it ended".to_string())
            }
        };
        self.update_check.pending = None;
        match answer {
            Ok(release) => {
                let newer = update_check::is_newer(&release.version, APP_VERSION);
                self.update_check.available = newer.then(|| release.clone());
                if asked {
                    self.set_status(if newer {
                        format!(
                            "CtrlGit {} is available (you have {APP_VERSION}): its page is linked in the status bar",
                            release.version
                        )
                    } else {
                        format!("CtrlGit {APP_VERSION} is the latest version")
                    });
                }
                self.config.update_latest = Some(release);
            }
            Err(error) => {
                if asked {
                    self.set_status_named(format!("Could not check for a new version: {error}"));
                } else {
                    log::info!("The latest release of CtrlGit could not be read: {error}");
                }
            }
        }
        let _ = ctrlgit_core::config::save_config(&self.config);
    }

    /// The release the status bar links to: a newer one, while the setting is on.
    pub(super) fn update_notice(&self) -> Option<&Release> {
        self.update_check
            .available
            .as_ref()
            .filter(|_| self.config.update_check)
    }
}
