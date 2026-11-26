//! The `GIT_CONFIG_*` entries git is started with. CtrlGit adds its credential helper there
//! (`askpass::use_session_credentials`) after any entries the user's environment already holds;
//! a read that passes its own settings in `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_0` replaces both.
//! A file of its own: it sets environment variables, which every test of a binary shares.
#![cfg(unix)]

mod common;

use ctrlgit_core::git::exec::{find_system_git, set_git_executable};
use std::path::{Path, PathBuf};

fn git(root: &Path, args: &[&str]) {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A folder under the temporary directory, removed when the test ends, passed or not.
struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Review 2026-11-18, B2 (a neighbour of B5 in the review of 2026-11-16): the file history
/// passed `core.quotePath=false` as `GIT_CONFIG_COUNT=1` and `GIT_CONFIG_KEY_0`, which replaced
/// the credential helper CtrlGit gives git there: following renames reads contents, which a
/// partial clone fetches, and the fetch then asked nobody for the password. The setting goes on
/// the command line, and the entries already in the environment reach git untouched.
#[test]
fn the_file_history_keeps_the_credential_helper_in_the_environment() {
    let area =
        Area(std::env::temp_dir().join(format!("ctrlgit_git_config_env_{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&area.0);
    let repo = area.0.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "CtrlGit Test"]);
    git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("café.txt"), "one\n").unwrap();
    git(&repo, &["add", "café.txt"]);
    git(&repo, &["commit", "-qm", "first"]);

    // A git that writes down the environment it was started with.
    let seen = area.0.join("environment.txt");
    let wrapper = area.0.join("git-wrapper");
    let system_git = find_system_git().expect("git on PATH");
    std::fs::write(
        &wrapper,
        format!(
            "#!/bin/sh\nenv >> '{}'\nexec '{}' \"$@\"\n",
            seen.display(),
            system_git.display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();

    // What git gets while CtrlGit answers for the user: here set on this process, which git
    // inherits the same way.
    // SAFETY: the only test of this binary that starts a process or reads the environment.
    unsafe {
        std::env::set_var("GIT_CONFIG_COUNT", "1");
        std::env::set_var("GIT_CONFIG_KEY_0", "credential.helper");
        std::env::set_var("GIT_CONFIG_VALUE_0", "!ctrlgit-session-helper");
    }
    set_git_executable(Some(&wrapper));
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut entries = Vec::new();
    let result = ctrlgit_core::ops::read_file_history(
        repo.to_str().unwrap(),
        "HEAD",
        "café.txt",
        &cancel,
        &mut |batch| entries.extend(batch),
    );
    set_git_executable(None);
    result.expect("history");

    let environment = std::fs::read_to_string(&seen).expect("the wrapper ran");
    for entry in [
        "GIT_CONFIG_COUNT=1",
        "GIT_CONFIG_KEY_0=credential.helper",
        "GIT_CONFIG_VALUE_0=!ctrlgit-session-helper",
    ] {
        assert!(
            environment.lines().any(|line| line == entry),
            "git was started without {entry}:\n{environment}"
        );
    }
    // The setting still applies: the path comes back as it is, not quoted.
    let paths: Vec<_> = entries.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(paths, ["café.txt"]);
}

/// No other git call of CtrlGit passes its settings in `GIT_CONFIG_*`: only the code that adds
/// an entry after the entries already there (`askpass.rs`: the credential helper, and
/// `core.fsmonitor=false` for the services' CLIs, which run git) and the code that takes
/// them away on purpose (the in-process reads' own git, the diff tool, Git Credential Manager).
#[test]
fn only_the_credential_code_writes_git_config_entries_in_the_environment() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut offenders = Vec::new();
    for source in ["ctrlgit-core/src", "ctrlgit-ui/src"] {
        visit(&crates.join(source), &mut |path, text| {
            if path.ends_with("askpass.rs") {
                return;
            }
            for (number, line) in text.lines().enumerate() {
                if line.contains("\"GIT_CONFIG_KEY_") || line.contains("\"GIT_CONFIG_COUNT\",") {
                    offenders.push(format!("{}:{}: {line}", path.display(), number + 1));
                }
            }
        });
    }
    assert!(
        offenders.is_empty(),
        "settings for one git call go on its command line (`-c`):\n{}",
        offenders.join("\n")
    );
}

fn visit(dir: &Path, on_file: &mut dyn FnMut(&Path, &str)) {
    for entry in std::fs::read_dir(dir).expect("read the sources") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            visit(&path, on_file);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let text = std::fs::read_to_string(&path).expect("read a source");
            on_file(&path, &text);
        }
    }
}
