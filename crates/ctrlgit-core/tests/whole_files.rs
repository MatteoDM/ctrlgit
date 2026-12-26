//! The user's files are written whole or left as they were (`whole_files`): a write that fails for
//! want of room keeps the file of before and says so, and nothing in the sources writes one in
//! another way (EDITOR-3, CONFLICT-7, EDITOR-5 and EDITOR-6 of the search for lost work).
//!
//! No room is the largest file the process may write (`RLIMIT_FSIZE`, Unix), in a process of its
//! own: a disk cannot be filled in a test.

#![allow(non_snake_case)]

mod common;

use ctrlgit_core::ops;
use ctrlgit_core::whole_files;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(dir).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

impl Area {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_whole_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn repo(name: &str) -> (Self, PathBuf) {
        let area = Self::new(name);
        let repo = area.0.join("repo");
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "CtrlGit Test"),
            ("user.email", "test@example.invalid"),
            ("core.autocrlf", "false"),
        ] {
            git(&repo, &["config", key, value]);
        }
        fs::write(repo.join("a.txt"), "one\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "base"]);
        (area, repo)
    }
}

fn copies(repo: &Path) -> PathBuf {
    repo.join(".git/ctrlgit-saving")
}

#[test]
fn a_file_written_is_the_new_text_and_no_copy_is_left() {
    let (_area, repo) = Area::repo("write");
    let root = repo.to_str().unwrap();
    let file = repo.join("a.txt");
    for text in ["a much longer text than before\n", "s\n", ""] {
        whole_files::write(root, &file, text.as_bytes()).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
    }
    whole_files::write(root, &repo.join("new.txt"), b"new\n").unwrap();
    assert_eq!(fs::read_to_string(repo.join("new.txt")).unwrap(), "new\n");
    assert!(!copies(&repo).exists());
    assert!(whole_files::left(root).is_empty());
}

/// Its permissions, its other names and the link that leads to it are as they were.
#[cfg(unix)]
#[test]
fn editor_save__keeps_mode_and_links() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let (_area, repo) = Area::repo("mode");
    let file = repo.join("run.sh");
    fs::write(&file, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o750)).unwrap();
    fs::hard_link(&file, repo.join("twin")).unwrap();
    std::os::unix::fs::symlink("run.sh", repo.join("link")).unwrap();

    whole_files::write(repo.to_str().unwrap(), &repo.join("link"), b"echo hi\n").unwrap();

    let meta = fs::metadata(&file).unwrap();
    assert_eq!(
        (meta.permissions().mode() & 0o777, meta.nlink()),
        (0o750, 2)
    );
    assert_eq!(fs::read_to_string(repo.join("twin")).unwrap(), "echo hi\n");
    assert!(
        fs::symlink_metadata(repo.join("link"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

/// Another program reads the file and lets others write it: a file renamed over it is refused by
/// Windows, and its permissions would be lost.
#[cfg(windows)]
#[test]
fn editor_save__writes_a_file_another_program_reads() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_area, repo) = Area::repo("shared");
    let file = repo.join("a.txt");
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(&file)
        .unwrap();
    whole_files::write(repo.to_str().unwrap(), &file, b"saved\n").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "saved\n");
    whole_files::export(&file, b"exported\n").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "exported\n");
    drop(held);
    assert_eq!(fs::read_dir(&repo).unwrap().count(), 2, "nothing beside it");
}

/// The copies of a CtrlGit killed as it saved are found, never one of this process's.
#[test]
fn a_copy_left_by_another_process_is_found() {
    let (_area, repo) = Area::repo("left");
    fs::create_dir_all(copies(&repo)).unwrap();
    let left = copies(&repo).join("1-0-a.txt");
    fs::write(&left, "the text\n").unwrap();
    fs::write(
        copies(&repo).join(format!("{}-9-b.txt", std::process::id())),
        "being written\n",
    )
    .unwrap();
    assert_eq!(whole_files::left(repo.to_str().unwrap()), [left]);
}

