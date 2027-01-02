//! Branches and their upstream: set and unset without a push (`git branch --set-upstream-to`,
//! `--unset-upstream`), the clean-up of merged and gone branches, a branch merged or
//! fast-forwarded to with a tag of its name beside it, a remote branch checked out or reset
//! to with a local branch of its name beside it, and a branch or tag deleted on the remote with
//! the other of its name there.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{
    branch_cleanup, checkout, commits_of_a_branch, delete_branches, delete_remote_branch,
    delete_remote_tag, fast_forward, fast_forward_branch, local_name_of_remote_branch, merge,
    remove_worktree_and_branch, reset_branch_to_remote, set_upstream, unset_upstream,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A temporary folder holding a bare `origin.git` and `me`, a clone of it with `main` pushed.
struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_branch_{name}_{}_{nanos}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        let area = Self(path);
        git(
            &area.0,
            &["init", "--bare", "-q", "-b", "main", "origin.git"],
        );
        git(&area.0, &["clone", "-q", "origin.git", "me"]);
        let me = area.me();
        git(&me, &["config", "user.name", "CtrlGit"]);
        git(&me, &["config", "user.email", "ctrlgit@example.invalid"]);
        git(&me, &["config", "commit.gpgsign", "false"]);
        git(&me, &["config", "core.autocrlf", "false"]);
        area.commit("a.txt", "base");
        git(&me, &["push", "-q", "-u", "origin", "main"]);
        area
    }

    fn me(&self) -> PathBuf {
        self.0.join("me")
    }

    fn origin(&self) -> PathBuf {
        self.0.join("origin.git")
    }

    fn root(&self) -> String {
        self.me().to_str().unwrap().to_string()
    }

    fn commit(&self, file: &str, message: &str) -> String {
        fs::write(self.me().join(file), format!("{message}\n")).unwrap();
        git(&self.me(), &["add", "-A"]);
        git(&self.me(), &["commit", "-q", "-m", message]);
        git(&self.me(), &["rev-parse", "HEAD"]).trim().to_string()
    }

    /// The upstream of `branch`, as `git rev-parse --abbrev-ref <branch>@{upstream}` names it.
    fn upstream_of(&self, branch: &str) -> Option<String> {
        git_ok(
            &self.me(),
            &[
                "rev-parse",
                "--abbrev-ref",
                &format!("{branch}@{{upstream}}"),
            ],
        )
        .map(|name| name.trim().to_string())
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git_ok(dir: &Path, args: &[&str]) -> Option<String> {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

#[test]
fn the_upstream_is_set_and_unset_without_pushing_anything() {
    let area = Area::new("upstream");
    let me = area.me();
    git(&me, &["checkout", "-q", "-b", "topic"]);
    area.commit("t.txt", "topic work");
    // On the remote without being tracked: pushed with no -u.
    git(&me, &["push", "-q", "origin", "topic"]);
    let topic_tip = area.commit("t2.txt", "not pushed yet");
    let origin_before = git(&area.origin(), &["for-each-ref"]);
    assert_eq!(area.upstream_of("topic"), None);

    set_upstream(&area.root(), "topic", "origin/topic").expect("set upstream");
    assert_eq!(area.upstream_of("topic").as_deref(), Some("origin/topic"));
    assert_eq!(
        git(&area.origin(), &["for-each-ref"]),
        origin_before,
        "nothing pushed"
    );
    assert_eq!(git(&me, &["rev-parse", "topic"]).trim(), topic_tip);
    assert!(
        git(&me, &["status", "-sb"]).contains("[ahead 1]"),
        "git counts against the new upstream"
    );

    // Changed to another remote branch: one with a name of its own.
    set_upstream(&area.root(), "topic", "origin/main").expect("change upstream");
    assert_eq!(area.upstream_of("topic").as_deref(), Some("origin/main"));

    // A branch not checked out has its upstream set too.
    git(&me, &["checkout", "-q", "main"]);
    unset_upstream(&area.root(), "topic").expect("unset upstream");
    assert_eq!(area.upstream_of("topic"), None);
    assert_eq!(
        git_ok(&me, &["config", "--get", "branch.topic.merge"]),
        None,
        "its configuration is gone"
    );
    assert_eq!(git(&me, &["rev-parse", "topic"]).trim(), topic_tip);
    assert_eq!(
        area.upstream_of("main").as_deref(),
        Some("origin/main"),
        "the other branches keep theirs"
    );
    assert_eq!(git(&area.origin(), &["for-each-ref"]), origin_before);
}

#[test]
fn an_upstream_git_refuses_changes_nothing() {
    let area = Area::new("refused");
    let me = area.me();
    git(&me, &["branch", "topic"]);

    let missing = set_upstream(&area.root(), "topic", "origin/nowhere").unwrap_err();
    assert!(
        missing.to_string().contains("origin/nowhere"),
        "git says which: {missing}"
    );
    assert!(
        unset_upstream(&area.root(), "topic").is_err(),
        "none to unset"
    );
    assert!(set_upstream(&area.root(), "-D", "origin/main").is_err());
    assert!(set_upstream(&area.root(), "topic", "--unset-upstream").is_err());
    assert!(unset_upstream(&area.root(), "--all").is_err());
    assert_eq!(area.upstream_of("topic"), None);
    assert_eq!(area.upstream_of("main").as_deref(), Some("origin/main"));
}
#[test]
fn the_clean_up_lists_merged_and_gone_branches_and_keeps_the_rest() {
    let area = Area::new("cleanup");
    let me = area.me();
    // merged: its commit is in main.
    git(&me, &["checkout", "-q", "-b", "merged"]);
    area.commit("m.txt", "merged work");
    git(&me, &["checkout", "-q", "main"]);
    git(&me, &["merge", "-q", "--ff-only", "merged"]);
    // squashed: pushed, then its remote branch deleted as after a squash merge on the server.
    git(&me, &["checkout", "-q", "-b", "squashed"]);
    area.commit("s.txt", "squashed work");
    git(&me, &["push", "-q", "-u", "origin", "squashed"]);
    git(&me, &["checkout", "-q", "main"]);
    git(&area.origin(), &["branch", "-D", "squashed"]);
    git(&me, &["fetch", "-q", "--prune"]);
    // unmerged: work of its own, kept out of the list.
    git(&me, &["checkout", "-q", "-b", "unmerged"]);
    area.commit("u.txt", "unmerged work");
    git(&me, &["checkout", "-q", "main"]);
    // elsewhere: merged, but checked out in another worktree.
    git(&me, &["branch", "elsewhere"]);
    let other = area.0.join("other-worktree");
    git(
        &me,
        &[
            "worktree",
            "add",
            "-q",
            other.to_str().unwrap(),
            "elsewhere",
        ],
    );
    // develop: merged, a main line name.
    git(&me, &["branch", "develop"]);
    git(&me, &["push", "-q", "origin", "main"]);

    let cleanup = branch_cleanup(&area.root()).expect("read the clean-up");
    assert_eq!(cleanup.head.as_deref(), Some("main"));
    let listed: Vec<(&str, bool, bool, bool)> = cleanup
        .branches
        .iter()
        .map(|b| (b.name.as_str(), b.merged, b.gone, b.main_line))
        .collect();
    assert_eq!(
        listed,
        [
            ("develop", true, false, true),
            ("merged", true, false, false),
            ("squashed", false, true, false),
        ],
        "never main, checked out, nor unmerged"
    );
    assert_eq!(cleanup.in_other_worktrees, ["elsewhere"]);

    // -d deletes the merged ones and keeps the one with commits of its own, saying why.
    let names: Vec<String> = ["merged", "squashed"].map(String::from).to_vec();
    let done = delete_branches(&area.root(), &names, false).expect("delete");
    assert_eq!(done.deleted, ["merged"]);
    assert_eq!(done.kept.len(), 1);
    assert_eq!(done.kept[0].0, "squashed");
    assert!(
        done.kept[0].1.contains("not fully merged"),
        "{:?}",
        done.kept
    );
    assert!(git_ok(&me, &["rev-parse", "--verify", "refs/heads/squashed"]).is_some());

    // -D only when asked; never a branch checked out somewhere.
    let names: Vec<String> = ["squashed", "elsewhere", "main"].map(String::from).to_vec();
    let done = delete_branches(&area.root(), &names, true).expect("force delete");
    assert_eq!(done.deleted, ["squashed"]);
    assert_eq!(
        done.kept
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["elsewhere", "main"]
    );
    assert!(git_ok(&me, &["rev-parse", "--verify", "refs/heads/main"]).is_some());
    assert!(git_ok(&me, &["rev-parse", "--verify", "refs/heads/elsewhere"]).is_some());
    assert!(git_ok(&me, &["rev-parse", "--verify", "refs/heads/unmerged"]).is_some());
    assert!(delete_branches(&area.root(), &["-r".to_string()], true).is_err());
}

#[test]
fn the_main_line_is_the_one_the_remote_head_names() {
    let area = Area::new("mainline");
    let me = area.me();
    git(&me, &["branch", "stable"]);
    git(&me, &["push", "-q", "origin", "stable"]);
    git(&me, &["remote", "set-head", "origin", "stable"]);
    git(&me, &["checkout", "-q", "-b", "feature"]);
    area.commit("f.txt", "feature work");
    let cleanup = branch_cleanup(&area.root()).expect("read the clean-up");
    assert_eq!(cleanup.head.as_deref(), Some("feature"));
    let main_lines: Vec<(&str, bool)> = cleanup
        .branches
        .iter()
        .map(|b| (b.name.as_str(), b.main_line))
        .collect();
    assert_eq!(main_lines, [("main", true), ("stable", true)]);
}

/// A branch merged into HEAD but ahead of its own remote branch is one `git branch -d` refuses
/// (it checks the upstream): not offered as merged; and git's two-line refusal is said whole
/// (review 2026-11-16, B28).
#[test]
fn a_branch_ahead_of_its_remote_branch_is_not_offered_as_merged() {
    let area = Area::new("cleanup_ahead");
    let me = area.me();
    git(&me, &["checkout", "-q", "-b", "ahead"]);
    area.commit("a.txt", "pushed work");
    git(&me, &["push", "-q", "-u", "origin", "ahead"]);
    area.commit("b.txt", "work not pushed");
    git(&me, &["checkout", "-q", "main"]);
    git(&me, &["merge", "-q", "--ff-only", "ahead"]);

    let cleanup = branch_cleanup(&area.root()).expect("read the clean-up");
    assert!(
        !cleanup
            .branches
            .iter()
            .any(|b| b.name == "ahead" && b.merged),
        "{:?}",
        cleanup.branches
    );
    let done = delete_branches(&area.root(), &["ahead".to_string()], false).unwrap();
    let (_, reason) = &done.kept[0];
    // git words it by version ("is not fully merged", or a warning "not yet merged to" that goes
    // on on a second line naming the remote branch): either way the reason says it.
    assert!(
        reason.contains("merged") && !reason.ends_with(" to"),
        "{reason}"
    );
}

/// A branch not checked out, fast-forwarded with `submodule.recurse` set and a submodule whose
/// remote is gone: the local fetch that moves it goes into no submodule (no network for a local
/// action, and no failure once the branch has moved).
#[test]
fn branch_fast_forward__does_not_fetch_submodules() {
    let area = Area::new("ff_submodule");
    let me = area.me();
    let root = area.root();
    let sub = area.0.join("sub");
    git(&area.0, &["init", "-q", "-b", "main", "sub"]);
    fs::write(sub.join("s.txt"), "s\n").unwrap();
    git(&sub, &["add", "s.txt"]);
    git(
        &sub,
        &[
            "-c",
            "user.name=CtrlGit",
            "-c",
            "user.email=ctrlgit@example.invalid",
            "commit",
            "-q",
            "-m",
            "sub",
        ],
    );
    let base = git(&me, &["rev-parse", "HEAD"]).trim().to_string();
    git(
        &me,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
            sub.to_str().unwrap(),
            "sub",
        ],
    );
    git(&me, &["commit", "-q", "-m", "add sub"]);
    let tip = git(&me, &["rev-parse", "HEAD"]).trim().to_string();
    git(
        &me.join("sub"),
        &["remote", "set-url", "origin", "/nonexistent/sub.git"],
    );
    git(&me, &["config", "submodule.recurse", "true"]);
    git(&me, &["branch", "behind", &base]);

    let result = fast_forward_branch(&root, "behind", "main");

    assert!(result.is_ok(), "{result:?}");
    assert_eq!(
        git(&me, &["rev-parse", "refs/heads/behind"]).trim(),
        tip,
        "the branch moved"
    );
}

/// The menus name branches: `git merge feature` and `git merge --ff-only feature` take a tag
/// `feature` first ("refname 'feature' is ambiguous") and said "Already up to date" with the tag
/// on an old commit. Merge, the fast-forward of the branch checked out and of another one, to a
/// local branch and to a remote one, all take the branch.
#[test]
fn merge_and_fast_forward_take_the_branch_not_a_tag_of_its_name() {
    let area = Area::new("tag_beside");
    let me = area.me();
    let root = area.root();
    let rev = |name: &str| git(&me, &["rev-parse", name]).trim().to_string();
    let base = rev("HEAD");
    git(&me, &["switch", "-q", "-c", "feature"]);
    let tip = area.commit("f.txt", "feature");
    git(&me, &["push", "-q", "origin", "feature"]);
    git(&me, &["switch", "-q", "main"]);
    git(&me, &["tag", "feature", &base]);
    git(&me, &["tag", "origin/feature", &base]);

    fast_forward(&root, "feature").expect("fast-forward main to feature");
    assert_eq!(rev("refs/heads/main"), tip);
    git(&me, &["reset", "-q", "--hard", &base]);
    fast_forward(&root, "origin/feature").expect("fast-forward main to origin/feature");
    assert_eq!(rev("refs/heads/main"), tip);
    git(&me, &["reset", "-q", "--hard", &base]);

    // A branch not checked out, moved with a fetch from the repository itself.
    git(&me, &["branch", "other", &base]);
    fast_forward_branch(&root, "other", "feature").expect("fast-forward other to feature");
    assert_eq!(rev("refs/heads/other"), tip);
    git(&me, &["branch", "-f", "other", &base]);
    fast_forward_branch(&root, "other", "origin/feature").expect("to the remote branch");
    assert_eq!(rev("refs/heads/other"), tip);
    // The checked-out branch named to it goes through `merge --ff-only`.
    fast_forward_branch(&root, "main", "feature").expect("fast-forward main through it");
    assert_eq!(rev("refs/heads/main"), tip);
    git(&me, &["reset", "-q", "--hard", &base]);

    area.commit("m.txt", "main moves on");
    merge(&root, "feature").expect("merge feature into main");
    assert_eq!(rev("HEAD^2"), tip, "the branch was merged, not the tag");
    git(&me, &["reset", "-q", "--hard", "HEAD^"]);
    merge(&root, "origin/feature").expect("merge origin/feature into main");
    assert_eq!(rev("HEAD^2"), tip);
    git(&me, &["reset", "-q", "--hard", "HEAD^"]);

    // A tag named in full, chosen on purpose, is still the tag: main already has it.
    let main = rev("HEAD");
    merge(&root, "refs/tags/feature").expect("the tag is merged");
    assert_eq!(rev("HEAD"), main, "already up to date");

    // With no tag beside it the branch is named to git as the user named it, so the merge
    // message reads as `git merge feature` writes it.
    git(&me, &["tag", "-d", "feature"]);
    merge(&root, "feature").expect("merge feature");
    assert_eq!(
        git(&me, &["log", "-1", "--format=%s"]).trim(),
        "Merge branch 'feature'"
    );
}

/// Checking out a remote branch whose local branch is behind it fast-forwards that branch, also
/// with a tag of its name beside it: the counts read `feature...origin/feature` with the tag in
/// place of the branch, said "Checked out 'feature'" and left it behind.
#[test]
fn checking_out_a_remote_branch_reads_the_local_branch_not_a_tag_of_its_name() {
    let area = Area::new("checkout_tag_beside");
    let me = area.me();
    let root = area.root();
    let rev = |name: &str| git(&me, &["rev-parse", name]).trim().to_string();
    git(&me, &["switch", "-q", "-c", "feature"]);
    let first = area.commit("f.txt", "feature one");
    let tip = area.commit("g.txt", "feature two");
    git(&me, &["push", "-q", "-u", "origin", "feature"]);
    git(&me, &["reset", "-q", "--hard", &first]);
    git(&me, &["switch", "-q", "main"]);
    git(&me, &["tag", "feature", &tip]);

    let said = checkout(&root, "origin/feature").expect("check out origin/feature");
    assert_eq!(
        said,
        "Checked out 'feature' and fast-forwarded it to 'origin/feature'"
    );
    assert_eq!(rev("refs/heads/feature"), tip);
    assert_eq!(git(&me, &["branch", "--show-current"]).trim(), "feature");
}

/// A local branch `origin/feature` beside the remote branch `origin/feature` (`git branch
/// origin/feature`): git takes the local one for `origin/feature` ("refname 'origin/feature' is
/// ambiguous") and `git checkout -b feature --track origin/feature` fails. The menus name the
/// remote branch in full then, `refs/remotes/origin/feature`, and checking it out creates or
/// fast-forwards `feature` from the remote branch; before, it detached HEAD at it, and the
/// counts and the fast-forward read the local branch.
#[test]
fn checking_out_a_remote_branch_named_in_full_takes_it_not_a_local_branch_of_its_name() {
    let area = Area::new("checkout_local_named_like_remote");
    let me = area.me();
    let root = area.root();
    let rev = |name: &str| git(&me, &["rev-parse", name]).trim().to_string();
    git(&me, &["switch", "-q", "-c", "feature"]);
    let first = area.commit("f.txt", "feature one");
    let tip = area.commit("g.txt", "feature two");
    git(&me, &["push", "-q", "-u", "origin", "feature"]);
    git(&me, &["switch", "-q", "main"]);
    git(&me, &["branch", "-q", "-D", "feature"]);
    git(&me, &["branch", "origin/feature", "main"]);
    assert_eq!(
        local_name_of_remote_branch("refs/remotes/origin/feature"),
        "feature"
    );

    let said = checkout(&root, "refs/remotes/origin/feature").expect("check out the remote");
    assert_eq!(said, "Checked out 'feature' tracking 'origin/feature'");
    assert_eq!(git(&me, &["branch", "--show-current"]).trim(), "feature");
    assert_eq!(rev("refs/heads/feature"), tip);
    assert_eq!(
        git(
            &me,
            &["rev-parse", "--symbolic-full-name", "feature@{upstream}"]
        )
        .trim(),
        "refs/remotes/origin/feature"
    );

    // `feature` behind the remote branch: fast-forwarded to it, not to the local branch.
    git(&me, &["switch", "-q", "main"]);
    git(&me, &["branch", "-f", "feature", &first]);
    let said = checkout(&root, "refs/remotes/origin/feature").expect("check out again");
    assert_eq!(
        said,
        "Checked out 'feature' and fast-forwarded it to 'origin/feature'"
    );
    assert_eq!(rev("refs/heads/feature"), tip);

    // The short name is the local branch, as for git.
    let said = checkout(&root, "origin/feature").expect("check out the local branch");
    assert_eq!(said, "Checked out 'origin/feature'");
    assert_eq!(
        git(&me, &["branch", "--show-current"]).trim(),
        "origin/feature"
    );
}

/// *Reset Local to Here* on remote branch `origin/feature` with a local branch `origin/feature`
/// beside it: `feature` goes to the remote branch, not to the local branch, which `git reset
/// --keep origin/feature` would take. *Set Upstream…* to it too.
#[test]
fn resetting_a_branch_to_its_remote_branch_takes_it_not_a_local_branch_of_its_name() {
    let area = Area::new("reset_local_named_like_remote");
    let me = area.me();
    let root = area.root();
    let rev = |name: &str| git(&me, &["rev-parse", name]).trim().to_string();
    let main = rev("main");
    git(&me, &["switch", "-q", "-c", "feature"]);
    let first = area.commit("f.txt", "feature one");
    let tip = area.commit("g.txt", "feature two");
    git(&me, &["push", "-q", "-u", "origin", "feature"]);
    git(&me, &["reset", "-q", "--hard", &first]);
    area.commit("h.txt", "only here");
    git(&me, &["switch", "-q", "main"]);
    git(&me, &["branch", "origin/feature", &main]);

    let said = reset_branch_to_remote(&root, "origin/feature").expect("reset feature");
    assert_eq!(
        said,
        "Reset 'feature' to 'origin/feature', dropping 1 commit(s) only 'feature' had (Undo brings them back)"
    );
    assert_eq!(rev("refs/heads/feature"), tip);
    assert_eq!(rev("refs/heads/origin/feature"), main);

    // *Set Upstream…* of another branch to the remote branch: git refused the short name.
    git(&me, &["branch", "other", &main]);
    set_upstream(&root, "other", "origin/feature").expect("set the upstream");
    assert_eq!(
        area.upstream_of("other").as_deref(),
        Some("remotes/origin/feature")
    );

    // Named in full, the same; with no `feature`, it is checked out from the remote branch.
    git(&me, &["switch", "-q", "main"]);
    git(&me, &["branch", "-q", "-D", "feature"]);
    let said =
        reset_branch_to_remote(&root, "refs/remotes/origin/feature").expect("check out feature");
    assert_eq!(said, "Checked out 'feature' tracking 'origin/feature'");
    assert_eq!(rev("refs/heads/feature"), tip);
}

/// The refs the remote `origin.git` of `area` has.
fn remote_refs(area: &Area) -> Vec<String> {
    git(&area.origin(), &["for-each-ref", "--format=%(refname)"])
        .lines()
        .map(str::to_string)
        .collect()
}

/// Release review of 2026-12-06, I3: *Delete branch 'origin/b' on its remote* ran `git push
/// origin --delete b`. With the branch gone from the remote (a colleague deleted it; `origin/b`
/// still listed here) git took `b` for the remote's tag `b` and deleted the tag, and the status
/// bar said the branch was deleted. The push names `refs/heads/b`: the tag stays, and git only
/// forgets `origin/b` here. The other deletions that push (a tag, the branch of a worktree
/// removed with it) name theirs in full too: a branch of the tag's name, a tag of the branch's,
/// stay. Through a `file://` remote, as git pushes to a server.
#[test]
fn deleting_a_remote_branch_or_tag_never_deletes_the_other_of_its_name() {
    let area = Area::new("delete_remote_named_like_tag");
    let me = area.me();
    let root = area.root();
    let url = format!(
        "file:///{}",
        area.origin()
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches('/')
    );
    git(&me, &["remote", "set-url", "origin", &url]);
    git(&me, &["tag", "b"]);
    git(&me, &["switch", "-q", "-c", "b"]);
    area.commit("b.txt", "on b");
    git(
        &me,
        &["push", "-q", "--set-upstream", "origin", "refs/heads/b"],
    );
    git(&me, &["push", "-q", "origin", "refs/tags/b"]);
    git(&me, &["switch", "-q", "main"]);
    git(&area.origin(), &["update-ref", "-d", "refs/heads/b"]);
    assert!(remote_refs(&area).contains(&"refs/tags/b".to_string()));

    delete_remote_branch(&root, "origin/b").expect("delete origin/b");
    let there = remote_refs(&area);
    assert!(there.contains(&"refs/tags/b".to_string()), "{there:?}");
    assert!(!there.contains(&"refs/heads/b".to_string()), "{there:?}");
    assert!(
        git_ok(
            &me,
            &["rev-parse", "--verify", "-q", "refs/remotes/origin/b"]
        )
        .is_none(),
        "origin/b forgotten here"
    );

    // Branch and tag both on the remote: only the branch goes, named in full or not.
    git(&me, &["push", "-q", "origin", "refs/heads/b"]);
    delete_remote_branch(&root, "refs/remotes/origin/b").expect("delete the branch");
    let there = remote_refs(&area);
    assert!(there.contains(&"refs/tags/b".to_string()), "{there:?}");
    assert!(!there.contains(&"refs/heads/b".to_string()), "{there:?}");

    // A tag deleted on the remote, a branch of its name there: the branch stays.
    git(&me, &["push", "-q", "origin", "refs/heads/b"]);
    delete_remote_tag(&root, "origin", "b").expect("delete the tag");
    let there = remote_refs(&area);
    assert!(there.contains(&"refs/heads/b".to_string()), "{there:?}");
    assert!(!there.contains(&"refs/tags/b".to_string()), "{there:?}");

    // A worktree removed with its branch and that branch on the remote, a tag of its name
    // there: the tag stays.
    let wt = area.0.join("wt");
    git(
        &me,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "w",
            wt.to_str().unwrap(),
            "main",
        ],
    );
    git(
        &me,
        &["push", "-q", "--set-upstream", "origin", "refs/heads/w"],
    );
    git(&me, &["tag", "w"]);
    git(&me, &["push", "-q", "origin", "refs/tags/w"]);
    git(&me, &["fetch", "-q", "origin"]);
    remove_worktree_and_branch(
        &root,
        wt.to_str().unwrap(),
        false,
        Some("w"),
        Some(("origin", "w")),
        None,
    )
    .expect("remove the worktree, its branch and the remote branch");
    let there = remote_refs(&area);
    assert!(there.contains(&"refs/tags/w".to_string()), "{there:?}");
    assert!(!there.contains(&"refs/heads/w".to_string()), "{there:?}");
}

