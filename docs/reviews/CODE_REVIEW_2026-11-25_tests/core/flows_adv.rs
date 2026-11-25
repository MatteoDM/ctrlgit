//! Exploratory tests of the review of 2026-11-25 (reviewer `adv`, the adversarial pass). Each
//! test asserts what CtrlGit should do; one that fails is a finding.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_flows_adv_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git_at(root: &Path, date: Option<u64>, args: &[&str]) -> String {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    if let Some(date) = date {
        let date = format!("{date} +0000");
        cmd.env("GIT_COMMITTER_DATE", &date)
            .env("GIT_AUTHOR_DATE", &date);
    }
    let out = cmd.output().expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn git(root: &Path, args: &[&str]) -> String {
    git_at(root, None, args)
}

fn init(root: &Path) {
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.name", "Me"]);
    git(root, &["config", "user.email", "me@example.invalid"]);
    git(root, &["config", "core.autocrlf", "false"]);
    git(root, &["config", "gc.auto", "0"]);
    git(root, &["config", "maintenance.auto", "false"]);
}

fn commit(root: &Path, date: u64, name: &str) -> String {
    std::fs::write(root.join(format!("{name}.txt")), name).unwrap();
    git(root, &["add", "."]);
    git_at(root, Some(date), &["commit", "-qm", name]);
    git(root, &["rev-parse", "HEAD"])
}

/// A submodule whose remote branch holds two commits made with a clock behind (dated before
/// the commit they were made on: a board without a clock battery, a virtual machine resumed):
///
/// ```text
/// Z (2026) ── S (2001) ── H (2001)   = origin/main
///   └──────── W (2026) ── V = merge(W, H) (2026)   = main
/// ```
///
/// `Z` is on `origin/main`: `git rev-list --all --not --remotes` doesn't list it, and
/// `git push --recurse-submodules=check` passes a parent that records it.
#[test]
fn a_commit_under_remote_commits_dated_before_it_is_not_called_unpushed() {
    let area = Area::new("skew");
    let sub = area.0.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    init(&sub);
    let now = 1_790_000_000;
    let z = commit(&sub, now, "z");
    git(&sub, &["checkout", "-q", "-b", "remote-side"]);
    commit(&sub, 980_000_000, "s");
    let h = commit(&sub, 980_000_100, "h");
    git(&sub, &["checkout", "-q", "main"]);
    commit(&sub, now + 100, "w");
    git_at(
        &sub,
        Some(now + 200),
        &["merge", "-q", "--no-ff", "-m", "v", "remote-side"],
    );
    git(&sub, &["update-ref", "refs/remotes/origin/main", &h]);
    git(&sub, &["branch", "-q", "-D", "remote-side"]);

    let by_git = git(&sub, &["rev-list", "--all", "--not", "--remotes"]);
    assert!(!by_git.contains(&z), "git: Z is on the remote\n{by_git}");

    let found = ctrlgit_core::git::inproc_push::submodule_commits(
        sub.to_str().unwrap(),
        std::slice::from_ref(&z),
    )
    .expect("read in process");
    assert!(found.has_remote_branches);
    assert!(
        found.unpushed.is_empty(),
        "a commit origin/main has is called unpushed: {:?} (git lists only {by_git:?})",
        found.unpushed
    );
}

/// The same history seen from the parent: the commits `git log main --not --remotes=origin`
/// lists are the ones whose gitlinks the push check reads.
#[test]
fn the_pushed_commits_are_the_ones_git_lists_under_remote_commits_dated_before_them() {
    let area = Area::new("skew_parent");
    let root = area.0.join("parent");
    std::fs::create_dir_all(&root).unwrap();
    init(&root);
    let now = 1_790_000_000;
    // A gitlink at `lib`, changed in Z (pushed) and in W (not pushed).
    let link = |root: &Path, id: &str| {
        git(
            root,
            &["update-index", "--add", "--cacheinfo", &format!("160000,{id},lib")],
        );
    };
    let a = "1111111111111111111111111111111111111111";
    let b = "2222222222222222222222222222222222222222";
    link(&root, a);
    git_at(&root, Some(now), &["commit", "-qm", "z"]);
    git(&root, &["checkout", "-q", "-b", "remote-side"]);
    git_at(&root, Some(980_000_000), &["commit", "-q", "--allow-empty", "-m", "s"]);
    git_at(&root, Some(980_000_100), &["commit", "-q", "--allow-empty", "-m", "h"]);
    let h = git(&root, &["rev-parse", "HEAD"]);
    git(&root, &["checkout", "-q", "main"]);
    link(&root, b);
    git_at(&root, Some(now + 100), &["commit", "-qm", "w"]);
    git_at(
        &root,
        Some(now + 200),
        &["merge", "-q", "--no-ff", "-m", "v", "remote-side"],
    );
    git(&root, &["update-ref", "refs/remotes/origin/main", &h]);

    let by_git =
        ctrlgit_core::ops::pushed_gitlinks_cli(root.to_str().unwrap(), "refs/heads/main", "origin", &["lib"])
            .expect("git");
    let in_process = ctrlgit_core::git::inproc_push::pushed_gitlinks(
        root.to_str().unwrap(),
        "refs/heads/main",
        "origin",
        &["lib"],
    )
    .expect("in process");
    assert_eq!(
        in_process.changed, by_git.changed,
        "the in-process read and git's disagree on what the push records"
    );
}

/// The same history: how far `main` is ahead of `origin/main`, as the refresh reads it for the
/// toolbar and the sidebar, against `git rev-list --count`.
#[test]
fn ahead_is_what_git_counts_under_remote_commits_dated_before_their_parent() {
    let area = Area::new("skew_ahead");
    let root = area.0.join("repo");
    std::fs::create_dir_all(&root).unwrap();
    init(&root);
    let now = 1_790_000_000;
    commit(&root, now, "z");
    git(&root, &["checkout", "-q", "-b", "remote-side"]);
    commit(&root, 980_000_000, "s");
    let h = commit(&root, 980_000_100, "h");
    git(&root, &["checkout", "-q", "main"]);
    commit(&root, now + 100, "w");
    git_at(
        &root,
        Some(now + 200),
        &["merge", "-q", "--no-ff", "-m", "v", "remote-side"],
    );
    git(&root, &["branch", "-q", "-D", "remote-side"]);
    git(&root, &["remote", "add", "origin", "https://example.invalid/x.git"]);
    git(&root, &["update-ref", "refs/remotes/origin/main", &h]);
    git(&root, &["config", "branch.main.remote", "origin"]);
    git(&root, &["config", "branch.main.merge", "refs/heads/main"]);

    let by_git: i64 = git(&root, &["rev-list", "--count", "origin/main..main"])
        .parse()
        .unwrap();
    let branches = ctrlgit_core::repo::local_branches(root.to_str().unwrap()).expect("branches");
    let main = branches.iter().find(|b| b.name == "main").expect("main");
    let upstream = main.upstream.as_ref().expect("its upstream");
    assert_eq!(
        i64::from(upstream.ahead),
        by_git,
        "ahead of origin/main: in process {} and git {by_git}",
        upstream.ahead
    );
}
