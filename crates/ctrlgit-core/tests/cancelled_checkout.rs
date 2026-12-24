//! A checkout stopped with *Cancel* (docs/reviews/GIT_SEMANTICS_AUDIT.md, case 46). Cancel kills
//! git, which can neither finish nor clean up: HEAD stays where it was (git moves it last), the
//! files it had already written stay, and its `index.lock` stays, so every later command that
//! writes the index would fail on it. CtrlGit runs one write at a time in a repository, so the
//! lock is its own: it is removed at once, and the error says git was stopped while it was
//! updating the files, for the app to say what was left. A lock that is not CtrlGit's is never
//! touched.
//!
//! The checkout is made slow by a `smudge` filter that sleeps for each file, so the cancel
//! arrives halfway.

mod common;

use ctrlgit_core::git::exec::{cancellable, is_cancelled, stopped_while_writing};
use ctrlgit_core::ops;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const FILES: usize = 40;

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_cancelled_checkout_{name}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = common::git()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn root(dir: &Path) -> &str {
    dir.to_str().unwrap()
}

/// `main` with [`FILES`] files, `other` with each of them changed; checked out on `main`, with
/// a `smudge` filter that sleeps a fifth of a second for each file git writes.
fn slow_repo(area: &Area) -> PathBuf {
    let repo = area.0.join("repo");
    std::fs::create_dir_all(repo.join("dir")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    for i in 0..FILES {
        std::fs::write(repo.join(format!("dir/f{i:02}.txt")), format!("main {i}\n")).unwrap();
    }
    std::fs::write(repo.join("keep.md"), "kept\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "main"]);
    git(&repo, &["checkout", "-q", "-b", "other"]);
    for i in 0..FILES {
        std::fs::write(
            repo.join(format!("dir/f{i:02}.txt")),
            format!("other {i}\n"),
        )
        .unwrap();
    }
    git(&repo, &["commit", "-q", "-am", "other"]);
    git(&repo, &["checkout", "-q", "main"]);
    // From here on, every file git writes takes a fifth of a second.
    std::fs::write(repo.join(".git/info/attributes"), "*.txt filter=slow\n").unwrap();
    git(&repo, &["config", "filter.slow.smudge", "sleep 0.2; cat"]);
    git(&repo, &["config", "filter.slow.clean", "cat"]);
    repo
}

fn written_by_other(repo: &Path) -> usize {
    (0..FILES)
        .filter(|i| {
            std::fs::read_to_string(repo.join(format!("dir/f{i:02}.txt")))
                .is_ok_and(|text| text.starts_with("other"))
        })
        .count()
}

#[test]
fn a_cancelled_checkout_leaves_head_and_no_lock_and_says_it_stopped_while_writing() {
    let area = Area::new("checkout");
    let repo = slow_repo(&area);
    let cancel = Arc::new(AtomicBool::new(false));
    let running = {
        let (cancel, root) = (cancel.clone(), root(&repo).to_string());
        std::thread::spawn(move || cancellable(cancel, || ops::checkout(&root, "other")))
    };
    // Cancel once git has written a few of the files.
    let deadline = Instant::now() + Duration::from_secs(60);
    while written_by_other(&repo) < 3 {
        assert!(Instant::now() < deadline, "the checkout never started");
        assert!(
            !running.is_finished(),
            "the checkout ended before the cancel"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    cancel.store(true, Ordering::Relaxed);
    let error = running
        .join()
        .unwrap()
        .expect_err("a cancelled checkout is no success")
        .to_string();
    assert!(is_cancelled(&error), "{error}");
    assert!(stopped_while_writing(&error), "{error}");

    // HEAD did not move; the lock git held is gone; files of `other` were written.
    assert_eq!(
        git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
        "main"
    );
    assert!(
        !repo.join(".git/index.lock").exists(),
        "the lock is removed"
    );
    assert!(!repo.join(".git/HEAD.lock").exists());
    let written = written_by_other(&repo);
    assert!((3..FILES).contains(&written), "{written} of {FILES}");
    // They look like changes of the user's on `main`: what the app then says. The file git was
    // writing when it was stopped may be missing (git removes the old one first).
    let status = git(&repo, &["status", "--porcelain"]);
    let modified = status
        .lines()
        .filter(|line| line.starts_with(" M dir/f"))
        .count();
    let deleted = status
        .lines()
        .filter(|line| line.starts_with(" D dir/f"))
        .count();
    assert_eq!(modified, written, "{status}");
    assert!(deleted <= 1, "{status}");
    assert_eq!(status.lines().count(), modified + deleted, "{status}");

    // Without the lock, git can write the index again at once (the stale-lock offer is not
    // needed): putting the files back works.
    git(&repo, &["checkout", "-q", "--", "."]);
    assert_eq!(written_by_other(&repo), 0);
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
}

/// What the *Checkout Cancelled* dialog runs: `put_back_half_done` puts back the files git had
/// written (as the list showed them once it stopped) from the index git had not rewritten, and
/// leaves the user's own change alone; the checkout then runs again, carrying that change.
#[test]
fn put_back_half_done_touches_only_the_files_git_wrote() {
    let area = Area::new("put_back");
    let repo = slow_repo(&area);
    // The user's own change, in a file both branches have alike: a checkout carries it.
    std::fs::write(repo.join("keep.md"), "mine\n").unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let running = {
        let (cancel, root) = (cancel.clone(), root(&repo).to_string());
        std::thread::spawn(move || cancellable(cancel, || ops::checkout(&root, "other")))
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    while written_by_other(&repo) < 3 {
        assert!(Instant::now() < deadline, "the checkout never started");
        std::thread::sleep(Duration::from_millis(20));
    }
    cancel.store(true, Ordering::Relaxed);
    assert!(running.join().unwrap().is_err());

    // What the list shows that it did not before: every change but the user's.
    let written: Vec<String> = git(&repo, &["status", "--porcelain"])
        .lines()
        .map(|line| line[3..].to_string())
        .filter(|path| path != "keep.md")
        .collect();
    assert!(written.len() >= 3, "{written:?}");
    let done = ops::put_back_half_done(root(&repo), "other", &written).unwrap();
    assert_eq!(done.put_back, written.len());
    assert!(done.kept.is_empty(), "{:?}", done.kept);
    assert_eq!(git(&repo, &["status", "--porcelain"]), " M keep.md\n");
    assert_eq!(written_by_other(&repo), 0);
    assert_eq!(
        git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
        "main"
    );

    // Finishing: the checkout runs again, and the user's change goes with it.
    ops::checkout(root(&repo), "other").expect("the checkout, once the files are back");
    assert_eq!(
        git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
        "other"
    );
    assert_eq!(written_by_other(&repo), FILES);
    assert_eq!(
        std::fs::read_to_string(repo.join("keep.md")).unwrap(),
        "mine\n"
    );
}

/// Code review 2026-11-21, 1: the dialog's paths are those listed after the cancel that were not
/// listed before, and "before" is the list on screen, which a refresh still running or a file
/// saved a moment ago leaves out. A file the user created or changed then is among them, and
/// putting it back deleted it (`git clean -f`) or threw the change away (`git restore`), not to
/// the bin. Only the files that are what the checkout target has were written by git.
#[test]
fn put_back_half_done_keeps_a_change_the_list_did_not_show_before() {
    let area = Area::new("put_back_unseen");
    let repo = slow_repo(&area);
    let cancel = Arc::new(AtomicBool::new(false));
    let running = {
        let (cancel, root) = (cancel.clone(), root(&repo).to_string());
        std::thread::spawn(move || cancellable(cancel, || ops::checkout(&root, "other")))
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    while written_by_other(&repo) < 3 {
        assert!(Instant::now() < deadline, "the checkout never started");
        std::thread::sleep(Duration::from_millis(20));
    }
    cancel.store(true, Ordering::Relaxed);
    assert!(running.join().unwrap().is_err());

    // Saved while the checkout ran, after the list on screen was read: not in "before".
    std::fs::write(repo.join("keep.md"), "mine\n").unwrap();
    std::fs::write(repo.join("notes.txt"), "my notes\n").unwrap();
    let listed: Vec<String> = git(&repo, &["status", "--porcelain"])
        .lines()
        .map(|line| line[3..].to_string())
        .collect();
    assert!(listed.iter().any(|path| path == "notes.txt"), "{listed:?}");
    assert!(listed.iter().any(|path| path == "keep.md"), "{listed:?}");

    let done = ops::put_back_half_done(root(&repo), "other", &listed).unwrap();
    assert_eq!(
        done.kept,
        vec!["keep.md".to_string(), "notes.txt".to_string()]
    );
    assert_eq!(done.put_back, listed.len() - 2);
    assert_eq!(
        std::fs::read_to_string(repo.join("notes.txt")).unwrap(),
        "my notes\n"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("keep.md")).unwrap(),
        "mine\n"
    );
    assert_eq!(written_by_other(&repo), 0);
    assert_eq!(
        git(&repo, &["status", "--porcelain"]),
        " M keep.md\n?? notes.txt\n"
    );
}

/// A folder git had created for the target (`?? new/`) goes when every file in it is the
/// target's; one holding a file of the user's too stays whole.
#[test]
fn put_back_half_done_removes_a_new_folder_only_when_all_of_it_is_the_targets() {
    let area = Area::new("put_back_folder");
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "main"]);
    git(&repo, &["checkout", "-q", "-b", "other"]);
    for folder in ["new", "mixed"] {
        std::fs::create_dir_all(repo.join(folder)).unwrap();
        std::fs::write(repo.join(folder).join("x.txt"), "x\n").unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "other"]);
    git(&repo, &["checkout", "-q", "main"]);
    // What a checkout stopped halfway leaves: the folders git had written, and in one of them a
    // file the user saved meanwhile.
    for folder in ["new", "mixed"] {
        std::fs::create_dir_all(repo.join(folder)).unwrap();
        std::fs::write(repo.join(folder).join("x.txt"), "x\n").unwrap();
    }
    std::fs::write(repo.join("mixed/mine.txt"), "mine\n").unwrap();
    let listed: Vec<String> = git(&repo, &["status", "--porcelain"])
        .lines()
        .map(|line| line[3..].to_string())
        .collect();
    assert_eq!(listed, vec!["mixed/".to_string(), "new/".to_string()]);

    let done = ops::put_back_half_done(root(&repo), "other", &listed).unwrap();
    assert_eq!(done.put_back, 1);
    assert_eq!(done.kept, vec!["mixed/".to_string()]);
    assert!(!repo.join("new").exists());
    assert!(repo.join("mixed/mine.txt").exists());
    assert!(repo.join("mixed/x.txt").exists());
}

/// Code review 2026-11-25, B6: `git hash-object --stdin-paths` reads a line that starts with
/// `"` as a C-quoted path, so a file named `"q".txt` (legal on Linux and macOS) made the whole
/// Put Back fail. Such names, tracked or new, are put back like the others.
#[cfg(unix)]
#[test]
fn put_back_half_done_puts_back_a_file_whose_name_starts_with_a_quote() {
    let area = Area::new("put_back_quote");
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("\"t\".txt"), "t\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "main"]);
    git(&repo, &["checkout", "-q", "-b", "other"]);
    let others = [
        ("\"t\".txt", "t of other\n"),
        ("\"q\".txt", "quoted\n"),
        ("x.txt", "ex\n"),
    ];
    for (name, text) in others {
        std::fs::write(repo.join(name), text).unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "other"]);
    git(&repo, &["checkout", "-q", "main"]);
    // What a checkout stopped halfway leaves: other's versions, written by git.
    for (name, text) in others {
        std::fs::write(repo.join(name), text).unwrap();
    }
    let listed: Vec<String> = others.iter().map(|(name, _)| name.to_string()).collect();

    let done = ops::put_back_half_done(root(&repo), "other", &listed).expect("Put Back");
    assert_eq!(done.put_back, 3, "{done:?}");
    assert!(done.kept.is_empty(), "{done:?}");
    assert_eq!(
        std::fs::read_to_string(repo.join("\"t\".txt")).unwrap(),
        "t\n"
    );
    assert!(!repo.join("\"q\".txt").exists());
    assert!(!repo.join("x.txt").exists());
}

/// Counter-review of code review 2026-11-25, B6: `--stdin-paths` drops a `\r` at the end of a
/// line, so a name ending with one made the whole Put Back fail. It is kept, the rest put back.
#[cfg(unix)]
#[test]
fn put_back_half_done_keeps_a_file_whose_name_ends_with_a_carriage_return() {
    let area = Area::new("put_back_cr");
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("base.txt"), "base\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "main"]);
    git(&repo, &["checkout", "-q", "-b", "other"]);
    let others = [("x\r", "cr\n"), ("y.txt", "why\n")];
    for (name, text) in others {
        std::fs::write(repo.join(name), text).unwrap();
    }
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "other"]);
    git(&repo, &["checkout", "-q", "main"]);
    for (name, text) in others {
        std::fs::write(repo.join(name), text).unwrap();
    }
    let listed: Vec<String> = others.iter().map(|(name, _)| name.to_string()).collect();

    let done = ops::put_back_half_done(root(&repo), "other", &listed).expect("Put Back");
    assert_eq!(done.put_back, 1, "{done:?}");
    assert_eq!(done.kept, ["x\r"]);
    assert!(!repo.join("y.txt").exists());
}

