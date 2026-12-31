//! Results of reads that cannot change: a commit's details and the diff of a file between two
//! commits named by full object ids. Clicking back to a commit or a file seen before, or one
//! the prefetch already read, then costs nothing.
//!
//! Entries are kept per repository and dropped when its, the user's or the system's git
//! configuration changes (a diff driver, `diff.algorithm`, ...) or another `git` is chosen in
//! Settings, and the least recently used go first once
//! the cache holds [`CAPACITY_BYTES`]. Each entry remembers whether it was read in process or
//! with `git` and is only served in the same mode, so turning in-process reads off (the
//! setting or `CTRLGIT_NO_INPROC`) never shows a result gitoxide produced.

use crate::types::{CommitDetail, FileBlameResult, FileChange};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// Memory the cached results may take in all; diffs dominate.
const CAPACITY_BYTES: usize = 256 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Detail {
        hash: String,
    },
    Diff {
        from: Option<String>,
        to: String,
        path: String,
    },
    /// The Compare tab's diff of `path`, kept apart from [`Key::Diff`] so that leaving the tab
    /// frees it ([`forget_compare_diffs`]).
    CompareDiff {
        from: String,
        to: String,
        path: String,
    },
    /// `git diff --name-status <from> <to>`.
    Files {
        from: String,
        to: String,
    },
    /// Blame of the working-tree file at `path` while `HEAD` is `head` and the file has this
    /// size and modification time.
    Blame {
        path: String,
        /// `-w -M`: whitespace changes and moved lines ignored.
        ignore_whitespace_and_moves: bool,
        head: String,
        file: Option<(u64, SystemTime)>,
    },
    /// Blame of `path` as committed in `commit`, which never changes.
    BlameAt {
        commit: String,
        path: String,
        ignore_whitespace_and_moves: bool,
    },
    /// How far the branches are from their upstreams, all of them ([`Counts`]), in a history cut
    /// this way ([`crate::git::gitdir::cuts_of`]).
    AheadBehind {
        cuts: u64,
    },
}

/// By the commits of a branch and of its upstream: how many the first has that the other has not, and
/// the other way round.
pub(crate) type Counts = HashMap<(gix::ObjectId, gix::ObjectId), (usize, usize)>;

#[derive(Clone)]
enum Value {
    Detail(Box<CommitDetail>),
    Diff(String),
    Blame(Box<FileBlameResult>),
    Files(Vec<FileChange>),
    Counts(Arc<Counts>),
}

struct Entry {
    value: Value,
    bytes: usize,
    used: u64,
}

#[derive(Default)]
struct Repo {
    stamp: crate::git::inproc::ConfigStamp,
    entries: HashMap<Key, Entry>,
}

/// A repository and how its entries were read.
type Shelf = (PathBuf, ReadMode);

#[derive(Default)]
struct Cache {
    repos: HashMap<Shelf, Repo>,
    /// Last use → (shelf, key), oldest first.
    by_use: BTreeMap<u64, (Shelf, Key)>,
    clock: u64,
    bytes: usize,
}

static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();

/// How a read about to start will run: in process or with `git`, and with how many lines of
/// diff context. Taken before the read, so a setting changed while it runs never files its
/// result under the other mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ReadMode {
    in_process: bool,
    context_lines: u32,
    /// [`other_objects_replaced`] so far: a read of the commits as they were before files nothing
    /// under what is read after.
    replaced: u64,
}

