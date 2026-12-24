//! Staging, unstaging and discarding single lines or hunks never writes a byte the file did not
//! have: refused in a file that is not UTF-8, whose diff shows other letters than its own, and
//! not in a UTF-8 file that holds the character shown for them.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{
    SelectedPatchMode, build_hunk_patch, change_is_not_utf8, discard_hunk, discard_selected_patch,
    get_change_diff, stage_hunk, stage_selected_patch, unstage_hunk, unstage_selected_patch,
};
use ctrlgit_core::types::{DiffSource, FileChange};
use std::path::{Path, PathBuf};

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("ctrlgit_line_bytes_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        let repo = Self(path);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> Vec<u8> {
        let out = common::git()
            .current_dir(&self.0)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .output()
            .expect("run git");
        assert!(out.status.success(), "git {args:?}: {out:?}");
        out.stdout
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        std::fs::write(self.0.join(path), bytes).unwrap();
    }

    fn commit(&self, path: &str, bytes: &[u8]) {
        self.write(path, bytes);
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", path]);
    }

    /// The hunk of `path`'s change, as the window builds it, and whether the window offers it.
    fn hunk(&self, path: &str, status: &str, mode: SelectedPatchMode) -> (String, bool) {
        let source = match mode {
            SelectedPatchMode::Unstage => DiffSource::Staged,
            _ => DiffSource::Unstaged,
        };
        let file = FileChange {
            status: status.into(),
            path: path.into(),
            old_path: None,
        };
        let diff = get_change_diff(self.root(), &source, &file).expect("diff");
        let offered = !change_is_not_utf8(self.root(), &source, &file, &diff);
        (
            build_hunk_patch(&diff, path, 0, mode).expect("a hunk"),
            offered,
        )
    }

    /// The index and the file, whole.
    fn state(&self, path: &str) -> (Vec<u8>, Vec<u8>) {
        (
            self.git(&["ls-files", "-s"]),
            std::fs::read(Path::new(&self.0).join(path)).unwrap(),
        )
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Apply = fn(&str, &str) -> ctrlgit_core::error::AppResult<()>;

#[test]
fn changes_stage_lines__a_file_that_is_not_utf8_is_refused_and_nothing_changes() {
    let repo = Repo::new("latin1");
    repo.commit("f.txt", b"one\ntwo\nthree\n");
    repo.write("f.txt", b"one\nperch\xe9 no\nthree\n");
    repo.write("new file.txt", b"perch\xe9\n");
    let refuse = |path: &str, status: &str, mode, apply: Apply| {
        let (patch, offered) = repo.hunk(path, status, mode);
        assert!(!offered, "{path}");
        let before = repo.state(path);
        let why = apply(repo.root(), &patch).expect_err(path).to_string();
        assert!(why.contains("is not UTF-8"), "{why}");
        assert!(why.contains(&format!("'{path}'")), "{why}");
        assert_eq!(repo.state(path), before);
    };
    for apply in [stage_hunk as Apply, stage_selected_patch] {
        refuse("f.txt", "M", SelectedPatchMode::Stage, apply);
        refuse("new file.txt", "?", SelectedPatchMode::Stage, apply);
    }
    // The other way: the letter is in the version put back.
    repo.commit("f.txt", b"one\nperch\xe9 no\nthree\n");
    repo.write("f.txt", b"one\nTWO\nthree\n");
    for apply in [discard_hunk as Apply, discard_selected_patch] {
        refuse("f.txt", "M", SelectedPatchMode::Discard, apply);
    }
    repo.git(&["add", "f.txt"]);
    for apply in [unstage_hunk as Apply, unstage_selected_patch] {
        refuse("f.txt", "M", SelectedPatchMode::Unstage, apply);
    }
}

/// What is not refused: UTF-8 letters, the character U+FFFD itself, and another encoding git
/// itself converts (`working-tree-encoding`), whose diff is UTF-8.
#[test]
fn changes_stage_lines__a_utf8_file_with_the_replacement_character_is_staged_as_it_is() {
    let repo = Repo::new("utf8");
    let old = "one\ntwo\nthree\n".as_bytes();
    let new = "one\nperch\u{e9} \u{fffd}\nthree\n".as_bytes();
    repo.commit("f.txt", old);
    repo.write("f.txt", new);
    repo.write("new.txt", new);
    for (path, status) in [("f.txt", "M"), ("new.txt", "?")] {
        let (patch, offered) = repo.hunk(path, status, SelectedPatchMode::Stage);
        assert!(offered, "{path}");
        stage_hunk(repo.root(), &patch).expect("stage");
        assert_eq!(repo.git(&["show", &format!(":{path}")]), new);
    }
    let (patch, offered) = repo.hunk("f.txt", "M", SelectedPatchMode::Unstage);
    assert!(offered);
    unstage_hunk(repo.root(), &patch).expect("unstage");
    assert_eq!(repo.git(&["show", ":f.txt"]), old);
    let (patch, offered) = repo.hunk("f.txt", "M", SelectedPatchMode::Discard);
    assert!(offered);
    discard_hunk(repo.root(), &patch).expect("discard");
    assert_eq!(repo.state("f.txt").1, old);
}