#[test]
fn export_archive__refused_keeps_the_one_there() {
    let (area, repo) = Area::repo("archive");
    let root = repo.to_str().unwrap();
    let archive = area.0.join("release.zip");
    ops::export_archive(root, "HEAD", &archive, None).unwrap();
    let before = fs::read(&archive).unwrap();

    ops::export_archive(root, "no-such-branch", &archive, None).unwrap_err();

    assert_eq!(fs::read(&archive).unwrap(), before);
    ops::export_archive(root, "HEAD", &archive, Some("pre")).unwrap();
    assert_ne!(fs::read(&archive).unwrap(), before);
    assert_eq!(
        fs::read_dir(&area.0).unwrap().count(),
        2,
        "nothing beside it"
    );
}

#[test]
fn export_patch__in_a_folder_replaces_the_one_of_its_name() {
    let (area, repo) = Area::repo("patch");
    let out = area.0.join("out");
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("0001-base.patch"), "an older one\n").unwrap();

    let written = ops::export_commit_patch(repo.to_str().unwrap(), "HEAD", &out).unwrap();

    assert_eq!(written.file_name().unwrap(), "0001-base.patch");
    let text = fs::read_to_string(&written).unwrap();
    assert!(text.contains("Subject: [PATCH] base"), "{text}");
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
}

/// What a plain write does, it does too: through a link to a file not there yet, over a file in a folder
/// that takes no new one, with a name as long as they go; and not over a read-only file.
#[cfg(unix)]
#[test]
fn export_patch__where_a_plain_write_works_it_works_and_where_not_it_does_not() {
    use ctrlgit_core::whole_files::export;
    use std::os::unix::fs::PermissionsExt;
    let folder = std::env::temp_dir().join(format!("ctrlgit_export_{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("kept")).unwrap();
    let mode = |path: &Path, mode: u32| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };

    std::os::unix::fs::symlink(folder.join("there.patch"), folder.join("link")).unwrap();
    export(&folder.join("link"), b"new").unwrap();
    assert!(folder.join("link").symlink_metadata().unwrap().is_symlink());
    assert_eq!(fs::read(folder.join("there.patch")).unwrap(), b"new");

    std::os::unix::fs::symlink(folder.join("second"), folder.join("first")).unwrap();
    std::os::unix::fs::symlink("last.patch", folder.join("second")).unwrap();
    export(&folder.join("first"), b"new").unwrap();
    assert!(
        folder
            .join("second")
            .symlink_metadata()
            .unwrap()
            .is_symlink()
    );
    assert_eq!(fs::read(folder.join("last.patch")).unwrap(), b"new");

    let kept = folder.join("kept/f.patch");
    fs::write(&kept, "old").unwrap();
    mode(&folder.join("kept"), 0o555);
    let done = export(&kept, b"new");
    mode(&folder.join("kept"), 0o755);
    done.unwrap();
    assert_eq!(fs::read(&kept).unwrap(), b"new");

    let long = folder.join("n".repeat(255));
    export(&long, b"new").unwrap();
    export(&long, b"again").unwrap();
    assert_eq!(fs::read(&long).unwrap(), b"again");

    mode(&kept, 0o444);
    // The superuser writes it all the same.
    if fs::OpenOptions::new().write(true).open(&kept).is_err() {
        export(&kept, b"over it").unwrap_err();
        assert_eq!(fs::read(&kept).unwrap(), b"new");
    }
    let _ = fs::remove_dir_all(&folder);
}

/// Runs the test `name` of this file again in a process of its own, where no file may grow past
/// 8 KiB; true in that process.
#[cfg(unix)]
fn with_no_room(name: &str) -> bool {
    const NO_ROOM: &str = "CTRLGIT_TEST_NO_ROOM";
    if std::env::var_os(NO_ROOM).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env(NO_ROOM, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && said.contains("1 passed"),
            "{said}{}",
            String::from_utf8_lossy(&output.stderr)
        );
        return false;
    }
    true
}

