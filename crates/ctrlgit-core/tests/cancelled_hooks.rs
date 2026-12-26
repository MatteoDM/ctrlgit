//! *Cancel* while a hook of the repository runs. A hook may have taken the user's changes out of
//! the files while it checks what is staged (the pre-commit framework, lint-staged), and puts them
//! back only when it is interrupted as `Ctrl+C` interrupts it: so it is, on Linux and macOS, and
//! gets the time to. Everywhere what it wrote is kept: it may be all that says where they are.
//!
//! `CTRLGIT_PRE_COMMIT=<folder with the pre_commit Python package>` runs the first test with the
//! real framework too.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::error::AppResult;
use ctrlgit_core::git::exec::{cancellable, is_cancelled, written_before_cancel};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    /// `a.txt` staged and changed again, `b.txt` changed and not staged.
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_cancelled_hooks_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let repo = Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap());
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit Test"]);
        repo.git(&["config", "user.email", "test@example.invalid"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        for name in ["a.txt", "b.txt"] {
            fs::write(repo.0.join(name), "committed\n").unwrap();
        }
        repo.git(&["add", "."]);
        repo.git(&["commit", "-q", "-m", "base"]);
        fs::write(repo.0.join("a.txt"), "staged\n").unwrap();
        repo.git(&["add", "a.txt"]);
        fs::write(repo.0.join("a.txt"), "staged\nand not staged\n").unwrap();
        fs::write(repo.0.join("b.txt"), "hours of work\n").unwrap();
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn hook(&self, name: &str, script: &str) {
        let hook = self.0.join(".git/hooks").join(name);
        fs::create_dir_all(hook.parent().unwrap()).unwrap();
        let script = format!("#!/bin/sh\n{script}\n");
        #[cfg(unix)]
        common::write_executable(&hook, script);
        #[cfg(not(unix))]
        fs::write(&hook, script).unwrap();
    }

    #[cfg(unix)]
    fn keeps_the_work(&self) -> bool {
        let read = |name: &str| fs::read_to_string(self.0.join(name)).unwrap();
        read("a.txt") == "staged\nand not staged\n" && read("b.txt") == "hours of work\n"
    }

    /// Runs `action` and cancels it once the hook wrote `.git/ready`: its error, and how long the
    /// cancel took.
    fn cancelled(
        &self,
        action: impl FnOnce(&str) -> AppResult<()> + Send + 'static,
    ) -> (String, Duration) {
        let cancel = Arc::new(AtomicBool::new(false));
        let running = {
            let (cancel, root) = (cancel.clone(), self.root().to_string());
            std::thread::spawn(move || cancellable(cancel, || action(&root)))
        };
        let deadline = Instant::now() + Duration::from_secs(60);
        while !self.0.join(".git/ready").exists() {
            assert!(Instant::now() < deadline, "the hook never started");
            assert!(!running.is_finished(), "{:?}", running.join());
            std::thread::sleep(Duration::from_millis(5));
        }
        let started = Instant::now();
        cancel.store(true, Ordering::Relaxed);
        let error = running.join().unwrap().expect_err("cancelled").to_string();
        (error, started.elapsed())
    }
}

fn commit(root: &str) -> AppResult<()> {
    ctrlgit_core::ops::commit_changes_ext(root, "message", false, false, None).map(|_| ())
}

/// As the pre-commit framework does it: the unstaged changes saved in a patch, named, taken out,
/// and put back when it is interrupted, `slow` seconds later.
#[cfg(unix)]
fn puts_changes_aside(slow: u32) -> String {
    format!(
        "patch=\"$PWD/.git/patch-1\"\n\
         git diff --binary > \"$patch\"\n\
         echo \"[INFO] Stashing unstaged files to $patch.\" >&2\n\
         git checkout -q -- .\n\
         trap 'sleep {slow}; git apply \"$patch\"; \
         echo \"[INFO] Restored changes from $patch.\" >&2; exit 1' INT\n\
         touch .git/ready\n\
         sleep 60"
    )
}

#[cfg(unix)]
#[test]
fn commit_create__cancelled_in_a_hook_that_put_the_changes_aside_gives_them_back() {
    // Longer than the two seconds a stopped git gets: writing many files back takes time.
    for slow in [0, 3] {
        let repo = Repo::new();
        repo.hook("pre-commit", &puts_changes_aside(slow));
        let (error, took) = repo.cancelled(commit);
        assert!(is_cancelled(&error), "{error}");
        assert!(repo.keeps_the_work(), "{slow}: {error}");
        assert!(!repo.0.join(".git/index.lock").exists());
        let line = written_before_cancel(&error).expect("the hook's line");
        assert!(line.starts_with("[INFO] Restored changes from "), "{line}");
        eprintln!("the hook put them back in {slow} s: cancelled in {took:?}");
    }
    let Some(package) = std::env::var_os("CTRLGIT_PRE_COMMIT") else {
        return;
    };
    let repo = Repo::new();
    fs::write(
        repo.0.join(".pre-commit-config.yaml"),
        "repos:\n- repo: local\n  hooks:\n  - id: slow\n    name: slow\n    language: system\n    \
         entry: sh -c \"touch .git/ready; sleep 60\"\n    pass_filenames: false\n",
    )
    .unwrap();
    repo.git(&["add", ".pre-commit-config.yaml"]);
    repo.hook(
        "pre-commit",
        &format!(
            "export PYTHONPATH='{}' PRE_COMMIT_HOME=\"$PWD/.git/home\"\n\
             exec python3 -mpre_commit hook-impl --config=.pre-commit-config.yaml \
             --hook-type=pre-commit --hook-dir \"$PWD/.git/hooks\" -- \"$@\"",
            package.to_string_lossy()
        ),
    );
    let (error, took) = repo.cancelled(commit);
    assert!(repo.keeps_the_work(), "the real framework: {error}");
    eprintln!("the real pre-commit: cancelled in {took:?}, {error}");
}

/// V5C-4: a hook set in the settings (`hook.<name>.command`, Git 2.54 and later) is interrupted and
/// waited for as one of the hooks folder.
#[cfg(unix)]
#[test]
fn commit_create__cancelled_in_a_hook_of_the_settings_gives_the_changes_back() {
    let repo = Repo::new();
    let script = repo.0.join(".git/aside.sh");
    common::write_executable(&script, format!("#!/bin/sh\n{}\n", puts_changes_aside(3)));
    repo.git(&["config", "hook.aside.command", script.to_str().unwrap()]);
    repo.git(&["config", "hook.aside.event", "pre-commit"]);
    // Git 2.54 and later run it.
    let listed = common::git()
        .args(["hook", "list", "pre-commit"])
        .current_dir(&repo.0)
        .output()
        .unwrap();
    if !String::from_utf8_lossy(&listed.stdout).contains("aside") {
        eprintln!("this git runs no hook of the settings");
        return;
    }
    let (error, _) = repo.cancelled(commit);
    assert!(is_cancelled(&error), "{error}");
    assert!(repo.keeps_the_work(), "{error}");
}

/// Where the hook gets no chance to put them back (Windows), or does not: the line that names the
/// patch is in the error, and everything it wrote in the log the Git Console shows.
#[test]
fn commit_create__cancelled_in_a_hook_keeps_what_it_wrote() {
    let repo = Repo::new();
    repo.hook(
        "pre-commit",
        "echo '[INFO] Stashing unstaged files to /somewhere/patch-1.' >&2\n\
         echo 'checking the types...'\n\
         touch .git/ready\n\
         sleep 60",
    );
    let (error, _) = repo.cancelled(commit);
    assert!(is_cancelled(&error), "{error}");
    assert_eq!(
        written_before_cancel(&error),
        Some("[INFO] Stashing unstaged files to /somewhere/patch-1.")
    );
    let log = ctrlgit_core::get_git_command_log();
    let entry = log
        .iter()
        .find(|entry| entry.repo_path == repo.root() && entry.command.contains("commit"))
        .expect("the commit in the log");
    let written = format!("{}{}", entry.stdout, entry.stderr);
    for line in [
        "Stashing unstaged files",
        "checking the types...",
        "Cancelled",
    ] {
        assert!(written.contains(line), "{line}: {written}");
    }
}

/// A hook that writes nothing: the error is the one there always was.
#[test]
fn commit_create__cancelled_in_a_silent_hook_says_only_that() {
    let repo = Repo::new();
    repo.hook("pre-commit", "touch .git/ready\nsleep 60");
    let (error, took) = repo.cancelled(commit);
    assert!(is_cancelled(&error), "{error}");
    assert_eq!(written_before_cancel(&error), None);
    assert!(took < Duration::from_secs(5), "at once: {took:?}");
}

/// A push whose `pre-push` hook puts the changes aside too (the framework does for any stage), and
/// one in a repository with no such hook, which stops as always.
#[cfg(unix)]
#[test]
fn sync_push__cancelled_in_its_hook_gives_the_changes_back() {
    let repo = Repo::new();
    let remote = repo.0.join(".git/remote.git");
    repo.git(&["init", "-q", "--bare", remote.to_str().unwrap()]);
    repo.git(&["remote", "add", "origin", remote.to_str().unwrap()]);
    repo.hook("pre-push", &puts_changes_aside(0));
    let (error, _) = repo.cancelled(|root| ctrlgit_core::ops::push(root, None));
    assert!(is_cancelled(&error), "{error}");
    assert!(repo.keeps_the_work(), "{error}");
}

/// A hook that ignores the interrupt gets ten seconds, then `SIGTERM`; one that ignores both, two
/// more. A fetch, which runs no hook, does not wait for a helper that ignores the interrupt.
#[cfg(unix)]
#[test]
fn sync_cancel__a_hook_that_ignores_the_interrupt_is_stopped_all_the_same() {
    let hooks = [("INT", 10), ("INT TERM", 12)].map(|(ignored, seconds)| {
        std::thread::spawn(move || {
            let repo = Repo::new();
            let script = format!("trap '' {ignored}\ntouch .git/ready\nsleep 60");
            repo.hook("pre-commit", &script);
            let (error, took) = repo.cancelled(commit);
            assert!(is_cancelled(&error), "{error}");
            let expected = Duration::from_secs(seconds);
            assert!(
                took >= expected && took < expected + Duration::from_secs(4),
                "{ignored}: {took:?}"
            );
        })
    });
    let repo = Repo::new();
    repo.hook("pre-commit", "exit 0");
    let helper = repo.0.join(".git/slow-upload-pack");
    let ready = repo.0.join(".git/ready");
    let script = format!("trap '' INT\ntouch '{}'\nsleep 60", ready.display());
    common::write_executable(&helper, format!("#!/bin/sh\n{script}\n"));
    repo.git(&["remote", "add", "origin", repo.root()]);
    repo.git(&[
        "config",
        "remote.origin.uploadpack",
        helper.to_str().unwrap(),
    ]);
    let (error, took) = repo.cancelled(|root| {
        ctrlgit_core::git::exec::git_exec(root, &["fetch", "origin"]).map(|_| ())
    });
    assert!(is_cancelled(&error), "{error}");
    assert!(took < Duration::from_secs(3), "a fetch at once: {took:?}");
    for hook in hooks {
        hook.join().unwrap();
    }
}
