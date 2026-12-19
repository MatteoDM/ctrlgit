//! The in-process walks that hide what a remote has (`git rev-list <tips> --not <remote tips>`)
//! give git's commits when commit dates are out of order: commits made with a clock behind (a
//! board without a clock battery, a virtual machine resumed), dated before the commit they were
//! made on. gix's walk with hidden tips counted such a remote's commits as the branch's own (code
//! review of 2026-11-25, M27): *Submodule Commits Not Pushed* for a commit already on the
//! remote, a wrong ↑ count.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_clock_skew_{name}_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).expect("create the area");
        Self(root)
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git_at(root: &Path, date: Option<u64>, args: &[&str]) -> String {
    let mut command = common::git();
    command.current_dir(root).args(args);
    if let Some(date) = date {
        let date = format!("{date} +0000");
        command
            .env("GIT_COMMITTER_DATE", &date)
            .env("GIT_AUTHOR_DATE", &date);
    }
    let out = command.output().expect("start git");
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
    std::fs::create_dir_all(root).expect("create the repository");
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.name", "Me"]);
    git(root, &["config", "user.email", "me@example.invalid"]);
    git(root, &["config", "core.autocrlf", "false"]);
    git(root, &["config", "gc.auto", "0"]);
    git(root, &["config", "maintenance.auto", "false"]);
}

fn commit(root: &Path, date: u64, name: &str) -> String {
    std::fs::write(root.join(format!("{name}.txt")), name).expect("write");
    git(root, &["add", "."]);
    git_at(root, Some(date), &["commit", "-qm", name]);
    git(root, &["rev-parse", "HEAD"])
}

const NOW: u64 = 1_790_000_000;

/// ```text
/// Z (2026) ── S (2001) ── H (2001)   = origin/main
///   └──────── W (2026) ── V = merge(W, H) (2026)   = main
/// ```
///
/// Returns `Z` and `H`. `Z` is on `origin/main`: git lists only `W` and `V` as `main`'s own.
fn skewed_history(root: &Path) -> (String, String) {
    init(root);
    let z = commit(root, NOW, "z");
    git(root, &["checkout", "-q", "-b", "remote-side"]);
    commit(root, 980_000_000, "s");
    let h = commit(root, 980_000_100, "h");
    git(root, &["checkout", "-q", "main"]);
    commit(root, NOW + 100, "w");
    git_at(
        root,
        Some(NOW + 200),
        &["merge", "-q", "--no-ff", "-m", "v", "remote-side"],
    );
    git(root, &["branch", "-q", "-D", "remote-side"]);
    git(root, &["update-ref", "refs/remotes/origin/main", &h]);
    (z, h)
}

#[test]
fn a_commit_under_remote_commits_dated_before_it_is_not_called_unpushed() {
    let area = Area::new("submodule");
    let sub = area.0.join("sub");
    let (z, _) = skewed_history(&sub);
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

#[test]
fn the_pushed_commits_are_the_ones_git_lists_under_remote_commits_dated_before_them() {
    let area = Area::new("parent");
    let root = area.0.join("parent");
    init(&root);
    // A gitlink at `lib`, changed in Z (pushed) and in W (not pushed).
    let link = |id: &str| {
        git(
            &root,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{id},lib"),
            ],
        );
    };
    let a = "1111111111111111111111111111111111111111";
    let b = "2222222222222222222222222222222222222222";
    link(a);
    git_at(&root, Some(NOW), &["commit", "-qm", "z"]);
    git(&root, &["checkout", "-q", "-b", "remote-side"]);
    git_at(
        &root,
        Some(980_000_000),
        &["commit", "-q", "--allow-empty", "-m", "s"],
    );
    git_at(
        &root,
        Some(980_000_100),
        &["commit", "-q", "--allow-empty", "-m", "h"],
    );
    let h = git(&root, &["rev-parse", "HEAD"]);
    git(&root, &["checkout", "-q", "main"]);
    link(b);
    git_at(&root, Some(NOW + 100), &["commit", "-qm", "w"]);
    git_at(
        &root,
        Some(NOW + 200),
        &["merge", "-q", "--no-ff", "-m", "v", "remote-side"],
    );
    git(&root, &["update-ref", "refs/remotes/origin/main", &h]);

    let root = root.to_str().unwrap();
    let by_git =
        ctrlgit_core::ops::pushed_gitlinks_cli(root, "refs/heads/main", "origin").expect("git");
    let in_process =
        ctrlgit_core::git::inproc_push::pushed_gitlinks(root, "refs/heads/main", "origin")
            .expect("in process")
            .expect("few commits");
    assert_eq!(
        in_process.changed, by_git.changed,
        "the in-process read and git's disagree on what the push records"
    );
    assert_eq!(
        in_process
            .changed
            .iter()
            .find(|(gitlink, _)| gitlink.path == "lib")
            .map(|(_, ids)| ids.len()),
        Some(1),
        "only W's"
    );
}

#[test]
fn ahead_is_what_git_counts_under_remote_commits_dated_before_their_parent() {
    let area = Area::new("ahead");
    let root = area.0.join("repo");
    skewed_history(&root);
    git(
        &root,
        &["remote", "add", "origin", "https://example.invalid/x.git"],
    );
    git(&root, &["config", "branch.main.remote", "origin"]);
    git(&root, &["config", "branch.main.merge", "refs/heads/main"]);

    let by_git: i64 = git(&root, &["rev-list", "--count", "origin/main..main"])
        .parse()
        .expect("a count");
    assert_eq!(by_git, 2);
    assert_eq!(
        git(
            &root,
            &[
                "for-each-ref",
                "--format=%(upstream:track)",
                "refs/heads/main"
            ]
        ),
        "[ahead 2]"
    );
    let branches = ctrlgit_core::repo::local_branches(root.to_str().unwrap()).expect("branches");
    let main = branches.iter().find(|b| b.name == "main").expect("main");
    let upstream = main.upstream.as_ref().expect("its upstream");
    assert_eq!(
        i64::from(upstream.ahead),
        by_git,
        "ahead of origin/main: in process {} and git {by_git}",
        upstream.ahead
    );
    assert_eq!(upstream.behind, 0);
}
