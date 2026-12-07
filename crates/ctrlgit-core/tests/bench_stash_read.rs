//! What the guard's read before a user's stash with the untracked files would cost (the
//! restructuring's residues, phase 4): the read the checkout's autostash makes before its `git
//! stash push --include-untracked` ([`WorkingTreeAction::CheckoutWithAutostash`], the whole
//! working tree, what *Stash* of the toolbar and *Quick stash all changes* stash), against the
//! stash itself: CtrlGit's `stash_push` (what the user waits for) and `git stash push -u` alone.
//! A read limited to the paths of *Quick Stash Files* reads no more than this one.
//!
//! The repository is made in the temp directory: `CTRLGIT_BENCH_FILES` tracked files (default
//! 5 000) in folders of 100, of which `CTRLGIT_BENCH_MODIFIED` (default 50) are changed and
//! `CTRLGIT_BENCH_UNTRACKED` (default 20) untracked files made before each round;
//! `CTRLGIT_BENCH_ROUNDS` rounds (default 9), medians printed. With `CTRLGIT_BENCH_REPO` a clone
//! you can lose is used instead (it is changed, stashed and popped back each round).
//!
//! `CTRLGIT_BENCH_FILES=50000 cargo test --release -p ctrlgit-core --test bench_stash_read -- --ignored --nocapture`

mod common;

use ctrlgit_core::ops::{WorkingTreeAction, stash_push, working_tree_preview};
use ctrlgit_core::{clear_git_command_log, get_git_command_log};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A repository of `files` tracked files in folders of 100, committed, in the temp directory.
fn made_repository(files: usize) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ctrlgit-bench-stash-{files}"));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("folder");
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["config", "user.email", "bench@example.com"]);
    git(&root, &["config", "user.name", "Bench"]);
    // CtrlGit's own git reads the system's configuration: Git for Windows' `core.autocrlf=true`
    // would show every file of an LF checkout as changed.
    git(&root, &["config", "core.autocrlf", "false"]);
    for i in 0..files {
        let dir = root.join(format!("src/d{:04}", i / 100));
        fs::create_dir_all(&dir).expect("folder");
        fs::write(
            dir.join(format!("f{i}.txt")),
            format!("file {i}\nsome text\n"),
        )
        .expect("file");
    }
    fs::write(root.join(".gitignore"), "*.log\nbuild/\n").expect("gitignore");
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "files"]);
    root
}

/// Changes `modified` tracked files and makes `untracked` new files, some in a new folder: what a
/// stash with the untracked files takes.
fn make_changes(root: &Path, modified: usize, untracked: usize, round: usize) {
    let tracked = git(root, &["ls-files", "-z"]);
    let files: Vec<&str> = tracked.split('\0').filter(|f| !f.is_empty()).collect();
    let step = (files.len() / modified.max(1)).max(1);
    for file in files.iter().step_by(step).take(modified) {
        let path = root.join(file);
        if let Ok(mut text) = fs::read(&path) {
            text.extend_from_slice(format!("\nbench change {round}\n").as_bytes());
            fs::write(&path, text).expect("change");
        }
    }
    let dir = root.join("bench-untracked");
    fs::create_dir_all(&dir).expect("folder");
    for i in 0..untracked {
        fs::write(dir.join(format!("u{i}.txt")), "new\n").expect("file");
    }
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

#[test]
#[ignore = "a benchmark: makes a large repository in the temp directory"]
fn bench_stash_read() {
    let files = count("CTRLGIT_BENCH_FILES", 5_000);
    let modified = count("CTRLGIT_BENCH_MODIFIED", 50);
    let untracked = count("CTRLGIT_BENCH_UNTRACKED", 20);
    let rounds = count("CTRLGIT_BENCH_ROUNDS", 9).max(1);
    let (root, made) = match std::env::var_os("CTRLGIT_BENCH_REPO") {
        Some(repo) => (PathBuf::from(repo), false),
        None => {
            let started = Instant::now();
            let root = made_repository(files);
            eprintln!("made {files} files in {:.1?}", started.elapsed());
            (root, true)
        }
    };
    let text = root.to_string_lossy().to_string();
    let tracked = git(&root, &["ls-files"]).lines().count();
    // One round first, not counted: the caches of the file system and of the index warm up.
    let (mut reads, mut stashes, mut bare) = (Vec::new(), Vec::new(), Vec::new());
    let mut processes = 0;
    for round in 0..=rounds {
        make_changes(&root, modified, untracked, round);
        clear_git_command_log();
        let started = Instant::now();
        let preview = working_tree_preview(&text, &WorkingTreeAction::CheckoutWithAutostash)
            .expect("the read");
        let read = started.elapsed();
        processes = get_git_command_log().len();
        assert!(preview.refusal.is_none(), "nothing in the way: {preview:?}");

        let started = Instant::now();
        stash_push(&text, None, false, Some("bench")).expect("stash");
        let stash = started.elapsed();
        git(&root, &["stash", "pop", "-q"]);

        let started = Instant::now();
        git(&root, &["stash", "push", "-q", "-u", "-m", "bench"]);
        let alone = started.elapsed();
        git(&root, &["stash", "pop", "-q"]);
        if round > 0 {
            reads.push(read);
            stashes.push(stash);
            bare.push(alone);
        }
    }
    // Back as it was: the changes of the rounds are dropped.
    git(&root, &["reset", "-q", "--hard"]);
    git(&root, &["clean", "-q", "-fd"]);
    let (read, stash, alone) = (median(reads), median(stashes), median(bare));
    eprintln!(
        "{tracked} tracked files, {modified} changed, {untracked} untracked, {rounds} rounds (medians):\n  \
         the guard's read  {read:>9.1?}  ({processes} git processes)\n  \
         stash_push         {stash:>9.1?}  (the read adds {:.0}%)\n  \
         git stash push -u  {alone:>9.1?}  (the read adds {:.0}%)",
        100.0 * read.as_secs_f64() / stash.as_secs_f64(),
        100.0 * read.as_secs_f64() / alone.as_secs_f64(),
    );
    if made {
        let _ = fs::remove_dir_all(&root);
    }
}
