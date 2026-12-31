//! In-process reads of commits, trees and blobs with gitoxide (`gix`).
//!
//! Every `git` process costs its startup, and on Windows machines whose antivirus inspects each
//! process start that is about a second per command, whatever the command does. The reads
//! behind a click (selecting a commit, opening a file's diff) run here instead, with output
//! shaped exactly like the `git` commands they replace so callers and parsers don't change.
//!
//! Every function returns an error rather than guess when it meets something it doesn't
//! reproduce faithfully (a `patience` diff algorithm, an external diff driver, a non-UTF-8
//! commit encoding, ...): callers then fall back to the `git` command. Setting
//! `CTRLGIT_NO_INPROC=1` forces that fallback everywhere.

use crate::types::{CommitDetail, FileChange, UntrackedFiles};
use gix::bstr::{BStr, ByteSlice};
use gix::diff::blob::unified_diff::{ConsumeHunk, ContextSize, DiffLineKind, HunkHeader};
use gix::diff::blob::{Diff, UnifiedDiff, platform::prepare_diff::Operation};
use gix::objs::tree::{EntryKind, EntryMode};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

pub(crate) type InprocResult<T> = Result<T, String>;

pub(crate) fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

static IN_PROCESS: AtomicBool = AtomicBool::new(true);

/// Turns in-process reads on or off (the `ctrlgit.git.inProcessReads` setting).
pub fn set_enabled(enabled: bool) {
    IN_PROCESS.store(enabled, Ordering::Relaxed);
}

/// Whether reads run in process: the setting, unless `CTRLGIT_NO_INPROC` is set, which sends
/// every read through `git` like before.
pub fn enabled() -> bool {
    static NO_INPROC_ENV: OnceLock<bool> = OnceLock::new();
    let env_off = *NO_INPROC_ENV.get_or_init(|| {
        std::env::var_os("CTRLGIT_NO_INPROC").is_some_and(|v| !v.is_empty() && v != "0")
    });
    !env_off && IN_PROCESS.load(Ordering::Relaxed)
}

/// Declines with in-process reads off. Every read starts with it ([`open`] calls it), so a
/// caller that forgets to check [`enabled`] still gets an error and runs `git`.
pub(crate) fn require_enabled() -> InprocResult<()> {
    if enabled() {
        Ok(())
    } else {
        Err("in-process reads are off".into())
    }
}

/// Memory one repository handle may use for delta bases it has already resolved. Without it,
/// every object read from a pack re-inflates its whole delta chain, which in large, densely
/// packed repositories is most of the time spent selecting a commit or opening a diff.
const PACK_CACHE_BYTES: usize = 64 * 1024 * 1024;
/// Memory one repository handle may use for fully decoded objects (trees and blobs that the
/// next click reads again).
const OBJECT_CACHE_BYTES: usize = 32 * 1024 * 1024;
/// Idle handles kept per repository: enough for the reads that run at the same time (a click,
/// the prefetch and a refresh) to each find a warm one.
const IDLE_HANDLES: usize = 3;

struct Pooled {
    stamp: ConfigStamp,
    shared: gix::ThreadSafeRepository,
    idle: Vec<gix::Repository>,
    /// The system configuration files it read (see [`system_config_files`]).
    system_files: BTreeSet<PathBuf>,
    /// What only git reads of this repository, and why ([`only_git_reads`]).
    only_git: Option<(OnlyGit, &'static str)>,
    index_seen: std::sync::Arc<Mutex<IndexSeen>>,
}

static REPOS: OnceLock<Mutex<HashMap<PathBuf, Pooled>>> = OnceLock::new();

/// A repository handle borrowed from the pool [`open`] keeps; dropping it returns the handle,
/// caches and all, for the next read.
pub(crate) struct Repo {
    repo: Option<gix::Repository>,
    key: PathBuf,
    stamp: ConfigStamp,
    index_seen: std::sync::Arc<Mutex<IndexSeen>>,
}

impl std::ops::Deref for Repo {
    type Target = gix::Repository;
    fn deref(&self) -> &gix::Repository {
        self.repo.as_ref().expect("handle present until drop")
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let Some(repo) = self.repo.take() else {
            return;
        };
        let Some(repos) = REPOS.get() else {
            return;
        };
        let mut repos = repos
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(pooled) = repos.get_mut(&self.key)
            && pooled.stamp == self.stamp
            && std::sync::Arc::ptr_eq(&pooled.index_seen, &self.index_seen)
            && pooled.idle.len() < IDLE_HANDLES
        {
            pooled.idle.push(repo);
        }
    }
}

/// Opens `root` once and reuses it: opening reads every configuration file, and a handle that
/// served the previous click still holds the objects and delta bases the next one needs.
/// Objects written later (commits, fetches) are still found, since the object database rescans
/// its packs when an object is missing. A change to the repository's, the user's or the
/// system's configuration (say `core.autocrlf` from Settings), or another git chosen in
/// Settings, opens it again.
///
/// When git commands run a `git` chosen in Settings that is not the one on PATH (another
/// installation, with a `diff.algorithm` of its own), the reader reads that installation's
/// system configuration files instead of the ones it would find; if it can't read the same
/// files git does, it declines and git answers.
pub(crate) fn open(root: &str) -> InprocResult<Repo> {
    open_for(root, true)
}

/// [`open`], for a read of the configuration or of the index alone: also where only git reads the
/// references.
pub(crate) fn open_without_references(root: &str) -> InprocResult<Repo> {
    open_for(root, false)
}

/// Why an opening gives no handle: twice in a row, and git answers.
const OPENED_AGAIN: &str = "the repository's configuration changed while it was opened";

fn open_for(root: &str, references: bool) -> InprocResult<Repo> {
    require_enabled()?;
    // Each in-process read checks the configuration git reads (6–8 probes) and may open the
    // repository: counted on the window's thread, where no read of the disk belongs (M3).
    crate::git::exec::disk_read(
        "an in-process read (configuration check, repository open)",
        || {
            open_counted(root, references).or_else(|why| match why == OPENED_AGAIN {
                // Changed under it, or let go by a read that found its index another one.
                true => open_counted(root, references),
                false => Err(why),
            })
        },
    )
}

/// [`open`], once counted.
fn open_counted(root: &str, references: bool) -> InprocResult<Repo> {
    let key = PathBuf::from(root);
    if !checked_in_this_request(&key) {
        crate::git::gitdir::refuse_a_file_never_read(&key).map_err(err)?;
    }
    let mut stamp = config_stamp(&key);
    let chosen_git_files = chosen_git_system_files()?;
    let repos = REPOS.get_or_init(Default::default);
    let known = repos
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&key)
        .is_some_and(|pooled| pooled.stamp == stamp);
    if !known {
        // Opened outside the lock: it reads every configuration file, which on a network drive
        // would stop the reads of every other repository meanwhile.
        let shared = match &chosen_git_files {
            Some(files) => open_with_system_files(&key, files)?,
            None => gix::ThreadSafeRepository::open(&key).map_err(err)?,
        };
        let opened = shared.to_thread_local();
        let (paths, system_files) = system_config_files(&opened);
        let learned_system = learn_system_config_paths(paths);
        let learned_included = learn_included_config_files(&key, included_config_files(&opened));
        if learned_system || learned_included {
            stamp = fresh_config_stamp(&key);
        }
        let only_git = only_git_reads(&opened);
        let mut repos = repos
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Another read may have opened it meanwhile: the first one stays.
        if !repos.get(&key).is_some_and(|pooled| pooled.stamp == stamp) {
            repos.insert(
                key.clone(),
                Pooled {
                    stamp: stamp.clone(),
                    shared,
                    idle: Vec::new(),
                    system_files,
                    only_git,
                    index_seen: Default::default(),
                },
            );
        }
    }
    let mut repos = repos
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(pooled) = repos.get_mut(&key).filter(|pooled| pooled.stamp == stamp) else {
        // Its configuration changed again while it was opened: git answers this time.
        return Err(OPENED_AGAIN.into());
    };
    if chosen_git_files.is_some_and(|files| {
        files
            .iter()
            .map(|file| canonical(file))
            .collect::<BTreeSet<_>>()
            != pooled.system_files
    }) {
        return Err("the git chosen in Settings reads other system configuration".into());
    }
    match pooled.only_git {
        Some((OnlyGit::References, _)) if !references => {}
        Some((_, why)) => return Err(why.into()),
        None => {}
    }
    let index_seen = pooled.index_seen.clone();
    let repo = match pooled.idle.pop() {
        Some(repo) => repo,
        None => {
            let mut repo = pooled.shared.to_thread_local();
            repo.objects.set_pack_cache(|| {
                Box::new(gix::odb::pack::cache::lru::MemoryCappedHashmap::new(
                    PACK_CACHE_BYTES,
                ))
            });
            repo.object_cache_size(OBJECT_CACHE_BYTES);
            repo
        }
    };
    drop(repos);
    Ok(Repo {
        repo: Some(repo),
        key,
        stamp,
        index_seen,
    })
}

/// What of a repository gitoxide opens and answers, but not as git does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OnlyGit {
    /// Its references, and what depends on them.
    References,
    Everything,
}

/// What only git reads of `repo`, and why. Found once, as it is opened.
fn only_git_reads(repo: &gix::Repository) -> Option<(OnlyGit, &'static str)> {
    let config = repo.config_snapshot();
    let file = config.plumbing();
    let has_condition = |start: &[u8]| {
        file.sections().any(|section| {
            let header = section.header();
            header.name().eq_ignore_ascii_case(b"includeIf")
                && header
                    .subsection_name()
                    .is_some_and(|condition| condition.to_ascii_lowercase().starts_with(start))
        })
    };
    // It looks for the references in files, finds none and says there is none: no branch, no stash.
    // Nor does it know the branch an `includeIf "onbranch:…"` asks about.
    let in_files = |storage: gix::bstr::BString| storage.eq_ignore_ascii_case(b"files");
    if config
        .string("extensions.refStorage")
        .is_some_and(|storage| !in_files(storage))
    {
        let what = match has_condition(b"onbranch:") {
            true => OnlyGit::Everything,
            false => OnlyGit::References,
        };
        return Some((
            what,
            "its references are not in files (extensions.refStorage)",
        ));
    }
    // In a linked worktree it takes `includeIf "gitdir:…"` as in the main one, where git goes by the
    // worktree's own Git directory. Only where that makes another configuration: most conditions name
    // a folder above both.
    if repo.git_dir() != repo.common_dir() && has_condition(b"gitdir") {
        let files = |file: &gix::config::File| -> BTreeSet<PathBuf> {
            file.sections()
                .filter_map(|section| section.meta().path.clone())
                .collect()
        };
        let branch = repo.head_name().ok().flatten();
        let branch = branch.map(|name| name.as_bstr().to_string());
        let as_git = on_branch_config(repo, file, branch.as_deref());
        if !as_git.is_ok_and(|as_git| files(&as_git) == files(file)) {
            return Some((
                OnlyGit::Everything,
                "an includeIf \"gitdir:\" git takes otherwise in this worktree",
            ));
        }
    }
    None
}

/// How a read that declined for the index itself starts.
pub(crate) const INDEX_NOT_READ: &str = "the index: ";

/// Whether the index of the repository at `root` can't be read, when a read declined for something else
/// before it looked at it (references in a reftable). Decoded once for each writing of it.
pub(crate) fn index_not_read(root: &str) -> bool {
    open_without_references(root).is_ok_and(|repo| index_of(&repo).is_err())
}

/// What the index gitoxide keeps for one opening of a repository was read from ([`index_of`]).
#[derive(Default)]
struct IndexSeen {
    stamp: Option<crate::git::gitdir::FileStamp>,
    /// [`end_of_index`], while the stamp may not tell another one.
    end: Option<Vec<u8>>,
    /// Looked at when no other write could leave the file its stamp any more.
    settled: bool,
    /// gitoxide keeps an index that is no longer the file's, for good: this opening is let go.
    stale: bool,
}

/// The index of `repo` as its file is now; an empty one without a file. gitoxide keeps the one it
/// read until the file's time is *later*: two written in the same instant (a disk that counts whole
/// seconds), or one put back from a backup or by a clock set back, showed the staged files of before
/// (STATUSREAD-4). An older time, or the same with another content, has the repository opened again:
/// the content is told by its end, the checksum of all it holds, and looked at only while the next
/// write may leave the file its time ([`may_change_unseen`](crate::git::gitdir::may_change_unseen)),
/// as the configuration files are.
pub(crate) fn index_of(repo: &Repo) -> InprocResult<gix::worktree::Index> {
    use crate::git::gitdir::{may_change_unseen, probe, stamp_of};
    let file = repo.index_path();
    let stale = {
        let mut seen = repo
            .index_seen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = std::time::SystemTime::now();
        let stamp = probe(|| std::fs::metadata(&file)).ok();
        let stamp = stamp.map(|meta| stamp_of(&meta));
        let recent = stamp.is_some_and(|stamp| may_change_unseen(&stamp, now));
        match (seen.stamp, stamp) {
            _ if seen.stale => {}
            (Some(known), Some(stamp)) if known == stamp => {
                if !seen.settled {
                    seen.stale = end_of_index(&file) != seen.end;
                    seen.settled = !recent;
                }
            }
            // Not later: gitoxide does not look at it.
            (Some((_, known)), Some((_, modified))) if modified <= known => seen.stale = true,
            _ => {
                seen.stamp = stamp;
                seen.settled = !recent;
                seen.end = recent.then(|| end_of_index(&file)).flatten();
            }
        }
        seen.stale
    };
    let not_read = |error| format!("{INDEX_NOT_READ}{}", err(error));
    if !stale {
        return repo.index_or_empty().map_err(not_read);
    }
    if let Some(repos) = REPOS.get() {
        let mut repos = repos
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let same = |pooled: &Pooled| std::sync::Arc::ptr_eq(&pooled.index_seen, &repo.index_seen);
        if repos.get(&repo.key).is_some_and(same) {
            repos.remove(&repo.key);
        }
    }
    let read = match std::fs::exists(&file) {
        Ok(false) => gix::index::File::from_state(gix::index::State::new(repo.object_hash()), file),
        _ => repo.open_index().map_err(not_read)?,
    };
    Ok(gix::worktree::Index::new(read.into()))
}

/// What the index file ends with, its checksum, and which file it is where the system says: git
/// replaces the file at every write, and with `index.skipHash` the checksum is zeros.
fn end_of_index(file: &std::path::Path) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    crate::git::gitdir::probe(|| {
        let (mut file, meta) = crate::contained::open_regular(file, true).ok()?;
        let mut end = Vec::new();
        file.seek(SeekFrom::Start(meta.len().saturating_sub(32)))
            .ok()?;
        file.read_to_end(&mut end).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            for number in [meta.ino() as i64, meta.ctime(), meta.ctime_nsec()] {
                end.extend(number.to_le_bytes());
            }
        }
        Some(end)
    })
}

/// Lets go of everything kept for the repository at `root`: its pooled handles with the objects
/// and delta bases they hold, and the reads of it [`inproc_cache`](crate::git::inproc_cache)
/// keeps. Call it when the repository is no longer shown; the next read opens it again.
pub fn forget_repository(root: &str) {
    if let Some(repos) = REPOS.get() {
        repos
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(std::path::Path::new(root));
    }
    if let Some(included) = INCLUDED_CONFIG_FILES.get() {
        included
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(std::path::Path::new(root));
    }
    crate::git::inproc_cache::forget_repository(root);
}

/// The objects git reads in place of others (`git replace`) are taken as a repository is opened: when
/// they are others now it is opened again at the next read, and what was read of it is forgotten. For
/// a full read, before it reads anything: the walk would go by the parents of before.
pub(crate) fn follow_the_replaced(root: &str) {
    let Ok(repo) = open(root) else {
        return;
    };
    if crate::git::inproc_state::replaced_as_opened(&repo).is_ok() {
        return;
    }
    drop(repo);
    if let Some(repos) = REPOS.get() {
        repos
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(std::path::Path::new(root));
    }
    crate::git::inproc_cache::forget_repository(root);
    // Last: a read that began before this one may go by the parents of before.
    crate::git::inproc_cache::other_objects_replaced();
}

/// Opens the repository at `root` again at the next read: the objects read so far, which the pooled
/// handles keep, are read from the disk, and what was worked out from them once is worked out anew. For
/// *Refresh*: a commit lost or damaged since would not be said.
pub fn read_from_the_disk(root: &str) {
    if let Some(repos) = REPOS.get() {
        repos
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(std::path::Path::new(root));
    }
    crate::git::inproc_cache::forget_ahead_behind(root);
}

/// How many repositories the pool keeps open (for tests).
#[doc(hidden)]
pub fn pooled_repositories() -> Vec<PathBuf> {
    REPOS.get().map_or_else(Vec::new, |repos| {
        repos
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .keys()
            .cloned()
            .collect()
    })
}

/// Lets go of the idle repository handles of every repository but one each, with the objects
/// and delta bases they hold (up to [`PACK_CACHE_BYTES`] + [`OBJECT_CACHE_BYTES`] apiece). Call
/// it when a view that read a lot in parallel closes; the next reads start from a cold cache.
pub fn release_idle_handles() {
    let Some(repos) = REPOS.get() else {
        return;
    };
    let mut repos = repos
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for pooled in repos.values_mut() {
        pooled.idle.truncate(1);
    }
}

