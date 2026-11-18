//! *Locally Ignored Files* in a sparse checkout. A file of its own: it turns the in-process
//! reads off and on, which every test of a binary shares.

use std::path::Path;
use std::process::Command;

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Review 2026-11-18, A9: git marks the files a sparse checkout leaves out `skip-worktree`. They
/// are not files the user ignored locally: listed, *Restore all* turned them into deleted files.
/// A file marked by hand outside a sparse checkout is still listed, in process and with git.
#[test]
fn a_sparse_checkout_s_files_are_not_locally_ignored() {
    let area = std::env::temp_dir().join(format!("ctrlgit_sparse_ignored_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&area);
    let repo = area.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    for dir in ["keep", "away"] {
        std::fs::create_dir_all(repo.join(dir)).unwrap();
        for n in 0..5 {
            std::fs::write(repo.join(dir).join(format!("f{n}.txt")), "x\n").unwrap();
        }
    }
    std::fs::write(repo.join("top.txt"), "t\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    let root = repo.to_str().unwrap();

    let listed = |inproc: bool| {
        ctrlgit_core::git::inproc::set_enabled(inproc);
        ctrlgit_core::ops::list_locally_ignored_files(root)
            .unwrap()
            .into_iter()
            .map(|file| file.path)
            .collect::<Vec<_>>()
    };
    // By hand, without a sparse checkout: listed.
    git(
        &repo,
        &["update-index", "--skip-worktree", "--", "keep/f0.txt"],
    );
    for inproc in [true, false] {
        assert_eq!(listed(inproc), ["keep/f0.txt"], "in process: {inproc}");
    }
    git(
        &repo,
        &["update-index", "--no-skip-worktree", "--", "keep/f0.txt"],
    );

    git(&repo, &["sparse-checkout", "set", "keep"]);
    for inproc in [true, false] {
        assert_eq!(listed(inproc), Vec::<String>::new(), "in process: {inproc}");
    }
    ctrlgit_core::git::inproc::set_enabled(true);
    let _ = std::fs::remove_dir_all(&area);
}
