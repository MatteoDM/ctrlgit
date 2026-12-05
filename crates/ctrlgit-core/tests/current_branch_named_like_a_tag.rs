//! The branch checked out, when a tag (or a reference `refs/<name>`) has its name. `git
//! symbolic-ref --short HEAD` then says `heads/<name>` to stay unambiguous; CtrlGit read it that
//! way and built `refs/heads/heads/<name>`, read `branch.heads/<name>.*` or compared it with the
//! branch: a push to a branch of another name failed, *Force Push* and *Integrate and Replace*
//! said the branch was no longer checked out, rewording an older commit failed, and the
//! interactive rebase onto a branch checked it out and then refused (found in the real window,
//! 2026-12-05). Every read of the branch checked out now gives its own name.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder holding the test's repository (`repo`) and a bare remote (`remote.git`).
struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = common::git()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

impl Area {
    /// `main` with two commits, `feature` from it with two more, checked out; a tag `feature` at
    /// `main`; a bare remote `origin` with nothing pushed yet.
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let folder = std::env::temp_dir().join(format!(
            "ctrlgit_current_branch_tag_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(folder.join("repo")).expect("create the test folder");
        let area = Self(folder);
        git(&area.0, &["init", "-q", "--bare", "remote.git"]);
        let repo = area.repo();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "user.name", "CtrlGit Test"],
            &["config", "user.email", "ctrlgit-test@example.invalid"],
            &["config", "core.autocrlf", "false"],
            &["config", "commit.gpgsign", "false"],
            &["remote", "add", "origin", "../remote.git"],
        ] {
            git(&repo, args);
        }
        area.commit("base.txt", "base\n", "base");
        area.commit("m1.txt", "m1\n", "m1");
        git(&repo, &["switch", "-q", "-c", "feature"]);
        area.commit("f1.txt", "f1\n", "f1");
        area.commit("f2.txt", "f2\n", "f2");
        git(&repo, &["tag", "feature", "main"]);
        // The name git gives the branch checked out, which CtrlGit used to take as it was.
        assert_eq!(
            git(&repo, &["symbolic-ref", "--short", "HEAD"]),
            "heads/feature"
        );
        area
    }

    fn repo(&self) -> PathBuf {
        self.0.join("repo")
    }

    fn root(&self) -> String {
        self.repo().to_string_lossy().into_owned()
    }

    fn commit(&self, path: &str, text: &str, message: &str) {
        fs::write(self.repo().join(path), text).expect("write a file");
        git(&self.repo(), &["add", "--", path]);
        git(&self.repo(), &["commit", "-q", "-m", message]);
    }
}

/// Runs the test named `name` again in a child with in-process reads off, so git's own read of
/// HEAD is checked too (`CTRLGIT_NO_INPROC` is global to the process).
fn also_without_inproc(name: &str) {
    if std::env::var_os("CTRLGIT_NO_INPROC").is_some() {
        return;
    }
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture", "--test-threads=1"])
        .env("CTRLGIT_NO_INPROC", "1")
        .output()
        .expect("run the test in a child");
    let out = String::from_utf8_lossy(&child.stdout);
    assert!(
        child.status.success() && out.contains("1 passed"),
        "{out}{}",
        String::from_utf8_lossy(&child.stderr)
    );
}

#[test]
fn the_branch_checked_out_is_read_by_its_own_name() {
    let area = Area::new();
    let root = area.root();
    assert_eq!(
        ctrlgit_core::ops::current_branch_name(&root).as_deref(),
        Some("feature")
    );
    // So does a reference `refs/<name>`, which git looks up before `refs/heads/<name>`; a
    // remote-tracking branch, looked up after, does not.
    git(&area.repo(), &["tag", "-d", "feature"]);
    git(
        &area.repo(),
        &["update-ref", "refs/remotes/feature", "main"],
    );
    assert_eq!(
        git(&area.repo(), &["symbolic-ref", "--short", "HEAD"]),
        "feature"
    );
    git(&area.repo(), &["update-ref", "refs/feature", "main"]);
    assert_eq!(
        git(&area.repo(), &["symbolic-ref", "--short", "HEAD"]),
        "heads/feature"
    );
    assert_eq!(
        ctrlgit_core::ops::current_branch_name(&root).as_deref(),
        Some("feature")
    );
    git(&area.repo(), &["checkout", "-q", "--detach"]);
    assert_eq!(ctrlgit_core::ops::current_branch_name(&root), None);
    also_without_inproc("the_branch_checked_out_is_read_by_its_own_name");
}

