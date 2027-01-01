//! The in-process reads (gix) must give the same commit details and diffs as the `git`
//! commands they replace. Each test builds a repository covering one family of cases and
//! compares both paths on every commit and every changed file.

#![allow(non_snake_case)] // R11.1: the card's identifier, then `__`.

mod common;

use ctrlgit_core::git::inproc;
use ctrlgit_core::ops::{get_compare_file_diff, get_file_diff_cli};
use ctrlgit_core::repo::get_commit_detail_cli;
use ctrlgit_core::{DiffSource, git_exec};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_inproc_{name}_{}_{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create fixture");
        let fixture = Self(dir);
        fixture.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "ctrlgit-test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
            ("core.safecrlf", "false"),
        ] {
            fixture.git(&["config", key, value]);
        }
        fixture
    }

    fn root(&self) -> &str {
        self.0.to_str().expect("UTF-8 temp path")
    }

    fn git(&self, args: &[&str]) -> String {
        let out = common::git()
            .args(args)
            .current_dir(&self.0)
            .env("GIT_AUTHOR_DATE", "2026-01-02T03:04:05+01:00")
            .env("GIT_COMMITTER_DATE", "2026-01-03T04:05:06-02:00")
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().expect("parent")).expect("create dirs");
        fs::write(path, content).expect("write file");
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What the app shows or uses of a diff: everything from the first hunk on (the diff view and
/// the patch of selected lines skip the header lines), and whether it marks a new file with
/// `--- /dev/null` (a patch of selected lines checks it). The header's ids, modes, prefixes and
/// path quoting are not part of it.
fn observable(diff: &str) -> String {
    let new_file = diff.lines().any(|l| l.starts_with("--- /dev/null"));
    let hunks = diff
        .find("\n@@")
        .map(|i| &diff[i + 1..])
        .or_else(|| diff.starts_with("@@").then_some(diff))
        .unwrap_or("");
    format!("new file: {new_file}\n{hunks}")
}

/// The lines around the first one that differs, side by side.
fn first_difference(actual: &str, expected: &str) -> String {
    let a: Vec<&str> = actual.lines().collect();
    let e: Vec<&str> = expected.lines().collect();
    let at = a
        .iter()
        .zip(&e)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(e.len()));
    let window = |lines: &[&str]| {
        lines[at.saturating_sub(6)..(at + 6).min(lines.len())]
            .iter()
            .map(|l| format!("    {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!(
        "first difference at line {} of {} (in process) / {} (git)\n--- in process ---\n{}\n--- git ---\n{}",
        at + 1,
        a.len(),
        e.len(),
        window(&a),
        window(&e)
    )
}

/// Compares details and per-file diffs of every commit reachable from any ref; every diff must
/// be identical to git's.
fn compare_all_commits(fx: &Fixture) -> usize {
    let tally = compare_commits(fx.root(), &fx.git(&["rev-list", "--all", "--reflog"]));
    assert!(tally.different.is_empty(), "{}", tally.different.join("\n"));
    tally.identical
}

#[derive(Default)]
struct Tally {
    identical: usize,
    /// Diffs the in-process reader declined, by reason; git prints them.
    left_to_git: std::collections::BTreeMap<String, usize>,
    /// Diffs that differ from git's: each one is a bug.
    different: Vec<String>,
    git_time: std::time::Duration,
    inproc_time: std::time::Duration,
}

/// Compares details and per-file diffs of each commit listed one per line in `commits`. Every
/// diff read in process must be byte for byte git's; the ones it declines are counted.
fn compare_commits(root: &str, commits: &str) -> Tally {
    let mut tally = Tally::default();
    for hash in commits.lines() {
        let started = std::time::Instant::now();
        let cli = get_commit_detail_cli(root, hash).expect("cli detail");
        tally.git_time += started.elapsed();
        let started = std::time::Instant::now();
        let gix = inproc::commit_detail(root, hash).expect("in-process detail");
        tally.inproc_time += started.elapsed();
        assert_eq!(
            serde_json::to_value(&gix).unwrap(),
            serde_json::to_value(&cli).unwrap(),
            "commit detail of {hash}"
        );
        let cli = cli.expect("commit exists");
        let mut sides = vec![(
            cli.parents.first().cloned(),
            hash.to_string(),
            cli.files.clone(),
        )];
        if let Some(untracked) = &cli.untracked {
            sides.push((None, untracked.hash.clone(), untracked.files.clone()));
        }
        for (parent, hash, files) in sides {
            for file in files {
                let source = DiffSource::Commit {
                    hash: hash.clone(),
                    parent: parent.clone(),
                };
                let started = std::time::Instant::now();
                let expected =
                    get_file_diff_cli(root, &source, &file.path, &file.status).expect("cli diff");
                tally.git_time += started.elapsed();
                let started = std::time::Instant::now();
                let actual = inproc::tree_file_diff(root, parent.as_deref(), &hash, &file.path);
                tally.inproc_time += started.elapsed();
                match actual {
                    Ok(actual) if observable(&actual) == observable(&expected) => {
                        tally.identical += 1
                    }
                    Ok(actual) => tally.different.push(format!(
                        "diff of {} in {hash} differs from git:\n{}",
                        file.path,
                        first_difference(&observable(&actual), &observable(&expected))
                    )),
                    Err(e) => *tally.left_to_git.entry(e).or_default() += 1,
                }
            }
        }
    }
    tally
}

#[test]
fn file_kinds_and_edge_cases_match_git() {
    let fx = Fixture::new("kinds");
    let main_c = "#include <stdio.h>\n\nstatic int helper(int x)\n{\n    return x * 2;\n}\n\nint main(void)\n{\n    int a = 1;\n    int b = 2;\n    int c = 3;\n    int d = 4;\n    int e = 5;\n    int f = 6;\n    int g = 7;\n    printf(\"%d\\n\", helper(a + b + c + d + e + f + g));\n    return 0;\n}\n";
    fx.write("src/main.c", main_c);
    fx.write("README.md", "# Title\n\nSome text.\n");
    fx.write("data.bin", b"\x00\x01\x02binary\x00data\n");
    fx.write("lock.json", "{\n  \"a\": 1\n}\n");
    fx.write(".gitattributes", "lock.json -diff\n");
    fx.write("script.sh", "#!/bin/sh\necho hi\n");
    fx.write("nested/dir/a.txt", "a\nb\nc\n");
    fx.write("crlf.txt", "one\r\ntwo\r\nthree\r\n");
    fx.write("noeol.txt", "first\nlast without newline");
    fx.write("empty.txt", "");
    fx.write("utf8.txt", "caffè\nnaïve — ünïcödé\n日本語\n");
    fx.commit("Initial commit\n\nWith a body\nof two lines.");

    fx.write(
        "src/main.c",
        main_c
            .replace("int d = 4;", "int d = 40;")
            .replace("return 0;", "return d;"),
    );
    fx.write("README.md", "Intro line\n# Title\n\nSome text.\n");
    fx.write("data.bin", b"\x00\x01\x02binary\x00changed\n");
    fx.write("lock.json", "{\n  \"a\": 2\n}\n");
    fx.write("nested/dir/a.txt", "a\nB\nc\n");
    fx.write("crlf.txt", "one\r\n2\r\nthree\r\n");
    fx.write("noeol.txt", "first\nlast without newline\nnow a line after");
    fx.write("empty.txt", "now has content\n");
    fx.write("utf8.txt", "caffè\nnaïve — ÜNÏCÖDÉ\n日本語\n");
    fx.write("new/file.txt", "brand new\n");
    fx.commit("Edit everything");

    fs::remove_file(fx.path().join("nested/dir/a.txt")).unwrap();
    fx.write(
        "noeol.txt",
        "first\nlast without newline\nnow a line after\n",
    );
    fx.write("README.md", "");
    fx.commit("Delete a file, add a final newline, empty a file");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let script = fx.path().join("script.sh");
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("src/main.c", fx.path().join("link")).unwrap();
        fx.write("script.sh", "#!/bin/sh\necho hello\n");
        fx.commit("Executable bit with a content change, and a symlink");
        fs::remove_file(fx.path().join("link")).unwrap();
        std::os::unix::fs::symlink("README.md", fx.path().join("link")).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o644)).unwrap();
        fx.commit("Retarget the symlink, executable bit alone");
    }

    // A submodule entry, without needing the submodule's repository.
    let head = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    fx.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{head},vendor/lib"),
    ]);
    fx.git(&["commit", "-q", "-m", "Add a submodule"]);
    let first = fx
        .git(&["rev-list", "--max-parents=0", "HEAD"])
        .trim()
        .to_string();
    fx.git(&[
        "update-index",
        "--cacheinfo",
        &format!("160000,{first},vendor/lib"),
    ]);
    fx.git(&["commit", "-q", "-m", "Move the submodule"]);

    let compared = compare_all_commits(&fx);
    assert!(compared >= 20, "only {compared} diffs compared");

    // Compare view: any two revisions, by name or hash.
    for path in [
        "src/main.c",
        "README.md",
        "noeol.txt",
        "data.bin",
        "empty.txt",
        "vendor/lib",
    ] {
        let expected = git_exec(
            fx.root(),
            &["diff", "-U5", "--no-color", &first, "main", "--", path],
        )
        .unwrap();
        let actual = get_compare_file_diff(fx.root(), &first, "main", path).unwrap();
        assert_eq!(
            observable(&actual),
            observable(&expected),
            "compare diff of {path}"
        );
    }
}

#[test]
fn merges_and_stashes_match_git() {
    let fx = Fixture::new("merges");
    fx.write("a.txt", "a1\na2\na3\n");
    fx.write("b.txt", "b1\nb2\nb3\n");
    fx.commit("Base");
    fx.git(&["checkout", "-q", "-b", "side"]);
    fx.write("b.txt", "b1\nside\nb3\n");
    fx.commit("Side change");
    fx.git(&["checkout", "-q", "main"]);
    fx.write("a.txt", "a1\nmain\na3\n");
    fx.commit("Main change");
    fx.git(&["merge", "-q", "--no-ff", "-m", "Merge side", "side"]);
    fx.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "A subject\non two lines",
        "-m",
        "Why it changed,\n  in a body\n\nof two paragraphs.",
        "-m",
        "Signed-off-by: Someone <someone@example.invalid>",
    ]);
    fx.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "\n\nOnly a subject after blank lines\n\n",
    ]);

    fx.write("a.txt", "a1\nstashed\na3\n");
    fx.write("untracked.txt", "not tracked yet\n");
    fx.git(&["stash", "push", "-q", "-u", "-m", "work in progress"]);

    let compared = compare_all_commits(&fx);
    assert!(compared >= 5, "only {compared} diffs compared");
    let stash = inproc::commit_detail(fx.root(), "stash@{0}")
        .unwrap()
        .unwrap();
    assert!(
        stash.untracked.is_some(),
        "stash untracked files are listed"
    );
}

/// Many random edits on a file full of repeated lines, where the diff algorithm has to choose
/// between equivalent alignments: the in-process diff must choose like git.
#[test]
fn ambiguous_edits_align_like_git() {
    let fx = Fixture::new("random");
    let mut seed: u64 = 0x5eed_1234_abcd_0001;
    let mut next = move |n: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let vocabulary = [
        "}",
        "",
        "{",
        "    return 0;",
        "    x += 1;",
        "fn item() {",
        "// comment",
        "    if x {",
        "    }",
        "end",
        "    let y = x;",
    ];
    let mut lines: Vec<String> = (0..200)
        .map(|_| vocabulary[next(vocabulary.len() as u64) as usize].to_string())
        .collect();
    fx.write("big.rs", lines.join("\n") + "\n");
    fx.commit("Big file");
    for round in 0..30 {
        for _ in 0..1 + next(6) {
            let at = next(lines.len() as u64 + 1) as usize;
            match next(3) {
                0 if !lines.is_empty() && at < lines.len() => {
                    let count = (1 + next(4) as usize).min(lines.len() - at);
                    lines.drain(at..at + count);
                }
                1 if at < lines.len() => {
                    lines[at] = vocabulary[next(vocabulary.len() as u64) as usize].to_string();
                }
                _ => {
                    for k in 0..1 + next(5) as usize {
                        let line = vocabulary[next(vocabulary.len() as u64) as usize].to_string();
                        lines.insert((at + k).min(lines.len()), line);
                    }
                }
            }
        }
        fx.write("big.rs", lines.join("\n") + "\n");
        fx.commit(&format!("Round {round}"));
    }
    let compared = compare_all_commits(&fx);
    assert!(compared >= 30, "only {compared} diffs compared");
}

/// The same comparison on an existing repository, for checking a real history:
/// `CTRLGIT_COMPARE_REPO=/path/to/repo cargo test -p ctrlgit-core --test inproc_vs_cli -- --ignored`
/// (`CTRLGIT_COMPARE_LIMIT` commits from HEAD, 200 by default).
#[test]
#[ignore = "needs CTRLGIT_COMPARE_REPO"]
fn existing_repository_matches_git() {
    let Some(root) = std::env::var_os("CTRLGIT_COMPARE_REPO") else {
        return;
    };
    let root = root.to_str().expect("UTF-8 path").to_string();
    let limit = std::env::var("CTRLGIT_COMPARE_LIMIT").unwrap_or_else(|_| "200".into());
    let commits = git_exec(&root, &["rev-list", "--max-count", &limit, "HEAD"]).expect("rev-list");
    let tally = compare_commits(&root, &commits);
    eprintln!(
        "{} commits: {} file diffs identical to git, {} different, {} left to git",
        commits.lines().count(),
        tally.identical,
        tally.different.len(),
        tally.left_to_git.values().sum::<usize>()
    );
    for (reason, count) in &tally.left_to_git {
        eprintln!("  left to git: {count} x {reason}");
    }
    eprintln!(
        "time: git {:.0?}, in process {:.0?}",
        tally.git_time, tally.inproc_time
    );
    for difference in &tally.different {
        eprintln!("{difference}");
    }
    {
        use ctrlgit_core::git::inproc_state::{LogTip, log};
        use ctrlgit_core::git::parse::{LOG_FORMAT, parse_log};
        let format = format!("--format={LOG_FORMAT}");
        let args = [
            "log",
            "-z",
            "--max-count=5000",
            &format,
            "--branches",
            "--remotes",
            "--tags",
            "--ignore-missing",
            "HEAD",
        ];
        let started = std::time::Instant::now();
        let git = parse_log(&git_exec(&root, &args).expect("git log"));
        let git_time = started.elapsed();
        let tips = [
            LogTip::Prefix("refs/heads/"),
            LogTip::Prefix("refs/remotes/"),
            LogTip::Prefix("refs/tags/"),
            LogTip::Rev("HEAD"),
        ];
        let started = std::time::Instant::now();
        match log(&root, &tips, 5000) {
            Ok(ours) => {
                let inproc_time = started.elapsed();
                let hashes = |c: &[ctrlgit_core::Commit]| {
                    c.iter()
                        .map(|c| format!("{} {}", c.hash, c.subject))
                        .collect::<Vec<_>>()
                };
                assert_eq!(hashes(&ours), hashes(&git), "graph log");
                assert!(ours.iter().zip(&git).all(|(a, b)| a.parents == b.parents
                    && a.author == b.author
                    && a.email == b.email
                    && a.date == b.date));
                eprintln!(
                    "log of {} commits: git {git_time:.0?}, in process {inproc_time:.0?}",
                    ours.len()
                );
            }
            Err(e) => eprintln!("log fell back to git: {e}"),
        }
    }
    let started = std::time::Instant::now();
    refresh_reads_match_git(&root, "existing repository");
    eprintln!("refresh reads match git ({:.0?})", started.elapsed());
    let started = std::time::Instant::now();
    let git = git_exec(&root, ctrlgit_core::git::parse::STATUS_ARGS).expect("git status");
    let git_time = started.elapsed();
    let started = std::time::Instant::now();
    match inproc::status_porcelain(&root) {
        Ok(ours) => {
            let inproc_time = started.elapsed();
            assert_eq!(
                ours.replace('\0', "\n"),
                git.replace('\0', "\n"),
                "working-tree status"
            );
            eprintln!("status: git {git_time:.0?}, in process {inproc_time:.0?}");
        }
        Err(e) => eprintln!("status fell back to git: {e}"),
    }
    assert!(
        tally.different.is_empty(),
        "{} diffs differ from git",
        tally.different.len()
    );
}

