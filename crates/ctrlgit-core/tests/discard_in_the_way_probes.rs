//! What stands where a discard or a restore writes a file, tried the hard way (code review
//! 2026-11-26, section 13, the counter-review of phase 9a): probes that tried to lose data with
//! real git through every way of `ops/working_tree_guard.rs`, the bin on and off, kept as the
//! suite's tests. Those that found something (a file where a submodule's folder goes, a name not
//! UTF-8, the autostash over an ignored file, a folder and its files both given, a conflict left
//! by `--ignore-unmerged`, a file staged where a folder goes, a folder of empty folders, the
//! untracked files of a tracked folder before the first commit) were red before its fixes.

mod common;

use ctrlgit_core::AppError;
use ctrlgit_core::types::FileChange;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// The bin switch and its stand-in folder are global: these tests run one at a time.
static BIN: Mutex<()> = Mutex::new(());

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git()
        .args(args)
        .current_dir(root)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} in {}: {}",
        root.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn git_any(root: &Path, args: &[&str]) {
    let _ = common::git().args(args).current_dir(root).output();
}

fn write(root: &Path, path: &str, content: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().expect("parent")).expect("create folders");
    fs::write(file, content).expect("write file");
}

fn read(root: &Path, path: &str) -> Option<String> {
    fs::read_to_string(root.join(path)).ok()
}

fn init(repo: &Path) {
    fs::create_dir_all(repo).expect("create the repository");
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "CtrlGit Tests"]);
    git(repo, &["config", "user.email", "tests@example.invalid"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "commit.gpgsign", "false"]);
}

fn commit_file(repo: &Path, path: &str, content: &str) {
    write(repo, path, content);
    git(repo, &["add", "--", path]);
    git(repo, &["commit", "-qm", path]);
}

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_in_the_way_probe_{name}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(ctrlgit_core::git::discover::canonical_path(&dir).unwrap())
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        let _ = fs::remove_dir_all(ctrlgit_core::trash::stand_in_folder());
        ctrlgit_core::trash::set_discard_to_trash(false);
    }
}

