//! A merge, rebase, cherry-pick, revert or `git am` that is stopped is not ended by the way
//! (decision D32): what would close it, or put its files aside, is refused with the way out, and
//! what may run leaves it as it is. Then what *Skip*, *Continue* and *Abort* do at a stop where the
//! commit is already in the branch, and the messages of a stash that stopped halfway.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::interactive_rebase::{PlanStep, RebaseAction, RebaseTarget};
use ctrlgit_core::ops;
use ctrlgit_core::ops::{WorkingTreeAction, WorkingTreePreview, working_tree_preview};
use ctrlgit_core::{AppError, git::gitdir::detect_operation};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            fs::remove_dir_all(&self.0).expect("remove the repository");
        }
    }
}

/// `main` (c0, m1, m2) and `side` (s1, s2) from c0, both changing `f.txt`; `clean` (one commit from
/// c0) changes nothing they do.
fn repo() -> Repo {
    let root = std::env::temp_dir().join(format!(
        "ctrlgit_in_progress_{}_{}_{}",
        std::process::id(),
        std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&root).expect("create the repository");
    let repo = Repo(root);
    repo.git(&["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "t"),
        ("user.email", "t@example.invalid"),
        ("core.autocrlf", "false"),
        ("maintenance.auto", "false"),
        ("commit.gpgSign", "false"),
    ] {
        repo.git(&["config", key, value]);
    }
    repo.write("f.txt", "zero\n");
    repo.write("g.txt", "g\n");
    repo.commit("c0");
    repo.git(&["branch", "side"]);
    repo.git(&["branch", "clean"]);
    repo.git(&["checkout", "-q", "side"]);
    repo.write("f.txt", "side\n");
    repo.write("s1.txt", "s1\n");
    repo.commit("s1");
    repo.write("s2.txt", "s2\n");
    repo.commit("s2");
    repo.git(&["checkout", "-q", "clean"]);
    repo.write("clean.txt", "clean\n");
    repo.commit("clean");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("f.txt", "main\n");
    repo.commit("m1");
    repo.write("m2.txt", "m2\n");
    repo.commit("m2");
    repo
}

impl Repo {
    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }
    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.join(path), text).expect("write");
    }
    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_default()
    }
    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }
    fn try_git(&self, args: &[&str]) -> (bool, String) {
        let out = common::git()
            .current_dir(&self.0)
            .env("GIT_EDITOR", "true")
            .args(args)
            .output()
            .expect("git");
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        (out.status.success(), text)
    }
    fn git(&self, args: &[&str]) -> String {
        let (ok, text) = self.try_git(args);
        assert!(ok, "git {args:?}: {text}");
        text.trim().to_string()
    }
    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }
    fn operation(&self) -> Option<String> {
        detect_operation(&self.0)
    }
    /// The conflict of `f.txt` resolved and staged.
    fn resolve(&self) {
        self.write("f.txt", "resolved\n");
        self.git(&["add", "f.txt"]);
    }
    /// Stops operation `how`, and resolves its conflict unless it is an `edit`.
    fn stop(&self, how: &str) {
        match how {
            "merge" => drop(self.try_git(&["merge", "side"])),
            "cherry-pick" => drop(self.try_git(&["cherry-pick", "side~1"])),
            "cherry-picks" => drop(self.try_git(&["cherry-pick", "side~1", "side"])),
            "revert" => {
                self.write("f.txt", "later\n");
                self.commit("m3");
                drop(self.try_git(&["revert", "--no-edit", "HEAD~2"]));
            }
            "am" => {
                self.git(&["format-patch", "-q", "-1", "side~1", "-o", ".git/p"]);
                let patch = fs::read_dir(self.0.join(".git/p")).unwrap().next();
                let patch = patch.unwrap().unwrap().path();
                drop(self.try_git(&["am", "-3", patch.to_str().unwrap()]));
            }
            "rebase" => drop(self.try_git(&["rebase", "side"])),
            "edit" => self.edit_stop(),
            other => panic!("{other}"),
        }
        if how != "edit" {
            assert!(self.git(&["ls-files", "-u"]).contains("f.txt"), "{how}");
            self.resolve();
        }
        assert!(self.operation().is_some(), "{how}");
    }
    /// A rebase of `main` stopped to edit m1, m2 left to apply.
    fn edit_stop(&self) {
        let out = common::git()
            .current_dir(&self.0)
            .env("GIT_SEQUENCE_EDITOR", "sed -i.bak -e 1s/^pick/edit/")
            .args(["rebase", "-i", "HEAD~2"])
            .output()
            .expect("git");
        assert!(out.status.success(), "{out:?}");
        assert_eq!(self.operation().as_deref(), Some("rebase"));
    }
    /// What a refusal must leave: the operation's files, HEAD, the index, the files, the stashes.
    fn state(&self) -> String {
        [
            format!("{:?}", self.operation()),
            self.head(),
            self.git(&["status", "--porcelain=v2", "--branch"]),
            self.git(&["ls-files", "-s"]),
            self.git(&["stash", "list"]),
            self.read("f.txt"),
            self.read(".git/MERGE_HEAD"),
            self.read(".git/CHERRY_PICK_HEAD"),
            self.read(".git/REVERT_HEAD"),
            self.read(".git/rebase-merge/done"),
        ]
        .join("\n")
    }
    /// `act` is refused with the way out, and changes nothing.
    fn refuses<T: std::fmt::Debug>(
        &self,
        what: &str,
        act: impl FnOnce(&str) -> Result<T, AppError>,
    ) {
        let before = self.state();
        let error = act(self.root()).expect_err(what);
        assert!(matches!(error, AppError::Refused(_)), "{what}: {error:?}");
        let said = error.to_string();
        assert!(
            said.contains("is in progress: Continue or Abort it first, then"),
            "{what}: {said}"
        );
        assert_eq!(self.state(), before, "{what}: {said}");
    }
}