/// The in-process status must print exactly what `git status` prints, or decline so the caller
/// runs git. Returns whether it answered in process.
fn status_matches_git(fx: &Fixture, what: &str) -> bool {
    let git = git_exec(fx.root(), ctrlgit_core::git::parse::STATUS_ARGS).expect("git status");
    match inproc::status_porcelain(fx.root()) {
        Ok(ours) => {
            assert_eq!(
                ours.replace('\0', "\n"),
                git.replace('\0', "\n"),
                "status after {what}: in process (left) vs git (right)"
            );
            true
        }
        Err(e) => {
            eprintln!("status after {what} fell back to git: {e}");
            false
        }
    }
}

#[test]
fn working_tree_status_matches_git() {
    let fx = Fixture::new("status");
    // Unborn branch: everything staged is an addition.
    fx.write("a.txt", "a\n");
    fx.write("dir/b.txt", "b\n");
    fx.git(&["add", "a.txt"]);
    fx.write("untracked.txt", "u\n");
    assert!(status_matches_git(&fx, "an unborn branch"));
    fx.write(".gitignore", "*.log\nbuild/\n");
    fx.write("dir/c.txt", "c\n");
    fx.write("dir/d.txt", "d\n");
    fx.write("gone.txt", "gone\n");
    fx.write("staged-gone.txt", "staged gone\n");
    fx.write("with space ü.txt", "unicode\n");
    fx.commit("base");
    assert!(status_matches_git(&fx, "a clean tree"));

    fx.write("a.txt", "a changed\n");
    fx.write("dir/b.txt", "b staged\n");
    fx.git(&["add", "dir/b.txt"]);
    fx.write("dir/b.txt", "b staged then changed\n");
    fx.write("dir/c.txt", "c staged\n");
    fx.git(&["add", "dir/c.txt"]);
    fs::remove_file(fx.path().join("gone.txt")).unwrap();
    fx.git(&["rm", "-q", "staged-gone.txt"]);
    fx.write("with space ü.txt", "unicode changed\n");
    fx.write("new/deep/file.txt", "new\n");
    fx.write("new/other.txt", "new\n");
    fx.write("debug.log", "ignored\n");
    fx.write("build/out.bin", "ignored\n");
    fs::create_dir_all(fx.path().join("empty/dir")).unwrap();
    assert!(status_matches_git(
        &fx,
        "modifications, deletions and untracked files"
    ));

    // Same size and written right after the commit: only the content tells it changed.
    fx.commit("everything");
    fx.write("dir/d.txt", "D\n");
    assert!(status_matches_git(&fx, "a racy same-size edit"));

    // Another repository inside the working tree is listed as a directory.
    let nested = Fixture::new("status_nested");
    nested.write("x.txt", "x\n");
    nested.commit("nested");
    fs::rename(nested.path(), fx.path().join("nested")).unwrap();
    assert!(status_matches_git(&fx, "an untracked nested repository"));
    fs::remove_dir_all(fx.path().join("nested")).unwrap();

    // A tracked file where a repository now stands is a type change, ` T f`, with nothing
    // untracked (a clone made where a file was: Windows verification of the 0.33 plan, phase
    // 8); where a plain folder stands, the file is deleted and the folder untracked.
    fx.write("f", "a file\n");
    fx.write("g", "a file\n");
    fx.commit("files that become folders");
    let clone = Fixture::new("status_clone_at_file");
    clone.write("x.txt", "x\n");
    clone.commit("cloned");
    fs::remove_file(fx.path().join("f")).unwrap();
    fs::rename(clone.path(), fx.path().join("f")).unwrap();
    fs::remove_file(fx.path().join("g")).unwrap();
    fx.write("g/inside.txt", "inside\n");
    assert!(status_matches_git(
        &fx,
        "a repository and a folder where files were"
    ));
    let empty = Fixture::new("status_empty_at_file");
    fs::remove_dir_all(fx.path().join("f")).unwrap();
    fs::rename(empty.path(), fx.path().join("f")).unwrap();
    assert!(status_matches_git(
        &fx,
        "a repository with no commit where a file was"
    ));
    // An ignored repository there is a type change too: git's `check_removed` looks at no
    // ignore rule (counter-review of phase 8).
    fs::remove_dir_all(fx.path().join("f")).unwrap();
    let ignored = Fixture::new("status_ignored_clone_at_file");
    ignored.write("x.txt", "x\n");
    ignored.commit("cloned");
    fs::rename(ignored.path(), fx.path().join("f")).unwrap();
    fx.write(".git/info/exclude", "f/\n");
    assert!(status_matches_git(
        &fx,
        "an ignored repository where a file was"
    ));
    fx.write(".git/info/exclude", "");
    // A staged deletion (`git rm f`): the index no longer has `f`, so git lists `?? f/`.
    fx.git(&["rm", "-q", "--cached", "f"]);
    assert!(status_matches_git(
        &fx,
        "a repository where a file deleted from the index was"
    ));
    fx.git(&["reset", "-q", "--", "f"]);
    // The repository named in other letters (`F` where the index has `f`): on a file system
    // that ignores case, git's `check_removed` finds it; on Linux it is another name.
    fs::rename(fx.path().join("f"), fx.path().join("F")).unwrap();
    assert!(status_matches_git(
        &fx,
        "a repository named in other letters where a file was"
    ));
    fs::rename(fx.path().join("F"), fx.path().join("f")).unwrap();
    // Under a symbolic link a file is removed for git (`has_symlink_leading_path`), whatever
    // the link leads to: a repository there is no type change (second counter-review of
    // phase 8).
    #[cfg(unix)]
    {
        fx.write("lnk/f", "a file\n");
        fx.write("lnk/g", "a file\n");
        // Only the folder: `f` is still the repository (`add -A` would embed it).
        fx.git(&["add", "lnk"]);
        fx.git(&["commit", "-q", "-m", "a folder that becomes a link"]);
        let elsewhere = Fixture::new("status_link_target");
        fs::rename(fx.path().join("f"), elsewhere.path().join("f")).unwrap();
        fs::remove_dir_all(fx.path().join("lnk")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), fx.path().join("lnk")).unwrap();
        assert!(status_matches_git(
            &fx,
            "a link to a folder holding a repository where a folder was"
        ));
        fs::remove_file(fx.path().join("lnk")).unwrap();
        fs::rename(elsewhere.path().join("f"), fx.path().join("f")).unwrap();
        fx.git(&["rm", "-q", "-r", "--cached", "lnk"]);
        fx.git(&["commit", "-q", "-m", "no more link folder"]);
    }
    fs::remove_dir_all(fx.path().join("f")).unwrap();
    fs::remove_dir_all(fx.path().join("g")).unwrap();
    fx.git(&["checkout", "--", "f", "g"]);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fx.commit("before modes");
        fs::set_permissions(fx.path().join("a.txt"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::remove_file(fx.path().join("dir/c.txt")).unwrap();
        std::os::unix::fs::symlink("a.txt", fx.path().join("dir/c.txt")).unwrap();
        assert!(status_matches_git(
            &fx,
            "a mode change and a file turned into a symlink"
        ));
        fx.git(&["add", "-A"]);
        assert!(status_matches_git(&fx, "staged mode and type changes"));
    }

    // A rename git would pair up is left to git, and so is an intent-to-add entry.
    fx.commit("before rename");
    fx.git(&["mv", "dir/d.txt", "dir/renamed.txt"]);
    assert!(!status_matches_git(&fx, "a staged rename"));
    fx.commit("renamed");
    fx.write("intent.txt", "intent\n");
    fx.git(&["add", "-N", "intent.txt"]);
    assert!(!status_matches_git(&fx, "an intent-to-add entry"));
}

/// A sparse checkout's `skip-worktree` entries are read in process, as git reads them: not
/// compared with the disk. The one exception goes to git: a `skip-worktree` file of a sparse
/// checkout found on disk, whose bit git clears before comparing it. With a sparse index the
/// folders left out are expanded in memory first, as git expands them.
fn sparse_checkout_status(sparse_index: bool) {
    let fx = Fixture::new(if sparse_index {
        "status_sparse_index"
    } else {
        "status_sparse"
    });
    fx.write("root.txt", "root\n");
    fx.write("in/a.txt", "a\n");
    fx.write("in/sub/b.txt", "b\n");
    fx.write("out/c.txt", "c\n");
    fx.write("out/deep/d.txt", "d\n");
    fx.write("other/e.txt", "e\n");
    fx.commit("base");
    fx.git(&["sparse-checkout", "set", "--cone", "in"]);
    if sparse_index {
        fx.git(&["sparse-checkout", "init", "--cone", "--sparse-index"]);
        let entries = fx.git(&["ls-files", "--sparse"]);
        assert!(
            entries.lines().any(|l| l == "out/"),
            "a sparse index: {entries}"
        );
    }
    assert!(!fx.path().join("out").exists(), "out is left out");
    assert!(status_matches_git(&fx, "a clean sparse checkout"));

    fx.write("in/a.txt", "a changed\n");
    fx.write("in/sub/b.txt", "b staged\n");
    fx.git(&["add", "in/sub/b.txt"]);
    fx.write("in/new.txt", "new\n");
    fx.write("root.txt", "root changed\n");
    assert!(status_matches_git(&fx, "edits inside the cone"));

    // A file of a folder left out, written by hand: git clears its bit and compares it, on
    // every read (it doesn't write the index for that), so the status goes to git while the
    // file is there, changed or not.
    fx.write("out/c.txt", "c written again, different\n");
    assert!(!status_matches_git(&fx, "a skip-worktree file on disk"));
    assert!(!status_matches_git(&fx, "the same file, read again"));
    fs::remove_file(fx.path().join("out/c.txt")).unwrap();
    fx.write("out/deep/d.txt", "d\n");
    assert!(!status_matches_git(
        &fx,
        "a skip-worktree file with its content"
    ));
    fs::remove_dir_all(fx.path().join("out")).unwrap();
    assert!(status_matches_git(&fx, "the folder left out removed again"));

    // An untracked file in a folder left out is listed, by git and in process alike.
    fx.write("other/new.txt", "untracked\n");
    assert!(status_matches_git(
        &fx,
        "an untracked file in a folder left out"
    ));

    // Files outside the patterns that the user says to expect keep their bit in git.
    fx.git(&["config", "sparse.expectFilesOutsideOfPatterns", "true"]);
    fx.write("other/e.txt", "e on disk, different\n");
    assert!(status_matches_git(
        &fx,
        "sparse.expectFilesOutsideOfPatterns=true"
    ));
    fx.git(&["config", "--unset", "sparse.expectFilesOutsideOfPatterns"]);
    fs::remove_file(fx.path().join("other/e.txt")).unwrap();

    // Patterns that are not cone mode.
    fx.git(&[
        "sparse-checkout",
        "set",
        "--no-cone",
        "/in/a.txt",
        "/root.txt",
    ]);
    assert!(status_matches_git(
        &fx,
        "a sparse checkout that is not cone mode"
    ));
}

#[test]
fn sparse_checkout_status_matches_git() {
    sparse_checkout_status(false);
}

#[test]
fn sparse_index_status_matches_git() {
    sparse_checkout_status(true);
}

/// `skip-worktree` and `assume-unchanged` set by hand, with no sparse checkout: git doesn't
/// compare those files, edited or deleted, and neither does the in-process read.
#[test]
fn skip_worktree_and_assume_unchanged_status_matches_git() {
    let fx = Fixture::new("status_skip_worktree");
    fx.write("skipped.txt", "s\n");
    fx.write("assumed.txt", "a\n");
    fx.write("normal.txt", "n\n");
    fx.commit("base");
    fx.git(&["update-index", "--skip-worktree", "skipped.txt"]);
    fx.git(&["update-index", "--assume-unchanged", "assumed.txt"]);
    fx.write("skipped.txt", "s edited\n");
    fx.write("assumed.txt", "a edited\n");
    fx.write("normal.txt", "n edited\n");
    assert!(status_matches_git(
        &fx,
        "edited skip-worktree and assume-unchanged files"
    ));
    fs::remove_file(fx.path().join("skipped.txt")).unwrap();
    fs::remove_file(fx.path().join("assumed.txt")).unwrap();
    assert!(status_matches_git(
        &fx,
        "deleted skip-worktree and assume-unchanged files"
    ));
}

#[test]
fn repo_refresh__untracked_files_walked_on_several_threads_are_the_ones_git_lists() {
    // The walk for untracked files hands tracked folders of 64 files or more to other threads
    // (`git::untracked_walk`): what it lists must not depend on where a walk started.
    let fx = Fixture::new("untracked_threads");
    for top in 0..24 {
        for sub in 0..3 {
            // 75 tracked files a folder: enough to be handed to another thread.
            for file in 0..25 {
                fx.write(&format!("f{top}/s{sub}/t{file}.txt"), "t\n");
            }
        }
    }
    fx.write("deep/a/b/c/d/e/tracked.txt", "t\n");
    fx.write("f1/.gitignore", "*.log\n!keep.log\n");
    fx.write(".gitignore", "/f3/s1/build/\nf4/s2/\n*.tmp\n");
    fx.write("emptied/gone.txt", "t\n");
    fx.commit("base");
    fs::write(fx.path().join(".git/info/exclude"), "excluded-*\n").expect("info/exclude");
    fs::remove_file(fx.path().join("emptied/gone.txt")).expect("remove");
    fs::remove_file(fx.path().join("f6/s0/t1.txt")).expect("remove");
    for top in (0..24).step_by(3) {
        fx.write(&format!("f{top}/s{}/new-{top}.txt", top % 3), "n\n");
        fx.write(&format!("f{top}/s2/fresh/a/b/new.txt"), "n\n");
    }
    fx.write("f1/s0/drop.log", "ignored\n");
    fx.write("f1/s0/keep.log", "kept\n");
    fx.write("f1/s1/x/drop.log", "ignored\n");
    fx.write("f3/s1/build/out.o", "ignored folder\n");
    fx.write("f4/s2/untracked-in-ignored.txt", "ignored by its folder\n");
    fx.write("f5/s1/scratch.tmp", "ignored\n");
    fx.write("f7/s0/excluded-by-info.txt", "ignored\n");
    fx.write("deep/a/b/c/d/e/new.txt", "n\n");
    fx.write("deep/a/b/c/untracked/only.txt", "n\n");
    fx.write("top-level.txt", "n\n");
    fx.write("f2/s1/t0.txt", "changed\n");
    fs::create_dir_all(fx.path().join("f8/s1/empty/inner")).expect("empty folders");
    fx.git(&["init", "-q", "f9/s0/nested"]);
    fx.write("f9/s0/nested/inside.txt", "n\n");
    for read in 0..8 {
        assert!(
            status_matches_git(&fx, &format!("read {read} of a wide tree")),
            "the status must be read in process"
        );
    }
}

#[test]
fn status_follows_show_untracked_files_in_process_and_with_git() {
    // In process gix hid the untracked files under `status.showUntrackedFiles=no` while
    // `git status --untracked-files=all` listed them (docs/reviews/CODE_REVIEW_2026-11.md, 4.7).
    let fx = Fixture::new("show_untracked");
    fx.write("tracked.txt", "t\n");
    fx.write("f", "a file\n");
    fx.commit("base");
    fx.write("tracked.txt", "changed\n");
    fx.write("deep/new.txt", "n\n");
    // A clone where a file was: ` T f` whether the untracked files are listed or not (the
    // in-process read looks at the deleted files when it has no walk to name the repositories).
    let clone = Fixture::new("show_untracked_clone");
    clone.write("x.txt", "x\n");
    clone.commit("cloned");
    fs::remove_file(fx.path().join("f")).unwrap();
    fs::rename(clone.path(), fx.path().join("f")).unwrap();
    // `false` is git's from 2.45 on; an older git refuses the value, and its status with it.
    let takes_false = ctrlgit_core::ops::git_version(fx.root())
        .is_some_and(|(major, minor, _)| (major, minor) >= (2, 45));
    for (value, listed) in [
        ("no", false),
        ("normal", true),
        ("all", true),
        ("false", false),
    ] {
        if value == "false" && !takes_false {
            eprintln!("skipped `false`: this git takes it from 2.45");
            continue;
        }
        fx.git(&["config", "status.showUntrackedFiles", value]);
        let git = ctrlgit_core::repo::working_status_with_git(fx.root()).expect("git status");
        assert_eq!(git.contains("?? deep/new.txt"), listed, "{value}: {git:?}");
        assert!(git.contains(" M tracked.txt"), "{value}: {git:?}");
        assert!(git.contains(" T f\0"), "{value}: {git:?}");
        let ours = inproc::status_porcelain(fx.root()).expect("in process");
        assert_eq!(ours, git, "{value}: in process (left) vs git (right)");
    }
}