fn in_the_bin() -> Vec<String> {
    let mut names = Vec::new();
    let mut pending = vec![ctrlgit_core::trash::stand_in_folder()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            names.push(entry.path().to_string_lossy().replace('\\', "/"));
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    names
}

/// Whether a file of the bin holds `content` (anywhere under the stand-in folder).
fn bin_holds(content: &str) -> bool {
    in_the_bin()
        .iter()
        .any(|path| fs::read_to_string(path).is_ok_and(|text| text == content))
}

fn unstaged_rows(repo: &Path) -> Vec<FileChange> {
    git(repo, &["status", "--porcelain=v1", "-z"])
        .split('\0')
        .filter(|entry| entry.len() > 3)
        .filter(|entry| entry.as_bytes()[1] != b' ' || entry.starts_with('?'))
        .map(|entry| FileChange {
            status: if entry.starts_with('?') {
                "?".to_string()
            } else {
                entry[1..2].to_string()
            },
            path: entry[3..].to_string(),
            old_path: None,
        })
        .collect()
}

/// The user's notes are either where they were or in the bin, never lost.
fn kept_or_binned(repo: &Path, path: &str, content: &str) -> bool {
    read(repo, path).as_deref() == Some(content) || bin_holds(content)
}

/// P1. With the bin on, a tracked file become a folder, discarded with its untracked files as the
/// list shows them with `status.showUntrackedFiles=all` (` D a`, `?? a/notes.txt`): the bin gets
/// `a` (in the way) and `a/notes.txt` (untracked) in one call, takes `a` first and then fails on
/// `a/notes.txt`, gone with it. The discard must go through.
#[test]
fn folder_in_the_way_selected_with_its_files_bin_on() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let mut failures = Vec::new();
    for unstaged in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(true);
        let area = Area::new("probe_p1");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "a", "committed\n");
        fs::remove_file(repo.join("a")).unwrap();
        write(&repo, "a/notes.txt", "p1 notes\n");
        let root = repo.to_str().unwrap();
        let paths = ["a".to_string(), "a/notes.txt".to_string()];
        let result = if unstaged {
            ctrlgit_core::ops::discard_unstaged_files(root, &paths).map(|_| ())
        } else {
            ctrlgit_core::ops::discard_files(root, &paths)
        };
        assert!(
            kept_or_binned(&repo, "a/notes.txt", "p1 notes\n"),
            "unstaged {unstaged}: notes lost: {result:?}"
        );
        if result.is_err() || read(&repo, "a").as_deref() != Some("committed\n") {
            failures.push(format!(
                "unstaged {unstaged}: a plain discard of the rows failed: {result:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// P2. With the bin on, a tracked file become a folder holding an ignored file: `untracked_files`
/// lists the folder file by file (it holds an ignored one) while the guard puts the folder
/// itself aside: the bin is handed `a` and `a/notes.txt`.
#[test]
fn folder_in_the_way_with_an_ignored_file_discard_all_bin_on() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for way in ["Discard all", "Discard All Unstaged"] {
        ctrlgit_core::trash::set_discard_to_trash(true);
        let area = Area::new("probe_p2");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, ".gitignore", "*.log\n");
        commit_file(&repo, "a", "committed\n");
        fs::remove_file(repo.join("a")).unwrap();
        write(&repo, "a/notes.txt", "p2 notes\n");
        write(&repo, "a/x.log", "p2 log\n");
        let root = repo.to_str().unwrap();
        let result = if way == "Discard all" {
            ctrlgit_core::ops::discard_all(root).map(|_| ())
        } else {
            let rows = unstaged_rows(&repo);
            ctrlgit_core::ops::discard_unstaged_changes(root, &rows).map(|_| ())
        };
        assert!(
            kept_or_binned(&repo, "a/notes.txt", "p2 notes\n"),
            "{way}: notes lost: {result:?}"
        );
        assert!(
            kept_or_binned(&repo, "a/x.log", "p2 log\n"),
            "{way}: ignored log lost: {result:?}"
        );
        assert!(result.is_ok(), "{way}: {result:?}");
    }
}

/// P3. *Discard All Unstaged* leaves a file in conflict as it is (`--ignore-unmerged`, the
/// guard's `Conflicts::Kept`: "never to the bin"); a conflicted file the user replaced with a
/// folder must stay where it is, not be moved to the bin and named as put back.
#[test]
fn conflict_become_folder_is_left_by_discard_all_unstaged() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let mut failures = Vec::new();
    for bin in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("probe_p3");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "c", "base\n");
        commit_file(&repo, "o.txt", "o\n");
        git(&repo, &["checkout", "-q", "-b", "other"]);
        commit_file(&repo, "c", "theirs\n");
        git(&repo, &["checkout", "-q", "main"]);
        commit_file(&repo, "c", "ours\n");
        git_any(&repo, &["merge", "-q", "other"]);
        fs::remove_file(repo.join("c")).unwrap();
        write(&repo, "c/n.txt", "p3 resolution notes\n");
        write(&repo, "o.txt", "changed\n");
        let root = repo.to_str().unwrap();
        let rows = unstaged_rows(&repo);
        let result = ctrlgit_core::ops::discard_unstaged_changes(root, &rows);
        let said = format!("{result:?}");
        if read(&repo, "c/n.txt").as_deref() != Some("p3 resolution notes\n") {
            failures.push(format!(
                "bin {bin}: the conflict's folder moved although git leaves it: {said}; c is a \
                 file now: {}",
                repo.join("c").is_file()
            ));
        }
        if said.contains("'c/'") {
            failures.push(format!(
                "bin {bin}: the message names 'c/' as in the way of a file git does not write: \
                 {said}"
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// P4. A tracked file whose name is not UTF-8, replaced by a folder of notes: the diff names it
/// with `�`, which names nothing on disk, so `in_the_way` sees nothing and `checkout -- .`
/// deletes the folder (`remove_subtree`) with no copy.
#[cfg(target_os = "linux")]
#[test]
fn not_utf8_file_become_folder() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let mut failures = Vec::new();
    for (bin, all_unstaged) in [(false, false), (true, false), (false, true), (true, true)] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("probe_p4");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "o.txt", "o\n");
        let odd = OsStr::from_bytes(b"caf\xe9");
        fs::write(repo.join(odd), "committed\n").unwrap();
        let out = common::git()
            .arg("add")
            .arg("--")
            .arg(odd)
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(out.status.success());
        git(&repo, &["commit", "-qm", "odd"]);
        fs::remove_file(repo.join(odd)).unwrap();
        fs::create_dir(repo.join(odd)).unwrap();
        fs::write(repo.join(odd).join("notes.txt"), "p4 notes\n").unwrap();
        write(&repo, "o.txt", "changed\n");
        let root = repo.to_str().unwrap();
        let result = if all_unstaged {
            let rows = unstaged_rows(&repo);
            ctrlgit_core::ops::discard_unstaged_changes(root, &rows).map(|_| ())
        } else {
            ctrlgit_core::ops::discard_all(root).map(|_| ())
        };
        let bin = format!("{bin}, Discard All Unstaged {all_unstaged}");
        let kept = fs::read_to_string(repo.join(odd).join("notes.txt"))
            .is_ok_and(|text| text == "p4 notes\n");
        if !(kept || bin_holds("p4 notes\n")) {
            failures.push(format!(
                "bin {bin}: the folder of notes at a non-UTF-8 name was deleted with no copy: \
                 {result:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// P5. A tracked folder replaced by a link to a folder outside the repository holding a file of
/// the same name: what is outside must never change, the bin on or off.
#[cfg(unix)]
#[test]
fn link_to_an_outside_folder_where_a_folder_goes() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        for way in ["Discard", "Discard (unstaged)", "Discard all", "Restore"] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("probe_p5");
            let repo = area.0.join("repo");
            init(&repo);
            commit_file(&repo, "d/x", "committed\n");
            commit_file(&repo, "o.txt", "o\n");
            let outside = area.0.join("outside");
            write(&outside, "x", "p5 outside data\n");
            write(&outside, "y", "p5 other outside\n");
            fs::remove_dir_all(repo.join("d")).unwrap();
            std::os::unix::fs::symlink(&outside, repo.join("d")).unwrap();
            write(&repo, "o.txt", "changed\n");
            let root = repo.to_str().unwrap();
            let paths = ["d/x".to_string()];
            let result = match way {
                "Discard" => ctrlgit_core::ops::discard_files(root, &paths),
                "Discard (unstaged)" => {
                    ctrlgit_core::ops::discard_unstaged_files(root, &paths).map(|_| ())
                }
                "Discard all" => ctrlgit_core::ops::discard_all(root).map(|_| ()),
                _ => ctrlgit_core::ops::restore_files_from(root, "HEAD", &paths, false).map(|_| ()),
            };
            assert_eq!(
                read(&outside, "x").as_deref(),
                Some("p5 outside data\n"),
                "{way}, bin {bin}: the file outside changed: {result:?}"
            );
            assert_eq!(
                read(&outside, "y").as_deref(),
                Some("p5 other outside\n"),
                "{way}, bin {bin}: {result:?}"
            );
        }
    }
}

/// P6. Folders in the way with names git's patterns and pathspecs read specially (spaces,
/// brackets, a star, a colon, a leading `!`/`#`), deep in the tree, the bin off: they stay and
/// the rest is discarded (their `-e` patterns must match them exactly).
#[test]
fn folders_in_the_way_with_odd_names_bin_off() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    // Windows takes none of `*`, `?`, `:`, `\` or a trailing space in a name.
    let names: &[&str] = if cfg!(windows) {
        &[
            "we ird [1]",
            "p/q r/[x]",
            "#hash",
            "!bang",
            " lead",
            "x;y {1} %z",
            "deep/a b/c",
        ]
    } else {
        &[
            "we ird [1]*",
            "p/q r/[x]?",
            "#hash",
            "!bang",
            "trail ",
            "x\\y",
            "deep/a:b/c",
        ]
    };
    for way in ["Discard all", "Discard All Unstaged"] {
        ctrlgit_core::trash::set_discard_to_trash(false);
        let area = Area::new("probe_p6");
        let repo = area.0.join("repo");
        init(&repo);
        for name in names {
            write(&repo, name, "committed\n");
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "odd"]);
        for name in names {
            fs::remove_file(repo.join(name)).unwrap();
            write(
                &repo,
                &format!("{name}/notes.txt"),
                &format!("notes of {name}\n"),
            );
        }
        write(&repo, "junk.txt", "junk\n");
        let root = repo.to_str().unwrap();
        let result = if way == "Discard all" {
            ctrlgit_core::ops::discard_all(root).map(|_| ())
        } else {
            let rows = unstaged_rows(&repo);
            ctrlgit_core::ops::discard_unstaged_changes(root, &rows).map(|_| ())
        };
        for name in names {
            assert_eq!(
                read(&repo, &format!("{name}/notes.txt")),
                Some(format!("notes of {name}\n")),
                "{way}: the folder '{name}/' lost its notes: {result:?}"
            );
        }
    }
}

