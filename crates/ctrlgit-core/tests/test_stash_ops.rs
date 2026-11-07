use ctrlgit_core::ops::{stash_apply_file, stash_pop, stash_push};
use ctrlgit_core::types::FileChange;
use std::path::{Path, PathBuf};
use std::process::Command;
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
    let output = Command::new("git")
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
