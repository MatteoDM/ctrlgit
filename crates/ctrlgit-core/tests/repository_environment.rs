//! A `GIT_DIR`, `GIT_WORK_TREE` or `GIT_INDEX_FILE` in the environment CtrlGit was started with
//! (a shell, a hook, an IDE's terminal) sends every git it starts to that repository, whatever
//! folder git runs in, while the in-process reads open the one shown. `main` removes them first
//! thing (`launch_env::forget_the_repository_of_the_environment`); the user's settings in the
//! environment (`GIT_CONFIG_*`) stay.
//!
//! The environment is the process's: the check runs in a child of this test binary (the same
//! test, `--exact`, one thread), never in the process running the other tests.

mod common;

use ctrlgit_core::git::exec::git_exec;
use ctrlgit_core::launch_env::{REPOSITORY_VARIABLES, forget_the_repository_of_the_environment};
use std::path::{Path, PathBuf};

const CHILD: &str = "CTRLGIT_TEST_REPOSITORY_ENVIRONMENT_CHILD";

fn git(dir: &Path, args: &[&str]) {
    let output = common::git()
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn repository(path: &Path, file: &str) {
    std::fs::create_dir_all(path).unwrap();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "core.autocrlf", "false"]);
    std::fs::write(path.join(file), "x\n").unwrap();
    git(path, &["add", file]);
    git(path, &["commit", "-q", "-m", "one"]);
}

fn canonical(path: &str) -> PathBuf {
    dunce_like(std::fs::canonicalize(path.trim()).expect("canonical"))
}

fn dunce_like(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy().into_owned();
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path,
    }
}

#[test]
fn git_works_in_the_repository_shown_whatever_the_environment_named() {
    if let Some(shown) = std::env::var_os(CHILD) {
        // The child: started with another repository in the environment.
        let shown = PathBuf::from(shown);
        let top = || git_exec(&shown, &["rev-parse", "--show-toplevel"]).expect("rev-parse");
        let other = std::env::var("GIT_WORK_TREE").expect("GIT_WORK_TREE");
        assert_eq!(
            canonical(&top()),
            canonical(&other),
            "the environment sends git elsewhere"
        );
        forget_the_repository_of_the_environment();
        for name in REPOSITORY_VARIABLES {
            assert!(std::env::var_os(name).is_none(), "{name}");
        }
        assert_eq!(canonical(&top()), canonical(shown.to_str().unwrap()));
        let files = git_exec(&shown, &["ls-files"]).expect("ls-files");
        assert_eq!(files.trim(), "shown.txt");
        // `git config` reads the repository's own settings again, not only `GIT_CONFIG`'s file.
        let scopes = git_exec(&shown, &["config", "--list", "--show-scope"]).expect("config");
        assert!(
            scopes.lines().any(|line| line.starts_with("local\t")),
            "{scopes}"
        );
        // The user's settings given in the environment stay.
        let name = git_exec(&shown, &["config", "user.name"]).expect("config");
        assert_eq!(name.trim(), "From the environment");
        return;
    }

    let base = std::env::temp_dir().join(format!(
        "ctrlgit_repository_environment_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let shown = base.join("shown");
    let other = base.join("other");
    repository(&shown, "shown.txt");
    repository(&other, "other.txt");

    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "git_works_in_the_repository_shown_whatever_the_environment_named",
            "--test-threads=1",
            "--nocapture",
        ])
        .env(CHILD, &shown)
        .env("GIT_DIR", other.join(".git"))
        .env("GIT_WORK_TREE", &other)
        .env("GIT_INDEX_FILE", other.join(".git/index"))
        .env("GIT_COMMON_DIR", other.join(".git"))
        .env("GIT_OBJECT_DIRECTORY", other.join(".git/objects"))
        .env("GIT_NAMESPACE", "elsewhere")
        .env("GIT_SHALLOW_FILE", other.join(".git/shallow"))
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_PREFIX", "sub/")
        .env("GIT_CONFIG", other.join(".git/config"))
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "user.name")
        .env("GIT_CONFIG_VALUE_0", "From the environment")
        .output()
        .expect("run the child");
    let _ = std::fs::remove_dir_all(&base);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("1 passed"),
        "the child ran no test: {stdout}"
    );
}
