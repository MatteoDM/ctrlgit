//! Commit signing as Settings → Git & Identity → Commit Signing writes it, read back with the
//! repository's identity; and the check of the git CtrlGit runs.

use ctrlgit_core::git::parse::{IDENTITY_CONFIG_PATTERN, parse_identity};
use ctrlgit_core::ops::{
    GitInstallation, SigningSettings, check_git_installation, parse_git_version,
    set_signing_settings,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TestRepo(PathBuf);

impl TestRepo {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root =
            std::env::temp_dir().join(format!("ctrlgit_signing_{}_{}", std::process::id(), nonce));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "CtrlGit Test"]);
        git(&root, &["config", "user.email", "ctrlgit@example.invalid"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        Self(root)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 path")
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("remove temporary repository");
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .expect("start git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// `git config --local --get key`, or `None`.
fn local(root: &Path, key: &str) -> Option<String> {
    let output = Command::new("git")
        .args(["config", "--local", "--get", key])
        .current_dir(root)
        .output()
        .expect("start git");
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn identity(root: &Path) -> ctrlgit_core::types::Identity {
    let output = Command::new("git")
        .args(["config", "--get-regexp", IDENTITY_CONFIG_PATTERN])
        .current_dir(root)
        .output()
        .expect("start git");
    parse_identity(&String::from_utf8_lossy(&output.stdout))
}

#[test]
fn signing_settings_are_written_where_asked_and_read_back_with_the_identity() {
    let repo = TestRepo::new();
    let ssh = SigningSettings {
        format: "ssh".into(),
        key: "key::ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAA test".into(),
        sign_commits: true,
    };
    set_signing_settings(repo.root(), false, &ssh).expect("write the signing settings");
    assert_eq!(local(repo.path(), "gpg.format").as_deref(), Some("ssh"));
    assert_eq!(
        local(repo.path(), "user.signingkey").as_deref(),
        Some("key::ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAA test")
    );
    assert_eq!(
        local(repo.path(), "commit.gpgsign").as_deref(),
        Some("true")
    );
    let read = identity(repo.path());
    assert_eq!(read.signing_format, "ssh");
    assert!(read.signing_key.starts_with("key::ssh-ed25519"));
    assert!(read.sign_commits);
    assert_eq!(read.name, "CtrlGit Test", "the identity is still read");

    // GPG with no key: git's default (the key of the email); the key set before is removed.
    let gpg = SigningSettings {
        format: "openpgp".into(),
        key: String::new(),
        sign_commits: false,
    };
    set_signing_settings(repo.root(), false, &gpg).expect("write the signing settings");
    assert_eq!(local(repo.path(), "user.signingkey"), None);
    assert_eq!(
        local(repo.path(), "commit.gpgsign").as_deref(),
        Some("false")
    );
    // Again: nothing to remove is not an error.
    set_signing_settings(repo.root(), false, &gpg).expect("write the same settings again");
    let read = identity(repo.path());
    assert_eq!(read.signing_format, "openpgp");
    assert!(read.signing_key.is_empty());
    assert!(!read.sign_commits);
}

#[test]
fn signing_settings_git_would_refuse_are_refused_before_anything_is_written() {
    let repo = TestRepo::new();
    let no_key = SigningSettings {
        format: "ssh".into(),
        key: "  ".into(),
        sign_commits: true,
    };
    let error = set_signing_settings(repo.root(), false, &no_key).expect_err("SSH needs a key");
    assert!(
        error.to_string().contains("SSH signing needs a key"),
        "{error}"
    );
    let unknown = SigningSettings {
        format: "pgp".into(),
        key: String::new(),
        sign_commits: false,
    };
    assert!(set_signing_settings(repo.root(), false, &unknown).is_err());
    for key in ["gpg.format", "user.signingkey", "commit.gpgsign"] {
        assert_eq!(local(repo.path(), key), None, "{key} was written");
    }
}

#[test]
fn booleans_of_the_configuration_are_read_as_git_reads_them() {
    let read = |line: &str| parse_identity(line).sign_commits;
    for yes in [
        "commit.gpgsign true",
        "commit.gpgsign yes",
        "commit.gpgsign On",
        "commit.gpgsign 1",
        "commit.gpgsign",
    ] {
        assert!(read(yes), "{yes}");
    }
    for no in [
        "commit.gpgsign false",
        "commit.gpgsign no",
        "commit.gpgsign off",
        "commit.gpgsign 0",
        "commit.gpgsign ",
    ] {
        assert!(!read(no), "{no}");
    }
}

#[test]
fn the_version_of_git_is_read_from_what_every_platform_prints() {
    assert_eq!(parse_git_version("git version 2.47.1"), Some((2, 47, 1)));
    assert_eq!(
        parse_git_version("git version 2.47.1.windows.1\n"),
        Some((2, 47, 1))
    );
    assert_eq!(
        parse_git_version("git version 2.39.5 (Apple Git-154)"),
        Some((2, 39, 5))
    );
    assert_eq!(parse_git_version("git version 2.34"), Some((2, 34, 0)));
    assert_eq!(parse_git_version("hub version 2.14"), None);
    assert_eq!(parse_git_version(""), None);
}

#[test]
fn the_git_running_the_tests_is_found_and_named() {
    match check_git_installation() {
        GitInstallation::Ready { version } | GitInstallation::Old { version } => {
            assert!(version.starts_with("git version"), "{version}");
        }
        GitInstallation::Missing { reason } => panic!("git not found: {reason}"),
    }
}
