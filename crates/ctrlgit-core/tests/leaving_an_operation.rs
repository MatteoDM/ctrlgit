//! *Abort* and *Skip* of a merge, a cherry-pick, a revert, a rebase or a `git am` in progress: what
//! git throws away that is not the operation's is read first, named, and moved to the bin; and
//! nothing is named or refused that git does not touch. Then the same on generated repositories,
//! against git itself run in a copy.
//!
//! `CTRLGIT_LEAVING_CASES` and `CTRLGIT_LEAVING_SEED` run more generated cases, or one again.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::git::gitdir::detect_operation;
use ctrlgit_core::ops::{
    WorkingTreeAction, WorkingTreePreview, abort_operation, abort_operation_asked,
    skip_operation_asked, working_tree_preview,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

static NEXT: AtomicU64 = AtomicU64::new(0);
/// The bin's switch and its stand-in folder are one for the process: the tests take turns.
static BIN: Mutex<()> = Mutex::new(());

fn bin(on: bool) -> MutexGuard<'static, ()> {
    let turn = BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
    ctrlgit_core::trash::set_discard_to_trash(on);
    turn
}

/// The contents of the files the bin holds.
fn binned() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut pending = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                pending.push(entry.path());
            } else {
                found.insert(fs::read_to_string(entry.path()).unwrap());
            }
        }
    }
    found
}

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const LINES: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";

impl Repo {
    /// `main` and `side` disagree on `clash.txt` and both change `both.txt` in other places; `side`
    /// adds `theirs.txt`. `mine*.txt` are touched by neither.
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_leaving_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let repo = Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap());
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit"]);
        repo.git(&["config", "user.email", "ctrlgit@example.invalid"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        for name in ["clash.txt", "both.txt", "mine.txt", "mine2.txt"] {
            repo.write(name, LINES);
        }
        repo.commit("base");
        repo.git(&["checkout", "-q", "-b", "side"]);
        repo.write("clash.txt", &LINES.replace("5\n", "side\n"));
        repo.write("both.txt", &LINES.replace("1\n", "side\n"));
        repo.write("theirs.txt", "theirs\n");
        repo.commit("side");
        repo.write("later.txt", "later\n");
        repo.commit("side later");
        repo.git(&["checkout", "-q", "main"]);
        repo.write("clash.txt", &LINES.replace("5\n", "main\n"));
        repo.write("both.txt", &LINES.replace("9\n", "main\n"));
        repo.commit("main");
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.join(path), text).unwrap();
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    fn try_git(&self, args: &[&str]) -> (bool, String) {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .env("GIT_EDITOR", "true")
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (
            out.status.success(),
            String::from_utf8_lossy(&text).into_owned(),
        )
    }

    fn git(&self, args: &[&str]) -> String {
        let (ok, out) = self.try_git(args);
        assert!(ok, "git {args:?}: {out}");
        out
    }

    /// Stops `how` at the conflict in `clash.txt`; the kind of the operation.
    fn stop(&self, how: &str) -> &'static str {
        let kind = match how {
            "merge" => {
                self.try_git(&["merge", "side"]);
                "merge"
            }
            "pick" => {
                self.try_git(&["cherry-pick", "side~1"]);
                "cherry-pick"
            }
            // The first is applied, the second stops: *Abort* goes back over a commit made.
            "pick several" => {
                self.git(&["checkout", "-q", "-b", "more", "side"]);
                self.write("clash.txt", &LINES.replace("5\n", "more\n"));
                self.commit("more");
                self.git(&["checkout", "-q", "main"]);
                self.try_git(&["cherry-pick", "side", "more"]);
                "cherry-pick"
            }
            "revert" => {
                self.write("clash.txt", &LINES.replace("5\n", "again\n"));
                self.commit("again");
                self.try_git(&["revert", "--no-edit", "HEAD~1"]);
                "revert"
            }
            "rebase" => {
                self.try_git(&["rebase", "side"]);
                "rebase"
            }
            "am" => {
                self.git(&["format-patch", "-q", "-1", "side~1", "-o", ".git/patches"]);
                let patch = fs::read_dir(self.0.join(".git/patches"))
                    .unwrap()
                    .next()
                    .unwrap()
                    .unwrap();
                self.try_git(&["am", "-3", patch.path().to_str().unwrap()]);
                "am"
            }
            _ => unreachable!("{how}"),
        };
        assert_eq!(
            ctrlgit_core::git::gitdir::detect_operation(&self.0).as_deref(),
            Some(kind),
            "{how}"
        );
        assert_eq!(
            self.git(&["diff", "--name-only", "--diff-filter=U"]).trim(),
            "clash.txt"
        );
        kind
    }

    fn preview(&self, kind: &str, skip: bool) -> WorkingTreePreview {
        let action = WorkingTreeAction::LeaveOperation {
            kind: kind.into(),
            skip,
        };
        working_tree_preview(self.root(), &action).expect("the read")
    }

    fn leave(&self, kind: &str, skip: bool) -> Result<bool, AppError> {
        let shown = self.preview(kind, skip);
        if skip {
            skip_operation_asked(self.root(), kind, &shown)
        } else {
            abort_operation_asked(self.root(), kind, &shown)
        }
    }

    /// Every file but those of `.git`.
    fn files(&self) -> BTreeMap<String, String> {
        fs::read_dir(&self.0)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name() != ".git")
            .map(|entry| {
                (
                    entry.file_name().to_string_lossy().into_owned(),
                    fs::read_to_string(entry.path()).unwrap_or_default(),
                )
            })
            .collect()
    }
}

