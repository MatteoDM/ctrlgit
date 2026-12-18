//! Pushing a parent whose commits record submodule commits no remote of the submodule has:
//! `ops::unpushed_submodules` finds them as `git push --recurse-submodules=check` does (checked
//! against it here), the user's `push.recurseSubmodules` / `submodule.recurse` leave it to git,
//! `ops::push_submodules` pushes the submodule's branch, and the in-process reads give what
//! their `git` commands give. Every remote is a bare repository reached through a path.

mod common;

use ctrlgit_core::git::inproc_push;
use ctrlgit_core::ops::{
    is_submodule_push_failure, push, push_recursion_configured_cli, push_remote, push_submodules,
    pushed_gitlinks_cli, submodule_commits_cli, unpushed_submodules,
};
use ctrlgit_core::types::UnpushedSubmodule;
use ctrlgit_core::{clear_git_command_log, get_git_command_log};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// Lets git clone local submodules (`protocol.file.allow`) for every git this binary starts,
/// CtrlGit's included, and keeps the user's global and system configuration (a
/// `push.recurseSubmodules` of theirs) out of CtrlGit's commands.
fn isolate_git() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: every test calls this before it starts any process, and `call_once` holds the
    // others until the variables are set; nothing reads the environment meanwhile.
    ONCE.call_once(|| unsafe {
        let empty = std::env::temp_dir().join("ctrlgit_tests_empty_gitconfig");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&empty);
        std::env::set_var("GIT_CONFIG_GLOBAL", &empty);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        std::env::set_var("GIT_CONFIG_COUNT", "1");
        std::env::set_var("GIT_CONFIG_KEY_0", "protocol.file.allow");
        std::env::set_var("GIT_CONFIG_VALUE_0", "always");
    });
}

struct TestArea(PathBuf);

impl TestArea {
    fn new(name: &str) -> Self {
        isolate_git();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_subpush_{name}_{}_{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create temporary area");
        Self(root)
    }
}

impl Drop for TestArea {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn configure(repo: &Path) {
    git(repo, &["config", "user.name", "CtrlGit Test"]);
    git(repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
}

fn run(root: &Path, args: &[&str]) -> std::process::Output {
    common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git")
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = run(root, args);
    assert!(
        output.status.success(),
        "git {args:?} failed: {}\n{}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn commit_file(repo: &Path, path: &str, content: &str, message: &str) -> String {
    std::fs::write(repo.join(path), content).expect("write file");
    git(repo, &["add", path]);
    git(repo, &["commit", "-qm", message]);
    git(repo, &["rev-parse", "HEAD"])
}

fn root(path: &Path) -> &str {
    path.to_str().expect("UTF-8 temp path")
}

/// `lib.git` and `parent.git` (bare), and a clone of the parent with `lib.git` at `deps/lib`,
/// both pushed: nothing is missing yet. The submodule's clone is on `main`.
struct Fixture {
    area: TestArea,
    lib_remote: PathBuf,
    parent: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let area = TestArea::new(name);
        let seed = area.0.join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        git(&seed, &["init", "-q", "-b", "main"]);
        configure(&seed);
        commit_file(&seed, "lib.txt", "v1\n", "lib v1");
        let lib_remote = area.0.join("lib.git");
        git(
            &area.0,
            &["clone", "-q", "--bare", root(&seed), root(&lib_remote)],
        );
        let parent_remote = area.0.join("parent.git");
        git(
            &area.0,
            &["init", "-q", "--bare", "-b", "main", root(&parent_remote)],
        );
        let parent = area.0.join("parent");
        std::fs::create_dir_all(&parent).unwrap();
        git(&parent, &["init", "-q", "-b", "main"]);
        configure(&parent);
        git(&parent, &["remote", "add", "origin", root(&parent_remote)]);
        commit_file(&parent, "root.txt", "root\n", "root");
        git(
            &parent,
            &["submodule", "add", "-q", root(&lib_remote), "deps/lib"],
        );
        configure(&parent.join("deps/lib"));
        git(&parent, &["commit", "-qm", "add submodule"]);
        git(&parent, &["push", "-q", "-u", "origin", "main"]);
        Self {
            area,
            lib_remote,
            parent,
        }
    }

    fn sub(&self) -> PathBuf {
        self.parent.join("deps/lib")
    }

    /// A commit in the submodule, recorded by a commit of the parent: neither pushed.
    fn record_new_lib_commit(&self, content: &str) -> String {
        let commit = commit_file(&self.sub(), "lib.txt", content, content);
        git(&self.parent, &["add", "deps/lib"]);
        git(
            &self.parent,
            &["commit", "-qm", &format!("lib at {content}")],
        );
        commit
    }

    fn check(&self) -> Vec<UnpushedSubmodule> {
        unpushed_submodules(root(&self.parent), None, None).expect("check the submodules")
    }

    /// What `git push --recurse-submodules=check` says: whether it would refuse.
    fn git_check_refuses(&self) -> bool {
        let output = run(
            &self.parent,
            &["push", "--dry-run", "--recurse-submodules=check"],
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        let refused = stderr.contains("not be found on any remote");
        assert!(refused || output.status.success(), "{stderr}");
        refused
    }

    fn on_lib_remote(&self, commit: &str) -> bool {
        run(
            &self.lib_remote,
            &["cat-file", "-e", &format!("{commit}^{{commit}}")],
        )
        .status
        .success()
    }

    /// Both ways of reading agree on what this push sends: the in-process reads and git's.
    fn reads_agree(&self, tip: &str, remote: &str) {
        let paths = ["deps/lib"];
        let parent = root(&self.parent);
        let cli = pushed_gitlinks_cli(parent, tip, remote, &paths).expect("git log");
        let inproc = inproc_push::pushed_gitlinks(parent, tip, remote, &paths).expect("gix walk");
        assert_eq!(inproc, cli, "gitlinks pushed from {tip} to {remote}");
        let sub = self.sub();
        let commits: Vec<String> = cli.changed.values().flatten().cloned().collect();
        let cli = submodule_commits_cli(root(&sub), &commits).expect("git rev-list");
        let inproc = inproc_push::submodule_commits(root(&sub), &commits).expect("gix walk");
        assert_eq!(inproc, cli, "submodule commits {commits:?}");
        assert_eq!(
            inproc_push::push_recursion_configured(parent).expect("gix config"),
            push_recursion_configured_cli(parent)
        );
        for (repo, branch) in [
            (parent, tip.trim_start_matches("refs/heads/")),
            (root(&sub), "main"),
        ] {
            assert_eq!(
                inproc_push::push_remote(repo, branch).expect("gix config"),
                push_remote(repo, Some(branch)).ok(),
                "where {branch} of {repo} pushes"
            );
        }
    }
}

#[test]
fn a_submodule_commit_no_remote_has_is_named_and_pushed_first_on_request() {
    let f = Fixture::new("missing");
    assert!(f.check().is_empty());
    assert!(!f.git_check_refuses());

    let commit = f.record_new_lib_commit("v2");
    assert!(f.git_check_refuses());
    f.reads_agree("refs/heads/main", "origin");
    assert_eq!(
        f.check(),
        vec![UnpushedSubmodule {
            path: "deps/lib".into(),
            commits: vec![commit.clone()],
            branch: Some("main".into()),
            remote: Some("origin".into()),
            unchecked: None,
        }]
    );

    let message = push_submodules(root(&f.parent), &f.check()).expect("push the submodule");
    assert!(message.contains("deps/lib"), "{message}");
    assert!(f.on_lib_remote(&commit));
    assert!(f.check().is_empty());
    assert!(!f.git_check_refuses());
    push(root(&f.parent), None).expect("push the parent");
    assert_eq!(
        git(&f.parent, &["rev-parse", "origin/main"]),
        git(&f.parent, &["rev-parse", "HEAD"])
    );
}

#[test]
fn every_commit_pushed_counts_and_the_one_recorded_now_comes_first() {
    let f = Fixture::new("several");
    let first = f.record_new_lib_commit("v2");
    let second = f.record_new_lib_commit("v3");
    f.reads_agree("refs/heads/main", "origin");
    let found = f.check();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].commits, vec![second.clone(), first.clone()]);

