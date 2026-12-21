#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod common;

use ctrlgit_core::ops::{
    PickedStash, apply_picked_stash, branch_from_picked_stash, drop_picked_stash, stash_apply_file,
    stash_pop, stash_push,
};
use ctrlgit_core::types::FileChange;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestRepo(PathBuf);

impl TestRepo {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_stash_ops_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove temporary repository");
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn initialized_repo() -> TestRepo {
    let repo = TestRepo::new();
    git(repo.path(), &["init", "-q"]);
    git(repo.path(), &["config", "user.name", "CtrlGit Test"]);
    git(
        repo.path(),
        &["config", "user.email", "ctrlgit@example.invalid"],
    );
    git(repo.path(), &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.path().join("tracked.txt"), "base\n").expect("write tracked file");
    git(repo.path(), &["add", "tracked.txt"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    repo
}

#[test]
fn stash_push_stashes_tracked_and_untracked_changes() {
    let repo = initialized_repo();
    std::fs::write(repo.path().join("tracked.txt"), "changed\n").expect("modify tracked file");
    std::fs::write(repo.path().join("untracked.txt"), "scratch\n").expect("write untracked file");

    stash_push(
        repo.path().to_str().expect("UTF-8 temp path"),
        None,
        false,
        Some("test stash"),
    )
    .expect("stash changes");

    assert!(
        git(repo.path(), &["status", "--porcelain"])
            .trim()
            .is_empty()
    );
    assert!(git(repo.path(), &["stash", "list"]).contains("test stash"));

    stash_pop(repo.path().to_str().expect("UTF-8 temp path"), "stash@{0}").expect("restore stash");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("tracked.txt")).expect("read tracked file"),
        "changed\n"
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("untracked.txt")).expect("read untracked file"),
        "scratch\n"
    );
}

#[test]
fn stash_push_reports_success_without_creating_a_stash() {
    let repo = initialized_repo();

    let error = stash_push(
        repo.path().to_str().expect("UTF-8 temp path"),
        None,
        false,
        Some("empty stash"),
    )
    .expect_err("a no-op stash must not report success");

    assert!(error.to_string().contains("did not create a stash"));
}

fn change(status: &str, path: &str) -> FileChange {
    FileChange {
        status: status.into(),
        path: path.into(),
        old_path: None,
    }
}

/// A stash of a modified, an added and an untracked file, the working tree clean again.
fn repo_with_stash() -> (TestRepo, String) {
    let repo = initialized_repo();
    std::fs::write(repo.path().join("other.txt"), "other base\n").expect("write other file");
    git(repo.path(), &["add", "other.txt"]);
    git(repo.path(), &["commit", "-qm", "other"]);
    std::fs::write(repo.path().join("tracked.txt"), "stashed\n").expect("modify tracked file");
    std::fs::write(repo.path().join("other.txt"), "other stashed\n").expect("modify other file");
    std::fs::write(repo.path().join("added.txt"), "added\n").expect("write added file");
    git(repo.path(), &["add", "added.txt"]);
    std::fs::write(repo.path().join("[u].txt"), "untracked\n").expect("write untracked file");
    git(repo.path(), &["stash", "push", "-u", "-q", "-m", "work"]);
    let stash = git(repo.path(), &["rev-parse", "stash@{0}"])
        .trim()
        .to_string();
    (repo, stash)
}

#[test]
fn stash_apply_file_brings_back_one_file_and_keeps_the_stash() {
    let (repo, stash) = repo_with_stash();
    let root = repo.path().to_str().expect("UTF-8 temp path");

    let conflicts =
        stash_apply_file(root, &stash, &change("M", "tracked.txt"), false).expect("apply one file");

    assert!(!conflicts);
    assert_eq!(
        std::fs::read_to_string(repo.path().join("tracked.txt")).unwrap(),
        "stashed\n"
    );
    // Only that file, left unstaged as `git stash apply` leaves it.
    assert_eq!(
        git(repo.path(), &["status", "--porcelain"]),
        " M tracked.txt\n"
    );
    assert_eq!(git(repo.path(), &["rev-parse", "stash@{0}"]).trim(), stash);
    assert_eq!(git(repo.path(), &["stash", "list"]).lines().count(), 1);
}

#[test]
fn stash_apply_file_refuses_local_changes_in_the_way() {
    let (repo, stash) = repo_with_stash();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    std::fs::write(repo.path().join("tracked.txt"), "base\nlocal\n").expect("change tracked file");

    let conflicts = stash_apply_file(root, &stash, &change("M", "tracked.txt"), false);

    // The stash replaces a line the local change kept: no three-way merge over local changes.
    let error = conflicts.expect_err("a change on the same lines does not apply");
    assert!(error.to_string().contains("tracked.txt"), "{error}");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("tracked.txt")).unwrap(),
        "base\nlocal\n"
    );
}

#[test]
fn stash_apply_file_leaves_a_conflict_against_a_newer_commit() {
    let (repo, stash) = repo_with_stash();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    std::fs::write(repo.path().join("tracked.txt"), "committed\n").expect("change tracked file");
    git(repo.path(), &["commit", "-qam", "newer"]);

    let conflicts = stash_apply_file(root, &stash, &change("M", "tracked.txt"), false)
        .expect("merge in three ways");

    assert!(conflicts);
    assert!(git(repo.path(), &["status", "--porcelain"]).contains("UU tracked.txt"));
    let content = std::fs::read_to_string(repo.path().join("tracked.txt")).unwrap();
    assert!(
        content.contains("committed") && content.contains("stashed"),
        "{content}"
    );
    assert_eq!(git(repo.path(), &["stash", "list"]).lines().count(), 1);
}

#[test]
fn stash_apply_file_restores_added_and_untracked_files() {
    let (repo, stash) = repo_with_stash();
    let root = repo.path().to_str().expect("UTF-8 temp path");

    stash_apply_file(root, &stash, &change("A", "added.txt"), false).expect("apply added file");
    // A name with glob characters names that file only.
    stash_apply_file(root, &stash, &change("A", "[u].txt"), true).expect("apply untracked file");

    let status = git(repo.path(), &["status", "--porcelain"]);
    assert!(status.contains("A  added.txt"), "{status}");
    assert!(
        status.contains("?? \"[u].txt\"") || status.contains("?? [u].txt"),
        "{status}"
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("[u].txt")).unwrap(),
        "untracked\n"
    );
    assert!(
        !status.contains("tracked.txt\n") && !status.contains("other.txt"),
        "{status}"
    );

    // Already there: git refuses to overwrite it.
    assert!(stash_apply_file(root, &stash, &change("A", "[u].txt"), true).is_err());
}

#[test]
fn solo_mode_shows_the_stashes_made_on_its_history() {
    use ctrlgit_core::config::CtrlGitConfig;
    use ctrlgit_core::repo::assemble_repo_state;
    use ctrlgit_core::types::Scope;

    let repo = initialized_repo();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    git(repo.path(), &["checkout", "-qb", "topic"]);
    std::fs::write(repo.path().join("tracked.txt"), "on topic\n").expect("modify tracked file");
    git(repo.path(), &["stash", "push", "-qm", "on topic"]);
    let on_topic = git(repo.path(), &["rev-parse", "stash@{0}"])
        .trim()
        .to_string();
    git(
        repo.path(),
        &["commit", "-q", "--allow-empty", "-m", "topic work"],
    );
    git(repo.path(), &["checkout", "-q", "-"]);
    git(
        repo.path(),
        &["commit", "-q", "--allow-empty", "-m", "main work"],
    );
    std::fs::write(repo.path().join("tracked.txt"), "on main\n").expect("modify tracked file");
    git(repo.path(), &["stash", "push", "-qm", "on main"]);
    let on_main = git(repo.path(), &["rev-parse", "stash@{0}"])
        .trim()
        .to_string();

    let scope = Scope::Refs {
        refs: vec!["refs/heads/topic".into()],
    };
    let state = assemble_repo_state(root, 50, None, Some(&scope), &CtrlGitConfig::default())
        .expect("assemble solo graph");
    let hashes: Vec<&str> = state.rows.iter().map(|row| row.hash.as_str()).collect();
    assert!(
        hashes.contains(&on_topic.as_str()),
        "stash on the soloed history: {hashes:?}"
    );
    assert!(
        !hashes.contains(&on_main.as_str()),
        "stash on another branch only"
    );
    assert_eq!(
        hashes.len(),
        3,
        "base, topic work, its stash; not main work: {hashes:?}"
    );
}

/// `tracked.txt` is "base" then "v2" plus four lines on the checked-out branch; `old` points
/// at "base".
fn repo_with_an_older_commit() -> TestRepo {
    let repo = initialized_repo();
    git(repo.path(), &["branch", "old"]);
    std::fs::write(repo.path().join("tracked.txt"), "v2\n1\n2\n3\n4\n").expect("write v2");
    git(repo.path(), &["commit", "-qam", "v2"]);
    repo
}

