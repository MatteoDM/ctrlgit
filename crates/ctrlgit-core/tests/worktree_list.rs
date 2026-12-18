//! The worktrees as `git worktree list --porcelain` lists them, with each git CtrlGit runs on:
//! `-z` from git 2.36, so a folder named with spaces at its ends (or, off Windows, a line break)
//! is read as it is; the format without it for an older git, whose paths have no quoting.
//!
//! With the system's git, and with `~/.cache/ctrlgit-gits/2.35.8/bin/git` when it is there
//! (`docs/DEVELOPMENT.md` says how to build it). CtrlGit's git is one for the process: this
//! binary has one test that changes it.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

/// CtrlGit's git set to `git` for as long as it lives.
struct GitUnderTest;

impl GitUnderTest {
    fn set(git: Option<&Path>) -> Self {
        ctrlgit_core::git::exec::set_git_executable(git);
        Self
    }
}

impl Drop for GitUnderTest {
    fn drop(&mut self) {
        ctrlgit_core::git::exec::set_git_executable(None);
    }
}

fn old_git() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let git = PathBuf::from(home)
        .join(".cache")
        .join("ctrlgit-gits")
        .join("2.35.8")
        .join("bin")
        .join("git");
    git.is_file().then_some(git)
}

/// `path` canonical (macOS' `/var` is `/private/var`), without Windows' `\\?\` prefix: git
/// cannot create a folder under a path written so ("could not create leading directories").
fn canonical(path: &Path) -> PathBuf {
    let path = fs::canonicalize(path).unwrap();
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(plain) => PathBuf::from(plain),
        None => path,
    }
}

/// The folder names a worktree gets: a space at each end (Windows drops one at the end, so
/// there only at the start), and off Windows one with a line break.
fn names() -> Vec<&'static str> {
    if cfg!(windows) {
        vec![" lead"]
    } else {
        vec![" both ends ", "line\nbreak"]
    }
}

#[test]
fn worktree_list__a_folder_with_spaces_at_its_ends_is_read_as_it_is_with_each_git() {
    let area = std::env::temp_dir().join(format!("ctrlgit_worktree_list_{}", std::process::id()));
    let _ = fs::remove_dir_all(&area);
    let mut gits = vec![None];
    gits.extend(old_git().map(Some));
    for (n, chosen) in gits.into_iter().enumerate() {
        let _git = GitUnderTest::set(chosen.as_deref());
        let repo = area.join(format!("repo{n}"));
        fs::create_dir_all(&repo).unwrap();
        let repo = canonical(&repo);
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "CtrlGit"]);
        git(&repo, &["config", "user.email", "ctrlgit@example.invalid"]);
        git(&repo, &["config", "core.autocrlf", "false"]);
        fs::write(repo.join("f"), "f\n").unwrap();
        git(&repo, &["add", "f"]);
        git(&repo, &["commit", "-qm", "f"]);
        let root = repo.to_str().unwrap();
        let version = ctrlgit_core::ops::git_version(root);
        let with_z = version.is_some_and(|(major, minor, _)| {
            (major, minor) >= ctrlgit_core::repo::WORKTREE_LIST_Z_GIT
        });
        let mut expected = vec![root.replace('\\', "/")];
        for (i, name) in names().into_iter().enumerate() {
            // A line break can only be listed as it is with `-z`.
            if name.contains('\n') && !with_z {
                continue;
            }
            let folder = repo.parent().unwrap().join(format!("wt{n}_{i}")).join(name);
            fs::create_dir_all(folder.parent().unwrap()).unwrap();
            git(
                &repo,
                &[
                    "worktree",
                    "add",
                    "-q",
                    "--detach",
                    folder.to_str().unwrap(),
                ],
            );
            expected.push(folder.to_str().unwrap().replace('\\', "/"));
        }
        let worktrees = ctrlgit_core::repo::read_worktrees(root).expect("the worktrees");
        let mut read: Vec<String> = worktrees
            .iter()
            .map(|worktree| worktree.path.replace('\\', "/"))
            .collect();
        // The main worktree first, the linked ones in git's order.
        read[1..].sort();
        expected[1..].sort();
        assert_eq!(read, expected, "{chosen:?} {version:?}");
        assert!(worktrees[0].current && worktrees[0].main, "{chosen:?}");
        assert!(
            worktrees[1..]
                .iter()
                .all(|w| !w.current && !w.main && !w.prunable),
            "{chosen:?}: {worktrees:?}"
        );
    }
    let _ = fs::remove_dir_all(&area);
}

/// What a git before 2.36 prints, recorded: a path with a space at its end, a lock reason.
#[test]
fn worktree_list__the_format_of_a_git_before_2_36_keeps_the_spaces_of_a_path() {
    let output = "worktree /home/u/repo\nHEAD 1111111111111111111111111111111111111111\nbranch refs/heads/main\n\n\
                  worktree /home/u/ wt \nHEAD 2222222222222222222222222222222222222222\ndetached\nlocked moving it \n\n";
    let worktrees = ctrlgit_core::git::parse::parse_worktrees(output, "/home/u/repo");
    let paths: Vec<&str> = worktrees.iter().map(|w| w.path.as_str()).collect();
    assert_eq!(paths, ["/home/u/repo", "/home/u/ wt "]);
    assert_eq!(worktrees[1].locked.as_deref(), Some("moving it "));
    assert_eq!(worktrees[1].branch, None);
    assert_eq!(worktrees[0].branch.as_deref(), Some("main"));

    let z = output.replace('\n', "\0");
    let again = ctrlgit_core::git::parse::parse_worktrees(&z, "/home/u/repo");
    assert_eq!(format!("{worktrees:?}"), format!("{again:?}"));

    // The old format through a pipe that turns line breaks into CRLF.
    let crlf = output.replace('\n', "\r\n");
    let again = ctrlgit_core::git::parse::parse_worktrees(&crlf, "/home/u/repo");
    assert_eq!(format!("{worktrees:?}"), format!("{again:?}"));
}
