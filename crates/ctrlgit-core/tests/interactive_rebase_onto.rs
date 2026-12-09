//! *Interactive Rebase 'a' onto 'b'*: `git rebase -i b` with `a` checked out, its todo written by
//! CtrlGit's editor. The plan lists what git's todo lists (the commits `b` lacks, those whose
//! change `b` already has left out), and the run replays them onto the commit `b` pointed at when
//! the plan was read, refusing what git would refuse or what no longer fits the plan.

mod common;

use ctrlgit_core::interactive_rebase::{
    OntoPlan, PlanStep, RebaseAction, RebaseOutcome, RebaseTarget, cherry_pick_plan,
    onto_plan_out_of_date, onto_rebase_plan, run_interactive_rebase,
};
use ctrlgit_core::ops::{abort_operation, continue_operation};
use ctrlgit_core::{GitCommandLogEntry, get_git_command_log};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;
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

/// Windows' limit on a command line (`CreateProcess`): a longer one cannot start ("The filename or
/// extension is too long", os error 206). Linux has none this low, so the tests check the length.
const WINDOWS_COMMAND_LINE: usize = 32_767;

impl Area {
    /// `main`: base, then `m1`. `feature`, from base: `f1` … `f<feature>`, each adding its own
    /// file. `landed`, from `main`: the first `landed` of them made again there (other hashes,
    /// same changes), as a rebase that landed most of a long branch leaves them. Written with
    /// `git fast-import`, in a second where committing each would take minutes on Windows.
    /// Checked out: `main`.
    fn long_branch_mostly_landed(feature: usize, landed: usize) -> Self {
        let area = Self::new();
        let mut stream = String::new();
        let mut commit =
            |branch: &str, mark: usize, from: Option<usize>, file: &str, when: usize| {
                stream.push_str(&format!(
                    "commit refs/heads/{branch}\nmark :{mark}\n\
                 author A <a@example.invalid> {when} +0000\n\
                 committer {who} <c@example.invalid> {when} +0000\n\
                 data {len}\n{subject}\n",
                    who = if branch == "landed" { "Teammate" } else { "A" },
                    len = file.len() + 1,
                    subject = file,
                ));
                if let Some(from) = from {
                    stream.push_str(&format!("from :{from}\n"));
                }
                stream.push_str(&format!(
                    "M 100644 inline {file}.txt\ndata {}\n{file}\n\n",
                    file.len() + 1
                ));
            };
        commit("main", 1, None, "base", 1_700_000_000);
        for n in 1..=feature {
            let from = if n == 1 { 1 } else { 1 + n - 1 };
            commit(
                "feature",
                1 + n,
                Some(from),
                &format!("f{n}"),
                1_700_000_000 + n,
            );
        }
        let m1 = 2 + feature;
        commit("main", m1, Some(1), "m1", 1_700_100_000);
        for n in 1..=landed {
            let from = if n == 1 { m1 } else { m1 + n - 1 };
            commit(
                "landed",
                m1 + n,
                Some(from),
                &format!("f{n}"),
                1_700_200_000 + n,
            );
        }
        let mut child = common::git()
            .args(["fast-import", "--quiet"])
            .current_dir(area.repo())
            .stdin(Stdio::piped())
            .spawn()
            .expect("run git fast-import");
        child
            .stdin
            .take()
            .expect("its input")
            .write_all(stream.as_bytes())
            .expect("write the history");
        assert!(child.wait().expect("git fast-import").success());
        area.git(&["reset", "-q", "--hard", "main"]);
        area
    }
}

/// The git commands run in `area`'s repository since `since` (the log is shared by the tests of
/// this file, which run at once).
fn commands_since(area: &Area, since: u64) -> Vec<GitCommandLogEntry> {
    let repo = area.root();
    get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id >= since && entry.repo_path == repo)
        .collect()
}

fn next_command_id() -> u64 {
    get_git_command_log().last().map_or(0, |entry| entry.id + 1)
}

fn longest(commands: &[GitCommandLogEntry]) -> usize {
    commands.iter().map(|c| c.command.len()).max().unwrap_or(0)
}