#[test]
fn conflicted_status_matches_git() {
    let fx = Fixture::new("status_conflicts");
    fx.write("both.txt", "base\n");
    fx.write("deleted-by-them.txt", "base\n");
    fx.write("deleted-by-us.txt", "base\n");
    fx.write("clean.txt", "base\n");
    fx.commit("base");
    fx.git(&["checkout", "-q", "-b", "theirs"]);
    fx.write("both.txt", "theirs\n");
    fx.write("added.txt", "theirs\n");
    fx.write("deleted-by-us.txt", "theirs\n");
    fs::remove_file(fx.path().join("deleted-by-them.txt")).unwrap();
    fx.write("clean.txt", "merged cleanly\n");
    fx.commit("theirs");
    fx.git(&["checkout", "-q", "main"]);
    fx.write("both.txt", "ours\n");
    fx.write("added.txt", "ours\n");
    fx.write("deleted-by-them.txt", "ours\n");
    fs::remove_file(fx.path().join("deleted-by-us.txt")).unwrap();
    fx.commit("ours");
    let merge = common::git()
        .args(["merge", "-q", "theirs"])
        .current_dir(fx.path())
        .output()
        .expect("run git merge");
    assert!(!merge.status.success(), "the merge conflicts");
    fx.write("untracked.txt", "u\n");
    assert!(status_matches_git(&fx, "a conflicted merge"));
    fx.git(&["add", "both.txt"]);
    assert!(status_matches_git(&fx, "a partly resolved merge"));
}

#[test]
fn submodule_status_matches_git() {
    let sub = Fixture::new("status_sub_origin");
    sub.write("s.txt", "one\n");
    sub.commit("one");
    sub.write("s.txt", "two\n");
    sub.commit("two");
    let fx = Fixture::new("status_super");
    fx.write("top.txt", "top\n");
    fx.commit("top");
    fx.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        sub.root(),
        "sub",
    ]);
    fx.commit("add submodule");
    assert!(status_matches_git(&fx, "a clean submodule"));
    // Dirty files inside the submodule are ignored, like `--ignore-submodules=dirty`.
    fs::write(fx.path().join("sub/s.txt"), "dirty\n").unwrap();
    fs::write(fx.path().join("sub/new.txt"), "new\n").unwrap();
    assert!(status_matches_git(&fx, "a dirty submodule"));
    let sub_dir = fx.path().join("sub");
    let run = |args: &[&str]| {
        let ok = common::git()
            .args(args)
            .current_dir(&sub_dir)
            .status()
            .expect("run git");
        assert!(ok.success(), "git {args:?} in the submodule");
    };
    run(&["checkout", "-q", "--", "."]);
    run(&["clean", "-q", "-fd"]);
    run(&["checkout", "-q", "HEAD~1"]);
    assert!(status_matches_git(&fx, "a submodule at another commit"));
    fx.git(&["add", "sub"]);
    assert!(status_matches_git(&fx, "a staged submodule bump"));
}

/// Folders the user cannot read, among untracked files at several depths and in folders big
/// enough to be walked on several threads: git passes over them with a warning and lists the
/// rest, and so does the status in process (gitoxide 0.90 failed the walk, and the status went
/// to git).
#[cfg(unix)]
#[test]
fn repo_refresh__an_unreadable_folder_lists_what_git_lists() {
    use std::os::unix::fs::PermissionsExt;
    let fx = Fixture::new("unreadable_folders");
    for d in 0..16 {
        for f in 0..80 {
            fx.write(&format!("d{d}/f{f}.txt"), "x\n");
        }
    }
    fx.commit("one");
    let locked = ["d7/locked", "top", "d3/new/locked"];
    for dir in locked {
        fx.write(&format!("{dir}/inner/hidden.txt"), "y\n");
        let parent = Path::new(dir)
            .parent()
            .map(|p| p.to_string_lossy().to_string());
        let seen = match parent.as_deref() {
            Some("") | None => "seen.txt".to_string(),
            Some(parent) => format!("{parent}/seen.txt"),
        };
        fx.write(&seen, "z\n");
    }
    fx.write("d2/f1.txt", "changed\n");
    for dir in locked {
        fs::set_permissions(fx.path().join(dir), fs::Permissions::from_mode(0o000)).unwrap();
    }
    let readable = fs::read_dir(fx.path().join("top")).is_ok();
    let git = git_exec(fx.root(), ctrlgit_core::git::parse::STATUS_ARGS);
    let ours = inproc::status_porcelain(fx.root());
    for dir in locked {
        fs::set_permissions(fx.path().join(dir), fs::Permissions::from_mode(0o755)).unwrap();
    }
    if readable {
        // Run as root: every folder can be read.
        return;
    }
    let git = git.expect("git status passes over them");
    assert!(git.contains("?? d7/seen.txt\0"), "{git:?}");
    assert!(!git.contains("hidden"), "{git:?}");
    assert_eq!(
        ours.expect("read in process"),
        git,
        "in process (left) vs git (right)"
    );
    // A folder of tracked files that cannot be looked into: its files can't be compared, and
    // the status is git's.
    fs::set_permissions(fx.path().join("d5"), fs::Permissions::from_mode(0o000)).unwrap();
    let ours = inproc::status_porcelain(fx.root());
    fs::set_permissions(fx.path().join("d5"), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(
        ours.is_err(),
        "the tracked files of d5 are git's to read: {ours:?}"
    );
}

/// A submodule whose folder is replaced by a file: git lists it as a type change alone (gitoxide
/// 0.90 also listed the file as untracked).
#[test]
fn repo_refresh__a_submodule_replaced_by_a_file_reads_as_git_reads_it() {
    let sub = Fixture::new("replaced_sub_origin");
    sub.write("s.txt", "one\n");
    sub.commit("one");
    let fx = Fixture::new("replaced_sub");
    fx.write("top.txt", "top\n");
    fx.commit("top");
    fx.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        sub.root(),
        "sub",
    ]);
    fx.commit("add submodule");
    fs::remove_dir_all(fx.path().join("sub")).unwrap();
    fx.write("sub", "a file now\n");
    assert!(status_matches_git(&fx, "a submodule replaced by a file"));
}

/// An executable file replaced by a symbolic link: git lists a type change, ` T` (gitoxide 0.90
/// said ` M`).
#[cfg(unix)]
#[test]
fn repo_refresh__an_executable_replaced_by_a_symbolic_link_reads_as_git_reads_it() {
    use std::os::unix::fs::PermissionsExt;
    let fx = Fixture::new("replaced_executable");
    fx.write("a.txt", "a\n");
    fx.write("run.sh", "#!/bin/sh\n");
    fs::set_permissions(fx.path().join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    fx.commit("one");
    fs::remove_file(fx.path().join("run.sh")).unwrap();
    std::os::unix::fs::symlink("a.txt", fx.path().join("run.sh")).unwrap();
    assert!(status_matches_git(
        &fx,
        "an executable replaced by a symbolic link"
    ));
    fx.git(&["add", "-A"]);
    assert!(status_matches_git(&fx, "the type change staged"));
}

/// The repository `sub` of `fx` with a history to be measured against: `base`, then `ahead` (two
/// commits after it), `side` (one after it) and `merged` (both). Their ids, in that order.
fn a_history_in(fx: &Fixture, sub: &str) -> [String; 4] {
    let dir = fx.path().join(sub);
    fs::create_dir_all(&dir).unwrap();
    git_in(&dir, &["init", "-q", "-b", "main"]);
    let commit = |message: &str| {
        git_in(&dir, &["commit", "-q", "--allow-empty", "-m", message]);
        git_in(&dir, &["rev-parse", "HEAD"])
    };
    let base = commit("base");
    commit("one");
    let ahead = commit("two");
    git_in(&dir, &["checkout", "-q", "-b", "side", &base]);
    let side = commit("side");
    git_in(&dir, &["merge", "-q", "--no-ff", "-m", "merged", &ahead]);
    let merged = git_in(&dir, &["rev-parse", "HEAD"]);
    git_in(&dir, &["checkout", "-q", "main"]);
    [base, ahead, side, merged]
}

fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = common::git()
        .args([
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "maintenance.auto=false",
            "-c",
            "protocol.file.allow=always",
        ])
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

/// Every gitlink is compared with the HEAD of its repository as git compares it, however HEAD
/// names its commit; what gitoxide does not read goes to git.
#[test]
fn submodule_status__each_gitlink_is_listed_as_git_status_lists_it() {
    let fx = Fixture::new("status_gitlinks");
    fx.write("top.txt", "top\n");
    let mut gitmodules = String::new();
    let deep = format!("deep/{0}/{0}/{0}/sub", "a-rather-long-folder-name");
    let names = [
        "same", "moved", "detached", "packed", "unborn", "gone", "no-git", "broken", "tagged",
        "linked", &deep,
    ];
    for name in names {
        let [base, ahead, side, _] = a_history_in(&fx, name);
        let dir = fx.path().join(name);
        let recorded = match name {
            "same" => &ahead,
            _ => &base,
        };
        fx.git(&[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{recorded},{name}"),
        ]);
        // Half are declared, half are repositories added without a `.gitmodules`.
        if gitmodules.len().is_multiple_of(2) {
            gitmodules.push_str(&format!(
                "[submodule \"{name}\"]\n\tpath = {name}\n\turl = x\n"
            ));
        }
        let git_dir = dir.join(".git");
        match name {
            "detached" => drop(git_in(&dir, &["checkout", "-q", "--detach", &side])),
            "packed" => drop(git_in(&dir, &["pack-refs", "--all"])),
            "unborn" => drop(git_in(&dir, &["checkout", "-q", "--orphan", "none"])),
            "gone" => fs::remove_dir_all(&dir).unwrap(),
            "no-git" => fs::remove_dir_all(&git_dir).unwrap(),
            "broken" => fs::remove_file(git_dir.join("HEAD")).unwrap(),
            // HEAD may name a ref that is no branch.
            "tagged" => {
                git_in(&dir, &["tag", "here", &side]);
                fs::write(git_dir.join("HEAD"), "ref: refs/tags/here\n").unwrap();
            }
            // Its Git folder elsewhere, as a submodule's is, named by a relative path.
            "linked" => {
                let modules = fx.path().join(".git/modules");
                fs::create_dir_all(&modules).unwrap();
                fs::rename(&git_dir, modules.join("linked")).unwrap();
                fs::write(&git_dir, "gitdir: ../.git/modules/linked\n").unwrap();
            }
            _ => {}
        }
    }
    fx.write(".gitmodules", gitmodules);
    fx.git(&["add", "top.txt", ".gitmodules"]);
    assert!(status_matches_git(&fx, "gitlinks before the first commit"));
    fx.git(&["commit", "-qm", "gitlinks"]);
    assert!(status_matches_git(&fx, "gitlinks in every state"));
    let listed = git_exec(fx.root(), ctrlgit_core::git::parse::STATUS_ARGS).unwrap();
    for moved in ["moved", "detached", "packed", "tagged", "linked", &deep] {
        assert!(
            listed.contains(&format!(" M {moved}\0")),
            "{moved}: {listed:?}"
        );
    }
    // What git reads in another way than the files say at a first look: the same list, or git's.
    let moved = fx.path().join("moved/.git");
    let (head, main) = (moved.join("HEAD"), moved.join("refs/heads/main"));
    let config = moved.join("config");
    let side = git_in(&fx.path().join("moved"), &["rev-parse", "side"]);
    let odd = |name: &str| {
        let text = if name.contains('/') {
            format!("ref: refs/heads/{name}\n")
        } else {
            format!("ref: refs/heads/{name}")
        };
        (head.clone(), text)
    };
    for (what, (file, text)) in [
        (
            "its branch a symbolic ref",
            (main.clone(), "ref: refs/heads/side\n".to_string()),
        ),
        (
            "its branch a symbolic ref to nothing",
            (main.clone(), "ref: refs/heads/none\n".to_string()),
        ),
        (
            "a null HEAD",
            (head.clone(), format!("{}\n", "0".repeat(40))),
        ),
        (
            "a null branch",
            (main.clone(), format!("{}\n", "0".repeat(40))),
        ),
        (
            "a branch after a space",
            (main.clone(), format!(" {side}\n")),
        ),
        (
            "a branch after a line break",
            (main.clone(), format!("\n{side}\n")),
        ),
        (
            "words after the id",
            (main.clone(), format!("{side} words\n")),
        ),
        ("a name with a space", odd("a b")),
        ("a name ending in .lock", odd("a.lock")),
        ("a name with two slashes", odd("/main")),
        ("a name with a dot", odd("./main")),
        ("a name with two dots", odd("../heads/side")),
        (
            "a form feed after the id",
            (main.clone(), format!("{side}\u{c}\n")),
        ),
        (
            "a form feed after the branch",
            (head.clone(), "ref: refs/heads/side\u{c}\n".to_string()),
        ),
        (
            "letters after the id in HEAD",
            (head.clone(), format!("{side}abc\n")),
        ),
        (
            "a second line in HEAD",
            (head.clone(), format!("{side}\nmore\n")),
        ),
        (
            "a format version without a value",
            (
                config.clone(),
                "[core]\n\trepositoryformatversion\n".to_string(),
            ),
        ),
        (
            "a core.bare that is no boolean",
            (config.clone(), "[core]\n\tbare = perhaps\n".to_string()),
        ),
        (
            "a preciousObjects that is no boolean",
            (
                config.clone(),
                "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tpreciousObjects = maybe\n"
                    .to_string(),
            ),
        ),
        (
            "a worktreeConfig that is no boolean",
            (
                config.clone(),
                "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tworktreeConfig = maybe\n"
                    .to_string(),
            ),
        ),
        (
            "a partialClone without a value",
            (
                config.clone(),
                "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tpartialClone\n".to_string(),
            ),
        ),
        (
            "a format git does not know",
            (
                config.clone(),
                "[core]\n\trepositoryformatversion = 5\n".to_string(),
            ),
        ),
        (
            "an extension git does not know",
            (
                config.clone(),
                "[core]\n\trepositoryformatversion = 1\n[extensions]\n\tunheardof = 1\n"
                    .to_string(),
            ),
        ),
    ] {
        for name in ["a b", "a.lock"] {
            fs::write(moved.join("refs/heads").join(name), format!("{side}\n")).unwrap();
        }
        let before = fs::read(&file).unwrap();
        fs::write(&file, text).unwrap();
        if git_exec(fx.root(), ctrlgit_core::git::parse::STATUS_ARGS).is_err() {
            assert!(
                ctrlgit_core::git::inproc::status_porcelain(fx.root()).is_err(),
                "{what}: git refuses"
            );
        } else {
            status_matches_git(&fx, what);
        }
        fs::write(&file, before).unwrap();
    }
    // A symbolic ref as git once wrote them, a link.
    #[cfg(unix)]
    {
        let before = fs::read(&main).unwrap();
        fs::remove_file(&main).unwrap();
        std::os::unix::fs::symlink("refs/heads/side", &main).unwrap();
        status_matches_git(&fx, "its branch a link to another");
        fs::remove_file(&main).unwrap();
        fs::write(&main, before).unwrap();
    }
    // The same branch, its target packed.
    let moved_dir = fx.path().join("moved");
    git_in(
        &moved_dir,
        &["symbolic-ref", "refs/heads/main", "refs/heads/side"],
    );
    git_in(&moved_dir, &["pack-refs", "--all"]);
    status_matches_git(&fx, "its branch a symbolic ref to a packed one");
    let listed = ctrlgit_core::repo::working_status(fx.root()).unwrap();
    assert!(listed.contains(" M moved\0"), "{listed:?}");
    // A configuration git cannot parse stops git; nothing is made up for it.
    let before = fs::read(&config).unwrap();
    fs::write(&config, "[core\n").unwrap();
    assert!(
        ctrlgit_core::git::inproc::status_porcelain(fx.root()).is_err(),
        "a configuration git cannot parse"
    );
    fs::write(&config, before).unwrap();
    // A repository in a format gitoxide does not read: git answers.
    let reftable = fx.path().join("reftable");
    fs::create_dir_all(&reftable).unwrap();
    git_in(&reftable, &["init", "-q", "--ref-format=reftable"]);
    git_in(&reftable, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let recorded = git_in(&reftable, &["rev-parse", "HEAD"]);
    fx.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{recorded},reftable"),
    ]);
    assert!(!status_matches_git(&fx, "a reftable submodule"));
}

