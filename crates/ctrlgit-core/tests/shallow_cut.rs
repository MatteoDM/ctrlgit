//! The commit where the history of a shallow clone stops (`git clone --depth`): its parents are not
//! here, and git takes it for the first commit. A drop of it cut the branch there, with every file
//! that came before; a reword wrote a commit whose parent the clone lacks; an amend cut the history,
//! a revert deleted every file, all with exit code 0 (REBASE-9 of the data loss hunt). They are
//! refused, naming *Fetch Full History*, after which they work; every other commit of the clone is
//! rewritten as in any repository, and so is a first commit that is one.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::interactive_rebase::{
    PlanStep, RebaseAction, RebaseTarget, branch_rebase_plan, drop_commits, onto_plan_out_of_date,
    onto_rebase_plan, run_interactive_rebase,
};
use ctrlgit_core::ops;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_shallow_cut_{}_{nanos}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap())
    }

    /// `origin`, with `commits` commits that add a file each, and a clone of the last `depth`.
    fn clone(&self, commits: usize, depth: usize) -> Repo {
        let origin = self.0.join("origin");
        fs::create_dir_all(&origin).unwrap();
        git(&origin, &["init", "-q", "-b", "main"]);
        configure(&origin);
        for number in 1..=commits {
            fs::write(origin.join(format!("f{number}.txt")), "text\n").unwrap();
            git(&origin, &["add", "-A"]);
            git(&origin, &["commit", "-qm", &format!("c{number}")]);
        }
        let url = format!(
            "file://{}{}",
            if cfg!(windows) { "/" } else { "" },
            origin.display()
        );
        let url = url.replace('\\', "/");
        let clone = self.0.join("clone");
        let depth = depth.to_string();
        git(
            &self.0,
            &[
                "clone",
                "-q",
                "--depth",
                &depth,
                &url,
                clone.to_str().unwrap(),
            ],
        );
        configure(&clone);
        Repo(clone)
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn configure(root: &Path) {
    for (key, value) in [
        ("user.name", "CtrlGit Tests"),
        ("user.email", "tests@example.invalid"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
        ("maintenance.auto", "false"),
    ] {
        git(root, &["config", key, value]);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} in {}: {}",
        root.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

struct Repo(PathBuf);

impl Repo {
    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    /// The commit whose subject is `c<number>`.
    fn commit(&self, number: usize) -> String {
        git(&self.0, &["log", "--format=%H %s"])
            .lines()
            .find_map(|line| line.strip_suffix(&format!(" c{number}")))
            .expect("the commit")
            .to_string()
    }

    fn subjects(&self) -> Vec<String> {
        git(&self.0, &["log", "--format=%s"])
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn files(&self) -> usize {
        fs::read_dir(&self.0).unwrap().count() - 1
    }

    /// `action` refused for the cut, with nothing changed.
    fn refuses<T: std::fmt::Debug>(
        &self,
        what: &str,
        action: ctrlgit_core::AppResult<T>,
        at: &str,
    ) {
        let said = action.expect_err(what).to_string();
        assert!(
            said.contains(&at[..7]) && said.contains("Fetch Full History"),
            "{what}: {said}"
        );
        assert_eq!(git(&self.0, &["status", "--porcelain"]), "", "{what}");
        assert!(
            ctrlgit_core::git::gitdir::detect_operation(&self.0).is_none(),
            "{what}"
        );
    }
}

#[test]
fn rebase_drop_commits__the_commit_a_shallow_clone_stops_at_is_refused() {
    let area = Area::new();
    let clone = area.clone(6, 3);
    let cut = clone.commit(4);
    let before = clone.subjects();
    clone.refuses(
        "drop",
        drop_commits(clone.root(), std::slice::from_ref(&cut)),
        &cut,
    );
    clone.refuses(
        "a drop of it and a later one",
        drop_commits(clone.root(), &[cut.clone(), clone.commit(6)]),
        &cut,
    );
    clone.refuses(
        "the rebase editor",
        branch_rebase_plan(clone.root(), std::slice::from_ref(&cut)),
        &cut,
    );
    assert_eq!(clone.subjects(), before);
    assert_eq!(clone.files(), 6);

    // Any later commit is dropped as ever.
    drop_commits(clone.root(), &[clone.commit(5)]).expect("a later commit");
    assert_eq!(clone.subjects(), ["c6", "c4"]);
    assert_eq!(clone.files(), 5);

    // And that one too, once its parents are here.
    git(&clone.0, &["fetch", "-q", "--unshallow"]);
    drop_commits(clone.root(), &[cut]).expect("with the full history");
    assert_eq!(clone.subjects(), ["c6", "c3", "c2", "c1"]);
    assert_eq!(clone.files(), 4);
}

#[test]
fn commit_reword__the_commit_a_shallow_clone_stops_at_is_refused() {
    let area = Area::new();
    let clone = area.clone(6, 3);
    let cut = clone.commit(4);
    let before = clone.subjects();
    clone.refuses(
        "reword",
        ops::reword_commit(clone.root(), &cut, "new"),
        &cut,
    );
    clone.refuses(
        "by a short id",
        ops::reword_commit(clone.root(), &cut[..9], "new"),
        &cut,
    );
    git(&clone.0, &["tag", "t", &cut]);
    for name in ["t", "HEAD~2", &cut[..9], &cut.to_uppercase()] {
        clone.refuses(name, ops::revert(clone.root(), name), &cut);
    }
    assert_eq!(clone.subjects(), before);
    ops::reword_commit(clone.root(), &clone.commit(5), "new c5").expect("a later commit");
    ops::reword_commit(clone.root(), &clone.commit(6), "new c6").expect("the last commit");
    assert_eq!(clone.subjects(), ["new c6", "new c5", "c4"]);
    // The clone is whole: every commit of the branch can be read and pushed.
    git(&clone.0, &["fsck", "--connectivity-only"]);
}

/// `--depth 1`: the last commit is where the history stops.
#[test]
fn commit_amend__the_commit_a_shallow_clone_stops_at_is_refused() {
    let area = Area::new();
    let clone = area.clone(4, 1);
    let cut = clone.commit(4);
    let amend = |message| ops::commit_changes_ext(clone.root(), message, true, false, None);
    clone.refuses("amend", amend("amended"), &cut);
    clone.refuses(
        "reword",
        ops::reword_commit(clone.root(), &cut, "new"),
        &cut,
    );
    assert_eq!(git(&clone.0, &["rev-parse", "HEAD"]).trim(), cut);

    fs::write(clone.0.join("mine.txt"), "mine\n").unwrap();
    git(&clone.0, &["add", "-A"]);
    ops::commit_changes_ext(clone.root(), "mine", false, false, None).expect("a new commit");
    amend("mine, amended").expect("the user's own commit");
    assert_eq!(clone.subjects(), ["mine, amended", "c4"]);
}

#[test]
fn pick_revert__the_commit_a_shallow_clone_stops_at_is_refused() {
    let area = Area::new();
    let clone = area.clone(6, 3);
    let cut = clone.commit(4);
    let both = [cut.clone(), clone.commit(5)];
    clone.refuses("revert", ops::revert(clone.root(), &cut), &cut);
    clone.refuses(
        "revert of several",
        ops::revert_multiple(clone.root(), &both),
        &cut,
    );
    clone.refuses("cherry-pick", ops::cherry_pick(clone.root(), &cut), &cut);
    clone.refuses(
        "cherry-pick of several",
        ops::cherry_pick_multiple(clone.root(), &both),
        &cut,
    );
    // As the editor of *Cherry-Pick 1 commit(s)...* runs it.
    let steps = [PlanStep {
        hash: cut.clone(),
        action: RebaseAction::Pick,
        message: None,
        exec: None,
    }];
    clone.refuses(
        "the cherry-pick editor",
        run_interactive_rebase(clone.root(), &RebaseTarget::OntoHead, &steps),
        &cut,
    );
    assert_eq!(clone.files(), 6);
    ops::revert(clone.root(), &clone.commit(5)).expect("a later commit");
    assert_eq!(clone.files(), 5);
}

/// A first commit that is one is rewritten: also where git lists it as the end of a shallow clone.
#[test]
fn commit_reword__a_first_commit_is_reworded_in_a_shallow_clone_too() {
    for (commits, depth) in [(1, 1), (3, 3), (3, 9)] {
        let area = Area::new();
        let clone = area.clone(commits, depth);
        ops::reword_commit(clone.root(), &clone.commit(1), "the first")
            .unwrap_or_else(|error| panic!("{commits} commits, depth {depth}: {error}"));
        assert_eq!(clone.subjects().last().unwrap(), "the first");
        ops::commit_changes_ext(clone.root(), "amended", true, false, None)
            .unwrap_or_else(|error| panic!("{commits} commits, depth {depth}: {error}"));
        assert_eq!(clone.files(), commits);
    }
    let area = Area::new();
    let clone = area.clone(3, 3);
    drop_commits(clone.root(), &[clone.commit(1)]).expect("a drop of the first commit");
    assert_eq!(clone.subjects(), ["c3", "c2"]);
}

/// Two branches that part beyond the cut: git replayed the commit there with every file it has,
/// `f1.txt` that `main` had deleted among them, and exited 0. Two that part after it are rebased.
#[test]
fn rebase_onto__branches_that_part_before_where_a_shallow_clone_stops_are_refused() {
    let area = Area::new();
    let origin = area.clone(3, 1).0.with_file_name("origin");
    git(&origin, &["checkout", "-qb", "feature"]);
    for number in 1..=3 {
        fs::write(origin.join(format!("g{number}.txt")), "text\n").unwrap();
        git(&origin, &["add", "-A"]);
        git(&origin, &["commit", "-qm", &format!("g{number}")]);
    }
    git(&origin, &["checkout", "-q", "main"]);
    git(&origin, &["rm", "-q", "f1.txt"]);
    git(&origin, &["commit", "-qm", "without f1"]);
    git(&origin, &["commit", "-q", "--allow-empty", "-m", "later"]);
    let url = git(&area.0.join("clone"), &["remote", "get-url", "origin"]);
    let clone = Repo(area.0.join("both"));
    git(
        &area.0,
        &[
            "clone",
            "-q",
            "--no-single-branch",
            "--depth",
            "2",
            url.trim(),
            clone.root(),
        ],
    );
    configure(&clone.0);
    git(&clone.0, &["checkout", "-q", "feature"]);
    let cut = git(&clone.0, &["rev-parse", "HEAD~1"]).trim().to_string();
    clone.refuses("rebase", ops::rebase(clone.root(), "main", None), &cut);
    clone.refuses(
        "rebase of a branch not checked out",
        ops::rebase(clone.root(), "feature", Some("main")),
        &git(&clone.0, &["rev-parse", "origin/main~1"]),
    );
    git(&clone.0, &["checkout", "-qb", "mine", "main"]);
    fs::write(clone.0.join("mine.txt"), "mine\n").unwrap();
    git(&clone.0, &["add", "-A"]);
    git(&clone.0, &["commit", "-qm", "mine"]);
    git(&clone.0, &["checkout", "-qb", "other", "main"]);
    git(&clone.0, &["commit", "-q", "--allow-empty", "-m", "other"]);
    ops::rebase(clone.root(), "mine", None).expect("they part after the cut");
    assert_eq!(clone.subjects()[..2], ["other", "mine"]);
}

/// *Interactive Rebase onto*: refused before the branch is checked out when the plan replays the commit
/// at the cut; with that commit dropped, the user's own go onto the other branch.
#[test]
fn rebase_interactive__onto_another_branch_the_commit_at_the_cut_can_only_be_dropped() {
    let area = Area::new();
    let clone = area.clone(4, 1);
    let cut = clone.commit(4);
    git(&clone.0, &["checkout", "-qb", "mine"]);
    fs::write(clone.0.join("mine.txt"), "mine\n").unwrap();
    git(&clone.0, &["add", "-A"]);
    git(&clone.0, &["commit", "-qm", "mine"]);
    let origin = area.0.join("origin");
    git(&origin, &["rm", "-q", "f1.txt"]);
    git(&origin, &["commit", "-q", "--amend", "-m", "without f1"]);
    git(&clone.0, &["fetch", "-q"]);
    git(&clone.0, &["checkout", "-q", "main"]);
    let plan = onto_rebase_plan(clone.root(), "mine", "origin/main").expect("the plan");
    let target = RebaseTarget::Onto {
        branch: "mine".to_string(),
        onto: "origin/main".to_string(),
        tip: plan.tip.clone(),
    };
    let steps = |of_the_cut| -> Vec<PlanStep> {
        plan.commits
            .iter()
            .map(|commit| PlanStep {
                hash: commit.hash.clone(),
                action: if commit.hash == cut {
                    of_the_cut
                } else {
                    RebaseAction::Pick
                },
                message: None,
                exec: None,
            })
            .collect()
    };
    let why = onto_plan_out_of_date(clone.root(), &target, &steps(RebaseAction::Pick))
        .expect("read")
        .expect("said before the checkout");
    assert!(why.contains("Fetch Full History"), "{why}");
    let dropped = steps(RebaseAction::Drop);
    assert_eq!(
        onto_plan_out_of_date(clone.root(), &target, &dropped).expect("read"),
        None
    );
    git(&clone.0, &["checkout", "-q", "mine"]);
    run_interactive_rebase(clone.root(), &target, &dropped).expect("rebase");
    assert!(!clone.0.join("f1.txt").exists());
    assert_eq!(clone.subjects()[..2], ["mine", "without f1"]);
}

/// A shallow clone completed in a terminal, with no reference moved: the refresh sees it by itself,
/// and a page asked meanwhile reads the history again. It went on counting from the rows of the
/// clone in a history with others among them: some commits came twice, and as many never.
#[test]
fn graph_load_more__a_clone_completed_in_a_terminal_is_read_again() {
    use ctrlgit_core::repo::{HistoryPage, RefreshOutcome, load_more_history, refresh_repo_state};
    let area = Area::new();
    let clone = area.clone(12, 8);
    let config = ctrlgit_core::config::CtrlGitConfig::default();
    let read = |cursor| refresh_repo_state(clone.root(), 4, None, None, &config, cursor);
    let (RefreshOutcome::Full(mut state), cursor) = read(None).expect("read the clone") else {
        panic!("the first read is of everything");
    };
    let page = state.history.take().expect("more rows to load");
    git(&clone.0, &["fetch", "-q", "--unshallow", "--no-tags"]);
    assert!(matches!(
        load_more_history(clone.root(), page, 4),
        HistoryPage::Reload
    ));
    let (again, _) = read(Some(&cursor)).expect("read again");
    assert!(matches!(again, RefreshOutcome::Full(_)), "{again:?}");
}
