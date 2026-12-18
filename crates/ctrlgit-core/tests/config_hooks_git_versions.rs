//! The hooks set in the settings (`hook.<name>.command` run on each `hook.<name>.event`, Git
//! 2.54 and later) with an older git than the one the suite runs (plan after review 2026-11-25,
//! phase 7). Every way on "without hooks" must keep them off: *Continue without hooks*, the
//! retries without hooks, a commit without hooks. Git 2.54 reads `hook.<x>.enabled=false` as
//! the switch of the hook named `x` only (2.55 made it the event's too), so with 2.54 they ran.
//!
//! Ignored: run with `CTRLGIT_TEST_GIT` set to the git to check, one built in a scratch folder,
//! e.g. `CTRLGIT_TEST_GIT=~/git-2.54.0/bin/git cargo test -p ctrlgit-core --test
//! config_hooks_git_versions -- --ignored`. Each test sets CtrlGit's git to it for this process
//! (its own binary), one test at a time, and builds its repositories with it.

mod common;

use ctrlgit_core::git::exec::without_hooks;
use ctrlgit_core::ops::{
    cherry_pick, commit_changes_without_hooks, continue_operation_without_hooks, merge, rebase,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git_bin() -> PathBuf {
    PathBuf::from(
        std::env::var("CTRLGIT_TEST_GIT").expect("CTRLGIT_TEST_GIT: the path of the git to check"),
    )
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new(git_bin())
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join("no-global-config"))
        .env("GIT_EDITOR", "true")
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn commit_file(repo: &Path, file: &str, content: &str, message: &str) {
    fs::write(repo.join(file), content).unwrap();
    git(repo, &["add", file]);
    git(repo, &["commit", "-qm", message]);
}

fn root(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
#[ignore = "needs CTRLGIT_TEST_GIT, the path of an older git to check (2.54, 2.55)"]
fn hooks_set_in_the_settings_stay_off_without_hooks_with_this_git() {
    let _git = GitUnderTest::set();
    let area = std::env::temp_dir().join(format!("ctrlgit_config_hooks_{}", std::process::id()));
    let _ = fs::remove_dir_all(&area);
    let repo = area.join("repo");
    fs::create_dir_all(&repo).unwrap();
    let version = ctrlgit_core::ops::git_version(root(&repo)).expect("the git's version");
    eprintln!("checking with git {version:?}");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    commit_file(&repo, "f.txt", "base\n", "base");
    git(&repo, &["checkout", "-q", "-b", "side"]);
    commit_file(&repo, "g.txt", "side\n", "side");
    git(&repo, &["checkout", "-q", "-b", "pick", "main"]);
    commit_file(&repo, "c.txt", "pick\n", "pick");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "c.txt", "main\n", "main");

    // A hook of the settings that refuses, and notes that it ran.
    let marker = area.join("ran");
    git(
        &repo,
        &[
            "config",
            "hook.guard.command",
            &format!("echo ran >> '{}'; exit 1", marker.display()),
        ],
    );
    for event in [
        "pre-rebase",
        "pre-commit",
        "prepare-commit-msg",
        "commit-msg",
        "pre-merge-commit",
    ] {
        git(&repo, &["config", "--add", "hook.guard.event", event]);
    }
    let ran = || {
        let ran = marker.exists();
        let _ = fs::remove_file(&marker);
        ran
    };

    // It runs: this git has the hooks of the settings.
    git(&repo, &["checkout", "-q", "side"]);
    rebase(root(&repo), "main", None).expect_err("the hook refuses the rebase");
    assert!(ran(), "this git runs no hook set in the settings");

    // The retry without hooks.
    without_hooks(|| rebase(root(&repo), "main", None)).expect("rebased with every hook off");
    assert!(
        !ran(),
        "a hook of the settings ran in the retry without hooks"
    );
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD~1"]),
        git(&repo, &["rev-parse", "main"])
    );

    // A commit without hooks (prepare-commit-msg and commit-msg too).
    fs::write(repo.join("n.txt"), "n\n").unwrap();
    git(&repo, &["add", "n.txt"]);
    commit_changes_without_hooks(root(&repo), "n", false, false, None, true)
        .expect("committed without hooks");
    assert!(!ran(), "a hook of the settings ran in Commit without hooks");

    // A cherry-pick that stops on a conflict, continued without hooks.
    git(&repo, &["checkout", "-q", "main"]);
    cherry_pick(root(&repo), "pick").expect_err("stops on the conflict");
    let _ = ran();
    fs::write(repo.join("c.txt"), "resolved\n").unwrap();
    git(&repo, &["add", "c.txt"]);
    continue_operation_without_hooks(root(&repo), "cherry-pick", None)
        .expect("Continue without hooks");
    assert!(
        !ran(),
        "a hook of the settings ran in Continue without hooks"
    );
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "pick");

    // A merge that stops on a conflict, continued without hooks.
    git(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
    merge(root(&repo), "pick").expect_err("stops on the conflict");
    let _ = ran();
    fs::write(repo.join("c.txt"), "resolved\n").unwrap();
    git(&repo, &["add", "c.txt"]);
    continue_operation_without_hooks(root(&repo), "merge", None).expect("Continue without hooks");
    assert!(
        !ran(),
        "a hook of the settings ran in the merge's Continue without hooks"
    );
    assert_eq!(
        git(&repo, &["rev-list", "--count", "--merges", "HEAD"]),
        "1"
    );

    let _ = fs::remove_dir_all(&area);
}

