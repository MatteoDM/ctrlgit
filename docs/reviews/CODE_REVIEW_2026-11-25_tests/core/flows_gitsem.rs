//! Exploratory tests of the review of 2026-11-25 (reviewer `gitsem`): the git semantics of the
//! actions added since 9cf1b61, against real git in throwaway repositories.

mod common;

use ctrlgit_core::interactive_rebase::{drop_commits, drop_plan};
use ctrlgit_core::ops::{stash_apply, undo, undo_stash_apply};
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
        fs::write(self.0.join(path), content).expect("write file");
        self.git(&["add", "--", path]);
        self.git(&["commit", "-qm", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }
}

/// Undo of a drop puts the branch checked out back, but the branches stacked on the dropped
/// commits, which the drop moved (`--update-refs`, or `update-ref` to the base on the reset
/// path), stay on the rewritten commits: after "Undid the drop" a stacked branch still lacks the
/// commit the user wanted back.
#[test]
fn undo_of_a_drop_puts_the_stacked_branches_back_too() {
    let scratch = Scratch::new("undo_drop_stacked");
    let repo = scratch.repo("r");
    repo.commit("root.txt", "root\n", "root");
    let one = repo.commit("one.txt", "one\n", "one");
    let two = repo.commit("two.txt", "two\n", "two");
    repo.commit("three.txt", "three\n", "three");
    repo.git(&["branch", "stacked", &two]);

    drop_commits(repo.root(), &[one]).expect("drop");
    assert_ne!(
        repo.git(&["rev-parse", "stacked"]),
        two,
        "moved by the drop"
    );

    let message = undo(repo.root()).expect("undo the drop");
    assert!(message.starts_with("Undid the drop"), "{message}");
    assert_eq!(
        repo.git(&["log", "--format=%s", "main"]).replace('\n', " "),
        "three two one root"
    );
    assert_eq!(
        repo.git(&["rev-parse", "stacked"]),
        two,
        "the stacked branch is still on the rewritten commits after Undo: {}",
        repo.git(&["log", "--format=%s", "stacked"])
            .replace('\n', " ")
    );
}

/// A stash applied in conflict leaves files unmerged and no operation in progress. A drop then
/// is asked (the plan says nothing) and fails only after the confirmation, with git's
/// "Cannot autostash" (or "Cannot do a keep reset in the middle of a merge"): the prerequisite
/// is known before the question.
#[test]
fn a_drop_is_refused_before_the_question_while_files_are_in_conflict() {
    let scratch = Scratch::new("drop_with_conflicts");
    let repo = scratch.repo("r");
    repo.commit("f1", "1\n", "c1");
    let two = repo.commit("f2", "2\n", "c2");
    repo.commit("f3", "3\n", "c3");
    fs::write(repo.path().join("f1"), "mine\n").expect("edit");
    repo.git(&["stash", "-q"]);
    repo.commit("f1", "theirs\n", "c4");
    assert!(stash_apply(repo.root(), "stash@{0}").is_err(), "conflict");
    assert!(!repo.git(&["ls-files", "--unmerged"]).is_empty());

    let plan = drop_plan(repo.root(), std::slice::from_ref(&two));
    let dropped = drop_commits(repo.root(), &[two]);
    assert!(
        plan.is_err(),
        "the drop is asked although git will refuse it; then: {dropped:?}"
    );
}

