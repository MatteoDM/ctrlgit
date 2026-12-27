//! What a search of the whole history costs (the funnel of the graph's search box), and what
//! *Find* costs over the rows loaded. Built for the Linux kernel, works on any repository:
//!
//! `CTRLGIT_BENCH_REPO=<dir> [CTRLGIT_BENCH_QUERIES='usb|author:torvalds merge'] [CTRLGIT_BENCH_MAX_ROWS=<n>] cargo test --release -p ctrlgit-core --test bench_commit_search -- --ignored --nocapture`
//!
//! Like the other benchmarks it reads with no user or system git configuration. On Linux it says
//! the most memory the process held.

mod common;

use ctrlgit_core::repo::assemble_repo_state;
use ctrlgit_core::types::Filter;
use ctrlgit_core::{CommitSearchQuery, CtrlGitConfig, clear_git_command_log, get_git_command_log};
use std::time::Instant;

/// The most memory held since the last reset, in MB; 0 where the system does not say.
fn peak_mb() -> usize {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|value| value.split_whitespace().next()?.parse::<usize>().ok())
        .unwrap_or(0)
        / 1024
}

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_commit_search() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a repository");
    };
    let root = repo.to_string_lossy().to_string();
    let queries = std::env::var("CTRLGIT_BENCH_QUERIES").unwrap_or_else(|_| {
        "usb|zzzqq|usb fix|author:torvalds usb|regex:^usb.*hub|a1b2c3d4".to_string()
    });
    let config = CtrlGitConfig::default();
    let start = Instant::now();
    let _ = assemble_repo_state(&root, 1000, None, None, &config).expect("read");
    eprintln!("the graph's first 1000 rows: {:.0?}", start.elapsed());
    for query in queries.split('|') {
        let _ = std::fs::write("/proc/self/clear_refs", "5");
        clear_git_command_log();
        let filter = Filter::Message {
            query: query.to_string(),
            path: None,
        };
        let start = Instant::now();
        let state = assemble_repo_state(&root, 1000, Some(&filter), None, &config).expect("search");
        eprintln!(
            "funnel {query:?}: {:.2} s, {} found{}, {} git commands, {} MB at most",
            start.elapsed().as_secs_f64(),
            state.rows.len(),
            if state.has_more { " and more" } else { "" },
            get_git_command_log().len(),
            peak_mb(),
        );
    }
    let max: usize = std::env::var("CTRLGIT_BENCH_MAX_ROWS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300_000);
    let state = assemble_repo_state(&root, max, None, None, &config).expect("read");
    for query in queries.split('|') {
        let mut best = f64::MAX;
        let mut found = 0;
        for _ in 0..3 {
            let start = Instant::now();
            let parsed = CommitSearchQuery::parse(query);
            found = parsed.rows_found(&state.rows, &state.mailmap).len();
            best = best.min(start.elapsed().as_secs_f64() * 1000.0);
        }
        eprintln!(
            "Find {query:?} in {} rows: {best:.1} ms, {found} found",
            state.rows.len()
        );
    }
}
