//! What opening a repository, a full refresh and the refresh every few seconds cost, with the git
//! processes each starts: on any repository, a large one to say something
//! (`scripts/bench_repos.py history` or `files`).
//!
//! `CTRLGIT_BENCH_REPO=<dir> cargo test --release -p ctrlgit-core --test bench_refresh -- --ignored --nocapture`
//!
//! Reads with no user or system git configuration, on Windows with the `core.fscache=true` Git for
//! Windows sets. With `CTRLGIT_BENCH_REFTABLE=1` it first makes a small repository of its own in
//! `CTRLGIT_BENCH_REPO`, an empty folder, whose references are in a reftable: git reads those.

mod common;

use ctrlgit_core::config::CtrlGitConfig;
use ctrlgit_core::git::inproc::forget_repository;
use ctrlgit_core::repo::{RefreshCursor, RefreshOutcome, refresh_repo_state};
use ctrlgit_core::{clear_git_command_log, get_git_command_log};
use std::time::{Duration, Instant};

const RUNS: usize = 15;

/// The median and the worst of `RUNS` runs of `read`, `before` each one left out, and the git
/// processes a run starts.
fn time(mut before: impl FnMut(), mut read: impl FnMut()) -> (Duration, Duration, f64) {
    before();
    read();
    clear_git_command_log();
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|_| {
            before();
            let started = Instant::now();
            read();
            started.elapsed()
        })
        .collect();
    let processes = get_git_command_log().len() as f64 / RUNS as f64;
    times.sort();
    (times[RUNS / 2], times[RUNS - 1], processes)
}

fn make_a_reftable(root: &std::path::Path) {
    std::fs::create_dir_all(root).expect("the folder");
    let git = |args: &[&str]| {
        let done = common::git()
            .args(args)
            .current_dir(root)
            .output()
            .expect("run git");
        assert!(
            done.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    };
    git(&["init", "-q", "--ref-format=reftable", "-b", "main"]);
    git(&["config", "user.name", "Bench"]);
    git(&["config", "user.email", "bench@example.invalid"]);
    git(&["config", "core.autocrlf", "false"]);
    for n in 0..20 {
        std::fs::write(root.join("a.txt"), format!("{n}\n")).expect("write a file");
        git(&["add", "."]);
        git(&["commit", "-q", "-m", &format!("commit {n}")]);
        git(&["branch", &format!("branch-{n}")]);
    }
}

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_refresh() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a repository (scripts/bench_repos.py history <dir>)");
    };
    let empty = std::env::temp_dir().join("ctrlgit_bench_refresh_gitconfig");
    let fscache = "[core]\n\tfscache = true\n";
    std::fs::write(&empty, if cfg!(windows) { fscache } else { "" }).expect("write the git config");
    // SAFETY: before any thread of this test binary reads the environment.
    unsafe {
        std::env::set_var("GIT_CONFIG_GLOBAL", &empty);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
    if std::env::var_os("CTRLGIT_BENCH_REFTABLE").is_some() {
        make_a_reftable(std::path::Path::new(&repo));
    }
    let root = std::fs::canonicalize(&repo).expect("the repository");
    let root = ctrlgit_core::git::discover::simplify_verbatim_path(root)
        .to_string_lossy()
        .to_string();
    let config = CtrlGitConfig::default();
    let read = |cursor: Option<&RefreshCursor>| {
        refresh_repo_state(&root, 1000, None, None, &config, cursor).expect("the refresh")
    };
    let mut last = None;
    for (what, forget) in [("opening", true), ("full refresh", false)] {
        let (median, worst, processes) = time(
            || {
                if forget {
                    forget_repository(&root);
                }
            },
            || last = Some(read(None)),
        );
        eprintln!("{what}: {median:.1?} median, {worst:.1?} worst, {processes:.1} git processes");
    }
    let (outcome, cursor) = last.expect("a refresh");
    let RefreshOutcome::Full(state) = outcome else {
        panic!("not a full read");
    };
    eprintln!(
        "({} rows, {} branches, {} changes)",
        state.rows.len(),
        state.branches.len() + state.remote_branches.len(),
        state.changes
    );
    let (median, worst, processes) = time(
        || {},
        || {
            let _ = read(Some(&cursor));
        },
    );
    eprintln!("tick: {median:.1?} median, {worst:.1?} worst, {processes:.1} git processes");
    // As after a stage or a commit: the index is read again, and looked at closer for a while.
    let index = std::path::Path::new(&root).join(".git/index");
    let (median, worst, processes) = time(
        || {
            let file = std::fs::File::options().write(true).open(&index);
            let now = std::time::SystemTime::now();
            file.and_then(|file| file.set_modified(now))
                .expect("touch the index");
        },
        || {
            let _ = read(None);
        },
    );
    eprintln!(
        "full refresh, the index just written: {median:.1?} median, {worst:.1?} worst, \
         {processes:.1} git processes"
    );
}