const STOPPED: [&str; 7] = [
    "merge",
    "cherry-pick",
    "cherry-picks",
    "revert",
    "am",
    "rebase",
    "edit",
];

#[test]
fn stash_save__is_refused_while_an_operation_is_stopped() {
    // At an `edit` it runs: see the next test.
    for how in STOPPED.into_iter().filter(|how| *how != "edit") {
        let repo = repo();
        repo.stop(how);
        repo.write("g.txt", "mine\n");
        repo.refuses(how, |root| ops::stash_push(root, None, false, None));
        let paths = ["g.txt".to_string()];
        repo.refuses(how, |root| ops::stash_push(root, Some(&paths), false, None));
        repo.git(&["add", "g.txt"]);
        repo.refuses(how, |root| ops::stash_push(root, None, true, None));
    }
}

/// git's own advice to test each part of a commit split at an `edit` (`git help rebase`): all the
/// changes, the staged ones and chosen files.
#[test]
fn stash_save__runs_at_an_edit_stop_and_the_rebase_goes_on() {
    for what in ["all", "staged", "chosen"] {
        let case = what;
        let repo = repo();
        let subjects = repo.git(&["log", "--format=%s"]);
        repo.stop("edit");
        let stopped = repo.head();
        repo.write("g.txt", "mine\n");
        repo.git(&["add", "g.txt"]);
        let chosen = ["g.txt".to_string()];
        let paths = (what == "chosen").then_some(&chosen[..]);
        ops::stash_push(repo.root(), paths, what == "staged", None).expect(case);
        assert_eq!(repo.operation().as_deref(), Some("rebase"), "{case}");
        assert_eq!(repo.head(), stopped, "{case}");
        assert_eq!(repo.read("g.txt"), "g\n", "{case}");
        ops::continue_operation(repo.root(), "rebase", None).expect(case);
        assert_eq!(repo.operation(), None, "{case}");
        assert_eq!(repo.git(&["log", "--format=%s"]), subjects, "{case}");
        assert_eq!(repo.git(&["branch", "--show-current"]), "main", "{case}");
        ops::stash_pop(repo.root(), "stash@{0}").expect(case);
        assert_eq!(repo.read("g.txt"), "mine\n", "{case}");
    }
}

/// A `reword` in conflict on the empty commit a rebase with `--root` begins from, resolved: git says there
/// what it says at an `edit`, but the commit is not in the branch, and *Continue* would leave it out.
#[test]
fn stash_save__is_refused_at_a_reword_in_conflict_at_the_root() {
    let repo = repo();
    let second = repo.git(&["rev-parse", "HEAD~1"]);
    let todo = format!("printf 'reword {second}\\npick HEAD\\n' >");
    let out = common::git()
        .current_dir(&repo.0)
        .env("GIT_SEQUENCE_EDITOR", todo)
        .env("GIT_EDITOR", "true")
        .args(["rebase", "-i", "--root"])
        .output()
        .expect("git");
    assert!(!out.status.success(), "{out:?}");
    repo.resolve();
    repo.write("mine.txt", "mine\n");
    for staged in [false, true] {
        repo.refuses("reword", |root| ops::stash_push(root, None, staged, None));
    }
    repo.refuses("reword", |root| ops::reset(root, "HEAD", "mixed"));
    ops::continue_operation(repo.root(), "rebase", Some("m1, reworded")).expect("it goes on");
    let subjects = repo.git(&["log", "--format=%s"]);
    assert!(subjects.contains("m1, reworded"), "{subjects}");
}

/// A commit split with a stash: half of it committed, the rest put aside and back, then committed.
#[test]
fn stash_save__puts_the_rest_of_a_split_commit_aside_and_back() {
    let repo = repo();
    repo.stop("edit");
    ops::reset(repo.root(), "HEAD~1", "mixed").expect("the reset of a split");
    repo.write("half.txt", "1\n");
    repo.git(&["add", "half.txt"]);
    ops::commit_changes(repo.root(), "first half", false).expect("a commit at the stop");
    ops::stash_push(repo.root(), None, false, None).expect("the rest aside");
    assert_eq!(repo.read("f.txt"), "zero\n");
    ops::stash_pop(repo.root(), "stash@{0}").expect("the rest back");
    assert_eq!(repo.read("f.txt"), "main\n");
    repo.git(&["add", "f.txt"]);
    ops::commit_changes(repo.root(), "second half", false).expect("another");
    ops::continue_operation(repo.root(), "rebase", None).expect("it goes on");
    assert_eq!(
        repo.git(&["log", "--format=%s", "-4"]),
        "m2\nsecond half\nfirst half\nc0"
    );
}

#[test]
fn stash_save__asks_nothing_with_no_operation_nor_during_a_bisect() {
    let repo = repo();
    repo.write("g.txt", "mine\n");
    ops::stash_push(repo.root(), None, false, None).expect("a stash");
    repo.git(&["stash", "pop", "-q"]);
    repo.git(&["checkout", "-q", "--", "g.txt"]);
    repo.git(&["bisect", "start", "HEAD", "HEAD~2"]);
    repo.write("g.txt", "mine\n");
    ops::stash_push(repo.root(), None, false, None).expect("a stash during a bisect");
    ops::reset(repo.root(), "HEAD", "mixed").expect("a reset during a bisect");
}

