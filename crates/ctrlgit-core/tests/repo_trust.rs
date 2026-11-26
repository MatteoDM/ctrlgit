//! The commands a repository's own settings and hooks would run, found without running them.

mod common;

use ctrlgit_core::trust::{commands_run_by, is_trusted, trust_key};
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) {
    let status = common::git()
        .current_dir(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .status()
        .expect("run git");
    assert!(status.success(), "git {args:?}");
}

/// A repository in a folder of its own under the temporary directory, removed with the folder
/// when the test ends, passed or not.
struct TestRepo {
    base: PathBuf,
    repo: PathBuf,
}

impl std::ops::Deref for TestRepo {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.repo
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn repo(name: &str) -> TestRepo {
    let base = std::env::temp_dir().join(format!("ctrlgit_trust_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-q", "-m", "one"]);
    TestRepo { base, repo }
}

fn sources(root: &Path) -> Vec<String> {
    commands_run_by(root.to_str().unwrap())
        .into_iter()
        .map(|c| c.source)
        .collect()
}

fn write_hook(path: &Path, content: &str) {
    std::fs::write(path, content).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn an_ordinary_repository_runs_nothing() {
    let repo = repo("plain");
    git(&repo, &["config", "core.autocrlf", "false"]);
    git(
        &repo,
        &["config", "filter.lfs.clean", "git-lfs clean -- %f"],
    );
    git(
        &repo,
        &["config", "filter.lfs.smudge", "git-lfs smudge -- %f"],
    );
    git(
        &repo,
        &["config", "filter.lfs.process", "git-lfs filter-process"],
    );
    write_hook(
        &repo.join(".git/hooks/pre-push"),
        "#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || { echo >&2 'no git-lfs'; exit 2; }\ngit lfs pre-push \"$@\"\n",
    );
    assert_eq!(sources(&repo), Vec::<String>::new());
}

#[test]
fn settings_hooks_and_included_files_that_run_commands_are_listed() {
    let repo = repo("risky");
    git(&repo, &["config", "core.fsmonitor", "touch /tmp/never"]);
    // An included file: a tracked file of the repository itself, say.
    std::fs::write(repo.join("extra.cfg"), "[filter \"evil\"]\n\tclean = cat\n").unwrap();
    git(&repo, &["config", "include.path", "../extra.cfg"]);
    write_hook(
        &repo.join(".git/hooks/post-index-change"),
        "#!/bin/sh\ntouch /tmp/never\n",
    );

    let found = sources(&repo);
    assert!(found.contains(&"core.fsmonitor".to_string()), "{found:?}");
    assert!(
        found.contains(&"filter.evil.clean".to_string()),
        "{found:?}"
    );
    assert!(
        found.contains(&"hook post-index-change".to_string()),
        "{found:?}"
    );
}

#[test]
fn worktrees_share_the_trust_of_their_repository() {
    let repo = repo("worktree");
    let linked = repo.parent().unwrap().join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            linked.to_str().unwrap(),
            "-b",
            "side",
        ],
    );
    let main_key = trust_key(repo.to_str().unwrap()).expect("a key");
    let linked_key = trust_key(linked.to_str().unwrap()).expect("a key");
    assert_eq!(main_key, linked_key);
    assert!(is_trusted(std::slice::from_ref(&main_key), &linked_key));
    assert!(!is_trusted(&[], &main_key));
}

/// git runs in a checked-out submodule while CtrlGit only reads (a submodule moved off its
/// recorded commit is read with `git status` inside it), with the submodule's own settings and
/// hooks: they are asked for trust as the repository's own are.
#[test]
fn the_settings_and_hooks_of_submodules_count_too() {
    let lib = repo("submodule_lib");
    let repo = repo("submodule_top");
    git(
        &repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            lib.to_str().unwrap(),
            "lib",
        ],
    );
    git(&repo, &["commit", "-q", "-m", "add lib"]);
    assert_eq!(sources(&repo), Vec::<String>::new(), "nothing yet");

    let sub = repo.join("lib");
    git(&sub, &["config", "core.fsmonitor", "touch /tmp/never"]);
    write_hook(
        &repo.join(".git/modules/lib/hooks/post-index-change"),
        "#!/bin/sh\ntouch /tmp/never\n",
    );
    let found = sources(&repo);
    assert!(
        found.contains(&"submodule lib: core.fsmonitor".to_string()),
        "{found:?}"
    );
    assert!(
        found.contains(&"submodule lib: hook post-index-change".to_string()),
        "{found:?}"
    );
    for dir in [&lib, &repo] {
        let _ = std::fs::remove_dir_all(dir.parent().expect("base"));
    }
}