/// What the configuration git reads for a repository depends on: the sizes and modification
/// times of its files, with their content where those do not tell it ([`recent_content`]), and
/// the `git` chosen in Settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ConfigStamp {
    files: Vec<Option<(crate::git::gitdir::FileStamp, Option<u64>)>>,
    git: Option<PathBuf>,
}

/// The content of a configuration file read while it was just written.
struct RecentContent {
    stamp: crate::git::gitdir::FileStamp,
    hash: u64,
    /// Read when no other write could leave the file its stamp any more.
    settled: bool,
}

/// By file, what [`recent_content`] read, while the file keeps its stamp. Without an entry a file
/// is only read again, so the map is emptied at [`RECENT_FILES`].
static RECENT_CONTENT: Mutex<BTreeMap<PathBuf, RecentContent>> = Mutex::new(BTreeMap::new());
const RECENT_FILES: usize = 4096;

/// A hash of the content of the configuration file at `file`, whose metadata, read after `now`,
/// gave `stamp`; `None` when the stamp tells the content by itself. A file written a moment ago
/// may be written again in the same instant with the same size (`three` made `five!` by hand,
/// Windows CI, December 2026): the old value was then read until the next change. As git does
/// with its index, such a file is read, at each look until its time is far enough
/// ([`may_change_unseen`](crate::git::gitdir::may_change_unseen)) and once after; one that was
/// not touched lately, as nearly always, is never opened.
fn recent_content(
    file: &std::path::Path,
    stamp: crate::git::gitdir::FileStamp,
    now: std::time::SystemTime,
) -> Option<u64> {
    let recent = crate::git::gitdir::may_change_unseen(&stamp, now);
    let known = |all: &BTreeMap<PathBuf, RecentContent>| {
        all.get(file)
            .filter(|known| known.stamp == stamp)
            .map(|known| (known.hash, known.settled))
    };
    let lock = || {
        RECENT_CONTENT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    match known(&lock()) {
        Some((hash, true)) => return Some(hash),
        None if !recent => return None,
        _ => {}
    }
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    crate::git::gitdir::probe(|| crate::git::gitdir::regular_bytes(file))
        .ok()
        .hash(&mut hasher);
    let hash = hasher.finish();
    let mut all = lock();
    if all.len() >= RECENT_FILES && !all.contains_key(file) {
        all.clear();
    }
    all.insert(
        file.to_path_buf(),
        RecentContent {
            stamp,
            hash,
            settled: !recent,
        },
    );
    Some(hash)
}

thread_local! {
    // The stamps taken inside `config_checked_once` on this thread, by repository; `None`
    // outside it.
    static CHECKED: std::cell::RefCell<Option<HashMap<PathBuf, ConfigStamp>>> =
        const { std::cell::RefCell::new(None) };
    static CONFIG_PROBES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

static ALL_CONFIG_PROBES: AtomicU64 = AtomicU64::new(0);

/// How many filesystem calls (each an open the antivirus inspects on Windows) this thread's
/// in-process reads have made to check that the configuration hasn't changed, for tests that
/// assert how few there are.
pub fn config_probes_on_this_thread() -> u64 {
    CONFIG_PROBES.with(std::cell::Cell::get)
}

/// [`config_probes_on_this_thread`] of all threads together, for benchmarks.
pub fn config_probes() -> u64 {
    ALL_CONFIG_PROBES.load(Ordering::Relaxed)
}

/// Runs `f`, a group of reads that answer one request (the side labels of a conflict, a diff
/// with its cache lookups), checking the configuration files of each repository once, at the
/// first read, instead of at each: on Windows each check opens every configuration file, and an
/// antivirus inspects every open. A change made before `f` starts is seen by all its reads; one
/// made while it runs is seen by the next request, as if made just after this one, so `f` must
/// only read: never run anything that writes git configuration or changes a setting the reads
/// depend on. Nested calls share the outermost one's check.
pub fn config_checked_once<T>(f: impl FnOnce() -> T) -> T {
    struct Outermost;
    impl Drop for Outermost {
        fn drop(&mut self) {
            CHECKED.with(|checked| *checked.borrow_mut() = None);
        }
    }
    let outermost = CHECKED.with(|checked| {
        let mut checked = checked.borrow_mut();
        checked.is_none().then(|| *checked = Some(HashMap::new()))
    });
    let _outermost = outermost.map(|()| Outermost);
    f()
}

/// The configuration checks of the enclosing [`config_checked_once`], to share with the threads
/// its request starts: their reads then look at the files no more than the first one did.
pub struct ConfigChecks(Option<HashMap<PathBuf, ConfigStamp>>);

/// [`ConfigChecks`] of the enclosing [`config_checked_once`], `root`'s taken now if not yet;
/// outside one, checks that leave every read to look for itself.
pub fn config_checks(root: &str) -> ConfigChecks {
    if CHECKED.with(|checked| checked.borrow().is_none()) {
        return ConfigChecks(None);
    }
    config_stamp(std::path::Path::new(root));
    ConfigChecks(CHECKED.with(|checked| checked.borrow().clone()))
}

impl ConfigChecks {
    /// Starts `f` on a thread of `scope`, inside the request these checks belong to.
    pub fn spawn<'scope, 'env, T: Send + 'scope>(
        &'scope self,
        scope: &'scope std::thread::Scope<'scope, 'env>,
        f: impl FnOnce() -> T + Send + 'scope,
    ) -> std::thread::ScopedJoinHandle<'scope, T> {
        scope.spawn(move || {
            let Some(stamps) = &self.0 else {
                return f();
            };
            CHECKED.with(|checked| *checked.borrow_mut() = Some(stamps.clone()));
            f()
        })
    }
}

/// The configuration `root` is read with now, or the one taken at the first read of the
/// enclosing [`config_checked_once`].
pub(crate) fn config_stamp(root: &std::path::Path) -> ConfigStamp {
    let checked = CHECKED.with(|checked| {
        checked
            .borrow()
            .as_ref()
            .map(|stamps| stamps.get(root).cloned())
    });
    match checked {
        Some(Some(stamp)) => stamp,
        Some(None) => fresh_config_stamp(root),
        None => read_config_stamp(root),
    }
}

/// Whether a read of the enclosing [`config_checked_once`] has looked at the files of `root` already.
fn checked_in_this_request(root: &std::path::Path) -> bool {
    CHECKED
        .with(|checked| (checked.borrow().as_ref()).is_some_and(|stamps| stamps.contains_key(root)))
}

/// [`read_config_stamp`], kept for the rest of the enclosing [`config_checked_once`].
fn fresh_config_stamp(root: &std::path::Path) -> ConfigStamp {
    let stamp = read_config_stamp(root);
    CHECKED.with(|checked| {
        if let Some(stamps) = checked.borrow_mut().as_mut() {
            stamps.insert(root.to_path_buf(), stamp.clone());
        }
    });
    stamp
}

/// The configuration `root` is read with: the stamps ([`ConfigStamp`]) of the repository's own,
/// the user's global and the system's configuration files (those found so far), and the `git`
/// chosen in Settings.
fn read_config_stamp(root: &std::path::Path) -> ConfigStamp {
    let probes_before = crate::git::gitdir::probes_on_this_thread();
    let stamp = config_files_stamp(root);
    let probes = crate::git::gitdir::probes_on_this_thread() - probes_before;
    CONFIG_PROBES.with(|count| count.set(count.get() + probes));
    ALL_CONFIG_PROBES.fetch_add(probes, Ordering::Relaxed);
    stamp
}

fn config_files_stamp(root: &std::path::Path) -> ConfigStamp {
    let mut files = Vec::new();
    if let Some(dirs) = crate::git::gitdir::resolve_git_dirs(root) {
        files.push(dirs.common_dir.join("config"));
        files.push(dirs.git_dir.join("config.worktree"));
    }
    files.extend(user_config_files(|name| std::env::var_os(name)));
    files.extend(
        SYSTEM_CONFIG_PATHS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .cloned(),
    );
    if let Some(included) = INCLUDED_CONFIG_FILES.get() {
        files.extend(
            included
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(root)
                .into_iter()
                .flatten()
                .cloned(),
        );
    }
    // Before any file is looked at: what is written from here on is not older.
    let now = std::time::SystemTime::now();
    ConfigStamp {
        files: files
            .iter()
            .map(|file| {
                let meta = crate::git::gitdir::probe(|| std::fs::metadata(file)).ok()?;
                let stamp = crate::git::gitdir::stamp_of(&meta);
                Some((stamp, recent_content(file, stamp, now)))
            })
            .collect(),
        git: crate::git::exec::custom_git_executable(),
    }
}

