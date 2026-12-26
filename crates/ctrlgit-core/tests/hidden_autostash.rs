//! The uncommitted changes git sets aside before a pull, a merge or a rebase (`--autostash`) come
//! back when the action fails, or are in the list of stashes and the message says so: never left
//! where only `git fsck` finds them (phase 2 of the plan by roots; MERGEPULL-1, MERGEPULL-2,
//! FORGEHOOKS-2, CANCEL-1).

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::AppError;
#[cfg(unix)]
use ctrlgit_core::git::exec::{cancellable, is_cancelled};
use ctrlgit_core::ops::{self, PullMode, PullOptions, note_of};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(unix)]
use std::{
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

static NEXT: AtomicU64 = AtomicU64::new(0);

const MINE: &str = "one\ntwo\nMINE\n";

/// `me` cloned from `origin`, where `them` pushes.
struct Area {
    dir: PathBuf,
    me: PathBuf,
    them: PathBuf,
}

impl Drop for Area {
    fn drop(&mut self) {
        writable(&self.me.join("d"), true);
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Whether git can replace the files in `folder` (Unix).
fn writable(folder: &Path, yes: bool) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if yes { 0o755 } else { 0o555 };
        let _ = fs::set_permissions(folder, fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (folder, yes);
}

/// `file` kept from being replaced until this is dropped: its folder read-only on Unix, held open by
/// another program on Windows.
struct InUse {
    #[cfg(unix)]
    folder: PathBuf,
    #[cfg(windows)]
    _held: fs::File,
}

impl InUse {
    fn new(file: &Path) -> Self {
        #[cfg(unix)]
        {
            let folder = file.parent().unwrap().to_path_buf();
            writable(&folder, false);
            Self { folder }
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            Self {
                _held: fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1)
                    .open(file)
                    .unwrap(),
            }
        }
    }
}

#[cfg(unix)]
impl Drop for InUse {
    fn drop(&mut self) {
        writable(&self.folder, true);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn write(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn read(dir: &Path, path: &str) -> String {
    fs::read_to_string(dir.join(path)).unwrap_or_else(|error| format!("<{error}>"))
}

fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

impl Area {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_autostash_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
        let clone = |name: &str| {
            git(&dir, &["clone", "-q", "origin.git", name]);
            let clone = dir.join(name);
            for (key, value) in [
                ("user.name", "CtrlGit Test"),
                ("user.email", "test@example.invalid"),
                ("core.autocrlf", "false"),
                ("commit.gpgsign", "false"),
            ] {
                git(&clone, &["config", key, value]);
            }
            clone
        };
        let me = clone("me");
        git(&me, &["checkout", "-q", "-B", "main"]);
        write(&me, "a.txt", "one\ntwo\n");
        write(&me, "d/x.txt", "x\n");
        write(&me, ".gitattributes", "*.bin filter=held\n");
        commit(&me, "base");
        git(&me, &["push", "-q", "-u", "origin", "main"]);
        let them = clone("them");
        Self { dir, me, them }
    }

    fn root(&self) -> &str {
        self.me.to_str().unwrap()
    }

    /// They push `files`.
    fn pushed(&self, files: &[(&str, &str)]) {
        for (path, text) in files {
            write(&self.them, path, text);
        }
        commit(&self.them, "theirs");
        git(&self.them, &["push", "-q"]);
    }

    /// Git runs `smudge` for each `.bin` file it writes, and stops when it fails.
    fn filter(&self, smudge: &str) {
        git(&self.me, &["config", "filter.held.clean", "cat"]);
        git(&self.me, &["config", "filter.held.smudge", smudge]);
        git(&self.me, &["config", "filter.held.required", "true"]);
    }

    fn pull(&self, mode: PullMode) -> Result<(), AppError> {
        let options = PullOptions {
            autostash: true,
            ..PullOptions::default()
        };
        ops::pull(self.root(), mode, options).map(|_| ())
    }

    fn stashes(&self) -> String {
        git(&self.me, &["stash", "list", "--format=%gs"])
    }

    fn set_aside(&self) -> bool {
        self.me.join(".git/MERGE_AUTOSTASH").exists()
    }
}

#[test]
fn sync_pull__stopped_midway_puts_the_changes_back() {
    let area = Area::new("filter");
    area.pushed(&[("a_new.txt", "new\n"), ("f.bin", "data\n")]);
    area.filter("false");
    write(&area.me, "a.txt", MINE);

    let error = area.pull(PullMode::Merge).unwrap_err().to_string();

    assert_eq!(read(&area.me, "a.txt"), MINE, "{error}");
    assert_eq!(area.stashes(), "");
    assert!(!area.set_aside());
    let note = note_of(&error).expect("said");
    assert!(
        error.starts_with("Your uncommitted changes are back in the files."),
        "{error}"
    );
    // The new file git had written stops the next pull: named.
    assert!(note.contains("'a_new.txt'"), "{note}");
    assert!(error.contains("smudge filter held failed"), "{error}");

    fs::remove_file(area.me.join("a_new.txt")).unwrap();
    let _ = fs::remove_file(area.me.join("f.bin"));
    area.filter("cat");
    area.pull(PullMode::Merge).unwrap();
    assert_eq!(read(&area.me, "a.txt"), MINE);
    assert_eq!(read(&area.me, "f.bin"), "data\n");
}

#[test]
fn sync_pull__stopped_midway_with_a_file_in_use_puts_them_in_the_stash_list() {
    let area = Area::new("in_use");
    area.pushed(&[("b.txt", "theirs\n")]);
    write(&area.me, "a.txt", MINE);
    write(&area.me, "d/x.txt", "x\nMINE\n");
    let error = {
        let _held = InUse::new(&area.me.join("d/x.txt"));
        area.pull(PullMode::Merge).unwrap_err().to_string()
    };

    assert_eq!(area.stashes(), "autostash", "{error}");
    assert!(!area.set_aside());
    let note = note_of(&error).expect("said");
    assert!(
        note.starts_with(
            "Your uncommitted changes are in the stash (its 'autostash' entry): discard what is \
             left in the files, then apply it"
        ),
        "{note}"
    );
    // As it says.
    git(&area.me, &["checkout", "-q", "--", "."]);
    git(&area.me, &["stash", "pop", "-q"]);
    assert_eq!(read(&area.me, "a.txt"), MINE);
    assert_eq!(read(&area.me, "d/x.txt"), "x\nMINE\n");
}

/// A pull that rebases, and one that git refuses over a file in its way: git puts the changes back
/// by itself, and nothing more is said.
#[test]
fn sync_pull__a_refusal_of_git_says_nothing_of_the_changes() {
    let area = Area::new("refused");
    area.pushed(&[("new.txt", "theirs\n")]);
    write(&area.me, "a.txt", MINE);
    write(&area.me, "new.txt", "mine\n");
    for mode in [PullMode::Merge, PullMode::Rebase] {
        let error = area.pull(mode).unwrap_err().to_string();
        assert_eq!(note_of(&error), None, "{error}");
        assert_eq!(read(&area.me, "a.txt"), MINE);
        assert_eq!(read(&area.me, "new.txt"), "mine\n");
        assert_eq!(area.stashes(), "");
    }
}

/// Git up to 2.43 writes the new autostash over the one left there.
#[test]
fn sync_pull__is_refused_over_changes_still_set_aside() {
    let area = Area::new("over");
    area.pushed(&[("b.txt", "theirs\n")]);
    write(&area.me, "a.txt", MINE);
    let held = git(&area.me, &["stash", "create"]);
    git(&area.me, &["update-ref", "MERGE_AUTOSTASH", &held]);
    git(&area.me, &["checkout", "-q", "--", "."]);
    write(&area.me, "a.txt", "one\ntwo\nLATER\n");

    let Err(AppError::Refused(why)) = area.pull(PullMode::Merge) else {
        panic!("the pull ran");
    };
    assert!(why.starts_with("Nothing was pulled: "), "{why}");
    assert!(why.contains(ops::PUT_IN_THE_STASH_LIST), "{why}");
    for (error, start) in [
        (
            ops::merge(area.root(), "origin/main"),
            "Nothing was merged: ",
        ),
        (
            ops::fast_forward(area.root(), "origin/main"),
            "Nothing was fast-forwarded: ",
        ),
    ] {
        assert!(
            matches!(&error, Err(AppError::Refused(why)) if why.starts_with(start)),
            "{error:?}"
        );
    }
    assert_eq!(
        git(&area.me, &["rev-parse", "MERGE_AUTOSTASH"]),
        held,
        "still there"
    );

    // The way out it names.
    ops::list_the_autostash(area.root()).unwrap();
    assert_eq!(git(&area.me, &["rev-parse", "stash@{0}"]), held);
    area.pull(PullMode::Merge).unwrap();
    assert_eq!(read(&area.me, "a.txt"), "one\ntwo\nLATER\n");
    assert!(matches!(
        ops::list_the_autostash(area.root()),
        Err(AppError::Refused(_))
    ));
}

#[test]
fn merge_into_current__stopped_midway_puts_the_changes_back() {
    for fast_forward in [false, true] {
        let area = Area::new("merge");
        area.pushed(&[("f.bin", "data\n")]);
        git(&area.me, &["fetch", "-q"]);
        git(&area.me, &["config", "merge.autoStash", "true"]);
        area.filter("false");
        write(&area.me, "a.txt", MINE);

        let error = if fast_forward {
            ops::fast_forward(area.root(), "origin/main")
        } else {
            ops::merge(area.root(), "origin/main")
        }
        .unwrap_err()
        .to_string();

        assert_eq!(read(&area.me, "a.txt"), MINE, "{error}");
        assert!(note_of(&error).is_some(), "{error}");
        assert!(!area.set_aside());
    }
}

/// A squash merge done keeps them aside until its commit: nothing is taken from it.
#[test]
fn merge_into_current__a_squash_keeps_its_autostash() {
    let area = Area::new("squash");
    area.pushed(&[("b.txt", "theirs\n")]);
    git(&area.me, &["fetch", "-q"]);
    git(&area.me, &["config", "merge.autoStash", "true"]);
    git(
        &area.me,
        &["config", "branch.main.mergeOptions", "--squash"],
    );
    write(&area.me, "c.txt", "mine\n");
    commit(&area.me, "mine");
    write(&area.me, "a.txt", MINE);

    ops::merge(area.root(), "origin/main").unwrap();

    assert!(area.set_aside());
    git(&area.me, &["commit", "-q", "-m", "squashed"]);
    assert_eq!(read(&area.me, "a.txt"), MINE);
}

/// Git forgets the changes before it finds out that it cannot go back: the next *Abort* left them
/// nowhere.
#[test]
fn operation_abort__refused_keeps_the_autostash() {
    let area = Area::new("abort");
    write(&area.them, "b.txt", "theirs\n");
    area.pushed(&[("d/x.txt", "theirs\n")]);
    write(&area.me, "b.txt", "mine\n");
    commit(&area.me, "mine");
    write(&area.me, "a.txt", MINE);
    area.pull(PullMode::Merge).unwrap_err();
    assert!(area.set_aside(), "stopped on the conflict of b.txt");

    let error = {
        let _held = InUse::new(&area.me.join("d/x.txt"));
        ops::abort_operation(area.root(), "merge")
            .unwrap_err()
            .to_string()
    };
    assert!(area.set_aside(), "{error}");
    assert!(
        error.contains("they come back when it ends"),
        "said: {error}"
    );

    ops::abort_operation(area.root(), "merge").unwrap();
    assert_eq!(read(&area.me, "a.txt"), MINE);
    assert!(!area.set_aside());
}

/// A rebase that cannot start is over: nothing is left in progress, and the changes are back or in
/// the list. Git 2.56 puts them back itself after a hook's refusal, not when a file is in use.
#[test]
fn rebase_drop_commits__one_git_cannot_start_leaves_nothing_in_progress() {
    let area = Area::new("drop");
    write(&area.me, "one.txt", "1\n");
    commit(&area.me, "one");
    write(&area.me, "two.txt", "2\n");
    commit(&area.me, "two");
    let one = git(&area.me, &["rev-parse", "HEAD~1"]);
    write(&area.me, "a.txt", MINE);
    write(&area.me, "d/x.txt", "x\nMINE\n");
    let error = {
        let _held = InUse::new(&area.me.join("d/x.txt"));
        ctrlgit_core::interactive_rebase::drop_commits(area.root(), &[one])
            .unwrap_err()
            .to_string()
    };

    assert!(!area.me.join(".git/rebase-merge").exists(), "{error}");
    assert_eq!(area.stashes(), "autostash", "{error}");
    assert!(
        error.contains("Your uncommitted changes are in the stash"),
        "{error}"
    );
    assert!(!error.contains("continue, or abort"), "{error}");
    assert_eq!(git(&area.me, &["log", "-1", "--format=%s"]), "two");
}

/// *Cancel* while git runs `what` (a marker file it writes): the error of the pull.
#[cfg(unix)]
fn pull_cancelled(area: &Area) -> String {
    let cancel = Arc::new(AtomicBool::new(false));
    let marker = area.dir.join("running");
    let stop = {
        let (cancel, marker) = (cancel.clone(), marker.clone());
        std::thread::spawn(move || {
            let end = Instant::now() + Duration::from_secs(20);
            while !marker.exists() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(5));
            }
            cancel.store(true, Ordering::Relaxed);
        })
    };
    let result = cancellable(cancel, || area.pull(PullMode::Merge));
    stop.join().unwrap();
    assert!(marker.exists(), "git never got there: {result:?}");
    result.unwrap_err().to_string()
}

#[cfg(unix)]
#[test]
fn sync_pull__cancelled_in_the_merge_puts_the_changes_back() {
    let area = Area::new("cancel");
    area.pushed(&[("f.bin", "data\n")]);
    let marker = area.dir.join("running");
    area.filter(&format!("touch '{}'; sleep 20; cat", marker.display()));
    write(&area.me, "a.txt", MINE);

    let error = pull_cancelled(&area);

    assert!(is_cancelled(&error), "{error}");
    assert_eq!(
        note_of(&error),
        Some("Your uncommitted changes are back in the files.")
    );
    assert_eq!(read(&area.me, "a.txt"), MINE);
    assert!(!area.set_aside());
}

/// The branch had moved: never "cancelled", as nothing of the pull is missing.
#[cfg(unix)]
#[test]
fn sync_pull__cancelled_in_its_post_merge_hook_says_it_pulled() {
    use std::os::unix::fs::PermissionsExt;
    let area = Area::new("post_merge");
    area.pushed(&[("b.txt", "theirs\n")]);
    let marker = area.dir.join("running");
    let hook = area.me.join(".git/hooks/post-merge");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(
        &hook,
        format!("#!/bin/sh\ntouch '{}'\nexec sleep 20\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    write(&area.me, "a.txt", MINE);

    let error = pull_cancelled(&area);

    assert!(!is_cancelled(&error), "{error}");
    assert!(
        error.starts_with("Pulled, but Git was stopped before its end"),
        "{error}"
    );
    assert!(
        error.contains("Your uncommitted changes are back in the files."),
        "{error}"
    );
    assert!(ops::is_partly_done(&error));
    assert_eq!(read(&area.me, "b.txt"), "theirs\n");
    assert_eq!(read(&area.me, "a.txt"), MINE);
}

/// Changes an earlier pull left aside are not the rebase's: stopped on a conflict, it put them in the
/// stash list and spoke of them; refused by a hook, it put them in the files.
#[test]
fn rebase_onto__leaves_what_an_earlier_pull_set_aside() {
    for conflict in [true, false] {
        let area = Area::new("earlier");
        let me = &area.me;
        git(me, &["checkout", "-q", "-b", "topic"]);
        write(me, "d/x.txt", "topic\n");
        commit(me, "topic");
        git(me, &["checkout", "-q", "main"]);
        write(me, if conflict { "d/x.txt" } else { "n.bin" }, "main\n");
        commit(me, "main moves");
        git(me, &["checkout", "-q", "topic"]);
        write(me, "a.txt", MINE);
        let earlier = git(me, &["stash", "create"]);
        git(me, &["checkout", "-q", "--", "a.txt"]);
        git(me, &["update-ref", "MERGE_AUTOSTASH", &earlier]);
        if !conflict {
            // It cannot get to the base.
            area.filter("false");
        }

        let error = ops::rebase(area.root(), "main", None)
            .unwrap_err()
            .to_string();

        assert!(note_of(&error).is_none(), "{error}");
        assert!(area.set_aside(), "{error}");
        assert_eq!(area.stashes(), "", "{error}");
        assert_eq!(read(me, "a.txt"), "one\ntwo\n", "{error}");
    }
}

/// A submodule with work inside shows as changed, and no stash holds it: the changes were not put back,
/// and the message advised to discard it.
#[test]
fn sync_pull__puts_the_changes_back_beside_the_work_in_a_submodule() {
    let area = Area::new("submodule");
    let (me, lib) = (&area.me, area.dir.join("lib"));
    fs::create_dir_all(&lib).unwrap();
    git(&lib, &["init", "-q", "-b", "main"]);
    git(&lib, &["config", "user.name", "t"]);
    git(&lib, &["config", "user.email", "t@example.invalid"]);
    write(&lib, "lib.txt", "lib\n");
    commit(&lib, "lib");
    let add = ["submodule", "add", "-q", lib.to_str().unwrap(), "lib"];
    git(
        me,
        &[&["-c", "protocol.file.allow=always"][..], &add].concat(),
    );
    commit(me, "a submodule");
    git(me, &["push", "-q"]);
    git(&area.them, &["pull", "-q"]);
    area.pushed(&[("b.bin", "theirs\n")]);
    write(me, "lib/lib.txt", "work inside\n");
    write(me, "a.txt", MINE);
    area.filter("false");

    let error = area.pull(PullMode::Merge).unwrap_err().to_string();

    assert_eq!(read(me, "a.txt"), MINE, "{error}");
    assert_eq!(read(me, "lib/lib.txt"), "work inside\n");
    assert_eq!(area.stashes(), "", "{error}");
    assert!(!error.contains("discard what is left"), "{error}");
}
