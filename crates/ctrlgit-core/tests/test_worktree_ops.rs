//! Adding linked worktrees as `git worktree add` does: from a reference, with or without a new
//! branch. The submodules of a new worktree: `worktree_submodules.rs`.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::worktree_add;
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

#[test]
fn a_worktree_checks_out_a_branch_a_new_branch_or_a_detached_tag() {
    let area = TestArea::new("refs");
    let repo = area.repo("app");
    let base = commit(&repo, "a.txt", "base");
    git(&repo, &["tag", "v1"]);
    git(&repo, &["branch", "topic"]);
    let tip = commit(&repo, "b.txt", "tip");
    let trees = area.0.join("app.worktrees");

    // A new branch from a reference: it starts there and is checked out.
    let feature = trees.join("feature-login");
    worktree_add(s(&repo), s(&feature), "v1", Some("feature/login"))
        .expect("new branch from a tag");
    assert_eq!(
        git(&feature, &["symbolic-ref", "HEAD"]),
        "refs/heads/feature/login"
    );
    assert_eq!(git(&feature, &["rev-parse", "HEAD"]), base);

    // An existing local branch: checked out as itself.
    let topic = trees.join("topic");
    worktree_add(s(&repo), s(&topic), "topic", None).expect("existing branch");
    assert_eq!(git(&topic, &["symbolic-ref", "HEAD"]), "refs/heads/topic");

    // A tag without a new branch: detached at its commit.
    let tag = trees.join("v1");
    worktree_add(s(&repo), s(&tag), "v1", None).expect("tag");
    assert!(
        common::git()
            .args(["symbolic-ref", "-q", "HEAD"])
            .current_dir(&tag)
            .status()
            .unwrap()
            .code()
            == Some(1)
    );
    assert_eq!(git(&tag, &["rev-parse", "HEAD"]), base);

    // No reference: HEAD, here with a new branch.
    let from_head = trees.join("from-head");
    worktree_add(s(&repo), s(&from_head), "", Some("from-head")).expect("from HEAD");
    assert_eq!(git(&from_head, &["rev-parse", "HEAD"]), tip);

    // The branch checked out here can't be checked out twice: git refuses, nothing is created.
    let twice = trees.join("main");
    let error = worktree_add(s(&repo), s(&twice), "main", None)
        .expect_err("main is checked out here")
        .to_string();
    assert!(error.contains("already"), "{error}");
    assert!(!twice.join(".git").exists());
    assert!(
        worktree_add(s(&repo), "  ", "main", Some("x")).is_err(),
        "a folder is required"
    );
}

#[test]
fn a_new_branch_from_a_remote_branch_tracks_it() {
    let area = TestArea::new("remote");
    let origin = area.repo("origin");
    let tip = commit(&origin, "a.txt", "remote");
    let repo = area.0.join("clone");
    git(&area.0, &["clone", "-q", s(&origin), s(&repo)]);
    let worktree = area.0.join("clone.worktrees").join("review");
    worktree_add(s(&repo), s(&worktree), "origin/main", Some("review"))
        .expect("from a remote branch");
    assert_eq!(
        git(
            &worktree,
            &["rev-parse", "--abbrev-ref", "review@{upstream}"]
        ),
        "origin/main"
    );
    assert_eq!(git(&worktree, &["rev-parse", "HEAD"]), tip);
}