#[test]
fn a_checkout_refused_for_uncommitted_changes_carries_them_through_a_stash() {
    use ctrlgit_core::ops::{
        checkout_with_autostash, create_branch, is_checkout_blocked_by_changes,
    };
    let repo = repo_with_an_older_commit();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    // `old` changes the first line, the local change is on the last one.
    git(repo.path(), &["checkout", "-q", "old"]);
    std::fs::write(repo.path().join("tracked.txt"), "base\n1\n2\n3\n4\n")
        .expect("write lines on old");
    git(repo.path(), &["commit", "-qam", "lines on old"]);
    git(repo.path(), &["checkout", "-q", "-"]);
    std::fs::write(repo.path().join("staged.txt"), "staged\n").expect("write staged file");
    git(repo.path(), &["add", "staged.txt"]);
    std::fs::write(repo.path().join("other.txt"), "untracked\n").expect("write untracked file");
    std::fs::write(repo.path().join("tracked.txt"), "v2\n1\n2\n3\nmine\n")
        .expect("edit tracked file");

    let refused = create_branch(root, "topic", "old", true).expect_err("git refuses");
    assert!(
        is_checkout_blocked_by_changes(&refused.to_string()),
        "{refused}"
    );

    let ((), note) =
        checkout_with_autostash(root, "topic", || create_branch(root, "topic", "old", true))
            .expect("created through a stash");
    let note = note.expect("a note");
    assert!(note.contains("stashed and applied again"), "{note}");
    assert_eq!(
        git(repo.path(), &["branch", "--show-current"]).trim(),
        "topic"
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("tracked.txt")).unwrap(),
        "base\n1\n2\n3\nmine\n"
    );
    let status = git(repo.path(), &["status", "--porcelain"]);
    assert!(
        status.contains("A  staged.txt"),
        "staged stays staged: {status}"
    );
    assert!(status.contains("?? other.txt"), "{status}");
    assert!(
        git(repo.path(), &["stash", "list"]).is_empty(),
        "the stash was applied and dropped"
    );
}

#[test]
fn an_autostash_that_conflicts_with_the_branch_is_left_in_conflict_and_kept() {
    use ctrlgit_core::ops::{checkout, checkout_with_autostash};
    let repo = repo_with_an_older_commit();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    std::fs::write(repo.path().join("tracked.txt"), "mine\n1\n2\n3\n4\n")
        .expect("edit tracked file");

    let (_, note) =
        checkout_with_autostash(root, "old", || checkout(root, "old")).expect("checked out");
    let note = note.expect("a note");
    assert!(note.contains("conflict"), "{note}");
    assert_eq!(
        git(repo.path(), &["branch", "--show-current"]).trim(),
        "old"
    );
    assert!(git(repo.path(), &["status", "--porcelain"]).contains("UU tracked.txt"));
    assert!(
        git(repo.path(), &["stash", "list"])
            .contains("CtrlGit autostash before checking out 'old'")
    );
}

/// Code review 2026-11-25, phase 6, left open: the stash a checkout with autostash keeps is
/// named with the id git gave it, never only by its message, which an older stash can share
/// (and a second autostash of *Finish Checking Out*): the name finds that stash and no other.
#[test]
fn an_autostash_kept_is_named_by_its_id_beside_one_with_the_same_message() {
    use ctrlgit_core::ops::{AutostashName, autostash_id, checkout, checkout_with_autostash};
    let repo = repo_with_an_older_commit();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    let message = "CtrlGit autostash before checking out 'old'";
    std::fs::write(repo.path().join("older.txt"), "older\n").expect("write older.txt");
    git(
        repo.path(),
        &[
            "stash",
            "push",
            "-q",
            "-u",
            "-m",
            message,
            "--",
            "older.txt",
        ],
    );
    std::fs::write(repo.path().join("tracked.txt"), "mine\n1\n2\n3\n4\n")
        .expect("edit tracked file");

    let (_, note) =
        checkout_with_autostash(root, "old", || checkout(root, "old")).expect("checked out");
    let note = note.expect("a note");
    let short = git(repo.path(), &["rev-parse", "--short", "stash@{0}"])
        .trim()
        .to_string();
    assert!(
        note.contains(&format!("kept in the stash '{message}' ({short})")),
        "{note}"
    );
    let named = AutostashName::named_in(&note).expect("named");
    assert_eq!(
        named,
        AutostashName {
            message: message.to_string(),
            id: short,
        }
    );
    assert_eq!(
        autostash_id(root, &named).unwrap(),
        Some(
            git(repo.path(), &["rev-parse", "stash@{0}"])
                .trim()
                .to_string()
        )
    );
}

/// Counter-review of phase 6: the autostash gone from the list before it could be applied (a
/// `post-checkout` hook that drops stashes, here the checkout itself): said as gone, with
/// nothing applied, never "kept in the stash".
#[test]
fn an_autostash_dropped_during_the_checkout_is_said_gone() {
    use ctrlgit_core::ops::{checkout, checkout_with_autostash};
    let repo = repo_with_an_older_commit();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    std::fs::write(repo.path().join("tracked.txt"), "mine\n1\n2\n3\n4\n")
        .expect("edit tracked file");
    let runs = std::cell::Cell::new(0);
    let (_, note) = checkout_with_autostash(root, "old", || {
        runs.set(runs.get() + 1);
        let done = checkout(root, "old")?;
        git(repo.path(), &["stash", "drop", "-q"]);
        Ok(done)
    })
    .expect("checked out");
    assert_eq!(runs.get(), 2);
    let note = note.expect("a note");
    assert!(
        note.contains("which is no longer in the list of stashes: nothing was applied from it"),
        "{note}"
    );
    assert!(!note.contains("kept in the stash"), "{note}");
}

#[test]
fn an_autostash_never_pops_a_stash_of_the_user() {
    use ctrlgit_core::error::AppError;
    use ctrlgit_core::ops::checkout_with_autostash;
    let repo = repo_with_an_older_commit();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    std::fs::write(repo.path().join("tracked.txt"), "kept\n").expect("edit tracked file");
    git(repo.path(), &["stash", "push", "-qm", "mine"]);
    // A refusal with nothing to stash (here made up): the user's stash stays where it is.
    let refused = || -> Result<(), AppError> {
        Err(AppError::General(
            "Your local changes would be overwritten by checkout".into(),
        ))
    };
    checkout_with_autostash(root, "old", refused).expect_err("still refused");
    assert!(git(repo.path(), &["stash", "list"]).contains("mine"));
    assert_eq!(
        std::fs::read_to_string(repo.path().join("tracked.txt")).unwrap(),
        "v2\n1\n2\n3\n4\n"
    );
}

/// A repository whose stash (a change to `tracked.txt`, a file added, an untracked file) conflicts
/// with a commit made since, and a change of its own to `other.txt` the stash doesn't touch.
fn stash_that_conflicts() -> TestRepo {
    let repo = initialized_repo();
    let root = repo.path();
    std::fs::write(root.join("other.txt"), "other\n").expect("write other.txt");
    git(root, &["add", "other.txt"]);
    git(root, &["commit", "-qm", "other"]);
    std::fs::write(root.join("tracked.txt"), "stashed\n").expect("change tracked.txt");
    std::fs::write(root.join("added.txt"), "added\n").expect("write added.txt");
    git(root, &["add", "added.txt"]);
    std::fs::create_dir_all(root.join("new")).expect("create new/");
    std::fs::write(root.join("new/untracked.txt"), "u\n").expect("write untracked");
    git(root, &["stash", "push", "-q", "-u", "-m", "wip"]);
    std::fs::write(root.join("tracked.txt"), "committed since\n").expect("change tracked.txt");
    git(root, &["commit", "-qam", "since"]);
    std::fs::write(root.join("other.txt"), "my own change\n").expect("change other.txt");
    repo
}

fn status(root: &Path) -> String {
    git(root, &["status", "--porcelain"])
}