const EVERY_STOP: [&str; 6] = ["merge", "pick", "pick several", "revert", "rebase", "am"];

fn ways(how: &str) -> &'static [bool] {
    // A merge has no commit to skip.
    if how == "merge" {
        &[false]
    } else {
        &[false, true]
    }
}

#[test]
fn operation_abort__what_was_staged_meanwhile_is_named_and_goes_to_the_bin() {
    let _turn = bin(true);
    for how in EVERY_STOP {
        for skip in ways(how) {
            let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
            let repo = Repo::new();
            let kind = repo.stop(how);
            repo.write("mine.txt", "my work\n");
            repo.write("new.txt", "my new file\n");
            repo.git(&["add", "mine.txt", "new.txt"]);
            let shown = repo.preview(kind, *skip);
            assert_eq!(shown.lost, ["mine.txt", "new.txt"], "{how} {skip}");
            assert!(shown.said_the_bin() && shown.refusal.is_none());
            assert!(repo.leave(kind, *skip).expect(how), "the bin took them");
            assert_eq!(repo.read("mine.txt").as_deref(), Some(LINES), "{how}");
            assert_eq!(repo.read("new.txt"), None, "{how}");
            let expected = ["my new file\n", "my work\n"].map(str::to_string);
            assert_eq!(binned(), BTreeSet::from(expected), "{how} {skip}");
        }
    }
}

/// Nothing of the user's: nothing is named, no bin, the operation ends as with git alone. The files
/// the operation merged by itself, and its conflict resolved and staged, are its own.
#[test]
fn operation_abort__names_nothing_when_only_the_operation_changed_files() {
    let _turn = bin(true);
    for how in EVERY_STOP {
        for skip in ways(how) {
            for resolved in [false, true] {
                let repo = Repo::new();
                let kind = repo.stop(how);
                if resolved {
                    repo.write("clash.txt", "resolved\n");
                    repo.git(&["add", "clash.txt"]);
                }
                let shown = repo.preview(kind, *skip);
                assert_eq!(
                    shown,
                    WorkingTreePreview::default(),
                    "{how} {skip} resolved: {resolved}"
                );
                repo.leave(kind, *skip).expect(how);
                assert!(ctrlgit_core::git::gitdir::detect_operation(&repo.0).is_none());
                assert_eq!(repo.git(&["status", "--porcelain"]), "", "{how} {skip}");
            }
        }
    }
}

