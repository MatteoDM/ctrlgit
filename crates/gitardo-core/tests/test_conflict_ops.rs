use gitardo_core::ops::{
    get_conflict_versions, get_merge_side_labels, get_unresolved_conflict_paths,
    mark_conflict_resolved, merge_abort, merge_continue, resolve_conflict_with_side,
    save_conflict_resolution, stash_push,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

struct TestRepo(PathBuf);

impl TestRepo {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "gitardo_conflict_ops_{}_{}",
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

fn repo_with_merge_conflict() -> TestRepo {
    let repo = TestRepo::new();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["config", "user.name", "Gitardo Test"]);
    git(
        repo.path(),
        &["config", "user.email", "gitardo@example.invalid"],
    );
    std::fs::write(repo.path().join("conflict.txt"), "base\n").expect("write base");
    git(repo.path(), &["add", "conflict.txt"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    git(repo.path(), &["checkout", "-qb", "incoming"]);
    std::fs::write(repo.path().join("conflict.txt"), "incoming\n").expect("write incoming");
    git(repo.path(), &["commit", "-qam", "incoming change"]);
    git(repo.path(), &["checkout", "-q", "main"]);
    std::fs::write(repo.path().join("conflict.txt"), "current\n").expect("write current");
    git(repo.path(), &["commit", "-qam", "current change"]);

    let output = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(repo.path())
        .output()
        .expect("start conflicting merge");
    assert!(!output.status.success(), "merge should have a conflict");
    repo
}

fn repo_with_delete_modify_conflict() -> TestRepo {
    let repo = TestRepo::new();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["config", "user.name", "Gitardo Test"]);
    git(
        repo.path(),
        &["config", "user.email", "gitardo@example.invalid"],
    );
    std::fs::write(repo.path().join("conflict.txt"), "base\n").expect("write base");
    git(repo.path(), &["add", "conflict.txt"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    git(repo.path(), &["checkout", "-qb", "incoming"]);
    std::fs::write(repo.path().join("conflict.txt"), "incoming\n").expect("write incoming");
    git(repo.path(), &["commit", "-qam", "incoming change"]);
    git(repo.path(), &["checkout", "-q", "main"]);
    git(repo.path(), &["rm", "-q", "conflict.txt"]);
    git(repo.path(), &["commit", "-qm", "delete file"]);

    let output = Command::new("git")
        .args(["merge", "incoming"])
        .current_dir(repo.path())
        .output()
        .expect("start delete/modify merge");
    assert!(!output.status.success(), "merge should have a conflict");
    repo
}

#[test]
fn conflict_versions_can_be_selected_and_stash_explains_blocker() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    assert_eq!(
        get_unresolved_conflict_paths(root).expect("list conflicts"),
        vec!["conflict.txt".to_string()]
    );
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict versions");
    let (current_label, incoming_label) = get_merge_side_labels(root);
    assert!(current_label.contains("main"));
    assert!(incoming_label.contains("incoming"));
    assert_eq!(versions.base.as_deref(), Some("base\n"));
    assert_eq!(versions.current.as_deref(), Some("current\n"));
    assert_eq!(versions.incoming.as_deref(), Some("incoming\n"));
    assert!(versions.working.as_deref().unwrap().contains("<<<<<<<"));

    let stash_error = stash_push(root, None, false, Some("blocked stash"))
        .expect_err("cannot stash unresolved conflicts");
    assert!(stash_error.to_string().contains("unresolved conflicts"));

    resolve_conflict_with_side(root, "conflict.txt", true).expect("choose current side");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("conflict.txt")).expect("read resolved file"),
        "current\n"
    );
    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list remaining conflicts")
            .is_empty()
    );
}

#[test]
fn edited_conflict_resolution_is_written_and_staged() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");

    save_conflict_resolution(root, "conflict.txt", "combined resolution\n")
        .expect("save and stage resolution");

    assert_eq!(
        std::fs::read_to_string(repo.path().join("conflict.txt")).expect("read resolved file"),
        "combined resolution\n"
    );
    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list remaining conflicts")
            .is_empty()
    );
    merge_continue(root).expect("finish resolved merge");
    assert_eq!(
        git(repo.path(), &["rev-list", "--parents", "-n", "1", "HEAD"])
            .split_whitespace()
            .count(),
        3,
        "merge commit should have two parents"
    );
}

#[test]
fn refuses_to_mark_file_resolved_while_markers_remain() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");

    let error =
        mark_conflict_resolved(root, "conflict.txt").expect_err("markers must be removed first");

    assert!(error.to_string().contains("Conflict markers remain"));
    assert_eq!(
        get_unresolved_conflict_paths(root).expect("list unresolved"),
        vec!["conflict.txt".to_string()]
    );
}

#[test]
fn merge_can_be_aborted_after_conflicts() {
    let repo = repo_with_merge_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");

    merge_abort(root).expect("abort merge");

    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list remaining conflicts")
            .is_empty()
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("conflict.txt")).expect("read restored file"),
        "current\n"
    );
}

#[test]
fn choosing_deleted_side_stages_file_deletion() {
    let repo = repo_with_delete_modify_conflict();
    let root = repo.path().to_str().expect("UTF-8 temp path");
    let versions = get_conflict_versions(root, "conflict.txt").expect("read conflict versions");

    assert!(versions.current.is_none());
    assert_eq!(versions.incoming.as_deref(), Some("incoming\n"));
    resolve_conflict_with_side(root, "conflict.txt", true).expect("choose deleted current side");

    assert!(!repo.path().join("conflict.txt").exists());
    assert!(
        get_unresolved_conflict_paths(root)
            .expect("list remaining conflicts")
            .is_empty()
    );
    assert_eq!(
        git(repo.path(), &["ls-files", "--stage", "--", "conflict.txt"]),
        ""
    );
}