/// Where a submodule is and how far from the commit recorded, against the two git commands it
/// stands for; what it leaves to git is refused.
#[test]
fn submodule_status__the_position_of_a_submodule_matches_git() {
    use ctrlgit_core::git::inproc_state::submodule_position;
    let fx = Fixture::new("submodule_position");
    let [base, ahead, side, merged] = a_history_in(&fx, "sub");
    let dir = fx.path().join("sub");
    let compare = |recorded: &str, what: &str| {
        let ours =
            submodule_position(&dir, Some(recorded)).unwrap_or_else(|e| panic!("{what}: {e}"));
        let head = git_in(&dir, &["rev-parse", "--verify", "HEAD"]);
        assert_eq!(ours.head.as_deref(), Some(head.as_str()), "{what}");
        let range = format!("{recorded}...{head}");
        let counted = git_exec(
            text_of(&dir),
            &["rev-list", "--left-right", "--count", &range, "--"],
        );
        assert_eq!(ours.recorded_missing, counted.is_err(), "{what}");
        let counted = counted.ok().map(|counts| {
            let mut counts = counts.split_whitespace().map(|n| n.parse::<i32>().unwrap());
            let behind = counts.next().unwrap();
            (counts.next().unwrap(), behind)
        });
        assert_eq!(ours.ahead_behind, counted, "{what}");
        counted
    };
    assert_eq!(compare(&ahead, "where it is recorded"), Some((0, 0)));
    assert_eq!(compare(&base, "ahead"), Some((2, 0)));
    assert_eq!(compare(&merged, "behind"), Some((0, 2)));
    assert_eq!(compare(&side, "apart"), Some((2, 1)));
    assert_eq!(compare(&"1".repeat(40), "a commit not fetched"), None);
    git_in(&dir, &["checkout", "-q", "--detach", &side]);
    assert_eq!(compare(&ahead, "detached"), Some((1, 2)));
    git_in(&dir, &["checkout", "-q", "main"]);
    git_in(&dir, &["pack-refs", "--all"]);
    git_in(&dir, &["gc", "-q"]);
    assert_eq!(compare(&side, "packed"), Some((2, 1)));
    assert_eq!(
        submodule_position(&dir, None).unwrap().head,
        Some(ahead.clone())
    );
    git_in(&dir, &["checkout", "-q", "--orphan", "none"]);
    assert_eq!(
        submodule_position(&dir, Some(&base)).unwrap(),
        Default::default()
    );
    git_in(&dir, &["checkout", "-q", "main"]);

    // Left to git.
    let refused = |what: &str| {
        assert!(submodule_position(&dir, Some(&side)).is_err(), "{what}");
    };
    git_in(&dir, &["replace", "--graft", &ahead]);
    refused("a replaced commit");
    git_in(&dir, &["replace", "-d", &ahead]);
    fs::create_dir_all(dir.join(".git/info")).unwrap();
    fs::write(dir.join(".git/info/grafts"), format!("{ahead}\n")).unwrap();
    refused("a graft");
    fs::remove_file(dir.join(".git/info/grafts")).unwrap();
    fs::write(dir.join(".git/shallow"), format!("{base}\n")).unwrap();
    refused("a shallow history");
    fs::remove_file(dir.join(".git/shallow")).unwrap();
    git_in(&dir, &["config", "remote.origin.promisor", "true"]);
    assert_eq!(
        compare(&side, "a partial clone that has both commits"),
        Some((2, 1))
    );
    let missing = "1".repeat(40);
    assert!(
        submodule_position(&dir, Some(&missing)).is_err(),
        "a commit git may fetch"
    );
    git_in(&dir, &["config", "--unset", "remote.origin.promisor"]);
    fs::write(
        dir.join(".git/partial"),
        "[remote \"origin\"]\n\tpromisor = true\n",
    )
    .unwrap();
    git_in(&dir, &["config", "include.path", "partial"]);
    assert!(
        submodule_position(&dir, Some(&missing)).is_err(),
        "a partial clone said by an included file"
    );
    git_in(&dir, &["config", "--unset", "include.path"]);
    fs::rename(dir.join(".git/HEAD"), dir.join(".git/HEAD-")).unwrap();
    refused("a Git folder git does not take");
    let reftable = fx.path().join("reftable");
    fs::create_dir_all(&reftable).unwrap();
    git_in(&reftable, &["init", "-q", "--ref-format=reftable"]);
    assert!(submodule_position(&reftable, None).is_err(), "reftable");
}

fn text_of(path: &Path) -> &str {
    path.to_str().expect("UTF-8 path")
}

/// Compares every working-tree diff the UI can ask for (staged, unstaged, against HEAD,
/// untracked) on every path `git status` lists. Returns how many ran in process.
fn worktree_diffs_match_git(fx: &Fixture, what: &str) -> usize {
    use ctrlgit_core::git::inproc::WorktreeDiff;
    let status = git_exec(fx.root(), ctrlgit_core::git::parse::STATUS_ARGS).expect("git status");
    let working = ctrlgit_core::git::parse::parse_status(&status);
    let mut cases = Vec::new();
    for file in &working.staged {
        cases.push((
            DiffSource::Staged,
            WorktreeDiff::Staged,
            file.path.clone(),
            file.status.clone(),
        ));
        cases.push((
            DiffSource::Worktree,
            WorktreeDiff::Head,
            file.path.clone(),
            file.status.clone(),
        ));
    }
    for file in &working.unstaged {
        let which = if file.status == "?" {
            WorktreeDiff::Untracked
        } else {
            WorktreeDiff::Unstaged
        };
        cases.push((
            DiffSource::Unstaged,
            which,
            file.path.clone(),
            file.status.clone(),
        ));
        if file.status != "?" {
            cases.push((
                DiffSource::Worktree,
                WorktreeDiff::Head,
                file.path.clone(),
                file.status.clone(),
            ));
        }
    }
    let mut in_process = 0;
    for (source, which, path, status) in cases {
        let git = get_file_diff_cli(fx.root(), &source, &path, &status).expect("git diff");
        match inproc::worktree_file_diff(fx.root(), which, &path) {
            Ok(ours) => {
                let (ours, git) = (observable(&ours), observable(&git));
                assert!(
                    ours == git,
                    "{what}: {which:?} diff of {path}\n{}",
                    first_difference(&ours, &git)
                );
                in_process += 1;
            }
            Err(e) => eprintln!("{what}: {which:?} diff of {path} fell back to git: {e}"),
        }
    }
    in_process
}

