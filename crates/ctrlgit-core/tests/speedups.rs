//! The speed-ups of large repositories: what a repository has (commit-graph, background
//! maintenance, file system monitor, untracked cache), what is proposed (never what the user
//! configured otherwise) and the actions that turn them on.
//!
//! Every test runs in a child process of its own whose global git configuration is a file of
//! the test (`GIT_CONFIG_GLOBAL`): `git maintenance register` and `--global` write there, never
//! to the developer's.

use ctrlgit_core::ops::{
    ConfigScope, RepoHealth, Speedup, SpeedupAction, repo_health, repo_health_with_git,
    set_large_repository_thresholds,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const CHILD: &str = "CTRLGIT_SPEEDUPS_CHILD";

/// In the parent, runs `name` again in a child with a global configuration of its own and
/// returns `None`; in the child, returns the folder to work in.
fn isolated(name: &str) -> Option<PathBuf> {
    if let Ok(dir) = std::env::var(CHILD) {
        return Some(PathBuf::from(dir));
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "ctrlgit_speedups_{name}_{}_{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    let global = dir.join("global.gitconfig");
    fs::write(&global, "").unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, &dir)
        .env("GIT_CONFIG_GLOBAL", &global)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let _ = fs::remove_dir_all(&dir);
    assert!(
        output.status.success(),
        "child {name} failed:\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("1 passed"),
        "the child ran no test:\n{stdout}"
    );
    None
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn repo(dir: &Path) -> String {
    let root = dir.join("repo");
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["config", "user.name", "CtrlGit"]);
    git(&root, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&root, &["config", "commit.gpgsign", "false"]);
    git(&root, &["config", "core.autocrlf", "false"]);
    for (path, content) in [("a.txt", "a\n"), ("b.txt", "b\n"), ("dir/c.txt", "c\n")] {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "first"]);
    // git's own toplevel, as the app opens it.
    git(&root, &["rev-parse", "--show-toplevel"])
        .trim()
        .to_string()
}

const GIT: Option<(u32, u32, u32)> = Some((2, 45, 0));

/// The health of `root`, read in process (no git process) and equal to what `git config` gives.
fn read(root: &str) -> RepoHealth {
    let before = ctrlgit_core::git::exec::get_git_command_log().len();
    let health = repo_health(root, GIT).unwrap();
    assert_eq!(
        ctrlgit_core::git::exec::get_git_command_log().len(),
        before,
        "read in process"
    );
    assert_eq!(health, repo_health_with_git(root, GIT).unwrap());
    health
}

#[test]
fn the_health_of_a_repository_says_what_it_has() {
    let Some(dir) = isolated("the_health_of_a_repository_says_what_it_has") else {
        return;
    };
    let root = repo(&dir);
    let health = read(&root);
    assert_eq!(health.index_entries, 3);
    assert!(health.packed_bytes == 0, "loose objects only: {health:?}");
    assert!(!health.commit_graph && !health.maintenance, "{health:?}");
    assert!(health.fsmonitor.is_none() && health.untracked_cache.is_none());
    assert!(!health.sparse && !health.shallow && !health.partial);
    assert!(
        health.suggestions().is_empty(),
        "a small repository gets no note"
    );

    set_large_repository_thresholds(3, u64::MAX);
    let mut expected = vec![
        Speedup::CommitGraph,
        Speedup::Maintenance,
        Speedup::UntrackedCache,
    ];
    if cfg!(any(windows, target_os = "macos")) {
        expected.insert(2, Speedup::FsMonitor);
    }
    assert_eq!(health.suggestions(), expected);

    // An old git: only what it can do.
    let old = RepoHealth {
        git_version: Some((2, 29, 0)),
        ..health.clone()
    };
    assert_eq!(
        old.suggestions(),
        [Speedup::CommitGraph, Speedup::UntrackedCache]
    );
    assert!(old.maintenance_unavailable().is_some() && old.fsmonitor_unavailable().is_some());

    // Each action, and what is read afterwards.
    SpeedupAction::WriteCommitGraph.run(&root).unwrap();
    let health = read(&root);
    assert!(health.commit_graph, "{health:?}");
    assert!(!health.suggestions().contains(&Speedup::CommitGraph));

    // `register` writes the global `maintenance.repo` (`start` would also schedule it).
    git(Path::new(&root), &["maintenance", "register"]);
    assert!(read(&root).maintenance);
    SpeedupAction::StopMaintenance.run(&root).unwrap();
    assert!(!read(&root).maintenance);

    SpeedupAction::UntrackedCache {
        scope: ConfigScope::Global,
        on: true,
    }
    .run(&root)
    .unwrap();
    let health = read(&root);
    assert!(health.untracked_cache_on());
    assert_eq!(
        git(
            Path::new(&root),
            &["config", "--global", "core.untrackedCache"]
        )
        .trim(),
        "true"
    );
    assert!(
        git(Path::new(&root), &["config", "--local", "--list"])
            .find("untrackedcache")
            .is_none()
    );
}

