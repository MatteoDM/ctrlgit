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
