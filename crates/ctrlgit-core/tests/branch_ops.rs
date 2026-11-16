//! Branches and their upstream: set and unset without a push (`git branch --set-upstream-to`,
//! `--unset-upstream`), and the clean-up of merged and gone branches.

use ctrlgit_core::ops::{branch_cleanup, delete_branches, set_upstream, unset_upstream};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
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
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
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
