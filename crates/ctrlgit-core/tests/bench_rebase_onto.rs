//! *Interactive Rebase Current Branch onto…* when the other branch already has hundreds of the
//! branch's commits with other hashes (landed there by a rebase or a cherry-pick): the plan's
//! read (`onto_rebase_plan`, what the editor opens with) for `feature` onto each `landed*`
//! branch of the repository `scripts/bench_repos.py rebase-onto <dir>` builds, timed, with the
//! git processes and the longest command line it started. Criterion 3 of the 1.0: on Windows a
//! command line longer than 32 767 characters cannot start (CreateProcess), and the plan names
//! every commit already applied on one. Reads only: the repository is not changed.
//!
//! `CTRLGIT_BENCH_REPO=<dir> cargo test --release -p ctrlgit-core --test bench_rebase_onto -- --ignored --nocapture`

mod common;

use ctrlgit_core::interactive_rebase::onto_rebase_plan;
use ctrlgit_core::{clear_git_command_log, get_git_command_log};
use std::path::Path;
use std::time::Instant;

#[test]
#[ignore = "needs CTRLGIT_BENCH_REPO, from scripts/bench_repos.py rebase-onto"]
fn bench_rebase_onto_with_commits_already_applied() {
    let Some(repo) = std::env::var_os("CTRLGIT_BENCH_REPO") else {
        panic!("set CTRLGIT_BENCH_REPO to a repository from bench_repos.py rebase-onto");
    };
    let root = Path::new(&repo);
    let root_str = root.to_string_lossy().into_owned();
    let output = common::git()
        .current_dir(root)
        .args([
            "for-each-ref",
            "--format=%(refname:short)",
            "refs/heads/landed*",
        ])
        .output()
        .expect("run git");
    let mut ontos: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    // landed-700 … landed-1200, then landed (all of them).
    ontos.sort_by_key(|name| {
        name.strip_prefix("landed-")
            .and_then(|n| n.parse::<usize>().ok())
            .unwrap_or(usize::MAX)
    });
    assert!(
        !ontos.is_empty(),
        "no landed* branch: not a rebase-onto repository"
    );
    for onto in &ontos {
        let applied = common::git()
            .current_dir(root)
            .args(["rev-list", "--count", &format!("main..{onto}")])
            .output()
            .expect("run git");
        let applied = String::from_utf8_lossy(&applied.stdout).trim().to_string();
        clear_git_command_log();
        let started = Instant::now();
        let plan = onto_rebase_plan(&root_str, "feature", onto);
        let took = started.elapsed();
        let commands = get_git_command_log();
        let longest = commands
            .iter()
            .map(|command| command.command.len())
            .max()
            .unwrap_or(0);
        let failed: Vec<String> = commands
            .iter()
            .filter(|command| !command.success)
            .map(|command| {
                format!(
                    "{}… ({} characters): {}",
                    command.command.chars().take(40).collect::<String>(),
                    command.command.len(),
                    command.stderr.trim()
                )
            })
            .collect();
        match plan {
            Ok(plan) => eprintln!(
                "feature onto {onto} ({applied} commits already there): plan of {} commits in \
                 {took:.0?}, {} git processes, longest command line {longest} characters",
                plan.commits.len(),
                commands.len()
            ),
            Err(error) => eprintln!(
                "feature onto {onto} ({applied} commits already there): FAILED in {took:.0?}, \
                 {} git processes, longest command line {longest} characters: {error}{}",
                commands.len(),
                if failed.is_empty() {
                    String::new()
                } else {
                    format!("\n    failed: {}", failed.join("; "))
                }
            ),
        }
    }
}
