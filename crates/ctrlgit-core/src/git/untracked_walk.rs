//! The walk for the untracked files of the in-process status, on several threads.
//!
//! gitoxide's walk (`gix_dir::walk`) reads one folder at a time on one thread. On Windows reading
//! a folder is the slow part, even with no antivirus: on 100 000 files in 1 050 folders the
//! listings alone take 122 ms on one thread and 23 ms on twelve, and the walk made the in-process
//! status 1.5-1.7 times `git status`, which reads the folders on several threads
//! (`core.fscache`, `core.preloadIndex`).
//!
//! Here the same walk runs on several threads: each takes a folder from a shared queue and walks
//! it with `gix_dir::walk` from that folder (`explicit_traversal_root`), and while another thread
//! waits for work, hands it the tracked folders it meets instead of entering them. Everything
//! else is gitoxide's: what is untracked, ignored, a nested repository, not a file git tracks. A
//! folder is walked only from a tracked one, so the ignore rules, a nested repository and the
//! folders that walk would collapse are decided as in one walk, and only when no entry is held
//! for collapsing (untracked files listed one by one, ignored ones not at all), which is how the
//! status lists them. Each walk that starts below the root costs a dozen looks at the disk of its
//! own (gitoxide's check for links on its path, whether the working tree is a repository), which an
//! antivirus makes slow: a folder is handed over only when it holds [`MIN_SPLIT_ENTRIES`] tracked
//! files or more, at most [`MAX_SPLITS`] times. An index with no such folder (a small repository,
//! a submodule of a few files) is walked on the status's own thread: a thread per processor for
//! each of 60 small submodules took the refresh from about 500 threads to 700 (the targeted
//! review of 0.32, minor 15).
//!
//! A thread per processor walks, at the normal priority. That costs the window a few
//! milliseconds: on the Windows node, during the refresh of 100 000 files, it stopped up to 14 ms
//! against 10 ms with gitoxide's one thread. Below the normal priority it stopped 7-12 ms, but
//! the status, whose comparison of the tracked files then got the processors first, took up to
//! 1.23 times `git status`, over the 1.2 of criterion 3; with half as many threads 1.12 times.
//! Matteo kept the normal priority (12/12/2026); what is left is in `docs/ROADMAP.md`, "Durante un
//! refresh di 100 000 file la finestra si ferma un po' di più su Windows".

use gix::bstr::{BString, ByteSlice};
use gix::dir::{Entry, EntryRef, entry, walk};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};

use super::inproc::{InprocResult, err};

/// At most this many walks start below the root of the working tree.
const MAX_SPLITS: usize = 256;
/// A folder with fewer tracked files than this is walked by the thread that meets it.
const MIN_SPLIT_ENTRIES: usize = 64;
/// At most this many threads walk.
const MAX_THREADS: usize = 16;

/// The folders still to walk, shared by the threads.
struct Work {
    queue: Mutex<Queue>,
    wakeup: Condvar,
    threads: usize,
    /// Threads waiting for a folder, and folders queued: read without the lock, to decide
    /// cheaply whether to hand a folder over.
    idle: AtomicUsize,
    queued: AtomicUsize,
    splits: AtomicUsize,
    failed: AtomicBool,
    /// Why the walk stopped: the first failure, not the "Interrupted" of the walks it stopped.
    cause: Mutex<Option<String>>,
}

#[derive(Default)]
struct Queue {
    folders: Vec<BString>,
    idle: usize,
    done: bool,
}

