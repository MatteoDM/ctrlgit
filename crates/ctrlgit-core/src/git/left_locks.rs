//! The lock files a git CtrlGit stopped leaves behind (docs/reviews/GIT_SEMANTICS_AUDIT.md, 46).
//!
//! *Cancel* stops git by killing it, and a killed git cannot remove its `index.lock` (or
//! `HEAD.lock`): every later command that writes the index would fail on it ("Unable to create
//! '…/index.lock': File exists") until CtrlGit's offer to remove a stale lock, 30 s later, which
//! also says another program may be using it. The lock is CtrlGit's own: the repository's writes
//! run one at a time ([`crate::git::exec::cancellable`] runs inside its write lock), so no other
//! git of CtrlGit runs there. It is removed at once, when it was not there before the command:
//! one that was is someone else's, and is never touched.
//!
//! Not being there before is not enough (code review 2026-11-21, 2): a pull spends most of its
//! time fetching without the lock, and a git in a terminal or an editor can take it then. So a
//! lock is removed only when CtrlGit's git could not remove it itself, and nobody holds it:
//! - on Unix git answers the `SIGTERM` of a cancel (or the `SIGINT` before it, where a hook may
//!   run: `git::exec`) by removing its locks, and the cancel waits
//!   for the gits it started too (the `git checkout` of a `git submodule update`), so once all of
//!   them ended by themselves any lock is another program's. After a `SIGKILL` (one had not ended
//!   two seconds after the `SIGTERM`: stuck on a slow disk) nothing is removed either: Unix cannot
//!   tell whether a git in a terminal took the lock meanwhile and is still writing, so the lock
//!   is left to the offer 30 s later, which says another program may be using it (code review
//!   2026-11-25, B25; Matteo's choice over a check of the lock's age);
//! - on Windows, where a cancel always stops git by force, a lock some process still holds
//!   open (a git writing the index keeps it open until it renames it) is never removed: one of
//!   the git just stopped, whose end Windows has not finished, is waited for up to a second.
//!
//! Cost: for a command that writes the index, resolving the Git directory and two `stat`s before
//! it starts; after a cancel, a look at the submodules' Git directories for a command that
//! updates them. Nothing for the others.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::gitdir::{probe, resolve_git_dirs};

/// The lock files of one Git directory that a command writing the index or HEAD takes.
const LOCKS: [&str; 2] = ["index.lock", "HEAD.lock"];

/// Whether git `subcommand` (with `rest`, the arguments after it) takes `index.lock` or
/// `HEAD.lock` of the repository it runs in, or of its submodules (`submodule update`, a checkout
/// with `submodule.recurse`). Fetch, push, clone and the reads never do: a lock found after
/// stopping one of them is another program's.
pub(crate) fn writes_index(subcommand: &str, rest: &[&str]) -> bool {
    match subcommand {
        "checkout" | "switch" | "reset" | "restore" | "stash" | "merge" | "pull" | "rebase"
        | "cherry-pick" | "revert" | "am" | "apply" | "add" | "rm" | "mv" | "commit"
        | "read-tree" | "checkout-index" | "update-index" | "submodule" | "bisect"
        | "sparse-checkout" | "status" => true,
        // `git lfs pull` and `git lfs checkout` write the files LFS manages and refresh the index.
        "lfs" => rest
            .iter()
            .find(|arg| !arg.starts_with('-'))
            .is_some_and(|command| matches!(*command, "pull" | "checkout")),
        _ => false,
    }
}

/// The lock files that were there before a command that writes the index started.
#[derive(Debug)]
pub(crate) struct LocksBefore {
    /// The Git directory of the working tree the command runs in: in a linked worktree
    /// `.git/worktrees/<wt>`, where its submodules' clones are too (`modules/`).
    git_dir: PathBuf,
    /// Which of [`LOCKS`] were already in `git_dir`.
    present: [bool; 2],
    /// When the command started: a submodule's lock older than this was not left by it.
    started: SystemTime,
    /// Whether it is a pull: until its fetch ends it takes no lock.
    pull: bool,
    /// Whether the command may check submodules out (`submodule update`, a checkout with
    /// `submodule.recurse`): only then are their locks looked at.
    submodules: bool,
}

/// Whether git `subcommand` may update submodules: `git submodule`, and the commands that
/// check a commit out, which do with `submodule.recurse` set. Not `commit`, `add`, `stash` or
/// `status`: a submodule's lock found after stopping one of them is another program's.
fn may_update_submodules(subcommand: &str) -> bool {
    matches!(
        subcommand,
        "submodule"
            | "checkout"
            | "switch"
            | "reset"
            | "restore"
            | "merge"
            | "pull"
            | "rebase"
            | "cherry-pick"
            | "revert"
            | "read-tree"
            | "bisect"
    )
}