/// A repository on `main` with `a.txt` (three lines), `t.txt` and `m.txt`, and `other`
/// changing the first two.
fn autostash_repo(area: &Area) -> PathBuf {
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("a.txt"), "l1\nl2\nl3\n").unwrap();
    std::fs::write(repo.join("t.txt"), "base\n").unwrap();
    std::fs::write(repo.join("m.txt"), "m\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "main"]);
    git(&repo, &["checkout", "-q", "-b", "other"]);
    std::fs::write(repo.join("a.txt"), "l1\nl2\nl3\nother1\nother2\n").unwrap();
    std::fs::write(repo.join("t.txt"), "other-t\n").unwrap();
    git(&repo, &["commit", "-q", "-am", "other"]);
    git(&repo, &["checkout", "-q", "main"]);
    repo
}

const AUTOSTASH: &str = "CtrlGit autostash before checking out 'other'";

/// The stash on top named as a checkout with autostash names its own: its message and the
/// short id of its commit.
fn autostash_on_top(repo: &Path) -> ops::AutostashName {
    ops::AutostashName {
        message: AUTOSTASH.to_string(),
        id: git(repo, &["rev-parse", "--short", "stash@{0}"])
            .trim()
            .to_string(),
    }
}

/// Code review 2026-11-25, A8 and its counter-review: the autostash of a cancelled checkout is
/// found by its message and popped by its id, wherever it is in the list. Files already in
/// conflict (a second autostash's pop, in Finish) make it say so and keep the stash, never
/// "conflicts" for a pop git refused.
#[test]
fn the_autostash_of_a_cancelled_checkout_is_popped_by_its_id_and_never_onto_conflicts() {
    let area = Area::new("autostash_pop");
    let repo = autostash_repo(&area);
    std::fs::write(repo.join("m.txt"), "mine-m\n").unwrap();
    git(&repo, &["stash", "push", "-q", "-u", "-m", AUTOSTASH]);
    let id = ops::autostash_id(root(&repo), &autostash_on_top(&repo))
        .unwrap()
        .expect("the autostash");
    // A second one with the same message, conflicting on `other`.
    std::fs::write(repo.join("a.txt"), "l1\nl2\nl3\noth\n").unwrap();
    git(&repo, &["stash", "push", "-q", "-u", "-m", AUTOSTASH]);
    git(&repo, &["checkout", "-q", "other"]);
    let _ = common::git()
        .args(["stash", "pop", "--index", "stash@{0}"])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert!(!git(&repo, &["ls-files", "-u"]).is_empty(), "a conflict");

    let popped = ops::pop_autostash_id(root(&repo), &id).unwrap();
    assert!(
        matches!(&popped, ops::AutostashPopped::NotApplied(why) if why.contains("conflict")),
        "{popped:?}"
    );
    assert_eq!(std::fs::read_to_string(repo.join("m.txt")).unwrap(), "m\n");
    assert_eq!(
        git(&repo, &["stash", "list"]).lines().count(),
        2,
        "both kept"
    );

    // Conflicts resolved: the first one, now second in the list, is applied.
    git(&repo, &["checkout", "-q", "--theirs", "--", "a.txt"]);
    git(&repo, &["reset", "-q"]);
    git(&repo, &["checkout", "-q", "--", "a.txt"]);
    assert_eq!(
        ops::pop_autostash_id(root(&repo), &id).unwrap(),
        ops::AutostashPopped::Applied
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("m.txt")).unwrap(),
        "mine-m\n"
    );
    assert_eq!(
        git(&repo, &["stash", "list"]).lines().count(),
        1,
        "the other one"
    );
    let mut other = autostash_on_top(&repo);
    other.message = "not there".to_string();
    assert!(ops::autostash_id(root(&repo), &other).unwrap().is_none());
}