/// The user's global configuration files git reads, from the environment `var`: the file
/// `GIT_CONFIG_GLOBAL` names, in place of `~/.gitconfig` and `$XDG_CONFIG_HOME/git/config` (as
/// git and gitoxide take it). A change to a file git does not read is no change to the
/// configuration: counting `~/.gitconfig` with `GIT_CONFIG_GLOBAL` set let any write to it (by
/// another program) send the in-process reads back to git as "changed while it was opened".
fn user_config_files(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<PathBuf> {
    // Set, even empty, it is the only one git reads (`git_global_config_paths`).
    if let Some(path) = var("GIT_CONFIG_GLOBAL") {
        return vec![PathBuf::from(path)];
    }
    let Some(home) = var("HOME")
        .or_else(|| var("USERPROFILE"))
        .map(PathBuf::from)
    else {
        return Vec::new();
    };
    let xdg = var("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
    vec![home.join(".gitconfig"), xdg.join("git").join("config")]
}

/// By repository, the files its configuration reads that [`config_files_stamp`] does not list
/// by itself: those `include.path` and `includeIf.<condition>.path` name, in any file of it
/// (`~/.gitconfig` included), whether they exist yet or not, and its `HEAD` when an
/// `includeIf "onbranch:…"` makes a branch switch change what is read. Learned at each opening
/// ([`included_config_files`]); without them a setting put in an included file, or a branch
/// switch under such an include, left the configuration read in process as it was (the
/// release review of 0.30.1, minor 3: `merge.autoStash` in an included file was not seen, and
/// a merge's autostash deleted a file without asking).
static INCLUDED_CONFIG_FILES: OnceLock<Mutex<HashMap<PathBuf, Vec<PathBuf>>>> = OnceLock::new();

/// Records `files` as the included files of the repository at `root`; whether they changed.
fn learn_included_config_files(root: &std::path::Path, files: Vec<PathBuf>) -> bool {
    let mut known = INCLUDED_CONFIG_FILES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if known
        .get(root)
        .map_or(files.is_empty(), |old| *old == files)
    {
        return false;
    }
    if files.is_empty() {
        known.remove(root);
    } else {
        known.insert(root.to_path_buf(), files);
    }
    true
}

/// The files `repo`'s configuration includes, as [`INCLUDED_CONFIG_FILES`] keeps them: each
/// `path` of an `include` or `includeIf` section, `~/` from the home folder and a relative path
/// from the folder of the file that names it, as git takes them; and `HEAD` for an `onbranch:`
/// condition. Sorted, without repeats. No file system call: read from the opened configuration.
pub(crate) fn included_config_files(repo: &gix::Repository) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let mut files = BTreeSet::new();
    for section in repo.config_snapshot().plumbing().sections() {
        let header = section.header();
        let name = header.name();
        let condition = header.subsection_name();
        let included = if name.eq_ignore_ascii_case(b"include") {
            condition.is_none()
        } else {
            name.eq_ignore_ascii_case(b"includeIf") && condition.is_some()
        };
        if !included {
            continue;
        }
        if condition.is_some_and(|condition| condition.starts_with(b"onbranch:")) {
            files.insert(repo.git_dir().join("HEAD"));
        }
        let folder = section
            .meta()
            .path
            .as_deref()
            .and_then(std::path::Path::parent);
        for value in section.values("path") {
            let value = lossy(value.as_ref());
            let path = match value.strip_prefix("~/") {
                Some(rest) => match &home {
                    Some(home) => home.join(rest),
                    None => continue,
                },
                None if std::path::Path::new(&value).is_absolute() => PathBuf::from(&value),
                None => match folder {
                    Some(folder) => folder.join(&value),
                    None => continue,
                },
            };
            files.insert(path);
        }
    }
    files.into_iter().collect()
}

/// The configuration git reads for `root`, from a repository opened for this read alone, not
/// the pool's ([`open`]): every file read now, so a setting written since in a file the pool's
/// stamp does not watch is seen. For the reads that decide whether git's autostash runs, where
/// a stale answer deletes files without asking (the release review of 0.30.1, minor 3): a
/// handful of files read, no git process.
///
/// `on_branch` (`feature`, a local branch's name) is the branch git will be on when it reads the
/// configuration: a merge into a branch checked out first (the checkout of a remote branch, of a
/// pull request) reads its `includeIf "onbranch:…"` files for that branch, not for the one
/// checked out now (the counter-review of 0.31's phase 4). In a linked worktree an `includeIf
/// "gitdir:…"` is evaluated against the worktree's Git directory, as git does. Only a
/// configuration with such a condition, on another branch or in a linked worktree, is read a
/// second time.
pub(crate) fn unpooled_config(
    root: &str,
    on_branch: Option<&str>,
) -> InprocResult<gix::config::File> {
    require_enabled()?;
    let key = PathBuf::from(root);
    let shared = match chosen_git_system_files()? {
        Some(files) => open_with_system_files(&key, &files)?,
        None => gix::ThreadSafeRepository::open(&key).map_err(err)?,
    };
    let repo = shared.to_thread_local();
    let file = repo.config_snapshot().plumbing().clone();
    let has_condition = |prefix: &[u8]| {
        file.sections().any(|section| {
            let header = section.header();
            header.name().eq_ignore_ascii_case(b"includeIf")
                && header.subsection_name().is_some_and(|condition| {
                    condition.len() >= prefix.len()
                        && condition[..prefix.len()].eq_ignore_ascii_case(prefix)
                })
        })
    };
    // A linked worktree: git evaluates `includeIf "gitdir:…"` against the worktree's own Git
    // directory (`<main>/.git/worktrees/<name>`), gix against the common one (`<main>/.git`).
    // Read again with the worktree's, as git reads it (the release review of 0.31, minor 8, and
    // its mirror, minor 13 of 0.30.1's): only with such a condition, in a linked worktree.
    let gitdir_differs = repo.git_dir() != repo.common_dir() && has_condition(b"gitdir");
    let head = repo.head_name().ok().flatten();
    let full = match on_branch {
        Some(branch) => {
            let full = format!("refs/heads/{branch}");
            let checked_out = head
                .as_ref()
                .is_some_and(|head| head.as_bstr() == full.as_str());
            (!checked_out && has_condition(b"onbranch:")).then_some(full)
        }
        None => None,
    };
    if full.is_none() && !gitdir_differs {
        return Ok(file);
    }
    let branch = full.or_else(|| head.map(|head| head.as_bstr().to_string()));
    on_branch_config(&repo, &file, branch.as_deref())
}

/// The files `file` read directly (system, global, the repository's: not those they include),
/// read again, then their includes followed as on branch `full` (`refs/heads/feature`; `None`
/// with `HEAD` detached) and with `repo`'s own Git directory (a linked worktree's). The values of
/// the environment and of the command line (`GIT_CONFIG_PARAMETERS`) have no file and are not
/// in it: git sets none for the user's own merges.
fn on_branch_config(
    repo: &gix::Repository,
    file: &gix::config::File,
    full: Option<&str>,
) -> InprocResult<gix::config::File> {
    let mut read: Vec<gix::config::file::Metadata> = Vec::new();
    for section in file.sections() {
        let meta = section.meta();
        if meta.level == 0
            && meta.path.is_some()
            && !read.iter().any(|known| known.path == meta.path)
        {
            read.push(meta.clone());
        }
    }
    let name = full
        .map(gix::refs::FullName::try_from)
        .transpose()
        .map_err(err)?;
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let options = gix::config::file::init::Options {
        includes: gix::config::file::includes::Options::follow(
            gix::config::path::interpolate::Context {
                git_install_dir: None,
                home_dir: home.as_deref(),
                home_for_user: Some(gix::config::path::interpolate::home_for_user),
            },
            gix::config::file::includes::conditional::Context {
                git_dir: Some(repo.git_dir()),
                branch_name: name.as_ref().map(|name| name.as_ref()),
            },
        ),
        lossy: false,
        ignore_io_errors: true,
    };
    // The files first, their includes after, on all of them at once, as gix's own opening of a
    // repository does: an `includeIf "hasconfig:remote.*.url:…"` of the global file looks for
    // remotes in every file, the repository's too, as git does. Followed file by file, it saw
    // only the global file's (the release review of 0.31, I1).
    let mut merged = gix::config::File::from_paths_metadata(
        read,
        gix::config::file::init::Options {
            includes: gix::config::file::includes::Options::no_follow(),
            ..options
        },
    )
    .map_err(err)?
    .unwrap_or_default();
    merged.resolve_includes(options).map_err(err)?;
    Ok(merged)
}

/// The system configuration files the reader found opening a repository. [`config_stamp`]
/// watches them without asking where they are (on Windows, gix asks the `git` on PATH).
static SYSTEM_CONFIG_PATHS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Adds `paths` to [`SYSTEM_CONFIG_PATHS`]; whether any was new.
fn learn_system_config_paths(paths: Vec<PathBuf>) -> bool {
    let mut known = SYSTEM_CONFIG_PATHS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let before = known.len();
    for path in paths {
        if !known.contains(&path) {
            known.push(path);
        }
    }
    known.len() != before
}

/// The system (and installation) configuration files `repo` read, and those of them with at
/// least one value, canonical, as `git config --show-scope` would list them.
fn system_config_files(repo: &gix::Repository) -> (Vec<PathBuf>, BTreeSet<PathBuf>) {
    use gix::config::Source;
    let (mut paths, mut with_values) = (Vec::new(), BTreeSet::new());
    for section in repo.config_snapshot().plumbing().sections() {
        let meta = section.meta();
        let Some(path) = meta.path.as_deref() else {
            continue;
        };
        if !matches!(meta.source, Source::System | Source::GitInstallation) {
            continue;
        }
        if !paths.iter().any(|known: &PathBuf| known == path) {
            paths.push(path.to_path_buf());
        }
        if section.value_names().next().is_some() {
            with_values.insert(canonical(path));
        }
    }
    (paths, with_values)
}

fn canonical(path: &std::path::Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Opens `root` reading `files`, the system configuration of the `git` chosen in Settings in
/// the order git reads them, in place of the system and installation files the reader would
/// find (those of the `git` on PATH). Git reads at most two (the installation's, then the
/// system's); more, and the reader declines.
fn open_with_system_files(
    root: &std::path::Path,
    files: &[PathBuf],
) -> InprocResult<gix::ThreadSafeRepository> {
    let mut options = gix::open::Options::default();
    options.permissions.config.git_binary = files.len() == 2;
    options.permissions.config.system = !files.is_empty();
    let options = match files {
        [] => options,
        [system] => options.system_config_path(system),
        [installation, system] => options
            .git_installation_config_path(installation)
            .system_config_path(system),
        _ => {
            return Err(
                "the git chosen in Settings reads more than two system configuration files".into(),
            );
        }
    };
    gix::ThreadSafeRepository::open_opts(root, options).map_err(err)
}

/// The system configuration files the `git` chosen in Settings reads, when one is chosen and
/// it is not the one on PATH, in the order it reads them. Asked once per choice: one
/// `git config` process.
fn chosen_git_system_files() -> InprocResult<Option<Vec<PathBuf>>> {
    type Answer = InprocResult<Option<Vec<PathBuf>>>;
    static ASKED: Mutex<Option<(PathBuf, Answer)>> = Mutex::new(None);
    let Some(git) = crate::git::exec::custom_git_executable() else {
        return Ok(None);
    };
    let mut asked = ASKED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((asked_git, answer)) = asked.as_ref()
        && *asked_git == git
    {
        return answer.clone();
    }
    let answer = ask_system_files(&git);
    *asked = Some((git, answer.clone()));
    answer
}

/// What `git` lists as its system-wide configuration files, in the order it reads them: the
/// scopes other than the user's, the repository's and the command line's (`unknown` is Apple's
/// installation file).
fn ask_system_files(git: &std::path::Path) -> InprocResult<Option<Vec<PathBuf>>> {
    if crate::git::exec::find_system_git().is_ok_and(|system| canonical(&system) == canonical(git))
    {
        return Ok(None);
    }
    let null = if cfg!(windows) { "nul" } else { "/dev/null" };
    let mut cmd = std::process::Command::new(git);
    crate::git::exec::started_git(&["config", "-lz", "--show-origin", "--show-scope"]);
    crate::git::exec::hide_console_window(&mut cmd);
    let output = cmd
        .args([
            "config",
            "-lz",
            "--show-origin",
            "--show-scope",
            "--name-only",
        ])
        .current_dir(std::env::temp_dir())
        .env("GIT_CONFIG_GLOBAL", null)
        .env("GIT_DIR", null)
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .map_err(err)?;
    // Exits with 1 when there is nothing to list.
    if !output.status.success() && !(output.status.code() == Some(1) && output.stdout.is_empty()) {
        return Err(format!("{} config --show-scope failed", git.display()));
    }
    let mut fields = output.stdout.split(|byte| *byte == 0);
    let mut files = Vec::new();
    while let (Some(scope), Some(origin), Some(_name)) =
        (fields.next(), fields.next(), fields.next())
    {
        if matches!(scope, b"global" | b"local" | b"worktree" | b"command") {
            continue;
        }
        if let Some(path) = origin.strip_prefix(b"file:") {
            let path = gix::path::from_bstr(path.as_bstr())
                .map_err(err)?
                .into_owned();
            if !files.contains(&path) {
                files.push(path);
            }
        }
    }
    Ok(Some(files))
}

pub(crate) fn lossy(bytes: &BStr) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Same result as `git show -s --format=DETAIL_FORMAT <hash>` followed by
/// `git diff-tree -r --name-status <first parent> <hash>` (and `<hash>^3` for a stash's
/// untracked files), as [`crate::repo::get_commit_detail`] builds it.
pub fn commit_detail(root: &str, hash: &str) -> InprocResult<Option<CommitDetail>> {
    let repo = open(root)?;
    let commit = repo
        .rev_parse_single(hash)
        .map_err(err)?
        .object()
        .map_err(err)?
        .peel_to_commit()
        .map_err(err)?;
    let decoded = commit.decode().map_err(err)?;
    let text = super::commit_text::CommitText::of(&commit.data)
        .ok_or("a commit in an encoding git converts; git reads it")?;
    let author = decoded.author().map_err(err)?;
    let committer = decoded.committer().map_err(err)?;
    let parents: Vec<String> = decoded.parents().map(|id| id.to_string()).collect();
    // `%B` is the raw message; parse_commit_detail trims it the same way.
    let body = lossy(&text.text(decoded.message)).trim().to_string();
    let subject = body.lines().next().unwrap_or("").to_string();

    let files = changed_files(&repo, parents.first().map(String::as_str), hash)?;
    // A file deleted and another added may be one file renamed: git's rename detection
    // (`diff-tree -M`) tells, as the commit view lists renames.
    if !parents.is_empty()
        && files.iter().any(|f| f.status == "A")
        && files.iter().any(|f| f.status == "D")
    {
        return Err("a deletion and an addition may be a rename".into());
    }
    let untracked = if parents.len() >= 3 {
        let spec = format!("{hash}^3");
        let files = changed_files(&repo, None, &spec)?;
        (!files.is_empty()).then_some(UntrackedFiles { hash: spec, files })
    } else {
        None
    };

    let (signature_status, signer, key) = if decoded
        .extra_headers
        .iter()
        .any(|(k, _)| *k == "gpgsig" || *k == "gpgsig-sha256")
    {
        match crate::git_exec(
            root,
            &["show", "-s", "-z", "--format=%G?%x1f%GS%x1f%GK", hash],
        ) {
            Ok(out) => {
                let parts: Vec<&str> = out.trim_end_matches('\0').split('\x1f').collect();
                let flag = parts.first().and_then(|s| s.chars().next()).unwrap_or('N');
                let status = crate::types::SignatureStatus::from_flag(flag);
                let signer = parts
                    .get(1)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(String::from);
                let key = parts
                    .get(2)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(String::from);
                (status, signer, key)
            }
            Err(_) => (crate::types::SignatureStatus::None, None, None),
        }
    } else {
        (crate::types::SignatureStatus::None, None, None)
    };

    Ok(Some(CommitDetail {
        hash: commit.id.to_string(),
        parents,
        author: lossy(&text.text(author.name)),
        email: lossy(&text.text(author.email)),
        date: author.seconds(),
        subject,
        committer: lossy(&text.text(committer.name)),
        committer_email: lossy(&text.text(committer.email)),
        commit_date: committer.seconds(),
        body,
        files,
        untracked,
        signature_status,
        signer,
        key,
    }))
}

/// The full id of the commit `rev` names (`HEAD~1`, a branch, a tag, an abbreviated id).
pub fn resolve_commit(root: &str, rev: &str) -> InprocResult<String> {
    let repo = open(root)?;
    let commit = repo
        .rev_parse_single(rev)
        .map_err(err)?
        .object()
        .map_err(err)?
        .peel_to_commit()
        .map_err(err)?;
    Ok(commit.id.to_string())
}

/// Whether the reference `name` (`refs/heads/main`) exists: `git show-ref --verify <name>`.
pub fn reference_exists(root: &str, name: &str) -> InprocResult<bool> {
    let repo = open(root)?;
    Ok(repo.try_find_reference(name).map_err(err)?.is_some())
}

/// The object the reference `name` points to, peeled; `None` when there is no such reference.
pub fn reference_target(root: &str, name: &str) -> InprocResult<Option<String>> {
    let repo = open(root)?;
    let Some(mut reference) = repo.try_find_reference(name).map_err(err)? else {
        return Ok(None);
    };
    Ok(Some(reference.peel_to_id().map_err(err)?.to_string()))
}

/// The paths with conflict stages in the index, sorted: `git ls-files --unmerged`.
pub fn unmerged_paths(root: &str) -> InprocResult<Vec<String>> {
    let repo = open_without_references(root)?;
    let index = index_of(&repo)?;
    let mut paths: Vec<String> = index
        .entries()
        .iter()
        .filter(|entry| entry.stage() != gix::index::entry::Stage::Unconflicted)
        .map(|entry| lossy(entry.path(&index)))
        .collect();
    paths.dedup();
    Ok(paths)
}

/// What the *Performance Report* says of the index: how many files it tracks (`git ls-files |
/// wc -l`), whether it is a sparse index (whose folder entries count as one each), and its
/// first regular file checked out, which the report times a stage and a discard of when no
/// change is listed. Read only: the index file is not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedFiles {
    pub count: usize,
    pub sparse: bool,
    pub first_file: Option<String>,
}

/// [`TrackedFiles`] of the repository at `root`.
pub fn tracked_files(root: &str) -> InprocResult<TrackedFiles> {
    use gix::index::entry::{Flags, Mode, Stage};
    let repo = open_without_references(root)?;
    let index = index_of(&repo)?;
    let mut count = 0;
    let mut last: Option<&gix::bstr::BStr> = None;
    let mut first_file = None;
    for entry in index.entries() {
        let path = entry.path(&index);
        // A conflicted file has up to three entries: one file.
        if last != Some(path) {
            count += 1;
        }
        last = Some(path);
        if first_file.is_none()
            && entry.stage() == Stage::Unconflicted
            && matches!(entry.mode, Mode::FILE | Mode::FILE_EXECUTABLE)
            && !entry.flags.contains(Flags::SKIP_WORKTREE)
        {
            first_file = Some(lossy(path));
        }
    }
    Ok(TrackedFiles {
        count,
        sparse: index.is_sparse(),
        first_file,
    })
}

/// All conflict stage entries in the index grouped by path (`(mode, object_id, stage)`),
/// as `git ls-files --unmerged -z` lists them.
pub fn unmerged_stage_records(
    root: &str,
) -> InprocResult<std::collections::BTreeMap<String, Vec<(String, String, u8)>>> {
    let repo = open_without_references(root)?;
    let index = index_of(&repo)?;
    let mut by_path: std::collections::BTreeMap<String, Vec<(String, String, u8)>> =
        std::collections::BTreeMap::new();
    for entry in index
        .entries()
        .iter()
        .filter(|entry| entry.stage() != gix::index::entry::Stage::Unconflicted)
    {
        by_path.entry(lossy(entry.path(&index))).or_default().push((
            format!("{:06o}", entry.mode.bits()),
            entry.id.to_string(),
            entry.stage_raw() as u8,
        ));
    }
    Ok(by_path)
}

/// Whether the index has resolve-undo records (`git ls-files --resolve-undo` lists something):
/// conflicted files staged since the step of the operation began.
pub fn has_resolve_undo(root: &str) -> InprocResult<bool> {
    let repo = open_without_references(root)?;
    let index = index_of(&repo)?;
    Ok(index.resolve_undo().is_some_and(|paths| !paths.is_empty()))
}

/// Counts first-parent commits from `HEAD` back to `base_hex`
/// (`git rev-list --count --first-parent <base>..HEAD`).
pub fn first_parent_count_since(root: &str, base_hex: &str) -> InprocResult<usize> {
    let repo = open(root)?;
    let base = gix::ObjectId::from_hex(base_hex.as_bytes()).map_err(err)?;
    let mut cur = repo.head_id().map_err(err)?.detach();
    for count in 0..10_000usize {
        if cur == base {
            return Ok(count);
        }
        let commit = repo.find_commit(cur).map_err(err)?;
        let decoded = commit.decode().map_err(err)?;
        let Some(parent) = decoded.parents().next() else {
            return Err("reached root before base".into());
        };
        cur = parent;
    }
    Err("exceeded walk limit".into())
}

/// The conflict stages of the file `path` in the index, `(stage, mode, object id)` in stage
/// order, as `git ls-files --unmerged -- :(literal)<path>` lists them. A path without conflict
/// stages is an error, so git answers it (a directory's pathspec also matches what is inside).
pub fn unmerged_entries(root: &str, path: &str) -> InprocResult<Vec<(u8, String, String)>> {
    let repo = open_without_references(root)?;
    let index = index_of(&repo)?;
    let entries: Vec<(u8, String, String)> = index
        .entry_range(path.into())
        .map(|range| &index.entries()[range])
        .unwrap_or_default()
        .iter()
        .filter(|entry| entry.stage() != gix::index::entry::Stage::Unconflicted)
        .map(|entry| {
            (
                entry.stage_raw() as u8,
                format!("{:06o}", entry.mode.bits()),
                entry.id.to_string(),
            )
        })
        .collect();
    if entries.is_empty() {
        return Err(format!("'{path}' has no conflict stages"));
    }
    Ok(entries)
}

/// The contents of the blobs `ids`, as `git show` prints them: as stored, no filters or
/// text conversion.
pub fn blob_texts(root: &str, ids: &[&str]) -> InprocResult<Vec<String>> {
    let blobs = blob_bytes(root, ids)?;
    Ok(blobs.into_iter().map(text_of).collect())
}

/// The contents of the blobs `ids` as stored.
pub(crate) fn blob_bytes(root: &str, ids: &[&str]) -> InprocResult<Vec<Vec<u8>>> {
    let repo = open(root)?;
    ids.iter()
        .map(|id| {
            let id = gix::ObjectId::from_hex(id.as_bytes()).map_err(err)?;
            Ok(repo.find_blob(id).map_err(err)?.detach().data)
        })
        .collect()
}

/// How [`blob_at`]'s error starts when `path` is a submodule (a gitlink) in that commit: there
/// is no file to read, and asking git instead would print the submodule's commit when the
/// parent has it.
pub const SUBMODULE_AT: &str = "a submodule, not a file: ";

/// `git show <commit>:<path>` for a full commit id: the file's bytes as stored, no filters or
/// text conversion. Anything else (a reference, a tag, a path that isn't a blob) is left to git,
/// except a submodule ([`SUBMODULE_AT`]).
pub fn blob_at(root: &str, commit: &str, path: &str) -> InprocResult<Vec<u8>> {
    let id = gix::ObjectId::from_hex(commit.as_bytes()).map_err(err)?;
    let repo = open(root)?;
    let tree = repo.find_commit(id).map_err(err)?.tree().map_err(err)?;
    let Some(entry) = tree.lookup_entry_by_path(path).map_err(err)? else {
        return Err(format!("no '{path}' in {commit}"));
    };
    // A submodule's commit has no file there: `git show <commit>:<path>` would print the
    // commit itself when the parent has that object too.
    if entry.mode().is_commit() {
        return Err(format!("{SUBMODULE_AT}'{path}' in {commit}"));
    }
    let mut blob = entry.object().map_err(err)?.try_into_blob().map_err(err)?;
    Ok(blob.take_data())
}

/// `git rev-parse --verify --quiet --short <rev>` for a reference name (`HEAD`, `MERGE_HEAD`,
/// ...) or a full object id: `None` when there is no such reference. A reference that doesn't
/// resolve to an object, or an id the object database lacks, is left to git.
pub fn short_id(root: &str, rev: &str) -> InprocResult<Option<String>> {
    let repo = open(root)?;
    let id = match gix::ObjectId::from_hex(rev.as_bytes()) {
        Ok(id) => id,
        Err(_) => match repo.try_find_reference(rev).map_err(err)? {
            Some(mut reference) => reference.peel_to_id().map_err(err)?.detach(),
            None => return Ok(None),
        },
    };
    Ok(Some(
        gix::prelude::ObjectIdExt::attach(id, &repo)
            .shorten()
            .map_err(err)?
            .to_string(),
    ))
}

/// `git config --get <key>`: the value, `None` when it is not set.
pub fn config_string(root: &str, key: &str) -> InprocResult<Option<String>> {
    let repo = open_without_references(root)?;
    Ok(repo
        .config_snapshot()
        .string(key)
        .map(|value| lossy(value.as_ref())))
}

/// [`config_string`] of several keys, from one opening of the repository: a submodule's
/// settings for each of hundreds of submodules cost one check of the configuration files.
pub fn config_strings_of(root: &str, keys: &[String]) -> InprocResult<Vec<Option<String>>> {
    let repo = open_without_references(root)?;
    let snapshot = repo.config_snapshot();
    Ok(keys
        .iter()
        .map(|key| {
            snapshot
                .string(key.as_str())
                .map(|value| lossy(value.as_ref()))
        })
        .collect())
}

/// `git config --get-all <key>`: every value, in the order git reads them.
pub fn config_strings(root: &str, key: &str) -> InprocResult<Vec<String>> {
    let repo = open_without_references(root)?;
    Ok(repo
        .config_snapshot()
        .plumbing()
        .strings(key)
        .unwrap_or_default()
        .iter()
        .map(|value| lossy(value.as_ref()))
        .collect())
}

/// What `ops::prune` reads of the remotes: their `fetch` settings, and whether a fetch prunes them and
/// their tags.
pub(crate) fn remote_fetches(root: &str) -> InprocResult<Vec<crate::ops::RemoteFetch>> {
    let repo = open(root)?;
    let snapshot = repo.config_snapshot();
    let on = |key: &str| snapshot.try_boolean(key).map_err(err);
    let (prunes, prunes_tags) = (on("fetch.prune")?, on("fetch.pruneTags")?);
    let mut found = Vec::new();
    for name in repo.remote_names() {
        let name = lossy(name.as_ref());
        let own = |key: &str| on(&format!("remote.{name}.{key}"));
        let specs = snapshot
            .plumbing()
            .strings(format!("remote.{name}.fetch").as_str())
            .unwrap_or_default()
            .iter()
            .map(|spec| lossy(spec.as_ref()))
            .collect();
        found.push(crate::ops::RemoteFetch {
            specs,
            prunes: own("prune")?.or(prunes).unwrap_or(false),
            prunes_tags: own("pruneTags")?.or(prunes_tags).unwrap_or(false),
            name,
        });
    }
    Ok(found)
}

/// `git config --type=bool --get-regexp` of `remote.<name>.skipFetchAll` and
/// `skipDefaultUpdate`. A remote with both is left to git, whose order says which counts.
pub fn remotes_skipped_by_fetch_all(root: &str) -> InprocResult<String> {
    let repo = open(root)?;
    let snapshot = repo.config_snapshot();
    let mut out = String::new();
    for name in repo.remote_names() {
        let name = lossy(name.as_ref());
        let mut set = 0;
        for key in ["skipfetchall", "skipdefaultupdate"] {
            let key = format!("remote.{name}.{key}");
            if let Some(value) = snapshot.try_boolean(key.as_str()).map_err(err)? {
                out.push_str(&format!("{key} {value}\n"));
                set += 1;
            }
        }
        if set > 1 {
            return Err(format!("remote.{name} has both keys"));
        }
    }
    Ok(out)
}

/// The keys [`crate::ops::repo_health`] reads, as its `git config -z --get-regexp` gives them
/// to it: `(key in lowercase, value)`, the last value of a key set more than once, every
/// `maintenance.repo`, and `remote.<name>.promisor` of each remote. The booleans as `true` /
/// `false`, as `ops::is_true` reads them. A string key set without a value (git reads it as
/// `true`, gitoxide gives no text) is left to git.
pub fn speedup_config(root: &str) -> InprocResult<Vec<(String, String)>> {
    let repo = open(root)?;
    let snapshot = repo.config_snapshot();
    let mut out = Vec::new();
    for key in ["core.commitGraph", "core.fsmonitor", "core.untrackedCache"] {
        if let Some(value) = snapshot.string(key) {
            if value.is_empty() {
                return Err(format!("{key} without a value"));
            }
            out.push((key.to_ascii_lowercase(), lossy(value.as_ref())));
        }
    }
    for key in ["core.sparseCheckout", "feature.manyFiles"] {
        if let Some(value) = snapshot.try_boolean(key).map_err(err)? {
            out.push((key.to_ascii_lowercase(), value.to_string()));
        }
    }
    for value in snapshot
        .plumbing()
        .strings("maintenance.repo")
        .unwrap_or_default()
    {
        if value.is_empty() {
            return Err("maintenance.repo without a value".into());
        }
        out.push(("maintenance.repo".to_string(), lossy(value.as_ref())));
    }
    for name in repo.remote_names() {
        let key = format!("remote.{}.promisor", lossy(name.as_ref()));
        if let Some(value) = snapshot.try_boolean(key.as_str()).map_err(err)? {
            out.push((key.to_ascii_lowercase(), value.to_string()));
        }
    }
    Ok(out)
}

/// The remotes of the repository at `root` with their `remote.<name>.url` (`None` without
/// one), and the remote its checked-out branch follows (`branch.<name>.remote`): what git picks
/// its default remote from ([`crate::git::submodule_url::RemoteSetup`]).
pub fn remote_setup(root: &str) -> InprocResult<crate::git::submodule_url::RemoteSetup> {
    let repo = open(root)?;
    let snapshot = repo.config_snapshot();
    let branch = repo.head_name().map_err(err)?.and_then(|name| {
        lossy(name.as_bstr())
            .strip_prefix("refs/heads/")
            .map(str::to_string)
    });
    let branch_remote = branch.and_then(|branch| {
        snapshot
            .string(format!("branch.{branch}.remote").as_str())
            .map(|value| lossy(value.as_ref()))
    });
    let remotes = repo
        .remote_names()
        .iter()
        .map(|name| {
            let name = lossy(name.as_ref());
            let url = snapshot
                .string(format!("remote.{name}.url").as_str())
                .map(|value| lossy(value.as_ref()));
            (name, url)
        })
        .collect();
    Ok(crate::git::submodule_url::RemoteSetup {
        remotes,
        branch_remote,
    })
}

/// `git symbolic-ref --quiet HEAD` without its `refs/heads/`: the checked-out branch's name,
/// `None` when HEAD is detached. Never git's `--short` form, which keeps a prefix when a tag (or
/// a reference `refs/x`, looked up before `refs/heads/x`) has the same name (`heads/x`): every caller wants the branch's own
/// name, to build `refs/heads/<name>`, read `branch.<name>.*` or compare it with a branch.
pub fn head_branch(root: &str) -> InprocResult<Option<String>> {
    let repo = open(root)?;
    let Some(name) = repo.head_name().map_err(err)? else {
        return Ok(None);
    };
    let full = lossy(name.as_bstr());
    match full.strip_prefix("refs/heads/") {
        Some(branch) => Ok(Some(branch.to_string())),
        None => Err(format!("HEAD points to {full}")),
    }
}

/// `git for-each-ref --points-at <rev> --format=%(refname) refs/heads refs/remotes`: the full
/// names of the branches whose commit `rev` (a reference name or object id) is, sorted.
pub fn branches_at(root: &str, rev: &str) -> InprocResult<Vec<String>> {
    let repo = open(root)?;
    let target = match gix::ObjectId::from_hex(rev.as_bytes()) {
        Ok(id) => id,
        Err(_) => match repo.try_find_reference(rev).map_err(err)? {
            Some(mut reference) => reference.peel_to_id().map_err(err)?.detach(),
            None => return Ok(Vec::new()),
        },
    };
    let platform = repo.references().map_err(err)?;
    let mut names = Vec::new();
    for prefix in ["refs/heads/", "refs/remotes/"] {
        for reference in platform.prefixed(prefix).map_err(err)? {
            let mut reference = reference.map_err(err)?;
            // Peeling a symbolic reference (`origin/HEAD`) turns it into its target: name first.
            let name = lossy(reference.name().as_bstr());
            let direct = reference.target().try_id().map(ToOwned::to_owned);
            let peeled = reference.peel_to_id().map_err(err)?.detach();
            if direct == Some(target) || peeled == target {
                names.push(name);
            }
        }
    }
    names.sort();
    Ok(names)
}

/// `git for-each-ref --format=%(refname) <prefix>`: the full names of the references under `prefix`
/// (`refs/tags/`), in no order.
pub(crate) fn reference_names(root: &str, prefix: &str) -> InprocResult<Vec<String>> {
    let repo = open(root)?;
    let platform = repo.references().map_err(err)?;
    let mut names = Vec::new();
    for reference in platform
        .prefixed(prefix.as_bytes().as_bstr())
        .map_err(err)?
    {
        names.push(lossy(reference.map_err(err)?.name().as_bstr()));
    }
    Ok(names)
}

fn tree_of<'r>(repo: &'r gix::Repository, spec: Option<&str>) -> InprocResult<gix::Tree<'r>> {
    match spec {
        None => Ok(repo.empty_tree()),
        Some(spec) => repo
            .rev_parse_single(spec)
            .map_err(err)?
            .object()
            .map_err(err)?
            .peel_to_tree()
            .map_err(err),
    }
}

