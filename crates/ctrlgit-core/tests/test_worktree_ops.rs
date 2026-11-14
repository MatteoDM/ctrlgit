//! Adding linked worktrees as `git worktree add` does: from a reference, with or without a new
//! branch. The submodules of a new worktree: `worktree_submodules.rs`.

use ctrlgit_core::ops::worktree_add;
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
        Command::new("git")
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
