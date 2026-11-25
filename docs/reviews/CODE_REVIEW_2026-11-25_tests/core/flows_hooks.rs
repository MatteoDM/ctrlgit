//! Exploratory tests of the review of 2026-11-25 (reviewer `hooks`): Undo Stash Apply, the drop
//! of commits and its Undo.

mod common;

use ctrlgit_core::interactive_rebase::drop_commits;
use ctrlgit_core::ops::{redo, stash_apply, undo, undo_stash_apply};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::var_os("CTRLGIT_REVIEW_SCRATCH")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let root = base.join(format!(
            "flows_hooks_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        let repo = Self(root);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "T"]);
        repo.git(&["config", "user.email", "t@example.invalid"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn git(&self, args: &[&str]) -> String {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn write(&self, path: &str, content: &str) {
        fs::write(self.0.join(path), content).unwrap();
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }

    fn commit(&self, path: &str, content: &str, message: &str) {
        self.write(path, content);
        self.git(&["add", "--", path]);
        self.git(&["commit", "-qm", message]);
    }

    fn hash(&self, subject: &str) -> String {
        self.git(&["log", "--format=%H %s", "--all"])
            .lines()
            .find_map(|l| {
                l.split_once(' ')
                    .filter(|(_, s)| *s == subject)
                    .map(|(h, _)| h.to_string())
            })
            .unwrap()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A stash that changes `a.txt` (applies cleanly) and `b.txt` (conflicts with a commit made
/// since), applied in conflict.
fn stash_applied_in_conflict() -> Repo {
    let repo = Repo::new();
    repo.commit("a.txt", "a\n", "a");
    repo.commit("b.txt", "b\n", "b");
    repo.write("a.txt", "a from the stash\n");
    repo.write("b.txt", "b from the stash\n");
    repo.git(&["stash", "push", "-q", "-m", "wip"]);
    repo.commit("b.txt", "b committed since\n", "since");
    assert!(stash_apply(repo.root(), "stash@{0}").is_err(), "conflict");
    assert!(
        repo.git(&["status", "--porcelain"]).contains("UU b.txt"),
        "{}",
        repo.git(&["status", "--porcelain"])
    );
    repo
}

/// The user goes on working on `a.txt`, which the stash brought cleanly, then takes the apply
/// back: CHANGELOG says "every other change kept", and the core already keeps an *added* file
/// changed since (`StashApplyUndone::kept`). A tracked file changed since is thrown away.
#[test]
fn undo_stash_apply_keeps_work_done_after_the_apply() {
    let repo = stash_applied_in_conflict();
    repo.write("a.txt", "a from the stash\nand an hour of my own work\n");
    let result = undo_stash_apply(repo.root());
    let kept = repo.read("a.txt").unwrap();
    assert!(
        result.is_err() || kept.contains("an hour of my own work"),
        "Undo Stash Apply threw away work made after the apply: a.txt is now {kept:?} ({result:?})"
    );
}

/// Same, the user's work being staged.
#[test]
fn undo_stash_apply_keeps_work_staged_after_the_apply() {
    let repo = stash_applied_in_conflict();
    repo.write("a.txt", "a from the stash\nstaged work\n");
    repo.git(&["add", "a.txt"]);
    let result = undo_stash_apply(repo.root());
    let kept = repo.read("a.txt").unwrap();
    assert!(
        result.is_err() || kept.contains("staged work"),
        "Undo Stash Apply threw away staged work: a.txt is now {kept:?} ({result:?})"
    );
}

/// A branch stacked on a commit after the dropped one moves with it (`--update-refs`); Undo
/// says it puts the dropped commits back, yet leaves the stacked branch on its rewritten copy.
#[test]
fn undo_of_a_drop_puts_a_stacked_branch_back_too() {
    let repo = Repo::new();
    repo.commit("root.txt", "root\n", "root");
    for name in ["one", "two", "three"] {
        repo.commit(&format!("{name}.txt"), &format!("{name}\n"), name);
    }
    let two = repo.hash("two");
    repo.git(&["branch", "stacked", &two]);
    drop_commits(repo.root(), &[repo.hash("one")]).expect("drop");
    assert_ne!(
        repo.git(&["rev-parse", "stacked"]),
        two,
        "moved by the drop"
    );
    undo(repo.root()).expect("undo");
    assert_eq!(
        repo.git(&["rev-parse", "stacked"]),
        two,
        "after Undo, 'stacked' still lacks commit 'one': {}",
        repo.git(&["log", "--format=%s", "stacked"])
            .replace('\n', " ")
    );
}

/// The reset form of the drop (nothing after the commits): a branch on a dropped commit goes to
/// the base; Undo leaves it there.
#[test]
fn undo_of_a_reset_drop_puts_a_stacked_branch_back_too() {
    let repo = Repo::new();
    repo.commit("root.txt", "root\n", "root");
    for name in ["one", "two", "three"] {
        repo.commit(&format!("{name}.txt"), &format!("{name}\n"), name);
    }
    let two = repo.hash("two");
    repo.git(&["branch", "feat", &two]);
    drop_commits(repo.root(), &[two.clone(), repo.hash("three")]).expect("drop");
    assert_eq!(repo.git(&["rev-parse", "feat"]), repo.hash("one"));
    undo(repo.root()).expect("undo");
    assert_eq!(
        repo.git(&["rev-parse", "feat"]),
        two,
        "feat left at the base"
    );
    // Redo / Undo again keep working on the branch checked out.
    redo(repo.root()).expect("redo");
}

/// Undo Stash Apply when the stash only *added* a file the user then changed: kept (control).
#[test]
fn undo_stash_apply_keeps_an_added_file_changed_since() {
    let repo = Repo::new();
    repo.commit("b.txt", "b\n", "b");
    repo.write("b.txt", "b from the stash\n");
    repo.write("n.txt", "new\n");
    repo.git(&["add", "n.txt"]);
    repo.git(&["stash", "push", "-q", "-m", "wip"]);
    repo.commit("b.txt", "b committed since\n", "since");
    assert!(stash_apply(repo.root(), "stash@{0}").is_err());
    repo.write("n.txt", "new and mine\n");
    let undone = undo_stash_apply(repo.root()).expect("undone");
    assert_eq!(undone.kept, ["n.txt"]);
    assert_eq!(repo.read("n.txt").as_deref(), Some("new and mine\n"));
    let _ = repo.path();
}
