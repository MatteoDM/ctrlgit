//! Cloning a repository.

use super::*;

/// Extracts the base repository name from a git clone URL.
/// Handles https, ssh, git@, and local file URLs.
pub fn extract_repo_name_from_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return String::new();
    }
    // `\`: a repository on a disk or a share, written as Windows writes it (`C:\work\proj`).
    let last_segment = if let Some(slash_idx) = trimmed.rfind(['/', '\\']) {
        &trimmed[slash_idx + 1..]
    } else if let Some(colon_idx) = trimmed.rfind(':') {
        &trimmed[colon_idx + 1..]
    } else {
        trimmed
    };

    let name = last_segment.trim_end_matches(".git");
    name.to_string()
}

/// Clones a remote repository into `target_dir`.
/// If `recurse_submodules` is true, `--recurse-submodules` is passed to git clone.
pub fn clone_repository(
    url: &str,
    target_dir: &str,
    recurse_submodules: bool,
) -> AppResult<String> {
    let never = std::sync::atomic::AtomicBool::new(false);
    clone_repository_with_progress(url, target_dir, recurse_submodules, &never, |_| {})
}

/// The error a clone stopped with [`clone_repository_with_progress`]'s `cancel` returns.
pub const CLONE_CANCELLED: &str = "Error: Clone cancelled";

/// Removes what a killed process left. On Windows its files stay locked for a moment, by the
/// processes it started or an antivirus, so a first failure is tried again for a short while.
fn remove_after_kill(path: &Path) {
    for attempt in 0..30 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = if path.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
        if !path.exists() {
            return;
        }
    }
}