/// Criterion 3 of the 1.0 (`docs/reviews/MISURA_BASE_0.31.md`, 5.2): with 800 and more of the
/// branch's commits already in the other one, the plan named each on one command line, too long
/// for Windows, and the rebase could not start there.
#[test]
fn a_rebase_onto_a_branch_with_900_of_its_commits_lists_and_replays_the_rest() {
    let area = Area::long_branch_mostly_landed(950, 900);
    let since = next_command_id();
    let plan = onto_rebase_plan(&area.root(), "feature", "landed").expect("plan");
    let commands = commands_since(&area, since);
    assert!(
        longest(&commands) < WINDOWS_COMMAND_LINE / 4,
        "a command line of {} characters: {:?}",
        longest(&commands),
        commands.iter().map(|c| c.command.len()).collect::<Vec<_>>()
    );
    assert_eq!(plan.commits.len(), 50);
    assert_eq!(plan.commits[0].subject(), "f901");
    let planned: Vec<String> = plan.commits.iter().map(|c| c.hash.clone()).collect();
    assert_eq!(planned, gits_todo(&area, "landed", "feature"));

    area.git(&["switch", "-q", "feature"]);
    let target = target(&plan, "feature", "landed");
    assert_eq!(
        onto_plan_out_of_date(&area.root(), &target, &picks(&plan)).expect("check"),
        None
    );
    let outcome =
        run_interactive_rebase(&area.root(), &target, &picks(&plan)).expect("the rebase runs");
    assert!(
        matches!(outcome, RebaseOutcome::Finished { .. }),
        "{outcome:?}"
    );
    assert_eq!(area.git(&["merge-base", "landed", "feature"]), plan.tip);
    assert_eq!(area.subjects("landed..feature").len(), 50);
    assert_eq!(area.read("f950.txt"), "f950\n");
    assert_eq!(area.operation(), None);
}

/// *Interactive Cherry-Pick* of 900 commits: four git commands, each with a short command line
/// (before, one `rev-parse` for each commit and three commands naming all of them).
#[test]
fn an_interactive_cherry_pick_of_900_commits_is_planned_in_four_short_commands() {
    let area = Area::long_branch_mostly_landed(900, 0);
    let mut chosen: Vec<String> = area
        .git(&["rev-list", "main..feature"])
        .lines()
        .map(str::to_string)
        .collect();
    // Picked out of order and one by its short hash: planned oldest first, with full hashes.
    chosen.swap(0, 899);
    chosen[5].truncate(12);
    let since = next_command_id();
    let plan = cherry_pick_plan(&area.root(), &chosen).expect("plan");
    let commands = commands_since(&area, since);
    assert!(commands.len() <= 4, "{} git commands", commands.len());
    assert!(
        longest(&commands) < 200,
        "a command line of {} characters",
        longest(&commands)
    );
    let subjects: Vec<String> = plan.iter().map(|c| c.subject().to_string()).collect();
    let expected: Vec<String> = (1..=900).map(|n| format!("f{n}")).collect();
    assert_eq!(subjects, expected);
    assert!(plan.iter().all(|c| c.hash.len() == 40));

    let tree = area.git(&["rev-parse", "main^{tree}"]);
    let error = cherry_pick_plan(&area.root(), &[chosen[0].clone(), tree.clone()])
        .expect_err("a tree is no commit");
    assert!(error.to_string().contains(&tree), "{error}");
}

