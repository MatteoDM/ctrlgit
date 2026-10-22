use ctrlgit_core::config::AppConfig;
use ctrlgit_core::ops::push;
use ctrlgit_core::repo::assemble_repo_state;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestRepo(PathBuf);

impl TestRepo {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root =
            std::env::temp_dir().join(format!("ctrlgit_{}_{}_{}", name, std::process::id(), nonce));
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
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn initialized_repo(name: &str) -> TestRepo {
    let repo = TestRepo::new(name);
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["config", "user.name", "CtrlGit Test"]);
    git(
        repo.path(),
        &["config", "user.email", "ctrlgit@example.invalid"],
    );
    std::fs::write(repo.path().join("tracked.txt"), "base\n").expect("write tracked file");
    git(repo.path(), &["add", "tracked.txt"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    repo
}

#[test]
fn first_push_sets_upstream_and_later_shows_ahead_count() {
    let local = initialized_repo("push_local");
    let remote = TestRepo::new("push_remote");
    git(remote.path(), &["init", "--bare", "-q", "origin.git"]);
    let remote_git_dir = remote.path().join("origin.git");
    git(
        local.path(),
        &[
            "remote",
            "add",
            "origin",
            remote_git_dir.to_str().expect("UTF-8 temp path"),
        ],
    );

    push(local.path().to_str().expect("UTF-8 temp path"), None)
        .expect("first push should create remote tracking branch");
    assert_eq!(
        git(
            local.path(),
            &[
                "rev-parse",
                "--abbrev-ref",
                "--symbolic-full-name",
                "@{upstream}"
            ]
        ),
        "origin/main"
    );

    std::fs::write(local.path().join("tracked.txt"), "second commit\n")
        .expect("modify tracked file");
    git(local.path(), &["add", "tracked.txt"]);
    git(local.path(), &["commit", "-qm", "second"]);

    let state = assemble_repo_state(
        local.path().to_str().expect("UTF-8 temp path"),
        100,
        None,
        None,
        &AppConfig::default(),
    )
    .expect("assemble repository state");
    let branch = state
        .branches
        .iter()
        .find(|branch| branch.current)
        .expect("find current branch");
    let upstream = branch.upstream.as_ref().expect("branch tracks origin");
    assert_eq!(upstream.ahead, 1);
    assert_eq!(upstream.behind, 0);

    push(local.path().to_str().expect("UTF-8 temp path"), None)
        .expect("push commits to configured upstream");
    assert_eq!(
        git(
            remote.path(),
            &["--git-dir", "origin.git", "rev-parse", "refs/heads/main"]
        ),
        git(local.path(), &["rev-parse", "HEAD"])
    );
}

#[test]
fn push_without_any_remote_returns_clear_error() {
    let local = initialized_repo("push_no_remote");

    let error = push(local.path().to_str().expect("UTF-8 temp path"), None)
        .expect_err("push without remotes must fail");

    assert!(error.to_string().contains("No remote is configured"));
}
