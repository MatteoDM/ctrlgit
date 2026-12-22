//! Who writes to a repository, and when: one write at a time per repository, whatever starts it.
//!
//! The local jobs (stage, commit, checkout, the dialogs' jobs) run in click order on a worker of
//! their repository; the Git actions (pull, push, fetch...) and the background fetch on threads of
//! their own. All of them take the repository's write lock first, so two git commands that write
//! never run at the same time in one repository: the second used to fail on `index.lock` (and
//! CtrlGit then offered to delete the lock of the git still running). Other repositories go on.
//!
//! Every write runs inside [`ctrlgit_core::git::exec::cancellable`] with its repository's cancel
//! flag: Cancel stops the git running there and fails what is queued after it.

use super::{LocalJob, LocalJobResult};
use crate::app::JobFollowUp;
use crossbeam_channel::Sender;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// A repository's write lock; held while one of its writes runs.
pub(super) type WriteLock = Arc<Mutex<()>>;

type Job = (LocalJob, Option<JobFollowUp>, Arc<AtomicBool>);

/// The write locks of every repository, shared with the threads that write.
#[derive(Clone, Default)]
pub(super) struct WriteLocks(Arc<Mutex<HashMap<String, WriteLock>>>);

impl WriteLocks {
    /// The lock of the repository at `root`.
    pub(super) fn of(&self, root: &str) -> WriteLock {
        let mut locks = self.0.lock().unwrap_or_else(|e| e.into_inner());
        locks.entry(root.to_string()).or_default().clone()
    }
}

/// Holds `lock` (a panic of an earlier holder leaves nothing half-done in it: it guards no data).
pub(super) fn hold(lock: &Mutex<()>) -> MutexGuard<'_, ()> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `f`, turning a panic into an error, so the thread still reports how its work ended: a
/// lost answer would leave the app waiting for it (refreshing, an operation running) forever.
/// The panic itself is still recorded in the crash log by the hook `main` sets.
pub fn run_caught<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|panic| {
        let what = panic
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown error".to_string());
        format!("CtrlGit hit an internal error ({what}); details are in ctrlgit_crash.log")
    })
}

/// The local job workers, the cancel flags and the write locks of the open repositories.
pub(super) struct RepoWork {
    workers: HashMap<String, Sender<Job>>,
    cancels: HashMap<String, Arc<AtomicBool>>,
    pub(super) locks: WriteLocks,
    results: Sender<LocalJobResult>,
    repaint: egui::Context,
    /// The labels of the local jobs queued and not answered yet, in order, by repository.
    queued: Vec<(String, String)>,
}

impl RepoWork {
    pub(super) fn new(results: Sender<LocalJobResult>, repaint: egui::Context) -> Self {
        Self {
            workers: HashMap::new(),
            cancels: HashMap::new(),
            locks: WriteLocks::default(),
            results,
            repaint,
            queued: Vec::new(),
        }
    }

    /// The flag the writes started now in `root` stop at.
    pub(super) fn cancel_flag(&mut self, root: &str) -> Arc<AtomicBool> {
        self.cancels.entry(root.to_string()).or_default().clone()
    }

    /// Stops what runs in `root` and fails what waits there; writes started later run.
    pub(super) fn cancel(&mut self, root: &str) {
        if let Some(flag) = self.cancels.remove(root) {
            flag.store(true, Ordering::Relaxed);
        }
    }

    /// Queues `job` on `root`'s worker, after the jobs already queued there. `false` when no
    /// worker could be started.
    pub(super) fn queue(
        &mut self,
        root: &str,
        label: &str,
        job: LocalJob,
        follow_up: Option<JobFollowUp>,
    ) -> bool {
        let cancel = self.cancel_flag(root);
        let mut job = Some((job, follow_up, cancel));
        if let Some(worker) = self.workers.get(root) {
            match worker.send(job.take().expect("not sent yet")) {
                Ok(()) => {}
                Err(returned) => {
                    // Its thread is gone: start another.
                    self.workers.remove(root);
                    job = Some(returned.into_inner());
                }
            }
        }
        if let Some(job) = job {
            let Some(worker) = self.start_worker(root) else {
                return false;
            };
            if worker.send(job).is_err() {
                return false;
            }
            self.workers.insert(root.to_string(), worker);
        }
        self.queued.push((root.to_string(), label.to_string()));
        true
    }