#[test]
fn reset_to_commit__is_refused_while_an_operation_is_stopped() {
    for how in STOPPED.into_iter().filter(|how| *how != "edit") {
        let repo = repo();
        repo.stop(how);
        for mode in ["soft", "mixed", "keep"] {
            repo.refuses(&format!("{how} {mode}"), |root| {
                ops::reset(root, "HEAD~1", mode)
            });
        }
        repo.refuses(&format!("{how} hard"), |root| ops::hard_reset(root, "HEAD"));
        let read = working_tree_preview(
            repo.root(),
            &WorkingTreeAction::HardReset {
                commit: "HEAD".into(),
            },
        );
        let said = read
            .map(|read| read.refusal)
            .ok()
            .flatten()
            .unwrap_or_default();
        assert!(said.starts_with("Nothing was reset: a"), "{how}: {said}");
    }
}

/// The guide splits a commit so: *Edit*, *Mixed Reset* to the commit before, two commits.
#[test]
fn reset_to_commit__splits_the_commit_at_an_edit_stop() {
    let repo = repo();
    repo.stop("edit");
    ops::reset(repo.root(), "HEAD~1", "mixed").expect("the reset of a split");
    assert_eq!(repo.operation().as_deref(), Some("rebase"));
    ops::commit_changes(repo.root(), "nothing staged", false).expect_err("nothing staged");
    repo.git(&["add", "f.txt"]);
    // git's *Continue* refuses it too, "Please, commit them first".
    let error = ops::continue_operation(repo.root(), "rebase", None).expect_err("not committed");
    assert!(error.to_string().contains("Commit them, then"), "{error}");
    assert_eq!(repo.read("f.txt"), "main\n");
    ops::commit_changes(repo.root(), "first half", false).expect("a commit at the stop");
    repo.write("half.txt", "2\n");
    repo.git(&["add", "half.txt"]);
    ops::commit_changes(repo.root(), "second half", false).expect("another");
    ops::continue_operation(repo.root(), "rebase", None).expect("it goes on");
    assert_eq!(
        repo.git(&["log", "--format=%s", "-4"]),
        "m2\nsecond half\nfirst half\nc0"
    );
}

#[test]
fn operation_banner__nothing_else_starts_while_an_operation_is_stopped() {
    let upstream = repo();
    for how in STOPPED {
        let repo = repo();
        repo.git(&["remote", "add", "origin", upstream.root()]);
        repo.git(&["fetch", "-q"]);
        repo.git(&["branch", "-q", "-u", "origin/clean", "main"]);
        repo.git(&["format-patch", "-q", "-1", "clean", "-o", ".git/pc"]);
        let patch = fs::read_dir(repo.0.join(".git/pc")).unwrap().next();
        let patch = patch.unwrap().unwrap().path();
        let clean = repo.git(&["rev-parse", "clean"]);
        repo.stop(how);
        // With it on, git puts the staged files aside and forgets the merge.
        repo.git(&["config", "rebase.autoStash", "true"]);
        repo.refuses(how, |root| ops::merge(root, "clean"));
        repo.refuses(how, |root| ops::fast_forward(root, "clean"));
        repo.refuses(how, |root| ops::rebase(root, "clean", None));
        repo.refuses(how, |root| ops::cherry_pick(root, &clean));
        repo.refuses(how, |root| {
            ops::cherry_pick_multiple(root, std::slice::from_ref(&clean))
        });
        repo.refuses(how, |root| ops::revert(root, "HEAD"));
        repo.refuses(how, |root| {
            ops::revert_multiple(root, std::slice::from_ref(&clean))
        });
        repo.refuses(how, |root| ops::am_patch(root, &patch, true));
        repo.refuses(how, |root| {
            ops::pull(root, ops::PullMode::Merge, ops::PullOptions::default()).map(drop)
        });
        repo.refuses(how, |root| {
            let options = ops::PullOptions::default();
            ops::pull_from(root, ops::PullMode::Merge, options, "origin", "clean").map(drop)
        });
        if how != "edit" {
            repo.refuses(how, |root| ops::commit_changes(root, "x", true));
            repo.refuses(how, |root| ops::create_fixup_commit(root, "HEAD"));
            repo.refuses(how, |root| ops::create_squash_commit(root, "HEAD", None));
        }
    }
}

#[test]
fn changes_unstage_all__keeps_the_operation_and_its_conflicts() {
    for how in STOPPED {
        let repo = repo();
        repo.stop(how);
        repo.write("g.txt", "mine\n");
        repo.git(&["add", "g.txt"]);
        ops::unstage_all(repo.root()).expect(how);
        assert!(repo.operation().is_some(), "{how}");
        assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "", "{how}");
        assert_eq!(repo.read("g.txt"), "mine\n");
        if how != "edit" {
            assert_eq!(repo.read("f.txt"), "resolved\n", "{how}");
        }
    }
    // With the conflict still there: it stays one, and the merge's message with it.
    let repo = repo();
    repo.try_git(&["merge", "side"]);
    let unmerged = repo.git(&["ls-files", "-u"]);
    assert!(unmerged.contains("f.txt"));
    ops::unstage_all(repo.root()).expect("unstaged");
    assert_eq!(repo.operation().as_deref(), Some("merge"));
    assert_eq!(repo.git(&["ls-files", "-u"]), unmerged);
    assert!(
        repo.read(".git/MERGE_MSG")
            .starts_with("Merge branch 'side'")
    );
    assert!(
        !repo
            .git(&["diff", "--cached", "--name-only"])
            .contains("s1.txt")
    );
    assert_eq!(repo.read("s1.txt"), "s1\n");
}