/// P7. *Put Back* after a checkout stopped halfway: a tracked file the user made a folder of
/// notes, and a tracked folder the user replaced with a file: both stay, named as kept.
#[test]
fn put_back_leaves_what_stands_in_the_way() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("probe_p7");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "a", "committed a\n");
        commit_file(&repo, "d/x", "committed x\n");
        let target = git(&repo, &["rev-parse", "HEAD"]).trim().to_string();
        fs::remove_file(repo.join("a")).unwrap();
        write(&repo, "a/notes.txt", "p7 notes\n");
        fs::remove_dir_all(repo.join("d")).unwrap();
        write(&repo, "d", "p7 file d\n");
        let root = repo.to_str().unwrap();
        let result = ctrlgit_core::ops::put_back_half_done(
            root,
            &target,
            &[
                "a".to_string(),
                "d/x".to_string(),
                "a/notes.txt".to_string(),
            ],
        );
        assert_eq!(
            read(&repo, "a/notes.txt").as_deref(),
            Some("p7 notes\n"),
            "bin {bin}: {result:?}"
        );
        assert_eq!(
            read(&repo, "d").as_deref(),
            Some("p7 file d\n"),
            "bin {bin}: {result:?}"
        );
    }
}

/// P8. *Restore* with the bin on over a folder holding an ignored folder of files and a link to a
/// folder outside: everything in it goes to the bin first (nothing deleted with no copy), and
/// nothing outside changes.
#[cfg(unix)]
#[test]
fn restore_bin_on_folder_in_the_way_with_ignored_folder_and_link() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for single in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(true);
        let area = Area::new("probe_p8");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, ".gitignore", "build/\n");
        commit_file(&repo, "a", "committed\n");
        let outside = area.0.join("outside");
        write(&outside, "keep.txt", "p8 outside\n");
        fs::remove_file(repo.join("a")).unwrap();
        write(&repo, "a/notes.txt", "p8 notes\n");
        write(&repo, "a/build/out.bin", "p8 build output\n");
        write(&repo, "a/build/deep/more.bin", "p8 deep output\n");
        fs::create_dir_all(repo.join("a/empty/inner")).unwrap();
        std::os::unix::fs::symlink(&outside, repo.join("a/link")).unwrap();
        let root = repo.to_str().unwrap();
        let result = if single {
            ctrlgit_core::ops::restore_file_from(root, "HEAD", "a", false).map(|_| ())
        } else {
            ctrlgit_core::ops::restore_files_from(root, "HEAD", &["a".to_string()], false)
                .map(|_| ())
        };
        for (path, content) in [
            ("a/notes.txt", "p8 notes\n"),
            ("a/build/out.bin", "p8 build output\n"),
            ("a/build/deep/more.bin", "p8 deep output\n"),
        ] {
            assert!(
                kept_or_binned(&repo, path, content),
                "single {single}: '{path}' deleted with no copy: {result:?}"
            );
        }
        assert_eq!(read(&outside, "keep.txt").as_deref(), Some("p8 outside\n"));
    }
}