#[test]
fn worktree_diffs_match_git_test() {
    let fx = Fixture::new("worktree_diffs");
    let lines = |n: usize, tag: &str| {
        (1..=n)
            .map(|i| format!("line {i} {tag}\n"))
            .collect::<String>()
    };
    fx.write("text.txt", lines(40, "base"));
    fx.write("staged.txt", lines(30, "base"));
    fx.write("both.txt", lines(30, "base"));
    fx.write("deleted.txt", "bye\n");
    fx.write("staged-deleted.txt", "bye\n");
    fx.write("no-newline.txt", "a\nb");
    fx.write("crlf.txt", "one\r\ntwo\r\n");
    fx.write("image.bin", [0u8, 1, 2, 3, 0, 255]);
    fx.write("empty.txt", "");
    fx.commit("base");

    let mut edited = lines(40, "base");
    edited = edited
        .replace("line 7 base", "line 7 edited")
        .replace("line 33 base\n", "");
    fx.write("text.txt", edited);
    fx.write("staged.txt", lines(30, "staged"));
    fx.git(&["add", "staged.txt"]);
    fx.write("both.txt", lines(30, "staged"));
    fx.git(&["add", "both.txt"]);
    fx.write("both.txt", lines(31, "staged then edited"));
    fs::remove_file(fx.path().join("deleted.txt")).unwrap();
    fx.git(&["rm", "-q", "staged-deleted.txt"]);
    fx.write("no-newline.txt", "a\nB");
    fx.write("crlf.txt", "one\r\nTWO\r\n");
    fx.write("image.bin", [0u8, 1, 2, 4, 0, 255]);
    fx.write("empty.txt", "now has text\n");
    fx.write("new-staged.txt", "new\nfile\n");
    fx.git(&["add", "new-staged.txt"]);
    fx.write("untracked/note.txt", "untracked\nnote\n");
    fx.write("untracked/blob.bin", [0u8, 0, 7]);
    fx.write("untracked/empty.txt", "");
    let ran = worktree_diffs_match_git(&fx, "edits, deletions, binaries and untracked files");
    assert!(ran >= 15, "only {ran} diffs ran in process");

    // autocrlf: the working-tree file is compared as git would store it.
    fx.commit("second");
    fx.git(&["config", "core.autocrlf", "true"]);
    fx.write("crlf.txt", "one\r\nTWO\r\nthree\r\n");
    fx.write("untracked-crlf.txt", "a\r\nb\r\n");
    // The usual Windows checkout: LF in the repository, CRLF on disk.
    fx.write(
        "text.txt",
        lines(40, "base")
            .replace("line 2 base", "line 2 windows")
            .replace('\n', "\r\n"),
    );
    fx.write("staged.txt", lines(30, "staged").replace('\n', "\r\n"));
    assert!(status_matches_git(&fx, "autocrlf with CRLF on disk"));
    let ran = worktree_diffs_match_git(&fx, "autocrlf");
    assert!(ran >= 2, "the LF-in-repository diffs run in process");
    // Unchanged but touched, with CRLF in the index: git leaves it alone, so it isn't modified.
    fx.commit("autocrlf");
    fx.git(&["config", "core.autocrlf", "false"]);
    fx.write("crlf-indexed.txt", "x\r\ny\r\n");
    fx.commit("crlf in the index");
    fx.git(&["config", "core.autocrlf", "true"]);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fx.write("crlf-indexed.txt", "x\r\ny\r\n");
    status_matches_git(&fx, "a touched file with CRLF in the index");
    fx.git(&["config", "core.autocrlf", "false"]);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::os::unix::fs::symlink("text.txt", fx.path().join("link")).unwrap();
        fx.commit("third");
        fs::set_permissions(
            fx.path().join("text.txt"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        fx.write("staged.txt", "changed and\n");
        fs::set_permissions(
            fx.path().join("staged.txt"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        fs::remove_file(fx.path().join("link")).unwrap();
        std::os::unix::fs::symlink("staged.txt", fx.path().join("link")).unwrap();
        worktree_diffs_match_git(&fx, "mode changes and symlinks");
    }

    // An unborn branch: everything staged is new.
    let unborn = Fixture::new("worktree_diffs_unborn");
    unborn.write("first.txt", "first\n");
    unborn.git(&["add", "first.txt"]);
    unborn.write("first.txt", "first\nedited\n");
    // Staged and unstaged in process; the diff against HEAD, the empty tree here, goes to git.
    assert!(worktree_diffs_match_git(&unborn, "an unborn branch") >= 2);
}

fn git_at(fx: &Fixture, date: &str, args: &[&str]) {
    let out = common::git()
        .args(args)
        .current_dir(fx.path())
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `git log` with the graph's arguments against the in-process walk, for each scope.
fn logs_match_git(fx: &Fixture, max_count: usize) {
    use ctrlgit_core::git::inproc_state::{LogTip, log};
    use ctrlgit_core::git::parse::{LOG_FORMAT, parse_log};
    let stashes: Vec<String> = fx
        .git(&["stash", "list", "--format=%H"])
        .lines()
        .map(str::to_string)
        .collect();
    let count = format!("--max-count={max_count}");
    let format = format!("--format={LOG_FORMAT}");
    let mut all = vec![
        "log",
        "-z",
        &count,
        &format,
        "--branches",
        "--remotes",
        "--tags",
        "--ignore-missing",
        "HEAD",
    ];
    all.extend(stashes.iter().map(String::as_str));
    let mut all_tips = vec![
        LogTip::Prefix("refs/heads/"),
        LogTip::Prefix("refs/remotes/"),
        LogTip::Prefix("refs/tags/"),
        LogTip::Rev("HEAD"),
    ];
    all_tips.extend(stashes.iter().map(|s| LogTip::Rev(s)));
    let mut local = vec!["log", "-z", &count, &format, "--branches"];
    local.extend(stashes.iter().map(String::as_str));
    let mut local_tips = vec![LogTip::Prefix("refs/heads/")];
    local_tips.extend(stashes.iter().map(|s| LogTip::Required(s)));
    let cases: Vec<(&str, Vec<&str>, Vec<LogTip<'_>>)> = vec![
        ("all refs", all, all_tips),
        ("local branches", local, local_tips),
        (
            "HEAD",
            vec!["log", "-z", &count, &format, "HEAD"],
            vec![LogTip::Required("HEAD")],
        ),
        (
            "one ref",
            vec!["log", "-z", &count, &format, "side"],
            vec![LogTip::Required("side")],
        ),
    ];
    // Each case also with `--first-parent` (the graph's first-parent history).
    let cases = cases.into_iter().flat_map(|(what, args, tips)| {
        let mut first_parent = args.clone();
        first_parent.insert(1, "--first-parent");
        [
            (what.to_string(), args, tips.clone(), false),
            (format!("{what}, first parent"), first_parent, tips, true),
        ]
    });
    for (what, args, tips, first_parent) in cases {
        let git = parse_log(&git_exec(fx.root(), &args).unwrap_or_default());
        let ours = if first_parent {
            ctrlgit_core::git::inproc_state::LogWalk::start_with(fx.root(), &tips, true)
                .and_then(|mut walk| walk.next(fx.root(), max_count))
        } else {
            log(fx.root(), &tips, max_count)
        }
        .expect("in-process log");
        let line = |c: &ctrlgit_core::Commit| {
            format!(
                "{} {:?} {} <{}> {} {:?} {:?}",
                &c.hash[..7],
                c.parents.iter().map(|p| &p[..7]).collect::<Vec<_>>(),
                c.author,
                c.email,
                c.date,
                c.subject,
                c.description
            )
        };
        let git: Vec<String> = git.iter().map(line).collect();
        let ours: Vec<String> = ours.iter().map(line).collect();
        assert_eq!(
            ours, git,
            "{what}, {max_count} commits: in process (left) vs git (right)"
        );
    }
}

#[test]
fn graph_log_matches_git() {
    let fx = Fixture::new("log");
    let same = "2026-01-05T10:00:00+00:00";
    fx.write("f.txt", "1\n");
    git_at(&fx, same, &["add", "-A"]);
    git_at(&fx, same, &["commit", "-q", "-m", "root"]);
    // Several commits with the same date, on diverging branches: ties keep git's order.
    for (branch, n) in [("side", 3), ("other", 2)] {
        git_at(&fx, same, &["checkout", "-q", "-b", branch, "main"]);
        for i in 0..n {
            fx.write(&format!("{branch}{i}.txt"), "x\n");
            git_at(&fx, same, &["add", "-A"]);
            git_at(&fx, same, &["commit", "-q", "-m", &format!("{branch} {i}")]);
        }
    }
    git_at(&fx, same, &["checkout", "-q", "main"]);
    for i in 0..3 {
        fx.write(&format!("main{i}.txt"), "x\n");
        git_at(&fx, same, &["add", "-A"]);
        git_at(&fx, same, &["commit", "-q", "-m", &format!("main {i}")]);
    }
    git_at(
        &fx,
        "2026-01-05T11:00:00+00:00",
        &["merge", "-q", "--no-ff", "-m", "merge side", "side"],
    );
    // Clock skew: a child older than its parent.
    fx.write("skew.txt", "x\n");
    git_at(&fx, "2025-12-01T00:00:00+00:00", &["add", "-A"]);
    git_at(
        &fx,
        "2025-12-01T00:00:00+00:00",
        &["commit", "-q", "-m", "older than its parent"],
    );
    // Subjects git reshapes: several lines in the first paragraph, trailing spaces, leading
    // blank lines.
    fx.write("msg.txt", "x\n");
    git_at(&fx, "2026-01-06T00:00:00+00:00", &["add", "-A"]);
    git_at(
        &fx,
        "2026-01-06T00:00:00+00:00",
        &[
            "commit",
            "-q",
            "--cleanup=verbatim",
            "-m",
            "\n\nfirst line  \nsecond line\t\n\nbody",
        ],
    );
    // Tags: annotated, lightweight, a tag of a tag, and a tag of a tree.
    git_at(&fx, same, &["tag", "-a", "-m", "annotated", "v1", "other"]);
    git_at(&fx, same, &["tag", "light", "main~2"]);
    git_at(&fx, same, &["tag", "-a", "-m", "nested", "v1-again", "v1"]);
    git_at(&fx, same, &["tag", "tree-tag", "main^{tree}"]);
    git_at(
        &fx,
        same,
        &["tag", "-a", "-m", "t", "tree-again", "tree-tag"],
    );
    git_at(
        &fx,
        same,
        &["tag", "-a", "-m", "t", "tree-nested", "tree-again"],
    );
    // A remote-tracking branch and its HEAD symref.
    let tip = fx.git(&["rev-parse", "other"]);
    git_at(
        &fx,
        same,
        &["update-ref", "refs/remotes/origin/feature", tip.trim()],
    );
    git_at(
        &fx,
        same,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/feature",
        ],
    );
    // Commits in ISO-8859-1 (QA9), the header right after the committer and among other
    // headers: read in process, as git converts them.
    let side = fx.git(&["rev-parse", "side"]).trim().to_string();
    let latin = common::encoded_commit(
        fx.path(),
        &side,
        1_767_323_045,
        common::LATIN1_AUTHOR,
        b"encoding ISO-8859-1\n",
        common::LATIN1_MESSAGE,
    );
    let latin = common::encoded_commit(
        fx.path(),
        &latin,
        1_767_323_046,
        common::LATIN1_AUTHOR,
        b"x-ctrlgit-test a header before\nencoding latin-1\n",
        b"Second \xe9t\xe9\n",
    );
    git_at(&fx, same, &["update-ref", "refs/heads/side", &latin]);
    // A stash with untracked files.
    fx.write("f.txt", "stashed\n");
    fx.write("untracked.txt", "u\n");
    git_at(
        &fx,
        "2026-01-07T00:00:00+00:00",
        &["stash", "push", "-u", "-q"],
    );
    for max_count in [1, 4, 9, 1000] {
        logs_match_git(&fx, max_count);
    }
    // Detached HEAD on an older commit.
    git_at(&fx, same, &["checkout", "-q", "--detach", "main~3"]);
    logs_match_git(&fx, 1000);

    // Unborn branch: nothing, like git.
    let unborn = Fixture::new("log_unborn");
    use ctrlgit_core::git::inproc_state::{LogTip, log};
    assert!(
        log(
            unborn.root(),
            &[LogTip::Prefix("refs/heads/"), LogTip::Rev("HEAD")],
            10
        )
        .unwrap()
        .is_empty()
    );
}

/// Every read of a full refresh against the git command it replaces.
fn refresh_reads_match_git(root: &str, what: &str) {
    use ctrlgit_core::git::inproc_state as st;
    use ctrlgit_core::git::parse::{STASH_FORMAT, parse_identity, parse_refs, parse_worktrees};
    let git = |args: &[&str]| git_exec(root, args).ok();
    let json = |value: &dyn erased::Json| value.json();

    assert_eq!(
        st::head_commit(root).unwrap(),
        git(&["rev-parse", "--verify", "--quiet", "HEAD"])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        "{what}: HEAD"
    );
    assert_eq!(
        st::head_branch(root).unwrap(),
        git(&["symbolic-ref", "--quiet", "HEAD"])
            .map(|s| s.trim().replace("refs/heads/", ""))
            .filter(|s| !s.is_empty()),
        "{what}: current branch"
    );
    // The refs as CtrlGit reads them with git: `for-each-ref`, and a tag of a tag peeled to the
    // end with a git before 2.44, which peels `%(*objectname)` once.
    let ours = parse_refs(&st::refs_output(root).unwrap());
    let theirs = parse_refs(&ctrlgit_core::repo::refs_with_git(root).unwrap());
    assert_eq!(
        json(&ours.branches),
        json(&theirs.branches),
        "{what}: branches"
    );
    assert_eq!(
        json(&ours.remote_branches),
        json(&theirs.remote_branches),
        "{what}: remote branches"
    );
    assert_eq!(json(&ours.tags), json(&theirs.tags), "{what}: tags");
    assert_eq!(
        ours.on_no_commit, theirs.on_no_commit,
        "{what}: on no commit"
    );
    let format = format!("--format={STASH_FORMAT}");
    assert_eq!(
        st::stash_output(root).unwrap(),
        git(&["stash", "list", "-z", &format]).unwrap(),
        "{what}: stashes"
    );
    assert_eq!(
        json(&parse_worktrees(&st::worktree_output(root).unwrap(), root)),
        json(&parse_worktrees(
            &git(&["worktree", "list", "--porcelain"]).unwrap(),
            root
        )),
        "{what}: worktrees"
    );
    match st::remote_output(root) {
        Ok(remotes) => assert_eq!(remotes, git(&["remote"]).unwrap(), "{what}: remotes"),
        // Files in `.git/remotes` or `.git/branches`: git answers.
        Err(e) => assert_eq!(
            e, "remotes defined outside the configuration",
            "{what}: remotes"
        ),
    }
    assert_eq!(
        json(&parse_identity(&st::identity_output(root).unwrap())),
        json(&parse_identity(
            &git(&[
                "config",
                "--get-regexp",
                ctrlgit_core::git::parse::IDENTITY_CONFIG_PATTERN
            ])
            .unwrap_or_default()
        )),
        "{what}: identity"
    );
    assert_eq!(
        st::bisect_output(root).unwrap(),
        git(&[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/bisect"
        ])
        .unwrap(),
        "{what}: bisect refs"
    );
    assert_eq!(
        st::superproject_output(root).unwrap(),
        git(&["rev-parse", "--show-superproject-working-tree"]).unwrap(),
        "{what}: superproject"
    );
}

mod erased {
    pub trait Json {
        fn json(&self) -> String;
    }
    impl<T: serde::Serialize> Json for T {
        fn json(&self) -> String {
            serde_json::to_string_pretty(self).expect("serialize")
        }
    }
}

#[test]
fn refresh_reads_match_git_test() {
    let origin = Fixture::new("refresh_origin");
    origin.write("f.txt", "1\n");
    origin.commit("one");
    origin.write("f.txt", "2\n");
    origin.commit("two");
    origin.git(&["branch", "feature"]);
    origin.git(&["branch", "doomed"]);

    let fx = Fixture::new("refresh");
    refresh_reads_match_git(fx.root(), "an empty repository");
    fx.git(&["config", "user.name", "Local Name"]);
    fx.git(&["config", "url.https://github.com/.insteadOf", "gh:"]);
    fx.git(&["remote", "add", "upstream", "gh:someone/project.git"]);
    fx.git(&["remote", "add", "origin", origin.root()]);
    fx.git(&["fetch", "-q", "origin"]);
    fx.git(&["checkout", "-q", "-b", "main", "--track", "origin/main"]);
    refresh_reads_match_git(fx.root(), "a fresh clone");

    // Ahead, behind, diverged, gone, and an upstream that is a local branch.
    fx.write("mine.txt", "mine\n");
    fx.commit("ahead");
    fx.git(&[
        "checkout",
        "-q",
        "-b",
        "behind",
        "--track",
        "origin/feature",
    ]);
    fx.git(&["reset", "-q", "--hard", "origin/feature~1"]);
    fx.git(&[
        "checkout",
        "-q",
        "-b",
        "diverged",
        "--track",
        "origin/feature",
    ]);
    fx.git(&["reset", "-q", "--hard", "HEAD~1"]);
    fx.write("other.txt", "x\n");
    fx.commit("diverging 1");
    fx.write("other.txt", "y\n");
    fx.commit("diverging 2");
    fx.git(&["checkout", "-q", "-b", "gone", "--track", "origin/doomed"]);
    fx.git(&["update-ref", "-d", "refs/remotes/origin/doomed"]);
    fx.git(&["checkout", "-q", "-b", "local-upstream", "--track", "main"]);
    fx.write("local.txt", "x\n");
    fx.commit("on a local upstream");
    fx.git(&["checkout", "-q", "main"]);
    // A rename logs an entry without a commit in HEAD's reflog, which git skips.
    fx.git(&["branch", "-m", "local-upstream", "renamed-upstream"]);
    // Tags, stashes and bisect refs.
    fx.git(&["tag", "-a", "-m", "annotated", "v1"]);
    fx.git(&["tag", "-a", "-m", "nested", "v1-nested", "v1"]);
    fx.git(&["tag", "light", "HEAD~1"]);
    fx.write("f.txt", "stash one\n");
    fx.git(&["stash", "push", "-q", "-m", "first stash"]);
    fx.write("f.txt", "stash two\n");
    fx.write("new.txt", "untracked\n");
    fx.git(&["stash", "push", "-q", "-u"]);
    fx.git(&["bisect", "start"]);
    fx.git(&["bisect", "bad"]);
    fx.git(&["bisect", "good", "HEAD~2"]);
    refresh_reads_match_git(fx.root(), "upstreams, tags, stashes and bisect");
    fx.git(&["bisect", "reset"]);
    fx.git(&["checkout", "-q", "--detach", "HEAD~1"]);
    refresh_reads_match_git(fx.root(), "a detached HEAD");
    // How commits are signed, read with the identity.
    fx.git(&["config", "gpg.format", "ssh"]);
    fx.git(&[
        "config",
        "user.signingkey",
        "key::ssh-ed25519 AAAAC3Nz example",
    ]);
    fx.git(&["config", "commit.gpgsign", "yes"]);
    refresh_reads_match_git(fx.root(), "SSH signing of every commit");
    fx.git(&["config", "--unset", "commit.gpgsign"]);
    {
        use std::io::Write;
        let mut config = std::fs::OpenOptions::new()
            .append(true)
            .open(Path::new(fx.root()).join(".git").join("config"))
            .expect("open .git/config");
        // A key with no value: true, as git reads it.
        writeln!(config, "[commit]\n\tgpgsign").expect("append to .git/config");
    }
    refresh_reads_match_git(fx.root(), "commit.gpgsign with no value");
    assert!(
        ctrlgit_core::git::parse::parse_identity(
            &ctrlgit_core::git::inproc_state::identity_output(fx.root()).unwrap()
        )
        .sign_commits
    );
    fx.git(&["config", "commit.gpgsign", "maybe"]);
    assert!(
        ctrlgit_core::git::inproc_state::identity_output(fx.root()).is_err(),
        "a value git refuses as a boolean is left to git"
    );
    fx.git(&["config", "--unset-all", "commit.gpgsign"]);
    fx.git(&["config", "--unset", "gpg.format"]);
    fx.git(&["config", "--unset", "user.signingkey"]);

    // An empty `.git/branches`, as old `git init` templates leave it, defines no remote; a file
    // in `.git/remotes` does (which `git remote` lists or not depending on the git version), so
    // git answers.
    std::fs::create_dir_all(fx.path().join(".git").join("branches")).unwrap();
    assert!(ctrlgit_core::git::inproc_state::remote_output(fx.root()).is_ok());
    refresh_reads_match_git(fx.root(), "an empty .git/branches");
    std::fs::create_dir_all(fx.path().join(".git").join("remotes")).unwrap();
    std::fs::write(
        fx.path().join(".git").join("remotes").join("legacy"),
        "URL: https://example.invalid/legacy.git\n",
    )
    .unwrap();
    assert!(ctrlgit_core::git::inproc_state::remote_output(fx.root()).is_err());
    refresh_reads_match_git(fx.root(), "a remote in .git/remotes");
}

#[test]
fn diffs_and_details_between_fixed_commits_are_cached_until_the_config_changes() {
    use ctrlgit_core::ops::{cached_file_diff, get_file_diff};
    use ctrlgit_core::repo::{cached_commit_detail, get_commit_detail};
    let fx = Fixture::new("result_cache");
    fx.write("a.txt", "one\n");
    fx.commit("first");
    fx.write("a.txt", "one\ntwo\n");
    fx.commit("second");
    let hash = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    let parent = fx.git(&["rev-parse", "HEAD~1"]).trim().to_string();
    let source = DiffSource::Commit {
        hash: hash.clone(),
        parent: Some(parent.clone()),
    };

    assert!(cached_file_diff(fx.root(), &source, "a.txt").is_none());
    let diff = get_file_diff(fx.root(), &source, "a.txt", "M").expect("diff");
    assert_eq!(
        diff,
        get_file_diff_cli(fx.root(), &source, "a.txt", "M").expect("git diff")
    );
    assert_eq!(
        cached_file_diff(fx.root(), &source, "a.txt").as_deref(),
        Some(diff.as_str())
    );
    let detail = get_commit_detail(fx.root(), &hash)
        .expect("detail")
        .expect("commit");
    assert_eq!(
        cached_commit_detail(fx.root(), &hash).map(|d| d.files.len()),
        Some(detail.files.len())
    );

    // A branch name can move: never cached.
    let by_name = DiffSource::Compare {
        from: parent.clone(),
        to: "main".into(),
    };
    get_file_diff(fx.root(), &by_name, "a.txt", "M").expect("diff by name");
    assert!(cached_file_diff(fx.root(), &by_name, "a.txt").is_none());

    // Any configuration change may change diffs (a driver, the algorithm): start over.
    let config = fx.path().join(".git").join("config");
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    fs::File::options()
        .append(true)
        .open(&config)
        .and_then(|f| f.set_modified(later))
        .expect("touch config");
    assert!(cached_file_diff(fx.root(), &source, "a.txt").is_none());
    assert!(cached_commit_detail(fx.root(), &hash).is_none());
}

#[test]
fn prefetch_fills_the_cache_in_the_background() {
    use ctrlgit_core::ops::cached_file_diff;
    use ctrlgit_core::prefetch::{PrefetchTask, prefetch};
    use ctrlgit_core::repo::cached_commit_detail;
    let fx = Fixture::new("prefetch");
    fx.write("a.txt", "one\n");
    fx.write("b.txt", "uno\n");
    fx.commit("first");
    fx.write("a.txt", "one\ntwo\n");
    fx.write("b.txt", "uno\ndue\n");
    fx.commit("second");
    let hash = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    let parent = fx.git(&["rev-parse", "HEAD~1"]).trim().to_string();
    let source = DiffSource::Commit {
        hash: hash.clone(),
        parent: Some(parent.clone()),
    };
    let tasks = vec![
        PrefetchTask::FileDiff {
            source: source.clone(),
            path: "a.txt".into(),
        },
        PrefetchTask::CommitDetail {
            hash: parent.clone(),
        },
        PrefetchTask::FileDiff {
            source: source.clone(),
            path: "b.txt".into(),
        },
    ];
    // Another test may replace the queue meanwhile; submit again until it lands.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        prefetch(fx.root(), tasks.clone());
        std::thread::sleep(std::time::Duration::from_millis(50));
        let done = cached_commit_detail(fx.root(), &parent).is_some()
            && cached_file_diff(fx.root(), &source, "b.txt").is_some();
        if done {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "prefetch never ran");
    }
    assert_eq!(
        cached_file_diff(fx.root(), &source, "a.txt"),
        Some(get_file_diff_cli(fx.root(), &source, "a.txt", "M").expect("git diff"))
    );
}

#[test]
fn blame_of_a_commit_is_read_once_for_each_set_of_options() {
    use ctrlgit_core::ops::get_file_blame_at;
    let fx = Fixture::new("blame_at_cache");
    fx.write("a.txt", "one\n  two\n");
    fx.commit("first");
    fx.write("a.txt", "one\ntwo\n");
    fx.commit("second");
    let commit = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    let blames = || {
        let log = ctrlgit_core::git::exec::get_git_command_log();
        log.iter()
            .filter(|c| c.repo_path == fx.root() && c.command.starts_with("git blame"))
            .count()
    };
    let plain = get_file_blame_at(fx.root(), &commit, "a.txt", false).expect("blame");
    assert_eq!(blames(), 1);

    // A commit never changes: the same blame is not read twice.
    let again = get_file_blame_at(fx.root(), &commit, "a.txt", false).expect("blame");
    assert_eq!((blames(), &again.content), (1, &plain.content));

    // `-w` is another blame: the second line goes back to the first commit.
    let ignoring = get_file_blame_at(fx.root(), &commit, "a.txt", true).expect("blame -w -M");
    assert_eq!(blames(), 2);
    assert_ne!(ignoring.lines[1].hash, plain.lines[1].hash);
    assert_eq!(plain.lines[1].hash, commit);
}

#[test]
fn blame_is_cached_until_head_or_the_file_changes() {
    use ctrlgit_core::ops::get_file_blame;
    let fx = Fixture::new("blame_cache");
    fx.write("a.txt", "one\n");
    fx.commit("first");
    let first = get_file_blame(fx.root(), "a.txt").expect("blame");
    assert_eq!(first.lines.len(), 1);

    // An edit in the working tree (another size) shows at once.
    fx.write("a.txt", "one\ntwo\n");
    let edited = get_file_blame(fx.root(), "a.txt").expect("blame after edit");
    assert_eq!(edited.lines.len(), 2);
    assert_eq!(edited.content, ["one", "two"]);

    // Committing the same content moves HEAD: the new commit owns the second line.
    let before = edited.lines[1].hash.clone();
    fx.commit("second");
    let committed = get_file_blame(fx.root(), "a.txt").expect("blame after commit");
    let head = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    assert_ne!(committed.lines[1].hash, before);
    assert_eq!(committed.lines[1].hash, head);
}

#[test]
fn compare_files_and_diffs_between_fixed_commits_match_git() {
    use ctrlgit_core::ops::{get_compare_file_diff, get_compare_files};
    let fx = Fixture::new("compare_cache");
    fx.write("a.txt", "one\n");
    fx.commit("first");
    fx.write("a.txt", "one\ntwo\n");
    fx.write("b.txt", "bee\n");
    fx.commit("second");
    let from = fx.git(&["rev-parse", "HEAD~1"]).trim().to_string();
    let to = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    for _ in 0..2 {
        let files = get_compare_files(fx.root(), &from, &to).expect("files");
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["a.txt", "b.txt"]);
        let diff = get_compare_file_diff(fx.root(), &from, &to, "a.txt").expect("diff");
        assert!(diff.contains("+two"), "{diff}");
    }
}

/// Every git option that changes how a diff prints: the in-process diff is the same as git's,
/// header included, or it declines and git runs.
#[test]
fn diff_options_are_reproduced_or_left_to_git() {
    let fx = Fixture::new("diff_options");
    let function = |name: &str, body: &str| {
        format!(
            "int {name}(void)\n{{\n\tint a = 1;\n\n\tif (a) {{\n\t\t{body};\n\t}}\n\n\treturn a;\n}}\n\n"
        )
    };
    let code = |a: &str, c: &str, e: &str| {
        let mut text = "#include <stdio.h>\n\n".to_string();
        for (name, body) in [
            ("alpha", a),
            ("beta", "b()"),
            ("gamma", c),
            ("delta", "d()"),
            ("epsilon", e),
        ] {
            text.push_str(&function(name, body));
        }
        text
    };
    fx.write("code.c", code("a()", "c()", "e()"));
    fx.write("d\u{e9}j\u{e0}.txt", "one\n\ntwo\n");
    // Function names git cuts: 80 bytes ending inside a character, and a Latin-1 byte.
    let names = |change: &str| {
        let mut text = format!("{}\u{e9} long function name\n", "a".repeat(79)).into_bytes();
        for n in 1..=8 {
            text.extend_from_slice(format!("{n}\n").as_bytes());
        }
        text.extend_from_slice(format!("{change}\n").as_bytes());
        text.extend_from_slice(b"name \xe9t\xe9 here\n");
        for n in 1..=8 {
            text.extend_from_slice(format!("{n}\n").as_bytes());
        }
        text.extend_from_slice(format!("{change}\n").as_bytes());
        text
    };
    fx.write("names.txt", names("1"));
    fx.write("with space.txt", "one\n");
    fx.commit("first");
    fx.write("names.txt", names("2"));
    fx.write("with space.txt", "one\ntwo\n");
    fx.write("code.c", code("a(); a2()", "c2()", "e(); e2()"));
    fx.write("d\u{e9}j\u{e0}.txt", "one\n\ntwo\nthree\n");
    fx.write("empty.txt", "");
    fx.commit("second");
    fx.write("code.c", code("a()", "c3()", "e()"));
    let from = fx.git(&["rev-parse", "HEAD~1"]).trim().to_string();
    let to = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    let source = DiffSource::Commit {
        hash: to.clone(),
        parent: Some(from.clone()),
    };
    let paths = [
        "code.c",
        "d\u{e9}j\u{e0}.txt",
        "empty.txt",
        "names.txt",
        "with space.txt",
    ];

    let cases: &[(&str, &[(&str, &str)])] = &[
        ("defaults", &[]),
        ("core.quotePath off", &[("core.quotePath", "false")]),
        ("core.abbrev", &[("core.abbrev", "12")]),
        ("diff.mnemonicPrefix", &[("diff.mnemonicPrefix", "true")]),
        ("diff.noprefix", &[("diff.noprefix", "true")]),
        (
            "diff.srcPrefix",
            &[("diff.srcPrefix", "old/"), ("diff.dstPrefix", "new/")],
        ),
        ("diff.interHunkContext", &[("diff.interHunkContext", "8")]),
        (
            "diff.suppressBlankEmpty",
            &[("diff.suppressBlankEmpty", "true")],
        ),
        (
            "diff.indentHeuristic off",
            &[("diff.indentHeuristic", "false")],
        ),
        ("diff.algorithm minimal", &[("diff.algorithm", "minimal")]),
        (
            "diff.algorithm histogram",
            &[("diff.algorithm", "histogram")],
        ),
        ("diff.algorithm patience", &[("diff.algorithm", "patience")]),
        ("a cpp funcname", &[("diff.cpp.xfuncname", "^int.*")]),
    ];
    let mut in_process = 0;
    for &(what, config) in cases {
        for (key, value) in config {
            fx.git(&["config", key, value]);
        }
        if what == "a cpp funcname" {
            fx.write(".git/info/attributes", "*.c diff=cpp\n");
        }
        for path in paths {
            let git = get_file_diff_cli(fx.root(), &source, path, "M").expect("git diff");
            match inproc::tree_file_diff(fx.root(), Some(&from), &to, path) {
                Ok(ours) => {
                    let (ours, git) = (observable(&ours), observable(&git));
                    assert!(
                        ours == git,
                        "{what}: diff of {path}\n{}",
                        first_difference(&ours, &git)
                    );
                    in_process += 1;
                }
                Err(e) => eprintln!("{what}: diff of {path} left to git: {e}"),
            }
        }
        let git = get_file_diff_cli(fx.root(), &DiffSource::Unstaged, "code.c", "M").expect("git");
        let ours = inproc::worktree_file_diff(fx.root(), inproc::WorktreeDiff::Unstaged, "code.c");
        match ours {
            Ok(ours) => {
                let (ours, git) = (observable(&ours), observable(&git));
                assert!(
                    ours == git,
                    "{what}: working-tree diff of code.c\n{}",
                    first_difference(&ours, &git)
                );
                in_process += 1;
            }
            Err(e) => eprintln!("{what}: working-tree diff of code.c left to git: {e}"),
        }
        for (key, _) in config {
            fx.git(&["config", "--unset", key]);
        }
        let _ = fs::remove_file(fx.path().join(".git/info/attributes"));
    }
    assert!(in_process >= 20, "only {in_process} diffs ran in process");
}

#[test]
fn submodule_config_and_gitlinks_match_git() {
    use ctrlgit_core::git::inproc_state::{gitlinks, gitmodules_output};
    let fx = Fixture::new("submodules");
    fx.write(
        ".gitmodules",
        concat!(
            "# declared by hand\n",
            "[submodule \"lib/core\"]\n",
            "\tpath = lib/core\n",
            "\tURL = https://example.invalid/core.git ; a comment\n",
            "\tbranch = \"main\"\n",
            "[Submodule \"tools.v2\"]\n",
            "\tPath = tools\n",
            "\turl = ../tools.git\n",
            "\tshallow\n",
            "\tupdate =\n",
            "[core]\n",
            "\tignorecase = true\n",
            "[submodule \"lib/core\"]\n",
            "\tbranch = next\n",
            // A name and a path with spaces, as `git submodule add <url> \"Third Party/x\"`
            // writes them, and a value on two lines.
            "[submodule \"Third Party/x\"]\n",
            "\tpath = Third Party/x\n",
            "\turl = \"https://example.invalid/x.git\"\n",
            "\tbranch = \"a\\nb\"\n",
        ),
    );
    fx.write("plain.txt", "not a submodule\n");
    fx.commit("declare");
    let blob = fx.git(&["rev-parse", "HEAD:plain.txt"]).trim().to_string();
    let gitlink = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    fx.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{gitlink},lib/core"),
    ]);
    fx.git(&["commit", "-q", "-m", "record lib/core"]);

    // Valueless keys (`shallow`, printed alone) are left out: the parser drops them anyway.
    let git_config = fx.git(&[
        "config",
        "-z",
        "--file",
        ".gitmodules",
        "--get-regexp",
        "^submodule\\.",
    ]);
    let with_values: String = git_config
        .split('\0')
        .filter(|entry| entry.contains('\n'))
        .map(|entry| format!("{entry}\0"))
        .collect();
    assert!(
        with_values.contains("submodule.Third Party/x.path\nThird Party/x\0")
            && with_values.contains("submodule.Third Party/x.branch\na\nb\0"),
        "{with_values:?}"
    );
    assert_eq!(
        gitmodules_output(fx.root()).expect("in-process .gitmodules"),
        with_values
    );

    let links = gitlinks(fx.root(), &["lib/core", "tools", "plain.txt"]).expect("gitlinks");
    assert_eq!(links.len(), 1, "{links:?}");
    assert_eq!(links.get("lib/core"), Some(&gitlink));
    assert_ne!(links.get("plain.txt"), Some(&blob));
}