#[test]
fn operation_skip__is_refused_at_an_edit_stop_and_keeps_the_changes() {
    let repo = repo();
    repo.stop("edit");
    repo.write("g.txt", "mine\n");
    let before = repo.state();
    let error = ops::skip_operation(repo.root(), "rebase").expect_err("nothing to skip");
    let short = repo.git(&["rev-parse", "--short", "REBASE_HEAD"]);
    assert!(
        error.to_string().starts_with(&format!(
            "Nothing to skip: commit {short} is already in the branch"
        )),
        "{error}"
    );
    assert_eq!(repo.state(), before);
    // At a conflict there is one.
    let other = self::repo();
    other.stop("rebase");
    ops::skip_operation(other.root(), "rebase").expect("skipped");
    assert_eq!(other.operation(), None);
    assert_eq!(other.git(&["log", "--format=%s", "-2"]), "m2\ns2");
}

#[test]
fn operation_abort__names_the_commits_made_at_the_stop() {
    let abort = |repo: &Repo| {
        working_tree_preview(
            repo.root(),
            &WorkingTreeAction::LeaveOperation {
                kind: "rebase".into(),
                skip: false,
            },
        )
        .expect("a read")
    };
    let subjects = |read: &WorkingTreePreview| -> Vec<String> {
        read.commits_made
            .iter()
            .map(|commit| commit.split_once(' ').unwrap().1.to_string())
            .collect()
    };
    let repo = repo();
    repo.stop("edit");
    let nothing = abort(&repo);
    assert_eq!(subjects(&nothing), [""; 0]);
    repo.write("mine.txt", "mine\n");
    repo.commit("mine");
    let error = ops::abort_operation_asked(repo.root(), "rebase", &nothing).expect_err("since");
    assert!(
        error
            .to_string()
            .starts_with("Nothing was aborted: a commit"),
        "{error}"
    );
    assert_eq!(repo.operation().as_deref(), Some("rebase"));
    let one = abort(&repo);
    assert_eq!(subjects(&one), ["mine"]);
    // An amended one is named once, as it is now, whatever its subject says.
    repo.git(&["commit", "-q", "--amend", "-m", "mine, better (start)"]);
    repo.write("more.txt", "more\n");
    repo.commit("more");
    let read = abort(&repo);
    assert_eq!(subjects(&read), ["more", "mine, better (start)"]);
    ops::abort_operation_asked(repo.root(), "rebase", &read).expect("aborted");
    assert_eq!(repo.git(&["log", "--format=%s", "-1"]), "m2");
    // The commits of the rebase itself are not: a conflict resolved, continued by CtrlGit, then
    // stopped again.
    let other = self::repo();
    other.git(&["checkout", "-q", "side"]);
    other.write("m2.txt", "of side\n");
    other.commit("s3");
    other.try_git(&["rebase", "main"]);
    other.resolve();
    ops::continue_operation(other.root(), "rebase", None).expect_err("stops at s3");
    assert_eq!(other.git(&["log", "--format=%s", "-1"]), "s2");
    assert_eq!(subjects(&abort(&other)), [""; 0]);
}

#[test]
fn operation_abort__a_reworded_commit_is_not_one_made_at_the_stop() {
    let repo = repo();
    let base = repo.git(&["rev-parse", "main~2"]);
    let step = |rev: &str, action, message: Option<&str>| PlanStep {
        hash: repo.git(&["rev-parse", rev]),
        action,
        message: message.map(str::to_string),
        exec: None,
    };
    let steps = [
        step("main~1", RebaseAction::Reword, Some("m1, reworded")),
        step("main", RebaseAction::Edit, None),
    ];
    ctrlgit_core::interactive_rebase::run_interactive_rebase(
        repo.root(),
        &RebaseTarget::Branch { base: Some(base) },
        &steps,
    )
    .expect("stopped to edit");
    assert_eq!(repo.git(&["log", "--format=%s", "-2"]), "m2\nm1, reworded");
    let read = working_tree_preview(
        repo.root(),
        &WorkingTreeAction::LeaveOperation {
            kind: "rebase".into(),
            skip: false,
        },
    )
    .expect("a read");
    assert_eq!(read.commits_made, [""; 0]);
}

/// The reword of a commit left out goes with it, whether it is skipped or resolved to nothing.
#[test]
fn operation_skip__a_skipped_reword_leaves_the_commit_before_it_alone() {
    for by in ["skip", "continue", "commit"] {
        let repo = repo();
        repo.git(&["checkout", "-q", "-b", "topic", "side"]);
        let step = |rev: &str, action, message: Option<&str>| PlanStep {
            hash: repo.git(&["rev-parse", rev]),
            action,
            message: message.map(str::to_string),
            exec: None,
        };
        let steps = [
            step("side~1", RebaseAction::Reword, Some("reworded")),
            step("side", RebaseAction::Pick, None),
        ];
        let target = RebaseTarget::Onto {
            branch: "topic".into(),
            onto: "main".into(),
            tip: repo.git(&["rev-parse", "main"]),
        };
        ctrlgit_core::interactive_rebase::run_interactive_rebase(repo.root(), &target, &steps)
            .expect_err("a conflict");
        assert!(repo.git(&["ls-files", "-u"]).contains("f.txt"));
        match by {
            "skip" => ops::skip_operation(repo.root(), "rebase").expect(by),
            "continue" => {
                repo.git(&["reset", "-q", "--hard"]);
                ops::continue_operation(repo.root(), "rebase", None).expect(by);
            }
            _ => {
                // Committed by hand at the stop: the commit is there, and its reword with it.
                repo.resolve();
                std::thread::sleep(std::time::Duration::from_millis(1100));
                repo.git(&["commit", "-q", "--no-edit"]);
                ops::continue_operation(repo.root(), "rebase", None).expect(by);
            }
        }
        let log = repo.git(&["log", "--format=%s", "-3"]);
        let expected = if by == "commit" {
            "s2\nreworded\nm2"
        } else {
            "s2\nm2\nm1"
        };
        assert_eq!(log, expected, "{by}");
        assert_eq!(
            repo.git(&["merge-base", "topic", "main"]),
            repo.git(&["rev-parse", "main"])
        );
    }
}

