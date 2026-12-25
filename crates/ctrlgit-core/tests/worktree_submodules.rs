//! The submodules of a linked worktree: cloned with a new one, recursively, and their commits never
//! sent kept from its removal. Alone in its test binary: it lets git clone local submodules
//! (`protocol.file.allow`) for every git of the process.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{
    remove_worktree_and_branch, worktree_add, worktree_prune, worktree_remove,
    worktree_update_submodules,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TestArea(PathBuf);

impl TestArea {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_wt_{name}_{}_{nanos}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn repo(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(&path).unwrap();
        git(&path, &["init", "-q", "-b", "main"]);
        git(&path, &["config", "user.name", "CtrlGit"]);
        git(&path, &["config", "user.email", "ctrlgit@example.invalid"]);
        git(&path, &["config", "commit.gpgsign", "false"]);
        git(&path, &["config", "core.autocrlf", "false"]);
        path
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn commit(repo: &Path, file: &str, message: &str) -> String {
    fs::write(repo.join(file), message).unwrap();
    git(repo, &["add", "--", file]);
    git(repo, &["commit", "-qm", message]);
    git(repo, &["rev-parse", "HEAD"])
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// First in every test: git clones a submodule from a folder of this machine.
fn allow_local_submodules() {
    static ALLOWED: std::sync::Once = std::sync::Once::new();
    // SAFETY: set before any thread of this test binary runs git. A submodule's clone doesn't
    // read the superproject's configuration, so only the environment reaches it.
    ALLOWED.call_once(|| unsafe {
        std::env::set_var("GIT_CONFIG_COUNT", "1");
        std::env::set_var("GIT_CONFIG_KEY_0", "protocol.file.allow");
        std::env::set_var("GIT_CONFIG_VALUE_0", "always");
    });
}

#[test]
fn the_submodules_of_a_new_worktree_are_cloned() {
    allow_local_submodules();
    let area = TestArea::new("submodules");
    let library = area.repo("library");
    commit(&library, "lib.txt", "library");
    let repo = area.repo("app");
    commit(&repo, "app.txt", "app");
    git(
        &repo,
        &["submodule", "add", "-q", s(&library), "vendor/library"],
    );
    git(&repo, &["commit", "-qm", "add submodule"]);

    let worktree = area.0.join("app.worktrees").join("work");
    worktree_add(s(&repo), s(&worktree), "main", Some("work")).expect("add worktree");
    assert!(
        !worktree.join("vendor/library/lib.txt").exists(),
        "git leaves the submodule folder empty"
    );
    assert!(worktree_update_submodules(s(&worktree)).expect("update submodules"));
    assert_eq!(
        fs::read_to_string(worktree.join("vendor/library/lib.txt")).unwrap(),
        "library"
    );
    assert_eq!(
        git(&worktree.join("vendor/library"), &["rev-parse", "HEAD"]),
        git(&worktree, &["rev-parse", "HEAD:vendor/library"]),
        "checked out at the recorded commit"
    );

    // Without submodules there is nothing to do.
    let plain = area.repo("plain");
    commit(&plain, "p.txt", "plain");
    let plain_tree = area.0.join("plain-wt");
    worktree_add(s(&plain), s(&plain_tree), "main", Some("other")).unwrap();
    assert!(!worktree_update_submodules(s(&plain_tree)).unwrap());
}

/// `app` with submodule `deps/lib`, itself with submodule `inner`, and a worktree `wt` on branch
/// `topic` with both cloned. The library also has a tag and a commit on none of its branches.
struct Tree {
    area: TestArea,
    app: PathBuf,
    wt: PathBuf,
    lib: PathBuf,
}

impl Tree {
    fn new(name: &str) -> Self {
        allow_local_submodules();
        let area = TestArea::new(name);
        let inner = area.repo("inner");
        commit(&inner, "inner.txt", "inner");
        let library = area.repo("library");
        git(
            &library,
            &["config", "uploadpack.allowAnySHA1InWant", "true"],
        );
        commit(&library, "lib.txt", "library");
        git(&library, &["submodule", "add", "-q", s(&inner), "inner"]);
        git(&library, &["commit", "-qm", "add inner"]);
        git(&library, &["checkout", "-q", "--detach"]);
        commit(&library, "release.txt", "release 1.0, off the main line");
        git(&library, &["tag", "v1.0"]);
        git(&library, &["checkout", "-q", "main"]);
        let app = area.repo("app");
        git(&app, &["submodule", "add", "-q", s(&library), "deps/lib"]);
        git(&app, &["commit", "-qm", "add submodule"]);
        let wt = area.0.join("wt");
        worktree_add(s(&app), s(&wt), "main", Some("topic")).expect("add worktree");
        assert!(worktree_update_submodules(s(&wt)).expect("update submodules"));
        let lib = wt.join("deps/lib");
        for sub in [&lib, &lib.join("inner")] {
            git(sub, &["config", "user.name", "CtrlGit"]);
            git(sub, &["config", "user.email", "ctrlgit@example.invalid"]);
        }
        Self { area, app, wt, lib }
    }

    fn remove(&self) -> Result<String, String> {
        remove_worktree_and_branch(s(&self.app), s(&self.wt), true, None, None)
            .map_err(|e| e.to_string())
    }

    fn admin(&self) -> PathBuf {
        self.app.join(".git/worktrees/wt")
    }
}

#[test]
fn worktree_remove__commits_of_its_submodules_never_sent_refuse_it_and_are_named() {
    let tree = Tree::new("unsent");
    git(&tree.lib, &["checkout", "-qb", "fix"]);
    let fix = commit(&tree.lib, "lib.txt", "Fix the parser");
    git(&tree.wt, &["commit", "-qam", "record the fix"]);
    let deep = commit(&tree.lib.join("inner"), "inner.txt", "Fix the inner one");
    for name in ["one", "two"] {
        fs::write(tree.lib.join("lib.txt"), name).unwrap();
        git(&tree.lib, &["stash", "push", "-q", "-m", name]);
    }
    let why = tree.remove().expect_err("refused");
    assert!(why.contains("Nothing was removed"), "{why}");
    let named = |commit: &str, subject: &str| format!("({} {subject})", &commit[..7]);
    assert!(
        why.contains(&format!(
            "submodule 'deps/lib' has 1 commit on none of its remotes {} and 2 stashes",
            named(&fix, "Fix the parser")
        )),
        "{why}"
    );
    assert!(
        why.contains(&format!(
            "submodule 'deps/lib/inner' has 1 commit on none of its remotes {}",
            named(&deep, "Fix the inner one")
        )),
        "{why}"
    );
    let folder = ctrlgit_core::git::discover::canonical_path(&tree.lib).unwrap();
    assert!(
        why.contains(&format!("stashes, in {}", s(&folder))),
        "{why}"
    );
    assert!(tree.wt.join("deps/lib/lib.txt").exists() && tree.admin().exists());

    // Sent, and the stashes gone: nothing in the way any more.
    git(&tree.lib, &["push", "-q", "origin", "fix"]);
    git(&tree.lib, &["stash", "clear"]);
    git(
        &tree.lib.join("inner"),
        &["push", "-q", "origin", "HEAD:refs/heads/deep"],
    );
    tree.remove().expect("removed");
    assert!(!tree.wt.exists() && !tree.admin().exists());
}

/// What is not in the way: nothing done in the submodules, a tag fetched off every branch, a commit
/// of the remote checked out by its id, a branch made there, a worktree with no submodule.
#[test]
fn worktree_remove__what_came_from_the_remote_of_a_submodule_does_not_refuse_it() {
    let tree = Tree::new("fetched");
    let library = tree.area.0.join("library");
    git(&library, &["checkout", "-q", "--detach", "HEAD~1"]);
    let off = commit(&library, "off.txt", "on no branch");
    git(&library, &["checkout", "-q", "main"]);
    git(&tree.lib, &["fetch", "-q", "origin", &off]);
    git(&tree.lib, &["checkout", "-q", &off]);
    git(&tree.lib, &["checkout", "-qb", "look", "v1.0"]);
    git(&tree.lib, &["reset", "-q", "--hard", &off]);
    let unsent = git(&tree.lib, &["rev-list", "--all", "--not", "--remotes"]);
    assert_eq!(unsent.lines().count(), 2, "on no remote branch: {unsent}");
    tree.remove().expect("removed");
    assert!(!tree.wt.exists() && !tree.admin().exists());

    let plain = tree.area.repo("plain");
    commit(&plain, "p.txt", "plain");
    let wt = tree.area.0.join("plain-wt");
    worktree_add(s(&plain), s(&wt), "main", Some("other")).unwrap();
    commit(&wt, "p.txt", "its own commit stays on its branch");
    worktree_remove(s(&plain), s(&wt), true).expect("removed");
}

/// A commit the submodule of the main worktree has too, on a branch, stays there; one it only has
/// among its objects does not.
#[test]
fn worktree_remove__what_the_main_worktrees_submodule_has_does_not_refuse_it() {
    let tree = Tree::new("both");
    let fix = commit(&tree.lib, "lib.txt", "Fix the parser");
    let main = tree.app.join("deps/lib");
    git(&main, &["fetch", "-q", s(&tree.lib), "HEAD"]);
    tree.remove().expect_err("on no branch there");
    git(&main, &["branch", "fix", &fix]);
    tree.remove().expect("removed");
    assert!(!tree.wt.exists() && !tree.admin().exists());
}

/// The reflog forgets after 90 days, the branch does not: a commit of an old branch, never sent.
#[test]
fn worktree_remove__a_commit_the_reflog_forgot_refuses_it() {
    let tree = Tree::new("forgotten");
    let old = commit(&tree.lib, "lib.txt", "Started long ago");
    git(&tree.lib, &["branch", "old", &old]);
    git(&tree.lib, &["checkout", "-q", "--detach", "origin/main"]);
    git(
        &tree.lib,
        &[
            "reflog",
            "expire",
            "--expire=all",
            "--expire-unreachable=all",
            "--all",
        ],
    );
    git(&tree.lib, &["checkout", "-q", "-b", "now"]);
    let why = tree.remove().expect_err("refused");
    assert!(why.contains("Started long ago"), "{why}");
    git(&tree.lib, &["branch", "-D", "old"]);
    tree.remove().expect("removed");
}

/// Without `--force` git refuses a worktree with submodules itself; with the folder gone it does
/// not, and deletes their clones: refused then too.
#[test]
fn worktree_remove__a_worktree_whose_folder_is_gone_keeps_the_commits_of_its_submodules() {
    let tree = Tree::new("gone");
    commit(&tree.lib, "lib.txt", "Fix the parser");
    let why = worktree_remove(s(&tree.app), s(&tree.wt), false).expect_err("refused by git");
    assert!(why.to_string().contains("submodules"), "{why}");
    fs::remove_dir_all(&tree.wt).unwrap();
    for force in [false, true] {
        let why = worktree_remove(s(&tree.app), s(&tree.wt), force)
            .expect_err("refused")
            .to_string();
        assert!(why.contains("Fix the parser"), "{why}");
        assert!(tree.admin().join("modules").exists());
    }
}

#[test]
fn worktree_prune__commits_of_submodules_never_sent_refuse_it_and_are_named() {
    let tree = Tree::new("prune");
    commit(&tree.lib, "lib.txt", "Fix the parser");
    // The folder is there: nothing to prune, nothing refused.
    worktree_prune(s(&tree.app)).expect("nothing to prune");
    fs::remove_dir_all(&tree.wt).unwrap();
    let why = worktree_prune(s(&tree.app))
        .expect_err("refused")
        .to_string();
    assert!(why.starts_with("Nothing was pruned"), "{why}");
    assert!(why.contains("submodule 'deps/lib' has 1 commit"), "{why}");
    let clone = tree.admin().join("modules/deps/lib");
    // The folder is gone: where the clone is.
    let slashes = |path: &str| path.replace('\\', "/");
    assert!(slashes(&why).contains(&slashes(s(&clone))), "{why}");
    // As the refusal says: its command run from there, then pruned.
    let command = why.split('"').nth(1).expect("a command");
    let command = command.replace("<a new name>", "saved");
    let args: Vec<&str> = command.split(' ').skip(1).collect();
    git(&clone, &args);
    worktree_prune(s(&tree.app)).expect("pruned");
    assert!(!tree.admin().exists());
}

/// Each stash not sent refuses it, not the newest alone: with one sent as the refusal says, the
/// other would have gone with no word.
#[test]
fn worktree_prune__an_older_stash_refuses_it_once_the_newest_is_sent() {
    let tree = Tree::new("prune_stashes");
    // Nothing else is on none of its remotes.
    git(&tree.lib, &["tag", "-d", "v1.0"]);
    for text in ["older", "newest"] {
        fs::write(tree.lib.join("lib.txt"), text).unwrap();
        git(&tree.lib, &["stash", "push", "-q", "-m", text]);
    }
    fs::remove_dir_all(&tree.wt).unwrap();
    let clone = tree.admin().join("modules/deps/lib");
    for (left, name) in [("2 stashes", "one"), ("1 stash", "two")] {
        let why = worktree_prune(s(&tree.app))
            .expect_err("refused")
            .to_string();
        assert!(why.contains(left), "{why}");
        let command = why.split('"').nth(1).expect("a command");
        let command = command.replace("<a new name>", name);
        let args: Vec<&str> = command.split(' ').skip(1).collect();
        git(&clone, &args);
    }
    worktree_prune(s(&tree.app)).expect("both are sent");
}

/// One worktree with commits to send keeps only itself: the others go, and free their branches.
#[test]
fn worktree_prune__a_worktree_with_commits_to_send_does_not_keep_the_others() {
    let tree = Tree::new("prune_others");
    commit(&tree.lib, "lib.txt", "Fix the parser");
    let other = tree.area.0.join("other");
    worktree_add(s(&tree.app), s(&other), "main", Some("other")).unwrap();
    fs::remove_dir_all(&other).unwrap();
    fs::remove_dir_all(&tree.wt).unwrap();
    let said = worktree_prune(s(&tree.app))
        .expect_err("one is kept")
        .to_string();
    assert!(ctrlgit_core::ops::is_partly_done(&said), "{said}");
    assert!(said.starts_with("Pruned the other worktrees"), "{said}");
    assert!(said.contains("submodule 'deps/lib' has 1 commit"), "{said}");
    assert!(tree.admin().join("modules/deps/lib").exists());
    assert!(!tree.admin().join("locked").exists(), "no lock is left");
    let list = git(&tree.app, &["worktree", "list", "--porcelain"]);
    assert!(!list.contains("refs/heads/other"), "{list}");
    git(&tree.app, &["checkout", "-q", "other"]);
}

/// A clone that can't be read may hold anything: refused, and said so.
#[test]
fn worktree_prune__a_submodule_that_cannot_be_read_refuses_it() {
    let tree = Tree::new("unread");
    fs::remove_dir_all(&tree.wt).unwrap();
    let clone = tree.admin().join("modules/deps/lib");
    fs::write(clone.join("HEAD"), "not a head\n").unwrap();
    for why in [
        worktree_prune(s(&tree.app))
            .expect_err("refused")
            .to_string(),
        tree.remove().expect_err("refused"),
    ] {
        assert!(why.contains("could not be read"), "{why}");
        assert!(why.contains("deps/lib"), "{why}");
    }
    assert!(clone.exists());
    // An empty folder left there is no clone.
    fs::remove_dir_all(&clone).unwrap();
    fs::create_dir_all(&clone).unwrap();
    worktree_prune(s(&tree.app)).expect("pruned");
}
