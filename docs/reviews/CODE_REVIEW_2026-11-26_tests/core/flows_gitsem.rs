//! Exploratory tests of the review of 2026-11-26 (reviewer `gitsem`): the git semantics of the
//! actions changed in 78a153f..7c1bde4, against real git in throwaway repositories.

mod common;

use ctrlgit_core::interactive_rebase::drop_commits;
use ctrlgit_core::ops::{redo, undo};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder for one test's repositories, under the reviewer's cache (not the tmpfs).
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let base = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join(".cache/ctrlgit-review/gitsem/repos");
        let dir = base.join(format!(
            "{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create scratch folder");
        Self(dir)
    }

    fn repo(&self, name: &str) -> Repo {
        let path = self.0.join(name);
        fs::create_dir_all(&path).expect("create repository folder");
        let repo = Repo(path);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit Test"]);
        repo.git(&["config", "user.email", "ctrlgit-test@example.invalid"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.git(&["config", "protocol.file.allow", "always"]);
        repo
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Repo(PathBuf);

impl Repo {
    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 path")
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn git(&self, args: &[&str]) -> String {
        let output = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    fn commit(&self, path: &str, content: &str, message: &str) -> String {
        if let Some(parent) = Path::new(path).parent() {
            fs::create_dir_all(self.0.join(parent)).expect("create folder");
        }
        fs::write(self.0.join(path), content).expect("write file");
        self.git(&["add", "--", path]);
        self.git(&["commit", "-qm", message]);
        self.git(&["rev-parse", "HEAD"])
    }
}

/// The drop of the root commit (`git rebase -i --root`, with `--update-refs`) moves a branch
/// stacked on the commits replayed, as any drop. Undo of a drop puts such branches back
/// (`ops::undo::branches_moved_along`), but it looks for them from `git merge-base <before>
/// <after>`, and the history rewritten from its root has no common ancestor with the old one:
/// the merge base fails, no branch is a candidate, and Undo says "Undid the drop" with the
/// stacked branch left on the rewritten commits, the root commit missing from it.
#[test]
fn undo_of_a_drop_of_the_root_commit_puts_the_stacked_branch_back_too() {
    let scratch = Scratch::new("undo_drop_root_stacked");
    let repo = scratch.repo("r");
    let root = repo.commit("root.txt", "root\n", "root");
    let one = repo.commit("one.txt", "one\n", "one");
    repo.commit("two.txt", "two\n", "two");
    repo.git(&["branch", "stacked", &one]);

    drop_commits(repo.root(), std::slice::from_ref(&root)).expect("drop the root commit");
    assert_eq!(
        repo.git(&["log", "--format=%s", "main"]).replace('\n', " "),
        "two one"
    );
    let moved = repo.git(&["rev-parse", "stacked"]);
    assert_ne!(moved, one, "moved by the drop, as --update-refs does");

    let message = undo(repo.root()).expect("undo the drop");
    assert_eq!(
        repo.git(&["log", "--format=%s", "main"]).replace('\n', " "),
        "two one root"
    );
    assert_eq!(
        repo.git(&["rev-parse", "stacked"]),
        one,
        "after '{message}', 'stacked' is still on the rewritten history: {}",
        repo.git(&["log", "--format=%s", "stacked"])
            .replace('\n', " ")
    );

    let message = redo(repo.root()).expect("redo");
    assert_eq!(
        repo.git(&["rev-parse", "stacked"]),
        moved,
        "Redo moves it again: {message}"
    );
}

/// *Delete Submodule…* of a submodule whose `.git` is a folder inside it (one added from a
/// repository already there: *Add Nested Repository as Submodule…*, `git submodule add <url>
/// <folder>`, "Adding existing repo"): the dialog reads its clone before anything runs
/// (`ops::submodule_clone_dir`) and says "It has no clone in this working tree's Git
/// directory", with no *Also delete its clone* box. But `git submodule deinit -f` moves that
/// `.git` folder into `.git/modules/<name>` first (absorbgitdirs), so after the deletion the
/// submodule's whole history, commits found only there included, is kept in the Git directory:
/// what the dialog said is not what git did, and the clone it then has is never offered for
/// deletion.
#[test]
fn deleting_a_submodule_with_its_git_folder_inside_keeps_its_history_in_the_git_directory() {
    let scratch = Scratch::new("delete_unabsorbed_submodule");
    let origin = scratch.repo("origin");
    origin.commit("a.txt", "a\n", "a");
    let parent = scratch.repo("parent");
    parent.commit("p.txt", "p\n", "p");
    parent.git(&["clone", "-q", "../origin", "nested"]);
    let nested = Repo(parent.path().join("nested"));
    nested.git(&["config", "user.name", "CtrlGit Test"]);
    nested.git(&["config", "user.email", "ctrlgit-test@example.invalid"]);
    let only_here = nested.commit("b.txt", "b\n", "only here");
    parent.git(&["submodule", "add", "-q", "../origin", "nested"]);
    parent.git(&["commit", "-qm", "add nested"]);
    assert!(parent.path().join("nested/.git").is_dir());

    // What the dialog reads when it opens.
    let clone = ctrlgit_core::ops::submodule_clone_dir(parent.root(), "nested").expect("read");
    assert_eq!(clone, None, "the dialog says it has no clone");

    ctrlgit_core::ops::delete_submodule(parent.root(), "nested", "nested", false)
        .expect("delete the submodule");
    let kept = parent.path().join(".git/modules/nested");
    assert!(
        !kept.exists(),
        "the dialog said the submodule has no clone, but git moved its history to {} and \
         kept it there (commit {} only there: {})",
        kept.display(),
        &only_here[..7],
        Repo(kept.clone()).git(&["log", "--format=%h %s", "--all"])
    );
}

/// *Put Back* of the *Checkout Cancelled* dialog (`ops::put_back_half_done`) deletes a folder the
/// cancelled checkout created with `git clean -fd`, once every file git lists in it is the
/// target's version. git lists nothing of a `.git` folder, and `git status` shows no folder
/// whose only content is a broken repository (a `.git` git cannot open, a half-copied clone):
/// so a `new/copy/.git` that was there before is not in the list "before", `new/` appears once
/// the checkout wrote `new/a.txt`, every file git lists there is the target's, and `git clean
/// -fd -- new/` deletes the broken repository with all its objects. The protection every discard
/// got (`broken_repositories`, `git clean -e`) is not applied here.
#[test]
fn put_back_keeps_a_broken_repository_in_a_folder_the_checkout_created() {
    let scratch = Scratch::new("put_back_broken");
    let repo = scratch.repo("r");
    repo.commit("base.txt", "base\n", "base");
    repo.git(&["checkout", "-q", "-b", "target"]);
    repo.commit("new/a.txt", "a\n", "adds new/");
    repo.git(&["checkout", "-q", "main"]);
    // A half-copied clone, there before the checkout: a `.git` with objects but no HEAD.
    let broken = repo.path().join("new/copy/.git");
    fs::create_dir_all(broken.join("objects/ab")).unwrap();
    fs::create_dir_all(broken.join("refs/heads")).unwrap();
    fs::write(broken.join("objects/ab/cdef"), "an object").unwrap();
    assert_eq!(
        repo.git(&["status", "--porcelain"]),
        "",
        "the list before the checkout shows nothing of it"
    );
    // As the cancelled checkout left it: `new/a.txt` written, HEAD still on main.
    fs::write(repo.path().join("new/a.txt"), "a\n").unwrap();
    assert_eq!(repo.git(&["status", "--porcelain"]), "?? new/");

    let done = ctrlgit_core::ops::put_back_half_done(repo.root(), "target", &["new/".to_string()])
        .expect("put back");
    assert!(
        broken.join("objects/ab/cdef").exists(),
        "Put Back deleted the broken repository with its objects ({done:?})"
    );
}

/// A checkout that git refuses for the uncommitted changes goes through CtrlGit's autostash
/// (`ops::checkout_with_autostash`): `git stash push --include-untracked`, the checkout, `git
/// stash pop --index`. `stash -u` saves the untracked files git lists, nothing of a `.git` git
/// cannot open (a half-copied clone), and then cleans their folders with `git clean -d`, which
/// deletes that `.git` with its objects: the pop never brings it back. git's own autostash
/// (`rebase --autostash`, `merge --autostash`, `git stash create`) leaves untracked files alone,
/// and every discard of CtrlGit now keeps such a folder out of the clean
/// (`broken_repositories`): the autostash of a checkout deletes it with no word.
#[test]
fn a_checkout_with_autostash_keeps_a_broken_repository_in_an_untracked_folder() {
    let scratch = Scratch::new("autostash_broken");
    let repo = scratch.repo("r");
    repo.commit("f.txt", "base\n", "base");
    repo.git(&["checkout", "-q", "-b", "other"]);
    repo.commit("f.txt", "other\n", "other");
    repo.git(&["checkout", "-q", "main"]);
    // A local change git refuses to overwrite, and a half-copied clone in an untracked folder.
    fs::write(repo.path().join("f.txt"), "mine\n").unwrap();
    let broken = repo.path().join("vendor/copy/.git");
    fs::create_dir_all(broken.join("objects/ab")).unwrap();
    fs::create_dir_all(broken.join("refs/heads")).unwrap();
    fs::write(broken.join("objects/ab/cdef"), "an object").unwrap();
    fs::write(repo.path().join("vendor/notes.txt"), "notes\n").unwrap();

    let root = repo.root().to_string();
    let result = ctrlgit_core::ops::checkout_with_autostash(repo.root(), "other", || {
        common::git()
            .args(["checkout", "-q", "other"])
            .current_dir(&root)
            .output()
            .map_err(|e| ctrlgit_core::AppError::General(e.to_string()))
            .and_then(|out| {
                if out.status.success() {
                    Ok(())
                } else {
                    Err(ctrlgit_core::AppError::GitError(
                        String::from_utf8_lossy(&out.stderr).to_string(),
                    ))
                }
            })
    });
    let note = format!("{result:?}");
    assert_eq!(repo.git(&["rev-parse", "--abbrev-ref", "HEAD"]), "other");
    assert!(
        fs::read_to_string(repo.path().join("vendor/notes.txt")).is_ok(),
        "the untracked file came back: {note}"
    );
    assert!(
        broken.join("objects/ab/cdef").exists(),
        "the checkout with autostash deleted the broken repository's .git with its objects \
         ({note})"
    );
}
