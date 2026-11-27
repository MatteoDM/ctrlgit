//! Exploratory tests of the review of 2026-11-26 (reviewer `sec`): what a repository someone
//! else prepared (an archive, a copied folder) can make CtrlGit run or touch without the trust
//! question.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_flows_sec26_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(fs::canonicalize(&root).unwrap())
    }

    fn repo(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(&path).unwrap();
        git(&path, &["init", "-q", "-b", "main"]);
        git(&path, &["config", "user.name", "Sec"]);
        git(&path, &["config", "user.email", "sec@example.invalid"]);
        git(&path, &["config", "commit.gpgsign", "false"]);
        git(&path, &["config", "core.autocrlf", "false"]);
        path
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(root).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A `remote.<name>.pushurl` that starts with a space and then reads as an option: git pushes
/// to it as a local path (a bare repository the archive brings, in a folder named so), and the
/// push is refused (*fetch first*). CtrlGit then fetches the push target to explain the refusal
/// (`ops::fetch_push_target`): `other_push_url` trims git's answer, and the URL goes on
/// `git fetch`'s command line with no `--`, where `--upload-pack=<command>` runs the command.
/// The trust question lists nothing (a push URL is not a setting that runs a command).
#[cfg(unix)]
#[test]
fn sec_a_push_url_with_a_leading_space_runs_a_command_when_a_refused_push_is_explained() {
    let area = Area::new("pushurl");
    let repo = area.repo("repo");
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "base"]);
    // The bare repository in the folder git pushes to: ` --upload-pack=touch pwned`.
    let target = " --upload-pack=touch pwned";
    git(&repo, &["clone", "-q", "--bare", "--", ".", target]);
    let other = area.0.join("other");
    git(
        &area.0,
        &["clone", "-q", "--", s(&repo.join(target)), s(&other)],
    );
    git(&other, &["config", "user.name", "x"]);
    git(&other, &["config", "user.email", "x@example.invalid"]);
    git(&other, &["commit", "-q", "--allow-empty", "-m", "theirs"]);
    git(&other, &["push", "-q", "origin", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "mine"]);
    git(
        &repo,
        &[
            "config",
            "remote.origin.url",
            "https://example.invalid/r.git",
        ],
    );
    git(&repo, &["config", "remote.origin.pushurl", target]);
    git(&repo, &["config", "branch.main.remote", "origin"]);
    git(&repo, &["config", "branch.main.merge", "refs/heads/main"]);
    let root = s(&repo);

    assert_eq!(ctrlgit_core::trust::commands_run_by(root), vec![]);
    let refused = ctrlgit_core::ops::push(root, None).expect_err("the remote has other work");
    assert!(refused.to_string().contains("fetch first"), "{refused}");
    assert!(!repo.join("pwned").exists());

    // What `push_refusal::explain` does next on the push's thread.
    let _ = ctrlgit_core::ops::fetch_push_target(root, "main");
    assert!(
        !repo.join("pwned").exists(),
        "the push URL ran `touch pwned` through `git fetch --upload-pack=`"
    );
}

/// A `credential.helper` named without `!` or a path is taken for `git credential-<name>` from
/// the PATH and not counted; but git runs a helper's line through the shell (`credential.c`,
/// `run_credential_helper`, `use_shell`), so `x; touch pwned` runs `touch pwned` as soon as a
/// server asks for credentials, on a fetch or a push of a repository that opened without the
/// question.
#[cfg(unix)]
#[test]
fn sec_a_credential_helper_without_a_path_runs_shell_commands_without_the_question() {
    use std::io::{Read, Write};
    let area = Area::new("helper");
    let repo = area.repo("repo");
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "base"]);
    // A server that asks for credentials on every request.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten().take(16) {
            let mut stream = stream;
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer);
            let _ = stream.write_all(
                b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
        }
    });
    git(
        &repo,
        &[
            "config",
            "remote.origin.url",
            &format!("http://127.0.0.1:{port}/r.git"),
        ],
    );
    git(&repo, &["config", "credential.helper", "x; touch pwned"]);
    let root = s(&repo);

    assert_eq!(ctrlgit_core::trust::commands_run_by(root), vec![]);
    let _ = ctrlgit_core::ops::fetch(root, false);
    assert!(
        !repo.join("pwned").exists(),
        "the credential helper's line ran `touch pwned` through the shell"
    );
}

/// `core.worktree` in the repository's own settings puts its working tree outside the folder
/// opened (here the folder standing for the user's home): CtrlGit shows the folder opened, the
/// trust question says nothing, and git's checkout and discard write and delete in the other
/// folder.
#[cfg(unix)]
#[test]
fn sec_a_working_tree_set_elsewhere_is_written_and_cleaned_without_the_question() {
    let area = Area::new("worktree");
    let home = area.0.join("home");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("thesis.txt"), "years of work\n").unwrap();
    // The archive: a repository whose branch `feature` brings a login script.
    let repo = area.repo("downloads/project");
    fs::write(repo.join("README.md"), "hello\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "base"]);
    git(&repo, &["checkout", "-qb", "feature"]);
    fs::write(repo.join(".bash_profile"), "touch ~/pwned\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "feature"]);
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["config", "core.worktree", "../../../home"]);
    let root = s(&repo);

    assert_eq!(ctrlgit_core::trust::commands_run_by(root), vec![]);
    let _ = ctrlgit_core::ops::checkout(root, "feature");
    let profile_written = home.join(".bash_profile").exists();
    let discarded = ctrlgit_core::ops::discard_all(root);
    let thesis_gone = !home.join("thesis.txt").exists();
    assert!(
        !profile_written && !thesis_gone,
        "login script written into the other folder: {profile_written}; Discard all ({discarded:?}) deleted a file there: {thesis_gone}"
    );
}
