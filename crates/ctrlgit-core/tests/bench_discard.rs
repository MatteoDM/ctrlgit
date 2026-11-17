//! What *Discard all* costs on a large repository with *Move discarded files to the bin* on:
//! `CTRLGIT_BENCH_MODIFIED` tracked files changed (default 20 000) and `CTRLGIT_BENCH_UNTRACKED`
//! new files in new folders (default 5 000), then `discard_all`, timed, and the git processes it
//! started. The bin is the tests' stand-in (a rename into a folder of the temp directory), so
//! this measures what runs before and after the system's bin, not the bin itself (the Windows
//! Recycle Bin, one `IFileOperation` for all the files, cannot be timed here).
//!
//! The repository is changed and then cleaned: use a clone you can lose, never a repository
//! with work in it.
//!
//! `CTRLGIT_BENCH_REPO=<clone> cargo test --release -p ctrlgit-core --test bench_discard -- --ignored --nocapture`

use ctrlgit_core::ops::discard_all;
use ctrlgit_core::{clear_git_command_log, get_git_command_log};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

fn count(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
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

    ctrlgit_core::trash::set_discard_to_trash(true);
    clear_git_command_log();
    let started = Instant::now();
    discard_all(&root.to_string_lossy()).expect("discard all");
    let took = started.elapsed();
    let commands = get_git_command_log();
    eprintln!("discard_all: {took:.2?}, {} git processes", commands.len());
    let status = git(root, &["status", "--porcelain"]);
    assert!(status.is_empty(), "the tree is clean after it: {status}");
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
