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
//! (`git::exec::ignore_fsmonitor`), as the in-process reader never does. git's untracked cache
//! (`core.untrackedCache`) does: `git status` reuses a folder's list of untracked files while the
//! folder's stat data is unchanged, and a program that puts a folder's mtime back (robocopy
//! `/DCOPY:T`, an archive, `cp -a`) leaves it listing a file that is gone and hiding the one
//! there (review 2026-11-20, section 1.1). The in-process reader looks at the files. So every
//! read that times both is a *sandwich*, in process → git → in process ([`Pick::Sandwich`]): when
//! the two in-process reads agree nothing changed on disk meanwhile, and a `git status` that
//! differs is wrong. Then git is not used for that repository ([`git_view_out_of_date`]) until
//! two sandwiches in a row find it right again, and the read shown is always the in-process one.
//! git is never used before a sandwich found it right.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// How often the reader not in use is timed again, in reads.
pub const PROBE_EVERY: u32 = 20;
/// How many repositories are remembered; the least recently read is forgotten first.
const REMEMBERED: usize = 32;
/// How many sandwiches in a row must find `git status` right before it is used again.
const AGREEMENTS_TO_TRUST_GIT: u8 = 2;
/// How many entries of each side a disagreement logs.
const LOGGED_ENTRIES: usize = 10;

/// One of the two ways to read the status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    InProcess,
    Git,
}

/// How the next read is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// One read, by this reader.
    Only(Reader),
    /// In process, `git status`, in process again: both timed, and git's output judged against
    /// the files ([`Chooser::judge`]). The second in-process read is the one shown.
    Sandwich,
}

/// What the sandwiches found of `git status` in a repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Verdict {
    /// Not compared yet: git is not used until a sandwich finds it right.
    #[default]
    Unchecked,
    /// The last sandwich found git right.
    Right,
    /// A sandwich found git wrong; `agreed` sandwiches in a row found it right since.
    Wrong { agreed: u8 },
}

/// What one sandwich found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judgement {
    /// The two in-process reads differ: the files changed meanwhile, nothing is learned.
    FilesChanged,
    /// git saw what the files hold.
    Agrees,
    /// The files held still and git saw something else.
    Disagrees,
}

/// The times of a repository's status reads, the choice they make, and what the sandwiches
/// found of `git status`.
#[derive(Debug, Default, Clone)]
pub struct Chooser {
    in_process: Option<Duration>,
    git: Option<Duration>,
    reads: u32,
    verdict: Verdict,
}

