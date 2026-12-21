//! A repository with `log.showSignature=true` and signed commits: `git log` and `git show` print
//! the check of each signature before the format CtrlGit asks for. Read as the message, it filled
//! *Amend* and *Edit commit message…* with *Good "git" signature for …*, and *Drop Commit…* and
//! the rebase refused with reasons that were not true (review of the 0.34, I10). Every git
//! CtrlGit starts gets `-c log.showSignature=false` (`git/exec.rs`).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::interactive_rebase::{RebaseOutcome, drop_commits};
use ctrlgit_core::ops::commit_message;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// `first`, `second` and `third` signed with an SSH key, `log.showSignature` on; `None` with no
/// `ssh-keygen`.
fn signed_repo(area: &Area) -> Option<PathBuf> {
    let key = area.0.join("key");
    if !common::make_ssh_key(&key) {
        return None;
    }
    let public = fs::read_to_string(area.0.join("key.pub")).expect("the public key");
    let allowed = area.0.join("allowed");
    fs::write(&allowed, format!("signer@example.invalid {public}")).expect("write");
    let repo = area.0.join("repo");
    fs::create_dir_all(&repo).expect("create");
    git(&repo, &["init", "-q", "-b", "main"]);
    for (setting, value) in [
        ("user.name", "Signer"),
        ("user.email", "signer@example.invalid"),
        ("core.autocrlf", "false"),
        ("gpg.format", "ssh"),
        ("user.signingkey", key.to_str().expect("UTF-8")),
        (
            "gpg.ssh.allowedSignersFile",
            allowed.to_str().expect("UTF-8"),
        ),
        ("commit.gpgsign", "true"),
        ("log.showSignature", "true"),
    ] {
        git(&repo, &["config", setting, value]);
    }
    for name in ["first", "second", "third"] {
        fs::write(repo.join(format!("{name}.txt")), name).expect("write");
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", name]);
    }
    assert!(
        git(&repo, &["log", "-1"]).contains("Good \"git\" signature"),
        "git prints the check"
    );
    Some(repo)
}

/// The message of a signed commit is its own, without the check of its signature; and the
/// commit dropped goes, the branch never "changed since".
#[test]
fn commit_reword__a_signed_commit_with_log_show_signature_reads_its_own_message() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let area = Area(std::env::temp_dir().join(format!(
        "ctrlgit_show_signature_{}_{nanos}",
        std::process::id()
    )));
    fs::create_dir_all(&area.0).expect("create");
    let Some(repo) = signed_repo(&area) else {
        return;
    };
    let root = repo.to_str().expect("UTF-8");
    let second = git(&repo, &["rev-parse", "HEAD~1"]);
    assert_eq!(commit_message(root, "HEAD").expect("read"), "third");
    assert_eq!(commit_message(root, &second).expect("read"), "second");

    let outcome = drop_commits(root, std::slice::from_ref(&second)).expect("dropped");
    assert!(
        matches!(outcome, RebaseOutcome::Finished { .. }),
        "{outcome:?}"
    );
    assert_eq!(
        git(&repo, &["log", "--no-show-signature", "--format=%s"]),
        "third\nfirst"
    );
}