    // The submodule pushed by hand up to the first: only the second is missing.
    git(
        &f.sub(),
        &["push", "-q", "origin", &format!("{first}:refs/heads/main")],
    );
    git(&f.sub(), &["fetch", "-q"]);
    f.reads_agree("refs/heads/main", "origin");
    assert_eq!(f.check()[0].commits, vec![second]);
}

#[test]
fn the_users_git_configuration_decides_instead() {
    let f = Fixture::new("configured");
    f.record_new_lib_commit("v2");
    assert_eq!(f.check().len(), 1);
    for (key, value) in [
        ("push.recurseSubmodules", "no"),
        ("push.recurseSubmodules", "check"),
        ("submodule.recurse", "false"),
        ("submodule.recurse", "true"),
    ] {
        git(&f.parent, &["config", key, value]);
        assert!(f.check().is_empty(), "{key}={value}");
        f.reads_agree("refs/heads/main", "origin");
        git(&f.parent, &["config", "--unset", key]);
    }
    // With `check` the push is git's, which refuses and says why.
    git(&f.parent, &["config", "push.recurseSubmodules", "check"]);
    let error = push(root(&f.parent), None)
        .expect_err("git refuses")
        .to_string();
    assert!(error.contains("not be found on any remote"), "{error}");
}

#[test]
fn a_commit_on_no_branch_is_named_and_nothing_is_pushed() {
    let f = Fixture::new("detached");
    git(&f.sub(), &["checkout", "-q", "--detach"]);
    let commit = f.record_new_lib_commit("v2");
    assert!(f.git_check_refuses());
    f.reads_agree("refs/heads/main", "origin");
    let found = f.check();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].commits, vec![commit.clone()]);
    assert_eq!(
        (found[0].branch.as_deref(), found[0].remote.as_deref()),
        (None, None)
    );
    let error = push_submodules(root(&f.parent), &found).expect_err("no branch to push");
    assert!(error.to_string().contains("on no branch"), "{error}");
    assert!(!f.on_lib_remote(&commit));

    // Put on a branch other than the checked-out one: that branch is pushed, set upstream.
    git(&f.sub(), &["branch", "feature"]);
    let found = f.check();
    assert_eq!(found[0].branch.as_deref(), Some("feature"));
    assert_eq!(found[0].remote.as_deref(), Some("origin"));
    push_submodules(root(&f.parent), &found).expect("push the submodule's branch");
    assert!(f.on_lib_remote(&commit));
    assert_eq!(
        git(
            &f.sub(),
            &["rev-parse", "--abbrev-ref", "feature@{upstream}"]
        ),
        "origin/feature"
    );
    assert!(f.check().is_empty());

