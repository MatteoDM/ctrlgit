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
    assert!(error.to_string().contains("never contained"), "{error}");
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
    assert!(error.to_string().contains("never contained"), "{error}");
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
    assert!(error.to_string().contains("never contained"), "{error}");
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
            .contains("no longer the branch checked out"),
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