/// P9. *Discard Submodule Changes* with a folder in the way inside the submodule, untracked
/// files removed too, the bin on and off: the notes are never lost, and with the bin on the
/// discard goes through.
#[test]
fn submodule_discard_with_a_folder_in_the_way() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("probe_p9");
        let upstream = area.0.join("upstream");
        init(&upstream);
        commit_file(&upstream, "a", "committed a\n");
        commit_file(&upstream, "b.txt", "b\n");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "top.txt", "top\n");
        git(
            &repo,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                upstream.to_str().unwrap(),
                "sub",
            ],
        );
        git(&repo, &["commit", "-qm", "sub"]);
        let sub = repo.join("sub");
        fs::remove_file(sub.join("a")).unwrap();
        write(&sub, "a/notes.txt", "p9 notes\n");
        write(&sub, "b.txt", "changed\n");
        let root = repo.to_str().unwrap();
        let preview = ctrlgit_core::ops::submodule_discard_preview(root, "sub").unwrap();
        let result =
            ctrlgit_core::ops::discard_submodule_changes(root, "sub", &preview, true).map(|_| ());
        assert!(
            kept_or_binned(&sub, "a/notes.txt", "p9 notes\n"),
            "bin {bin}: notes lost: {result:?}; preview {preview:?}"
        );
        if bin {
            assert!(result.is_ok(), "bin on: {result:?}; preview {preview:?}");
        }
    }
}

/// P10. The row `?? a/` git shows for a tracked file become a folder, discarded alone: the
/// discard either removes the folder's files (to the bin first) or refuses saying why; never a
/// raw git error ("pathspec 'a/' did not match").
#[test]
fn the_untracked_folder_row_of_a_file_become_folder() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        for unstaged in [false, true] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("probe_p10");
            let repo = area.0.join("repo");
            init(&repo);
            commit_file(&repo, "a", "committed\n");
            fs::remove_file(repo.join("a")).unwrap();
            write(&repo, "a/notes.txt", "p10 notes\n");
            let root = repo.to_str().unwrap();
            let paths = ["a/".to_string()];
            let result = if unstaged {
                ctrlgit_core::ops::discard_unstaged_files(root, &paths).map(|_| ())
            } else {
                ctrlgit_core::ops::discard_files(root, &paths)
            };
            assert!(
                kept_or_binned(&repo, "a/notes.txt", "p10 notes\n"),
                "bin {bin} unstaged {unstaged}: {result:?}"
            );
            assert!(
                !matches!(result, Err(AppError::GitError(_))),
                "bin {bin} unstaged {unstaged}: a raw git error: {result:?}"
            );
        }
    }
}

/// P11. A file added with `git add -N` made a folder of notes (`git status` shows ` D f`, and
/// nothing of the folder): `git restore --worktree` deletes the folder for an empty file.
#[test]
fn intent_to_add_become_folder() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        for way in [
            "Discard (unstaged)",
            "Discard All Unstaged",
            "Discard",
            "Discard all",
        ] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("probe_p11");
            let repo = area.0.join("repo");
            init(&repo);
            commit_file(&repo, "o.txt", "o\n");
            write(&repo, "f", "new\n");
            git(&repo, &["add", "-N", "f"]);
            fs::remove_file(repo.join("f")).unwrap();
            write(&repo, "f/n.txt", "p11 notes\n");
            write(&repo, "o.txt", "changed\n");
            let root = repo.to_str().unwrap();
            let result = match way {
                "Discard (unstaged)" => {
                    ctrlgit_core::ops::discard_unstaged_files(root, &["f".to_string()]).map(|_| ())
                }
                "Discard All Unstaged" => {
                    let rows = unstaged_rows(&repo);
                    ctrlgit_core::ops::discard_unstaged_changes(root, &rows).map(|_| ())
                }
                "Discard" => ctrlgit_core::ops::discard_files(root, &["f".to_string()]),
                _ => ctrlgit_core::ops::discard_all(root).map(|_| ()),
            };
            assert!(
                kept_or_binned(&repo, "f/n.txt", "p11 notes\n"),
                "{way}, bin {bin}: the notes were deleted: {result:?}"
            );
        }
    }
}

