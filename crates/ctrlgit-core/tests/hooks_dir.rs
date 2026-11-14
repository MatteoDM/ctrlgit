//! The `core.hooksPath` CtrlGit uses while replaying commits. A file of its own: the test sets
//! `TMPDIR` before the first git command of the process, which other tests running alongside in
//! the same binary would see.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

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

fn commit(repo: &Path, file: &str, message: &str) {
    fs::write(repo.join(file), format!("{file}\n")).expect("write");
    git(repo, &["add", file]);
    git(repo, &["commit", "-qm", message]);
}

#[test]
fn the_empty_hooks_directory_is_private() {
    // Another user of the machine creates the folder CtrlGit used to share in the temporary
    // directory, with a hook in it (docs/reviews/GIT_SEMANTICS_AUDIT.md, 6).
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let area: PathBuf =
        std::env::temp_dir().join(format!("ctrlgit_hooks_dir_{}_{nanos}", std::process::id()));
    let shared_tmp = area.join("tmp");
    let planted = shared_tmp.join("ctrlgit-no-hooks");
    fs::create_dir_all(&planted).expect("create planted folder");
    let marker = area.join("planted-hook-ran");
    for hook in ["post-rewrite", "post-checkout", "pre-rebase", "post-commit"] {
        let path = planted.join(hook);
        fs::write(&path, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).expect("write hook");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
        }
    }
    // SAFETY: set before any other thread of this test binary starts a process.
    unsafe {
        std::env::set_var("TMPDIR", &shared_tmp);
        std::env::set_var("TEMP", &shared_tmp);
        std::env::set_var("TMP", &shared_tmp);
    }

    let repo = area.join("repo");
    fs::create_dir_all(&repo).expect("create repo");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    commit(&repo, "a.txt", "base");
    git(&repo, &["checkout", "-q", "-b", "feature"]);
    commit(&repo, "b.txt", "feature");
    git(&repo, &["checkout", "-q", "main"]);
    commit(&repo, "c.txt", "main");
    git(&repo, &["checkout", "-q", "feature"]);

    // Only "Skip hooks when replaying commits" points core.hooksPath at the empty folder.
    ctrlgit_core::git::exec::set_skip_hooks_when_replaying(true);
    ctrlgit_core::ops::rebase(repo.to_str().expect("UTF-8"), "main", None).expect("rebase");
    assert!(
        !marker.exists(),
        "a hook planted in the shared temporary directory ran"
    );

    let dir = ctrlgit_core::git::exec::no_hooks_dir().expect("hooks path");
    assert_ne!(dir, planted.as_path());
    assert!(
        fs::read_dir(dir).map_or(true, |mut entries| entries.next().is_none()),
        "no hook in {}",
        dir.display()
    );

    fs::remove_dir_all(&area).expect("remove test area");
}
