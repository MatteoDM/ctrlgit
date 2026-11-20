//! Who reads the refresh's status in a repository with a sparse index (`index.sparse`): the
//! in-process reader or `git status`.
//!
//! The in-process reader expands the whole index and checks every tracked file's stat data;
//! `git status` reads only the sparse cone, but costs a process (100 ms to 1 s under a corporate
//! antivirus). Neither is always faster, and a fixed threshold can't know the machine, so each
//! repository's reads are timed and the faster one is used, the other timed again every
//! [`PROBE_EVERY`] reads. Without a sparse index the in-process reader is always used.
//!
//! git's file system monitor (`core.fsmonitor`) plays no part: CtrlGit's git never asks it
//! (`git::exec::ignore_fsmonitor`), as the in-process reader never does, so the two readers see
//! the same files, and a change the monitor missed is shown by both (review 2026-11-20, S1).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// How often the reader not in use is timed again, in reads.
pub const PROBE_EVERY: u32 = 20;
/// How many repositories are remembered; the least recently read is forgotten first.
const REMEMBERED: usize = 32;

/// One of the two ways to read the status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    InProcess,
    Git,
}

/// The times of a repository's status reads, and the choice they make.
#[derive(Debug, Default, Clone)]
pub struct Chooser {
    in_process: Option<Duration>,
    git: Option<Duration>,
    reads: u32,
}

impl Chooser {
    /// The reader of the next read: each is timed once (in process first), then the faster one,
    /// with the other timed again every [`PROBE_EVERY`] reads so a change (the cone, the
    /// antivirus, the repository grown) is seen.
    pub fn choose(&mut self) -> Reader {
        let (Some(in_process), Some(git)) = (self.in_process, self.git) else {
            return if self.in_process.is_none() {
                Reader::InProcess
            } else {
                Reader::Git
            };
        };
        self.reads += 1;
        let faster = if git < in_process {
            Reader::Git
        } else {
            Reader::InProcess
        };
        if self.reads.is_multiple_of(PROBE_EVERY) {
            match faster {
                Reader::Git => Reader::InProcess,
                Reader::InProcess => Reader::Git,
            }
        } else {
            faster
        }
    }

    /// Records how long a read by `reader` took: the first time as it is, then averaged with
    /// what was known (a quarter to the new time), so one slow read doesn't flip the choice.
    pub fn record(&mut self, reader: Reader, took: Duration) {
        let slot = match reader {
            Reader::InProcess => &mut self.in_process,
            Reader::Git => &mut self.git,
        };
        *slot = Some(match *slot {
            Some(known) => (known * 3 + took) / 4,
            None => took,
        });
    }

    /// The times known, in process and with git.
    pub fn times(&self) -> (Option<Duration>, Option<Duration>) {
        (self.in_process, self.git)
    }
}

/// The repositories' choosers, with the order they were last read in.
fn choosers() -> &'static Mutex<(HashMap<String, Chooser>, Vec<String>)> {
    static CHOOSERS: OnceLock<Mutex<(HashMap<String, Chooser>, Vec<String>)>> = OnceLock::new();
    CHOOSERS.get_or_init(Default::default)
}

/// `root`'s chooser, made the most recently used; the least recently used is forgotten past
/// [`REMEMBERED`] repositories.
fn with_chooser<T>(root: &str, act: impl FnOnce(&mut Chooser) -> T) -> T {
    let mut guard = choosers().lock().unwrap_or_else(|e| e.into_inner());
    let (map, order) = &mut *guard;
    order.retain(|r| r != root);
    order.push(root.to_string());
    if order.len() > REMEMBERED {
        let oldest = order.remove(0);
        map.remove(&oldest);
    }
    act(map.entry(root.to_string()).or_default())
}

/// The reader of `root`'s next status read (a repository with a sparse index).
pub fn next_reader(root: &str) -> Reader {
    with_chooser(root, Chooser::choose)
}

/// Records a read of `root`'s status by `reader` that took `took`.
pub fn record(root: &str, reader: Reader, took: Duration) {
    with_chooser(root, |chooser| chooser.record(reader, took));
}

/// The times known for `root`, in process and with git (for the tests and the log).
pub fn times(root: &str) -> (Option<Duration>, Option<Duration>) {
    let guard = choosers().lock().unwrap_or_else(|e| e.into_inner());
    guard.0.get(root).map(Chooser::times).unwrap_or_default()
}

/// Forgets what was timed for `root`, or for every repository (`None`).
pub fn forget(root: Option<&str>) {
    let mut guard = choosers().lock().unwrap_or_else(|e| e.into_inner());
    let (map, order) = &mut *guard;
    match root {
        Some(root) => {
            map.remove(root);
            order.retain(|r| r != root);
        }
        None => {
            map.clear();
            order.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn each_reader_is_timed_once_then_the_faster_one_is_used() {
        let mut c = Chooser::default();
        assert_eq!(c.choose(), Reader::InProcess);
        c.record(Reader::InProcess, 180 * MS);
        assert_eq!(c.choose(), Reader::Git);
        c.record(Reader::Git, 60 * MS);
        for _ in 1..PROBE_EVERY {
            assert_eq!(
                c.choose(),
                Reader::Git,
                "git with the sparse index is faster here"
            );
        }
        // Every PROBE_EVERY reads the other one is timed again.
        assert_eq!(c.choose(), Reader::InProcess);
    }

    #[test]
    fn a_slow_git_keeps_the_in_process_reader_and_is_tried_again_later() {
        let mut c = Chooser::default();
        c.choose();
        c.record(Reader::InProcess, 200 * MS);
        c.choose();
        // The daemon restarted: git scans everything.
        c.record(Reader::Git, 2600 * MS);
        let picks: Vec<Reader> = (0..PROBE_EVERY).map(|_| c.choose()).collect();
        assert_eq!(
            picks.iter().filter(|r| **r == Reader::Git).count(),
            1,
            "git is tried once every {PROBE_EVERY} reads: {picks:?}"
        );
        // Once git is fast again, its probes bring it in.
        for _ in 0..PROBE_EVERY * 20 {
            if c.choose() == Reader::Git {
                c.record(Reader::Git, 50 * MS);
            }
        }
        let picks: Vec<Reader> = (0..10).map(|_| c.choose()).collect();
        assert!(
            picks.iter().filter(|r| **r == Reader::Git).count() >= 9,
            "{picks:?}"
        );
    }

    #[test]
    fn one_slow_read_does_not_flip_the_choice() {
        let mut c = Chooser::default();
        c.record(Reader::InProcess, 100 * MS);
        c.record(Reader::Git, 80 * MS);
        c.record(Reader::Git, 200 * MS);
        assert_eq!(c.times().1, Some(110 * MS));
        assert_eq!(c.choose(), Reader::InProcess);
    }

    #[test]
    fn repositories_are_remembered_apart_and_within_a_bound() {
        forget(None);
        record("/a", Reader::InProcess, 10 * MS);
        assert_eq!(times("/a"), (Some(10 * MS), None));
        assert_eq!(times("/b"), (None, None));
        for i in 0..REMEMBERED + 5 {
            next_reader(&format!("/repo{i}"));
        }
        assert_eq!(
            times("/a"),
            (None, None),
            "the least recently read is forgotten"
        );
        assert!(choosers().lock().unwrap().0.len() <= REMEMBERED);
        forget(None);
    }
}
