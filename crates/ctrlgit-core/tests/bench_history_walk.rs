//! What reading the graph's history a page at a time costs, by how deep the page is: the
//! in-process walk (`LogWalk`) in pages of 500 commits, timed every 25 000 commits. Built for the
//! Linux kernel (1.5 million commits), works on any repository:
//!
//! `CTRLGIT_BENCH_REPO=<dir> [CTRLGIT_BENCH_MAX_ROWS=<n>] cargo test --release -p ctrlgit-core --test bench_history_walk -- --ignored --nocapture`
//!
//! Like the other benchmarks it reads with no user or system git configuration.

mod common;

use ctrlgit_core::git::inproc_state::{LogTip, LogWalk};
use std::time::Instant;

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO"]
fn bench_history_walk() {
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
        .unwrap_or(usize::MAX);
    let tips = [
        LogTip::Prefix("refs/heads/"),
        LogTip::Prefix("refs/remotes/"),
        LogTip::Prefix("refs/tags/"),
        LogTip::Rev("HEAD"),
    ];
    let started = Instant::now();
    let first_parent = std::env::var_os("CTRLGIT_BENCH_FIRST_PARENT").is_some();
    let mut walk = LogWalk::start_with(&root, &tips, first_parent).expect("start the walk");
    eprintln!("start: {:.0?}", started.elapsed());
    let mut rows = 0;
    // Where each commit came out, to find the parents that came out before a child of theirs
    // (a commit dated before its parent): a page holding one cannot be appended.
    let mut position: std::collections::HashMap<String, usize> = Default::default();
    let mut skewed: Vec<(usize, usize)> = Vec::new(); // (row of the child, distance to the parent)
    let mut pairs: Vec<(usize, usize)> = Vec::new(); // (row of the parent, row of the child)
    let mut slice = Instant::now();
    let mut worst = std::time::Duration::ZERO;
    let mut worst_at = 0;
    while rows < max {
        let page = Instant::now();
        let commits = walk.next(&root, 500).expect("a page");
        let took = page.elapsed();
        if took > worst {
            worst = took;
            worst_at = rows;
        }
        for (i, commit) in commits.iter().enumerate() {
            for parent in &commit.parents {
                if let Some(&at) = position.get(parent) {
                    skewed.push((rows + i, rows + i - at));
                    pairs.push((at, rows + i));
                }
            }
            position.insert(commit.hash.clone(), rows + i);
        }
        rows += commits.len();
        if commits.len() < 500 {
            break;
        }
        if rows % 25_000 == 0 {
            eprintln!(
                "rows {rows}: {:.2?} for the last 25 000 ({:.0?} in all), worst page so far {:.1?} at {worst_at}",
                slice.elapsed(),
                started.elapsed(),
                worst
            );
            slice = Instant::now();
        }
    }
    eprintln!("{rows} rows in {:.1?}", started.elapsed());
    let within = |limit: usize| skewed.iter().filter(|(_, d)| *d <= limit).count();
    eprintln!(
        "parents that came out before a child: {} (distance <= 500 rows: {}, <= 2 000: {}, <= 10 000: {}, <= 100 000: {}); pages holding one: {}",
        skewed.len(),
        within(500),
        within(2_000),
        within(10_000),
        within(100_000),
        skewed
            .iter()
            .map(|(row, _)| row / 500)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    for (row, distance) in skewed.iter().take(10) {
        eprintln!("  child at row {row}, its parent {distance} rows above");
    }
    simulate_cuts(&pairs, rows);
}

/// The first row `k >= from` where a page can end: no child among the next `window` commits has
/// a parent above `k`. `pairs` is sorted by child.
fn cut_at(pairs: &[(usize, usize)], from: usize, window: usize) -> usize {
    let mut k = from;
    loop {
        let start = pairs.partition_point(|&(_, child)| child < k);
        let end = pairs.partition_point(|&(_, child)| child < k + window);
        // The child furthest below that has its parent above the cut: the page takes it in.
        match pairs[start..end]
            .iter()
            .filter(|&&(parent, _)| parent < k)
            .map(|&(_, child)| child)
            .max()
        {
            Some(child) => k = child + 1,
            None => return k,
        }
    }
}

/// Pages of 500 after a first read of 1 000, cut as now (every 500 rows) and with the cut moved
/// down to where no pair crosses it within a window: the pages that still hold a child whose
/// parent is in an earlier page (each one a full read of the history), and how many rows the
/// pages gained.
fn simulate_cuts(pairs: &[(usize, usize)], rows: usize) {
    let mut sorted = pairs.to_vec();
    sorted.sort_by_key(|&(_, child)| child);
    eprintln!(
        "pages of 500 after 1 000 rows, over {rows} rows, by window (0: cut every 500 rows, as now):"
    );
    for window in [0usize, 64, 500, 2_000, 10_000, 50_000] {
        let (mut reads, mut extra, mut pages) = (0, 0, 0);
        let mut cut = if window == 0 {
            1_000
        } else {
            cut_at(&sorted, 1_000, window)
        };
        extra += cut - 1_000;
        while cut < rows {
            let next_target = cut + 500;
            let next = if window == 0 {
                next_target
            } else {
                cut_at(&sorted, next_target, window)
            };
            let next = next.min(rows);
            // A page [cut, next) with a child whose parent is above `cut`.
            if sorted
                .iter()
                .any(|&(parent, child)| parent < cut && child >= cut && child < next)
            {
                reads += 1;
            }
            extra += next.saturating_sub(next_target);
            pages += 1;
            cut = next;
        }
        eprintln!(
            "  window {window:>6}: {reads:>3} full reads in {pages} pages, {extra} rows past the 500 asked for in all"
        );
    }
}