/// `git diff-tree -r --name-status` between two revisions (`None` is the empty tree), without
/// rename detection, in the order git lists them.
fn changed_files(
    repo: &gix::Repository,
    from: Option<&str>,
    to: &str,
) -> InprocResult<Vec<FileChange>> {
    let old = tree_of(repo, from)?;
    let new = tree_of(repo, Some(to))?;
    let mut recorder = gix::diff::tree::Recorder::default();
    gix::diff::tree(
        gix::objs::TreeRefIter::from_bytes(&old.data, old.id.kind()),
        gix::objs::TreeRefIter::from_bytes(&new.data, new.id.kind()),
        gix::diff::tree::State::default(),
        &repo.objects,
        &mut recorder,
    )
    .map_err(err)?;

    use gix::diff::tree::recorder::Change;
    // The recorder lists a directory's entries after its siblings; git walks depth first, which
    // is the byte order of the full paths.
    let mut records = recorder.records;
    let path_of = |change: &Change| match change {
        Change::Addition { path, .. }
        | Change::Deletion { path, .. }
        | Change::Modification { path, .. } => path.clone(),
    };
    records.sort_by_cached_key(path_of);
    let mut out = Vec::new();
    for change in records {
        let (status, mode, path) = match change {
            Change::Addition {
                entry_mode, path, ..
            } => ("A", entry_mode, path),
            Change::Deletion {
                entry_mode, path, ..
            } => ("D", entry_mode, path),
            Change::Modification {
                previous_entry_mode,
                entry_mode,
                path,
                ..
            } => {
                if previous_entry_mode.is_tree() != entry_mode.is_tree() {
                    // A file replaced by a directory or the reverse: git lists a deletion and
                    // additions; leave that rare case to git.
                    return Err("type change between file and directory".into());
                }
                (
                    modification_status(previous_entry_mode, entry_mode),
                    entry_mode,
                    path,
                )
            }
        };
        if mode.is_tree() {
            continue;
        }
        out.push(FileChange {
            status: status.to_string(),
            path: lossy(path.as_bstr()),
            old_path: None,
        });
    }
    Ok(out)
}

/// `M`, or `T` when the kind of entry changed (file, symlink, submodule); an executable bit
/// alone is still `M`, like git.
fn modification_status(before: EntryMode, after: EntryMode) -> &'static str {
    let kind = |mode: EntryMode| match mode.kind() {
        EntryKind::BlobExecutable => EntryKind::Blob,
        other => other,
    };
    if kind(before) == kind(after) {
        "M"
    } else {
        "T"
    }
}

/// The bytes of `path` in `from` and in `to` together, read from the objects' headers without
/// their content: what [`tree_file_diff`] would read. A side without the file counts 0.
pub fn tree_file_sizes(root: &str, from: Option<&str>, to: &str, path: &str) -> InprocResult<u64> {
    let repo = open(root)?;
    let mut total = 0;
    for spec in [from, Some(to)] {
        let tree = tree_of(&repo, spec)?;
        if let Some(entry) = tree.lookup_entry_by_path(path).map_err(err)?
            && entry.mode().is_blob()
        {
            total += repo.find_header(entry.object_id()).map_err(err)?.size();
        }
    }
    Ok(total)
}

/// The unified diff of one path between two revisions (`None` is the empty tree), as
/// `git diff -U5 --no-color --no-ext-diff --submodule=short <from> <to> -- <path>` prints it.
pub fn tree_file_diff(
    root: &str,
    from: Option<&str>,
    to: &str,
    path: &str,
) -> InprocResult<String> {
    let repo = open(root)?;
    reproducible_diff_config(&repo)?;
    let old_tree = tree_of(&repo, from)?;
    let new_tree = tree_of(&repo, Some(to))?;
    let old = old_tree.lookup_entry_by_path(path).map_err(err)?;
    let new = new_tree.lookup_entry_by_path(path).map_err(err)?;
    let old = old.map(|e| (e.object_id(), e.mode()));
    let new = new.map(|e| (e.object_id(), e.mode()));
    let (old, new) = match (old, new) {
        (None, None) => return Ok(String::new()),
        (Some((old_id, _)), Some((new_id, _))) if old_id == new_id => {
            // Same content; git prints only a mode change, which carries no hunk.
            return Err("mode-only change".into());
        }
        pair => pair,
    };
    if old.is_some_and(|(_, m)| m.is_tree()) || new.is_some_and(|(_, m)| m.is_tree()) {
        return Err("path is a directory on one side".into());
    }
    let is_gitlink =
        |side: Option<(gix::ObjectId, EntryMode)>| side.is_some_and(|(_, m)| m.is_commit());
    if is_gitlink(old) || is_gitlink(new) {
        if old.is_some() && new.is_some() && is_gitlink(old) != is_gitlink(new) {
            return Err("type change to or from a submodule".into());
        }
        return submodule_diff(&repo, path, old.map(|s| s.0), new.map(|s| s.0)).map(text_of);
    }
    if let (Some((_, old_mode)), Some((_, new_mode))) = (old, new)
        && old_mode.is_link() != new_mode.is_link()
    {
        return Err("type change between file and symlink".into());
    }

    let context = crate::ops::diff_context_lines();
    blob_diff(&repo, path, old, new, false, context).map(text_of)
}

/// A diff as text, what is not UTF-8 in it shown as U+FFFD.
fn text_of(diff: Vec<u8>) -> String {
    String::from_utf8(diff).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// Which two versions of a file a working-tree diff compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorktreeDiff {
    /// `git diff --cached`: `HEAD` against the index.
    Staged,
    /// `git diff`: the index against the working tree.
    Unstaged,
    /// `git diff HEAD`: `HEAD` against the working tree.
    Head,
    /// `git diff --no-index /dev/null <path>`: an untracked file as a new one.
    Untracked,
}

/// The unified diff of one working-tree path, as `get_file_diff_cli` prints it for the
/// matching source: `git diff -U5 --no-color --no-ext-diff --submodule=short [--cached|HEAD]`.
/// Conflicted, intent-to-add and submodule paths in the working tree are left to git.
pub fn worktree_file_diff(root: &str, which: WorktreeDiff, path: &str) -> InprocResult<String> {
    worktree_file_diff_bytes(root, which, path, crate::ops::diff_context_lines()).map(text_of)
}

/// Whether the diff of `path` git shows is of what a program makes of the file (`textconv`), not of
/// the file: its `diff=<name>` attribute names a driver the configuration gives one.
pub(crate) fn shown_converted(root: &str, path: &str) -> InprocResult<bool> {
    let repo = open(root)?;
    let mut cache = repo
        .diff_resource_cache(
            gix::diff::blob::pipeline::Mode::ToGit,
            gix::diff::blob::pipeline::WorktreeRoots::default(),
        )
        .map_err(err)?;
    let mut attributes = cache.attr_stack.selected_attribute_matches(["diff"]);
    let entry = cache
        .attr_stack
        .at_entry(path.as_bytes().as_bstr(), None, &repo.objects)
        .map_err(err)?;
    if !entry.matching_attributes(&mut attributes) {
        return Ok(false);
    }
    let config = repo.config_snapshot();
    Ok(attributes
        .iter_selected()
        .any(|found| match found.assignment.state {
            gix::attrs::StateRef::Value(name) => {
                let key = format!("diff.{}.textconv", lossy(name.as_bstr()));
                config
                    .string(key.as_str())
                    .is_some_and(|program| !program.is_empty())
            }
            _ => false,
        }))
}

/// Whether the index has `path`.
pub(crate) fn is_tracked(root: &str, path: &str) -> InprocResult<bool> {
    let repo = open_without_references(root)?;
    let index = index_of(&repo)?;
    Ok(index.entry_range(path.as_bytes().as_bstr()).is_some())
}

/// Whether git takes a file's executable bit from the disk (`core.fileMode`).
pub(crate) fn executable_bit_counts(root: &str) -> InprocResult<bool> {
    Ok(open(root)?
        .filesystem_options()
        .map_err(err)?
        .executable_bit)
}

