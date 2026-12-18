//! What the refresh's read of the worktrees costs on a repository with many of them: the
//! operation in progress in each one and the branch a rebase or a bisect there holds
//! (`gitdir::detect_worktree_operation`, a few probes per worktree, never per branch), and a full
//! refresh around it. Builds its own repository with `CTRLGIT_BENCH_WORKTREES` linked worktrees
//! (300 by default), a third of them in a rebase and some in a bisect, or reads
//! `CTRLGIT_BENCH_REPO`:
//!
//! `cargo test --release -p ctrlgit-core --test bench_worktrees -- --ignored --nocapture`

mod common;

use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::git::gitdir::detect_worktree_operation;
use ctrlgit_core::repo::refresh_repo_state;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const RUNS: usize = 15;

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

fn time(mut read: impl FnMut()) -> Duration {
    read(); // warm: the first read fills the OS cache
    median(
        (0..RUNS)
            .map(|_| {
                let started = Instant::now();
                read();
                started.elapsed()
            })
            .collect(),
    )
}

fn git(dir: &Path, args: &[&str]) {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A repository with `count` linked worktrees, each on a branch of its own: every third one in
/// a rebase stopped at a conflict, every tenth in a bisect.
fn repository_with_worktrees(base: &Path, count: usize) -> PathBuf {
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Bench"]);
    git(&repo, &["config", "user.email", "bench@example.invalid"]);
    for n in 0..4 {
        std::fs::write(repo.join("f.txt"), format!("{n}\n")).unwrap();
        git(&repo, &["add", "f.txt"]);
        git(&repo, &["commit", "-qm", &format!("main {n}")]);
    }
    for n in 0..count {
        let path = base.join(format!("wt{n}"));
        let branch = format!("b{n}");
        git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                &branch,
                path.to_str().unwrap(),
                "main~2",
            ],
        );
        if n % 3 == 0 {
            std::fs::write(path.join("f.txt"), format!("theirs {n}\n")).unwrap();
            git(&path, &["commit", "-qam", "conflicting"]);
            let rebase = common::git()
                .args(["rebase", "main"])
                .current_dir(&path)
                .output()
                .unwrap();
            assert!(!rebase.status.success(), "the rebase stops at the conflict");
        } else if n % 10 == 1 {
            git(&path, &["bisect", "start", "main", "main~3"]);
        }
    }
    repo
}

#[test]
#[ignore = "builds a repository with hundreds of worktrees"]
fn bench_worktrees() {
    let scratch =
        std::env::temp_dir().join(format!("ctrlgit_bench_worktrees_{}", std::process::id()));
    let root = match std::env::var_os("CTRLGIT_BENCH_REPO") {
        Some(repo) => PathBuf::from(repo),
        None => {
            let count = std::env::var("CTRLGIT_BENCH_WORKTREES")
                .ok()
                .and_then(|n| n.parse().ok())
                .unwrap_or(300);
            let _ = std::fs::remove_dir_all(&scratch);
            repository_with_worktrees(&scratch, count)
        }
    };
    let root_str = root.to_string_lossy().to_string();
    let listing = common::git()
        .args(["worktree", "list", "--porcelain"])
        .current_dir(&root)
        .output()
        .unwrap();
    let paths: Vec<PathBuf> = String::from_utf8_lossy(&listing.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix("worktree "))
        .map(PathBuf::from)
        .filter(|path| path != &root)
        .collect();

    let mut held = 0;
    let per_worktree = time(|| {
        held = paths
            .iter()
            .filter(|path| !detect_worktree_operation(path).1.is_empty())
            .count();
    });
    let config = CtrlGitConfig::default();
    let refresh = time(|| {
        refresh_repo_state(&root_str, 300, None, None, &config, None).expect("refresh");
    });
    eprintln!(
        "{} worktrees ({held} holding a branch): their operations read in {per_worktree:.1?} \
         median ({:.1?} each); a full refresh {refresh:.1?} median",
        paths.len(),
        per_worktree / paths.len().max(1) as u32,
    );
    let _ = std::fs::remove_dir_all(&scratch);
}