#[test]
fn blame_can_ignore_whitespace_changes() {
    use ctrlgit_core::ops::get_file_blame_with;
    let fx = Fixture::new("blame_whitespace");
    fx.write("a.txt", "fn main() {}\n");
    fx.commit("first");
    let first = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    fx.write("a.txt", "fn  main()  {}\n");
    fx.commit("spaces");
    let spaces = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    let plain = get_file_blame_with(fx.root(), "a.txt", false).expect("blame");
    assert_eq!(plain.lines[0].hash, spaces);
    let ignoring = get_file_blame_with(fx.root(), "a.txt", true).expect("blame -w -M");
    assert_eq!(
        ignoring.lines[0].hash, first,
        "cached apart from the plain blame"
    );
}

/// What the conflict editor reads for every conflicted file of `fx`: the stages, the three
/// versions and the names of the two sides.
fn conflict_reads_match_git(fx: &Fixture, what: &str) {
    let root = fx.root();
    let listed = fx.git(&["ls-files", "--unmerged", "-z"]);
    let mut paths: Vec<&str> = listed
        .split('\0')
        .filter_map(|entry| entry.split_once('\t').map(|(_, path)| path))
        .collect();
    paths.dedup();
    assert!(!paths.is_empty(), "{what}: no conflicts");
    for path in paths {
        let expected: Vec<(u8, String, String)> = fx
            .git(&[
                "ls-files",
                "--unmerged",
                "-z",
                "--",
                &format!(":(literal){path}"),
            ])
            .split('\0')
            .filter_map(|entry| {
                let (metadata, _) = entry.split_once('\t')?;
                let mut fields = metadata.split_whitespace();
                let (mode, id) = (fields.next()?.to_string(), fields.next()?.to_string());
                Some((fields.next()?.parse().ok()?, mode, id))
            })
            .collect();
        let entries = inproc::unmerged_entries(root, path).expect("in-process stages");
        assert_eq!(entries, expected, "{what}: stages of {path}");
        for (stage, mode, id) in &entries {
            if mode == "160000" {
                continue;
            }
            let shown = fx.git(&["show", &format!(":{stage}:{path}")]);
            let text = inproc::blob_texts(root, &[id.as_str()]).expect("in-process blob");
            assert_eq!(text, vec![shown], "{what}: stage {stage} of {path}");
        }
    }
    assert!(
        inproc::unmerged_entries(root, "not-conflicted.txt").is_err(),
        "{what}: git answers"
    );

    for rev in [
        "HEAD",
        "MERGE_HEAD",
        "REBASE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "refs/heads/nope",
    ] {
        let expected = common::git()
            .args(["rev-parse", "--verify", "--quiet", "--short", rev])
            .current_dir(fx.path())
            .output()
            .expect("run git rev-parse");
        let expected = String::from_utf8_lossy(&expected.stdout).trim().to_string();
        let short = inproc::short_id(root, rev)
            .expect("in-process short id")
            .unwrap_or_default();
        assert_eq!(short, expected, "{what}: short id of {rev}");
        let full = fx.git(&["rev-parse", "--verify", "--quiet", "HEAD"]);
        if expected.is_empty() {
            // git fails on a missing reference, which the caller reads as no branch.
            assert_eq!(
                inproc::branches_at(root, rev).expect("in-process branches"),
                Vec::<String>::new()
            );
        } else {
            let expected_branches = fx.git(&[
                "for-each-ref",
                "--points-at",
                rev,
                "--format=%(refname)",
                "refs/heads",
                "refs/remotes",
            ]);
            let branches = inproc::branches_at(root, rev).expect("in-process branches");
            assert_eq!(
                branches.join("\n"),
                expected_branches.trim(),
                "{what}: branches at {rev}"
            );
        }
        let branches =
            inproc::branches_at(root, full.trim()).expect("in-process branches at an id");
        let expected = fx.git(&[
            "for-each-ref",
            "--points-at",
            full.trim(),
            "--format=%(refname)",
            "refs/heads",
            "refs/remotes",
        ]);
        assert_eq!(
            branches.join("\n"),
            expected.trim(),
            "{what}: branches at HEAD's id"
        );
    }
    // The branch's own name, never `--short`'s `heads/x` when a tag shares it: what `refs/heads/<name>` and `branch.<name>.*` need.
    let expected = common::git()
        .args(["symbolic-ref", "--quiet", "HEAD"])
        .current_dir(fx.path())
        .output()
        .expect("run git symbolic-ref");
    let expected = String::from_utf8_lossy(&expected.stdout).trim().to_string();
    assert_eq!(
        inproc::head_branch(root)
            .expect("HEAD read in process")
            .unwrap_or_default(),
        expected.strip_prefix("refs/heads/").unwrap_or_default(),
        "{what}: HEAD's branch"
    );
}

#[test]
fn conflict_reads_match_git_test() {
    let fx = Fixture::new("conflict_reads");
    fx.write("both.txt", "a\nbase\nb\n");
    fx.write("deleted-by-them.txt", "base\n");
    fx.write("dir/deep.txt", "base\n");
    fx.write("crlf.txt", "one\r\nbase\r\n");
    fx.commit("base");
    fx.git(&["checkout", "-q", "-b", "theirs"]);
    fx.write("both.txt", "a\ntheirs\nb\n");
    fx.write("added.txt", "theirs\n");
    fx.write("dir/deep.txt", "theirs\n");
    fx.write("crlf.txt", "one\r\ntheirs\r\n");
    fs::remove_file(fx.path().join("deleted-by-them.txt")).unwrap();
    fx.commit("theirs");
    fx.git(&["checkout", "-q", "main"]);
    fx.write("both.txt", "a\nours\nb\n");
    fx.write("added.txt", "ours\n");
    fx.write("deleted-by-them.txt", "ours\n");
    fx.write("dir/deep.txt", "ours\n");
    fx.write("crlf.txt", "one\r\nours\r\n");
    fx.commit("ours");
    fx.git(&["branch", "also-ours"]);
    fx.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    fx.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
    ]);

    let run = |args: &[&str]| {
        let out = common::git()
            .args(args)
            .current_dir(fx.path())
            .output()
            .expect("run git");
        assert!(!out.status.success(), "{args:?} stops at conflicts");
    };
    run(&["merge", "-q", "theirs"]);
    conflict_reads_match_git(&fx, "a merge");
    fx.git(&["merge", "--abort"]);

    run(&["cherry-pick", "theirs"]);
    conflict_reads_match_git(&fx, "a cherry-pick");
    fx.git(&["cherry-pick", "--abort"]);

    fx.git(&["checkout", "-q", "--detach", "main"]);
    run(&["merge", "-q", "theirs"]);
    conflict_reads_match_git(&fx, "a merge on a detached HEAD");
    fx.git(&["merge", "--abort"]);

    // A tag with the branch's name: git shortens HEAD's branch to `heads/main`.
    fx.git(&["checkout", "-q", "main"]);
    fx.git(&["tag", "main"]);
    run(&["rebase", "theirs"]);
    conflict_reads_match_git(&fx, "a rebase");
    fx.git(&["rebase", "--abort"]);
    run(&["merge", "-q", "theirs"]);
    conflict_reads_match_git(&fx, "a merge with a tag named like the branch");
}

