//! A repository with a file named `HEAD` at its top, or a folder named `head` where the disk does not
//! tell the case of names (Windows, macOS): git finds a file by that name, and refuses `HEAD` in a
//! command that does not say it is a revision (*ambiguous argument*). CtrlGit's say so.
#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::ops;
use std::path::{Path, PathBuf};

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = common::git()
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

fn write(me: &Path, file: &str, text: &str) {
    let path = me.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Three commits (`one`, `two`, `three`), the first with the file `named`.
fn repository(test: &str, named: &str) -> (Area, PathBuf) {
    let area = std::env::temp_dir().join(format!(
        "ctrlgit_head_{test}_{}_{}",
        named.replace('/', "_"),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&area);
    let me = area.join("me");
    std::fs::create_dir_all(&me).unwrap();
    git(&me, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("core.autocrlf", "false"),
        ("maintenance.auto", "false"),
    ] {
        git(&me, &["config", key, value]);
    }
    write(&me, named, "a file\n");
    for text in ["one", "two", "three"] {
        write(&me, &format!("{text}.txt"), &format!("{text}\n"));
        git(&me, &["add", "-A"]);
        git(&me, &["commit", "-qm", text]);
    }
    (Area(area), me)
}

/// A folder named `head` counts only on a disk that does not tell the case of names: it is tried on every
/// system, and each action does the same there.
const NAMES: [&str; 3] = ["HEAD", "head/x.h", "HEAD/x.h"];

fn status(me: &Path) -> String {
    git(me, &["status", "--porcelain"])
}

#[test]
fn changes_discard_all__goes_to_the_end_with_a_file_named_head() {
    for named in NAMES {
        let (_area, me) = repository("discard", named);
        write(&me, "one.txt", "changed\n");
        write(&me, "new.txt", "new\n");
        git(&me, &["add", "new.txt"]);
        write(&me, "other.txt", "other\n");
        ops::discard_all(me.to_str().unwrap()).unwrap_or_else(|e| panic!("{named}: {e}"));
        assert_eq!(status(&me), "", "{named}");
        assert_eq!(
            std::fs::read_to_string(me.join("one.txt")).unwrap(),
            "one\n"
        );
    }
}

#[test]
fn reset_hard__goes_to_the_end_with_a_file_named_head() {
    for named in NAMES {
        let (_area, me) = repository("hard", named);
        write(&me, "one.txt", "changed\n");
        ops::hard_reset(me.to_str().unwrap(), "HEAD~1").unwrap_or_else(|e| panic!("{named}: {e}"));
        assert_eq!(status(&me), "", "{named}");
        assert_eq!(git(&me, &["log", "-1", "--format=%s", "--"]), "two");
    }
}

#[test]
fn undo_undo__undo_redo__find_the_last_action_with_a_file_named_head() {
    for named in NAMES {
        let (_area, me) = repository("undo", named);
        let root = me.to_str().unwrap();
        let three = git(&me, &["rev-parse", "main"]);
        let two = git(&me, &["rev-parse", "main~1"]);
        // A commit, a mixed reset, and a drop.
        ops::undo(root).unwrap_or_else(|e| panic!("{named}: {e}"));
        assert_eq!(git(&me, &["rev-parse", "main"]), two, "{named}");
        ops::redo(root).unwrap_or_else(|e| panic!("{named}: {e}"));
        assert_eq!(git(&me, &["rev-parse", "main"]), three, "{named}");
        ops::reset(root, &two, "mixed").unwrap_or_else(|e| panic!("{named}: {e}"));
        ops::undo(root).unwrap_or_else(|e| panic!("{named}: {e}"));
        assert_eq!(git(&me, &["rev-parse", "main"]), three, "{named}");
        assert_eq!(status(&me), "", "{named}");
        ctrlgit_core::interactive_rebase::drop_commits(root, std::slice::from_ref(&two))
            .unwrap_or_else(|e| panic!("{named}: {e}"));
        assert_eq!(git(&me, &["log", "-1", "--format=%s", "--"]), "three");
        assert_eq!(git(&me, &["rev-list", "--count", "main"]), "2", "{named}");
        ops::undo(root).unwrap_or_else(|e| panic!("{named}: {e}"));
        assert_eq!(git(&me, &["rev-parse", "main"]), three, "{named}");
    }
}

#[test]
fn stash_save_staged__compare_show__bisect_view__read_head_as_the_commit() {
    let lines = |last: &str| format!("1\n2\n3\n4\n5\n6\n7\n8\n9\n{last}");
    for named in NAMES {
        let (_area, me) = repository("reads", named);
        let root = me.to_str().unwrap();
        write(&me, "one.txt", &lines(""));
        git(&me, &["commit", "-qam", "four"]);
        // The same lines staged, and added once more: the block to stash has a twin.
        write(&me, "one.txt", &lines("z\nz\n"));
        git(&me, &["add", "one.txt"]);
        write(&me, "one.txt", &lines("z\nz\nz\nz\n"));
        ops::stash_push(root, None, true, Some("m")).unwrap_or_else(|e| panic!("{named}: {e}"));
        assert_eq!(status(&me), " M one.txt", "{named}");
        assert_eq!(
            std::fs::read_to_string(me.join("one.txt")).unwrap(),
            lines("z\nz\n")
        );
        git(&me, &["checkout", "-q", "--", "."]);

        let files = ops::get_compare_files(root, "HEAD~1", "HEAD")
            .unwrap_or_else(|e| panic!("{named}: {e}"));
        assert_eq!(files.len(), 1, "{named}");
        let diff = ops::get_compare_diff(root, "HEAD~1", "HEAD")
            .unwrap_or_else(|e| panic!("{named}: {e}"));
        assert!(diff.contains("one.txt"), "{named}");

        ctrlgit_core::bisect::bisect_start(root, "main", None)
            .unwrap_or_else(|e| panic!("{named}: {e}"));
        let view =
            ctrlgit_core::bisect::bisect_view(root).unwrap_or_else(|e| panic!("{named}: {e}"));
        assert!(view.is_some(), "{named}");
    }
}