/// An area where branch `b` is a commit ahead of `main` and a tag `b` stands on `main`: git
/// takes the tag for `b` everywhere but `git checkout b` and `git worktree add <path> b`. Returns
/// the branch's commit and the tag's.
fn branch_beside_a_tag_of_its_name(area: &Area) -> (String, String) {
    let me = area.me();
    git(&me, &["tag", "b"]);
    git(&me, &["switch", "-q", "-c", "b"]);
    let on_b = area.commit("b.txt", "on b");
    git(&me, &["switch", "-q", "main"]);
    let tagged = git(&me, &["rev-parse", "main"]).trim().to_string();
    (on_b, tagged)
}

fn commit_of(dir: &Path, rev: &str) -> String {
    git(dir, &["rev-parse", &format!("{rev}^{{commit}}")])
        .trim()
        .to_string()
}

#[test]
fn branch_create__a_branch_beside_a_tag_or_the_stash_of_its_name_starts_at_the_branch() {
    let area = Area::new("create_at_named_like_tag");
    let (me, root) = (area.me(), area.root());
    let (on_b, tagged) = branch_beside_a_tag_of_its_name(&area);

    ctrlgit_core::ops::create_branch(&root, "from-b", "b", false).expect("create from b");
    assert_eq!(commit_of(&me, "refs/heads/from-b"), on_b);
    // The tag's menu names the tag in full beside the branch.
    ctrlgit_core::ops::create_branch(&root, "from-tag", "refs/tags/b", false)
        .expect("create from the tag");
    assert_eq!(commit_of(&me, "refs/heads/from-tag"), tagged);

    // `refs/stash` comes before every branch and tag named `stash`.
    git(&me, &["branch", "stash", "refs/heads/b"]);
    fs::write(me.join("a.txt"), "changed\n").unwrap();
    git(&me, &["stash", "-q"]);
    ctrlgit_core::ops::create_branch(&root, "from-stash", "stash", true)
        .expect("create from the branch stash and check it out");
    assert_eq!(commit_of(&me, "HEAD"), on_b);
}

