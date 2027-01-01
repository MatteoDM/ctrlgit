//! A rebase git was stopped in, not by itself (*Cancel*, CtrlGit closed, a filter that makes git
//! exit): *Continue* applies the commit it was in again, and is refused where that is not safe; it
//! never leaves a commit out without a word (REBASE-2, CANCEL-2, STUDIO-1 of the study of phase 2).
//!
//! The filter of the `.bin` files makes git exit in the middle of the step that writes one, on every
//! system; the state it leaves is the one a *Cancel* leaves (git 2.35 to 2.56).

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::ops::{self, operation_detail};
use ctrlgit_core::types::CutAt;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    /// `topic` checked out, one commit behind `main`.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_cut_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let repo = Self(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "test@example.invalid"),
            ("core.autocrlf", "false"),
            ("commit.gpgsign", "false"),
            ("filter.held.clean", "cat"),
            ("filter.held.required", "true"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo.filter(true);
        repo.write(".gitattributes", "*.bin filter=held\n");
        repo.write("a.txt", "one\n");
        repo.commit("base");
        repo.git(&["branch", "topic"]);
        repo.write("m.txt", "m\n");
        repo.commit("main moves");
        repo.git(&["checkout", "-q", "topic"]);
        repo
    }

    fn filter(&self, works: bool) {
        let smudge = if works { "cat" } else { "false" };
        self.git(&["config", "filter.held.smudge", smudge]);
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn try_git(&self, args: &[&str]) -> (bool, String) {
        let output = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).trim().to_string(),
        )
    }

    fn git(&self, args: &[&str]) -> String {
        let (done, said) = self.try_git(args);
        assert!(done, "git {args:?}: {said}");
        said
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.join(path), text).unwrap();
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    /// `first`, `bin` (adds `f.bin`), `last`, on `topic`.
    fn three_commits(&self) {
        for (path, message) in [("f1.txt", "first"), ("f.bin", "bin"), ("l.txt", "last")] {
            self.write(path, "x\n");
            self.commit(message);
        }
    }

    /// `git rebase -i <args>` with `edit` run on its todo list, exiting in the step that writes
    /// `f.bin`.
    fn cut(&self, edit: &str, args: &[&str]) {
        self.filter(false);
        let done = common::git()
            .args(["rebase", "-i"])
            .args(args)
            .arg("main")
            .env("GIT_SEQUENCE_EDITOR", edit)
            .env("GIT_EDITOR", "true")
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(!done.status.success(), "it was to stop");
        self.filter(true);
    }

    fn cut_at(&self) -> Option<CutAt> {
        operation_detail(self.root(), "rebase").unwrap().cut_at
    }

    fn rebasing(&self) -> bool {
        self.0.join(".git/rebase-merge").exists()
    }

    fn subjects(&self, of: &str) -> Vec<String> {
        self.git(&["log", "--format=%s", of])
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// As *Discard all* leaves them.
    fn discard_all(&self) {
        self.git(&["reset", "-q", "--hard"]);
        self.git(&["clean", "-fdq"]);
    }

    fn go_on(&self) -> Result<(), AppError> {
        ops::continue_operation(self.root(), "rebase", None)
    }
}

