//! With a sparse index (`index.sparse`), the refresh's status is read by the faster of the
//! in-process reader and `git status`, timed in that repository, git judged against the files
//! whenever it is timed (its untracked cache can be out of date); without it, always in process,
//! git's file system monitor on or not: CtrlGit's git never asks it. Either way the output is
//! what git sees when its caches are right. In its own test binary: the git command log and the timings are global to the process.
//!
//! `core.fsmonitor` points at a hook that doesn't exist, so no daemon is started by the tests:
//! git would count the monitor as on, say it can't run the hook and scan everything.

use ctrlgit_core::get_git_command_log;
use ctrlgit_core::git::status_choice::{self, Reader};
use ctrlgit_core::repo::working_status;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The fixture's own git reads neither the system's nor the user's git configuration: a
/// `core.fsmonitor=true` in the user's file starts a daemon in every test repository (which also
/// keeps git's untracked cache right, so a stale one could not be made), and Git for Windows'
/// system file turns `core.autocrlf` on. CtrlGit's own commands still read both.
fn isolated(command: &mut Command) -> &mut Command {
    let empty = std::env::temp_dir().join("ctrlgit_tests_empty_gitconfig");
    if !empty.exists() {
        let _ = std::fs::write(&empty, "");
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", empty)
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = isolated(&mut Command::new("git"))
        .args(args)
        .current_dir(dir)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_status_choice_{name}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "T"),
        ("user.email", "t@example.invalid"),
        ("core.autocrlf", "false"),
    ] {
        git(&dir, &["config", key, value]);
    }
    std::fs::write(dir.join("a.txt"), "a\n").unwrap();
    std::fs::write(dir.join("b.txt"), "b\n").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "base"]);
    std::fs::write(dir.join("a.txt"), "a changed\n").unwrap();
    std::fs::write(dir.join("new.txt"), "new\n").unwrap();
    dir
}

/// The log's last entry, to count what runs after it (the tests share the log, so none clears it).
fn mark() -> u64 {
    get_git_command_log().last().map_or(0, |e| e.id)
}

/// The git commands run in `dir` since `since` whose words contain `words`.
fn runs(dir: &Path, since: u64, words: &str) -> usize {
    let name = dir.file_name().unwrap().to_string_lossy().to_string();
    get_git_command_log()
        .iter()
        .filter(|e| e.id > since && e.repo_path.contains(&name) && e.command.contains(words))
        .count()
}

