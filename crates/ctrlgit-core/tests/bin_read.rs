//! What the system's bin would make of what an action gives it, read before the click
//! (`ops::bin_read`, `ops::undo_stash_apply_bin`, `BinRead::with_also`): the questions of a restore,
//! *Undo Stash Apply* and the submodule dialogs say a refusal of the bin before the click, as a
//! discard's does (Windows verification of 2026-12-02, section 9; the 0.33 plan, phase 8). The
//! tests' bin refuses what is under a folder given to `trash::refuse_under_for_tests`, as Windows'
//! bin refuses what it would not keep; each test refuses only its own folder.
//!
//! The bin is turned on per thread (`trash::with_the_bin_as_asked`), never for the whole binary.

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::ops::{BinRead, WorkingTreeAction, bin_read};
use ctrlgit_core::trash::{refuse_under_for_tests, with_the_bin_as_asked};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// A throwaway folder, removed at the end, with the tests' bin emptied of what this test put
/// there (nothing, when the bin refuses).
struct Area(PathBuf);

impl Area {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let nonce = format!("{nanos}_{}", NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed));
        let root =
            std::env::temp_dir().join(format!("ctrlgit_bin_read_{}_{}", std::process::id(), nonce));
        fs::create_dir_all(&root).expect("create the test's folder");
        Self(ctrlgit_core::git::discover::canonical_path(&root).expect("canonical path"))
    }

    /// A repository `name` in it, with `a.txt` committed.
    fn repo(&self, name: &str) -> PathBuf {
        let root = self.0.join(name);
        fs::create_dir_all(&root).expect("create repository");
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "CtrlGit Tests"]);
        git(&root, &["config", "user.email", "tests@example.invalid"]);
        git(&root, &["config", "core.autocrlf", "false"]);
        fs::write(root.join("a.txt"), "committed\n").expect("write a.txt");
        git(&root, &["add", "a.txt"]);
        git(&root, &["commit", "-qm", "base"]);
        root
    }
}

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
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).expect("read file")
}

/// The refusal a question says, naming the bin and where to turn it off.
fn assert_refused_by_the_bin(read: &BinRead) {
    let refusal = read.refusal.as_deref().expect("refused by the bin");
    let bin = ctrlgit_core::trash::bin_name();
    assert!(
        refusal.starts_with(&format!("This can't run with the {bin}"))
            && refusal.contains("the tests' bin is set to refuse")
            && refusal.contains(&format!("Move discarded files to the {bin}")),
        "{refusal}"
    );
    assert!(read.to_trash.is_empty(), "{:?}", read.to_trash);
}

/// A restore of a file with uncommitted changes: with the bin on, the read names what goes there
/// and nothing else; refused, it says the bin's refusal, and the restore itself stops at the bin
/// with the file as it was. With the bin off nothing is read.
#[test]
fn changes_restore_file__the_bin_read_says_its_refusal_before_the_restore() {
    let area = Area::new();
    let kept = area.repo("kept");
    fs::write(kept.join("a.txt"), "mine\n").expect("edit");
    let restore = WorkingTreeAction::Restore {
        rev: "HEAD".to_string(),
        paths: vec!["a.txt".to_string()],
        remove_if_absent: false,
    };
    let root = kept.to_str().expect("UTF-8 path");
    assert_eq!(bin_read(root, &restore), BinRead::default());
    let read = with_the_bin_as_asked(true, || bin_read(root, &restore));
    assert_eq!(read.refusal, None);
    assert_eq!(read.to_trash, [kept.join("a.txt")]);

    let refused = area.repo("refused");
    fs::write(refused.join("a.txt"), "mine\n").expect("edit");
    refuse_under_for_tests(&refused);
    let root = refused.to_str().expect("UTF-8 path");
    let read = with_the_bin_as_asked(true, || bin_read(root, &restore));
    assert_refused_by_the_bin(&read);
    let done = with_the_bin_as_asked(true, || {
        ctrlgit_core::ops::restore_file_reporting(root, "HEAD", "a.txt", false)
    });
    assert!(done.is_err(), "{done:?}");
    assert_eq!(text(&refused.join("a.txt")), "mine\n", "nothing touched");
}