impl Work {
    /// The next folder to walk, or `None` once every thread is waiting and nothing is queued.
    fn next(&self) -> Option<BString> {
        let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if self.failed.load(Ordering::Relaxed) {
                return None;
            }
            if let Some(folder) = queue.folders.pop() {
                self.queued.store(queue.folders.len(), Ordering::Relaxed);
                return Some(folder);
            }
            if queue.done {
                return None;
            }
            queue.idle += 1;
            if queue.idle == self.threads {
                queue.done = true;
                self.wakeup.notify_all();
                return None;
            }
            self.idle.store(queue.idle, Ordering::Relaxed);
            queue = self.wakeup.wait(queue).unwrap_or_else(|e| e.into_inner());
            queue.idle -= 1;
            self.idle.store(queue.idle, Ordering::Relaxed);
        }
    }

    /// Whether a thread waits for a folder no one has queued yet, and a walk may still start.
    fn wants(&self) -> bool {
        self.idle.load(Ordering::Relaxed) > self.queued.load(Ordering::Relaxed)
            && self.splits.load(Ordering::Relaxed) < MAX_SPLITS
    }

    /// Stops the walk because of `cause`, kept unless another failure came first (the walks it
    /// stops end with an "Interrupted" of their own).
    fn fail_with(&self, cause: String) {
        self.cause
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert(cause);
        self.fail();
    }

    /// The first failure the walk stopped for.
    fn cause(&self) -> Option<String> {
        self.cause.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Stops the walk: the threads waiting for a folder return, the others at their next one.
    fn fail(&self) {
        self.failed.store(true, Ordering::Relaxed);
        let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        queue.done = true;
        self.wakeup.notify_all();
    }

    fn give(&self, folder: BString) {
        self.splits.fetch_add(1, Ordering::Relaxed);
        let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        queue.folders.push(folder);
        self.queued.store(queue.folders.len(), Ordering::Relaxed);
        self.wakeup.notify_one();
    }
}

/// What the walk fails with when one of its threads panics.
const PANICKED: &str = "a thread of the walk for untracked files panicked";

/// Stops the walk if its thread panics, so the others don't wait for it forever, and names the
/// panic as its cause, rather than the "Interrupted" of the walks it stops.
struct StopOnPanic<'a>(&'a Work);

impl Drop for StopOnPanic<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.fail_with(PANICKED.into());
        }
    }
}

/// An untracked file of this name makes the walk's thread panic: the tests' way to a panic in
/// gitoxide.
#[cfg(test)]
const PANIC_ON: &str = "panic-in-the-walk-for-the-test";

#[cfg(test)]
thread_local! {
    /// The walk's threads started by this thread (each walk starts its threads from the thread
    /// that asks for it).
    static THREADS_STARTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What one thread's walks emit, as gitoxide's status collects it.
struct Collect<'a> {
    work: &'a Work,
    index: &'a gix::index::State,
    /// The folder this walk started from, never handed over.
    root: BString,
    split: bool,
    entries: Vec<Entry>,
}

impl Collect<'_> {
    /// Whether the tracked folder `folder` holds [`MIN_SPLIT_ENTRIES`] index entries or more (a
    /// binary search of the sorted index).
    fn big_enough(&self, folder: &gix::bstr::BStr) -> bool {
        let mut prefix = folder.to_owned();
        prefix.push(b'/');
        self.index
            .prefixed_entries_range(prefix.as_bstr())
            .is_some_and(|range| range.len() >= MIN_SPLIT_ENTRIES)
    }
}

impl walk::Delegate for Collect<'_> {
    fn emit(&mut self, entry: EntryRef<'_>, _collapsed: Option<entry::Status>) -> walk::Action {
        // As gitoxide's status: an untracked entry git can't track (a socket, a fifo) is not one.
        #[cfg(test)]
        assert!(
            !entry.rela_path.ends_with(PANIC_ON.as_bytes()),
            "the test's panic"
        );
        if entry.disk_kind != Some(entry::Kind::Untrackable) {
            self.entries.push(entry.to_owned());
        }
        std::ops::ControlFlow::Continue(())
    }

    fn can_recurse(
        &mut self,
        entry: EntryRef<'_>,
        for_deletion: Option<walk::ForDeletionMode>,
        worktree_root_is_repository: bool,
    ) -> bool {
        let recurse = entry.status.can_recurse(
            entry.disk_kind,
            entry.pathspec_match,
            for_deletion,
            worktree_root_is_repository,
        );
        if recurse
            && self.split
            && entry.status == entry::Status::Tracked
            && entry.disk_kind == Some(entry::Kind::Directory)
            && entry.index_kind == Some(entry::Kind::Directory)
            && entry.property.is_none()
            && entry.rela_path.as_ref() != self.root.as_bstr()
            && self.work.wants()
            && self.big_enough(entry.rela_path.as_ref())
        {
            // Not entered here: a tracked folder is passed over without being emitted.
            self.work.give(entry.rela_path.as_ref().to_owned());
            return false;
        }
        recurse
    }
}

