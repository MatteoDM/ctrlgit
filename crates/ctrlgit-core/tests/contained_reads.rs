//! What a repository's own content makes CtrlGit read from the working tree (the images and
//! links of a Markdown preview): only regular files inside the repository's folder (review
//! 2026-11-25, M10). Symbolic links on Unix; the same reads on Windows are checked by
//! `contained`'s own tests and by hand (the review's section 13, W2).
#![cfg(unix)]

#[cfg(target_os = "linux")]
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

#[cfg(target_os = "linux")]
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