/// What is not staged: git keeps it but in a rebase, which throws it away.
#[test]
fn operation_abort__changes_not_staged_are_named_only_for_a_rebase() {
    let _turn = bin(true);
    for how in EVERY_STOP {
        for skip in ways(how) {
            let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
            let repo = Repo::new();
            let kind = repo.stop(how);
            repo.write("mine.txt", "my work\n");
            repo.write("new.txt", "untracked\n");
            let shown = repo.preview(kind, *skip);
            repo.leave(kind, *skip).expect(how);
            assert_eq!(repo.read("new.txt").as_deref(), Some("untracked\n"));
            if how == "rebase" {
                assert_eq!(shown.lost, ["mine.txt"], "{how} {skip}");
                assert_eq!(binned(), BTreeSet::from(["my work\n".to_string()]));
            } else {
                assert_eq!(shown, WorkingTreePreview::default(), "{how} {skip}");
                assert_eq!(repo.read("mine.txt").as_deref(), Some("my work\n"));
                assert!(binned().is_empty());
            }
        }
    }
}

/// With the bin off the question names the same files, and says they are lost; git runs.
#[test]
fn operation_abort__with_the_bin_off_the_files_are_named_all_the_same() {
    let _turn = bin(false);
    let repo = Repo::new();
    let kind = repo.stop("revert");
    repo.write("mine.txt", "my work\n");
    repo.git(&["add", "mine.txt"]);
    let shown = repo.preview(kind, false);
    assert_eq!(shown.lost, ["mine.txt"]);
    assert!(!shown.said_the_bin());
    assert!(!repo.leave(kind, false).expect("aborted"));
    assert_eq!(repo.read("mine.txt").as_deref(), Some(LINES));
    assert!(binned().is_empty());
}

/// Staged since the question: refused, and nothing moves.
#[test]
fn operation_abort__refuses_what_was_staged_since_the_question() {
    let _turn = bin(true);
    let repo = Repo::new();
    let kind = repo.stop("merge");
    let shown = repo.preview(kind, false);
    repo.write("mine.txt", "my work\n");
    repo.git(&["add", "mine.txt"]);
    let status = repo.git(&["status", "--porcelain"]);
    let why = abort_operation_asked(repo.root(), kind, &shown)
        .expect_err("refused")
        .to_string();
    assert!(why.starts_with("Nothing was aborted"), "{why}");
    assert!(why.contains("'mine.txt'"), "{why}");
    assert_eq!(repo.git(&["status", "--porcelain"]), status);
    assert!(binned().is_empty());
}

/// A file staged and changed again: git refuses to go back over it, and so does the question,
/// before the bin takes the others.
#[test]
fn operation_abort__a_file_staged_and_changed_again_refuses_it_as_git_does() {
    let _turn = bin(true);
    for how in ["merge", "pick", "revert", "am"] {
        let repo = Repo::new();
        let kind = repo.stop(how);
        repo.write("mine.txt", "staged\n");
        repo.write("mine2.txt", "staged too\n");
        repo.git(&["add", "mine.txt", "mine2.txt"]);
        repo.write("mine.txt", "changed again\n");
        let refusal = repo.preview(kind, false).refusal.expect("refused");
        assert!(refusal.contains("'mine.txt' has changes"), "{refusal}");
        let before = repo.files();
        abort_operation(repo.root(), kind).expect_err("refused");
        assert_eq!(repo.files(), before);
        assert!(binned().is_empty(), "{how}");
        let command = if kind == "cherry-pick" {
            "cherry-pick"
        } else {
            kind
        };
        assert!(!repo.try_git(&[command, "--abort"]).0, "{how}: git too");
    }
}

/// Ended in a terminal since: nothing is the operation's to throw away, and nothing goes.
#[test]
fn operation_abort__an_operation_ended_meanwhile_throws_nothing_away() {
    let _turn = bin(true);
    let repo = Repo::new();
    let kind = repo.stop("merge");
    repo.git(&["merge", "--abort"]);
    repo.write("mine.txt", "my work\n");
    repo.git(&["add", "mine.txt"]);
    assert_eq!(repo.preview(kind, false), WorkingTreePreview::default());
    abort_operation(repo.root(), kind).expect_err("no merge to abort");
    assert_eq!(repo.read("mine.txt").as_deref(), Some("my work\n"));
    assert!(binned().is_empty());
}

