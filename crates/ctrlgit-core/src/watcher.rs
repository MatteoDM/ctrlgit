use crate::error::{AppError, AppResult};
use crossbeam_channel::Sender;
use notify::{Config, Event, EventKind, EventKindMask, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

/// Watches a repository while it lives: dropping it stops the watcher, and its thread ends.
pub struct WatcherHandle {
    /// Dropped with the handle: its callback holds the thread's channel, which then closes.
    _watcher: RecommendedWatcher,
    /// Set by the thread when it ends.
    #[cfg(test)]
    ended: Arc<AtomicBool>,
}

impl WatcherHandle {
    /// Whether the watcher's thread has ended.
    #[cfg(test)]
    fn ended_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.ended)
    }
}

/// Wait after the last change before saying so: a checkout or a fetch changes many files.
const DEBOUNCE: Duration = Duration::from_millis(500);
/// Never say so more often than this.
const MIN_EMIT_INTERVAL: Duration = Duration::from_millis(1500);

/// What the system is asked for. No opens and closes: reading the refs is no change, and on Linux
/// each one takes a place in the system's queue, which loses changes once full.
#[cfg(not(windows))]
const EVENT_KINDS: EventKindMask = EventKindMask::CORE;
/// On Windows no creations either: `notify` opens each file created (every `*.lock` of a fetch) to
/// tell a file from a folder, and an antivirus looks at every open. A ref appears by the renaming
/// of its lock and an operation's marker is written once created: both are said as such.
#[cfg(windows)]
const EVENT_KINDS: EventKindMask = EventKindMask::REMOVE.union(EventKindMask::ALL_MODIFY);