/// A stash applied in conflict: the bin's read comes from the plan the question shows, without
/// reading it again; refused, the undo stops at the bin with the conflict left as it was.
#[test]
fn stash_undo_apply__the_bin_read_of_its_plan_says_its_refusal_before_the_undo() {
    let area = Area::new();
    let applied_in_conflict = |name: &str| {
        let root = area.repo(name);
        fs::write(root.join("a.txt"), "stashed\n").expect("edit");
        git(&root, &["stash", "push", "-q", "-m", "wip"]);
        fs::write(root.join("a.txt"), "committed since\n").expect("edit");
        git(&root, &["commit", "-qam", "since"]);
        let r = root.to_str().expect("UTF-8 path").to_string();
        assert!(
            ctrlgit_core::ops::stash_apply(&r, "stash@{0}").is_err(),
            "git stops on the conflict"
        );
        root
    };

    let kept = applied_in_conflict("kept");
    let root = kept.to_str().expect("UTF-8 path");
    let plan = ctrlgit_core::ops::stash_apply_undo_plan(root).expect("plan");
    assert_eq!(
        ctrlgit_core::ops::undo_stash_apply_bin(root, &plan),
        BinRead::default(),
        "nothing read with the bin off"
    );
    let read = with_the_bin_as_asked(true, || {
        ctrlgit_core::ops::undo_stash_apply_bin(root, &plan)
    });
    assert_eq!(read.refusal, None);
    assert_eq!(read.to_trash, [kept.join("a.txt")]);

    let refused = applied_in_conflict("refused");
    refuse_under_for_tests(&refused);
    let root = refused.to_str().expect("UTF-8 path");
    let plan = ctrlgit_core::ops::stash_apply_undo_plan(root).expect("plan");
    let read = with_the_bin_as_asked(true, || {
        ctrlgit_core::ops::undo_stash_apply_bin(root, &plan)
    });
    assert_refused_by_the_bin(&read);
    let undone = with_the_bin_as_asked(true, || {
        ctrlgit_core::ops::undo_stash_apply_asked(root, &plan)
    });
    assert!(undone.is_err(), "{undone:?}");
    assert!(
        git(&refused, &["status", "--porcelain"]).contains("UU a.txt"),
        "the conflict is left as it was"
    );
}

/// A parent recording `deps/lib`, a clone of a library, with a change in `deps/lib/lib.txt` and
/// an untracked file there.
fn parent_with_work(area: &Area, name: &str) -> PathBuf {
    let library = area.repo(&format!("{name}-library"));
    fs::write(library.join("lib.txt"), "v1\n").expect("write lib.txt");
    git(&library, &["add", "lib.txt"]);
    git(&library, &["commit", "-qm", "lib"]);
    let parent = area.repo(name);
    git(
        &parent,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            library.to_str().expect("UTF-8 path"),
            "deps/lib",
        ],
    );
    git(&parent, &["commit", "-qm", "add lib"]);
    let sub = parent.join("deps/lib");
    git(&sub, &["config", "core.autocrlf", "false"]);
    fs::write(sub.join("lib.txt"), "MY LOCAL WORK\n").expect("edit lib.txt");
    fs::write(sub.join("notes.txt"), "untracked\n").expect("write notes.txt");
    parent
}

/// *Discard Submodule Changes*: the bin's read, without and with its untracked files, says the
/// bin's refusal, and the discard itself stops at the bin with the work as it was.
#[test]
fn submodule_discard__the_bin_read_says_its_refusal_before_the_discard() {
    let area = Area::new();
    let discard = |remove_untracked| WorkingTreeAction::DiscardSubmodule {
        path: "deps/lib".to_string(),
        remove_untracked,
    };
    let kept = parent_with_work(&area, "kept");
    let root = kept.to_str().expect("UTF-8 path");
    let read = with_the_bin_as_asked(true, || bin_read(root, &discard(false)));
    assert_eq!(read.refusal, None);
    assert_eq!(read.to_trash, [kept.join("deps/lib/lib.txt")]);
    let read = with_the_bin_as_asked(true, || bin_read(root, &discard(true)));
    assert_eq!(
        read.to_trash,
        [
            kept.join("deps/lib/lib.txt"),
            kept.join("deps/lib/notes.txt")
        ]
    );

    // The dialog's read, from its own preview, says the same without reading it again.
    let shown = ctrlgit_core::ops::submodule_discard_preview(root, "deps/lib").expect("preview");
    for remove_untracked in [false, true] {
        assert_eq!(
            with_the_bin_as_asked(true, || {
                ctrlgit_core::ops::submodule_discard_bin(root, "deps/lib", &shown, remove_untracked)
            }),
            with_the_bin_as_asked(true, || bin_read(root, &discard(remove_untracked)))
        );
    }

    let refused = parent_with_work(&area, "refused");
    refuse_under_for_tests(&refused.join("deps"));
    let root = refused.to_str().expect("UTF-8 path");
    let shown = ctrlgit_core::ops::submodule_discard_preview(root, "deps/lib").expect("preview");
    for remove_untracked in [false, true] {
        assert_refused_by_the_bin(&with_the_bin_as_asked(true, || {
            bin_read(root, &discard(remove_untracked))
        }));
        assert_refused_by_the_bin(&with_the_bin_as_asked(true, || {
            ctrlgit_core::ops::submodule_discard_bin(root, "deps/lib", &shown, remove_untracked)
        }));
    }
    let done = with_the_bin_as_asked(true, || {
        ctrlgit_core::ops::discard_submodule_changes(root, "deps/lib", &shown, true)
    });
    assert!(done.is_err(), "{done:?}");
    assert_eq!(text(&refused.join("deps/lib/lib.txt")), "MY LOCAL WORK\n");
    assert!(refused.join("deps/lib/notes.txt").exists());
}