/// Several commits picked and `HEAD` moved by hand since: git ends the operation and rewinds
/// nothing, so nothing is named nor moved.
#[test]
fn operation_abort__names_nothing_when_git_does_not_go_back() {
    let _turn = bin(true);
    let repo = Repo::new();
    let kind = "cherry-pick";
    // Stops at the first of two; committed by hand, the second is still to pick.
    repo.try_git(&["cherry-pick", "side~1", "side"]);
    repo.write("clash.txt", "resolved\n");
    repo.git(&["add", "clash.txt"]);
    repo.git(&["commit", "-q", "-m", "by hand"]);
    repo.write("mine.txt", "my work\n");
    repo.git(&["add", "mine.txt"]);
    assert_eq!(repo.preview(kind, false), WorkingTreePreview::default());
    repo.leave(kind, false).expect("ended");
    assert_eq!(repo.read("mine.txt").as_deref(), Some("my work\n"));
    assert!(binned().is_empty());
}

/// The version only the index holds, its file gone from the disk: named apart, as it goes.
#[test]
fn operation_abort__a_version_only_staged_is_named_apart() {
    let _turn = bin(true);
    let repo = Repo::new();
    let kind = repo.stop("merge");
    repo.write("new.txt", "only staged\n");
    repo.git(&["add", "new.txt"]);
    fs::remove_file(repo.0.join("new.txt")).unwrap();
    let shown = repo.preview(kind, false);
    assert_eq!(shown.lost, [""; 0]);
    assert_eq!(shown.lost_staged, ["new.txt"]);
}

/// A file git does not track where it writes one back: git refuses to go back, so the bin takes
/// nothing. One git ignores there it writes over: named, and in the bin.
#[test]
fn operation_abort__a_file_not_tracked_in_the_way_refuses_it_before_the_bin() {
    let _turn = bin(true);
    for (how, skip) in [("merge", false), ("rebase", false), ("rebase", true)] {
        for ignored in [false, true] {
            let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
            let repo = Repo::new();
            let kind = repo.stop(how);
            repo.write("mine.txt", "my work\n");
            repo.git(&["add", "mine.txt"]);
            repo.git(&["rm", "-q", "--cached", "mine2.txt"]);
            repo.write("mine2.txt", "not tracked\n");
            if ignored {
                fs::write(repo.0.join(".git/info/exclude"), "mine2.txt\n").unwrap();
            }
            let shown = repo.preview(kind, skip);
            if ignored {
                assert_eq!(shown.lost, ["mine.txt", "mine2.txt"], "{how}: {shown:?}");
                repo.leave(kind, skip).expect("left");
                let expected = ["my work\n", "not tracked\n"].map(str::to_string);
                assert_eq!(binned(), BTreeSet::from(expected));
                continue;
            }
            let refusal = shown.refusal.expect("refused");
            assert!(refusal.contains("'mine2.txt' is not tracked"), "{refusal}");
            let before = repo.files();
            abort_operation(repo.root(), kind).expect_err("refused");
            assert_eq!(repo.files(), before);
            assert!(binned().is_empty(), "{how}");
        }
    }
}

