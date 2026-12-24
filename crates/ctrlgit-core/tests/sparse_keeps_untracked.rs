//! In a sparse checkout git writes over a file it does not track where the commit it goes to has
//! one: a checkout, an Undo and a Redo refuse it before anything moves, in git's own words. The
//! same moves run in every other state, as git runs them.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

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

/// What `other` adds to `main`.
const ADDED: [&str; 9] = [
    "top.new",
    "in/new",
    "in/folder/f",
    "in/run.log",
    "out/new",
    "deep/new",
    "deep/a/new",
    "deep/b/new",
    "in/été è.txt",
];

impl Repo {
    fn new(how: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_sparse_untracked_{}_{}",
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
        repo.write(".gitignore", "*.log\n");
        for name in ["top", "in/i", "out/o", "deep/d", "deep/a/x", "deep/b/y"] {
            repo.write(name, "base\n");
        }
        repo.git(&["add", "."]);
        repo.git(&["commit", "-q", "-m", "base"]);
        repo.git(&["checkout", "-q", "-b", "other"]);
        for name in ADDED {
            repo.write(name, "of other\n");
        }
        repo.git(&["add", "-f", "."]);
        repo.git(&["commit", "-q", "-m", "other"]);
        repo.git(&["checkout", "-q", "main"]);
        match how {
            "cone" => {
                let folders = ["in".to_string(), "deep/a".to_string()];
                ops::sparse_checkout_set(repo.root(), &folders).unwrap();
            }
            "patterns" => {
                let patterns = ["/*", "!/out/", "!/deep/b/"];
                let set = ["sparse-checkout", "set", "--no-cone"];
                repo.git(&[&set[..], &patterns].concat());
            }
            _ => {}
        }
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn try_git(&self, args: &[&str]) -> (bool, String) {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
        (out.status.success(), said)
    }

    fn git(&self, args: &[&str]) -> String {
        let (ok, said) = self.try_git(args);
        assert!(ok, "git {args:?}: {said}");
        said
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }

    fn branch(&self) -> String {
        self.git(&["rev-parse", "--abbrev-ref", "HEAD"])
            .trim()
            .into()
    }
}

/// Each place a file may be in the way, in a sparse checkout of folders, of patterns, and in none:
/// refused exactly where git would lose it without a word (or refuses itself), and named.
#[test]
fn branch_checkout__in_a_sparse_checkout_refuses_to_write_over_an_untracked_file() {
    // Where the file is, and what in `other` is in its place.
    let mut places: Vec<&str> = ADDED.to_vec();
    places.extend(["in/folder", "in/new/mine", "elsewhere.txt"]);
    for how in ["cone", "patterns", "none"] {
        for place in &places {
            let case = format!("{how}: {place}");
            let made = || {
                let repo = Repo::new(how);
                repo.write(place, "MINE\n");
                repo
            };
            let by_git = made();
            let (switched, said) = by_git.try_git(&["checkout", "other", "--"]);
            let lost = switched && by_git.read(place).as_deref() != Some("MINE\n");
            let ignored = place.ends_with(".log");
            assert_eq!(
                how == "none" && lost,
                how == "none" && ignored,
                "{case}: {said}"
            );

            let repo = made();
            let result = ops::checkout(repo.root(), "other");
            // Which files patterns leave out only git says, from 2.41 on: refused before.
            let not_known = how == "patterns" && ops::git_version(repo.root()) < Some((2, 41, 0));
            if not_known && switched && !lost && !ignored && result.is_err() {
                assert_eq!(repo.read(place).unwrap(), "MINE\n", "{case}");
                continue;
            }
            if ignored || (switched && !lost) {
                result.unwrap_or_else(|error| panic!("{case}: {error}"));
                assert_eq!(repo.branch(), "other", "{case}");
                continue;
            }
            let why = result.expect_err(&case).to_string();
            if how != "none" {
                assert!(ops::is_checkout_blocked_by_changes(&why), "{case}: {why}");
                assert!(why.contains(&format!("\t{place}")), "{case}: {why}");
            }
            assert_eq!(repo.read(place).unwrap(), "MINE\n", "{case}");
            assert_eq!(repo.branch(), "main", "{case}");
        }
    }
}

/// What loses nothing runs: the commit's own content in the file, and nothing in the way.
#[test]
fn branch_checkout__in_a_sparse_checkout_runs_over_a_file_with_the_same_content() {
    let repo = Repo::new("cone");
    repo.write("in/new", "of other\n");
    repo.write("in/mine", "mine\n");
    ops::checkout(repo.root(), "other").unwrap();
    assert_eq!(repo.branch(), "other");
    assert_eq!(repo.read("in/mine").unwrap(), "mine\n");
}

/// Refused in git's words, the checkout's autostash does what it does in any repository: the file
/// goes to the stash, named, and stays there.
#[test]
fn branch_checkout_with_changes__in_a_sparse_checkout_keeps_the_untracked_file_in_the_stash() {
    for how in ["cone", "none"] {
        let repo = Repo::new(how);
        repo.write("in/new", "MINE\n");
        let ((), note) = ops::checkout_with_autostash(repo.root(), "other", || {
            ops::checkout(repo.root(), "other").map(|_| ())
        })
        .unwrap();
        assert_eq!(repo.branch(), "other");
        assert_eq!(repo.read("in/new").unwrap(), "of other\n", "{how}");
        let kept = repo.git(&["show", "stash@{0}^3:in/new"]);
        assert_eq!(kept, "MINE\n", "{how}: {note:?}");
        assert!(note.unwrap().contains("kept in the stash"), "{how}");
    }
}

/// *Mixed Reset*, more written in the file it left untracked, *Undo*.
#[test]
fn undo_undo__of_a_reset_in_a_sparse_checkout_keeps_what_was_written_since() {
    for how in ["cone", "none"] {
        let repo = Repo::new(how);
        repo.write("in/draft", "first draft\n");
        repo.git(&["add", "in/draft"]);
        repo.git(&["commit", "-q", "-m", "draft"]);
        ops::reset(repo.root(), "HEAD~1", "mixed").unwrap();
        repo.write("in/draft", "first draft\ntwo hours of work\n");
        let why = ops::undo(repo.root()).unwrap_err().to_string();
        assert!(
            why.contains("Your uncommitted changes touch files"),
            "{how}: {why}"
        );
        assert_eq!(
            repo.read("in/draft").unwrap(),
            "first draft\ntwo hours of work\n"
        );
        // As the reset left it, the file loses nothing.
        repo.write("in/draft", "first draft\n");
        ops::undo(repo.root()).unwrap();
        assert_eq!(repo.git(&["log", "-1", "--format=%s"]).trim(), "draft");
    }
}

#[test]
fn undo_redo__of_a_checkout_in_a_sparse_checkout_keeps_an_untracked_file() {
    let repo = Repo::new("cone");
    ops::checkout(repo.root(), "other").unwrap();
    ops::undo(repo.root()).unwrap();
    assert_eq!(repo.branch(), "main");
    repo.write("in/new", "MINE\n");
    let why = ops::redo(repo.root()).unwrap_err().to_string();
    assert!(why.contains("in/new"), "{why}");
    assert_eq!(repo.read("in/new").unwrap(), "MINE\n");
    assert_eq!(repo.branch(), "main");
    fs::remove_file(repo.0.join("in/new")).unwrap();
    ops::redo(repo.root()).unwrap();
    assert_eq!(repo.branch(), "other");
}

/// No git more for a checkout in a repository that is not sparse.
#[test]
fn branch_checkout__asks_nothing_more_where_nothing_is_sparse() {
    let repo = Repo::new("none");
    ops::checkout(repo.root(), "other").unwrap();
    let run = ctrlgit_core::get_git_command_log();
    let run: Vec<&String> = run
        .iter()
        .filter(|entry| entry.repo_path == repo.root())
        .map(|entry| &entry.command)
        .filter(|run| run.contains("--diff-filter=A HEAD") || run.contains("sparseCheckout"))
        .collect();
    assert_eq!(run, [""; 0]);
}

/// Going to a branch without a submodule git leaves its folder, and coming back loses nothing.
#[test]
fn branch_checkout__in_a_sparse_checkout_goes_back_to_a_submodule_still_on_disk() {
    let repo = Repo::new("none");
    let lib = repo.0.join("in/lib");
    fs::create_dir_all(&lib).unwrap();
    let in_lib = |args: &[&str]| {
        let out = common::git().args(args).current_dir(&lib).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
    };
    in_lib(&["init", "-q"]);
    fs::write(lib.join("x"), "x\n").unwrap();
    in_lib(&["add", "."]);
    let who = ["-c", "user.name=T", "-c", "user.email=t@example.invalid"];
    in_lib(&[&who[..], &["commit", "-qm", "x"]].concat());
    repo.git(&["checkout", "-q", "-b", "with-lib"]);
    repo.git(&["add", "in/lib"]);
    repo.git(&["commit", "-q", "-m", "lib"]);
    ops::sparse_checkout_set(repo.root(), &["in".to_string()]).unwrap();
    ops::checkout(repo.root(), "main").unwrap();
    assert!(lib.join("x").is_file(), "git leaves the folder");
    fs::write(lib.join("mine.txt"), "MINE\n").unwrap();
    ops::checkout(repo.root(), "with-lib").unwrap();
    assert_eq!(repo.read("in/lib/mine.txt").unwrap(), "MINE\n");
    assert_eq!(repo.branch(), "with-lib");
}

/// A file in a repository of its own that is no submodule here: git lists it nowhere.
#[test]
fn branch_checkout__in_a_sparse_checkout_refuses_to_write_into_a_nested_repository() {
    let repo = Repo::new("cone");
    repo.write("in/folder/f", "MINE\n");
    let nested = repo.0.join("in/folder");
    let out = common::git()
        .args(["init", "-q"])
        .current_dir(&nested)
        .output();
    assert!(out.unwrap().status.success());
    let why = ops::checkout(repo.root(), "other").unwrap_err().to_string();
    assert!(why.contains("in/folder/f"), "{why}");
    assert_eq!(repo.read("in/folder/f").unwrap(), "MINE\n");
}

/// `feat`, behind `origin/feat`, whose newer commit adds `in/new`.
fn behind(how: &str) -> Repo {
    let repo = Repo::new(how);
    repo.git(&["branch", "feat", "main"]);
    repo.git(&["update-ref", "refs/remotes/origin/feat", "other"]);
    repo.git(&["config", "remote.origin.url", "nowhere"]);
    let fetch = "+refs/heads/*:refs/remotes/origin/*";
    repo.git(&["config", "remote.origin.fetch", fetch]);
    repo.git(&["branch", "-q", "--set-upstream-to=origin/feat", "feat"]);
    repo
}

/// The branch is checked out, and the fast-forward that comes with it is not made over the file.
#[test]
fn branch_track_remote__in_a_sparse_checkout_does_not_fast_forward_over_an_untracked_file() {
    for how in ["cone", "patterns", "none"] {
        let repo = behind(how);
        repo.write("in/new", "MINE\n");
        let said = ops::checkout(repo.root(), "origin/feat").expect("checked out");
        let start = "Checked out 'feat', but could not fast-forward it to 'origin/feat': ";
        assert!(said.starts_with(start), "{how}: {said}");
        assert!(
            said.contains("would be overwritten by merge"),
            "{how}: {said}"
        );
        assert!(said.contains("\tin/new\n"), "{how}: {said}");
        assert_eq!(repo.read("in/new").unwrap(), "MINE\n", "{how}");
        assert_eq!(repo.branch(), "feat");
        assert_eq!(
            repo.git(&["rev-parse", "feat"]),
            repo.git(&["rev-parse", "main"])
        );
    }
}

#[test]
fn branch_track_remote__in_a_sparse_checkout_fast_forwards_where_nothing_is_lost() {
    for how in ["cone", "none"] {
        let repo = behind(how);
        // A file the commit does not have, one git ignores, and the commit's own content, which
        // git's merge refuses where nothing is sparse.
        if how != "none" {
            repo.write("in/new", "of other\n");
        }
        repo.write("in/mine", "mine\n");
        repo.write("in/run.log", "log\n");
        let said = ops::checkout(repo.root(), "origin/feat").expect("checked out");
        let done = "Checked out 'feat' and fast-forwarded it to 'origin/feat'";
        assert_eq!(said, done, "{how}");
        assert_eq!(
            repo.git(&["rev-parse", "feat"]),
            repo.git(&["rev-parse", "other"])
        );
        assert_eq!(repo.read("in/mine").unwrap(), "mine\n");
    }
}

/// On the branch of the pull request already, it is only brought up to date: a fast-forward too.
#[test]
fn pr_checkout__in_a_sparse_checkout_does_not_update_the_branch_over_an_untracked_file() {
    use ctrlgit_core::forge::{ForgeProvider, checkout_pull_request_with_git};
    let repo = Repo::new("cone");
    let remote = Repo::new("none");
    repo.git(&["push", "-q", remote.root(), "+other:refs/pull/7/head"]);
    repo.git(&["remote", "add", "origin", remote.root()]);
    repo.git(&["checkout", "-q", "-b", "pr-7"]);
    let bring =
        || checkout_pull_request_with_git(repo.root(), ForgeProvider::GitHub, 7, None, None);
    repo.write("in/new", "MINE\n");
    let why = bring().expect_err("refused");
    assert!(why.starts_with("'pr-7' was not updated: "), "{why}");
    assert!(why.contains("\tin/new\n"), "{why}");
    assert_eq!(repo.read("in/new").unwrap(), "MINE\n");
    fs::remove_file(repo.0.join("in/new")).unwrap();
    bring().expect("updated");
    assert_eq!(
        repo.git(&["rev-parse", "pr-7"]),
        repo.git(&["rev-parse", "other"])
    );
}

/// Nothing to bring: the file the branch itself stopped tracking is in nobody's way.
#[test]
fn pr_checkout__in_a_sparse_checkout_a_branch_ahead_of_the_pull_request_is_not_refused() {
    use ctrlgit_core::forge::{ForgeProvider, checkout_pull_request_with_git};
    let repo = Repo::new("cone");
    let remote = Repo::new("none");
    repo.git(&["push", "-q", remote.root(), "+main:refs/pull/7/head"]);
    repo.git(&["remote", "add", "origin", remote.root()]);
    repo.git(&["checkout", "-q", "-b", "pr-7"]);
    repo.git(&["rm", "-q", "--cached", "in/i"]);
    repo.git(&["commit", "-q", "-m", "not tracked any more"]);
    repo.write("in/i", "MINE\n");
    checkout_pull_request_with_git(repo.root(), ForgeProvider::GitHub, 7, None, None)
        .expect("nothing to do");
    assert_eq!(repo.read("in/i").unwrap(), "MINE\n");
}