/// *Deinitialize* with *Force*: the bin's read of what `deinit -f` deletes says the bin's
/// refusal, and the deinitialization stops at the bin with the folder as it was.
#[test]
fn submodule_deinit__the_bin_read_says_its_refusal_before_the_deinitialization() {
    let area = Area::new();
    let deinit = WorkingTreeAction::Deinit {
        path: "deps/lib".to_string(),
        force: true,
    };
    let kept = parent_with_work(&area, "kept");
    let root = kept.to_str().expect("UTF-8 path");
    let read = with_the_bin_as_asked(true, || bin_read(root, &deinit));
    assert_eq!(read.refusal, None);
    assert!(
        read.to_trash.contains(&kept.join("deps/lib/lib.txt"))
            && read.to_trash.contains(&kept.join("deps/lib/notes.txt")),
        "{:?}",
        read.to_trash
    );

    let refused = parent_with_work(&area, "refused");
    refuse_under_for_tests(&refused.join("deps"));
    let root = refused.to_str().expect("UTF-8 path");
    let read = with_the_bin_as_asked(true, || bin_read(root, &deinit));
    assert_refused_by_the_bin(&read);
    let done = with_the_bin_as_asked(true, || {
        ctrlgit_core::ops::deinit_submodule(root, "deps/lib", true)
    });
    assert!(done.is_err(), "{done:?}");
    assert_eq!(text(&refused.join("deps/lib/lib.txt")), "MY LOCAL WORK\n");
    assert!(refused.join("deps/lib/.git").exists(), "still checked out");
}

/// *Delete Submodule* with its clone: the work and the clone, which the deletion gives the bin
/// one after the other, are checked as a whole (`BinRead::with_also`): a bin that keeps the work
/// but not the clone refuses the deletion with the clone, not without it. Nothing with the bin
/// off.
#[test]
fn submodule_delete__the_bin_read_checks_its_clone_with_its_work() {
    let area = Area::new();
    let parent = parent_with_work(&area, "parent");
    let root = parent.to_str().expect("UTF-8 path");
    let clone = ctrlgit_core::ops::submodule_clone_to_delete(root, "deps/lib", "deps/lib")
        .expect("read the clone")
        .expect("a clone")
        .dir;
    refuse_under_for_tests(&clone);
    let deinit = WorkingTreeAction::Deinit {
        path: "deps/lib".to_string(),
        force: true,
    };
    let work = with_the_bin_as_asked(true, || bin_read(root, &deinit));
    assert_eq!(work.refusal, None, "the work alone is kept");
    let with_clone = with_the_bin_as_asked(true, || work.with_also(std::slice::from_ref(&clone)));
    assert_refused_by_the_bin(&with_clone);
    assert_eq!(
        work.with_also(std::slice::from_ref(&clone)),
        work,
        "nothing more with the bin off"
    );
}

/// A read that fails is not "the bin keeps it": it says it could not check, and the question keeps
/// its button off (counter-review of the 0.33 plan, phase 8: a failed read used to count as kept).
#[test]
fn submodule_deinit__a_bin_read_that_fails_says_so_and_promises_nothing() {
    let area = Area::new();
    let missing = area.0.join("not-a-repository");
    let root = missing.to_str().expect("UTF-8 path");
    // `ops::bin_read`, which the Deinitialize and Delete dialogs call, made to fail: a folder
    // that is no repository fails the restore's read (the deinit's own read refuses there).
    let failing = WorkingTreeAction::Restore {
        rev: "HEAD".to_string(),
        paths: vec!["a.txt".to_string()],
        remove_if_absent: false,
    };
    let read = with_the_bin_as_asked(true, || bin_read(root, &failing));
    assert!(read.not_checked);
    let refusal = read.refusal.as_deref().expect("not checked");
    assert!(
        refusal.starts_with(&format!(
            "Could not check what the {} would keep",
            ctrlgit_core::trash::bin_name()
        )),
        "{refusal}"
    );
    assert!(read.to_trash.is_empty());
}
