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
//! files or more, at most [`MAX_SPLITS`] times. A thread per processor walks; on Windows below the
//! normal priority, so that the window, which draws meanwhile, is not kept waiting (with them at
//! the normal priority it stopped up to 28 ms during a refresh, against 10 ms before, on the
//! Windows node; with half as many threads the status was 1.1-1.2 times `git status`).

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

/// Stops the walk if its thread panics, so the others don't wait for it forever.
struct StopOnPanic<'a>(&'a Work);

impl Drop for StopOnPanic<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.fail();
        }
    }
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
    let threads = if split {
        let processors = std::thread::available_parallelism().map_or(1, |n| n.get());
        processors.min(MAX_THREADS)
    } else {
        1
    };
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
                        work.fail();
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
            if let Err(e) = walked {
                work.fail();
                return Err(err(e));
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
                Ok(handle) => handles.push(handle),
                Err(e) => {
                    work.fail();
                    failure = Some(format!("could not start a thread of the walk: {e}"));
                    break;
                }
            }
        }
        let mut all = Vec::new();
        for handle in handles {
            match handle.join() {
                Ok(Ok(entries)) => all.extend(entries),
                Ok(Err(e)) => failure = Some(e),
                Err(_) => {
                    failure = Some("a thread of the walk for untracked files panicked".into())
                }
            }
        }
        match failure {
            Some(e) => Err(e),
            None => Ok(all),
        }
    })
}
