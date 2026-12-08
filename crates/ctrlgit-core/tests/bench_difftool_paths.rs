//! The external diff tool on many files at once: `run_diff_tool` puts every chosen path on one
//! `git difftool` command line (`:(literal)<path>` each). On Windows a command line longer than
//! 32 767 characters cannot start (CreateProcess); this finds how many paths of the repository
//! `CTRLGIT_BENCH_REPO` fit (criterion 3 of the 1.0). The paths are tracked files without
//! changes, so git starts no tool: the tool is `git --version`, which nothing runs. Reads only.
//!
//! `CTRLGIT_BENCH_REPO=<dir> cargo test --release -p ctrlgit-core --test bench_difftool_paths -- --ignored --nocapture`

mod common;

use ctrlgit_core::difftool::{DiffToolRange, run_diff_tool};
use std::path::Path;

/// Whether `n` paths start (`Ok`), or the error.
fn try_paths(root: &str, paths: &[String], n: usize) -> Result<(), String> {
    run_diff_tool(
        root,
        "git --version $LOCAL $REMOTE",
        &DiffToolRange::Unstaged,
        &paths[..n],
        false,
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO, a repository with thousands of tracked files"]
fn bench_difftool_with_many_paths() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a repository with thousands of tracked files");
    };
    let root = Path::new(&repo);
    let root_str = root.to_string_lossy().into_owned();
    let output = common::git()
        .current_dir(root)
        .args(["ls-files", "-z"])
        .output()
        .expect("run git");
    let listed = String::from_utf8_lossy(&output.stdout).into_owned();
    // Clean files only: git then starts no tool.
    let changed = common::git()
        .current_dir(root)
        .args(["diff", "--name-only", "-z", "HEAD"])
        .output()
        .expect("run git");
    let changed = String::from_utf8_lossy(&changed.stdout).into_owned();
    let changed: std::collections::HashSet<&str> = changed.split('\0').collect();
    let paths: Vec<String> = listed
        .split('\0')
        .filter(|path| !path.is_empty() && !changed.contains(path))
        .map(str::to_string)
        .collect();
    let average = paths.iter().take(5000).map(String::len).sum::<usize>() as f64
        / paths.len().min(5000) as f64;
    eprintln!(
        "{} clean tracked files, {average:.1} characters per path on average (the first 5 000)",
        paths.len()
    );
    let mut last_ok = 0;
    let mut first_failed = None;
    for n in [100, 250, 500, 750, 1000, 1500, 2000, 5000] {
        if n > paths.len() {
            break;
        }
        match try_paths(&root_str, &paths, n) {
            Ok(()) => {
                eprintln!("  {n} paths: started");
                last_ok = n;
            }
            Err(error) => {
                eprintln!("  {n} paths: FAILED: {error}");
                first_failed = Some(n);
                break;
            }
        }
    }
    let Some(mut high) = first_failed else {
        eprintln!("every count started: no limit met up to {last_ok} paths");
        return;
    };
    // The largest count that starts.
    let mut low = last_ok;
    while high - low > 1 {
        let mid = (low + high) / 2;
        if try_paths(&root_str, &paths, mid).is_ok() {
            low = mid;
        } else {
            high = mid;
        }
    }
    let characters: usize = paths[..low].iter().map(|path| path.len() + 11).sum();
    eprintln!(
        "the most that start: {low} paths ({characters} characters of `:(literal)<path>` and \
         spaces); {high} fail: {}",
        try_paths(&root_str, &paths, high).unwrap_err()
    );
}
