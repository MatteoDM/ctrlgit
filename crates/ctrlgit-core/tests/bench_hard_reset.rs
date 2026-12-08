//! What the working tree's guard costs a Hard Reset on a large repository: the question's read
//! (`working_tree_preview` of `WorkingTreeAction::HardReset`, on a thread in the app) and the
//! reset confirmed after it (`hard_reset_asked`, the guard's read again, then `git reset
//! --hard`), each timed, with the git processes it started. The state before each run is the one
//! the release review of 2026-12-06 measured on the Windows node: `CTRLGIT_BENCH_MODIFIED`
//! tracked files changed (default 20), `CTRLGIT_BENCH_STAGED` of them staged (default 5),
//! `CTRLGIT_BENCH_UNTRACKED` untracked files (default 10), and the reset goes to the commit
//! before `HEAD`. *Move discarded files to the bin* is off (the bin's own cost is
//! `bench_discard`'s). `CTRLGIT_BENCH_RUNS` runs (default 5), medians and maxima.
//!
//! The repository is reset and cleaned before each run and at the end, back to the `HEAD` it
//! had, without the changes it had: use a clone you can lose, never a repository with work in
//! it (e.g. `scripts/bench_repos.py files <dir>`, 100 000 files).
//!
//! `CTRLGIT_BENCH_REPO=<clone> cargo test --release -p ctrlgit-core --test bench_hard_reset -- --ignored --nocapture`

mod common;

use ctrlgit_core::ops::{WorkingTreeAction, hard_reset_asked, working_tree_preview};
use ctrlgit_core::{GitCommandLogEntry, clear_git_command_log, get_git_command_log};
use std::fs;
use std::path::Path;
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

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort();
    values[values.len() / 2]
}

fn show(commands: &[GitCommandLogEntry]) {
    for command in commands {
        let text: String = command.command.chars().take(110).collect();
        eprintln!("    {:>6} ms  {text}", command.duration_ms);
    }
}

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO, a clone that may be changed"]
fn bench_hard_reset_guard() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a clone you can lose");
    };
    let root = Path::new(&repo);
    let root_str = root.to_string_lossy().into_owned();
    let modified = count("CTRLGIT_BENCH_MODIFIED", 20);
    let staged = count("CTRLGIT_BENCH_STAGED", 5).min(modified);
    let untracked = count("CTRLGIT_BENCH_UNTRACKED", 10);
    let runs = count("CTRLGIT_BENCH_RUNS", 5).max(1);
    let head = git(root, &["rev-parse", "HEAD"]).trim().to_string();
    let target = git(root, &["rev-parse", "HEAD~1"]).trim().to_string();
    let tracked = git(root, &["ls-files", "-z"]);
    let files: Vec<&str> = tracked.split('\0').filter(|f| !f.is_empty()).collect();
    let step = (files.len() / modified.max(1)).max(1);
    let chosen: Vec<&str> = files.iter().step_by(step).take(modified).copied().collect();
    eprintln!(
        "{} tracked files; each run: {} changed, {staged} of them staged, {untracked} untracked; \
         reset from {} to {}",
        files.len(),
        chosen.len(),
        &head[..10],
        &target[..10]
    );
    ctrlgit_core::trash::set_discard_to_trash(false);

    let (mut questions, mut resets, mut totals) = (Vec::new(), Vec::new(), Vec::new());
    let (mut question_processes, mut reset_processes) = (0, 0);
    for run in 1..=runs {
        // Untimed: back to `HEAD`, then the changes.
        git(root, &["reset", "-q", "--hard", &head]);
        git(root, &["clean", "-fdq"]);
        for file in &chosen {
            let path = root.join(file);
            let mut text = fs::read(&path).expect("read a tracked file");
            text.extend_from_slice(b"bench change\n");
            fs::write(&path, text).expect("change a tracked file");
        }
        let mut add = vec!["add", "--"];
        add.extend(chosen.iter().take(staged));
        git(root, &add);
        for i in 0..untracked {
            let dir = root.join(Path::new(chosen[i % chosen.len().max(1)]).parent().unwrap());
            fs::write(dir.join(format!("bench_untracked_{i}.txt")), "new\n").expect("file");
        }

        clear_git_command_log();
        let started = Instant::now();
        let shown = working_tree_preview(
            &root_str,
            &WorkingTreeAction::HardReset {
                commit: target.clone(),
            },
        )
        .expect("the question's read");
        let question = started.elapsed();
        let asked = get_git_command_log();
        clear_git_command_log();
        let started_reset = Instant::now();
        hard_reset_asked(&root_str, &target, &shown).expect("the reset");
        let reset = started_reset.elapsed();
        let ran = get_git_command_log();
        let now = git(root, &["rev-parse", "HEAD"]);
        assert_eq!(now.trim(), target, "HEAD moved to the commit before");
        eprintln!(
            "run {run}: question {question:.3?} ({} git processes, {} named), reset {reset:.3?} \
             ({} git processes), {:.3?} in all",
            asked.len(),
            shown.lost.len() + shown.lost_staged.len(),
            ran.len(),
            question + reset
        );
        if run == runs {
            eprintln!("  the question's git processes:");
            show(&asked);
            eprintln!("  the reset's git processes:");
            show(&ran);
        }
        question_processes = asked.len();
        reset_processes = ran.len();
        questions.push(question);
        resets.push(reset);
        totals.push(question + reset);
    }
    git(root, &["reset", "-q", "--hard", &head]);
    git(root, &["clean", "-fdq"]);
    eprintln!(
        "median of {runs}: question {:.3?} (max {:.3?}), reset {:.3?} (max {:.3?}), in all {:.3?} \
         (max {:.3?}); git processes {question_processes} + {reset_processes}",
        median(questions.clone()),
        questions.iter().max().unwrap(),
        median(resets.clone()),
        resets.iter().max().unwrap(),
        median(totals.clone()),
        totals.iter().max().unwrap(),
    );
}
