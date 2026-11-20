//! With a sparse index (`index.sparse`), the refresh's status is read by the faster of the
//! in-process reader and `git status`, timed in that repository; without it, always in process,
//! git's file system monitor on or not: CtrlGit's git never asks it. Either way the output is
//! git's. In its own test binary: the git command log and the timings are global to the process.
//!
//! `core.fsmonitor` points at a hook that doesn't exist, so no daemon is started by the tests:
//! git would count the monitor as on, say it can't run the hook and scan everything.

use ctrlgit_core::get_git_command_log;
use ctrlgit_core::git::status_choice::{self, Reader};
use ctrlgit_core::repo::working_status;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_status_choice_{name}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "T"),
        ("user.email", "t@example.invalid"),
        ("core.autocrlf", "false"),
    ] {
        git(&dir, &["config", key, value]);
    }
    std::fs::write(dir.join("a.txt"), "a\n").unwrap();
    std::fs::write(dir.join("b.txt"), "b\n").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "base"]);
    std::fs::write(dir.join("a.txt"), "a changed\n").unwrap();
    std::fs::write(dir.join("new.txt"), "new\n").unwrap();
    dir
}

/// The log's last entry, to count what runs after it (the tests share the log, so none clears it).
fn mark() -> u64 {
    get_git_command_log().last().map_or(0, |e| e.id)
}

/// The git commands run in `dir` since `since` whose words contain `words`.
fn runs(dir: &Path, since: u64, words: &str) -> usize {
    let name = dir.file_name().unwrap().to_string_lossy().to_string();
    get_git_command_log()
        .iter()
        .filter(|e| e.id > since && e.repo_path.contains(&name) && e.command.contains(words))
        .count()
}

#[test]
fn a_sparse_index_status_is_read_by_the_faster_reader_and_is_always_gits() {
    let dir = repo("sparse_index");
    let root = dir.to_str().unwrap();
    git(&dir, &["config", "index.sparse", "true"]);
    let expected = git(
        &dir,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=dirty",
        ],
    );
    status_choice::forget(Some(root));

    // First read: in process, timed.
    let since = mark();
    assert_eq!(working_status(root).unwrap(), expected);
    assert_eq!(runs(&dir, since, "status --porcelain"), 0);
    assert!(status_choice::times(root).0.is_some());

    // Second read: git, timed; its setting read in process, so one git process.
    let since = mark();
    assert_eq!(working_status(root).unwrap(), expected);
    assert_eq!(runs(&dir, since, "status --porcelain"), 1);
    assert_eq!(
        runs(&dir, since, "config --get"),
        0,
        "status.showUntrackedFiles read in process"
    );
    assert_eq!(
        get_git_command_log().len(),
        1,
        "{:?}",
        get_git_command_log()
    );
    assert!(status_choice::times(root).1.is_some());

    // Git much faster here: it reads, except for the in-process probe every PROBE_EVERY reads.
    for _ in 0..8 {
        status_choice::record(root, Reader::Git, Duration::from_micros(1));
        status_choice::record(root, Reader::InProcess, Duration::from_secs(5));
    }
    let since = mark();
    let reads = status_choice::PROBE_EVERY as usize;
    for _ in 0..reads {
        assert_eq!(working_status(root).unwrap(), expected);
    }
    assert_eq!(
        runs(&dir, since, "status --porcelain"),
        reads - 1,
        "one probe in process"
    );

    // In process much faster: git only for its probe.
    status_choice::forget(Some(root));
    for _ in 0..8 {
        status_choice::record(root, Reader::Git, Duration::from_secs(5));
        status_choice::record(root, Reader::InProcess, Duration::from_micros(1));
    }
    let since = mark();
    for _ in 0..reads {
        assert_eq!(working_status(root).unwrap(), expected);
    }
    assert_eq!(
        runs(&dir, since, "status --porcelain"),
        1,
        "one probe with git"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_sparse_index_the_status_is_always_read_in_process_monitor_or_not() {
    let dir = repo("monitored");
    let root = dir.to_str().unwrap();
    git(&dir, &["config", "core.fsmonitor", "./no-such-hook"]);
    status_choice::forget(Some(root));
    let since = mark();
    for _ in 0..status_choice::PROBE_EVERY * 2 {
        working_status(root).unwrap();
    }
    assert_eq!(
        runs(&dir, since, "status --porcelain"),
        0,
        "{:?}",
        get_git_command_log()
    );
    assert_eq!(
        status_choice::times(root),
        (None, None),
        "nothing timed without a sparse index"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
