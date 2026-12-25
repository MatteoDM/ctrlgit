//! Commits nothing reaches any more, found with `git fsck`: a dropped stash put back in the list,
//! the commit of a deleted branch whose reflog expired, and what is not lost.

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::ops::{lost_commits, stash_store};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_lost_{name}_{}_{nanos}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        let repo = Self(path);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit"]);
        repo.git(&["config", "user.email", "ctrlgit@example.invalid"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.write("base.txt", "base\n");
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-q", "-m", "base"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let output = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    fn write(&self, path: &str, content: &str) {
        fs::write(self.0.join(path), content).unwrap();
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn not_cancelled() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn a_dropped_stash_is_found_as_a_stash_and_put_back_in_the_list() {
    let repo = Repo::new("stash");
    repo.write("base.txt", "changed\n");
    repo.git(&["stash", "push", "-q", "-m", "work in progress"]);
    let stash = repo.git(&["rev-parse", "stash@{0}"]);
    repo.git(&["stash", "drop", "-q"]);
    assert_eq!(repo.git(&["stash", "list"]), "");

    let lost = lost_commits(repo.root(), &not_cancelled()).unwrap().commits;

    let found = lost
        .iter()
        .find(|commit| commit.hash == stash)
        .expect("the dropped stash is found");
    assert!(found.stash, "{found:?}");
    assert_eq!(found.subject, "On main: work in progress");
    assert_eq!(found.author, "CtrlGit");
    assert!(found.date > 0);
    // Its index commit is not a tip of its own: only the stash is listed.
    assert_eq!(lost.len(), 1, "{lost:?}");

    stash_store(repo.root(), &stash, &found.subject).unwrap();

    assert_eq!(repo.git(&["rev-parse", "stash@{0}"]), stash);
    assert_eq!(
        repo.git(&["stash", "list", "--format=%gs"]),
        "On main: work in progress"
    );
    assert!(
        lost_commits(repo.root(), &not_cancelled())
            .unwrap()
            .commits
            .is_empty()
    );
}

#[test]
fn the_commit_of_a_deleted_branch_whose_reflog_expired_is_found() {
    let repo = Repo::new("branch");
    let base = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "-b", "topic"]);
    repo.write("topic.txt", "topic\n");
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "topic work"]);
    let topic = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "main"]);
    repo.git(&["branch", "-q", "-D", "topic"]);
    repo.git(&["reflog", "expire", "--expire=now", "--all"]);

    let lost = lost_commits(repo.root(), &not_cancelled()).unwrap().commits;

    assert_eq!(lost.len(), 1, "{lost:?}");
    assert_eq!(lost[0].hash, topic);
    assert_eq!(lost[0].subject, "topic work");
    assert_eq!(lost[0].parents, [base]);
    assert!(!lost[0].stash);
}

#[test]
fn a_commit_a_reflog_still_holds_is_not_lost() {
    let repo = Repo::new("reflog");
    repo.write("base.txt", "second\n");
    repo.git(&["commit", "-q", "-am", "second"]);
    repo.git(&["reset", "-q", "--hard", "HEAD~1"]);

    assert!(
        lost_commits(repo.root(), &not_cancelled())
            .unwrap()
            .commits
            .is_empty()
    );
}

/// STASHAPPLY-1: git names what is lost, then exits with an error for a reference that points to
/// nothing, as `origin/HEAD` does once the server renamed its default branch.
#[test]
fn reflog_lost_commits__works_when_the_remote_head_dangles() {
    let repo = Repo::new("remote_head");
    repo.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/master",
    ]);
    repo.write("base.txt", "changed\n");
    repo.git(&["stash", "push", "-q", "-m", "a week of work"]);
    let stash = repo.git(&["rev-parse", "stash@{0}"]);
    repo.git(&["stash", "drop", "-q"]);

    let found = lost_commits(repo.root(), &not_cancelled()).unwrap();

    assert_eq!(found.commits.len(), 1, "{found:?}");
    assert_eq!(found.commits[0].hash, stash);
    assert!(found.commits[0].stash);
    let why = found.incomplete.expect("some may be missing");
    assert!(why.contains("refs/remotes/origin/HEAD"), "{why}");
    assert!(why.contains("git remote set-head origin --auto"), "{why}");
}

/// The file of a branch emptied by a power cut: another error, the same answer, and nothing lost
/// is not said for sure.
#[test]
fn reflog_lost_commits__a_broken_branch_with_nothing_lost_is_said_unsure() {
    let repo = Repo::new("empty_ref");
    repo.git(&["branch", "side"]);
    fs::write(repo.0.join(".git/refs/heads/side"), "").unwrap();

    let found = lost_commits(repo.root(), &not_cancelled()).unwrap();

    assert!(found.commits.is_empty(), "{found:?}");
    let why = found.incomplete.expect("some may be missing");
    assert!(why.contains("refs/heads/side"), "{why}");
}

#[test]
fn reflog_lost_commits__a_sound_repository_misses_nothing() {
    let repo = Repo::new("sound");
    assert_eq!(
        lost_commits(repo.root(), &not_cancelled())
            .unwrap()
            .incomplete,
        None
    );
}

#[test]
fn a_cancelled_search_says_so() {
    let repo = Repo::new("cancel");
    let cancel = AtomicBool::new(true);

    let error = lost_commits(repo.root(), &cancel).unwrap_err();

    assert!(
        ctrlgit_core::git::exec::is_cancelled(&error.to_string()),
        "{error}"
    );
}

#[test]
fn a_commit_that_is_not_a_stash_is_not_stored_as_one() {
    let repo = Repo::new("store");
    let head = repo.git(&["rev-parse", "HEAD"]);

    assert!(stash_store(repo.root(), &head, "not a stash").is_err());
    assert!(stash_store(repo.root(), "--quiet", "option").is_err());
    assert_eq!(repo.git(&["stash", "list"]), "");
}