/// Code review 2026-11-25, phase 6, left open: the autostash of a cancelled checkout dropped by
/// hand, with an older stash of the same message in the list (a checkout of the same branch
/// cancelled before), was taken for that one, found by its message, and Put Back or Finish
/// applied it. It is found by the id git gave it: gone is gone.
#[test]
fn an_autostash_dropped_by_hand_is_never_taken_for_an_older_one_with_its_message() {
    let area = Area::new("autostash_dropped");
    let repo = autostash_repo(&area);
    std::fs::write(repo.join("old.txt"), "an older autostash\n").unwrap();
    git(
        &repo,
        &[
            "stash", "push", "-q", "-u", "-m", AUTOSTASH, "--", "old.txt",
        ],
    );
    let older = git(&repo, &["rev-parse", "stash@{0}"]).trim().to_string();
    std::fs::write(repo.join("m.txt"), "mine-m\n").unwrap();
    git(&repo, &["stash", "push", "-q", "-u", "-m", AUTOSTASH]);
    let name = autostash_on_top(&repo);
    let id = ops::autostash_id(root(&repo), &name).unwrap();
    assert_eq!(
        id,
        Some(git(&repo, &["rev-parse", "stash@{0}"]).trim().to_string())
    );

    git(&repo, &["stash", "drop", "-q", "stash@{0}"]);
    assert_eq!(
        ops::autostash_id(root(&repo), &name).unwrap(),
        None,
        "the older stash with the same message is not the one named"
    );
    assert_eq!(git(&repo, &["rev-parse", "stash@{0}"]).trim(), older);
}