/// P12. A file staged as new (`A`) made a folder of notes, discarded back to `HEAD` from the
/// list of files: never deleted with no copy.
#[test]
fn staged_new_file_become_folder_discard_files() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("probe_p12");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "o.txt", "o\n");
        write(&repo, "s", "new\n");
        git(&repo, &["add", "s"]);
        fs::remove_file(repo.join("s")).unwrap();
        write(&repo, "s/n.txt", "p12 notes\n");
        let root = repo.to_str().unwrap();
        let result = ctrlgit_core::ops::discard_files(root, &["s".to_string()]);
        assert!(
            kept_or_binned(&repo, "s/n.txt", "p12 notes\n"),
            "bin {bin}: {result:?}"
        );
    }
}

/// P13. False positives: a plain discard with an initialized submodule, a deleted tracked folder
/// (`rm -rf src`), a tracked link to a folder, and an empty folder where a file was: everything
/// goes through, and no message names something as in the way.
#[cfg(unix)]
#[test]
fn no_false_positive_on_common_discards() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        for way in ["Discard all", "Discard All Unstaged", "Discard rows"] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("probe_p13");
            let upstream = area.0.join("upstream");
            init(&upstream);
            commit_file(&upstream, "u.txt", "u\n");
            let repo = area.0.join("repo");
            init(&repo);
            commit_file(&repo, "src/main.rs", "fn main() {}\n");
            commit_file(&repo, "src/deep/lib.rs", "lib\n");
            commit_file(&repo, "target_dir/t.txt", "t\n");
            std::os::unix::fs::symlink("target_dir", repo.join("link")).unwrap();
            git(&repo, &["add", "link"]);
            git(&repo, &["commit", "-qm", "link"]);
            commit_file(&repo, "e", "e\n");
            git(
                &repo,
                &[
                    "-c",
                    "protocol.file.allow=always",
                    "submodule",
                    "add",
                    "-q",
                    upstream.to_str().unwrap(),
                    "sub",
                ],
            );
            git(&repo, &["commit", "-qm", "sub"]);
            fs::remove_dir_all(repo.join("src")).unwrap();
            fs::remove_file(repo.join("e")).unwrap();
            fs::create_dir(repo.join("e")).unwrap();
            write(&repo, "new.txt", "new\n");
            let root = repo.to_str().unwrap();
            let result = match way {
                "Discard all" => ctrlgit_core::ops::discard_all(root).map(|_| ()),
                "Discard All Unstaged" => {
                    let rows = unstaged_rows(&repo);
                    ctrlgit_core::ops::discard_unstaged_changes(root, &rows).map(|_| ())
                }
                _ => {
                    let rows: Vec<String> = unstaged_rows(&repo)
                        .into_iter()
                        .map(|row| row.path)
                        .collect();
                    ctrlgit_core::ops::discard_files(root, &rows)
                }
            };
            assert!(result.is_ok(), "{way}, bin {bin}: {result:?}");
            assert_eq!(
                read(&repo, "src/main.rs").as_deref(),
                Some("fn main() {}\n")
            );
            assert_eq!(read(&repo, "e").as_deref(), Some("e\n"), "{way}, bin {bin}");
            assert!(repo.join("sub/u.txt").is_file());
        }
    }
}

/// P14. A folder in the way holding only an empty folder (`a/sub/`, nothing else): nothing to
/// lose; a discard should not be refused for it.
#[test]
fn folder_with_only_empty_folders_is_not_a_refusal() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("probe_p14");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "a", "committed\n");
    fs::remove_file(repo.join("a")).unwrap();
    fs::create_dir_all(repo.join("a/sub/deeper")).unwrap();
    let root = repo.to_str().unwrap();
    // The way the list of unstaged files takes (the UI's *Discard*).
    let result = ctrlgit_core::ops::discard_unstaged_files(root, &["a".to_string()]).map(|_| ());
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(read(&repo, "a").as_deref(), Some("committed\n"));
}

