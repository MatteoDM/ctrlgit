//! What *Discard all* costs on a large repository with *Move discarded files to the bin* on:
//! `CTRLGIT_BENCH_MODIFIED` tracked files changed (default 20 000) and `CTRLGIT_BENCH_UNTRACKED`
//! new files in new folders (default 5 000), then `discard_all`, timed, and the git processes it
//! started. The bin is the tests' stand-in (a rename into a folder of the temp directory), so
//! this measures what runs before and after the system's bin, not the bin itself; with
//! `CTRLGIT_BENCH_SYSTEM_BIN=1` it is the system's bin (on Windows the Recycle Bin, one
//! `IFileOperation` for all the files), which keeps what it is given: empty it afterwards. Then
//! run `bench_discard_all` alone: the other benchmarks of this file refuse to run.
//!
//! The repository is changed and then cleaned: use a clone you can lose, never a repository
//! with work in it.
//!
//! `CTRLGIT_BENCH_REPO=<clone> cargo test --release -p ctrlgit-core --test bench_discard bench_discard_all -- --ignored --nocapture --exact`

mod common;

use ctrlgit_core::ops::discard_all;
use ctrlgit_core::{clear_git_command_log, get_git_command_log};
use std::fs;
use std::path::Path;
use std::time::Instant;

fn count(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .current_dir(root)
        .args(args)
        .output()
        .expect("run git");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO, a clone that may be changed"]
fn bench_discard_all() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a clone you can lose");
    };
    let root = Path::new(&repo);
    let modified = count("CTRLGIT_BENCH_MODIFIED", 20_000);
    let untracked = count("CTRLGIT_BENCH_UNTRACKED", 5_000);
    let tracked = git(root, &["ls-files", "-z"]);
    let files: Vec<&str> = tracked.split('\0').filter(|f| !f.is_empty()).collect();
    let step = (files.len() / modified.max(1)).max(1);
    let mut changed = 0;
    for file in files.iter().step_by(step).take(modified) {
        let path = root.join(file);
        if let Ok(mut text) = fs::read(&path) {
            text.extend_from_slice(b"\nbench change\n");
            if fs::write(&path, text).is_ok() {
                changed += 1;
            }
        }
    }
    for i in 0..untracked {
        let dir = root.join(format!("bench-untracked/d{}", i % 200));
        fs::create_dir_all(&dir).expect("folder");
        fs::write(dir.join(format!("f{i}.txt")), "new\n").expect("file");
    }
    eprintln!("changed {changed} tracked files, created {untracked} untracked ones");

    // `CTRLGIT_BENCH_SYSTEM_BIN=1`: the system's bin, as the app's window uses it (on Windows
    // the user's Recycle Bin, which keeps every file: empty it by hand afterwards).
    let system_bin = system_bin_asked();
    if system_bin {
        ctrlgit_core::trash::use_system_trash();
    }
    ctrlgit_core::trash::set_discard_to_trash(true);
    clear_git_command_log();
    let started = Instant::now();
    let done = discard_all(&root.to_string_lossy());
    let took = started.elapsed();
    let commands = get_git_command_log();
    let status = git(root, &["status", "--porcelain"]);
    if let Err(error) = done {
        assert!(system_bin, "discard all: {error}");
        // The system's bin refused: what is said, and what is still changed. The bin may hold
        // part of the files: clean the clone and empty the bin by hand.
        eprintln!(
            "discard_all refused after {took:.2?}, {} git processes: {error}\nstill changed: {} entries (clean the clone and the bin by hand)",
            commands.len(),
            status.lines().count()
        );
        return;
    }
    eprintln!("discard_all: {took:.2?}, {} git processes", commands.len());
    // Where the time goes: each git command, and what CtrlGit did between them.
    let git_ms: u64 = commands.iter().map(|c| c.duration_ms).sum();
    for command in &commands {
        let text: String = command.command.chars().take(100).collect();
        eprintln!("  {:>6} ms  {text}", command.duration_ms);
    }
    eprintln!(
        "  git {git_ms} ms in all, the rest ({} ms) in CtrlGit's own reads and the bin",
        took.as_millis().saturating_sub(u128::from(git_ms))
    );
    assert!(status.is_empty(), "the tree is clean after it: {status}");
    if system_bin {
        return;
    }
    let bin = ctrlgit_core::trash::stand_in_folder();
    let binned: usize = fs::read_dir(&bin)
        .map(|operations| {
            operations
                .flatten()
                .map(|op| fs::read_dir(op.path()).map_or(0, |files| files.count()))
                .sum()
        })
        .unwrap_or(0);
    eprintln!("moved to the stand-in bin: {binned} entries");
    let _ = fs::remove_dir_all(&bin);
}