#[test]
fn a_config_edit_made_outside_the_app_just_before_a_read_is_seen() {
    use ctrlgit_core::ops::{cached_file_diff, get_file_diff};
    let fx = Fixture::new("config_edit");
    fx.write("a.txt", "one\n");
    fx.commit("first");
    fx.write("a.txt", "one\ntwo\n");
    fx.commit("second");
    let source = DiffSource::Commit {
        hash: fx.git(&["rev-parse", "HEAD"]).trim().to_string(),
        parent: Some(fx.git(&["rev-parse", "HEAD~1"]).trim().to_string()),
    };
    let config = fx.path().join(".git").join("config");
    let original = fs::read_to_string(&config).expect("read config");
    // Written by hand, as an editor would, right before the read: no pause, so the time may be
    // the same as the previous write's.
    let edit = |value: &str| {
        fs::write(&config, format!("{original}[ctrlgit]\n\tprobe = {value}\n"))
            .expect("edit config")
    };
    let probe = || inproc::config_string(fx.root(), "ctrlgit.probe").expect("read config");

    assert_eq!(probe(), None);
    get_file_diff(fx.root(), &source, "a.txt", "M").expect("diff");
    assert!(cached_file_diff(fx.root(), &source, "a.txt").is_some());
    edit("one");
    assert!(
        cached_file_diff(fx.root(), &source, "a.txt").is_none(),
        "the cache follows the edit"
    );
    assert_eq!(probe().as_deref(), Some("one"));
    edit("three");
    assert_eq!(probe().as_deref(), Some("three"));

    // Reads answering one request look once: an edit while they run is seen by the next one.
    inproc::config_checked_once(|| {
        assert_eq!(probe().as_deref(), Some("three"));
        edit("five!");
        assert_eq!(probe().as_deref(), Some("three"));
    });
    assert_eq!(probe().as_deref(), Some("five!"));
    inproc::config_checked_once(|| {
        assert_eq!(
            probe().as_deref(),
            Some("five!"),
            "an edit just before the request is seen"
        );
    });
}

/// What the look before a submodule moves reads of its commits, beside what git answers.
#[test]
fn the_gitlinks_of_a_commit_and_those_a_move_replaces_match_git() {
    use ctrlgit_core::git::inproc_state::{commit_gitlinks, gitlinks_replaced, has_commit};
    let fx = Fixture::new("gitlinks_of_commits");
    fx.write("base.txt", "base\n");
    fx.commit("base");
    let id = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    let paths = ["a", "dir/b", "dir/deep/c", "é d/e", "kept", "gone"].map(String::from);
    for path in &paths {
        fx.git(&[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{id},{path}"),
        ]);
    }
    fx.git(&["commit", "-qm", "gitlinks"]);
    let with = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    // A file at a gitlink's path, one above another, a folder, a link, nothing.
    fx.git(&[
        "rm",
        "-q",
        "--cached",
        "a",
        "dir/b",
        "dir/deep/c",
        "é d/e",
        "gone",
    ]);
    let blob = fx.git(&["rev-parse", "HEAD:base.txt"]).trim().to_string();
    for (mode, path) in [
        ("100644", "a"),
        ("100755", "dir/deep"),
        ("100644", "dir/b/inside.txt"),
        ("120000", "é d/e"),
    ] {
        let info = format!("{mode},{blob},{path}");
        fx.git(&["update-index", "--add", "--cacheinfo", &info]);
    }
    fx.git(&["commit", "-qm", "files"]);
    let after = fx.git(&["rev-parse", "HEAD"]).trim().to_string();

    for commit in [&id, &with, &after] {
        let listed = fx.git(&["ls-tree", "-r", "-z", commit]);
        let mut git: Vec<(String, String)> = listed
            .split('\0')
            .filter_map(|entry| entry.strip_prefix("160000 commit "))
            .filter_map(|entry| entry.split_once('\t'))
            .map(|(id, path)| (path.to_string(), id.to_string()))
            .collect();
        git.sort();
        assert_eq!(commit_gitlinks(fx.root(), commit).unwrap(), git);
    }
    let replaced = |from: &str, to: &str| gitlinks_replaced(fx.root(), from, to, &paths).unwrap();
    assert_eq!(replaced(&with, &after), ["a", "dir/deep/c", "é d/e"]);
    assert!(replaced(&with, &with).is_empty());
    assert!(replaced(&after, &with).is_empty());
    for (id, here) in [(&with, true), (&blob, false), (&"1".repeat(40), false)] {
        assert_eq!(has_commit(fx.root(), id).unwrap(), here, "{id}");
    }
}

/// Two writes in the same instant, of the same size: the time and the size of the file say it did
/// not change (Windows CI, December 2026). The time is put back by hand, so the test does not
/// depend on the clock's steps.
#[test]
fn a_config_edit_of_the_same_size_and_time_is_seen() {
    use ctrlgit_core::ops::{cached_file_diff, get_file_diff};
    let fx = Fixture::new("config_edit_same_time");
    fx.write("a.txt", "one\n");
    fx.commit("first");
    fx.write("a.txt", "one\ntwo\n");
    fx.commit("second");
    let source = DiffSource::Commit {
        hash: fx.git(&["rev-parse", "HEAD"]).trim().to_string(),
        parent: Some(fx.git(&["rev-parse", "HEAD~1"]).trim().to_string()),
    };
    let config = fx.path().join(".git").join("config");
    let original = fs::read_to_string(&config).expect("read config");
    let probe = || inproc::config_string(fx.root(), "ctrlgit.probe").expect("read config");
    let edit = |value: &str, at: std::time::SystemTime| {
        fs::write(&config, format!("{original}[ctrlgit]\n\tprobe = {value}\n"))
            .expect("edit config");
        fs::File::options()
            .write(true)
            .open(&config)
            .and_then(|file| file.set_modified(at))
            .expect("set the time");
        let meta = fs::metadata(&config).expect("metadata");
        (meta.len(), meta.modified().expect("time"))
    };
    loop {
        let at = std::time::SystemTime::now();
        let three = edit("three", at);
        assert_eq!(probe().as_deref(), Some("three"));
        get_file_diff(fx.root(), &source, "a.txt", "M").expect("diff");
        assert!(cached_file_diff(fx.root(), &source, "a.txt").is_some());
        // The first write is no longer recent on a machine this slow: again.
        if at.elapsed().is_ok_and(|took| took.as_millis() > 1500) {
            continue;
        }
        let five = edit("five!", at);
        assert_eq!(five, three, "size and time do not tell the two apart");
        assert!(
            cached_file_diff(fx.root(), &source, "a.txt").is_none(),
            "the cache follows the edit"
        );
        assert_eq!(probe().as_deref(), Some("five!"));
        break;
    }
}

/// What `git config --type=bool --get <key>` answers: `Some`, `None` (unset), or `Err` (git
/// refuses the value as a boolean).
fn git_config_bool(fx: &Fixture, key: &str) -> Result<Option<bool>, ()> {
    let out = common::git()
        .args(["config", "--type=bool", "--get", key])
        .current_dir(fx.path())
        .output()
        .expect("run git");
    match out.status.code() {
        Some(0) => Ok(Some(String::from_utf8_lossy(&out.stdout).trim() == "true")),
        Some(1) => Ok(None),
        _ => Err(()),
    }
}

#[test]
fn configuration_booleans_match_git() {
    let fx = Fixture::new("config_bool");
    let included = fx.path().join("included.gitconfig");
    fs::write(&included, "[rerere]\n\tenabled = yes\n").expect("write include");
    fx.git(&["config", "include.path", included.to_str().unwrap()]);
    for (key, value) in [
        ("ctrlgit.test.a", Some("true")),
        ("ctrlgit.test.b", Some("on")),
        ("ctrlgit.test.c", Some("0")),
        ("ctrlgit.test.d", Some("NO")),
        ("ctrlgit.test.e", Some("")),
        ("ctrlgit.test.bad", Some("maybe")),
        ("ctrlgit.test.unset", None),
    ] {
        if let Some(value) = value {
            fx.git(&["config", key, value]);
        }
        let expected = git_config_bool(&fx, key);
        let inproc = ctrlgit_core::git::inproc_state::config_bool(fx.root(), key);
        match expected {
            Ok(expected) => assert_eq!(inproc.ok(), Some(expected), "{key} = {value:?}"),
            // git refuses the value; the in-process read must not invent one.
            Err(()) => assert!(inproc.is_err(), "{key} = {value:?} gave {inproc:?}"),
        }
    }
    // A key from an included file, and the public helper that falls back to git.
    assert_eq!(
        ctrlgit_core::git::inproc_state::config_bool(fx.root(), "rerere.enabled").ok(),
        Some(Some(true))
    );
    assert_eq!(
        ctrlgit_core::ops::config_bool(fx.root(), "rerere.enabled"),
        Some(true)
    );
    assert_eq!(
        ctrlgit_core::ops::config_bool(fx.root(), "commit.gpgSign"),
        Some(false)
    );
}

/// `git show <commit>:<path>`, the bytes as stored, whatever the attributes say.
#[test]
fn a_file_at_a_commit_matches_git_show() {
    let fx = Fixture::new("blob_at");
    fx.write(".gitattributes", "*.txt text eol=crlf\n*.bin -text\n");
    fx.write("dir/a b.txt", "one\ntwo\n");
    fx.write("image.bin", [0u8, 159, 146, 150, 13, 10, 0, 255]);
    fx.write("empty.bin", []);
    fx.commit("files");
    let root = fx.path().to_string_lossy().into_owned();
    let commit = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    for path in [".gitattributes", "dir/a b.txt", "image.bin", "empty.bin"] {
        let shown = ctrlgit_core::git_exec_bytes(&root, &["show", &format!("{commit}:{path}")])
            .expect("git show");
        assert_eq!(
            inproc::blob_at(&root, &commit, path).expect("in-process blob"),
            shown,
            "{path}"
        );
    }
    assert!(
        inproc::blob_at(&root, &commit, "missing.txt").is_err(),
        "no such file"
    );
    assert!(
        inproc::blob_at(&root, &commit, "dir").is_err(),
        "git says what a tree shows"
    );
    assert!(
        inproc::blob_at(&root, "HEAD", "image.bin").is_err(),
        "git resolves a name"
    );
}

/// A submodule at a commit is not a file: reading it as one (the file view's Previous / Next
/// File onto a submodule's row) is refused, in process and through the public read, instead of
/// `git show <commit>:<path>` printing the submodule's commit when the parent has that object
/// (code review 2026-11-25, merge of phases 7–9).
#[test]
fn a_submodule_at_a_commit_is_not_read_as_a_file() {
    let fx = Fixture::new("blob_at_gitlink");
    fx.write("README.md", "readme\n");
    fx.commit("first");
    let root = fx.path().to_string_lossy().into_owned();
    let first = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    // The gitlink names a commit the parent has, as a submodule's history merged in would.
    fx.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{first},vendor"),
    ]);
    fx.git(&["commit", "-qm", "a submodule"]);
    let commit = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    let error = inproc::blob_at(&root, &commit, "vendor").expect_err("a submodule is no file");
    assert!(error.starts_with(inproc::SUBMODULE_AT), "{error}");
    let read = ctrlgit_core::repo::read_file_raw_bytes(&root, Some(&commit), "vendor");
    assert!(read.is_err(), "the commit was read as the file: {read:?}");
}

/// What the proposal of a new pull request reads: the commits of `base..head` (`%s` and `%b`
/// of odd messages, merges, an empty message) and the entries of a few folders of a tree
/// (files, executables, links, submodules, folders; folders that are missing or files).
#[test]
fn pull_request_reads_match_git() {
    use ctrlgit_core::forge::{range_commits_with_git, tree_entries_with_git};
    use ctrlgit_core::git::inproc_state::{range_commits, tree_entries};
    let fx = Fixture::new("pr_reads");
    fx.write("base.txt", "base\n");
    fx.commit("base");
    let base = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    fx.git(&["switch", "-q", "-c", "feature"]);
    fx.write("a.txt", "a\n");
    fx.git(&["add", "-A"]);
    fx.write(
        "message.txt",
        "\n\n  Subject  \nwrapped\t\n\nbody  \n\n\nmore\n\n",
    );
    fx.git(&["commit", "-q", "--cleanup=verbatim", "-F", "message.txt"]);
    fx.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "--allow-empty-message",
        "-m",
        "",
    ]);
    fx.git(&["switch", "-q", "-c", "side", "main"]);
    fx.write("side.txt", "s\n");
    fx.commit("Side work\n\nwith a body");
    fx.git(&["switch", "-q", "feature"]);
    fx.git(&["merge", "-q", "--no-ff", "-m", "Merge side", "side"]);
    fx.write(".github/a.md", "a\n");
    fx.write(".github/run.sh", "#!/bin/sh\n");
    fx.write(".github/T/x.md", "x\n");
    fx.write("README.md", "readme\n");
    fx.git(&["add", "-A"]);
    fx.git(&["update-index", "--chmod=+x", ".github/run.sh"]);
    let blob = fx.git(&["hash-object", "-w", "message.txt"]);
    fx.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("120000,{},.github/link", blob.trim()),
    ]);
    fx.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{base},.github/sub"),
    ]);
    fx.git(&["commit", "-q", "-m", "Files"]);
    let head = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    let root = fx.root();

    let sorted = |mut commits: Vec<ctrlgit_core::git::inproc_state::RangeCommit>| {
        commits.sort_by(|a, b| a.id.cmp(&b.id));
        commits
    };
    let in_process = sorted(range_commits(root, &base, &head, 100).expect("in process"));
    let with_git = sorted(range_commits_with_git(root, &base, &head, 100).expect("git"));
    assert_eq!(in_process.len(), 5);
    assert_eq!(in_process, with_git);
    assert!(
        in_process
            .iter()
            .any(|c| c.subject == "  Subject wrapped" && c.body.starts_with("body")),
        "{in_process:#?}"
    );
    // Past the bound only the count is used: both read one more than it.
    assert_eq!(range_commits(root, &base, &head, 2).unwrap().len(), 3);
    assert_eq!(
        range_commits_with_git(root, &base, &head, 2).unwrap().len(),
        3
    );
    assert!(range_commits(root, &head, &head, 2).unwrap().is_empty());
    assert!(
        range_commits_with_git(root, &head, &head, 2)
            .unwrap()
            .is_empty()
    );

    for dirs in [
        &["", ".github"][..],
        &[".github/T", "missing", "README.md", ".github/sub"],
        &[".github/"],
        &[""],
    ] {
        let in_process = tree_entries(root, &head, dirs).expect("in process");
        assert_eq!(
            in_process,
            tree_entries_with_git(root, &head, dirs).expect("git"),
            "{dirs:?}"
        );
        assert!(!in_process.is_empty() || dirs.contains(&"missing"));
    }
    let github = tree_entries(root, &head, &[".github"]).unwrap();
    let kinds: Vec<(&str, &str, &str)> = github
        .iter()
        .map(|e| (e.path.as_str(), e.mode.as_str(), e.kind.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            (".github/T", "040000", "tree"),
            (".github/a.md", "100644", "blob"),
            (".github/link", "120000", "blob"),
            (".github/run.sh", "100755", "blob"),
            (".github/sub", "160000", "commit"),
        ]
    );
}

/// A repository whose `main` is a root commit and, on top, a commit written with `headers`
/// (`encoding …`) and `message`, by [`common::LATIN1_AUTHOR`]: the fixture and that commit.
fn encoded_fixture(name: &str, headers: &[u8], message: &[u8]) -> (Fixture, String) {
    let fx = Fixture::new(name);
    fx.write("f.txt", "1\n");
    fx.commit("root");
    let root_commit = fx.git(&["rev-parse", "HEAD"]).trim().to_string();
    let id = common::encoded_commit(
        fx.path(),
        &root_commit,
        1_767_323_045,
        common::LATIN1_AUTHOR,
        headers,
        message,
    );
    fx.git(&["update-ref", "refs/heads/main", &id]);
    (fx, id)
}

/// The git commands the console logged in `root` after the entry `after`.
fn commands_in(root: &str, after: u64) -> Vec<String> {
    ctrlgit_core::get_git_command_log()
        .into_iter()
        .filter(|entry| entry.id > after && entry.repo_path == root)
        .map(|entry| entry.command)
        .collect()
}

fn last_command_id() -> u64 {
    ctrlgit_core::get_git_command_log()
        .last()
        .map_or(0, |entry| entry.id)
}

/// Every field of the graph's rows, to compare the in-process walk with `git log`.
fn graph_rows(commits: &[ctrlgit_core::Commit]) -> Vec<String> {
    commits
        .iter()
        .map(|c| {
            format!(
                "{} {:?} {:?} <{:?}> {} {:?} {:?}",
                c.hash, c.parents, c.author, c.email, c.date, c.subject, c.description
            )
        })
        .collect()
}

/// `git log` with the graph's format from `HEAD`, as the graph reads it with git.
fn graph_log_with_git(root: &str) -> Vec<ctrlgit_core::Commit> {
    use ctrlgit_core::git::parse::{LOG_FORMAT, parse_log};
    let format = format!("--format={LOG_FORMAT}");
    parse_log(&git_exec(root, &["log", "-z", &format, "HEAD"]).expect("git log"))
}

