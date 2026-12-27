//! A file git writes again keeps the permissions it had, of which git knows one bit: a private key does not
//! become readable by everyone (CHECKOUT-11 of the search for lost work).
#![cfg(unix)]
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops::{self, LineAction, PickedLines};
use ctrlgit_core::types::{DiffSource, FileChange};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str) -> Self {
        let folder = format!("ctrlgit_permissions_{name}_{}", std::process::id());
        let repo = Self(std::env::temp_dir().join(folder));
        let _ = std::fs::remove_dir_all(&repo.0);
        std::fs::create_dir_all(&repo.0).unwrap();
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit Test"]);
        repo.git(&["config", "user.email", "test@example.invalid"]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let out = common::git().current_dir(&self.0).args(args).output();
        let out = out.expect("run git");
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn write(&self, path: &str, text: &str, mode: u32) {
        let path = self.0.join(path);
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    fn mode(&self, path: &str) -> u32 {
        let meta = std::fs::metadata(self.0.join(path)).unwrap();
        meta.permissions().mode() & 0o777
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.0.join(path)).unwrap()
    }
}

#[test]
fn branch_checkout__the_changes_set_aside_come_back_with_their_permissions() {
    let repo = Repo::new("autostash");
    repo.write("a.txt", "one\n", 0o644);
    repo.write("tool.sh", "one\n", 0o755);
    repo.write("both.txt", "one\n2\n3\n4\n5\n6\n7\n", 0o644);
    repo.write("secret.env", "one\n2\n3\n4\n5\n", 0o600);
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "base"]);
    repo.git(&["checkout", "-q", "-b", "other"]);
    repo.write("a.txt", "of the other\n", 0o644);
    repo.write("both.txt", "other\n2\n3\n4\n5\n6\n7\n", 0o644);
    repo.git(&["commit", "-qam", "other"]);
    repo.git(&["checkout", "-q", "main"]);

    repo.write("b.txt", "mine\n", 0o640);
    repo.write("id_ed25519", "KEY\n", 0o600);
    repo.write("own.sh", "mine\n", 0o700);
    repo.write("tool.sh", "one\nmine\n", 0o750);
    repo.write("secret.env", "one\n2\n3\n4\nmine\n", 0o600);
    // Changed here and there: git refuses, and the changes go through a stash; one that merges.
    let base = "one\n2\n3\n4\n5\n6\n7\n";
    repo.write("both.txt", &format!("{base}mine\n"), 0o600);
    let (_, said) =
        ops::checkout_with_autostash(repo.root(), "other", || ops::checkout(repo.root(), "other"))
            .unwrap();
    assert!(said.is_some(), "through the stash");
    assert_eq!(repo.read("both.txt"), "other\n2\n3\n4\n5\n6\n7\nmine\n");
    assert_eq!(repo.read("a.txt"), "of the other\n");
    assert_eq!(repo.read("id_ed25519"), "KEY\n");
    assert_eq!(repo.read("tool.sh"), "one\nmine\n");
    for (path, mode) in [
        ("id_ed25519", 0o600),
        ("secret.env", 0o600),
        ("both.txt", 0o600),
        ("b.txt", 0o640),
        ("own.sh", 0o700),
        ("tool.sh", 0o750),
    ] {
        assert_eq!(repo.mode(path), mode, "{path}: {:o}", repo.mode(path));
    }
}

/// STUDIO-2: `git apply` makes the file again.
#[test]
fn changes_discard_lines__the_file_keeps_its_permissions() {
    let repo = Repo::new("discard");
    repo.write("secret.env", "one\ntwo\n", 0o600);
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "base"]);
    repo.write("secret.env", "one\nTWO\n", 0o600);
    let file = FileChange {
        status: "M".into(),
        path: "secret.env".into(),
        old_path: None,
    };
    let diff = ops::get_change_diff(repo.root(), &DiffSource::Unstaged, &file).unwrap();
    let hunk = PickedLines::of_hunk(LineAction::Discard, &file, diff.as_bytes(), 0).unwrap();
    ops::apply_picked_lines(repo.root(), &hunk).unwrap();
    assert_eq!(
        (repo.read("secret.env"), repo.mode("secret.env")),
        ("one\ntwo\n".into(), 0o600)
    );
}

/// A patch that makes a file executable makes it so.
#[test]
fn patch_apply__a_change_of_the_executable_bit_is_applied() {
    let repo = Repo::new("bit");
    repo.write("run.sh", "one\n", 0o644);
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "base"]);
    repo.write("run.sh", "one\ntwo\n", 0o755);
    let patch = repo.0.join(".git/bit.patch");
    std::fs::write(&patch, repo.git(&["diff"])).unwrap();
    repo.git(&["reset", "-q", "--hard"]);
    repo.write("run.sh", "one\n", 0o600);
    ops::apply_patch(repo.root(), &patch, false, false).unwrap();
    assert_eq!(repo.read("run.sh"), "one\ntwo\n");
    assert_eq!(
        repo.mode("run.sh") & 0o100,
        0o100,
        "{:o}",
        repo.mode("run.sh")
    );
}

/// Merged in three ways, clean or in conflict.
#[test]
fn patch_apply__a_three_way_merge_keeps_the_permissions() {
    for (ours, clash) in [
        ("zero\none\ntwo\nthree\n", false),
        ("one\nmine\nthree\n", true),
    ] {
        let repo = Repo::new(&format!("three_way_{clash}"));
        repo.write("secret.env", "one\ntwo\nthree\n", 0o600);
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-qm", "base"]);
        repo.write("secret.env", "one\nTWO\nthree\n", 0o600);
        let patch = repo.0.join(".git/three.patch");
        std::fs::write(&patch, repo.git(&["diff", "--full-index"])).unwrap();
        repo.write("secret.env", ours, 0o600);
        repo.git(&["commit", "-qam", "ours"]);
        ops::apply_patch(repo.root(), &patch, true, false).unwrap();
        assert_eq!(repo.read("secret.env").contains("<<<<<<<"), clash);
        assert_eq!(repo.mode("secret.env"), 0o600, "{clash}");
    }
}

/// Only the file itself: where the branch checked out has a link in its path, the one it leads to is left.
#[test]
fn branch_checkout__the_permissions_go_to_no_other_file() {
    let repo = Repo::new("links");
    let outside = repo.0.with_extension("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("key"), "KEY\n").unwrap();
    let private = std::fs::Permissions::from_mode(0o600);
    std::fs::set_permissions(outside.join("key"), private).unwrap();
    repo.write("a.txt", "one\n", 0o644);
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "base"]);
    repo.git(&["checkout", "-q", "-b", "other"]);
    std::os::unix::fs::symlink(&outside, repo.0.join("conf")).unwrap();
    repo.write("a.txt", "other\n", 0o644);
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "other"]);
    repo.git(&["checkout", "-q", "main"]);
    std::fs::create_dir(repo.0.join("conf")).unwrap();
    repo.write("conf/key", "mine\n", 0o644);
    repo.write("a.txt", "mine\n", 0o644);
    let _ =
        ops::checkout_with_autostash(repo.root(), "other", || ops::checkout(repo.root(), "other"));
    let mode = std::fs::metadata(outside.join("key"))
        .unwrap()
        .permissions()
        .mode();
    let _ = std::fs::remove_dir_all(&outside);
    assert_eq!(mode & 0o777, 0o600, "{mode:o}");
}
