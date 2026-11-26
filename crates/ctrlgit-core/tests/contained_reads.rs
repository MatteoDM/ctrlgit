//! What a repository's own content makes CtrlGit read from the working tree (the images and
//! links of a Markdown preview, the file a diff or the file view shows): only regular files
//! inside the repository's folder (review 2026-11-25, M10, and the counter-review of its phases
//! 7–9). Symbolic links on Unix; the same reads on Windows are checked by `contained`'s own tests
//! and by hand (the review's section 13, W2).
#![cfg(unix)]

mod common;

use std::fs;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("ctrlgit_contained_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::canonicalize(root).unwrap()
}

fn git(root: &std::path::Path, args: &[&str]) {
    let output = common::git().args(args).current_dir(root).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(target_os = "linux")]
/// The variable that makes [`a_markdown_image_symlinked_to_a_device_is_refused`]'s child read.
const CHILD: &str = "CTRLGIT_CONTAINED_READ_CHILD";

/// An image of a Markdown preview is a symbolic link in the repository (git stores one) to
/// `/dev/zero`: the size check before the read (`metadata().len()`, 0) passed and the read never
/// ended, filling memory until the app was killed. Read in a child limited to 1 GiB of address
/// space: it aborted instead of returning.
#[cfg(target_os = "linux")]
#[test]
fn a_markdown_image_symlinked_to_a_device_is_refused() {
    if std::env::var_os(CHILD).is_some() {
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg("ulimit -v 1048576; exec \"$0\" --exact read_of_an_image_symlinked_to_a_device --nocapture")
        .arg(&exe)
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "reading the image did not return: {:?}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    ran_one_test(&output);
}

/// A child given a name that matches no test runs nothing and still succeeds.
#[cfg(target_os = "linux")]
fn ran_one_test(output: &std::process::Output) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("running 1 test"),
        "the child ran no test:\n{stdout}"
    );
}

/// The read of [`a_markdown_image_symlinked_to_a_device_is_refused`], as the preview does it
/// for an image of the working tree; passes at once outside that child.
#[cfg(target_os = "linux")]
#[test]
fn read_of_an_image_symlinked_to_a_device() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let area = scratch("device");
    let top = area.join("top");
    fs::create_dir_all(&top).unwrap();
    git(&top, &["init", "-q", "-b", "main"]);
    std::os::unix::fs::symlink("/dev/zero", top.join("logo.png")).unwrap();
    fs::write(top.join("README.md"), "![logo](logo.png)\n").unwrap();
    let read = ctrlgit_core::contained::read_regular_file_within(
        top.to_str().unwrap(),
        "logo.png",
        20 << 20,
    );
    let _ = fs::remove_dir_all(&area);
    assert_eq!(
        read.map(|bytes| bytes.len()),
        Err(ctrlgit_core::contained::Refusal::Outside),
        "refused without reading"
    );
}

/// A link to a file outside the repository is refused, a link to one inside is read; a file
/// larger than asked for is not read past the limit.
#[cfg(unix)]
#[test]
fn links_out_of_the_repository_are_refused_and_links_inside_are_read() {
    use ctrlgit_core::contained::{Refusal, read_regular_file_within};
    let area = scratch("links");
    let top = area.join("top");
    fs::create_dir_all(top.join("assets")).unwrap();
    fs::write(area.join("private.png"), b"private").unwrap();
    fs::write(top.join("logo.png"), b"logo").unwrap();
    std::os::unix::fs::symlink(area.join("private.png"), top.join("assets/out.png")).unwrap();
    std::os::unix::fs::symlink("../logo.png", top.join("assets/in.png")).unwrap();
    let root = top.to_str().unwrap();
    let out = read_regular_file_within(root, "assets/out.png", 1 << 20);
    let inside = read_regular_file_within(root, "assets/in.png", 1 << 20);
    let large = read_regular_file_within(root, "logo.png", 3);
    let _ = fs::remove_dir_all(&area);
    assert_eq!(out, Err(Refusal::Outside));
    assert_eq!(inside.as_deref(), Ok(&b"logo"[..]));
    assert_eq!(large, Err(Refusal::TooLarge(4)));
}

