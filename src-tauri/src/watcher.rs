use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;
use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;
use crate::error::{AppError, AppResult};

pub struct WatcherHandle {
    _shutdown_tx: oneshot::Sender<()>,
}

pub fn start_watcher(root: &str, app_handle: AppHandle) -> AppResult<WatcherHandle> {
    let repo_path = PathBuf::from(root);
    if !repo_path.exists() {
        return Err(AppError::General(format!("Path does not exist: {}", root)));
    }

    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    let (event_tx, event_rx) = channel::<notify::Result<Event>>();

    let mut watcher = RecommendedWatcher::new(
        move |res| {
            let _ = event_tx.send(res);
        },
        Config::default(),
    ).map_err(|e| AppError::General(format!("Failed to create watcher: {}", e)))?;

    let git_dir = repo_path.join(".git");
    if git_dir.exists() {
        // Watch .git/HEAD, .git/refs, .git/index specifically or .git non-recursively
        let _ = watcher.watch(&git_dir, RecursiveMode::Recursive);
    }
    let _ = watcher.watch(&repo_path, RecursiveMode::NonRecursive);

    let root_str = root.to_string();

    tauri::async_runtime::spawn(async move {
        let _watcher = watcher; // Keep alive in this task
        let mut debounce_timer: Option<tokio::time::Instant> = None;
        let debounce_duration = Duration::from_millis(300);

        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    break;
                }
                _ = tokio::time::sleep(Duration::from_millis(50)) => {
                    // Check for incoming notify events
                    let mut had_events = false;
                    while let Ok(res) = event_rx.try_recv() {
                        if let Ok(event) = res {
                            // Filter out noisy paths like .git/objects
                            let is_noisy = event.paths.iter().any(|p| {
                                let p_str = p.to_string_lossy();
                                p_str.contains(".git/objects") || p_str.contains(".git/logs")
                            });
                            if !is_noisy {
                                had_events = true;
                            }
                        }
                    }

                    if had_events {
                        debounce_timer = Some(tokio::time::Instant::now() + debounce_duration);
                    }

                    if let Some(target) = debounce_timer {
                        if tokio::time::Instant::now() >= target {
                            debounce_timer = None;
                            let _ = app_handle.emit("repo-changed", &root_str);
                        }
                    }
                }
            }
        }
    });

    Ok(WatcherHandle {
        _shutdown_tx: shutdown_tx,
    })
}
