//! Review 2026-11-18, inspector: exploratory tests of the restore paths the third review fixed.
//! A test that fails here reproduces a finding of the review.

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
            .expect("clock")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_flows_inspector_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "Test"]);
        git(&root, &["config", "user.email", "test@example.invalid"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 path")
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn an_ignored_file_inside_an_ignored_folder_counts_as_work_no_commit_holds() {
    // Finding: `uncommitted_paths` (ops/restore.rs:38) runs `git status --ignored=matching`,
    // which names an ignored folder (`build/`) and not the files in it; `retain` then drops it,
    // so a restore of `build/config.json` from a commit replaces the local file without asking
    // (restore_file.rs:71) and without sending it to the bin first (`trash_before_restoring`).
    let repo = TestRepo::new();
    std::fs::create_dir_all(repo.path().join("build")).expect("mkdir build");
    std::fs::write(repo.path().join("build/config.json"), "committed\n").expect("write");
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-qm", "config committed"]);
    std::fs::write(repo.path().join(".gitignore"), "build/\n").expect("write .gitignore");
    git(repo.path(), &["rm", "-q", "--cached", "build/config.json"]);
    git(repo.path(), &["add", ".gitignore"]);
    git(repo.path(), &["commit", "-qm", "build ignored"]);
    std::fs::write(repo.path().join("build/config.json"), "local secret\n").expect("write");

    let path = "build/config.json".to_string();
    let found = ctrlgit_core::ops::uncommitted_paths(repo.root(), std::slice::from_ref(&path))
        .expect("status");
    assert_eq!(
        found,
        vec![path.clone()],
        "the local file holds work no commit has: the restore must ask first"
    );
}