/// P15. A bare repository damaged (no `HEAD`, packed refs only, `refs/` dropped) in a folder in
/// the way, the bin on and off: never deleted nor binned.
#[test]
fn damaged_bare_repository_in_a_folder_in_the_way() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        for way in ["Discard all", "Discard", "Restore"] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("probe_p15");
            let repo = area.0.join("repo");
            init(&repo);
            commit_file(&repo, "a", "committed\n");
            commit_file(&repo, "o.txt", "o\n");
            fs::remove_file(repo.join("a")).unwrap();
            let bare = repo.join("a/deep/remote.git");
            fs::create_dir_all(&bare).unwrap();
            git(&bare, &["init", "-q", "--bare"]);
            let src = area.0.join("src");
            init(&src);
            commit_file(&src, "h.txt", "history\n");
            git(&src, &["push", "-q", bare.to_str().unwrap(), "main"]);
            git(&bare, &["gc", "-q"]);
            fs::remove_file(bare.join("HEAD")).unwrap();
            let _ = fs::remove_dir_all(bare.join("refs"));
            write(&repo, "o.txt", "changed\n");
            let root = repo.to_str().unwrap();
            let result = match way {
                "Discard all" => ctrlgit_core::ops::discard_all(root).map(|_| ()),
                "Discard" => ctrlgit_core::ops::discard_files(root, &["a".to_string()]),
                _ => ctrlgit_core::ops::restore_file_from(root, "HEAD", "a", false).map(|_| ()),
            };
            assert!(
                bare.join("objects/pack").is_dir() && bare.join("packed-refs").is_file(),
                "{way}, bin {bin}: the damaged bare repository was deleted: {result:?}"
            );
            assert!(
                !in_the_bin().iter().any(|p| p.ends_with("packed-refs")),
                "{way}, bin {bin}: the bare repository went to the bin"
            );
        }
    }
}

/// P16. `submodule.recurse=true` and a discard of everything with a folder in the way: the
/// submodule's work is never touched and the folder never lost.
#[test]
fn submodule_recurse_with_folder_in_the_way() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("probe_p16");
        let upstream = area.0.join("upstream");
        init(&upstream);
        commit_file(&upstream, "u.txt", "u\n");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "a", "committed\n");
        git(
            &repo,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                upstream.to_str().unwrap(),
                "sub",
            ],
        );
        git(&repo, &["commit", "-qm", "sub"]);
        git(&repo, &["config", "submodule.recurse", "true"]);
        write(&repo, "sub/u.txt", "p16 sub work\n");
        fs::remove_file(repo.join("a")).unwrap();
        write(&repo, "a/notes.txt", "p16 notes\n");
        let root = repo.to_str().unwrap();
        let result = ctrlgit_core::ops::discard_all(root).map(|_| ());
        assert_eq!(
            read(&repo, "sub/u.txt").as_deref(),
            Some("p16 sub work\n"),
            "bin {bin}: {result:?}"
        );
        assert!(
            kept_or_binned(&repo, "a/notes.txt", "p16 notes\n"),
            "bin {bin}: {result:?}"
        );
    }
}

/// P17. A staged rename (`git mv a b`) and a folder of notes made where the old name was: the
/// discard of both rows puts `a` back and never loses the notes.
#[test]
fn staged_rename_and_folder_at_the_old_name() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        for way in ["Discard", "Discard all"] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("probe_p17");
            let repo = area.0.join("repo");
            init(&repo);
            commit_file(&repo, "a", "committed\n");
            git(&repo, &["mv", "a", "b"]);
            write(&repo, "a/notes.txt", "p17 notes\n");
            let root = repo.to_str().unwrap();
            let result = if way == "Discard" {
                ctrlgit_core::ops::discard_files(root, &["a".to_string(), "b".to_string()])
            } else {
                ctrlgit_core::ops::discard_all(root).map(|_| ())
            };
            assert!(
                kept_or_binned(&repo, "a/notes.txt", "p17 notes\n"),
                "{way}, bin {bin}: {result:?}"
            );
        }
    }
}

/// P18's folder: `*` is no name on Windows.
const P18: &str = if cfg!(windows) { "p q/[d]" } else { "p q/[d]*" };

/// P18. With the bin on and the discard said Ok: everything that left the working tree is in the
/// bin (a file in the way named with spaces and brackets, deep).
#[test]
fn file_in_the_way_odd_name_bin_on() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for way in ["Discard", "Discard all", "Discard (unstaged)"] {
        ctrlgit_core::trash::set_discard_to_trash(true);
        let area = Area::new("probe_p18");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, &format!("{P18}/x"), "committed\n");
        fs::remove_dir_all(repo.join(P18)).unwrap();
        write(&repo, P18, "p18 file where a folder was\n");
        let root = repo.to_str().unwrap();
        let paths = [format!("{P18}/x")];
        let result = match way {
            "Discard" => ctrlgit_core::ops::discard_files(root, &paths),
            "Discard (unstaged)" => {
                ctrlgit_core::ops::discard_unstaged_files(root, &paths).map(|_| ())
            }
            _ => ctrlgit_core::ops::discard_all(root).map(|_| ()),
        };
        assert!(
            kept_or_binned(&repo, P18, "p18 file where a folder was\n"),
            "{way}: {result:?}"
        );
        assert!(result.is_ok(), "{way}: {result:?}");
        assert_eq!(
            read(&repo, &format!("{P18}/x")).as_deref(),
            Some("committed\n"),
            "{way}"
        );
    }
}