#[test]
fn tag_create__a_branch_beside_a_tag_of_its_name_tags_the_branch() {
    let area = Area::new("tag_at_named_like_tag");
    let (me, root) = (area.me(), area.root());
    let (on_b, _) = branch_beside_a_tag_of_its_name(&area);
    ctrlgit_core::ops::create_tag(&root, "v-b", "b", None, false).expect("tag b");
    assert_eq!(commit_of(&me, "refs/tags/v-b"), on_b);
}

#[test]
fn patch_export_archive__a_branch_beside_a_tag_of_its_name_archives_the_branch() {
    let area = Area::new("archive_named_like_tag");
    let root = area.root();
    branch_beside_a_tag_of_its_name(&area);
    let written =
        ctrlgit_core::ops::export_archive(&root, "b", Path::new("b.tar"), None).expect("archive b");
    let archived = fs::read(&written).unwrap();
    assert!(
        archived.windows(5).any(|w| w == b"b.txt"),
        "the branch's file is in the archive"
    );
}

#[test]
fn changes_restore_file__take_file_from_a_branch_beside_a_tag_of_its_name_takes_the_branchs() {
    let area = Area::new("take_file_named_like_tag");
    let (me, root) = (area.me(), area.root());
    branch_beside_a_tag_of_its_name(&area);
    ctrlgit_core::ops::restore_file_from(&root, "b", "b.txt", false)
        .expect("the branch has the file the tag lacks");
    assert_eq!(fs::read_to_string(me.join("b.txt")).unwrap(), "on b\n");
}