/// [`worktree_file_diff`] in the file's own bytes, with `context` lines around each change.
pub(crate) fn worktree_file_diff_bytes(
    root: &str,
    which: WorktreeDiff,
    path: &str,
    context: u32,
) -> InprocResult<Vec<u8>> {
    let repo = open(root)?;
    reproducible_diff_config(&repo)?;
    let rela_path: &BStr = path.as_bytes().as_bstr();
    let index = index_of(&repo)?;
    let staged = || -> InprocResult<Option<(gix::ObjectId, EntryMode)>> {
        let Some(range) = index.entry_range(rela_path) else {
            return Ok(None);
        };
        let entries = &index.entries()[range];
        let [entry] = entries else {
            return Err("conflicted path".into());
        };
        if entry.stage() != gix::index::entry::Stage::Unconflicted {
            return Err("conflicted path".into());
        }
        if entry
            .flags
            .contains(gix::index::entry::Flags::INTENT_TO_ADD)
        {
            return Err("intent-to-add entry".into());
        }
        let mode = entry
            .mode
            .to_tree_entry_mode()
            .ok_or("sparse directory entry")?;
        Ok(Some((entry.id, mode)))
    };
    let head = || -> InprocResult<Option<(gix::ObjectId, EntryMode)>> {
        let Some(id) = repo.head_tree_id().ok() else {
            return Ok(None); // unborn branch
        };
        let tree = repo.find_tree(id).map_err(err)?;
        let entry = tree.lookup_entry_by_path(path).map_err(err)?;
        Ok(entry.map(|e| (e.object_id(), e.mode())))
    };
    // The working-tree file, with the mode git would record for it. A known side's mode
    // stands in where the filesystem can't tell (no executable bit or symlinks on Windows).
    let worktree = |known: Option<(gix::ObjectId, EntryMode)>| -> InprocResult<Option<(gix::ObjectId, EntryMode)>> {
        let full = repo.workdir().ok_or("no working tree")?.join(path);
        let meta = match std::fs::symlink_metadata(&full) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(err(e)),
        };
        if meta.is_dir() || known.is_some_and(|(_, m)| m.is_commit()) {
            return Err("directory or submodule in the working tree".into());
        }
        let caps = repo.filesystem_options().map_err(err)?;
        let known_kind = known.map(|(_, m)| m.kind());
        let kind = if meta.file_type().is_symlink()
            || (!caps.symlink && known_kind == Some(EntryKind::Link))
        {
            EntryKind::Link
        } else if caps.executable_bit {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if meta.permissions().mode() & 0o100 != 0 {
                    EntryKind::BlobExecutable
                } else {
                    EntryKind::Blob
                }
            }
            #[cfg(not(unix))]
            {
                known_kind.unwrap_or(EntryKind::Blob)
            }
        } else {
            match known_kind {
                Some(EntryKind::BlobExecutable) => EntryKind::BlobExecutable,
                _ => EntryKind::Blob,
            }
        };
        Ok(Some((gix::ObjectId::null(repo.object_hash()), EntryMode::from(kind))))
    };

    let (old, new) = match which {
        WorktreeDiff::Staged => (head()?, staged()?),
        WorktreeDiff::Unstaged => {
            let old = staged()?;
            if old.is_none() {
                // Not in the index: git prints nothing for it.
                return Ok(Vec::new());
            }
            (old, worktree(old)?)
        }
        WorktreeDiff::Head => {
            if repo.head_tree_id().is_err() {
                // An unborn branch: git diffs against the empty tree (`ops` does, since
                // `git diff HEAD` fails there), with headers this reader doesn't write.
                return Err("unborn branch".into());
            }
            let old = head()?;
            if old.is_none() && staged()?.is_none() {
                return Ok(Vec::new());
            }
            (old, worktree(old.or(staged()?))?)
        }
        WorktreeDiff::Untracked => (None, worktree(None)?),
    };
    match (old, new) {
        (None, None) => return Ok(Vec::new()),
        (Some((a, _)), Some((b, _))) if a == b => return Err("mode-only change".into()),
        _ => {}
    }
    let is_gitlink =
        |side: Option<(gix::ObjectId, EntryMode)>| side.is_some_and(|(_, m)| m.is_commit());
    if is_gitlink(old) || is_gitlink(new) {
        if which != WorktreeDiff::Staged
            || (old.is_some() && new.is_some() && is_gitlink(old) != is_gitlink(new))
        {
            return Err("submodule".into());
        }
        return submodule_diff(&repo, path, old.map(|s| s.0), new.map(|s| s.0));
    }
    if let (Some((_, a)), Some((_, b))) = (old, new)
        && a.is_link() != b.is_link()
    {
        return Err("type change between file and symlink".into());
    }
    let raw_worktree = which == WorktreeDiff::Untracked;
    blob_diff(&repo, path, old, new, raw_worktree, context)
}

/// The file at `path` on disk as git would store it (`autocrlf`, `eol`, clean filters), as `git diff`
/// compares it. A binary file is left to git.
pub(crate) fn file_as_stored(root: &str, path: &str) -> InprocResult<Vec<u8>> {
    let repo = open(root)?;
    let workdir = repo.workdir().ok_or("no working tree")?.to_path_buf();
    let raw = std::fs::read(workdir.join(path)).map_err(err)?;
    let roots = gix::diff::blob::pipeline::WorktreeRoots {
        old_root: None,
        new_root: Some(workdir),
    };
    let mut cache = repo
        .diff_resource_cache(gix::diff::blob::pipeline::Mode::ToGit, roots)
        .map_err(err)?;
    let on_disk = gix::ObjectId::null(repo.object_hash());
    for (id, side) in [
        (None, gix::diff::blob::ResourceKind::OldOrSource),
        (
            Some(on_disk),
            gix::diff::blob::ResourceKind::NewOrDestination,
        ),
    ] {
        let path: &BStr = path.as_bytes().as_bstr();
        cache
            .set_resource(id, EntryKind::Blob, path, side, &repo.objects)
            .map_err(err)?;
    }
    let prepared = cache.prepare_diff().map_err(err)?;
    let stored = prepared
        .new
        .data
        .as_slice()
        .ok_or("a binary file")?
        .to_vec();
    if stored == raw || !index_has_cr(&repo, path)? {
        return Ok(stored);
    }
    // git leaves the `\r\n` of a file that has them in the index alone, unless `.gitattributes` says it is
    // text; gitoxide takes them away in both.
    let names = [
        "text",
        "eol",
        "crlf",
        "filter",
        "ident",
        "working-tree-encoding",
    ];
    let mut attributes = cache.attr_stack.selected_attribute_matches(names);
    let entry = cache
        .attr_stack
        .at_entry(path.as_bytes().as_bstr(), None, &repo.objects)
        .map_err(err)?;
    entry.matching_attributes(&mut attributes);
    let (mut guessed, mut text) = (false, false);
    for found in attributes.iter_selected() {
        use gix::attrs::StateRef;
        let state = found.assignment.state;
        if matches!(state, StateRef::Unspecified) {
            continue;
        }
        match (found.assignment.name.as_str(), state) {
            ("text", StateRef::Value(value)) if value.as_bstr() == "auto" => guessed = true,
            ("text", StateRef::Set) | ("eol", _) => text = true,
            _ => return Err("CRLF in the indexed version of a converted file".into()),
        }
    }
    // `eol` alone says text; beside `text=auto` git still guesses.
    Ok(if text && !guessed { stored } else { raw })
}

fn index_has_cr(repo: &Repo, path: &str) -> InprocResult<bool> {
    let index = index_of(repo)?;
    let Some(entry) = index.entry_by_path(path.as_bytes().as_bstr()) else {
        return Ok(false);
    };
    let blob = repo.find_blob(entry.id).map_err(err)?;
    Ok(blob.data.contains(&b'\r'))
}

/// The diff of `path` between two sides, each a blob or link by id, or with a null id the
/// file in the working tree, converted the way git stores it (`autocrlf`, `eol`, clean filters)
/// like `git diff` does. With `raw_worktree`, the working-tree file must need no conversion,
/// since `git diff --no-index` (used for untracked files) shows it as it is.
fn blob_diff(
    repo: &Repo,
    path: &str,
    old: Option<(gix::ObjectId, EntryMode)>,
    new: Option<(gix::ObjectId, EntryMode)>,
    raw_worktree: bool,
    context: u32,
) -> InprocResult<Vec<u8>> {
    let new_in_worktree = new.is_some_and(|(id, _)| id.is_null());
    let roots = gix::diff::blob::pipeline::WorktreeRoots {
        old_root: None,
        new_root: new_in_worktree
            .then(|| repo.workdir().map(std::path::Path::to_path_buf))
            .flatten(),
    };
    let mut cache = repo
        .diff_resource_cache(gix::diff::blob::pipeline::Mode::ToGit, roots)
        .map_err(err)?;
    let blob_kind =
        |side: Option<(gix::ObjectId, EntryMode)>| side.map_or(EntryKind::Blob, |(_, m)| m.kind());
    let rela_path: &BStr = path.as_bytes().as_bstr();
    // A named diff driver (`diff=cpp`, `diff=python`, ...) brings git's function-name rules
    // for that language, built in or configured, which this reader doesn't apply.
    let mut attributes = cache.attr_stack.selected_attribute_matches(["diff"]);
    let entry = cache
        .attr_stack
        .at_entry(rela_path, None, &repo.objects)
        .map_err(err)?;
    if entry.matching_attributes(&mut attributes)
        && attributes
            .iter_selected()
            .any(|m| matches!(m.assignment.state, gix::attrs::StateRef::Value(_)))
    {
        return Err("a named diff driver".into());
    }
    cache
        .set_resource(
            old.map(|s| s.0),
            blob_kind(old),
            rela_path,
            gix::diff::blob::ResourceKind::OldOrSource,
            &repo.objects,
        )
        .map_err(err)?;
    cache
        .set_resource(
            new.map(|s| s.0),
            blob_kind(new),
            rela_path,
            gix::diff::blob::ResourceKind::NewOrDestination,
            &repo.objects,
        )
        .map_err(err)?;
    let prepared = cache.prepare_diff().map_err(err)?;

    if new_in_worktree {
        let old_data = prepared.old.data.as_slice();
        let new_data = prepared.new.data.as_slice();
        let converted = match new_data {
            Some(data) => {
                let full = repo.workdir().ok_or("no working tree")?.join(path);
                let is_link = std::fs::symlink_metadata(&full).is_ok_and(|m| m.is_symlink());
                !is_link && std::fs::read(&full).map_err(err)? != data
            }
            None => false,
        };
        if converted && raw_worktree {
            return Err("the untracked file would be converted".into());
        }
        if converted && index_has_cr(repo, path)? {
            // With `autocrlf` or `text=auto`, git leaves CRLF alone in a file whose indexed
            // version already has CRs; gix converts it anyway.
            return Err("CRLF in the indexed version".into());
        }
        if old.is_some() && old_data.is_some() && old_data == new_data {
            // Only the stat data or the mode changed: git prints no hunk.
            return match old.zip(new) {
                Some(((_, a), (_, b))) if a == b => Ok(Vec::new()),
                _ => Err("mode-only change".into()),
            };
        }
    }

    // The blob the file on disk would be, as git says: it tells whether the file is the one shown.
    let new = match (new, prepared.new.data.as_slice()) {
        (Some((id, mode)), Some(data)) if id.is_null() => {
            let hash = repo.object_hash();
            let id = gix::objs::compute_hash(hash, gix::objs::Kind::Blob, data).map_err(err)?;
            Some((id, mode))
        }
        _ => new,
    };
    let mut out = file_header(repo, path, old, new).into_bytes();
    match prepared.operation {
        Operation::SourceOrDestinationIsBinary => {
            let a = if old.is_some() {
                format!("a/{path}")
            } else {
                "/dev/null".into()
            };
            let b = if new.is_some() {
                format!("b/{path}")
            } else {
                "/dev/null".into()
            };
            out.extend_from_slice(format!("Binary files {a} and {b} differ\n").as_bytes());
            Ok(out)
        }
        Operation::NeitherExists => Err("neither side exists".into()),
        Operation::ExternalCommand { .. } => Err("an external diff driver is configured".into()),
        Operation::InternalDiff { algorithm, .. } => {
            if prepared.old_or_new_is_derived {
                return Err("a textconv filter is configured".into());
            }
            let old_data = prepared.old.data.as_slice().unwrap_or_default();
            let new_data = prepared.new.data.as_slice().unwrap_or_default();
            let hunks = unified_hunks(
                algorithm,
                HunkOptions::of(repo),
                old_data,
                new_data,
                context,
            )?;
            // git prints `---` and `+++` only above hunks: an empty file added or deleted has
            // no `--- /dev/null`, which is how a patch of selected lines tells a new file.
            if !hunks.is_empty() {
                out.extend_from_slice(side_lines(path, old.is_some(), new.is_some()).as_bytes());
                out.extend_from_slice(&hunks);
            }
            Ok(out)
        }
    }
}

/// The `--- a/path` and `+++ b/path` lines above the hunks.
fn side_lines(path: &str, old: bool, new: bool) -> String {
    let side = |present: bool, prefix: &str| {
        if present {
            format!("{prefix}{path}")
        } else {
            "/dev/null".to_string()
        }
    };
    format!("--- {}\n+++ {}\n", side(old, "a/"), side(new, "b/"))
}

/// Declines when the configuration asks for hunks this reader doesn't compute like git:
/// another algorithm than Myers, minimal or histogram (gitoxide quietly runs histogram for
/// `patience`), or hunks joined further apart than the context (`diff.interHunkContext`).
/// Options that only change the header lines (`diff.noprefix`, `core.abbrev`, ...) don't
/// matter: the diff view and the patch of selected lines skip those lines.
fn reproducible_diff_config(repo: &gix::Repository) -> InprocResult<()> {
    let config = repo.config_snapshot();
    if let Some(algorithm) = config.string("diff.algorithm") {
        let known = ["myers", "default", "minimal", "histogram"];
        if !known
            .iter()
            .any(|name| algorithm.eq_ignore_ascii_case(name.as_bytes()))
        {
            return Err(format!("diff.algorithm {algorithm}"));
        }
    }
    if config.integer("diff.interHunkContext").unwrap_or(0) != 0 {
        return Err("diff.interHunkContext is set".into());
    }
    Ok(())
}

/// The `diff --git` header lines. The diff view and the patch of selected lines skip them (a
/// patch only looks for `--- /dev/null`), so they only need to look like git's: ids are cut to
/// 7 digits and paths are not quoted.
fn file_header(
    repo: &gix::Repository,
    path: &str,
    old: Option<(gix::ObjectId, EntryMode)>,
    new: Option<(gix::ObjectId, EntryMode)>,
) -> String {
    let short = |id: Option<gix::ObjectId>| {
        id.unwrap_or_else(|| gix::ObjectId::null(repo.object_hash()))
            .to_hex_with_len(7)
            .to_string()
    };
    let mut out = format!("diff --git a/{path} b/{path}\n");
    match (old, new) {
        (None, Some((id, mode))) => {
            out.push_str(&format!(
                "new file mode {}\nindex {}..{}\n",
                mode.kind().as_octal_str(),
                short(None),
                short(Some(id))
            ));
        }
        (Some((id, mode)), None) => {
            out.push_str(&format!(
                "deleted file mode {}\nindex {}..{}\n",
                mode.kind().as_octal_str(),
                short(Some(id)),
                short(None)
            ));
        }
        (Some((old_id, old_mode)), Some((new_id, new_mode))) => {
            if old_mode == new_mode {
                out.push_str(&format!(
                    "index {}..{} {}\n",
                    short(Some(old_id)),
                    short(Some(new_id)),
                    new_mode.kind().as_octal_str()
                ));
            } else {
                out.push_str(&format!(
                    "old mode {}\nnew mode {}\nindex {}..{}\n",
                    old_mode.kind().as_octal_str(),
                    new_mode.kind().as_octal_str(),
                    short(Some(old_id)),
                    short(Some(new_id))
                ));
            }
        }
        (None, None) => {}
    }
    out
}

/// `--submodule=short`: the gitlink's commit as a one-line file.
fn submodule_diff(
    repo: &gix::Repository,
    path: &str,
    old: Option<gix::ObjectId>,
    new: Option<gix::ObjectId>,
) -> InprocResult<Vec<u8>> {
    let mode = EntryMode::from(EntryKind::Commit);
    let mut out = file_header(
        repo,
        path,
        old.map(|id| (id, mode)),
        new.map(|id| (id, mode)),
    );
    out.push_str(&side_lines(path, old.is_some(), new.is_some()));
    let range = |side: Option<gix::ObjectId>| if side.is_some() { "1" } else { "0,0" };
    out.push_str(&format!("@@ -{} +{} @@\n", range(old), range(new)));
    if let Some(id) = old {
        out.push_str(&format!("-Subproject commit {id}\n"));
    }
    if let Some(id) = new {
        out.push_str(&format!("+Subproject commit {id}\n"));
    }
    Ok(out.into_bytes())
}

/// More entries than this whose stat data is stale (after a checkout by another tool, or a
/// `touch`) send the status to git, which rewrites the index so later reads are fast again.
const STALE_STAT_LIMIT: usize = 64;

/// What a path of the working tree is on disk, looked at once for the status
/// ([`FoldersOnDisk`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum OnDisk {
    Missing,
    Folder,
    /// A file or a link.
    Other,
}

/// The folders of the working tree looked at for one status, by path from its top: the reads of
/// [`skip_worktree_file_on_disk`] and [`entries_to_walk_skip_worktree_folders`] share them.
type FoldersOnDisk = std::collections::HashMap<Vec<u8>, OnDisk>;

/// What `relative` is under `workdir`, from `folders` or looked at (and kept there). A path the
/// system can't name can't be on disk under that name.
fn folder_on_disk(
    workdir: &std::path::Path,
    folders: &mut FoldersOnDisk,
    relative: &[u8],
) -> OnDisk {
    if let Some(&kind) = folders.get(relative) {
        return kind;
    }
    let kind = match gix::path::from_byte_slice(relative).map(|path| workdir.join(path)) {
        Ok(path) => match path.symlink_metadata() {
            Ok(meta) if meta.is_dir() => OnDisk::Folder,
            Ok(_) => OnDisk::Other,
            Err(_) => OnDisk::Missing,
        },
        Err(_) => OnDisk::Missing,
    };
    folders.insert(relative.to_vec(), kind);
    kind
}