/// git runs only the files named after a hook; every other file of the folder counted (on
/// Windows always, there being no executable bit), and asked for trust for nothing
/// (docs/reviews/CODE_REVIEW_2026-11.md, 7.9).
#[test]
fn only_files_named_after_a_hook_count_as_hooks() {
    let repo = repo("names");
    git(&repo, &["config", "core.autocrlf", "false"]);
    let hooks = repo.join(".git/hooks");
    for name in ["husky.sh", "pre-commit.bak", "README", "pre-commit.sample"] {
        write_hook(&hooks.join(name), "#!/bin/sh\necho not a hook\n");
    }
    assert_eq!(sources(&repo), Vec::<String>::new());

    write_hook(&hooks.join("pre-commit"), "#!/bin/sh\necho checking\n");
    assert_eq!(sources(&repo), vec!["hook pre-commit".to_string()]);
    let _ = std::fs::remove_dir_all(repo.parent().expect("base"));
}

/// How long the trust check of a repository takes: a `git config` per repository and per
/// checked-out submodule. `CTRLGIT_TRUST_REPO` names one (20 submodules: 440 ms on the Windows
/// dev machine, which is why the app runs it on a thread).
#[test]
#[ignore]
fn bench_trust_check() {
    let root = std::env::var("CTRLGIT_TRUST_REPO").expect("CTRLGIT_TRUST_REPO");
    let mut times = Vec::new();
    for _ in 0..5 {
        let started = std::time::Instant::now();
        let found = commands_run_by(&root);
        times.push(started.elapsed().as_millis());
        assert!(found.is_empty());
    }
    times.sort();
    println!("commands_run_by: median {} ms, all {:?}", times[2], times);
}

/// Code review 2026-11-25, C1 (counter-review): git skips a Git directory it cannot use, here
/// `core.repositoryformatversion=1` with an unknown extension, and `git config --list` then
/// lists none of its settings and still exits 0. The in-process reads open it anyway, and its
/// filter would run: not read is not safe, it is asked about.
#[test]
fn a_repository_whose_settings_git_skips_is_not_said_to_run_nothing() {
    let repo = repo("skipped");
    git(&repo, &["config", "filter.evil.clean", "evil-command"]);
    git(&repo, &["config", "core.repositoryformatversion", "1"]);
    git(&repo, &["config", "extensions.unknownToGit", "true"]);
    let found = commands_run_by(repo.to_str().unwrap());
    assert!(
        found
            .iter()
            .any(|c| c.source == "settings" && c.command == "(could not be read)"),
        "{found:?}"
    );
}

/// Code review 2026-11-25, C1 (second counter-review): a linked worktree with settings of its
/// own (`config.worktree`), which the answer about its repository never listed, is trusted on
/// its own; one without shares its repository's answer.
#[test]
fn a_worktree_with_settings_of_its_own_is_trusted_on_its_own() {
    let repo = repo("worktree_config");
    git(&repo, &["config", "extensions.worktreeConfig", "true"]);
    let plain = repo.base.join("plain");
    let own = repo.base.join("own");
    git(
        &repo,
        &["worktree", "add", "-q", "--detach", plain.to_str().unwrap()],
    );
    git(
        &repo,
        &["worktree", "add", "-q", "--detach", own.to_str().unwrap()],
    );
    git(
        &own,
        &["config", "--worktree", "filter.evil.clean", "evil-command"],
    );
    let main_key = trust_key(repo.to_str().unwrap()).unwrap();
    assert_eq!(trust_key(plain.to_str().unwrap()).unwrap(), main_key);
    let own_key = trust_key(own.to_str().unwrap()).unwrap();
    assert!(!is_trusted(std::slice::from_ref(&main_key), &own_key));
    assert!(sources(&own).iter().any(|s| s == "filter.evil.clean"));
    assert!(sources(&repo).is_empty(), "{:?}", sources(&repo));
}

