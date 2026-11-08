use crate::error::{AppError, AppResult};
use crossbeam_channel::Sender;
use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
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
        Config::default(),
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
                        // Read/access events are ignored, so inspecting HEAD doesn't loop.
                        if matches!(
                            event.kind,
                            notify::EventKind::Access(_) | notify::EventKind::Other
                        ) || !event.paths.iter().any(|p| is_history_path(p))
                        {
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