/// What the step made is not the user's, whichever parent of a merge it was compared with, for
/// the first commit of a branch, and with a file deleted on one side, which an older git's patch
/// does not take.
#[test]
fn operation_abort__what_any_step_made_is_not_named() {
    let _turn = bin(true);
    let steps: [(&str, &[&str]); 4] = [
        ("cherry-pick", &["cherry-pick", "-m", "2", "joined"]),
        ("cherry-pick", &["cherry-pick", "first"]),
        ("revert", &["revert", "--no-edit", "-m", "2", "joined"]),
        ("cherry-pick", &["cherry-pick", "deletes"]),
    ];
    for (kind, step) in steps {
        let repo = Repo::new();
        // `joined`: a merge that changes the end of `both.txt` against its second parent.
        repo.git(&["checkout", "-q", "-b", "joined", "main"]);
        repo.write("clash.txt", &LINES.replace("5\n", "joined\n"));
        repo.write("both.txt", &LINES.replace("9\n", "joined\n"));
        repo.write("added.txt", "joined\n");
        repo.commit("on joined");
        repo.git(&["merge", "-q", "-Xours", "--no-edit", "side"]);
        // `first`: a commit with no parent.
        repo.git(&["checkout", "-q", "--orphan", "first"]);
        repo.git(&["rm", "-rfq", "."]);
        repo.write("clash.txt", "first\n");
        repo.write("of-first.txt", "first\n");
        repo.commit("first");
        // `deletes`: changes a file `here` has not, and two more.
        repo.git(&["checkout", "-q", "-b", "deletes", "main"]);
        repo.write("mine2.txt", "deletes\n");
        repo.write("both.txt", &LINES.replace("9\n", "deletes\n"));
        repo.write("added.txt", "deletes\n");
        repo.commit("on deletes");
        repo.git(&["checkout", "-q", "-B", "here", "main"]);
        if step.contains(&"deletes") {
            repo.git(&["rm", "-q", "mine2.txt"]);
        }
        repo.write("clash.txt", &LINES.replace("5\n", "here\n"));
        repo.write("both.txt", &LINES.replace("1\n", "here\n"));
        repo.commit("on here");
        if kind == "revert" {
            repo.git(&["merge", "-q", "-Xours", "--no-edit", "joined"]);
            repo.write("clash.txt", &LINES.replace("5\n", "later\n"));
            repo.commit("later");
        }
        let (went_on, said) = repo.try_git(step);
        assert!(!went_on, "{step:?}: {said}");
        let shown = repo.preview(kind, false);
        assert_eq!(shown, WorkingTreePreview::default(), "{step:?}");
        repo.write("mine.txt", "my work\n");
        repo.git(&["add", "mine.txt"]);
        let shown = repo.preview(kind, false);
        assert_eq!(shown.lost, ["mine.txt"], "{step:?}");
    }
}

/// A skip that goes on and stops at the next commit did skip: git's error stays git's.
#[test]
fn operation_skip__one_that_stops_at_the_next_commit_is_no_failed_discard() {
    let _turn = bin(true);
    let repo = Repo::new();
    repo.git(&["checkout", "-q", "-b", "two", "main"]);
    repo.write("clash.txt", &LINES.replace("5\n", "two\n"));
    repo.commit("two");
    let kind = repo.stop("rebase");
    repo.write("mine.txt", "my work\n");
    repo.git(&["add", "mine.txt"]);
    let error = repo.leave(kind, true).expect_err("the next conflict");
    assert!(matches!(error, AppError::GitError(_)), "{error}");
    assert!(!error.to_string().contains("Trash took"), "{error}");
    assert_eq!(binned(), BTreeSet::from(["my work\n".to_string()]));
    assert_eq!(
        repo.git(&["diff", "--name-only", "--diff-filter=U"]).trim(),
        "clash.txt"
    );
}

// ---------------------------------------------------------------------------------------------
// Generated.
// ---------------------------------------------------------------------------------------------

/// A small generator of our own: the same cases for the same seed.
struct Dice(u64);

impl Dice {
    fn throw(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) % sides
    }
}

/// What git leaves when it is stopped just after its autostash, before it wrote what it rebases:
/// `rebase-merge` (`rebase-apply` with `rebase.backend = apply`) with the autostash alone, or
/// nothing, and the files as in the last commit.
fn a_rebase_half_made(repo: &Repo, folder: &str, autostash: bool) {
    let folder = repo.0.join(".git").join(folder);
    fs::create_dir_all(&folder).unwrap();
    if autostash {
        repo.write("mine.txt", "my changes\n");
        let stash = repo.git(&["stash", "create"]);
        fs::write(folder.join("autostash"), stash.trim_end()).unwrap();
        repo.git(&["reset", "-q", "--hard"]);
    }
}

