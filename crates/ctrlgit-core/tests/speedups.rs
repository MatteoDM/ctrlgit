//! The speed-ups of large repositories: what a repository has (commit-graph, background
//! maintenance, file system monitor, untracked cache), what is proposed (never what the user
//! configured otherwise) and the actions that turn them on.
//!
//! Every test runs in a child process of its own whose global git configuration is a file of
//! the test (`GIT_CONFIG_GLOBAL`): `git maintenance register` and `--global` write there, never
//! to the developer's.

mod common;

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
    isolated_in(name, false)
}

/// [`isolated`], with a system configuration of the child's own too (`GIT_CONFIG_SYSTEM`, an
/// empty file of the test that `git config --system` writes), rather than none.
fn isolated_with_system(name: &str) -> Option<PathBuf> {
    isolated_in(name, true)
}

fn isolated_in(name: &str, own_system: bool) -> Option<PathBuf> {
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
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args([name, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, &dir)
        .env("GIT_CONFIG_GLOBAL", &global);
    if own_system {
        let system = dir.join("system.gitconfig");
        fs::write(&system, "").unwrap();
        child
            .env("GIT_CONFIG_SYSTEM", &system)
            .env_remove("GIT_CONFIG_NOSYSTEM");
    } else {
        child.env("GIT_CONFIG_NOSYSTEM", "1");
    }
    let output = child.output().unwrap();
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
    assert_eq!(
        health.suggestions(),
        [Speedup::CommitGraph, Speedup::Maintenance]
    );

    // An old git: only what it can do.
    let old = RepoHealth {
        git_version: Some((2, 29, 0)),
        ..health.clone()
    };
    assert_eq!(old.suggestions(), [Speedup::CommitGraph]);
    assert!(old.maintenance_unavailable().is_some());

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
    git(path, &["config", "--unset", "core.commitGraph"]);
    git(path, &["config", "--unset", "feature.manyFiles"]);
    let wanted = vec![Speedup::CommitGraph];
    SpeedupAction::All(wanted).run(&root).unwrap();
    let health = read(&root);
    assert!(health.commit_graph, "{health:?}");
    assert!(health.untracked_cache.is_none(), "{health:?}");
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

/// Review 2026-11-20 (section 6.1): CtrlGit never uses the file system monitor, so it never
/// proposes it either, not even on a large repository where git's daemon runs and the user
/// configured nothing. Nor the untracked cache (decision of 2026-11-21, GIT_SEMANTICS_AUDIT 47):
/// only `git status` uses it, it made git no faster on Windows, and one out of date hides files.
#[test]
fn neither_the_file_system_monitor_nor_the_untracked_cache_is_proposed() {
    let Some(dir) = isolated("neither_the_file_system_monitor_nor_the_untracked_cache_is_proposed")
    else {
        return;
    };
    let root = repo(&dir);
    set_large_repository_thresholds(1, u64::MAX);
    // A git that has the builtin daemon (2.45 on Windows or macOS, 2.56 on Linux too): whether
    // it has it plays no part.
    let health = RepoHealth {
        git_version: Some((2, 45, 0)),
        ..read(&root)
    };
    assert!(health.fsmonitor.is_none(), "{health:?}");
    assert!(health.untracked_cache.is_none() && !health.many_files);
    assert_eq!(
        health.suggestions(),
        [Speedup::CommitGraph, Speedup::Maintenance]
    );
    // What the note's Speed Up turns on (maintenance aside: `git maintenance start` asks the
    // system's scheduler): the monitor and the untracked cache stay unset.
    let wanted: Vec<Speedup> = health
        .suggestions()
        .into_iter()
        .filter(|speedup| *speedup != Speedup::Maintenance)
        .collect();
    SpeedupAction::All(wanted).run(&root).unwrap();
    let after = read(&root);
    assert!(after.fsmonitor.is_none(), "{after:?}");
    assert!(after.commit_graph, "{after:?}");
    assert!(
        after.untracked_cache.is_none() && !after.untracked_cache_on(),
        "{after:?}"
    );
}

/// Settings → Large Repositories says where `core.fsmonitor` comes from, read from each file
/// git reads (`git config --show-origin --show-scope`); turning it off writes `false` where
/// asked and says when another file still decides, or when the git installation's system
/// configuration turned it on (CtrlGit never writes that file).
#[test]
fn where_the_file_system_monitor_is_set_is_read_for_each_scope() {
    use ctrlgit_core::ops::{ConfigLevel, config_origins};
    let Some(dir) =
        isolated_with_system("where_the_file_system_monitor_is_set_is_read_for_each_scope")
    else {
        return;
    };
    let root = repo(&dir);
    let path = Path::new(&root);
    let levels = |root: &str| -> Vec<(ConfigLevel, String)> {
        config_origins(root, "core.fsmonitor")
            .unwrap()
            .into_iter()
            .map(|origin| (origin.level, origin.value))
            .collect()
    };
    assert_eq!(levels(&root), [], "not set anywhere");

    // System: what Git for Windows' installer writes.
    git(path, &["config", "--system", "core.fsmonitor", "true"]);
    let origins = config_origins(&root, "core.fsmonitor").unwrap();
    assert_eq!(origins.len(), 1, "{origins:?}");
    assert_eq!(origins[0].level, ConfigLevel::System);
    assert_eq!(origins[0].value, "true");
    let system_file = PathBuf::from(std::env::var_os("GIT_CONFIG_SYSTEM").unwrap());
    assert_eq!(
        fs::canonicalize(&origins[0].file).unwrap(),
        fs::canonicalize(&system_file).unwrap()
    );
    assert!(read(&root).fsmonitor_on());

    // Turned off for this repository: false written there, and the system file said and left.
    let said = SpeedupAction::FsMonitor {
        scope: ConfigScope::Repository,
        on: false,
    }
    .run(&root)
    .unwrap();
    assert!(
        said.starts_with("core.fsmonitor = false (this repository)")
            && said.contains("system configuration"),
        "{said}"
    );
    assert_eq!(
        levels(&root),
        [
            (ConfigLevel::System, "true".to_string()),
            (ConfigLevel::Local, "false".to_string())
        ]
    );
    assert_eq!(
        git(path, &["config", "--system", "core.fsmonitor"]).trim(),
        "true",
        "the system configuration is the installation's: left as it is"
    );
    assert!(!read(&root).fsmonitor_on());
    let origins = config_origins(&root, "core.fsmonitor").unwrap();
    assert!(
        origins[1].file.replace('\\', "/").ends_with(".git/config"),
        "{origins:?}"
    );

    // Global, under the repository's own value: turned on globally, said that it doesn't take.
    git(path, &["config", "--unset", "core.fsmonitor"]);
    let said = SpeedupAction::FsMonitor {
        scope: ConfigScope::Global,
        on: false,
    }
    .run(&root)
    .unwrap();
    assert!(said.contains("system configuration"), "{said}");
    assert_eq!(
        levels(&root),
        [
            (ConfigLevel::System, "true".to_string()),
            (ConfigLevel::Global, "false".to_string())
        ]
    );
    git(path, &["config", "core.fsmonitor", "false"]);
    let said = SpeedupAction::FsMonitor {
        scope: ConfigScope::Global,
        on: true,
    }
    .run(&root)
    .unwrap();
    assert!(
        said.contains(
            "this repository's configuration (.git/config) sets it to false, which wins here"
        ),
        "{said}"
    );

    // A worktree's own configuration comes last.
    git(path, &["config", "extensions.worktreeConfig", "true"]);
    git(path, &["config", "--worktree", "core.fsmonitor", "true"]);
    assert_eq!(
        levels(&root).last(),
        Some(&(ConfigLevel::Worktree, "true".to_string()))
    );
    assert!(read(&root).fsmonitor_on());
}