/// Whether the file of a `skip-worktree` entry is on disk, as git's
/// `clear_skip_worktree_from_present_files` looks for it: a folder found missing answers for
/// every entry under it, so a cone-mode checkout costs one probe per folder left out (the
/// entries are sorted by path), not one per file. The folders looked at are kept in `folders`.
fn skip_worktree_file_on_disk(
    workdir: &std::path::Path,
    index: &gix::index::State,
    folders: &mut FoldersOnDisk,
) -> bool {
    use gix::index::entry::Flags;
    let mut missing: Option<Vec<u8>> = None; // "folder/" known to be missing
    let on_disk = |relative: &[u8]| {
        gix::path::from_byte_slice(relative)
            .map(|path| workdir.join(path).symlink_metadata().is_ok())
            // A path the OS can't name can't be on disk under that name; git keeps its bit.
            .unwrap_or(false)
    };
    for entry in index.entries() {
        if !entry.flags.contains(Flags::SKIP_WORKTREE) {
            continue;
        }
        let path: &[u8] = entry.path(index);
        if missing.as_ref().is_some_and(|dir| path.starts_with(dir)) {
            continue;
        }
        // The first missing folder from the top, if any.
        let mut gone = None;
        for (i, _) in path.iter().enumerate().filter(|(_, b)| **b == b'/') {
            let folder = &path[..i];
            if folder_on_disk(workdir, folders, folder) == OnDisk::Missing {
                gone = Some(path[..=i].to_vec());
                break;
            }
        }
        match gone {
            Some(dir) => missing = Some(dir),
            None if on_disk(path) => return true,
            None => {}
        }
    }
    false
}

/// The entries of `index` to mark `UPTODATE` so that gitoxide's walk of the working tree lists
/// the untracked files of every folder on disk, as git does (the invariant generator's class 11,
/// restructuring plan, phase 4).
///
/// gitoxide (gix-dir 0.32 and 0.33, `resolve_file_type_with_index`) takes a folder whose entries in the
/// index, two or more, are all `skip-worktree` and none `UPTODATE` for one a non-cone sparse
/// checkout leaves out, and lists nothing under it. git lists the untracked files there, sparse
/// checkout or not. `UPTODATE` is a flag of the index in memory, never on disk, and gitoxide
/// compares neither an `UPTODATE` nor a `skip-worktree` entry with the disk: one such entry
/// under a folder makes the walk go into it, and changes nothing else for an entry that is not a
/// folder on disk under a folder that is one (the walk looks at the index only for what is on
/// disk). So for each such folder that is a folder on disk, deepest first, one file of it whose
/// folders up to the top are folders on disk (no link among them) and that is not one itself,
/// unless an entry marked for a folder under it already is. `Err` when it can't be made so: such a folder that is a file or a link
/// on disk now (git lists it as untracked, gitoxide not), or one where no file fits.
///
/// One pass over the entries, from the top. A folder is looked at on disk only when its first
/// entry is `skip-worktree` (otherwise it can't be such a folder), once; the entries under a
/// folder missing from the disk (those a sparse checkout leaves out) are passed over by a binary
/// search. Not called in a repository without a `skip-worktree` entry, nor with
/// `core.ignoreCase`, where gitoxide passes over no such folder.
///
/// With `assumed_too`, an `assume-unchanged` entry counts as `skip-worktree`: the walk takes it
/// for one ([`index_to_walk`]).
fn entries_to_walk_skip_worktree_folders(
    workdir: &std::path::Path,
    index: &gix::index::State,
    folders: &mut FoldersOnDisk,
    assumed_too: bool,
) -> InprocResult<Vec<usize>> {
    use gix::index::entry::{Flags, Mode};
    let entries = index.entries();
    let skipped_flags = if assumed_too {
        Flags::SKIP_WORKTREE | Flags::ASSUME_VALID
    } else {
        Flags::SKIP_WORKTREE
    };
    let full =
        |relative: &[u8]| gix::path::from_byte_slice(relative).map(|path| workdir.join(path));
    /// A folder of the walk: the prefix (`len` bytes) of the path of its first entry, `start`.
    struct Open {
        start: usize,
        len: usize,
        all_skipped: bool,
        /// Its kind on disk, looked at only when its first entry is `skip-worktree`.
        on_disk: Option<OnDisk>,
    }
    let mut open: Vec<Open> = Vec::new();
    let mut marked: std::collections::BTreeSet<usize> = Default::default();
    // A folder that `open` closes at `end`: when it is one gitoxide would pass over and it is a
    // folder on disk, an entry of it is marked (one of a folder under it may be already).
    let close = |folder: Open,
                 end: usize,
                 marked: &mut std::collections::BTreeSet<usize>,
                 folders: &mut FoldersOnDisk|
     -> InprocResult<()> {
        if !folder.all_skipped || end - folder.start < 2 {
            return Ok(());
        }
        match folder.on_disk {
            Some(OnDisk::Folder) => {}
            Some(OnDisk::Other) => {
                return Err("a file where a folder of skip-worktree files is".into());
            }
            Some(OnDisk::Missing) | None => return Ok(()),
        }
        if marked.range(folder.start..end).next().is_some() {
            return Ok(());
        }
        let fits = (folder.start..end).find(|&at| {
            let entry = &entries[at];
            if !matches!(
                entry.mode,
                Mode::FILE | Mode::FILE_EXECUTABLE | Mode::SYMLINK
            ) {
                return false;
            }
            let path: &[u8] = entry.path(index);
            // Every folder above it a folder on disk, not a link to one (gitoxide would walk
            // through the link: a link is a row of its own in git), each looked at once.
            let through_folders = path
                .iter()
                .enumerate()
                .filter(|(_, b)| **b == b'/')
                .all(|(at, _)| folder_on_disk(workdir, folders, &path[..at]) == OnDisk::Folder);
            through_folders
                && full(path).is_ok_and(|file| !file.symlink_metadata().is_ok_and(|m| m.is_dir()))
        });
        match fits {
            Some(at) => {
                marked.insert(at);
                Ok(())
            }
            None => Err("a folder of skip-worktree entries that are folders on disk".into()),
        }
    };
    let mut at = 0;
    while at < entries.len() {
        let entry = &entries[at];
        let path: &[u8] = entry.path(index);
        let skipped = entry.flags.intersects(skipped_flags);
        while let Some(last) = open.last() {
            let folder = &entries[last.start].path(index)[..last.len];
            if path.len() > last.len && path.starts_with(folder) && path[last.len] == b'/' {
                break;
            }
            let last = open.pop().expect("just looked at");
            close(last, at, &mut marked, folders)?;
        }
        let from = open.last().map_or(0, |last| last.len + 1);
        // "folder/" not on disk: nothing under it is walked, its entries are passed over.
        let mut missing: Option<&[u8]> = None;
        for (slash, _) in path[from..].iter().enumerate().filter(|(_, b)| **b == b'/') {
            let len = from + slash;
            let on_disk = if skipped {
                match folder_on_disk(workdir, folders, &path[..len]) {
                    OnDisk::Missing => {
                        missing = Some(&path[..=len]);
                        break;
                    }
                    kind => Some(kind),
                }
            } else {
                None
            };
            open.push(Open {
                start: at,
                len,
                all_skipped: true,
                on_disk,
            });
        }
        if let Some(gone) = missing {
            // By a search of the sorted entries, not one by one: a sparse checkout leaves most of
            // them there. An entry not skipped among them (a tracked file deleted with its
            // folder) is not looked for: at worst a folder above that gitoxide walks anyway gets
            // an entry marked, which changes nothing, or the status goes to git.
            at = index
                .prefixed_entries_range(gone.into())
                .map_or(at + 1, |range| range.end.max(at + 1));
            continue;
        }
        if !skipped {
            for folder in open.iter_mut().rev() {
                if !folder.all_skipped {
                    break;
                }
                folder.all_skipped = false;
            }
        }
        at += 1;
    }
    while let Some(last) = open.pop() {
        close(last, entries.len(), &mut marked, folders)?;
    }
    Ok(marked.into_iter().collect())
}

/// `Err` when an `assume-unchanged` `.gitignore` is not a file on disk (missing, a folder, a
/// link): [`index_to_walk`] can't mark it `skip-worktree` then, as gitoxide (like git) reads the
/// `.gitignore` of a `skip-worktree` entry from the index when the disk has none, and git does not
/// for an `assume-unchanged` one. One probe per such file, none without one.
fn assumed_ignore_files_on_disk(
    workdir: &std::path::Path,
    index: &gix::index::State,
    ignore_case: bool,
) -> InprocResult<()> {
    use gix::index::entry::Flags;
    for entry in index.entries() {
        // One also `skip-worktree` is read from the index already: the copy changes nothing.
        if !entry.flags.contains(Flags::ASSUME_VALID) || entry.flags.contains(Flags::SKIP_WORKTREE)
        {
            continue;
        }
        let path: &[u8] = entry.path(index);
        let name = path
            .iter()
            .rposition(|b| *b == b'/')
            .map_or(path, |at| &path[at + 1..]);
        let is_ignore_file = if ignore_case {
            name.eq_ignore_ascii_case(b".gitignore")
        } else {
            name == b".gitignore"
        };
        if !is_ignore_file {
            continue;
        }
        let a_file = gix::path::from_byte_slice(path).is_ok_and(|relative| {
            workdir
                .join(relative)
                .symlink_metadata()
                .is_ok_and(|m| m.is_file())
        });
        if !a_file {
            return Err("an assume-unchanged .gitignore that is not a file on disk".into());
        }
    }
    Ok(())
}

/// `untracked` without the rows whose path is an `assume-unchanged` entry of `index` (folded with
/// `ignore_case` for a file, as is for a folder `p/`), as git lists none: its walk passes over a
/// path the index has (`treat_one_path`, `index_name_is_other`). gitoxide lists one when the
/// index and the disk disagree on a folder (a nested repository where the file was, a link or a
/// file where a gitlink was), which it could not see for such an entry before [`index_to_walk`]
/// marked it `skip-worktree`. Rows are few; the folded paths are gathered only for a row not in
/// the index as it is, with `ignore_case`.
///
/// Cold, never inlined: called only with such an entry. (The 10% it was once thought to cost every
/// status was where the linker put the code, not this call: code review 2026-12-01b, M6, and the
/// `performance` skill on code layout.)
#[cold]
#[inline(never)]
fn without_assumed_paths(
    untracked: &mut Vec<Vec<u8>>,
    index: &gix::index::State,
    ignore_case: bool,
) {
    use gix::index::entry::Flags;
    let assumed = |entry: &gix::index::Entry| entry.flags.contains(Flags::ASSUME_VALID);
    let mut folded: Option<std::collections::HashSet<Vec<u8>>> = None;
    untracked.retain(|row| {
        let (path, folder) = match row.strip_suffix(b"/") {
            Some(path) => (path, true),
            None => (row.as_slice(), false),
        };
        if index.entry_by_path(path.into()).is_some_and(assumed) {
            return false;
        }
        if folder || !ignore_case {
            return true;
        }
        let folded = folded.get_or_insert_with(|| {
            index
                .entries()
                .iter()
                .filter(|entry| assumed(entry))
                .map(|entry| entry.path(index).to_ascii_lowercase())
                .collect()
        });
        !folded.contains(&path.to_ascii_lowercase())
    });
}

/// `index` in memory as gitoxide's walk of the working tree must read it: the entries at `marked`
/// flagged `UPTODATE` ([`entries_to_walk_skip_worktree_folders`]), and with `assumed_as_skipped`
/// each `assume-unchanged` entry `skip-worktree` instead.
///
/// gitoxide (gix-dir 0.32 and 0.33, `resolve_file_type_with_index`) takes the kind of an `assume-unchanged`
/// entry from the index, without looking at the disk, where git's walk looks at the disk (M5 and
/// B3 of the code review of 2026-12-01): such a file that is a folder now was not walked, and the
/// untracked files in it were in no row; and with `core.ignoreCase`, a folder whose entry
/// gitoxide finds under it is marked so was taken for a folder, so a link in its place was walked
/// through, to a folder anywhere, where git lists the link. For a `skip-worktree` entry the walk
/// looks at the disk, and gitoxide compares neither kind with the disk (`index_as_worktree`):
/// the list is git's, with no probe of the disk for these entries. The two other places gitoxide
/// reads that flag are minded by the caller: a folder of two or more of them
/// ([`entries_to_walk_skip_worktree_folders`] with `assumed_too`), and a `.gitignore` read from
/// the index ([`assumed_ignore_files_on_disk`]).
///
/// Its own function, never inlined: most reads don't need it (it runs only when the walk lists
/// untracked files and the index has an `assume-unchanged` entry, or a folder of `skip-worktree`
/// entries that is on disk, without `core.ignoreCase`), and the copy of the index stays out of
/// `status_porcelain`.
#[inline(never)]
fn index_to_walk(
    index: gix::worktree::IndexPersistedOrInMemory,
    marked: &[usize],
    assumed_as_skipped: bool,
) -> gix::worktree::IndexPersistedOrInMemory {
    use gix::index::entry::Flags;
    let mut copy = match index {
        gix::worktree::IndexPersistedOrInMemory::InMemory(file) => file,
        gix::worktree::IndexPersistedOrInMemory::Persisted(shared) => {
            gix::index::File::clone(&shared)
        }
    };
    let entries = copy.entries_mut();
    for &at in marked {
        entries[at].flags.insert(Flags::UPTODATE);
    }
    if assumed_as_skipped {
        for entry in entries.iter_mut() {
            if entry.flags.contains(Flags::ASSUME_VALID) {
                entry.flags.remove(Flags::ASSUME_VALID);
                entry.flags.insert(Flags::SKIP_WORKTREE | Flags::EXTENDED);
            }
        }
    }
    gix::worktree::IndexPersistedOrInMemory::InMemory(copy)
}

/// `index` with each of its sparse folder entries replaced by the files of the folder's tree,
/// `skip-worktree`, with no stat data: the full index git reads for a sparse one. The other
/// entries are kept as they are, stat data and flags included.
fn expand_sparse_index(repo: &Repo, index: &gix::index::File) -> InprocResult<gix::index::File> {
    use gix::index::entry::{Flags, Mode, Stat};
    use gix::objs::tree::EntryKind;
    let mut full = gix::index::State::new(index.object_hash());
    // Folders still to read: the tree and its path with the trailing slash.
    let mut folders: Vec<(gix::ObjectId, Vec<u8>)> = Vec::new();
    for entry in index.entries() {
        let path: &[u8] = entry.path(index);
        if !entry.mode.is_sparse() {
            full.dangerously_push_entry(entry.stat, entry.id, entry.flags, entry.mode, path.into());
            continue;
        }
        let mut prefix = path.to_vec();
        if !prefix.ends_with(b"/") {
            prefix.push(b'/');
        }
        folders.push((entry.id, prefix));
        while let Some((id, prefix)) = folders.pop() {
            let tree = repo.find_tree(id).map_err(err)?;
            for item in tree.decode().map_err(err)?.entries.iter() {
                let mut item_path = prefix.clone();
                item_path.extend_from_slice(item.filename);
                let mode = match item.mode.kind() {
                    EntryKind::Tree => {
                        item_path.push(b'/');
                        folders.push((item.oid.to_owned(), item_path));
                        continue;
                    }
                    EntryKind::Blob => Mode::FILE,
                    EntryKind::BlobExecutable => Mode::FILE_EXECUTABLE,
                    EntryKind::Link => Mode::SYMLINK,
                    EntryKind::Commit => Mode::COMMIT,
                };
                full.dangerously_push_entry(
                    Stat::default(),
                    item.oid.to_owned(),
                    Flags::SKIP_WORKTREE | Flags::EXTENDED,
                    mode,
                    item_path.as_slice().into(),
                );
            }
        }
    }
    full.sort_entries();
    Ok(gix::index::File::from_state(full, index.path()))
}

