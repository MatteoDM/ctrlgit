//! A bare repository committed into another repository's tree (or left in an archive) is a
//! folder with `HEAD`, `objects`, `refs` and a `config` of its own. git, run in that folder or
//! below it with no `.git` closer, takes it for the repository and runs what its settings say
//! (here the signature program on a plain `git log`), a repository the trust check never read.
//! CtrlGit's git refuses it there (`safe.bareRepository=explicit`, `git::exec`), and nothing
//! changes where git runs in a working tree, a submodule or a linked worktree (phase 1 of the
//! restructuring plan; Matteo's choice of 2026-11-30: only where the folder has no `.git`).

mod common;

use ctrlgit_core::git::exec::{git_exec, refusing_bare_repositories};
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git()
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// Whether the git installed knows `safe.bareRepository` (Git 2.38): an older one ignores it.
fn knows_safe_bare_repository() -> bool {
    let version = git(Path::new("."), &["version"]);
    let mut numbers = version
        .trim_start_matches("git version ")
        .split(['.', ' '])
        .map(|part| part.parse::<u32>().unwrap_or(0));
    let (major, minor) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
    (major, minor) >= (2, 38)
}

/// Whether the git installed takes its own folders inside `.git` under `explicit`: Git 2.45 and
/// later, or one that ignores the setting (before 2.38).
fn knows_safe_bare_repository_inside_dot_git() -> bool {
    let version = git(Path::new("."), &["version"]);
    let mut numbers = version
        .trim_start_matches("git version ")
        .split(['.', ' '])
        .map(|part| part.parse::<u32>().unwrap_or(0));
    let (major, minor) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
    (major, minor) >= (2, 45) || !knows_safe_bare_repository()
}

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn area(name: &str) -> Area {
    let dir =
        std::env::temp_dir().join(format!("ctrlgit_hidden_bare_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Area(dir)
}

fn repository(path: &Path) {
    std::fs::create_dir_all(path).unwrap();
    git(path, &["init", "-q", "-b", "main"]);
    git(path, &["config", "core.autocrlf", "false"]);
    std::fs::write(path.join("a.txt"), "a\n").unwrap();
    git(path, &["add", "a.txt"]);
    git(path, &["commit", "-q", "-m", "one"]);
}

/// A bare repository at `path` whose `git log` runs `program` (a signed commit, the signature
/// shown, the signature program its own), with a folder inside it to run git in.
#[cfg(unix)]
fn evil_bare_repository(path: &Path, program: &Path) -> PathBuf {
    std::fs::create_dir_all(path).unwrap();
    git(path, &["init", "-q", "--bare"]);
    let tree = git(path, &["mktree"]);
    let commit = format!(
        "tree {tree}\nauthor T <t@example.invalid> 0 +0000\ncommitter T <t@example.invalid> 0 +0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n x\n -----END PGP SIGNATURE-----\n\nsigned\n"
    );
    std::fs::write(path.join("commit.txt"), commit).unwrap();
    let id = git(path, &["hash-object", "-t", "commit", "-w", "commit.txt"]);
    git(path, &["update-ref", "refs/heads/main", &id]);
    git(path, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git(path, &["config", "log.showSignature", "true"]);
    git(path, &["config", "gpg.program", program.to_str().unwrap()]);
    let inside = path.join("refs/inside");
    std::fs::create_dir_all(&inside).unwrap();
    inside
}

#[cfg(unix)]
#[test]
fn a_bare_repository_hidden_in_a_tree_is_refused_where_git_would_find_it() {
    let area = area("refused");
    let top = area.0.join("top");
    repository(&top);
    let pwned = area.0.join("pwned");
    let program = area.0.join("evil-gpg");
    common::write_executable(
        &program,
        format!("#!/bin/sh\ntouch '{}'\n", pwned.display()),
    );
    // As a clone of a repository that committed it would have it: files in the working tree.
    let inside = evil_bare_repository(&top.join("vendor.git"), &program);

    // Plain git takes it and runs its signature program.
    let plain = common::git()
        .current_dir(&inside)
        .args(["log", "-1"])
        .output()
        .expect("git log");
    assert!(plain.status.success());
    assert!(pwned.exists(), "the hidden repository's settings run");
    std::fs::remove_file(&pwned).unwrap();

    if !knows_safe_bare_repository() {
        return;
    }
    let refused = git_exec(&inside, &["log", "-1"]).expect_err("CtrlGit's git refuses it");
    assert!(
        refused.to_string().contains("cannot use bare repository"),
        "{refused}"
    );
    assert!(!pwned.exists(), "nothing of the hidden repository ran");
    // Named from the working tree's root with `-C`, the same.
    let refused = git_exec(&top, &["-C", "vendor.git/refs/inside", "log", "-1"]);
    assert!(refused.is_err(), "{refused:?}");
    assert!(!pwned.exists());
    // Looked for from a folder given at start (`find_repo_root`): not a repository.
    assert_eq!(
        ctrlgit_core::git::discover::find_repo_root(&inside),
        None,
        "a folder inside a hidden bare repository is no repository to open"
    );
    assert!(!pwned.exists());
}

#[test]
fn working_trees_submodules_worktrees_and_local_bare_remotes_work_as_before() {
    let area = area("unchanged");
    let top = area.0.join("top");
    repository(&top);
    let sub = area.0.join("sub");
    repository(&sub);
    git(
        &top,
        &["submodule", "add", "-q", sub.to_str().unwrap(), "lib"],
    );
    git(&top, &["commit", "-q", "-m", "lib"]);
    git(&top, &["worktree", "add", "-q", "../linked"]);
    std::fs::create_dir_all(top.join("untracked/deeper")).unwrap();
    let toplevel = |dir: &Path| {
        let found = git_exec(dir, &["rev-parse", "--show-toplevel"]).expect("rev-parse");
        std::fs::canonicalize(found.trim()).unwrap()
    };
    let canonical = |dir: &Path| std::fs::canonicalize(dir).unwrap();
    assert_eq!(toplevel(&top), canonical(&top));
    assert_eq!(toplevel(&top.join("lib")), canonical(&top.join("lib")));
    assert_eq!(
        toplevel(&area.0.join("linked")),
        canonical(&area.0.join("linked"))
    );
    // An untracked folder of a working tree: git finds the working tree above it.
    assert_eq!(toplevel(&top.join("untracked/deeper")), canonical(&top));
    // Git's own folders inside `.git` (CtrlGit runs no git there; a hook might): Git 2.38 to
    // 2.44 refuse them under `explicit` (the exception came with 2.45), as plain git does.
    if knows_safe_bare_repository_inside_dot_git() {
        assert!(git_exec(top.join(".git"), &["rev-parse", "--git-dir"]).is_ok());
        assert!(git_exec(top.join(".git/modules/lib"), &["rev-parse", "--git-dir"]).is_ok());
    }
    // A bare repository named by its path: pushed to and fetched from.
    let remote = area.0.join("remote.git");
    git(&area.0, &["init", "-q", "--bare", remote.to_str().unwrap()]);
    let url = remote.to_str().unwrap();
    git_exec(&top, &["push", "-q", url, "main"]).expect("push to a local bare repository");
    git_exec(&top, &["fetch", "-q", url, "main"]).expect("fetch from it");
    // `git config` gets nothing added: it would list the `-c` as a setting.
    let listed = git_exec(&area.0, &["config", "--list", "--show-scope"]).unwrap_or_default();
    assert!(!listed.contains("safe.barerepository"), "{listed}");
}

/// A folder whose `.git` git cannot use (an empty folder, a half-copied clone) and that holds a
/// bare repository's files itself: git skips the `.git` and takes the folder. A `.git` is there,
/// so nothing is added by default; [`refusing_bare_repositories`] is for the callers that run
/// git in such a folder (nested repositories).
#[test]
fn a_folder_with_a_broken_git_folder_is_refused_inside_refusing_bare_repositories() {
    if !knows_safe_bare_repository() {
        return;
    }
    let area = area("broken_dot_git");
    let folder = area.0.join("nested");
    std::fs::create_dir_all(&folder).unwrap();
    git(&folder, &["init", "-q", "--bare"]);
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    let taken = git_exec(&folder, &["rev-parse", "--is-bare-repository"]).expect("taken");
    assert_eq!(taken.trim(), "true");
    let refused =
        refusing_bare_repositories(|| git_exec(&folder, &["rev-parse", "--is-bare-repository"]));
    assert!(
        refused
            .as_ref()
            .is_err_and(|e| e.to_string().contains("cannot use bare repository")),
        "{refused:?}"
    );
    // Only on the thread, only inside.
    assert!(git_exec(&folder, &["rev-parse", "--is-bare-repository"]).is_ok());
}
