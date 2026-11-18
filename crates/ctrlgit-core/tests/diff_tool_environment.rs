//! What the external diff tool inherits from the `git difftool` CtrlGit starts. A file of its
//! own: it sets environment variables, which every test of a binary shares.
#![cfg(unix)]

use ctrlgit_core::difftool::{DiffToolRange, run_diff_tool};
use std::path::Path;
use std::process::Command;

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(root)
        .status()
        .expect("start git");
    assert!(status.success(), "git {args:?}");
}

/// Review 2026-11-18, M2: CtrlGit lets the git it starts ask it for passwords (`GIT_ASKPASS`,
/// its sockets and tokens, a credential helper of its own in `GIT_CONFIG_*`). git hands its
/// environment to the diff tool, and an editor such as VS Code keeps it for its extensions and
/// terminals as long as it runs. The tool gets none of it.
#[test]
fn the_diff_tool_gets_none_of_ctrlgit_s_answers_for_the_user() {
    let area = std::env::temp_dir().join(format!("ctrlgit_diff_tool_env_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&area);
    let repo = area.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "first"]);
    std::fs::write(repo.join("a.txt"), "two\n").unwrap();
    let seen = area.join("environment.txt");
    let script = area.join("tool.sh");
    std::fs::write(&script, format!("#!/bin/sh\nenv > '{}'\n", seen.display())).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    // What git gets while CtrlGit answers for the user: here set on this process, which git
    // inherits the same way.
    // SAFETY: the only test of this binary.
    unsafe {
        std::env::set_var("CTRLGIT_CREDENTIAL_TOKEN", "session-secret");
        std::env::set_var("CTRLGIT_CREDENTIAL_SOCKET", "/tmp/ctrlgit.sock");
        std::env::set_var("CTRLGIT_ASKPASS_TOKEN", "passphrase-secret");
        std::env::set_var("GIT_ASKPASS", "/usr/bin/ctrlgit-askpass");
        std::env::set_var("SSH_ASKPASS", "/usr/bin/ctrlgit-askpass");
    }
    let command = format!("\"{}\" $LOCAL $REMOTE", script.display());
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
        "/tmp/ctrlgit.sock",
        "ctrlgit-askpass",
    ] {
        assert!(
            !environment.contains(secret),
            "the diff tool was given {secret}:\n{environment}"
        );
    }
}