#[test]
fn what_the_user_configured_is_never_proposed() {
    let Some(dir) = isolated("what_the_user_configured_is_never_proposed") else {
        return;
    };
    let root = repo(&dir);
    set_large_repository_thresholds(1, u64::MAX);
    let path = Path::new(&root);

    // Turned off by the user: a choice, not something missing.
    SpeedupAction::FsMonitor {
        scope: ConfigScope::Repository,
        on: false,
    }
    .run(&root)
    .unwrap();
    git(path, &["config", "core.commitGraph", "false"]);
    git(path, &["config", "feature.manyFiles", "true"]);
    let health = read(&root);
    assert_eq!(health.fsmonitor.as_deref(), Some("false"));
    assert!(!health.fsmonitor_on());
    assert!(health.untracked_cache_on(), "feature.manyFiles turns it on");
    assert_eq!(health.suggestions(), [Speedup::Maintenance]);

    // A hook (Watchman) is a file system monitor too.
    git(
        path,
        &["config", "core.fsmonitor", ".git/hooks/fsmonitor-watchman"],
    );
    assert!(read(&root).fsmonitor_on());

    // Turned on for this repository from the note: one action for all of them.
    git(path, &["config", "--unset", "core.fsmonitor"]);
    git(path, &["config", "--unset", "feature.manyFiles"]);
    let wanted = vec![Speedup::UntrackedCache];
    SpeedupAction::All(wanted).run(&root).unwrap();
    let health = read(&root);
    assert_eq!(health.untracked_cache.as_deref(), Some("true"));
}

#[test]
fn the_shape_of_a_repository_is_read_with_its_health() {
    let Some(dir) = isolated("the_shape_of_a_repository_is_read_with_its_health") else {
        return;
    };
    let root = repo(&dir);
    let path = Path::new(&root);
    git(path, &["sparse-checkout", "set", "--cone", "dir"]);
    git(path, &["config", "remote.origin.promisor", "true"]);
    fs::write(path.join(".git").join("shallow"), "").unwrap();
    let health = read(&root);
    assert!(
        health.sparse && health.partial && health.shallow,
        "{health:?}"
    );
    assert!(ctrlgit_core::ops::is_shallow(&root));
}

/// Review 2026-11-16: a shallow clone is not offered a commit-graph git won't write (M12);
/// stopping maintenance gives `gc --auto` back (M15); a global value a repository overrides is
/// said (B31); `maintenance.repo` is the repository's real path (B22).
#[test]
fn speed_ups_say_what_git_actually_does() {
    let Some(dir) = isolated("speed_ups_say_what_git_actually_does") else {
        return;
    };
    let root = repo(&dir);
    set_large_repository_thresholds(1, u64::MAX);
    let path = Path::new(&root);

    // A shallow clone of it.
    git(path, &["commit", "-q", "--allow-empty", "-m", "two"]);
    let shallow = dir.join("shallow");
    git(
        &dir,
        &[
            "clone",
            "-q",
            "--depth=1",
            &format!("file://{}", path.display()),
            shallow.to_str().unwrap(),
        ],
    );
    let shallow_root = shallow.to_str().unwrap().to_string();
    let health = read(&shallow_root);
    assert!(health.shallow);
    assert!(!health.suggestions().contains(&Speedup::CommitGraph));
    assert!(
        SpeedupAction::WriteCommitGraph
            .run(&shallow_root)
            .unwrap_err()
            .to_string()
            .contains("shallow")
    );

    // Maintenance started then stopped: git's automatic gc is back.
    if read(&root).maintenance_unavailable().is_none() {
        // `git maintenance start` asks the system's scheduler; register writes the same
        // repository configuration without it.
        git(path, &["maintenance", "register"]);
        assert_eq!(
            git(path, &["config", "--local", "maintenance.auto"]).trim(),
            "false"
        );
        SpeedupAction::StopMaintenance.run(&root).unwrap();
        assert!(
            Command::new("git")
                .args(["config", "--local", "--get", "maintenance.auto"])
                .current_dir(path)
                .output()
                .unwrap()
                .stdout
                .is_empty(),
            "maintenance.auto=false left behind"
        );
    }

    // On for every repository, off in this one: said.
    SpeedupAction::UntrackedCache {
        scope: ConfigScope::Repository,
        on: false,
    }
    .run(&root)
    .unwrap();
    let said = SpeedupAction::UntrackedCache {
        scope: ConfigScope::Global,
        on: true,
    }
    .run(&root)
    .unwrap();
    assert!(said.contains("this repository sets it to false"), "{said}");

    // Registered under its real path, opened through a symlink: maintenance is on.
    #[cfg(unix)]
    {
        let link = dir.join("link");
        std::os::unix::fs::symlink(path, &link).unwrap();
        let real = fs::canonicalize(path).unwrap();
        git(
            path,
            &[
                "config",
                "--global",
                "--add",
                "maintenance.repo",
                real.to_str().unwrap(),
            ],
        );
        assert!(read(link.to_str().unwrap()).maintenance);
    }
}