    // A commit only the reflog reaches passes, as in git: nobody can push it from here.
    git(&f.sub(), &["checkout", "-q", "--detach", "feature"]);
    let orphan = f.record_new_lib_commit("v3");
    git(&f.sub(), &["checkout", "-q", "main"]);
    assert!(!f.git_check_refuses());
    f.reads_agree("refs/heads/main", "origin");
    assert!(f.check().is_empty(), "{orphan} is reachable from nothing");
}

#[test]
fn only_the_commits_the_remote_lacks_are_looked_at() {
    let f = Fixture::new("range");
    let commit = f.record_new_lib_commit("v2");
    // The parent's commit pushed without its submodule (someone did): git's check, which only
    // looks at what this push sends, passes, and so does CtrlGit's.
    git(
        &f.parent,
        &["push", "-q", "--recurse-submodules=no", "origin", "main"],
    );
    assert!(!f.git_check_refuses());
    f.reads_agree("refs/heads/main", "origin");
    assert!(f.check().is_empty());

    // A new branch without new commits sends nothing new; with a commit of its own it does,
    // even though nothing of it is on the remote under its name.
    git(&f.parent, &["checkout", "-q", "-b", "topic"]);
    assert!(f.check().is_empty());
    let next = f.record_new_lib_commit("v3");
    f.reads_agree("refs/heads/topic", "origin");
    let found = f.check();
    assert_eq!(found[0].commits, vec![next]);
    assert!(!found[0].commits.contains(&commit));
    // To another remote that has nothing: every gitlink the branch records counts.
    let other = f.area.0.join("other.git");
    git(&f.area.0, &["init", "-q", "--bare", root(&other)]);
    git(&f.parent, &["remote", "add", "other", root(&other)]);
    f.reads_agree("refs/heads/topic", "other");
    let found = unpushed_submodules(root(&f.parent), Some("topic"), Some("other")).unwrap();
    assert_eq!(found[0].commits.len(), 2, "{found:?}");
}

#[test]
fn a_merge_counts_a_gitlink_only_where_it_differs_from_every_parent() {
    let f = Fixture::new("merge");
    let base = git(&f.parent, &["rev-parse", "HEAD"]);
    let a = f.record_new_lib_commit("a");
    git(&f.parent, &["checkout", "-q", "-b", "side", &base]);
    git(
        &f.sub(),
        &["checkout", "-q", "-B", "side-lib", "origin/main"],
    );
    let b = f.record_new_lib_commit("b");
    git(&f.parent, &["checkout", "-q", "main"]);
    git(&f.sub(), &["checkout", "-q", "main"]);
    // Taking main's side: the merge records `a`, which a parent has; `b` still counts from the
    // side branch's own commit.
    let merged = run(&f.parent, &["merge", "-q", "--no-edit", "side"]);
    if !merged.status.success() {
        git(
            &f.parent,
            &[
                "update-index",
                "--cacheinfo",
                &format!("160000,{a},deps/lib"),
            ],
        );
        git(
            &f.parent,
            &["commit", "-qm", "merge side, keep a", "--no-edit"],
        );
    }
    f.reads_agree("refs/heads/main", "origin");
    let mut commits = f.check()[0].commits.clone();
    commits.sort();
    let mut expected = vec![a.clone(), b.clone()];
    expected.sort();
    assert_eq!(commits, expected);

    // A merge recording a third commit, which neither parent had: that one counts too.
    let c = commit_file(&f.sub(), "lib.txt", "c\n", "c");
    git(&f.parent, &["checkout", "-q", "-b", "other", &base]);
    git(&f.parent, &["commit", "-q", "--allow-empty", "-m", "other"]);
    git(&f.parent, &["checkout", "-q", "main"]);
    git(&f.parent, &["merge", "-q", "--no-commit", "other"]);
    git(
        &f.parent,
        &[
            "update-index",
            "--cacheinfo",
            &format!("160000,{c},deps/lib"),
        ],
    );
    git(&f.parent, &["commit", "-qm", "merge other at c"]);
    f.reads_agree("refs/heads/main", "origin");
    let found = f.check();
    assert_eq!(found[0].commits.first(), Some(&c));
    assert_eq!(found[0].commits.len(), 3);
}

/// What `git push --dry-run --recurse-submodules=check origin <refspec>` says: whether it refuses.
fn git_check_refuses_push_of(parent: &Path, refspec: &str) -> bool {
    let output = run(
        parent,
        &[
            "push",
            "--dry-run",
            "--recurse-submodules=check",
            "origin",
            refspec,
        ],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    let refused = stderr.contains("not be found on any remote");
    assert!(refused || output.status.success(), "{stderr}");
    refused
}

/// The branch pushed, not the one checked out, says which submodules a push records (git reads
/// `.gitmodules` from the pushed commit): `main` adds the submodule and records a commit of it no
/// remote has, while the branch checked out has no `.gitmodules` at all.
#[test]
#[allow(non_snake_case)]
fn submodule_push_first__a_branch_not_checked_out_that_records_a_submodule_is_checked() {
    let f = Fixture::new("not_checked_out");
    let commit = f.record_new_lib_commit("v2");
    let first = git(&f.parent, &["rev-list", "--max-parents=0", "HEAD"]);
    git(&f.parent, &["switch", "-q", "-c", "plain", &first]);
    assert!(!f.parent.join(".gitmodules").exists());
    assert!(
        f.sub().join(".git").exists(),
        "git leaves the submodule's folder"
    );
    assert!(git_check_refuses_push_of(&f.parent, "main"));

    let found = unpushed_submodules(root(&f.parent), Some("main"), Some("origin"))
        .expect("check the submodules of main");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].path, "deps/lib");
    assert_eq!(found[0].commits, vec![commit]);
}