static OBJECTS_REPLACED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The objects read in place of others changed (`git replace`), and the repository was let go of.
pub(crate) fn other_objects_replaced() {
    OBJECTS_REPLACED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// The mode reads run in now.
pub(crate) fn read_mode() -> ReadMode {
    ReadMode {
        in_process: crate::git::inproc::enabled(),
        context_lines: crate::ops::diff_context_lines(),
        replaced: OBJECTS_REPLACED.load(std::sync::atomic::Ordering::Relaxed),
    }
}

/// Whether `rev` is a full object id, so that what it names can never change.
pub(crate) fn is_object_id(rev: &str) -> bool {
    matches!(rev.len(), 40 | 64) && rev.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Runs `f` on the shelf of `root` for reads in `mode` (the current one when `None`).
fn with_repo<T>(
    root: &str,
    mode: Option<ReadMode>,
    f: impl FnOnce(&mut Cache, &Shelf) -> T,
) -> Option<T> {
    let mode = mode.unwrap_or_else(read_mode);
    let stamp = crate::git::inproc::config_stamp(Path::new(root));
    let mut cache = CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let key = (PathBuf::from(root), mode);
    let stale = cache
        .repos
        .get(&key)
        .is_some_and(|repo| repo.stamp != stamp);
    if stale {
        cache.forget(&key);
    }
    cache.repos.entry(key.clone()).or_default().stamp = stamp;
    Some(f(&mut cache, &key))
}

impl Cache {
    fn forget(&mut self, root: &Shelf) {
        if let Some(repo) = self.repos.remove(root) {
            for entry in repo.entries.values() {
                self.by_use.remove(&entry.used);
                self.bytes -= entry.bytes;
            }
        }
    }

    fn get(&mut self, root: &Shelf, key: &Key) -> Option<Value> {
        self.clock += 1;
        let now = self.clock;
        let entry = self.repos.get_mut(root)?.entries.get_mut(key)?;
        let used = std::mem::replace(&mut entry.used, now);
        let value = entry.value.clone();
        if let Some(slot) = self.by_use.remove(&used) {
            self.by_use.insert(now, slot);
        }
        Some(value)
    }

    fn put(&mut self, root: &Shelf, key: Key, value: Value, bytes: usize) {
        if bytes > CAPACITY_BYTES / 8 {
            return;
        }
        self.clock += 1;
        let now = self.clock;
        let repo = self.repos.entry(root.clone()).or_default();
        let old = repo.entries.insert(
            key.clone(),
            Entry {
                value,
                bytes,
                used: now,
            },
        );
        if let Some(old) = old {
            self.by_use.remove(&old.used);
            self.bytes -= old.bytes;
        }
        self.by_use.insert(now, (root.clone(), key));
        self.bytes += bytes;
        while self.bytes > CAPACITY_BYTES {
            let Some((_, (root, key))) = self.by_use.pop_first() else {
                break;
            };
            if let Some(entry) = self
                .repos
                .get_mut(&root)
                .and_then(|r| r.entries.remove(&key))
            {
                self.bytes -= entry.bytes;
            }
        }
    }
}

fn detail_bytes(detail: &CommitDetail) -> usize {
    let files: usize = detail
        .files
        .iter()
        .chain(detail.untracked.iter().flat_map(|u| u.files.iter()))
        .map(|f| f.path.len() + f.old_path.as_ref().map_or(0, String::len) + 64)
        .sum();
    256 + detail.body.len() + files
}

/// The cached details of commit `hash`.
pub fn commit_detail(root: &str, hash: &str) -> Option<CommitDetail> {
    if !is_object_id(hash) {
        return None;
    }
    let key = Key::Detail {
        hash: hash.to_ascii_lowercase(),
    };
    match with_repo(root, None, |cache, root| cache.get(root, &key))?? {
        Value::Detail(detail) => Some(*detail),
        _ => None,
    }
}

/// Remembers the details of commit `hash`.
pub(crate) fn put_commit_detail(root: &str, mode: ReadMode, hash: &str, detail: &CommitDetail) {
    if !is_object_id(hash) {
        return;
    }
    let key = Key::Detail {
        hash: hash.to_ascii_lowercase(),
    };
    let bytes = detail_bytes(detail);
    let value = Value::Detail(Box::new(detail.clone()));
    with_repo(root, Some(mode), |cache, root| {
        cache.put(root, key, value, bytes)
    });
}

fn diff_key(from: Option<&str>, to: &str, path: &str) -> Option<Key> {
    if !is_object_id(to) || from.is_some_and(|from| !is_object_id(from)) {
        return None;
    }
    Some(Key::Diff {
        from: from.map(str::to_ascii_lowercase),
        to: to.to_ascii_lowercase(),
        path: path.to_string(),
    })
}

/// The cached diff of `path` between commits `from` (`None` is the empty tree) and `to`.
pub fn file_diff(root: &str, from: Option<&str>, to: &str, path: &str) -> Option<String> {
    let key = diff_key(from, to, path)?;
    match with_repo(root, None, |cache, root| cache.get(root, &key))?? {
        Value::Diff(diff) => Some(diff),
        _ => None,
    }
}

/// Whether the diff of `path` between `from` and `to` is cached, without counting as a use.
pub(crate) fn has_file_diff(root: &str, from: Option<&str>, to: &str, path: &str) -> bool {
    let Some(key) = diff_key(from, to, path) else {
        return false;
    };
    with_repo(root, None, |cache, root| {
        cache
            .repos
            .get(root)
            .is_some_and(|repo| repo.entries.contains_key(&key))
    })
    .unwrap_or(false)
}

/// Remembers the diff of `path` between `from` and `to`.
pub(crate) fn put_file_diff(
    root: &str,
    mode: ReadMode,
    from: Option<&str>,
    to: &str,
    path: &str,
    diff: &str,
) {
    let Some(key) = diff_key(from, to, path) else {
        return;
    };
    let bytes = diff.len() + path.len() + 128;
    let value = Value::Diff(diff.to_string());
    with_repo(root, Some(mode), |cache, root| {
        cache.put(root, key, value, bytes)
    });
}

/// The counts of the last read of the branches ([`put_ahead_behind`]).
pub(crate) fn ahead_behind(root: &str, cuts: u64) -> Arc<Counts> {
    let key = Key::AheadBehind { cuts };
    match with_repo(root, None, |cache, root| cache.get(root, &key)).flatten() {
        Some(Value::Counts(counts)) => counts,
        _ => Arc::default(),
    }
}

/// Remembers how far the branches are from their upstreams: those there are now, and no others.
pub(crate) fn put_ahead_behind(root: &str, mode: ReadMode, cuts: u64, counts: Counts) {
    let bytes = 256 + counts.len() * 96;
    let value = Value::Counts(Arc::new(counts));
    with_repo(root, Some(mode), |cache, root| {
        cache.put(root, Key::AheadBehind { cuts }, value, bytes)
    });
}

fn blame_key(root: &str, path: &str, ignore_whitespace_and_moves: bool) -> Option<Key> {
    let head = crate::git::inproc_state::head_commit(root).ok()??;
    let file = std::fs::symlink_metadata(Path::new(root).join(path))
        .and_then(|m| Ok((m.len(), m.modified()?)))
        .ok();
    Some(Key::Blame {
        path: path.to_string(),
        ignore_whitespace_and_moves,
        head,
        file,
    })
}

/// The cached blame of the working-tree file `path`, if neither `HEAD` nor the file changed
/// since it was read.
pub(crate) fn file_blame(
    root: &str,
    path: &str,
    ignore_whitespace_and_moves: bool,
) -> Option<FileBlameResult> {
    if !crate::git::inproc::enabled() {
        return None;
    }
    let key = blame_key(root, path, ignore_whitespace_and_moves)?;
    match with_repo(root, None, |cache, root| cache.get(root, &key))?? {
        Value::Blame(blame) => Some(*blame),
        _ => None,
    }
}

/// Remembers the blame of the working-tree file `path`. Call it with the `HEAD` and file read
/// before running the blame, so that a change made meanwhile is never hidden.
pub(crate) fn put_file_blame(key: BlameKey, blame: &FileBlameResult) {
    let BlameKey { root, mode, key } = key;
    let bytes =
        blame.content.iter().map(|l| l.len() + 24).sum::<usize>() + blame.lines.len() * 160 + 256;
    let value = Value::Blame(Box::new(blame.clone()));
    with_repo(&root, Some(mode), |cache, root| {
        cache.put(root, key, value, bytes)
    });
}

/// Where a blame about to be read will be cached; see [`put_file_blame`].
pub(crate) struct BlameKey {
    root: String,
    mode: ReadMode,
    key: Key,
}

/// The cache key of the blame of `path` as the repository is now; `None` when it can't be
/// cached (in-process reads off, unborn `HEAD`).
pub(crate) fn blame_cache_key(
    root: &str,
    path: &str,
    ignore_whitespace_and_moves: bool,
) -> Option<BlameKey> {
    if !crate::git::inproc::enabled() {
        return None;
    }
    Some(BlameKey {
        root: root.to_string(),
        mode: read_mode(),
        key: blame_key(root, path, ignore_whitespace_and_moves)?,
    })
}

fn blame_at_key(commit: &str, path: &str, ignore_whitespace_and_moves: bool) -> Option<Key> {
    is_object_id(commit).then(|| Key::BlameAt {
        commit: commit.to_ascii_lowercase(),
        path: path.to_string(),
        ignore_whitespace_and_moves,
    })
}

/// The cached blame of `path` as committed in `commit`.
pub(crate) fn file_blame_at(
    root: &str,
    commit: &str,
    path: &str,
    ignore_whitespace_and_moves: bool,
) -> Option<FileBlameResult> {
    if !crate::git::inproc::enabled() {
        return None;
    }
    let key = blame_at_key(commit, path, ignore_whitespace_and_moves)?;
    match with_repo(root, None, |cache, root| cache.get(root, &key))?? {
        Value::Blame(blame) => Some(*blame),
        _ => None,
    }
}

/// Remembers the blame of `path` as committed in `commit`.
pub(crate) fn put_file_blame_at(
    root: &str,
    mode: ReadMode,
    commit: &str,
    blame: &FileBlameResult,
    ignore_whitespace_and_moves: bool,
) {
    let Some(key) = blame_at_key(commit, &blame.path, ignore_whitespace_and_moves) else {
        return;
    };
    put_file_blame(
        BlameKey {
            root: root.to_string(),
            mode,
            key,
        },
        blame,
    );
}

fn files_key(from: &str, to: &str) -> Option<Key> {
    (is_object_id(from) && is_object_id(to)).then(|| Key::Files {
        from: from.to_ascii_lowercase(),
        to: to.to_ascii_lowercase(),
    })
}

/// The cached files changed between commits `from` and `to`.
pub fn compare_files(root: &str, from: &str, to: &str) -> Option<Vec<FileChange>> {
    let key = files_key(from, to)?;
    match with_repo(root, None, |cache, root| cache.get(root, &key))?? {
        Value::Files(files) => Some(files),
        _ => None,
    }
}

/// Remembers the files changed between commits `from` and `to`.
pub(crate) fn put_compare_files(
    root: &str,
    mode: ReadMode,
    from: &str,
    to: &str,
    files: &[FileChange],
) {
    let Some(key) = files_key(from, to) else {
        return;
    };
    let bytes = 128
        + files
            .iter()
            .map(|f| f.path.len() + f.old_path.as_ref().map_or(0, String::len) + 64)
            .sum::<usize>();
    let value = Value::Files(files.to_vec());
    with_repo(root, Some(mode), |cache, root| {
        cache.put(root, key, value, bytes)
    });
}

fn compare_diff_key(from: &str, to: &str, path: &str) -> Option<Key> {
    (is_object_id(from) && is_object_id(to)).then(|| Key::CompareDiff {
        from: from.to_ascii_lowercase(),
        to: to.to_ascii_lowercase(),
        path: path.to_string(),
    })
}

/// The cached Compare-tab diff of `path` between commits `from` and `to`.
pub(crate) fn compare_file_diff(root: &str, from: &str, to: &str, path: &str) -> Option<String> {
    let key = compare_diff_key(from, to, path)?;
    match with_repo(root, None, |cache, root| cache.get(root, &key))?? {
        Value::Diff(diff) => Some(diff),
        _ => None,
    }
}

/// Drops every read kept for the repository at `root`, in every mode.
pub fn forget_repository(root: &str) {
    let Some(cache) = CACHE.get() else {
        return;
    };
    let mut cache = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let shelves: Vec<Shelf> = cache
        .repos
        .keys()
        .filter(|(path, _)| path == Path::new(root))
        .cloned()
        .collect();
    for shelf in shelves {
        cache.forget(&shelf);
    }
}

/// Drops the Compare tab's diffs of every repository: the tab keeps its own copy of what it
/// shows, so once it is closed these only hold memory.
pub fn forget_compare_diffs() {
    forget_those(|_, key| matches!(key, Key::CompareDiff { .. }));
}

/// The branches of the repository at `root` are counted against their upstreams again.
pub(crate) fn forget_ahead_behind(root: &str) {
    forget_those(|of, key| of == Path::new(root) && matches!(key, Key::AheadBehind { .. }));
}

fn forget_those(those: impl Fn(&Path, &Key) -> bool) {
    let Some(cache) = CACHE.get() else {
        return;
    };
    let mut cache = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let cache = &mut *cache;
    let mut freed = 0;
    for ((root, _), repo) in &mut cache.repos {
        repo.entries.retain(|key, entry| {
            let keep = !those(root, key);
            if !keep {
                cache.by_use.remove(&entry.used);
                freed += entry.bytes;
            }
            keep
        });
    }
    cache.bytes -= freed;
}

/// Remembers the Compare-tab diff of `path` between commits `from` and `to`.
pub(crate) fn put_compare_file_diff(
    root: &str,
    mode: ReadMode,
    from: &str,
    to: &str,
    path: &str,
    diff: &str,
) {
    let Some(key) = compare_diff_key(from, to, path) else {
        return;
    };
    let bytes = diff.len() + path.len() + 128;
    let value = Value::Diff(diff.to_string());
    with_repo(root, Some(mode), |cache, root| {
        cache.put(root, key, value, bytes)
    });
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    use super::*;

    /// A read that began before other objects were read in place of a commit, and ends after, is not
    /// what is read of that commit from then on.
    #[test]
    fn repo_refresh__a_read_begun_before_a_commit_was_replaced_is_not_kept() {
        let root = "/a repository of the test of replaced objects";
        let one = gix::ObjectId::null(gix::hash::Kind::Sha1);
        let counts = || Counts::from([((one, one), (1, 2))]);
        let before = read_mode();
        put_ahead_behind(root, before, 0, counts());
        assert_eq!(*ahead_behind(root, 0), counts());
        forget_repository(root);
        other_objects_replaced();
        put_ahead_behind(root, before, 0, counts());
        assert!(ahead_behind(root, 0).is_empty());
        forget_repository(root);
    }
}
