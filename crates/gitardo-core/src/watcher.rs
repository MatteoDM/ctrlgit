use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use crossbeam_channel::Sender;
use crate::error::{AppError, AppResult};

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
    ).map_err(|e| AppError::General(format!("Failed to create watcher: {}", e)))?;

    let git_dir = repo_path.join(".git");
    if git_dir.exists() {
        let _ = watcher.watch(&git_dir, RecursiveMode::Recursive);
    }
    let _ = watcher.watch(&repo_path, RecursiveMode::NonRecursive);

    let root_str = root.to_string();

    std::thread::Builder::new()
        .name("gitardo-watcher".into())
        .spawn(move || {
            let _watcher = watcher; // Keep alive in this thread
            let mut debounce_timer: Option<Instant> = None;
            let debounce_duration = Duration::from_millis(400);
            let mut last_emitted = Instant::now() - Duration::from_secs(10);
            let min_emit_interval = Duration::from_millis(500);

            while !shutdown_thread.load(Ordering::Relaxed) {
                let mut had_events = false;
                while let Ok(res) = event_rx.try_recv() {
                    if let Ok(event) = res {
                        let is_noisy = event.paths.iter().any(|p| {
                            let p_str = p.to_string_lossy();
                            p_str.contains(".git/objects")
                                || p_str.contains(".git/logs")
                                || p_str.ends_with(".lock")
                                || p_str.ends_with('~')
                                || p_str.contains(".git/hooks")
                                || p_str.contains(".git/info")
                        });
                        if !is_noisy {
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

                std::thread::sleep(Duration::from_millis(50));
            }
        })
        .map_err(|e| AppError::General(format!("Failed to spawn watcher thread: {}", e)))?;

    Ok(WatcherHandle { shutdown })
}
