//! What dropping the root commit costs on a long history (plan after review 2026-11-25, phase
//! 7): the plan reads every commit of the branch (`interactive_rebase::drop_plan`, run when the
//! question opens and again on the click), and the drop replays all the others, as `git rebase
//! -i --root` with `drop` on its first line does. A linear history of `CTRLGIT_BENCH_COMMITS`
//! commits (20 000 by default), each changing one of 100 files, made with `git fast-import`:
//!
//! `cargo test --release -p ctrlgit-core --test bench_drop_root -- --ignored --nocapture`
//!
//! It reads with no user or system git configuration.

mod common;

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

#[test]
#[ignore = "a benchmark: run it in release"]
fn bench_drop_root() {
    let commits: usize = std::env::var("CTRLGIT_BENCH_COMMITS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(20_000);
    let empty = std::env::temp_dir().join("ctrlgit_bench_empty_gitconfig");
    std::fs::write(&empty, "").expect("write an empty git config");
    // SAFETY: before any thread of this test binary reads the environment.
    unsafe {
        std::env::set_var("GIT_CONFIG_GLOBAL", &empty);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
    let repo = std::env::temp_dir().join(format!("ctrlgit_bench_drop_root_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&repo);
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Bench"]);
    git(&repo, &["config", "user.email", "bench@example.invalid"]);

    let started = Instant::now();
    let mut import = Command::new("git")
        .args(["fast-import", "--quiet"])
        .current_dir(&repo)
        .stdin(Stdio::piped())
        .spawn()
        .expect("fast-import");
    {
        let mut stream = std::io::BufWriter::new(import.stdin.take().unwrap());
        for i in 0..commits {
            // The root commit adds a file of its own: dropping it conflicts with nothing.
            let file = if i == 0 {
                "root.txt".to_string()
            } else {
                format!("f{:02}.txt", i % 100)
            };
            let message = format!("commit {i}\n");
            let content = format!("line {i}\n");
            write!(
                stream,
                "commit refs/heads/main\ncommitter Bench <bench@example.invalid> {} +0000\n\
                 data {}\n{message}M 644 inline {file}\ndata {}\n{content}\n",
                1_700_000_000 + i,
                message.len(),
                content.len()
            )
            .unwrap();
        }
    }
    assert!(import.wait().unwrap().success());
    git(&repo, &["checkout", "-q", "main"]);
    eprintln!("{commits} commits made in {:?}", started.elapsed());
    let root = repo.to_string_lossy().to_string();
    let first = git(&repo, &["rev-list", "--max-parents=0", "HEAD"]);

    let plans: Vec<Duration> = (0..5)
        .map(|_| {
            let started = Instant::now();
            let plan =
                ctrlgit_core::interactive_rebase::drop_plan(&root, std::slice::from_ref(&first))
                    .expect("plan");
            assert_eq!(plan.rewritten, commits - 1);
            started.elapsed()
        })
        .collect();
    eprintln!(
        "drop_plan of the root commit: median {:?} ({plans:?})",
        median(plans.clone())
    );

    let started = Instant::now();
    ctrlgit_core::interactive_rebase::drop_commits(&root, std::slice::from_ref(&first))
        .expect("dropped");
    let dropped = started.elapsed();
    assert_eq!(
        git(&repo, &["rev-list", "--count", "HEAD"]),
        (commits - 1).to_string()
    );
    eprintln!(
        "drop_commits of the root commit ({} replayed): {dropped:?}, {:.1} ms per commit",
        commits - 1,
        dropped.as_secs_f64() * 1000.0 / (commits - 1) as f64
    );

    // git alone, for comparison: the same drop with `git rebase -i --root`.
    git(&repo, &["reset", "-q", "--hard", "ORIG_HEAD"]);
    let started = Instant::now();
    let output = Command::new("git")
        .args(["rebase", "-q", "-i", "--root"])
        .env("GIT_SEQUENCE_EDITOR", "sed -i '1s/^pick/drop/'")
        .current_dir(&repo)
        .output()
        .expect("git rebase");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    eprintln!(
        "git rebase -i --root, the same drop: {:?}",
        started.elapsed()
    );
    let _ = std::fs::remove_dir_all(&repo);
}