#[test]
fn graph_show__a_latin1_commit_reads_in_process_as_git_log_reencodes_it() {
    use ctrlgit_core::git::inproc_state::{LogTip, log};
    for headers in [
        &b"encoding ISO-8859-1\n"[..],
        b"encoding iso8859-1\n",
        b"encoding ISO_8859-1\n",
        b"encoding latin1\n",
        b"encoding LATIN-1\n",
        // Among the other headers, where gix does not look for it.
        b"x-ctrlgit-test a header before\nencoding ISO-8859-1\n",
    ] {
        let what = String::from_utf8_lossy(headers).into_owned();
        let (fx, _) = encoded_fixture("latin1_log", headers, common::LATIN1_MESSAGE);
        let mark = last_command_id();
        let ours = log(fx.root(), &[LogTip::Required("HEAD")], 10).expect("read in process");
        assert_eq!(commands_in(fx.root(), mark), Vec::<String>::new(), "{what}");
        assert_eq!(
            graph_rows(&ours),
            graph_rows(&graph_log_with_git(fx.root())),
            "{what}"
        );
        let latin = &ours[0];
        assert_eq!(latin.author, "José Müller", "{what}");
        assert_eq!(latin.email, "josé@example.invalid", "{what}");
        // The C1 controls of 0x80, 0x92, 0x9F (iconv), not windows-1252's euro sign and quote,
        // and the no-break space git keeps at the end.
        assert_eq!(
            latin.subject, "Cafè crème \u{80}\u{92}\u{9f} fin\u{a0}",
            "{what}"
        );
        assert!(latin.description.starts_with("Corps été"), "{what}");
    }
}

#[test]
fn graph_select_commit__the_detail_of_a_latin1_commit_is_what_git_show_gives() {
    for headers in [
        &b"encoding ISO-8859-1\n"[..],
        b"x-ctrlgit-test a header before\nencoding latin1\n",
    ] {
        let (fx, id) = encoded_fixture("latin1_detail", headers, common::LATIN1_MESSAGE);
        let mark = last_command_id();
        let ours = inproc::commit_detail(fx.root(), &id).expect("read in process");
        assert_eq!(commands_in(fx.root(), mark), Vec::<String>::new());
        let git = get_commit_detail_cli(fx.root(), &id).expect("git show");
        assert_eq!(
            serde_json::to_value(&ours).unwrap(),
            serde_json::to_value(&git).unwrap()
        );
        let ours = ours.expect("the commit");
        assert_eq!(ours.author, "José Müller");
        assert_eq!(ours.committer_email, "josé@example.invalid");
        assert!(ours.body.starts_with("Cafè crème"), "{:?}", ours.body);
    }
}

#[test]
fn pr_proposal__a_latin1_commit_gives_the_title_and_body_git_gives() {
    use ctrlgit_core::forge::range_commits_with_git;
    use ctrlgit_core::git::inproc_state::range_commits;
    let (fx, id) = encoded_fixture(
        "latin1_range",
        b"encoding ISO-8859-1\n",
        common::LATIN1_MESSAGE,
    );
    let base = fx.git(&["rev-parse", "main~1"]).trim().to_string();
    let mark = last_command_id();
    let ours = range_commits(fx.root(), &base, &id, 10).expect("read in process");
    assert_eq!(commands_in(fx.root(), mark), Vec::<String>::new());
    assert_eq!(
        ours,
        range_commits_with_git(fx.root(), &base, &id, 10).unwrap()
    );
    assert_eq!(ours[0].subject, "Cafè crème \u{80}\u{92}\u{9f} fin\u{a0}");
    assert!(ours[0].body.starts_with("Corps été"), "{:?}", ours[0].body);
}

#[test]
fn graph_show__a_commit_in_an_encoding_not_decoded_here_is_left_to_git() {
    use ctrlgit_core::forge::range_commits_with_git;
    use ctrlgit_core::git::inproc_state::{LogTip, log, range_commits};
    let cases: [(&str, &[u8], &[u8]); 7] = [
        (
            "Shift_JIS",
            b"encoding Shift_JIS\n",
            b"\x93\xfa\x96\x7b\x8c\xea\n\nbody\n",
        ),
        (
            "ISO-8859-2",
            b"encoding ISO-8859-2\n",
            common::LATIN1_MESSAGE,
        ),
        ("windows-1252", b"encoding cp1252\n", common::LATIN1_MESSAGE),
        (
            "an unknown name",
            b"encoding no-such-encoding\n",
            common::LATIN1_MESSAGE,
        ),
        ("an empty name", b"encoding \n", common::LATIN1_MESSAGE),
        (
            "the header among the others",
            b"x-ctrlgit-test a header before\nencoding ISO-8859-2\n",
            common::LATIN1_MESSAGE,
        ),
        // git converts up to the NUL only.
        (
            "a NUL",
            b"encoding ISO-8859-1\n",
            b"Caf\xe8\n\nBody\0tail \xe9\n",
        ),
    ];
    for (what, headers, message) in cases {
        let (fx, id) = encoded_fixture("encoding_left_to_git", headers, message);
        let base = fx.git(&["rev-parse", "main~1"]).trim().to_string();
        // The graph's walk asks git for this commit alone, and gives git's text.
        let mark = last_command_id();
        let ours = log(fx.root(), &[LogTip::Required("HEAD")], 10).expect("the walk");
        let asked = commands_in(fx.root(), mark);
        assert_eq!(asked.len(), 1, "{what}: {asked:?}");
        assert!(
            asked[0].contains("log --no-walk --stdin"),
            "{what}: {asked:?}"
        );
        assert_eq!(
            graph_rows(&ours),
            graph_rows(&graph_log_with_git(fx.root())),
            "{what}"
        );
        // The details and the pull request's commits are read by git.
        assert!(inproc::commit_detail(fx.root(), &id).is_err(), "{what}");
        assert!(range_commits(fx.root(), &base, &id, 10).is_err(), "{what}");
        let detail = ctrlgit_core::repo::get_commit_detail(fx.root(), &id).expect("details");
        assert_eq!(
            serde_json::to_value(&detail).unwrap(),
            serde_json::to_value(get_commit_detail_cli(fx.root(), &id).unwrap()).unwrap(),
            "{what}"
        );
        assert!(
            !range_commits_with_git(fx.root(), &base, &id, 10)
                .unwrap()
                .is_empty()
        );
    }
}

/// `text` in UTF-16 with a BOM, big-endian as Git for Windows' `iconv` writes it.
fn utf16_big_endian_with_bom(text: &str) -> Vec<u8> {
    std::iter::once(0xFEFF_u16)
        .chain(text.encode_utf16())
        .flat_map(u16::to_be_bytes)
        .collect()
}

/// A repository whose `a.txt` is stored in `encoding` in the working tree (`before` committed,
/// then `after` written), each read compared with git's: the status of the file as committed and
/// with its time moved (its content read again), then after the edit, and its diffs. With
/// `in_process` they are read in process; without, the status and the diffs are left to git, and
/// the status the app reads is git's. gitoxide 0.90 converted UTF-16 big-endian with a BOM and
/// the bytes 0x80-0x9F of ISO-8859-1 unlike git (the file unchanged read as changed), and 0.34.1
/// left these reads to git; gitoxide 0.91 converts them as git does, and the encodings past
/// ISO-8859-1 with gix's `encoding-*` features, turned on for Linux only.
fn working_tree_encoding_reads_as_git(
    name: &str,
    encoding: &str,
    before: &[u8],
    after: &[u8],
    in_process: bool,
) {
    let fx = Fixture::new(name);
    fx.write(
        ".gitattributes",
        format!("*.txt text working-tree-encoding={encoding}\n"),
    );
    fx.write("a.txt", before);
    fx.commit("one");
    move_the_time_of(&fx, "a.txt");
    let git = git_exec(fx.root(), ctrlgit_core::git::parse::STATUS_ARGS).expect("git status");
    assert_eq!(git, "", "{encoding}: git finds the file unchanged");
    // Without `in_process`, a file whose content must be converted leaves the status to git; one
    // whose size changed is changed by its stat data alone, for git and gitoxide alike, and the
    // status in process may answer, as git does.
    let status_read = |what: &str, converted: bool| {
        if in_process {
            assert!(
                status_matches_git(&fx, &format!("{encoding}, {what}")),
                "{encoding}, {what}: the status is read in process"
            );
        } else {
            let in_process = status_matches_git(&fx, &format!("{encoding}, {what}"));
            assert!(
                !(converted && in_process),
                "{encoding}, {what}: the status is left to git"
            );
            assert_eq!(
                ctrlgit_core::repo::working_status(fx.root()).expect("the status"),
                git_exec(fx.root(), ctrlgit_core::git::parse::STATUS_ARGS).expect("git status"),
                "{encoding}, {what}: the status the app reads is git's"
            );
        }
    };
    status_read("the file read again", true);
    fx.write("a.txt", after);
    assert_ne!(
        before.len(),
        after.len(),
        "{encoding}: the edit changes the size"
    );
    status_read("the file edited", false);
    assert_eq!(
        worktree_diffs_match_git(&fx, &format!("{encoding}, the file edited")),
        if in_process { 2 } else { 0 },
        "{encoding}: its diffs against the index and HEAD, read in process: {in_process}"
    );
}

#[test]
fn repo_refresh__a_file_in_utf16_written_big_endian_reads_as_git_reads_it() {
    working_tree_encoding_reads_as_git(
        "wte_utf16",
        "UTF-16",
        &utf16_big_endian_with_bom("one\ntwo\n"),
        &utf16_big_endian_with_bom("one\nperché\n"),
        true,
    );
}

#[test]
fn repo_refresh__a_file_in_latin1_with_bytes_0x80_to_0x9f_reads_as_git_reads_it() {
    working_tree_encoding_reads_as_git(
        "wte_latin1",
        "ISO-8859-1",
        b"one \x80\x9f\ntwo\n",
        b"one \x80\x9f\nperch\xe9\n",
        true,
    );
}

/// The other encodings a project names: UTF-16 little-endian with its BOM, read in process
/// everywhere, and those behind gix's `encoding-western`, `encoding-legacy` and `encoding-asian`
/// features, read in process on Linux, where git converts with glibc as gix does, and left to git
/// on Windows and macOS, whose iconv converts some bytes otherwise (Git for Windows' GBK refuses
/// 0x80, which glibc reads as €).
#[test]
fn repo_refresh__a_file_in_another_encoding_reads_as_git_reads_it() {
    let utf16_little_endian_with_bom = |text: &str| -> Vec<u8> {
        std::iter::once(0xFEFF_u16)
            .chain(text.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect()
    };
    working_tree_encoding_reads_as_git(
        "wte_utf16le",
        "UTF-16",
        &utf16_little_endian_with_bom("one\ntwo\n"),
        &utf16_little_endian_with_bom("one\nperché\n"),
        true,
    );
    let mut cases: Vec<(&str, &str, &[u8], &[u8])> = vec![
        (
            "wte_cp1252",
            "windows-1252",
            b"caf\xe9 \x80\ntwo\n",
            b"caf\xe9 \x80\n\x93two\x94\n",
        ),
        (
            "wte_latin9",
            "ISO-8859-15",
            b"\xa4 \xbd\ntwo\n",
            b"\xa4 \xbd\ntwo \xbe\n",
        ),
        (
            "wte_cp1250",
            "windows-1250",
            b"\x8a\x9a\ntwo\n",
            b"\x8a\x9a\ntwo \xe8\n",
        ),
        (
            "wte_sjis",
            "Shift_JIS",
            b"\x93\xfa\x96\x7b C:\x5cdir~\ntwo\n",
            b"\x93\xfa\x96\x7b C:\x5cdir~\ntwo \x8c\xea\n",
        ),
        (
            "wte_gbk",
            "GBK",
            b"\xd6\xd0\xce\xc4\ntwo\n",
            b"\xd6\xd0\xce\xc4\ntwo \xd6\xd0\n",
        ),
    ];
    // glibc's GBK reads 0x80 as €; Git for Windows' refuses it (`failed to encode`).
    if cfg!(target_os = "linux") {
        cases.push((
            "wte_gbk_euro",
            "GBK",
            b"\xd6\xd0 \x80\ntwo\n",
            b"\xd6\xd0 \x80\ntwo \xd6\xd0\n",
        ));
    }
    for (name, encoding, before, after) in cases {
        working_tree_encoding_reads_as_git(
            name,
            encoding,
            before,
            after,
            cfg!(target_os = "linux"),
        );
    }
}

/// Moves the time of `path` in `fx` five seconds ahead, its size and content kept: git and the
/// status in process alike read its content again, the stat data no longer matching the index's.
fn move_the_time_of(fx: &Fixture, path: &str) {
    fs::File::options()
        .append(true)
        .open(fx.path().join(path))
        .and_then(|f| {
            f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
        })
        .expect("move the file's time");
}

/// The `.gitattributes` git reads may be one not committed yet, or one the status does not
/// compare with the disk (*Assume Unchanged*, *skip-worktree*): the status in process reads
/// the same one, on disk. The file it names keeps its size, so only a conversion that reads
/// that `.gitattributes` finds it changed.
#[test]
fn repo_refresh__a_gitattributes_on_disk_with_an_encoding_reads_as_git_reads_it() {
    let fx = Fixture::new("wte_new_attributes");
    fx.write("sub/a.txt", b"one \x80\n");
    fx.commit("one");
    fx.write(
        "sub/.gitattributes",
        "*.txt working-tree-encoding=ISO-8859-1\n",
    );
    move_the_time_of(&fx, "sub/a.txt");
    let git = git_exec(fx.root(), ctrlgit_core::git::parse::STATUS_ARGS).expect("git status");
    assert!(git.contains(" M sub/a.txt\0"), "git converts it: {git:?}");
    assert!(
        status_matches_git(&fx, "a new .gitattributes naming an encoding"),
        "the status is read in process"
    );
    for flag in ["--assume-unchanged", "--skip-worktree"] {
        let fx = Fixture::new(&format!("wte_unseen_attributes{flag}"));
        fx.write(".gitattributes", "*.md text\n");
        fx.write("a.txt", b"one \x80\n");
        fx.commit("one");
        fx.git(&["update-index", flag, ".gitattributes"]);
        fx.write(".gitattributes", "*.txt working-tree-encoding=ISO-8859-1\n");
        move_the_time_of(&fx, "a.txt");
        let git = git_exec(fx.root(), ctrlgit_core::git::parse::STATUS_ARGS).expect("git status");
        assert!(
            git.contains(" M a.txt\0"),
            "{flag}: git converts it: {git:?}"
        );
        assert!(
            status_matches_git(&fx, &format!("{flag}, a .gitattributes edited")),
            "{flag}: the status is read in process"
        );
    }
}

/// A file whose `working-tree-encoding` the status in process cannot convert as git does: its
/// status and its diff are left to git, and the status the app reads is git's.
fn the_encoding_is_left_to_git(name: &str, encoding: &str, content: &[u8]) {
    use ctrlgit_core::git::inproc::WorktreeDiff;
    let fx = Fixture::new(name);
    fx.write("a.txt", "one\n");
    fx.commit("one");
    fx.write(
        ".gitattributes",
        format!("*.txt working-tree-encoding={encoding}\n"),
    );
    assert_eq!(
        content.len(),
        4,
        "the committed size, so that git reads the content"
    );
    fx.write("a.txt", content);
    move_the_time_of(&fx, "a.txt");
    assert!(
        inproc::status_porcelain(fx.root()).is_err(),
        "{encoding}: the status is git's"
    );
    assert!(
        inproc::worktree_file_diff(fx.root(), WorktreeDiff::Unstaged, "a.txt").is_err(),
        "{encoding}: the diff is git's"
    );
    let git = git_exec(fx.root(), ctrlgit_core::git::parse::STATUS_ARGS).expect("git status");
    assert_eq!(
        ctrlgit_core::repo::working_status(fx.root()).expect("the status"),
        git,
        "{encoding}: the status the app reads is git's"
    );
}

/// UTF-16 without a BOM: git does not convert it (`BOM is required`) and compares the bytes as
/// they are; gitoxide refuses it.
#[test]
fn repo_refresh__a_file_in_utf16_without_a_bom_is_read_by_git() {
    let little_endian: Vec<u8> = "on".encode_utf16().flat_map(u16::to_le_bytes).collect();
    the_encoding_is_left_to_git("wte_utf16_no_bom", "UTF-16", &little_endian);
}

/// An encoding gitoxide does not know.
#[test]
fn repo_refresh__a_file_in_an_encoding_not_known_here_is_read_by_git() {
    the_encoding_is_left_to_git("wte_unknown", "X-NOT-AN-ENCODING", b"one\n");
}