/// What is there before git starts in `repo_path` with `args`; `None` for a command that does
/// not write the index, or outside the top of a working tree.
pub(crate) fn before(repo_path: &Path, args: &[&str]) -> Option<LocksBefore> {
    // The command, after the options before it (`-c key=value`: its value is not the command).
    let mut at = 0;
    let at = loop {
        let arg = *args.get(at)?;
        if arg == "-c" || arg == "-C" {
            at += 2;
        } else if arg.starts_with('-') {
            at += 1;
        } else {
            break at;
        }
    };
    if !writes_index(args[at], &args[at + 1..]) {
        return None;
    }
    let dirs = resolve_git_dirs(repo_path)?;
    let present = LOCKS.map(|name| probe(|| dirs.git_dir.join(name).exists()));
    Some(LocksBefore {
        git_dir: dirs.git_dir,
        present,
        started: SystemTime::now(),
        pull: args[at] == "pull",
        submodules: may_update_submodules(args[at]),
    })
}

/// Removes the locks the stopped command left: those of its Git directory that were not there
/// before it, and, for a command that updates submodules, those of its submodules' Git
/// directories written since it started. `stopped_by_force`: git, or one it started, was stopped
/// without the chance to remove them itself (always on Windows); otherwise nothing is removed. On Unix nothing is
/// removed either way (see the module). A lock a process holds open is waited for up to a
/// second (Windows, a process that has not finished exiting), then left. Returns the paths
/// removed.
pub(crate) fn remove_left(before: &LocksBefore, stopped_by_force: bool) -> Vec<PathBuf> {
    // Unix: git removed its own locks when asked to stop, so any there now is another program's; or
    // it took `SIGKILL`, and a lock still there may be a terminal's git's, at work.
    if !stopped_by_force || cfg!(unix) {
        return Vec::new();
    }
    remove_found(before)
}

/// What [`remove_left`] removes once it has decided to: the locks not there before, those of
/// the submodules written since the command started. Every platform, for the tests.
fn remove_found(before: &LocksBefore) -> Vec<PathBuf> {
    let mut since = before.started;
    if before.pull {
        // A lock born before the fetch ended is another git's: `git commit -a` in a terminal keeps it,
        // held open by nobody, while its editor waits.
        let Some(fetched) = fetch_ended(&before.git_dir, since) else {
            return Vec::new();
        };
        since = fetched;
    }
    let is_the_commands =
        |lock: &PathBuf| !before.pull || modified(lock).is_some_and(|at| at >= since);
    let mut left: Vec<PathBuf> = LOCKS
        .iter()
        .zip(before.present)
        .filter(|(_, present)| !present)
        .map(|(name, _)| before.git_dir.join(name))
        .filter(|path| path.exists())
        .filter(is_the_commands)
        .collect();
    // The submodules of the working tree the command ran in: in a linked worktree git clones
    // them under its own Git directory, never the main checkout's (code review 2026-11-25, B7).
    let modules = before.git_dir.join("modules");
    if before.submodules && modules.is_dir() {
        submodule_locks(&modules, since, &mut left, 0);
    }
    left.into_iter().filter(|path| remove(path)).collect()
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// When the fetch of a pull started at `started` ended; `None` when it had not. git empties
/// `FETCH_HEAD` as it begins, and writes it once everything is here.
fn fetch_ended(git_dir: &Path, started: SystemTime) -> Option<SystemTime> {
    let written = std::fs::metadata(git_dir.join("FETCH_HEAD")).ok()?;
    let at = written.modified().ok()?;
    (written.len() > 0 && at + Duration::from_secs(2) >= started).then_some(at)
}

/// The locks under `dir` (a submodule's Git directory, or a folder of a submodule name with
/// slashes) written at or after `since`; nested submodules are under `modules/` of each.
fn submodule_locks(dir: &Path, since: SystemTime, found: &mut Vec<PathBuf>, depth: usize) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        if path.join("HEAD").is_file() {
            for name in LOCKS {
                let lock = path.join(name);
                // A clock a little behind the file system's (a network drive) is allowed for.
                let recent = std::fs::metadata(&lock)
                    .and_then(|meta| meta.modified())
                    .is_ok_and(|modified| modified + Duration::from_secs(2) >= since);
                if recent {
                    found.push(lock);
                }
            }
            let nested = path.join("modules");
            if nested.is_dir() {
                submodule_locks(&nested, since, found, depth + 1);
            }
        } else {
            submodule_locks(&path, since, found, depth + 1);
        }
    }
}

