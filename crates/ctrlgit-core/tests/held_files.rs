//! `git apply` deletes every file of a patch, then writes them one by one: when it fails halfway,
//! the files are as they were, with the changes no commit has (STAGELINES-7, PICKAPPLY-3 and
//! RESTOREFILE-7 of the search for lost work).

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::ops;
use ctrlgit_core::types::FileChange;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        writable(&self.0.join("held"), true);
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn writable(folder: &Path, yes: bool) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if yes { 0o755 } else { 0o555 };
        let _ = fs::set_permissions(folder, fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (folder, yes);
}

/// `held/b.txt` cannot be replaced until this is dropped: a read-only folder, or, on Windows, a
/// program that holds it open.
struct InUse {
    #[cfg(unix)]
    folder: PathBuf,
    #[cfg(windows)]
    _held: fs::File,
}

impl InUse {
    fn new(repo: &Repo) -> Self {
        #[cfg(unix)]
        {
            let folder = repo.0.join("held");
            writable(&folder, false);
            Self { folder }
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            Self {
                _held: fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1)
                    .open(repo.0.join("held/b.txt"))
                    .unwrap(),
            }
        }
    }
}

#[cfg(unix)]
impl Drop for InUse {
    fn drop(&mut self) {
        writable(&self.folder, true);
    }
}

/// Twenty numbered lines, `changed` in place of some.
fn lines(changed: &[(usize, &str)]) -> String {
    (1..=20)
        .map(|n| {
            let line = changed.iter().find(|(at, _)| *at == n);
            line.map_or_else(|| format!("{n}\n"), |(_, text)| format!("{text}\n"))
        })
        .collect()
}

