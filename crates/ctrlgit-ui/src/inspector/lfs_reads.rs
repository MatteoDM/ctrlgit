//! What the menus, the palette and Settings know of a repository's Git LFS: its patterns
//! (`.gitattributes`) and which files git's attributes give to it, read on a thread and kept a
//! while, never on a frame. The first read of a repository's attributes loads its index: up to
//! 25 ms on one of 100 000 files. Who asks before the answer gets `None`, and is drawn again
//! with it.

use crossbeam_channel::Receiver;
use ctrlgit_core::ops::LfsState;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long an answer stands before it is read again, the old one shown meanwhile.
const STANDS_FOR: Duration = Duration::from_secs(2);

/// How many answers of a kind are kept: several windows may ask about their own repository in
/// the same frames, and each needs its own.
const KEPT: usize = 8;

/// The reads under way, which the tests wait for.
#[cfg(test)]
pub(crate) static IN_FLIGHT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// One question, its last answer and the read under way.
struct Kept<K, V> {
    key: K,
    answer: Option<Arc<V>>,
    /// When the last read ended.
    read_at: Option<Instant>,
    reading: Option<Receiver<Option<V>>>,
}

impl<K: Clone, V> Clone for Kept<K, V> {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            answer: self.answer.clone(),
            read_at: self.read_at,
            reading: self.reading.clone(),
        }
    }
}

/// The answer to `key` as far as known, read on a thread when there is none or it is old: by
/// what `read` gives, called only then.
fn kept<K, V, R>(
    ctx: &egui::Context,
    name: &'static str,
    key: K,
    read: impl FnOnce() -> R,
) -> Option<Arc<V>>
where
    K: Clone + PartialEq + Send + Sync + 'static,
    V: Send + Sync + 'static,
    R: FnOnce() -> V + Send + 'static,
{
    let id = egui::Id::unique(name);
    let mut all = ctx
        .data_mut(|d| d.remove_temp::<Vec<Kept<K, V>>>(id))
        .unwrap_or_default();
    let mut one = match all.iter().position(|one| one.key == key) {
        Some(at) => all.remove(at),
        None => Kept {
            key,
            answer: None,
            read_at: None,
            reading: None,
        },
    };
    if let Some(reading) = &one.reading
        && let Some(answer) = crate::worker::answer_or(reading, || None)
    {
        one.reading = None;
        one.read_at = Some(Instant::now());
        // A thread that gave no answer leaves the one there was.
        if let Some(answer) = answer {
            one.answer = Some(Arc::new(answer));
        }
    }
    if one.reading.is_none() && one.read_at.is_none_or(|at| at.elapsed() >= STANDS_FOR) {
        let read = read();
        #[cfg(test)]
        IN_FLIGHT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        one.reading = Some(crate::worker::on_thread(ctx, name, move || {
            let answer = read();
            #[cfg(test)]
            IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            Some(answer)
        }));
    }
    let answer = one.answer.clone();
    all.insert(0, one);
    all.truncate(KEPT);
    ctx.data_mut(|d| d.insert_temp(id, all));
    answer
}

const LOCAL: &str = "ctrlgit-lfs-patterns";
const TRACKED: &str = "ctrlgit-lfs-attributes";

/// The Git LFS patterns of the repository at `root` and whether it has LFS files, `None` until
/// they are read. Menus, lists and the palette ask for them on every frame.
pub fn local_state(ctx: &egui::Context, root: &str) -> Option<Arc<LfsState>> {
    if root.is_empty() {
        return None;
    }
    kept(ctx, LOCAL, root.to_string(), || {
        let root = root.to_string();
        move || ctrlgit_core::ops::get_lfs_local_state(&root)
    })
}

/// The patterns changed (*Track*, *Untrack*): the next ask reads them again. What was known
/// stays shown until then.
pub fn read_again(ctx: &egui::Context) {
    fn forget<K: Clone + Send + Sync + 'static, V: Send + Sync + 'static>(
        ctx: &egui::Context,
        name: &str,
    ) {
        ctx.data_mut(|d| {
            for one in d.get_temp_mut_or_default::<Vec<Kept<K, V>>>(egui::Id::unique(name)) {
                // A read under way may have seen the patterns as they were.
                one.reading = None;
                one.read_at = None;
            }
        });
    }
    forget::<String, LfsState>(ctx, LOCAL);
    forget::<(String, u64), Vec<String>>(ctx, TRACKED);
}

/// The files of `targets` Git LFS tracks, as git's attributes say
/// ([`ctrlgit_core::ops::lfs_tracked_by_attributes`]: a `.gitattributes` of a folder too, the
/// targeted review of 0.33, I4), `None` until they are read: once for the menu opened on them.
/// Without in-process reads, the top-level patterns ([`ctrlgit_core::ops::lfs_tracked`]).
/// Asked on every frame the menu is open: the selection, of any size, is hashed there and copied
/// only for a read.
pub fn tracked(ctx: &egui::Context, root: &str, targets: &[String]) -> Option<Arc<Vec<String>>> {
    let mut hasher = std::hash::DefaultHasher::new();
    targets.hash(&mut hasher);
    let key = (root.to_string(), hasher.finish());
    kept(ctx, TRACKED, key, || {
        let (root, targets) = (root.to_string(), targets.to_vec());
        move || {
            ctrlgit_core::ops::lfs_tracked_by_attributes(&root, &targets).unwrap_or_else(|| {
                let lfs = ctrlgit_core::ops::get_lfs_local_state(&root);
                ctrlgit_core::ops::lfs_tracked(&lfs, targets.iter().map(String::as_str))
            })
        }
    })
}

/// Whether `git-lfs` is on this computer, `None` until it was looked for: once per process.
pub fn installed(ctx: &egui::Context) -> Option<bool> {
    if let Some(known) = ctrlgit_core::ops::lfs_looked_for() {
        return Some(known);
    }
    kept(ctx, "ctrlgit-lfs-installed", (), || {
        ctrlgit_core::ops::is_lfs_installed
    })
    .map(|installed| *installed)
}
