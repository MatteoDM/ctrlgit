//! The check of the submodules before a push, in a repository with hundreds of them at long
//! paths (code review 2026-11-25, section 13, W3): its `git ls-files` and `git log` took a
//! pathspec per submodule on one command line, past Windows' 32 767 characters. git never
//! started; the submodules were then taken for none, or the check failed, and the push went on
//! without it; the submodules panel lost the commits they record (its `git ls-tree`). Every
//! command now fits (checked on every system: the console's log has each one whole), the panel
//! has every recorded commit, and the submodule whose commit no remote of its own has is found,
//! with in-process reads off (where git reads the index) and on (where git reads the history
//! past the in-process walk's limit).
//!
//! One test in this binary: it turns the in-process reads off, a setting of the whole process.

mod common;

use ctrlgit_core::ops::{pushed_gitlinks_cli, unpushed_submodules};
use ctrlgit_core::{clear_git_command_log, get_git_command_log};
use std::path::{Path, PathBuf};

/// The longest command line Windows starts (`CreateProcess`), in characters.
const WINDOWS_COMMAND_LINE: usize = 32_767;

/// Submodules not checked out, beside the one that is.
const COUNT: usize = 600;

/// Keeps the user's global and system configuration (a `push.recurseSubmodules` of theirs) out
/// of CtrlGit's commands, and lets git clone local submodules.
fn isolate_git() {
    // SAFETY: the only test of this binary calls this before it starts any process.
    unsafe {
        let empty = std::env::temp_dir().join("ctrlgit_tests_empty_gitconfig");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&empty);
        std::env::set_var("GIT_CONFIG_GLOBAL", &empty);
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        std::env::set_var("GIT_CONFIG_COUNT", "1");
        std::env::set_var("GIT_CONFIG_KEY_0", "protocol.file.allow");
        std::env::set_var("GIT_CONFIG_VALUE_0", "always");
    }
}

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(dir)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn git_with_input(dir: &Path, args: &[&str], input: &str) {
    use std::io::Write;
    let mut child = common::git()
        .args(args)
        .current_dir(dir)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success(), "git {args:?}");
}

fn init(repo: &Path) {
    std::fs::create_dir_all(repo).unwrap();
    git(repo, &["init", "-q", "-b", "main"]);
    configure(repo);
}

fn configure(repo: &Path) {
    for (key, value) in [
        ("user.name", "CtrlGit Test"),
        ("user.email", "ctrlgit@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(repo, &["config", key, value]);
    }
}

fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[test]
fn the_push_check_of_hundreds_of_submodules_fits_on_a_command_line() {
    isolate_git();
    let area =
        Area(std::env::temp_dir().join(format!("ctrlgit_push_lines_{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&area.0);
    // The submodule's remote, and the clone of it the parent checks out, a commit ahead.
    let lib = area.0.join("lib");
    init(&lib);
    std::fs::write(lib.join("f.txt"), "one\n").unwrap();
    git(&lib, &["add", "f.txt"]);
    git(&lib, &["commit", "-qm", "one"]);
    let upstream = area.0.join("lib.git");
    git(
        &area.0,
        &["clone", "-q", "--bare", &slashed(&lib), &slashed(&upstream)],
    );
    let pushed = git(&lib, &["rev-parse", "HEAD"]);

    let parent = area.0.join("parent");
    init(&parent);
    git(&parent, &["commit", "-q", "--allow-empty", "-m", "root"]);
    let parent_remote = area.0.join("parent.git");
    git(
        &area.0,
        &[
            "clone",
            "-q",
            "--bare",
            &slashed(&parent),
            &slashed(&parent_remote),
        ],
    );
    git(
        &parent,
        &["remote", "add", "origin", &slashed(&parent_remote)],
    );
    git(&parent, &["fetch", "-q", "origin"]);

    let paths: Vec<String> = (0..=COUNT)
        .map(|i| {
            format!(
                "vendor/third-party-components/group-{:02}/a-library-with-a-rather-long-name-{i:04}",
                i % 20
            )
        })
        .collect();
    let real = paths[COUNT].clone();
    let real_dir = parent.join(&real);
    git(
        &parent,
        &["clone", "-q", &slashed(&upstream), &slashed(&real_dir)],
    );
    configure(&real_dir);
    std::fs::write(real_dir.join("f.txt"), "two\n").unwrap();
    git(&real_dir, &["commit", "-qam", "not on its remote"]);
    let unpushed = git(&real_dir, &["rev-parse", "HEAD"]);

    let url = slashed(&upstream);
    let mut gitmodules = String::new();
    let mut index = String::new();
    for path in &paths {
        gitmodules.push_str(&format!(
            "[submodule \"{path}\"]\n\tpath = {path}\n\turl = {url}\n"
        ));
        let commit = if *path == real { &unpushed } else { &pushed };
        index.push_str(&format!("160000 {commit}\t{path}\n"));
    }
    let together: usize = paths.iter().map(|path| path.len() + 12).sum();
    assert!(
        together > WINDOWS_COMMAND_LINE,
        "{together}: not past the limit"
    );
    std::fs::write(parent.join(".gitmodules"), gitmodules).unwrap();
    git(&parent, &["add", ".gitmodules"]);
    git_with_input(&parent, &["update-index", "--index-info"], &index);
    git(&parent, &["commit", "-qm", "submodules"]);

    let root = parent.to_str().unwrap();
    for in_process in [false, true] {
        ctrlgit_core::git::inproc::set_enabled(in_process);
        clear_git_command_log();
        let found = unpushed_submodules(root, Some("main"), Some("origin"))
            .unwrap_or_else(|e| panic!("in process {in_process}: {e}"));
        assert_eq!(
            found
                .iter()
                .map(|submodule| (submodule.path.as_str(), submodule.commits.clone()))
                .collect::<Vec<_>>(),
            [(real.as_str(), vec![unpushed.clone()])],
            "in process {in_process}"
        );
        // The panel's list: each submodule with the commit the parent records.
        let listed = ctrlgit_core::git::parse::detect_submodules(root);
        assert_eq!(listed.len(), paths.len(), "in process {in_process}");
        assert!(
            listed.iter().all(|submodule| submodule.recorded.as_deref()
                == Some(if submodule.path == real {
                    unpushed.as_str()
                } else {
                    pushed.as_str()
                })),
            "in process {in_process}: a submodule without its recorded commit"
        );
        let tip = git(&parent, &["rev-parse", "HEAD"]);
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        let read = pushed_gitlinks_cli(root, &tip, "origin", &refs).expect("read with git");
        assert_eq!(read.at_tip.len(), paths.len());
        assert_eq!(read.changed.len(), paths.len());
        for entry in get_git_command_log() {
            assert!(
                entry.command.len() < WINDOWS_COMMAND_LINE,
                "in process {in_process}: {} characters: {}…",
                entry.command.len(),
                entry.command.chars().take(160).collect::<String>()
            );
        }
    }
    ctrlgit_core::git::inproc::set_enabled(true);
}