/// `git am` inside a rebase: git's `--abort` and the rest act on the patch, and so does CtrlGit.
#[test]
fn operation_abort__a_patch_inside_a_rebase_is_the_operation_until_it_ends() {
    let repo = repo();
    repo.git(&["format-patch", "-q", "-1", "side~1", "-o", ".git/p"]);
    let patch = fs::read_dir(repo.0.join(".git/p")).unwrap().next();
    let patch = patch.unwrap().unwrap().path();
    repo.stop("edit");
    repo.try_git(&["am", "-3", patch.to_str().unwrap()]);
    assert_eq!(repo.operation().as_deref(), Some("am"));
    let held = ctrlgit_core::git::gitdir::held_branches_in(&repo.0.join(".git"), Some("am"));
    assert_eq!(
        held.iter()
            .map(|held| held.name.as_str())
            .collect::<Vec<_>>(),
        ["main"]
    );
    ops::abort_operation(repo.root(), "am").expect("the patch aborted");
    assert_eq!(repo.operation().as_deref(), Some("rebase"));
    ops::abort_operation(repo.root(), "rebase").expect("the rebase aborted");
    assert_eq!(repo.operation(), None);
    assert_eq!(repo.git(&["branch", "--show-current"]), "main");
}

#[test]
fn changes_discard_all__ends_a_revert_of_several_commits() {
    for how in ["revert", "cherry-pick"] {
        let repo = repo();
        repo.write("f.txt", "later\n");
        repo.commit("m3");
        let (ok, _) = match how {
            "revert" => repo.try_git(&["revert", "--no-edit", "HEAD~2", "HEAD~1"]),
            _ => repo.try_git(&["cherry-pick", "side~1", "side"]),
        };
        assert!(!ok);
        let head = repo.head();
        ops::discard_all(repo.root()).expect(how);
        assert_eq!(repo.operation(), None, "{how}");
        assert_eq!(repo.head(), head);
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
    }
}

#[test]
fn patch_apply__as_a_commit_is_refused_over_a_changed_file_it_touches() {
    let repo = repo();
    repo.git(&["checkout", "-q", "clean"]);
    repo.git(&["format-patch", "-q", "-1", "side~1", "-o", ".git/p"]);
    let patch = fs::read_dir(repo.0.join(".git/p")).unwrap().next();
    let patch = patch.unwrap().unwrap().path();
    repo.write("f.txt", "mine\n");
    let error = ops::am_patch(repo.root(), &patch, false).expect_err("f.txt is changed");
    assert!(
        error
            .to_string()
            .starts_with("Nothing was applied: 'f.txt' has"),
        "{error}"
    );
    assert_eq!(repo.operation(), None);
    assert_eq!(repo.read("f.txt"), "mine\n");
    // A change the patch does not touch is no reason.
    repo.git(&["checkout", "-q", "--", "f.txt"]);
    repo.write("g.txt", "mine\n");
    ops::am_patch(repo.root(), &patch, false).expect("applied");
    assert_eq!(repo.read("g.txt"), "mine\n");
    assert_eq!(repo.git(&["log", "--format=%s", "-1"]), "s1");
}

#[test]
fn submodule_update__is_refused_while_an_operation_is_stopped_in_it() {
    let lib = repo();
    let parent = repo();
    parent.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        "-b",
        "main",
        lib.root(),
        "lib",
    ]);
    parent.commit("lib");
    let sub = Repo(parent.0.join("lib"));
    for (key, value) in [("user.name", "t"), ("user.email", "t@example.invalid")] {
        sub.git(&["config", key, value]);
    }
    let paths = ["lib".to_string()];
    let update = || ops::update_submodules(parent.root(), Some(&paths), true);
    // At the commit recorded the update moves nothing: nothing to refuse.
    sub.try_git(&["merge", "origin/side"]);
    assert_eq!(sub.operation().as_deref(), Some("merge"));
    update().expect("nothing moves");
    assert_eq!(sub.operation().as_deref(), Some("merge"));
    sub.git(&["merge", "--abort"]);
    sub.stop("edit");
    let before = sub.state();
    let error = update().expect_err("a rebase is stopped there");
    assert_eq!(
        error.to_string(),
        "Nothing was updated: a rebase is in progress in submodule 'lib'. Open it and Continue or \
         Abort it first, then update."
    );
    assert_eq!(sub.state(), before);
    std::mem::forget(sub);
}

/// The rebase of `steps` (a revision, its action, a message) of `side`'s commits onto `main`.
fn replay(repo: &Repo, steps: &[(&str, RebaseAction, Option<&str>)]) -> Result<(), AppError> {
    repo.git(&["checkout", "-q", "-B", "topic", steps[steps.len() - 1].0]);
    let steps: Vec<PlanStep> = steps
        .iter()
        .map(|(rev, action, message)| PlanStep {
            hash: repo.git(&["rev-parse", rev]),
            action: *action,
            message: message.map(str::to_string),
            exec: None,
        })
        .collect();
    let target = RebaseTarget::Onto {
        branch: "topic".into(),
        onto: "main".into(),
        tip: repo.git(&["rev-parse", "main"]),
    };
    ctrlgit_core::interactive_rebase::run_interactive_rebase(repo.root(), &target, &steps).map(drop)
}