/// Whether `CTRLGIT_BENCH_SYSTEM_BIN=1` asks for the system's bin (any other value does not).
fn system_bin_asked() -> bool {
    std::env::var("CTRLGIT_BENCH_SYSTEM_BIN").as_deref() == Ok("1")
}

/// The benchmarks other than `bench_discard_all` never use the system's bin: the switch is
/// process-wide, and they would fill the user's bin.
fn refuse_the_system_bin() {
    assert!(
        !system_bin_asked(),
        "CTRLGIT_BENCH_SYSTEM_BIN=1 is for bench_discard_all alone: run it with --exact"
    );
}

/// Changes `modified` tracked files of `root` and makes `untracked` new files in 200 new
/// folders, plus one file in each of `bench-loose-*`: the state a discard is timed on.
fn make_changes(root: &Path, modified: usize, untracked: usize) {
    let tracked = git(root, &["ls-files", "-z"]);
    let files: Vec<&str> = tracked.split('\0').filter(|f| !f.is_empty()).collect();
    let step = (files.len() / modified.max(1)).max(1);
    for file in files.iter().step_by(step).take(modified) {
        let path = root.join(file);
        if let Ok(mut text) = fs::read(&path) {
            text.extend_from_slice(b"\nbench change\n");
            let _ = fs::write(&path, text);
        }
    }
    // `CTRLGIT_BENCH_UNTRACKED_FOLDERS` folders (default 200; 1 for a `venv/` of its own).
    let folders = count("CTRLGIT_BENCH_UNTRACKED_FOLDERS", 200).max(1);
    for i in 0..untracked {
        let dir = root.join(format!("bench-untracked/d{}", i % folders));
        fs::create_dir_all(&dir).expect("folder");
        fs::write(dir.join(format!("f{i}.txt")), "new\n").expect("file");
    }
}

/// What a discard's confirmation costs between the click and the question complete (the guard's
/// read, `ops::working_tree_preview`, on its thread), and what the discard costs once confirmed
/// (it reads again before its first command), against the discard without a question: *Discard
/// all changes*, *Discard all* of the unstaged list and a discard of 20 files and a folder, with
/// the bin off and on. Each read is timed three times (the median printed) with the git
/// processes it starts. The repository is changed and cleaned: a clone you can lose.
///
/// `CTRLGIT_BENCH_REPO=<clone> cargo test --release -p ctrlgit-core --test bench_discard bench_discard_confirmation -- --ignored --nocapture`
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO, a clone that may be changed"]
fn bench_discard_confirmation() {
    use ctrlgit_core::ops::{WorkingTreeAction, working_tree_preview};
    refuse_the_system_bin();
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a clone you can lose");
    };
    let root = Path::new(&repo);
    let root_str = root.to_string_lossy().to_string();
    let modified = count("CTRLGIT_BENCH_MODIFIED", 5_000);
    let untracked = count("CTRLGIT_BENCH_UNTRACKED", 2_000);
    let rows = || -> Vec<ctrlgit_core::types::FileChange> {
        git(
            root,
            &["status", "--porcelain=v1", "-z", "--untracked-files=normal"],
        )
        .split('\0')
        .filter(|entry| entry.len() > 3)
        .map(|entry| ctrlgit_core::types::FileChange {
            status: if entry.starts_with('?') {
                "?".to_string()
            } else {
                entry[1..2].trim().to_string()
            },
            path: entry[3..].to_string(),
            old_path: None,
        })
        .collect()
    };
    let median = |mut times: Vec<std::time::Duration>| {
        times.sort();
        times[times.len() / 2]
    };
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        make_changes(root, modified, untracked);
        let list = rows();
        let some_files: Vec<String> = list
            .iter()
            .filter(|row| row.status != "?")
            .take(20)
            .map(|row| row.path.clone())
            .chain(["bench-untracked/".to_string()])
            .collect();
        eprintln!(
            "bin {}: {} rows ({modified} changed, {untracked} untracked)",
            if bin { "on" } else { "off" },
            list.len()
        );
        for (name, action) in [
            ("Discard all changes", WorkingTreeAction::DiscardAll),
            (
                "Discard all of the unstaged list",
                WorkingTreeAction::DiscardUnstagedChanges(list.clone()),
            ),
            (
                "Discard of 20 files and a folder",
                WorkingTreeAction::DiscardUnstagedFiles(some_files.clone()),
            ),
        ] {
            let mut times = Vec::new();
            let mut processes = 0;
            let mut lost = 0;
            for _ in 0..3 {
                clear_git_command_log();
                let started = Instant::now();
                let preview = working_tree_preview(&root_str, &action).expect("the preview");
                times.push(started.elapsed());
                processes = get_git_command_log().len();
                lost = preview.lost.len();
            }
            eprintln!(
                "  click to the question complete, {name}: {:.1?} (median of 3), {processes} git \
                 processes, {lost} paths lost",
                median(times)
            );
        }
        // The discard confirmed: it reads again, then runs.
        let shown =
            working_tree_preview(&root_str, &WorkingTreeAction::DiscardAll).expect("the preview");
        clear_git_command_log();
        let started = Instant::now();
        let done = ctrlgit_core::ops::discard_all_asked(&root_str, &shown);
        let took = started.elapsed();
        assert!(done.is_ok(), "{done:?}");
        eprintln!(
            "  Discard all changes, confirmed: {took:.2?}, {} git processes",
            get_git_command_log().len()
        );
        make_changes(root, modified, untracked);
        clear_git_command_log();
        let started = Instant::now();
        discard_all(&root_str).expect("discard all");
        eprintln!(
            "  Discard all changes, no question: {:.2?}, {} git processes",
            started.elapsed(),
            get_git_command_log().len()
        );
        make_changes(root, modified, untracked);
        let list = rows();
        clear_git_command_log();
        let started = Instant::now();
        ctrlgit_core::ops::discard_unstaged_changes(&root_str, &list).expect("discard unstaged");
        eprintln!(
            "  Discard all of the unstaged list, no question: {:.2?}, {} git processes",
            started.elapsed(),
            get_git_command_log().len()
        );
        make_changes(root, modified, untracked);
        let some: Vec<String> = rows()
            .iter()
            .filter(|row| row.status != "?")
            .take(20)
            .map(|row| row.path.clone())
            .chain(["bench-untracked/".to_string()])
            .collect();
        clear_git_command_log();
        let started = Instant::now();
        ctrlgit_core::ops::discard_unstaged_files(&root_str, &some).expect("discard files");
        eprintln!(
            "  Discard of 20 files and a folder, no question: {:.2?}, {} git processes",
            started.elapsed(),
            get_git_command_log().len()
        );
        discard_all(&root_str).expect("clean up");
        let status = git(root, &["status", "--porcelain"]);
        assert!(status.is_empty(), "the tree is clean after it: {status}");
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    }
    ctrlgit_core::trash::set_discard_to_trash(false);
}