/// *Revert* of 900 selected commits (the multi-selection's, as *Cherry-pick* reads it first):
/// the merges among them, their order and git's `revert` took one argument per commit, and
/// from about 800 the command could not start on Windows. Only `merge-base --octopus`, which
/// has no `--stdin`, still names commits, 200 at a time (8 200 characters).
#[test]
fn a_revert_of_900_commits_runs_with_short_command_lines() {
    let area = Area::long_branch_mostly_landed(900, 0);
    area.git(&["switch", "-q", "feature"]);
    let mut chosen: Vec<String> = area
        .git(&["rev-list", "main..feature"])
        .lines()
        .map(str::to_string)
        .collect();
    chosen.swap(0, 450);
    let since = next_command_id();
    assert!(
        ctrlgit_core::ops::merge_commits_among(&area.root(), &chosen)
            .expect("read the merges")
            .is_empty()
    );
    ctrlgit_core::ops::revert_multiple(&area.root(), &chosen).expect("revert them");
    let commands = commands_since(&area, since);
    assert!(
        longest(&commands) < 24_000,
        "a command line of {} characters",
        longest(&commands)
    );
    // Newest first, as `git revert` of a range does.
    let subjects = area.subjects("feature~900..feature");
    assert_eq!(subjects.len(), 900);
    assert_eq!(subjects[0], "Revert \"f900\"");
    assert_eq!(subjects[899], "Revert \"f1\"");
    assert_eq!(area.git(&["ls-files"]), "base.txt");
    assert_eq!(area.operation(), None);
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

/// The release review of 2026-12-06, I2: `b` changes `l2`; `a` has `a2`, which changes it too
/// (by another author, at another date), and `a3`, which adds a file. `a` is checked out and
/// rebased onto `b` with `actions` for its two commits: the rebase stops on `a2`'s conflict
/// (`Some(true)` for `a2`'s own action when it is not a pick), which is resolved and staged.
fn stopped_on_a2(actions: [RebaseAction; 2]) -> Area {
    let area = Area::new();
    area.commit("f.txt", "l1\nl2\nl3\n", "init");
    area.git(&["switch", "-q", "-c", "b"]);
    area.commit("f.txt", "l1\nB2\nl3\n", "b: change l2");
    area.git(&["switch", "-q", "-c", "a", "main"]);
    area.write("f.txt", "l1\nA2\nl3\n");
    area.git(&[
        "commit",
        "-qam",
        "a2: change l2",
        "--author=Original Author <original@example.invalid>",
        "--date=2001-02-03T04:05:06Z",
    ]);
    area.commit("a3.txt", "a3\n", "a3: add a3");
    let plan = onto_rebase_plan(&area.root(), "a", "b").expect("plan");
    let mut steps = picks(&plan);
    for (step, action) in steps.iter_mut().zip(actions) {
        step.action = action;
    }
    run_interactive_rebase(&area.root(), &target(&plan, "a", "b"), &steps)
        .expect_err("a2 conflicts with b");
    area.write("f.txt", "l1\nR2\nl3\n");
    area.git(&["add", "f.txt"]);
    area
}

/// The message the operation panel shows, which its *Continue Rebase* passes back.
fn panel_message(area: &Area) -> String {
    ctrlgit_core::ops::operation_detail(&area.root(), "rebase")
        .and_then(|detail| detail.message)
        .expect("the message git prepared")
}

/// I2: *Continue Rebase* passed the panel's message and ran `git -c commit.cleanup=scissors
/// rebase --continue`; the `-c` held for the squash after the stopped step too, whose commit was
/// named `# This is a combination of 2 commits.`. The message is now git's own, as a
/// `git rebase --continue` by hand gives it; one changed in the panel is the stopped step's.
#[test]
fn a_conflict_followed_by_a_squash_gives_the_message_git_gives() {
    let actions = [RebaseAction::Pick, RebaseAction::Squash];
    let by_hand = stopped_on_a2(actions);
    let continued = common::git()
        .args(["rebase", "--continue"])
        .env("GIT_EDITOR", "true")
        .current_dir(by_hand.repo())
        .output()
        .expect("git rebase --continue");
    assert!(continued.status.success(), "{continued:?}");
    let gits = by_hand.git(&["log", "-1", "--format=%B", "a"]);
    assert_eq!(gits, "a2: change l2\n\na3: add a3");

    let area = stopped_on_a2(actions);
    let message = panel_message(&area);
    assert_eq!(message, "a2: change l2");
    continue_operation(&area.root(), "rebase", Some(&message)).expect("continue");
    assert_eq!(area.operation(), None);
    assert_eq!(area.git(&["log", "-1", "--format=%B", "a"]), gits);
    assert_eq!(area.git(&["rev-list", "--count", "b..a"]), "1");
    assert_eq!(
        area.git(&["log", "-1", "--format=%an %at", "a"]),
        "Original Author 981173106"
    );

    // Changed in the panel: the stopped step's message, which the squash then follows.
    let area = stopped_on_a2(actions);
    continue_operation(&area.root(), "rebase", Some("a2, reworded")).expect("continue");
    assert_eq!(
        area.git(&["log", "-1", "--format=%B", "a"]),
        "a2, reworded\n\na3: add a3"
    );

    // With a line starting with `#`: the stopped step keeps it (committed with
    // `--cleanup=whitespace`), and the squash then cuts it as git's own squash does with any
    // commit's `#` line: its message is git's editor text.
    let area = stopped_on_a2(actions);
    continue_operation(&area.root(), "rebase", Some("a2, reworded\n\n#123 fixed"))
        .expect("continue");
    assert_eq!(
        area.git(&["log", "-1", "--format=%B", "a"]),
        "a2, reworded\n\na3: add a3"
    );
}

/// A message with lines starting with `#` (`## Summary`, `#123`) is kept as typed at a stopped
/// pick, as the messages of the other operations are (GIT_SEMANTICS_AUDIT 16): the step is
/// committed as git's continue would commit it (its author and date, its reflog name), with
/// `--cleanup=whitespace`, and the rebase goes on.
#[test]
fn lines_starting_with_hash_stay_in_a_stopped_picks_message() {
    let area = stopped_on_a2([RebaseAction::Pick, RebaseAction::Pick]);
    let typed = "a2: change l2\n\n## Summary\n#123 fixed";
    continue_operation(&area.root(), "rebase", Some(typed)).expect("continue");
    assert_eq!(area.operation(), None);
    assert_eq!(area.git(&["log", "-1", "--format=%B", "a~1"]), typed);
    assert_eq!(area.git(&["log", "-1", "--format=%B", "a"]), "a3: add a3");
    assert_eq!(
        area.git(&["log", "-1", "--format=%an <%ae> %at", "a~1"]),
        "Original Author <original@example.invalid> 981173106"
    );
    assert_eq!(
        area.git(&["rev-parse", "a~2"]),
        area.git(&["rev-parse", "b"])
    );
    assert!(
        area.git(&["reflog", "-3", "--format=%gs"])
            .contains("rebase (continue): a2: change l2"),
        "{}",
        area.git(&["reflog", "-3", "--format=%gs"])
    );
}

/// A squash that is itself the step stopped on a conflict: its message is git's combination with
/// its comments (`# This is a combination of 2 commits.`), which git's continue cuts. Continued
/// from the panel, it is cut too.
#[test]
fn a_squash_stopped_on_a_conflict_continues_without_gits_comments() {
    let area = Area::new();
    area.commit("f.txt", "l1\nl2\nl3\n", "init");
    area.git(&["switch", "-q", "-c", "b"]);
    area.commit("f.txt", "l1\nB2\nl3\n", "b: change l2");
    area.git(&["switch", "-q", "-c", "a", "main"]);
    area.commit("a2.txt", "a2\n", "a2: add a2");
    area.commit("f.txt", "l1\nA3\nl3\n", "a3: change l2");
    let plan = onto_rebase_plan(&area.root(), "a", "b").expect("plan");
    let mut steps = picks(&plan);
    steps[1].action = RebaseAction::Squash;
    run_interactive_rebase(&area.root(), &target(&plan, "a", "b"), &steps)
        .expect_err("a3 conflicts with b");
    area.write("f.txt", "l1\nR2\nl3\n");
    area.git(&["add", "f.txt"]);
    let message = panel_message(&area);
    assert!(
        message.starts_with("# This is a combination of 2 commits."),
        "{message}"
    );
    continue_operation(&area.root(), "rebase", Some(&message)).expect("continue");
    assert_eq!(area.operation(), None);
    assert_eq!(
        area.git(&["log", "-1", "--format=%B", "a"]),
        "a2: add a2\n\na3: change l2"
    );
    assert_eq!(area.git(&["rev-list", "--count", "b..a"]), "1");
}

/// Stopped at an `edit` with a change staged: git's continue amends the commit with the message
/// file. A message with a line starting with `#` amends it the same way, the line kept.
#[test]
fn an_edit_with_a_change_staged_is_amended_with_the_message_as_typed() {
    let area = Area::new();
    area.commit("f.txt", "l1\n", "init");
    area.git(&["switch", "-q", "-c", "b"]);
    area.commit("b.txt", "b\n", "b: add b");
    area.git(&["switch", "-q", "-c", "a", "main"]);
    area.write("a2.txt", "a2\n");
    area.git(&["add", "a2.txt"]);
    area.git(&[
        "commit",
        "-qm",
        "a2: add a2",
        "--author=Original Author <original@example.invalid>",
        "--date=2001-02-03T04:05:06Z",
    ]);
    area.commit("a3.txt", "a3\n", "a3: add a3");
    let plan = onto_rebase_plan(&area.root(), "a", "b").expect("plan");
    let mut steps = picks(&plan);
    steps[0].action = RebaseAction::Edit;
    run_interactive_rebase(&area.root(), &target(&plan, "a", "b"), &steps)
        .expect("stopped at the edit");
    assert_eq!(area.operation().as_deref(), Some("rebase"));
    area.write("a2.txt", "a2, edited\n");
    area.git(&["add", "a2.txt"]);
    let typed = "a2: add a2, edited\n\n#7 kept";
    continue_operation(&area.root(), "rebase", Some(typed)).expect("continue");
    assert_eq!(area.operation(), None);
    assert_eq!(area.git(&["rev-list", "--count", "b..a"]), "2");
    assert_eq!(area.git(&["log", "-1", "--format=%B", "a~1"]), typed);
    assert_eq!(area.git(&["show", "a~1:a2.txt"]), "a2, edited");
    assert_eq!(
        area.git(&["log", "-1", "--format=%an %at", "a~1"]),
        "Original Author 981173106"
    );
}

/// A conflict resolved to the other branch's content leaves nothing to commit: git's continue
/// decides (it goes on without the step), with a message typed with `#` lines too.
#[test]
fn a_step_resolved_to_nothing_is_left_to_git_with_a_message_typed() {
    let actions = [RebaseAction::Pick, RebaseAction::Pick];
    let by_hand = stopped_on_a2(actions);
    by_hand.write("f.txt", "l1\nB2\nl3\n");
    by_hand.git(&["add", "f.txt"]);
    let continued = common::git()
        .args(["rebase", "--continue"])
        .env("GIT_EDITOR", "true")
        .current_dir(by_hand.repo())
        .output()
        .expect("git rebase --continue");
    let gits = (
        continued.status.success(),
        by_hand.operation(),
        by_hand.subjects("b..HEAD"),
    );

    let area = stopped_on_a2(actions);
    area.write("f.txt", "l1\nB2\nl3\n");
    area.git(&["add", "f.txt"]);
    let continued = continue_operation(&area.root(), "rebase", Some("a2\n\n#1 typed"));
    assert_eq!(
        (
            continued.is_ok(),
            area.operation(),
            area.subjects("b..HEAD")
        ),
        gits,
        "{continued:?}"
    );
}

/// A rebase started in a terminal with `--committer-date-is-author-date` or
/// `--reset-author-date`, stopped on a conflict and continued here with a message that has a `#`
/// line: the step committed here has the dates git's continue gives it.
#[test]
fn a_stopped_step_committed_here_keeps_the_dates_the_rebases_options_give() {
    for option in ["--committer-date-is-author-date", "--reset-author-date"] {
        let area = stopped_on_a2([RebaseAction::Pick, RebaseAction::Pick]);
        area.git(&["rebase", "--abort"]);
        let started = common::git()
            .args(["rebase", "-i", option, "b"])
            .env("GIT_SEQUENCE_EDITOR", "true")
            .current_dir(area.repo())
            .output()
            .expect("git rebase -i");
        assert!(!started.status.success(), "{option}: a2 conflicts");
        area.write("f.txt", "l1\nR2\nl3\n");
        area.git(&["add", "f.txt"]);
        continue_operation(&area.root(), "rebase", Some("a2\n\n#1 kept")).expect("continue");
        assert_eq!(area.operation(), None, "{option}");
        assert_eq!(
            area.git(&["log", "-1", "--format=%B", "a~1"]),
            "a2\n\n#1 kept"
        );
        let dates = area.git(&["log", "-1", "--format=%at %ct", "a~1"]);
        let (author, committer) = dates.split_once(' ').unwrap();
        if option == "--committer-date-is-author-date" {
            assert_eq!((author, committer), ("981173106", "981173106"), "{option}");
        } else {
            assert_ne!(
                author, "981173106",
                "{option}: the author date is the commit's"
            );
        }
    }
}

/// The counter-review of 2026-12-06: with `commit.cleanup` set to `verbatim` or `whitespace`,
/// `git rebase --continue` commits the stopped step through the editor with the editor's
/// template below the message (`# Please enter the commit message…`), which the `-c
/// commit.cleanup=scissors` of before cut. The step is committed here then, as typed.
#[test]
fn a_stopped_step_gets_no_editor_template_whatever_commit_cleanup_says() {
    for cleanup in ["verbatim", "whitespace", "strip", "scissors", "default"] {
        let area = stopped_on_a2([RebaseAction::Pick, RebaseAction::Pick]);
        area.git(&["config", "commit.cleanup", cleanup]);
        let message = panel_message(&area);
        continue_operation(&area.root(), "rebase", Some(&message)).expect("continue");
        assert_eq!(area.operation(), None, "{cleanup}");
        assert_eq!(
            area.git(&["log", "-1", "--format=%B", "a~1"]),
            "a2: change l2",
            "{cleanup}"
        );
        assert_eq!(
            area.git(&["log", "-1", "--format=%an", "a~1"]),
            "Original Author",
            "{cleanup}"
        );
    }
}

/// The counter-review of 2026-12-06: changes not staged make `git rebase --continue` refuse with
/// nothing committed; the step committed here first was committed twice by the next continue.
/// Left to git, it refuses before anything is committed.
#[test]
fn a_stopped_step_with_changes_not_staged_is_not_committed_before_git_refuses() {
    let area = stopped_on_a2([RebaseAction::Pick, RebaseAction::Pick]);
    let stopped_at = area.git(&["rev-parse", "HEAD"]);
    area.write("f.txt", "l1\nR2\nl3\nmore\n");
    continue_operation(&area.root(), "rebase", Some("a2\n\n#1 kept"))
        .expect_err("git refuses changes not staged");
    assert_eq!(area.operation().as_deref(), Some("rebase"));
    assert_eq!(
        area.git(&["rev-parse", "HEAD"]),
        stopped_at,
        "nothing committed"
    );
    area.git(&["add", "f.txt"]);
    continue_operation(&area.root(), "rebase", Some("a2\n\n#1 kept")).expect("continue");
    assert_eq!(area.operation(), None);
    assert_eq!(area.git(&["rev-list", "--count", "b..a"]), "2");
    assert_eq!(
        area.git(&["log", "-1", "--format=%B", "a~1"]),
        "a2\n\n#1 kept"
    );
}

/// The counter-review of 2026-12-06: a `prepare-commit-msg` hook that refuses the step committed
/// here is said as git's continue says it (`could not commit staged changes`), which the hook's
/// note knows, and *Continue without hooks* then finishes the rebase.
#[cfg(unix)]
#[test]
fn a_hook_refusing_a_stopped_step_committed_here_is_said_as_gits_continue_says_it() {
    use std::os::unix::fs::PermissionsExt;
    let area = stopped_on_a2([RebaseAction::Pick, RebaseAction::Pick]);
    let hook = area.repo().join(".git/hooks/prepare-commit-msg");
    fs::write(&hook, "#!/bin/sh\necho 'pcm: refusing' >&2\nexit 1\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let error = continue_operation(&area.root(), "rebase", Some("a2\n\n#1 kept"))
        .expect_err("the hook refuses");
    let text = error.to_string();
    assert!(
        text.contains("pcm: refusing") && text.contains("could not commit staged changes"),
        "{text}"
    );
    assert_eq!(area.operation().as_deref(), Some("rebase"));
    ctrlgit_core::ops::continue_operation_without_hooks(
        &area.root(),
        "rebase",
        Some("a2\n\n#1 kept"),
    )
    .expect("continued without hooks");
    assert_eq!(area.operation(), None);
    assert_eq!(
        area.git(&["log", "-1", "--format=%B", "a~1"]),
        "a2\n\n#1 kept"
    );
}
