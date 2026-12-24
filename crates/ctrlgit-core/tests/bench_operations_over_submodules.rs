//! What looking at the submodules adds to a merge, a pull and a rebase: `CTRLGIT_BENCH_SUBMODULES`
//! (600) repositories at gitlinks and a series of `CTRLGIT_BENCH_COMMITS` (500) commits:
//!
//! `cargo test --release -p ctrlgit-core --test bench_operations_over_submodules -- --ignored --nocapture`

mod common;

use ctrlgit_core::{clear_git_command_log, get_git_command_log, git_exec, ops};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

const RUNS: usize = 9;

fn git(dir: &Path, args: &[&str], input: &str) -> String {
    use std::io::Write;
    let mut child = common::git()
        .args(["-c", "user.name=B", "-c", "user.email=b@e.invalid"])
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "git {args:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn env_number(name: &str, default: usize) -> usize {
    let set = std::env::var(name).ok();
    set.and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// `main` with `count` repositories at gitlinks, and `side`, `commits` commits after the one
/// before it, each changing a file and a submodule.
fn repository(count: usize, commits: usize) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ctrlgit_bench_over_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let library = root.join("library");
    std::fs::create_dir_all(&library).unwrap();
    git(&library, &["init", "-q", "-b", "main"], "");
    git(&library, &["commit", "-q", "--allow-empty", "-m", "1"], "");
    let first = git(&library, &["rev-parse", "HEAD"], "");
    git(&library, &["commit", "-q", "--allow-empty", "-m", "2"], "");
    let second = git(&library, &["rev-parse", "HEAD"], "");
    let repo = root.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"], "");
    for (key, value) in [("user.name", "B"), ("user.email", "b@e.invalid")] {
        git(&repo, &["config", key, value], "");
    }
    let path = |at: usize| format!("deps/group{}/lib{at}", at / 50);
    let all: String = (0..count)
        .map(|at| format!("160000 {first} 0\t{}\n", path(at)))
        .collect();
    git(&repo, &["update-index", "--index-info"], &all);
    git(&repo, &["commit", "-qm", "submodules"], "");
    git(&repo, &["branch", "side"], "");
    for at in 0..count {
        let sub = repo.join(path(at));
        std::fs::create_dir_all(sub.parent().unwrap()).unwrap();
        let _ = std::fs::remove_dir(&sub);
        copy_folder(&library, &sub);
    }
    let mut stream = String::new();
    for commit in 0..commits {
        let id = if (commit / count.max(1)).is_multiple_of(2) {
            &second
        } else {
            &first
        };
        stream += &format!(
            "commit refs/heads/side\ncommitter B <b@e.invalid> {} +0000\ndata 1\nx\n{}M 100644 inline f{}.txt\ndata 2\n{}\n\nM 160000 {id} {}\n\n",
            1_800_000_000 + commit,
            if commit == 0 {
                "from refs/heads/side^0\n"
            } else {
                ""
            },
            commit % 20,
            commit % 10,
            path(commit % count.max(1)),
        );
    }
    git(&repo, &["fast-import", "--quiet", "--force"], &stream);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "ours"], "");
    repo
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
#[ignore = "a benchmark"]
fn bench_operations_over_submodules() {
    let count = env_number("CTRLGIT_BENCH_SUBMODULES", 600);
    let commits = env_number("CTRLGIT_BENCH_COMMITS", 500);
    let repo = repository(count, commits);
    let root = repo.to_str().unwrap();
    let back = git(&repo, &["rev-parse", "main"], "");
    let side = git(&repo, &["rev-parse", "side"], "");
    let onto = back.clone();
    let first = git(&repo, &["rev-list", "--reverse", "main..side"], "");
    let first = first.lines().next().unwrap().to_string();
    let measure = |what: &str, run: &dyn Fn()| {
        // The look is before git, in the time its command has in the log: the whole counts.
        let mut times: Vec<(Duration, usize)> = Vec::new();
        for _ in 0..RUNS {
            // `side` itself moves with the rebase (`--update-refs`).
            let from = if what == "rebase" { &side } else { &back };
            git(&repo, &["checkout", "-q", "-f", "-B", "work", from], "");
            clear_git_command_log();
            let started = Instant::now();
            run();
            times.push((started.elapsed(), get_git_command_log().len()));
        }
        times.sort();
        let (took, processes) = times[RUNS / 2];
        println!("{count} submodules, {commits} commits, {what}: {took:?}, {processes} git");
    };
    measure("merge", &|| {
        git_exec(root, &["merge", "-q", "--no-edit", &side]).unwrap();
    });
    measure("cherry-pick of 1", &|| {
        git_exec(root, &["cherry-pick", &first]).unwrap();
    });
    measure("rebase", &|| {
        ops::rebase(root, &onto, None).unwrap();
        let replayed = git(&repo, &["rev-list", "--count", "main..HEAD"], "");
        assert_eq!(replayed, commits.to_string());
        git(&repo, &["merge-base", "--is-ancestor", "main", "HEAD"], "");
    });
    let _ = std::fs::remove_dir_all(repo.parent().unwrap());
}
