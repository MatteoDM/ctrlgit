//! *Interactive Rebase 'a' onto 'b'*: `git rebase -i b` with `a` checked out, its todo written by
//! CtrlGit's editor. The plan lists what git's todo lists (the commits `b` lacks, those whose
//! change `b` already has left out), and the run replays them onto the commit `b` pointed at when
//! the plan was read, refusing what git would refuse or what no longer fits the plan.

mod common;

use ctrlgit_core::interactive_rebase::{
    OntoPlan, PlanStep, RebaseAction, RebaseOutcome, RebaseTarget, onto_plan_out_of_date,
    onto_rebase_plan, run_interactive_rebase,
};
use ctrlgit_core::ops::{abort_operation, continue_operation};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A folder holding the test's repository (`repo`) and whatever else it needs beside it.
struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Area {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let folder = std::env::temp_dir().join(format!(
            "ctrlgit_rebase_onto_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(folder.join("repo")).expect("create the test folder");
        let area = Self(folder);
        area.git(&["init", "-q", "-b", "main"]);
        area.git(&["config", "user.name", "CtrlGit Test"]);
        area.git(&["config", "user.email", "ctrlgit-test@example.invalid"]);
        area.git(&["config", "core.autocrlf", "false"]);
        area.git(&["config", "commit.gpgsign", "false"]);
        area
    }

    fn repo(&self) -> PathBuf {
        self.0.join("repo")
    }

    fn root(&self) -> String {
        self.repo().to_string_lossy().into_owned()
    }

    fn git(&self, args: &[&str]) -> String {
        let out = common::git()
            .args(args)
            .current_dir(self.repo())
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.repo().join(path), text).expect("write a file");
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.repo().join(path)).unwrap_or_default()
    }

    fn commit(&self, path: &str, text: &str, message: &str) -> String {
        self.write(path, text);
        self.git(&["add", "--", path]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn subjects(&self, range: &str) -> Vec<String> {
        self.git(&["log", "--reverse", "--format=%s", range])
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn operation(&self) -> Option<String> {
        ctrlgit_core::git::gitdir::detect_operation(&self.repo())
    }

    /// `main`: base, then `m1` and the change `f2` makes, made there too. `feature`, from base:
    /// `f1`, `f2`, `f3`. Checked out: `main`.
    fn diverged() -> Self {
        let area = Self::new();
        area.commit("base.txt", "base\n", "base");
        area.git(&["switch", "-q", "-c", "feature"]);
        area.commit("f1.txt", "f1\n", "f1");
        area.commit("f2.txt", "f2\n", "f2");
        area.commit("f3.txt", "f3\n", "f3");
        area.git(&["switch", "-q", "main"]);
        area.commit("m1.txt", "m1\n", "m1");
        area.commit("f2.txt", "f2\n", "f2, picked into main");
        area
    }
}

fn picks(plan: &OntoPlan) -> Vec<PlanStep> {
    plan.commits
        .iter()
        .map(|commit| PlanStep {
            hash: commit.hash.clone(),
            action: RebaseAction::Pick,
            message: None,
            exec: None,
        })
        .collect()
}

fn target(plan: &OntoPlan, branch: &str, onto: &str) -> RebaseTarget {
    RebaseTarget::Onto {
        branch: branch.into(),
        onto: onto.into(),
        tip: plan.tip.clone(),
    }
}

/// The commits of the todo `git rebase -i <onto> <branch>` writes, read by a sequence editor that
/// copies it and empties it: git then stops with "nothing to do", having changed nothing.
fn gits_todo(area: &Area, onto: &str, branch: &str) -> Vec<String> {
    let copy = area.0.join("todo-copy");
    let out = common::git()
        .args(["rebase", "-i", onto, branch])
        .env(
            "GIT_SEQUENCE_EDITOR",
            format!(
                "f() {{ cp \"$1\" '{}'; : > \"$1\"; }}; f",
                copy.to_string_lossy().replace('\\', "/")
            ),
        )
        .current_dir(area.repo())
        .output()
        .expect("run git rebase -i");
    assert!(!out.status.success(), "an empty todo stops the rebase");
    assert_eq!(area.operation(), None);
    fs::read_to_string(copy)
        .expect("the todo git wrote")
        .lines()
        .filter_map(|line| line.strip_prefix("pick "))
        .map(|rest| area.git(&["rev-parse", rest.split(' ').next().unwrap()]))
        .collect()
}

#[test]
fn the_plan_lists_the_commits_git_rebase_i_lists_without_checking_the_branch_out() {
    let area = Area::diverged();
    let main = area.git(&["rev-parse", "main"]);
    let plan = onto_rebase_plan(&area.root(), "feature", "main").expect("plan");
    assert_eq!(plan.tip, main);
    let planned: Vec<String> = plan.commits.iter().map(|c| c.hash.clone()).collect();
    // git leaves out f2, whose change main already has ("skipped previously applied commit").
    assert_eq!(
        plan.commits.iter().map(|c| c.subject()).collect::<Vec<_>>(),
        ["f1", "f3"]
    );
    assert_eq!(
        area.git(&["branch", "--show-current"]),
        "main",
        "nothing checked out"
    );
    assert_eq!(planned, gits_todo(&area, "main", "feature"));
}

#[test]
fn the_branch_is_replayed_onto_the_other_one_as_planned_with_its_changes_kept() {
    let area = Area::diverged();
    area.git(&["switch", "-q", "feature"]);
    // A change of the user's, stashed meanwhile and put back (`--autostash`).
    area.write("f1.txt", "f1, being edited\n");
    let plan = onto_rebase_plan(&area.root(), "feature", "main").expect("plan");
    let mut steps = picks(&plan);
    steps[0].action = RebaseAction::Reword;
    steps[0].message = Some("f1, reworded".into());
    steps[1].action = RebaseAction::Squash;
    let outcome = run_interactive_rebase(&area.root(), &target(&plan, "feature", "main"), &steps)
        .expect("the rebase runs");
    assert!(
        matches!(outcome, RebaseOutcome::Finished { .. }),
        "{outcome:?}"
    );
    assert_eq!(area.git(&["merge-base", "main", "feature"]), plan.tip);
    assert_eq!(area.subjects("main..feature"), ["f1, reworded"]);
    assert_eq!(area.git(&["branch", "--show-current"]), "feature");
    assert_eq!(
        area.git(&["ls-tree", "--name-only", "feature"]),
        "base.txt\nf1.txt\nf2.txt\nf3.txt\nm1.txt"
    );
    assert_eq!(area.read("f1.txt"), "f1, being edited\n");
    assert_eq!(area.operation(), None);
}

#[test]
fn a_remote_branch_is_a_target_too() {
    let area = Area::diverged();
    let main = area.git(&["rev-parse", "main"]);
    area.git(&["update-ref", "refs/remotes/origin/main", &main]);
    area.git(&["switch", "-q", "feature"]);
    let plan = onto_rebase_plan(&area.root(), "feature", "origin/main").expect("plan");
    run_interactive_rebase(
        &area.root(),
        &target(&plan, "feature", "origin/main"),
        &picks(&plan),
    )
    .expect("the rebase runs");
    assert_eq!(area.git(&["merge-base", "origin/main", "feature"]), main);
    assert_eq!(area.subjects("origin/main..feature"), ["f1", "f3"]);
}

#[test]
fn a_conflict_stops_the_rebase_and_continue_finishes_it() {
    let area = Area::new();
    area.commit("c.txt", "base\n", "base");
    area.git(&["switch", "-q", "-c", "feature"]);
    area.commit("c.txt", "feature\n", "feature changes c");
    area.commit("g.txt", "g\n", "feature goes on");
    area.git(&["switch", "-q", "main"]);
    area.commit("c.txt", "main\n", "main changes c");
    area.git(&["switch", "-q", "feature"]);
    let plan = onto_rebase_plan(&area.root(), "feature", "main").expect("plan");
    let error = run_interactive_rebase(
        &area.root(),
        &target(&plan, "feature", "main"),
        &picks(&plan),
    )
    .expect_err("the first commit conflicts");
    assert!(
        error.to_string().contains("stopped on a conflict"),
        "{error}"
    );
    assert_eq!(area.operation().as_deref(), Some("rebase"));
    area.write("c.txt", "both\n");
    area.git(&["add", "c.txt"]);
    continue_operation(&area.root(), "rebase", None).expect("continue");
    assert_eq!(area.operation(), None);
    assert_eq!(
        area.subjects("main..feature"),
        ["feature changes c", "feature goes on"]
    );
    assert_eq!(area.read("c.txt"), "both\n");
    assert_eq!(
        area.git(&["merge-base", "main", "feature"]),
        area.git(&["rev-parse", "main"])
    );
}

#[test]
fn nothing_to_replay_a_merge_another_worktree_or_an_operation_in_progress_is_refused() {
    let area = Area::diverged();
    let root = area.root();

    // A branch main already contains: git would only move it there.
    area.git(&["branch", "old", "main~1"]);
    let error = onto_rebase_plan(&root, "old", "main").expect_err("nothing to rebase");
    assert!(error.to_string().contains("Nothing to rebase"), "{error}");

    // A merge among the commits: refused as from a commit (git would flatten it).
    area.git(&["switch", "-q", "-c", "merged", "feature"]);
    area.git(&["switch", "-q", "-c", "side", "main~2"]);
    area.commit("side.txt", "side\n", "side");
    area.git(&["switch", "-q", "merged"]);
    area.git(&["merge", "-q", "--no-ff", "--no-edit", "side"]);
    let error = onto_rebase_plan(&root, "merged", "main").expect_err("a merge");
    assert!(error.to_string().contains("is a merge"), "{error}");

    // Checked out in another worktree: git refuses to check it out here.
    area.git(&["switch", "-q", "main"]);
    let elsewhere = area.0.join("feature-worktree");
    area.git(&[
        "worktree",
        "add",
        "-q",
        &elsewhere.to_string_lossy(),
        "feature",
    ]);
    let error = onto_rebase_plan(&root, "feature", "main").expect_err("another worktree");
    assert!(
        error
            .to_string()
            .contains("is checked out in the worktree at")
            && error.to_string().contains("rebase it there"),
        "{error}"
    );
    area.git(&["worktree", "remove", &elsewhere.to_string_lossy()]);

    // A merge in progress.
    area.git(&["switch", "-q", "feature"]);
    area.write("m1.txt", "conflicting\n");
    area.git(&["add", "m1.txt"]);
    area.git(&["commit", "-q", "-m", "feature adds m1 too"]);
    let merge = common::git()
        .args(["merge", "-q", "main"])
        .current_dir(area.repo())
        .output()
        .expect("merge");
    assert!(!merge.status.success(), "the merge conflicts");
    let error = onto_rebase_plan(&root, "feature", "main").expect_err("in progress");
    assert!(error.to_string().contains("Finish or abort"), "{error}");
    abort_operation(&root, "merge").expect("abort the merge");
}

#[test]
fn a_plan_that_no_longer_fits_changes_nothing() {
    let area = Area::diverged();
    let root = area.root();
    let plan = onto_rebase_plan(&root, "feature", "main").expect("plan");
    let feature = area.git(&["rev-parse", "feature"]);

    // Planned while main was checked out, run while it still is: nothing is rebased.
    let error = run_interactive_rebase(&root, &target(&plan, "feature", "main"), &picks(&plan))
        .expect_err("feature is not checked out");
    assert!(
        error
            .to_string()
            .contains("Nothing was rebased: 'feature' is no longer checked out"),
        "{error}"
    );
    assert_eq!(area.git(&["rev-parse", "feature"]), feature);
    assert_eq!(area.git(&["branch", "--show-current"]), "main");

    // main moves on (a commit, a fetch) while the editor is open.
    area.commit("m2.txt", "m2\n", "m2");
    assert!(
        onto_plan_out_of_date(&root, &target(&plan, "feature", "main"), &picks(&plan))
            .expect("read")
            .is_some_and(|why| why.contains("'main' moved since this plan was made")),
        "the check before a checkout says it"
    );
    area.git(&["switch", "-q", "feature"]);
    let error = run_interactive_rebase(&root, &target(&plan, "feature", "main"), &picks(&plan))
        .expect_err("main moved");
    assert!(error.to_string().contains("moved since"), "{error}");
    assert_eq!(area.git(&["rev-parse", "HEAD"]), feature);
    assert_eq!(area.operation(), None);

    // A commit made on feature meanwhile would be dropped by the todo: refused.
    let plan = onto_rebase_plan(&root, "feature", "main").expect("plan again");
    area.commit("late.txt", "late\n", "late");
    let error = run_interactive_rebase(&root, &target(&plan, "feature", "main"), &picks(&plan))
        .expect_err("a commit not in the plan");
    assert!(
        error
            .to_string()
            .contains("not in the plan and would be dropped"),
        "{error}"
    );
    assert_eq!(
        area.git(&["merge-base", "main", "feature"]),
        area.git(&["rev-parse", "main~3"])
    );
}

/// Counter-review of 2026-12-05, 1: `main` merged into `feature` brings nothing `main` lacks:
/// git's todo leaves the merge out and so does the plan, which runs. A merge bringing commits
/// `main` lacks is still refused (`nothing_to_replay_…`).
#[test]
fn a_merge_of_the_other_branch_into_the_branch_is_left_out_as_git_leaves_it() {
    let area = Area::new();
    area.commit("base.txt", "base\n", "base");
    area.git(&["switch", "-q", "-c", "feature"]);
    area.commit("f1.txt", "f1\n", "f1");
    area.git(&["switch", "-q", "main"]);
    area.commit("m1.txt", "m1\n", "m1");
    area.git(&["switch", "-q", "feature"]);
    area.git(&["merge", "-q", "--no-ff", "--no-edit", "main"]);
    area.commit("f2.txt", "f2\n", "f2");
    area.git(&["switch", "-q", "main"]);
    area.commit("m2.txt", "m2\n", "m2");
    let plan = onto_rebase_plan(&area.root(), "feature", "main").expect("plan");
    assert_eq!(
        plan.commits.iter().map(|c| c.subject()).collect::<Vec<_>>(),
        ["f1", "f2"]
    );
    let planned: Vec<String> = plan.commits.iter().map(|c| c.hash.clone()).collect();
    assert_eq!(planned, gits_todo(&area, "main", "feature"));
    area.git(&["switch", "-q", "feature"]);
    run_interactive_rebase(
        &area.root(),
        &target(&plan, "feature", "main"),
        &picks(&plan),
    )
    .expect("the rebase runs");
    assert_eq!(area.subjects("main..feature"), ["f1", "f2"]);
    assert_eq!(area.git(&["rev-list", "--merges", "main..feature"]), "");
}

/// Counter-review of 2026-12-05, 3: every empty commit has the same patch id, so `--cherry-pick`
/// took an empty commit of the branch for one `main` has; git keeps it in its todo.
#[test]
fn an_empty_commit_is_listed_as_git_lists_it_whatever_the_other_branch_has() {
    let area = Area::new();
    area.commit("base.txt", "base\n", "base");
    area.git(&["switch", "-q", "-c", "feature"]);
    area.commit("f1.txt", "f1\n", "f1");
    area.git(&["commit", "-q", "--allow-empty", "-m", "empty on feature"]);
    area.commit("f2.txt", "f2\n", "f2");
    area.git(&["switch", "-q", "main"]);
    area.git(&["commit", "-q", "--allow-empty", "-m", "trigger CI"]);
    let plan = onto_rebase_plan(&area.root(), "feature", "main").expect("plan");
    assert_eq!(
        plan.commits.iter().map(|c| c.subject()).collect::<Vec<_>>(),
        ["f1", "empty on feature", "f2"]
    );
    let planned: Vec<String> = plan.commits.iter().map(|c| c.hash.clone()).collect();
    assert_eq!(planned, gits_todo(&area, "main", "feature"));
}

/// Counter-review of 2026-12-05, 2: the commit taken off the branch because `main` has its
/// change is not listed, but it is what a remote may have: the plan names it as the oldest.
#[test]
fn the_oldest_commit_taken_off_the_branch_is_named_even_when_it_is_not_listed() {
    let area = Area::diverged();
    let f1 = area.git(&["rev-parse", "feature~2"]);
    let f2 = area.git(&["rev-parse", "feature~1"]);
    // f1 cherry-picked into main too: now f1 and f2 are skipped, and only f3 is listed.
    area.git(&["cherry-pick", &f1]);
    let plan = onto_rebase_plan(&area.root(), "feature", "main").expect("plan");
    assert_eq!(
        plan.commits.iter().map(|c| c.subject()).collect::<Vec<_>>(),
        ["f3"]
    );
    assert_eq!(plan.oldest, f1);
    assert_ne!(plan.oldest, f2);
}

/// Counter-review of 2026-12-05, 6 and 9: the branch named in the menus is the branch, even when
/// a tag has its name (which `rev-parse` takes first); a branch deleted since the plan is said.
#[test]
fn the_other_branch_is_the_branch_not_a_tag_of_its_name_and_its_deletion_is_said() {
    let area = Area::diverged();
    area.git(&["tag", "main", "main~2"]);
    let plan = onto_rebase_plan(&area.root(), "feature", "main").expect("plan");
    assert_eq!(plan.tip, area.git(&["rev-parse", "refs/heads/main"]));
    area.git(&["branch", "other", "refs/heads/main"]);
    let plan = onto_rebase_plan(&area.root(), "feature", "other").expect("plan");
    area.git(&["branch", "-q", "-D", "other"]);
    let why = onto_plan_out_of_date(
        &area.root(),
        &target(&plan, "feature", "other"),
        &picks(&plan),
    )
    .expect("read")
    .unwrap_or_default();
    assert!(why.contains("'other' no longer exists"), "{why}");
}

/// Found in the real window, 2026-12-05: with a tag named like the branch being rebased, the
/// check that it is still checked out read git's `--short` name (`heads/feature`) and refused
/// after CtrlGit had checked it out. Its own name is read now, and the rebase runs.
#[test]
fn the_branch_rebased_may_share_its_name_with_a_tag() {
    let area = Area::diverged();
    area.git(&["tag", "feature", "main~2"]);
    let plan = onto_rebase_plan(&area.root(), "feature", "main").expect("plan");
    area.git(&["switch", "-q", "feature"]);
    assert_eq!(
        area.git(&["symbolic-ref", "--short", "HEAD"]),
        "heads/feature"
    );
    let outcome = run_interactive_rebase(
        &area.root(),
        &target(&plan, "feature", "main"),
        &picks(&plan),
    )
    .expect("the rebase runs");
    assert!(
        matches!(outcome, RebaseOutcome::Finished { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        area.git(&["merge-base", "refs/heads/main", "refs/heads/feature"]),
        plan.tip
    );
    assert_eq!(
        area.subjects("refs/heads/main..refs/heads/feature"),
        ["f1", "f3"]
    );
    assert_eq!(area.operation(), None);
}

/// Counter-review of 2026-12-05, 4: an operation started while the editor was open (a rebase
/// stopped in a terminal) refuses the plan before `feature` is checked out over it.
#[test]
fn an_operation_started_while_the_editor_is_open_refuses_the_plan_before_any_checkout() {
    let area = Area::diverged();
    let plan = onto_rebase_plan(&area.root(), "feature", "main").expect("plan");
    area.git(&["switch", "-q", "-c", "other", "main~2"]);
    area.commit("m1.txt", "other\n", "other changes m1");
    let rebase = common::git()
        .args(["rebase", "main"])
        .current_dir(area.repo())
        .output()
        .expect("rebase");
    assert!(!rebase.status.success(), "the rebase stops on a conflict");
    let why = onto_plan_out_of_date(
        &area.root(),
        &target(&plan, "feature", "main"),
        &picks(&plan),
    )
    .expect("read")
    .unwrap_or_default();
    assert!(why.contains("Finish or abort"), "{why}");
    abort_operation(&area.root(), "rebase").expect("abort");
}