/// A repository whose `README.md` and `logo.png` are committed as symbolic links to files inside
/// it (`a.md`, `brand/logo.png`), as git stores them (mode `120000`).
fn linked_repo(area: &std::path::Path) -> PathBuf {
    let top = area.join("top");
    fs::create_dir_all(top.join("brand")).unwrap();
    git(&top, &["init", "-q", "-b", "main"]);
    git(&top, &["config", "user.name", "CtrlGit Test"]);
    git(&top, &["config", "user.email", "test@example.invalid"]);
    git(&top, &["config", "core.autocrlf", "false"]);
    fs::write(top.join("a.md"), "# A\n").unwrap();
    fs::write(top.join("b.md"), "# B\n").unwrap();
    fs::write(top.join("brand/logo.png"), b"logo").unwrap();
    fs::write(top.join("brand/other.png"), b"other").unwrap();
    std::os::unix::fs::symlink("a.md", top.join("README.md")).unwrap();
    std::os::unix::fs::symlink("brand/logo.png", top.join("logo.png")).unwrap();
    git(&top, &["add", "-A"]);
    git(&top, &["commit", "-qm", "links"]);
    top
}

/// `README.md` and `logo.png` pointed elsewhere in the working tree: unstaged changes.
fn relink(top: &std::path::Path, readme: &std::path::Path, logo: &std::path::Path) {
    for (name, target) in [("README.md", readme), ("logo.png", logo)] {
        fs::remove_file(top.join(name)).unwrap();
        std::os::unix::fs::symlink(target, top.join(name)).unwrap();
    }
}

fn unstaged(path: &str) -> ctrlgit_core::FileChange {
    ctrlgit_core::FileChange {
        status: "M".into(),
        path: path.into(),
        old_path: None,
    }
}

#[cfg(target_os = "linux")]
/// The variable that makes [`working_tree_files_linked_to_a_device_are_refused`]'s child read.
const DEVICE_CHILD: &str = "CTRLGIT_LINKED_DEVICE_CHILD";