impl Chooser {
    /// How the next read is made: in process first, then a sandwich to time git; then the
    /// faster reader, with a sandwich every [`PROBE_EVERY`] reads so a change (the cone, the
    /// antivirus, the repository grown, git's cache going stale) is seen. git reads alone only
    /// once a sandwich found it right, and not while one found it wrong.
    pub fn choose(&mut self) -> Pick {
        let Some(in_process) = self.in_process else {
            return Pick::Only(Reader::InProcess);
        };
        let Some(git) = self.git else {
            return Pick::Sandwich;
        };
        self.reads += 1;
        if self.reads.is_multiple_of(PROBE_EVERY) {
            return Pick::Sandwich;
        }
        if git >= in_process {
            return Pick::Only(Reader::InProcess);
        }
        match self.verdict {
            Verdict::Right => Pick::Only(Reader::Git),
            Verdict::Unchecked => Pick::Sandwich,
            Verdict::Wrong { .. } => Pick::Only(Reader::InProcess),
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

    /// Judges a sandwich: the in-process read before git's, git's, the in-process read after.
    /// git found wrong is not used until [`AGREEMENTS_TO_TRUST_GIT`] sandwiches in a row find it
    /// right; reads that differ from each other say nothing (a build, an editor saving).
    pub fn judge(&mut self, before: &str, git: &str, after: &str) -> Judgement {
        if before != after {
            return Judgement::FilesChanged;
        }
        if git != before {
            self.verdict = Verdict::Wrong { agreed: 0 };
            return Judgement::Disagrees;
        }
        self.verdict = match self.verdict {
            Verdict::Wrong { agreed } if agreed + 1 < AGREEMENTS_TO_TRUST_GIT => {
                Verdict::Wrong { agreed: agreed + 1 }
            }
            _ => Verdict::Right,
        };
        Judgement::Agrees
    }

    /// The in-process reader declined (a layout it doesn't reproduce): git is the only reader,
    /// with nothing to judge it against. Counted as the slower, so it is not tried on every
    /// read, only in the sandwiches.
    pub fn in_process_declined(&mut self) {
        self.record(Reader::InProcess, Duration::from_secs(3600));
        if self.verdict == Verdict::Unchecked {
            self.verdict = Verdict::Right;
        }
    }

    /// The times known, in process and with git.
    pub fn times(&self) -> (Option<Duration>, Option<Duration>) {
        (self.in_process, self.git)
    }

    /// A sandwich found `git status` wrong, and it has not been found right twice since.
    pub fn git_is_wrong(&self) -> bool {
        matches!(self.verdict, Verdict::Wrong { .. })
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

/// How `root`'s next status read is made (a repository with a sparse index).
pub fn next_pick(root: &str) -> Pick {
    with_chooser(root, Chooser::choose)
}

/// Records a read of `root`'s status by `reader` that took `took`.
pub fn record(root: &str, reader: Reader, took: Duration) {
    with_chooser(root, |chooser| chooser.record(reader, took));
}

/// `root`'s in-process read declined: see [`Chooser::in_process_declined`].
pub fn in_process_declined(root: &str) {
    with_chooser(root, Chooser::in_process_declined);
}

/// Judges a sandwich of `root`'s status and logs a disagreement, with what each side listed
/// that the other did not, for a report to git.
pub fn judge(root: &str, before: &str, git: &str, after: &str) -> Judgement {
    let (judgement, was_wrong) = with_chooser(root, |chooser| {
        let was_wrong = chooser.git_is_wrong();
        (chooser.judge(before, git, after), was_wrong)
    });
    match judgement {
        Judgement::Disagrees if !was_wrong => {
            let (ours, gits) = differences(after, git);
            log::warn!(
                "`git status` in {root} disagrees with the files (git's untracked cache or file                  system monitor is out of date): CtrlGit shows the files as they are and stops                  using `git status` there. Only in CtrlGit's read: {ours:?}; only in git's:                  {gits:?}"
            );
        }
        Judgement::Agrees if was_wrong && !git_view_out_of_date(root) => {
            log::info!("`git status` in {root} agrees with the files again: used again");
        }
        _ => {}
    }
    judgement
}

/// The entries of two `git status --porcelain -z` outputs found in only one of them, at most
/// [`LOGGED_ENTRIES`] of each.
fn differences(ours: &str, gits: &str) -> (Vec<String>, Vec<String>) {
    use std::collections::HashSet;
    let entries = |out: &str| -> HashSet<String> {
        out.split('\0')
            .filter(|entry| !entry.is_empty())
            .map(str::to_string)
            .collect()
    };
    let (ours, gits) = (entries(ours), entries(gits));
    let only = |a: &HashSet<String>, b: &HashSet<String>| {
        let mut only: Vec<String> = a.difference(b).cloned().collect();
        only.sort();
        only.truncate(LOGGED_ENTRIES);
        only
    };
    (only(&ours, &gits), only(&gits, &ours))
}

/// Whether a sandwich found `root`'s `git status` wrong and git is not used there: git's
/// untracked cache (or, for git in a terminal, its file system monitor) missed changes. Read by
/// the refresh, never git or the disk.
pub fn git_view_out_of_date(root: &str) -> bool {
    let guard = choosers().lock().unwrap_or_else(|e| e.into_inner());
    guard.0.get(root).is_some_and(Chooser::git_is_wrong)
}

/// The times known for `root`, in process and with git (for the tests and the log).
pub fn times(root: &str) -> (Option<Duration>, Option<Duration>) {
    let guard = choosers().lock().unwrap_or_else(|e| e.into_inner());
    guard.0.get(root).map(Chooser::times).unwrap_or_default()
}

/// Forgets what was timed and judged for `root`, or for every repository (`None`).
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
    const IN_PROCESS: Pick = Pick::Only(Reader::InProcess);
    const GIT: Pick = Pick::Only(Reader::Git);

    /// A chooser that timed both readers in a sandwich that found git right.
    fn timed(in_process: Duration, git: Duration) -> Chooser {
        let mut c = Chooser::default();
        assert_eq!(c.choose(), IN_PROCESS);
        c.record(Reader::InProcess, in_process);
        assert_eq!(c.choose(), Pick::Sandwich, "git is timed in a sandwich");
        c.record(Reader::Git, git);
        assert_eq!(c.judge("a", "a", "a"), Judgement::Agrees);
        c
    }

    #[test]
    fn each_reader_is_timed_once_then_the_faster_one_is_used() {
        let mut c = timed(180 * MS, 60 * MS);
        for _ in 1..PROBE_EVERY {
            assert_eq!(c.choose(), GIT, "git with the sparse index is faster here");
        }
        // Every PROBE_EVERY reads both are timed again, and git judged.
        assert_eq!(c.choose(), Pick::Sandwich);
    }

    #[test]
    fn a_slow_git_keeps_the_in_process_reader_and_is_tried_again_later() {
        // The daemon restarted: git scans everything.
        let mut c = timed(200 * MS, 2600 * MS);
        let picks: Vec<Pick> = (0..PROBE_EVERY).map(|_| c.choose()).collect();
        assert_eq!(
            picks.iter().filter(|p| **p == Pick::Sandwich).count(),
            1,
            "git is tried once every {PROBE_EVERY} reads: {picks:?}"
        );
        assert!(!picks.contains(&GIT), "{picks:?}");
        // Once git is fast again, its probes bring it in.
        for _ in 0..PROBE_EVERY * 20 {
            if c.choose() == Pick::Sandwich {
                c.record(Reader::Git, 50 * MS);
                c.judge("a", "a", "a");
            }
        }
        let picks: Vec<Pick> = (0..10).map(|_| c.choose()).collect();
        assert!(
            picks.iter().filter(|p| **p == GIT).count() >= 9,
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
        assert_eq!(c.choose(), IN_PROCESS);
    }

    #[test]
    fn git_never_reads_alone_before_a_sandwich_found_it_right() {
        let mut c = Chooser::default();
        c.record(Reader::InProcess, 100 * MS);
        c.record(Reader::Git, 10 * MS);
        assert_eq!(c.choose(), Pick::Sandwich);
        assert_eq!(
            c.judge("?? new\0", "?? new\0", "?? new\0"),
            Judgement::Agrees
        );
        assert_eq!(c.choose(), GIT);
    }

    #[test]
    fn a_steady_disagreement_stops_git_until_two_sandwiches_in_a_row_agree() {
        let mut c = timed(100 * MS, 10 * MS);
        let files = "?? dir/new.txt\0";
        let stale = "?? dir/old.txt\0";
        assert_eq!(c.judge(files, stale, files), Judgement::Disagrees);
        assert!(c.git_is_wrong());
        let mut sandwiches = 0;
        for read in 0..PROBE_EVERY * 5 {
            match c.choose() {
                Pick::Only(Reader::Git) => panic!("read {read}: git read alone while wrong"),
                Pick::Sandwich => {
                    sandwiches += 1;
                    // Still stale, and once right, then stale again: the count starts over.
                    let git = if sandwiches == 2 { files } else { stale };
                    c.judge(files, git, files);
                }
                Pick::Only(Reader::InProcess) => {}
            }
        }
        assert_eq!(sandwiches, 5, "one sandwich every {PROBE_EVERY} reads");
        assert!(c.git_is_wrong());

        // Repaired (Refresh Git's View, or git rewrote the cache): one agreement isn't enough.
        let mut agreements = 0;
        while agreements < 2 {
            match c.choose() {
                Pick::Only(Reader::Git) => panic!("git read alone after {agreements} agreement"),
                Pick::Sandwich => {
                    assert_eq!(c.judge(files, files, files), Judgement::Agrees);
                    agreements += 1;
                    assert_eq!(c.git_is_wrong(), agreements < 2);
                }
                Pick::Only(Reader::InProcess) => {}
            }
        }
        assert_eq!(
            c.choose(),
            GIT,
            "two agreements in a row: git is used again"
        );
    }

    #[test]
    fn a_disagreement_while_the_files_change_does_not_count() {
        let mut c = timed(100 * MS, 10 * MS);
        // A build wrote a file between the reads: git saw it, the first read did not.
        assert_eq!(
            c.judge("", "?? out.o\0", "?? out.o\0"),
            Judgement::FilesChanged
        );
        assert!(!c.git_is_wrong());
        assert_eq!(c.choose(), GIT);
        // Nor does it count as an agreement for git found wrong.
        assert_eq!(c.judge("a", "b", "a"), Judgement::Disagrees);
        for _ in 0..4 {
            assert_eq!(c.judge("a", "a", "b"), Judgement::FilesChanged);
            assert!(c.git_is_wrong());
        }
    }

    #[test]
    fn with_the_in_process_reader_declining_git_reads() {
        let mut c = Chooser::default();
        assert_eq!(c.choose(), IN_PROCESS);
        c.in_process_declined();
        assert_eq!(c.choose(), Pick::Sandwich, "git is timed");
        c.in_process_declined();
        c.record(Reader::Git, 50 * MS);
        let picks: Vec<Pick> = (0..PROBE_EVERY).map(|_| c.choose()).collect();
        assert_eq!(
            picks.iter().filter(|p| **p == GIT).count() as u32,
            PROBE_EVERY - 1
        );
    }

    #[test]
    fn a_disagreement_names_what_each_side_listed() {
        let files = " M a.txt\0?? dir/new.txt\0";
        let stale = " M a.txt\0?? dir/old.txt\0";
        assert_eq!(
            differences(files, stale),
            (
                vec!["?? dir/new.txt".to_string()],
                vec!["?? dir/old.txt".to_string()]
            )
        );
    }

    #[test]
    fn repositories_are_remembered_apart_and_within_a_bound() {
        forget(None);
        record("/a", Reader::InProcess, 10 * MS);
        assert_eq!(times("/a"), (Some(10 * MS), None));
        assert_eq!(times("/b"), (None, None));
        for i in 0..REMEMBERED + 5 {
            next_pick(&format!("/repo{i}"));
        }
        assert_eq!(
            times("/a"),
            (None, None),
            "the least recently read is forgotten"
        );
        assert!(choosers().lock().unwrap().0.len() <= REMEMBERED);

        // The verdict is kept per repository, and forgotten with the times.
        record("/a", Reader::InProcess, 10 * MS);
        record("/a", Reader::Git, MS);
        assert_eq!(judge("/a", "x", "y", "x"), Judgement::Disagrees);
        assert!(git_view_out_of_date("/a"));
        assert!(!git_view_out_of_date("/b"));
        forget(Some("/a"));
        assert!(!git_view_out_of_date("/a"));
        forget(None);
    }
}
