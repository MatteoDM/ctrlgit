//! "Skip hooks when replaying commits" for a stopped cherry-pick or rebase continued with a
//! message typed in the box. A file of its own: the setting is global to the process, and other
//! tests running alongside would replay with it.

#![cfg(unix)]

use ctrlgit_core::git::exec::set_skip_hooks_when_replaying;
use ctrlgit_core::ops::continue_operation;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(root: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

struct Area(PathBuf);
impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A repository whose every commit hook fails, stopped on a conflict by `command` (`cherry-pick
/// <commit>` or `rebase main`) run with the setting on.
fn stopped_with_failing_hooks(area: &Area, name: &str, command: &[&str]) -> PathBuf {
    let repo = area.0.join(name);
    fs::create_dir_all(&repo).expect("create repo");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    let commit = |content: &str, message: &str| {
        fs::write(repo.join("f.txt"), content).expect("write");
        git(&repo, &["add", "f.txt"]);
        git(&repo, &["commit", "-qm", message]);
    };
    commit("base\n", "base");
    git(&repo, &["checkout", "-q", "-b", "other"]);
    commit("theirs\n", "theirs");
    git(&repo, &["checkout", "-q", "main"]);
    commit("ours\n", "ours");
    if command[0] == "rebase" {
        git(&repo, &["checkout", "-q", "other"]);
    }
    for hook in ["pre-commit", "prepare-commit-msg", "commit-msg"] {
        let path = repo.join(".git/hooks").join(hook);
        fs::write(&path, "#!/bin/sh\necho refused by a hook >&2\nexit 1\n").expect("hook");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let target = if command[0] == "rebase" {
        "main"
    } else {
        "other"
    };
    let root = repo.to_str().expect("UTF-8").to_string();
    let result = match command[0] {
        // A rebase answers the stacked branches it moved; only whether it stopped matters here.
        "rebase" => ctrlgit_core::ops::rebase(&root, target, None).map(|_| ()),
        _ => ctrlgit_core::ops::cherry_pick(&root, target),
    };
    assert!(result.is_err(), "{command:?} stops on the conflict");
    fs::write(repo.join("f.txt"), "resolved\n").expect("resolve");
    git(&repo, &["add", "f.txt"]);
    repo
}

#[test]
fn a_continue_with_a_typed_message_skips_the_hooks_when_the_setting_says_so() {
    // The setting was looked for in the first argument only: `-c commit.cleanup=scissors rebase
    // --continue` and the `git commit` of a continued cherry-pick ran the hooks
    // (docs/reviews/CODE_REVIEW_2026-11.md, 4.12).
    let area = Area(std::env::temp_dir().join(format!(
        "ctrlgit_replay_hooks_setting_{}",
        std::process::id()
    )));
    set_skip_hooks_when_replaying(true);

    let repo = stopped_with_failing_hooks(&area, "pick", &["cherry-pick"]);
    continue_operation(repo.to_str().unwrap(), "cherry-pick", Some("picked, typed"))
        .expect("the cherry-pick continues without the hooks");
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "picked, typed");
    assert!(ctrlgit_core::git::gitdir::detect_operation(&repo).is_none());

    let repo = stopped_with_failing_hooks(&area, "rebase", &["rebase"]);
    continue_operation(repo.to_str().unwrap(), "rebase", Some("rebased, typed"))
        .expect("the rebase continues without the hooks");
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "rebased, typed");
    assert!(ctrlgit_core::git::gitdir::detect_operation(&repo).is_none());

    // With the setting off, the hooks run as git runs them.
    set_skip_hooks_when_replaying(false);
    let repo = stopped_with_failing_hooks(&area, "pick_hooks", &["cherry-pick"]);
    continue_operation(repo.to_str().unwrap(), "cherry-pick", Some("picked, typed"))
        .expect_err("a hook refuses the commit");
}