/// A submodule moved in the working tree since the pushed commit (`git mv`, not committed) is
/// found where the pushed commits record it and checked in the folder it has now, by its name:
/// the working tree's `.gitmodules` alone gives a path no pushed commit has.
#[test]
#[allow(non_snake_case)]
fn submodule_push_first__a_submodule_moved_since_the_pushed_commit_is_checked_in_its_folder() {
    let f = Fixture::new("moved");
    let commit = f.record_new_lib_commit("v2");
    std::fs::create_dir_all(f.parent.join("vendor")).unwrap();
    git(&f.parent, &["mv", "deps/lib", "vendor/lib"]);
    assert!(f.parent.join("vendor/lib/.git").exists());
    assert!(git_check_refuses_push_of(&f.parent, "main"));
    // The pushed commit's `.gitmodules`, read in process as `git config --blob` lists it.
    assert_eq!(
        ctrlgit_core::git::inproc_state::gitmodules_at(root(&f.parent), "refs/heads/main")
            .expect("gix read")
            .expect("main has a .gitmodules"),
        git(
            &f.parent,
            &[
                "config",
                "-z",
                "--blob",
                "refs/heads/main:.gitmodules",
                "--get-regexp",
                "^submodule\\.",
            ],
        )
    );

    let found = unpushed_submodules(root(&f.parent), None, None).expect("check the submodules");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].path, "vendor/lib", "where it is checked out now");
    assert_eq!(found[0].commits, vec![commit.clone()]);
    assert_eq!(found[0].branch.as_deref(), Some("main"));

    push_submodules(root(&f.parent), &found).expect("push the submodule from its folder");
    assert!(f.on_lib_remote(&commit));
}

#[test]
fn without_a_gitmodules_nothing_is_read() {
    let area = TestArea::new("plain");
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    configure(&repo);
    commit_file(&repo, "a.txt", "a\n", "a");
    clear_git_command_log();
    assert!(
        unpushed_submodules(root(&repo), None, None)
            .unwrap()
            .is_empty()
    );
    let ran: Vec<String> = get_git_command_log()
        .into_iter()
        .filter(|entry| Path::new(&entry.repo_path).starts_with(&repo))
        .map(|entry| entry.command)
        .collect();
    assert!(ran.is_empty(), "{ran:?}");
}

#[test]
fn a_submodule_without_remote_branches_or_not_checked_out_passes_as_in_git() {
    let f = Fixture::new("no_remote_refs");
    f.record_new_lib_commit("v2");
    // Its remote-tracking branches gone: git's check passes it.
    for name in git(
        &f.sub(),
        &["for-each-ref", "--format=%(refname)", "refs/remotes/"],
    )
    .lines()
    {
        git(&f.sub(), &["update-ref", "--no-deref", "-d", name]);
    }
    assert!(!f.git_check_refuses());
    f.reads_agree("refs/heads/main", "origin");
    assert!(f.check().is_empty());

    // Not checked out, its clone still in `.git/modules` (plan after review 2026-11-25, phase
    // 7: the review deduced git checks it there): git's check runs `rev-list` in the empty
    // folder, fails ("not a git repository") and passes it, with Git 2.54, 2.55 and 2.56 alike.
    // Nothing to look at, as in git.
    let f = Fixture::new("not_checked_out");
    f.record_new_lib_commit("v2");
    git(&f.parent, &["submodule", "deinit", "-q", "-f", "deps/lib"]);
    assert!(f.parent.join(".git/modules/deps/lib").is_dir());
    assert!(!f.git_check_refuses());
    assert!(f.check().is_empty());
}

/// On a real repository (`CTRLGIT_COMPARE_REPO`), the worst case of the check: a remote with no
/// remote-tracking branch, so every commit of `HEAD`'s branch is looked at. Prints both reads'
/// times and checks they agree (or that the in-process one declined, past its limit). `CTRLGIT_COMPARE_PATHS` (comma-separated) are the gitlink paths
/// looked at, `deps/lib` by default.
#[test]
#[ignore]
fn existing_repository_push_check_matches_git() {
    let Ok(repo) = std::env::var("CTRLGIT_COMPARE_REPO") else {
        return;
    };
    let paths = std::env::var("CTRLGIT_COMPARE_PATHS").unwrap_or_else(|_| "deps/lib".into());
    let paths: Vec<&str> = paths.split(',').collect();
    let branch = git(Path::new(&repo), &["symbolic-ref", "--short", "HEAD"]);
    let tip = format!("refs/heads/{branch}");
    let started = std::time::Instant::now();
    let cli = pushed_gitlinks_cli(&repo, &tip, "no-such-remote", &paths).expect("git log");
    let git_time = started.elapsed();
    let started = std::time::Instant::now();
    // Past its limit the in-process read declines, and git answers.
    let inproc = inproc_push::pushed_gitlinks(&repo, &tip, "no-such-remote", &paths);
    let inproc_time = started.elapsed();
    let commits = git(Path::new(&repo), &["rev-list", "--count", &tip]);
    println!(
        "{commits} commits, {} gitlink paths changed: git {git_time:?}, in process {inproc_time:?}",
        cli.changed.len()
    );
    match inproc {
        Ok(inproc) => assert_eq!(inproc, cli),
        Err(declined) => println!("in process declined: {declined}"),
    }
}

