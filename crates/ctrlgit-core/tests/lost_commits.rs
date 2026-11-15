//! Commits nothing reaches any more, found with `git fsck`: a dropped stash put back in the list,
//! the commit of a deleted branch whose reflog expired, and what is not lost.

use ctrlgit_core::ops::{lost_commits, stash_store};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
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
        let output = Command::new("git")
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

    let lost = lost_commits(repo.root(), &not_cancelled()).unwrap();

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

    let lost = lost_commits(repo.root(), &not_cancelled()).unwrap();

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
            .is_empty()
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