/// A stash applied in conflict is taken back by *Undo Stash Apply*: its files are as in HEAD
/// again (the one it added and its untracked one gone), the change it never touched stays, and
/// the stash is still in the list.
#[test]
fn a_stash_applied_in_conflict_is_undone_and_kept() {
    use ctrlgit_core::ops::{stash_applied_with, undo_stash_apply};
    for pop in [false, true] {
        let repo = stash_that_conflicts();
        let root = repo.path();
        let r = root.to_str().expect("UTF-8 temp path");
        let applied = if pop {
            stash_pop(r, "stash@{0}")
        } else {
            ctrlgit_core::ops::stash_apply(r, "stash@{0}")
        };
        assert!(applied.is_err(), "git stops on the conflict");
        assert!(status(root).contains("UU tracked.txt"), "{}", status(root));
        let record = stash_applied_with(r, &["tracked.txt".to_string()]).expect("remembered");
        assert!(record.subject.ends_with(": wip"), "{}", record.subject);
        assert!(
            ["tracked.txt", "added.txt", "new/untracked.txt"]
                .iter()
                .all(|path| record.paths.iter().any(|p| p == path)),
            "{:?}",
            record.paths
        );
        assert!(
            !record.paths.iter().any(|p| p == "other.txt"),
            "a change of its own is never the stash's: {:?}",
            record.paths
        );
        // Conflicts that are not this apply's are not offered.
        assert!(stash_applied_with(r, &["elsewhere.txt".to_string()]).is_none());

        assert_eq!(
            undo_stash_apply(r).expect("undone"),
            ctrlgit_core::ops::StashApplyUndone {
                subject: record.subject.clone(),
                kept: Vec::new(),
                untracked: Vec::new(),
            }
        );
        assert_eq!(status(root), " M other.txt\n", "pop: {pop}");
        assert_eq!(
            std::fs::read_to_string(root.join("tracked.txt")).unwrap(),
            "committed since\n"
        );
        assert!(!root.join("added.txt").exists());
        assert!(!root.join("new/untracked.txt").exists());
        assert_eq!(git(root, &["stash", "list"]).lines().count(), 1, "kept");
        assert!(stash_applied_with(r, &["tracked.txt".to_string()]).is_none());
        assert!(undo_stash_apply(r).is_err(), "nothing left to undo");
    }
}

/// Refused when what it would take back is no longer only the stash's: HEAD moved, or the stash
/// was dropped (undoing would lose its changes).
#[test]
fn undoing_a_stash_apply_is_refused_when_head_moved_or_the_stash_is_gone() {
    use ctrlgit_core::ops::undo_stash_apply;
    let repo = stash_that_conflicts();
    let root = repo.path();
    let r = root.to_str().expect("UTF-8 temp path");
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    git(root, &["stash", "drop", "-q"]);
    let error = undo_stash_apply(r).expect_err("dropped").to_string();
    assert!(error.contains("no longer in the stash list"), "{error}");
    assert!(status(root).contains("UU tracked.txt"), "nothing changed");

    let repo = stash_that_conflicts();
    let root = repo.path();
    let r = root.to_str().expect("UTF-8 temp path");
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    let tree = git(root, &["rev-parse", "HEAD^{tree}"]);
    let moved = git(
        root,
        &["commit-tree", tree.trim(), "-p", "HEAD", "-m", "moved"],
    );
    git(root, &["update-ref", "HEAD", moved.trim()]);
    let error = undo_stash_apply(r).expect_err("HEAD moved").to_string();
    assert!(error.contains("HEAD moved"), "{error}");
    assert!(status(root).contains("UU tracked.txt"), "nothing changed");
}

/// The changes put back after a checkout with autostash that conflict are remembered too.
#[test]
fn an_autostash_put_back_in_conflict_can_be_undone() {
    use ctrlgit_core::ops::{checkout, stash_applied_with, undo_stash_apply};
    let repo = initialized_repo();
    let root = repo.path();
    let r = root.to_str().expect("UTF-8 temp path");
    git(root, &["checkout", "-q", "-b", "other"]);
    std::fs::write(root.join("tracked.txt"), "other's\n").expect("change tracked.txt");
    git(root, &["commit", "-qam", "other's"]);
    git(root, &["checkout", "-q", "-"]);
    std::fs::write(root.join("tracked.txt"), "mine\n").expect("change tracked.txt");
    let (_, note) = ctrlgit_core::ops::checkout_with_autostash(r, "other", || checkout(r, "other"))
        .expect("checked out");
    assert!(status(root).contains("UU tracked.txt"), "{note:?}");
    assert!(stash_applied_with(r, &["tracked.txt".to_string()]).is_some());
    undo_stash_apply(r).expect("undone");
    assert_eq!(status(root), "");
    assert_eq!(
        std::fs::read_to_string(root.join("tracked.txt")).unwrap(),
        "other's\n"
    );
    assert_eq!(git(root, &["stash", "list"]).lines().count(), 1, "kept");
}

/// Never remembered when one of the stash's files already differed from HEAD before the apply:
/// putting it back as in HEAD would not be putting it back as it was. An untracked file of the
/// user's where the stash has one (git leaves it, `already exists, no checkout`), a file both
/// deleted that the user has untracked, a change staged in a file the stash changes.
#[test]
fn a_stash_apply_is_not_remembered_over_the_users_own_files() {
    use ctrlgit_core::ops::{stash_applied_with, stash_apply};
    let conflicted = ["tracked.txt".to_string()];
    // Its untracked file is there already, the user's.
    let repo = stash_that_conflicts();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    std::fs::create_dir_all(root.join("new")).unwrap();
    std::fs::write(root.join("new/untracked.txt"), "mine\n").unwrap();
    assert!(stash_apply(r, "stash@{0}").is_err());
    assert!(status(root).contains("UU tracked.txt"), "{}", status(root));
    assert!(stash_applied_with(r, &conflicted).is_none());
    assert_eq!(
        std::fs::read_to_string(root.join("new/untracked.txt")).unwrap(),
        "mine\n"
    );

    // A change staged in a file the stash changes.
    let repo = initialized_repo();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    std::fs::write(root.join("s.txt"), "s\n").unwrap();
    git(root, &["add", "s.txt"]);
    git(root, &["commit", "-qm", "s"]);
    std::fs::write(root.join("s.txt"), "s stashed\n").unwrap();
    std::fs::write(root.join("tracked.txt"), "stashed\n").unwrap();
    git(root, &["stash", "push", "-q", "-m", "wip"]);
    std::fs::write(root.join("tracked.txt"), "since\n").unwrap();
    git(root, &["commit", "-qam", "since"]);
    std::fs::write(root.join("s.txt"), "s\nstaged\n").unwrap();
    git(root, &["add", "s.txt"]);
    std::fs::write(root.join("s.txt"), "s\nstaged\n").unwrap();
    let _ = stash_apply(r, "stash@{0}");
    assert!(stash_applied_with(r, &conflicted).is_none());
}

