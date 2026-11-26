//! The hooks set in the settings (`hook.<name>.command` run on each `hook.<name>.event`, Git
//! 2.54 and later) with an older git than the one the suite runs (plan after review 2026-11-25,
//! phase 7). Every way on "without hooks" must keep them off: *Continue without hooks*, the
//! retries without hooks, a commit without hooks. Git 2.54 reads `hook.<x>.enabled=false` as
//! the switch of the hook named `x` only (2.55 made it the event's too), so with 2.54 they ran.
//!
//! Ignored: run with `CTRLGIT_TEST_GIT` set to the git to check, one built in a scratch folder,
//! e.g. `CTRLGIT_TEST_GIT=~/git-2.54.0/bin/git cargo test -p ctrlgit-core --test
//! config_hooks_git_versions -- --ignored`. The test sets CtrlGit's git to it for this process
//! (its own binary), and builds its repository with it.

use ctrlgit_core::git::exec::without_hooks;
use ctrlgit_core::ops::{
    cherry_pick, commit_changes_without_hooks, continue_operation_without_hooks, merge, rebase,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git_bin() -> PathBuf {
    PathBuf::from(
        std::env::var("CTRLGIT_TEST_GIT").expect("CTRLGIT_TEST_GIT: the path of the git to check"),
    )
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(git_bin())
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join("no-global-config"))
        .env("GIT_EDITOR", "true")
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn commit_file(repo: &Path, file: &str, content: &str, message: &str) {
    fs::write(repo.join(file), content).unwrap();
    git(repo, &["add", file]);
    git(repo, &["commit", "-qm", message]);
}

fn root(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
#[ignore = "needs CTRLGIT_TEST_GIT, the path of an older git to check (2.54, 2.55)"]
fn hooks_set_in_the_settings_stay_off_without_hooks_with_this_git() {
    ctrlgit_core::git::exec::set_git_executable(Some(&git_bin()));
    let area = std::env::temp_dir().join(format!("ctrlgit_config_hooks_{}", std::process::id()));
    let _ = fs::remove_dir_all(&area);
    let repo = area.join("repo");
    fs::create_dir_all(&repo).unwrap();
    let version = ctrlgit_core::ops::git_version(root(&repo)).expect("the git's version");
    eprintln!("checking with git {version:?}");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    commit_file(&repo, "f.txt", "base\n", "base");
    git(&repo, &["checkout", "-q", "-b", "side"]);
    commit_file(&repo, "g.txt", "side\n", "side");
    git(&repo, &["checkout", "-q", "-b", "pick", "main"]);
    commit_file(&repo, "c.txt", "pick\n", "pick");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "c.txt", "main\n", "main");

    // A hook of the settings that refuses, and notes that it ran.
    let marker = area.join("ran");
    git(
        &repo,
        &[
            "config",
            "hook.guard.command",
            &format!("echo ran >> '{}'; exit 1", marker.display()),
        ],
    );
    for event in [
        "pre-rebase",
        "pre-commit",
        "prepare-commit-msg",
        "commit-msg",
        "pre-merge-commit",
    ] {
        git(&repo, &["config", "--add", "hook.guard.event", event]);
    }
    let ran = || {
        let ran = marker.exists();
        let _ = fs::remove_file(&marker);
        ran
    };

    // It runs: this git has the hooks of the settings.
    git(&repo, &["checkout", "-q", "side"]);
    rebase(root(&repo), "main", None).expect_err("the hook refuses the rebase");
    assert!(ran(), "this git runs no hook set in the settings");

    // The retry without hooks.
    without_hooks(|| rebase(root(&repo), "main", None)).expect("rebased with every hook off");
    assert!(
        !ran(),
        "a hook of the settings ran in the retry without hooks"
    );
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD~1"]),
        git(&repo, &["rev-parse", "main"])
    );

    // A commit without hooks (prepare-commit-msg and commit-msg too).
    fs::write(repo.join("n.txt"), "n\n").unwrap();
    git(&repo, &["add", "n.txt"]);
    commit_changes_without_hooks(root(&repo), "n", false, false, None, true)
        .expect("committed without hooks");
    assert!(!ran(), "a hook of the settings ran in Commit without hooks");

    // A cherry-pick that stops on a conflict, continued without hooks.
    git(&repo, &["checkout", "-q", "main"]);
    cherry_pick(root(&repo), "pick").expect_err("stops on the conflict");
    let _ = ran();
    fs::write(repo.join("c.txt"), "resolved\n").unwrap();
    git(&repo, &["add", "c.txt"]);
    continue_operation_without_hooks(root(&repo), "cherry-pick", None)
        .expect("Continue without hooks");
    assert!(
        !ran(),
        "a hook of the settings ran in Continue without hooks"
    );
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "pick");

    // A merge that stops on a conflict, continued without hooks.
    git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
    merge(root(&repo), "pick").expect_err("stops on the conflict");
    let _ = ran();
    fs::write(repo.join("c.txt"), "resolved\n").unwrap();
    git(&repo, &["add", "c.txt"]);
    continue_operation_without_hooks(root(&repo), "merge", None).expect("Continue without hooks");
    assert!(
        !ran(),
        "a hook of the settings ran in the merge's Continue without hooks"
    );
    assert_eq!(
        git(&repo, &["rev-list", "--count", "--merges", "HEAD"]),
        "1"
    );

    ctrlgit_core::git::exec::set_git_executable(None);
    let _ = fs::remove_dir_all(&area);
}