#[test]
fn compare_range_diff__a_branch_beside_a_tag_of_its_name_is_the_branch() {
    let area = Area::new("range_diff_named_like_tag");
    let (me, root) = (area.me(), area.root());
    branch_beside_a_tag_of_its_name(&area);
    git(&me, &["switch", "-q", "b"]);
    git(&me, &["commit", "-q", "--amend", "-m", "on b, reworded"]);
    git(&me, &["switch", "-q", "main"]);
    let pairs = ctrlgit_core::ops::range_diff(&root, Some("main"), "b@{1}", "b")
        .expect("range-diff of b with its previous version");
    assert_eq!(pairs.len(), 1, "{pairs:?}");
    assert_eq!(pairs[0].kind, ctrlgit_core::ops::RangeDiffKind::Changed);
}

#[test]
fn tag_checkout__a_tag_beside_a_branch_or_the_stash_of_its_name_detaches_at_the_tag() {
    let area = Area::new("checkout_tag_named_like_branch");
    let (me, root) = (area.me(), area.root());
    let (_, tagged) = branch_beside_a_tag_of_its_name(&area);
    checkout(&root, "refs/tags/b").expect("check out the tag");
    assert_eq!(commit_of(&me, "HEAD"), tagged);
    assert!(
        git_ok(&me, &["symbolic-ref", "-q", "HEAD"]).is_none(),
        "detached"
    );

    git(&me, &["switch", "-q", "main"]);
    git(&me, &["tag", "stash", "refs/heads/b"]);
    fs::write(me.join("a.txt"), "changed\n").unwrap();
    git(&me, &["stash", "-q"]);
    checkout(&root, "stash").expect("check out the tag stash");
    assert_eq!(commit_of(&me, "HEAD"), commit_of(&me, "refs/tags/stash"));
}

