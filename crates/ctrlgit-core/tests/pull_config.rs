//! Which `git pull` CtrlGit runs for each pull mode, given the user's git configuration. A file
//! of its own: the test points `GIT_CONFIG_GLOBAL` at an empty file so the developer's own
//! `pull.rebase` does not leak in, which other tests in the same binary would see.

use ctrlgit_core::ops::{PullMode, PullOptions, pull_args};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn pull_follows_the_git_configuration_unless_a_mode_is_chosen() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let area = std::env::temp_dir().join(format!(
        "ctrlgit_pull_config_{}_{nanos}",
        std::process::id()
    ));
    let repo = area.join("repo");
    fs::create_dir_all(&repo).expect("create repository folder");
    let global = area.join("gitconfig");
    fs::write(&global, "").expect("write empty global config");
    // SAFETY: set before any thread of this test binary runs git.
    unsafe {
        std::env::set_var("GIT_CONFIG_GLOBAL", &global);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
    git(&repo, &["init", "-q", "-b", "main"]);
    let root = repo.to_str().expect("UTF-8 path");
    let args = |mode, autostash| {
        pull_args(
            root,
            mode,
            PullOptions {
                autostash,
                prune: false,
            },
        )
        .join(" ")
    };

    // Nothing configured: git's own default, a merge, said explicitly so git >= 2.33 does not
    // refuse divergent branches.
    assert_eq!(args(PullMode::GitConfig, false), "pull --no-rebase");
    assert_eq!(args(PullMode::Merge, true), "pull --no-rebase --autostash");
    assert_eq!(args(PullMode::FastForwardOnly, false), "pull --ff-only");
    assert_eq!(args(PullMode::Rebase, false), "pull --rebase");
    let pruning = PullOptions {
        autostash: true,
        prune: true,
    };
    assert_eq!(
        pull_args(root, PullMode::Merge, pruning).join(" "),
        "pull --no-rebase --autostash --prune"
    );

    // Configured in git: left to git. `--rebase` used to turn pull.rebase=merges into a rebase
    // that flattens the local merges (docs/reviews/GIT_SEMANTICS_AUDIT.md, 8).
    git(&repo, &["config", "pull.rebase", "merges"]);
    assert_eq!(args(PullMode::GitConfig, false), "pull");
    assert_eq!(args(PullMode::Rebase, false), "pull --rebase=merges");
    git(&repo, &["config", "branch.main.rebase", "true"]);
    assert_eq!(
        args(PullMode::Rebase, false),
        "pull --rebase",
        "the branch's setting wins"
    );
    git(&repo, &["config", "--unset", "branch.main.rebase"]);
    git(&repo, &["config", "--unset", "pull.rebase"]);
    git(&repo, &["config", "pull.ff", "only"]);
    assert_eq!(args(PullMode::GitConfig, false), "pull");

    // Older action names still read.
    assert_eq!(
        PullMode::from_setting("pullRebaseAutostash"),
        PullMode::Rebase
    );
    assert_eq!(PullMode::from_setting("pull"), PullMode::GitConfig);

    let _ = fs::remove_dir_all(&area);
}
