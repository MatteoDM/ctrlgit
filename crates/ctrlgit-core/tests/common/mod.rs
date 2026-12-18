//! What the integration tests of ctrlgit-core share: the `git` their fixtures run.
//!
//! The fixtures build their repositories with a `git` that reads neither the system's nor the
//! user's global configuration, so no test depends on the machine it runs on (as the e2e tests
//! and the benchmarks already did): `core.fsmonitor=true` in the user's file started a file
//! system monitor daemon in every test repository, which kept the folder open on Windows (it
//! could not be removed) and kept git's untracked cache right (a stale one could not be made);
//! Git for Windows' system file turns `core.autocrlf` on. Since phase 3b of the 0.34 plan the
//! commands of CtrlGit the tests call read neither (RS13): [`isolation`], before `main`.

#![allow(dead_code)]

#[path = "../../src/test_isolation.rs"]
mod isolation;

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

/// An empty file to stand for the user's global configuration: the process's own, in a folder
/// only its user can write ([`isolation::fixture_config`]).
fn empty_config() -> PathBuf {
    isolation::fixture_config()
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

/// Makes an ed25519 key with no passphrase at `path` (and `path.pub`) with the `ssh-keygen` on
/// PATH, for the tests that sign with SSH; `false` when there is none, or it failed or hung.
///
/// No `ssh-keygen -?` probe first, and never an unbounded wait: the system's OpenSSH on Windows
/// can wait for input forever when its output is not a terminal (a run of the suite there stood
/// 17 minutes on `ssh-keygen -?`). Still running after 60 s, it is stopped and the test goes on
/// as if there were none.
pub fn make_ssh_key(path: &std::path::Path) -> bool {
    let child = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "ctrlgit-test", "-f"])
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        eprintln!("no ssh-keygen: skipped");
        return false;
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return true,
            Ok(Some(_)) | Err(_) => {
                let said = child
                    .wait_with_output()
                    .map(|o| String::from_utf8_lossy(&o.stderr).trim().to_string())
                    .unwrap_or_default();
                eprintln!("ssh-keygen failed ({said}): skipped");
                return false;
            }
            Ok(None) if std::time::Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                eprintln!("ssh-keygen still running after 60 s: stopped, skipped");
                return false;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
}

/// The in-process reads switched on or off for the whole process ([`in_process_reads`]): only one
/// test of a binary at a time, and on again after it, a failure too.
pub struct InProcessReads {
    _turn: std::sync::MutexGuard<'static, ()>,
}

impl InProcessReads {
    /// Reads in process (`true`) or with git (`false`) until the next call, or the end.
    pub fn set(&self, in_process: bool) {
        ctrlgit_core::git::inproc::set_enabled(in_process);
    }
}

impl Drop for InProcessReads {
    fn drop(&mut self) {
        ctrlgit_core::git::inproc::set_enabled(true);
    }
}

/// The switch of the in-process reads (`inproc::set_enabled`), which every thread of the
/// process reads: a test that compares both ways holds it, so two such tests never turn it
/// off under each other, and it is on again when the test ends however it ends.
pub fn in_process_reads() -> InProcessReads {
    static SWITCH: std::sync::Mutex<()> = std::sync::Mutex::new(());
    InProcessReads {
        _turn: SWITCH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    }
}
