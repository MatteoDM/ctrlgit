//! The submodules of a new linked worktree are cloned, recursively. Alone in its test binary:
//! it lets git clone local submodules (`protocol.file.allow`) for every git of the process.

use ctrlgit_core::ops::{worktree_add, worktree_update_submodules};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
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
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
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
fn the_submodules_of_a_new_worktree_are_cloned() {
    // SAFETY: set before any thread of this test binary runs git. A submodule's clone doesn't
    // read the superproject's configuration, so only the environment reaches it.
    unsafe {
        std::env::set_var("GIT_CONFIG_COUNT", "1");
        std::env::set_var("GIT_CONFIG_KEY_0", "protocol.file.allow");
        std::env::set_var("GIT_CONFIG_VALUE_0", "always");
    }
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