/// No git ends such a rebase but with `--quit`: every checkout was refused, and *Abort*, *Continue*
/// and *Skip* failed (review of 0.35, B1).
#[test]
fn operation_abort__a_rebase_stopped_before_it_began_ends_and_its_changes_are_in_the_stash() {
    let _turn = bin(true);
    for asked in [true, false] {
        for (folder, autostash) in [
            ("rebase-merge", true),
            ("rebase-merge", false),
            ("rebase-apply", true),
        ] {
            let case = format!("asked {asked}, {folder}, autostash {autostash}");
            let repo = Repo::new();
            a_rebase_half_made(&repo, folder, autostash);
            assert_eq!(detect_operation(&repo.0).as_deref(), Some("rebase"));
            let (head, files) = (repo.git(&["rev-parse", "HEAD"]), repo.files());
            ctrlgit_core::ops::checkout(repo.root(), "side").expect_err("a rebase is there");
            let ended = if asked {
                let shown = repo.preview("rebase", false);
                assert!(shown.half_made_rebase && shown.lost.is_empty(), "{case}");
                abort_operation_asked(repo.root(), "rebase", &shown).map(|_| ())
            } else {
                abort_operation(repo.root(), "rebase")
            };
            if autostash {
                let said = ended.expect_err(&case).to_string();
                assert!(ctrlgit_core::ops::is_partly_done(&said), "{case}: {said}");
                assert!(said.contains("are in the stash"), "{case}: {said}");
                let stashed = repo.git(&["show", "stash@{0}:mine.txt"]);
                assert_eq!(stashed, "my changes\n", "{case}");
            } else {
                ended.expect(&case);
            }
            assert_eq!(repo.git(&["rev-parse", "HEAD"]), head, "{case}");
            assert_eq!(repo.files(), files, "{case}");
            assert_eq!(detect_operation(&repo.0), None, "{case}");
            ctrlgit_core::ops::checkout(repo.root(), "side").expect(&case);
        }
    }
}

/// With `rebase.backend = apply` git writes what it goes back to only once it stops by itself:
/// stopped before, it is on the way, with no branch checked out, and *Abort* says so.
#[test]
fn operation_abort__a_rebase_stopped_on_the_way_says_that_no_branch_is_checked_out() {
    let _turn = bin(true);
    for autostash in [true, false] {
        let repo = Repo::new();
        a_rebase_half_made(&repo, "rebase-apply", autostash);
        fs::write(repo.0.join(".git/rebase-apply/rebasing"), "").unwrap();
        repo.git(&["checkout", "-q", "--detach", "side"]);
        let main = repo.git(&["rev-parse", "main"]);
        assert_eq!(detect_operation(&repo.0).as_deref(), Some("rebase"));
        let said = repo.leave("rebase", false).expect_err("said").to_string();
        assert!(ctrlgit_core::ops::is_partly_done(&said), "{said}");
        assert!(said.contains("o branch is checked out"), "{said}");
        assert_eq!(said.contains("are in the stash"), autostash, "{said}");
        assert_eq!(repo.git(&["rev-parse", "main"]), main);
        let stashes = repo.git(&["stash", "list"]).lines().count();
        assert_eq!(stashes, usize::from(autostash));
        ctrlgit_core::ops::checkout(repo.root(), "main").expect("nothing is in progress");
    }
}

/// Git only says "could not read '.git/rebase-merge/head-name'".
#[test]
fn operation_skip__a_rebase_stopped_before_it_began_says_that_abort_ends_it() {
    let repo = Repo::new();
    a_rebase_half_made(&repo, "rebase-merge", true);
    assert!(repo.preview("rebase", true).refusal.is_some());
    let detail = ctrlgit_core::ops::operation_detail(repo.root(), "rebase").unwrap();
    assert!(detail.half_made);
    for error in [
        ctrlgit_core::ops::skip_operation(repo.root(), "rebase"),
        ctrlgit_core::ops::continue_operation(repo.root(), "rebase", None),
    ] {
        let said = error.expect_err("nothing to go on with").to_string();
        assert!(said.contains("Abort ends it"), "{said}");
    }
    assert!(repo.0.join(".git/rebase-merge/autostash").exists());
}

