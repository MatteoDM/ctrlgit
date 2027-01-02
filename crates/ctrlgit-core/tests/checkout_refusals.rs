//! What a checkout refuses, and what it does not: any of them while a merge, a rebase or another
//! operation is stopped (never during a bisect), and a name no branch or commit has any more,
//! which git takes for the folder of that name.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::bisect::{BisectVerdict, bisect_mark, bisect_reset, bisect_start};
use ctrlgit_core::interactive_rebase::{
    PlanStep, RebaseAction, RebaseTarget, run_interactive_rebase,
};
use ctrlgit_core::ops::{
    abort_operation, checkout, continue_operation, create_branch, redo, reset_branch_to_remote,
    stash_branch, undo,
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
            (
                "a new branch",
                create_branch(root, "new", "HEAD", true).map(|_| ()),
            ),
            (
                "a stash",
                stash_branch(root, "from-stash", "stash@{0}").map(|_| ()),
            ),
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

/// `n1`…`n8` on `main`, broken from `n6` on, with a bisect of them begun.
fn bisecting() -> Repo {
    let repo = Repo::new();
    for n in 1..=8 {
        repo.commit("n.txt", &format!("{n}\n"), &format!("n{n}"));
    }
    bisect_start(repo.root(), "HEAD", Some("HEAD~7")).expect("start");
    repo
}

/// Answers the bisect to its end as `n.txt` says, ends it, and gives the commit it found.
fn bisect_to_the_end(repo: &Repo) -> String {
    for _ in 0..8 {
        let n: u32 = repo.read("n.txt").trim().parse().unwrap();
        let verdict = if n < 6 {
            BisectVerdict::Good
        } else {
            BisectVerdict::Bad
        };
        let said = bisect_mark(repo.root(), verdict, None).expect("an answer");
        if said.contains("is the first ") {
            let found = repo.git(&["log", "-1", "--format=%s", &said[..40]]);
            bisect_reset(repo.root()).expect("the end");
            return found;
        }
    }
    panic!("the bisect does not end");
}

/// The pick of `other` begun as the graph's *Cherry-Pick* does, stopped at its conflict, resolved.
fn a_pick_stopped(repo: &Repo) {
    let other = repo.git(&["rev-parse", "other"]);
    repo.commit("base.txt", "mine\n", "in the way");
    let steps = [PlanStep {
        hash: other,
        action: RebaseAction::Pick,
        message: None,
        exec: None,
    }];
    run_interactive_rebase(repo.root(), &RebaseTarget::OntoHead, &steps).expect_err("a conflict");
    repo.commit_resolution();
}

#[test]
fn bisect_mark__and_bisect_stop_are_refused_while_an_operation_begun_in_it_is_stopped() {
    for kind in ["merge", "rebase", "cherry-pick", "revert", "am", "a pick"] {
        let repo = bisecting();
        if kind == "a pick" {
            a_pick_stopped(&repo);
        } else {
            stop(&repo, kind);
        }
        let of_the_bisect = || {
            let read = |name: &str| fs::read_to_string(repo.0.join(".git").join(name)).unwrap();
            [repo.state(), read("BISECT_LOG"), read("BISECT_START")]
        };
        let before = of_the_bisect();
        let root = repo.root();
        let name = match kind {
            "am" => "git am",
            // git sees a rebase, the window a cherry-pick.
            "a pick" => "cherry-pick",
            kind => kind,
        };
        let mark = |verdict| bisect_mark(root, verdict, None).map(drop);
        for (what, refused) in [
            ("good", mark(BisectVerdict::Good)),
            ("bad", mark(BisectVerdict::Bad)),
            ("skip", mark(BisectVerdict::Skip)),
            (
                "another commit",
                bisect_mark(root, BisectVerdict::Bad, Some("main~1")).map(drop),
            ),
            ("stop", bisect_reset(root).map(drop)),
        ] {
            let why = refused.expect_err(what).to_string();
            let said = format!(
                "A {name} is in progress: Continue or Abort it first, then go on with the bisect. Nothing was changed."
            );
            assert_eq!(why, said, "{kind}, {what}");
            assert_eq!(of_the_bisect(), before, "{kind}, {what}");
        }
        let why = checkout(root, "main").expect_err("a checkout").to_string();
        assert!(
            why.starts_with(&format!("A {name} is in progress")),
            "{why}"
        );
    }
}

/// Neither way out leaves the bisect stuck, nor moves the branch it started from.
#[test]
fn bisect_stop__after_a_cherry_pick_begun_in_the_bisect_leaves_the_branch_where_it_was() {
    for go_on in [false, true] {
        for answer_first in [false, true] {
            let repo = bisecting();
            let main = repo.git(&["rev-parse", "main"]);
            let tested = repo.git(&["rev-parse", "HEAD"]);
            a_pick_stopped(&repo);
            if go_on {
                continue_operation(repo.root(), "rebase", None).expect("continue");
                // A commit of its own on the one to test.
                assert_eq!(repo.git(&["rev-parse", "HEAD~2"]), tested);
            } else {
                abort_operation(repo.root(), "rebase").expect("abort");
                assert_eq!(repo.git(&["rev-parse", "HEAD~1"]), tested);
            }
            if answer_first {
                assert_eq!(bisect_to_the_end(&repo), "n6", "continued: {go_on}");
            } else {
                bisect_reset(repo.root()).expect("the end");
            }
            assert!(!repo.0.join(".git/BISECT_START").exists());
            assert_eq!(repo.git(&["branch", "--show-current"]), "main");
            assert_eq!(repo.git(&["rev-parse", "main"]), main);
        }
    }
}

/// A rebase stopped before a bisect was started in a terminal: the end of the bisect goes back to
/// where the rebase stands, and is the only way to go on with it. Nothing is refused.
#[test]
fn bisect_stop__runs_with_a_rebase_that_was_stopped_before_the_bisect() {
    let repo = Repo::new();
    for n in 1..=6 {
        repo.commit("n.txt", &format!("{n}\n"), &format!("n{n}"));
    }
    stop(&repo, "rebase");
    let stopped_at = repo.git(&["rev-parse", "HEAD"]);
    // The two are told apart by the time they began at.
    std::thread::sleep(std::time::Duration::from_millis(50));
    repo.git(&["bisect", "start", "main", "main~5"]);
    let state = ctrlgit_core::ops::operation_detail(repo.root(), "rebase").unwrap();
    assert!(state.leaves_the_bisect_on);
    bisect_mark(repo.root(), BisectVerdict::Good, None).expect("an answer");
    bisect_reset(repo.root()).expect("the end");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), stopped_at);
    repo.git(&["rebase", "--continue"]);
    assert_eq!(
        repo.git(&["log", "-3", "--format=%s", "topic"]),
        "t3\nt2\nt1"
    );
}