/// A record left behind (CtrlGit closed while its conflicts were resolved in a terminal) does
/// not undo conflicts made since on the same file: the stash side of the conflict is not its.
#[test]
fn a_stash_apply_remembered_does_not_undo_conflicts_made_since() {
    use ctrlgit_core::ops::{stash_apply, undo_stash_apply};
    let repo = stash_that_conflicts();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    let record = root.join(".git/ctrlgit-stash-applied");
    assert!(stash_apply(r, "stash@{0}").is_err());
    let kept = std::fs::read(&record).expect("remembered");
    // Resolved and taken back in a terminal, CtrlGit not running: the record stays.
    git(root, &["checkout", "-q", "HEAD", "--", "tracked.txt"]);
    git(root, &["reset", "-q"]);
    git(root, &["clean", "-fdq", "--", "added.txt", "new"]);
    std::fs::write(&record, &kept).unwrap();
    // Another change to the same file, stashed on an older commit and applied in conflict from
    // the command line: HEAD is where it was.
    git(root, &["checkout", "-q", "--detach", "HEAD~1"]);
    std::fs::write(root.join("tracked.txt"), "another\n").unwrap();
    git(root, &["stash", "push", "-q", "-m", "another"]);
    git(root, &["checkout", "-q", "-"]);
    let out = common::git()
        .args(["stash", "apply", "stash@{0}"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(status(root).contains("tracked.txt"), "{}", status(root));
    let error = undo_stash_apply(r)
        .expect_err("not that apply's")
        .to_string();
    assert!(error.contains("no longer those"), "{error}");
    assert!(!record.exists(), "forgotten");
}

/// An ignored file of the user's where the stash has an untracked one: git keeps it, and the
/// apply is not remembered (undoing would delete it).
#[test]
fn a_stash_apply_over_an_ignored_file_of_the_users_is_not_remembered() {
    use ctrlgit_core::ops::{stash_applied_with, stash_apply};
    let repo = stash_that_conflicts();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    std::fs::write(root.join(".git/info/exclude"), "new/\n").unwrap();
    std::fs::create_dir_all(root.join("new")).unwrap();
    std::fs::write(root.join("new/untracked.txt"), "mine\n").unwrap();
    assert!(stash_apply(r, "stash@{0}").is_err());
    assert!(stash_applied_with(r, &["tracked.txt".to_string()]).is_none());
    assert_eq!(
        std::fs::read_to_string(root.join("new/untracked.txt")).unwrap(),
        "mine\n"
    );
}

/// The same stash applied again from the command line after a record was left behind, over a
/// file of the user's where the stash has an untracked one: the undo takes back the stash's
/// files and leaves the user's, which is not the stash's byte for byte.
#[test]
fn undoing_never_removes_a_file_that_is_not_the_stashs() {
    use ctrlgit_core::ops::{stash_apply, undo_stash_apply};
    let repo = stash_that_conflicts();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    let record = root.join(".git/ctrlgit-stash-applied");
    assert!(stash_apply(r, "stash@{0}").is_err());
    let kept = std::fs::read(&record).expect("remembered");
    // Taken back in a terminal, CtrlGit closed; a file of the user's where the stash has one.
    git(root, &["checkout", "-q", "HEAD", "--", "tracked.txt"]);
    git(root, &["reset", "-q"]);
    git(root, &["clean", "-fdq", "--", "added.txt", "new"]);
    std::fs::create_dir_all(root.join("new")).unwrap();
    std::fs::write(root.join("new/untracked.txt"), "mine\n").unwrap();
    std::fs::write(&record, &kept).unwrap();
    let out = common::git()
        .args(["stash", "apply", "stash@{0}"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(!out.status.success());
    let undone = undo_stash_apply(r).expect("the same conflicts");
    assert_eq!(undone.kept, ["new/untracked.txt"], "said kept");
    assert_eq!(
        std::fs::read_to_string(root.join("new/untracked.txt")).unwrap(),
        "mine\n",
        "the user's"
    );
    assert!(!root.join("added.txt").exists(), "the stash's");
}

/// git follows a rename the stash doesn't know (HEAD renamed the file it changes) and leaves the
/// new name in conflict: putting the stash's files back would leave that one, so the apply is
/// not remembered.
#[test]
fn a_stash_apply_in_conflict_on_a_renamed_file_is_not_remembered() {
    use ctrlgit_core::ops::{stash_applied_with, stash_apply};
    let repo = initialized_repo();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    let body: String = (1..=20).map(|n| format!("line {n}\n")).collect();
    std::fs::write(root.join("a.txt"), &body).unwrap();
    git(root, &["add", "a.txt"]);
    git(root, &["commit", "-qm", "a"]);
    std::fs::write(root.join("a.txt"), body.replace("line 10\n", "stashed\n")).unwrap();
    git(root, &["stash", "push", "-q", "-m", "wip"]);
    git(root, &["mv", "a.txt", "b.txt"]);
    std::fs::write(root.join("b.txt"), body.replace("line 10\n", "renamed\n")).unwrap();
    git(root, &["commit", "-qam", "renamed"]);
    assert!(stash_apply(r, "stash@{0}").is_err());
    assert!(status(root).contains("b.txt"), "{}", status(root));
    assert!(stash_applied_with(r, &["b.txt".to_string()]).is_none());
}

/// HEAD renamed a file the stash changes, and git merged the change into the new name without
/// a conflict (another file conflicts): putting the stash's files back would leave that one, so
/// the apply is not remembered.
#[test]
fn a_stash_apply_merged_into_a_renamed_file_is_not_remembered() {
    use ctrlgit_core::ops::{stash_applied_with, stash_apply};
    let repo = initialized_repo();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    let body: String = (1..=20).map(|n| format!("line {n}\n")).collect();
    std::fs::write(root.join("old.txt"), &body).unwrap();
    git(root, &["add", "old.txt"]);
    git(root, &["commit", "-qm", "old"]);
    std::fs::write(root.join("old.txt"), body.replace("line 10\n", "stashed\n")).unwrap();
    std::fs::write(root.join("tracked.txt"), "stashed\n").unwrap();
    git(root, &["stash", "push", "-q", "-m", "wip"]);
    git(root, &["mv", "old.txt", "renamed.txt"]);
    std::fs::write(root.join("tracked.txt"), "since\n").unwrap();
    git(root, &["commit", "-qam", "renamed"]);
    assert!(stash_apply(r, "stash@{0}").is_err());
    assert!(status(root).contains("UU tracked.txt"), "{}", status(root));
    assert!(status(root).contains("M  renamed.txt"), "{}", status(root));
    assert!(stash_applied_with(r, &["tracked.txt".to_string()]).is_none());
}

/// A stash that changes `a.txt` (applied cleanly) and `tracked.txt` (in conflict with a commit
/// made since), applied in conflict.
fn stash_applied_over_a_clean_file() -> TestRepo {
    let repo = initialized_repo();
    let root = repo.path();
    std::fs::write(root.join("a.txt"), "a\n").expect("write a.txt");
    git(root, &["add", "a.txt"]);
    git(root, &["commit", "-qm", "a"]);
    std::fs::write(root.join("a.txt"), "a from the stash\n").expect("change a.txt");
    std::fs::write(root.join("tracked.txt"), "stashed\n").expect("change tracked.txt");
    git(root, &["stash", "push", "-q", "-m", "wip"]);
    std::fs::write(root.join("tracked.txt"), "committed since\n").expect("change tracked.txt");
    git(root, &["commit", "-qam", "since"]);
    let r = root.to_str().expect("UTF-8 temp path");
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    assert!(status(root).contains("UU tracked.txt"), "{}", status(root));
    repo
}

/// The user goes on working on `a.txt`, which the stash brought cleanly, then takes the apply
/// back: that work is kept and named, the conflicted file goes back as in HEAD (review
/// 2026-11-25, A5: it was thrown away).
#[test]
fn undo_stash_apply_keeps_work_done_after_the_apply() {
    use ctrlgit_core::ops::undo_stash_apply;
    let repo = stash_applied_over_a_clean_file();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    std::fs::write(
        root.join("a.txt"),
        "a from the stash\nand an hour of my own work\n",
    )
    .unwrap();
    let undone = undo_stash_apply(r).expect("undone");
    assert_eq!(undone.kept, ["a.txt"]);
    assert_eq!(
        std::fs::read_to_string(root.join("a.txt")).unwrap(),
        "a from the stash\nand an hour of my own work\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("tracked.txt")).unwrap(),
        "committed since\n"
    );
    // What the apply staged of it stays staged: the user's state, untouched.
    assert_eq!(status(root), "MM a.txt\n");
    assert_eq!(git(root, &["stash", "list"]).lines().count(), 1, "kept");
}

/// Same, the user's work being staged; and a file of the stash deleted since the apply stays
/// deleted.
#[test]
fn undo_stash_apply_keeps_work_staged_after_the_apply() {
    use ctrlgit_core::ops::undo_stash_apply;
    let repo = stash_applied_over_a_clean_file();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    std::fs::write(root.join("a.txt"), "a from the stash\nstaged work\n").unwrap();
    git(root, &["add", "a.txt"]);
    let undone = undo_stash_apply(r).expect("undone");
    assert_eq!(undone.kept, ["a.txt"]);
    assert_eq!(
        git(root, &["show", ":a.txt"]),
        "a from the stash\nstaged work\n"
    );
    assert_eq!(status(root), "M  a.txt\n");
}

/// A file the apply left untouched since goes back, even when only its staging differs from
/// HEAD (the apply staged it): what the undo takes back is exactly what the apply did.
#[test]
fn undo_stash_apply_takes_back_the_files_untouched_since() {
    use ctrlgit_core::ops::undo_stash_apply;
    let repo = stash_applied_over_a_clean_file();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    let undone = undo_stash_apply(r).expect("undone");
    assert!(undone.kept.is_empty(), "{:?}", undone.kept);
    assert_eq!(status(root), "");
    assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "a\n");
}

/// When a file changed since the question would now go back (put back as the apply left it),
/// the undo the question showed is refused, with nothing changed.
#[test]
fn undo_stash_apply_asked_is_refused_when_more_would_go_than_was_said() {
    use ctrlgit_core::ops::{stash_apply_undo_plan, undo_stash_apply_asked};
    let repo = stash_applied_over_a_clean_file();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    std::fs::write(root.join("a.txt"), "mine\n").unwrap();
    let asked = stash_apply_undo_plan(r).expect("plan");
    assert_eq!(asked.restored, ["tracked.txt"]);
    assert!(asked.removed.is_empty(), "{:?}", asked.removed);
    assert_eq!(asked.kept, ["a.txt"]);
    std::fs::write(root.join("a.txt"), "a from the stash\n").unwrap();
    let error = undo_stash_apply_asked(r, &asked)
        .expect_err("a.txt would go")
        .to_string();
    assert!(error.contains("changed since you were asked"), "{error}");
    assert!(status(root).contains("UU tracked.txt"), "nothing changed");
    // Asked again, it goes.
    let asked = stash_apply_undo_plan(r).expect("plan");
    undo_stash_apply_asked(r, &asked).expect("undone");
    assert_eq!(status(root), "");
}

/// A record written by an earlier CtrlGit (no version, no states of the files applied) is not
/// read: its undo is not offered (decision of 2026-11-26).
#[test]
fn a_stash_apply_remembered_by_an_earlier_version_is_not_offered() {
    use ctrlgit_core::ops::{stash_applied_with, undo_stash_apply};
    let repo = stash_applied_over_a_clean_file();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    let conflicted = ["tracked.txt".to_string()];
    let record = stash_applied_with(r, &conflicted).expect("remembered");
    let old = [
        record.stash.clone(),
        record.head.clone(),
        record.subject.clone(),
        "1".to_string(),
        "tracked.txt".to_string(),
        record.conflicted[0].1.clone(),
        "tracked.txt".to_string(),
        "a.txt".to_string(),
    ]
    .join("\0");
    std::fs::write(root.join(".git/ctrlgit-stash-applied"), old).unwrap();
    assert!(stash_applied_with(r, &conflicted).is_none());
    assert!(undo_stash_apply(r).is_err());
    assert!(status(root).contains("UU tracked.txt"), "nothing changed");
}

/// A stash with a submodule's new commit, applied in conflict on another file with
/// `submodule.recurse=true`: the undo puts the submodule's commit back in the index only, and
/// never touches the work inside the submodule, which git's apply had left (review 2026-11-25,
/// A6: a checkout without `--no-recurse-submodules` threw it away).
#[test]
fn undo_stash_apply_keeps_the_work_inside_a_submodule_with_submodule_recurse() {
    use ctrlgit_core::ops::{stash_apply, undo_stash_apply};
    let area = TestRepo::new();
    let sub_src = area.path().join("subsrc");
    std::fs::create_dir_all(&sub_src).unwrap();
    git(&sub_src, &["init", "-q", "-b", "main"]);
    git(&sub_src, &["config", "user.name", "T"]);
    git(&sub_src, &["config", "user.email", "t@example.invalid"]);
    std::fs::write(sub_src.join("a"), "a\n").unwrap();
    git(&sub_src, &["add", "a"]);
    git(&sub_src, &["commit", "-qm", "s1"]);
    let s1 = git(&sub_src, &["rev-parse", "HEAD"]).trim().to_string();
    std::fs::write(sub_src.join("a"), "b\n").unwrap();
    git(&sub_src, &["commit", "-qam", "s2"]);

    let parent = area.path().join("p");
    std::fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    git(&parent, &["config", "user.name", "T"]);
    git(&parent, &["config", "user.email", "t@example.invalid"]);
    // Git for Windows' system settings turn it on, which the undo reads: `f.txt` would come back
    // as `theirs\r\n`.
    git(&parent, &["config", "core.autocrlf", "false"]);
    std::fs::write(parent.join("f.txt"), "base\n").unwrap();
    git(&parent, &["add", "f.txt"]);
    git(&parent, &["commit", "-qm", "base"]);
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            "../subsrc",
            "sub",
        ],
    );
    let sub = parent.join("sub");
    git(&sub, &["checkout", "-q", &s1]);
    git(&parent, &["add", "sub"]);
    git(&parent, &["commit", "-qm", "add sub at s1"]);
    // The submodule moved to s2 and staged, a change to f.txt: stashed together.
    git(&sub, &["checkout", "-q", "main"]);
    git(&parent, &["add", "sub"]);
    std::fs::write(parent.join("f.txt"), "mine\n").unwrap();
    git(&parent, &["stash", "-q"]);
    // HEAD changes f.txt, so applying the stash conflicts there.
    git(&parent, &["checkout", "-q", "--", "f.txt"]);
    std::fs::write(parent.join("f.txt"), "theirs\n").unwrap();
    git(&parent, &["commit", "-qm", "theirs", "--", "f.txt"]);
    let sub_head = git(&sub, &["rev-parse", "HEAD"]);
    std::fs::write(sub.join("a"), "work in progress\n").unwrap();
    git(&parent, &["config", "submodule.recurse", "true"]);

    let r = parent.to_str().unwrap();
    assert!(stash_apply(r, "stash@{0}").is_err(), "the apply conflicts");
    assert_eq!(
        std::fs::read_to_string(sub.join("a")).unwrap(),
        "work in progress\n"
    );
    undo_stash_apply(r).expect("undone");
    assert_eq!(
        std::fs::read_to_string(sub.join("a")).unwrap(),
        "work in progress\n",
        "the work inside the submodule is kept"
    );
    assert_eq!(git(&sub, &["rev-parse", "HEAD"]), sub_head, "not moved");
    assert_eq!(
        git(&parent, &["ls-files", "-s", "sub"])
            .split_whitespace()
            .nth(1),
        Some(s1.as_str()),
        "its commit back in the index as HEAD records it"
    );
    assert_eq!(
        std::fs::read_to_string(parent.join("f.txt")).unwrap(),
        "theirs\n"
    );
}

/// A file the stash added, changed since the apply: kept as it is and named (as before the
/// fix: a guard).
#[test]
fn undo_stash_apply_keeps_an_added_file_changed_since() {
    use ctrlgit_core::ops::undo_stash_apply;
    let repo = initialized_repo();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    std::fs::write(root.join("tracked.txt"), "stashed\n").unwrap();
    std::fs::write(root.join("n.txt"), "new\n").unwrap();
    git(root, &["add", "n.txt"]);
    git(root, &["stash", "push", "-q", "-m", "wip"]);
    std::fs::write(root.join("tracked.txt"), "committed since\n").unwrap();
    git(root, &["commit", "-qam", "since"]);
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    std::fs::write(root.join("n.txt"), "new and mine\n").unwrap();
    let undone = undo_stash_apply(r).expect("undone");
    assert_eq!(undone.kept, ["n.txt"]);
    assert_eq!(
        std::fs::read_to_string(root.join("n.txt")).unwrap(),
        "new and mine\n"
    );
    assert!(!status(root).contains("tracked.txt"), "{}", status(root));
}

/// A stash adding `new/deep/n.txt` (staged) and changing `tracked.txt`, applied in conflict on
/// `tracked.txt`: git applies `n.txt` cleanly, creating its folders.
fn stash_adding_a_file_in_new_folders() -> TestRepo {
    let repo = initialized_repo();
    let root = repo.path();
    std::fs::write(root.join("tracked.txt"), "stashed\n").unwrap();
    std::fs::create_dir_all(root.join("new/deep")).unwrap();
    std::fs::write(root.join("new/deep/n.txt"), "new\n").unwrap();
    git(root, &["add", "new/deep/n.txt"]);
    git(root, &["stash", "push", "-q", "-m", "wip"]);
    assert!(!root.join("new").exists());
    std::fs::write(root.join("tracked.txt"), "committed since\n").unwrap();
    git(root, &["commit", "-qam", "since"]);
    repo
}

/// Code review 2026-11-25, phase 4, left open: a file the stash added that the user deleted
/// after the apply was kept, still staged (`AD`), and named as kept. HEAD doesn't have it and
/// the user deleted it: both agree there is no file, so the undo takes the stash's entry out of
/// the index too, as `git reset --merge` does, and the folders the stash created, left empty,
/// go with it.
#[test]
fn undo_stash_apply_takes_back_a_file_it_added_that_was_deleted_since() {
    use ctrlgit_core::ops::{stash_apply_undo_plan, undo_stash_apply};
    let repo = stash_adding_a_file_in_new_folders();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    assert!(
        status(root).contains("A  new/deep/n.txt"),
        "{}",
        status(root)
    );
    std::fs::remove_file(root.join("new/deep/n.txt")).unwrap();
    assert!(
        status(root).contains("AD new/deep/n.txt"),
        "{}",
        status(root)
    );

    let plan = stash_apply_undo_plan(r).expect("plan");
    assert!(plan.kept.is_empty(), "said kept: {:?}", plan.kept);
    assert_eq!(plan.removed, ["new/deep/n.txt"]);
    let undone = undo_stash_apply(r).expect("undone");
    assert!(undone.kept.is_empty(), "{:?}", undone.kept);
    assert_eq!(status(root), "", "as in HEAD");
    assert!(!root.join("new").exists(), "the stash's empty folders went");
    assert_eq!(git(root, &["stash", "list"]).lines().count(), 1, "kept");
}

/// Code review 2026-11-25, phase 4, left open: the folders a stash created were left, empty,
/// after its undo. They go, the deepest first, as `git reset --merge` takes them; a folder that
/// was there before the apply (empty, so git never listed it) stays, and so does one the user
/// put a file in.
#[test]
fn undo_stash_apply_removes_the_empty_folders_the_stash_created_and_only_those() {
    use ctrlgit_core::ops::undo_stash_apply;
    let repo = stash_adding_a_file_in_new_folders();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    undo_stash_apply(r).expect("undone");
    assert!(
        !root.join("new").exists(),
        "created by the stash, left empty"
    );
    assert_eq!(status(root), "");

    // `new/` was there before, empty: only `new/deep` is the stash's.
    std::fs::create_dir_all(root.join("new")).unwrap();
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    undo_stash_apply(r).expect("undone");
    assert!(root.join("new").is_dir(), "the user's folder");
    assert!(!root.join("new/deep").exists());

    // A file of the user's in a folder the stash created: it stays, with its folders.
    std::fs::remove_dir(root.join("new")).unwrap();
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    std::fs::write(root.join("new/mine.txt"), "mine\n").unwrap();
    undo_stash_apply(r).expect("undone");
    assert_eq!(
        std::fs::read_to_string(root.join("new/mine.txt")).unwrap(),
        "mine\n"
    );
    assert!(!root.join("new/deep").exists());
}

/// Counter-review of phase 6: a folder the stash created whose parent was replaced since with
/// a link to a folder outside the repository: the undo never removes what the link leads to,
/// even empty, as git never follows it.
#[cfg(unix)]
#[test]
fn undo_stash_apply_never_removes_a_folder_through_a_link() {
    use ctrlgit_core::ops::undo_stash_apply;
    let repo = stash_adding_a_file_in_new_folders();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    let outside = root.join(".git/outside-the-tree");
    std::fs::create_dir_all(outside.join("deep")).unwrap();
    std::fs::remove_dir_all(root.join("new")).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("new")).unwrap();
    undo_stash_apply(r).expect("undone");
    assert!(outside.join("deep").is_dir(), "removed through the link");
    assert!(
        std::fs::symlink_metadata(root.join("new")).is_ok_and(|m| m.file_type().is_symlink()),
        "the user's link stays"
    );
}

