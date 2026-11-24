//! What the integration tests of ctrlgit-core share: the `git` their fixtures run.
//!
//! The fixtures build their repositories with a `git` that reads neither the system's nor the
//! user's global configuration, so no test depends on the machine it runs on (as the e2e tests
//! and the benchmarks already did): `core.fsmonitor=true` in the user's file started a file
//! system monitor daemon in every test repository, which kept the folder open on Windows (it
//! could not be removed) and kept git's untracked cache right (a stale one could not be made);
//! Git for Windows' system file turns `core.autocrlf` on. The commands of CtrlGit the tests call
//! still read both, as they do for the user.

#![allow(dead_code)]

use std::path::PathBuf;
use std::process::Command;

/// `git`, for a test's fixture: see the module.
pub fn git() -> Command {
    let mut command = Command::new("git");
    isolated(&mut command);
    command
}

/// Makes `command` (a `git`) read neither the system nor the user's global configuration.
pub fn isolated(command: &mut Command) -> &mut Command {
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", empty_config())
}

/// An empty file to stand for the user's global configuration.
fn empty_config() -> PathBuf {
    let empty = std::env::temp_dir().join("ctrlgit_tests_empty_gitconfig");
    if !empty.exists() {
        // Created, never truncated: another test may be reading it.
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&empty);
    }
    empty
}

/// Writes `script` to `path` as an executable that a test then starts directly.
///
/// A `cat` started by a separate `sh` writes it, never this process: a test binary runs its tests
/// on several threads, and a process one of them starts holds a copy of every descriptor open at
/// that moment until its own exec. Linux refuses to start a file open for writing ("Text file
/// busy"), so a script this process wrote could fail to start while another test was starting
/// git, for as long as the machine took to schedule that child. Only that `cat` ever opens the
/// file for writing, and it has exited when this returns. The library's own tests have a copy
/// (`src/ops/platform_tests.rs`).
#[cfg(unix)]
pub fn write_executable(path: &std::path::Path, script: impl AsRef<[u8]>) {
    use std::io::Write;
    let mut shell = Command::new("sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start sh to write the script");
    // Dropped at the end of the statement: `cat` gets its end of file. A shell that could not
    // create the file stops reading, so its exit status is checked before the write's error.
    let sent = shell
        .stdin
        .take()
        .expect("the shell's standard input")
        .write_all(script.as_ref());
    let status = shell.wait().expect("wait for sh");
    assert!(status.success(), "write {}: {status}", path.display());
    sent.expect("send the script");
}
