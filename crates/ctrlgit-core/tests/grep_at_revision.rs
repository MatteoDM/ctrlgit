//! Searching the files of a commit (`ops::grep_at_revision`, `git grep` at a revision).

use ctrlgit_core::ops::{GrepHit, GrepOptions, grep_at_revision};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
            std::env::temp_dir().join(format!("ctrlgit_grep_{}_{}", std::process::id(), nonce));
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

    fn write(&self, path: &str, bytes: &[u8]) {
        let file = self.0.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).expect("create folder");
        std::fs::write(file, bytes).expect("write file");
    }

    fn commit(&self, message: &str) -> String {
        git(&self.0, &["add", "-A"]);
        git(&self.0, &["commit", "-qm", message]);
        git(&self.0, &["rev-parse", "HEAD"])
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

fn search(repo: &TestRepo, commit: &str, query: &str, options: GrepOptions) -> Vec<GrepHit> {
    let mut hits = Vec::new();
    let end = grep_at_revision(
        repo.root(),
        commit,
        query,
        options,
        1000,
        &AtomicBool::new(false),
        &mut |found| hits.extend(found),
    )
    .expect("git grep");
    assert!(!end.truncated);
    hits
}

fn places(hits: &[GrepHit]) -> Vec<String> {
    hits.iter()
        .map(|h| format!("{}:{}:{}", h.path, h.line, h.column))
        .collect()
}

#[test]
fn a_search_reads_the_files_as_the_commit_has_them() {
    let repo = TestRepo::new();
    repo.write(
        "src/lib.rs",
        b"fn old_name() {}\nfn other() { old_name(); }\n",
    );
    repo.write("docs/notes with space.md", b"Old_Name in docs\n");
    repo.write("image.bin", b"old_name\0binary\0");
    let first = repo.commit("first");
    repo.write("src/lib.rs", b"fn new_name() {}\n");
    let second = repo.commit("second");
    // Not committed: never searched.
    repo.write("src/lib.rs", b"fn old_name_in_the_working_tree() {}\n");

    let text = GrepOptions::default();
    let hits = search(&repo, &first, "old_name", text);
    assert_eq!(
        places(&hits),
        vec![
            "docs/notes with space.md:1:1",
            "src/lib.rs:1:4",
            "src/lib.rs:2:14",
        ],
        "case ignored, binary files left out: {hits:?}"
    );
    assert_eq!(hits[1].text, "fn old_name() {}");
    assert_eq!(
        places(&search(&repo, &second, "old_name", text)),
        vec!["docs/notes with space.md:1:1"],
        "the second commit's lib.rs, not the working tree's"
    );

    let case = GrepOptions {
        match_case: true,
        ..text
    };
    assert_eq!(search(&repo, &first, "Old_Name", case).len(), 1);
    let word = GrepOptions {
        whole_word: true,
        ..text
    };
    assert_eq!(search(&repo, &first, "old", word).len(), 0);
    assert_eq!(search(&repo, &first, "old_name", word).len(), 3);
    // Text is text: `.` and `(` are not patterns unless asked.
    assert_eq!(search(&repo, &first, "old_name(", text).len(), 2);
    assert_eq!(search(&repo, &first, "old.name", text).len(), 0);
    let regex = GrepOptions {
        regex: true,
        ..text
    };
    assert_eq!(
        places(&search(&repo, &first, "^fn [a-z]+\\(", regex)),
        vec!["src/lib.rs:2:1"]
    );
    // A query that starts with `-` is still a query.
    repo.write("flags.txt", b"--force here\n");
    let third = repo.commit("third");
    assert_eq!(
        places(&search(&repo, &third, "--force", text)),
        vec!["flags.txt:1:1"]
    );
}

#[test]
fn the_user_s_grep_settings_change_nothing() {
    let repo = TestRepo::new();
    repo.write("a.txt", b"a.c\nabc\n");
    let commit = repo.commit("first");
    git(&repo.0, &["config", "grep.patternType", "perl"]);
    git(&repo.0, &["config", "grep.extendedRegexp", "true"]);
    git(&repo.0, &["config", "grep.lineNumber", "false"]);
    git(&repo.0, &["config", "grep.column", "false"]);
    git(&repo.0, &["config", "color.grep", "always"]);
    assert_eq!(
        places(&search(&repo, &commit, "a.c", GrepOptions::default())),
        vec!["a.txt:1:1"]
    );
}

#[test]
fn a_search_stops_at_its_limit_and_says_so() {
    let repo = TestRepo::new();
    let many: String = (0..50).map(|i| format!("match {i}\n")).collect();
    repo.write("many.txt", many.as_bytes());
    let commit = repo.commit("first");
    let cancel = AtomicBool::new(false);
    let mut hits = Vec::new();
    let end = grep_at_revision(
        repo.root(),
        &commit,
        "match",
        GrepOptions::default(),
        10,
        &cancel,
        &mut |found| hits.extend(found),
    )
    .expect("git grep");
    assert!(end.truncated);
    assert_eq!(hits.len(), 10);
    assert_eq!(hits[9].line, 10);
    // Exactly as many lines as the limit: all of them, not truncated (review 2026-11-16, B37).
    let mut all = Vec::new();
    let end = grep_at_revision(
        repo.root(),
        &commit,
        "match",
        GrepOptions::default(),
        50,
        &AtomicBool::new(false),
        &mut |found| all.extend(found),
    )
    .expect("git grep");
    assert!(
        !end.truncated,
        "50 lines found with a limit of 50 are all of them"
    );
    assert_eq!(all.len(), 50);
    // No match is no error, and a commit read as an option is refused.
    assert!(search(&repo, &commit, "nowhere", GrepOptions::default()).is_empty());
    assert!(
        grep_at_revision(
            repo.root(),
            "--output=x",
            "match",
            GrepOptions::default(),
            10,
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .is_err()
    );
}