#[test]
fn worktree_add__a_tag_or_a_new_branch_beside_a_name_of_the_other_kind_starts_where_meant() {
    let area = Area::new("worktree_named_like_tag");
    let (me, root) = (area.me(), area.root());
    let (on_b, tagged) = branch_beside_a_tag_of_its_name(&area);
    let folder = |name: &str| area.0.join(name).to_str().unwrap().to_string();

    ctrlgit_core::ops::worktree_add(&root, &folder("tag"), "refs/tags/b", None)
        .expect("the tag, detached");
    assert_eq!(commit_of(Path::new(&folder("tag")), "HEAD"), tagged);
    ctrlgit_core::ops::worktree_add(&root, &folder("new"), "b", Some("from-b"))
        .expect("a new branch from b, which git refuses as ambiguous");
    assert_eq!(commit_of(&me, "refs/heads/from-b"), on_b);
    ctrlgit_core::ops::worktree_add(&root, &folder("branch"), "b", None)
        .expect("the branch itself");
    assert_eq!(
        git(Path::new(&folder("branch")), &["symbolic-ref", "HEAD"]).trim(),
        "refs/heads/b"
    );
}

/// A revision with `@{…}` is passed as it is: `b@{u}` is the upstream of the branch, `stash@{0}`
/// the stash, whatever a tag or branch of the name (git reads `b@{1}` through the ref with a
/// reflog). Naming the part before `@{` in full broke them: `refs/heads/stash@{0}` is the tip of a
/// branch `stash` (counter-review of phase 2b).
#[test]
#[allow(non_snake_case)]
fn branch_create__a_revision_with_a_reflog_or_upstream_suffix_is_passed_as_it_is() {
    let area = Area::new("at_suffix");
    let (me, root) = (area.me(), area.root());
    branch_beside_a_tag_of_its_name(&area);
    for rev in ["b@{u}", "b@{1}", "stash@{0}", "b@{push}"] {
        assert_eq!(ctrlgit_core::ops::named_revision(&root, rev), rev);
    }
    git(&me, &["branch", "stash"]);
    std::fs::write(me.join("b.txt"), "stashed\n").unwrap();
    git(&me, &["stash", "push", "-q", "--include-untracked"]);
    let stashed = commit_of(&me, "refs/stash");
    ctrlgit_core::ops::create_branch(&root, "from-stash", "stash@{0}", false)
        .expect("create from the stash");
    assert_eq!(commit_of(&me, "refs/heads/from-stash"), stashed);
}

