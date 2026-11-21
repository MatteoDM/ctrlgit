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