/// A rebase of a terminal, still in its `pre-rebase` hook when the question was asked, has begun
/// since; and the other way round. What the question said is no longer what *Abort* does.
#[test]
fn operation_abort__a_rebase_that_went_on_since_the_question_is_left_alone() {
    let _turn = bin(true);
    let repo = Repo::new();
    a_rebase_half_made(&repo, "rebase-merge", false);
    let half_made = repo.preview("rebase", false);
    fs::remove_dir_all(repo.0.join(".git/rebase-merge")).unwrap();
    repo.stop("rebase");
    let stopped = repo.preview("rebase", false);
    assert!(!stopped.half_made_rebase);
    let error = abort_operation_asked(repo.root(), "rebase", &half_made).expect_err("refused");
    assert!(
        error.to_string().contains("went on since the question"),
        "{error}"
    );
    assert!(repo.0.join(".git/rebase-merge/head-name").exists());
    fs::remove_file(repo.0.join(".git/rebase-merge/head-name")).unwrap();
    let error = abort_operation_asked(repo.root(), "rebase", &stopped).expect_err("refused");
    assert!(
        error.to_string().contains("went on since the question"),
        "{error}"
    );
}

/// The question's read used to write a file the user had deleted, both sides having added it, and
/// *Abort* then refused for that file.
#[test]
fn operation_abort__the_question_leaves_a_deleted_file_deleted() {
    let _turn = bin(true);
    for how in ["pick", "revert", "rebase", "am"] {
        let repo = Repo::new();
        repo.git(&["checkout", "-q", "side"]);
        repo.write("new.txt", "theirs\n");
        repo.commit("adds new");
        repo.git(&["checkout", "-q", "main"]);
        repo.write("new.txt", "mine\n");
        repo.commit("adds new too");
        let kind = match how {
            "am" => {
                repo.git(&["format-patch", "-q", "-1", "side", "-o", ".git/patches"]);
                let mut patches = fs::read_dir(repo.0.join(".git/patches")).unwrap();
                let patch = patches.next().unwrap().unwrap().path();
                repo.try_git(&["am", "-3", patch.to_str().unwrap()]);
                "am"
            }
            "rebase" => {
                repo.git(&["branch", "base", "side"]);
                repo.git(&["checkout", "-q", "-b", "mine", "main~2"]);
                repo.write("new.txt", "mine\n");
                repo.commit("adds new too");
                repo.try_git(&["rebase", "base"]);
                "rebase"
            }
            "revert" => {
                repo.git(&["rm", "-q", "new.txt"]);
                repo.git(&["commit", "-qm", "gone"]);
                repo.write("new.txt", "other\n");
                repo.commit("back, other");
                repo.try_git(&["revert", "--no-edit", "HEAD~1"]);
                "revert"
            }
            _ => {
                repo.try_git(&["cherry-pick", "side"]);
                "cherry-pick"
            }
        };
        assert_eq!(detect_operation(&repo.0).as_deref(), Some(kind), "{how}");
        repo.git(&["rm", "-q", "-f", "--ignore-unmatch", "new.txt"]);
        assert_eq!(repo.read("new.txt"), None, "{how}");
        // Something of the user's, or the step is not made again.
        repo.write("mine.txt", "staged\n");
        repo.git(&["add", "mine.txt"]);
        let shown = repo.preview(kind, false);
        assert_eq!(repo.read("new.txt"), None, "{how}: the question wrote it");
        abort_operation_asked(repo.root(), kind, &shown).expect(how);
        assert_eq!(detect_operation(&repo.0), None, "{how}");
    }
}

