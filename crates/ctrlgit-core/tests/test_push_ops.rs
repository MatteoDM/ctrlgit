#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::config::AppConfig;
use ctrlgit_core::ops::push;
use ctrlgit_core::repo::assemble_repo_state;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestRepo(PathBuf);

impl TestRepo {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root =
            std::env::temp_dir().join(format!("ctrlgit_{}_{}_{}", name, std::process::id(), nonce));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove temporary repository");
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn initialized_repo(name: &str) -> TestRepo {
    let repo = TestRepo::new(name);
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["config", "user.name", "CtrlGit Test"]);
    git(
        repo.path(),
        &["config", "user.email", "ctrlgit@example.invalid"],
    );
    std::fs::write(repo.path().join("tracked.txt"), "base\n").expect("write tracked file");
    git(repo.path(), &["add", "tracked.txt"]);
    git(repo.path(), &["commit", "-qm", "base"]);
    repo
}

#[test]
fn first_push_sets_upstream_and_later_shows_ahead_count() {
    let local = initialized_repo("push_local");
    let remote = TestRepo::new("push_remote");
    git(remote.path(), &["init", "--bare", "-q", "origin.git"]);
    let remote_git_dir = remote.path().join("origin.git");
    git(
        local.path(),
        &[
            "remote",
            "add",
            "origin",
            remote_git_dir.to_str().expect("UTF-8 temp path"),
        ],
    );

    push(local.path().to_str().expect("UTF-8 temp path"), None)
        .expect("first push should create remote tracking branch");
    assert_eq!(
        git(
            local.path(),
            &[
                "rev-parse",
                "--abbrev-ref",
                "--symbolic-full-name",
                "@{upstream}"
            ]
        ),
        "origin/main"
    );

    std::fs::write(local.path().join("tracked.txt"), "second commit\n")
        .expect("modify tracked file");
    git(local.path(), &["add", "tracked.txt"]);
    git(local.path(), &["commit", "-qm", "second"]);

    let state = assemble_repo_state(
        local.path().to_str().expect("UTF-8 temp path"),
        100,
        None,
        None,
        &AppConfig::default(),
    )
    .expect("assemble repository state");
    let branch = state
        .branches
        .iter()
        .find(|branch| branch.current)
        .expect("find current branch");
    let upstream = branch.upstream.as_ref().expect("branch tracks origin");
    assert_eq!(upstream.ahead, 1);
    assert_eq!(upstream.behind, 0);

    push(local.path().to_str().expect("UTF-8 temp path"), None)
        .expect("push commits to configured upstream");
    assert_eq!(
        git(
            remote.path(),
            &["--git-dir", "origin.git", "rev-parse", "refs/heads/main"]
        ),
        git(local.path(), &["rev-parse", "HEAD"])
    );
}

#[test]
fn push_without_any_remote_returns_clear_error() {
    let local = initialized_repo("push_no_remote");

    let error = push(local.path().to_str().expect("UTF-8 temp path"), None)
        .expect_err("push without remotes must fail");

    assert!(error.to_string().contains("No remote is configured"));
}

/// A bare `origin`, a clone `me` that pushed `base`, and a clone `other` (a colleague).
struct Team {
    _area: TestRepo,
    origin: PathBuf,
    me: PathBuf,
    other: PathBuf,
}

fn team(name: &str) -> Team {
    let area = TestRepo::new(name);
    let origin = area.path().join("origin.git");
    git(
        area.path(),
        &["init", "--bare", "-q", "-b", "main", "origin.git"],
    );
    let clone = |dir: &str| {
        let path = area.path().join(dir);
        // Set while cloning, not after: the checkout would already have written CRLF files with
        // the Windows runner's global `core.autocrlf=true`, and `git add .` would commit them.
        let clone_args = [
            "clone",
            "-q",
            "-c",
            "core.autocrlf=false",
            origin.to_str().expect("UTF-8"),
            dir,
        ];
        git(area.path(), &clone_args);
        git(&path, &["config", "user.name", dir]);
        git(&path, &["config", "user.email", "team@example.invalid"]);
        path
    };
    let me = clone("me");
    std::fs::write(me.join("f.txt"), "base\n").expect("write");
    git(&me, &["add", "."]);
    git(&me, &["commit", "-qm", "base"]);
    git(&me, &["push", "-q", "-u", "origin", "main"]);
    let other = clone("other");
    Team {
        _area: area,
        origin,
        me,
        other,
    }
}

fn colleague_pushes(team: &Team, file: &str) {
    std::fs::write(team.other.join(file), "important\n").expect("write");
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "colleague work"]);
    git(&team.other, &["pull", "-q", "--rebase"]);
    git(&team.other, &["push", "-q"]);
}

fn amend_my_commit(team: &Team) {
    std::fs::write(team.me.join("f.txt"), "amended\n").expect("write");
    git(&team.me, &["commit", "-qa", "--amend", "--no-edit"]);
}

fn remote_log(team: &Team) -> String {
    git(&team.origin, &["log", "--format=%s", "main"])
}

#[test]
fn force_with_lease_refuses_after_a_background_fetch() {
    // The periodic fetch moves origin/main onto the colleague's commit, so a bare
    // `--force-with-lease` passed and deleted it (docs/reviews/GIT_SEMANTICS_AUDIT.md, 3).
    let team = team("lease_fetch");
    colleague_pushes(&team, "colleague.txt");
    amend_my_commit(&team);
    ctrlgit_core::ops::fetch_in_background(team.me.to_str().unwrap(), true)
        .expect("background fetch");

    push(team.me.to_str().unwrap(), None).expect_err("a plain push is rejected");
    let error = push(team.me.to_str().unwrap(), Some("forceWithLease"))
        .expect_err("the safe force push refuses");
    assert!(
        error
            .to_string()
            .contains("never had, which a force push would delete"),
        "{error}"
    );
    assert_eq!(
        remote_log(&team),
        "colleague work\nbase",
        "the colleague's commit is still there"
    );

    // Force, chosen explicitly, still overwrites.
    push(team.me.to_str().unwrap(), Some("force")).expect("force push");
    assert_eq!(remote_log(&team), "base");
}

#[test]
fn force_with_lease_refuses_when_the_remote_moved_since_the_last_fetch() {
    let team = team("lease_stale");
    amend_my_commit(&team);
    colleague_pushes(&team, "colleague.txt");
    // No fetch: origin/main is still `base`, which the branch contained, but the remote moved.
    push(team.me.to_str().unwrap(), Some("forceWithLease")).expect_err("stale lease");
    assert_eq!(remote_log(&team), "colleague work\nbase");
}

#[test]
fn force_with_lease_pushes_a_rewritten_branch_nobody_else_touched() {
    let team = team("lease_ok");
    amend_my_commit(&team);
    ctrlgit_core::ops::fetch_in_background(team.me.to_str().unwrap(), true)
        .expect("background fetch");
    push(team.me.to_str().unwrap(), Some("forceWithLease")).expect("safe force push");
    assert_eq!(
        git(&team.origin, &["rev-parse", "main"]),
        git(&team.me, &["rev-parse", "HEAD"])
    );

    // Pulling the colleague's work first makes it part of the branch: the lease passes again.
    colleague_pushes(&team, "colleague.txt");
    git(&team.me, &["pull", "-q", "--rebase"]);
    std::fs::write(team.me.join("f.txt"), "amended twice\n").expect("write");
    git(&team.me, &["commit", "-qa", "--amend", "--no-edit"]);
    push(team.me.to_str().unwrap(), Some("forceWithLease")).expect("safe force push after a pull");
    assert!(remote_log(&team).contains("colleague work"));
}

