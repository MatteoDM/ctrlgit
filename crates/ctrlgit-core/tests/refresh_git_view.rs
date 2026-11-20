//! *Refresh Git's View* (`ops::refresh_git_view`) makes `git status` — CtrlGit's, and git's in a
//! terminal, which keeps using its caches — see the files as they are again, when its untracked
//! cache or its file system monitor missed changes (review 2026-11-20, sections 1.1 and 4).
//! CtrlGit's own reads run without git's optional locks and never repair it.
//! In its own test binary: the status choosers are global to the process.

use ctrlgit_core::git::status_choice;
use ctrlgit_core::ops::{GIT_VIEW_REFRESHED, refresh_git_view};
use ctrlgit_core::repo::{working_status, working_status_with_git};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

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

/// git as in a terminal: its optional locks, so a `git status` may write the index.
fn git(dir: &Path, args: &[&str]) -> String {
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

/// A new repository with `a.txt` and `b.txt` committed, written a minute ago (no racy git).
fn repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_refresh_git_view_{name}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "T"),
        ("user.email", "t@example.invalid"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
    ] {
        git(&dir, &["config", key, value]);
    }
    let earlier = SystemTime::now() - Duration::from_secs(60);
    for (file, content) in [("a.txt", "a\n"), ("b.txt", "b\n")] {
        std::fs::write(dir.join(file), content).unwrap();
        std::fs::File::options()
            .write(true)
            .open(dir.join(file))
            .and_then(|f| f.set_modified(earlier))
            .unwrap();
    }
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "base"]);
    dir
}

/// Puts a folder's modification time back, as robocopy `/DCOPY:T`, an archive or `cp -a` do.
fn set_folder_mtime(dir: &Path, at: SystemTime) {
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

/// git's untracked cache out of date (section 1.1): `git status` lists `dir/old.txt`, renamed
/// `dir/new.txt` with the folder's mtime put back and `core.trustctime=false`, as on Windows.
fn stale_untracked_cache(dir: &Path) {
    for (key, value) in [
        ("core.untrackedCache", "true"),
        ("core.trustctime", "false"),
        ("status.showUntrackedFiles", "all"),
    ] {
        git(dir, &["config", key, value]);
    }
    let folder = dir.join("dir");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("old.txt"), "x\n").unwrap();
    let then = SystemTime::now() - Duration::from_secs(3 * 24 * 3600);
    set_folder_mtime(&folder, then);
    git(dir, &["status", "--porcelain"]);
    git(dir, &["status", "--porcelain"]);
    std::fs::rename(folder.join("old.txt"), folder.join("new.txt")).unwrap();
    set_folder_mtime(&folder, then);
    assert_eq!(
        git(dir, &["status", "--porcelain"]),
        "?? dir/old.txt\n",
        "the untracked cache must be out of date for this test to mean anything"
    );
}

#[test]
fn refresh_git_view_repairs_a_stale_untracked_cache() {
    let dir = repo("untracked_cache");
    let root = dir.to_str().unwrap();
    stale_untracked_cache(&dir);
    // CtrlGit's own `git status` runs without the optional locks: it repairs nothing.
    assert!(
        working_status_with_git(root)
            .unwrap()
            .contains("?? dir/old.txt")
    );
    assert_eq!(git(&dir, &["status", "--porcelain"]), "?? dir/old.txt\n");

    assert_eq!(refresh_git_view(root).unwrap(), GIT_VIEW_REFRESHED);
    // git in a terminal, with its untracked cache (built again), sees the file as it is, and
    // keeps seeing it.
    for _ in 0..3 {
        assert_eq!(git(&dir, &["status", "--porcelain"]), "?? dir/new.txt\n");
    }
    assert!(
        working_status_with_git(root)
            .unwrap()
            .contains("?? dir/new.txt")
    );
    assert_eq!(
        git(&dir, &["config", "core.untrackedCache"]).trim(),
        "true",
        "the configuration is not touched"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refresh_git_view_repairs_a_change_the_monitor_missed_for_git_in_a_terminal() {
    let dir = repo("monitor");
    let root = dir.to_str().unwrap();
    // A monitor that never reports a change, its token saved in the index, the files marked
    // as it last saw them; then `a.txt` changed where it doesn't look.
    let hook = dir.join(".git").join("fsmonitor-hook");
    std::fs::write(&hook, "#!/bin/sh\nprintf 'token\\0'\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let hook = hook.to_string_lossy().replace('\\', "/");
    git(&dir, &["config", "core.fsmonitor", &hook]);
    git(&dir, &["status", "--porcelain"]);
    git(
        &dir,
        &["update-index", "--fsmonitor-valid", "--", "a.txt", "b.txt"],
    );
    std::fs::write(
        dir.join("a.txt"),
        "a changed where the monitor didn't look\n",
    )
    .unwrap();
    assert_eq!(
        git(&dir, &["status", "--porcelain"]),
        "",
        "the monitor hides the change from git in a terminal"
    );
    assert_eq!(working_status_with_git(root).unwrap(), " M a.txt\0");

    assert_eq!(refresh_git_view(root).unwrap(), GIT_VIEW_REFRESHED);
    assert_eq!(git(&dir, &["status", "--porcelain"]), " M a.txt\n");
    assert_eq!(
        git(&dir, &["config", "core.fsmonitor"]).trim(),
        hook,
        "the configuration is not touched"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refresh_git_view_clears_the_verdict_on_gits_view() {
    let dir = repo("verdict");
    let root = dir.to_str().unwrap();
    stale_untracked_cache(&dir);
    git(&dir, &["config", "index.sparse", "true"]);
    status_choice::forget(Some(root));
    // The first read times the in-process reader, the second is a sandwich that judges git.
    for _ in 0..2 {
        assert!(working_status(root).unwrap().contains("?? dir/new.txt"));
    }
    assert!(status_choice::git_view_out_of_date(root));

    refresh_git_view(root).unwrap();
    assert!(!status_choice::git_view_out_of_date(root));
    for _ in 0..status_choice::PROBE_EVERY * 2 {
        let out = working_status(root).unwrap();
        assert!(out.contains("?? dir/new.txt") && !out.contains("old.txt"));
        assert!(!status_choice::git_view_out_of_date(root));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
