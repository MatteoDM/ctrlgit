//! `contained` on Windows (code review 2026-11-25, section 13, W2, and the roadmap's entry on
//! `contained` with other letter cases, 8.3 names and `subst` drives): a symbolic link of the
//! working tree is followed only while it stays inside the repository's folder, however that
//! folder is written, and a link out of it is never looked at, a share on another host least of
//! all (opening `\\host\share\x.png` connects to that host over SMB).
//!
//! The links are made as Git for Windows makes them with `core.symlinks=true`: with
//! `SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE`, which needs Developer Mode (or an
//! administrator). Without it the tests say they are skipped.
#![cfg(windows)]

mod common;

use ctrlgit_core::contained::{Refusal, read_regular_file_within};
use std::os::windows::fs::{symlink_dir, symlink_file};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A test's own folder, `<temp>/ctrlgit_contained_windows_<name>_<pid>/repository folder`,
/// with `brand/logo.png` inside it and `secret.png` next to it; removed when dropped.
struct Area {
    dir: PathBuf,
    repo: PathBuf,
}

impl Area {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit_contained_windows_{name}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        // A long name with a space: it has an 8.3 name where the volume makes them.
        let repo = dir.join("repository folder");
        std::fs::create_dir_all(repo.join("brand")).unwrap();
        std::fs::create_dir_all(repo.join("assets")).unwrap();
        std::fs::write(repo.join("brand/logo.png"), b"logo").unwrap();
        std::fs::write(dir.join("secret.png"), b"secret").unwrap();
        let dir = dunce(std::fs::canonicalize(&dir).unwrap());
        let repo = dir.join("repository folder");
        Self { dir, repo }
    }

    fn root(&self) -> &str {
        self.repo.to_str().unwrap()
    }

    /// Makes `assets/<name>` a link to `target`; false when links cannot be made here.
    fn link(&self, name: &str, target: impl AsRef<Path>) -> bool {
        match symlink_file(target, self.repo.join("assets").join(name)) {
            Ok(()) => true,
            Err(error) if error.raw_os_error() == Some(1314) => {
                eprintln!("skipped: symbolic links need Developer Mode here ({error})");
                false
            }
            Err(error) => panic!("link {name}: {error}"),
        }
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Without the `\\?\` prefix `canonicalize` puts, as a user and git write a path.
fn dunce(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path,
    }
}

/// Every letter of `path` in the other case.
fn swap_case(path: &Path) -> PathBuf {
    PathBuf::from(
        path.to_str()
            .unwrap()
            .chars()
            .map(|c| {
                if c.is_lowercase() {
                    c.to_ascii_uppercase()
                } else {
                    c.to_ascii_lowercase()
                }
            })
            .collect::<String>(),
    )
}

/// The 8.3 form of `path` (`cmd`'s `%~s`), when the volume made one for its folders.
fn short_name(path: &Path) -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new("cmd")
        .raw_arg(format!(
            "/d /c for %I in (\"{}\") do @echo %~sI",
            path.display()
        ))
        .output()
        .ok()?;
    let short = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success() && !short.is_empty() && Path::new(&short) != path)
        .then(|| PathBuf::from(short))
}

#[test]
fn an_absolute_link_inside_written_with_other_letter_cases_is_read() {
    let area = Area::new("case");
    let target = swap_case(&area.repo.join("brand").join("logo.png"));
    if !area.link("case.png", &target) {
        return;
    }
    assert_eq!(
        read_regular_file_within(area.root(), "assets/case.png", 100).as_deref(),
        Ok(&b"logo"[..]),
        "{}",
        target.display()
    );
    // The repository opened with its folder written in other letter cases, too.
    let root = swap_case(&area.repo);
    assert!(area.link("plain.png", area.repo.join("brand").join("logo.png")));
    assert_eq!(
        read_regular_file_within(root.to_str().unwrap(), "assets/plain.png", 100).as_deref(),
        Ok(&b"logo"[..])
    );
    // Still not out: the folder next to it in other letter cases.
    assert!(area.link("out.png", swap_case(&area.dir.join("secret.png"))));
    assert_eq!(
        read_regular_file_within(area.root(), "assets/out.png", 100),
        Err(Refusal::Outside)
    );
}

#[test]
fn an_absolute_link_inside_written_with_8_3_names_is_read() {
    let area = Area::new("short");
    let Some(short) = short_name(&area.repo) else {
        eprintln!("skipped: no 8.3 names on this volume");
        return;
    };
    if !area.link("short.png", short.join("brand").join("logo.png")) {
        return;
    }
    assert_eq!(
        read_regular_file_within(area.root(), "assets/short.png", 100).as_deref(),
        Ok(&b"logo"[..]),
        "{}",
        short.display()
    );
    // The repository opened by its 8.3 name, its link written in full.
    assert!(area.link("long.png", area.repo.join("brand").join("logo.png")));
    assert_eq!(
        read_regular_file_within(short.to_str().unwrap(), "assets/long.png", 100).as_deref(),
        Ok(&b"logo"[..])
    );
}

/// A part with a drive after the first (`brand/D:Cargo.toml`), in the path asked for or in a
/// link's target: joined to a folder, Windows' paths make it replace the folder, relative to
/// that drive's current folder (here the crate's, where `Cargo.toml` is), or a network drive's.
/// Refused as out, whatever it names.
#[test]
fn a_part_with_a_drive_never_leaves_the_folder() {
    let area = Area::new("drive_part");
    let here = std::env::current_dir().unwrap();
    let Some(std::path::Component::Prefix(prefix)) = here.components().next() else {
        return;
    };
    let std::path::Prefix::Disk(letter) = prefix.kind() else {
        eprintln!("skipped: the current folder is not on a drive letter");
        return;
    };
    let drive = format!("{}:", char::from(letter));
    assert!(here.join("Cargo.toml").is_file(), "{}", here.display());
    let asked = format!("brand/{drive}Cargo.toml");
    assert_eq!(
        read_regular_file_within(area.root(), &asked, 1 << 20).map(|bytes| bytes.len()),
        Err(Refusal::Outside),
        "{asked}"
    );
    if !area.link("drive.png", format!(r"..\brand\{drive}Cargo.toml")) {
        return;
    }
    assert_eq!(
        read_regular_file_within(area.root(), "assets/drive.png", 1 << 20).map(|bytes| bytes.len()),
        Err(Refusal::Outside)
    );
    // A stream of a file inside (`name:stream`) is refused the same way: git never checks out
    // a name with `:` on Windows.
    assert_eq!(
        read_regular_file_within(area.root(), "brand/logo.png:hidden", 100),
        Err(Refusal::Outside)
    );
}

/// A drive `subst` made for a folder (`subst X: <folder>`), taken away when dropped.
struct Subst {
    drive: String,
}

impl Subst {
    /// A free letter for `folder`; `None` when none could be made.
    fn new(folder: &Path) -> Option<Self> {
        // The drives in use, without a look at any of them (a network drive would reconnect).
        // SAFETY: no arguments.
        let present = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
        for letter in (b'M'..=b'Y').rev() {
            if present & (1 << (letter - b'A')) != 0 {
                continue;
            }
            let drive = format!("{}:", char::from(letter));
            let made = std::process::Command::new("subst")
                .arg(&drive)
                .arg(folder)
                .output()
                .ok()?;
            if made.status.success() {
                return Some(Self { drive });
            }
        }
        None
    }
}

impl Drop for Subst {
    fn drop(&mut self) {
        let _ = std::process::Command::new("subst")
            .args([self.drive.as_str(), "/d"])
            .output();
    }
}

#[test]
fn an_absolute_link_inside_written_through_a_subst_drive_is_read() {
    let area = Area::new("subst");
    let Some(subst) = Subst::new(&area.dir) else {
        eprintln!("skipped: no drive could be made with subst");
        return;
    };
    let through = PathBuf::from(format!(r"{}\repository folder", subst.drive));
    if !area.link("subst.png", through.join("brand").join("logo.png")) {
        return;
    }
    assert_eq!(
        read_regular_file_within(area.root(), "assets/subst.png", 100).as_deref(),
        Ok(&b"logo"[..]),
        "{}",
        through.display()
    );
    // The repository opened through the drive, its link written with the folder's own path.
    assert!(area.link("real.png", area.repo.join("brand").join("logo.png")));
    assert_eq!(
        read_regular_file_within(through.to_str().unwrap(), "assets/real.png", 100).as_deref(),
        Ok(&b"logo"[..])
    );
    // Out through the drive: still out.
    assert!(area.link(
        "out.png",
        PathBuf::from(format!(r"{}\secret.png", subst.drive))
    ));
    assert_eq!(
        read_regular_file_within(area.root(), "assets/out.png", 100),
        Err(Refusal::Outside)
    );
}

/// W2: a link to a share on another host is refused without a connection to it. The host is
/// one of TEST-NET-1 (RFC 5737), which never answers: a connection attempt would take the
/// SMB client's timeout, many seconds.
#[test]
fn a_link_to_a_share_is_refused_without_connecting() {
    let area = Area::new("unc");
    if !area.link("share.png", r"\\192.0.2.1\share\x.png") {
        return;
    }
    assert!(area.link("verbatim.png", r"\\?\UNC\192.0.2.1\share\x.png"));
    assert!(area.link("pipe.png", r"\\.\pipe\ctrlgit-contained"));
    assert!(area.link("outabs.png", area.dir.join("secret.png")));
    let verbatim_out = format!(r"\\?\{}", area.dir.join("secret.png").display());
    assert!(area.link("verbatim-out.png", &verbatim_out));
    for name in [
        "share.png",
        "verbatim.png",
        "pipe.png",
        "outabs.png",
        "verbatim-out.png",
    ] {
        let start = Instant::now();
        assert_eq!(
            read_regular_file_within(area.root(), &format!("assets/{name}"), 100),
            Err(Refusal::Outside),
            "{name}"
        );
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "{name}: {:?}, as long as a connection attempt",
            start.elapsed()
        );
    }
}

/// A junction (what `mklink /J` makes, and what an archive can carry) out of the folder is a
/// link like any other.
#[test]
fn a_junction_or_a_folder_link_out_is_refused() {
    let area = Area::new("junction");
    if !area.link("probe.png", "../brand/logo.png") {
        return;
    }
    let status = std::process::Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(area.repo.join("assets").join("up"))
        .arg(&area.dir)
        .output()
        .unwrap();
    assert!(status.status.success(), "{status:?}");
    symlink_dir(&area.dir, area.repo.join("assets").join("updir")).unwrap();
    for path in ["assets/up/secret.png", "assets/updir/secret.png"] {
        assert_eq!(
            read_regular_file_within(area.root(), path, 100),
            Err(Refusal::Outside),
            "{path}"
        );
    }
    assert_eq!(
        read_regular_file_within(area.root(), "assets/probe.png", 100).as_deref(),
        Ok(&b"logo"[..])
    );
}
