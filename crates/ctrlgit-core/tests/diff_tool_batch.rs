//! A diff tool git is set to (`difftool.<name>.cmd` or `.path`) that is a batch file, on
//! Windows: git's shell starts it through `cmd.exe` without quoting its arguments for
//! `cmd.exe`, so a file of the repository named `x&evil&.txt` ran the repository's `evil.bat`
//! (review 2026-11-18, phase 12). The tools of Settings go through CtrlGit's launcher (W1);
//! git's own are refused, with Settings named.
#![cfg(windows)]

mod common;

use ctrlgit_core::difftool::{DiffToolRange, resolve_diff_tool, run_diff_tool};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestArea(PathBuf);

impl TestArea {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_diff_tool_batch_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary area");
        Self(root)
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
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

/// A repository with a change to `x&evil&.txt` and an `evil.bat` that leaves `marker` behind;
/// a batch diff tool outside it. Returns the repository, the tool and the marker.
fn setup(area: &TestArea) -> (PathBuf, PathBuf, PathBuf) {
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    let marker = area.0.join("evil-ran.txt");
    std::fs::write(
        repo.join("evil.bat"),
        format!("@echo ran> \"{}\"\r\n", marker.display()),
    )
    .unwrap();
    std::fs::write(repo.join("x&evil&.txt"), "one\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "first"]);
    std::fs::write(repo.join("x&evil&.txt"), "two\n").unwrap();

    let tools = area.0.join("tools");
    std::fs::create_dir_all(&tools).unwrap();
    let tool = tools.join("compare.bat");
    std::fs::write(&tool, "@exit /b 0\r\n").unwrap();
    (repo, tool, marker)
}

fn slashes(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

#[test]
fn a_batch_file_git_is_set_to_compare_with_is_refused_and_runs_nothing() {
    // `cmd.exe` looks for a command in the current folder first, unless this is set (as some
    // tools that start this test do); the user's machine does not have it.
    // SAFETY: the only test of this binary.
    unsafe { std::env::remove_var("NoDefaultCurrentDirectoryInExePath") };
    let area = TestArea::new();
    let (repo, tool, marker) = setup(&area);
    let root = repo.to_str().unwrap();
    git(&repo, &["config", "diff.guitool", "batch"]);
    git(
        &repo,
        &[
            "config",
            "difftool.batch.cmd",
            &format!("\"{}\" \"$LOCAL\" \"$REMOTE\"", slashes(&tool)),
        ],
    );
    let file = vec!["x&evil&.txt".to_string()];
    let ran = run_diff_tool(root, "", &DiffToolRange::Unstaged, &file, false);
    assert!(
        !marker.exists(),
        "the repository's evil.bat ran through git's diff tool ({ran:?})"
    );
    let refusal = ran.expect_err("a batch file is refused").to_string();
    assert!(
        refusal.contains("difftool.batch.cmd")
            && refusal.contains("batch file")
            && refusal.contains("Settings → External Tools"),
        "{refusal}"
    );
    assert!(refusal.ends_with(&resolve_diff_tool(root, "").unwrap_err()));

    // Through mergetool.<name>.cmd, which git difftool falls back to, too.
    git(&repo, &["config", "--unset", "difftool.batch.cmd"]);
    git(
        &repo,
        &[
            "config",
            "mergetool.batch.cmd",
            &format!("{} \"$LOCAL\" \"$REMOTE\"", slashes(&tool)),
        ],
    );
    let refusal = resolve_diff_tool(root, "").unwrap_err();
    assert!(refusal.contains("mergetool.batch.cmd"), "{refusal}");

    // A tool git knows, given the path of a batch file.
    git(&repo, &["config", "--unset", "mergetool.batch.cmd"]);
    git(&repo, &["config", "diff.guitool", "kdiff3"]);
    git(
        &repo,
        &[
            "config",
            "difftool.kdiff3.path",
            &tool.display().to_string(),
        ],
    );
    let refusal = run_diff_tool(root, "", &DiffToolRange::Unstaged, &file, false)
        .unwrap_err()
        .to_string();
    assert!(refusal.contains("difftool.kdiff3.path"), "{refusal}");
    assert!(!marker.exists(), "nothing ran");

    // An .exe stays git's to run.
    git(
        &repo,
        &[
            "config",
            "difftool.kdiff3.path",
            "C:/Tools/KDiff3/kdiff3.exe",
        ],
    );
    assert!(resolve_diff_tool(root, "").is_ok());
}