/// Whether a process holds `path` open, which a git writing the index does with its lock until
/// it renames it: Windows refuses to open it with no sharing then. Never on Unix, which cannot
/// tell, and needs not: nothing is removed there.
fn held_open(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const ERROR_SHARING_VIOLATION: i32 = 32;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .is_err_and(|error| error.raw_os_error() == Some(ERROR_SHARING_VIOLATION))
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

fn remove(path: &Path) -> bool {
    for attempt in 0..20 {
        if held_open(path) {
            if attempt == 19 {
                log::info!("Left {}: another program holds it open", path.display());
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        match std::fs::remove_file(path) {
            Ok(()) => {
                log::info!("Removed {} left by a cancelled git", path.display());
                return true;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return false,
            Err(error) => {
                if attempt == 19 {
                    log::warn!(
                        "Could not remove {} left by a cancelled git: {error}",
                        path.display()
                    );
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    #![allow(non_snake_case)]

    use super::*;

    #[test]
    fn only_commands_that_write_the_index_or_head_count() {
        for command in [
            "checkout",
            "switch",
            "reset",
            "stash",
            "pull",
            "submodule",
            "commit",
        ] {
            assert!(writes_index(command, &[]), "{command}");
        }
        for command in [
            "fetch",
            "push",
            "clone",
            "log",
            "ls-remote",
            "config",
            "for-each-ref",
        ] {
            assert!(!writes_index(command, &[]), "{command}");
        }
        assert!(writes_index("lfs", &["pull"]));
        assert!(writes_index("lfs", &["--verbose", "checkout"]));
        assert!(!writes_index("lfs", &["fetch"]));
    }

    #[test]
    fn a_lock_there_before_the_command_is_never_removed() {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_left_locks_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        let git_dir = dir.join(".git");
        std::fs::create_dir_all(git_dir.join("refs")).unwrap();
        std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        // Someone else's HEAD.lock, there before the checkout.
        std::fs::write(git_dir.join("HEAD.lock"), "").unwrap();
        // What every command that writes the index pays before it starts: printed
        // (`--nocapture`), not asserted, as a loaded machine would make it flaky.
        let started = std::time::Instant::now();
        for _ in 0..1000 {
            assert!(super::before(&dir, &["checkout", "other"]).is_some());
        }
        eprintln!("1000 looks before a checkout in {:?}", started.elapsed());
        let before = before(&dir, &["-c", "core.quotepath=false", "checkout", "other"])
            .expect("a checkout writes the index");
        assert!(super::before(&dir, &["fetch", "origin"]).is_none());
        // The checkout took index.lock and was stopped.
        std::fs::write(git_dir.join("index.lock"), "").unwrap();
        let removed = remove_found(&before);
        assert_eq!(removed, vec![git_dir.join("index.lock")]);
        assert!(!git_dir.join("index.lock").exists());
        assert!(git_dir.join("HEAD.lock").exists(), "not CtrlGit's");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Code review 2026-11-21, 2: a lock that was not there before the command is not CtrlGit's
    /// for that alone. A pull spends most of its time fetching, without the lock, and a git in a
    /// terminal can take it then. On Unix CtrlGit's git, stopped with `SIGTERM`, removes its own
    /// locks: one still there after it ended by itself is another program's. On Windows a lock
    /// another program holds open is never removed.
    #[test]
    fn a_lock_another_program_took_during_the_command_is_never_removed() {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_left_locks_other_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        let git_dir = dir.join(".git");
        std::fs::create_dir_all(git_dir.join("refs")).unwrap();
        std::fs::write(
            git_dir.join("HEAD"),
            "ref: refs/heads/main
",
        )
        .unwrap();
        let before = before(&dir, &["pull", "origin"]).expect("a pull may write the index");
        // A git in a terminal takes the lock while the pull fetches, and is writing the index.
        let lock = git_dir.join("index.lock");
        std::fs::write(&lock, "").unwrap();
        let held = std::fs::File::open(&lock).unwrap();
        // Unix: CtrlGit's git ended on SIGTERM. Windows: it was stopped by force, as always there.
        let stopped_by_force = cfg!(windows);
        assert_eq!(
            remove_left(&before, stopped_by_force),
            Vec::<PathBuf>::new()
        );
        assert!(lock.exists(), "another program's lock");
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// WINDOWS-5: *Cancel* of a pull took away the lock of a `git commit -a` whose editor waited in a
    /// terminal, begun while the pull fetched.
    #[test]
    fn sync_cancel__a_lock_born_while_a_pull_fetched_is_never_removed() {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_left_locks_pull_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let git_dir = dir.join(".git");
        std::fs::create_dir_all(git_dir.join("refs")).unwrap();
        std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let (lock, fetched) = (git_dir.join("index.lock"), git_dir.join("FETCH_HEAD"));
        let at = |path: &Path, seconds: u64| {
            let file = std::fs::File::options().write(true).open(path).unwrap();
            let when = SystemTime::now() + Duration::from_secs(seconds);
            file.set_modified(when).unwrap();
        };
        let before = before(&dir, &["pull", "origin"]).unwrap();

        // Still fetching: `FETCH_HEAD` emptied, or not there.
        std::fs::write(&lock, "").unwrap();
        assert_eq!(remove_found(&before), Vec::<PathBuf>::new());
        std::fs::write(&fetched, "").unwrap();
        at(&lock, 5);
        assert_eq!(remove_found(&before), Vec::<PathBuf>::new());
        // Fetched after the lock was born.
        std::fs::write(&fetched, "abc\t\tbranch 'main' of origin\n").unwrap();
        at(&fetched, 10);
        assert_eq!(remove_found(&before), Vec::<PathBuf>::new());
        // The pull's own, as it merges.
        at(&lock, 15);
        assert_eq!(remove_found(&before), vec![lock.clone()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A submodule's lock written while a commit ran (a git in a terminal, in the submodule) is
    /// not the commit's: only a command that updates submodules has its submodules' looked at.
    #[test]
    fn only_a_command_that_updates_submodules_removes_their_locks() {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_left_locks_modules_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        let git_dir = dir.join(".git");
        let module = git_dir.join("modules").join("lib");
        std::fs::create_dir_all(git_dir.join("refs")).unwrap();
        std::fs::create_dir_all(&module).unwrap();
        std::fs::write(
            git_dir.join("HEAD"),
            "ref: refs/heads/main
",
        )
        .unwrap();
        std::fs::write(
            module.join("HEAD"),
            "ref: refs/heads/main
",
        )
        .unwrap();
        let commit = before(&dir, &["commit", "-m", "x"]).expect("a commit writes the index");
        let update = before(&dir, &["submodule", "update", "--", "lib"]).expect("an update");
        let lock = module.join("index.lock");
        std::fs::write(&lock, "").unwrap();
        assert_eq!(remove_found(&commit), Vec::<PathBuf>::new());
        assert!(lock.exists());
        assert_eq!(remove_found(&update), vec![lock.clone()]);
        assert!(!lock.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Code review 2026-11-25, B7: in a linked worktree git clones the submodules under the
    /// worktree's own Git directory (`.git/worktrees/<wt>/modules`). An update stopped there
    /// leaves its locks in those clones, and never touches the main checkout's
    /// (`.git/modules`), where a lock written meanwhile is a git of the main checkout's.
    #[test]
    fn a_submodule_update_stopped_in_a_linked_worktree_removes_the_worktrees_locks_only() {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_left_locks_worktree_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        let main_git = dir.join("main").join(".git");
        let wt_git = main_git.join("worktrees").join("wt");
        let wt = dir.join("wt");
        std::fs::create_dir_all(main_git.join("refs")).unwrap();
        std::fs::create_dir_all(&wt_git).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(main_git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(wt_git.join("HEAD"), "ref: refs/heads/wt\n").unwrap();
        std::fs::write(wt_git.join("commondir"), "../..\n").unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", wt_git.display())).unwrap();
        let mut locks = Vec::new();
        for git_dir in [&main_git, &wt_git] {
            let module = git_dir.join("modules").join("lib");
            std::fs::create_dir_all(&module).unwrap();
            std::fs::write(module.join("HEAD"), "ref: refs/heads/main\n").unwrap();
            locks.push(module.join("index.lock"));
        }
        let update = before(&wt, &["submodule", "update", "--", "lib"]).expect("an update");
        for lock in &locks {
            std::fs::write(lock, "").unwrap();
        }
        let [main_lock, wt_lock] = [&locks[0], &locks[1]];
        let removed = remove_found(&update);
        assert!(
            main_lock.exists(),
            "the main checkout's submodule lock was removed by a stop in the worktree"
        );
        assert!(
            !wt_lock.exists(),
            "the worktree's own submodule lock, left by the update, is still there"
        );
        assert_eq!(removed.len(), 1, "{removed:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Code review 2026-11-25, B25: on Unix a git that took `SIGKILL` (it had not ended two
    /// seconds after the `SIGTERM`) cannot tell CtrlGit whose a lock is: a git in a terminal may
    /// have taken it meanwhile and still be writing. Nothing is removed; the offer 30 s later
    /// asks. On Windows the lock left by the git stopped by force goes at once.
    #[test]
    fn a_lock_found_after_a_sigkill_is_left_on_unix() {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_left_locks_sigkill_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        let git_dir = dir.join(".git");
        std::fs::create_dir_all(git_dir.join("refs")).unwrap();
        std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let before = before(&dir, &["checkout", "other"]).expect("a checkout writes the index");
        let lock = git_dir.join("index.lock");
        std::fs::write(&lock, "").unwrap();
        let removed = remove_left(&before, true);
        if cfg!(unix) {
            assert_eq!(removed, Vec::<PathBuf>::new());
            assert!(lock.exists(), "left to the offer 30 s later");
        } else {
            assert_eq!(removed, vec![lock.clone()]);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