/// Counter-review of code review 2026-11-25, A8: an autostash holding an untracked file that is
/// there now is applied to the tracked files and stops on it: said as such, never "not
/// applied".
#[test]
fn an_autostash_whose_untracked_file_is_in_the_way_says_what_it_applied() {
    let area = Area::new("autostash_untracked");
    let repo = autostash_repo(&area);
    std::fs::write(repo.join("m.txt"), "mine-m\n").unwrap();
    std::fs::write(repo.join("u.txt"), "mine-u\n").unwrap();
    git(&repo, &["stash", "push", "-q", "-u", "-m", AUTOSTASH]);
    let id = ops::autostash_id(root(&repo), &autostash_on_top(&repo))
        .unwrap()
        .unwrap();
    std::fs::write(repo.join("u.txt"), "in the way\n").unwrap();

    let popped = ops::pop_autostash_id(root(&repo), &id).unwrap();
    assert!(
        matches!(popped, ops::AutostashPopped::UntrackedKept(_)),
        "{popped:?}"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("m.txt")).unwrap(),
        "mine-m\n"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("u.txt")).unwrap(),
        "in the way\n"
    );
    assert_eq!(git(&repo, &["stash", "list"]).lines().count(), 1, "kept");

    // A tracked file in the way too: git refuses the merge, then says the same about the
    // untracked one, having applied nothing.
    git(&repo, &["checkout", "-q", "--", "m.txt"]);
    std::fs::write(repo.join("m.txt"), "partial\n").unwrap();
    let popped = ops::pop_autostash_id(root(&repo), &id).unwrap();
    assert!(
        matches!(popped, ops::AutostashPopped::NotApplied(_)),
        "{popped:?}"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("m.txt")).unwrap(),
        "partial\n"
    );
}

