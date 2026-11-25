//! Exploratory tests of the review of 2026-11-25 (reviewer `submod`): submodules and nested
//! repositories against real git. Repositories live under `$CTRLGIT_REVIEW_SCRATCH` (else the
//! system's temporary folder). The bin stays off (the default).

mod common;

use ctrlgit_core::git::parse::{SubmoduleLook, submodule_worktree_status};
use ctrlgit_core::ops::{
    delete_submodule, discard_files, discard_submodule_changes, submodule_discard_preview,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn allow_local_submodules() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: called before any process starts; `call_once` holds the other tests meanwhile.
    ONCE.call_once(|| unsafe {
        std::env::set_var("GIT_CONFIG_COUNT", "1");
        std::env::set_var("GIT_CONFIG_KEY_0", "protocol.file.allow");
        std::env::set_var("GIT_CONFIG_VALUE_0", "always");
    });
}

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        allow_local_submodules();
        let base = std::env::var_os("CTRLGIT_REVIEW_SCRATCH")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!(
            "flows_submod_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn repo(&self, name: &str) -> PathBuf {
        let repo = self.0.join(name);
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        configure(&repo);
        repo
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn configure(repo: &Path) {
    git(repo, &["config", "user.name", "T"]);
    git(repo, &["config", "user.email", "t@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "protocol.file.allow", "always"]);
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn commit_file(repo: &Path, path: &str, content: &str) {
    std::fs::write(repo.join(path), content).unwrap();
    git(repo, &["add", path]);
    git(repo, &["commit", "-qm", path]);
}

fn head(repo: &Path) -> String {
    git(repo, &["rev-parse", "HEAD"]).trim().to_string()
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A library with two commits and a parent with it at `subs`, each at the first commit.
fn parent_with(area: &Area, subs: &[&str]) -> (PathBuf, PathBuf) {
    let lib = area.repo("lib");
    commit_file(&lib, "f.txt", "v1\n");
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n");
    for sub in subs {
        git(&parent, &["submodule", "add", "-q", s(&lib), sub]);
        configure(&parent.join(sub));
    }
    git(&parent, &["commit", "-qm", "subs"]);
    (lib, parent)
}

/// *Delete Submodule…* with *Also delete its clone*, run from a linked worktree, deletes the
/// clone of the MAIN worktree (`$GIT_COMMON_DIR/modules/<name>`), not the worktree's own
/// (`.git/worktrees/<wt>/modules/<name>`, where git puts a submodule checked out in a linked
/// worktree): the main checkout's submodule loses its Git directory and its unpushed commits.
#[test]
fn deleting_a_submodule_with_its_clone_in_a_worktree_keeps_the_main_checkouts_clone() {
    let area = Area::new("wt_clone");
    let (_lib, parent) = parent_with(&area, &["sub"]);
    // A commit only the main checkout's clone has.
    let main_sub = parent.join("sub");
    commit_file(&main_sub, "only-here.txt", "precious\n");
    let precious = head(&main_sub);
    let wt = area.0.join("wt");
    git(&parent, &["worktree", "add", "-q", "-b", "wt", s(&wt)]);
    git(&wt, &["submodule", "update", "--init", "-q"]);
    let wt_clone = parent.join(".git/worktrees/wt/modules/sub");
    assert!(wt_clone.is_dir(), "git puts the worktree's clone there");

    delete_submodule(s(&wt), "sub", "sub", true).expect("delete");

    let main_clone = parent.join(".git/modules/sub");
    assert!(
        main_clone.is_dir(),
        "the main checkout's clone was deleted by a Delete Submodule run in the worktree"
    );
    let out = common::git()
        .args(["cat-file", "-e", &precious])
        .current_dir(&main_sub)
        .output()
        .unwrap();
    assert!(out.status.success(), "the main checkout's commit is lost");
    assert!(
        !wt_clone.exists(),
        "the worktree's own clone, the one asked for, is still there"
    );
}

/// A submodule at a path with glob characters (`lib[1]`): *Delete Submodule…* runs `git
/// submodule deinit -f -- lib[1]` and `git rm -f -- lib[1]` as pathspecs, which also match
/// `lib1`: the sibling is deinitialized (its uncommitted work deleted) and removed too.
#[test]
fn deleting_a_submodule_named_with_brackets_leaves_the_one_its_pattern_matches() {
    let area = Area::new("glob_delete");
    let (_lib, parent) = parent_with(&area, &["lib[1]", "lib1"]);
    std::fs::write(parent.join("lib1/f.txt"), "uncommitted work\n").unwrap();

    delete_submodule(s(&parent), "lib[1]", "lib[1]", false).expect("delete");

    let work = std::fs::read_to_string(parent.join("lib1/f.txt")).unwrap_or_default();
    assert_eq!(
        work, "uncommitted work\n",
        "lib1's uncommitted work is gone after deleting lib[1]"
    );
    let staged = git(&parent, &["diff", "--cached", "--name-status"]);
    assert!(
        !staged.contains("lib1"),
        "lib1 was removed from the index too: {staged}"
    );
}

/// *Discard Submodule Changes…* of `lib[1]` at another commit runs `git submodule update
/// --checkout -- lib[1]` as a pattern: `lib1`, also at another commit with a commit on no
/// branch, is moved too, without the check `why_a_submodule_stays` makes.
#[test]
fn discarding_a_submodule_named_with_brackets_leaves_the_one_its_pattern_matches() {
    let area = Area::new("glob_discard");
    let (_lib, parent) = parent_with(&area, &["lib[1]", "lib1"]);
    for sub in ["lib[1]", "lib1"] {
        let dir = parent.join(sub);
        git(&dir, &["checkout", "-q", "--detach"]);
        commit_file(&dir, "new.txt", sub);
    }
    let lib1_head = head(&parent.join("lib1"));

    discard_submodule_changes(s(&parent), "lib[1]", false).expect("discard");

    assert_eq!(
        head(&parent.join("lib1")),
        lib1_head,
        "lib1 was moved by a discard of lib[1]: its commit is on no branch now"
    );
}

/// Roadmap (minor points of 24/11): a submodule with `status.showUntrackedFiles=no` of its
/// own and a nested submodule with an untracked file. `git status` in the parent says nothing
/// (the submodule's status ignores untracked content in its submodules); CtrlGit's read says
/// the submodule holds untracked content.
#[test]
fn a_submodule_hiding_untracked_files_hides_them_in_its_nested_submodules_too() {
    let area = Area::new("nested_untracked");
    let inner = area.repo("inner");
    commit_file(&inner, "i.txt", "i\n");
    let mid = area.repo("mid");
    commit_file(&mid, "m.txt", "m\n");
    git(&mid, &["submodule", "add", "-q", s(&inner), "inner"]);
    git(&mid, &["commit", "-qm", "inner"]);
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n");
    git(&parent, &["submodule", "add", "-q", s(&mid), "mid"]);
    git(&parent, &["commit", "-qm", "mid"]);
    git(
        &parent,
        &["submodule", "update", "--init", "--recursive", "-q"],
    );
    let sub = parent.join("mid");
    git(&sub, &["config", "status.showUntrackedFiles", "no"]);
    std::fs::write(sub.join("inner/new.txt"), "x").unwrap();

    let git_says = git(&parent, &["status", "--porcelain"]);
    assert_eq!(git_says, "", "git says the parent is clean");
    let ours = submodule_worktree_status(s(&parent), "mid", SubmoduleLook::All).unwrap();
    assert!(
        !ours.contains("inner"),
        "CtrlGit counts untracked content git does not: {ours:?}"
    );
}

/// Roadmap (minor points of 24/11): a nested submodule whose folder was deleted inside the
/// submodule (` D inner`) is put back by the discard (`git checkout -- .`), yet the preview
/// counts it among `nested_moved`, and the discard ends saying it is at another commit.
#[test]
fn a_deleted_nested_submodule_is_not_called_at_another_commit() {
    let area = Area::new("nested_deleted");
    let inner = area.repo("inner");
    commit_file(&inner, "i.txt", "i\n");
    let mid = area.repo("mid");
    commit_file(&mid, "m.txt", "m\n");
    git(&mid, &["submodule", "add", "-q", s(&inner), "inner"]);
    git(&mid, &["commit", "-qm", "inner"]);
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n");
    git(&parent, &["submodule", "add", "-q", s(&mid), "mid"]);
    git(&parent, &["commit", "-qm", "mid"]);
    let sub = parent.join("mid");
    // Not checked out: the folder is empty, and a deleted folder is ` D inner` in `mid`.
    std::fs::remove_dir(sub.join("inner")).unwrap();
    commit_file(&parent, "other.txt", "x\n");
    std::fs::write(sub.join("m.txt"), "changed\n").unwrap();
    let preview = submodule_discard_preview(s(&parent), "mid").unwrap();
    assert!(
        preview.nested_moved.is_empty(),
        "a deleted nested submodule is called 'at another commit': {preview:?}"
    );
    discard_submodule_changes(s(&parent), "mid", false).expect("the discard is done in full");
}

/// Roadmap (code review 2026-11-21): an untracked folder holding a repository deeper inside.
/// `git clean -fd tools/` keeps `tools/vendor/` and exits 0; the discard says it was done.
#[test]
fn discarding_an_untracked_folder_with_a_repository_deeper_inside_says_what_stayed() {
    let area = Area::new("deep_nested");
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n");
    std::fs::create_dir_all(parent.join("tools/vendor")).unwrap();
    std::fs::write(parent.join("tools/a.txt"), "a").unwrap();
    git(&parent.join("tools/vendor"), &["init", "-q"]);
    let result = discard_files(s(&parent), &["tools/".to_string()]);
    let left = parent.join("tools/vendor").exists();
    assert!(
        result.is_err() || !left,
        "Discard said done while tools/vendor/ stays: {result:?}"
    );
}

/// A submodule with `status.showUntrackedFiles=no` of its own and an untracked file: *Delete
/// Submodule…* counts what is lost with `working_status`, which hides it, while `git submodule
/// deinit -f` deletes the whole folder (git's own check, `bad_to_remove_submodule`, reads the
/// status with `-u`, so plain `deinit` refuses it).
#[test]
fn deleting_a_submodule_counts_the_untracked_files_its_own_setting_hides() {
    let area = Area::new("delete_hidden_untracked");
    let (_lib, parent) = parent_with(&area, &["sub"]);
    let sub = parent.join("sub");
    git(&sub, &["config", "status.showUntrackedFiles", "no"]);
    std::fs::write(sub.join("notes.txt"), "mine\n").unwrap();
    let (changed, untracked) = ctrlgit_core::ops::submodule_uncommitted(s(&parent), "sub").unwrap();
    assert_eq!(
        (changed, untracked),
        (0, 1),
        "the confirmation does not say notes.txt is lost"
    );
}

/// The same setting in a submodule whose nested submodule shows an untracked file: the
/// confirmation offers "Also delete its 1 untracked file" (the nested one's), and `git clean
/// -fd` in the submodule also deletes the file its setting hid, which was never listed.
#[test]
fn discarding_untracked_files_deletes_only_the_ones_listed() {
    let area = Area::new("discard_hidden_untracked");
    let inner = area.repo("inner");
    commit_file(&inner, "i.txt", "i\n");
    let mid = area.repo("mid");
    commit_file(&mid, "m.txt", "m\n");
    git(&mid, &["submodule", "add", "-q", s(&inner), "inner"]);
    git(&mid, &["commit", "-qm", "inner"]);
    let parent = area.repo("parent");
    commit_file(&parent, "root.txt", "root\n");
    git(&parent, &["submodule", "add", "-q", s(&mid), "mid"]);
    git(&parent, &["commit", "-qm", "mid"]);
    git(&parent, &["submodule", "update", "--init", "--recursive", "-q"]);
    let sub = parent.join("mid");
    git(&sub, &["config", "status.showUntrackedFiles", "no"]);
    std::fs::write(sub.join("notes.txt"), "mine\n").unwrap();
    std::fs::write(sub.join("inner/scratch.txt"), "x").unwrap();

    let preview = submodule_discard_preview(s(&parent), "mid").unwrap();
    assert_eq!(preview.untracked, vec!["inner/scratch.txt".to_string()]);
    discard_submodule_changes(s(&parent), "mid", true).expect("discard");
    assert!(
        sub.join("notes.txt").exists(),
        "notes.txt, never listed, was deleted with the listed untracked file"
    );
}