/// The same for a series of commits: ended the bisect, its rest lands on the branch.
#[test]
fn bisect_stop__runs_with_a_series_of_picks_stopped_before_the_bisect() {
    let repo = Repo::new();
    repo.git(&["checkout", "-q", "-b", "picks"]);
    repo.git(&["commit", "-q", "--allow-empty", "-m", "empty"]);
    repo.commit("p.txt", "p\n", "p");
    // A commit that is empty where it is picked stops git; one that is empty itself does not.
    repo.git(&["checkout", "-q", "main"]);
    for n in 1..=6 {
        repo.commit("n.txt", &format!("{n}\n"), &format!("n{n}"));
    }
    assert!(!repo.try_git(&["cherry-pick", "picks~1", "picks"]).0);
    std::thread::sleep(std::time::Duration::from_millis(50));
    repo.git(&["bisect", "start", "main", "main~5"]);
    bisect_mark(repo.root(), BisectVerdict::Good, None).expect("an answer");
    bisect_reset(repo.root()).expect("the end");
    repo.git(&["cherry-pick", "--continue"]);
    assert_eq!(repo.git(&["log", "-2", "--format=%s", "main"]), "p\nn6");
}

/// A bisect started again in a terminal does not make the rebase begun during it an older one:
/// aborted after the end of the bisect, it would take `main` along.
#[test]
fn bisect_stop__is_refused_after_a_bisect_started_again_over_a_stopped_rebase() {
    let repo = bisecting();
    repo.commit("t1", "t1", "t1");
    repo.commit("t2", "t2", "t2");
    let out = common::git()
        .args(["rebase", "-q", "-i", "HEAD~2"])
        .current_dir(&repo.0)
        .env("GIT_SEQUENCE_EDITOR", "sed -i.bak -e '1s/^pick/edit/'")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    std::thread::sleep(std::time::Duration::from_millis(50));
    repo.git(&["bisect", "start", "HEAD", "HEAD~2"]);
    let why = bisect_reset(repo.root()).expect_err("refused").to_string();
    assert!(why.starts_with("A rebase is in progress"), "{why}");
}

