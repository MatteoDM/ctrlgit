//! Reads, ahead of the click, what the user is likely to open next — the diffs of the selected
//! commit's files, the details of the commits around it — so that the click finds them cached.
//!
//! One background thread does the work, in process only (never a `git` process), and drops a
//! queue as soon as a newer one arrives: moving the selection makes the old guesses useless.

use crate::types::DiffSource;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};

/// One read to do ahead of time.
#[derive(Debug, Clone)]
pub enum PrefetchTask {
    CommitDetail { hash: String },
    FileDiff { source: DiffSource, path: String },
}

/// A queue of reads for one repository, tagged with the generation it belongs to.
type Job = (u64, String, Vec<PrefetchTask>);

static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Replaces whatever prefetch is queued or running with `tasks`, read in order.
pub fn prefetch(root: &str, tasks: Vec<PrefetchTask>) {
    static WORKER: OnceLock<Option<Mutex<Sender<Job>>>> = OnceLock::new();
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    if tasks.is_empty() || !crate::git::inproc::enabled() {
        return;
    }
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        std::thread::Builder::new()
            .name("ctrlgit-prefetch".into())
            .spawn(move || {
                while let Ok(mut job) = rx.recv() {
                    // Only the newest queue matters.
                    while let Ok(newer) = rx.try_recv() {
                        job = newer;
                    }
                    let (generation, root, tasks) = job;
                    for task in tasks {
                        if GENERATION.load(Ordering::SeqCst) != generation {
                            break;
                        }
                        match task {
                            PrefetchTask::CommitDetail { hash } => {
                                crate::repo::prefetch_commit_detail(&root, &hash)
                            }
                            PrefetchTask::FileDiff { source, path } => {
                                crate::ops::prefetch_file_diff(&root, &source, &path)
                            }
                        }
                    }
                }
            })
            .ok()
            .map(|_| Mutex::new(tx))
    });
    if let Some(Ok(tx)) = worker.as_ref().map(Mutex::lock) {
        let _ = tx.send((generation, root.to_string(), tasks));
    }
}