/// The tests of this file set CtrlGit's git for the whole process: one at a time.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// CtrlGit's git set to the git checked for as long as it lives, back to the system's after.
struct GitUnderTest(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

impl GitUnderTest {
    fn set() -> Self {
        let guard = ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        ctrlgit_core::git::exec::set_git_executable(Some(&git_bin()));
        Self(guard)
    }
}

impl Drop for GitUnderTest {
    fn drop(&mut self) {
        ctrlgit_core::git::exec::set_git_executable(None);
    }
}

/// A folder of the test, removed when it ends, passed or not.
struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_config_hooks_{name}_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn init(repo: &Path) {
    fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "Test"]);
    git(repo, &["config", "user.email", "test@example.invalid"]);
}

/// Review 2026-11-26, M2: a hook set in the settings whose name holds `=` (`[hook "a=b"]`, which
/// git takes) kept running with Git 2.54 in *Commit without hooks* and *Continue without hooks*:
/// CtrlGit passed `-c hook.a=b.enabled=false`, which git splits at the first `=` (the key
/// `hook.a`). The switch by name goes in the environment (`GIT_CONFIG_KEY_<n>`), where the key is
/// taken whole.
#[test]
#[ignore = "needs CTRLGIT_TEST_GIT, the path of an older git to check (2.54, 2.55)"]
fn area3_a_config_hook_named_with_an_equals_sign_stays_off_without_hooks() {
    let _git = GitUnderTest::set();
    let area = Area::new("equals");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "f.txt", "base\n", "base");
    git(&repo, &["checkout", "-q", "-b", "side"]);
    commit_file(&repo, "c.txt", "side\n", "side");
    git(&repo, &["checkout", "-q", "main"]);
    commit_file(&repo, "c.txt", "main\n", "main");
    let marker = area.0.join("ran");
    git(
        &repo,
        &[
            "config",
            "hook.a=b.command",
            &format!("echo ran >> '{}'; exit 1", marker.display()),
        ],
    );
    for event in [
        "pre-commit",
        "prepare-commit-msg",
        "commit-msg",
        "pre-merge-commit",
    ] {
        git(&repo, &["config", "--add", "hook.a=b.event", event]);
    }
    let ran = || {
        let ran = marker.exists();
        let _ = fs::remove_file(&marker);
        ran
    };
    let version = ctrlgit_core::ops::git_version(root(&repo));

    // It runs: this git has the hooks of the settings, and takes the name.
    fs::write(repo.join("n.txt"), "n\n").unwrap();
    git(&repo, &["add", "n.txt"]);
    ctrlgit_core::ops::commit_changes(root(&repo), "n", false)
        .expect_err("the hook refuses the commit");
    assert!(ran(), "git {version:?} runs no hook named 'a=b'");

    commit_changes_without_hooks(root(&repo), "n", false, false, None, true)
        .expect("committed without hooks");
    assert!(
        !ran(),
        "the hook 'a=b' ran in Commit without hooks (git {version:?})"
    );

    // Continue without hooks builds its command by hand (`no_hooks_args`).
    merge(root(&repo), "side").expect_err("stops on the conflict");
    let _ = ran();
    fs::write(repo.join("c.txt"), "resolved\n").unwrap();
    git(&repo, &["add", "c.txt"]);
    continue_operation_without_hooks(root(&repo), "merge", None).expect("Continue without hooks");
    assert!(
        !ran(),
        "the hook 'a=b' ran in the merge's Continue without hooks (git {version:?})"
    );
}

