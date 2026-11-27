//! Exploratory tests of reviewer `area2` (review 2026-11-26): submodules and push.

mod common;

use ctrlgit_core::git::inproc_push;
use ctrlgit_core::ops::{
    delete_submodule, pushed_gitlinks_cli, submodule_clone_dir, unpushed_submodules,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

fn isolate_git() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: before any process starts, held by call_once.
    ONCE.call_once(|| unsafe {
        let empty = std::env::temp_dir().join("ctrlgit_tests_empty_gitconfig");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&empty);
        std::env::set_var("GIT_CONFIG_GLOBAL", &empty);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        std::env::set_var("GIT_CONFIG_COUNT", "1");
        std::env::set_var("GIT_CONFIG_KEY_0", "protocol.file.allow");
        std::env::set_var("GIT_CONFIG_VALUE_0", "always");
    });
}

struct TestArea(PathBuf);

impl TestArea {
    fn new(name: &str) -> Self {
        isolate_git();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_area2_{name}_{}_{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn configure(repo: &Path) {
    git(repo, &["config", "user.name", "CtrlGit Test"]);
    git(repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
}

fn run(root: &Path, args: &[&str]) -> std::process::Output {
    common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git")
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = run(root, args);
    assert!(
        output.status.success(),
        "git {args:?} failed: {}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn commit_file(repo: &Path, path: &str, content: &str, message: &str) -> String {
    std::fs::write(repo.join(path), content).unwrap();
    git(repo, &["add", path]);
    git(repo, &["commit", "-qm", message]);
    git(repo, &["rev-parse", "HEAD"])
}

fn root(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn git_check_refuses(parent: &Path, extra: &[&str]) -> bool {
    let mut args = vec!["push", "--dry-run", "--recurse-submodules=check"];
    args.extend(extra);
    let output = run(parent, &args);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let refused = stderr.contains("not be found on any remote");
    assert!(refused || output.status.success(), "{stderr}");
    refused
}

/// `lib.git` and `parent.git` (bare), the parent pushed with `deps/lib`.
fn pushed_parent(area: &TestArea) -> (PathBuf, PathBuf, PathBuf) {
    let seed = area.0.join("seed");
    std::fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    configure(&seed);
    commit_file(&seed, "lib.txt", "v1\n", "lib v1");
    let lib_remote = area.0.join("lib.git");
    git(
        &area.0,
        &["clone", "-q", "--bare", root(&seed), root(&lib_remote)],
    );
    let parent_remote = area.0.join("parent.git");
    git(
        &area.0,
        &["init", "-q", "--bare", "-b", "main", root(&parent_remote)],
    );
    let parent = area.0.join("parent");
    std::fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    configure(&parent);
    git(&parent, &["remote", "add", "origin", root(&parent_remote)]);
    commit_file(&parent, "root.txt", "root\n", "root");
    git(
        &parent,
        &["submodule", "add", "-q", root(&lib_remote), "deps/lib"],
    );
    configure(&parent.join("deps/lib"));
    git(&parent, &["commit", "-qm", "add submodule"]);
    for n in 0..3 {
        commit_file(&parent, "root.txt", &format!("r{n}\n"), &format!("r{n}"));
    }
    git(&parent, &["push", "-q", "-u", "origin", "main"]);
    (lib_remote, parent_remote, parent)
}

/// Roadmap "Il controllo prima del push in un clone shallow del padre": a clone of the parent
/// made with `--depth 1`, then a new submodule commit recorded and not pushed. The check must
/// name it, as git's `--recurse-submodules=check` refuses; in process and with git alike.
#[test]
fn a_shallow_parent_is_checked_as_git_checks_it() {
    let area = TestArea::new("shallow");
    let (_lib, parent_remote, _parent) = pushed_parent(&area);
    let shallow = area.0.join("shallow");
    git(
        &area.0,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            &format!("file://{}", root(&parent_remote)),
            root(&shallow),
        ],
    );
    configure(&shallow);
    git(&shallow, &["submodule", "update", "--init", "-q"]);
    let sub = shallow.join("deps/lib");
    configure(&sub);
    git(&sub, &["checkout", "-q", "-B", "main"]);
    let commit = commit_file(&sub, "lib.txt", "v2\n", "v2");
    git(&shallow, &["add", "deps/lib"]);
    git(&shallow, &["commit", "-qm", "lib v2"]);

    assert!(git_check_refuses(&shallow, &[]));
    let found = unpushed_submodules(root(&shallow), None, None).expect("check");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].commits, vec![commit.clone()]);
    let cli = pushed_gitlinks_cli(root(&shallow), "refs/heads/main", "origin", &["deps/lib"])
        .expect("git log in a shallow clone");
    let inproc =
        inproc_push::pushed_gitlinks(root(&shallow), "refs/heads/main", "origin", &["deps/lib"]);
    eprintln!("cli {cli:?}\ninproc {inproc:?}");
    // Pushed to a remote never fetched (a fork): every commit is new there, the shallow
    // boundary included.
    let fork = area.0.join("fork.git");
    git(
        &area.0,
        &["init", "-q", "--bare", "-b", "main", root(&fork)],
    );
    git(&shallow, &["remote", "add", "fork", root(&fork)]);
    let to_fork =
        unpushed_submodules(root(&shallow), Some("main"), Some("fork")).expect("check fork");
    eprintln!("to fork: {to_fork:?}");
    assert_eq!(to_fork.len(), 1, "{to_fork:?}");
    let cli = pushed_gitlinks_cli(root(&shallow), "refs/heads/main", "fork", &["deps/lib"]);
    eprintln!("cli to fork {cli:?}");
}

/// With `extensions.submodulePathConfig` on, a submodule that has no `submodule.<name>.gitdir`
/// (never initialized, or deinitialized: `git submodule deinit` takes the setting out and keeps
/// the clone) is said to be one whose clone "git does not know either", and the clone kept by
/// the deinit cannot be deleted; git itself sets the setting again on the next `init`/`update
/// --init` and finds that clone.
#[test]
fn a_deinitialized_submodule_with_clone_paths_still_has_its_clone() {
    let area = TestArea::new("clonepaths");
    let lib = area.0.join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    git(&lib, &["init", "-q", "-b", "main"]);
    configure(&lib);
    commit_file(&lib, "f.txt", "v1\n", "lib v1");
    let parent = area.0.join("parent");
    git(
        &area.0,
        &[
            "-c",
            "init.defaultSubmodulePathConfig=true",
            "init",
            "-q",
            "-b",
            "main",
            "parent",
        ],
    );
    configure(&parent);
    if run(
        &parent,
        &["config", "--get", "extensions.submodulePathConfig"],
    )
    .stdout
    .is_empty()
    {
        eprintln!("git older than 2.52");
        return;
    }
    commit_file(&parent, "root.txt", "root\n", "root");
    git(&parent, &["submodule", "add", "-q", root(&lib), "lib/a"]);
    git(&parent, &["commit", "-qm", "lib"]);
    let clone = parent.join(".git/modules/lib%2fa");
    assert!(clone.is_dir());

    git(&parent, &["submodule", "deinit", "-q", "-f", "--", "lib/a"]);
    assert!(clone.is_dir(), "git keeps the clone");
    let found = submodule_clone_dir(root(&parent), "lib/a");
    eprintln!("after deinit: {found:?}");
    // git finds that clone again.
    git(&parent, &["submodule", "update", "--init", "-q"]);
    assert_eq!(
        git(&parent, &["config", "--get", "submodule.lib/a.gitdir"]),
        ".git/modules/lib%2fa"
    );
    git(&parent, &["submodule", "deinit", "-q", "-f", "--", "lib/a"]);
    assert!(
        matches!(found, Ok(Some(_))),
        "the clone git keeps and finds again is not offered: {found:?}"
    );
    delete_submodule(root(&parent), "lib/a", "lib/a", true).expect("delete with clone");
    assert!(!clone.exists(), "the clone stays");
}

/// Two submodules whose names nest (`a` and `a/b`, as a history that removed `a/b` and added
/// `a` leaves them; here declared side by side at `x` and `y`): only `a/b` is checked out, its
/// clone at `.git/modules/a/b`. `a` was never checked out and has no clone of its own, but
/// `.git/modules/a` is a folder (it holds `b`): *Delete Submodule…* of `x` offers to delete
/// "its clone" and deletes `.git/modules/a`, the clone of `a/b` with its commits inside.
#[test]
fn deleting_the_clone_of_a_submodule_never_deletes_another_submodules_clone() {
    let area = TestArea::new("nested_names");
    let lib = area.0.join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    git(&lib, &["init", "-q", "-b", "main"]);
    configure(&lib);
    commit_file(&lib, "f.txt", "v1\n", "lib v1");
    let parent = area.0.join("parent");
    std::fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    configure(&parent);
    commit_file(&parent, "root.txt", "root\n", "root");
    let lib_head = git(&lib, &["rev-parse", "HEAD"]);
    std::fs::write(
        parent.join(".gitmodules"),
        format!(
            "[submodule \"a/b\"]\n\tpath = y\n\turl = {0}\n[submodule \"a\"]\n\tpath = x\n\turl = {0}\n",
            root(&lib)
        ),
    )
    .unwrap();
    for path in ["x", "y"] {
        git(
            &parent,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{lib_head},{path}"),
            ],
        );
    }
    git(&parent, &["add", ".gitmodules"]);
    git(&parent, &["commit", "-qm", "two submodules"]);
    // Only `a/b` (at y) is checked out: its clone goes to `.git/modules/a/b`.
    git(&parent, &["submodule", "update", "--init", "-q", "--", "y"]);
    // The clone of `a/b`, with a commit only it has.
    let y = parent.join("y");
    configure(&y);
    let only_here = commit_file(&y, "f.txt", "mine\n", "only in the clone of a/b");
    assert!(parent.join(".git/modules/a/b/HEAD").is_file());

    let offered = submodule_clone_dir(root(&parent), "a");
    eprintln!("clone of 'a': {offered:?}");
    let deleted = delete_submodule(root(&parent), "x", "a", true);
    eprintln!("delete: {deleted:?}");
    assert!(
        parent.join(".git/modules/a/b/HEAD").is_file(),
        "the clone of submodule 'a/b' was deleted with 'a', and commit {only_here} with it"
    );
}

/// One submodule that can't be read (its `.git` file leads to a clone that is gone) makes the
/// whole check fail, and the push then goes on unchecked (`before_push` takes an error as "no
/// check"): the other submodule's commit, on no remote, is never named. git's
/// `--recurse-submodules=check` passes the unreadable one and still refuses for the other.
#[test]
fn a_submodule_that_cant_be_read_does_not_stop_the_check_of_the_others() {
    let area = TestArea::new("broken_one");
    let (lib_remote, _parent_remote, parent) = pushed_parent(&area);
    git(
        &parent,
        &["submodule", "add", "-q", root(&lib_remote), "deps/other"],
    );
    git(&parent, &["commit", "-qm", "other"]);
    git(&parent, &["push", "-q"]);
    // A commit of deps/lib recorded and pushed nowhere.
    let sub = parent.join("deps/lib");
    configure(&sub);
    let commit = commit_file(&sub, "lib.txt", "v2\n", "v2");
    git(&parent, &["add", "deps/lib"]);
    git(&parent, &["commit", "-qm", "lib v2"]);
    // deps/other moved too (a commit its remote has), and its clone then lost.
    let other = parent.join("deps/other");
    configure(&other);
    git(&other, &["commit", "-q", "--allow-empty", "-m", "o2"]);
    git(&other, &["push", "-q", "origin", "HEAD:refs/heads/o2"]);
    git(&parent, &["add", "deps/other"]);
    git(&parent, &["commit", "-qm", "other moved"]);
    std::fs::remove_dir_all(parent.join(".git/modules/deps/other")).unwrap();

    assert!(git_check_refuses(&parent, &[]), "git refuses for deps/lib");
    let found = unpushed_submodules(root(&parent), None, None);
    eprintln!("check: {found:?}");
    let found = found.expect("the check fails as a whole: the push goes on unchecked");
    assert!(
        found.iter().any(|s| s.path == "deps/lib" && s.commits == [commit.clone()]),
        "{found:?}"
    );
}

/// The settings of a submodule are kept while another worktree has it checked out, looked for at
/// the same path only: a branch that moved it (*Move Submodule* keeps its name) and is checked out
/// in a linked worktree deletes it there, not checked out, and takes the settings of the main
/// checkout's submodule, at its old path, out of the shared `.git/config`.
#[test]
fn deleting_a_moved_submodule_in_a_worktree_keeps_the_main_checkouts_settings() {
    let area = TestArea::new("moved_worktree");
    let (_lib, _parent_remote, parent) = pushed_parent(&area);
    git(&parent, &["checkout", "-q", "-b", "feature"]);
    std::fs::create_dir_all(parent.join("third")).unwrap();
    git(&parent, &["mv", "deps/lib", "third/lib"]);
    git(&parent, &["commit", "-qm", "moved"]);
    git(&parent, &["checkout", "-q", "main"]);
    // The folder the checkout leaves at the path of the branch it left.
    if parent.join("third").exists() {
        std::fs::remove_dir_all(parent.join("third")).unwrap();
    }
    git(&parent, &["submodule", "update", "-q"]);
    assert!(parent.join("deps/lib/.git").exists());
    assert_eq!(git(&parent, &["status", "--porcelain"]), "");
    let wt = area.0.join("wt");
    git(&parent, &["worktree", "add", "-q", root(&wt), "feature"]);
    let url_before = git(&parent, &["config", "--get", "submodule.deps/lib.url"]);

    delete_submodule(root(&wt), "third/lib", "deps/lib", false).expect("delete");

    let url_after = run(&parent, &["config", "--get", "submodule.deps/lib.url"]);
    assert_eq!(
        String::from_utf8_lossy(&url_after.stdout).trim(),
        url_before,
        "the main checkout's submodule lost its settings: {}",
        git(&parent, &["submodule", "status"])
    );
}

