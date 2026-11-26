mod common;

use ctrlgit_core::ops::{stash_apply_file, stash_pop, stash_push};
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