#[test]
fn a_submodule_ignored_by_its_settings_is_still_checked_as_git_does() {
    let f = Fixture::new("ignored");
    git(
        &f.parent,
        &[
            "config",
            "-f",
            ".gitmodules",
            "submodule.deps/lib.ignore",
            "all",
        ],
    );
    git(&f.parent, &["commit", "-qam", "ignore lib"]);
    // `git add` leaves a submodule set to `ignore = all` alone: recorded by hand.
    let commit = commit_file(&f.sub(), "lib.txt", "v2\n", "v2");
    let cacheinfo = format!("160000,{commit},deps/lib");
    git(&f.parent, &["update-index", "--cacheinfo", &cacheinfo]);
    git(&f.parent, &["commit", "-qm", "lib at v2"]);
    git(&f.parent, &["config", "diff.ignoreSubmodules", "all"]);
    assert!(f.git_check_refuses());
    f.reads_agree("refs/heads/main", "origin");
    assert_eq!(f.check()[0].commits, vec![commit]);
}

#[test]
fn a_refused_submodule_push_says_it_was_the_submodules_and_pushes_nothing_here() {
    let f = Fixture::new("sub_rejected");
    f.record_new_lib_commit("v2");
    // Someone else pushed to the library meanwhile.
    let other = f.area.0.join("other");
    git(
        &f.area.0,
        &["clone", "-q", root(&f.lib_remote), root(&other)],
    );
    configure(&other);
    commit_file(&other, "theirs.txt", "theirs\n", "theirs");
    git(&other, &["push", "-q"]);
    let parent_remote_before = git(&f.parent, &["rev-parse", "origin/main"]);

    let error = push_submodules(root(&f.parent), &f.check())
        .expect_err("the library's remote refuses")
        .to_string();
    assert!(is_submodule_push_failure(&error), "{error}");
    assert!(
        error.contains("deps/lib") && error.contains("pull there first"),
        "{error}"
    );
    assert_eq!(
        git(&f.parent, &["rev-parse", "origin/main"]),
        parent_remote_before
    );
}

#[test]
fn a_branch_whose_upstream_is_on_another_remote_is_pushed_without_losing_it() {
    // A fork's triangular setup in the submodule: `feature` tracks `origin/main`, pushes go to
    // `fork` (`remote.pushDefault`).
    let f = Fixture::new("triangular");
    let fork = f.area.0.join("fork.git");
    git(
        &f.area.0,
        &["clone", "-q", "--bare", root(&f.lib_remote), root(&fork)],
    );
    let sub = f.sub();
    git(&sub, &["remote", "add", "fork", root(&fork)]);
    git(&sub, &["fetch", "-q", "fork"]);
    git(&sub, &["config", "remote.pushDefault", "fork"]);
    git(&sub, &["checkout", "-q", "--detach"]);
    let commit = f.record_new_lib_commit("v2");
    git(&sub, &["branch", "-q", "--track", "feature", "origin/main"]);
    git(&sub, &["update-ref", "refs/heads/feature", &commit]);

    let found = f.check();
    assert_eq!(found[0].branch.as_deref(), Some("feature"));
    assert_eq!(found[0].remote.as_deref(), Some("fork"));
    push_submodules(root(&f.parent), &found).expect("push to the fork");
    assert_eq!(git(&fork, &["rev-parse", "refs/heads/feature"]), commit);
    assert_eq!(
        git(&sub, &["rev-parse", "--abbrev-ref", "feature@{upstream}"]),
        "origin/main",
        "the upstream stays"
    );
    assert!(f.check().is_empty());
}

#[test]
fn every_commit_is_checked_on_its_own_where_git_passes_the_whole_submodule() {
    // A commit only the reflog reaches makes git pass the whole submodule; CtrlGit still names
    // the other one, which nobody could fetch either.
    let f = Fixture::new("one_by_one");
    git(&f.sub(), &["checkout", "-q", "--detach"]);
    f.record_new_lib_commit("abandoned");
    git(&f.sub(), &["checkout", "-q", "main"]);
    let kept = f.record_new_lib_commit("kept");
    assert!(!f.git_check_refuses(), "git passes the submodule");
    f.reads_agree("refs/heads/main", "origin");
    assert_eq!(f.check()[0].commits, vec![kept]);
}

/// A submodule whose name has a space (`git submodule add <url> "Third Party/x"` names it after
/// its path) is checked too: `.gitmodules` is read with its name whole.
#[test]
fn a_submodule_named_with_a_space_is_checked_too() {
    let f = Fixture::new("spaced_name");
    git(
        &f.parent,
        &[
            "submodule",
            "add",
            "-q",
            root(&f.lib_remote),
            "Third Party/x",
        ],
    );
    let sub = f.parent.join("Third Party/x");
    configure(&sub);
    git(&f.parent, &["commit", "-qm", "add Third Party/x"]);
    git(&f.parent, &["push", "-q", "origin", "main"]);
    assert!(
        git(&f.parent, &["config", "-f", ".gitmodules", "--list"])
            .contains("submodule.Third Party/x.path=Third Party/x"),
        "git names it after its path"
    );
    assert!(f.check().is_empty());

    let commit = commit_file(&sub, "lib.txt", "spaced\n", "spaced");
    git(&f.parent, &["add", "Third Party/x"]);
    git(&f.parent, &["commit", "-qm", "Third Party/x moved"]);
    assert!(f.git_check_refuses());
    assert_eq!(
        f.check(),
        vec![UnpushedSubmodule {
            path: "Third Party/x".into(),
            commits: vec![commit],
            branch: Some("main".into()),
            remote: Some("origin".into()),
            unchecked: None,
        }]
    );
}

