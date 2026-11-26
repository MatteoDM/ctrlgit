//! The environment of the services' command-line tools CtrlGit starts to check out a pull
//! request (`gh pr checkout`, `glab mr checkout`, `az repos pr checkout`): they run git, which
//! must not trust the file system monitor any more than CtrlGit's own git does. A file of its
//! own: it sets environment variables, which every test of a binary shares.
#![cfg(unix)]

mod common;

use ctrlgit_core::forge::{CLI_PATH_ENV, ForgeProvider, checkout_pull_request};
use std::path::PathBuf;

/// A folder under the temporary directory, removed when the test ends, passed or not.
struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Code review 2026-11-25, B8: `gh pr checkout` ran git with the repository's
/// `core.fsmonitor=true`, so a change the monitor missed was overwritten by the checkout. The
/// CLI gets `core.fsmonitor=false` in `GIT_CONFIG_*`, after the entries already there.
#[test]
fn the_pull_request_checkout_of_a_cli_runs_git_without_the_file_system_monitor() {
    use std::os::unix::fs::PermissionsExt;
    let area =
        Area(std::env::temp_dir().join(format!("ctrlgit_forge_cli_env_{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&area.0);
    let repo = area.0.join("repo");
    let bin = area.0.join("bin");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "core.fsmonitor", "true"],
    ] {
        let out = common::git()
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    // A `gh` that writes down what the git it runs reads.
    let seen = area.0.join("seen.txt");
    let gh = bin.join("gh");
    std::fs::write(
        &gh,
        format!(
            "#!/bin/sh\n\
             git config --get-all core.fsmonitor > '{seen}'\n\
             git config --get user.seen >> '{seen}'\n\
             echo 'Switched to branch pr-7'\n",
            seen = seen.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    // SAFETY: the only test of this binary; nothing else reads the environment meanwhile.
    unsafe {
        std::env::set_var(CLI_PATH_ENV, &bin);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        std::env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");
        // An entry of the user's environment (CtrlGit's credential helper sits there too).
        std::env::set_var("GIT_CONFIG_COUNT", "1");
        std::env::set_var("GIT_CONFIG_KEY_0", "user.seen");
        std::env::set_var("GIT_CONFIG_VALUE_0", "kept");
    }

    let done = checkout_pull_request(repo.to_str().unwrap(), ForgeProvider::GitHub, 7, None, None)
        .expect("the CLI's checkout");
    assert_eq!(done, "Switched to branch pr-7");
    let seen = std::fs::read_to_string(&seen).unwrap();
    // The repository's value, then the environment's, which wins (git reads it last).
    assert_eq!(seen, "true\nfalse\nkept\n", "what the CLI's git read");
}
