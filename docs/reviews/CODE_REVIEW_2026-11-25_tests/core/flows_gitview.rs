//! Exploratory tests of the review of 2026-11-25 (reviewer `gitview`): putting back a
//! cancelled checkout, applying patches beside unstaged changes.

mod common;

use ctrlgit_core::ops;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str, autocrlf: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let base = std::env::var_os("CTRLGIT_REVIEW_SCRATCH")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let path = base.join(format!("gv_{name}_{}_{nanos}_{id}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        let repo = Self(path);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "CtrlGit"]);
        repo.git(&["config", "user.email", "ctrlgit@example.invalid"]);
        repo.git(&["config", "commit.gpgsign", "false"]);
        repo.git(&["config", "core.autocrlf", autocrlf]);
        repo
    }

    fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap()
    }
}

fn lines(n: usize, changed: &[(usize, &str)]) -> String {
    (1..=n)
        .map(|i| {
            changed
                .iter()
                .find(|(at, _)| *at == i)
                .map_or_else(|| format!("line {i}\n"), |(_, text)| format!("{text}\n"))
        })
        .collect()
}

/// A checkout of `other` cancelled after git wrote two new files, one of them named with a
/// double quote first (legal on Linux and macOS). `git hash-object --stdin-paths` reads a line
/// that starts with `"` as a C-quoted path: Put Back must still put both back.
#[cfg(unix)]
#[test]
fn gitview_put_back_a_file_whose_name_starts_with_a_quote() {
    let repo = Repo::new("quote", "false");
    repo.write("base.txt", "base\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "base"]);
    repo.git(&["checkout", "-qb", "other"]);
    repo.write("\"q\".txt", "quoted\n");
    repo.write("x.txt", "ex\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "other"]);
    repo.git(&["checkout", "-q", "main"]);
    // What a checkout stopped halfway leaves: the two files of `other`, untracked on `main`.
    repo.write("\"q\".txt", "quoted\n");
    repo.write("x.txt", "ex\n");
    let result = ops::put_back_half_done(
        repo.root(),
        "other",
        &["\"q\".txt".to_string(), "x.txt".to_string()],
    );
    eprintln!("{result:?}");
    let done = result.expect("Put Back");
    assert_eq!(done.put_back, 2, "{done:?}");
    assert!(!repo.0.join("\"q\".txt").exists());
    assert!(!repo.0.join("x.txt").exists());
}

/// Put Back never touches a change of the user's saved after the list was read: a file the
/// list did not show before, whose content is not the target's.
#[test]
fn gitview_put_back_keeps_a_users_change_with_crlf() {
    let repo = Repo::new("keep", "true");
    repo.write("a.txt", "one\ntwo\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "base"]);
    repo.git(&["checkout", "-qb", "other"]);
    repo.write("a.txt", "one\ntwo\nother\n");
    repo.write("new.txt", "new\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "other"]);
    repo.git(&["checkout", "-q", "main"]);
    // git wrote other's a.txt (CRLF, autocrlf=true) and new.txt; the user saved b.txt.
    repo.write("a.txt", "one\r\ntwo\r\nother\r\n");
    repo.write("new.txt", "new\r\n");
    repo.write("mine.txt", "mine\n");
    let done = ops::put_back_half_done(
        repo.root(),
        "other",
        &[
            "a.txt".to_string(),
            "new.txt".to_string(),
            "mine.txt".to_string(),
        ],
    )
    .unwrap();
    assert_eq!(done.put_back, 2, "{done:?}");
    assert_eq!(done.kept, ["mine.txt"]);
    assert_eq!(repo.read("mine.txt"), "mine\n");
    assert!(repo.read("a.txt").replace('\r', "") == "one\ntwo\n");
    assert!(!repo.0.join("new.txt").exists());
}

/// A patch over two files, one that applies and one that does not even with the 3-way merge
/// (its blobs are not in the repository): nothing is applied, nothing staged.
#[test]
fn gitview_a_patch_that_fails_on_one_file_leaves_the_other_untouched() {
    let repo = Repo::new("atomic", "false");
    repo.write("a.txt", &lines(10, &[]));
    repo.write("b.txt", &lines(10, &[]));
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "base"]);
    repo.write("a.txt", &lines(10, &[(2, "A2")]));
    repo.write("b.txt", &lines(10, &[(5, "B5")]));
    let patch = repo.git(&["diff", "--binary"]);
    repo.git(&["checkout", "--", "."]);
    // b.txt no longer has the lines the patch expects, and the patch names blobs the
    // repository has, so make it a foreign patch: change b.txt in a commit.
    repo.write("b.txt", "completely\ndifferent\n");
    repo.git(&["commit", "-qam", "b rewritten"]);
    // The user's unstaged change elsewhere in a.txt.
    repo.write("a.txt", &lines(10, &[(9, "mine")]));
    let patch_file = repo.0.with_extension("patch");
    fs::write(&patch_file, patch).unwrap();
    let result = ops::apply_patch(repo.root(), &patch_file, true, false);
    let _ = fs::remove_file(&patch_file);
    eprintln!("{result:?}");
    // git applied nothing: both files as they were, nothing staged, no conflict.
    assert_eq!(repo.read("a.txt"), lines(10, &[(9, "mine")]));
    assert_eq!(repo.read("b.txt"), "completely\ndifferent\n");
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "");
    assert_eq!(repo.git(&["ls-files", "-u"]), "");
    // So the answer must be an error, not "applied with conflicts, resolve them".
    assert!(
        result.is_err(),
        "nothing was applied, yet apply_patch answered Ok: {result:?}"
    );
}

/// The dialog's default (3-way fallback on, "stage" off) beside an unstaged change in another
/// file, on a CRLF checkout (`core.autocrlf=true`, as on Windows): the patch applies as it is,
/// the other file keeps its change, nothing is staged.
#[test]
fn gitview_a_patch_applies_beside_unstaged_changes_on_a_crlf_checkout() {
    let repo = Repo::new("crlf", "true");
    repo.write("a.txt", &lines(10, &[]));
    repo.write("b.txt", &lines(10, &[]));
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "base"]);
    repo.git(&["rm", "-q", "--cached", "-r", "."]);
    repo.git(&["reset", "-q", "--hard"]);
    assert!(repo.read("a.txt").contains("\r\n"), "a CRLF checkout");
    repo.write("a.txt", &lines(10, &[(2, "A2")]).replace('\n', "\r\n"));
    let patch_file = repo.0.with_extension("patch");
    ops::export_working_patch(repo.root(), ops::WorkingPatch::Tracked, &patch_file).unwrap();
    repo.git(&["checkout", "--", "a.txt"]);
    repo.write("b.txt", &lines(10, &[(7, "mine")]).replace('\n', "\r\n"));
    repo.write("a.txt", &lines(10, &[(9, "mine")]).replace('\n', "\r\n"));
    let result = ops::apply_patch(repo.root(), &patch_file, true, false);
    let _ = fs::remove_file(&patch_file);
    eprintln!("{result:?}");
    result.unwrap();
    assert_eq!(
        repo.read("a.txt"),
        lines(10, &[(2, "A2"), (9, "mine")]).replace('\n', "\r\n")
    );
    assert_eq!(
        repo.read("b.txt"),
        lines(10, &[(7, "mine")]).replace('\n', "\r\n")
    );
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "");
}

