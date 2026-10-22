use ctrlgit_core::ops::{stash_pop, stash_push};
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