fn refused(result: Result<(), AppError>) -> String {
    match result {
        Err(AppError::Refused(why)) => why,
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn operation_continue__applies_the_commit_git_was_stopped_in() {
    let repo = Repo::new("pick");
    repo.three_commits();
    let bin = repo.git(&["rev-parse", "--short", "HEAD~1"]);
    repo.cut("true", &[]);

    assert_eq!(repo.cut_at(), Some(CutAt::Commit(bin.clone())));
    let detail = operation_detail(repo.root(), "rebase").unwrap();
    assert_eq!(detail.commit, Some(bin));
    repo.discard_all();
    repo.go_on().unwrap();

    assert!(!repo.rebasing());
    assert_eq!(
        repo.subjects("topic"),
        ["last", "bin", "first", "main moves", "base"]
    );
}

/// The list of a rebase may have a subject that is not UTF-8 (an import wrote it with no encoding): the
/// commit is applied again there too, and none is left out.
#[test]
fn operation_continue__a_list_in_another_encoding_leaves_no_commit_out() {
    let repo = Repo::new("encoding");
    repo.write("f.txt", "f\n");
    repo.commit("first");
    repo.write("f.bin", "f\n");
    repo.commit("second");
    repo.write("g.txt", "g\n");
    repo.commit("coffee");
    let commit = common::git()
        .args(["cat-file", "commit", "HEAD"])
        .current_dir(&repo.0)
        .output()
        .unwrap()
        .stdout;
    let headers = &commit[..commit.len() - b"coffee\n".len()];
    let raw = repo.0.join(".git/raw");
    fs::write(&raw, [headers, b"caf\xe9\n"].concat()).unwrap();
    let id = repo.git(&["hash-object", "-t", "commit", "-w", raw.to_str().unwrap()]);
    repo.git(&["reset", "-q", "--hard", id.trim()]);
    repo.write("h.txt", "h\n");
    repo.commit("last");
    repo.filter(false);
    let _ = ops::rebase(repo.root(), "main", None);
    repo.filter(true);
    assert!(repo.rebasing());
    assert!(matches!(repo.cut_at(), Some(CutAt::Commit(_))));
    let list = repo.0.join(".git/rebase-merge/git-rebase-todo");
    let before = fs::read(&list).unwrap();
    assert!(
        std::str::from_utf8(&before).is_err(),
        "the subject is there"
    );
    repo.discard_all();
    repo.go_on().expect("continued");
    assert!(!repo.rebasing());
    let subjects = repo.subjects("topic");
    let there = |subject: &str| subjects.iter().any(|one| one == subject);
    assert!(
        ["first", "second", "last"].into_iter().all(there) && subjects.len() >= 6,
        "{subjects:?}"
    );
}

/// What git had written of it is in the way: said, instead of git's "edit all merge conflicts".
#[test]
fn operation_continue__asks_to_discard_the_files_of_the_commit_it_applies_again() {
    let repo = Repo::new("files");
    repo.three_commits();
    repo.cut("true", &[]);
    repo.write("a.txt", "changed\n");
    repo.git(&["add", "a.txt"]);
    let detail = operation_detail(repo.root(), "rebase").unwrap();
    assert!(!detail.cut_merged, "what is staged is not all of it");

    let why = refused(repo.go_on());

    assert!(why.starts_with("Nothing was continued: commit "), "{why}");
    assert!(why.contains("Discard them first"), "{why}");
    assert!(repo.rebasing());
    repo.discard_all();
    repo.go_on().unwrap();
    assert_eq!(repo.subjects("topic").len(), 5);
}

/// The amend is of the step before: the one git was stopped in is still to be applied.
#[test]
fn operation_continue__after_an_amend_at_an_edit_stop_keeps_the_next_commit() {
    let repo = Repo::new("amend");
    repo.three_commits();
    repo.filter(false);
    let done = common::git()
        .args(["rebase", "-i", "main"])
        .env("GIT_SEQUENCE_EDITOR", "sed -i.bak 1s/^pick/edit/")
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert!(done.status.success(), "stopped at the edit");
    assert_eq!(repo.cut_at(), None, "a stop of git's own");
    repo.git(&["commit", "-q", "--amend", "-m", "first, amended"]);
    repo.go_on().unwrap_err();
    repo.filter(true);

    assert!(matches!(repo.cut_at(), Some(CutAt::Commit(_))));
    repo.discard_all();
    repo.go_on().unwrap();
    assert_eq!(
        repo.subjects("topic"),
        ["last", "bin", "first, amended", "main moves", "base"]
    );
}

/// Committed by hand after it was cut: it is in the branch, and never applied twice.
#[test]
fn operation_continue__a_commit_made_by_hand_since_is_not_applied_again() {
    let repo = Repo::new("by_hand");
    repo.three_commits();
    let commit = repo.git(&["rev-parse", "HEAD~1"]);
    repo.cut("true", &[]);
    repo.discard_all();
    // Seconds, as the reflog has them.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    repo.git(&["cherry-pick", "-n", &commit]);
    repo.git(&["commit", "-q", "-m", "bin, by hand"]);

    assert_eq!(repo.cut_at(), None);
    repo.go_on().unwrap();
    assert_eq!(
        repo.subjects("topic"),
        ["last", "bin, by hand", "first", "main moves", "base"]
    );
}

#[test]
fn operation_continue__is_refused_inside_a_squash_and_abort_goes_back() {
    let repo = Repo::new("squash");
    repo.three_commits();
    let tip = repo.git(&["rev-parse", "HEAD"]);
    repo.cut("sed -i.bak 2s/^pick/squash/", &[]);

    assert_eq!(repo.cut_at(), Some(CutAt::Step("squash".into())));
    repo.discard_all();
    let why = refused(repo.go_on());
    assert!(
        why.contains("in the middle of a 'squash' step") && why.contains("Abort"),
        "{why}"
    );
    refused(ops::skip_operation(repo.root(), "rebase").map(|_| ()));
    ops::abort_operation(repo.root(), "rebase").unwrap();
    assert_eq!(repo.git(&["rev-parse", "topic"]), tip);
}

/// Git goes on with the step after the merge: the merge and all its side leave the branch.
#[test]
fn operation_continue__is_refused_inside_a_merge_step() {
    for with_text in [true, false] {
        let repo = Repo::new("merge");
        repo.write("f1.txt", "x\n");
        repo.commit("first");
        repo.git(&["checkout", "-q", "-b", "side"]);
        repo.write("f.bin", "x\n");
        repo.commit("side");
        repo.git(&["checkout", "-q", "topic"]);
        repo.write("t.txt", "x\n");
        repo.commit("second");
        repo.git(&["merge", "-q", "--no-ff", "-m", "merged", "side"]);
        // The side is picked with the filter at work, then the merge writes the file again.
        let counted = format!(
            "sh -c 'echo x >> \"{0}\"; test $(wc -l < \"{0}\") -lt 2 && cat'",
            repo.0
                .join(".git/times")
                .to_string_lossy()
                .replace('\\', "/")
        );
        repo.git(&["config", "filter.held.smudge", &counted]);
        let (done, _) = repo.try_git(&["rebase", "-q", "--rebase-merges", "main"]);
        assert!(!done);
        repo.filter(true);

        assert_eq!(repo.cut_at(), Some(CutAt::Step("merge".into())));
        // The list looked at in a terminal, and left as it is: git writes it again.
        repo.git(&["-c", "sequence.editor=true", "rebase", "--edit-todo"]);
        assert_eq!(repo.cut_at(), Some(CutAt::Step("merge".into())));
        repo.discard_all();
        refused(repo.go_on());
        // git had written the side's file, and the index not yet: its own does not stop *Abort*.
        // Nor one it had only made; one with something else in it does.
        repo.write("f.bin", "mine\n");
        refused(ops::abort_operation(repo.root(), "rebase"));
        assert_eq!(fs::read_to_string(repo.0.join("f.bin")).unwrap(), "mine\n");
        repo.write("f.bin", if with_text { "x\n" } else { "" });
        ops::abort_operation(repo.root(), "rebase").unwrap();
        assert_eq!(
            repo.subjects("topic"),
            ["merged", "second", "side", "first", "base"]
        );
    }
}

/// Cut while git brought the files to `main`: *Continue* said it was done, and the branch was where
/// it had been.
#[test]
fn operation_continue__is_refused_before_the_first_commit() {
    let repo = Repo::new("base");
    repo.write("t.txt", "x\n");
    repo.commit("topic");
    repo.git(&["checkout", "-q", "main"]);
    repo.write("a_new.txt", "new\n");
    repo.write("f.bin", "x\n");
    repo.commit("a file for the filter");
    repo.git(&["checkout", "-q", "topic"]);
    repo.write("a.txt", "one\nMINE\n");
    repo.cut("true", &["--autostash"]);
    assert!(repo.rebasing(), "git did not put it away itself");

    assert_eq!(repo.cut_at(), Some(CutAt::TheBase));
    for why in [
        refused(repo.go_on()),
        refused(ops::skip_operation(repo.root(), "rebase").map(|_| ())),
    ] {
        assert!(why.contains("before it had applied any commit"), "{why}");
    }
    let said = match ops::abort_operation(repo.root(), "rebase") {
        Err(AppError::PartlyDone(said)) => said,
        other => panic!("the file left is not named: {other:?}"),
    };
    assert!(
        said.starts_with("The rebase was aborted.") && said.contains("'a_new.txt'"),
        "{said}"
    );
    assert!(ops::is_partly_done(&said));
    assert!(!repo.rebasing());
    assert_eq!(repo.git(&["branch", "--show-current"]), "topic");
    assert_eq!(repo.subjects("topic"), ["topic", "base"]);
    let mine = fs::read_to_string(repo.0.join("a.txt")).unwrap();
    assert_eq!(mine, "one\nMINE\n");
}

/// Stops of git's own are none of these, and go on as ever.
#[test]
fn operation_continue__a_stop_of_gits_own_is_not_a_cut() {
    for (name, edit) in [
        ("edit", "sed -i.bak 1s/^pick/edit/"),
        ("break", "sed -i.bak '1a\\\nbreak'"),
        ("exec", "sed -i.bak '1a\\\nexec false'"),
    ] {
        let repo = Repo::new(name);
        repo.three_commits();
        repo.try_git(&[
            "-c",
            &format!("sequence.editor={edit}"),
            "rebase",
            "-i",
            "main",
        ]);
        assert!(repo.rebasing(), "{name}");
        assert_eq!(repo.cut_at(), None, "{name}");
        repo.go_on().unwrap();
        assert_eq!(repo.subjects("topic").len(), 5, "{name}");
    }
    // A conflict.
    let repo = Repo::new("conflict");
    repo.write("m.txt", "mine\n");
    repo.commit("clash");
    repo.try_git(&["rebase", "main"]);
    assert_eq!(repo.cut_at(), None);
    // A file in the way, which git puts back on the list by itself.
    let repo = Repo::new("in_the_way");
    repo.three_commits();
    repo.write("l2.txt", "x\n");
    repo.commit("l2");
    repo.try_git(&[
        "-c",
        "sequence.editor=sed -i.bak '1a\\\nexec echo mine > l.txt'",
        "rebase",
        "-i",
        "main",
    ]);
    assert!(repo.rebasing());
    assert_eq!(repo.cut_at(), None);
    fs::remove_file(repo.0.join("l.txt")).unwrap();
    repo.go_on().unwrap();
    assert_eq!(repo.subjects("topic").len(), 6);
}

/// Stopped while a hook of the commit ran: the changes are merged and staged, and *Continue* commits
/// them; taken out of the staging area and discarded, the commit is applied again.
#[cfg(unix)]
#[test]
fn operation_continue__a_commit_cancelled_in_its_hook_is_not_left_out() {
    use ctrlgit_core::git::exec::cancellable;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    for discard in [false, true] {
        let repo = Repo::new("hook");
        repo.three_commits();
        let running = repo.0.join(".git/running");
        let hook = repo.0.join(".git/hooks/prepare-commit-msg");
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        fs::write(
            &hook,
            format!("#!/bin/sh\ntouch '{}'\nexec sleep 20\n", running.display()),
        )
        .unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = {
            let (cancel, running) = (cancel.clone(), running.clone());
            std::thread::spawn(move || {
                for _ in 0..4000 {
                    if running.exists() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                cancel.store(true, Ordering::Relaxed);
            })
        };
        cancellable(cancel, || ops::rebase(repo.root(), "main", None)).unwrap_err();
        stop.join().unwrap();
        fs::remove_file(&hook).unwrap();
        assert!(
            matches!(repo.cut_at(), Some(CutAt::Commit(_))),
            "{:?}",
            repo.cut_at()
        );
        assert!(operation_detail(repo.root(), "rebase").unwrap().cut_merged);

        if discard {
            repo.git(&["reset", "-q", "--", "."]);
            repo.git(&["clean", "-fdq"]);
        }
        repo.go_on().unwrap();
        assert_eq!(
            repo.subjects("topic"),
            ["last", "bin", "first", "main moves", "base"],
            "discard {discard}"
        );
    }
}

impl Repo {
    /// `git rebase -i <args> main` with `edit` run on its todo list, which stops by itself.
    fn stop(&self, edit: &str, args: &[&str]) {
        let output = common::git()
            .args(["rebase", "-i"])
            .args(args)
            .arg("main")
            .env("GIT_SEQUENCE_EDITOR", edit)
            .env("GIT_EDITOR", "true")
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(self.rebasing(), "it was to stop: {output:?}");
    }

    /// The lines of a list of the rebase git keeps, changed: the state of one killed there.
    fn list(&self, name: &str, change: impl FnOnce(&mut Vec<String>)) {
        let path = self.0.join(".git/rebase-merge").join(name);
        let text = fs::read_to_string(&path).unwrap();
        let mut lines: Vec<String> = text
            .lines()
            .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
            .map(str::to_string)
            .collect();
        change(&mut lines);
        lines.push(String::new());
        fs::write(&path, lines.join("\n")).unwrap();
    }

    /// Stopped at a `break`, made the state of a git killed as it did the step after it.
    fn killed_in_the_next_step(&self) {
        let mut next = String::new();
        self.list("git-rebase-todo", |todo| next = todo.remove(0));
        self.list("done", |done| {
            done.pop();
            done.push(next);
        });
        self.count_the_steps();
    }

    /// Without the `break`, as git writes how many there are.
    fn count_the_steps(&self) {
        let mut steps = 0;
        self.list("done", |done| steps += done.len());
        self.list("git-rebase-todo", |todo| steps += todo.len());
        fs::write(self.0.join(".git/rebase-merge/end"), format!("{steps}\n")).unwrap();
    }
}

/// git could not start the step, put it back on the list, and the user took it off, as git advises.
#[test]
fn operation_continue__a_step_the_user_dropped_at_a_stop_stays_out() {
    let repo = Repo::new("dropped");
    repo.three_commits();
    repo.stop("sed -i.bak '1a\\\nexec echo mine > f.bin'", &[]);
    let edited = common::git()
        .args(["rebase", "--edit-todo"])
        .env("GIT_SEQUENCE_EDITOR", "sed -i.bak 1d")
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert!(edited.status.success());
    fs::remove_file(repo.0.join("f.bin")).unwrap();

    assert_eq!(repo.cut_at(), None);
    repo.go_on().unwrap();
    assert_eq!(
        repo.subjects("topic"),
        ["last", "first", "main moves", "base"]
    );
}

/// Killed in a `post-commit` hook: the commit is made, in the same second as the step was written, and
/// not written down.
#[test]
fn operation_continue__a_commit_already_made_is_not_applied_again() {
    let repo = Repo::new("made");
    repo.write("f1.txt", "x\n");
    repo.commit("first");
    repo.git(&["commit", "-q", "--allow-empty", "-m", "trigger CI"]);
    repo.write("l.txt", "x\n");
    repo.commit("last");
    repo.stop("sed -i.bak '2a\\\nbreak'", &[]);
    repo.list("done", |done| drop(done.pop()));
    repo.count_the_steps();
    repo.list("rewritten-list", |list| drop(list.pop()));

    assert_eq!(repo.cut_at(), None);
    repo.go_on().unwrap();
    assert_eq!(
        repo.subjects("topic"),
        ["last", "trigger CI", "first", "main moves", "base"]
    );
}

/// The commit before is its twin: author, date and subject. That one is written down.
#[test]
fn operation_continue__a_twin_of_the_commit_before_is_applied_again() {
    let repo = Repo::new("twin");
    for _ in 0..2 {
        let made = common::git()
            .args(["commit", "-q", "--allow-empty", "-m", "trigger CI"])
            .env("GIT_AUTHOR_DATE", "1700000000 +0000")
            .current_dir(&repo.0)
            .status()
            .unwrap();
        assert!(made.success());
    }
    repo.stop("sed -i.bak '1a\\\nbreak'", &[]);
    repo.killed_in_the_next_step();

    assert!(matches!(repo.cut_at(), Some(CutAt::Commit(_))));
    repo.go_on().unwrap();
    assert_eq!(
        repo.subjects("topic"),
        ["trigger CI", "trigger CI", "main moves", "base"]
    );
}

#[test]
fn operation_continue__a_branch_made_at_a_stop_does_not_turn_it_off() {
    let repo = Repo::new("look");
    repo.three_commits();
    repo.stop("sed -i.bak '1a\\\nexec false'", &[]);
    repo.git(&["checkout", "-q", "-b", "look"]);

    assert_eq!(repo.cut_at(), None);
    repo.go_on().unwrap();
    assert!(!repo.rebasing());
}

/// A step that only names where `HEAD` is: left out, git deleted the stacked branch at the end.
#[test]
fn operation_continue__a_stacked_branch_git_was_moving_is_moved() {
    let repo = Repo::new("stacked");
    repo.three_commits();
    repo.git(&["branch", "stacked", "topic~1"]);
    repo.stop("sed -i.bak '2a\\\nbreak'", &["--update-refs"]);
    repo.killed_in_the_next_step();

    repo.go_on().unwrap();
    assert!(!repo.rebasing());
    assert_eq!(
        repo.git(&["rev-parse", "stacked"]),
        repo.git(&["rev-parse", "topic~1"])
    );
}

/// Killed between the two lists: one step is in neither, and which cannot be told.
#[test]
fn operation_continue__is_refused_with_a_step_in_neither_list() {
    let repo = Repo::new("neither");
    repo.three_commits();
    let before = repo.git(&["rev-parse", "topic"]);
    repo.stop("sed -i.bak '1a\\\nbreak'", &[]);
    repo.killed_in_the_next_step();
    repo.list("done", |done| drop(done.pop()));

    assert_eq!(repo.cut_at(), Some(CutAt::Step(String::new())));
    let why = refused(repo.go_on());
    assert!(why.contains("in neither of its lists"), "{why}");
    ops::abort_operation(repo.root(), "rebase").unwrap();
    assert_eq!(repo.git(&["rev-parse", "topic"]), before);
}

/// With no branch checked out: git was still on its way to the base, and *Continue* said it was done.
#[test]
fn operation_continue__is_refused_before_the_first_commit_without_a_branch_too() {
    let repo = Repo::new("detached");
    repo.three_commits();
    repo.git(&["checkout", "-q", "main"]);
    repo.write("base.bin", "x\n");
    repo.commit("a file of the filter");
    repo.git(&["checkout", "-q", "--detach", "topic"]);
    repo.cut("true", &[]);

    assert_eq!(repo.cut_at(), Some(CutAt::TheBase));
    repo.discard_all();
    refused(repo.go_on());
}

/// Commits picked onto where `HEAD` is (*Cherry-pick* through the editor) are at the base from the start.
#[test]
fn operation_continue__the_first_of_the_commits_picked_onto_head_is_applied_again() {
    let repo = Repo::new("onto_head");
    repo.three_commits();
    let bin = repo.git(&["rev-parse", "topic~1"]);
    repo.git(&["checkout", "-q", "main"]);
    let list = format!("sh -c 'echo pick {bin} > \"$1\"' sh");
    repo.filter(false);
    let output = common::git()
        .args(["rebase", "-i", "HEAD"])
        .env("GIT_SEQUENCE_EDITOR", list)
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert!(!output.status.success() && repo.rebasing(), "{output:?}");
    repo.filter(true);

    assert!(matches!(repo.cut_at(), Some(CutAt::Commit(_))));
    repo.discard_all();
    repo.go_on().unwrap();
    assert_eq!(repo.subjects("main"), ["bin", "main moves", "base"]);
}

/// The same, with nothing to replay: git writes all of them as done, then goes to the last, and was
/// stopped on the way. *Continue* applied that one alone, on every try.
#[test]
fn operation_continue__is_refused_on_the_way_to_commits_already_in_place() {
    let repo = Repo::new("fast_forward");
    repo.three_commits();
    let picks = repo.git(&["log", "--reverse", "--format=pick %H", "topic~3..topic"]);
    repo.git(&["checkout", "-q", "-B", "picked", "topic~3"]);
    let list = repo.0.join(".git/picks");
    fs::write(&list, format!("{picks}\n")).unwrap();
    let list = list.to_string_lossy().replace('\\', "/");
    repo.filter(false);
    let output = common::git()
        .args(["rebase", "-i", "HEAD"])
        .env("GIT_SEQUENCE_EDITOR", format!("cp \"{list}\""))
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert!(!output.status.success() && repo.rebasing(), "{output:?}");
    repo.filter(true);

    assert_eq!(repo.cut_at(), Some(CutAt::TheBase));
    refused(repo.go_on());
    repo.discard_all();
    ops::abort_operation(repo.root(), "rebase").unwrap();
    assert_eq!(repo.git(&["branch", "--show-current"]), "picked");
    assert_eq!(repo.subjects("picked"), ["base"]);
}

/// As a pick: git could not start it, and the user took it off.
#[test]
fn operation_continue__a_squash_the_user_dropped_at_a_stop_stays_out() {
    let repo = Repo::new("dropped_squash");
    repo.three_commits();
    let hook = repo.0.join(".git/hooks/post-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let script = "#!/bin/sh\ntest -f f1.txt && test ! -f f.bin && echo mine > f.bin\nexit 0\n";
    #[cfg(unix)]
    common::write_executable(&hook, script);
    #[cfg(not(unix))]
    fs::write(&hook, script).unwrap();
    repo.stop("sed -i.bak '2s/^pick/squash/'", &[]);
    fs::remove_file(&hook).unwrap();
    let edited = common::git()
        .args(["rebase", "--edit-todo"])
        .env("GIT_SEQUENCE_EDITOR", "sed -i.bak 1d")
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert!(edited.status.success());
    fs::remove_file(repo.0.join("f.bin")).unwrap();

    assert_eq!(repo.cut_at(), None);
    repo.go_on().unwrap();
    assert_eq!(
        repo.subjects("topic"),
        ["last", "first", "main moves", "base"]
    );
}

/// Two commits of a script, the same but for their files, the first amended since: the second is not it.
#[test]
fn operation_continue__a_twin_with_other_files_is_applied_again() {
    let repo = Repo::new("other_files");
    for file in ["a1.txt", "a2.txt"] {
        repo.write(file, "x\n");
        repo.git(&["add", "-A"]);
        let made = common::git()
            .args(["commit", "-q", "-m", "wip"])
            .env("GIT_AUTHOR_DATE", "1700000000 +0000")
            .current_dir(&repo.0)
            .status()
            .unwrap();
        assert!(made.success());
    }
    repo.stop("sed -i.bak '1a\\\nbreak'", &[]);
    repo.git(&["commit", "-q", "--amend", "--no-edit", "--no-verify"]);
    repo.write("a1.txt", "x\namended\n");
    repo.git(&["commit", "-qa", "--amend", "--no-edit"]);
    repo.killed_in_the_next_step();
    // Written once the amend was: what the reflog's whole seconds tell is not looked at here.
    let done = fs::File::options()
        .write(true)
        .open(repo.0.join(".git/rebase-merge/done"))
        .unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    done.set_modified(later).unwrap();

    assert!(matches!(repo.cut_at(), Some(CutAt::Commit(_))));
    repo.go_on().unwrap();
    assert_eq!(repo.subjects("topic"), ["wip", "wip", "main moves", "base"]);
}

/// Git up to 2.42 writes the step before the refused one in `done` once more: a `label` done again at
/// this stop moved it, and the merge after it was left out.
#[test]
fn operation_continue__a_pick_refused_after_a_label_keeps_the_merge() {
    let repo = Repo::new("label");
    repo.write("a1.txt", "x\n");
    repo.commit("first");
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.write("s.txt", "x\n");
    repo.commit("side");
    repo.git(&["checkout", "-q", "topic"]);
    repo.write("b.txt", "x\n");
    repo.commit("second");
    repo.git(&["merge", "-q", "--no-ff", "-m", "merged", "side"]);
    let hook = repo.0.join(".git/hooks/prepare-commit-msg");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let script = "#!/bin/sh\ngrep -q ^side \"$1\" && exit 1\nexit 0\n";
    #[cfg(unix)]
    common::write_executable(&hook, script);
    #[cfg(not(unix))]
    fs::write(&hook, script).unwrap();
    repo.stop("true", &["--rebase-merges"]);
    fs::remove_file(&hook).unwrap();

    // Git 2.39 commits it, then picks it again: empty, and *Skip* goes on.
    if repo.go_on().is_err() {
        ops::skip_operation(repo.root(), "rebase").unwrap();
    }
    assert!(!repo.rebasing());
    assert_eq!(repo.subjects("topic")[0], "merged");
    assert_eq!(repo.git(&["rev-list", "--merges", "--count", "topic"]), "1");
}

/// git was stopped with the pick of a *Reword* made and its message still to change: *Continue*, and a
/// *Skip*, which there goes on, give the commit its message. It was taken for a commit left out, whose
/// message must not go on the commit before.
#[test]
fn operation_continue__operation_skip__a_reword_not_done_yet_keeps_its_message() {
    for skip in [false, true] {
        let repo = Repo::new("reword");
        repo.three_commits();
        repo.stop("sed -i.bak '2a\\\nbreak'", &[]);
        let folder = repo.0.join(".git/ctrlgit-rebase");
        fs::create_dir_all(&folder).unwrap();
        let message = folder.join("message-1");
        fs::write(&message, "bin, in new words\n").unwrap();
        let message = message.to_string_lossy().replace('\\', "/");
        repo.list("done", |done| drop(done.pop()));
        repo.list("git-rebase-todo", |todo| {
            todo.insert(
                0,
                format!(
                    "exec GIT_REFLOG_ACTION='rebase (reword)' git commit --amend --allow-empty \
                     --cleanup=whitespace --no-verify -F '{message}'"
                ),
            );
        });
        repo.count_the_steps();

        assert_eq!(repo.cut_at(), None);
        if skip {
            ops::skip_operation(repo.root(), "rebase").unwrap();
        } else {
            repo.go_on().unwrap();
        }
        assert_eq!(
            repo.subjects("topic"),
            ["last", "bin, in new words", "first", "main moves", "base"],
            "skip {skip}"
        );
    }
}

/// The same with a real *Cancel*, in the hook git runs after the commit of the second *Reword*.
#[cfg(unix)]
#[test]
fn operation_continue__a_reword_cancelled_in_the_post_commit_hook_keeps_its_message() {
    use ctrlgit_core::git::exec::cancellable;
    use ctrlgit_core::interactive_rebase::{
        PlanStep, RebaseAction, RebaseTarget, run_interactive_rebase,
    };
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    let repo = Repo::new("rewordhook");
    repo.three_commits();
    let hook = repo.0.join(".git/hooks/post-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    common::write_executable(
        &hook,
        "#!/bin/sh\n[ \"$(git log -1 --format=%s)\" = bin ] || exit 0\n\
         touch \"$(git rev-parse --git-dir)/running\"\nexec sleep 20\n",
    );
    let step = |rev: &str, message: Option<&str>| PlanStep {
        hash: repo.git(&["rev-parse", rev]),
        action: match message {
            Some(_) => RebaseAction::Reword,
            None => RebaseAction::Pick,
        },
        message: message.map(str::to_string),
        exec: None,
    };
    let steps = [
        step("topic~2", Some("first, in new words")),
        step("topic~1", Some("bin, in new words")),
        step("topic", None),
    ];
    let target = RebaseTarget::Branch {
        base: Some(repo.git(&["rev-parse", "topic~3"])),
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = {
        let (cancel, running) = (cancel.clone(), repo.0.join(".git/running"));
        std::thread::spawn(move || {
            for _ in 0..4000 {
                if running.exists() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            cancel.store(true, Ordering::Relaxed);
        })
    };
    cancellable(cancel, || {
        run_interactive_rebase(repo.root(), &target, &steps)
    })
    .unwrap_err();
    stop.join().unwrap();
    fs::remove_file(&hook).unwrap();

    repo.go_on().unwrap();
    assert_eq!(
        repo.subjects("topic"),
        ["last", "bin, in new words", "first, in new words", "base"]
    );
}

/// A `break`, or a command of the plan that failed, with files staged: no commit waits for them, and git
/// refuses in words that change with its version.
#[test]
fn operation_continue__staged_files_after_a_command_of_the_plan_are_refused_with_the_way_out() {
    for stop in ["break", "exec false"] {
        let repo = Repo::new("command");
        repo.three_commits();
        repo.stop(&format!("sed -i.bak '1a\\\n{stop}'"), &[]);
        repo.write("a.txt", "formatted\n");
        repo.git(&["add", "a.txt"]);

        let why = refused(repo.go_on());
        assert!(why.contains("Commit them, then Continue"), "{stop}: {why}");
        assert!(repo.rebasing());
        // Not staged: git speaks of conflicts, and there are none.
        repo.git(&["reset", "-q"]);
        let why = refused(repo.go_on());
        assert!(
            why.contains("Commit, stash or discard them, then Continue"),
            "{stop}: {why}"
        );
        assert!(repo.rebasing());
        repo.git(&["add", "a.txt"]);
        repo.git(&["commit", "-qm", "formatted"]);
        repo.go_on().unwrap();
        assert_eq!(
            repo.subjects("topic"),
            ["last", "bin", "formatted", "first", "main moves", "base"]
        );
    }
}

/// The commands of a terminal's rebase are asked about before the step git was stopped in goes back on the
/// list: the question answered with *Cancel*, the rebase is as git left it, *Skip* included.
#[test]
fn operation_continue_operation__the_question_about_commands_writes_nothing_first() {
    let repo = Repo::new("asked");
    repo.three_commits();
    repo.cut("echo exec true >>", &[]);
    repo.discard_all();
    let list = |name: &str| fs::read(repo.0.join(".git/rebase-merge").join(name)).unwrap();
    let before = (list("done"), list("git-rebase-todo"));
    let asked = repo.go_on();
    assert!(matches!(asked, Err(AppError::RunsCommands(_))), "{asked:?}");
    assert_eq!((list("done"), list("git-rebase-todo")), before);
    assert!(matches!(repo.cut_at(), Some(CutAt::Commit(_))));
}

/// Nor the step that names where `HEAD` is, which is done again.
#[cfg(unix)]
#[test]
fn operation_continue_operation__the_question_comes_before_a_name_is_given_again() {
    let repo = Repo::new("yyname");
    repo.three_commits();
    repo.git(&["branch", "stacked", "topic~1"]);
    repo.stop(
        "sed -i.bak -e '2a\\\nbreak' -e '$a\\\nexec true'",
        &["--update-refs"],
    );
    repo.killed_in_the_next_step();
    let list = |name: &str| fs::read(repo.0.join(".git/rebase-merge").join(name)).unwrap();
    let before = (list("done"), list("git-rebase-todo"));
    let asked = repo.go_on();
    assert!(matches!(asked, Err(AppError::RunsCommands(_))), "{asked:?}");
    assert_eq!((list("done"), list("git-rebase-todo")), before);
}

/// Nor the stop of a commit merged and not made, a hook of it killed.
#[cfg(unix)]
#[test]
fn operation_continue_operation__the_question_comes_before_the_stop_is_written() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::new("yymerged");
    repo.three_commits();
    let hook = repo.0.join(".git/hooks/prepare-commit-msg");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\nkill -9 $PPID\n").unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    repo.filter(true);
    let done = common::git()
        .args(["rebase", "-i", "main"])
        .env("GIT_SEQUENCE_EDITOR", "echo exec true >>")
        .env("GIT_EDITOR", "true")
        .current_dir(&repo.0)
        .output()
        .unwrap();
    assert!(!done.status.success(), "it was to stop");
    fs::remove_file(&hook).unwrap();
    let names = || {
        let mut n: Vec<_> = fs::read_dir(repo.0.join(".git/rebase-merge"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        n.sort();
        n
    };
    let before = names();
    let asked = repo.go_on();
    assert!(matches!(asked, Err(AppError::RunsCommands(_))), "{asked:?}");
    assert_eq!(names(), before);
}