/// A tracked file of the working tree is a symbolic link to `/dev/zero` (counter-review of the
/// merge of phases 7–9, High): its size is 0, so every size check passed, and the file view,
/// the image diff and the blame read it until memory ran out. Read in a child limited to 1 GiB
/// of address space: it aborted instead of returning.
#[cfg(target_os = "linux")]
#[test]
fn working_tree_files_linked_to_a_device_are_refused() {
    if std::env::var_os(DEVICE_CHILD).is_some() {
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let started = std::time::Instant::now();
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg("ulimit -v 1048576; exec \"$0\" --exact reads_of_working_tree_files_linked_to_a_device --nocapture")
        .arg(&exe)
        .env(DEVICE_CHILD, "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "the reads did not return: {:?}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    ran_one_test(&output);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "the reads took {:?}",
        started.elapsed()
    );
}

/// The reads of [`working_tree_files_linked_to_a_device_are_refused`]; passes at once outside
/// that child.
#[cfg(target_os = "linux")]
#[test]
fn reads_of_working_tree_files_linked_to_a_device() {
    if std::env::var_os(DEVICE_CHILD).is_none() {
        return;
    }
    let area = scratch("linked_device");
    let top = linked_repo(&area);
    let zero = std::path::Path::new("/dev/zero");
    relink(&top, zero, zero);
    let root = top.to_str().unwrap();
    let source = ctrlgit_core::DiffSource::Unstaged;
    let bytes = ctrlgit_core::ops::get_file_bytes(root, "README.md");
    let raw = ctrlgit_core::read_file_raw_bytes(root, None, "logo.png");
    let image = ctrlgit_core::read_file_image_raw_bytes(root, "logo.png");
    let (old, new) = ctrlgit_core::read_diff_images_raw_bytes(root, &source, &unstaged("logo.png"));
    let size = ctrlgit_core::ops::change_diff_size(root, &source, &unstaged("README.md"));
    let blame = ctrlgit_core::ops::get_file_blame(root, "README.md").map(|b| b.content);
    let _ = fs::remove_dir_all(&area);
    let bytes = bytes.expect_err("the file view refuses it");
    assert!(bytes.to_string().contains("README.md"), "{bytes}");
    assert!(raw.is_err(), "the image is refused");
    assert_eq!(image, None, "nor shown as HEAD's link");
    assert_eq!(
        old.as_deref(),
        Some(&b"brand/logo.png"[..]),
        "the index's link"
    );
    assert_eq!(new, None, "the working tree's side is refused");
    assert_eq!(size, None, "no size read through the link");
    // What `git blame` shows: the link's target, git's content of a symbolic link.
    assert_eq!(blame.unwrap(), vec!["/dev/zero".to_string()]);
}

/// Links to files outside the repository are not read by the file view, the image diff, the
/// diff's size check or the blame; links to files inside are (Matteo's choice in phase 9), and
/// the blame shows the link as git does.
#[test]
fn working_tree_files_linked_out_of_the_repository_are_refused_and_links_inside_are_read() {
    let area = scratch("linked_out");
    fs::write(area.join("secret.md"), "# Secret\n").unwrap();
    fs::write(area.join("private.png"), b"private").unwrap();
    let top = linked_repo(&area);
    let root = top.to_str().unwrap().to_string();
    let source = ctrlgit_core::DiffSource::Unstaged;
    let read_all = |root: &str| {
        (
            ctrlgit_core::ops::get_file_bytes(root, "README.md").map_err(|e| e.to_string()),
            ctrlgit_core::read_file_raw_bytes(root, None, "logo.png").map_err(|e| e.to_string()),
            ctrlgit_core::read_file_image_raw_bytes(root, "logo.png"),
            ctrlgit_core::read_diff_images_raw_bytes(root, &source, &unstaged("logo.png")).1,
            ctrlgit_core::ops::change_diff_size(root, &source, &unstaged("README.md")),
            ctrlgit_core::ops::get_file_blame(root, "README.md")
                .map(|b| b.content)
                .unwrap(),
        )
    };
    relink(&top, &area.join("secret.md"), &area.join("private.png"));
    let (bytes, raw, image, new, size, blame) = read_all(&root);
    // Relative links out, through `..`.
    relink(
        &top,
        std::path::Path::new("../secret.md"),
        std::path::Path::new("../private.png"),
    );
    let relative = read_all(&root);
    relink(
        &top,
        std::path::Path::new("b.md"),
        std::path::Path::new("brand/other.png"),
    );
    let inside = read_all(&root);
    let _ = fs::remove_dir_all(&area);

    let bytes = bytes.expect_err("the file view refuses a file outside");
    assert!(bytes.contains("out of the repository"), "{bytes}");
    assert!(raw.is_err(), "{raw:?}");
    assert_eq!(image, None);
    assert_eq!(new, None);
    assert_eq!(size, None);
    assert_eq!(
        blame,
        vec![area.join("secret.md").to_str().unwrap().to_string()]
    );

    assert!(relative.0.is_err(), "{:?}", relative.0);
    assert!(relative.1.is_err(), "{:?}", relative.1);
    assert_eq!((relative.2, relative.3, relative.4), (None, None, None));
    assert_eq!(relative.5, vec!["../secret.md".to_string()]);

    assert_eq!(inside.0.as_deref(), Ok(&b"# B\n"[..]));
    assert_eq!(inside.1.as_deref(), Ok(&b"other"[..]));
    assert_eq!(inside.2.as_deref(), Some(&b"other"[..]));
    assert_eq!(inside.3.as_deref(), Some(&b"other"[..]));
    assert_eq!(inside.4, Some(4));
    assert_eq!(inside.5, vec!["b.md".to_string()]);
}