#[test]
fn force_with_lease_protects_a_branch_without_an_upstream() {
    // A branch of mine, no upstream, while a colleague's branch of the same name is on the
    // remote and a fetch brought it: a bare `--force-with-lease` compares with that fetched
    // branch and deleted the colleague's commit (docs/reviews/CODE_REVIEW_2026-11.md, 4.1).
    let team = team("lease_no_upstream");
    git(&team.other, &["checkout", "-q", "-b", "feat"]);
    std::fs::write(team.other.join("theirs.txt"), "theirs\n").expect("write");
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "colleague feat"]);
    git(&team.other, &["push", "-q", "origin", "feat"]);

    let me = team.me.to_str().unwrap();
    git(&team.me, &["checkout", "-q", "-b", "feat"]);
    std::fs::write(team.me.join("mine.txt"), "mine\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "my feat"]);
    ctrlgit_core::ops::fetch_in_background(me, true).expect("background fetch");

    push(me, None).expect_err("a plain push is rejected");
    let error = push(me, Some("forceWithLease")).expect_err("the safe force push refuses");
    assert!(
        error
            .to_string()
            .contains("never had, which a force push would delete"),
        "{error}"
    );
    let feat = || git(&team.origin, &["log", "--format=%s", "feat"]);
    assert_eq!(feat(), "colleague feat\nbase");

    // Not fetched at all: nothing of the remote's branch is known, so nothing is overwritten.
    git(&team.me, &["update-ref", "-d", "refs/remotes/origin/feat"]);
    push(me, Some("forceWithLease")).expect_err("a branch the remote has but nobody fetched");
    assert_eq!(feat(), "colleague feat\nbase");

    // A branch the remote does not have goes up with the lease, and gets its upstream.
    git(&team.me, &["checkout", "-q", "-b", "fresh"]);
    push(me, Some("forceWithLease")).expect("a new branch");
    assert_eq!(
        git(&team.origin, &["rev-parse", "fresh"]),
        git(&team.me, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        git(&team.me, &["rev-parse", "--abbrev-ref", "fresh@{upstream}"]),
        "origin/fresh"
    );
}

#[test]
fn undoing_a_pushed_commit_says_it_needs_a_force_push() {
    let team = team("undo_pushed");
    let message = ctrlgit_core::ops::undo(team.me.to_str().unwrap()).expect_err("the first commit");
    assert!(message.to_string().contains("Cannot undo"), "{message}");
    std::fs::write(team.me.join("g.txt"), "g\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "second"]);
    git(&team.me, &["push", "-q"]);
    let message = ctrlgit_core::ops::undo(team.me.to_str().unwrap()).expect("undo");
    assert!(message.contains("is already on origin/main"), "{message}");
}

#[test]
fn a_branch_whose_upstream_has_another_name_is_pushed_where_the_user_says() {
    // `git push` refuses with push.default=simple (git's default): CtrlGit recognises the
    // refusal and pushes to the branch the user picks (docs/reviews/GIT_SEMANTICS_AUDIT.md, 26).
    let team = team("upstream_name");
    let me = team.me.to_str().unwrap();
    git(&team.me, &["config", "push.default", "simple"]);
    git(
        &team.me,
        &["checkout", "-q", "-b", "feature", "--track", "origin/main"],
    );
    std::fs::write(team.me.join("f.txt"), "feature\n").expect("write");
    git(&team.me, &["commit", "-qam", "feature work"]);

    let error = push(me, None).expect_err("git refuses to guess");
    assert!(
        ctrlgit_core::ops::is_upstream_name_mismatch(&error.to_string()),
        "{error}"
    );
    assert_eq!(remote_log(&team), "base", "nothing was pushed");

    // To the upstream, as `git push origin HEAD:main`: the upstream stays.
    ctrlgit_core::ops::push_to(me, "origin", "main", false).expect("push to the upstream");
    assert_eq!(remote_log(&team), "feature work\nbase");
    assert_eq!(
        git(&team.me, &["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/main"
    );

    // To a branch of its own name, which becomes the upstream when asked.
    std::fs::write(team.me.join("f.txt"), "more\n").expect("write");
    git(&team.me, &["commit", "-qam", "more work"]);
    ctrlgit_core::ops::push_to(me, "origin", "feature", true).expect("push to a new branch");
    assert_eq!(
        git(&team.origin, &["log", "--format=%s", "-1", "feature"]),
        "more work"
    );
    assert_eq!(
        git(&team.me, &["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/feature"
    );
    assert_eq!(remote_log(&team), "feature work\nbase", "main did not move");

    let error = ctrlgit_core::ops::push_to(me, "origin", "bad..name", false).expect_err("invalid");
    assert!(
        error.to_string().contains("not a valid branch name"),
        "{error}"
    );
}

#[test]
fn pull_from_brings_the_branch_the_user_picks() {
    let team = team("pull_from");
    let me = team.me.to_str().unwrap();
    git(&team.other, &["checkout", "-q", "-b", "topic"]);
    std::fs::write(team.other.join("topic.txt"), "topic\n").expect("write");
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "topic work"]);
    git(&team.other, &["push", "-q", "origin", "topic"]);

    ctrlgit_core::ops::pull_from(
        me,
        ctrlgit_core::ops::PullMode::Merge,
        Default::default(),
        "origin",
        "topic",
    )
    .expect("pull another branch");
    assert_eq!(git(&team.me, &["log", "--format=%s", "-1"]), "topic work");
    assert_eq!(
        git(&team.me, &["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/main",
        "the upstream stays"
    );
    ctrlgit_core::ops::pull_from(
        me,
        ctrlgit_core::ops::PullMode::Merge,
        Default::default(),
        "origin",
        "--all",
    )
    .expect_err("an option is not a branch");
}

#[test]
fn sync_pull_from__takes_the_branch_not_a_tag_of_its_name() {
    // `git pull origin b` with a branch and a tag `b` on the remote fetches the tag ("* tag b ->
    // FETCH_HEAD") and says "Already up to date": Pull From said it pulled the branch.
    let team = team("pull_from_tag");
    let me = team.me.to_str().unwrap();
    git(&team.other, &["tag", "b"]);
    git(&team.other, &["checkout", "-q", "-b", "b"]);
    std::fs::write(team.other.join("b.txt"), "b\n").expect("write");
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "branch b work"]);
    git(
        &team.other,
        &["push", "-q", "origin", "refs/heads/b", "refs/tags/b"],
    );

    ctrlgit_core::ops::pull_from(
        me,
        ctrlgit_core::ops::PullMode::Merge,
        Default::default(),
        "origin",
        "b",
    )
    .expect("pull branch b");
    assert_eq!(
        git(&team.me, &["log", "--format=%s", "-1"]),
        "branch b work",
        "the branch's commit is pulled, not the tag's"
    );
    assert_eq!(
        git(&team.me, &["rev-parse", "refs/remotes/origin/b"]),
        git(&team.origin, &["rev-parse", "refs/heads/b"]),
        "the remote-tracking branch follows, as for a plain `git pull origin b`"
    );
}

#[test]
fn a_branch_dragged_onto_a_remote_branch_is_force_pushed_only_over_what_it_contained() {
    // `push_branch_to` (a branch dropped on `origin/main`) used a bare `--force-with-lease`,
    // which the background fetch makes pass: the colleague's commit was deleted.
    let team = team("drop_lease");
    let me = team.me.to_str().unwrap();
    git(&team.me, &["checkout", "-q", "-b", "other"]);
    git(&team.me, &["checkout", "-q", "main"]);
    colleague_pushes(&team, "colleague.txt");
    amend_my_commit(&team);
    git(&team.me, &["checkout", "-q", "other"]);
    ctrlgit_core::ops::fetch_in_background(me, true).expect("background fetch");

    let error = ctrlgit_core::ops::push_branch_to(
        me,
        "main",
        "origin",
        "main",
        false,
        Some("forceWithLease"),
    )
    .expect_err("the safe force push refuses");
    assert!(
        error
            .to_string()
            .contains("never had, which a force push would delete"),
        "{error}"
    );
    assert_eq!(
        remote_log(&team),
        "colleague work\nbase",
        "the colleague's commit is still there"
    );

    // A branch rewritten over what it pushed itself goes through, without checking it out.
    git(&team.me, &["checkout", "-q", "main"]);
    git(&team.me, &["reset", "-q", "--hard", "origin/main"]);
    std::fs::write(team.me.join("mine.txt"), "mine\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "mine"]);
    git(&team.me, &["checkout", "-q", "other"]);
    ctrlgit_core::ops::push_branch_to(me, "main", "origin", "main", false, None)
        .expect("plain push");
    git(&team.me, &["checkout", "-q", "main"]);
    git(
        &team.me,
        &["commit", "-q", "--amend", "-m", "mine, reworded"],
    );
    git(&team.me, &["checkout", "-q", "other"]);
    ctrlgit_core::ops::push_branch_to(me, "main", "origin", "main", false, Some("forceWithLease"))
        .expect("safe force push");
    assert_eq!(
        git(&team.origin, &["rev-parse", "main"]),
        git(&team.me, &["rev-parse", "main"])
    );
}

#[test]
fn auto_prune_removes_the_remote_branches_deleted_on_the_remote_and_only_when_asked() {
    use ctrlgit_core::ops::{PullMode, PullOptions, fetch, fetch_in_background, pull};
    let team = team("auto_prune");
    let me = team.me.to_str().unwrap();
    git(
        &team.other,
        &[
            "push",
            "-q",
            "origin",
            "HEAD:refs/heads/gone-a",
            "HEAD:refs/heads/gone-b",
            "HEAD:refs/heads/gone-c",
        ],
    );
    fetch(me, true).expect("fetch the branches");
    let tracked = |name: &str| {
        !git(
            &team.me,
            &["branch", "-r", "--list", &format!("origin/{name}")],
        )
        .is_empty()
    };
    let delete = |name: &str| git(&team.other, &["push", "-q", "origin", "--delete", name]);

    delete("gone-a");
    fetch(me, false).expect("fetch without prune");
    assert!(
        tracked("gone-a"),
        "left for git's own fetch.prune to decide"
    );
    fetch(me, true).expect("fetch with prune");
    assert!(!tracked("gone-a"));

    delete("gone-b");
    fetch_in_background(me, false).expect("background fetch without prune");
    assert!(tracked("gone-b"));
    fetch_in_background(me, true).expect("background fetch with prune");
    assert!(!tracked("gone-b"));

    delete("gone-c");
    pull(
        me,
        PullMode::Merge,
        PullOptions {
            autostash: false,
            prune: false,
        },
    )
    .expect("pull");
    assert!(tracked("gone-c"));
    pull(
        me,
        PullMode::Merge,
        PullOptions {
            autostash: false,
            prune: true,
        },
    )
    .expect("pull with prune");
    assert!(!tracked("gone-c"));
}

/// The colleague of `team` with an email of their own: their commits are not the user's.
fn colleague_with_own_email(team: &Team) {
    git(
        &team.other,
        &["config", "user.email", "colleague@example.invalid"],
    );
}

fn refusal(team: &Team) -> ctrlgit_core::ops::PushRefusal {
    ctrlgit_core::ops::explain_push_refusal(team.me.to_str().unwrap(), "main")
        .expect("explain the refused push")
}

fn summaries(refusal: &ctrlgit_core::ops::PushRefusal) -> Vec<(String, bool, bool)> {
    refusal
        .remote_only
        .iter()
        .map(|c| (c.summary.clone(), c.had, c.mine))
        .collect()
}

#[test]
fn a_push_refused_after_a_rewrite_here_is_explained_and_replaces_the_old_version() {
    // Amend, reword, rebase, squash, reset, undo: the remote keeps the version the branch was
    // rewritten from, and every commit of it is in the branch's reflog. A pull would bring it
    // back; replacing it is what the user wants.
    let team = team("refusal_rewritten");
    let me = team.me.to_str().unwrap();
    for n in 1..=2 {
        std::fs::write(team.me.join(format!("w{n}.txt")), "wip\n").expect("write");
        git(&team.me, &["add", "."]);
        git(&team.me, &["commit", "-qm", &format!("wip {n}")]);
    }
    git(&team.me, &["push", "-q"]);
    git(&team.me, &["reset", "-q", "--soft", "HEAD~2"]);
    git(&team.me, &["commit", "-qm", "squashed"]);
    push(me, None).expect_err("a plain push is rejected");

    let refusal = refusal(&team);
    assert_eq!(refusal.kind(), ctrlgit_core::ops::RefusalKind::Rewritten);
    assert_eq!(refusal.remote_branch, "origin/main");
    assert_eq!(
        summaries(&refusal),
        vec![
            ("wip 2".to_string(), true, true),
            ("wip 1".to_string(), true, true)
        ]
    );

    ctrlgit_core::ops::push_replacing(me, "main", &refusal.tip).expect("replace the old version");
    assert_eq!(remote_log(&team), "squashed\nbase");
}

#[test]
fn a_push_refused_for_a_colleagues_commit_is_explained_as_theirs() {
    let team = team("refusal_colleague");
    colleague_with_own_email(&team);
    colleague_pushes(&team, "colleague.txt");
    std::fs::write(team.me.join("mine.txt"), "mine\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "mine"]);
    git(&team.me, &["fetch", "-q"]);

    let refusal = refusal(&team);
    assert_eq!(
        refusal.kind(),
        ctrlgit_core::ops::RefusalKind::Others {
            rewritten_too: false
        }
    );
    assert_eq!(
        summaries(&refusal),
        vec![("colleague work".to_string(), false, false)]
    );
    assert_eq!(refusal.remote_only[0].author, "other");
}

#[test]
fn a_rewrite_with_a_colleagues_commit_on_the_old_version_names_both() {
    let team = team("refusal_both");
    colleague_with_own_email(&team);
    colleague_pushes(&team, "colleague.txt");
    git(&team.me, &["fetch", "-q"]);
    amend_my_commit(&team);

    let refusal = refusal(&team);
    assert_eq!(
        refusal.kind(),
        ctrlgit_core::ops::RefusalKind::Others {
            rewritten_too: true
        }
    );
    assert_eq!(
        summaries(&refusal),
        vec![
            ("colleague work".to_string(), false, false),
            ("base".to_string(), true, true)
        ]
    );
}

#[test]
fn a_branch_created_again_with_the_same_name_is_explained_as_the_users_own() {
    // Deleting a branch deletes its reflog: the commits of its old version are no longer known
    // as the branch's, but they are all the user's.
    let team = team("refusal_recreated");
    let me = team.me.to_str().unwrap();
    git(&team.me, &["checkout", "-q", "-b", "feat"]);
    std::fs::write(team.me.join("old.txt"), "old\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "old version"]);
    git(&team.me, &["push", "-q", "-u", "origin", "feat"]);
    git(&team.me, &["checkout", "-q", "main"]);
    git(&team.me, &["branch", "-q", "-D", "feat"]);
    git(&team.me, &["checkout", "-q", "-b", "feat"]);
    std::fs::write(team.me.join("new.txt"), "new\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "fresh start"]);
    git(&team.me, &["branch", "-q", "-u", "origin/feat"]);

    let refusal = ctrlgit_core::ops::explain_push_refusal(me, "feat").expect("explain");
    assert_eq!(
        refusal.kind(),
        ctrlgit_core::ops::RefusalKind::OwnUnverified
    );
    assert_eq!(refusal.remote_only.len(), 1);
    assert!(refusal.remote_only[0].mine && !refusal.remote_only[0].had);
    push(me, Some("forceWithLease")).expect_err("the reflog cannot vouch for it");

    ctrlgit_core::ops::push_replacing(me, "feat", &refusal.tip).expect("replace it");
    assert_eq!(
        git(&team.origin, &["log", "--format=%s", "feat"]),
        "fresh start\nbase"
    );
}

#[test]
fn replacing_refuses_when_the_remote_moved_since_the_last_fetch_until_it_is_fetched() {
    // *fetch first*: the remote-tracking branch still shows the old version, which the branch
    // had, so the refusal looks like a rewrite; the lease on that commit refuses, and fetching
    // the remote branch shows the colleague's commit.
    let team = team("refusal_fetch_first");
    let me = team.me.to_str().unwrap();
    colleague_with_own_email(&team);
    amend_my_commit(&team);
    colleague_pushes(&team, "colleague.txt");

    let stale = refusal(&team);
    assert_eq!(stale.kind(), ctrlgit_core::ops::RefusalKind::Rewritten);
    let error = ctrlgit_core::ops::push_replacing(me, "main", &stale.tip).expect_err("stale lease");
    assert!(error.to_string().contains("stale info"), "{error}");
    assert_eq!(remote_log(&team), "colleague work\nbase");

    ctrlgit_core::ops::fetch_push_target(me, "main").expect("fetch the remote branch");
    assert_eq!(
        refusal(&team).kind(),
        ctrlgit_core::ops::RefusalKind::Others {
            rewritten_too: true
        }
    );
}

#[test]
fn a_colleagues_commit_pulled_and_then_reset_away_is_never_taken_for_a_rewrite() {
    // The commit was in the branch's reflog (pulled, then a reset dropped it), so the lease of
    // `--force-if-includes` lets a force push delete it: the refusal must still name it as the
    // colleague's, never offer to replace it in one click (counter-review of 24/11/2026, 1).
    let team = team("refusal_pulled_then_reset");
    colleague_with_own_email(&team);
    colleague_pushes(&team, "colleague.txt");
    git(&team.me, &["pull", "-q", "--no-rebase"]);
    git(&team.me, &["reset", "-q", "--hard", "HEAD@{1}"]);
    std::fs::write(team.me.join("mine.txt"), "mine\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "mine"]);

    let refusal = refusal(&team);
    assert_eq!(
        summaries(&refusal),
        vec![("colleague work".to_string(), true, false)]
    );
    assert_eq!(
        refusal.kind(),
        ctrlgit_core::ops::RefusalKind::Others {
            rewritten_too: false
        }
    );
    assert_eq!(refusal.ahead, 1);
}

#[test]
fn a_fork_branch_is_explained_and_replaced_where_git_pushes_it() {
    // The GitHub fork flow: `feature` made from `origin/main` (its upstream), pushed to the fork
    // (`branch.feature.pushRemote`). The refusal is about fork/feature, not origin/main
    // (counter-review of 24/11/2026, 3).
    let team = team("refusal_fork");
    let me = team.me.to_str().unwrap();
    let fork = team.origin.with_file_name("fork.git");
    git(
        team.origin.parent().unwrap(),
        &["init", "--bare", "-q", "-b", "main", "fork.git"],
    );
    git(&team.me, &["remote", "add", "fork", fork.to_str().unwrap()]);
    git(
        &team.me,
        &["checkout", "-q", "-b", "feature", "--track", "origin/main"],
    );
    git(&team.me, &["config", "branch.feature.pushRemote", "fork"]);
    std::fs::write(team.me.join("feature.txt"), "one\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "feature work"]);
    git(&team.me, &["push", "-q", "fork", "feature"]);
    git(&team.me, &["fetch", "-q", "fork"]);
    git(
        &team.me,
        &["commit", "-q", "--amend", "-m", "feature work, reworded"],
    );
    push(me, None).expect_err("a plain push is rejected");

    let refusal = ctrlgit_core::ops::explain_push_refusal(me, "feature").expect("explain");
    assert_eq!(refusal.remote_branch, "fork/feature");
    assert_eq!(refusal.kind(), ctrlgit_core::ops::RefusalKind::Rewritten);
    assert_eq!(refusal.ahead, 1);
    ctrlgit_core::ops::push_replacing(me, "feature", &refusal.tip).expect("replace on the fork");
    assert_eq!(
        git(&fork, &["log", "--format=%s", "feature"]),
        "feature work, reworded\nbase"
    );
    assert_eq!(
        git(
            &team.me,
            &["rev-parse", "--abbrev-ref", "feature@{upstream}"]
        ),
        "origin/main",
        "the upstream stays the main line"
    );
}

#[test]
fn replacing_refuses_once_another_branch_is_checked_out() {
    let team = team("refusal_other_branch");
    let me = team.me.to_str().unwrap();
    amend_my_commit(&team);
    let refusal = refusal(&team);
    git(&team.me, &["checkout", "-q", "-b", "elsewhere"]);
    let error = ctrlgit_core::ops::push_replacing(me, "main", &refusal.tip)
        .expect_err("not the branch checked out");
    assert!(
        error
            .to_string()
            .contains("'main' is no longer checked out. Check it out and push again."),
        "{error}"
    );
    assert_eq!(remote_log(&team), "base");
}

#[test]
fn a_push_refspec_is_explained_and_replaced_on_the_branch_it_names_never_the_shared_one() {
    // `remote.origin.push = refs/heads/*:refs/heads/users/me/*`: `git push` of main updates
    // users/me/main, and the shared main must never be forced (second counter-review of
    // 24/11/2026, 1).
    let team = team("refusal_push_refspec");
    let me = team.me.to_str().unwrap();
    git(
        &team.me,
        &[
            "config",
            "remote.origin.push",
            "refs/heads/*:refs/heads/users/me/*",
        ],
    );
    std::fs::write(team.me.join("mine.txt"), "mine\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "mine"]);
    git(&team.me, &["push", "-q"]);
    git(&team.me, &["fetch", "-q"]);
    git(
        &team.me,
        &["commit", "-q", "--amend", "-m", "mine, reworded"],
    );
    push(me, None).expect_err("a plain push is rejected");

    let refusal = ctrlgit_core::ops::explain_push_refusal(me, "main").expect("explain");
    assert_eq!(refusal.remote_branch, "origin/users/me/main");
    assert_eq!(refusal.kind(), ctrlgit_core::ops::RefusalKind::Rewritten);
    ctrlgit_core::ops::push_replacing(me, "main", &refusal.tip).expect("replace");
    assert_eq!(
        git(&team.origin, &["log", "--format=%s", "users/me/main"]),
        "mine, reworded\nbase"
    );
    assert_eq!(remote_log(&team), "base", "the shared main is untouched");
}

#[test]
fn a_stale_remote_tracking_branch_is_fetched_before_the_refusal_is_explained() {
    // The colleague's commit is already here (through another branch), so git says
    // *non-fast-forward*, not *fetch first*, while origin/main is behind: fetching the remote
    // branch first shows it (second counter-review of 24/11/2026, 2).
    let team = team("refusal_stale_nff");
    let me = team.me.to_str().unwrap();
    colleague_with_own_email(&team);
    colleague_pushes(&team, "colleague.txt");
    git(&team.other, &["push", "-q", "origin", "main:side"]);
    git(
        &team.me,
        &[
            "fetch",
            "-q",
            "origin",
            "refs/heads/side:refs/remotes/origin/side",
        ],
    );
    amend_my_commit(&team);
    let error = push(me, None).expect_err("rejected");
    assert!(error.to_string().contains("non-fast-forward"), "{error}");
    assert_eq!(
        refusal(&team).kind(),
        ctrlgit_core::ops::RefusalKind::Rewritten,
        "origin/main is behind: only the old version shows"
    );
    ctrlgit_core::ops::fetch_push_target(me, "main").expect("fetch");
    assert_eq!(
        refusal(&team).kind(),
        ctrlgit_core::ops::RefusalKind::Others {
            rewritten_too: true
        }
    );
}

#[test]
fn a_branch_whose_upstream_is_in_this_repository_is_not_explained() {
    let team = team("refusal_local_upstream");
    let me = team.me.to_str().unwrap();
    git(
        &team.me,
        &["checkout", "-q", "-b", "topic", "--track", "main"],
    );
    let error = ctrlgit_core::ops::explain_push_refusal(me, "topic").expect_err("local");
    assert!(
        error.to_string().contains("pushes into this repository"),
        "{error}"
    );
}

/// What the refresh knows of `team`'s clone `me` (in-process reads on, as by default).
fn rewritten_here(team: &Team) -> Option<ctrlgit_core::ops::PushRefusal> {
    assemble_repo_state(
        team.me.to_str().unwrap(),
        50,
        None,
        None,
        &AppConfig::default(),
    )
    .expect("assemble the state")
    .rewritten_here
}

#[test]
fn the_refresh_knows_a_branch_rewritten_here_as_the_refused_push_explains_it() {
    // The toolbar's *Force Push ↑N*: the same answer as the explanation of the refused push,
    // read in process before any push (the reset --soft and new commit of Matteo's example).
    let team = team("rewritten_refresh");
    for n in 1..=3 {
        std::fs::write(team.me.join(format!("w{n}.txt")), "wip\n").expect("write");
        git(&team.me, &["add", "."]);
        git(&team.me, &["commit", "-qm", &format!("wip {n}")]);
    }
    git(&team.me, &["push", "-q"]);
    assert_eq!(rewritten_here(&team), None, "nothing rewritten yet");
    git(&team.me, &["reset", "-q", "--soft", "HEAD~3"]);
    git(&team.me, &["commit", "-qm", "squashed\n\nwith a body"]);

    let found = rewritten_here(&team).expect("rewritten here");
    assert_eq!(found, refusal(&team), "what explain_push_refusal says");
    assert_eq!(found.kind(), ctrlgit_core::ops::RefusalKind::Rewritten);
    assert_eq!(found.ahead, 1);
    assert_eq!(
        summaries(&found),
        vec![
            ("wip 3".to_string(), true, true),
            ("wip 2".to_string(), true, true),
            ("wip 1".to_string(), true, true)
        ]
    );

    // Undo of a pushed commit: behind only.
    git(&team.me, &["reset", "-q", "--hard", "origin/main"]);
    git(&team.me, &["reset", "-q", "--soft", "HEAD~1"]);
    let undone = rewritten_here(&team).expect("an undo is a rewrite");
    assert_eq!(undone.ahead, 0);
    assert_eq!(undone, refusal(&team));
}

#[test]
fn the_refresh_never_takes_someone_elses_commits_for_a_rewrite() {
    // A colleague's commit, or one pulled and then reset away, or the user's own from another
    // computer: no Force Push on the toolbar, a refused push explains them.
    let team = team("rewritten_refresh_not");
    colleague_with_own_email(&team);
    colleague_pushes(&team, "colleague.txt");
    git(&team.me, &["fetch", "-q"]);
    assert_eq!(rewritten_here(&team), None, "behind, nothing of the user's");
    amend_my_commit(&team);
    assert_eq!(rewritten_here(&team), None, "rewritten, a colleague on top");

    let pulled = self::team("rewritten_refresh_pulled");
    colleague_with_own_email(&pulled);
    colleague_pushes(&pulled, "colleague.txt");
    git(&pulled.me, &["pull", "-q", "--no-rebase"]);
    git(&pulled.me, &["reset", "-q", "--hard", "HEAD@{1}"]);
    assert_eq!(rewritten_here(&pulled), None, "pulled, then reset away");

    let laptop = self::team("rewritten_refresh_laptop");
    colleague_pushes(&laptop, "laptop.txt");
    git(&laptop.me, &["fetch", "-q"]);
    assert_eq!(
        rewritten_here(&laptop),
        None,
        "the user's own, never in the branch here"
    );
}

#[test]
fn the_refresh_follows_only_a_push_to_the_upstream() {
    // A fork's pushRemote, a push refspec: where the push goes is not the upstream, and the
    // refresh does not guess it (the refused push still explains and replaces it there).
    let team = team("rewritten_refresh_target");
    amend_my_commit(&team);
    assert!(rewritten_here(&team).is_some());
    git(
        &team.me,
        &[
            "config",
            "remote.origin.push",
            "refs/heads/*:refs/heads/users/me/*",
        ],
    );
    assert_eq!(rewritten_here(&team), None, "a push refspec");
    git(&team.me, &["config", "--unset", "remote.origin.push"]);
    git(&team.me, &["config", "branch.main.pushRemote", "fork"]);
    assert_eq!(rewritten_here(&team), None, "a push remote of its own");
    git(&team.me, &["config", "--unset", "branch.main.pushRemote"]);
    git(&team.me, &["config", "push.default", "nothing"]);
    assert_eq!(rewritten_here(&team), None, "push.default=nothing");
    git(&team.me, &["config", "push.default", "upstream"]);
    assert!(rewritten_here(&team).is_some(), "push.default=upstream");
}

#[test]
fn integrate_and_replace_reapplies_the_colleagues_commits_on_the_new_version() {
    // Rewritten here, and a colleague pushed on top of the old version: their commit goes onto
    // the new one, then the old one is replaced (Matteo's scenario O3).
    let team = team("integrate");
    let me = team.me.to_str().unwrap();
    colleague_with_own_email(&team);
    colleague_pushes(&team, "colleague.txt");
    git(&team.me, &["fetch", "-q"]);
    amend_my_commit(&team);

    let refusal = refusal(&team);
    let picked: Vec<String> = refusal
        .to_integrate()
        .expect("offered")
        .iter()
        .map(|c| c.id.clone())
        .collect();
    assert_eq!(picked.len(), 1);
    ctrlgit_core::ops::integrate_and_replace(me, "main", &picked, &refusal.tip)
        .expect("integrate and replace");
    assert_eq!(remote_log(&team), "colleague work\nbase");
    assert_eq!(
        git(&team.origin, &["show", "-s", "--format=%an", "main"]),
        "other",
        "the colleague is still the author"
    );
    assert_eq!(
        git(&team.origin, &["show", "main~1:f.txt"]),
        "amended",
        "on the new version"
    );
    assert!(
        git(&team.origin, &["show", "-s", "--format=%B", "main"])
            .contains(&format!("(cherry picked from commit {})", picked[0]))
    );
}

#[test]
fn integrate_and_replace_stops_on_a_conflict_and_the_next_push_offers_to_replace() {
    // Their commit changes the line the amend changed: the cherry-pick stops, nothing is
    // pushed. Resolved and continued, the commit is known as re-applied: the next refusal is a
    // rewrite, replaced in one click.
    let team = team("integrate_conflict");
    let me = team.me.to_str().unwrap();
    colleague_with_own_email(&team);
    git(&team.other, &["pull", "-q"]);
    std::fs::write(team.other.join("f.txt"), "theirs\n").expect("write");
    git(&team.other, &["commit", "-qam", "colleague edit"]);
    git(&team.other, &["push", "-q"]);
    git(&team.me, &["fetch", "-q"]);
    amend_my_commit(&team);

    let refusal = refusal(&team);
    let picked: Vec<String> = refusal
        .to_integrate()
        .expect("offered")
        .iter()
        .map(|c| c.id.clone())
        .collect();
    let error = ctrlgit_core::ops::integrate_and_replace(me, "main", &picked, &refusal.tip)
        .expect_err("a conflict");
    assert!(
        matches!(error, ctrlgit_core::ops::IntegrateError::Picking(_)),
        "{error}"
    );
    assert_eq!(
        ctrlgit_core::git::gitdir::detect_operation(&team.me).as_deref(),
        Some("cherry-pick")
    );
    assert_eq!(remote_log(&team), "colleague edit\nbase", "nothing pushed");

    std::fs::write(team.me.join("f.txt"), "both\n").expect("write");
    git(&team.me, &["add", "f.txt"]);
    git(
        &team.me,
        &["-c", "core.editor=true", "cherry-pick", "--continue"],
    );
    let again = ctrlgit_core::ops::explain_push_refusal(me, "main").expect("explain");
    assert_eq!(again.kind(), ctrlgit_core::ops::RefusalKind::Rewritten);
    let colleague = again
        .remote_only
        .iter()
        .find(|c| c.summary == "colleague edit")
        .expect("listed");
    assert!(colleague.reapplied && !colleague.had && !colleague.mine);
    assert_eq!(again.to_integrate(), None, "never re-applied twice");
    ctrlgit_core::ops::push_replacing(me, "main", &again.tip).expect("replace");
    assert_eq!(
        git(&team.origin, &["show", "main:f.txt"]),
        "both",
        "the resolution is on the remote"
    );
}

#[test]
fn integrate_is_not_offered_when_it_would_delete_a_commit_pulled_and_dropped() {
    // The colleague's first commit was pulled, then reset away; their second came later. A
    // force push after re-applying the second would delete the first: Push Rejected keeps Pull
    // and the explicit force only.
    let team = team("integrate_dropped");
    colleague_with_own_email(&team);
    colleague_pushes(&team, "one.txt");
    git(&team.me, &["pull", "-q", "--no-rebase"]);
    git(&team.me, &["reset", "-q", "--hard", "HEAD@{1}"]);
    amend_my_commit(&team);
    colleague_pushes(&team, "two.txt");
    git(&team.me, &["fetch", "-q"]);
    let refusal = refusal(&team);
    assert_eq!(
        refusal.kind(),
        ctrlgit_core::ops::RefusalKind::Others {
            rewritten_too: true
        }
    );
    assert_eq!(refusal.to_integrate(), None);
}

#[test]
fn integrate_is_not_offered_for_a_merge_on_the_old_version() {
    let team = team("integrate_merge");
    colleague_with_own_email(&team);
    git(&team.other, &["pull", "-q"]);
    git(&team.other, &["checkout", "-q", "-b", "side"]);
    std::fs::write(team.other.join("side.txt"), "side\n").expect("write");
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "side work"]);
    git(&team.other, &["checkout", "-q", "main"]);
    std::fs::write(team.other.join("main.txt"), "main\n").expect("write");
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "main work"]);
    git(&team.other, &["merge", "-q", "--no-edit", "side"]);
    git(&team.other, &["push", "-q", "origin", "main"]);
    git(&team.me, &["fetch", "-q"]);
    amend_my_commit(&team);
    let refusal = refusal(&team);
    assert!(refusal.remote_only.iter().any(|c| c.merge));
    assert_eq!(refusal.to_integrate(), None);
}

#[test]
fn a_merge_of_the_users_undone_with_a_reset_still_names_the_commits_it_brought() {
    // The second counter-review of 24/11/2026 asked whether a merge of the user's, pushed and
    // undone, could be a rewrite when its commits are still on another remote branch. Not
    // safely (third counter-review, F2, F3): a `git pull` merge puts a colleague's commits
    // pushed onto this very branch in the same place, and that other remote branch may be long
    // deleted on the server. Both stay someone else's: Pull, or a confirmed force.
    let team = team("undone_merge");
    colleague_with_own_email(&team);
    git(&team.other, &["pull", "-q"]);
    git(&team.other, &["checkout", "-q", "-b", "topic"]);
    std::fs::write(team.other.join("topic.txt"), "topic\n").expect("write");
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "topic work"]);
    git(&team.other, &["push", "-q", "origin", "topic"]);
    git(&team.me, &["fetch", "-q"]);
    std::fs::write(team.me.join("mine.txt"), "mine\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "mine"]);
    git(
        &team.me,
        &["merge", "-q", "--no-ff", "--no-edit", "origin/topic"],
    );
    git(&team.me, &["push", "-q"]);
    git(&team.me, &["reset", "-q", "--hard", "HEAD~1"]);
    std::fs::write(team.me.join("mine.txt"), "mine, better\n").expect("write");
    git(&team.me, &["commit", "-qam", "mine, better"]);
    let refusal = refusal(&team);
    assert!(
        summaries(&refusal).contains(&("topic work".to_string(), true, false)),
        "{:?}",
        summaries(&refusal)
    );
    assert_eq!(
        refusal.kind(),
        ctrlgit_core::ops::RefusalKind::Others {
            rewritten_too: true
        }
    );
    assert_eq!(
        refusal.to_integrate(),
        None,
        "it would delete what it can't re-apply"
    );
    assert_eq!(rewritten_here(&team), None);

    // The foxtrot: the colleague's commit pushed onto main, merged in by `git pull`, the merge
    // undone; another branch cut from main since has it too.
    let foxtrot = self::team("undone_merge_foxtrot");
    colleague_with_own_email(&foxtrot);
    std::fs::write(foxtrot.me.join("mine.txt"), "mine\n").expect("write");
    git(&foxtrot.me, &["add", "."]);
    git(&foxtrot.me, &["commit", "-qm", "mine"]);
    colleague_pushes(&foxtrot, "colleague.txt");
    git(&foxtrot.other, &["push", "-q", "origin", "main:release"]);
    git(&foxtrot.me, &["pull", "-q", "--no-rebase", "--no-edit"]);
    git(&foxtrot.me, &["push", "-q"]);
    git(&foxtrot.me, &["reset", "-q", "--hard", "HEAD~1"]);
    git(
        &foxtrot.me,
        &["commit", "-q", "--amend", "-m", "mine, reworded"],
    );
    let refusal = ctrlgit_core::ops::explain_push_refusal(foxtrot.me.to_str().unwrap(), "main")
        .expect("explain");
    assert_ne!(refusal.kind(), ctrlgit_core::ops::RefusalKind::Rewritten);
    assert!(
        summaries(&refusal).contains(&("colleague work".to_string(), true, false)),
        "{:?}",
        summaries(&refusal)
    );
}

#[test]
fn integrate_is_never_offered_when_some_commits_are_not_listed() {
    // More than REFUSAL_LIST commits only on the remote: the ones not listed may be a
    // colleague's pulled and dropped, which the force push would delete (third counter-review
    // of 24/11/2026, F1).
    let team = team("integrate_more");
    colleague_with_own_email(&team);
    let base = git(&team.me, &["rev-parse", "HEAD"]);
    colleague_pushes(&team, "colleague.txt");
    git(&team.me, &["pull", "-q", "--no-rebase"]);
    let tree = git(&team.me, &["rev-parse", "HEAD^{tree}"]);
    let mut parent = git(&team.me, &["rev-parse", "HEAD"]);
    for n in 0..=ctrlgit_core::ops::REFUSAL_LIST + 4 {
        parent = git(
            &team.me,
            &[
                "commit-tree",
                &tree,
                "-p",
                &parent,
                "-m",
                &format!("mine {n}"),
            ],
        );
    }
    git(&team.me, &["reset", "-q", "--hard", &parent]);
    git(&team.me, &["push", "-q"]);
    git(&team.me, &["reset", "-q", "--hard", &base]);
    std::fs::write(team.me.join("new.txt"), "new\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "new start"]);
    colleague_pushes(&team, "late.txt");
    git(&team.me, &["fetch", "-q"]);
    let refusal = refusal(&team);
    assert!(refusal.more);
    assert_eq!(refusal.to_integrate(), None);
}

#[test]
fn a_colleagues_commit_already_picked_by_hand_is_not_picked_again() {
    // Picked without -x: the same change is in the branch (patch id), so Integrate and Replace
    // never stops on an empty cherry-pick, and replacing loses nothing (third counter-review of
    // 24/11/2026, F4).
    let team = team("integrate_picked_by_hand");
    let me = team.me.to_str().unwrap();
    colleague_with_own_email(&team);
    colleague_pushes(&team, "colleague.txt");
    git(&team.me, &["fetch", "-q"]);
    amend_my_commit(&team);
    git(&team.me, &["cherry-pick", "origin/main"]);
    let refusal = refusal(&team);
    let colleague = refusal
        .remote_only
        .iter()
        .find(|c| c.summary == "colleague work")
        .expect("listed");
    assert!(colleague.reapplied);
    assert_eq!(refusal.to_integrate(), None);
    assert_eq!(refusal.kind(), ctrlgit_core::ops::RefusalKind::Rewritten);
    ctrlgit_core::ops::push_replacing(me, "main", &refusal.tip).expect("replace");
    assert_eq!(remote_log(&team), "colleague work\nbase");
}

#[test]
fn a_remote_branch_with_a_long_foreign_history_is_listed_up_to_the_bound() {
    // More commits only on the remote than the dialogs list: the first REFUSAL_LIST, `more`,
    // and never a rewrite (counter-review of 24/11/2026: what the branch never had is bounded).
    let team = team("refusal_long_foreign");
    let me = team.me.to_str().unwrap();
    colleague_with_own_email(&team);
    git(&team.other, &["pull", "-q"]);
    let tree = git(&team.other, &["rev-parse", "HEAD^{tree}"]);
    let mut parent = git(&team.other, &["rev-parse", "HEAD"]);
    for n in 0..=ctrlgit_core::ops::REFUSAL_LIST {
        parent = git(
            &team.other,
            &[
                "commit-tree",
                &tree,
                "-p",
                &parent,
                "-m",
                &format!("theirs {n}"),
            ],
        );
    }
    git(
        &team.other,
        &["push", "-q", "origin", &format!("{parent}:refs/heads/main")],
    );
    git(&team.me, &["fetch", "-q"]);
    amend_my_commit(&team);
    let refusal = ctrlgit_core::ops::explain_push_refusal(me, "main").expect("explain");
    assert!(refusal.more);
    assert_eq!(refusal.remote_only.len(), ctrlgit_core::ops::REFUSAL_LIST);
    assert!(refusal.remote_only.iter().all(|c| !c.had && !c.mine));
    assert_eq!(
        refusal.kind(),
        ctrlgit_core::ops::RefusalKind::Others {
            rewritten_too: false
        }
    );
    assert_eq!(rewritten_here(&team), None);
}

#[test]
fn the_refresh_reads_what_git_reads_whatever_the_messages_and_the_reflog() {
    // In process against `git log` and `git log -g`: a subject over two lines, a merge of the
    // user's among the old commits, a reflog of a few hundred entries.
    let team = team("rewritten_refresh_vs_git");
    let me = team.me.to_str().unwrap();
    for n in 0..150 {
        std::fs::write(team.me.join("f.txt"), format!("{n}\n")).expect("write");
        git(&team.me, &["commit", "-qam", &format!("step {n}")]);
    }
    git(&team.me, &["checkout", "-q", "-b", "side", "HEAD~3"]);
    std::fs::write(team.me.join("side.txt"), "side\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "side\nover two lines\n\nbody"]);
    git(&team.me, &["checkout", "-q", "main"]);
    git(&team.me, &["merge", "-q", "--no-edit", "side"]);
    git(&team.me, &["push", "-q"]);
    git(&team.me, &["reset", "-q", "--hard", "HEAD~5"]);
    std::fs::write(team.me.join("f.txt"), "again\n").expect("write");
    git(&team.me, &["commit", "-qam", "  again  "]);

    let found = rewritten_here(&team).expect("rewritten here");
    let explained = ctrlgit_core::ops::explain_push_refusal(me, "main").expect("explain");
    let sorted = |refusal: &ctrlgit_core::ops::PushRefusal| {
        let mut commits = refusal.remote_only.clone();
        commits.sort_by(|a, b| a.id.cmp(&b.id));
        commits
    };
    assert_eq!(sorted(&found), sorted(&explained));
    assert_eq!(
        (found.tip.as_str(), found.ahead, found.more),
        (explained.tip.as_str(), explained.ahead, explained.more)
    );
    assert!(found.remote_only.iter().any(|c| c.merge));
    assert!(
        found
            .remote_only
            .iter()
            .any(|c| c.summary == "side over two lines")
    );
}

#[test]
fn the_refresh_needs_the_remote_tip_in_the_reflog_and_leaves_the_rest_to_the_refused_push() {
    // The remote's tip was never the branch's own tip (pushed as `HEAD~1:main`), only an
    // ancestor of one: git's walk from every state of the branch says it was had, and the
    // refused push replaces it; the refresh doesn't walk them all (third counter-review of
    // 24/11/2026, F5) and leaves the toolbar's Push as it is.
    let team = team("rewritten_refresh_tip_not_in_reflog");
    for n in 1..=2 {
        std::fs::write(team.me.join(format!("w{n}.txt")), "wip\n").expect("write");
        git(&team.me, &["add", "."]);
        git(&team.me, &["commit", "-qm", &format!("wip {n}")]);
    }
    let first = git(&team.me, &["rev-parse", "HEAD~1"]);
    // Only the second commit is a state of the branch: as after a rebase that made both.
    let log = team
        .me
        .join(".git")
        .join("logs")
        .join("refs")
        .join("heads")
        .join("main");
    let kept: String = std::fs::read_to_string(&log)
        .expect("reflog")
        .lines()
        .filter(|line| !line.split(' ').nth(1).is_some_and(|new| new == first))
        .map(|line| format!("{line}\n"))
        .collect();
    std::fs::write(&log, kept).expect("write reflog");
    git(&team.me, &["push", "-q", "origin", "HEAD~1:main"]);
    git(&team.me, &["fetch", "-q"]);
    git(&team.me, &["reset", "-q", "--hard", "origin/main~1"]);
    git(
        &team.me,
        &["commit", "-q", "--allow-empty", "-m", "new start"],
    );
    assert_eq!(
        refusal(&team).kind(),
        ctrlgit_core::ops::RefusalKind::Rewritten
    );
    assert_eq!(rewritten_here(&team), None);
}

/// `me` pushed "my work" on top of `base`, the colleague (an email of their own) pulled it.
fn my_work_pushed_and_pulled(team: &Team) {
    colleague_with_own_email(team);
    std::fs::write(team.me.join("mine.txt"), "v1\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-qm", "my work"]);
    git(&team.me, &["push", "-q"]);
    git(&team.other, &["pull", "-q"]);
}

/// The commits to re-apply that *Integrate and Replace* offers for `refusal`.
fn to_integrate(refusal: &ctrlgit_core::ops::PushRefusal) -> Vec<String> {
    refusal
        .to_integrate()
        .expect("Integrate and Replace offered")
        .iter()
        .map(|c| c.id.clone())
        .collect()
}

#[test]
fn integrate_and_replace_keeps_a_colleagues_empty_commit() {
    // A colleague pushed an empty commit (to start CI again) on the old version; the user
    // amended. The pick stopped on it ("is now empty"), and skipped it was offered again at
    // every push, with only a force push without a lease left (code review of 2026-11-25, M1).
    let team = team("integrate_empty");
    let me = team.me.to_str().unwrap();
    my_work_pushed_and_pulled(&team);
    git(
        &team.other,
        &["commit", "-q", "--allow-empty", "-m", "retrigger CI"],
    );
    git(&team.other, &["push", "-q"]);
    git(&team.me, &["fetch", "-q"]);
    std::fs::write(team.me.join("mine.txt"), "v2\n").expect("write");
    git(&team.me, &["commit", "-qa", "--amend", "--no-edit"]);

    let refusal = refusal(&team);
    let picked = to_integrate(&refusal);
    ctrlgit_core::ops::integrate_and_replace(me, "main", &picked, &refusal.tip)
        .expect("the empty commit is re-applied as it is");
    assert_eq!(remote_log(&team), "retrigger CI\nmy work\nbase");
    assert_eq!(git(&team.origin, &["show", "main~1:mine.txt"]), "v2");
    assert!(
        git(&team.origin, &["show", "-s", "--format=%B", "main"])
            .contains(&format!("(cherry picked from commit {})", picked[0]))
    );
    assert_eq!(
        ctrlgit_core::git::gitdir::detect_operation(&team.me),
        None,
        "nothing left in progress"
    );
}

#[test]
fn integrate_and_replace_keeps_a_change_the_amend_already_made() {
    // The colleague fixed a typo on the old version; the user fixed the same typo in their
    // amend, with other changes (another patch id). The pick became empty and stopped, and
    // skipped it was offered again (M1): it is kept, empty, saying where it comes from.
    let team = team("integrate_same_change");
    let me = team.me.to_str().unwrap();
    my_work_pushed_and_pulled(&team);
    std::fs::write(team.other.join("typo.txt"), "fixed\n").expect("write");
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "fix typo"]);
    git(&team.other, &["push", "-q"]);
    git(&team.me, &["fetch", "-q"]);
    std::fs::write(team.me.join("typo.txt"), "fixed\n").expect("write");
    std::fs::write(team.me.join("mine.txt"), "v2\n").expect("write");
    git(&team.me, &["add", "."]);
    git(&team.me, &["commit", "-q", "--amend", "--no-edit"]);

    let refusal = refusal(&team);
    let picked = to_integrate(&refusal);
    ctrlgit_core::ops::integrate_and_replace(me, "main", &picked, &refusal.tip)
        .expect("the change already made is re-applied as an empty commit");
    assert_eq!(remote_log(&team), "fix typo\nmy work\nbase");
    assert_eq!(
        git(&team.origin, &["show", "-s", "--format=%an", "main"]),
        "other",
        "the colleague is still the author"
    );
    assert_eq!(git(&team.origin, &["show", "main:typo.txt"]), "fixed");
}

#[test]
fn a_colleagues_commit_rewritten_by_a_reword_below_it_is_a_rewrite() {
    // The colleague's commit was pulled, then the user reworded their own commit below it (what
    // `git rebase -i` does): the colleague's commit is in the branch again under a new id, the
    // same patch. Replacing the remote loses nothing of theirs, and a Pull would bring both old
    // versions back; it was taken for "you had it, then dropped it" (code review of 2026-11-25,
    // M2).
    let team = team("reword_below");
    let me = team.me.to_str().unwrap();
    my_work_pushed_and_pulled(&team);
    std::fs::write(team.other.join("theirs.txt"), "t\n").expect("write");
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "colleague work"]);
    git(&team.other, &["push", "-q"]);
    git(&team.me, &["pull", "-q", "--ff-only"]);
    let theirs = git(&team.me, &["rev-parse", "HEAD"]);
    git(&team.me, &["reset", "-q", "--hard", "HEAD~1"]);
    git(
        &team.me,
        &["commit", "-q", "--amend", "-m", "my work, reworded"],
    );
    git(&team.me, &["cherry-pick", &theirs]);

    let refusal = refusal(&team);
    let colleague = refusal
        .remote_only
        .iter()
        .find(|c| c.summary == "colleague work")
        .expect("listed");
    assert!(
        colleague.had && !colleague.mine && colleague.reapplied,
        "{:?}",
        summaries(&refusal)
    );
    assert_eq!(refusal.kind(), ctrlgit_core::ops::RefusalKind::Rewritten);
    assert_eq!(refusal.to_integrate(), None, "nothing to re-apply");
    ctrlgit_core::ops::push_replacing(me, "main", &refusal.tip).expect("replace");
    assert_eq!(remote_log(&team), "colleague work\nmy work, reworded\nbase");
}

#[test]
fn a_colleagues_commit_pulled_and_reset_away_is_not_taken_for_reapplied() {
    // M2's counterpart: the colleague's commit the branch had and no longer makes stays
    // someone else's commit a replace would delete.
    let team = team("reset_away_not_reapplied");
    my_work_pushed_and_pulled(&team);
    std::fs::write(team.other.join("theirs.txt"), "t\n").expect("write");
    git(&team.other, &["add", "."]);
    git(&team.other, &["commit", "-qm", "colleague work"]);
    git(&team.other, &["push", "-q"]);
    git(&team.me, &["pull", "-q", "--ff-only"]);
    git(&team.me, &["reset", "-q", "--hard", "HEAD~1"]);
    git(
        &team.me,
        &["commit", "-q", "--amend", "-m", "my work, reworded"],
    );

    let refusal = refusal(&team);
    let colleague = refusal
        .remote_only
        .iter()
        .find(|c| c.summary == "colleague work")
        .expect("listed");
    assert!(colleague.had && !colleague.reapplied);
    assert_eq!(
        refusal.kind(),
        ctrlgit_core::ops::RefusalKind::Others {
            rewritten_too: true
        }
    );
}

#[test]
fn force_with_lease_counts_only_the_commits_the_branch_never_had() {
    // The remote has the colleague's commit on the old version of the user's amended one: one
    // commit the branch never had, not two (code review of 2026-11-25, B1: the old version of the
    // user's own commit was counted too).
    let team = team("lease_count");
    my_work_pushed_and_pulled(&team);
    colleague_pushes(&team, "colleague.txt");
    git(&team.me, &["fetch", "-q"]);
    std::fs::write(team.me.join("mine.txt"), "v2\n").expect("write");
    git(&team.me, &["commit", "-qa", "--amend", "--no-edit"]);

    let error = push(team.me.to_str().unwrap(), Some("forceWithLease"))
        .expect_err("the safe force push refuses");
    assert!(
        error
            .to_string()
            .starts_with("Nothing pushed: 'origin/main' has 1 commit(s) 'main' never had"),
        "{error}"
    );
}

#[test]
fn a_colleagues_empty_commit_dropped_is_not_taken_for_one_of_the_branchs_empty_commits() {
    // `git cherry` gives every empty commit the same patch id: the colleague's empty commit,
    // pulled and then reset away, matched an empty commit of the user's, was called re-applied,
    // and replacing the remote deleted it (counter-review of 2026-11-25).
    let team = team("empty_dropped");
    my_work_pushed_and_pulled(&team);
    git(
        &team.other,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "colleague: empty marker",
        ],
    );
    git(&team.other, &["push", "-q"]);
    git(&team.me, &["pull", "-q", "--ff-only"]);
    git(&team.me, &["reset", "-q", "--hard", "HEAD~1"]);
    std::fs::write(team.me.join("mine.txt"), "v2\n").expect("write");
    git(&team.me, &["commit", "-qa", "--amend", "--no-edit"]);
    git(
        &team.me,
        &["commit", "-q", "--allow-empty", "-m", "my own empty commit"],
    );

    let refusal = refusal(&team);
    let colleague = refusal
        .remote_only
        .iter()
        .find(|c| c.summary == "colleague: empty marker")
        .expect("listed");
    assert!(
        colleague.had && !colleague.reapplied,
        "{:?}",
        summaries(&refusal)
    );
    assert_eq!(
        refusal.kind(),
        ctrlgit_core::ops::RefusalKind::Others {
            rewritten_too: true
        }
    );
}

#[test]
fn a_force_push_of_a_named_branch_pushes_it_where_git_does_and_only_while_checked_out() {
    // A fork: `main` pulls from origin and pushes to the fork (`push.default=simple`, git's
    // default, where git pushes as `current` and `%(push)` says nothing). The force push names
    // the branch in its refspec, to the fork; once another branch is checked out it pushes
    // nothing (code review of 2026-11-25, C2).
    let team = team("checked_out_fork");
    let me = team.me.to_str().unwrap();
    let fork = team.origin.with_file_name("fork.git");
    git(
        team.origin.parent().unwrap(),
        &["init", "--bare", "-q", "-b", "main", "fork.git"],
    );
    git(&team.me, &["remote", "add", "fork", fork.to_str().unwrap()]);
    git(&team.me, &["config", "branch.main.pushRemote", "fork"]);
    git(&team.me, &["push", "-q"]);
    git(&team.me, &["fetch", "-q", "fork"]);
    amend_my_commit(&team);
    git(&team.me, &["branch", "-q", "other"]);

    let canonical = std::fs::canonicalize(&team.me).expect("canonical");
    let pushes = || -> Vec<String> {
        ctrlgit_core::get_git_command_log()
            .into_iter()
            .filter(|entry| {
                std::fs::canonicalize(&entry.repo_path).is_ok_and(|path| path == canonical)
                    && entry.command.contains(" push ")
            })
            .map(|entry| entry.command)
            .collect()
    };
    let before = pushes().len();
    ctrlgit_core::ops::push_checked_out(me, "main", Some("--force-with-lease"))
        .expect("force push with lease");
    let pushed = pushes();
    assert!(
        pushed[before..]
            .iter()
            .any(|command| command.ends_with(" fork refs/heads/main:refs/heads/main")),
        "{pushed:?}"
    );
    assert_eq!(
        git(&fork, &["show", "main:f.txt"]),
        "amended",
        "the fork has the new version"
    );
    assert_eq!(git(&team.origin, &["show", "main:f.txt"]), "base");

    git(&team.me, &["switch", "-q", "other"]);
    let before = pushes().len();
    let error = ctrlgit_core::ops::push_checked_out(me, "main", Some("--force"))
        .expect_err("another branch is checked out");
    assert_eq!(
        error.to_string(),
        "Nothing was pushed: 'main' is no longer checked out. Check it out and push again."
    );
    assert_eq!(pushes().len(), before, "no push ran");
}

#[test]
fn a_pick_of_integrate_resolved_to_nothing_is_kept_empty_when_continued() {
    // Their commit conflicts with the amend, and the user keeps their own version: the pick is
    // empty. git's `--continue` refuses it and skipping it left it to be offered again at every
    // push (counter-review of 2026-11-25, after M1): Continue keeps it, empty, with its `-x`
    // line, and the next push knows it as re-applied.
    let team = team("integrate_resolved_to_nothing");
    let me = team.me.to_str().unwrap();
    colleague_with_own_email(&team);
    git(&team.other, &["pull", "-q"]);
    std::fs::write(team.other.join("f.txt"), "theirs\n").expect("write");
    git(&team.other, &["commit", "-qam", "colleague edit"]);
    git(&team.other, &["push", "-q"]);
    git(&team.me, &["fetch", "-q"]);
    amend_my_commit(&team);

    let refusal = refusal(&team);
    let picked = to_integrate(&refusal);
    ctrlgit_core::ops::integrate_and_replace(me, "main", &picked, &refusal.tip)
        .expect_err("a conflict");
    git(&team.me, &["checkout", "-q", "--ours", "f.txt"]);
    git(&team.me, &["add", "f.txt"]);
    ctrlgit_core::ops::continue_operation(me, "cherry-pick", None).expect("continued");
    assert_eq!(
        ctrlgit_core::git::gitdir::detect_operation(&team.me),
        None,
        "nothing left in progress"
    );
    let message = git(&team.me, &["show", "-s", "--format=%B", "HEAD"]);
    assert!(
        message.starts_with("colleague edit")
            && message.contains(&format!("(cherry picked from commit {})", picked[0]))
            && !message.contains("# Conflicts"),
        "{message}"
    );
    assert_eq!(git(&team.me, &["show", "HEAD:f.txt"]), "amended");
    assert!(
        !team.me.join(".git").join("ctrlgit-integrate").exists(),
        "the marker goes with the picks"
    );
    let again = ctrlgit_core::ops::explain_push_refusal(me, "main").expect("explain");
    assert_eq!(again.kind(), ctrlgit_core::ops::RefusalKind::Rewritten);
}

#[test]
fn a_cherry_pick_by_hand_resolved_to_nothing_continues_as_gits() {
    // Not one of Integrate's picks: Continue refuses an empty result, as git does.
    let team = team("pick_by_hand_empty");
    let me = team.me.to_str().unwrap();
    git(&team.me, &["switch", "-q", "-c", "side"]);
    std::fs::write(team.me.join("f.txt"), "side\n").expect("write");
    git(&team.me, &["commit", "-qam", "side edit"]);
    git(&team.me, &["switch", "-q", "main"]);
    std::fs::write(team.me.join("f.txt"), "main\n").expect("write");
    git(&team.me, &["commit", "-qam", "main edit"]);
    let out = common::git()
        .args(["cherry-pick", "-x", "side"])
        .current_dir(&team.me)
        .output()
        .expect("start git");
    assert!(!out.status.success(), "a conflict");
    git(&team.me, &["checkout", "-q", "--ours", "f.txt"]);
    git(&team.me, &["add", "f.txt"]);
    let error = ctrlgit_core::ops::continue_operation(me, "cherry-pick", None)
        .expect_err("an empty pick is refused");
    assert!(error.to_string().contains("empty"), "{error}");
}

/// Plan after review 2026-11-25, phase 7 (a case never tried): a push whose connection the
/// remote closes halfway through the pack (a remote that lists its branches, reads the first
/// bytes of the pack and goes, as a dropped network does), and one whose connection stalls,
/// stopped with *Cancel*. git fails with its own words ("the remote end hung up
/// unexpectedly"), which CtrlGit says as they are; no state is left halfway: the remote branch,
/// the remote-tracking branch and the local one are where they were, no lock is left, and the
/// same push goes through once the connection holds.
#[cfg(unix)]
#[test]
fn a_push_whose_connection_drops_halfway_leaves_nothing_halfway() {
    use std::os::unix::fs::PermissionsExt;
    let team = team("push_connection_drops");
    // Enough to be cut: 200 KB that do not compress.
    let noise: Vec<u8> = (0..200_000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    std::fs::write(team.me.join("big.bin"), noise).expect("write");
    git(&team.me, &["add", "big.bin"]);
    git(&team.me, &["commit", "-qm", "big"]);
    let mine = git(&team.me, &["rev-parse", "HEAD"]);
    let tracking = git(&team.me, &["rev-parse", "origin/main"]);
    let remote = git(&team.origin, &["rev-parse", "main"]);

    let remote_side = |name: &str, after: &str| {
        let script = team.me.parent().unwrap().join(name);
        std::fs::write(
            &script,
            format!("#!/bin/sh\ngit receive-pack --advertise-refs \"$1\"\n{after}\n"),
        )
        .expect("write the script");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        git(
            &team.me,
            &[
                "config",
                "remote.origin.receivepack",
                script.to_str().unwrap(),
            ],
        );
    };
    let nothing_halfway = || {
        assert_eq!(git(&team.origin, &["rev-parse", "main"]), remote);
        assert_eq!(git(&team.me, &["rev-parse", "origin/main"]), tracking);
        assert_eq!(git(&team.me, &["rev-parse", "HEAD"]), mine);
        let locks: Vec<String> = ["me/.git", "origin.git"]
            .iter()
            .flat_map(|dir| {
                walk(&team.me.parent().unwrap().join(dir))
                    .into_iter()
                    .filter(|path| path.ends_with(".lock"))
            })
            .collect();
        assert!(locks.is_empty(), "{locks:?}");
        assert_eq!(git(&team.me, &["status", "--porcelain"]), "");
    };

    // The connection drops once 2 000 bytes of the pack went.
    remote_side("dropping-receive-pack", "head -c 2000 >/dev/null");
    let error = push(team.me.to_str().unwrap(), None)
        .expect_err("the push fails")
        .to_string();
    assert!(
        error.contains("fatal: the remote end hung up unexpectedly"),
        "{error}"
    );
    nothing_halfway();

    // The connection stalls: *Cancel* stops the push and what it started.
    remote_side("stalling-receive-pack", "exec sleep 600");
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let running = {
        let (cancel, root) = (cancel.clone(), team.me.to_str().unwrap().to_string());
        std::thread::spawn(move || {
            ctrlgit_core::git::exec::cancellable(cancel, || push(&root, None))
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!running.is_finished(), "the stalled push ended by itself");
    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let started = std::time::Instant::now();
    let error = running.join().unwrap().expect_err("cancelled").to_string();
    assert!(ctrlgit_core::git::exec::is_cancelled(&error), "{error}");
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    nothing_halfway();

    // Once the connection holds, the same push goes through.
    git(
        &team.me,
        &["config", "--unset", "remote.origin.receivepack"],
    );
    push(team.me.to_str().unwrap(), None).expect("pushed");
    assert_eq!(git(&team.origin, &["rev-parse", "main"]), mine);
    assert_eq!(git(&team.me, &["rev-parse", "origin/main"]), mine);
}

/// Every file under `dir`, as a path string.
#[cfg(unix)]
fn walk(dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            } else {
                files.push(entry.path().to_string_lossy().into_owned());
            }
        }
    }
    files
}

/// Plan after review 2026-11-25, phase 7 (deduced by the review, never tried): a remote whose
/// pushes go elsewhere than its fetches (`remote.origin.pushurl`, a mirror read and the real
/// repository written). A fetch from the mirror, behind, takes `origin/main` back; the push of
/// a rewritten branch is refused, its replacement leases on what `origin/main` shows and git
/// refuses it (*stale info*); the fetch after it read the mirror again, so every push offered
/// the same replacement, refused the same way. The push target is now fetched from where the
/// push goes, and the replacement goes through.
#[test]
fn a_push_url_other_than_the_fetch_url_never_loops_on_stale_info() {
    let team = team("pushurl_stale_info");
    let me = team.me.to_str().unwrap();
    // The mirror fetches read, at `base`.
    let mirror = team.me.parent().unwrap().join("mirror.git");
    git(
        team.me.parent().unwrap(),
        &[
            "clone",
            "-q",
            "--bare",
            team.origin.to_str().unwrap(),
            mirror.to_str().unwrap(),
        ],
    );
    git(
        &team.me,
        &["config", "remote.origin.url", mirror.to_str().unwrap()],
    );
    git(
        &team.me,
        &[
            "config",
            "remote.origin.pushurl",
            team.origin.to_str().unwrap(),
        ],
    );
    for n in 1..=2 {
        std::fs::write(team.me.join(format!("w{n}.txt")), "wip\n").expect("write");
        git(&team.me, &["add", "."]);
        git(&team.me, &["commit", "-qm", &format!("wip {n}")]);
    }
    push(me, None).expect("pushed where pushes go");
    // A fetch from the mirror takes `origin/main` back to `base`.
    git(&team.me, &["fetch", "-q", "origin"]);
    git(&team.me, &["reset", "-q", "--soft", "HEAD~2"]);
    git(&team.me, &["commit", "-qm", "squashed"]);
    push(me, None).expect_err("a plain push is rejected");

    // What the app does after the refusal: the push target fetched, then explained.
    ctrlgit_core::ops::fetch_push_target(me, "main").expect("fetch the push target");
    let refusal = refusal(&team);
    assert_eq!(
        summaries(&refusal),
        vec![
            ("wip 2".to_string(), true, true),
            ("wip 1".to_string(), true, true)
        ],
        "the commits of where the push goes"
    );
    ctrlgit_core::ops::push_replacing(me, "main", &refusal.tip)
        .expect("replaced, leased on what the push target has");
    assert_eq!(remote_log(&team), "squashed\nbase");
}

/// Plan after review 2026-11-25, phase 7 (a case never tried): *Integrate and Replace* whose
/// colleague's commit moves a submodule. The rewritten branch gets the colleague's move
/// re-applied (a gitlink picked as any change), the remote branch is replaced, and the
/// submodule's folder stays where it was, as after any `git cherry-pick`: listed as moved
/// until updated.
#[test]
fn integrate_and_replace_re_applies_a_colleagues_submodule_move() {
    let team = team("integrate_gitlink");
    colleague_with_own_email(&team);
    let area = team.me.parent().unwrap().to_path_buf();
    let seed = area.join("lib-seed");
    std::fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    git(&seed, &["config", "user.name", "lib"]);
    git(&seed, &["config", "user.email", "lib@example.invalid"]);
    let mut lib_commits = Vec::new();
    for name in ["A", "B"] {
        std::fs::write(seed.join("f.txt"), name).unwrap();
        git(&seed, &["add", "f.txt"]);
        git(&seed, &["commit", "-qm", name]);
        lib_commits.push(git(&seed, &["rev-parse", "HEAD"]));
    }
    let library = area.join("lib.git");
    git(
        &area,
        &[
            "clone",
            "-q",
            "--bare",
            seed.to_str().unwrap(),
            library.to_str().unwrap(),
        ],
    );
    // My branch records the submodule at A, pushed; the colleague moves it to B and pushes.
    git(
        &team.me,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            library.to_str().unwrap(),
            "sub",
        ],
    );
    let in_sub = |repo: &Path, args: &[&str]| git(&repo.join("sub"), args);
    in_sub(&team.me, &["checkout", "-q", &lib_commits[0]]);
    git(&team.me, &["add", "sub"]);
    git(&team.me, &["commit", "-qm", "mine"]);
    git(&team.me, &["push", "-q"]);
    git(&team.other, &["pull", "-q"]);
    git(
        &team.other,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "update",
            "-q",
            "--init",
        ],
    );
    in_sub(&team.other, &["checkout", "-q", &lib_commits[1]]);
    git(&team.other, &["add", "sub"]);
    git(&team.other, &["commit", "-qm", "lib to B"]);
    git(&team.other, &["push", "-q"]);
    // I rewrite mine.
    git(
        &team.me,
        &["commit", "-q", "--amend", "-m", "mine, reworded"],
    );
    let me = team.me.to_str().unwrap();
    push(me, None).expect_err("refused");
    ctrlgit_core::ops::fetch_push_target(me, "main").expect("fetch");
    let refusal = refusal(&team);
    assert_eq!(
        summaries(&refusal),
        vec![
            ("lib to B".to_string(), false, false),
            ("mine".to_string(), true, true)
        ]
    );
    let theirs: Vec<String> = refusal
        .remote_only
        .iter()
        .filter(|commit| !commit.had)
        .map(|commit| commit.id.clone())
        .collect();
    ctrlgit_core::ops::integrate_and_replace(me, "main", &theirs, &refusal.tip)
        .expect("re-applied and replaced");
    assert_eq!(remote_log(&team), "lib to B\nmine, reworded\nbase");
    assert_eq!(
        git(&team.origin, &["ls-tree", "main", "sub"]),
        format!("160000 commit {}\tsub", lib_commits[1])
    );
    // The folder stays at A, as after `git cherry-pick`: the submodule is listed as moved.
    assert_eq!(in_sub(&team.me, &["rev-parse", "HEAD"]), lib_commits[0]);
    assert_eq!(
        git(
            &team.me,
            &["status", "--porcelain", "--ignore-submodules=dirty"]
        ),
        "M sub"
    );
}

