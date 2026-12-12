//! The order of a cherry-pick with the older gits CtrlGit still runs on (the release review of
//! 0.31, minor 11): the walk that puts a selection in the graph's order excluded the parents of
//! its common ancestor with `--not` on git's standard input, which git 2.39 refuses ("options
//! not supported in --stdin mode") and 2.42 ignores. With 2.39 the commits came in the order of
//! their dates, the selection's when they share a second.
//!
//! With the system's git, and with each of `~/.cache/ctrlgit-gits/<version>/bin/git` that is
//! there (2.39.5, 2.42.4, 2.45.4, 2.56.1; `docs/DEVELOPMENT.md` says how to build them). CtrlGit's
//! git is one for the process: this binary has a single test.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

fn gits_to_check() -> Vec<Option<PathBuf>> {
    let mut gits = vec![None];
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    if let Some(cache) = home.map(|home| PathBuf::from(home).join(".cache").join("ctrlgit-gits")) {
        for version in ["2.39.5", "2.42.4", "2.45.4", "2.56.1"] {
            let git = cache.join(version).join("bin").join("git");
            if git.is_file() {
                gits.push(Some(git));
            }
        }
    }
    gits
}

/// CtrlGit's git set to `git` for as long as it lives.
struct GitUnderTest;

impl GitUnderTest {
    fn set(git: Option<&Path>) -> Self {
        ctrlgit_core::git::exec::set_git_executable(git);
        Self
    }
}

impl Drop for GitUnderTest {
    fn drop(&mut self) {
        ctrlgit_core::git::exec::set_git_executable(None);
    }
}

fn git(repo: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(repo)
        // Every commit in the same second: their dates can't order them.
        .env("GIT_AUTHOR_DATE", "2026-12-12T10:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-12-12T10:00:00Z")
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
fn pick_cherry_pick__keeps_the_graph_order_with_each_git() {
    let area = std::env::temp_dir().join(format!(
        "ctrlgit_replay_git_versions_{}",
        std::process::id()
    ));
    for (n, chosen_git) in gits_to_check().into_iter().enumerate() {
        let _git = GitUnderTest::set(chosen_git.as_deref());
        let repo = area.join(format!("repo{n}"));
        let _ = fs::remove_dir_all(&repo);
        fs::create_dir_all(&repo).expect("create the repository's folder");
        let root = repo.to_str().expect("UTF-8").to_string();
        let named = format!("{chosen_git:?} {:?}", ctrlgit_core::ops::git_version(&root));
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Test"]);
        git(&repo, &["config", "user.email", "test@example.invalid"]);
        fs::write(repo.join("base.txt"), "base\n").expect("write");
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "base"]);
        git(&repo, &["checkout", "-q", "-b", "side"]);
        let mut commits = Vec::new();
        for k in 1..=5 {
            fs::write(repo.join("f.txt"), format!("{k}\n")).expect("write");
            git(&repo, &["add", "f.txt"]);
            git(&repo, &["commit", "-qm", &format!("c{k}")]);
            commits.push(git(&repo, &["rev-parse", "HEAD"]));
        }
        git(&repo, &["checkout", "-q", "main"]);
        // Selected in no order: each commit changes the line the one before wrote, so any order
        // but the graph's stops in a conflict.
        let chosen: Vec<String> = [2, 0, 4, 1, 3]
            .into_iter()
            .map(|k| commits[k].clone())
            .collect();

        ctrlgit_core::ops::cherry_pick_multiple(&root, &chosen)
            .unwrap_or_else(|error| panic!("{named}: {error}"));

        assert_eq!(
            git(&repo, &["log", "--format=%s", "main~5..main"]),
            "c5\nc4\nc3\nc2\nc1",
            "{named}"
        );
    }
    let _ = fs::remove_dir_all(&area);
}
