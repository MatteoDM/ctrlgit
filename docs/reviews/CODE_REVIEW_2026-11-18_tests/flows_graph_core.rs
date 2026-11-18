//! Exploratory tests of the review 2026-11-18, reviewer `graph`: the history in pages.

use ctrlgit_core::CtrlGitConfig;
use ctrlgit_core::repo::{RefreshOutcome, refresh_repo_state};
use std::time::Instant;

/// How much a first read (a full refresh, no cursor) walks, with the lookahead and without it,
/// on `CTRLGIT_BENCH_REPO`. Interleaved, so a loaded machine weighs on both alike.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn graph_full_refresh_walk_with_and_without_lookahead() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    let root = repo.to_string_lossy().to_string();
    let config = CtrlGitConfig::default();
    let mut with = Vec::new();
    let mut without = Vec::new();
    for round in 0..8 {
        for (lookahead, times) in [(usize::MAX, &mut with), (0, &mut without)] {
            ctrlgit_core::repo::set_history_lookahead(lookahead);
            let started = Instant::now();
            let (outcome, _) =
                refresh_repo_state(&root, 1000, None, None, &config, None).expect("refresh");
            let took = started.elapsed();
            if round > 0 {
                times.push(took.as_secs_f64() * 1000.0);
            }
            if round == 0
                && let RefreshOutcome::Full(state) = outcome
            {
                eprintln!(
                    "lookahead {lookahead}: rows {} cursor {:?}",
                    state.rows.len(),
                    state.history
                );
            }
        }
    }
    with.sort_by(f64::total_cmp);
    without.sort_by(f64::total_cmp);
    eprintln!("with lookahead: {with:?}");
    eprintln!("without lookahead: {without:?}");
}

/// The commits the `bench_graph` arrow keys walk 240 000 rows deep in the kernel
/// (`CTRLGIT_BENCH_REPO`, `CTRLGIT_PROBE_ROW`): parents, files and the detail read's time.
#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn graph_probe_details_deep_in_the_history() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        return;
    };
    let root = repo.to_string_lossy().to_string();
    let at: usize = std::env::var("CTRLGIT_PROBE_ROW")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(240_000);
    let config = CtrlGitConfig::default();
    let started = Instant::now();
    let (outcome, _) =
        refresh_repo_state(&root, at + 200, None, None, &config, None).expect("refresh");
    let RefreshOutcome::Full(state) = outcome else {
        panic!("full")
    };
    eprintln!("read {} rows in {:?}", state.rows.len(), started.elapsed());
    for row in &state.rows[at..at + 120] {
        let started = Instant::now();
        let detail = ctrlgit_core::repo::get_commit_detail(&root, &row.hash)
            .expect("detail")
            .expect("some");
        eprintln!(
            "{} parents {} files {:6} detail {:7.1} ms",
            &row.hash[..10],
            row.parents.len(),
            detail.files.len(),
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
}