/// Three levels, all pushed: `parent` (`parent.git`) records `lib` (`lib.git`), which records
/// `inner` (`inner.git`); both submodules' clones are on `main`.
struct Nested {
    area: TestArea,
    inner_remote: PathBuf,
    lib_remote: PathBuf,
    parent: PathBuf,
}

impl Nested {
    fn new(name: &str) -> Self {
        let area = TestArea::new(name);
        let a = &area.0;
        let inner_seed = a.join("inner_seed");
        std::fs::create_dir_all(&inner_seed).unwrap();
        git(&inner_seed, &["init", "-q", "-b", "main"]);
        configure(&inner_seed);
        commit_file(&inner_seed, "inner.txt", "i1\n", "i1");
        let inner_remote = a.join("inner.git");
        git(
            a,
            &[
                "clone",
                "-q",
                "--bare",
                root(&inner_seed),
                root(&inner_remote),
            ],
        );
        let lib_seed = a.join("lib_seed");
        std::fs::create_dir_all(&lib_seed).unwrap();
        git(&lib_seed, &["init", "-q", "-b", "main"]);
        configure(&lib_seed);
        commit_file(&lib_seed, "lib.txt", "l1\n", "l1");
        git(
            &lib_seed,
            &["submodule", "add", "-q", root(&inner_remote), "inner"],
        );
        git(&lib_seed, &["commit", "-qm", "add inner"]);
        let lib_remote = a.join("lib.git");
        git(
            a,
            &["clone", "-q", "--bare", root(&lib_seed), root(&lib_remote)],
        );
        let parent_remote = a.join("parent.git");
        git(
            a,
            &["init", "-q", "--bare", "-b", "main", root(&parent_remote)],
        );
        let parent = a.join("parent");
        std::fs::create_dir_all(&parent).unwrap();
        git(&parent, &["init", "-q", "-b", "main"]);
        configure(&parent);
        git(&parent, &["remote", "add", "origin", root(&parent_remote)]);
        commit_file(&parent, "root.txt", "r\n", "r");
        git(
            &parent,
            &["submodule", "add", "-q", root(&lib_remote), "lib"],
        );
        git(
            &parent,
            &["submodule", "update", "-q", "--init", "--recursive"],
        );
        git(&parent, &["commit", "-qm", "add lib"]);
        git(&parent, &["push", "-q", "-u", "origin", "main"]);
        let lib = parent.join("lib");
        configure(&lib);
        configure(&lib.join("inner"));
        git(&lib.join("inner"), &["checkout", "-q", "main"]);
        git(&lib, &["checkout", "-q", "main"]);
        Self {
            area,
            inner_remote,
            lib_remote,
            parent,
        }
    }

    fn lib(&self) -> PathBuf {
        self.parent.join("lib")
    }

    fn inner(&self) -> PathBuf {
        self.lib().join("inner")
    }

    /// A commit of `inner`, recorded by a commit of `lib`, recorded by the parent: none pushed.
    /// Returns the commits of `inner` and `lib`.
    fn record_through_both_levels(&self, content: &str) -> (String, String) {
        let inner_commit = commit_file(&self.inner(), "inner.txt", content, content);
        git(&self.lib(), &["add", "inner"]);
        git(
            &self.lib(),
            &["commit", "-qm", &format!("inner at {content}")],
        );
        let lib_commit = git(&self.lib(), &["rev-parse", "HEAD"]);
        git(&self.parent, &["add", "lib"]);
        git(
            &self.parent,
            &["commit", "-qm", &format!("lib at {content}")],
        );
        (inner_commit, lib_commit)
    }

    fn check(&self) -> Vec<UnpushedSubmodule> {
        unpushed_submodules(root(&self.parent), None, None).expect("check the submodules")
    }

    fn published(remote: &Path, commit: &str) -> bool {
        run(remote, &["cat-file", "-e", &format!("{commit}^{{commit}}")])
            .status
            .success()
    }
}