#[cfg(unix)]
fn no_file_past_8_kib() {
    // SAFETY: plain values; the signal is ignored so that the write fails instead.
    unsafe {
        libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
        let limit = libc::rlimit {
            rlim_cur: 8192,
            rlim_max: libc::RLIM_INFINITY,
        };
        assert_eq!(libc::setrlimit(libc::RLIMIT_FSIZE, &limit), 0);
    }
}

#[cfg(unix)]
#[test]
fn editor_save__on_a_full_disk_keeps_the_file() {
    if !with_no_room("editor_save__on_a_full_disk_keeps_the_file") {
        return;
    }
    let (area, repo) = Area::repo("full");
    let root = repo.to_str().unwrap();
    let old = "MY WORK OF BEFORE\n".repeat(200);
    let new = "n".repeat(20_000);
    let file = repo.join("a.txt");
    fs::write(&file, &old).unwrap();
    // Out of any repository there is no copy first: its old bytes alone protect it.
    let outside = area.0.join("outside.txt");
    fs::write(&outside, &old).unwrap();
    no_file_past_8_kib();

    for (root, file) in [(root, &file), (area.0.to_str().unwrap(), &outside)] {
        let error = whole_files::write(root, file, new.as_bytes())
            .unwrap_err()
            .to_string();
        assert!(error.ends_with("The file is as it was."), "{error}");
        assert_eq!(fs::read_to_string(file).unwrap(), old);
    }
    assert!(!copies(&repo).exists());

    // A new file does not stay cut, and an export keeps the one there.
    whole_files::write(root, &repo.join("new.txt"), new.as_bytes()).unwrap_err();
    assert!(!repo.join("new.txt").exists());
    whole_files::export(&outside, new.as_bytes()).unwrap_err();
    assert_eq!(fs::read_to_string(&outside).unwrap(), old);
    assert_eq!(
        fs::read_dir(&area.0).unwrap().count(),
        2,
        "nothing beside it"
    );

    // With room again, the same save goes in.
    whole_files::write(root, &file, b"short\n").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "short\n");
}

/// CONFLICT-7: the file in conflict is as it was, and still in conflict.
#[cfg(unix)]
#[test]
fn conflict_save__on_a_full_disk_leaves_the_conflict() {
    if !with_no_room("conflict_save__on_a_full_disk_leaves_the_conflict") {
        return;
    }
    let (_area, repo) = Area::repo("conflict");
    let root = repo.to_str().unwrap();
    git(&repo, &["checkout", "-q", "-b", "side"]);
    fs::write(repo.join("a.txt"), "side\n").unwrap();
    git(&repo, &["commit", "-q", "-am", "side"]);
    git(&repo, &["checkout", "-q", "main"]);
    fs::write(repo.join("a.txt"), "main\n").unwrap();
    git(&repo, &["commit", "-q", "-am", "main"]);
    let _ = common::git()
        .args(["merge", "side"])
        .current_dir(&repo)
        .output()
        .unwrap();
    let before = fs::read_to_string(repo.join("a.txt")).unwrap();
    no_file_past_8_kib();

    let error = ops::save_conflict_resolution(root, "a.txt", &"r".repeat(20_000))
        .unwrap_err()
        .to_string();

    assert!(error.contains("The file is as it was."), "{error}");
    assert_eq!(fs::read_to_string(repo.join("a.txt")).unwrap(), before);
    assert_eq!(
        git(&repo, &["diff", "--name-only", "--diff-filter=U"]),
        "a.txt"
    );
}