/// The rebase left for another branch before the bisect: ending the bisect touches neither.
#[test]
fn bisect_stop__runs_with_a_rebase_left_for_another_branch_before_the_bisect() {
    let repo = Repo::new();
    for n in 1..=6 {
        repo.commit("n.txt", &format!("{n}\n"), &format!("n{n}"));
    }
    stop(&repo, "rebase");
    let (main, topic) = (
        repo.git(&["rev-parse", "main"]),
        repo.git(&["rev-parse", "topic"]),
    );
    repo.git(&["checkout", "-q", "main"]);
    std::thread::sleep(std::time::Duration::from_millis(50));
    repo.git(&["bisect", "start", "main", "main~5"]);
    bisect_reset(repo.root()).expect("the end");
    assert_eq!(repo.git(&["branch", "--show-current"]), "main");
    abort_operation(repo.root(), "rebase").expect("abort");
    assert_eq!(repo.git(&["rev-parse", "main"]), main);
    assert_eq!(repo.git(&["rev-parse", "topic"]), topic);
}

/// A merge begun during the bisect is not forgotten for a rebase that is older.
#[test]
fn bisect_mark__is_refused_for_a_merge_begun_in_it_with_an_older_rebase_stopped() {
    let repo = Repo::new();
    for n in 1..=6 {
        repo.commit("n.txt", &format!("{n}\n"), &format!("n{n}"));
    }
    stop(&repo, "rebase");
    std::thread::sleep(std::time::Duration::from_millis(50));
    repo.git(&["bisect", "start", "main", "main~5"]);
    std::thread::sleep(std::time::Duration::from_millis(50));
    repo.git(&["merge", "-q", "--no-commit", "--no-ff", "other"]);
    bisect_mark(repo.root(), BisectVerdict::Good, None).expect_err("refused");
    assert!(repo.0.join(".git/MERGE_HEAD").exists());
}

/// What a crash of git leaves, that neither *Continue* nor *Abort* can end.
#[test]
fn bisect_stop__runs_with_an_empty_folder_of_an_operation_left_behind() {
    for left in ["rebase-merge", "sequencer"] {
        let repo = bisecting();
        fs::create_dir_all(repo.0.join(".git").join(left)).unwrap();
        if left == "sequencer" {
            repo.write(".git/sequencer/todo", "");
        }
        bisect_mark(repo.root(), BisectVerdict::Good, None).expect("an answer");
        bisect_reset(repo.root()).expect("the end");
        assert_eq!(repo.git(&["branch", "--show-current"]), "main");
    }
}

/// *Continue* made a commit: the one under it, answered from the list, takes the search on to
/// where it would have ended without the pick.
#[test]
fn bisect_mark__the_commit_under_one_made_by_continue_is_answered_from_the_list() {
    let repo = bisecting();
    let tested = repo.git(&["rev-parse", "HEAD"]);
    a_pick_stopped(&repo);
    continue_operation(repo.root(), "rebase", None).expect("continue");
    bisect_mark(repo.root(), BisectVerdict::Good, Some(&tested)).expect("an answer");
    assert_eq!(bisect_to_the_end(&repo), "n6");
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