/// [`undo_stash_apply_never_removes_a_folder_through_a_link`] on Windows: the folder above
/// replaced with a junction (`mklink /J`, what needs no Developer Mode) or a folder link.
#[cfg(windows)]
#[test]
fn undo_stash_apply_never_removes_a_folder_through_a_junction_or_a_folder_link() {
    use ctrlgit_core::ops::undo_stash_apply;
    for kind in ["/J", "/D"] {
        let repo = stash_adding_a_file_in_new_folders();
        let (root, r) = (repo.path(), repo.path().to_str().unwrap());
        assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
        let outside = root.join(".git/outside-the-tree");
        std::fs::create_dir_all(outside.join("deep")).unwrap();
        std::fs::remove_dir_all(root.join("new")).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/d", "/c", "mklink", kind])
            .arg(root.join("new"))
            .arg(&outside)
            .output()
            .unwrap();
        if !made.status.success() {
            // A folder link without Developer Mode.
            eprintln!("skipped {kind}: {}", String::from_utf8_lossy(&made.stderr));
            continue;
        }
        undo_stash_apply(r).expect("undone");
        assert!(
            outside.join("deep").is_dir(),
            "{kind}: removed through the link"
        );
        assert!(
            std::fs::symlink_metadata(root.join("new")).is_ok_and(|m| m.file_type().is_symlink()),
            "{kind}: the user's link stays"
        );
    }
}

