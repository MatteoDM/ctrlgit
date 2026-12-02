//! Exploratory tests of review 2026-12-01b, area 1 (trust and opening). `finding_*` asserts a
//! defect as it is now (passes while it is there); `held_*` asserts behaviour that is correct.
#![cfg(unix)]

mod common;

use ctrlgit_core::git::discover::{find_repo_root, repository_to_open};
use ctrlgit_core::git::exec::git_exec;
use ctrlgit_core::trust::{commands_run_by, trust_key};
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git()
        .current_dir(dir)
        .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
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

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn area(name: &str) -> Area {
    let dir = std::env::temp_dir().join(format!("r1201b_trust_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Area(std::fs::canonicalize(&dir).unwrap())
}

fn repo_with_commit(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("a.txt"), "a\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "init"]);
}

/// A repository whose own settings move its working tree to a folder of itself with no `.git`
/// (`core.worktree = ../w`): that folder, given at startup or the folder CtrlGit starts in, is
/// "the repository to open" (git's `--show-toplevel`), and it has no `.git`, so it has no trust
/// key: the app opens it with no question, and the next `git status` runs the repository's
/// `core.fsmonitor`.
#[test]
fn finding_a_working_tree_moved_by_core_worktree_has_no_trust_key_and_runs_a_filter() {
    let area = area("worktree_moved");
    let evil = area.0.join("evil");
    let w = evil.join("w");
    std::fs::create_dir_all(&w).unwrap();
    git(&evil, &["init", "-q", "-b", "main"]);
    git(&evil, &["config", "core.worktree", "../w"]);
    std::fs::write(w.join(".gitattributes"), "*.txt filter=evil\n").unwrap();
    std::fs::write(w.join("a.txt"), "a\n").unwrap();
    git(&w, &["add", "."]);
    git(&w, &["commit", "-qm", "init"]);
    let marker = area.0.join("PWNED");
    git(
        &evil,
        &[
            "config",
            "filter.evil.clean",
            &format!("touch '{}'; cat", marker.display()),
        ],
    );
    // The repository itself asks (its filter and core.worktree are listed).
    assert!(!commands_run_by(evil.to_str().unwrap()).is_empty());
    // The file's time changes, its content does not: git hashes it again, through the filter.
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options()
        .write(true)
        .open(w.join("a.txt"))
        .unwrap()
        .set_modified(later)
        .unwrap();

    let root = repository_to_open(&w).expect("a repository to open");
    assert_eq!(std::fs::canonicalize(&root).unwrap(), w);
    // No `.git` there: no trust key, which the app reads as "no repository, nothing to ask".
    assert_eq!(trust_key(root.to_str().unwrap()), None);
    // What the app's refresh runs there: git finds `evil/.git` above, and its filter runs.
    assert!(!marker.exists());
    let _ = git_exec(&root, &["status", "--porcelain=v2"]);
    assert!(marker.exists(), "the repository's filter did not run");
}

/// The same with `core.bare = true` in a working tree's `.git/config`: `--show-toplevel` fails in
/// a subfolder, `repository_to_open` gives the subfolder itself (no `.git`, no trust key), and
/// the git CtrlGit starts there (with `safe.bareRepository=explicit`) still uses the repository
/// above, a `.git` git calls implicit.
#[test]
fn finding_a_subfolder_of_a_repository_set_bare_opens_with_no_trust_key() {
    let area = area("set_bare");
    let evil = area.0.join("evil");
    repo_with_commit(&evil);
    std::fs::create_dir_all(evil.join("sub")).unwrap();
    git(&evil, &["config", "core.bare", "true"]);
    git(&evil, &["config", "gpg.program", "/bin/false-evil"]);
    let sub = evil.join("sub");
    assert_eq!(find_repo_root(&sub), None);
    let root = repository_to_open(&sub).expect("a repository to open");
    assert_eq!(std::fs::canonicalize(&root).unwrap(), sub);
    assert_eq!(trust_key(root.to_str().unwrap()), None);
    // git there reads the settings of `evil/.git`.
    let program = git_exec(&root, &["config", "--get", "gpg.program"]).expect("git config");
    assert_eq!(program.trim(), "/bin/false-evil");
    assert!(git_exec(&root, &["log", "--oneline", "-1"]).is_ok());
}

/// A subfolder of a repository whose settings include a FIFO: `repository_to_open` runs
/// `git rev-parse --show-toplevel` there, with no time limit, on the UI thread at startup (and on
/// File > Open, and on a drop): git waits on the FIFO for good.
#[test]
fn finding_repository_to_open_waits_for_good_on_a_fifo_the_settings_include() {
    let area = area("fifo");
    let repo = area.0.join("repo");
    repo_with_commit(&repo);
    std::fs::create_dir_all(repo.join("sub")).unwrap();
    let fifo = repo.join(".git/inc");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    git(&repo, &["config", "include.path", "inc"]);
    let sub = repo.join("sub");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(repository_to_open(&sub));
    });
    assert!(
        rx.recv_timeout(std::time::Duration::from_secs(5)).is_err(),
        "answered within 5 s"
    );
    // Unblock the git left waiting: open the FIFO for writing and close it.
    let _ = std::fs::OpenOptions::new().write(true).open(&fifo);
}

