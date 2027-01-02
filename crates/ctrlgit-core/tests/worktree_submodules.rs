//! The submodules of a linked worktree: cloned with a new one, recursively, and their commits never
//! sent kept from its removal. Alone in its test binary: it lets git clone local submodules
//! (`protocol.file.allow`) for every git of the process.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{
    forgotten_worktrees, remove_worktree_and_branch, worktree_add, worktree_loss, worktree_prune,
    worktree_prune_asked, worktree_remove, worktree_remove_asked, worktree_update_submodules,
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
        remove_worktree_and_branch(s(&self.app), s(&self.wt), true, None, None, None)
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
    for (left, sent) in [("2 stashes", 1), ("1 stash", 1)] {
        let why = worktree_prune(s(&tree.app))
            .expect_err("refused")
            .to_string();
        assert!(why.contains(left), "{why}");
        // Only the newest of those its command sends.
        let command = why.split('"').nth(1).expect("a command");
        let args: Vec<&str> = command.split(' ').skip(1).collect();
        let first = args.iter().position(|word| word.contains(":refs/heads/"));
        git(&clone, &args[..first.expect("a stash") + sent]);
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

/// The leftover of 0.35: a branch squashed into the main line and deleted on the server leaves commits on
/// no remote, and the removal was refused for good. Named, they go once seen; one made since does not.
#[test]
fn worktree_remove__names_the_unpushed_commits_of_its_submodules() {
    let tree = Tree::new("shown");
    git(&tree.lib, &["checkout", "-qb", "squashed"]);
    let fix = commit(&tree.lib, "lib.txt", "Fix the parser");
    git(&tree.lib, &["push", "-q", "origin", "squashed"]);
    let sent = worktree_loss(s(&tree.app), s(&tree.wt));
    assert!(sent.submodules.is_empty(), "{sent:?}");
    assert!(sent.needs_force, "git asks for it with any submodule");
    git(&tree.lib, &["push", "-q", "origin", ":squashed"]);
    git(&tree.lib, &["fetch", "-q", "--prune", "origin"]);

    let shown = worktree_loss(s(&tree.app), s(&tree.wt));
    let [lib] = &shown.submodules[..] else {
        panic!("{shown:?}");
    };
    assert_eq!((lib.name.as_str(), lib.commits.len()), ("deps/lib", 1));
    assert_eq!(lib.commits[0].0, fix);
    let remove = |force: bool| {
        worktree_remove_asked(s(&tree.app), s(&tree.wt), force, &shown).map_err(|e| e.to_string())
    };
    let why = remove(false).expect_err("git's --force");
    assert!(why.contains("tick Force"), "{why}");
    let late = commit(&tree.lib.join("inner"), "inner.txt", "Made while it asked");
    let why = remove(true).expect_err("not shown");
    assert!(
        why.contains(&late[..7]) && why.contains("deps/lib/inner"),
        "{why}"
    );
    assert!(tree.wt.exists());
    git(
        &tree.lib.join("inner"),
        &["reset", "-q", "--hard", "HEAD~1"],
    );
    git(
        &tree.lib.join("inner"),
        &["reflog", "expire", "--expire=all", "--all"],
    );
    remove(true).expect("removed once seen");
    assert!(!tree.wt.exists() && !tree.admin().exists());
}

/// V5C-2: made on no branch, as in every submodule checked out, and left by *Update Submodule*: only the
/// reflog of its `HEAD` has it. One amended is not work that goes.
#[test]
fn worktree_remove__a_commit_a_submodule_left_on_no_branch_is_named() {
    let tree = Tree::new("left");
    git(&tree.lib, &["checkout", "-q", "--detach"]);
    commit(&tree.lib, "lib.txt", "written badly");
    git(&tree.lib, &["commit", "-q", "--amend", "-m", "the fix"]);
    let fix = git(&tree.lib, &["rev-parse", "HEAD"]);
    git(&tree.wt, &["submodule", "update", "-q"]);
    assert_ne!(git(&tree.lib, &["rev-parse", "HEAD"]), fix, "left");
    let loss = worktree_loss(s(&tree.app), s(&tree.wt));
    let commits: Vec<&str> = (loss.submodules.iter())
        .flat_map(|one| one.commits.iter().map(|(id, _)| id.as_str()))
        .collect();
    assert_eq!(commits, [fix.as_str()]);
    let why = tree.remove().expect_err("refused with no question");
    assert!(why.contains("the fix") && !why.contains("badly"), "{why}");
}

/// With the folder gone their clones are still in git's record of the worktree.
#[test]
fn worktree_prune__names_the_commits_of_submodules_and_forgets_them_once_seen() {
    let tree = Tree::new("prune_shown");
    commit(&tree.lib, "lib.txt", "Fix the parser");
    fs::remove_dir_all(&tree.wt).unwrap();
    let found = forgotten_worktrees(s(&tree.app));
    let [one] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(one.branch.as_deref(), Some("topic"));
    let lib = &one.loss.submodules[0];
    assert_eq!(lib.name, "deps/lib");
    assert!(lib.to_keep[0].contains(" push "), "{lib:?}");
    worktree_prune_asked(s(&tree.app), &found, std::slice::from_ref(&one.admin)).expect("seen");
    assert!(!tree.admin().exists());
}

/// A submodule added from a repository that was already there keeps its `.git` in its folder, which goes.
#[test]
fn worktree_remove__names_the_work_of_a_submodule_with_its_git_folder_inside() {
    let tree = Tree::new("git_inside");
    let library = tree.area.0.join("library");
    let sub = tree.wt.join("own");
    git(&tree.area.0, &["clone", "-q", s(&library), s(&sub)]);
    git(&sub, &["config", "user.name", "CtrlGit"]);
    git(&sub, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&tree.wt, &["submodule", "add", "-q", s(&library), "own"]);
    git(&tree.wt, &["commit", "-qm", "add own"]);
    assert!(sub.join(".git").is_dir());
    git(&sub, &["checkout", "-qb", "mywork"]);
    let work = commit(&sub, "lib.txt", "only in that folder");
    git(&sub, &["checkout", "-q", "main"]);
    let loss = worktree_loss(s(&tree.app), s(&tree.wt));
    let own = (loss.submodules.iter()).find(|one| one.name == "own");
    assert_eq!(own.expect("named").commits[0].0, work, "{loss:?}");
    let why = tree.remove().expect_err("refused with no question");
    assert!(why.contains("only in that folder"), "{why}");

    // In conflict in a stopped merge the index has it at no stage 0.
    let id = git(&sub, &["rev-parse", "HEAD"]);
    let info: String = (1..=3)
        .map(|stage| format!("160000 {id} {stage}\town\n"))
        .collect();
    git(&tree.wt, &["rm", "-q", "--cached", "own"]);
    let list = tree.area.0.join("stages");
    fs::write(&list, info).unwrap();
    let put = common::git()
        .args(["update-index", "--index-info"])
        .current_dir(&tree.wt)
        .stdin(fs::File::open(&list).unwrap())
        .status()
        .unwrap();
    assert!(put.success());
    let loss = worktree_loss(s(&tree.app), s(&tree.wt));
    assert!(
        loss.submodules.iter().any(|one| one.name == "own"),
        "{loss:?}"
    );
}

/// A worktree linked to the submodule loses its repository with the clone.
#[test]
fn worktree_remove__names_a_worktree_linked_to_the_clone_of_a_submodule() {
    let tree = Tree::new("linked");
    let other = tree.area.0.join("linked");
    git(&tree.lib, &["worktree", "add", "-q", "--detach", s(&other)]);
    let loss = worktree_loss(s(&tree.app), s(&tree.wt));
    assert_eq!(loss.submodules.len(), 1, "{loss:?}");
    assert!(
        loss.submodules[0]
            .what()
            .starts_with("the repository of the worktree at ")
    );
    tree.remove().expect_err("refused with no question");
    git(&other, &["status", "--short"]);
}

/// Work sent under its last version: the version it replaced never stops the removal.
#[test]
fn worktree_remove__a_version_replaced_on_a_branch_of_a_submodule_does_not_refuse_it() {
    let tree = Tree::new("replaced");
    git(&tree.lib, &["checkout", "-qb", "dev"]);
    commit(&tree.lib, "lib.txt", "dev v1");
    git(&tree.lib, &["checkout", "-q", "--detach", "origin/main"]);
    git(&tree.lib, &["checkout", "-q", "dev"]);
    git(&tree.lib, &["commit", "-q", "--amend", "-m", "dev v2"]);
    git(&tree.lib, &["push", "-q", "origin", "dev"]);
    tree.remove().expect("all of it is sent");
}

/// The changes a rebase stopped in a submodule set aside are in its clone alone.
#[test]
fn worktree_remove__names_what_a_rebase_in_a_submodule_set_aside() {
    let tree = Tree::new("sub_autostash");
    git(&tree.lib, &["checkout", "-qb", "dev"]);
    commit(&tree.lib, "new.txt", "one");
    git(&tree.lib, &["push", "-q", "origin", "dev"]);
    fs::write(tree.lib.join("lib.txt"), "not committed").unwrap();
    let run = common::git()
        .args(["rebase", "-i", "--autostash", "HEAD~1"])
        .env("GIT_SEQUENCE_EDITOR", "sed -i.bak -e 's/^pick/edit/'")
        .current_dir(&tree.lib)
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    let loss = worktree_loss(s(&tree.app), s(&tree.wt));
    assert_eq!(loss.submodules.len(), 1, "{loss:?}");
    assert_eq!(loss.submodules[0].set_aside.len(), 1, "{loss:?}");
    let what = loss.submodules[0].what();
    assert!(what.contains("uncommitted changes set aside"), "{what}");
}

// ---- found by the review of phase 6 --------------------------------------------------------------

/// A rebase stopped in a submodule on no branch, as all are: where it began is in no reference.
#[test]
fn worktree_remove__names_what_a_rebase_stopped_in_a_submodule_began_from() {
    let tree = Tree::new("sub_rebase");
    let library = tree.area.0.join("library");
    git(&tree.lib, &["checkout", "-q", "--detach"]);
    let fix = commit(&tree.lib, "lib.txt", "never sent");
    commit(&library, "lib.txt", "theirs");
    git(&tree.lib, &["fetch", "-q"]);
    let run = common::git()
        .args(["rebase", "origin/main"])
        .current_dir(&tree.lib)
        .output()
        .unwrap();
    assert!(!run.status.success(), "stops");
    let loss = worktree_loss(s(&tree.app), s(&tree.wt));
    let commits = |loss: &ctrlgit_core::ops::WorktreeLoss| -> Vec<String> {
        (loss.submodules.iter())
            .flat_map(|one| one.commits.iter().map(|(id, _)| id.clone()))
            .collect()
    };
    assert_eq!(commits(&loss), [fix.as_str()], "{loss:?}");
    fs::remove_dir_all(&tree.wt).unwrap();
    let found = forgotten_worktrees(s(&tree.app));
    assert_eq!(commits(&found[0].loss), [fix.as_str()]);

    // Its reflog lost or off, as git lets it be.
    let logs = tree.admin().join("modules/deps/lib/logs");
    fs::remove_dir_all(&logs).unwrap();
    let found = forgotten_worktrees(s(&tree.app));
    assert!(commits(&found[0].loss).contains(&fix), "{found:?}");
}

/// Three branches, a stash and what an operation set aside: the commands send all of it, from the folder and,
/// with that gone, from the clone.
#[test]
fn worktree_remove__its_commands_send_everything_a_submodule_has() {
    for gone in [false, true] {
        let tree = Tree::new("send_all");
        let library = tree.area.0.join("library");
        let lib = &tree.lib;
        let mut work = Vec::new();
        for branch in ["one", "two", "three"] {
            git(lib, &["checkout", "-q", "-b", branch, "origin/main"]);
            commit(lib, "new.txt", branch);
            work.push(commit(lib, "more.txt", branch));
        }
        fs::write(lib.join("more.txt"), "stashed").unwrap();
        git(lib, &["stash", "push", "-q"]);
        work.push(git(lib, &["rev-parse", "stash@{0}"]));
        commit(&library, "new.txt", "in conflict");
        git(lib, &["fetch", "-q"]);
        fs::write(lib.join("more.txt"), "set aside").unwrap();
        let run = common::git()
            .args(["merge", "-q", "--autostash", "origin/main"])
            .current_dir(lib)
            .output()
            .unwrap();
        assert!(!run.status.success(), "stops");
        if gone {
            fs::remove_dir_all(lib).unwrap();
        }
        let loss = worktree_loss(s(&tree.app), s(&tree.wt));
        let [one] = &loss.submodules[..] else {
            panic!("{loss:?}");
        };
        work.extend(one.set_aside.iter().cloned());
        assert_eq!(work.len(), 5, "{one:?}");
        for command in &one.to_keep {
            type_in(&one.folder, command);
        }
        for id in &work {
            let named = git(&library, &["branch", "--contains", id]);
            assert!(named.contains("kept-"), "gone {gone}: {id} not sent");
        }
    }
}

fn type_in(folder: &Path, command: &str) {
    let args: Vec<&str> = command.split(' ').skip(1).collect();
    git(folder, &args);
}

/// The main worktree's clone is on the same commit, on no branch: its next checkout leaves it.
#[test]
fn worktree_remove__a_commit_the_main_clone_has_on_no_branch_is_named() {
    let tree = Tree::new("main_detached");
    let fix = commit(&tree.lib, "lib.txt", "on no branch");
    let main = tree.app.join("deps/lib");
    git(&main, &["fetch", "-q", s(&tree.lib), "HEAD"]);
    git(&main, &["checkout", "-q", "--detach", &fix]);
    let why = tree.remove().expect_err("refused");
    assert!(why.contains("on no branch"), "{why}");
    git(&main, &["branch", "kept", &fix]);
    tree.remove().expect("the main one has it");
}
