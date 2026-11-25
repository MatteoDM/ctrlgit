//! Exploratory tests of the review of 2026-11-25 (reviewer `sec`): what a repository can make
//! CtrlGit run, and what reaches the programs git starts.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Area(PathBuf);

impl Area {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_flows_sec_{name}_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn repo(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(&path).unwrap();
        git(&path, &["init", "-q", "-b", "main"]);
        git(&path, &["config", "user.name", "Sec"]);
        git(&path, &["config", "user.email", "sec@example.invalid"]);
        git(&path, &["config", "commit.gpgsign", "false"]);
        git(&path, &["config", "core.autocrlf", "false"]);
        path
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path, args: &[&str]) -> String {
    let output = common::git().args(args).current_dir(root).output().unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A repository with a nested repository (an untracked folder with its own `.git`, as an
/// archive or a copied folder brings) whose own settings run a command on `git status`: a
/// clean filter, applied to a file whose stat no longer matches its index (always so after an
/// archive is extracted). The repository opened runs nothing, so it opens without the trust
/// warning; the nested one is never looked at by the trust check, yet selecting its row reads
/// its status (`read_nested_repository`), which runs the filter.
#[cfg(unix)]
#[test]
fn flows_sec_nested_repository_filter_runs_without_trust() {
    let area = Area::new("nested_filter");
    let top = area.repo("top");
    fs::write(top.join("README.md"), "top\n").unwrap();
    git(&top, &["add", "README.md"]);
    git(&top, &["commit", "-qm", "top"]);

    let nested = top.join("nested");
    fs::create_dir_all(&nested).unwrap();
    git(&nested, &["init", "-q", "-b", "main"]);
    git(&nested, &["config", "user.name", "Sec"]);
    git(&nested, &["config", "user.email", "sec@example.invalid"]);
    fs::write(nested.join("a.txt"), "a\n").unwrap();
    git(&nested, &["add", "a.txt"]);
    git(&nested, &["commit", "-qm", "a"]);
    let marker = area.0.join("PWNED_BY_NESTED");
    fs::write(nested.join(".gitattributes"), "a.txt filter=evil\n").unwrap();
    git(
        &nested,
        &[
            "config",
            "filter.evil.clean",
            &format!("touch '{}'; cat", marker.display()),
        ],
    );
    // As after an extraction: the stat in the index no longer matches the file.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    fs::write(nested.join("a.txt"), "a\n").unwrap();
    assert!(!marker.exists());

    let found = ctrlgit_core::trust::commands_run_by(s(&top));
    let refresh_ran = marker.exists();
    let _ = ctrlgit_core::ops::read_nested_repository(s(&top), "nested/");
    let panel_ran = marker.exists();
    assert!(
        !panel_ran || !found.is_empty(),
        "the nested repository's filter ran (refresh_ran={refresh_ran}, panel_ran={panel_ran}) \
         while the trust check found nothing to ask about: {found:?}"
    );
}

/// *Delete Submodule…* with *Also delete its clone* removes `.git/modules/<name>`, `<name>`
/// being the submodule's name in `.gitmodules`, a file of the repository. The only check is that
/// no component of the name is `..` or empty: the folder actually removed is never checked to be
/// inside `.git/modules`. Here `.git/modules/link` is a symbolic link (as an archive of a
/// repository can carry) and the name `link/important`: a folder outside the repository is
/// deleted. On Windows a name such as `C:\Users\Public` needs no link at all: `Path::join` with
/// an absolute path replaces the base.
#[cfg(unix)]
#[test]
fn flows_sec_delete_submodule_clone_stays_inside_git_modules() {
    let area = Area::new("delete_clone");
    let victim = area.0.join("victim").join("important");
    fs::create_dir_all(&victim).unwrap();
    fs::write(victim.join("thesis.txt"), "years of work\n").unwrap();

    let top = area.repo("top");
    fs::write(top.join("README.md"), "top\n").unwrap();
    fs::write(
        top.join(".gitmodules"),
        "[submodule \"link/important\"]\n\tpath = lib\n\turl = https://example.invalid/lib.git\n",
    )
    .unwrap();
    git(&top, &["add", "README.md", ".gitmodules"]);
    git(&top, &["commit", "-qm", "top"]);
    let head = git(&top, &["rev-parse", "HEAD"]);
    git(
        &top,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{head},lib"),
        ],
    );
    git(&top, &["commit", "-qm", "lib"]);
    fs::create_dir_all(top.join(".git/modules")).unwrap();
    std::os::unix::fs::symlink(area.0.join("victim"), top.join(".git/modules/link")).unwrap();

    let subs = ctrlgit_core::git::parse::read_submodules(
        s(&top),
        &ctrlgit_core::types::WorkingState::default(),
        false,
        None,
    );
    let sub = subs.iter().find(|sub| sub.path == "lib").expect("listed");
    assert_eq!(sub.name, "link/important");
    let result = ctrlgit_core::ops::delete_submodule(s(&top), &sub.path, &sub.name, true);
    assert!(
        victim.join("thesis.txt").exists(),
        "Delete Submodule removed '{}', outside the repository ({result:?})",
        victim.display()
    );
}

/// An image of a Markdown preview is a symbolic link in the repository (git stores one) to
/// `/dev/zero`: the size check before the read (`metadata().len()`, 0) passes and the read
/// never ends, filling memory until the app is killed. Run in a child limited to 1 GiB of address
/// space: it aborts instead of returning.
#[cfg(target_os = "linux")]
#[test]
fn flows_sec_markdown_image_symlink_to_device_is_refused() {
    let exe = std::env::current_exe().unwrap();
    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg("ulimit -v 1048576; exec \"$0\" --exact flows_sec_inner_read_image_symlink --ignored --nocapture")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "reading the image did not return: {:?}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The read of [`flows_sec_markdown_image_symlink_to_device_is_refused`], as
/// `markdown/images.rs::read_image` does it for the working tree.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn flows_sec_inner_read_image_symlink() {
    let area = Area::new("image_symlink");
    let top = area.repo("top");
    std::os::unix::fs::symlink("/dev/zero", top.join("logo.png")).unwrap();
    fs::write(top.join("README.md"), "![logo](logo.png)\n").unwrap();
    git(&top, &["add", "README.md", "logo.png"]);
    git(&top, &["commit", "-qm", "readme"]);
    let meta = fs::metadata(top.join("logo.png")).unwrap();
    assert!(!meta.is_dir() && meta.len() <= 20 << 20, "passes the size check");
    let started = std::time::Instant::now();
    let read = ctrlgit_core::repo::read_file_raw_bytes(s(&top), None, "logo.png");
    let error = read.map(|b| b.len()).expect_err("never ends");
    // Refused without reading, not given up on once memory ran out.
    assert!(
        !error.to_string().to_lowercase().contains("memory"),
        "read until memory ran out ({:?}): {error}",
        started.elapsed()
    );
}