fn detail(repo: &Repo) -> ctrlgit_core::types::OperationDetail {
    // Nothing staged, nothing in conflict: what the refresh reads then.
    let working = ctrlgit_core::types::WorkingState::default();
    ops::operation_detail_with(repo.root(), repo.operation().as_deref(), &working)
        .expect("an operation")
}

/// git writes `rebase-merge/amend` for a squash or a fixup in conflict too, whose commit is not in
/// the branch (counter-review of phase 1, B1).
#[test]
fn operation_skip__a_fixup_in_conflict_is_skipped_and_never_taken_for_an_edit_stop() {
    for action in [RebaseAction::Fixup, RebaseAction::Squash] {
        let repo = repo();
        // `clean` applies, `clash` meets main's `f.txt`.
        repo.git(&["checkout", "-q", "clean"]);
        repo.write("f.txt", "clash\n");
        repo.commit("clash");
        let _ = replay(
            &repo,
            &[
                ("clean~1", RebaseAction::Pick, None),
                ("clean", action, None),
            ],
        );
        assert!(
            repo.git(&["ls-files", "-u"]).contains("f.txt"),
            "{action:?}"
        );
        assert!(
            repo.0.join(".git/rebase-merge/amend").exists(),
            "{action:?}"
        );
        assert!(!ops::step_applied(repo.root()));
        repo.refuses("reset", |root| ops::reset(root, "HEAD~1", "mixed"));
        repo.refuses("amend", |root| ops::commit_changes(root, "x", true));
        // Discarded: going on leaves it out, which is asked.
        repo.git(&["reset", "-q", "--hard"]);
        repo.write("notes.txt", "a change\n");
        let detail = detail(&repo);
        assert!(
            detail.leaves_commit_out && !detail.step_applied,
            "{detail:?}"
        );
        ops::skip_operation(repo.root(), "rebase").expect("skipped");
        assert_eq!(repo.operation(), None);
        assert_eq!(
            repo.git(&["log", "--format=%s", "-2"]),
            "clean\nm2",
            "{action:?}"
        );
    }
}

/// Committed by hand at the stop, the commit is in the branch: nothing is left out, or to skip.
#[test]
fn operation_skip__a_commit_made_by_hand_at_a_conflict_is_in_the_branch() {
    let repo = repo();
    repo.stop("rebase");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    repo.git(&["commit", "-q", "-m", "m1 by hand"]);
    repo.write("notes.txt", "a change\n");
    let detail = detail(&repo);
    assert!(
        detail.step_applied && !detail.leaves_commit_out,
        "{detail:?}"
    );
    let error = ops::skip_operation(repo.root(), "rebase").expect_err("nothing to skip");
    assert!(error.to_string().starts_with("Nothing to skip"), "{error}");
    ops::continue_operation(repo.root(), "rebase", None).expect("it goes on");
    assert_eq!(
        repo.git(&["log", "--format=%s", "-3"]),
        "m2\nm1 by hand\ns2"
    );
}

/// The amend of an `exec` of the plan, in the second of the conflict after it, is not the commit the
/// rebase stopped at made by hand (second look, N1).
#[test]
fn operation_skip__an_exec_that_amends_just_before_a_conflict_is_not_a_commit_by_hand() {
    for action in [RebaseAction::Fixup, RebaseAction::Pick] {
        let repo = repo();
        repo.git(&["checkout", "-q", "clean"]);
        repo.write("f.txt", "clash\n");
        repo.commit("clash");
        repo.git(&["checkout", "-q", "-B", "topic"]);
        let step = |rev: &str, action, exec: Option<&str>| PlanStep {
            hash: repo.git(&["rev-parse", rev]),
            action,
            message: None,
            exec: exec.map(str::to_string),
        };
        let steps = [
            step(
                "clean~1",
                RebaseAction::Pick,
                Some("git commit -q --amend -m by-the-plan"),
            ),
            step("clean", action, None),
        ];
        let target = RebaseTarget::Onto {
            branch: "topic".into(),
            onto: "main".into(),
            tip: repo.git(&["rev-parse", "main"]),
        };
        let _ =
            ctrlgit_core::interactive_rebase::run_interactive_rebase(repo.root(), &target, &steps);
        assert!(
            repo.git(&["ls-files", "-u"]).contains("f.txt"),
            "{action:?}"
        );
        assert!(!ops::step_applied(repo.root()), "{action:?}");
        repo.git(&["reset", "-q", "--hard"]);
        assert!(detail(&repo).leaves_commit_out, "{action:?}");
        ops::skip_operation(repo.root(), "rebase").expect("skipped");
        assert_eq!(repo.git(&["log", "--format=%s", "-2"]), "by-the-plan\nm2");
    }
}