/// What the check of a confirmed discard costs with many paths (counter-review of phase 2): a
/// preview of `CTRLGIT_BENCH_PATHS` lost paths (default 50 000, in 500 folders) checked against
/// the same read (`WorkingTreePreview::check_still`), and, on `CTRLGIT_BENCH_REPO` when set, the
/// read of a discard of every tracked file changed (`CTRLGIT_BENCH_MODIFIED`, default 20 000),
/// given one by one, and that discard confirmed. Nothing is changed but the clone's files.
///
/// `CTRLGIT_BENCH_REPO=<clone> cargo test --release -p ctrlgit-core --test bench_discard bench_discard_many_paths -- --ignored --nocapture`
#[test]
#[ignore = "a benchmark"]
fn bench_discard_many_paths() {
    use ctrlgit_core::ops::{WorkingTreeAction, WorkingTreePreview, working_tree_preview};
    refuse_the_system_bin();
    let paths = count("CTRLGIT_BENCH_PATHS", 50_000);
    let lost: Vec<String> = (0..paths)
        .map(|i| format!("src/d{:03}/file_{i:06}.txt", i % 500))
        .collect();
    let mut sorted = lost.clone();
    sorted.sort();
    let shown = WorkingTreePreview {
        lost: sorted.clone(),
        ..WorkingTreePreview::default()
    };
    let now = shown.clone();
    let started = Instant::now();
    shown
        .check_still(&now, "Nothing was discarded")
        .expect("the same read");
    eprintln!(
        "check of {paths} lost paths against the same read: {:.1?}",
        started.elapsed()
    );
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    let root = Path::new(&repo);
    let root_str = root.to_string_lossy().to_string();
    let modified = count("CTRLGIT_BENCH_MODIFIED", 20_000);
    make_changes(root, modified, 0);
    let selection: Vec<String> = git(root, &["diff", "--name-only", "-z"])
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect();
    let action = WorkingTreeAction::DiscardUnstagedFiles(selection.clone());
    let started = Instant::now();
    let preview = working_tree_preview(&root_str, &action).expect("the preview");
    eprintln!(
        "read of a discard of {} files given one by one: {:.1?}",
        selection.len(),
        started.elapsed()
    );
    let started = Instant::now();
    ctrlgit_core::ops::discard_unstaged_files_asked(&root_str, &selection, &preview)
        .expect("discarded");
    eprintln!("that discard, confirmed: {:.2?}", started.elapsed());
}