#[test]
fn a_sparse_index_status_is_read_by_the_faster_reader_and_is_always_gits() {
    let dir = repo("sparse_index");
    let root = dir.to_str().unwrap();
    git(&dir, &["config", "index.sparse", "true"]);
    let expected = git(
        &dir,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=dirty",
        ],
    );
    status_choice::forget(Some(root));

    // First read: in process, timed.
    let since = mark();
    assert_eq!(working_status(root).unwrap(), expected);
    assert_eq!(runs(&dir, since, "status --porcelain"), 0);
    assert!(status_choice::times(root).0.is_some());

    // Second read: a sandwich, in process → git → in process, git timed and judged; its
    // setting read in process, so one git process.
    let since = mark();
    assert_eq!(working_status(root).unwrap(), expected);
    assert_eq!(runs(&dir, since, "status --porcelain"), 1);
    assert_eq!(
        runs(&dir, since, "config --get"),
        0,
        "status.showUntrackedFiles read in process"
    );
    assert_eq!(
        get_git_command_log().len(),
        1,
        "{:?}",
        get_git_command_log()
    );
    assert!(status_choice::times(root).1.is_some());
    assert!(!status_choice::git_view_out_of_date(root), "git agrees");

    // Git much faster here: it reads, except for the sandwich every PROBE_EVERY reads.
    for _ in 0..8 {
        status_choice::record(root, Reader::Git, Duration::from_micros(1));
        status_choice::record(root, Reader::InProcess, Duration::from_secs(5));
    }
    let since = mark();
    let reads = status_choice::PROBE_EVERY as usize;
    for _ in 0..reads {
        assert_eq!(working_status(root).unwrap(), expected);
    }
    assert_eq!(
        runs(&dir, since, "status --porcelain"),
        reads,
        "one probe, a sandwich with git in the middle"
    );

    // In process much faster: git only for its probe.
    status_choice::forget(Some(root));
    for _ in 0..8 {
        status_choice::record(root, Reader::Git, Duration::from_secs(5));
        status_choice::record(root, Reader::InProcess, Duration::from_micros(1));
    }
    let since = mark();
    for _ in 0..reads {
        assert_eq!(working_status(root).unwrap(), expected);
    }
    assert_eq!(
        runs(&dir, since, "status --porcelain"),
        1,
        "one probe with git"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_sparse_index_the_status_is_always_read_in_process_monitor_or_not() {
    let dir = repo("monitored");
    let root = dir.to_str().unwrap();
    git(&dir, &["config", "core.fsmonitor", "./no-such-hook"]);
    status_choice::forget(Some(root));
    let since = mark();
    for _ in 0..status_choice::PROBE_EVERY * 2 {
        working_status(root).unwrap();
    }
    assert_eq!(
        runs(&dir, since, "status --porcelain"),
        0,
        "{:?}",
        get_git_command_log()
    );
    assert_eq!(
        status_choice::times(root),
        (None, None),
        "nothing timed without a sparse index"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// git with its optional locks: a `git status` that may write the index, as git in a terminal
/// does (the untracked cache is saved there).
fn git_writing_the_index(dir: &Path, args: &[&str]) -> String {
    let out = isolated(&mut Command::new("git"))
        .args(args)
        .current_dir(dir)
        .env_remove("GIT_OPTIONAL_LOCKS")
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// Puts a folder's modification time back, as robocopy `/DCOPY:T`, an archive or `cp -a` do.
fn set_folder_mtime(dir: &Path, at: std::time::SystemTime) {
    #[cfg(windows)]
    let folder = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        std::fs::OpenOptions::new()
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(dir)
    };
    #[cfg(not(windows))]
    let folder = std::fs::File::open(dir);
    folder
        .and_then(|folder| folder.set_modified(at))
        .expect("set the folder's mtime");
}

/// A repository whose untracked cache is out of date (review 2026-11-20, section 1.1): git
/// listed `dir/old.txt` and saved it in the index; the file was renamed `dir/new.txt` (a name
/// of the same length, so the folder's size doesn't change) and the folder's mtime put back,
/// with `core.trustctime=false` as on Windows. `git status` lists the file that is gone and
/// hides the one there; returns what it lists.
fn stale_untracked_cache_repo(name: &str) -> (PathBuf, String) {
    let dir = repo(name);
    for (key, value) in [
        ("core.untrackedCache", "true"),
        ("core.trustctime", "false"),
        ("status.showUntrackedFiles", "all"),
        ("index.sparse", "true"),
    ] {
        git(&dir, &["config", key, value]);
    }
    let folder = dir.join("dir");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("old.txt"), "x\n").unwrap();
    let then = std::time::SystemTime::now() - Duration::from_secs(3 * 24 * 3600);
    set_folder_mtime(&folder, then);
    git_writing_the_index(&dir, &["status", "--porcelain"]);
    git_writing_the_index(&dir, &["status", "--porcelain"]);
    std::fs::rename(folder.join("old.txt"), folder.join("new.txt")).unwrap();
    set_folder_mtime(&folder, then);
    let stale = git(&dir, &["status", "--porcelain", "--untracked-files=all"]);
    assert!(
        stale.contains("?? dir/old.txt") && !stale.contains("dir/new.txt"),
        "the untracked cache must be out of date for this test to mean anything \
         (a file system that changes the folder's size or ctime?): {stale}"
    );
    (dir, stale)
}

#[test]
fn a_stale_untracked_cache_never_shows_even_with_git_timed_as_the_faster_reader() {
    let (dir, _) = stale_untracked_cache_repo("stale_untracked_cache");
    let root = dir.to_str().unwrap();
    status_choice::forget(Some(root));
    // git timed much faster: before the fix it read every refresh but the probes.
    for _ in 0..8 {
        status_choice::record(root, Reader::Git, Duration::from_micros(1));
        status_choice::record(root, Reader::InProcess, Duration::from_secs(5));
    }
    for read in 0..status_choice::PROBE_EVERY * 3 {
        let out = working_status(root).unwrap();
        assert!(
            out.contains("?? dir/new.txt\0") && !out.contains("dir/old.txt"),
            "read {read}: {out:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