/// *Undo Stash Apply* checks the stash's files out of HEAD with `git checkout HEAD -- <paths>`,
/// without `--no-recurse-submodules`: with `submodule.recurse=true`, a submodule among the
/// stash's paths is forced back to the recorded commit and loses the work inside it. The check
/// before the apply (`--ignore-submodules=all`) does not see that work either.
#[test]
fn undo_stash_apply_keeps_the_work_inside_a_submodule_with_submodule_recurse() {
    let scratch = Scratch::new("undo_stash_submodule");
    let sub_src = scratch.repo("subsrc");
    let s1 = sub_src.commit("a", "a\n", "s1");
    sub_src.commit("a", "b\n", "s2");
    let parent = scratch.repo("p");
    parent.commit("f.txt", "base\n", "base");
    parent.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        "../subsrc",
        "sub",
    ]);
    let sub = Repo(parent.path().join("sub"));
    sub.git(&["checkout", "-q", &s1]);
    parent.git(&["add", "sub"]);
    parent.git(&["commit", "-qm", "add sub at s1"]);

    // The submodule moved to s2 and staged, a change to f.txt: stashed together.
    sub.git(&["checkout", "-q", "main"]);
    parent.git(&["add", "sub"]);
    fs::write(parent.path().join("f.txt"), "mine\n").expect("edit");
    parent.git(&["stash", "-q"]);
    let stashed = parent.git(&["stash", "show", "--name-only", "stash@{0}"]);
    assert!(stashed.contains("sub"), "{stashed}");
    // HEAD changes f.txt, so applying the stash conflicts there.
    parent.git(&["checkout", "-q", "--", "f.txt"]);
    fs::write(parent.path().join("f.txt"), "theirs\n").expect("edit");
    parent.git(&["commit", "-qm", "theirs", "--", "f.txt"]);
    // Work of the user's inside the submodule, uncommitted.
    fs::write(sub.path().join("a"), "work in progress\n").expect("edit in submodule");
    parent.git(&["config", "submodule.recurse", "true"]);

    assert!(
        stash_apply(parent.root(), "stash@{0}").is_err(),
        "the apply conflicts"
    );
    assert_eq!(
        sub.read("a").as_deref(),
        Some("work in progress\n"),
        "still there after git's apply"
    );
    let undone = undo_stash_apply(parent.root());
    assert_eq!(
        sub.read("a").as_deref(),
        Some("work in progress\n"),
        "the work inside the submodule is gone after Undo Stash Apply ({undone:?})"
    );
}

/// *Export Working Changes as Patch* with *Include untracked files* (on by default) marks every
/// untracked path intent-to-add in a scratch index (`git add -N -- .`). A nested repository
/// (`?? nested/`, not a submodule) goes in as an embedded gitlink: with no commit yet, `git diff
/// HEAD` then fails ("cannot hash nested") and nothing is exported; with a commit, the patch
/// carries a `Subproject commit` line nobody can apply. `git stash -u` says "Ignoring path
/// nested/" and leaves it out, as CtrlGit's Stage does.
#[test]
fn a_nested_repository_does_not_break_the_export_of_the_working_changes() {
    use ctrlgit_core::ops::{WorkingPatch, export_working_patch};
    let scratch = Scratch::new("export_nested");
    let repo = scratch.repo("r");
    repo.commit("a.txt", "a\n", "c1");
    fs::write(repo.path().join("a.txt"), "a, changed\n").expect("edit");
    fs::write(repo.path().join("b.txt"), "new\n").expect("new file");
    let nested = scratch.repo("r/nested");
    fs::write(nested.path().join("x"), "x\n").expect("nested file");

    let out = scratch.0.join("no-commit.patch");
    let written = export_working_patch(repo.root(), WorkingPatch::WithUntracked, &out);
    assert!(
        written.is_ok(),
        "a nested repository with no commit stops the export: {written:?}"
    );
    let patch = fs::read_to_string(&out).unwrap_or_default();
    assert!(patch.contains("b.txt") && patch.contains("a, changed"), "{patch}");

    nested.commit("x", "x\n", "n1");
    let out = scratch.0.join("with-commit.patch");
    export_working_patch(repo.root(), WorkingPatch::WithUntracked, &out).expect("export");
    let patch = fs::read_to_string(&out).expect("patch");
    assert!(
        !patch.contains("Subproject commit"),
        "the nested repository is in the patch as a gitlink:\n{patch}"
    );
}