fn number(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Random work on random files at a random stop: what disappeared from the disk is what the
/// question named, the operation's own or a conflict's; with the bin on it is in the bin; what the
/// question named did go; and a refusal is one git makes too, in a copy, with nothing changed.
#[test]
fn operation_abort__on_generated_repositories_loses_only_what_it_named() {
    let _turn = bin(true);
    let cases = number(
        "CTRLGIT_LEAVING_CASES",
        if cfg!(target_os = "linux") { 60 } else { 12 },
    );
    let first = number("CTRLGIT_LEAVING_SEED", 1);
    for seed in first..first + cases {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let how = EVERY_STOP[dice.throw(6) as usize];
        let skip = how != "merge" && dice.throw(2) == 1;
        let to_the_bin = dice.throw(4) != 0;
        ctrlgit_core::trash::set_discard_to_trash(to_the_bin);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        let repo = Repo::new();
        let kind = repo.stop(how);
        let operations_own = repo.files();
        let mut done = Vec::new();
        for (n, name) in [
            "mine.txt",
            "mine2.txt",
            "both.txt",
            "theirs.txt",
            "clash.txt",
            "new.txt",
            "other.txt",
        ]
        .into_iter()
        .enumerate()
        {
            let text = |what: &str| format!("{what} {n}\n");
            let what = dice.throw(9);
            match what {
                0 => repo.write(name, &text("not staged")),
                1 => {
                    repo.write(name, &text("staged"));
                    repo.git(&["add", "--", name]);
                }
                2 if dice.throw(3) == 0 => {
                    repo.write(name, &text("staged first"));
                    repo.git(&["add", "--", name]);
                    repo.write(name, &text("then changed"));
                }
                3 if dice.throw(3) == 0 && !operations_own.contains_key(name) => {
                    repo.write(name, &text("intended"));
                    repo.git(&["add", "-N", "--", name]);
                }
                4 => {
                    repo.write(name, &text("staged then gone"));
                    repo.git(&["add", "--", name]);
                    let _ = fs::remove_file(repo.0.join(name));
                }
                // Out of the index, and there: git does not track it, or ignores it.
                5 | 6 if name != "clash.txt" => {
                    repo.try_git(&["rm", "-q", "--cached", "--force", "--", name]);
                    repo.write(name, &text("not tracked"));
                    if what == 6 {
                        let exclude = repo.0.join(".git/info/exclude");
                        let rules = fs::read_to_string(&exclude).unwrap_or_default();
                        fs::write(exclude, format!("{rules}{name}\n")).unwrap();
                    }
                }
                _ => continue,
            }
            done.push((name, what));
        }
        let case = format!("seed {seed}: {how}, skip {skip}, bin {to_the_bin}, {done:?}");
        let before = repo.files();
        let shown = repo.preview(kind, skip);
        assert_eq!(repo.files(), before, "{case}: the read changed something");
        let copy = Repo(repo.0.with_extension("copy"));
        copy_folder(&repo.0, &copy.0);
        // The copy's files are new to its index: read, as git does before a status.
        copy.try_git(&["status"]);
        let result = repo.leave(kind, skip);
        let (git_did, git_said) = copy.try_git(&[kind, if skip { "--skip" } else { "--abort" }]);
        if let Some(refusal) = &shown.refusal {
            assert!(result.is_err(), "{case}");
            assert_eq!(repo.files(), before, "{case}: {refusal}");
            assert!(!git_did, "{case}: refused what git does: {refusal}");
            assert!(binned().is_empty(), "{case}");
            continue;
        }
        assert_eq!(result.is_ok(), git_did, "{case}: {result:?}\n{git_said}");
        let after = repo.files();
        assert_eq!(after, copy.files(), "{case}: not what git leaves");
        if !git_did && detect_operation(&repo.0).is_some() && after == before {
            assert!(
                binned().is_empty(),
                "{case}: the bin took files for nothing"
            );
        }
        let in_the_bin = binned();
        for (name, text) in &before {
            if after.get(name) == Some(text) {
                assert!(!shown.lost.contains(name), "{case}: '{name}' did not go");
                continue;
            }
            // The operation's own file, as it made it, or a file it left in conflict.
            if operations_own.get(name) == Some(text) || name == "clash.txt" {
                continue;
            }
            assert!(shown.lost.contains(name), "{case}: '{name}' went unnamed");
            assert_eq!(in_the_bin.contains(text), to_the_bin, "{case}: '{name}'");
        }
    }
}