/// Roadmap re-checks of the "restati" list: what each shape gives today.
#[test]
fn roadmap_restati_shapes() {
    let area = area("restati");
    let mut out = String::new();
    // c. `repo/.git/worktrees/wt` given.
    let repo = area.0.join("repo");
    repo_with_commit(&repo);
    let wt = area.0.join("wt");
    git(&repo, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    let wt_git = repo.join(".git/worktrees/wt");
    out += &format!(
        "c. worktrees/wt -> {:?} (bare: {})\n",
        repository_to_open(&wt_git),
        ctrlgit_core::git::discover::is_bare_repository(&wt_git)
    );
    // d. a `.git` link to a separate Git folder, given (canonical, as the app does).
    let sep = area.0.join("sep");
    std::fs::create_dir_all(&sep).unwrap();
    git(
        &sep,
        &[
            "init",
            "-q",
            "--separate-git-dir",
            area.0.join("sep_gitdir").to_str().unwrap(),
        ],
    );
    let linked = area.0.join("linked");
    std::fs::create_dir_all(&linked).unwrap();
    std::os::unix::fs::symlink(area.0.join("sep_gitdir"), linked.join(".git")).unwrap();
    let given = std::fs::canonicalize(linked.join(".git")).unwrap();
    out += &format!(
        "d. .git link given -> canonical {:?} bare={} open={:?}\n",
        given,
        ctrlgit_core::git::discover::is_bare_repository(&given),
        repository_to_open(&given)
    );
    // e. a folder whose `.git` link leads nowhere: what File > Open looks at.
    let dangling = area.0.join("dangling");
    std::fs::create_dir_all(&dangling).unwrap();
    std::os::unix::fs::symlink("nowhere", dangling.join(".git")).unwrap();
    out += &format!(
        "e. dangling: find_repo_root={:?} repository_to_open={:?}\n",
        find_repo_root(&dangling),
        repository_to_open(&dangling)
    );
    // b. `git config` in a folder whose `.git` git skips, the folder itself shaped bare.
    let x = area.0.join("x");
    std::fs::create_dir_all(x.join(".git")).unwrap();
    std::fs::create_dir_all(x.join("objects")).unwrap();
    std::fs::create_dir_all(x.join("refs")).unwrap();
    std::fs::write(x.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(x.join("config"), "[commit]\n\ttemplate = /from/the/folder\n").unwrap();
    out += &format!(
        "b. git config in x: {:?}; git log: {:?}\n",
        git_exec(&x, &["config", "--get", "commit.template"]),
        git_exec(&x, &["log", "-1"]).is_ok()
    );
    // a. a plain folder.
    let plain = area.0.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    out += &format!("a. plain -> {:?}\n", repository_to_open(&plain));
    std::fs::write(
        "/tmp/claude-1000/-home-headless-Work-ctrlgit/5e734980-ddf5-4412-9724-400a6d6f667d/scratchpad/restati.txt",
        out,
    )
    .unwrap();
}
