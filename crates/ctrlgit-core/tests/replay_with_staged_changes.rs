//! A revert or a cherry-pick of several commits with something staged: git refuses the first step
//! and leaves the operation in progress, whose *Abort* throws the staged work away. Refused
//! before git runs, and only then.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::error::{AppError, AppResult};
use ctrlgit_core::git::gitdir::detect_operation;
use ctrlgit_core::ops;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    /// `main` with two commits that change `a.txt` and `b.txt`, and `other`, at the first one,
    /// with two more of its own files; the file `mine.txt` is committed and in none of them.
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_replay_staged_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let repo = Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap());
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit Test"]);
        repo.git(&["config", "user.email", "test@example.invalid"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.commit("mine.txt");
        repo.git(&["checkout", "-q", "-b", "other"]);
        repo.commit("c.txt");
        repo.commit("d.txt");
        repo.git(&["checkout", "-q", "main"]);
        repo.commit("a.txt");
        repo.commit("b.txt");
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn commit(&self, name: &str) {
        fs::write(self.0.join(name), "committed\n").unwrap();
        self.git(&["add", "."]);
        self.git(&["commit", "-q", "-m", name]);
    }

    /// The two last commits of `branch`, newest first.
    fn last_two(&self, branch: &str) -> Vec<String> {
        self.git(&["rev-list", "-n2", branch])
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn replay(&self, revert: bool, count: usize) -> AppResult<()> {
        let mut commits = self.last_two(if revert { "main" } else { "other" });
        if !revert {
            commits.reverse();
        }
        commits.truncate(count);
        if revert {
            ops::revert_multiple(self.root(), &commits)
        } else {
            ops::cherry_pick_multiple(self.root(), &commits)
        }
    }
}

#[test]
fn pick_revert__several_with_something_staged_are_refused_and_nothing_starts() {
    for revert in [true, false] {
        for new_file in [true, false] {
            let repo = Repo::new();
            let name = if new_file { "new.txt" } else { "mine.txt" };
            fs::write(repo.0.join(name), "hours of work\n").unwrap();
            repo.git(&["add", name]);
            let refusal = repo.replay(revert, 2).unwrap_err();
            assert!(matches!(refusal, AppError::Refused(_)), "{refusal}");
            let said = refusal.to_string();
            assert!(said.contains(&format!("'{name}' is staged")), "{said}");
            assert_eq!(detect_operation(&repo.0), None);
            let status = repo.git(&["status", "--porcelain"]);
            let staged = if new_file {
                "A  new.txt"
            } else {
                "M  mine.txt"
            };
            assert_eq!(status.trim_end(), staged);
        }
    }
}

#[test]
fn pick_revert__is_not_refused_with_changes_not_staged_nor_for_a_single_commit() {
    for revert in [true, false] {
        let repo = Repo::new();
        fs::write(repo.0.join("mine.txt"), "hours of work\n").unwrap();
        fs::write(repo.0.join("untracked.txt"), "mine\n").unwrap();
        repo.replay(revert, 2).unwrap();
        assert_eq!(repo.0.join("a.txt").exists(), !revert);
        assert_eq!(repo.0.join("d.txt").exists(), !revert);
        let mine = fs::read_to_string(repo.0.join("mine.txt")).unwrap();
        assert_eq!(mine, "hours of work\n");

        // On a branch with no commit yet nothing is staged against: git says what it refuses.
        if !revert {
            let repo = Repo::new();
            let commits = repo.last_two("other");
            repo.git(&["checkout", "-q", "--orphan", "new"]);
            repo.git(&["rm", "-rfq", "."]);
            let oldest_first: Vec<String> = commits.into_iter().rev().collect();
            ops::cherry_pick_multiple(repo.root(), &oldest_first).unwrap();
            assert!(repo.0.join("d.txt").exists());
        }

        // One commit: git says it itself, and leaves nothing in progress.
        let repo = Repo::new();
        fs::write(repo.0.join("mine.txt"), "hours of work\n").unwrap();
        repo.git(&["add", "mine.txt"]);
        let said = repo.replay(revert, 1).unwrap_err();
        assert!(!matches!(said, AppError::Refused(_)), "{said}");
        assert_eq!(detect_operation(&repo.0), None);
        assert_eq!(
            repo.git(&["status", "--porcelain"]).trim_end(),
            "M  mine.txt"
        );
    }
}

/// What is staged as it was, nothing in progress, and *Abort* and *Skip* with nothing to undo.
fn assert_staged_work_stays(repo: &Repo, before: &str, way: &str) {
    assert_eq!(detect_operation(&repo.0), None, "{way}");
    ops::abort_operation(repo.root(), "cherry-pick").unwrap_err();
    ops::skip_operation(repo.root(), "cherry-pick").unwrap_err();
    assert_eq!(repo.git(&["status", "--porcelain"]), before, "{way}");
    assert_eq!(
        repo.git(&["diff", "--cached"])
            .matches("+hours of work")
            .count(),
        2
    );
}

/// Two files of work staged, one of them new.
fn stage_work(repo: &Repo) -> String {
    fs::write(repo.0.join("mine.txt"), "hours of work\n").unwrap();
    fs::write(repo.0.join("new.txt"), "hours of work\n").unwrap();
    repo.git(&["add", "."]);
    repo.git(&["status", "--porcelain"])
}

/// *Cherry-Pick Merge Commit*, a merge among the commits picked.
#[test]
fn pick_cherry_pick__a_merge_among_several_with_something_staged_keeps_it() {
    let repo = Repo::new();
    repo.git(&["checkout", "-q", "-b", "joined", "other"]);
    repo.git(&["merge", "-q", "--no-edit", "main"]);
    let merge = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    repo.commit("e.txt");
    let after = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    repo.git(&["checkout", "-q", "main"]);
    let before = stage_work(&repo);
    let refusal =
        ops::cherry_pick_with_mainline(repo.root(), &[merge, after], Some(1)).unwrap_err();
    assert!(matches!(refusal, AppError::Refused(_)), "{refusal}");
    assert_staged_work_stays(&repo, &before, "a merge");
}

/// *Push Rejected*, **Integrate and Replace** of two commits of a colleague.
#[test]
fn sync_push_refused__integrating_several_with_something_staged_keeps_it() {
    let repo = Repo::new();
    let theirs: Vec<String> = repo.last_two("other").into_iter().rev().collect();
    let before = stage_work(&repo);
    let head = repo.git(&["rev-parse", "HEAD"]);
    let refusal = ops::integrate_and_replace(repo.root(), "main", &theirs, head.trim());
    let Err(ops::IntegrateError::Picking(AppError::Refused(why))) = refusal else {
        panic!("not refused before it started");
    };
    assert!(why.contains("staged"), "{why}");
    assert_staged_work_stays(&repo, &before, "integrate");
    let left: Vec<_> = fs::read_dir(repo.0.join(".git"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name.to_string_lossy().contains("ctrlgit"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}
