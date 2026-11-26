//! What the conflict actions read from the working tree (review 2026-11-25, the roadmap entry
//! "Le azioni sui conflitti leggono i file della working tree seguendo i symlink"): *Mark
//! Resolved*, the check after an external merge tool, the conflict editor and its save never
//! read through a symbolic link (git stages the link itself), never read a device or a FIFO, and
//! never hold a huge file whole. A conflicted symbolic link is resolved by keeping a side, as
//! `git mergetool` asks (Matteo's choice, 26/11/2026).
#![cfg(unix)]

mod common;

use ctrlgit_core::ops::{
    get_conflict_versions, mark_conflict_resolved, mark_conflicts_resolved,
    mark_conflicts_resolved_with_markers, resolve_conflict_with_side,
};
use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "ctrlgit_conflict_links_{name}_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::canonicalize(root).unwrap()
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(root).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A repository in `area/top` in the middle of a merge where each of `files` is in conflict.
fn conflicted(area: &Path, files: &[&str]) -> PathBuf {
    let top = area.join("top");
    fs::create_dir_all(&top).unwrap();
    git(&top, &["init", "-q", "-b", "main"]);
    git(&top, &["config", "user.name", "CtrlGit Test"]);
    git(&top, &["config", "user.email", "ctrlgit@example.invalid"]);
    git(&top, &["config", "core.autocrlf", "false"]);
    git(&top, &["config", "rerere.enabled", "false"]);
    let write = |text: &str| {
        for file in files {
            fs::write(top.join(file), text).unwrap();
        }
    };
    write("base\n");
    git(&top, &["add", "."]);
    git(&top, &["commit", "-qm", "base"]);
    git(&top, &["checkout", "-qb", "incoming"]);
    write("incoming\n");
    git(&top, &["commit", "-qam", "incoming"]);
    git(&top, &["checkout", "-q", "main"]);
    write("current\n");
    git(&top, &["commit", "-qam", "current"]);
    let merge = common::git()
        .args(["merge", "incoming"])
        .current_dir(&top)
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge stops at the conflicts");
    top
}

/// `git ls-files -s` of `path`: `<mode> <id> <stage>\t<path>` lines.
fn staged(top: &Path, path: &str) -> String {
    git(top, &["ls-files", "-s", "--", path])
}

/// The blob `git` stored for `path` at stage 0.
fn staged_blob(top: &Path, path: &str) -> String {
    git(top, &["cat-file", "-p", &format!(":0:{path}")])
}

fn replace_with_link(top: &Path, path: &str, target: &str) {
    fs::remove_file(top.join(path)).unwrap();
    std::os::unix::fs::symlink(target, top.join(path)).unwrap();
}

/// The variable that makes [`conflict_actions_never_read_a_device_a_fifo_or_a_huge_file`]'s
/// child run.
#[cfg(target_os = "linux")]
const CHILD: &str = "CTRLGIT_CONFLICT_LINKS_CHILD";