/// [`undo_stash_apply_removes_a_link_it_added_untouched_since`] on Windows, with links as Git
/// for Windows makes them (`core.symlinks=true`, Developer Mode).
#[cfg(windows)]
#[test]
fn undo_stash_apply_removes_a_link_it_added_untouched_since_on_windows() {
    use ctrlgit_core::ops::{stash_apply_undo_plan, undo_stash_apply};
    let repo = initialized_repo();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    match std::os::windows::fs::symlink_file("tracked.txt", root.join("link")) {
        Ok(()) => {}
        // Without Developer Mode.
        Err(error) if error.raw_os_error() == Some(1314) => {
            eprintln!("skipped: {error}");
            return;
        }
        Err(error) => panic!("link: {error}"),
    }
    git(root, &["config", "core.symlinks", "true"]);
    git(root, &["add", "link"]);
    assert!(
        git(root, &["ls-files", "-s", "link"]).starts_with("120000"),
        "a link to git"
    );
    std::fs::write(root.join("tracked.txt"), "stashed\n").unwrap();
    git(root, &["stash", "push", "-q", "-m", "wip"]);
    assert!(std::fs::symlink_metadata(root.join("link")).is_err());
    std::fs::write(root.join("tracked.txt"), "committed since\n").unwrap();
    git(root, &["commit", "-qam", "since"]);
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    assert!(
        std::fs::symlink_metadata(root.join("link")).is_ok_and(|m| m.file_type().is_symlink()),
        "the apply made the link"
    );
    let plan = stash_apply_undo_plan(r).expect("plan");
    assert_eq!(plan.removed, ["link"]);
    assert!(
        plan.kept.is_empty() && plan.untracked.is_empty(),
        "{plan:?}"
    );
    undo_stash_apply(r).expect("undone");
    assert_eq!(status(root), "");
    assert!(std::fs::symlink_metadata(root.join("link")).is_err());
}

/// Counter-review of phase 6: a record of the version before (`ctrlgit-stash-applied 2`, no
/// folders) is still read and undone, the folders left as before; a damaged record of this
/// version (its count of folders not a number) is not offered.
#[test]
fn a_stash_apply_remembered_by_the_version_before_is_still_undone() {
    use ctrlgit_core::ops::{stash_applied_with, undo_stash_apply};
    let repo = stash_adding_a_file_in_new_folders();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    let file = root.join(".git/ctrlgit-stash-applied");
    let record = std::fs::read_to_string(&file).unwrap();
    let fields: Vec<&str> = record.split('\0').collect();
    assert_eq!(fields[0], "ctrlgit-stash-applied 3");
    let count: usize = fields[4].parse().unwrap();
    let folders_at = 5 + 2 * count;
    let folders: usize = fields[folders_at].parse().unwrap();
    assert_eq!(
        &fields[folders_at + 1..folders_at + 1 + folders],
        ["new/deep", "new"],
        "the deepest first"
    );
    let conflicted = ["tracked.txt".to_string()];

    let mut damaged = fields.clone();
    damaged[folders_at] = "x";
    std::fs::write(&file, damaged.join("\0")).unwrap();
    assert!(stash_applied_with(r, &conflicted).is_none(), "damaged");

    let mut older: Vec<&str> = vec!["ctrlgit-stash-applied 2"];
    older.extend(&fields[1..folders_at]);
    older.extend(&fields[folders_at + 1 + folders..]);
    std::fs::write(&file, older.join("\0")).unwrap();
    let read = stash_applied_with(r, &conflicted).expect("read");
    assert!(read.created.is_empty());
    assert_eq!(read.applied.len(), 1, "{:?}", read.applied);
    undo_stash_apply(r).expect("undone");
    assert_eq!(status(root), "");
    assert!(
        root.join("new/deep").is_dir(),
        "not known as the stash's: stays"
    );
}

/// A file HEAD deleted and the stash changed (git leaves it in conflict, `DU`) that the user
/// then resolved by editing it: it leaves the index and stays, untracked, with the resolution;
/// nothing goes back, so the question says nothing is lost (counter-review of phase 4).
#[test]
fn undo_stash_apply_leaves_a_conflict_on_a_file_head_deleted_untracked() {
    use ctrlgit_core::ops::{stash_apply_undo_plan, undo_stash_apply};
    let repo = initialized_repo();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    std::fs::write(root.join("d.txt"), "base\n").unwrap();
    git(root, &["add", "d.txt"]);
    git(root, &["commit", "-qm", "d"]);
    std::fs::write(root.join("d.txt"), "stash\n").unwrap();
    git(root, &["stash", "push", "-q", "-m", "wip"]);
    git(root, &["rm", "-q", "d.txt"]);
    git(root, &["commit", "-qm", "deleted"]);
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    assert!(status(root).contains("DU d.txt"), "{}", status(root));
    std::fs::write(root.join("d.txt"), "my resolution\n").unwrap();
    let plan = stash_apply_undo_plan(r).expect("plan");
    assert!(
        plan.restored.is_empty() && plan.removed.is_empty(),
        "{plan:?}"
    );
    assert_eq!(plan.untracked, ["d.txt"]);
    assert!(plan.kept.is_empty(), "{plan:?}");
    let undone = undo_stash_apply(r).expect("undone");
    assert_eq!(undone.untracked, ["d.txt"]);
    assert_eq!(status(root), "?? d.txt\n");
    assert_eq!(
        std::fs::read_to_string(root.join("d.txt")).unwrap(),
        "my resolution\n"
    );
}