    /// The repositories with a job queued or running, one time for each job.
    pub(super) fn busy_roots(&self) -> impl Iterator<Item = &str> {
        self.queued.iter().map(|(root, _)| root.as_str())
    }

    fn start_worker(&self, root: &str) -> Option<Sender<Job>> {
        let (tx, rx) = crossbeam_channel::unbounded::<Job>();
        let (root, lock, results, repaint) = (
            root.to_string(),
            self.locks.of(root),
            self.results.clone(),
            self.repaint.clone(),
        );
        std::thread::Builder::new()
            .name("ctrlgit-local-git".into())
            .spawn(move || {
                for (job, follow_up, cancel) in rx {
                    let result = {
                        let _writing = hold(&lock);
                        run_caught(|| ctrlgit_core::git::exec::cancellable(cancel, || job(&root)))
                            .and_then(|result| result)
                    };
                    let conflicts = super::conflicts_after(&root, &result);
                    if results
                        .send((root.clone(), result, follow_up, conflicts))
                        .is_err()
                    {
                        break;
                    }
                    repaint.request_repaint();
                }
            })
            .ok()
            .map(|_| tx)
    }

    /// One job of `root` answered: the oldest queued there. Returns its label.
    pub(super) fn answered(&mut self, root: &str) -> Option<String> {
        let at = self.queued.iter().position(|(queued, _)| queued == root)?;
        Some(self.queued.remove(at).1)
    }

    /// How many local jobs of `root` wait or run.
    pub(super) fn pending_in(&self, root: &str) -> usize {
        self.queued
            .iter()
            .filter(|(queued, _)| queued == root)
            .count()
    }

    /// The label of the local job running in `root`, if one is.
    pub(super) fn running_in(&self, root: &str) -> Option<&str> {
        self.queued
            .iter()
            .find(|(queued, _)| queued == root)
            .map(|(_, label)| label.as_str())
    }

    /// The repository is closed: its worker ends once its queue is done.
    pub(super) fn forget(&mut self, root: &str) {
        self.workers.remove(root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_panic_becomes_an_error_naming_it() {
        let caught = run_caught(|| -> u32 { panic!("boom {}", 7) });
        let error = caught.unwrap_err();
        assert!(error.contains("boom 7"), "{error}");
        assert!(error.contains("ctrlgit_crash.log"), "{error}");
        assert_eq!(run_caught(|| 3), Ok(3));
    }

    #[test]
    fn a_job_after_a_panicking_one_still_runs_and_cancel_fails_the_queued_ones() {
        let (results, answers) = crossbeam_channel::unbounded();
        let mut work = RepoWork::new(results, egui::Context::default());
        let root = std::env::temp_dir().to_string_lossy().to_string();
        assert!(work.queue(&root, "a", Box::new(|_| panic!("bug")), None));
        assert!(work.queue(&root, "b", Box::new(|_| Ok("ran".into())), None));
        let first = answers.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(first.1.unwrap_err().contains("bug"));
        let second = answers.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(second.1, Ok("ran".to_string()));
        work.answered(&root);
        work.answered(&root);
        assert_eq!(work.pending_in(&root), 0);

        // A job queued before Cancel stops at its next git command; one queued after runs.
        let lock = work.locks.of(&root);
        let writing = hold(&lock);
        assert!(work.queue(
            &root,
            "c",
            Box::new(|root| {
                ctrlgit_core::git_exec(root, &["--version"]).map_err(|e| e.to_string())
            }),
            None,
        ));
        work.cancel(&root);
        assert!(work.queue(
            &root,
            "d",
            Box::new(|root| {
                ctrlgit_core::git_exec(root, &["--version"]).map_err(|e| e.to_string())
            }),
            None,
        ));
        assert_eq!(work.running_in(&root), Some("c"));
        drop(writing);
        let cancelled = answers.recv_timeout(Duration::from_secs(10)).unwrap();
        let error = cancelled.1.unwrap_err();
        assert!(ctrlgit_core::git::exec::is_cancelled(&error), "{error}");
        let after = answers.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(after.1.is_ok(), "{:?}", after.1);
    }
}