impl Repo {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_held_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(dir.join("held")).unwrap();
        let repo = Self(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "test@example.invalid"),
            ("core.autocrlf", "false"),
            ("commit.gpgsign", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo.write("held/b.txt", &lines(&[]));
        repo.write("z.txt", &lines(&[]));
        repo.commit("base");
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
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.join(path), text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_else(|error| format!("<{error}>"))
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    /// A patch, out of the way of the status, that changes line 3 of both files and adds
    /// `a_new/file.txt`.
    fn patch(&self) -> PathBuf {
        for path in ["held/b.txt", "z.txt"] {
            self.write(path, &lines(&[(3, "three")]));
        }
        fs::create_dir_all(self.0.join("a_new")).unwrap();
        self.write("a_new/file.txt", "new\n");
        self.git(&["add", "-A"]);
        let text = self.git(&["diff", "--cached"]);
        self.git(&["reset", "-q", "--hard"]);
        let patch = self.0.join(".git/both.patch");
        fs::write(&patch, text).unwrap();
        patch
    }

    fn nothing_kept(&self) -> bool {
        !self.0.join(".git/ctrlgit-saving").exists()
    }
}

#[test]
fn changes_discard_hunk__a_failed_filter_keeps_the_file() {
    let repo = Repo::new("hunk");
    repo.write(".gitattributes", "z.txt filter=held\n");
    repo.commit("attributes");
    let mine = lines(&[(3, "MINE"), (18, "MINE TOO")]);
    repo.write("z.txt", &mine);
    // The second hunk of the two.
    let file = FileChange {
        status: "M".into(),
        path: "z.txt".into(),
        old_path: None,
    };
    let source = ctrlgit_core::types::DiffSource::Unstaged;
    let diff = ops::get_change_diff(repo.root(), &source, &file).unwrap();
    let hunk = ops::PickedLines::of_hunk(ops::LineAction::Discard, &file, diff.as_bytes(), 1);
    let hunk = hunk.expect("two hunks");
    repo.git(&["config", "filter.held.clean", "cat"]);
    repo.git(&["config", "filter.held.required", "true"]);
    repo.git(&["config", "filter.held.smudge", "false"]);

    let error = ops::apply_picked_lines(repo.root(), &hunk)
        .unwrap_err()
        .to_string();
    assert_eq!(repo.read("z.txt"), mine, "{error}");
    assert!(
        error.starts_with("Nothing was discarded, and every file is as it was."),
        "{error}"
    );
    assert!(repo.nothing_kept());

    repo.git(&["config", "filter.held.smudge", "cat"]);
    ops::apply_picked_lines(repo.root(), &hunk).unwrap();
    assert_eq!(repo.read("z.txt"), lines(&[(3, "MINE")]));
    assert!(repo.nothing_kept());
}

#[test]
fn patch_apply__stopped_midway_puts_every_file_back_and_takes_the_new_ones_away() {
    for (three_way, index) in [(true, false), (false, false), (true, true)] {
        let repo = Repo::new("apply");
        let patch = repo.patch();
        let mine = lines(&[(19, "MY UNCOMMITTED LINE")]);
        if !index {
            repo.write("z.txt", &mine);
        }
        let before = repo.read("z.txt");

        let error = {
            let _held = InUse::new(&repo);
            ops::apply_patch(repo.root(), &patch, three_way, index)
                .unwrap_err()
                .to_string()
        };

        assert_eq!(repo.read("z.txt"), before, "{error}");
        assert_eq!(repo.read("held/b.txt"), lines(&[]));
        assert!(!repo.0.join("a_new").exists(), "git had made it");
        assert!(
            error.starts_with("Nothing was applied, and every file is as it was."),
            "{error}"
        );
        assert!(repo.nothing_kept());

        // Free again, the same patch goes in, beside the line of the user's.
        ops::apply_patch(repo.root(), &patch, three_way, index).unwrap();
        assert_eq!(repo.read("a_new/file.txt"), "new\n");
        let mut want = vec![(3, "three")];
        if !index {
            want.push((19, "MY UNCOMMITTED LINE"));
        }
        assert_eq!(repo.read("z.txt"), lines(&want));
        assert!(repo.nothing_kept());
    }
}

/// Refused before git wrote anything: git's own words, nothing of the files.
#[test]
fn patch_apply__one_that_does_not_apply_says_only_why() {
    let repo = Repo::new("no");
    let patch = repo.patch();
    repo.write("z.txt", &lines(&[(3, "something else")]));
    let error = ops::apply_patch(repo.root(), &patch, false, false)
        .unwrap_err()
        .to_string();
    assert!(!error.contains("as it was"), "{error}");
    assert!(error.contains("patch does not apply"), "{error}");
    assert!(!repo.0.join("a_new").exists());
}

/// Applied with conflicts is done, not failed: nothing is taken back.
#[test]
fn patch_apply__conflicts_stay_in_the_files() {
    let repo = Repo::new("conflict");
    let patch = repo.patch();
    repo.write("z.txt", &lines(&[(3, "theirs")]));
    repo.commit("another three");
    let said = ops::apply_patch(repo.root(), &patch, true, false).unwrap();
    assert!(said.contains("Resolve the conflicts"), "{said}");
    assert!(repo.read("z.txt").contains("<<<<<<<"));
    assert_eq!(repo.read("a_new/file.txt"), "new\n");
}

/// A stash's file over one changed since: git could not write it, and it was said that the change did
/// not apply.
#[test]
fn stash_apply_file__a_file_git_cannot_write_is_as_it_was() {
    let repo = Repo::new("stash");
    repo.write("held/b.txt", &lines(&[(3, "stashed")]));
    repo.git(&["stash", "push", "-q"]);
    let stash = repo.git(&["rev-parse", "stash@{0}"]).trim().to_string();
    let mine = lines(&[(19, "MINE")]);
    repo.write("held/b.txt", &mine);
    let file = FileChange {
        status: "M".into(),
        path: "held/b.txt".into(),
        old_path: None,
    };
    repo.write(".git/info/attributes", "b.txt filter=held\n");
    repo.git(&["config", "filter.held.clean", "cat"]);
    repo.git(&["config", "filter.held.required", "true"]);
    repo.git(&["config", "filter.held.smudge", "false"]);

    let error = ops::stash_apply_file(repo.root(), &stash, &file, false)
        .unwrap_err()
        .to_string();

    assert_eq!(repo.read("held/b.txt"), mine, "{error}");
    assert!(
        error.starts_with("Nothing was applied, and every file is as it was."),
        "{error}"
    );
    assert!(!error.contains("do not apply"), "{error}");
    repo.git(&["config", "filter.held.smudge", "cat"]);
    assert!(!ops::stash_apply_file(repo.root(), &stash, &file, false).unwrap());
    assert_eq!(
        repo.read("held/b.txt"),
        lines(&[(3, "stashed"), (19, "MINE")])
    );
}

/// Holding a file moves its change time: git then took one indexed a second or more before for a
/// changed one, and refused every patch applied to the index too or merged in three ways.
#[test]
fn patch_apply__files_indexed_a_while_ago_still_match_the_index() {
    let repo = Repo::new("aged");
    let both = repo.patch();
    repo.write("held/b.txt", &lines(&[(3, "stashed")]));
    repo.git(&["stash", "push", "-q"]);
    let stash = repo.git(&["rev-parse", "stash@{0}"]).trim().to_string();
    // git compares whole seconds.
    let a_while = || std::thread::sleep(std::time::Duration::from_millis(1100));

    a_while();
    let how = ops::PatchApply {
        index: true,
        ..Default::default()
    };
    ops::check_patch(repo.root(), &both, how).unwrap();
    ops::apply_patch(repo.root(), &both, false, true).unwrap();
    assert_eq!(repo.read("z.txt"), lines(&[(3, "three")]));
    assert_eq!(repo.git(&["diff", "--name-only"]), "");
    repo.commit("applied");
    a_while();
    // Over a newer line 3, only the merge in three ways applies it.
    let file = FileChange {
        status: "M".into(),
        path: "held/b.txt".into(),
        old_path: None,
    };
    assert!(ops::stash_apply_file(repo.root(), &stash, &file, false).unwrap());
    assert!(repo.read("held/b.txt").contains("stashed"));
}

/// A name git reads and the patch writes in another way: a date after spaces, bytes that are not UTF-8, or
/// one almost as long as a name can be.
#[test]
fn patch_apply__a_file_named_in_an_unusual_way_is_put_back_too() {
    #[cfg(unix)]
    let long = "n".repeat(250);
    let cases = [
        (
            PathBuf::from("z.txt"),
            "z.txt".to_string(),
            "  2020-01-01 00:00:00.000000000 +0000",
        ),
        // Past the length of a whole path on Windows.
        #[cfg(unix)]
        (PathBuf::from(&long), long.clone(), ""),
        #[cfg(target_os = "linux")]
        (
            PathBuf::from(
                <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(b"caf\xe9.txt"),
            ),
            "caf\\351.txt".to_string(),
            "",
        ),
    ];
    for (path, name, date) in &cases {
        let repo = Repo::new("unusual");
        let file = repo.0.join(path);
        fs::write(&file, lines(&[])).unwrap();
        repo.write(".gitattributes", "*.txt filter=held\nnnn* filter=held\n");
        repo.commit("the file");
        let mine = lines(&[(18, "MINE")]);
        fs::write(&file, &mine).unwrap();
        repo.git(&["config", "filter.held.clean", "cat"]);
        repo.git(&["config", "filter.held.required", "true"]);
        repo.git(&["config", "filter.held.smudge", "false"]);
        let named = |side: &str| match name.contains('\\') {
            true => format!("\"{side}/{name}\""),
            false => format!("{side}/{name}{date}"),
        };
        let patch = repo.0.join(".git/one.patch");
        let hunk = "@@ -2,3 +2,3 @@\n 2\n-3\n+three\n 4\n";
        fs::write(
            &patch,
            format!("--- {}\n+++ {}\n{hunk}", named("a"), named("b")),
        )
        .unwrap();

        let error = ops::apply_patch(repo.root(), &patch, false, false)
            .unwrap_err()
            .to_string();
        assert_eq!(
            fs::read_to_string(&file).unwrap_or_default(),
            mine,
            "{name}: {error}"
        );
        assert!(error.contains("every file is as it was"), "{name}: {error}");
    }
}

/// Every `git apply` that writes the files of the working tree has them held: a new one without it
/// loses what no commit has when git fails halfway.
#[test]
fn every_git_apply_that_writes_files_holds_them_first() {
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut folders = vec![sources.clone()];
    let mut held = 0;
    let mut problems = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".rs") || name.ends_with("tests.rs") {
                continue;
            }
            // A checkout on Windows has `\r\n`.
            let text = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            for (at, _) in text.match_indices("[\"apply\"") {
                let line = &text[at..at + text[at..].find('\n').unwrap_or(0)];
                if !["--cached", "--numstat"]
                    .iter()
                    .any(|option| line.contains(option))
                {
                    problems.push(format!("{name}, without `-c HELD`: {line}"));
                }
            }
            // `own_apply` has `HELD` in it.
            let written = text.match_indices("HELD, \"apply\"");
            let called = text
                .match_indices("own_apply(")
                .filter(|(at, _)| !text[..*at].ends_with("fn "));
            for (at, _) in written.chain(called) {
                let line = &text[at..at + text[at..].find('\n').unwrap_or(0)];
                let reads = ["--cached", "--check", "--numstat"]
                    .iter()
                    .any(|option| line.contains(option));
                // The function it is in: from the last `fn` at the margin.
                let start = ["\nfn ", "\npub fn ", "\npub(super) fn ", "\npub(crate) fn "]
                    .iter()
                    .filter_map(|start| text[..at].rfind(start))
                    .max()
                    .unwrap_or(0);
                // What writes the options calls nothing: who calls it does.
                if reads || text[start..at].contains("fn own_apply") {
                    continue;
                }
                let end = at + text[at..].find("\n}\n").unwrap_or(0);
                if text[start..end].contains("held_files::hold(") {
                    held += 1;
                } else {
                    problems.push(format!("{name}: {line}"));
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "held first with `ops::held_files`:\n{}",
        problems.join("\n")
    );
    assert!(held >= 5, "{held}");
}
