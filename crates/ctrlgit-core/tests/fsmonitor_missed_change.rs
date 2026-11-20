//! A change git's file system monitor missed (`core.fsmonitor`): git trusts the monitor's list
//! of changed files, so `git add` of the file did nothing and said nothing, `git restore` and
//! `git stash` found no change, while CtrlGit, which reads the files themselves, showed it
//! modified. Seen in a submodule on Windows, where the built-in daemon had missed an edit: the
//! file could not be staged, and the commit left it out.
//!
//! The monitor here is a hook that never reports a change, as that daemon did.

use ctrlgit_core::ops;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    git_with(dir, args, &[])
}

fn git_with(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .envs(env.iter().copied())
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// What git sees when it looks at the files themselves. Without writing the index, which
/// would drop the monitor's token.
fn real_status(dir: &Path) -> String {
    git_with(
        dir,
        &["-c", "core.fsmonitor=false", "status", "--porcelain"],
        &[("GIT_OPTIONAL_LOCKS", "0")],
    )
}

/// A repository with `a.txt` and `b.txt` committed, a monitor that never reports a change and
/// whose token is in the index, then `a.txt` changed: a change the monitor missed.
fn repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_fsmonitor_missed_{name}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "T"),
        ("user.email", "t@example.invalid"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
    ] {
        git(&repo, &["config", key, value]);
    }
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    std::fs::write(repo.join("b.txt"), "b\n").unwrap();
    // Written a while before the index, as files usually are: git checks a file written in the
    // same second as the index whatever the monitor says ("racy git").
    let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    for file in ["a.txt", "b.txt"] {
        std::fs::File::options()
            .write(true)
            .open(repo.join(file))
            .and_then(|f| f.set_modified(earlier))
            .unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "base"]);

    // Version 2 of the hook protocol: a token, then the changed paths (none).
    let hook = dir.join("fsmonitor-hook");
    std::fs::write(&hook, "#!/bin/sh\nprintf 'token\\0'\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    // Run by git's shell, also on Windows: forward slashes.
    let hook = hook.to_string_lossy().replace('\\', "/");
    git(&repo, &["config", "core.fsmonitor", &hook]);
    // A status that may write the index saves the monitor's token in it; the files are then
    // marked as the monitor last saw them, unchanged (git does it on its own as it goes).
    git(&repo, &["status", "--porcelain"]);
    git(
        &repo,
        &["update-index", "--fsmonitor-valid", "--", "a.txt", "b.txt"],
    );

    std::fs::write(
        repo.join("a.txt"),
        "a changed where the monitor didn't look\n",
    )
    .unwrap();
    assert_eq!(real_status(&repo), " M a.txt\n");
    assert_eq!(
        git(&repo, &["status", "--porcelain"]),
        "",
        "the monitor hides the change from git"
    );
    git(&repo, &["add", "--", "a.txt"]);
    assert_eq!(
        real_status(&repo),
        " M a.txt\n",
        "git add alone leaves the change unstaged"
    );
    repo
}

#[test]
fn a_change_the_monitor_missed_is_staged_and_committed() {
    let repo = repo("stage");
    let root = repo.to_str().unwrap();
    ops::stage_files(root, &["a.txt".to_string()]).unwrap();
    assert_eq!(real_status(&repo), "M  a.txt\n");
    ops::commit_changes(root, "test", false).unwrap();
    assert_eq!(
        git(&repo, &["show", "HEAD:a.txt"]),
        "a changed where the monitor didn't look\n"
    );
    assert_eq!(real_status(&repo), "");
    // git's own status is right again: the monitor's token, which missed the change, is gone.
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}

#[test]
fn stage_all_takes_a_change_the_monitor_missed() {
    let repo = repo("stage_all");
    ops::stage_all(repo.to_str().unwrap()).unwrap();
    assert_eq!(real_status(&repo), "M  a.txt\n");
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}

#[test]
fn a_change_the_monitor_missed_is_discarded() {
    let repo = repo("discard");
    ops::discard_unstaged_files(repo.to_str().unwrap(), &["a.txt".to_string()]).unwrap();
    assert_eq!(std::fs::read_to_string(repo.join("a.txt")).unwrap(), "a\n");
    assert_eq!(real_status(&repo), "");
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}

#[test]
fn a_change_the_monitor_missed_is_stashed() {
    let repo = repo("stash");
    ops::stash_push(repo.to_str().unwrap(), None, false, Some("missed")).unwrap();
    assert_eq!(real_status(&repo), "");
    assert_eq!(
        git(&repo, &["show", "stash@{0}:a.txt"]),
        "a changed where the monitor didn't look\n"
    );
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}

#[test]
fn a_checkout_never_overwrites_a_change_the_monitor_missed() {
    let repo = repo("checkout");
    let root = repo.to_str().unwrap();
    // Another branch with another a.txt, made without touching the working tree.
    let blob = Command::new("git")
        .args(["hash-object", "-w", "--stdin"])
        .current_dir(&repo)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(b"a on other\n")?;
            child.wait_with_output()
        })
        .unwrap();
    let blob = String::from_utf8_lossy(&blob.stdout).trim().to_string();
    let b_blob = git(&repo, &["rev-parse", "HEAD:b.txt"]);
    let tree_input = format!(
        "100644 blob {blob}\ta.txt\n100644 blob {}\tb.txt\n",
        b_blob.trim()
    );
    let tree = Command::new("git")
        .args(["mktree"])
        .current_dir(&repo)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child
                .stdin
                .take()
                .unwrap()
                .write_all(tree_input.as_bytes())?;
            child.wait_with_output()
        })
        .unwrap();
    let tree = String::from_utf8_lossy(&tree.stdout).trim().to_string();
    let commit = git(&repo, &["commit-tree", &tree, "-p", "HEAD", "-m", "other"]);
    git(&repo, &["branch", "other", commit.trim()]);

    let result = ops::checkout(root, "other");
    assert!(result.is_err(), "{result:?}");
    assert_eq!(
        std::fs::read_to_string(repo.join("a.txt")).unwrap(),
        "a changed where the monitor didn't look\n",
        "the change is still there"
    );
    assert_eq!(git(&repo, &["branch", "--show-current"]).trim(), "main");
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}
