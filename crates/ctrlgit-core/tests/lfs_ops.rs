//! Git LFS with the real `git-lfs`, against a `file://` remote (its standalone transfer, no
//! server): what Settings → Git LFS reads, Pull, and Prune keeping the retention period.
//! Skipped where git-lfs is not installed.

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::lfs_pointer_oid;
use ctrlgit_core::ops::{get_lfs_state, is_lfs_installed, lfs_locks, lfs_prune, lfs_pull};
use ctrlgit_core::types::{DiffSource, FileChange};
use ctrlgit_core::{read_diff_images_raw_bytes, read_file_image_raw_bytes};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git_env(repo: &Path, args: &[&str], env: &[(&str, String)]) {
    let status = common::git()
        .args(args)
        .current_dir(repo)
        .envs(env.iter().map(|(k, v)| (*k, v.as_str())))
        .status()
        .expect("run git");
    assert!(status.success(), "git {args:?} failed");
}

fn git(repo: &Path, args: &[&str]) {
    git_env(repo, args, &[]);
}

fn area() -> Area {
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_lfs_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("create area");
    Area(dir)
}

/// A clone of a bare `origin.git` with `a.bin` in LFS, changed by commits made `days_ago`.
fn lfs_repo(area: &Area, days_ago: &[u64]) -> PathBuf {
    let origin = area.0.join("origin.git");
    let work = area.0.join("work");
    std::fs::create_dir_all(&origin).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["config", "user.name", "CtrlGit Test"]);
    git(&work, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&work, &["config", "core.autocrlf", "false"]);
    git(&work, &["lfs", "install", "--local"]);
    git(
        &work,
        &["remote", "add", "origin", &origin.to_string_lossy()],
    );
    git(&work, &["lfs", "track", "*.bin"]);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for (i, days) in days_ago.iter().enumerate() {
        std::fs::write(work.join("a.bin"), format!("version {i}\n")).unwrap();
        git(&work, &["add", "-A"]);
        let date = format!("{} +0000", now - days * 86_400);
        let env = [
            ("GIT_AUTHOR_DATE", date.clone()),
            ("GIT_COMMITTER_DATE", date),
        ];
        git_env(&work, &["commit", "-qm", &format!("version {i}")], &env);
    }
    git(&work, &["push", "-q", "origin", "main"]);
    work
}

fn local_objects(work: &Path) -> usize {
    fn count(dir: &Path) -> usize {
        std::fs::read_dir(dir).map_or(0, |entries| {
            entries
                .flatten()
                .map(|e| {
                    if e.path().is_dir() {
                        count(&e.path())
                    } else {
                        1
                    }
                })
                .sum()
        })
    }
    count(&work.join(".git").join("lfs").join("objects"))
}

#[test]
fn the_lfs_state_counts_files_and_pull_downloads_the_missing_ones() {
    if !is_lfs_installed() {
        return;
    }
    let area = area();
    let work = lfs_repo(&area, &[2]);
    let root = work.to_string_lossy().into_owned();
    let state = get_lfs_state(&root);
    assert!(state.has_lfs_attributes);
    assert_eq!(state.tracked_patterns, ["*.bin"]);
    assert_eq!(state.filters_configured, Some(true));
    assert_eq!((state.files, state.files_not_downloaded), (1, 0));
    assert_eq!(
        lfs_locks(&root).expect("a file remote has no locks"),
        Vec::new()
    );

    // A clone that skipped the downloads has only the pointer, until Pull.
    let clone = area.0.join("clone");
    let origin = area.0.join("origin.git").to_string_lossy().into_owned();
    git_env(
        &area.0,
        &["clone", "-q", &origin, "clone"],
        &[("GIT_LFS_SKIP_SMUDGE", "1".to_string())],
    );
    git(&clone, &["lfs", "install", "--local"]);
    let clone_root = clone.to_string_lossy().into_owned();
    let state = get_lfs_state(&clone_root);
    assert_eq!((state.files, state.files_not_downloaded), (1, 1));
    assert!(
        std::fs::read_to_string(clone.join("a.bin"))
            .unwrap()
            .starts_with("version https://git-lfs")
    );

    lfs_pull(&clone_root).expect("git lfs pull");
    assert_eq!(get_lfs_state(&clone_root).files_not_downloaded, 0);
    assert_eq!(
        std::fs::read_to_string(clone.join("a.bin")).unwrap(),
        "version 0\n"
    );
}