#[test]
fn a_new_worktree_gets_the_files_and_folders_named_in_settings() {
    let base = std::env::temp_dir().join(format!("ctrlgit_bring_files_{}", std::process::id()));
    let (main, new) = (base.join("main"), base.join("new"));
    std::fs::create_dir_all(main.join("config")).unwrap();
    std::fs::create_dir_all(main.join("node_modules/pkg")).unwrap();
    std::fs::create_dir_all(new.join("config")).unwrap();
    std::fs::write(main.join(".env"), "SECRET=1\n").unwrap();
    std::fs::write(main.join("config/local.json"), "{}").unwrap();
    std::fs::write(new.join("config/local.json"), "kept").unwrap();
    std::fs::write(main.join("node_modules/pkg/index.js"), "x").unwrap();
    let (m, n) = (
        main.to_string_lossy().into_owned(),
        new.to_string_lossy().into_owned(),
    );

    let copy = vec![
        ".env".to_string(),
        "config/local.json".to_string(),
        "missing.txt".to_string(),
    ];
    let link: Vec<String> = if cfg!(unix) {
        vec!["node_modules/".to_string()]
    } else {
        Vec::new()
    };
    let said =
        ctrlgit_core::ops::worktree_bring_files(&m, &n, &copy, &link).expect("bring the files");

    assert_eq!(
        std::fs::read_to_string(new.join(".env")).unwrap(),
        "SECRET=1\n"
    );
    assert_eq!(
        std::fs::read_to_string(new.join("config/local.json")).unwrap(),
        "kept",
        "never overwritten"
    );
    assert!(said.contains("copied .env"), "{said}");
    if cfg!(unix) {
        assert!(
            new.join("node_modules")
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(new.join("node_modules/pkg/index.js").is_file());
        assert!(said.contains("linked node_modules"), "{said}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[cfg(unix)]
#[test]
fn links_inside_a_copied_folder_are_copied_as_links() {
    // `cfg/up -> ..` was followed: the main worktree was copied into itself 40 levels deep
    // before the system said "Too many levels of symbolic links" (docs/reviews/CODE_REVIEW_2026-11.md,
    // 4.10).
    let base = std::env::temp_dir().join(format!("ctrlgit_copy_links_{}", std::process::id()));
    let (main, new) = (base.join("main"), base.join("new"));
    std::fs::create_dir_all(main.join("cfg")).unwrap();
    std::fs::create_dir_all(&new).unwrap();
    std::fs::write(main.join("cfg/a.txt"), "a\n").unwrap();
    std::os::unix::fs::symlink("..", main.join("cfg/up")).unwrap();
    std::os::unix::fs::symlink("a.txt", main.join("cfg/alias.txt")).unwrap();
    let (m, n) = (
        main.to_string_lossy().into_owned(),
        new.to_string_lossy().into_owned(),
    );

    let said = ctrlgit_core::ops::worktree_bring_files(&m, &n, &["cfg".to_string()], &[])
        .expect("bring the folder");
    assert!(said.contains("copied cfg"), "{said}");
    assert_eq!(
        std::fs::read_link(new.join("cfg/up")).unwrap(),
        Path::new("..")
    );
    assert_eq!(
        std::fs::read_link(new.join("cfg/alias.txt")).unwrap(),
        Path::new("a.txt")
    );
    assert_eq!(
        std::fs::read_to_string(new.join("cfg/a.txt")).unwrap(),
        "a\n"
    );
    assert_eq!(std::fs::read_dir(new.join("cfg")).unwrap().count(), 3);
    let _ = std::fs::remove_dir_all(&base);
}

/// A worktree with no branch goes to another commit in a terminal: no reference moves, and its name
/// stayed beside the commit it left until F5. The refresh looks at the `HEAD` of the others, and
/// reads their list alone: never the history, at each step of a rebase over there.
#[test]
fn worktree_graph_badge__a_worktree_that_moves_is_seen_without_reading_the_history() {
    use ctrlgit_core::repo::{
        RefreshOutcome, history_commits_walked_on_this_thread, refresh_repo_state,
    };
    let area = TestArea::new("moves");
    let repo = area.repo("repo");
    let first = commit(&repo, "a.txt", "first");
    let second = commit(&repo, "a.txt", "second");
    let other = area.0.join("other");
    git(
        &repo,
        &["worktree", "add", "-q", "--detach", s(&other), &second],
    );
    let config = ctrlgit_core::config::CtrlGitConfig::default();
    let read =
        |cursor| refresh_repo_state(s(&repo), 50, None, None, &config, cursor).expect("read");
    let (RefreshOutcome::Full(mut state), cursor) = read(None) else {
        panic!("the first read is of everything");
    };
    let at = |state: &ctrlgit_core::RepoState| -> Vec<String> {
        let others = state.worktrees.iter().filter(|tree| !tree.current);
        others.map(|tree| tree.hash.clone()).collect()
    };
    assert_eq!(at(&state), [second.as_str()]);
    assert!(matches!(read(Some(&cursor)).0, RefreshOutcome::Unchanged));

    git(&other, &["checkout", "-q", "--detach", &first]);
    let walked = history_commits_walked_on_this_thread();
    let (moved, cursor) = read(Some(&cursor));
    let RefreshOutcome::Working(moved) = moved else {
        panic!("the names alone: {moved:?}");
    };
    assert_eq!(history_commits_walked_on_this_thread(), walked);
    state.apply_working(moved);
    assert_eq!(at(&state), [first.as_str()]);
    assert!(matches!(read(Some(&cursor)).0, RefreshOutcome::Unchanged));

    // One that comes with no branch, and one that goes.
    let third = area.0.join("third");
    git(
        &repo,
        &["worktree", "add", "-q", "--detach", s(&third), &second],
    );
    let (RefreshOutcome::Working(more), cursor) = read(Some(&cursor)) else {
        panic!("a worktree came");
    };
    state.apply_working(more);
    assert_eq!(at(&state).len(), 2);
    git(&repo, &["worktree", "remove", s(&other)]);
    let (RefreshOutcome::Working(less), _) = read(Some(&cursor)) else {
        panic!("a worktree went");
    };
    state.apply_working(less);
    assert_eq!(at(&state), [second.as_str()]);
}

/// git moves the `HEAD` of a worktree before it is done with it: the lock of one being made and the
/// folder of a rebase whose hook still runs go after. Read in between, they stayed shown.
#[test]
fn worktree_list__a_lock_and_an_operation_that_end_are_seen_to_end() {
    use ctrlgit_core::repo::{RefreshCursor, RefreshOutcome, refresh_repo_state};
    let area = TestArea::new("ends");
    let repo = area.repo("repo");
    commit(&repo, "a.txt", "first");
    let other = area.0.join("other");
    git(&repo, &["worktree", "add", "-q", "--detach", s(&other)]);
    let folder = repo.join(".git/worktrees/other");
    let config = ctrlgit_core::config::CtrlGitConfig::default();
    // From the main one, where the other is the linked one, and the other way round.
    for (shown, git_dir) in [(&repo, &folder), (&other, &repo.join(".git"))] {
        let read = |cursor: Option<&RefreshCursor>| {
            refresh_repo_state(s(shown), 50, None, None, &config, cursor).expect("read")
        };
        let (RefreshOutcome::Full(mut state), mut cursor) = read(None) else {
            panic!("the first read is of everything");
        };
        let mut then = |what: &str| -> (Option<String>, Option<String>) {
            let (outcome, next) = read(Some(&cursor));
            cursor = next;
            let RefreshOutcome::Working(seen) = outcome else {
                panic!("{what} is not seen: {outcome:?}");
            };
            state.apply_working(seen);
            let tree = state.worktrees.iter().find(|tree| !tree.current);
            let tree = tree.expect("the other one");
            (tree.locked.clone(), tree.operation.clone())
        };
        if git_dir == &folder {
            fs::write(git_dir.join("locked"), "initializing").expect("write");
            assert_eq!(then("a lock").0.as_deref(), Some("initializing"));
            fs::remove_file(git_dir.join("locked")).expect("remove");
            assert_eq!(then("the end of a lock").0, None);
        }
        fs::create_dir(git_dir.join("rebase-merge")).expect("create");
        fs::write(git_dir.join("rebase-merge/head-name"), "detached HEAD").expect("write");
        assert_eq!(then("a rebase").1.as_deref(), Some("rebase"));
        fs::remove_dir_all(git_dir.join("rebase-merge")).expect("remove");
        assert_eq!(then("the end of a rebase").1, None);
        let head = git(shown, &["rev-parse", "HEAD"]);
        fs::write(git_dir.join("MERGE_HEAD"), format!("{head}\n")).expect("write");
        assert_eq!(then("a merge").1.as_deref(), Some("merge"));
        fs::remove_file(git_dir.join("MERGE_HEAD")).expect("remove");
        assert_eq!(then("the end of a merge").1, None);
    }
}

/// The branches in files and in a reftable, where `HEAD` is a file that never changes: what another
/// worktree does is seen at each step, up to the end of a cherry-pick left with `--quit`.
#[test]
fn worktree_list__what_another_worktree_does_is_seen_at_each_step() {
    use ctrlgit_core::repo::{RefreshCursor, RefreshOutcome, refresh_repo_state};
    let config = ctrlgit_core::config::CtrlGitConfig::default();
    for reftable in [false, true] {
        let area = TestArea::new(if reftable { "in-tables" } else { "in-files" });
        let repo = area.0.join("repo");
        fs::create_dir_all(&repo).expect("create");
        let mut init = common::git();
        init.current_dir(&repo).args(["init", "-q", "-b", "main"]);
        if reftable {
            init.arg("--ref-format=reftable");
        }
        if !init.output().expect("git").status.success() {
            assert!(reftable, "git init failed");
            eprintln!("this git has no reftable");
            continue;
        }
        git(&repo, &["config", "user.name", "Test"]);
        git(&repo, &["config", "user.email", "test@example.invalid"]);
        let [first, second, third] =
            ["one", "two", "three"].map(|text| commit(&repo, "a.txt", text));
        let other = area.0.join("other");
        git(
            &repo,
            &["worktree", "add", "-q", "--detach", s(&other), &first],
        );
        let read = |cursor: Option<&RefreshCursor>| {
            refresh_repo_state(s(&repo), 50, None, None, &config, cursor).expect("read")
        };
        let (RefreshOutcome::Full(mut state), mut cursor) = read(None) else {
            panic!("the first read is of everything");
        };
        let mut seen_as = |operation: Option<&str>, what: &str| {
            let (seen, next) = read(Some(&cursor));
            cursor = next;
            match seen {
                RefreshOutcome::Working(seen) => state.apply_working(seen),
                RefreshOutcome::Full(read) => state = read,
                _ => {}
            }
            let tree = state.worktrees.iter().find(|tree| !tree.current);
            let tree = tree.expect("the other one");
            let what = format!("{what}, reftable {reftable}");
            assert_eq!(tree.hash, git(&other, &["rev-parse", "HEAD"]), "{what}");
            assert_eq!(tree.operation.as_deref(), operation, "{what}");
        };
        git(&other, &["checkout", "-q", "--detach", &second]);
        seen_as(None, "moved");
        git(&other, &["checkout", "-q", "--detach", &first]);
        seen_as(None, "moved back");
        let mut picks = common::git();
        picks.current_dir(&other);
        picks.args(["cherry-pick", &third, &second]);
        assert!(!picks.output().expect("git").status.success(), "a conflict");
        seen_as(Some("cherry-pick"), "stopped");
        fs::write(other.join("a.txt"), "mine\n").expect("write");
        git(&other, &["commit", "-qam", "settled"]);
        seen_as(Some("cherry-pick"), "settled, with one to go");
        git(&other, &["cherry-pick", "--quit"]);
        seen_as(None, "left");
    }
}

/// What a rebase over there holds, and why a worktree is locked, are in files that change with no
/// other: a branch taken out of `--update-refs`, a rebase that names its branch late, another reason.
#[test]
fn worktree_list__what_it_holds_and_why_it_is_locked_are_followed() {
    use ctrlgit_core::repo::{RefreshCursor, RefreshOutcome, refresh_repo_state};
    let area = TestArea::new("holds");
    let repo = area.repo("repo");
    let first = commit(&repo, "a.txt", "first");
    let other = area.0.join("other");
    git(&repo, &["worktree", "add", "-q", "--detach", s(&other)]);
    let folder = repo.join(".git/worktrees/other");
    let config = ctrlgit_core::config::CtrlGitConfig::default();
    let read = |cursor: Option<&RefreshCursor>| {
        refresh_repo_state(s(&repo), 50, None, None, &config, cursor).expect("read")
    };
    let (RefreshOutcome::Full(mut state), mut cursor) = read(None) else {
        panic!("the first read is of everything");
    };
    let mut then = |file: &str, text: &str| -> (Option<String>, Vec<String>) {
        let file = folder.join(file);
        fs::create_dir_all(file.parent().expect("a folder")).expect("create");
        fs::write(file, text).expect("write");
        let (outcome, next) = read(Some(&cursor));
        cursor = next;
        if let RefreshOutcome::Working(seen) = outcome {
            state.apply_working(seen);
        }
        let tree = state.worktrees.iter().find(|tree| !tree.current);
        let tree = tree.expect("the other one");
        let held = tree.held_branches.iter().map(|held| held.name.clone());
        (tree.locked.clone(), held.collect())
    };
    assert_eq!(
        then("locked", "a disk away").0.as_deref(),
        Some("a disk away")
    );
    assert_eq!(then("locked", "lent").0.as_deref(), Some("lent"));
    then("rebase-apply/rebasing", "");
    assert_eq!(
        then("rebase-apply/head-name", "refs/heads/late\n").1,
        ["late"]
    );
    fs::remove_dir_all(folder.join("rebase-apply")).expect("remove");
    then("rebase-merge/head-name", "detached HEAD\n");
    let moved = format!("refs/heads/topic\n{first}\n{first}\n");
    assert_eq!(then("rebase-merge/update-refs", &moved).1, ["topic"]);
    assert!(then("rebase-merge/update-refs", "").1.is_empty());
}