pub fn start_watcher(root: &str, changed_tx: Sender<String>) -> AppResult<WatcherHandle> {
    let repo_path = PathBuf::from(root);
    if !repo_path.exists() {
        return Err(AppError::General(format!("Path does not exist: {}", root)));
    }

    let (event_tx, event_rx) = channel::<notify::Result<Event>>();

    let mut watcher = RecommendedWatcher::new(
        move |res| {
            let _ = event_tx.send(res);
        },
        Config::default().with_event_kinds(EVENT_KINDS),
    )
    .map_err(|e| AppError::General(format!("Failed to create watcher: {}", e)))?;

    // HEAD and operation markers live in the worktree's git dir; refs and packed-refs in the
    // common dir, which differs for linked worktrees.
    if let Some(dirs) = crate::git::gitdir::resolve_git_dirs(&repo_path) {
        let _ = watcher.watch(&dirs.git_dir, RecursiveMode::NonRecursive);
        if dirs.common_dir != dirs.git_dir {
            let _ = watcher.watch(&dirs.common_dir, RecursiveMode::NonRecursive);
        }
        let refs_dir = dirs.common_dir.join("refs");
        if refs_dir.exists() {
            let _ = watcher.watch(&refs_dir, RecursiveMode::Recursive);
        }
    }

    let root_str = root.to_string();
    let ended = Arc::new(AtomicBool::new(false));
    let ended_thread = Arc::clone(&ended);

    std::thread::Builder::new()
        .name("ctrlgit-watcher".into())
        .spawn(move || {
            // Asleep until an event comes or the debounce ends: no wake-ups while nothing
            // changes. When the handle is dropped, the watcher and its sender go with it.
            let mut emit_at: Option<Instant> = None;
            let mut last_emitted: Option<Instant> = None;
            loop {
                let event = match emit_at {
                    Some(at) => event_rx.recv_timeout(at.saturating_duration_since(Instant::now())),
                    None => event_rx
                        .recv()
                        .map_err(|_| std::sync::mpsc::RecvTimeoutError::Disconnected),
                };
                match event {
                    Ok(Ok(event)) => {
                        if !may_change_history(&event) {
                            continue;
                        }
                        let now = Instant::now();
                        let mut at = now + DEBOUNCE;
                        if let Some(last) = last_emitted {
                            at = at.max(last + MIN_EMIT_INTERVAL);
                        }
                        emit_at = Some(at);
                    }
                    Ok(Err(_)) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        if emit_at.is_some_and(|at| Instant::now() >= at) {
                            emit_at = None;
                            last_emitted = Some(Instant::now());
                            if changed_tx.send(root_str.clone()).is_err() {
                                break;
                            }
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            ended_thread.store(true, Ordering::Relaxed);
        })
        .map_err(|e| AppError::General(format!("Failed to spawn watcher thread: {}", e)))?;

    Ok(WatcherHandle {
        _watcher: watcher,
        #[cfg(test)]
        ended,
    })
}

/// Whether an event says that history, refs or an operation in progress may have changed. Reading a
/// file is no change, so a refresh that reads `HEAD` doesn't cause the next one. When the system
/// lost notifications (its queue was full) the event names no file, and any of them may have moved.
fn may_change_history(event: &Event) -> bool {
    event.need_rescan()
        || (!matches!(event.kind, EventKind::Access(_) | EventKind::Other)
            && event.paths.iter().any(|path| is_history_path(path)))
}

/// Files whose change means history, refs or an in-progress operation changed. `FETCH_HEAD`,
/// `ORIG_HEAD`, `index` and lock files are ignored: they change on every fetch or staging
/// without moving anything the history view shows.
fn is_history_path(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.ends_with(".lock") {
        return false;
    }
    matches!(
        name,
        "HEAD" | "packed-refs" | "MERGE_HEAD" | "CHERRY_PICK_HEAD" | "REVERT_HEAD"
    ) || path
        .components()
        .any(|c| matches!(c, Component::Normal(part) if part == "refs"))
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_change_is_said_once_and_the_thread_ends_with_its_handle() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_watcher_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::git::exec::git_exec(&dir, &["init", "-q", "-b", "main"]).unwrap();
        let root = dir.to_string_lossy().to_string();
        let (tx, rx) = crossbeam_channel::unbounded();
        let handle = start_watcher(&root, tx).unwrap();
        std::fs::write(dir.join(".git").join("HEAD"), "ref: refs/heads/other\n").unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok(root.clone()));
        assert!(
            rx.recv_timeout(Duration::from_millis(800)).is_err(),
            "one change, said once"
        );

        let ended = handle.ended_flag();
        drop(handle);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ended.load(Ordering::Relaxed) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            ended.load(Ordering::Relaxed),
            "the thread ends with its handle"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A repository with two commits, removed when dropped.
    struct Fixture(PathBuf);

    impl Fixture {
        fn new(name: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "ctrlgit_watcher_{name}_{}_{nanos}_{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(dir.join("repo")).unwrap();
            let fixture = Self(dir);
            fixture.git(&["init", "-q", "-b", "main"]);
            fixture.git(&["config", "user.name", "Watcher"]);
            fixture.git(&["config", "user.email", "watcher@example.invalid"]);
            fixture.git(&["config", "core.autocrlf", "false"]);
            fixture.git(&["config", "maintenance.auto", "false"]);
            for message in ["first", "second"] {
                fixture.git(&["commit", "-q", "--allow-empty", "-m", message]);
            }
            fixture
        }

        fn repo(&self) -> PathBuf {
            self.0.join("repo")
        }

        fn git(&self, args: &[&str]) {
            crate::git::exec::git_exec(self.repo(), args).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Runs `change` and waits for the watcher to say it, then for it to have nothing more to say:
    /// what comes next is said for itself.
    fn said_after(rx: &crossbeam_channel::Receiver<String>, what: &str, change: impl FnOnce()) {
        change();
        assert!(
            rx.recv_timeout(Duration::from_secs(10)).is_ok(),
            "not said: {what}"
        );
        while rx.recv_timeout(Duration::from_millis(2500)).is_ok() {}
    }

    #[test]
    fn repo_auto_refresh__lost_notifications_count_as_a_change() {
        use notify::event::{AccessKind, AccessMode, CreateKind, Flag, ModifyKind, RenameMode};
        let head = || PathBuf::from("/r/.git/HEAD");
        assert!(
            may_change_history(&Event::new(EventKind::Other).set_flag(Flag::Rescan)),
            "the system's queue was full: it names no file"
        );
        assert!(!may_change_history(&Event::new(EventKind::Other)));
        for kind in [
            EventKind::Create(CreateKind::File),
            EventKind::Modify(ModifyKind::Any),
            EventKind::Modify(ModifyKind::Name(RenameMode::To)),
        ] {
            assert!(may_change_history(&Event::new(kind).add_path(head())));
            let index = PathBuf::from("/r/.git/index");
            assert!(!may_change_history(&Event::new(kind).add_path(index)));
        }
        let read = EventKind::Access(AccessKind::Open(AccessMode::Any));
        assert!(
            !may_change_history(&Event::new(read).add_path(head())),
            "reading HEAD is no change"
        );
    }

    /// Git removes the folders of `refs/` it empties and makes them again: a watch that ended with
    /// the first folder would miss what moves in the second.
    #[test]
    fn repo_auto_refresh__follows_folders_of_refs_made_removed_and_made_again() {
        let fixture = Fixture::new("folders");
        let (tx, rx) = crossbeam_channel::unbounded();
        let _handle = start_watcher(&fixture.repo().to_string_lossy(), tx).unwrap();
        said_after(&rx, "a branch in new folders", || {
            fixture.git(&["branch", "team/one/fix"]);
        });
        said_after(&rx, "the branch in the new folders moved", || {
            fixture.git(&["branch", "-f", "team/one/fix", "main~1"]);
        });
        said_after(&rx, "the refs packed, their folders gone", || {
            fixture.git(&["pack-refs", "--all"]);
        });
        assert!(!fixture.repo().join(".git/refs/heads/team").exists());
        said_after(&rx, "the branch in folders made again", || {
            fixture.git(&["branch", "-f", "team/one/fix", "main"]);
        });
        said_after(&rx, "the branch in folders made again, moved", || {
            fixture.git(&["branch", "-f", "team/one/fix", "main~1"]);
        });
        said_after(&rx, "the folder of the branch renamed", || {
            let heads = fixture.repo().join(".git/refs/heads");
            std::fs::rename(heads.join("team"), heads.join("squad")).unwrap();
        });
        said_after(&rx, "a branch moved in the renamed folder", || {
            fixture.git(&["branch", "-f", "squad/one/fix", "main"]);
        });
    }

    /// A linked worktree has its `HEAD` in a folder of its own, its branches in the repository's.
    #[test]
    fn repo_auto_refresh__sees_the_changes_of_a_linked_worktree() {
        let fixture = Fixture::new("linked");
        let linked = fixture.0.join("linked");
        let linked = linked.to_string_lossy();
        fixture.git(&["worktree", "add", "-q", "-b", "side", &linked]);
        let (tx, rx) = crossbeam_channel::unbounded();
        let _handle = start_watcher(&linked, tx).unwrap();
        said_after(&rx, "its HEAD detached", || {
            crate::git::exec::git_exec(&*linked, &["checkout", "-q", "--detach"]).unwrap();
        });
        said_after(&rx, "a branch made in the main worktree", || {
            fixture.git(&["branch", "made-elsewhere"]);
        });
    }

    /// `MERGE_HEAD` is created and written in place, and nothing else that counts moves with it.
    #[test]
    fn repo_auto_refresh__sees_a_merge_that_waits_for_its_commit() {
        let fixture = Fixture::new("merge");
        fixture.git(&["checkout", "-q", "-b", "side", "main~1"]);
        fixture.git(&["commit", "-q", "--allow-empty", "-m", "side"]);
        let (tx, rx) = crossbeam_channel::unbounded();
        let _handle = start_watcher(&fixture.repo().to_string_lossy(), tx).unwrap();
        said_after(&rx, "a merge not committed", || {
            fixture.git(&["merge", "-q", "--no-ff", "--no-commit", "main"]);
        });
        assert!(fixture.repo().join(".git/MERGE_HEAD").exists());
    }

    /// The Git folder can be removed while it is watched (on Windows the watch holds it open), and
    /// the thread still ends with the handle.
    #[test]
    fn repo_auto_refresh__a_git_folder_that_goes_stops_nothing() {
        let fixture = Fixture::new("gone");
        let (tx, rx) = crossbeam_channel::unbounded();
        let handle = start_watcher(&fixture.repo().to_string_lossy(), tx).unwrap();
        let git_dir = fixture.repo().join(".git");
        std::fs::remove_dir_all(&git_dir).unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(10)).is_ok());
        let ended = handle.ended_flag();
        assert!(!ended.load(Ordering::Relaxed), "still there for its handle");
        drop(handle);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ended.load(Ordering::Relaxed) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(ended.load(Ordering::Relaxed));
    }

    #[test]
    fn only_history_files_trigger_a_refresh() {
        for relevant in [
            "/r/.git/HEAD",
            "/r/.git/packed-refs",
            "/r/.git/MERGE_HEAD",
            "/r/.git/refs/heads/main",
            "/r/.git/refs/remotes/origin/main",
        ] {
            assert!(is_history_path(Path::new(relevant)), "{relevant}");
        }
        for ignored in [
            "/r/.git/FETCH_HEAD",
            "/r/.git/ORIG_HEAD",
            "/r/.git/index",
            "/r/.git/index.lock",
            "/r/.git/refs/heads/main.lock",
            "/r/.git/config",
        ] {
            assert!(!is_history_path(Path::new(ignored)), "{ignored}");
        }
    }
}
