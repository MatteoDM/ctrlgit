//! What a checkout refuses, and what it does not: any of them while a merge, a rebase or another
//! operation is stopped (never during a bisect), and a name no branch or commit has any more,
//! which git takes for the folder of that name.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::bisect::{BisectVerdict, bisect_mark, bisect_reset, bisect_start};
use ctrlgit_core::ops::{
    checkout, create_branch, redo, reset_branch_to_remote, stash_branch, undo,
};

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A repository on `main` with `base.txt` and `docs/guide.md`, and a branch `other` with a
/// change of its own to `base.txt`.
struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_checkout_refusals_{}_{nanos}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(path.join("docs")).unwrap();
        let repo = Self(path);
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit"),
            ("user.email", "ctrlgit@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo.write("docs/guide.md", "guide\n");
        repo.commit("base.txt", "base\n", "base");
        repo.git(&["checkout", "-q", "-b", "other"]);
        repo.commit("base.txt", "other\n", "other");
        repo.git(&["checkout", "-q", "main"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.join(path), text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap()
    }

    fn commit(&self, path: &str, text: &str, message: &str) {
        self.write(path, text);
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn git(&self, args: &[&str]) -> String {
        let (ok, out) = self.try_git(args);
        assert!(ok, "git {args:?}: {out}");
        out
    }

    fn try_git(&self, args: &[&str]) -> (bool, String) {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .env("GIT_EDITOR", "true")
            .output()
            .unwrap();
        let text = if out.status.success() {
            out.stdout
        } else {
            out.stderr
        };
        (
            out.status.success(),
            String::from_utf8_lossy(&text).trim().to_string(),
        )
    }

    /// `HEAD`, the branches, the stashes, the index and the files: what a refusal leaves alone.
    fn state(&self) -> String {
        [
            fs::read_to_string(self.0.join(".git/HEAD")).unwrap(),
            self.git(&["for-each-ref"]),
            self.git(&["ls-files", "-s"]),
            self.git(&["status", "--porcelain=v2", "--branch"]),
            self.git(&["diff"]),
        ]
        .join("\n--\n")
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Stops each operation of `Repo` that [`checkout`] refuses, by its kind.
fn stop(repo: &Repo, kind: &str) {
    match kind {
        "merge" => {
            repo.git(&["merge", "-q", "--no-commit", "--no-ff", "other"]);
        }
        "rebase" => {
            // At an *Edit*, with nothing in conflict: the stop git's own checkout walks out of.
            repo.git(&["checkout", "-q", "-b", "topic"]);
            for name in ["t1", "t2", "t3"] {
                repo.commit(name, name, name);
            }
            let out = common::git()
                .args(["rebase", "-q", "-i", "main"])
                .current_dir(&repo.0)
                .env("GIT_SEQUENCE_EDITOR", "sed -i.bak -e '2s/^pick/edit/'")
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        }
        "cherry-pick" => {
            repo.commit("base.txt", "mine\n", "mine");
            assert!(!repo.try_git(&["cherry-pick", "other"]).0);
            repo.commit_resolution();
        }
        "revert" => {
            repo.commit("base.txt", "two\n", "two");
            repo.commit("base.txt", "three\n", "three");
            assert!(!repo.try_git(&["revert", "--no-edit", "HEAD~1"]).0);
            repo.commit_resolution();
        }
        "am" => {
            repo.commit("base.txt", "mine\n", "mine");
            let patch = repo.git(&["format-patch", "-1", "--stdout", "other"]);
            repo.write(".git/one.patch", &format!("{patch}\n"));
            assert!(!repo.try_git(&["am", "-q", ".git/one.patch"]).0);
        }
        _ => unreachable!("{kind}"),
    }
    assert_eq!(
        ctrlgit_core::git::gitdir::detect_operation(&repo.0).as_deref(),
        Some(kind)
    );
}

impl Repo {
    /// The conflict resolved and staged, the operation not continued: git's checkout runs then.
    fn commit_resolution(&self) {
        self.write("base.txt", "resolved\n");
        self.git(&["add", "base.txt"]);
    }
}

#[test]
fn branch_checkout__is_refused_while_an_operation_is_stopped_and_nothing_changes() {
    for kind in ["merge", "rebase", "cherry-pick", "revert", "am"] {
        let repo = Repo::new();
        repo.write("docs/guide.md", "stashed\n");
        repo.git(&["stash", "push", "-q"]);
        repo.git(&["update-ref", "refs/remotes/origin/far", "other"]);
        repo.git(&["tag", "v1", "other"]);
        stop(&repo, kind);
        let before = repo.state();
        let root = repo.root();
        for (what, refused) in [
            ("a branch", checkout(root, "other").map(|_| ())),
            ("a remote branch", checkout(root, "origin/far").map(|_| ())),
            ("a tag", checkout(root, "v1").map(|_| ())),
            ("a new branch", create_branch(root, "new", "HEAD", true)),
            ("a stash", stash_branch(root, "from-stash", "stash@{0}")),
            ("a bisect", bisect_start(root, "HEAD", None).map(|_| ())),
        ] {
            let why = refused.expect_err(what).to_string();
            let name = if kind == "am" { "git am" } else { kind };
            assert!(
                why.starts_with(&format!("A {name} is in progress")),
                "{why}"
            );
            assert!(why.contains("Continue or Abort it first"), "{why}");
            assert_eq!(repo.state(), before, "{kind}, {what}");
        }
        assert!(!repo.0.join(".git/BISECT_START").exists());
    }
}

/// What the refusal is for: the rebase goes on where it was, on its own branch.
#[test]
fn branch_checkout__a_rebase_stopped_at_an_edit_ends_on_its_own_branch() {
    let repo = Repo::new();
    stop(&repo, "rebase");
    let main = repo.git(&["rev-parse", "main"]);
    checkout(repo.root(), "main").expect_err("refused");
    repo.git(&["rebase", "--continue"]);
    assert_eq!(repo.git(&["rev-parse", "main"]), main);
    assert_eq!(
        repo.git(&["log", "--format=%s", "topic"]),
        "t3\nt2\nt1\nbase"
    );
}

#[test]
fn branch_checkout__is_not_refused_during_a_bisect_nor_with_conflicts_of_a_stash() {
    let repo = Repo::new();
    for n in 1..=6 {
        repo.commit("n.txt", &format!("{n}\n"), &format!("n{n}"));
    }
    let root = repo.root();
    bisect_start(root, "HEAD", Some("HEAD~6")).expect("start");
    checkout(root, "other").expect("a checkout during a bisect");
    assert_eq!(repo.git(&["branch", "--show-current"]), "other");
    create_branch(root, "found", "HEAD", true).expect("a branch during a bisect");
    // Marking and ending it are checkouts too.
    checkout(root, "main~3").expect("back into the range");
    bisect_mark(root, BisectVerdict::Bad, None).expect("mark");
    bisect_reset(root).expect("end");
    assert_eq!(repo.git(&["branch", "--show-current"]), "main");
    // A branch made without checking it out is no checkout, whatever is stopped.
    stop(&repo, "merge");
    create_branch(root, "beside", "HEAD", false).expect("a branch not checked out");
}

/// `docs` is a folder: with its branch gone, `git checkout docs` puts the folder's files back.
#[test]
fn undo_undo__a_checkout_from_a_branch_deleted_since_keeps_the_folder_of_its_name() {
    for remote_has_it in [false, true] {
        let repo = Repo::new();
        repo.git(&["branch", "docs"]);
        let root = repo.root();
        checkout(root, "docs").expect("the branch, not the folder of its name");
        assert_eq!(repo.git(&["branch", "--show-current"]), "docs");
        checkout(root, "main").expect("away");
        repo.git(&["branch", "-D", "docs"]);
        if remote_has_it {
            // git would make a new branch of it.
            repo.git(&["config", "remote.origin.url", "nowhere"]);
            let fetch = "+refs/heads/*:refs/remotes/origin/*";
            repo.git(&["config", "remote.origin.fetch", fetch]);
            repo.git(&["update-ref", "refs/remotes/origin/docs", "other"]);
        }
        repo.write("docs/guide.md", "my work\n");
        let before = repo.state();
        for refused in [undo(root), checkout(root, "docs")] {
            let why = refused.expect_err("no such branch").to_string();
            assert!(why.contains("no branch or commit 'docs'"), "{why}");
            assert_eq!(repo.read("docs/guide.md"), "my work\n");
            assert_eq!(repo.state(), before);
        }
    }
}

#[test]
fn undo_redo__a_checkout_to_a_branch_deleted_since_keeps_the_folder_of_its_name() {
    let repo = Repo::new();
    repo.git(&["branch", "docs"]);
    let root = repo.root();
    checkout(root, "docs").expect("to it");
    undo(root).expect("back");
    repo.git(&["branch", "-D", "docs"]);
    repo.write("docs/guide.md", "my work\n");
    let why = redo(root).expect_err("no such branch").to_string();
    assert!(why.contains("no branch or commit 'docs'"), "{why}");
    assert_eq!(repo.read("docs/guide.md"), "my work\n");
}

/// The names a checkout still takes: a detached `HEAD`, a tag, a branch named like a folder.
#[test]
fn undo_undo__a_checkout_from_a_commit_and_the_redo_of_a_tag_still_work() {
    let repo = Repo::new();
    repo.git(&["tag", "v1", "other"]);
    let root = repo.root();
    let commit = repo.git(&["rev-parse", "other"]);
    checkout(root, &commit).expect("detached");
    checkout(root, "main").expect("back on a branch");
    assert_eq!(undo(root).expect("undo"), "Undid branch checkout");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), commit);
    assert_eq!(repo.git(&["branch", "--show-current"]), "");
    checkout(root, "main").expect("back again");
    checkout(root, "v1").expect("a tag");
    undo(root).expect("off the tag");
    assert_eq!(repo.git(&["branch", "--show-current"]), "main");
    assert_eq!(redo(root).expect("redo"), "Redid branch checkout");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), commit);
}

/// The other checkout of a name: *Reset Local to Here* of a branch named like a folder.
#[test]
fn branch_reset_local_to_remote__a_branch_named_like_a_folder_is_checked_out() {
    let repo = Repo::new();
    repo.git(&["branch", "docs"]);
    repo.git(&["update-ref", "refs/remotes/origin/docs", "other"]);
    repo.write("docs/guide.md", "my work\n");
    reset_branch_to_remote(repo.root(), "origin/docs").expect("reset");
    assert_eq!(repo.git(&["branch", "--show-current"]), "docs");
    assert_eq!(
        repo.git(&["rev-parse", "docs"]),
        repo.git(&["rev-parse", "other"])
    );
    assert_eq!(repo.read("docs/guide.md"), "my work\n");
}
