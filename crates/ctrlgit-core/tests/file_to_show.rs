//! What the file view and the blame show of a file (0.34 plan, phase 6c): its bytes or its size
//! when it is over the limit, from the disk or a commit, and why a file has no blame.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{BlameFailure, FileToShow, blame_to_show, file_size, file_to_show};
use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ctrlgit_to_show_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["config", "user.name", "t"]);
    git(&root, &["config", "user.email", "t@example.invalid"]);
    git(&root, &["config", "core.autocrlf", "false"]);
    root
}

fn git(root: &Path, args: &[&str]) {
    let output = common::git().args(args).current_dir(root).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn diff_file_view__a_file_over_the_limit_says_its_size_unread() {
    let root = scratch("limit");
    fs::write(root.join("a.txt"), "one\ntwo\n").unwrap();
    git(&root, &["add", "a.txt"]);
    git(&root, &["commit", "-qm", "a"]);
    let at = root.to_str().unwrap();
    let eight = || FileToShow::Bytes(b"one\ntwo\n".to_vec());
    let read = |rev, max| file_to_show(at, rev, "a.txt", max).unwrap();

    for rev in [None, Some("HEAD")] {
        assert_eq!(read(rev, Some(8)), eight(), "at the limit, {rev:?}");
        assert_eq!(read(rev, Some(7)), FileToShow::TooLarge(8), "{rev:?}");
        assert_eq!(read(rev, None), eight(), "{rev:?}");
        assert_eq!(file_size(at, rev, "a.txt"), Some(8), "{rev:?}");
        assert_eq!(
            blame_to_show(at, rev, "a.txt", false, Some(7)).err(),
            Some(BlameFailure::TooLarge(8)),
            "{rev:?}"
        );
        assert!(blame_to_show(at, rev, "a.txt", false, Some(8)).is_ok());
    }

    // Missing from the disk: `HEAD`'s, under the same limit, its blame too.
    fs::remove_file(root.join("a.txt")).unwrap();
    assert_eq!(read(None, Some(8)), eight());
    assert_eq!(read(None, Some(7)), FileToShow::TooLarge(8));
    let blame = blame_to_show(at, None, "a.txt", false, Some(8)).expect("HEAD's blame");
    assert_eq!(blame.content, ["one", "two"]);
    assert!(blame.lines.iter().all(|line| line.committed));
    assert_eq!(
        blame_to_show(at, None, "a.txt", false, Some(7)).err(),
        Some(BlameFailure::TooLarge(8))
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn history_blame__a_file_no_commit_has_is_told_from_gits_failures() {
    let root = scratch("uncommitted");
    let at = root.to_str().unwrap();
    fs::write(root.join("new.txt"), "new\n").unwrap();
    let blame = |rev, path| blame_to_show(at, rev, path, false, None);
    assert_eq!(
        blame(None, "new.txt").err(),
        Some(BlameFailure::NotCommitted),
        "before the first commit"
    );
    fs::write(root.join("a.txt"), "one\n").unwrap();
    git(&root, &["add", "a.txt"]);
    git(&root, &["commit", "-qm", "a"]);
    assert_eq!(
        blame(None, "new.txt").err(),
        Some(BlameFailure::NotCommitted)
    );
    // Staged: every line is a change of the working tree.
    git(&root, &["add", "new.txt"]);
    let staged = blame(None, "new.txt").expect("a staged file's blame");
    assert!(staged.lines.iter().all(|line| !line.committed));
    // Asked of a commit that has no such file, or of no commit at all: git's own words.
    assert!(matches!(
        blame(Some("HEAD"), "new.txt"),
        Err(BlameFailure::Git(_))
    ));
    assert!(matches!(
        blame(Some("--all"), "a.txt"),
        Err(BlameFailure::Git(_))
    ));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn history_blame__text_that_is_not_utf8_is_shown_line_for_line() {
    let root = scratch("latin1");
    fs::write(root.join("latin.txt"), b"caf\xe9\nplain\n\n").unwrap();
    git(&root, &["add", "latin.txt"]);
    git(&root, &["commit", "-qm", "latin"]);
    let blame = blame_to_show(root.to_str().unwrap(), None, "latin.txt", false, None).unwrap();
    assert_eq!(blame.content, ["caf\u{fffd}", "plain", ""]);
    assert_eq!(blame.lines.len(), 3);
    let _ = fs::remove_dir_all(&root);
}

/// A revision git would take for an option is refused, as the other readers of a commit do:
/// `git show --output=…` writes a file.
#[test]
fn diff_file_view__a_revision_that_is_an_option_is_refused() {
    let root = scratch("option");
    let at = root.to_str().unwrap();
    let read = file_to_show(at, Some("--output=written"), "a.txt", None);
    assert!(read.is_err(), "{read:?}");
    let left = fs::read_dir(&root).expect("the repository").count();
    assert_eq!(left, 1, "only .git");
    let _ = fs::remove_dir_all(&root);
}
