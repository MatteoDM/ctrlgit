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
//! Cost: for a command that writes the index, resolving the Git directory and two `stat`s before
//! it starts; after a cancel, a look at the submodules' Git directories. Nothing for the others.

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
    git_dir: PathBuf,
    common_dir: PathBuf,
    /// Which of [`LOCKS`] were already in `git_dir`.
    present: [bool; 2],
    /// When the command started: a submodule's lock older than this was not left by it.
    started: SystemTime,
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
        common_dir: dirs.common_dir,
        present,
        started: SystemTime::now(),
    })
}

/// Removes the locks the stopped command left: those of its Git directory that were not there
/// before it, and those of its submodules' Git directories written since it started. Returns
/// the paths removed. A lock git still holds open for a moment (Windows, a process that has not
/// finished exiting) is tried again for up to a second.
pub(crate) fn remove_left(before: &LocksBefore) -> Vec<PathBuf> {
    let mut left: Vec<PathBuf> = LOCKS
        .iter()
        .zip(before.present)
        .filter(|(_, present)| !present)
        .map(|(name, _)| before.git_dir.join(name))
        .filter(|path| path.exists())
        .collect();
    let modules = before.common_dir.join("modules");
    if modules.is_dir() {
        submodule_locks(&modules, before.started, &mut left, 0);
    }
    left.into_iter().filter(|path| remove(path)).collect()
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

fn remove(path: &Path) -> bool {
    for attempt in 0..20 {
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
        let removed = remove_left(&before);
        assert_eq!(removed, vec![git_dir.join("index.lock")]);
        assert!(!git_dir.join("index.lock").exists());
        assert!(git_dir.join("HEAD.lock").exists(), "not CtrlGit's");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