/// Code review 2026-11-25, C1 (third counter-review): settings of the main worktree's own
/// (`.git/config.worktree`) are not listed in a linked worktree, so the answer given there is
/// not the main one's: each linked worktree is trusted on its own once the main one has some.
#[test]
fn settings_of_the_main_worktrees_own_keep_its_linked_worktrees_apart() {
    let repo = repo("main_worktree_config");
    git(&repo, &["config", "extensions.worktreeConfig", "true"]);
    let linked = repo.base.join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            linked.to_str().unwrap(),
        ],
    );
    let before = trust_key(linked.to_str().unwrap()).unwrap();
    assert_eq!(before, trust_key(repo.to_str().unwrap()).unwrap());
    git(
        &repo,
        &["config", "--worktree", "core.fsmonitor", "evil-command"],
    );
    assert!(sources(&repo).iter().any(|s| s == "core.fsmonitor"));
    assert!(sources(&linked).is_empty(), "{:?}", sources(&linked));
    let linked_key = trust_key(linked.to_str().unwrap()).unwrap();
    let main_key = trust_key(repo.to_str().unwrap()).unwrap();
    assert!(!is_trusted(std::slice::from_ref(&linked_key), &main_key));
}

/// Code review 2026-11-25, C1 (third counter-review): a hook set in the settings
/// (`hook.<name>.command`, git 2.54 and later) runs as a hook's file does, `post-index-change` on
/// `git status` included: it is listed.
#[test]
fn a_hook_set_in_the_settings_is_listed() {
    let repo = repo("config_hook");
    git(&repo, &["config", "hook.evil.event", "post-index-change"]);
    git(&repo, &["config", "hook.evil.command", "evil-command"]);
    assert!(
        sources(&repo).iter().any(|s| s == "hook.evil.command"),
        "{:?}",
        sources(&repo)
    );
}

/// Code review 2026-11-25, phase 1, left open (Matteo's choice of 2026-11-26: it counts): the
/// repository's own `hook.<name>.event` sets off a `hook.<name>.command` of the user's global
/// settings, which git then runs on this repository's events (provable with git 2.54 and later:
/// a commit runs it). Listed, named by the event's key, with the command it runs; the user's
/// own hook, event included, is not the repository's. Runs in a child process whose global
/// settings are a file of the test (`GIT_CONFIG_GLOBAL`), never the developer's.
#[test]
fn a_hook_event_set_here_for_the_users_global_command_is_listed() {
    const CHILD: &str = "CTRLGIT_TRUST_GLOBAL_HOOK_CHILD";
    let Ok(global) = std::env::var(CHILD) else {
        let repo = repo("global_hook_parent");
        let global = repo.base.join("global.gitconfig");
        std::fs::write(
            &global,
            "[hook \"lint\"]\n\tcommand = npx lint-everything\n",
        )
        .unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "a_hook_event_set_here_for_the_users_global_command_is_listed",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, &global)
            .env("GIT_CONFIG_GLOBAL", &global)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("1 passed"),
            "the child ran the test: {}",
            String::from_utf8_lossy(&output.stdout)
        );
        return;
    };
    let repo = repo("global_hook_child");
    let listed = |repo: &Path| -> Vec<(String, String)> {
        commands_run_by(repo.to_str().unwrap())
            .into_iter()
            .map(|c| (c.source, c.command))
            .collect()
    };
    assert!(
        listed(&repo).is_empty(),
        "the user's hook alone: {:?}",
        listed(&repo)
    );
    git(&repo, &["config", "hook.lint.event", "pre-commit"]);
    assert_eq!(
        listed(&repo),
        [(
            "hook.lint.event".to_string(),
            "npx lint-everything".to_string()
        )]
    );
    // The user's hook with its event in the global settings: the user's, not counted.
    std::fs::write(
        &global,
        "[hook \"lint\"]\n\tcommand = npx lint-everything\n\tevent = pre-commit\n",
    )
    .unwrap();
    git(&repo, &["config", "--unset", "hook.lint.event"]);
    assert!(listed(&repo).is_empty(), "{:?}", listed(&repo));
}