/// Review 2026-11-26, M3: with Git 2.54 a hook set in a submodule's own settings ran in a push of
/// the parent made without hooks when the parent pushes its submodules
/// (`push.recurseSubmodules=on-demand`): the names switched off were read in the parent's
/// settings only, and 2.54 has no switch per event. The push is the retry of *Push without
/// hooks*.
#[test]
#[ignore = "needs CTRLGIT_TEST_GIT, the path of an older git to check (2.54, 2.55)"]
fn area3_a_submodules_config_hook_stays_off_in_a_push_without_hooks() {
    let _git = GitUnderTest::set();
    let area = Area::new("submodule_push");
    git(&area.0, &["init", "-q", "--bare", "-b", "main", "sub.git"]);
    git(&area.0, &["init", "-q", "--bare", "-b", "main", "par.git"]);
    let seed = area.0.join("seed");
    init(&seed);
    git(&seed, &["commit", "-q", "--allow-empty", "-m", "s1"]);
    git(&seed, &["push", "-q", "../sub.git", "main"]);
    let par = area.0.join("par");
    init(&par);
    git(
        &par,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            "../sub.git",
            "sub",
        ],
    );
    git(&par, &["commit", "-qm", "p1"]);
    git(&par, &["remote", "add", "origin", "../par.git"]);
    git(&par, &["push", "-q", "-u", "origin", "main"]);
    let sub = par.join("sub");
    git(&sub, &["config", "user.name", "Test"]);
    git(&sub, &["config", "user.email", "test@example.invalid"]);
    git(&sub, &["commit", "-q", "--allow-empty", "-m", "s2"]);
    let marker = area.0.join("ran");
    // Named with `=` too: the switch by name of the submodule's hook is in the environment.
    for name in ["guard", "a=b"] {
        git(&sub, &["config", &format!("hook.{name}.event"), "pre-push"]);
        git(
            &sub,
            &[
                "config",
                &format!("hook.{name}.command"),
                &format!("echo {name} >> '{}'; exit 1", marker.display()),
            ],
        );
    }
    git(&par, &["commit", "-qam", "p2"]);
    git(&par, &["config", "push.recurseSubmodules", "on-demand"]);
    let version = ctrlgit_core::ops::git_version(root(&par));

    // It runs: the push of the submodule is refused by its hook.
    ctrlgit_core::ops::push(root(&par), None).expect_err("the submodule's hook refuses its push");
    assert!(
        marker.exists(),
        "git {version:?} runs no hook of the submodule"
    );
    fs::remove_file(&marker).unwrap();

    let result = without_hooks(|| ctrlgit_core::ops::push_without_hooks(root(&par)));
    let ran = fs::read_to_string(&marker).unwrap_or_default();
    assert!(
        ran.is_empty(),
        "the submodule's hooks of the settings ran in a push without hooks (git {version:?}): \
         {ran:?} {result:?}"
    );
    result.expect("pushed without hooks");
    assert_eq!(
        git(&sub, &["rev-parse", "HEAD"]),
        git(&area.0.join("sub.git"), &["rev-parse", "main"]),
        "the submodule pushed first"
    );
}
