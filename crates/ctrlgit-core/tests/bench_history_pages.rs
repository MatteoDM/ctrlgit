//! Pages of the graph's history at the scale of the Linux kernel: the rows loaded a page at a time
//! (a first read of 1 000, then pages of 500, a full read of the history where a page asks for
//! one, as the app does) against a full read of as many rows. Same hashes, same parents, same
//! order: the lanes are laid out from nothing else, so the graph is drawn the same.
//!
//! `CTRLGIT_BENCH_REPO=<dir> [CTRLGIT_BENCH_MAX_ROWS=<n>] cargo test --release -p ctrlgit-core --test bench_history_pages -- --ignored --nocapture`
//!
//! Like the other benchmarks it reads with no user or system git configuration.

mod common;

use ctrlgit_core::CtrlGitConfig;
use ctrlgit_core::repo::{HistoryPage, assemble_repo_state, load_more_history};
use std::time::Instant;

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_history_pages_give_the_rows_of_a_full_read() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a repository");
    };
    let root = repo.to_string_lossy().to_string();
    let empty = std::env::temp_dir().join("ctrlgit_bench_empty_gitconfig");
    std::fs::write(&empty, "").expect("write an empty git config");
    // SAFETY: before any thread of this test binary reads the environment.
    unsafe {
        std::env::set_var("GIT_CONFIG_GLOBAL", &empty);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
    let max: usize = std::env::var("CTRLGIT_BENCH_MAX_ROWS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300_000);
    let config = CtrlGitConfig::default();
    let read = |limit: usize| {
        assemble_repo_state(&root, limit, None, None, &config).expect("read the history")
    };

    let started = Instant::now();
    let mut state = read(1_000);
    let (mut pages, mut reloads, mut longer) = (0, 0, 0);
    while state.has_more && state.rows.len() < max {
        let Some(cursor) = state.history.take() else {
            break;
        };
        match load_more_history(&root, cursor, 500) {
            HistoryPage::More {
                rows,
                has_more,
                cursor,
                ..
            } => {
                if rows.len() > 500 {
                    longer += 1;
                }
                state.rows.append(rows);
                state.has_more = has_more;
                state.history = cursor;
                pages += 1;
            }
            HistoryPage::Reload => {
                reloads += 1;
                let limit = state.rows.len() + 500;
                state = read(limit);
            }
        }
    }
    let loaded = state.rows.len();
    eprintln!(
        "{loaded} rows in {pages} pages ({longer} longer than 500 rows), {reloads} full reads, {:.1?}",
        started.elapsed()
    );

    let full = read(loaded);
    assert_eq!(
        full.rows.len(),
        loaded,
        "a full read of {loaded} rows gives as many"
    );
    let mut differences = 0;
    for (at, (paged, whole)) in state.rows.iter().zip(&full.rows).enumerate() {
        if paged.hash != whole.hash || paged.parents != whole.parents {
            if differences < 5 {
                eprintln!("row {at}: pages {} / full read {}", paged.hash, whole.hash);
            }
            differences += 1;
        }
    }
    assert_eq!(
        differences, 0,
        "rows of the pages that differ from a full read of {loaded}"
    );
    eprintln!("the {loaded} rows are the same hashes, parents and order as a full read");
}
