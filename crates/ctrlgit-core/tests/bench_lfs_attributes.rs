//! What a *Git LFS* submenu costs to know which files it can lock: the top-level patterns
//! (`get_lfs_local_state` + `lfs_tracked`, before the targeted review of 0.33, I4) against git's
//! attributes read in process (`lfs_tracked_by_attributes`), for one file and for selections,
//! the first time (the repository opened, its index read) and again (a pooled handle). The
//! menus read it once when they open on the files, never per frame.
//!
//! ```bash
//! CTRLGIT_BENCH_REPO=<a large repository> cargo test --release -p ctrlgit-core --test bench_lfs_attributes -- --ignored --nocapture
//! ```

mod common;

use std::time::Instant;

fn tracked_files(root: &str, count: usize) -> Vec<String> {
    let output = common::git()
        .args(["ls-files", "-z"])
        .current_dir(root)
        .output()
        .expect("git ls-files");
    let all: Vec<String> = output
        .stdout
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect();
    // The deepest first: the most `.gitattributes` on the way.
    let mut by_depth = all.clone();
    by_depth.sort_by_key(|p| std::cmp::Reverse(p.matches('/').count()));
    let step = (all.len() / count.max(1)).max(1);
    let mut picked: Vec<String> = by_depth.into_iter().take(1).collect();
    picked.extend(all.into_iter().step_by(step).take(count.saturating_sub(1)));
    picked
}

fn median(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    samples[samples.len() / 2]
}

#[test]
#[ignore = "benchmark: needs CTRLGIT_BENCH_REPO"]
fn bench_lfs_attributes() {
    let Ok(root) = std::env::var("CTRLGIT_BENCH_REPO") else {
        eprintln!("CTRLGIT_BENCH_REPO not set");
        return;
    };
    for count in [1usize, 10, 1000] {
        let paths = tracked_files(&root, count);
        let before: Vec<f64> = (0..20)
            .map(|_| {
                let start = Instant::now();
                let state = ctrlgit_core::ops::get_lfs_local_state(&root);
                let tracked =
                    ctrlgit_core::ops::lfs_tracked(&state, paths.iter().map(String::as_str));
                std::hint::black_box(tracked);
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        let after: Vec<f64> = (0..20)
            .map(|_| {
                let start = Instant::now();
                let tracked = ctrlgit_core::ops::lfs_tracked_by_attributes(&root, &paths)
                    .expect("read in process");
                std::hint::black_box(tracked);
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        println!(
            "{count:>5} file(s), deepest {} levels: top-level patterns {:.3} ms (median), attributes in process {:.3} ms (median), {:.3} ms max",
            paths[0].matches('/').count(),
            median(before),
            median(after.clone()),
            after.iter().cloned().fold(0.0, f64::max),
        );
    }
}

/// The first read in a process: the repository opened and its index read.
#[test]
#[ignore = "benchmark: needs CTRLGIT_BENCH_REPO"]
fn bench_lfs_attributes_first_read() {
    let Ok(root) = std::env::var("CTRLGIT_BENCH_REPO") else {
        eprintln!("CTRLGIT_BENCH_REPO not set");
        return;
    };
    let paths = tracked_files(&root, 1);
    let start = Instant::now();
    let tracked =
        ctrlgit_core::ops::lfs_tracked_by_attributes(&root, &paths).expect("read in process");
    std::hint::black_box(tracked);
    println!(
        "first read, 1 file: {:.3} ms",
        start.elapsed().as_secs_f64() * 1000.0
    );
}