/// Code review 2026-11-26, M4: *Finish Checking Out* applies the autostash on the branch it
/// checked out. When its untracked file is tracked there, git applies the changes to tracked
/// files and refuses the untracked one; on a branch that changed the same file (merged with the
/// user's change) the file differs from the stash's, and the pop was said `NotApplied` ("could
/// not be applied again … still kept") while the change was in the file. Said from the files
/// that were clean before the pop and are changed after it.
#[test]
fn area3_finish_says_the_tracked_changes_came_back_on_a_branch_that_changed_them_too() {
    let area = Area::new("finish_untracked");
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("a.txt"), "1\n2\n3\n4\n5\n6\n7\n8\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "target"]);
    std::fs::write(repo.join("a.txt"), "one\n2\n3\n4\n5\n6\n7\n8\n").unwrap();
    std::fs::write(repo.join("new.txt"), "the branch's\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "target"]);
    git(&repo, &["checkout", "-q", "main"]);
    std::fs::write(repo.join("a.txt"), "1\n2\n3\n4\n5\n6\n7\neight (mine)\n").unwrap();
    std::fs::write(repo.join("new.txt"), "mine\n").unwrap();
    git(
        &repo,
        &[
            "stash",
            "push",
            "-q",
            "--include-untracked",
            "-m",
            "CtrlGit autostash before checking out 'target'",
        ],
    );
    let id = git(&repo, &["rev-parse", "stash@{0}"]).trim().to_string();
    git(&repo, &["checkout", "-q", "target"]);

    let popped = ops::pop_autostash_id(root(&repo), &id).expect("read");
    assert_eq!(
        std::fs::read_to_string(repo.join("a.txt")).unwrap(),
        "one\n2\n3\n4\n5\n6\n7\neight (mine)\n"
    );
    assert!(
        matches!(popped, ops::AutostashPopped::UntrackedKept(_)),
        "the change to a.txt is back, but the pop is said: {popped:?}"
    );
    assert_eq!(git(&repo, &["stash", "list"]).lines().count(), 1, "kept");
}

/// Counter-review of code review 2026-11-26, M4: the branch checked out already has the
/// stash's very change of `a.txt` (and tracks its untracked `new.txt`): after the pop the file
/// is as in HEAD, so not "changed", but it holds the user's change: said as applied, the
/// untracked file kept.
#[test]
fn an_autostash_whose_change_the_branch_already_has_is_said_applied() {
    let area = Area::new("same_change");
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("a.txt"), "1\n2\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-q", "-b", "target"]);
    std::fs::write(repo.join("a.txt"), "1\ntwo\n").unwrap();
    std::fs::write(repo.join("new.txt"), "the branch's\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "target"]);
    git(&repo, &["checkout", "-q", "main"]);
    std::fs::write(repo.join("a.txt"), "1\ntwo\n").unwrap();
    std::fs::write(repo.join("new.txt"), "mine\n").unwrap();
    git(&repo, &["stash", "push", "-q", "-u", "-m", AUTOSTASH]);
    let id = git(&repo, &["rev-parse", "stash@{0}"]).trim().to_string();
    git(&repo, &["checkout", "-q", "target"]);

    let popped = ops::pop_autostash_id(root(&repo), &id).expect("read");
    assert!(
        matches!(popped, ops::AutostashPopped::UntrackedKept(_)),
        "{popped:?}"
    );
    assert_eq!(git(&repo, &["stash", "list"]).lines().count(), 1, "kept");
}