/// Same output as `git` with [`crate::git::parse::STATUS_ARGS`]: `git status --porcelain=v1 -z
/// --untracked-files=all --ignore-submodules=dirty`, run at the top of the working tree.
///
/// Unlike git it never writes the index. The cases it doesn't reproduce exactly fall back to
/// git: possible staged renames (a staged deletion next to a staged addition), copy detection,
/// a sparse index, a `skip-worktree` file of a sparse checkout that is on disk (git clears its
/// bit), intent-to-add entries, and non-UTF-8 paths.
pub fn status_porcelain(root: &str) -> InprocResult<String> {
    use gix::status::index_worktree::Item as Worktree;
    use gix::status::plumbing::index_as_worktree::{Change, Conflict, EntryStatus};

    let repo = open(root)?;
    if repo.workdir().is_none() {
        return Err("no working tree".into());
    }
    let renames = repo
        .config_snapshot()
        .string("status.renames")
        .or_else(|| repo.config_snapshot().string("diff.renames"))
        .map(|value| value.to_ascii_lowercase());
    if renames.as_deref().is_some_and(|v| v.starts_with(b"cop")) {
        return Err("status.renames detects copies".into());
    }
    // `status.showUntrackedFiles=no` hides them, as `git status` does; any other value lists
    // every file, as `--untracked-files=all`. Said to gix either way, which reads the setting
    // on its own and would otherwise hide them while git listed them.
    let untracked_files = if crate::git::parse::hides_untracked_files(
        repo.config_snapshot()
            .string("status.showUntrackedFiles")
            .map(|value| value.to_string())
            .as_deref(),
    ) {
        gix::status::UntrackedFiles::None
    } else {
        gix::status::UntrackedFiles::Files
    };
    let persisted = index_of(&repo)?;
    // gix compares neither a sparse index with HEAD nor its folder entries with the disk: the
    // folders are expanded in memory into the files of their trees, `skip-worktree` as git's
    // `ensure_full_index` makes them, and the status reads that index.
    let index = if persisted.is_sparse() {
        gix::worktree::IndexPersistedOrInMemory::InMemory(expand_sparse_index(&repo, &persisted)?)
    } else {
        gix::worktree::IndexPersistedOrInMemory::Persisted(persisted.clone())
    };
    use gix::index::entry::Flags;
    // One pass over the entries for both: an intent-to-add entry sends the read to git, and the
    // gitlinks are kept for `gitlinks_moved` (none in most repositories: nothing more is read
    // then).
    let mut gitlinks: Vec<(gix::bstr::BString, gix::ObjectId)> = Vec::new();
    let (mut any_skipped, mut any_assumed) = (false, false);
    for entry in index.entries() {
        if entry.flags.contains(Flags::INTENT_TO_ADD) {
            return Err("intent-to-add entries".into());
        }
        any_skipped |= entry.flags.contains(Flags::SKIP_WORKTREE);
        any_assumed |= entry.flags.contains(Flags::ASSUME_VALID);
        if entry.mode == gix::index::entry::Mode::COMMIT
            && entry.stage_raw() == 0
            // Entries gitoxide does not compare with the disk, as git does not.
            && !entry.flags.intersects(
                Flags::UPTODATE | Flags::SKIP_WORKTREE | Flags::ASSUME_VALID | Flags::FSMONITOR_VALID,
            )
        {
            gitlinks.push((entry.path(&index).to_owned(), entry.id));
        }
    }
    // `skip-worktree` and `assume-unchanged` entries are not compared with the disk, by git and
    // by gix alike, except in one case: git (2.37+) reading the index of a sparse checkout
    // clears the bit of each `skip-worktree` file it finds on disk, then compares it.
    let config = repo.config_snapshot();
    let mut folders = FoldersOnDisk::default();
    if config.boolean("core.sparseCheckout") == Some(true)
        && config.boolean("sparse.expectFilesOutsideOfPatterns") != Some(true)
        && let Some(workdir) = repo.workdir()
        && skip_worktree_file_on_disk(workdir, &index, &mut folders)
    {
        return Err("a skip-worktree file is on disk".into());
    }
    // The walk reads a copy of the index in memory, when it needs one (`index_to_walk`): an
    // `assume-unchanged` entry marked `skip-worktree` instead, so that the walk looks at the disk
    // for it, as git does; and a folder of `skip-worktree` files on disk with an entry marked, so
    // that its untracked files are listed, as git lists them.
    let walked = untracked_files != gix::status::UntrackedFiles::None;
    let assumed_as_skipped = any_assumed && walked;
    let ignore_case = walked
        && (any_skipped || any_assumed)
        && repo.filesystem_options().map_err(err)?.ignore_case;
    let marked = match repo.workdir() {
        Some(workdir) if walked && (any_skipped || assumed_as_skipped) => {
            if assumed_as_skipped {
                assumed_ignore_files_on_disk(workdir, &index, ignore_case)?;
            }
            // gitoxide passes over a folder of `skip-worktree` entries only when it tells case
            // apart (gix-dir 0.32 and 0.33, `resolve_file_type_with_index`): with `core.ignoreCase` it
            // looks at the disk for every folder, and nothing needs marking or probing.
            if ignore_case {
                Vec::new()
            } else {
                entries_to_walk_skip_worktree_folders(
                    workdir,
                    &index,
                    &mut folders,
                    assumed_as_skipped,
                )?
            }
        }
        _ => Vec::new(),
    };
    let index = if marked.is_empty() && !assumed_as_skipped {
        index
    } else {
        index_to_walk(index, &marked, assumed_as_skipped)
    };

    // The index the status and the walk for untracked files share, without a copy.
    let index: gix::worktree::Index = match index {
        gix::worktree::IndexPersistedOrInMemory::Persisted(index) => index,
        gix::worktree::IndexPersistedOrInMemory::InMemory(file) => std::sync::Arc::new(file.into()),
    };
    // gitoxide walks for the untracked files on one thread, which on Windows made the status
    // 1.5-1.7 times `git status` (`git::untracked_walk`): the walk runs on several threads beside
    // the status, with the options the status would give it.
    let walk_options = repo
        .dirwalk_options()
        .map_err(err)?
        .emit_untracked(gix::dir::walk::EmissionMode::Matching);
    let iter = repo
        .status(gix::progress::Discard)
        .map_err(err)?
        .index(gix::worktree::IndexPersistedOrInMemory::Persisted(
            index.clone(),
        ))
        .untracked_files(gix::status::UntrackedFiles::None)
        // Compared by `gitlinks_moved`: for each one gitoxide reads `.gitmodules` again and
        // looks it up there, and opens its repository by a path not resolved, too long for
        // Windows in a deep folder (0.34 plan, phase 7).
        .index_worktree_submodules(None)
        .index_worktree_rewrites(None)
        .tree_index_track_renames(gix::status::tree_index::TrackRenames::Disabled)
        .into_iter(None)
        .map_err(err)?;

    // path -> [index column, worktree column]
    let mut tracked: std::collections::BTreeMap<Vec<u8>, [u8; 2]> = Default::default();
    let mut untracked: Vec<Vec<u8>> = Vec::new();
    let (mut staged_additions, mut staged_deletions, mut stale) = (false, false, 0);
    let (items, walked_entries) = std::thread::scope(|scope| {
        let walk = walked.then(|| {
            let repo = (*repo).clone().into_sync();
            let (index, options) = (&index, walk_options);
            std::thread::Builder::new()
                .name("ctrlgit-status-walk".into())
                .spawn_scoped(scope, move || {
                    let repo = repo.to_thread_local();
                    super::untracked_walk::untracked_entries(&repo, index, options)
                })
        });
        // A thread the system refuses sends the status to git.
        let walk = walk
            .transpose()
            .map_err(|e| format!("could not start the walk for untracked files: {e}"))?;
        let items: Vec<_> = iter.collect();
        let entries = match walk {
            Some(handle) => handle
                .join()
                .unwrap_or_else(|_| Err("the walk for untracked files panicked".into()))?,
            None => Vec::new(),
        };
        InprocResult::Ok((items, entries))
    })?;
    // The untracked repositories the walk found, each a candidate for a type change below.
    let mut walked_repositories: Vec<Vec<u8>> = Vec::new();
    for entry in walked_entries {
        use gix::dir::entry::{Kind, Status};
        if entry.status != Status::Untracked {
            continue;
        }
        let mut path = entry.rela_path.to_vec();
        if matches!(entry.disk_kind, Some(Kind::Repository)) {
            walked_repositories.push(path.clone());
        }
        if matches!(entry.disk_kind, Some(Kind::Directory | Kind::Repository)) {
            path.push(b'/');
        }
        untracked.push(path);
    }
    for item in items {
        match item.map_err(err)? {
            gix::status::Item::TreeIndex(change) => {
                use gix::diff::index::Change as C;
                let (path, code) = match &change {
                    C::Addition { location, .. } => {
                        staged_additions = true;
                        (location, b'A')
                    }
                    C::Deletion { location, .. } => {
                        staged_deletions = true;
                        (location, b'D')
                    }
                    C::Modification {
                        location,
                        previous_entry_mode,
                        entry_mode,
                        ..
                    } => {
                        // An executable bit alone is `M`; file, symlink or submodule changing
                        // into another is `T`.
                        use gix::index::entry::Mode;
                        let kind = |mode: &Mode| *mode & (Mode::SYMLINK | Mode::COMMIT);
                        let code = if kind(previous_entry_mode) == kind(entry_mode) {
                            b'M'
                        } else {
                            b'T'
                        };
                        (location, code)
                    }
                    C::Rewrite { .. } => return Err("rename tracking was off".into()),
                };
                tracked.entry(path.to_vec()).or_insert(*b"  ")[0] = code;
            }
            gix::status::Item::IndexWorktree(Worktree::Modification {
                rela_path, status, ..
            }) => {
                let path = rela_path.to_vec();
                match status {
                    EntryStatus::Conflict { summary, .. } => {
                        let code = match summary {
                            Conflict::BothDeleted => *b"DD",
                            Conflict::AddedByUs => *b"AU",
                            Conflict::DeletedByThem => *b"UD",
                            Conflict::AddedByThem => *b"UA",
                            Conflict::DeletedByUs => *b"DU",
                            Conflict::BothAdded => *b"AA",
                            Conflict::BothModified => *b"UU",
                        };
                        // Listed once, with its conflict code (the HEAD-index diff skips it).
                        tracked.insert(path, code);
                    }
                    EntryStatus::Change(change) => {
                        let code = match change {
                            Change::Removed => b'D',
                            Change::Type { .. } => b'T',
                            Change::Modification { .. } => b'M',
                            Change::SubmoduleModification(_) => {
                                return Err("the status looked at the submodules".into());
                            }
                        };
                        tracked.entry(path).or_insert(*b"  ")[1] = code;
                    }
                    EntryStatus::NeedsUpdate(_) => stale += 1,
                    EntryStatus::IntentToAdd => return Err("intent-to-add entry".into()),
                }
            }
            gix::status::Item::IndexWorktree(Worktree::DirectoryContents { .. }) => {
                return Err("the status walked for untracked files".into());
            }
            gix::status::Item::IndexWorktree(Worktree::Rewrite { .. }) => {
                return Err("rename tracking was off".into());
            }
        }
    }
    if staged_additions && staged_deletions && renames.as_deref() != Some(b"false".as_slice()) {
        return Err("a staged deletion and addition may be a rename".into());
    }
    if stale > STALE_STAT_LIMIT {
        return Err(format!("{stale} index entries have stale stat data"));
    }
    if !gitlinks.is_empty() {
        for path in gitlinks_moved(&repo, &gitlinks, &tracked)? {
            tracked.entry(path).or_insert(*b"  ")[1] = b'M';
        }
    }
    // A file of the index where a repository now stands (a clone made where a file was): git
    // never lists `f/` as untracked, its name being in the index (`index_name_is_other`; the
    // index only: after `git rm f` git lists `D  f` and `?? f/`), and calls the file a type
    // change, ` T f`, when the repository's HEAD names a commit (`check_removed`, which looks at
    // no ignore rule), else deleted; gitoxide had ` D f` and `?? f/` (Windows verification of the
    // 0.33 plan, phase 8).
    if !walked_repositories.is_empty() {
        use gix::bstr::ByteSlice;
        untracked.retain(|listed| {
            listed.strip_suffix(b"/").is_none_or(|folder| {
                !walked_repositories
                    .iter()
                    .any(|repo| repo.as_slice() == folder)
                    || index.entry_by_path(folder.as_bstr()).is_none()
            })
        });
    }
    // Each file deleted from the working tree is looked at once, also where the walk saw nothing
    // (an ignored folder) or did not run (untracked files hidden); each folder above is looked at
    // once for all the files it held, as after deleting a whole folder.
    let deleted: Vec<Vec<u8>> = tracked
        .iter()
        .filter(|(_, [_, worktree])| *worktree == b'D')
        .map(|(path, _)| path.clone())
        .collect();
    if !deleted.is_empty() {
        let workdir = repo.workdir().ok_or("no working tree")?;
        let mut folders: std::collections::HashMap<std::path::PathBuf, bool> = Default::default();
        for path in deleted {
            let relative = gix::path::from_byte_slice(&path).map_err(err)?;
            let at = workdir.join(relative);
            // Each folder above it must be a folder, not a link to one: git's `check_removed`
            // calls a file under a symbolic link removed (`has_symlink_leading_path`).
            let mut folder = workdir.to_path_buf();
            let mut parents_there = true;
            if let Some(parent) = relative.parent() {
                for part in parent.components() {
                    folder.push(part);
                    let there = *folders.entry(folder.clone()).or_insert_with(|| {
                        std::fs::symlink_metadata(&folder).is_ok_and(|m| m.is_dir())
                    });
                    if !there {
                        parents_there = false;
                        break;
                    }
                }
            }
            if !parents_there || !std::fs::symlink_metadata(&at).is_ok_and(|m| !m.is_file()) {
                continue;
            }
            if nested_head_resolves(&at)?
                && let Some([_, worktree]) = tracked.get_mut(&path)
            {
                *worktree = b'T';
            }
        }
    }
    // A conflicted path has no stage-0 entry, so the walk also finds its file as untracked: one
    // row, as git lists it. A staged deletion still on disk (`git rm --cached`) is two rows in
    // git, `D  f` and `?? f`: kept.
    untracked.retain(|path| {
        !tracked
            .get(path)
            .is_some_and(|code| code.contains(&b'U') || code == b"AA" || code == b"DD")
    });
    if assumed_as_skipped && !untracked.is_empty() {
        without_assumed_paths(&mut untracked, &persisted, ignore_case);
    }
    untracked.sort();
    let mut out = Vec::new();
    for (path, [x, y]) in &tracked {
        out.extend_from_slice(&[*x, *y, b' ']);
        out.extend_from_slice(path);
        out.push(0);
    }
    for path in &untracked {
        out.extend_from_slice(b"?? ");
        out.extend_from_slice(path);
        out.push(0);
    }
    String::from_utf8(out).map_err(|_| "non-UTF-8 path".into())
}

/// The gitlinks of the index (`gitlinks`: stage 0, with the commit each records) whose
/// repository is checked out at another commit: ` M <path>` in `git status`, which compares every
/// gitlink with the HEAD of its folder's repository (`ce_compare_gitlink`), one that
/// `.gitmodules` declares and an embedded repository (`git add <folder>` records it so) alike. As
/// in git, a folder with no `.git` (no repository there) or on a branch with no commit is
/// unchanged, and work inside does not count (`--ignore-submodules=dirty`); one gitoxide already
/// listed in the working-tree column (deleted, a file now) stays as it is. Nothing is read
/// without a gitlink; with some, a few files of each Git folder, a few gitlinks at a time.
fn gitlinks_moved(
    repo: &gix::Repository,
    gitlinks: &[(gix::bstr::BString, gix::ObjectId)],
    tracked: &std::collections::BTreeMap<Vec<u8>, [u8; 2]>,
) -> InprocResult<Vec<Vec<u8>>> {
    let workdir = repo.workdir().ok_or("no working tree")?;
    let moved = crate::worker_pool::map(gitlinks, |(path, recorded)| {
        let listed = tracked
            .get(path.as_slice())
            .is_some_and(|[_, worktree]| *worktree != b' ');
        if listed {
            return Ok(false);
        }
        let folder = workdir.join(gix::path::from_bstr(path.as_bstr()).map_err(err)?);
        InprocResult::Ok(commit_checked_out(&folder)?.is_some_and(|head| head != *recorded))
    });
    let mut paths = Vec::new();
    for ((path, _), moved) in gitlinks.iter().zip(moved) {
        if moved? {
            paths.push(path.to_vec());
        }
    }
    Ok(paths)
}

/// The commit the HEAD of the repository in `folder` names, as git's `resolve_gitlink_ref` finds
/// it; `None` where git finds none: no `.git`, one git does not take, a branch with no commit.
/// From the files when HEAD names a commit or a branch kept as a loose ref, written as git writes
/// them; opened by gitoxide otherwise. An error for what git reads and gitoxide does not, or may
/// read in another way (a branch that is a symbolic ref, a name git refuses, a file not written by
/// git): then git says.
pub(super) fn commit_checked_out(folder: &std::path::Path) -> InprocResult<Option<gix::ObjectId>> {
    use crate::git::gitdir::read_small_text;
    // git's `is_nonbare_repository_dir`: a `.git` folder or file in it.
    if std::fs::symlink_metadata(folder.join(".git")).is_err() {
        return Ok(None);
    }
    // Resolved: gitoxide, given the submodule's folder, opens the `../../.git/modules/…` of its
    // `.git` file as it is.
    let dirs = crate::git::gitdir::resolve_git_dirs(folder)
        .filter(|dirs| crate::git::exec::git_directory(&dirs.git_dir) == Some(true));
    let Some(dirs) = dirs else {
        return if git_reads_what_gix_does_not(folder) {
            Err("a submodule whose Git folder is not one gitoxide reads".into())
        } else {
            Ok(None)
        };
    };
    check_format(&dirs.common_dir)?;
    // What follows on the line git drops at its end (`strbuf_rtrim`), nothing else.
    let line = |text: String| text.trim_end_matches([' ', '\t', '\n', '\r']).to_string();
    // A commit's id alone; not the null one, which names nothing.
    let id = |text: &str| {
        gix::ObjectId::from_hex(text.as_bytes())
            .ok()
            .filter(|id| !id.is_null())
    };
    let head = read_small_text(&dirs.git_dir.join("HEAD"))
        .map(line)
        .ok_or("a submodule's HEAD not read here")?;
    if let Some(commit) = id(&head) {
        return Ok(Some(commit));
    }
    // Not a name git refuses, which would lead to a file elsewhere.
    let branch = head
        .strip_prefix("ref: ")
        .filter(|name| gix::validate::reference::name((*name).into()).is_ok())
        .ok_or("a submodule's HEAD not written as git writes it")?;
    if branch.starts_with("refs/heads/") {
        let file = dirs.common_dir.join(branch);
        match read_small_text(&file).map(line) {
            Some(text) => {
                return match id(&text) {
                    Some(commit) => Ok(Some(commit)),
                    None => Err("a submodule's branch that holds no commit's id".into()),
                };
            }
            // Packed or with no commit yet; a link there names another branch, as git once wrote
            // symbolic refs, and a folder is none.
            None if std::fs::symlink_metadata(&file).is_ok_and(|meta| !meta.is_dir()) => {
                return Err("a submodule's branch not read here".into());
            }
            None => {}
        }
    }
    let inner = gix::open_opts(
        &dirs.git_dir,
        gix::open::Options::isolated().open_path_as_is(true),
    )
    .map_err(err)?;
    let head = inner.head().map_err(err)?;
    if head.is_unborn() {
        return Ok(None);
    }
    match head.id().map(|id| id.detach()).filter(|id| !id.is_null()) {
        Some(id) => Ok(Some(id)),
        None => Err("a submodule's HEAD gitoxide does not follow to a commit".into()),
    }
}

