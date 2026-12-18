//! The folder with no hooks (`core.hooksPath`) CtrlGit gives a rebase, cherry-pick or revert
//! when hooks are skipped, on Windows: one of its own per process, in the temporary folder. A
//! file of its own: the folder is made once per process, and this test needs to make it.
#![cfg(windows)]

mod common;

use ctrlgit_core::git::exec::no_hooks_dir;
use std::path::PathBuf;
use std::process::Command;

const CHILD: &str = "CTRLGIT_NO_HOOKS_CHILD_REPORT";

/// Review 2026-11-18, phase 12: every process left its `ctrlgit-no-hooks-*` folder behind in
/// `%TEMP%` (one per session of the app, two per test suite). The folders of processes gone are
/// removed when a process makes its own, its own when it ends; never one of a process alive,
/// nor one with something in it.
#[test]
fn the_no_hooks_folders_of_processes_gone_are_removed() {
    if let Some(report) = std::env::var_os(CHILD) {
        // The child: makes its folder, says where, and ends without removing it.
        let dir = no_hooks_dir().expect("a folder with no hooks");
        std::fs::write(report, dir.to_string_lossy().as_bytes()).unwrap();
        return;
    }
    let temp = std::env::temp_dir();
    let report = temp.join(format!("ctrlgit_no_hooks_report_{}", std::process::id()));
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "the_no_hooks_folders_of_processes_gone_are_removed",
            "--test-threads=1",
        ])
        .env(CHILD, &report)
        .spawn()
        .expect("start the child");
    let gone = child.id();
    assert!(child.wait().unwrap().success(), "the child failed");
    let left = PathBuf::from(std::fs::read_to_string(&report).expect("the child reported"));
    let _ = std::fs::remove_file(&report);
    assert!(left.is_dir(), "the child's folder {left:?}");

    // One of this process, alive, and one of the process gone with something put in it.
    let alive = temp.join(format!("ctrlgit-no-hooks-{}-1-0", std::process::id()));
    std::fs::create_dir_all(&alive).unwrap();
    let not_empty = temp.join(format!("ctrlgit-no-hooks-{gone}-2-0"));
    std::fs::create_dir_all(&not_empty).unwrap();
    std::fs::write(not_empty.join("pre-rebase"), "exit 1\n").unwrap();

    let mine = no_hooks_dir()
        .expect("a folder with no hooks")
        .to_path_buf();
    let removed = !left.exists();
    let kept = (alive.is_dir(), not_empty.is_dir(), mine.is_dir());
    let _ = std::fs::remove_dir_all(&alive);
    let _ = std::fs::remove_dir_all(&not_empty);
    let _ = std::fs::remove_dir(&left);
    assert!(
        removed,
        "the folder of the process gone is still there: {left:?}"
    );
    assert_eq!(
        kept,
        (true, true, true),
        "alive, not empty, this process's own"
    );

    // Its own, when the app closes.
    ctrlgit_core::git::exec::remove_no_hooks_dir();
    assert!(!mine.exists(), "{mine:?}");
}