/// Clones like [`clone_repository`], reporting what git prints as it goes ("Receiving objects:
/// 45% (450/1000)", one line at a time, to `on_progress`) and stopping when `cancel` is set.
///
/// A cancelled clone leaves nothing behind: the folder it was cloning into is removed when
/// the clone created it, emptied when it was an empty folder already. It returns
/// [`CLONE_CANCELLED`].
pub fn clone_repository_with_progress(
    url: &str,
    target_dir: &str,
    recurse_submodules: bool,
    cancel: &std::sync::atomic::AtomicBool,
    mut on_progress: impl FnMut(&str),
) -> AppResult<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    let clean_url = url.trim();
    if clean_url.is_empty() {
        return Err(AppError::General(
            "Repository URL cannot be empty".to_string(),
        ));
    }

    let clean_target = target_dir.trim();
    if clean_target.is_empty() {
        return Err(AppError::General(
            "Destination directory cannot be empty".to_string(),
        ));
    }

    let target_path = Path::new(clean_target);
    let target_existed = target_path.exists();
    if target_existed {
        if target_path.is_dir() {
            if let Ok(entries) = std::fs::read_dir(target_path)
                && entries.count() > 0
            {
                return Err(AppError::General(format!(
                    "Destination directory '{}' already exists and is not empty.",
                    clean_target
                )));
            }
        } else {
            return Err(AppError::General(format!(
                "Destination path '{}' already exists and is a file.",
                clean_target
            )));
        }
    }

    let parent_dir = target_path
        .parent()
        .filter(|p| p.exists())
        .unwrap_or_else(|| Path::new("."));

    let mut args = vec!["clone".to_string(), "--progress".to_string()];
    if recurse_submodules {
        args.push("--recurse-submodules".to_string());
    }
    // `--`: a URL that starts with `-` (`--upload-pack=<command>`) is not an option.
    args.push("--".to_string());
    args.push(clean_url.to_string());
    args.push(clean_target.to_string());
    let str_args: Vec<&str> = args.iter().map(String::as_str).collect();

    let start = Instant::now();
    let git_bin = crate::git::exec::find_git()?;
    let mut cmd = Command::new(&git_bin);
    crate::git::exec::hide_console_window(&mut cmd);
    crate::git::exec::english_messages(&mut cmd);
    crate::askpass::let_git_ask(&mut cmd);
    // An SSH clone goes through the SSH mode of Settings, as every other git does.
    crate::ssh::apply(&mut cmd, true);
    cmd.current_dir(parent_dir)
        .args(&str_args)
        // Questions go to CtrlGit's dialog, never to a terminal.
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    // A group of its own: a cancel stops what git started too (`git-remote-https`, ssh,
    // `index-pack`, git-lfs), which otherwise keeps the folder's files open and writes on.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::GitError(format!("Failed to start git process: {e}")))?;
    let tree = crate::git::exec::ProcessTree::of(&child, crate::git::exec::StopScope::Everything);

    // git rewrites its progress line with '\r': each rewrite is a line of its own here.
    let (tx, rx) = crossbeam_channel::unbounded::<String>();
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut line = Vec::new();
        while let Ok(n) = stderr.read(&mut buf) {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                if b == b'\r' || b == b'\n' {
                    if !line.is_empty() {
                        let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
                        line.clear();
                    }
                } else {
                    line.push(b);
                }
            }
        }
        if !line.is_empty() {
            let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
        }
    });

    // The lines that are not progress, for the error message (progress lines repeat a lot).
    let mut messages: Vec<String> = Vec::new();
    let mut handle_line = |line: String, messages: &mut Vec<String>| {
        on_progress(&line);
        if !is_progress_line(&line) {
            messages.push(line);
            if messages.len() > 40 {
                messages.remove(0);
            }
        }
    };
    let mut cancelled = false;
    let status = loop {
        while let Ok(line) = rx.recv_timeout(Duration::from_millis(50)) {
            handle_line(line, &mut messages);
            if cancel.load(Ordering::Relaxed) {
                break;
            }
        }
        if cancel.load(Ordering::Relaxed) && !cancelled {
            cancelled = true;
            crate::git::exec::stop_process_tree(&mut child, &tree);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
    };
    let _ = reader.join();
    for line in rx.try_iter() {
        handle_line(line, &mut messages);
    }

    let stderr_text = messages.join("\n");
    let success = !cancelled && status.is_some_and(|s| s.success());
    log_git_command_for_clone(parent_dir, &str_args, start, success, status, &stderr_text);

    if cancelled {
        // git cleans up after itself when it fails, not when it is killed.
        if target_existed {
            if let Ok(entries) = std::fs::read_dir(target_path) {
                for entry in entries.flatten() {
                    remove_after_kill(&entry.path());
                }
            }
        } else {
            remove_after_kill(Path::new(target_path));
        }
        return Err(AppError::General("Clone cancelled".to_string()));
    }
    if success {
        Ok(stderr_text)
    } else if !stderr_text.trim().is_empty() {
        Err(AppError::GitError(stderr_text.trim().to_string()))
    } else {
        Err(AppError::GitError(format!(
            "git clone exited with status {}",
            status.and_then(|s| s.code()).unwrap_or(-1)
        )))
    }
}

/// Whether a line git prints while cloning is a progress report ("Receiving objects:  45% …").
fn is_progress_line(line: &str) -> bool {
    clone_progress_percent(line).is_some()
}

/// The percentage in a progress line git prints while cloning: 45 for
/// "Receiving objects:  45% (450/1000), 1.20 MiB | 2.00 MiB/s".
pub fn clone_progress_percent(line: &str) -> Option<u8> {
    let percent_at = line.find('%')?;
    let digits: String = line[..percent_at]
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse::<u8>().ok().filter(|p| *p <= 100)
}

fn log_git_command_for_clone(
    dir: &Path,
    args: &[&str],
    start: std::time::Instant,
    success: bool,
    status: Option<std::process::ExitStatus>,
    stderr: &str,
) {
    crate::git::exec::log_git_command(
        dir,
        args,
        start.elapsed().as_millis() as u64,
        success,
        status.and_then(|s| s.code()),
        "",
        stderr,
    );
}