/// An error when the configuration of the repository whose common Git folder is `common_dir` is
/// one git may refuse, or that says its files are in a format gitoxide does not read: not a small
/// regular file, not one that parses, a format version other than 0 and 1, an extension not
/// known, a value of one that git refuses. Its includes are not followed, as git does not follow them for the format.
pub(super) fn check_format(common_dir: &std::path::Path) -> InprocResult<()> {
    use crate::contained::{Refusal, read_small_file};
    let bytes = match read_small_file(
        &common_dir.join("config"),
        crate::git::gitdir::SMALL_FILE_LIMIT,
    ) {
        Ok(bytes) => bytes,
        Err(Refusal::Missing) => return Ok(()),
        Err(_) => return Err("a configuration not read here".into()),
    };
    let config = gix::config::File::from_bytes_no_includes(
        &bytes,
        gix::config::file::Metadata::from(gix::config::Source::Local),
        Default::default(),
    )
    .map_err(err)?;
    let is = |key: &str, known: &[&str]| {
        config.string(key).is_none_or(|value| {
            known
                .iter()
                .any(|known| value.eq_ignore_ascii_case(known.as_bytes()))
        })
    };
    let boolean = |key: &str| config.boolean(key).is_ok();
    let without_value = |section: &str, name: &str| {
        config
            .sections_by_name(section)
            .into_iter()
            .flatten()
            .any(|section| section.value_implicit(name) == Some(None))
    };
    let unknown = config
        .sections_by_name("extensions")
        .into_iter()
        .flatten()
        .any(|section| {
            section.value_names().any(|name| {
                let name = name.to_string().to_ascii_lowercase();
                !crate::git::extensions::KNOWN_EXTENSIONS.contains(&name.as_str())
            })
        });
    let refused = [
        "core.bare",
        "extensions.preciousObjects",
        "extensions.worktreeConfig",
        "extensions.relativeWorktrees",
        "extensions.submodulePathConfig",
    ]
    .iter()
    .any(|key| !boolean(key))
        || [
            ("core", "repositoryFormatVersion"),
            ("core", "worktree"),
            ("extensions", "partialClone"),
            ("extensions", "objectFormat"),
            ("extensions", "refStorage"),
        ]
        .iter()
        .any(|(section, name)| without_value(section, name));
    if unknown
        || refused
        || config.string("extensions.compatObjectFormat").is_some()
        || !is("core.repositoryFormatVersion", &["0", "1"])
        || !is("extensions.refStorage", &["files"])
        || !is("extensions.objectFormat", &["sha1"])
    {
        return Err("a repository format gitoxide does not read".into());
    }
    Ok(())
}

/// Whether `folder` is a repository whose HEAD names a commit, as git's `resolve_gitlink_ref`
/// finds it: a `.git` folder or file in it, read by gitoxide. A repository with no commit, or
/// one neither reads, is not one; one git reads and gitoxide does not sends the status to git.
fn nested_head_resolves(folder: &std::path::Path) -> InprocResult<bool> {
    if std::fs::symlink_metadata(folder.join(".git")).is_err() {
        return Ok(false);
    }
    let resolves = gix::open_opts(folder, gix::open::Options::isolated())
        .ok()
        .and_then(|inner| {
            inner
                .head()
                .ok()
                .map(|head| !head.is_unborn() && head.id().is_some())
        })
        .unwrap_or(false);
    if !resolves && git_reads_what_gix_does_not(folder) {
        return Err("a repository where a file was that gitoxide cannot read".into());
    }
    Ok(resolves)
}

/// Whether the repository whose working tree is `folder` uses a format git reads and gitoxide
/// does not (`extensions.refStorage`, as reftable; `extensions.objectFormat`, as SHA-256), from
/// the text of its configuration: the status then goes to git, which can say whether it moved.
/// Each file is read as git reads a `.git` file (`read_gitfile_gently`): only when it is a
/// regular file, at most [`crate::git::gitdir::SMALL_FILE_LIMIT`] bytes. A `.git` that is neither
/// a folder nor a regular file (a FIFO, a device) is no repository for git, and so unchanged: a
/// FIFO there waited forever for a writer (review 2026-11-26, M5). A configuration too large to
/// read here goes to git, which reads it.
fn git_reads_what_gix_does_not(folder: &std::path::Path) -> bool {
    use crate::contained::{Refusal, read_small_file};
    use crate::git::gitdir::SMALL_FILE_LIMIT;
    let dot_git = folder.join(".git");
    let git_dir = match read_small_file(&dot_git, SMALL_FILE_LIMIT) {
        Ok(file) => match String::from_utf8_lossy(&file)
            .trim()
            .strip_prefix("gitdir:")
        {
            Some(target) => folder.join(target.trim()),
            None => return false,
        },
        Err(Refusal::NotRegular | Refusal::TooLarge(_) | Refusal::Missing) => return false,
        // A folder (on Windows a folder does not open as a file: unreadable).
        Err(Refusal::Folder | Refusal::Unreadable(_) | Refusal::Outside) => dot_git,
    };
    let common_dir = crate::git::gitdir::read_small_text(&git_dir.join("commondir"))
        .map(|common| git_dir.join(common.trim()))
        .unwrap_or_else(|| git_dir.clone());
    match read_small_file(&common_dir.join("config"), SMALL_FILE_LIMIT) {
        Ok(config) => {
            let config = String::from_utf8_lossy(&config).to_ascii_lowercase();
            config.contains("refstorage") || config.contains("objectformat")
        }
        Err(Refusal::TooLarge(_)) => true,
        Err(_) => false,
    }
}

/// Hunks with `context` lines of context, in git's format: `@@ -a,b +c,d @@ <function>` headers
/// where a count of 1 is omitted and an empty side starts at the line before, and
/// `\ No newline at end of file` after a last line without one.
pub(crate) fn unified_hunks(
    algorithm: gix::diff::blob::Algorithm,
    options: HunkOptions,
    old: &[u8],
    new: &[u8],
    context: u32,
) -> InprocResult<Vec<u8>> {
    let input = gix::diff::blob::InternedInput::new(
        gix::diff::blob::sources::byte_lines(old),
        gix::diff::blob::sources::byte_lines(new),
    );
    let mut diff = Diff::compute(algorithm, &input);
    if options.indent_heuristic {
        diff.postprocess_lines(&input);
    } else {
        diff.postprocess_no_heuristic(&input);
    }
    let old_lines: Vec<&[u8]> = old.lines_with_terminator().collect();
    let sink = GitHunks {
        out: Vec::new(),
        old_lines,
        suppress_blank_empty: options.suppress_blank_empty,
    };
    UnifiedDiff::new(&diff, &input, sink, ContextSize::symmetrical(context))
        .consume()
        .map_err(err)
}

/// The lines (from 0) that changed between two versions of a file, in each of them, in order.
pub(crate) fn changed_ranges(
    old: &[u8],
    new: &[u8],
) -> Vec<(std::ops::Range<usize>, std::ops::Range<usize>)> {
    let input = gix::diff::blob::InternedInput::new(
        gix::diff::blob::sources::byte_lines(old),
        gix::diff::blob::sources::byte_lines(new),
    );
    let lines = |range: std::ops::Range<u32>| range.start as usize..range.end as usize;
    let mut diff = Diff::compute(gix::diff::blob::Algorithm::Histogram, &input);
    // As git's merge compares them.
    diff.postprocess_no_heuristic(&input);
    diff.hunks()
        .map(|hunk| (lines(hunk.before), lines(hunk.after)))
        .collect()
}

/// The hunks between two versions of a file, with `context` lines around each change.
pub(crate) fn hunks_between(
    old: &[u8],
    new: &[u8],
    context: u32,
) -> crate::error::AppResult<Vec<u8>> {
    let options = HunkOptions {
        indent_heuristic: true,
        suppress_blank_empty: false,
    };
    let algorithm = gix::diff::blob::Algorithm::Histogram;
    unified_hunks(algorithm, options, old, new, context).map_err(crate::error::AppError::General)
}

/// The settings that change how git computes and prints hunks.
#[derive(Clone, Copy)]
pub(crate) struct HunkOptions {
    /// `diff.indentHeuristic` (on by default).
    pub indent_heuristic: bool,
    /// `diff.suppressBlankEmpty`: an empty context line printed without its leading space.
    pub suppress_blank_empty: bool,
}

impl HunkOptions {
    pub(crate) fn of(repo: &gix::Repository) -> Self {
        let config = repo.config_snapshot();
        Self {
            indent_heuristic: config.boolean("diff.indentHeuristic").unwrap_or(true),
            suppress_blank_empty: config.boolean("diff.suppressBlankEmpty").unwrap_or(false),
        }
    }
}

struct GitHunks<'a> {
    out: Vec<u8>,
    /// Lines of the old side, searched backwards for the hunk's function name.
    old_lines: Vec<&'a [u8]>,
    suppress_blank_empty: bool,
}

impl GitHunks<'_> {
    /// git's default function-name rule: the closest line above the hunk that starts with a
    /// letter, `_` or `$`, cut to 80 bytes, without trailing whitespace.
    fn function_name(&self, first_line: usize) -> Option<&[u8]> {
        self.old_lines[..first_line.min(self.old_lines.len())]
            .iter()
            .rev()
            .find(|line| {
                line.first()
                    .is_some_and(|&c| c.is_ascii_alphabetic() || c == b'_' || c == b'$')
            })
            .map(|line| line[..line.len().min(80)].trim_end())
    }
}

/// How many bytes of `bytes` git keeps of a hunk header's function name: up to the first
/// invalid or incomplete UTF-8 sequence (`sane_truncate_line`), a cut 80-byte name losing its
/// last, partial character. git also counts U+FFFE and U+FFFF as invalid.
fn git_utf8_prefix(bytes: &[u8]) -> usize {
    let valid = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) => std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or_default(),
    };
    valid
        .char_indices()
        .find(|&(_, c)| c == '\u{fffe}' || c == '\u{ffff}')
        .map_or(valid.len(), |(at, _)| at)
}

impl ConsumeHunk for GitHunks<'_> {
    type Out = Vec<u8>;

    fn consume_hunk(
        &mut self,
        header: HunkHeader,
        lines: &[(DiffLineKind, &[u8])],
    ) -> std::io::Result<()> {
        let range = |start: u32, len: u32| match len {
            0 => format!("{},0", start.saturating_sub(1)),
            1 => start.to_string(),
            _ => format!("{start},{len}"),
        };
        self.out.extend_from_slice(
            format!(
                "@@ -{} +{} @@",
                range(header.before_hunk_start, header.before_hunk_len),
                range(header.after_hunk_start, header.after_hunk_len)
            )
            .as_bytes(),
        );
        if header.before_hunk_len > 0 || header.before_hunk_start > 1 {
            let first_line = (header.before_hunk_start as usize).saturating_sub(1);
            if let Some(name) = self.function_name(first_line) {
                let name = name[..git_utf8_prefix(name)].to_vec();
                self.out.push(b' ');
                self.out.extend_from_slice(&name);
            }
        }
        self.out.push(b'\n');
        for &(kind, line) in lines {
            if !(self.suppress_blank_empty && kind == DiffLineKind::Context && line == b"\n") {
                self.out.push(kind.to_prefix() as u8);
            }
            self.out.extend_from_slice(line);
            if !line.ends_with(b"\n") {
                self.out
                    .extend_from_slice(b"\n\\ No newline at end of file\n");
            }
        }
        Ok(())
    }

    fn finish(self) -> Self::Out {
        self.out
    }
}

/// Whether each of `hashes` carries a signature (a `gpgsig` or `gpgsig-sha256` header), read
/// in process: which commits are worth asking git (and gpg) to verify. A hash that is not a
/// commit here is an error, so the caller asks git about all of them.
pub fn signed_commits(root: &str, hashes: &[String]) -> InprocResult<Vec<bool>> {
    let repo = open(root)?;
    hashes
        .iter()
        .map(|hash| {
            let id = gix::ObjectId::from_hex(hash.as_bytes()).map_err(err)?;
            let object = repo.find_object(id).map_err(err)?;
            let commit = object.try_into_commit().map_err(err)?;
            let decoded = commit.decode().map_err(err)?;
            Ok(decoded
                .extra_headers
                .iter()
                .any(|(k, _)| *k == "gpgsig" || *k == "gpgsig-sha256"))
        })
        .collect()
}

/// Reads assume-unchanged and skip-worktree entries from the index in process; in a sparse
/// checkout the skip-worktree ones are git's ([`crate::ops::list_locally_ignored_files`]).
pub fn locally_ignored_files(root: &str) -> InprocResult<Vec<crate::types::LocalIgnoredFile>> {
    let repo = open_without_references(root)?;
    let sparse = repo
        .config_snapshot()
        .boolean("core.sparseCheckout")
        .unwrap_or(false);
    let index = index_of(&repo)?;
    use gix::index::entry::Flags;
    let mut result = Vec::new();
    for entry in index.entries() {
        if entry.flags.contains(Flags::ASSUME_VALID) {
            result.push(crate::types::LocalIgnoredFile {
                path: lossy(entry.path(&index)),
                kind: crate::types::LocalIgnoreKind::AssumeUnchanged,
            });
        }
        if entry.flags.contains(Flags::SKIP_WORKTREE) && !sparse {
            result.push(crate::types::LocalIgnoredFile {
                path: lossy(entry.path(&index)),
                kind: crate::types::LocalIgnoreKind::SkipWorktree,
            });
        }
    }
    // In the order the `git ls-files -v` fallback gives them.
    result.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(result)
}

/// The files of the index marked *Assume Unchanged*, and those marked *Skip Worktree*, as `git
/// ls-files -v` tags them (lowercase; `S` or `s`), read in process for what a discard or a
/// restore writes over. In a sparse checkout whose git clears the bit of a file it finds on
/// disk (`core.sparseCheckout` on, `sparse.expectFilesOutsideOfPatterns` not) no file is
/// *Skip Worktree*: git lists and discards one on disk as any other, and one that is not
/// loses nothing. With `sparse.expectFilesOutsideOfPatterns=true` git keeps every bit, and so
/// does this read: [`locally_ignored_files`] left them all out, and a restore wrote over such a
/// file without the bin taking it (the roadmap's *Trovati dalla fase 4*, 02/12/2026).
pub fn locally_marked_files(
    root: &str,
) -> InprocResult<(
    std::collections::BTreeSet<String>,
    std::collections::BTreeSet<String>,
)> {
    let repo = open(root)?;
    let config = repo.config_snapshot();
    let git_clears_skip_worktree = config.try_boolean("core.sparseCheckout").map_err(err)?
        == Some(true)
        && config
            .try_boolean("sparse.expectFilesOutsideOfPatterns")
            .map_err(err)?
            != Some(true);
    let index = index_of(&repo)?;
    use gix::index::entry::Flags;
    let (mut assumed, mut skipped) = (
        std::collections::BTreeSet::new(),
        std::collections::BTreeSet::new(),
    );
    for entry in index.entries() {
        if entry.flags.contains(Flags::ASSUME_VALID) {
            assumed.insert(lossy(entry.path(&index)));
        }
        if entry.flags.contains(Flags::SKIP_WORKTREE) && !git_clears_skip_worktree {
            skipped.insert(lossy(entry.path(&index)));
        }
    }
    Ok((assumed, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panic while the pool was held (gix opening a repository) leaves its lock poisoned: the
    /// reads after it still use the pool, instead of every one falling back to git for the rest
    /// of the session.
    #[test]
    fn the_user_configuration_is_the_global_file_git_reads() {
        use std::ffi::OsString;
        let env = |vars: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                vars.iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| OsString::from(value))
            }
        };
        assert_eq!(
            user_config_files(env(&[("HOME", "/h"), ("GIT_CONFIG_GLOBAL", "/t/own")])),
            [PathBuf::from("/t/own")],
            "the home's files are not read"
        );
        assert_eq!(
            user_config_files(env(&[("HOME", "/h"), ("XDG_CONFIG_HOME", "/x")])),
            [
                PathBuf::from("/h/.gitconfig"),
                PathBuf::from("/x/git/config")
            ]
        );
        assert_eq!(
            user_config_files(env(&[("HOME", "/h"), ("GIT_CONFIG_GLOBAL", "")])),
            [PathBuf::new()],
            "set, even empty, git reads no other"
        );
    }

    #[test]
    fn the_pool_still_serves_after_a_panic_poisoned_its_lock() {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_inproc_poison_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::git::exec::git_exec(&dir, &["init", "-q"]).unwrap();
        let _ = std::thread::spawn(|| {
            let _held = REPOS.get_or_init(Default::default).lock();
            panic!("a panic while the pool is held");
        })
        .join();
        assert!(REPOS.get().unwrap().is_poisoned());
        set_enabled(true);
        let root = dir.to_string_lossy().to_string();
        assert!(open(&root).is_ok());
        assert!(pooled_repositories().contains(&dir));
        forget_repository(&root);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
