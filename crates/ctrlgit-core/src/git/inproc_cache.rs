//! Results of reads that cannot change: a commit's details and the diff of a file between two
//! commits named by full object ids. Clicking back to a commit or a file seen before, or one
//! the prefetch already read, then costs nothing.
//!
//! Entries are kept per repository and dropped when its or the user's git configuration
//! changes (a diff driver, `diff.algorithm`, ...), and the least recently used go first once
//! the cache holds [`CAPACITY_BYTES`].

use crate::types::CommitDetail;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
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
}

#[derive(Clone)]
enum Value {
    Detail(Box<CommitDetail>),
    Diff(String),
}

struct Entry {
    value: Value,
    bytes: usize,
    used: u64,
}

#[derive(Default)]
struct Repo {
    stamp: Vec<Option<SystemTime>>,
    entries: HashMap<Key, Entry>,
}

#[derive(Default)]
struct Cache {
    repos: HashMap<PathBuf, Repo>,
    /// Last use → (repository, key), oldest first.
    by_use: BTreeMap<u64, (PathBuf, Key)>,
    clock: u64,
    bytes: usize,
}

static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();

/// Whether `rev` is a full object id, so that what it names can never change.
pub fn is_object_id(rev: &str) -> bool {
    matches!(rev.len(), 40 | 64) && rev.bytes().all(|b| b.is_ascii_hexdigit())
}

fn with_repo<T>(root: &str, f: impl FnOnce(&mut Cache, &Path) -> T) -> Option<T> {
    let stamp = crate::git::inproc::config_stamp(Path::new(root));
    let mut cache = CACHE.get_or_init(Default::default).lock().ok()?;
    let key = PathBuf::from(root);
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
    fn forget(&mut self, root: &Path) {
        if let Some(repo) = self.repos.remove(root) {
            for entry in repo.entries.values() {
                self.by_use.remove(&entry.used);
                self.bytes -= entry.bytes;
            }
        }
    }

    fn get(&mut self, root: &Path, key: &Key) -> Option<Value> {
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

    fn put(&mut self, root: &Path, key: Key, value: Value, bytes: usize) {
        if bytes > CAPACITY_BYTES / 8 {
            return;
        }
        self.clock += 1;
        let now = self.clock;
        let repo = self.repos.entry(root.to_path_buf()).or_default();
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
        self.by_use.insert(now, (root.to_path_buf(), key));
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
    match with_repo(root, |cache, root| cache.get(root, &key))?? {
        Value::Detail(detail) => Some(*detail),
        Value::Diff(_) => None,
    }
}

/// Remembers the details of commit `hash`.
pub fn put_commit_detail(root: &str, hash: &str, detail: &CommitDetail) {
    if !is_object_id(hash) {
        return;
    }
    let key = Key::Detail {
        hash: hash.to_ascii_lowercase(),
    };
    let bytes = detail_bytes(detail);
    let value = Value::Detail(Box::new(detail.clone()));
    with_repo(root, |cache, root| cache.put(root, key, value, bytes));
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
    match with_repo(root, |cache, root| cache.get(root, &key))?? {
        Value::Diff(diff) => Some(diff),
        Value::Detail(_) => None,
    }
}

/// Whether the diff of `path` between `from` and `to` is cached, without counting as a use.
pub fn has_file_diff(root: &str, from: Option<&str>, to: &str, path: &str) -> bool {
    let Some(key) = diff_key(from, to, path) else {
        return false;
    };
    with_repo(root, |cache, root| {
        cache
            .repos
            .get(root)
            .is_some_and(|repo| repo.entries.contains_key(&key))
    })
    .unwrap_or(false)
}

/// Remembers the diff of `path` between `from` and `to`.
pub fn put_file_diff(root: &str, from: Option<&str>, to: &str, path: &str, diff: &str) {
    let Some(key) = diff_key(from, to, path) else {
        return;
    };
    let bytes = diff.len() + path.len() + 128;
    let value = Value::Diff(diff.to_string());
    with_repo(root, |cache, root| cache.put(root, key, value, bytes));
}