/// What a forced deletion would leave with no name: the commits no other branch, tag or remote
/// branch has; with none, what has them.
#[test]
fn branch_delete__the_commits_nothing_else_names_are_counted() {
    let area = Area::new("commits_alone");
    let (me, root) = (area.me(), area.root());
    git(&me, &["checkout", "-q", "-b", "feature/a"]);
    area.commit("one.txt", "one");
    let tip = area.commit("two.txt", "two");
    // With a name like it beside: only the branch itself is left out.
    git(&me, &["branch", "a", "main"]);
    git(&me, &["checkout", "-q", "main"]);
    let read = || commits_of_a_branch(&root, "feature/a").expect("read");
    assert_eq!(
        (read().tip, read().alone, read().also_in),
        (tip.clone(), 2, None)
    );

    git(&me, &["tag", "half", "feature/a~1"]);
    assert_eq!((read().alone, read().also_in), (1, None));
    // A tag with them all is not looked for (review of the 0.34, minor 33): "other branches or
    // tags".
    git(&me, &["tag", "whole", "feature/a"]);
    ctrlgit_core::clear_git_command_log();
    assert_eq!((read().alone, read().also_in), (0, None));
    assert!(
        ctrlgit_core::get_git_command_log()
            .iter()
            .filter(|entry| entry.repo_path == root && entry.command.contains("--contains"))
            .all(|entry| !entry.command.contains("refs/tags/")),
        "the tags are not asked"
    );
    git(&me, &["tag", "-d", "whole"]);
    git(&me, &["push", "-q", "origin", "feature/a"]);
    assert_eq!(
        (read().alone, read().also_in),
        (0, Some("origin/feature/a".into()))
    );
    git(&me, &["push", "-q", "origin", ":feature/a"]);
    git(&me, &["branch", "copy", "feature/a"]);
    assert_eq!((read().alone, read().also_in), (0, Some("copy".into())));
    git(&me, &["branch", "-qD", "copy"]);
    // Another name of the same branch, which leads nowhere without it.
    git(
        &me,
        &["symbolic-ref", "refs/heads/alias", "refs/heads/feature/a"],
    );
    assert_eq!((read().alone, read().also_in), (1, None));
    git(&me, &["symbolic-ref", "-d", "refs/heads/alias"]);
    // A detached `HEAD` is no branch nor tag: it holds them until the next checkout.
    git(&me, &["checkout", "-q", "--detach", "feature/a"]);
    assert_eq!((read().alone, read().also_in), (1, None));
    // No commit at `HEAD`.
    git(&me, &["checkout", "-q", "--orphan", "fresh"]);
    assert_eq!(read().alone, 1);
}
