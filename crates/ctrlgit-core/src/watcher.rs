use crate::error::{AppError, AppResult};
use crossbeam_channel::Sender;
use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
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

    let git_path = repo_path.join(".git");
    let actual_git_dir = if git_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&git_path) {
            if let Some(rest) = content.trim().strip_prefix("gitdir:") {
                let p = PathBuf::from(rest.trim());
                if p.is_relative() {
                    repo_path.join(p).canonicalize().ok()
                } else {
                    p.canonicalize().ok()
                }
            } else {
                None
            }
        } else {
            None
        }
    } else if git_path.is_dir() {
        Some(git_path)
    } else {
        None
    };

    if let Some(git_dir) = actual_git_dir {
        let refs_dir = git_dir.join("refs");
        if refs_dir.exists() {
            let _ = watcher.watch(&refs_dir, RecursiveMode::Recursive);
        }
        let head_file = git_dir.join("HEAD");
        if head_file.exists() {
            let _ = watcher.watch(&head_file, RecursiveMode::NonRecursive);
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
                        let is_relevant = event.paths.iter().any(|p| {
                            let p_str = p.to_string_lossy();
                            (p_str.ends_with("HEAD") || p_str.contains("refs"))
                                && !p_str.ends_with(".lock")
                        });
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