/// P19. A tracked folder discarded as a row (`dir`), one of its files made a folder of notes:
/// the notes stay or go to the bin, never deleted with no copy.
#[test]
fn folder_row_with_a_file_become_folder_inside() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        for unstaged in [false, true] {
            ctrlgit_core::trash::set_discard_to_trash(bin);
            let area = Area::new("probe_p19");
            let repo = area.0.join("repo");
            init(&repo);
            commit_file(&repo, "dir/a", "committed\n");
            commit_file(&repo, "dir/b", "b\n");
            fs::remove_file(repo.join("dir/a")).unwrap();
            write(&repo, "dir/a/notes.txt", "p19 notes\n");
            write(&repo, "dir/b", "changed\n");
            let root = repo.to_str().unwrap();
            let paths = ["dir".to_string()];
            let result = if unstaged {
                ctrlgit_core::ops::discard_unstaged_files(root, &paths).map(|_| ())
            } else {
                ctrlgit_core::ops::discard_files(root, &paths)
            };
            assert!(
                kept_or_binned(&repo, "dir/a/notes.txt", "p19 notes\n"),
                "bin {bin} unstaged {unstaged}: {result:?}"
            );
        }
    }
}

/// P20. A submodule's folder replaced by a file of notes (`git status`: ` T sub`): `git checkout`
/// of the gitlink deletes the file and makes an empty folder. With the bin on, the file must be
/// in the bin; `--ignore-submodules=all` hides it from the guard's diff, and `in_the_way` never
/// looks at a gitlink's own path (R2 for a gitlink).
#[test]
fn file_where_a_submodule_folder_goes_bin_on() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let mut failures = Vec::new();
    for way in [
        "Discard all",
        "Discard",
        "Discard (unstaged)",
        "Discard All Unstaged",
    ] {
        ctrlgit_core::trash::set_discard_to_trash(true);
        let area = Area::new("probe_p20");
        let upstream = area.0.join("upstream");
        init(&upstream);
        commit_file(&upstream, "u.txt", "u\n");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "o.txt", "o\n");
        git(
            &repo,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                upstream.to_str().unwrap(),
                "sub",
            ],
        );
        git(&repo, &["commit", "-qm", "sub"]);
        fs::remove_dir_all(repo.join("sub")).unwrap();
        write(&repo, "sub", "p20 notes in a file named sub\n");
        write(&repo, "o.txt", "changed\n");
        let root = repo.to_str().unwrap();
        let result = match way {
            "Discard all" => ctrlgit_core::ops::discard_all(root).map(|_| ()),
            "Discard" => ctrlgit_core::ops::discard_files(root, &["sub".to_string()]),
            "Discard (unstaged)" => {
                ctrlgit_core::ops::discard_unstaged_files(root, &["sub".to_string()]).map(|_| ())
            }
            _ => {
                let rows = unstaged_rows(&repo);
                ctrlgit_core::ops::discard_unstaged_changes(root, &rows).map(|_| ())
            }
        };
        if !kept_or_binned(&repo, "sub", "p20 notes in a file named sub\n") {
            failures.push(format!(
                "{way}: the file 'sub' was deleted with no copy: {result:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// P21. Cost and false positives on an ordinary discard of many files (300 changed, 300
/// deleted, 30 folders, untracked files): it goes through, the bin on and off. Run with
/// `--nocapture` and count the `[git]` lines to see the processes: none per file.
#[test]
fn many_files_ordinary_discard() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    for bin in [false, true] {
        ctrlgit_core::trash::set_discard_to_trash(bin);
        let area = Area::new("probe_p21");
        let repo = area.0.join("repo");
        init(&repo);
        for i in 0..600 {
            write(&repo, &format!("f{}/file{i}.txt", i % 30), "committed\n");
        }
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "many"]);
        let mut rows = Vec::new();
        for i in 0..600 {
            let path = format!("f{}/file{i}.txt", i % 30);
            if i % 2 == 0 {
                write(&repo, &path, "changed\n");
            } else {
                fs::remove_file(repo.join(&path)).unwrap();
            }
            rows.push(path);
        }
        for i in 0..50 {
            let path = format!("new/n{i}.txt");
            write(&repo, &path, "new\n");
            rows.push(path);
        }
        let root = repo.to_str().unwrap();
        let result = ctrlgit_core::ops::discard_files(root, &rows);
        assert!(result.is_ok(), "bin {bin}: {result:?}");
        assert_eq!(read(&repo, "f1/file1.txt").as_deref(), Some("committed\n"));
    }
}

/// P22. A folder `d/` of `HEAD` staged as a file `d` (`git rm -r --cached d`, a file made, `git
/// add d`, then edited: `AM d`), the bin off, *Discard all*: the guard puts `d` in the way of
/// `d/x` and says it "stayed", keeps `d/x` out of the checkout, but the clean of `.` deletes `d`
/// once the reset made it untracked (a file in the way is never excluded from a clean). What the
/// message says must be what happened.
#[test]
fn staged_file_where_a_folder_of_head_goes_bin_off() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(false);
    let area = Area::new("probe_p22");
    let repo = area.0.join("repo");
    init(&repo);
    commit_file(&repo, "d/x", "committed\n");
    commit_file(&repo, "o.txt", "o\n");
    git(&repo, &["rm", "-r", "-q", "--cached", "d"]);
    fs::remove_dir_all(repo.join("d")).unwrap();
    write(&repo, "d", "staged content\n");
    git(&repo, &["add", "d"]);
    write(&repo, "d", "p22 unstaged work on top\n");
    write(&repo, "o.txt", "changed\n");
    let root = repo.to_str().unwrap();
    let result = ctrlgit_core::ops::discard_all(root).map(|_| ());
    let said = format!("{result:?}");
    let d_there = repo.join("d").exists();
    let restored = read(&repo, "d/x").as_deref() == Some("committed\n");
    assert!(
        !(said.contains("'d' stayed") && !d_there),
        "the message says 'd' stayed, but it was deleted (and 'd/x' restored: {restored}): {said}"
    );
    assert!(
        d_there || restored,
        "neither 'd' nor 'd/x' is there: {said}"
    );
}

