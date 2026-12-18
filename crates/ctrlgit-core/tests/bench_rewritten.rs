//! What the refresh pays to know whether the branch checked out was rewritten here (the
//! toolbar's *Force Push ↑N*, `ops::rewritten_here`): its reflog read and the walks, in process,
//! against the explanation of a refused push with git (`ops::explain_push_refusal`, which runs
//! once after a refusal). Any repository whose current branch is behind its upstream:
//!
//! `CTRLGIT_BENCH_REPO=<dir> cargo test --release -p ctrlgit-core --test bench_rewritten -- --ignored --nocapture`
//!
//! Like the other benchmarks it reads with no user or system git configuration, unless
//! `CTRLGIT_BENCH_USER_CONFIG=1`.

mod common;

use ctrlgit_core::repo::local_branches;
use ctrlgit_core::{clear_git_command_log, get_git_command_log};
use std::time::{Duration, Instant};

const RUNS: usize = 15;

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

fn time(runs: usize, mut read: impl FnMut()) -> Duration {
    read(); // warm: the first read opens the repository and fills the OS cache
    median(
        (0..runs)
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
fn bench_rewritten() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a repository whose branch is behind its upstream");
    };
    let root = repo.to_string_lossy().to_string();
    if std::env::var_os("CTRLGIT_BENCH_USER_CONFIG").is_none() {
        let empty = std::env::temp_dir().join("ctrlgit_bench_empty_gitconfig");
        std::fs::write(&empty, "").expect("write an empty git config");
        // SAFETY: before any thread of this test binary reads the environment.
        unsafe {
            std::env::set_var("GIT_CONFIG_GLOBAL", &empty);
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        }
    }
    let branches = local_branches(&root).expect("branches");
    let current = branches
        .iter()
        .find(|b| b.current)
        .expect("a branch checked out");
    eprintln!(
        "'{}': {:?}",
        current.name,
        current.upstream.as_ref().map(|u| (u.ahead, u.behind))
    );
    let found = ctrlgit_core::ops::rewritten_here(&root, &branches);
    eprintln!(
        "rewritten here: {}",
        found.as_ref().map_or("no".to_string(), |r| format!(
            "yes, {} commit(s) leave {}",
            r.remote_only.len(),
            r.remote_branch
        ))
    );
    clear_git_command_log();
    let in_process = time(RUNS, || {
        ctrlgit_core::ops::rewritten_here(&root, &branches);
    });
    let processes = get_git_command_log().len();
    let branches_read = time(RUNS, || {
        local_branches(&root).expect("branches");
    });
    eprintln!(
        "in process: {in_process:.1?} median, {processes} git processes in {} reads \
         (the refresh's branches and their counts alone: {branches_read:.1?})",
        RUNS + 1
    );
    let explained = time(3, || {
        ctrlgit_core::ops::explain_push_refusal(&root, &current.name).expect("explain");
    });
    eprintln!("explained with git after a refused push: {explained:.1?} median");
    if let Ok(explanation) = ctrlgit_core::ops::explain_push_refusal(&root, &current.name)
        && let Some(found) = &found
    {
        assert_eq!(&explanation, found, "in process (right) vs git (left)");
    }
}
