//! What a `.cmd` diff tool inherits on Windows from the `git difftool` CtrlGit starts, through
//! git's shell and the `ctrlgit` launcher (review 2026-11-18, W9). A file of its own: it sets
//! environment variables, which every test of a binary shares. On Unix:
//! `crates/ctrlgit-core/tests/diff_tool_environment.rs`.
#![cfg(windows)]

use ctrlgit_core::difftool::{DiffToolRange, run_diff_tool, set_tool_launcher};
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(root)
        .status()
        .expect("start git");
    assert!(status.success(), "git {args:?}");
}

#[test]
fn a_batch_diff_tool_gets_none_of_ctrlgit_s_answers_for_the_user() {
    let area =
        std::env::temp_dir().join(format!("cg_diff_tool_env_windows_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&area);
    let repo = area.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "first"]);
    std::fs::write(repo.join("a.txt"), "two\n").unwrap();
    let seen = area.join("environment.txt");
    let tool = area.join("tool.cmd");
    std::fs::write(
        &tool,
        format!("@echo off\r\nset > \"{}\"\r\n", seen.display()),
    )
    .unwrap();

    // What git gets while CtrlGit answers for the user: here set on this process, which git
    // inherits the same way.
    // SAFETY: the only test of this binary.
    unsafe {
        std::env::set_var("CTRLGIT_CREDENTIAL_TOKEN", "session-secret");
        std::env::set_var("CTRLGIT_CREDENTIAL_SOCKET", "127.0.0.1:1");
        std::env::set_var("CTRLGIT_ASKPASS_TOKEN", "passphrase-secret");
        std::env::set_var("GIT_ASKPASS", r"C:\ctrlgit-askpass.exe");
        std::env::set_var("SSH_ASKPASS", r"C:\ctrlgit-askpass.exe");
    }
    set_tool_launcher(Some(PathBuf::from(env!("CARGO_BIN_EXE_ctrlgit"))));
    let command = format!("\"{}\" $LOCAL $REMOTE", tool.display());
    run_diff_tool(
        repo.to_str().unwrap(),
        &command,
        &DiffToolRange::Unstaged,
        &["a.txt".to_string()],
        false,
    )
    .expect("the tool runs");
    let environment = std::fs::read_to_string(&seen).expect("the tool ran");
    let _ = std::fs::remove_dir_all(&area);
    for secret in [
        "session-secret",
        "passphrase-secret",
        "127.0.0.1:1",
        "ctrlgit-askpass",
    ] {
        assert!(
            !environment.contains(secret),
            "the diff tool was given {secret}:\n{environment}"
        );
    }
}
