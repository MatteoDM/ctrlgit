//! A push that meets all three at once with the real Git LFS (plan after review 2026-11-25,
//! phase 7): a `pre-push` hook that runs `git lfs pre-push` and a check of the user's, and a
//! submodule whose commit no remote has. The submodules' check comes first whatever the hooks
//! do; a refusal of the hook is the hook's; the push again without hooks uploads the LFS objects
//! the skipped hook would have, and pushes nothing the submodule lacks.
//!
//! Ignored: needs `git-lfs` (`CTRLGIT_TEST_GIT_LFS_DIR`, the folder holding it, put first on
//! `PATH` for this process): `CTRLGIT_TEST_GIT_LFS_DIR=~/git-lfs-3.8.1 cargo test -p
//! ctrlgit-core --test lfs_hooks_submodules_live -- --ignored`.

// A `pre-push` shell script with its execute bit: Unix only.
#![cfg(unix)]

mod common;

use ctrlgit_core::hooks::{HookedOperation, active_hooks, hook_stop};
use ctrlgit_core::ops::{push, push_submodules, push_without_hooks, unpushed_submodules};
use std::fs;
use std::path::{Path, PathBuf};

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn root(path: &Path) -> &str {
    path.to_str().unwrap()
}

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "needs git-lfs: CTRLGIT_TEST_GIT_LFS_DIR, the folder holding it"]
fn a_push_with_lfs_a_hook_and_an_unpushed_submodule() {
    use std::os::unix::fs::PermissionsExt;
    let lfs_dir = std::env::var("CTRLGIT_TEST_GIT_LFS_DIR").expect("CTRLGIT_TEST_GIT_LFS_DIR");
    let path = format!("{lfs_dir}:{}", std::env::var("PATH").unwrap_or_default());
    // SAFETY: set before any git process of this test binary starts; it has one test.
    unsafe { std::env::set_var("PATH", path) };
    let area = Area(std::env::temp_dir().join(format!("ctrlgit_lfs_hooks_{}", std::process::id())));
    let _ = fs::remove_dir_all(&area.0);
    fs::create_dir_all(&area.0).unwrap();
    let a = &area.0;

    // The submodule's library, pushed once.
    git(a, &["init", "-q", "--bare", "-b", "main", "lib.git"]);
    git(a, &["clone", "-q", "lib.git", "lib"]);
    let lib = a.join("lib");
    git(&lib, &["config", "user.name", "t"]);
    git(&lib, &["config", "user.email", "t@example.invalid"]);
    fs::write(lib.join("f.txt"), "one\n").unwrap();
    git(&lib, &["add", "f.txt"]);
    git(&lib, &["commit", "-qm", "one"]);
    git(&lib, &["push", "-q", "origin", "main"]);

    // The parent: Git LFS, its `pre-push` with a check of the user's, the submodule.
    git(a, &["init", "-q", "--bare", "-b", "main", "parent.git"]);
    git(a, &["clone", "-q", "parent.git", "parent"]);
    let parent = a.join("parent");
    git(&parent, &["config", "user.name", "t"]);
    git(&parent, &["config", "user.email", "t@example.invalid"]);
    git(&parent, &["lfs", "install", "--local"]);
    let hook = parent.join(".git/hooks/pre-push");
    assert!(
        fs::read_to_string(&hook)
            .unwrap()
            .contains("git lfs pre-push"),
        "git lfs install wrote the hook"
    );
    fs::write(
        &hook,
        "#!/bin/sh\nif [ -e REFUSE ]; then echo 'checks failed: fix them first' >&2; exit 1; fi\n\
         git lfs pre-push \"$@\"\n",
    )
    .unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    git(&parent, &["lfs", "track", "*.bin"]);
    fs::write(parent.join("big.bin"), vec![7u8; 4096]).unwrap();
    git(
        &parent,
        &["submodule", "add", "-q", root(&a.join("lib.git")), "sub"],
    );
    git(&parent, &["add", ".gitattributes", "big.bin"]);
    git(&parent, &["commit", "-qm", "lfs and sub"]);
    git(&parent, &["push", "-q", "-u", "origin", "main"]);
    let sub = parent.join("sub");
    git(&sub, &["config", "user.name", "t"]);
    git(&sub, &["config", "user.email", "t@example.invalid"]);
    fs::write(sub.join("f.txt"), "two\n").unwrap();
    git(&sub, &["commit", "-qam", "two, not pushed"]);
    fs::write(parent.join("big.bin"), vec![9u8; 8192]).unwrap();
    git(&parent, &["add", "big.bin", "sub"]);
    git(&parent, &["commit", "-qm", "new big and sub"]);
    let oid = git(&parent, &["lfs", "ls-files", "--long"])
        .lines()
        .find(|line| line.ends_with("big.bin"))
        .and_then(|line| line.split_whitespace().next())
        .expect("the LFS object")
        .to_string();
    let on_remote = |oid: &str| {
        a.join("parent.git/lfs/objects")
            .join(&oid[..2])
            .join(&oid[2..4])
            .join(oid)
            .is_file()
    };
    assert!(!on_remote(&oid));

    // The submodules' check names the submodule, hooks or not.
    let missing = unpushed_submodules(root(&parent), None, None).expect("check");
    assert_eq!(
        missing.iter().map(|m| m.path.as_str()).collect::<Vec<_>>(),
        ["sub"]
    );

    // The user's check refuses: the hook's refusal, said as the hook's.
    fs::write(parent.join("REFUSE"), "").unwrap();
    let error = push(root(&parent), None)
        .expect_err("the hook refuses")
        .to_string();
    let stop = hook_stop(
        HookedOperation::Push,
        &error,
        &active_hooks(root(&parent)),
        false,
    )
    .expect("a hook's refusal");
    assert!(
        stop.tail.iter().any(|line| line.contains("checks failed")),
        "{stop:?}"
    );
    assert!(!on_remote(&oid), "the refused hook uploaded nothing");

    // Push Submodules First, then the push again without hooks: the submodule's commit goes,
    // the LFS object the skipped hook would have uploaded goes first, then the parent.
    push_submodules(root(&parent), &missing).expect("the submodule pushed");
    assert!(
        unpushed_submodules(root(&parent), None, None)
            .expect("check")
            .is_empty()
    );
    push_without_hooks(root(&parent)).expect("pushed without hooks");
    assert!(on_remote(&oid), "the LFS object is on the remote");
    assert_eq!(
        git(&a.join("parent.git"), &["rev-parse", "main"]),
        git(&parent, &["rev-parse", "HEAD"])
    );

    // A clone with Git LFS gets the file, not a pointer.
    git(
        a,
        &[
            "-c",
            "filter.lfs.process=git-lfs filter-process",
            "-c",
            "filter.lfs.required=true",
            "clone",
            "-q",
            "--recurse-submodules",
            "parent.git",
            "copy",
        ],
    );
    assert!(
        fs::read(a.join("copy/big.bin")).unwrap() == vec![9u8; 8192],
        "the clone has the LFS file"
    );
    assert_eq!(
        fs::read_to_string(a.join("copy/sub/f.txt")).unwrap(),
        "two\n"
    );
}
