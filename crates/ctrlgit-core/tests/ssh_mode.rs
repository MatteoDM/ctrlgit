//! The SSH mode of Settings reaches every git CtrlGit starts — commands the user runs, the
//! background fetch, the clone — and the System mode leaves git's own configuration in charge.
//! A file of its own: the mode is global to the process, and other tests running alongside in
//! the same binary would run their git with it.
//!
//! The ssh started is the real one, sent to a port nothing listens on: it names the identity
//! file it was given before it fails to connect, which says which command git ran.

use ctrlgit_core::git::exec::{git_exec, git_exec_without_prompts};
use ctrlgit_core::ops::clone_repository_with_progress;
use ctrlgit_core::ssh::{current_command, set_ssh};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// One test at a time: they change the mode of the whole process.
static MODE: Mutex<()> = Mutex::new(());

/// Nothing listens on port 1: ssh fails at once, after naming its identity files.
const UNREACHABLE: &str = "ssh://git@127.0.0.1:1/nowhere.git";

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

struct Area(PathBuf);
impl Drop for Area {
    fn drop(&mut self) {
        set_ssh("system", "", "ask");
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn area(name: &str) -> Area {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_ssh_mode_{name}_{}_{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create the test folder");
    git(&dir, &["init", "-q", "-b", "main"]);
    Area(dir)
}

/// The `GIT_SSH_COMMAND` the git started by `run` had, read by a shell alias.
fn ssh_command_seen(run: impl Fn(&[&str]) -> String) -> String {
    run(&[
        "-c",
        "alias.ssh-seen=!printf '%s' \"${GIT_SSH_COMMAND-unset}\"",
        "ssh-seen",
    ])
}

/// What `git ls-remote` of the unreachable remote wrote, through CtrlGit.
fn ls_remote_error(repo: &Path) -> String {
    let error = git_exec(repo, &["ls-remote", UNREACHABLE]).expect_err("nothing listens there");
    error.to_string()
}

#[test]
fn every_mode_reaches_the_commands_the_user_runs_and_the_background_ones() {
    let _turn = MODE.lock().unwrap_or_else(|e| e.into_inner());
    let area = area("env");
    let repo = area.0.as_path();
    let asked = |args: &[&str]| git_exec(repo, args).expect("run the alias");
    let unasked = |args: &[&str]| git_exec_without_prompts(repo, args).expect("run the alias");

    set_ssh("system", "/keys/ignored", "yes");
    assert_eq!(current_command(), None);
    assert_eq!(ssh_command_seen(asked), "unset");
    assert_eq!(ssh_command_seen(unasked), "unset");

    set_ssh("ctrlgitKey", "/keys/ctrlgit_ed25519", "acceptNew");
    assert_eq!(
        ssh_command_seen(asked),
        "ssh -i '/keys/ctrlgit_ed25519' -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new"
    );
    assert_eq!(
        ssh_command_seen(unasked),
        "ssh -i '/keys/ctrlgit_ed25519' -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new -o BatchMode=yes"
    );

    set_ssh("localAgent", "/keys/ctrlgit_ed25519", "ask");
    let agent = ssh_command_seen(asked);
    assert!(
        agent.ends_with(" -o StrictHostKeyChecking=ask") && !agent.contains("ctrlgit_ed25519"),
        "{agent}"
    );
    #[cfg(windows)]
    if Path::new(r"C:\Windows\System32\OpenSSH\ssh.exe").is_file() {
        assert!(
            agent
                .to_ascii_lowercase()
                .contains("/system32/openssh/ssh.exe'"),
            "{agent}"
        );
    }
}

#[test]
fn the_system_mode_leaves_core_ssh_command_in_charge_and_the_others_replace_it() {
    let _turn = MODE.lock().unwrap_or_else(|e| e.into_inner());
    let area = area("core");
    let repo = area.0.as_path();
    git(
        repo,
        &[
            "config",
            "core.sshCommand",
            "ssh -i /nonexistent/configured-key -o BatchMode=yes",
        ],
    );

    set_ssh("system", "", "ask");
    let error = ls_remote_error(repo);
    assert!(error.contains("configured-key"), "{error}");

    set_ssh("ctrlgitKey", "/nonexistent/ctrlgit-key", "yes");
    let error = ls_remote_error(repo);
    assert!(
        error.contains("ctrlgit-key") && !error.contains("configured-key"),
        "{error}"
    );
}

#[test]
fn an_ssh_clone_goes_through_the_mode_of_settings() {
    let _turn = MODE.lock().unwrap_or_else(|e| e.into_inner());
    let area = area("clone");
    set_ssh("ctrlgitKey", "/nonexistent/clone-key", "yes");
    let target = area.0.join("cloned");
    let mut lines = Vec::new();
    let never = std::sync::atomic::AtomicBool::new(false);
    let result = clone_repository_with_progress(
        UNREACHABLE,
        target.to_str().unwrap(),
        false,
        &never,
        |line| lines.push(line.to_string()),
    );
    assert!(result.is_err(), "nothing listens there");
    let said = lines.join("\n");
    assert!(said.contains("clone-key"), "{said}");
    assert!(!target.exists(), "a failed clone leaves no folder");
}