/// P23. *Restore* with the bin on over a folder holding a file whose name is not UTF-8:
/// `uncommitted_paths` names it with `�`, `before_a_restore` drops what is not on disk *before*
/// it refuses names not UTF-8 (R7), so the file is neither binned nor refused, and git deletes
/// it with the folder.
#[cfg(target_os = "linux")]
#[test]
fn restore_bin_on_folder_holding_a_name_not_utf8() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let mut failures = Vec::new();
    for single in [true, false] {
        ctrlgit_core::trash::set_discard_to_trash(true);
        let area = Area::new("probe_p23");
        let repo = area.0.join("repo");
        init(&repo);
        commit_file(&repo, "a", "committed\n");
        fs::remove_file(repo.join("a")).unwrap();
        write(&repo, "a/notes.txt", "p23 notes\n");
        let odd = repo.join("a").join(OsStr::from_bytes(b"caf\xe9.txt"));
        fs::write(&odd, "p23 odd name\n").unwrap();
        let root = repo.to_str().unwrap();
        let result = if single {
            ctrlgit_core::ops::restore_file_from(root, "HEAD", "a", false).map(|_| ())
        } else {
            ctrlgit_core::ops::restore_files_from(root, "HEAD", &["a".to_string()], false)
                .map(|_| ())
        };
        let kept = fs::read_to_string(&odd).is_ok_and(|text| text == "p23 odd name\n");
        if !(kept || bin_holds("p23 odd name\n")) {
            failures.push(format!(
                "single {single}: the file with a name not UTF-8 was deleted with no copy: \
                 {result:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// P24. The checkout's autostash over an ignored file standing where a folder of `HEAD` goes
/// (R2 for the autostash): `git stash push -u` does not save an ignored file, and its `reset
/// --hard` writes `d/x`, deleting `d`. `folders_the_stash_would_delete` looks only at folders
/// in the way, so the autostash runs.
#[test]
fn autostash_over_an_ignored_file_where_a_folder_goes() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    let area = Area::new("probe_p24");
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, "d/x", "x\n");
    write(&repo, ".gitignore", "/d\n");
    git(&repo, &["add", "-f", "d/x", ".gitignore"]);
    git(&repo, &["commit", "-qm", "d"]);
    commit_file(&repo, "f.txt", "base\n");
    git(&repo, &["checkout", "-q", "-b", "other"]);
    commit_file(&repo, "f.txt", "other\n");
    git(&repo, &["checkout", "-q", "main"]);
    write(&repo, "f.txt", "mine\n");
    fs::remove_dir_all(repo.join("d")).unwrap();
    write(&repo, "d", "p24 precious ignored notes\n");
    let root = repo.to_str().unwrap().to_string();
    let result = ctrlgit_core::ops::checkout_with_autostash(&root, "other", || {
        let out = common::git()
            .args(["checkout", "-q", "other"])
            .current_dir(&root)
            .output()
            .map_err(|e| AppError::General(e.to_string()))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(AppError::GitError(
                String::from_utf8_lossy(&out.stderr).to_string(),
            ))
        }
    });
    assert_eq!(
        read(&repo, "d").as_deref(),
        Some("p24 precious ignored notes\n"),
        "the ignored file 'd' was deleted by the autostash, saved nowhere: {result:?}"
    );
}

/// P25. Before the first commit, a tracked folder given as a row (`src`, its `src/a` staged) and
/// an untracked file in it that was not given (`src/notes.txt`): `git clean -fd src` after the
/// `rm --cached` deletes it too; with the bin on it must be in the bin (it was never handed).
#[test]
fn no_head_folder_row_cleans_untracked_not_given() {
    let _lock = BIN.lock().unwrap_or_else(|e| e.into_inner());
    ctrlgit_core::trash::set_discard_to_trash(true);
    let area = Area::new("probe_p25");
    let repo = area.0.join("repo");
    init(&repo);
    write(&repo, "src/a", "staged\n");
    git(&repo, &["add", "src/a"]);
    write(&repo, "src/notes.txt", "p25 untracked notes\n");
    let root = repo.to_str().unwrap();
    let result = ctrlgit_core::ops::discard_files(root, &["src".to_string()]);
    assert!(
        kept_or_binned(&repo, "src/notes.txt", "p25 untracked notes\n"),
        "an untracked file not given was deleted with no copy: {result:?}"
    );
}
