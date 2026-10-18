use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;
use std::time::Instant;
use serde::{Deserialize, Serialize};
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitCommandLogEntry {
    pub id: u64,
    pub timestamp_str: String,
    pub repo_path: String,
    pub command: String,
    pub duration_ms: u64,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

static NEXT_CMD_ID: AtomicU64 = AtomicU64::new(1);
static COMMAND_LOG: RwLock<Option<VecDeque<GitCommandLogEntry>>> = RwLock::new(None);
const MAX_LOG_ENTRIES: usize = 600;

pub fn log_git_command(
    repo_path: &Path,
    args: &[&str],
    duration_ms: u64,
    success: bool,
    exit_code: Option<i32>,
    stdout: &str,
    stderr: &str,
) {
    let id = NEXT_CMD_ID.fetch_add(1, Ordering::Relaxed);
    let now = chrono::Local::now();
    let timestamp_str = now.format("%H:%M:%S%.3f").to_string();

    let entry = GitCommandLogEntry {
        id,
        timestamp_str,
        repo_path: repo_path.display().to_string(),
        command: format!("git {}", args.join(" ")),
        duration_ms,
        success,
        exit_code,
        stdout: if stdout.len() > 100_000 {
            format!("{}...\n[truncated {} bytes]", &stdout[..100_000], stdout.len() - 100_000)
        } else {
            stdout.to_string()
        },
        stderr: stderr.to_string(),
    };

    if let Ok(mut lock) = COMMAND_LOG.write() {
        let queue = lock.get_or_insert_with(VecDeque::new);
        if queue.len() >= MAX_LOG_ENTRIES {
            queue.pop_front();
        }
        queue.push_back(entry);
    }
}

pub fn get_git_command_log() -> Vec<GitCommandLogEntry> {
    if let Ok(lock) = COMMAND_LOG.read() {
        if let Some(queue) = lock.as_ref() {
            return queue.iter().cloned().collect();
        }
    }
    Vec::new()
}

pub fn clear_git_command_log() {
    if let Ok(mut lock) = COMMAND_LOG.write() {
        if let Some(queue) = lock.as_mut() {
            queue.clear();
        }
    }
}

/// Finds the `git` executable on the host system using the `which` crate.
pub fn find_git() -> AppResult<PathBuf> {
    which::which("git").map_err(|e| AppError::GitError(format!("Git executable not found in PATH: {}", e)))
}

/// Executes a git command in the given repository path.
pub fn git_exec<P: AsRef<Path>, S: AsRef<str>>(repo_path: P, args: &[S]) -> AppResult<String> {
    git_exec_internal(repo_path.as_ref(), args, None)
}

/// Executes a git command in the given repository path, passing standard input.
pub fn git_exec_stdin<P: AsRef<Path>, S: AsRef<str>>(
    repo_path: P,
    args: &[S],
    stdin_data: &str,
) -> AppResult<String> {
    git_exec_internal(repo_path.as_ref(), args, Some(stdin_data))
}

fn git_exec_internal<S: AsRef<str>>(
    repo_path: &Path,
    args: &[S],
    stdin_data: Option<&str>,
) -> AppResult<String> {
    let start_time = Instant::now();
    let git_bin = find_git()?;
    let str_args: Vec<&str> = args.iter().map(|s| s.as_ref()).collect();

    println!("[git] {} $ git {}", repo_path.display(), str_args.join(" "));

    let mut cmd = Command::new(&git_bin);
    cmd.current_dir(repo_path);
    cmd.args(&str_args);

    // Disable terminal prompts
    cmd.env("GIT_TERMINAL_PROMPT", "0");

    // Disable optional locks on read-only inspection commands to avoid contention
    if let Some(&first) = str_args.first() {
        if is_read_only(first) {
            cmd.env("GIT_OPTIONAL_LOCKS", "0");
        }
    }

    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| {
        let duration_ms = start_time.elapsed().as_millis() as u64;
        log_git_command(repo_path, &str_args, duration_ms, false, None, "", &format!("Failed to start git process: {}", e));
        AppError::GitError(format!("Failed to start git process: {}", e))
    })?;

    if let Some(input) = stdin_data {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input.as_bytes());
        }
    }

    let output = child.wait_with_output().map_err(|e| {
        let duration_ms = start_time.elapsed().as_millis() as u64;
        log_git_command(repo_path, &str_args, duration_ms, false, None, "", &format!("Failed reading git output: {}", e));
        AppError::GitError(format!("Failed reading git output: {}", e))
    })?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let duration_ms = start_time.elapsed().as_millis() as u64;

    let success = output.status.success() || (str_args.first() == Some(&"diff") && output.status.code() == Some(1) && !stdout.is_empty());

    log_git_command(repo_path, &str_args, duration_ms, success, output.status.code(), &stdout, &stderr);

    if success {
        Ok(stdout)
    } else {
        let err_msg = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else if !stdout.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            format!(
                "git {} exited with status {}",
                str_args.first().unwrap_or(&""),
                output.status.code().unwrap_or(-1)
            )
        };
        Err(AppError::GitError(err_msg))
    }
}

fn is_read_only(cmd: &str) -> bool {
    matches!(
        cmd,
        "log"
            | "status"
            | "diff"
            | "diff-tree"
            | "rev-parse"
            | "symbolic-ref"
            | "for-each-ref"
            | "show"
            | "blame"
            | "config"
            | "ls-files"
            | "ls-tree"
            | "worktree"
            | "reflog"
    )
}