#[test]
fn a_push_to_a_branch_of_another_name_sends_the_branch_not_heads_slash_it() {
    let area = Area::new();
    let root = area.root();
    ctrlgit_core::ops::push_to(&root, "origin", "review", true).expect("push");
    let remote = area.0.join("remote.git");
    assert_eq!(
        git(&remote, &["rev-parse", "refs/heads/review"]),
        git(&area.repo(), &["rev-parse", "refs/heads/feature"])
    );
    assert_eq!(
        git(&area.repo(), &["config", "branch.feature.merge"]),
        "refs/heads/review"
    );
    // The checked-out push, as *Force Push* and the dialogs after a rejection run it, to an
    // upstream of the branch's name (`push.default=simple` refuses another name, as git does).
    ctrlgit_core::ops::push_to(&root, "origin", "feature", true).expect("push");
    area.commit("f3.txt", "f3\n", "f3");
    ctrlgit_core::ops::push_checked_out(&root, "feature", None).expect("push checked out");
    assert_eq!(
        git(&remote, &["rev-parse", "refs/heads/feature"]),
        git(&area.repo(), &["rev-parse", "refs/heads/feature"])
    );
    also_without_inproc("a_push_to_a_branch_of_another_name_sends_the_branch_not_heads_slash_it");
}

#[test]
fn an_older_commit_is_reworded_on_the_branch() {
    let area = Area::new();
    let root = area.root();
    let f1 = git(&area.repo(), &["rev-parse", "refs/heads/feature~1"]);
    ctrlgit_core::ops::reword_commit(&root, &f1, "f1, reworded").expect("reword");
    assert_eq!(
        git(
            &area.repo(),
            &[
                "log",
                "--reverse",
                "--format=%s",
                "main..refs/heads/feature"
            ]
        ),
        "f1, reworded\nf2"
    );
    assert_eq!(git(&area.repo(), &["branch", "--show-current"]), "feature");
    also_without_inproc("an_older_commit_is_reworded_on_the_branch");
}

/// Counter-review of 2026-12-05: the first push of a branch with no upstream ran `git push
/// --set-upstream origin feature`, which git refuses when a tag shares the name ("src refspec
/// feature matches more than one"); the branch is named in full, with the same upstream set. A
/// force push with a lease goes the same way.
#[test]
fn the_first_push_of_the_branch_sets_its_upstream() {
    let area = Area::new();
    let root = area.root();
    ctrlgit_core::ops::push(&root, None).expect("the first push");
    let remote = area.0.join("remote.git");
    assert_eq!(
        git(&remote, &["rev-parse", "refs/heads/feature"]),
        git(&area.repo(), &["rev-parse", "refs/heads/feature"])
    );
    assert_eq!(
        git(&area.repo(), &["config", "branch.feature.merge"]),
        "refs/heads/feature"
    );
    assert_eq!(
        git(&area.repo(), &["config", "branch.feature.remote"]),
        "origin"
    );

    let area = Area::new();
    ctrlgit_core::ops::push(&area.root(), Some("forceWithLease")).expect("a first force push");
    assert_eq!(
        git(
            &area.0.join("remote.git"),
            &["rev-parse", "refs/heads/feature"]
        ),
        git(&area.repo(), &["rev-parse", "refs/heads/feature"])
    );
    also_without_inproc("the_first_push_of_the_branch_sets_its_upstream");
}