/// Whether `index` has a folder [`Collect`] would hand over: one with [`MIN_SPLIT_ENTRIES`]
/// tracked files or more. The index is sorted, so a folder's files are one run of it, and such a
/// folder is where two entries that far apart share a folder (stopping at the first).
fn has_folder_to_hand_over(index: &gix::index::State) -> bool {
    let entries = index.entries();
    let span = MIN_SPLIT_ENTRIES - 1;
    (span..entries.len()).any(|last| {
        let first = entries[last - span].path(index);
        let last = entries[last].path(index);
        let shared = first
            .iter()
            .zip(last.iter())
            .take_while(|(a, b)| a == b)
            .count();
        first[..shared].contains(&b'/')
    })
}

/// How many threads walk `index`: one when nothing would be handed over (`split` off, or no
/// folder big enough), else one per processor, at most [`MAX_THREADS`].
fn walk_threads(index: &gix::index::State, split: bool) -> usize {
    if split && has_folder_to_hand_over(index) {
        let processors = std::thread::available_parallelism().map_or(1, |n| n.get());
        processors.min(MAX_THREADS)
    } else {
        1
    }
}

/// The entries gitoxide's walk emits for the status of the working tree of `repo` against
/// `index`, with `options` (the status's own), walked on several threads. In no order.
pub(crate) fn untracked_entries(
    repo: &gix::Repository,
    index: &gix::index::State,
    options: gix::dirwalk::Options,
) -> InprocResult<Vec<Entry>> {
    let workdir = repo.workdir().ok_or("no working tree")?;
    let opts = walk::Options::from(options);
    // Handing folders over changes nothing only when the walk holds nothing back.
    let split = !opts.emit_tracked
        && opts.for_deletion.is_none()
        && opts.emit_untracked != walk::EmissionMode::CollapseDirectory
        && opts.emit_ignored != Some(walk::EmissionMode::CollapseDirectory);
    let threads = walk_threads(index, split);
    let git_dir_realpath = gix::path::realpath_opts(
        repo.git_dir(),
        repo.current_dir(),
        gix::path::realpath::MAX_SYMLINKS,
    )
    .map_err(err)?;
    let current_dir = repo.current_dir().to_owned();
    let ignore_case = repo.filesystem_options().map_err(err)?.ignore_case;
    let accelerate_lookup = ignore_case.then(|| index.prepare_icase_backing());
    let excludes = repo
        .excludes(
            index,
            None,
            gix::worktree::stack::state::ignore::Source::WorktreeThenIdMappingIfNotSkipped,
        )
        .map_err(err)?
        .detach();
    let pathspec = repo
        .pathspec(
            // As `repo.dirwalk_options()` makes them: with no patterns, every path matches.
            false,
            None::<&str>,
            true,
            index,
            gix::worktree::stack::state::attributes::Source::WorktreeThenIdMapping,
        )
        .map_err(err)?
        .into_parts()
        .0;
    let shared = repo.clone().into_sync();
    let work = Work {
        queue: Mutex::new(Queue {
            folders: vec![BString::default()],
            ..Queue::default()
        }),
        wakeup: Condvar::new(),
        threads,
        idle: AtomicUsize::new(0),
        queued: AtomicUsize::new(1),
        splits: AtomicUsize::new(0),
        failed: AtomicBool::new(false),
        cause: Mutex::new(None),
    };
    let one_thread = |work: &Work| -> InprocResult<Vec<Entry>> {
        let _stop_on_panic = StopOnPanic(work);
        let repo = shared.to_thread_local();
        let mut excludes = excludes.clone();
        let mut pathspec = pathspec.clone();
        let mut entries = Vec::new();
        while let Some(folder) = work.next() {
            let root = if folder.is_empty() {
                workdir.to_owned()
            } else {
                // Native separators: past 260 characters Windows takes the path verbatim (`\\?\`),
                // where `/` is no separator.
                match gix::path::to_native_path_on_windows(folder.as_bstr()) {
                    Ok(path) => workdir.join(path),
                    Err(e) => {
                        work.fail_with(err(&e));
                        return Err(err(e));
                    }
                }
            };
            let mut collect = Collect {
                work,
                index,
                root: folder,
                split,
                entries: std::mem::take(&mut entries),
            };
            let walked = gix::dir::walk(
                workdir,
                walk::Context {
                    // Another thread failed: the status goes to git, nothing more to walk.
                    should_interrupt: Some(&work.failed),
                    git_dir_realpath: &git_dir_realpath,
                    current_dir: &current_dir,
                    index,
                    ignore_case_index_lookup: accelerate_lookup.as_ref(),
                    pathspec: &mut pathspec,
                    // Only asked for patterns with attributes, and there are none.
                    pathspec_attributes: &mut |_, _, _, _| false,
                    excludes: Some(&mut excludes),
                    objects: &repo.objects,
                    explicit_traversal_root: Some(&root),
                },
                opts,
                &mut collect,
            );
            entries = collect.entries;
            // Since gix-dir 0.33 a folder that can't be read is passed over and counted, as git
            // passes over it (with a warning on its error output) and lists the rest: the list
            // is git's (Matteo, 22/12/2026: no longer sent to git, as it was with gix-dir 0.32).
            let walked = match walked {
                Ok((outcome, _)) => {
                    if outcome.read_dir_errors > 0 {
                        log::debug!(
                            "the walk for untracked files passed over {} folders under {:?} it could not read, as git does",
                            outcome.read_dir_errors,
                            root.display()
                        );
                    }
                    Ok(())
                }
                Err(e) => Err(err(e)),
            };
            if let Err(e) = walked {
                work.fail_with(e.clone());
                return Err(e);
            }
        }
        Ok(entries)
    };
    if threads == 1 {
        return one_thread(&work);
    }
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        let mut failure = None;
        for _ in 0..threads {
            // A thread the system refuses stops the walk (the status goes to git): the others
            // would wait for it forever.
            match std::thread::Builder::new()
                .name("ctrlgit-untracked-walk".into())
                .spawn_scoped(scope, || one_thread(&work))
            {
                Ok(handle) => {
                    #[cfg(test)]
                    THREADS_STARTED.with(|started| started.set(started.get() + 1));
                    handles.push(handle);
                }
                Err(e) => {
                    work.fail_with(format!("could not start a thread of the walk: {e}"));
                    break;
                }
            }
        }
        let mut all = Vec::new();
        for handle in handles {
            match handle.join() {
                Ok(Ok(entries)) => all.extend(entries),
                Ok(Err(e)) => failure = Some(e),
                Err(_) => failure = Some(PANICKED.into()),
            }
        }
        // The failure that stopped the walk, named in the log of the fallback to git, rather than
        // the "Interrupted" of a thread it stopped (the targeted review of 0.32, minor 17).
        match work.cause().or(failure) {
            Some(e) => Err(e),
            None => Ok(all),
        }
    })
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;

    /// A repository under the system's temporary folder with `files` committed, opened by gix.
    fn repo_with(name: &str, files: &[String]) -> (std::path::PathBuf, gix::Repository) {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_untracked_walk_{name}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the repository's folder");
        crate::git::exec::git_exec(&dir, &["init", "-q"]).expect("git init");
        for file in files {
            let path = dir.join(file);
            std::fs::create_dir_all(path.parent().expect("a parent")).expect("its folder");
            std::fs::write(&path, "t\n").expect("a file");
        }
        crate::git::exec::git_exec(&dir, &["add", "-A"]).expect("git add");
        let repo = gix::open(&dir).expect("gix opens it");
        (dir, repo)
    }

    fn names(folder: &str, count: usize) -> Vec<String> {
        (0..count).map(|n| format!("{folder}f{n}.txt")).collect()
    }

    /// The targeted review of 0.32, minor 15: a status of a small index (a submodule of a few
    /// files, 60 of them in a refresh) starts no thread to walk for untracked files; one with a
    /// folder of [`MIN_SPLIT_ENTRIES`] tracked files does.
    #[test]
    fn repo_refresh__a_small_index_starts_no_thread_to_walk_for_untracked_files() {
        let processors = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(MAX_THREADS);
        let cases = [
            ("ten", names("", 10), 1),
            // Many files, none in a folder of 64: the root is never handed over.
            ("flat", names("", 200), 1),
            ("folders", [names("a/", 63), names("b/", 63)].concat(), 1),
            (
                "one_folder",
                [names("", 5), names("a/b/", 64)].concat(),
                processors,
            ),
        ];
        for (name, files, threads) in cases {
            let (dir, repo) = repo_with(name, &files);
            let index = repo.index_or_empty().expect("its index");
            let options = repo
                .dirwalk_options()
                .expect("the options")
                .emit_untracked(gix::dir::walk::EmissionMode::Matching);
            THREADS_STARTED.with(|started| started.set(0));
            untracked_entries(&repo, &index, options).expect("the walk");
            // One thread walks on the caller's own: none is started for it.
            let started = THREADS_STARTED.with(|started| started.get());
            assert_eq!(started, if threads == 1 { 0 } else { threads }, "{name}");
            assert_eq!(walk_threads(&index, false), 1, "{name}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// The targeted review of 0.32, minor 17: the walks a failure stops end with an
    /// "Interrupted" of their own; the walk's error is the failure.
    #[test]
    fn repo_refresh__the_walk_says_the_failure_it_stopped_for() {
        let work = Work {
            queue: Mutex::new(Queue::default()),
            wakeup: Condvar::new(),
            threads: 2,
            idle: AtomicUsize::new(0),
            queued: AtomicUsize::new(0),
            splits: AtomicUsize::new(0),
            failed: AtomicBool::new(false),
            cause: Mutex::new(None),
        };
        work.fail_with("Failed to open the file at \"big/.gitignore\"".to_string());
        work.fail_with("Interrupted".to_string());
        assert_eq!(
            work.cause().as_deref(),
            Some("Failed to open the file at \"big/.gitignore\"")
        );
    }

    /// The real walk with a folder that can't be read, among folders big enough to be walked on
    /// several threads: it is passed over, as git passes over it, and the walk lists the rest,
    /// the same each time.
    #[cfg(unix)]
    #[test]
    fn repo_refresh__an_unreadable_folder_is_passed_over_as_git_passes_it() {
        use std::os::unix::fs::PermissionsExt;
        let files: Vec<String> = (0..16).flat_map(|n| names(&format!("d{n}/"), 80)).collect();
        let (dir, repo) = repo_with("unreadable", &files);
        let locked = dir.join("d7/locked");
        std::fs::create_dir_all(locked.join("inner")).expect("the folder");
        std::fs::write(locked.join("inner/hidden.txt"), "x").expect("a file in it");
        std::fs::write(dir.join("d7/seen.txt"), "x").expect("a file beside it");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000))
            .expect("unreadable");
        let readable = std::fs::read_dir(&locked).is_ok();
        let index = repo.index_or_empty().expect("its index");
        let options = repo
            .dirwalk_options()
            .expect("the options")
            .emit_untracked(gix::dir::walk::EmissionMode::Matching);
        let outcomes: Vec<_> = (0..20)
            .map(|_| {
                untracked_entries(&repo, &index, options).map(|entries| {
                    let mut paths: Vec<String> =
                        entries.iter().map(|e| e.rela_path.to_string()).collect();
                    paths.sort();
                    paths
                })
            })
            .collect();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755))
            .expect("readable again");
        let _ = std::fs::remove_dir_all(&dir);
        if readable {
            // Run as root: every folder can be read.
            return;
        }
        for outcome in outcomes {
            let paths = outcome.expect("an unreadable folder is passed over");
            assert_eq!(paths, ["d7/seen.txt"]);
        }
    }

    #[test]
    fn repo_refresh__a_panic_in_the_walk_is_named_by_the_walk() {
        let files: Vec<String> = (0..16).flat_map(|n| names(&format!("d{n}/"), 80)).collect();
        let (dir, repo) = repo_with("panic", &files);
        std::fs::write(dir.join("d7").join(PANIC_ON), "x").expect("the file");
        let index = repo.index_or_empty().expect("its index");
        let options = repo
            .dirwalk_options()
            .expect("the options")
            .emit_untracked(gix::dir::walk::EmissionMode::Matching);
        let outcomes: Vec<_> = (0..20)
            .map(|_| untracked_entries(&repo, &index, options).map(|e| e.len()))
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        for outcome in outcomes {
            assert_eq!(outcome, Err(PANICKED.to_string()));
        }
    }
}
