use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use crate::error::{AppError, AppResult};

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
        AppError::GitError(format!("Failed to start git process: {}", e))
    })?;

    if let Some(input) = stdin_data {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input.as_bytes());
        }
    }

    let output = child.wait_with_output().map_err(|e| {
        AppError::GitError(format!("Failed reading git output: {}", e))
    })?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    if output.status.success() {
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
