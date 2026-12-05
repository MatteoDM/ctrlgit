//! Before a push made without hooks, the Git LFS objects the skipped `pre-push` would have
//! uploaded go first, to where the push goes. A file of its own: `git lfs` is stood in for by a
//! `git-lfs` script in a folder set as git's exec-path for the whole process, which git searches
//! before `PATH`, so it runs where Git LFS is installed too (Git for Windows ships it, and an
//! alias can never override a command git finds).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn git(dir: &Path, args: &[&str]) {
    let output = common::git()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn executable(path: &Path, script: &str) {
    fs::write(path, script).expect("write script");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
}

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_push_without_hooks_uploads_the_lfs_objects_of_what_it_pushes_first() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let area = Area(
        std::env::temp_dir().join(format!("ctrlgit_lfs_upload_{}_{nanos}", std::process::id())),
    );
    let exec_path = area.0.join("git-exec");
    fs::create_dir_all(&exec_path).expect("create exec-path");
    let log = area.0.join("lfs.log");
    let log_path = log.to_string_lossy().replace('\\', "/");
    executable(
        &exec_path.join("git-lfs"),
        &format!("#!/bin/sh\necho \"$*\" >> '{log_path}'\n"),
    );
    // SAFETY: set before any git process of this test binary starts; it has one test.
    unsafe { std::env::set_var("GIT_EXEC_PATH", &exec_path) };

    let repo = area.0.join("repo");
    fs::create_dir_all(&repo).expect("create repo");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    fs::write(repo.join("f.txt"), "base\n").expect("write");
    git(&repo, &["add", "f.txt"]);
    git(&repo, &["commit", "-qm", "base"]);
    let remote = area.0.join("origin.git");
    git(
        &area.0,
        &[
            "init",
            "-q",
            "--bare",
            "-b",
            "main",
            remote.to_str().unwrap(),
        ],
    );
    let remote = remote.to_str().unwrap();
    git(&repo, &["remote", "add", "origin", remote]);
    git(&repo, &["remote", "add", "upstream", remote]);
    git(&repo, &["config", "branch.main.remote", "origin"]);
    let hook = repo.join(".git/hooks/pre-push");
    executable(&hook, "#!/bin/sh\nexit 0\n");
    let root = repo.to_str().unwrap();

    // No LFS here yet: nothing to upload, `git lfs` not run.
    ctrlgit_core::ops::upload_lfs_before_push(root, None, &[]).expect("nothing to do");
    assert!(!log.exists());

    fs::write(
        repo.join(".gitattributes"),
        "*.bin filter=lfs diff=lfs merge=lfs -text\n",
    )
    .expect("write attributes");
    ctrlgit_core::ops::upload_lfs_before_push(
        root,
        Some("upstream"),
        &["refs/tags/v1".to_string()],
    )
    .expect("a tag to upstream");
    ctrlgit_core::ops::upload_lfs_before_push(root, None, &[]).expect("the branch");
    assert_eq!(
        fs::read_to_string(&log).expect("the stand-in ran"),
        "push upstream refs/tags/v1\npush origin refs/heads/main\n"
    );
    // Never an option where a remote or a ref goes.
    assert!(ctrlgit_core::ops::upload_lfs_before_push(root, Some("--all"), &[]).is_err());
}