/// A link the stash added, untouched since the apply, goes with the undo: it is what the apply
/// wrote (it was left untracked and said "changed since" before the counter-review of phase 4).
#[cfg(unix)]
#[test]
fn undo_stash_apply_removes_a_link_it_added_untouched_since() {
    use ctrlgit_core::ops::{stash_apply_undo_plan, undo_stash_apply};
    let repo = initialized_repo();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    std::os::unix::fs::symlink("tracked.txt", root.join("link")).unwrap();
    git(root, &["add", "link"]);
    std::fs::write(root.join("tracked.txt"), "stashed\n").unwrap();
    git(root, &["stash", "push", "-q", "-m", "wip"]);
    std::fs::write(root.join("tracked.txt"), "committed since\n").unwrap();
    git(root, &["commit", "-qam", "since"]);
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    let plan = stash_apply_undo_plan(r).expect("plan");
    assert_eq!(plan.removed, ["link"]);
    assert!(
        plan.kept.is_empty() && plan.untracked.is_empty(),
        "{plan:?}"
    );
    undo_stash_apply(r).expect("undone");
    assert_eq!(status(root), "");
    assert!(std::fs::symlink_metadata(root.join("link")).is_err());
}

/// A file in conflict the user replaced with a folder: putting the file back would delete the
/// folder and what is in it, so the undo is refused with nothing changed (counter-review of
/// phase 4; `checkout HEAD` did the same before).
#[test]
fn undo_stash_apply_is_refused_over_a_folder_where_its_file_was() {
    use ctrlgit_core::ops::{stash_apply_undo_plan, undo_stash_apply};
    let repo = stash_applied_over_a_clean_file();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    std::fs::remove_file(root.join("tracked.txt")).unwrap();
    std::fs::create_dir_all(root.join("tracked.txt")).unwrap();
    std::fs::write(root.join("tracked.txt/inner.txt"), "work\n").unwrap();
    let error = stash_apply_undo_plan(r).expect_err("a folder").to_string();
    assert!(error.contains("is a folder now"), "{error}");
    assert!(undo_stash_apply(r).is_err());
    assert_eq!(
        std::fs::read_to_string(root.join("tracked.txt/inner.txt")).unwrap(),
        "work\n"
    );
}

/// The stash replaced the folder `d/` with a file `d`, which the user then changed: putting
/// `d/x` back would delete `d`, named as kept, so the undo is refused with nothing changed
/// (second counter-review of phase 4). Untouched, `d` is the stash's and goes with the undo.
#[test]
fn undo_stash_apply_never_deletes_a_kept_file_where_a_folder_of_head_was() {
    use ctrlgit_core::ops::{stash_apply_undo_plan, undo_stash_apply};
    for touched in [true, false] {
        let repo = initialized_repo();
        let (root, r) = (repo.path(), repo.path().to_str().unwrap());
        std::fs::create_dir_all(root.join("d")).unwrap();
        std::fs::write(root.join("d/x"), "x\n").unwrap();
        git(root, &["add", "d/x"]);
        git(root, &["commit", "-qm", "d/x"]);
        git(root, &["rm", "-q", "d/x"]);
        std::fs::write(root.join("d"), "a file now\n").unwrap();
        git(root, &["add", "d"]);
        std::fs::write(root.join("tracked.txt"), "stashed\n").unwrap();
        git(root, &["stash", "push", "-q", "-m", "wip"]);
        std::fs::write(root.join("tracked.txt"), "committed since\n").unwrap();
        git(root, &["commit", "-qam", "since"]);
        assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
        assert!(status(root).contains("UU tracked.txt"), "{}", status(root));
        if touched {
            std::fs::write(root.join("d"), "a file now, and mine\n").unwrap();
            let error = stash_apply_undo_plan(r).expect_err("d is kept").to_string();
            assert!(error.contains("'d' is a file now"), "{error}");
            assert!(undo_stash_apply(r).is_err());
            assert_eq!(
                std::fs::read_to_string(root.join("d")).unwrap(),
                "a file now, and mine\n"
            );
        } else {
            undo_stash_apply(r).expect("undone");
            assert_eq!(status(root), "");
            assert_eq!(std::fs::read_to_string(root.join("d/x")).unwrap(), "x\n");
        }
    }
}

/// The stash replaced the file `f` with a folder `f/` holding its file `f/y`, untouched since the
/// apply: everything in the folder is the stash's and goes, so the undo is not refused.
#[test]
fn undo_stash_apply_puts_back_a_file_the_stash_replaced_with_a_folder() {
    use ctrlgit_core::ops::undo_stash_apply;
    let repo = initialized_repo();
    let (root, r) = (repo.path(), repo.path().to_str().unwrap());
    std::fs::write(root.join("f"), "f\n").unwrap();
    git(root, &["add", "f"]);
    git(root, &["commit", "-qm", "f"]);
    git(root, &["rm", "-q", "f"]);
    std::fs::create_dir_all(root.join("f")).unwrap();
    std::fs::write(root.join("f/y"), "y\n").unwrap();
    git(root, &["add", "f/y"]);
    std::fs::write(root.join("tracked.txt"), "stashed\n").unwrap();
    git(root, &["stash", "push", "-q", "-m", "wip"]);
    std::fs::write(root.join("tracked.txt"), "committed since\n").unwrap();
    git(root, &["commit", "-qam", "since"]);
    assert!(ctrlgit_core::ops::stash_apply(r, "stash@{0}").is_err());
    assert_eq!(std::fs::read_to_string(root.join("f/y")).unwrap(), "y\n");
    undo_stash_apply(r).expect("undone");
    assert_eq!(status(root), "");
    assert_eq!(std::fs::read_to_string(root.join("f")).unwrap(), "f\n");
}

/// `main` with `a.txt` of eight lines; `target` with its first line changed and a `new.txt`
/// of its own; checked out on `main`, where the user changed the last line of `a.txt` and has
/// an untracked `new.txt`, which `target` tracks.
fn repo_whose_target_tracks_an_untracked_file() -> TestRepo {
    let repo = initialized_repo();
    let root = repo.path();
    git(root, &["checkout", "-q", "-b", "main"]);
    std::fs::write(root.join("a.txt"), "1\n2\n3\n4\n5\n6\n7\n8\n").unwrap();
    git(root, &["add", "a.txt"]);
    git(root, &["commit", "-qm", "base"]);
    git(root, &["checkout", "-q", "-b", "target"]);
    std::fs::write(root.join("a.txt"), "one\n2\n3\n4\n5\n6\n7\n8\n").unwrap();
    std::fs::write(root.join("new.txt"), "the branch's\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "target"]);
    git(root, &["checkout", "-q", "main"]);
    std::fs::write(root.join("a.txt"), "1\n2\n3\n4\n5\n6\n7\neight (mine)\n").unwrap();
    std::fs::write(root.join("new.txt"), "mine\n").unwrap();
    repo
}

/// Code review 2026-11-26, M4: a checkout with autostash whose untracked file is tracked on the
/// branch checked out. git applies the changes to tracked files back, then refuses the
/// untracked one ("already exists, no checkout"); the note said the changes "could not be
/// applied again and are kept in the stash", while the change to `a.txt` was back in the
/// working tree (applying the stash as told then fails on it). It says what came back.
#[test]
fn area3_a_checkout_with_autostash_says_the_tracked_changes_came_back() {
    use ctrlgit_core::ops::{checkout, checkout_with_autostash};
    let repo = repo_whose_target_tracks_an_untracked_file();
    let root = repo.path().to_str().unwrap();
    let (_, note) =
        checkout_with_autostash(root, "target", || checkout(root, "target")).expect("checked out");
    let note = note.expect("a note");
    let a = std::fs::read_to_string(repo.path().join("a.txt")).unwrap();
    assert_eq!(a, "one\n2\n3\n4\n5\n6\n7\neight (mine)\n", "merged: {note}");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("new.txt")).unwrap(),
        "the branch's\n"
    );
    assert!(
        !note.contains("could not be applied again"),
        "said not applied while the change to a.txt was: {note}"
    );
    assert!(
        note.contains("to tracked files were applied again, but not your untracked files")
            && note.contains("kept in the stash 'CtrlGit autostash before checking out 'target''"),
        "{note}"
    );
    assert_eq!(
        git(repo.path(), &["stash", "list"]).lines().count(),
        1,
        "kept"
    );
}