#[test]
fn a_lock_another_program_took_while_a_command_that_does_not_write_ran_is_left_alone() {
    let area = Area::new("other_lock");
    let repo = slow_repo(&area);
    let cancel = Arc::new(AtomicBool::new(false));
    let running = {
        let (cancel, root) = (cancel.clone(), root(&repo).to_string());
        // A command that writes neither the index nor HEAD (a fetch, a push…): here a wait.
        std::thread::spawn(move || {
            cancellable(cancel, || {
                ctrlgit_core::git_exec(&root, &["-c", "alias.wait=!sleep 30", "wait"])
            })
        })
    };
    std::thread::sleep(Duration::from_millis(500));
    // A git in a terminal takes the index's lock meanwhile.
    std::fs::write(repo.join(".git/index.lock"), "").unwrap();
    cancel.store(true, Ordering::Relaxed);
    let error = running.join().unwrap().expect_err("cancelled").to_string();
    assert!(is_cancelled(&error), "{error}");
    assert!(!stopped_while_writing(&error), "{error}");
    assert!(
        repo.join(".git/index.lock").exists(),
        "a lock CtrlGit's command could not have taken is not CtrlGit's"
    );
    std::fs::remove_file(repo.join(".git/index.lock")).unwrap();
}

/// Plan after review 2026-11-25, phase 7 (a case never tried): a `submodule update` stopped
/// with *Cancel* while it checks a submodule out. git moves the submodule's HEAD last, so it
/// stays at the commit it was on; the files it had written stay (changes of the submodule's,
/// which the parent's list does not show: `--ignore-submodules=dirty`, roadmap "File scritti
/// dentro un sottomodulo da un `submodule update` annullato"); the lock it held in the
/// submodule's Git directory is removed, so the next update runs at once and finishes.
#[test]
fn a_cancelled_submodule_update_leaves_the_submodule_at_its_commit_and_no_lock() {
    let area = Area::new("submodule_update");
    let library = area.0.join("library");
    std::fs::create_dir_all(library.join("dir")).unwrap();
    git(&library, &["init", "-q", "-b", "main"]);
    git(&library, &["config", "user.name", "CtrlGit Test"]);
    git(&library, &["config", "user.email", "test@example.invalid"]);
    // Git for Windows sets `core.autocrlf=true` for the whole system, which the discard of
    // CtrlGit reads: the files it wrote back would show as changed.
    git(&library, &["config", "core.autocrlf", "false"]);
    for i in 0..FILES {
        std::fs::write(
            library.join(format!("dir/f{i:02}.txt")),
            format!("main {i}\n"),
        )
        .unwrap();
    }
    git(&library, &["add", "."]);
    git(&library, &["commit", "-q", "-m", "main"]);
    let first = git(&library, &["rev-parse", "HEAD"]).trim().to_string();
    for i in 0..FILES {
        std::fs::write(
            library.join(format!("dir/f{i:02}.txt")),
            format!("other {i}\n"),
        )
        .unwrap();
    }
    git(&library, &["commit", "-q", "-am", "other"]);
    let second = git(&library, &["rev-parse", "HEAD"]).trim().to_string();

    let parent = area.0.join("parent");
    std::fs::create_dir_all(&parent).unwrap();
    git(&parent, &["init", "-q", "-b", "main"]);
    git(&parent, &["config", "user.name", "CtrlGit Test"]);
    git(&parent, &["config", "user.email", "test@example.invalid"]);
    git(&parent, &["config", "core.autocrlf", "false"]);
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            root(&library),
            "sub",
        ],
    );
    git(&parent, &["commit", "-q", "-m", "sub at other"]);
    let sub = parent.join("sub");
    git(&sub, &["config", "core.autocrlf", "false"]);
    git(&sub, &["checkout", "-q", &first]);
    // Every file git writes in the submodule from here on takes a fifth of a second.
    let modules = parent.join(".git/modules/sub");
    std::fs::create_dir_all(modules.join("info")).unwrap();
    std::fs::write(modules.join("info/attributes"), "*.txt filter=slow\n").unwrap();
    git(&sub, &["config", "filter.slow.smudge", "sleep 0.2; cat"]);
    git(&sub, &["config", "filter.slow.clean", "cat"]);
    let written = || written_by_other(&sub);
    assert_eq!(written(), 0);

    let cancel = Arc::new(AtomicBool::new(false));
    let running = {
        let (cancel, root) = (cancel.clone(), root(&parent).to_string());
        std::thread::spawn(move || {
            cancellable(cancel, || {
                ops::update_submodules(&root, Some(&["sub".to_string()]), false)
            })
        })
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    while written() < 3 {
        assert!(Instant::now() < deadline, "the update never started");
        if running.is_finished() {
            // What git said is all there is to tell why (seen once on Windows, 24/12/2026).
            let said = running.join().unwrap();
            panic!("the update ended before the cancel: {said:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    cancel.store(true, Ordering::Relaxed);
    let error = running
        .join()
        .unwrap()
        .expect_err("a cancelled update is no success")
        .to_string();
    eprintln!("said: {error}");
    assert!(is_cancelled(&error), "{error}");
    assert!(stopped_while_writing(&error), "{error}");

    // The submodule's HEAD did not move; no lock is left in its Git directory; some files of
    // the other commit were written there.
    assert_eq!(git(&sub, &["rev-parse", "HEAD"]).trim(), first);
    assert!(!modules.join("index.lock").exists(), "the lock is removed");
    assert!(!modules.join("HEAD.lock").exists());
    let left = written();
    assert!((3..FILES).contains(&left), "{left} of {FILES}");
    // The parent's list, as CtrlGit reads it, shows the submodule as it was (at its commit, not
    // the one recorded); the files written are changes inside it.
    assert_eq!(
        git(
            &parent,
            &["status", "--porcelain", "--ignore-submodules=dirty"]
        )
        .trim(),
        "M sub"
    );
    assert!(git(&sub, &["status", "--porcelain"]).lines().count() >= left);

    // No lock stops the next update, but git refuses it: the files it wrote look like local
    // changes of the submodule's it would overwrite.
    let refused = ops::update_submodules(root(&parent), Some(&["sub".to_string()]), false)
        .expect_err("git refuses to overwrite them")
        .to_string();
    assert!(
        refused.contains("would be overwritten by checkout"),
        "{refused}"
    );
    // *Discard Submodule Changes*, which the app names for it, puts them back and checks the
    // recorded commit out: the update is done.
    let preview = ops::submodule_discard_preview(root(&parent), "sub").expect("preview");
    assert!(preview.changed.len() >= left, "{preview:?}");
    ops::discard_submodule_changes(root(&parent), "sub", &preview, false).expect("discarded");
    assert_eq!(git(&sub, &["rev-parse", "HEAD"]).trim(), second);
    assert_eq!(written(), FILES);
    assert_eq!(git(&parent, &["status", "--porcelain"]), "");
}
