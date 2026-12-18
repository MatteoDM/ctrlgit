//! RS13: the tests of ctrlgit-core read no git configuration of whoever runs them, neither the
//! fixtures' `git` nor the commands of CtrlGit they call (`src/test_isolation.rs`).

mod common;

#[test]
#[allow(non_snake_case)] // R11.1: the area, then `__`.
fn core_tests__ctrlgit_s_git_reads_no_configuration_of_whoever_runs_them() {
    let global = std::path::PathBuf::from(
        std::env::var_os("GIT_CONFIG_GLOBAL").expect("a global configuration of the test's own"),
    );
    let folder = global.parent().expect("a folder");
    assert_eq!(folder.parent(), Some(std::env::temp_dir().as_path()));
    assert!(
        folder.file_name().is_some_and(|name| name
            .to_string_lossy()
            .starts_with("ctrlgit_tests_gitconfig")),
        "{}",
        global.display()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let mode = std::fs::metadata(folder).unwrap().mode();
        assert_eq!(
            mode & 0o077,
            0,
            "only its owner can write in {}",
            folder.display()
        );
    }
    let system = std::path::PathBuf::from(
        std::env::var_os("GIT_CONFIG_SYSTEM").expect("a system configuration of the test's own"),
    );
    assert_eq!(system.parent(), global.parent());
    assert_eq!(std::fs::read_to_string(&system).unwrap(), "");

    let dir = std::env::temp_dir().join(format!("ctrlgit_isolated_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let status = common::git()
        .args(["init", "-q", "-b", "main"])
        .current_dir(&dir)
        .status()
        .expect("git init");
    assert!(status.success());
    let root = dir.to_str().unwrap();
    // CtrlGit's own git: only the repository's settings.
    let listed = ctrlgit_core::git::exec::git_exec(root, &["config", "--list", "--show-scope"])
        .expect("git config --list");
    let outside: Vec<&str> = listed
        .lines()
        .filter(|line| !line.starts_with("local") && !line.starts_with("command"))
        .collect();
    assert!(outside.is_empty(), "{outside:?}");
    // A global setting a test writes goes to its own file.
    ctrlgit_core::git::exec::git_exec(root, &["config", "--global", "ctrlgit.test", "yes"])
        .expect("git config --global");
    assert!(
        std::fs::read_to_string(&global)
            .unwrap()
            .contains("test = yes")
    );
    let _ = std::fs::remove_dir_all(&dir);
}