#[test]
fn prune_keeps_the_objects_of_the_retention_period() {
    if !is_lfs_installed() {
        return;
    }
    let area = area();
    // Version 0 is only needed to show the change made 50 days ago, 10 days before the last one.
    let work = lfs_repo(&area, &[100, 50, 40]);
    let root = work.to_string_lossy().into_owned();
    assert_eq!(local_objects(&work), 3);

    // A commit's two versions are the files, from the LFS cache, not the pointers git stores.
    let head = String::from_utf8(
        common::git()
            .args(["rev-parse", "HEAD"])
            .current_dir(&work)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let source = DiffSource::Commit {
        hash: head.trim().to_string(),
        parent: None,
    };
    let file = FileChange {
        status: "M".into(),
        path: "a.bin".into(),
        old_path: None,
    };
    let (old, new) = read_diff_images_raw_bytes(&root, &source, &file);
    assert_eq!(
        (old.as_deref(), new.as_deref()),
        (Some(&b"version 1\n"[..]), Some(&b"version 2\n"[..]))
    );

    lfs_prune(&root, 30).expect("prune keeping 30 days");
    assert_eq!(
        local_objects(&work),
        3,
        "30 days reach the change made 50 days ago"
    );

    lfs_prune(&root, 5).expect("prune keeping 5 days");
    assert_eq!(local_objects(&work), 2, "5 days keep the last change only");
    assert_eq!(
        std::fs::read_to_string(work.join("a.bin")).unwrap(),
        "version 2\n"
    );
}

/// Needs no git-lfs: git stores the pointer as any text, and the file is put in the LFS cache.
#[test]
fn the_file_view_reads_an_image_in_lfs_from_its_cache() {
    let area = area();
    let root = area.0.to_string_lossy().into_owned();
    git(&area.0, &["init", "-q", "-b", "main"]);
    git(&area.0, &["config", "user.name", "CtrlGit Test"]);
    git(
        &area.0,
        &["config", "user.email", "ctrlgit@example.invalid"],
    );
    git(&area.0, &["config", "core.autocrlf", "false"]);
    let oid = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
    let pointer = format!("version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize 5\n");
    std::fs::write(area.0.join("pic.png"), &pointer).unwrap();
    git(&area.0, &["add", "pic.png"]);
    git(&area.0, &["commit", "-qm", "pic"]);
    assert_eq!(
        read_file_image_raw_bytes(&root, "pic.png").as_deref(),
        Some(pointer.as_bytes()),
        "not in the cache"
    );

    let cached = area
        .0
        .join(".git")
        .join("lfs")
        .join("objects")
        .join(&oid[0..2])
        .join(&oid[2..4]);
    std::fs::create_dir_all(&cached).unwrap();
    std::fs::write(cached.join(oid), "image").unwrap();
    assert_eq!(
        read_file_image_raw_bytes(&root, "pic.png").as_deref(),
        Some(&b"image"[..]),
        "the pointer on disk"
    );
    std::fs::remove_file(area.0.join("pic.png")).unwrap();
    assert_eq!(
        read_file_image_raw_bytes(&root, "pic.png").as_deref(),
        Some(&b"image"[..]),
        "the committed pointer"
    );
    assert_eq!(read_file_image_raw_bytes(&root, "gone.png"), None);
}

#[test]
fn an_lfs_pointer_is_recognised() {
    let oid = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
    let pointer =
        format!("version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize 12345\n");
    assert_eq!(lfs_pointer_oid(pointer.as_bytes()), Some(oid));
    assert_eq!(
        lfs_pointer_oid(b"version https://git-lfs.github.com/spec/v1\noid sha256:short\nsize 1\n"),
        None
    );
    assert_eq!(lfs_pointer_oid(b"just a file"), None);
}

/// LFS-1: git LFS does not know what git's own autostash holds, so a prune deletes for good the only
/// copy of the LFS files changed before a pull that stopped. Refused before git-lfs runs, so this
/// needs none: from the worktree that stopped, and from any other of the repository.
#[test]
fn lfs_prune__waits_for_a_stopped_pull() {
    let area = area();
    let work = area.0.join("work");
    std::fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["config", "user.name", "CtrlGit Test"]);
    git(&work, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&work, &["commit", "-q", "--allow-empty", "-m", "base"]);
    git(&work, &["worktree", "add", "-q", "../linked"]);
    let linked = area.0.join("linked");
    let refused = |root: &Path| {
        let error = lfs_prune(&root.to_string_lossy(), 30);
        match error {
            Err(ctrlgit_core::AppError::Refused(why)) => {
                assert!(why.starts_with("Nothing was pruned: "), "{why}");
                true
            }
            _ => false,
        }
    };
    assert!(!refused(&work), "nothing is set aside");

    // As a pull stopped on a conflict, or stopped by an error, leaves them.
    git(&work, &["update-ref", "MERGE_AUTOSTASH", "HEAD"]);
    assert!(refused(&work));
    assert!(refused(&linked), "the objects are of every worktree");
    git(&work, &["update-ref", "-d", "MERGE_AUTOSTASH"]);
    assert!(!refused(&work));

    // A rebase, in the linked worktree.
    let rebase = work.join(".git/worktrees/linked/rebase-merge");
    std::fs::create_dir_all(&rebase).unwrap();
    std::fs::write(rebase.join("autostash"), "0\n").unwrap();
    assert!(refused(&work));
}
