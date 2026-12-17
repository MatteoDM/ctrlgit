//! A remote's addresses changed as git keeps them: without a push URL of its own, `git push`
//! goes to the fetch URL (`remote.<name>.url`), so taking the push URL away removes every
//! `remote.<name>.pushurl` (M1, plan 0.34 phase 2, approved by Matteo on 17/12/2026).
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use std::path::PathBuf;

/// A throwaway repository with the remote `origin` pushing to two addresses of its own.
struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ctrlgit_remote_urls_{name}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        let repo = Self(path);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["remote", "add", "origin", "https://example.invalid/old.git"]);
        repo.git(&[
            "config",
            "--add",
            "remote.origin.pushurl",
            "https://example.invalid/push-a.git",
        ]);
        repo.git(&[
            "config",
            "--add",
            "remote.origin.pushurl",
            "https://example.invalid/push-b.git",
        ]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let output = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .expect("git should start");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// Where `git push origin` goes, as git says it.
    fn push_urls(&self) -> Vec<String> {
        self.git(&["remote", "get-url", "--push", "--all", "origin"])
            .lines()
            .map(str::to_string)
            .collect()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn remote_edit_url__without_a_push_url_the_old_ones_are_removed() {
    let repo = Repo::new("unticked");
    ctrlgit_core::ops::set_remote_url(
        repo.root(),
        "origin",
        "https://example.invalid/new.git",
        None,
    )
    .unwrap();
    assert_eq!(repo.push_urls(), ["https://example.invalid/new.git"]);
    assert_eq!(
        repo.git(&["config", "--get-all", "remote.origin.pushurl"]),
        ""
    );
}

#[test]
fn remote_edit_url__a_push_url_equal_to_the_fetch_url_removes_the_old_ones() {
    let repo = Repo::new("same");
    let url = "https://example.invalid/new.git";
    ctrlgit_core::ops::set_remote_url(repo.root(), "origin", url, Some(url)).unwrap();
    assert_eq!(repo.push_urls(), [url]);
    assert_eq!(
        repo.git(&["config", "--get-all", "remote.origin.pushurl"]),
        ""
    );
}

#[test]
fn remote_edit_url__a_separate_push_url_replaces_the_old_one() {
    let repo = Repo::new("separate");
    ctrlgit_core::ops::set_remote_url(
        repo.root(),
        "origin",
        "https://example.invalid/new.git",
        Some("https://example.invalid/push-new.git"),
    )
    .unwrap();
    assert_eq!(repo.push_urls(), ["https://example.invalid/push-new.git"]);
    assert_eq!(
        repo.git(&["remote", "get-url", "origin"]).trim(),
        "https://example.invalid/new.git"
    );
}

#[test]
fn remote_edit_url__a_remote_without_a_push_url_keeps_none() {
    let repo = Repo::new("none");
    repo.git(&["config", "--unset-all", "remote.origin.pushurl"]);
    ctrlgit_core::ops::set_remote_url(
        repo.root(),
        "origin",
        "https://example.invalid/new.git",
        None,
    )
    .unwrap();
    assert_eq!(repo.push_urls(), ["https://example.invalid/new.git"]);
}

/// The dialog shows one push URL: saved as it was, with only the fetch URL changed, the remote
/// keeps every push URL it had (git refuses `set-url --push` over several, *multiple values*).
#[test]
fn remote_edit_url__a_push_url_kept_as_it_was_leaves_several_in_place() {
    let repo = Repo::new("kept");
    ctrlgit_core::ops::set_remote_url(
        repo.root(),
        "origin",
        "https://example.invalid/new.git",
        Some("https://example.invalid/push-b.git"),
    )
    .unwrap();
    assert_eq!(
        repo.push_urls(),
        [
            "https://example.invalid/push-a.git",
            "https://example.invalid/push-b.git"
        ]
    );
    assert_eq!(
        repo.git(&["remote", "get-url", "origin"]).trim(),
        "https://example.invalid/new.git"
    );
}
