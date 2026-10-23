//! The in-process reads (gix) must give the same commit details and diffs as the `git`
//! commands they replace. Each test builds a repository covering one family of cases and
//! compares both paths on every commit and every changed file.

use ctrlgit_core::git::inproc;
use ctrlgit_core::ops::{get_compare_file_diff, get_file_diff_cli};
use ctrlgit_core::repo::get_commit_detail_cli;
use ctrlgit_core::{DiffSource, git_exec};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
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
        let out = Command::new("git")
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

/// The part of a diff the UI reads: everything from the first hunk or binary notice on.
fn body(diff: &str) -> &str {
    let start = diff
        .find("\n@@")
        .map(|i| i + 1)
        .or_else(|| diff.find("\nBinary files").map(|i| i + 1))
        .or_else(|| diff.starts_with("@@").then_some(0))
        .unwrap_or(diff.len());
    &diff[start..]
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
    let tally = compare_commits(fx.root(), &fx.git(&["rev-list", "--all", "--reflog"]), true);
    tally.identical
}

#[derive(Default)]
struct Tally {
    identical: usize,
    /// Valid diffs that align a large rewrite differently from git.
    realigned: Vec<String>,
    git_time: std::time::Duration,
    inproc_time: std::time::Duration,
}

/// Compares details and per-file diffs of each commit listed one per line in `commits`. With
/// `strict`, any difference fails; otherwise a diff may align lines differently from git as long
/// as applying it to the old file gives exactly the new one.
fn compare_commits(root: &str, commits: &str, strict: bool) -> Tally {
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
                let actual = match actual {
                    Ok(actual) => actual,
                    // Allowed only where git prints no hunk at all (a mode-only change).
                    Err(e) => {
                        assert!(
                            !expected.contains("\n@@"),
                            "in-process diff of {} in {hash} failed ({e}) where git printed hunks:\n{expected}",
                            file.path
                        );
                        continue;
                    }
                };
                if body(&actual) == body(&expected) {
                    tally.identical += 1;
                    continue;
                }
                let difference = first_difference(body(&actual), body(&expected));
                assert!(
                    !strict,
                    "diff of {} in {hash} differs from git:\n{difference}",
                    file.path
                );
                let show = |rev: Option<&str>| {
                    rev.map(|rev| {
                        git_exec(root, &["show", &format!("{rev}:{}", file.path)])
                            .unwrap_or_default()
                    })
                    .unwrap_or_default()
                };
                let (old, new) = (show(parent.as_deref()), show(Some(&hash)));
                let applied = apply(&old, body(&actual));
                assert!(
                    applied.as_deref() == Some(new.lines().collect::<Vec<_>>().as_slice()),
                    "diff of {} in {hash} does not turn the old file into the new one:\n{difference}",
                    file.path
                );
                tally.realigned.push(format!(
                    "{} in {} (+{}/-{} in process, +{}/-{} git)",
                    file.path,
                    &hash[..hash.len().min(10)],
                    count(body(&actual), '+'),
                    count(body(&actual), '-'),
                    count(body(&expected), '+'),
                    count(body(&expected), '-')
                ));
            }
        }
    }
    tally
}

fn count(diff: &str, sign: char) -> usize {
    diff.lines().filter(|l| l.starts_with(sign)).count()
}

/// Applies the hunks of a unified diff to `old`, checking every context and removed line.
fn apply<'a>(old: &'a str, diff: &'a str) -> Option<Vec<&'a str>> {
    let old_lines: Vec<&str> = old.lines().collect();
    let mut out = Vec::new();
    let mut pos = 0;
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ -") {
            let range = header.split(' ').next()?;
            let (start, len) = match range.split_once(',') {
                Some((s, l)) => (s.parse::<usize>().ok()?, l.parse::<usize>().ok()?),
                None => (range.parse::<usize>().ok()?, 1),
            };
            let first = if len == 0 { start } else { start - 1 };
            out.extend_from_slice(old_lines.get(pos..first)?);
            pos = first;
        } else if line.starts_with('\\') {
        } else if let Some(text) = line.strip_prefix('+') {
            out.push(text);
        } else {
            let text = line.get(1..)?;
            if old_lines.get(pos) != Some(&text) {
                return None;
            }
            if line.starts_with(' ') {
                out.push(text);
            }
            pos += 1;
        }
    }
    out.extend_from_slice(old_lines.get(pos..)?);
    Some(out)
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
        assert_eq!(body(&actual), body(&expected), "compare diff of {path}");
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
    let tally = compare_commits(&root, &commits, false);
    eprintln!(
        "{} commits: {} file diffs identical to git, {} valid but aligned differently",
        commits.lines().count(),
        tally.identical,
        tally.realigned.len()
    );
    eprintln!(
        "time: git {:.0?}, in process {:.0?}",
        tally.git_time, tally.inproc_time
    );
    for diff in &tally.realigned {
        eprintln!("  {diff}");
    }
}