/// The release review of 0.31, minor 1: past what a command line holds on Linux and macOS
/// (`ARG_MAX`), git saved the stash of the chosen files and then could not start `git add` to
/// clean them ("Argument list too long"), leaving a stash and every file still changed. Refused
/// before anything is done, on every system.
#[test]
fn stash_save_files__refuses_26000_files_before_anything_is_done() {
    let repo = initialized_repo();
    let root = repo.path().to_str().expect("UTF-8 temp path").to_string();
    let folder = "a_rather_deep_folder_of_generated_sources/and_one_more_level_of_them_below";
    std::fs::create_dir_all(repo.path().join(folder)).expect("create folder");
    let names: Vec<String> = (0..26_000)
        .map(|n| format!("{folder}/file_{n:05}.txt"))
        .collect();
    // Three of them tracked and changed: the refusal comes before git reads any (writing 26,000
    // files would cost minutes under an antivirus).
    let checked = [&names[0], &names[12_345], &names[25_999]];
    for name in checked {
        std::fs::write(repo.path().join(name), "base\n").expect("write file");
    }
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-qm", "three of them"]);
    for name in checked {
        std::fs::write(repo.path().join(name), "mine\n").expect("change file");
    }

    let error = stash_push(&root, Some(&names), false, Some("selected"))
        .expect_err("refused")
        .to_string();
    assert!(
        error.contains("Nothing was stashed: 26000 files are more than git can stash by name"),
        "{error}"
    );
    assert_eq!(git(repo.path(), &["stash", "list"]), "");
    assert_eq!(
        git(repo.path(), &["diff", "--name-only"]).lines().count(),
        3
    );
    for name in checked {
        assert_eq!(
            std::fs::read_to_string(repo.path().join(name)).expect("still there"),
            "mine\n"
        );
    }
}

/// *Stash Files* of a selection of 1 500 files (a folder's): one stash, the paths on git's
/// standard input. One `:(literal)` pathspec each on the command line was 70 000 characters,
/// which cannot start on Windows (32 767), and splitting it would make several stashes. On
/// Windows git's stash then hands them to the commands it runs on their command lines, which
/// cannot start either: there it is refused before anything is done (it saved the stash and
/// left the files changed, the Windows suite of 0.31's phase 4).
#[test]
fn a_stash_of_1500_selected_files_is_one_stash_with_a_short_command_line() {
    let repo = initialized_repo();
    let root = repo.path().to_str().expect("UTF-8 temp path").to_string();
    let folder = repo.path().join("generated_sources_of_the_build");
    std::fs::create_dir_all(&folder).expect("create folder");
    let names: Vec<String> = (0..1600)
        .map(|n| format!("generated_sources_of_the_build/module_{n:04}.txt"))
        .collect();
    for name in &names {
        std::fs::write(repo.path().join(name), "base\n").expect("write file");
    }
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-qm", "many files"]);
    for name in &names {
        std::fs::write(repo.path().join(name), "changed\n").expect("modify file");
    }
    let chosen = &names[..1500];

    let since = ctrlgit_core::get_git_command_log()
        .last()
        .map_or(0, |entry| entry.id + 1);
    let stashed = stash_push(&root, Some(chosen), false, Some("selected"));
    if cfg!(windows) {
        let error = stashed.expect_err("refused on Windows").to_string();
        assert!(error.contains("Nothing was stashed: 1500 files"), "{error}");
        assert_eq!(git(repo.path(), &["stash", "list"]), "");
        assert_eq!(
            git(repo.path(), &["diff", "--name-only"]).lines().count(),
            1600
        );
        return;
    }
    stashed.expect("stash the selection");
    let longest = ctrlgit_core::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id >= since && entry.repo_path == root)
        .map(|entry| entry.command.len())
        .max()
        .unwrap_or(0);
    assert!(longest < 24_000, "a command line of {longest} characters");

    assert_eq!(git(repo.path(), &["stash", "list"]).lines().count(), 1);
    let stashed = git(repo.path(), &["stash", "show", "--name-only", "stash@{0}"]);
    assert_eq!(stashed.lines().count(), 1500);
    let left = git(repo.path(), &["diff", "--name-only"]);
    assert_eq!(left.lines().collect::<Vec<_>>(), names[1500..].to_vec());
}

/// Stashes A, B, C (A the newest), each with its own `a.txt`.
fn three_stashes() -> TestRepo {
    let repo = initialized_repo();
    std::fs::write(repo.path().join("a.txt"), "base\n").unwrap();
    git(repo.path(), &["add", "a.txt"]);
    git(repo.path(), &["commit", "-qm", "a"]);
    for name in ["C", "B", "A"] {
        std::fs::write(repo.path().join("a.txt"), format!("work {name}\n")).unwrap();
        git(repo.path(), &["stash", "push", "-q", "-m", name]);
    }
    repo
}

fn stashes_left(repo: &TestRepo) -> String {
    git(repo.path(), &["stash", "list", "--format=%s"])
        .lines()
        .map(|line| line.rsplit(' ').next().unwrap_or_default().to_string())
        .collect()
}

fn picked(repo: &TestRepo, shown: &str, message: &str) -> PickedStash {
    PickedStash {
        shown: shown.to_string(),
        id: git(repo.path(), &["rev-parse", shown]).trim().to_string(),
        message: message.to_string(),
    }
}

/// `stash@{N}` moves with every push: the stash picked is found again where it is now
/// (review of the 0.34, I3).
#[test]
fn stash_drop__the_stash_picked_is_dropped_where_it_is_now() {
    let repo = three_stashes();
    let root = repo.path().to_str().unwrap();
    let b = picked(&repo, "stash@{1}", "On main: B");
    std::fs::write(repo.path().join("a.txt"), "shell\n").unwrap();
    git(repo.path(), &["stash", "push", "-q", "-m", "S"]);
    assert_eq!(drop_picked_stash(root, &b).unwrap(), "stash@{2}");
    assert_eq!(stashes_left(&repo), "SAC");
}

#[test]
fn stash_drop__a_stash_no_longer_listed_is_refused() {
    let repo = three_stashes();
    let root = repo.path().to_str().unwrap();
    let b = picked(&repo, "stash@{1}", "On main: B");
    git(repo.path(), &["stash", "drop", "-q", "stash@{1}"]);
    let refused = drop_picked_stash(root, &b).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "The stash 'On main: B' is no longer in the list: nothing was dropped."
    );
    assert_eq!(stashes_left(&repo), "AC");
}

#[test]
fn stash_apply__the_stash_picked_is_applied_or_popped_where_it_is_now() {
    let repo = three_stashes();
    let root = repo.path().to_str().unwrap();
    let c = picked(&repo, "stash@{2}", "On main: C");
    git(repo.path(), &["stash", "drop", "-q", "stash@{0}"]);
    apply_picked_stash(root, &c, true).unwrap();
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "work C\n"
    );
    assert_eq!(stashes_left(&repo), "B");
}

/// *Branch from Stash* where `HEAD` has a repository at a path the stash's commit has a file:
/// git's checkout would delete the folder with the repository, its `.git` and its work, saying
/// nothing. Refused before git runs, as every checkout is; no branch is made, the stash stays
/// (review of the 0.34, I5).
#[test]
fn stash_branch__a_branch_whose_checkout_deletes_a_repository_is_refused() {
    let repo = initialized_repo();
    let root = repo.path().to_str().expect("UTF-8");
    std::fs::write(repo.path().join("lib"), "a file\n").expect("write");
    git(repo.path(), &["add", "lib"]);
    git(repo.path(), &["commit", "-qm", "lib is a file"]);
    std::fs::write(repo.path().join("tracked.txt"), "stashed\n").expect("write");
    git(repo.path(), &["stash", "push", "-q", "-m", "work"]);
    // `lib` becomes an embedded repository with work of its own.
    git(repo.path(), &["rm", "-q", "lib"]);
    let lib = repo.path().join("lib");
    std::fs::create_dir_all(&lib).expect("lib");
    git(&lib, &["init", "-q"]);
    git(
        &lib,
        &[
            "-c",
            "user.name=Lib",
            "-c",
            "user.email=lib@example.invalid",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "lib",
        ],
    );
    git(repo.path(), &["add", "lib"]);
    git(repo.path(), &["commit", "-qm", "lib is a repository"]);
    std::fs::write(lib.join("notes.txt"), "not committed\n").expect("write");
    let stash = PickedStash {
        shown: "stash@{0}".to_string(),
        id: git(repo.path(), &["rev-parse", "stash@{0}"])
            .trim()
            .to_string(),
        message: "On master: work".to_string(),
    };

    let refused = branch_from_picked_stash(root, "from-stash", &stash)
        .expect_err("refused")
        .to_string();
    assert!(refused.contains("lib/"), "names it: {refused}");
    assert!(lib.join(".git").exists(), "the repository stays");
    assert_eq!(
        std::fs::read_to_string(lib.join("notes.txt")).expect("its work"),
        "not committed\n"
    );
    assert_eq!(git(repo.path(), &["branch", "--list", "from-stash"]), "");
    assert_eq!(git(repo.path(), &["stash", "list"]).lines().count(), 1);
}