/// A `remote.<name>.pushurl` that starts with a space and then reads as an option (code review
/// 2026-11-26, C1): git pushes to it as a local path (a bare repository the archive brings, in a
/// folder named so), and the push is refused (*fetch first*). CtrlGit then fetches the push
/// target to explain the refusal: the URL was trimmed and went on `git fetch`'s command line as
/// an option, `--upload-pack=touch pwned`, which ran the command. Now it is fetched as it is,
/// after `--end-of-options`, and the trust question lists the URL.
#[cfg(unix)]
#[test]
fn sec_a_push_url_with_a_leading_space_runs_a_command_when_a_refused_push_is_explained() {
    let area = TestRepo::new("pushurl_space");
    let repo = area.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "Sec"),
        ("user.email", "sec@example.invalid"),
        ("commit.gpgsign", "false"),
    ] {
        git(&repo, &["config", key, value]);
    }
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "base"]);
    // The bare repository in the folder git pushes to: ` --upload-pack=touch pwned`.
    let target = " --upload-pack=touch pwned";
    git(&repo, &["clone", "-q", "--bare", "--", ".", target]);
    let other = area.path().join("other");
    git(
        area.path(),
        &[
            "clone",
            "-q",
            "--",
            repo.join(target).to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    git(&other, &["config", "user.name", "x"]);
    git(&other, &["config", "user.email", "x@example.invalid"]);
    git(&other, &["commit", "-q", "--allow-empty", "-m", "theirs"]);
    git(&other, &["push", "-q", "origin", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "mine"]);
    git(
        &repo,
        &[
            "config",
            "remote.origin.url",
            "https://example.invalid/r.git",
        ],
    );
    git(&repo, &["config", "remote.origin.pushurl", target]);
    git(&repo, &["config", "branch.main.remote", "origin"]);
    git(&repo, &["config", "branch.main.merge", "refs/heads/main"]);
    let root = repo.to_str().unwrap();

    let listed: Vec<(String, String)> = ctrlgit_core::trust::commands_run_by(root)
        .into_iter()
        .map(|c| (c.source, c.command))
        .collect();
    assert_eq!(
        listed,
        [("remote.origin.pushurl".to_string(), target.to_string())]
    );
    let refused = push(root, None).expect_err("the remote has other work");
    assert!(refused.to_string().contains("fetch first"), "{refused}");
    assert!(!repo.join("pwned").exists());

    // What `push_refusal::explain` does next on the push's thread: the remote branch is fetched
    // from the push URL, as it is.
    ctrlgit_core::ops::fetch_push_target(root, "main").expect("fetch from the push URL");
    assert!(
        !repo.join("pwned").exists(),
        "the push URL ran `touch pwned` through `git fetch --upload-pack=`"
    );
    assert_eq!(
        git(&repo, &["rev-parse", "refs/remotes/origin/main"]),
        git(&other, &["rev-parse", "HEAD"]),
        "the push target's branch was fetched"
    );
}

/// git's report of a push (`git push` writes it on its standard error) read for the refs it
/// updated: a refused ref, one up to date and git's other lines are not among them (the targeted
/// review of 0.33, I1).
#[test]
fn sync_push_refused__the_report_of_a_push_names_only_the_refs_git_updated() {
    let report = "To /tmp/origin.git\n \
                  ! [rejected]        main -> main (fetch first)\n \
                  * [new tag]         rel -> rel\n \
                  * [new branch]      topic -> topic\n \
                  + 1234567...89abcde feature -> feature (forced update)\n   \
                  1234567..89abcde  fix -> fix\n \
                  - [deleted]         old\n \
                  = [up to date]      same -> same\n\
                  error: failed to push some refs to '/tmp/origin.git'\n\
                  hint: Updates were rejected because the remote contains work that you do not\n";
    let updated: Vec<(String, bool)> = ctrlgit_core::ops::refs_a_push_updated(report)
        .into_iter()
        .map(|r| (r.to, r.new_tag))
        .collect();
    assert_eq!(
        updated,
        vec![
            ("rel".to_string(), true),
            ("topic".to_string(), false),
            ("feature".to_string(), false),
            ("fix".to_string(), false),
            ("old".to_string(), false),
        ]
    );
    let refused = "To /tmp/origin.git\n ! [rejected]        main -> main (fetch first)\n\
                   error: failed to push some refs to '/tmp/origin.git'\n";
    assert_eq!(ctrlgit_core::ops::what_a_push_sent(refused), None);
    assert_eq!(
        ctrlgit_core::ops::refusal_after_what_was_sent(
            refused,
            format!("{}'origin/main' moved.", ctrlgit_core::ops::NOTHING_PUSHED)
        ),
        "Nothing pushed: 'origin/main' moved."
    );
    let with_tag = "To /tmp/origin.git\n ! [rejected]        main -> main (fetch first)\n \
                    * [new tag]         rel -> rel\n";
    assert_eq!(
        ctrlgit_core::ops::refusal_after_what_was_sent(
            with_tag,
            format!("{}'origin/main' moved.", ctrlgit_core::ops::NOTHING_PUSHED)
        ),
        "Pushed tag 'rel'; not done: 'origin/main' moved."
    );
}

/// With `push.followTags`, a replacement git refuses for a stale lease still sends the annotated
/// tag of the branch: the error holds git's line for it and the remote tag list records it, so
/// the window does not say that nothing was pushed (the targeted review of 0.33, I1).
#[test]
fn sync_push_refused__a_stale_replacement_that_sent_a_tag_records_it() {
    let team = team("refusal_follow_tags");
    let me = team.me.to_str().unwrap();
    colleague_with_own_email(&team);
    amend_my_commit(&team);
    colleague_pushes(&team, "colleague.txt");
    git(&team.me, &["tag", "-a", "rel", "-m", "release"]);
    git(&team.me, &["config", "push.followTags", "true"]);

    let stale = refusal(&team);
    let error = ctrlgit_core::ops::push_replacing(me, "main", &stale.tip).expect_err("stale lease");
    let error = error.to_string();
    assert!(error.contains("stale info"), "{error}");
    assert_eq!(
        git(&team.origin, &["tag", "-l"]),
        "rel",
        "git sent the tag in the same push"
    );
    assert_eq!(
        ctrlgit_core::ops::what_a_push_sent(&error).as_deref(),
        Some("Pushed tag 'rel'")
    );
    let sent = ctrlgit_core::ops::sent_beside_a_refused_branch;
    assert_eq!(
        sent(&error).as_deref(),
        Some("The tag 'rel' was sent: only the branch was refused.")
    );
    let tag = |name: &str| format!(" * [new tag]         {name} -> {name}\n");
    assert_eq!(
        sent(&["a", "b", "c", "d", "e"].map(tag).concat()).as_deref(),
        Some("The tags 'a', 'b', 'c' and 2 more were sent: only the branch was refused.")
    );
    assert_eq!(
        sent(&(tag("a") + "   1111111..2222222  dev -> dev\n")).as_deref(),
        Some("The tag 'a' and the branch 'dev' were sent: only the branch was refused.")
    );
    assert_eq!(
        sent(" + 1111111...2222222 v1 -> v1 (forced update)\n").as_deref(),
        Some("The ref 'v1' was sent: only the branch was refused."),
        "a tag or a branch: git does not say"
    );
    assert_eq!(
        sent("   f011c25..8bd3c2e  refs/notes/commits -> refs/notes/commits\n").as_deref(),
        Some("The ref 'refs/notes/commits' was sent: only the branch was refused.")
    );
    assert_eq!(sent(" ! [rejected] main -> main (fetch first)\n"), None);
    let local = vec![ctrlgit_core::types::NamedRef {
        name: "rel".to_string(),
        hash: git(&team.me, &["rev-parse", "rel^{commit}"]),
    }];
    let seen = ctrlgit_core::remote_tags::remote_tags_seen(me, &local);
    assert!(
        seen.on_remotes
            .get("rel")
            .is_some_and(|on| on.same_commit == vec!["origin".to_string()]),
        "the remote tag list knows 'rel' on origin: {:?}",
        seen.on_remotes
    );
}

/// `git fetch --all` leaves out the remotes with `skipFetchAll` or `skipDefaultUpdate`: their
/// tags are not read after it either, as a remote reached only through a VPN would be waited for
/// after every background fetch. A fetch of that remote alone reads them.
#[test]
fn sync_fetch__a_remote_that_fetch_all_skips_is_not_asked_for_its_tags() {
    let team = team("skip_fetch_all");
    let me = team.me.to_str().unwrap();
    git(&team.origin, &["tag", "v1", "main"]);
    let origin = team.origin.to_str().unwrap();
    for name in ["away", "old.way", "kept"] {
        git(&team.me, &["remote", "add", name, origin]);
    }
    git(&team.me, &["config", "remote.away.skipFetchAll", "true"]);
    git(
        &team.me,
        &["config", "remote.old.way.skipDefaultUpdate", "yes"],
    );
    // The last of the two in the file counts, as git reads both into one.
    git(&team.me, &["config", "remote.kept.skipFetchAll", "true"]);
    git(
        &team.me,
        &["config", "remote.kept.skipDefaultUpdate", "false"],
    );

    ctrlgit_core::ops::fetch(me, false).expect("fetch");
    let read = || ctrlgit_core::remote_tags::remote_tags_seen(me, &[]).read;
    assert_eq!(read(), ["kept", "origin"]);
    ctrlgit_core::ops::fetch_remote_named(me, "away", false).expect("fetch away");
    assert_eq!(read(), ["away", "kept", "origin"]);
}

/// The tags `push.followTags` sends along are recorded as the remote's with one `git rev-parse`
/// for all of them, also by *Push To…*: one process per tag was seconds on a first push of a
/// repository with many tags under an antivirus (the targeted review of 0.33, I1, its
/// counter-review).
#[test]
fn sync_push__the_tags_a_push_sends_are_recorded_with_one_git_process() {
    let team = team("follow_tags_batch");
    let me = team.me.to_str().unwrap();
    std::fs::write(team.me.join("g.txt"), "more\n").expect("write");
    git(&team.me, &["add", "g.txt"]);
    git(&team.me, &["commit", "-qm", "more"]);
    let names: Vec<String> = (1..=5).map(|i| format!("v{i}")).collect();
    for name in &names {
        git(&team.me, &["tag", "-a", name, "-m", name]);
    }
    git(&team.me, &["config", "push.followTags", "true"]);

    let canonical = std::fs::canonicalize(&team.me).expect("canonical");
    let rev_parses = || {
        ctrlgit_core::get_git_command_log()
            .into_iter()
            .filter(|entry| {
                std::fs::canonicalize(&entry.repo_path).is_ok_and(|path| path == canonical)
                    && entry.command.contains("rev-parse")
                    && entry.command.contains("refs/tags/")
            })
            .count()
    };
    let before = rev_parses();
    ctrlgit_core::ops::push_to(me, "origin", "main", false).expect("push to");
    assert_eq!(rev_parses() - before, 1, "one process for the five tags");
    assert_eq!(git(&team.origin, &["tag", "-l"]).lines().count(), 5);

    let local: Vec<ctrlgit_core::types::NamedRef> = names
        .iter()
        .map(|name| ctrlgit_core::types::NamedRef {
            name: name.clone(),
            hash: git(&team.me, &["rev-parse", &format!("{name}^{{commit}}")]),
        })
        .collect();
    let seen = ctrlgit_core::remote_tags::remote_tags_seen(me, &local);
    for name in &names {
        assert!(
            seen.on_remotes
                .get(name)
                .is_some_and(|on| on.same_commit == vec!["origin".to_string()]),
            "{name} is on origin: {:?}",
            seen.on_remotes
        );
    }
}

#[test]
fn sync_push_refused__a_rewritten_latin1_commit_is_named_as_git_names_it() {
    // The toolbar's *Force Push ↑N* names the commits only the remote has as the refused push
    // names them: one in ISO-8859-1 converted here, one in ISO-8859-2 given by git, never with
    // U+FFFD where git shows the text.
    let team = team("rewritten_latin1");
    let base = git(&team.me, &["rev-parse", "HEAD"]);
    let author = b"Jos\xe9 M\xfcller <team@example.invalid>";
    let latin1 = common::encoded_commit(
        &team.me,
        base.trim(),
        2_000_000_000,
        author,
        b"encoding ISO-8859-1\n",
        common::LATIN1_MESSAGE,
    );
    let latin2 = common::encoded_commit(
        &team.me,
        &latin1,
        2_000_000_060,
        author,
        b"encoding ISO-8859-2\n",
        b"Caf\xe8 in ISO-8859-2\n",
    );
    git(&team.me, &["reset", "-q", "--hard", &latin2]);
    git(&team.me, &["push", "-q"]);
    git(&team.me, &["reset", "-q", "--soft", "HEAD~2"]);
    git(
        &team.me,
        &["commit", "-q", "--allow-empty", "-m", "squashed"],
    );

    let found = rewritten_here(&team).expect("rewritten here");
    assert_eq!(found, refusal(&team), "what explain_push_refusal says");
    let named: Vec<(&str, &str)> = found
        .remote_only
        .iter()
        .map(|c| (c.summary.as_str(), c.author.as_str()))
        .collect();
    assert_eq!(
        named,
        [
            ("Cafč in ISO-8859-2", "José Müller"),
            ("Cafè crème \u{80}\u{92}\u{9f} fin\u{a0}", "José Müller"),
        ]
    );
}