/// A conflicted file is replaced by a link to `/dev/zero`, a FIFO, or a sparse file larger than
/// memory: *Mark Resolved* read the link's target until memory ran out, blocked on the FIFO
/// forever, and the conflict editor and its save read the huge file whole. Run in a child
/// limited to 1 GiB of address space and killed after two minutes: it aborted or hung instead
/// of returning.
#[cfg(target_os = "linux")]
#[test]
fn conflict_actions_never_read_a_device_a_fifo_or_a_huge_file() {
    if std::env::var_os(CHILD).is_some() {
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let logs = scratch("device_logs");
    let (out, err) = (logs.join("stdout"), logs.join("stderr"));
    let started = std::time::Instant::now();
    let mut child = std::process::Command::new("sh")
        .arg("-c")
        .arg("ulimit -v 1048576; exec \"$0\" --exact conflict_reads_of_a_device_a_fifo_and_a_huge_file --nocapture")
        .arg(&exe)
        .env(CHILD, "1")
        // To files: a pipe nobody reads while the child runs would stop it once full.
        .stdout(fs::File::create(&out).unwrap())
        .stderr(fs::File::create(&err).unwrap())
        .spawn()
        .unwrap();
    let limit = std::time::Duration::from_secs(120);
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > limit {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let status = child.wait().unwrap();
    let stdout = fs::read_to_string(&out).unwrap_or_default();
    let stderr = fs::read_to_string(&err).unwrap_or_default();
    let _ = fs::remove_dir_all(&logs);
    // The child's repository, with its sparse files, whatever became of the child.
    let _ = fs::remove_dir_all(
        std::env::temp_dir().join(format!("ctrlgit_conflict_links_device_{}", child.id())),
    );
    assert!(
        status.success(),
        "the conflict actions did not return ({status:?} after {:?}):\n{stderr}",
        started.elapsed(),
    );
    assert!(
        stdout.contains("running 1 test"),
        "the child ran no test:\n{stdout}"
    );
}

/// The actions of [`conflict_actions_never_read_a_device_a_fifo_or_a_huge_file`]; passes at
/// once outside that child.
#[cfg(target_os = "linux")]
#[test]
fn conflict_reads_of_a_device_a_fifo_and_a_huge_file() {
    use ctrlgit_core::mergetool::{WorkingFileMarkers, run_merge_tool, working_file_markers};
    use ctrlgit_core::ops::save_conflict_resolution;
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let area = scratch("device");
    let top = conflicted(
        &area,
        &["zero.txt", "tool.txt", "fifo.txt", "huge.txt", "saved.txt"],
    );
    let root = top.to_str().unwrap();
    replace_with_link(&top, "zero.txt", "/dev/zero");
    replace_with_link(&top, "tool.txt", "/dev/zero");
    fs::remove_file(top.join("fifo.txt")).unwrap();
    let mkfifo = std::process::Command::new("mkfifo")
        .arg(top.join("fifo.txt"))
        .status()
        .unwrap();
    assert!(mkfifo.success(), "a FIFO");
    // Sparse: 1.5 GiB of zeros that take no room on disk, more than the child may map.
    for huge in ["huge.txt", "saved.txt"] {
        fs::File::create(top.join(huge))
            .unwrap()
            .set_len(3 << 29)
            .unwrap();
    }

    // A link is staged as the link, without a look at what it leads to.
    mark_conflict_resolved(root, "zero.txt").expect("the link is staged");
    let zero = staged(&top, "zero.txt");
    assert!(zero.starts_with("120000 ") && zero.contains("\t"), "{zero}");
    assert_eq!(staged_blob(&top, "zero.txt"), "/dev/zero");

    // The merge tool is not run on a link: it would write through it.
    let tool = run_merge_tool(root, "tool.txt", "true $MERGED").expect_err("refused");
    assert!(tool.to_string().contains("symbolic link"), "{tool}");

    // A FIFO is not opened.
    let error = mark_conflict_resolved(root, "fifo.txt").expect_err("not a file");
    assert!(error.to_string().contains("not a regular file"), "{error}");

    // A file larger than git merges as text is not looked at, and the editor does not take it.
    assert_eq!(
        working_file_markers(root, "huge.txt"),
        WorkingFileMarkers::NotLooked
    );
    let versions = get_conflict_versions(root, "huge.txt").expect("the versions");
    assert_eq!(versions.working, None);
    let why = versions.working_error.expect("why the file is not shown");
    assert!(why.contains("too large"), "{why}");

    // The editor's save writes over it, without reading it for its line endings.
    save_conflict_resolution(root, "saved.txt", "resolved\n").expect("saved and staged");
    assert_eq!(staged_blob(&top, "saved.txt"), "resolved\n");

    let _ = fs::remove_dir_all(&area);
}

/// A conflicted file replaced by a link to a file outside the repository that has conflict
/// markers: *Mark Resolved* read the file out there and refused for its markers; git stages the
/// link, so it is staged, unread.
#[test]
fn a_conflict_replaced_by_a_link_out_of_the_repository_is_staged_as_the_link() {
    let area = scratch("link_out");
    let top = conflicted(&area, &["a.txt", "b.txt"]);
    let root = top.to_str().unwrap();
    let outside = area.join("outside.txt");
    fs::write(
        &outside,
        "<<<<<<< HEAD\nmine\n=======\ntheirs\n>>>>>>> topic\n",
    )
    .unwrap();
    replace_with_link(&top, "a.txt", outside.to_str().unwrap());
    replace_with_link(&top, "b.txt", "../outside.txt");

    let single = mark_conflict_resolved(root, "a.txt");
    let batch = mark_conflicts_resolved(root, &["b.txt".to_string()]);
    let (a, b) = (staged(&top, "a.txt"), staged(&top, "b.txt"));
    let (a_blob, b_blob) = (staged_blob(&top, "a.txt"), staged_blob(&top, "b.txt"));
    let _ = fs::remove_dir_all(&area);
    single.expect("staged");
    assert!(batch.is_empty(), "{batch:?}");
    assert!(
        a.starts_with("120000 ") && a.ends_with(" 0\ta.txt\n"),
        "{a}"
    );
    assert!(
        b.starts_with("120000 ") && b.ends_with(" 0\tb.txt\n"),
        "{b}"
    );
    assert_eq!(a_blob, outside.to_str().unwrap());
    assert_eq!(b_blob, "../outside.txt");
}

/// A conflicted file replaced by a link to nothing: the read of its target failed with "not
/// found" and the file was staged as deleted (`git rm`); `git add` stages the link.
#[test]
fn a_conflict_replaced_by_a_dangling_link_is_staged_as_the_link_not_as_deleted() {
    let area = scratch("dangling");
    let top = conflicted(&area, &["a.txt", "b.txt", "c.txt"]);
    let root = top.to_str().unwrap();
    for path in ["a.txt", "b.txt", "c.txt"] {
        replace_with_link(&top, path, "nowhere.txt");
    }
    let single = mark_conflict_resolved(root, "a.txt");
    let batch = mark_conflicts_resolved(root, &["b.txt".to_string()]);
    let anyway = mark_conflicts_resolved_with_markers(root, &["c.txt".to_string()]);
    let listed: Vec<String> = ["a.txt", "b.txt", "c.txt"]
        .iter()
        .map(|path| staged(&top, path))
        .collect();
    let _ = fs::remove_dir_all(&area);
    single.expect("staged");
    assert!(
        batch.is_empty() && anyway.is_empty(),
        "{batch:?} {anyway:?}"
    );
    for (path, line) in ["a.txt", "b.txt", "c.txt"].iter().zip(&listed) {
        assert!(
            line.starts_with("120000 ") && line.ends_with(&format!(" 0\t{path}\n")),
            "{path}: {line:?}"
        );
    }
}

/// A conflict of symbolic links (each side moved the link elsewhere): the merge tool would merge
/// the targets as text and write the result through the link, to a file outside the repository
/// here; it is refused, as `git mergetool` asks for a side instead, and a side is kept as a link.
#[test]
fn a_conflict_of_symbolic_links_is_resolved_with_a_side_not_a_merge_tool() {
    let area = scratch("link_conflict");
    let top = area.join("top");
    fs::create_dir_all(&top).unwrap();
    git(&top, &["init", "-q", "-b", "main"]);
    git(&top, &["config", "user.name", "CtrlGit Test"]);
    git(&top, &["config", "user.email", "ctrlgit@example.invalid"]);
    let outside = area.join("outside.txt");
    fs::write(&outside, "outside\n").unwrap();
    std::os::unix::fs::symlink("base.txt", top.join("link")).unwrap();
    git(&top, &["add", "link"]);
    git(&top, &["commit", "-qm", "base"]);
    git(&top, &["checkout", "-qb", "incoming"]);
    replace_with_link(&top, "link", "incoming.txt");
    git(&top, &["commit", "-qam", "incoming"]);
    git(&top, &["checkout", "-q", "main"]);
    replace_with_link(&top, "link", "../outside.txt");
    git(&top, &["commit", "-qam", "current"]);
    let merge = common::git()
        .args(["merge", "incoming"])
        .current_dir(&top)
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the links conflict");
    let root = top.to_str().unwrap();

    let tool = ctrlgit_core::mergetool::run_merge_tool(
        root,
        "link",
        r#"sh -c 'echo merged > "$1"' tool $MERGED"#,
    );
    let outside_after = fs::read_to_string(&outside).unwrap();
    let versions = get_conflict_versions(root, "link").expect("the versions");
    let kept = resolve_conflict_with_side(root, "link", false);
    let target = fs::read_link(top.join("link"));
    let line = staged(&top, "link");
    let _ = fs::remove_dir_all(&area);

    let tool = tool.expect_err("no merge tool on links");
    assert!(tool.to_string().contains("symbolic link"), "{tool}");
    assert_eq!(
        outside_after, "outside\n",
        "nothing written through the link"
    );
    assert!(versions.symbolic_link, "the editor offers no merge tool");
    let why = versions
        .working_error
        .expect("the editor says it is a link");
    assert!(why.contains("symbolic link"), "{why}");
    kept.expect("the incoming side kept");
    assert_eq!(target.unwrap(), PathBuf::from("incoming.txt"));
    assert!(
        line.starts_with("120000 ") && line.ends_with(" 0\tlink\n"),
        "{line}"
    );
}
