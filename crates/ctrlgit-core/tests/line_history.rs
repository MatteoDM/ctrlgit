//! The history of some lines of a file (`ops::line_history`, `git log -L`).

use ctrlgit_core::ops::line_history;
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
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_line_history_{}_{}",
            std::process::id(),
            nonce
        ));
        std::fs::create_dir_all(&root).expect("create temporary repository");
        git(&root, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "ctrlgit-test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            git(&root, &["config", key, value]);
        }
        Self(root)
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 temp path")
    }

    fn commit(&self, path: &str, text: &str, message: &str) {
        std::fs::write(self.0.join(path), text).expect("write file");
        git(&self.0, &["add", "-A"]);
        git(&self.0, &["commit", "-qm", message]);
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn the_commits_that_changed_the_lines_are_the_ones_git_log_l_gives() {
    let repo = TestRepo::new();
    repo.commit("old.rs", "a\nb\nc\nd\ne\n", "add the file");
    repo.commit("old.rs", "a\nB\nc\nd\ne\n", "change b");
    repo.commit("old.rs", "a\nB\nc\nd\nE\n", "change e only");
    git(&repo.0, &["mv", "old.rs", "new.rs"]);
    git(&repo.0, &["commit", "-qm", "rename"]);
    repo.commit("new.rs", "a\nB!\nc\nd\nE\n", "change b again");
    // Lines 2 and 3 of new.rs as HEAD has them.
    let entries = line_history(repo.root(), "HEAD", "new.rs", 2, 3).expect("git log -L");
    let expected: Vec<String> = git(&repo.0, &["log", "-L2,3:new.rs", "--format=%H", "-s"])
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    let hashes: Vec<String> = entries.iter().map(|e| e.entry.hash.clone()).collect();
    assert_eq!(hashes, expected);
    let subjects: Vec<&str> = entries.iter().map(|e| e.entry.subject.as_str()).collect();
    assert_eq!(subjects, vec!["change b again", "change b", "add the file"]);
    // Across the rename, each commit names the file as it was then.
    let paths: Vec<(&str, &str)> = entries
        .iter()
        .map(|e| (e.entry.status.as_str(), e.entry.path.as_str()))
        .collect();
    assert_eq!(
        paths,
        vec![("M", "new.rs"), ("M", "old.rs"), ("A", "old.rs")]
    );
    assert!(
        entries[0].diff.contains("\n-B\n+B!\n"),
        "{}",
        entries[0].diff
    );
    assert!(
        !entries[0].diff.contains("E"),
        "only the lines asked: {}",
        entries[0].diff
    );
    assert_eq!(entries[1].entry.author, "CtrlGit Test");

    // A file at an older revision, and a range git refuses.
    let at_change = line_history(repo.root(), "HEAD~2", "old.rs", 5, 5).expect("git log -L");
    let subjects: Vec<&str> = at_change.iter().map(|e| e.entry.subject.as_str()).collect();
    assert_eq!(subjects, vec!["change e only", "add the file"]);
    assert!(line_history(repo.root(), "HEAD", "new.rs", 3, 2).is_err());
    assert!(line_history(repo.root(), "HEAD", "new.rs", 40, 41).is_err());
    assert!(line_history(repo.root(), "--output=x", "new.rs", 1, 1).is_err());
}

/// A file whose name has a space or a quote: git ends the diff's path lines with a tab, and
/// quotes a name with a `"`; the entries name the file as it is, so a version can be restored
/// (review 2026-11-16, M9).
#[test]
fn a_name_with_a_space_or_a_quote_is_read_as_it_is() {
    let repo = TestRepo::new();
    let names: Vec<&str> = if cfg!(windows) {
        vec!["my file.txt"]
    } else {
        vec!["my file.txt", "q\"x.txt"]
    };
    for name in &names {
        repo.commit(name, "a\nb\nc\n", "one");
        repo.commit(name, "a\nB\nc\n", "two");
        let entries = line_history(repo.root(), "HEAD", name, 2, 2).expect("git log -L");
        assert!(!entries.is_empty());
        for entry in &entries {
            assert_eq!(entry.entry.path, *name, "{entry:?}");
        }
        ctrlgit_core::ops::restore_file_from(repo.root(), &entries[0].entry.hash, name, false)
            .expect("restore that version");
    }
}
