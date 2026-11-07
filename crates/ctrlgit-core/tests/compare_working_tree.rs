//! The Compare tab's *Working Tree* side: a revision compared with the files on disk, either
//! way round, as `git diff <rev>` (and `-R`) shows it.

use ctrlgit_core::ops::{WORKING_TREE, get_compare_change_diff, get_compare_files};
use ctrlgit_core::read_diff_images_raw_bytes;
use ctrlgit_core::types::{DiffSource, FileChange};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(repo: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(repo)
        .status()
        .expect("run git");
    assert!(status.success(), "git {args:?} failed");
}

fn repo() -> (Area, String) {
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_compare_wt_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("create repository");
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "CtrlGit Test"]);
    git(&dir, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&dir, &["config", "core.autocrlf", "false"]);
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    std::fs::write(dir.join("gone.txt"), "bye\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "base"]);
    // Uncommitted: one file edited, one deleted, one staged new file.
    std::fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
    std::fs::remove_file(dir.join("gone.txt")).unwrap();
    std::fs::write(dir.join("new.txt"), "new\n").unwrap();
    git(&dir, &["add", "new.txt"]);
    let root = dir.to_string_lossy().into_owned();
    (Area(dir), root)
}

#[test]
fn a_files_two_versions_are_read_from_the_side_on_disk_too() {
    let (_area, root) = repo();
    let file = FileChange {
        status: "M".into(),
        path: "a.txt".into(),
        old_path: None,
    };
    let read = |from: &str, to: &str| {
        let source = DiffSource::Compare {
            from: from.to_string(),
            to: to.to_string(),
        };
        read_diff_images_raw_bytes(&root, &source, &file)
    };
    let (committed, on_disk) = (Some(b"one\n".to_vec()), Some(b"one\ntwo\n".to_vec()));
    assert_eq!(
        read("HEAD", WORKING_TREE),
        (committed.clone(), on_disk.clone())
    );
    assert_eq!(read(WORKING_TREE, "HEAD"), (on_disk, committed));
}

#[test]
fn a_revision_compares_with_the_files_on_disk() {
    let (_area, root) = repo();
    let mut files =
        get_compare_files(&root, "HEAD", WORKING_TREE).expect("compare with the working tree");
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let listed: Vec<(&str, &str)> = files
        .iter()
        .map(|f| (f.path.as_str(), f.status.as_str()))
        .collect();
    assert_eq!(
        listed,
        [("a.txt", "M"), ("gone.txt", "D"), ("new.txt", "A")]
    );

    let a = files.iter().find(|f| f.path == "a.txt").unwrap();
    let diff = get_compare_change_diff(&root, "HEAD", WORKING_TREE, a).expect("diff of a.txt");
    assert!(diff.contains("+two"), "{diff}");

    // The other way round, the working tree is the older side.
    let back = get_compare_files(&root, WORKING_TREE, "HEAD").expect("reverse compare");
    let added_back = back
        .iter()
        .find(|f| f.path == "gone.txt")
        .map(|f| f.status.as_str());
    assert_eq!(added_back, Some("A"));
    let diff =
        get_compare_change_diff(&root, WORKING_TREE, "HEAD", a).expect("reverse diff of a.txt");
    assert!(diff.contains("-two"), "{diff}");

    assert!(
        get_compare_files(&root, WORKING_TREE, WORKING_TREE)
            .unwrap()
            .is_empty()
    );
}

/// A commit that moves a file lists it once, renamed, as `git show --stat` does, through the
/// in-process reader and through git alike.
#[test]
fn a_renamed_file_is_listed_as_renamed_in_its_commit() {
    let (area, root) = repo();
    git(&area.0, &["commit", "-qam", "edits"]);
    git(&area.0, &["mv", "a.txt", "b.txt"]);
    git(&area.0, &["commit", "-qm", "rename"]);
    for detail in [
        ctrlgit_core::repo::get_commit_detail(&root, "HEAD")
            .unwrap()
            .unwrap(),
        ctrlgit_core::repo::get_commit_detail_cli(&root, "HEAD")
            .unwrap()
            .unwrap(),
    ] {
        assert_eq!(detail.files.len(), 1, "{:?}", detail.files);
        assert!(
            detail.files[0].status.starts_with('R'),
            "{:?}",
            detail.files
        );
        assert_eq!(detail.files[0].path, "b.txt");
        assert_eq!(detail.files[0].old_path.as_deref(), Some("a.txt"));
    }
}

/// The tracked files are listed by their real names (`git ls-files` quotes "café.txt"), once,
/// and without submodules, which are not files to open.
#[test]
fn tracked_files_have_their_real_names_and_no_submodules() {
    let (area, root) = repo();
    std::fs::write(area.0.join("café.txt"), "x\n").unwrap();
    git(&area.0, &["add", "café.txt"]);
    // A gitlink, as `git submodule add` records it.
    let head = String::from_utf8(
        Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&area.0)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    git(
        &area.0,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{},vendored", head.trim()),
        ],
    );
    let files = ctrlgit_core::ops::get_repo_files(&root).expect("list files");
    assert!(files.contains(&"café.txt".to_string()), "{files:?}");
    assert!(!files.contains(&"vendored".to_string()), "{files:?}");
    let mut unique = files.clone();
    unique.dedup();
    assert_eq!(unique, files);
}

/// The history of a file whose name is not ASCII names it as it is, renames included.
#[test]
fn the_history_of_a_file_with_an_accented_name_names_it_as_it_is() {
    let (area, root) = repo();
    std::fs::write(area.0.join("café.txt"), "x\n").unwrap();
    git(&area.0, &["add", "-A"]);
    git(&area.0, &["commit", "-qm", "add café"]);
    git(&area.0, &["mv", "café.txt", "thé.txt"]);
    git(&area.0, &["commit", "-qm", "rename to thé"]);
    let history = ctrlgit_core::ops::file_history(&root, "thé.txt", None).expect("file history");
    assert_eq!(history.len(), 2, "{history:?}");
    assert_eq!(history[0].path, "thé.txt");
    assert_eq!(history[0].old_path.as_deref(), Some("café.txt"));
    assert_eq!(history[1].path, "café.txt");
}
