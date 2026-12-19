//! What the refresh's working-tree status costs on a large repository: the in-process read
//! against `git status`, and how many git processes a refresh's status starts. Built for the
//! sparse checkouts (`scripts/bench_repos.py sparse`), works on any repository:
//!
//! `CTRLGIT_BENCH_REPO=<dir> cargo test --release -p ctrlgit-core --test bench_status -- --ignored --nocapture`
//!
//! Like the UI benchmarks it reads with no user or system git configuration (on Windows with the
//! `core.fscache=true` Git for Windows sets), unless
//! `CTRLGIT_BENCH_USER_CONFIG=1`.

mod common;

use ctrlgit_core::git::exec::git_exec;
use ctrlgit_core::git::{inproc, parse::STATUS_ARGS};
use ctrlgit_core::repo::working_status;
use ctrlgit_core::{clear_git_command_log, get_git_command_log};
use std::time::{Duration, Instant};

const RUNS: usize = 15;

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

fn time(mut read: impl FnMut()) -> Duration {
    read(); // warm: the first read opens the repository and fills the OS cache
    median(
        (0..RUNS)
            .map(|_| {
                let started = Instant::now();
                read();
                started.elapsed()
            })
            .collect(),
    )
}

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_status() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a repository (scripts/bench_repos.py sparse <dir>)");
    };
    let root = repo.to_string_lossy().to_string();
    if std::env::var_os("CTRLGIT_BENCH_USER_CONFIG").is_none() {
        let empty = std::env::temp_dir().join("ctrlgit_bench_status_gitconfig");
        // Git for Windows' own system setting: without it `git status` asks for each file, some
        // twenty times slower, and the comparison says nothing.
        let fscache = "[core]\n\tfscache = true\n";
        std::fs::write(&empty, if cfg!(windows) { fscache } else { "" })
            .expect("write the git config");
        // SAFETY: before any thread of this test binary reads the environment.
        unsafe {
            std::env::set_var("GIT_CONFIG_GLOBAL", &empty);
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        }
    }

    let git = git_exec(&root, STATUS_ARGS).expect("git status");
    match inproc::status_porcelain(&root) {
        Ok(ours) => {
            assert_eq!(ours, git, "in-process status (left) vs git (right)");
            eprintln!("status read in process");
        }
        Err(e) => eprintln!("in-process status declines: {e}"),
    }

    clear_git_command_log();
    let refresh = time(|| {
        working_status(&root).expect("status");
    });
    let processes = get_git_command_log().len() as f64 / (RUNS + 1) as f64;
    let with_git = time(|| {
        git_exec(&root, STATUS_ARGS).expect("git status");
    });
    eprintln!(
        "refresh status: {refresh:.1?} median, {processes:.1} git processes each; \
         `git status` alone: {with_git:.1?} median ({} entries listed)",
        git.split('\0').filter(|e| !e.is_empty()).count()
    );
    // QA17 of the quality page: at most 1.2 times git's own, on the same machine. Under 20 ms the
    // ratio says only how loaded it is.
    assert!(
        with_git < Duration::from_millis(20) || refresh <= with_git.mul_f64(1.2),
        "QA17: the status read takes {refresh:.1?}, over 1.2 x {with_git:.1?} of `git status`"
    );
    // The reads that time the reader not in use come every PROBE_EVERY reads, which a median
    // leaves out: the mean of three rounds of them counts them.
    let reads = 3 * ctrlgit_core::git::status_choice::PROBE_EVERY;
    let started = Instant::now();
    for _ in 0..reads {
        working_status(&root).expect("status");
    }
    eprintln!(
        "refresh status over {reads} reads, the probes included: {:.1?} mean",
        started.elapsed() / reads
    );
    // With a sparse index (`index.sparse`), the refresh times both readers and keeps the faster.
    if let (Some(in_process), Some(with_git)) = ctrlgit_core::git::status_choice::times(&root) {
        eprintln!(
            "sparse index: in process {in_process:.1?}, git status {with_git:.1?} (averages the \
             refresh chose from)"
        );
    }
}

/// What the question of a Restore reads before it asks (`app/restore_file.rs`, on a thread): the
/// status of the file (`ops::uncommitted_paths`, before 02/12/2026 the whole read) and its marks
/// (`ops::marked_paths`, the index in process). `CTRLGIT_BENCH_PATH` names the file (`Makefile`
/// by default).
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_restore_question() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a repository");
    };
    let root = repo.to_string_lossy().to_string();
    let path = std::env::var("CTRLGIT_BENCH_PATH").unwrap_or_else(|_| "Makefile".to_string());
    let paths = vec![path];
    let status = time(|| {
        ctrlgit_core::ops::uncommitted_paths(&root, &paths).expect("the status");
    });
    let marks = time(|| {
        ctrlgit_core::ops::marked_paths(&root, &paths).expect("the marks");
    });
    eprintln!(
        "restore question of '{}': status {status:?}, marks {marks:?} (+{:.0}%)",
        paths[0],
        marks.as_secs_f64() / status.as_secs_f64() * 100.0
    );
}