/// Committed by hand at a squash, then something else staged: said and offered as at an *Edit*
/// stop, where git's *Continue* refuses it (second look, N3).
#[test]
fn operation_continue_operation__staged_after_a_squash_made_by_hand_is_committed_first() {
    let repo = repo();
    repo.git(&["checkout", "-q", "clean"]);
    repo.write("f.txt", "clash\n");
    repo.commit("clash");
    let _ = replay(
        &repo,
        &[
            ("clean~1", RebaseAction::Pick, None),
            ("clean", RebaseAction::Squash, None),
        ],
    );
    repo.resolve();
    repo.git(&["commit", "-q", "--amend", "-m", "both"]);
    repo.write("g.txt", "more\n");
    repo.git(&["add", "g.txt"]);
    let working = ctrlgit_core::types::WorkingState {
        staged: vec![ctrlgit_core::types::FileChange {
            status: "M".into(),
            path: "g.txt".into(),
            old_path: None,
        }],
        ..Default::default()
    };
    let detail = ops::operation_detail_with(repo.root(), Some("rebase"), &working).unwrap();
    assert!(detail.step_applied && detail.commit_split, "{detail:?}");
    ops::continue_operation(repo.root(), "rebase", None).expect_err("commit it first");
    ops::commit_changes(repo.root(), "more", false).expect("committed at the stop");
    ops::continue_operation(repo.root(), "rebase", None).expect("it ends");
    assert_eq!(repo.git(&["log", "--format=%s", "-3"]), "more\nboth\nm2");
}

/// A commit of a series that a changed file kept from starting: git's *Continue* leaves it out and
/// says nothing (second look, N2). Refused, and *Skip* is the way that says so.
#[test]
fn operation_continue_operation__never_leaves_out_a_commit_of_a_series_in_silence() {
    let repo = repo();
    repo.write("g.txt", "g3\n");
    repo.commit("m3");
    repo.write("n.txt", "n\n");
    repo.commit("m4");
    repo.write("g.txt", "mine\n");
    assert!(!repo.try_git(&["revert", "--no-edit", "HEAD", "HEAD~1"]).0);
    ops::stash_push(repo.root(), None, false, None).expect("a stash");
    let error = ops::continue_operation(repo.root(), "revert", None).expect_err("not applied");
    assert!(
        error
            .to_string()
            .starts_with("Nothing was continued: commit"),
        "{error}"
    );
    assert_eq!(repo.operation().as_deref(), Some("revert"));
    ops::skip_operation(repo.root(), "revert").expect("skipped");
    assert_eq!(repo.operation(), None);
    assert_eq!(repo.git(&["log", "--format=%s", "-1"]), "Revert \"m4\"");
    // One committed by hand is made: the series goes on.
    let other = self::repo();
    assert!(!other.try_git(&["cherry-pick", "side~1", "side"]).0);
    other.resolve();
    other.git(&["commit", "-q", "--no-edit"]);
    ops::continue_operation(other.root(), "cherry-pick", None).expect("it goes on");
    assert_eq!(other.git(&["log", "--format=%s", "-2"]), "s2\ns1");
}

/// A revert a hook refused is staged and waits for its commit, with no `REVERT_HEAD`: *Continue*
/// commits it, and a stash would take it away.
#[cfg(unix)]
#[test]
fn operation_continue_operation__a_series_of_reverts_a_hook_stopped_goes_on() {
    for without_hooks in [false, true] {
        let repo = repo();
        let hook = repo.0.join(".git/hooks/prepare-commit-msg");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        common::write_executable(&hook, "#!/bin/sh\nexit 1\n");
        let commits = ["HEAD", "HEAD~1"].map(|rev| repo.git(&["rev-parse", rev]));
        ops::revert_multiple(repo.root(), &commits).expect_err("the hook refuses it");
        assert_eq!(repo.operation().as_deref(), Some("revert"));
        repo.refuses("stash", |root| ops::stash_push(root, None, false, None));
        let message = Some("Revert m2, by the panel");
        if without_hooks {
            ops::continue_operation_without_hooks(repo.root(), "revert", message)
        } else {
            fs::remove_file(&hook).unwrap();
            ops::continue_operation(repo.root(), "revert", message)
        }
        .expect("the series ends");
        assert_eq!(repo.operation(), None);
        assert_eq!(
            repo.git(&["log", "--format=%s", "-2"]),
            "Revert \"m1\"\nRevert m2, by the panel"
        );
    }
}

/// Only a stash of everything may be followed by a discard of what is left (counter-review, B2).
#[cfg(unix)]
#[test]
fn stash_save__of_chosen_files_never_says_that_the_rest_may_be_discarded() {
    use std::os::unix::fs::PermissionsExt;
    let paths = ["dir/b.txt".to_string()];
    for (what, chosen, staged) in [("files", Some(&paths[..]), false), ("staged", None, true)] {
        let repo = repo();
        fs::create_dir(repo.0.join("dir")).unwrap();
        repo.write("dir/b.txt", "b\n");
        repo.commit("dir");
        repo.write("dir/b.txt", "changed\n");
        repo.write("g.txt", "not in the stash\n");
        repo.git(&["add", "dir/b.txt"]);
        let folder = repo.0.join("dir");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        let said = ops::stash_push(repo.root(), chosen, staged, None);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        let said = said.expect_err(what).to_string();
        assert!(
            said.contains("whole only in the stash (stash@{0})"),
            "{what}: {said}"
        );
        assert!(
            !said.contains("discard") && !said.contains("All your changes"),
            "{what}: {said}"
        );
        assert_eq!(repo.git(&["show", "stash@{0}:g.txt"]), "g");
    }
}

/// A discard that was refused ends nothing (counter-review, I1).
#[test]
fn changes_discard_all__refused_leaves_the_series_where_it_was() {
    let repo = repo();
    repo.write("f.txt", "later\n");
    repo.commit("m3");
    assert!(!repo.try_git(&["revert", "--no-edit", "HEAD~2", "HEAD~1"]).0);
    repo.resolve();
    repo.git(&["commit", "-q", "--no-edit"]);
    assert_eq!(repo.operation().as_deref(), Some("revert"));
    repo.write("g.txt", "mine\n");
    let nothing = WorkingTreePreview::default();
    ops::discard_all_asked(repo.root(), &nothing).expect_err("changed since the question");
    assert_eq!(repo.operation().as_deref(), Some("revert"));
    assert_eq!(repo.read("g.txt"), "mine\n");
    // Between two commits of a series git forgets nothing with a stash, and says to make one.
    ops::stash_push(repo.root(), None, false, None).expect("a stash between two commits");
    assert_eq!(repo.operation().as_deref(), Some("revert"));
}

