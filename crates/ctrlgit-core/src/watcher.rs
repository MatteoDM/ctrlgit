use crate::error::{AppError, AppResult};
use crossbeam_channel::Sender;
use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

pub struct WatcherHandle {
    shutdown: Arc<AtomicBool>,
}

impl Drop for WatcherHandle {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
    }
}

pub fn start_watcher(root: &str, changed_tx: Sender<String>) -> AppResult<WatcherHandle> {
    let repo_path = PathBuf::from(root);
    if !repo_path.exists() {
        return Err(AppError::General(format!("Path does not exist: {}", root)));
    }

    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_thread = Arc::clone(&shutdown);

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

    std::thread::Builder::new()
        .name("ctrlgit-watcher".into())
        .spawn(move || {
            let _watcher = watcher; // Keep alive in this thread
            let mut debounce_timer: Option<Instant> = None;
            let debounce_duration = Duration::from_millis(500);
            let mut last_emitted = Instant::now() - Duration::from_secs(10);
            let min_emit_interval = Duration::from_millis(1500);

            while !shutdown_thread.load(Ordering::Relaxed) {
                let mut had_events = false;
                while let Ok(res) = event_rx.try_recv() {
                    if let Ok(event) = res {
                        // Completely ignore read/access events so inspecting HEAD doesn't trigger loop
                        match event.kind {
                            notify::EventKind::Access(_) => continue,
                            notify::EventKind::Other => continue,
                            _ => {}
                        }
                        let is_relevant = event.paths.iter().any(|p| is_history_path(p));
                        if is_relevant {
                            had_events = true;
                        }
                    }
                }

                if had_events {
                    debounce_timer = Some(Instant::now() + debounce_duration);
                }

                if let Some(target) = debounce_timer {
                    let now = Instant::now();
                    if now >= target && now.duration_since(last_emitted) >= min_emit_interval {
                        debounce_timer = None;
                        last_emitted = now;
                        let _ = changed_tx.send(root_str.clone());
                    }
                }

                std::thread::sleep(Duration::from_millis(100));
            }
        })
        .map_err(|e| AppError::General(format!("Failed to spawn watcher thread: {}", e)))?;

    Ok(WatcherHandle { shutdown })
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
    use super::is_history_path;
    use std::path::Path;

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