/// The 3-way fallback with "stage" off: git's `--3way` stages what it applies. Is the user told?
#[test]
fn gitview_the_3_way_fallback_with_stage_off_stages_and_says_so() {
    let repo = Repo::new("stage", "false");
    repo.write("a.txt", &lines(10, &[]));
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "base"]);
    repo.write("a.txt", &lines(10, &[(5, "theirs")]));
    let patch = repo.git(&["diff", "--binary"]);
    repo.git(&["checkout", "--", "."]);
    // A committed change next to the patch's hunk: the patch needs the 3-way merge.
    repo.write("a.txt", &lines(10, &[(3, "three")]));
    repo.git(&["commit", "-qam", "near"]);
    let patch_file = repo.0.with_extension("patch");
    fs::write(&patch_file, patch).unwrap();
    let result = ops::apply_patch(repo.root(), &patch_file, true, false);
    let _ = fs::remove_file(&patch_file);
    eprintln!("{result:?}");
    let message = result.unwrap();
    assert_eq!(repo.git(&["ls-files", "-u"]), "", "a clean 3-way merge");
    let staged = repo.git(&["diff", "--cached", "--name-only"]);
    eprintln!("staged: {staged:?}");
    assert!(
        staged.is_empty() || message.to_lowercase().contains("stage"),
        "staged {staged:?} though stage was off, and the message {message:?} does not say so"
    );
}

#[allow(dead_code)]
fn unused(_: &Path) {}