/// Code review 2026-11-25 (`flows_push_push_submodules_first_checks_the_level_below`): a commit
/// of `inner` no remote has, recorded by a commit of `lib`, recorded by the parent. *Push
/// Submodules First* used to push `lib` without looking below it, publishing a commit of `lib`
/// whose own submodule commit nobody could fetch (so does `git push --recurse-submodules=on-demand`
/// when `lib` sets nothing). Now the question names both levels, deepest first, and they are
/// pushed in that order.
#[test]
fn push_submodules_first_checks_the_level_below() {
    let n = Nested::new("level_below");
    let (inner_commit, lib_commit) = n.record_through_both_levels("i2\n");

    let missing = n.check();
    assert_eq!(
        missing,
        vec![
            UnpushedSubmodule {
                path: "lib/inner".into(),
                commits: vec![inner_commit.clone()],
                branch: Some("main".into()),
                remote: Some("origin".into()),
                unchecked: None,
            },
            UnpushedSubmodule {
                path: "lib".into(),
                commits: vec![lib_commit.clone()],
                branch: Some("main".into()),
                remote: Some("origin".into()),
                unchecked: None,
            },
        ]
    );
    let message = push_submodules(root(&n.parent), &missing).expect("push both levels");
    assert_eq!(
        message, "Pushed submodule 'lib/inner' (main), 'lib' (main)",
        "the deepest first"
    );
    assert!(Nested::published(&n.inner_remote, &inner_commit));
    assert!(Nested::published(&n.lib_remote, &lib_commit));
    assert!(n.check().is_empty());
    // What git's own check says now, at both levels.
    for repo in [n.parent.clone(), n.lib()] {
        let output = run(&repo, &["push", "--dry-run", "--recurse-submodules=check"]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// Given only the first level (a list read before the commit below was made), *Push Submodules
/// First* still looks below each submodule before pushing it and pushes that level first.
#[test]
fn push_submodules_first_pushes_the_level_below_even_when_not_listed() {
    let n = Nested::new("below_unlisted");
    let (inner_commit, lib_commit) = n.record_through_both_levels("i2\n");
    let first_level: Vec<UnpushedSubmodule> =
        n.check().into_iter().filter(|s| s.path == "lib").collect();
    assert_eq!(first_level.len(), 1);
    let message = push_submodules(root(&n.parent), &first_level).expect("push both levels");
    assert_eq!(message, "Pushed submodule 'lib/inner' (main), 'lib' (main)");
    assert!(Nested::published(&n.inner_remote, &inner_commit));
    assert!(Nested::published(&n.lib_remote, &lib_commit));
}

/// A commit below made on a detached HEAD is named at its level, with no branch, and nothing is
/// pushed at any level: publishing `lib` would record a commit nobody can fetch.
#[test]
fn a_commit_on_no_branch_below_a_submodule_stops_every_level() {
    let n = Nested::new("below_detached");
    git(&n.inner(), &["checkout", "-q", "--detach"]);
    let (inner_commit, lib_commit) = n.record_through_both_levels("i2\n");
    let missing = n.check();
    let paths: Vec<(&str, Option<&str>)> = missing
        .iter()
        .map(|s| (s.path.as_str(), s.branch.as_deref()))
        .collect();
    assert_eq!(paths, vec![("lib/inner", None), ("lib", Some("main"))]);
    let error = push_submodules(root(&n.parent), &missing).expect_err("no branch below");
    assert!(
        error
            .to_string()
            .contains("submodule 'lib/inner' is on no branch"),
        "{error}"
    );
    assert!(!Nested::published(&n.inner_remote, &inner_commit));
    assert!(!Nested::published(&n.lib_remote, &lib_commit));

    // Asked with only the first level, the same refusal, found below before `lib` is pushed.
    let first_level: Vec<UnpushedSubmodule> =
        missing.into_iter().filter(|s| s.path == "lib").collect();
    let error = push_submodules(root(&n.parent), &first_level).expect_err("no branch below");
    assert!(error.to_string().contains("'lib/inner'"), "{error}");
    assert!(!Nested::published(&n.lib_remote, &lib_commit));
}

/// The level below is read in process, and only below a submodule that has commits to push: the
/// three levels checked start no git, and a submodule whose own submodules are all pushed adds
/// nothing to the list.
#[test]
fn the_level_below_is_read_in_process_and_only_when_needed() {
    let n = Nested::new("below_inproc");
    let (inner_commit, _) = n.record_through_both_levels("i2\n");
    let ran_in = |check: &dyn Fn() -> Vec<UnpushedSubmodule>| {
        clear_git_command_log();
        let paths: Vec<String> = check().into_iter().map(|s| s.path).collect();
        let ran: Vec<String> = get_git_command_log()
            .into_iter()
            .filter(|entry| Path::new(&entry.repo_path).starts_with(&n.parent))
            .map(|entry| entry.command)
            .collect();
        (paths, ran)
    };
    let (paths, ran) = ran_in(&|| n.check());
    assert_eq!(paths, vec!["lib/inner", "lib"]);
    assert!(ran.is_empty(), "{ran:?}");

    git(&n.inner(), &["push", "-q", "origin", "main"]);
    assert!(Nested::published(&n.inner_remote, &inner_commit));
    let (paths, ran) = ran_in(&|| n.check());
    assert_eq!(paths, vec!["lib"]);
    assert!(ran.is_empty(), "{ran:?}");
}

/// Where the submodule's own configuration sets `push.recurseSubmodules` (or `submodule.recurse`),
/// CtrlGit does not look below it: the `git push` it runs there decides, as git's `on-demand`
/// (which pushes each submodule with `--recurse-submodules=only-is-on-demand`) does. `on-demand`
/// and `only` push `inner` first, `check` refuses and pushes nothing, `no` pushes `lib` alone. Where it is
/// not set, git would push `lib` without looking and CtrlGit looks (the tests above).
#[test]
fn the_submodules_own_push_setting_decides_below_it_as_in_git() {
    for (key, value) in [
        ("push.recurseSubmodules", "on-demand"),
        // A plain `git push` there would push `inner` and not `lib`: git's own recursion reads
        // `only` as `on-demand`.
        ("push.recurseSubmodules", "only"),
        ("submodule.recurse", "true"),
        ("push.recurseSubmodules", "check"),
        ("push.recurseSubmodules", "no"),
    ] {
        let n = Nested::new("below_configured");
        git(&n.lib(), &["config", key, value]);
        let (inner_commit, lib_commit) = n.record_through_both_levels("i2\n");
        let missing = n.check();
        let paths: Vec<&str> = missing.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(paths, vec!["lib"], "{key}={value}");
        let result = push_submodules(root(&n.parent), &missing);
        let (inner_published, lib_published) = (
            Nested::published(&n.inner_remote, &inner_commit),
            Nested::published(&n.lib_remote, &lib_commit),
        );
        match value {
            "check" => {
                let error = result.expect_err("git refuses in lib").to_string();
                assert!(
                    is_submodule_push_failure(&error)
                        && error.contains("not be found on any remote"),
                    "{error}"
                );
                assert!(!inner_published && !lib_published);
            }
            "no" => {
                result.expect("git pushes lib alone");
                assert!(!inner_published && lib_published);
            }
            _ => {
                result.expect("git pushes inner, then lib");
                assert!(inner_published && lib_published, "{key}={value}");
            }
        }
    }
}

/// A submodule below that can't be read (the clone of `inner` gone from `.git/modules`) is
/// passed and named, as one at the first level is (code review 2026-11-26, A2) and as git's
/// check passes it: it used to stop *Push Submodules First* before `lib` (merge of wave 1, phase
/// 3's remainder). `lib` is pushed; `lib/inner` is listed with why, and pushed by nobody.
#[test]
fn a_submodule_below_that_cant_be_read_is_passed_and_named_as_at_the_first_level() {
    let n = Nested::new("below_unreadable");
    let (inner_commit, lib_commit) = n.record_through_both_levels("i2\n");
    std::fs::write(n.inner().join(".git"), "gitdir: ../../gone\n").unwrap();
    let missing = n.check();
    let paths: Vec<&str> = missing.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(paths, vec!["lib/inner", "lib"], "{missing:?}");
    assert!(
        missing[0].unchecked.is_some() && missing[0].commits.is_empty(),
        "{missing:?}"
    );
    assert!(missing[1].unchecked.is_none());
    // git's own check of `lib` passes it too.
    let output = run(
        &n.lib(),
        &["push", "--dry-run", "--recurse-submodules=check"],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let message = push_submodules(root(&n.parent), &missing).expect("push lib");

    assert_eq!(message, "Pushed submodule 'lib' (main)");
    assert!(Nested::published(&n.lib_remote, &lib_commit));
    assert!(!Nested::published(&n.inner_remote, &inner_commit));
}

/// A push refused after the level below went: the error says it was `lib`'s and what was
/// already pushed.
#[test]
fn a_push_refused_after_the_level_below_says_what_was_pushed() {
    let n = Nested::new("below_then_refused");
    let (inner_commit, lib_commit) = n.record_through_both_levels("i2\n");
    // Someone else pushed to the library meanwhile.
    let other = n.area.0.join("other");
    git(
        &n.area.0,
        &["clone", "-q", root(&n.lib_remote), root(&other)],
    );
    configure(&other);
    commit_file(&other, "theirs.txt", "theirs\n", "theirs");
    git(&other, &["push", "-q"]);
    let error = push_submodules(root(&n.parent), &n.check())
        .expect_err("the library's remote refuses")
        .to_string();
    assert!(
        is_submodule_push_failure(&error)
            && error.contains("'main' of 'lib'")
            && error.contains("Already pushed: submodule 'lib/inner' (main)."),
        "{error}"
    );
    assert!(Nested::published(&n.inner_remote, &inner_commit));
    assert!(!Nested::published(&n.lib_remote, &lib_commit));
}

/// Code review 2026-11-26, A2: one submodule that can't be read (its `.git` file leads to a
/// clone that is gone, the state a deleted clone leaves) made the whole check fail, and the push
/// then went on unchecked: the other submodule's commit, on no remote, was never named. git's
/// `--recurse-submodules=check` passes the unreadable one and still refuses for the other.
#[test]
fn a_submodule_that_cant_be_read_does_not_stop_the_check_of_the_others() {
    let f = Fixture::new("unreadable_one");
    git(
        &f.parent,
        &["submodule", "add", "-q", root(&f.lib_remote), "deps/other"],
    );
    git(&f.parent, &["commit", "-qm", "other"]);
    git(&f.parent, &["push", "-q"]);
    let commit = f.record_new_lib_commit("v2\n");
    // deps/other moved too (to a commit its remote has), and its clone then lost.
    let other = f.parent.join("deps/other");
    configure(&other);
    git(&other, &["commit", "-q", "--allow-empty", "-m", "o2"]);
    git(&other, &["push", "-q", "origin", "HEAD:refs/heads/o2"]);
    git(&f.parent, &["add", "deps/other"]);
    git(&f.parent, &["commit", "-qm", "other moved"]);
    std::fs::remove_dir_all(f.parent.join(".git/modules/deps/other")).unwrap();

    assert!(f.git_check_refuses(), "git refuses for deps/lib");
    let found = unpushed_submodules(root(&f.parent), None, None)
        .expect("one unreadable submodule does not make the whole check fail");
    assert!(
        found
            .iter()
            .any(|s| s.path == "deps/lib" && s.commits == [commit.clone()]),
        "{found:?}"
    );
    // The unreadable one is named, with why and no commits, and pushed by nobody.
    let unchecked: Vec<_> = found.iter().filter(|s| s.unchecked.is_some()).collect();
    assert_eq!(unchecked.len(), 1, "{found:?}");
    assert_eq!(unchecked[0].path, "deps/other");
    assert!(unchecked[0].commits.is_empty() && unchecked[0].branch.is_none());
    let pushed = push_submodules(root(&f.parent), &found).expect("push the readable one");
    assert!(
        pushed.contains("deps/lib") && !pushed.contains("deps/other"),
        "{pushed}"
    );
    assert!(f.on_lib_remote(&commit));
}