/// A hook that changes the message of a reword does not make it a commit made by hand, nor its
/// message go to another commit (counter-review, I2).
#[cfg(unix)]
#[test]
fn operation_abort__a_reword_a_hook_changed_is_still_the_rebases() {
    let repo = repo();
    repo.git(&["checkout", "-q", "clean"]);
    repo.write("f.txt", "clean\n");
    repo.commit("clash");
    let hook = repo.0.join(".git/hooks/prepare-commit-msg");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    common::write_executable(&hook, "#!/bin/sh\necho 'Signed-off-by: t' >> \"$1\"\n");
    let _ = replay(
        &repo,
        &[
            ("clean~1", RebaseAction::Reword, Some("first, reworded")),
            ("clean", RebaseAction::Reword, Some("clash, reworded")),
        ],
    );
    assert!(repo.git(&["ls-files", "-u"]).contains("f.txt"));
    let read = working_tree_preview(
        repo.root(),
        &WorkingTreeAction::LeaveOperation {
            kind: "rebase".into(),
            skip: false,
        },
    )
    .expect("a read");
    assert_eq!(read.commits_made, [""; 0]);
    repo.git(&["reset", "-q", "--hard"]);
    ops::continue_operation(repo.root(), "rebase", None).expect("it ends");
    assert!(
        repo.git(&["log", "--format=%s", "-2"])
            .starts_with("first, reworded")
    );
}

/// A commit the plan only fast-forwards to was made long before the rebase.
#[test]
fn operation_abort__a_commit_fast_forwarded_to_is_not_one_made_during_the_rebase() {
    let repo = repo();
    repo.git(&["checkout", "-q", "-b", "older", "clean~1"]);
    let steps = [
        ("clean", RebaseAction::Pick),
        ("side~1", RebaseAction::Edit),
    ]
    .map(|(rev, action)| PlanStep {
        hash: repo.git(&["rev-parse", rev]),
        action,
        message: None,
        exec: None,
    });
    ctrlgit_core::interactive_rebase::run_interactive_rebase(
        repo.root(),
        &RebaseTarget::OntoHead,
        &steps,
    )
    .expect("stopped to edit");
    let read = working_tree_preview(
        repo.root(),
        &WorkingTreeAction::LeaveOperation {
            kind: "rebase".into(),
            skip: false,
        },
    )
    .expect("a read");
    assert_eq!(read.commits_made, [""; 0]);
}

#[test]
fn changes_unstage_all__works_for_a_patch_on_a_branch_with_no_commit() {
    let repo = repo();
    repo.git(&["format-patch", "-q", "-1", "side~1", "-o", ".git/p"]);
    let patch = fs::read_dir(repo.0.join(".git/p")).unwrap().next();
    let patch = patch.unwrap().unwrap().path();
    repo.git(&["checkout", "-q", "--orphan", "new"]);
    repo.git(&["rm", "-rfq", "."]);
    repo.try_git(&["am", patch.to_str().unwrap()]);
    assert_eq!(repo.operation().as_deref(), Some("am"));
    repo.write("mine.txt", "mine\n");
    repo.git(&["add", "mine.txt"]);
    ops::unstage_all(repo.root()).expect("unstaged");
    assert_eq!(repo.git(&["ls-files"]), "");
    assert_eq!(repo.operation().as_deref(), Some("am"));
}

/// What the matrix of git's own commands says (2.35.8 and 2.56): the premise of the refusals.
#[test]
fn operation_banner__git_itself_forgets_a_merge_with_a_reset_or_a_stash() {
    for args in [&["reset"][..], &["stash"], &["stash", "--staged"]] {
        let repo = repo();
        repo.stop("merge");
        repo.git(args);
        assert_eq!(repo.operation(), None, "git {args:?}");
    }
}

/// A `git status` over a file another program keeps for itself leaves it in the index as changed,
/// and git's own *abort* refuses for good ("not uptodate"), the file closed or not. CtrlGit's reads
/// what goes first, which refreshes the index (OPERATION-W1).
#[cfg(windows)]
#[test]
fn operation_abort__goes_back_after_a_status_over_a_file_held_open() {
    use std::os::windows::fs::OpenOptionsExt;
    let second = || std::thread::sleep(std::time::Duration::from_millis(1100));
    for by_ctrlgit in [false, true] {
        let repo = repo();
        // As the system's settings of Git for Windows have it: without it git goes back.
        repo.git(&["config", "core.fscache", "true"]);
        repo.git(&["checkout", "-q", "side"]);
        repo.write("g.txt", "g of side\n");
        repo.commit("s3");
        repo.git(&["checkout", "-q", "main"]);
        second();
        assert!(!repo.try_git(&["merge", "side"]).0);
        second();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(repo.0.join("g.txt"))
            .expect("hold the file");
        repo.try_git(&["status", "--porcelain"]);
        drop(held);
        if by_ctrlgit {
            ops::abort_operation(repo.root(), "merge").expect("aborted");
            assert_eq!(repo.operation(), None);
            assert_eq!(repo.read("g.txt"), "g\n");
        } else {
            let (ok, said) = repo.try_git(&["merge", "--abort"]);
            assert!(
                !ok,
                "git goes back now: this test no longer shows anything ({said})"
            );
        }
    }
}