/// `(file, lines, why)`: what writes a file without `whole_files`, none of them the user's.
const EXCEPTIONS: &[(&str, usize, &str)] = &[
    (
        "core/ai.rs",
        1,
        "the policy of an AI CLI, in a folder of its own",
    ),
    ("core/avatars.rs", 1, "the cache of the pictures"),
    (
        "core/config.rs",
        3,
        "the settings: a backup, and a file renamed over the old one",
    ),
    ("core/crash_log.rs", 1, "the crash log"),
    (
        "core/interactive_rebase.rs",
        5,
        "the files of a rebase, in the Git directory",
    ),
    (
        "core/mergetool.rs",
        1,
        "the versions an external merge tool reads, in a folder of its own",
    ),
    (
        "core/ops/leaving.rs",
        1,
        "a copy for the read, in a temporary folder",
    ),
    (
        "core/ops/operation.rs",
        7,
        "the files of a stopped operation, in the Git directory",
    ),
    ("core/ops/patch.rs", 1, "a copy of the index, for a read"),
    ("core/ops/remote.rs", 1, "a marker in the Git directory"),
    (
        "core/ops/reword.rs",
        2,
        "messages for git, in a temporary folder",
    ),
    (
        "core/ops/set_aside.rs",
        3,
        "the list of the files set aside, in the Git directory",
    ),
    (
        "core/ops/stash.rs",
        1,
        "the record of a stash applied, in the Git directory",
    ),
    (
        "core/ops/worktree.rs",
        2,
        "files copied into a worktree just made",
    ),
    (
        "core/remote_tags.rs",
        1,
        "what the remotes had, in CtrlGit's folder",
    ),
    ("core/whole_files.rs", 1, "the module itself"),
];

/// Every `.rs` file under `dir`.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read the sources").flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "e2e_tests") {
                sources(&path, out);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// `fs::write` and its like empty the file before they write it. A new action that writes a file of
/// the user's goes through `whole_files`; one of CtrlGit's or git's is counted here with its reason.
/// The files git writes for CtrlGit are not seen (`git archive --output`, `format-patch -o`).
#[test]
fn every_file_of_the_users_is_written_whole() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut found = std::collections::BTreeMap::<String, Vec<String>>::new();
    for name in ["core", "ui"] {
        let root = crates.join(format!("ctrlgit-{name}")).join("src");
        let mut files = Vec::new();
        sources(&root, &mut files);
        for file in files {
            let stem = file.file_stem().unwrap().to_string_lossy().into_owned();
            if stem == "tests" || stem.ends_with("_tests") || stem.starts_with("test_") {
                continue;
            }
            let text = fs::read_to_string(&file).expect("read a source");
            let lines: Vec<&str> = text.lines().collect();
            for (at, line) in lines.iter().enumerate() {
                let next = lines[at + 1..]
                    .iter()
                    .map(|next| next.trim_start())
                    .find(|next| !next.starts_with("#["))
                    .unwrap_or_default();
                if line.trim() == "#[cfg(test)]" && next.contains("mod ") && !next.ends_with(';') {
                    break;
                }
                let writes = [
                    "fs::write(",
                    "File::create(",
                    ".truncate(true)",
                    ".set_len(",
                    "fs::copy(",
                ]
                .iter()
                .any(|call| line.contains(call));
                if writes && !line.trim_start().starts_with("//") {
                    let path = file.strip_prefix(&root).unwrap().to_string_lossy();
                    found
                        .entry(format!("{name}/{}", path.replace('\\', "/")))
                        .or_default()
                        .push(format!("{}: {}", at + 1, line.trim()));
                }
            }
        }
    }
    let mut problems = Vec::new();
    for (file, lines) in &found {
        let allowed = EXCEPTIONS
            .iter()
            .find(|(name, _, _)| name == file)
            .map_or(0, |(_, count, _)| *count);
        if lines.len() != allowed {
            problems.push(format!(
                "{file}: {} (allowed {allowed})\n  {}",
                lines.len(),
                lines.join("\n  ")
            ));
        }
    }
    for (file, count, _) in EXCEPTIONS {
        if !found.contains_key(*file) {
            problems.push(format!("{file}: none, {count} allowed"));
        }
    }
    assert!(
        problems.is_empty(),
        "a file of the user's goes through `whole_files`; another is counted in EXCEPTIONS with its \
         reason:\n{}",
        problems.join("\n")
    );
}
