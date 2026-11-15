//! A rebase moves the branches stacked on the commits it replays (`--update-refs`), as
//! GitKraken and Tower do, unless `rebase.updateRefs=false`: the normal rebase and the
//! interactive one.

use ctrlgit_core::interactive_rebase::{
    PlanStep, RebaseAction, RebaseOutcome, RebaseTarget, run_interactive_rebase,
};
use ctrlgit_core::ops::{
    StackedBranches, UPDATE_REFS_GIT, get_rebase_update_refs, git_version, rebase,
    set_rebase_update_refs,
};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Repo {
    /// `main`: base, then "main moved"; `part1` (base + p1) stacked under `feature` (+ p2, f),
    /// checked out.
    fn stacked(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_stack_{name}_{}_{nanos}_{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        let repo = Self(path);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit"]);
        repo.git(&["config", "user.email", "ctrlgit@example.invalid"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.commit("base.txt", "base");
        repo.git(&["checkout", "-q", "-b", "part1"]);
        repo.commit("p1.txt", "p1");
        repo.git(&["checkout", "-q", "-b", "feature"]);
        repo.commit("p2.txt", "p2");
        repo.commit("f.txt", "f");
        repo.git(&["checkout", "-q", "main"]);
        repo.commit("main.txt", "main moved");
        repo.git(&["checkout", "-q", "feature"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    fn commit(&self, file: &str, message: &str) -> String {
        fs::write(self.0.join(file), format!("{message}\n")).unwrap();
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn subject(&self, rev: &str) -> String {
        self.git(&["log", "-1", "--format=%s", rev])
    }

    fn is_ancestor(&self, ancestor: &str, of: &str) -> bool {
        Command::new("git")
            .args(["merge-base", "--is-ancestor", ancestor, of])
            .current_dir(&self.0)
            .status()
            .unwrap()
            .success()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The tests need a git with `--update-refs`; an older one keeps the branches where they are,
/// which `an_old_git_or_the_setting_keeps_them` covers.
fn git_has_update_refs(repo: &Repo) -> bool {
    git_version(repo.root()).is_some_and(|(major, minor, _)| (major, minor) >= UPDATE_REFS_GIT)
}

#[test]
fn a_rebase_moves_the_branches_stacked_on_its_commits() {
    let repo = Repo::stacked("rebase");
    if !git_has_update_refs(&repo) {
        return;
    }
    assert_eq!(StackedBranches::read(repo.root()), StackedBranches::Move);
    let moved = rebase(repo.root(), "main", None).expect("rebase");
    assert_eq!(moved, ["part1"]);
    assert!(repo.is_ancestor("main", "part1"), "part1 moved onto main");
    assert_eq!(repo.subject("part1"), "p1");
    assert!(repo.is_ancestor("part1", "feature"), "still under feature");
    assert_eq!(
        repo.git(&["rev-parse", "feature~2"]),
        repo.git(&["rev-parse", "part1"])
    );
}

#[test]
fn an_interactive_rebase_moves_them_after_their_fixups() {
    let repo = Repo::stacked("interactive");
    if !git_has_update_refs(&repo) {
        return;
    }
    let base = repo.git(&["rev-parse", "main~1"]);
    let hash = |rev: &str| repo.git(&["rev-parse", rev]);
    let (p1, p2, f) = (hash("part1"), hash("feature~1"), hash("feature"));
    let step = |hash: &str, action: RebaseAction, message: Option<&str>| PlanStep {
        hash: hash.to_string(),
        action,
        message: message.map(str::to_string),
        exec: None,
    };
    // p1 reworded, then f fixed up into it: part1 ends on the melded commit.
    let steps = [
        step(&p1, RebaseAction::Reword, Some("p1 reworded")),
        step(&f, RebaseAction::Fixup, None),
        step(&p2, RebaseAction::Pick, None),
    ];
    let outcome = run_interactive_rebase(
        repo.root(),
        &RebaseTarget::Branch { base: Some(base) },
        &steps,
    )
    .expect("interactive rebase");
    assert_eq!(
        outcome,
        RebaseOutcome::Finished {
            moved: vec!["part1".to_string()]
        }
    );
    assert_eq!(repo.subject("part1"), "p1 reworded");
    assert_eq!(repo.git(&["rev-parse", "feature~1"]), hash("part1"));
    assert!(
        repo.git(&["ls-tree", "--name-only", "part1"])
            .contains("f.txt"),
        "the fixup is in part1"
    );
}

#[test]
fn an_old_git_or_the_setting_keeps_them() {
    let repo = Repo::stacked("setting");
    let part1 = repo.git(&["rev-parse", "part1"]);
    set_rebase_update_refs(repo.root(), false, Some(false)).expect("set rebase.updateRefs");
    assert_eq!(get_rebase_update_refs(repo.root(), false), Some(false));
    assert!(!StackedBranches::read(repo.root()).moves());
    let moved = rebase(repo.root(), "main", None).expect("rebase");
    assert!(moved.is_empty());
    assert_eq!(
        repo.git(&["rev-parse", "part1"]),
        part1,
        "left where it was"
    );
    set_rebase_update_refs(repo.root(), false, None).expect("unset rebase.updateRefs");
    assert_eq!(get_rebase_update_refs(repo.root(), false), None);
}

#[test]
fn a_branch_checked_out_in_another_worktree_stays() {
    let repo = Repo::stacked("worktree");
    if !git_has_update_refs(&repo) {
        return;
    }
    let part1 = repo.git(&["rev-parse", "part1"]);
    let other = repo.0.with_extension("part1-worktree");
    repo.git(&["worktree", "add", "-q", other.to_str().unwrap(), "part1"]);
    let base = repo.git(&["rev-parse", "main~1"]);
    // p1 reworded: every commit is rewritten.
    let steps: Vec<PlanStep> = ["part1", "feature~1", "feature"]
        .iter()
        .enumerate()
        .map(|(index, rev)| PlanStep {
            hash: repo.git(&["rev-parse", rev]),
            action: if index == 0 {
                RebaseAction::Reword
            } else {
                RebaseAction::Pick
            },
            message: (index == 0).then(|| "p1 reworded".to_string()),
            exec: None,
        })
        .collect();
    let outcome = run_interactive_rebase(
        repo.root(),
        &RebaseTarget::Branch { base: Some(base) },
        &steps,
    )
    .expect("interactive rebase");
    assert_eq!(outcome, RebaseOutcome::Finished { moved: Vec::new() });
    assert_eq!(repo.git(&["rev-parse", "part1"]), part1);
    assert_eq!(repo.subject("feature~2"), "p1 reworded");
    let _ = fs::remove_dir_all(&other);
}
