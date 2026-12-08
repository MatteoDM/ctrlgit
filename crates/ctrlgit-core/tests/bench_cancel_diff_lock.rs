//! Whether *Cancel* during the working tree guard's read of a Hard Reset leaves `index.lock`
//! (roadmap: "Su Windows un `git diff` fermato con *Cancel* può lasciare `index.lock`"). The
//! guard's `git diff` refreshes the index when it finds files only touched (their time changed,
//! not their content), and holds `index.lock` while it does; on Windows *Cancel* kills it, and
//! `left_locks` does not count `diff` as a command that writes the index.
//!
//! Each run touches every tracked file (the time set to now, the content as it was), then reads
//! the guard of a Hard Reset to `HEAD~1` (`working_tree_preview`, the same git commands the
//! reset's job runs before `git reset`) inside `cancellable`, and sets the cancel flag after
//! `CTRLGIT_BENCH_CANCEL_MS` milliseconds (a list, default `100,250,500,1000,2000`): whether
//! `index.lock` is there afterwards, how old, and what the next command that writes the index
//! (`git update-index --refresh`) says. A left lock is removed after it is noted. First, one
//! uncancelled read of a touched tree says how long the refresh takes.
//!
//! The files' times change and the index is refreshed: use a clone you can lose.
//!
//! `CTRLGIT_BENCH_REPO=<clone> cargo test --release -p ctrlgit-core --test bench_cancel_diff_lock -- --ignored --nocapture`

mod common;

use ctrlgit_core::get_git_command_log;
use ctrlgit_core::git::exec::cancellable;
use ctrlgit_core::ops::{WorkingTreeAction, working_tree_preview};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

fn git(root: &Path, args: &[&str]) -> (bool, String) {
    let output = common::git()
        .current_dir(root)
        .args(args)
        .output()
        .expect("run git");
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

/// Sets the time of every file of `files` to now: the content stays.
fn touch(root: &Path, files: &[&str]) {
    let now = SystemTime::now();
    for file in files {
        if let Ok(handle) = std::fs::OpenOptions::new()
            .write(true)
            .open(root.join(file))
        {
            let _ = handle.set_modified(now);
        }
    }
}

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO, a clone that may be changed"]
fn bench_cancel_of_the_guard_read_and_index_lock() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a clone you can lose");
    };
    let root = Path::new(&repo);
    let root_str = root.to_string_lossy().into_owned();
    let lock = root.join(".git").join("index.lock");
    assert!(!lock.exists(), "index.lock is there before the benchmark");
    let delays: Vec<u64> = std::env::var("CTRLGIT_BENCH_CANCEL_MS")
        .unwrap_or_else(|_| "100,250,500,1000,2000".to_string())
        .split(',')
        .filter_map(|ms| ms.trim().parse().ok())
        .collect();
    let (_, listed) = git(root, &["ls-files", "-z"]);
    let files: Vec<&str> = listed.split('\0').filter(|f| !f.is_empty()).collect();
    let action = WorkingTreeAction::HardReset {
        commit: "HEAD~1".to_string(),
    };

    let started = Instant::now();
    touch(root, &files);
    eprintln!("{} files touched in {:.3?}", files.len(), started.elapsed());
    let started = Instant::now();
    let read = working_tree_preview(&root_str, &action);
    eprintln!(
        "uncancelled guard read of a touched tree: {:.3?} ({}), index.lock after it: {}",
        started.elapsed(),
        if read.is_ok() { "ok" } else { "failed" },
        lock.exists()
    );
    // The same read again, the index now refreshed: the read without the refresh.
    let started = Instant::now();
    let _ = working_tree_preview(&root_str, &action);
    eprintln!("the same read, index fresh: {:.3?}", started.elapsed());

    for delay in delays {
        touch(root, &files);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let root_read = root_str.clone();
        let action_read = action.clone();
        let started = Instant::now();
        let reader = std::thread::spawn(move || {
            cancellable(flag, || working_tree_preview(&root_read, &action_read))
        });
        std::thread::sleep(Duration::from_millis(delay));
        cancel.store(true, Ordering::SeqCst);
        let result = reader.join().expect("the read's thread");
        let ended = started.elapsed();
        // What git left, a moment after the end (Windows may still be closing the killed git).
        std::thread::sleep(Duration::from_millis(1500));
        let left = lock.exists();
        let age = std::fs::metadata(&lock)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok());
        let (next_ok, next_said) = git(root, &["update-index", "-q", "--refresh"]);
        let killed = get_git_command_log()
            .iter()
            .rev()
            .take(8)
            .filter(|c| !c.success)
            .count();
        eprintln!(
            "cancel after {delay} ms: the read ended after {ended:.3?} ({}), {killed} of the last \
             git commands failed; index.lock left: {left}{}; next `update-index --refresh`: {}",
            match &result {
                Ok(_) => "finished before the cancel".to_string(),
                Err(error) => format!(
                    "stopped: {}",
                    error.to_string().chars().take(80).collect::<String>()
                ),
            },
            age.map(|a| format!(" ({a:.1?} old)")).unwrap_or_default(),
            if next_ok {
                "ok".to_string()
            } else {
                format!(
                    "FAILED: {}",
                    next_said.trim().chars().take(120).collect::<String>()
                )
            }
        );
        if left {
            let _ = std::fs::remove_file(&lock);
        }
    }
    assert!(!lock.exists());
}
