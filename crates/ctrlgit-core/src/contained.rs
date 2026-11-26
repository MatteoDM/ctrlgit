//! Files of the working tree read only when they are regular files inside the repository's
//! folder, for what a repository's own content asks to read (the images and links of a Markdown
//! preview, the file a diff or the file view shows, the editor's file and its save). A symbolic
//! link is resolved by hand, one link at a time, and each target checked against the folder
//! before it is looked at: a link to `/dev/zero` was read until memory ran out, a link to a file
//! outside the repository was shown, and on Windows a link to `\\host\share\x.png` would have
//! opened a connection to that host (review 2026-11-25, M10, and the counter-review of the
//! merge of its phases 7–9 for the diff's file view).

use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Why a file of the working tree is not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Nothing at that path.
    Missing,
    /// A folder.
    Folder,
    /// A device, a FIFO, a socket: not a file to read.
    NotRegular,
    /// The path, or a symbolic link on the way, leads out of the repository's folder.
    Outside,
    /// Larger than the bytes asked for at most.
    TooLarge(u64),
    /// It could not be read.
    Unreadable(String),
}

impl Refusal {
    /// The reason in a sentence, for `path`.
    pub fn describe(&self, path: &str) -> String {
        match self {
            Refusal::Missing => format!("{path} is not in the working tree"),
            Refusal::Folder => format!("{path} is a folder"),
            Refusal::NotRegular => format!("{path} is not a regular file"),
            Refusal::Outside => format!("{path} leads out of the repository (a symbolic link)"),
            Refusal::TooLarge(len) => format!("{path} is too large to show ({} MB)", len >> 20),
            Refusal::Unreadable(error) => format!("{path} could not be read: {error}"),
        }
    }
}

/// Symbolic links followed at most on the way to one file, as the kernel's `MAXSYMLINKS`.
const MAX_LINKS: usize = 40;

/// Where `path` (relative to `root`, `/`-separated) leads once its symbolic links are followed,
/// when that is a regular file inside `root`. No link target outside `root` is ever looked at.
pub fn regular_file_within(root: &str, path: &str) -> Result<PathBuf, Refusal> {
    metadata_within(root, path).map(|(full, _)| full)
}

/// [`regular_file_within`], with the file's metadata: its size and time, for a check of whether
/// it changed, without a probe of its own. One `lstat` per part of the path, as many as the
/// path has (a path with no link costs what one `metadata` did, plus one per folder above it).
pub fn metadata_within(root: &str, path: &str) -> Result<(PathBuf, std::fs::Metadata), Refusal> {
    let root = Path::new(root);
    // The folder as the system names it (with its own links followed), asked only when an
    // absolute link is met: its target may be written either way.
    let mut canonical: Option<Option<PathBuf>> = None;
    let mut pending: Vec<std::ffi::OsString> = Vec::new();
    push_front(&mut pending, Path::new(path.trim_start_matches('/')))?;
    let mut current = root.to_path_buf();
    // How deep inside `root` `current` is: a `..` at depth 0 leaves it.
    let mut depth = 0usize;
    let mut links = 0usize;
    // The metadata of `current`, when it was the last part looked at: not asked twice.
    let mut last: Option<std::fs::Metadata> = None;
    while let Some(part) = pending.pop() {
        if part == ".." {
            if depth == 0 {
                return Err(Refusal::Outside);
            }
            current.pop();
            depth -= 1;
            last = None;
            continue;
        }
        let next = current.join(&part);
        // `lstat`: a link is not followed.
        let meta = std::fs::symlink_metadata(&next).map_err(missing_or)?;
        if !meta.file_type().is_symlink() {
            current = next;
            depth += 1;
            last = Some(meta);
            continue;
        }
        links += 1;
        if links > MAX_LINKS {
            return Err(Refusal::Unreadable("too many symbolic links".to_string()));
        }
        let target = std::fs::read_link(&next).map_err(missing_or)?;
        if is_rooted(&target) {
            // Absolute: inside `root` as written, or as the system names it; never looked at
            // otherwise.
            let inside = match target.strip_prefix(root) {
                Ok(inside) => inside,
                Err(_) => {
                    // Without Windows' `\\?\` prefix, which a link's target never has.
                    let canonical = canonical
                        .get_or_insert_with(|| crate::git::discover::canonical_path(root).ok());
                    target
                        .strip_prefix(canonical.as_ref().ok_or(Refusal::Outside)?)
                        .map_err(|_| Refusal::Outside)?
                }
            }
            .to_path_buf();
            current = root.to_path_buf();
            depth = 0;
            push_front(&mut pending, &inside)?;
        } else {
            push_front(&mut pending, &target)?;
        }
        last = None;
    }
    let meta = match last {
        Some(meta) => meta,
        None => std::fs::symlink_metadata(&current).map_err(missing_or)?,
    };
    if meta.is_dir() {
        return Err(Refusal::Folder);
    }
    if !meta.is_file() {
        return Err(Refusal::NotRegular);
    }
    Ok((current, meta))
}

/// The bytes of the regular file `path` leads to inside `root` ([`regular_file_within`]), at
/// most `max_bytes`: never more is read, whatever the file's size says.
pub fn read_regular_file_within(
    root: &str,
    path: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, Refusal> {
    let (file, meta) = open_regular_file_within(root, path)?;
    if meta.len() > max_bytes {
        return Err(Refusal::TooLarge(meta.len()));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| Refusal::Unreadable(error.to_string()))?;
    if bytes.len() as u64 > max_bytes {
        return Err(Refusal::TooLarge(bytes.len() as u64));
    }
    Ok(bytes)
}

/// The regular file `path` leads to inside `root` ([`regular_file_within`]), opened for a read
/// that keeps its own limit (a scan in pieces), with the metadata of the file opened.
pub fn open_regular_file_within(
    root: &str,
    path: &str,
) -> Result<(std::fs::File, std::fs::Metadata), Refusal> {
    let full = regular_file_within(root, path)?;
    let file = std::fs::File::open(&full).map_err(missing_or)?;
    // The file opened, not a link put in its place since.
    let meta = file
        .metadata()
        .map_err(|error| Refusal::Unreadable(error.to_string()))?;
    if !meta.is_file() {
        return Err(Refusal::NotRegular);
    }
    Ok((file, meta))
}

fn missing_or(error: std::io::Error) -> Refusal {
    if error.kind() == std::io::ErrorKind::NotFound {
        Refusal::Missing
    } else {
        Refusal::Unreadable(error.to_string())
    }
}

/// Whether a link's target starts at a root of its own: `/x`, `C:\x`, `\\host\share`, `\x`.
fn is_rooted(target: &Path) -> bool {
    target.has_root()
        || target
            .components()
            .next()
            .is_some_and(|c| matches!(c, Component::Prefix(_)))
}

/// Puts `path`'s parts at the front of `pending` (a stack: its last item comes next). A relative
/// part with a drive (`C:x` on Windows) is refused: joined to a folder it replaces it.
fn push_front(pending: &mut Vec<std::ffi::OsString>, path: &Path) -> Result<(), Refusal> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(name) => parts.push(name.to_os_string()),
            Component::ParentDir => parts.push("..".into()),
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return Err(Refusal::Outside),
        }
    }
    pending.extend(parts.into_iter().rev());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit-contained-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("repo/assets")).unwrap();
        std::fs::canonicalize(dir).unwrap()
    }

    #[test]
    fn a_regular_file_inside_is_read_and_a_path_out_is_refused() {
        let dir = area("plain");
        let repo = dir.join("repo");
        std::fs::write(repo.join("assets/a.png"), b"png").unwrap();
        std::fs::write(dir.join("secret.png"), b"secret").unwrap();
        let root = repo.to_str().unwrap();
        assert_eq!(
            read_regular_file_within(root, "assets/a.png", 10).as_deref(),
            Ok(&b"png"[..])
        );
        assert_eq!(
            read_regular_file_within(root, "assets/../../secret.png", 10),
            Err(Refusal::Outside)
        );
        assert_eq!(
            read_regular_file_within(root, "assets", 10),
            Err(Refusal::Folder)
        );
        assert_eq!(
            read_regular_file_within(root, "nope.png", 10),
            Err(Refusal::Missing)
        );
        assert_eq!(
            read_regular_file_within(root, "assets/a.png", 2),
            Err(Refusal::TooLarge(3))
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_followed_only_while_they_stay_inside() {
        use std::os::unix::fs::symlink;
        let dir = area("links");
        let repo = dir.join("repo");
        std::fs::create_dir_all(repo.join("brand")).unwrap();
        std::fs::write(repo.join("brand/logo.png"), b"logo").unwrap();
        std::fs::write(dir.join("secret.png"), b"secret").unwrap();
        // Inside: relative, absolute, a chain, a folder link on the way.
        symlink("../brand/logo.png", repo.join("assets/rel.png")).unwrap();
        symlink(repo.join("brand/logo.png"), repo.join("assets/abs.png")).unwrap();
        symlink("rel.png", repo.join("assets/chain.png")).unwrap();
        symlink("../brand", repo.join("assets/brand")).unwrap();
        // Outside: relative, absolute, a chain through an inside link, a folder, a device,
        // a loop.
        symlink("../../secret.png", repo.join("assets/out.png")).unwrap();
        symlink(dir.join("secret.png"), repo.join("assets/outabs.png")).unwrap();
        symlink("out.png", repo.join("assets/outchain.png")).unwrap();
        symlink(&dir, repo.join("assets/up")).unwrap();
        symlink("/dev/zero", repo.join("assets/zero.png")).unwrap();
        symlink("loop.png", repo.join("assets/loop.png")).unwrap();
        let root = repo.to_str().unwrap();
        for inside in [
            "assets/rel.png",
            "assets/abs.png",
            "assets/chain.png",
            "assets/brand/logo.png",
        ] {
            assert_eq!(
                read_regular_file_within(root, inside, 100).as_deref(),
                Ok(&b"logo"[..]),
                "{inside}"
            );
        }
        for outside in [
            "assets/out.png",
            "assets/outabs.png",
            "assets/outchain.png",
            "assets/up/secret.png",
            "assets/zero.png",
        ] {
            assert_eq!(
                read_regular_file_within(root, outside, 100),
                Err(Refusal::Outside),
                "{outside}"
            );
        }
        assert!(matches!(
            read_regular_file_within(root, "assets/loop.png", 100),
            Err(Refusal::Unreadable(_))
        ));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A FIFO inside the repository is refused without being opened (an open would wait for a
    /// writer forever).
    #[cfg(unix)]
    #[test]
    fn a_fifo_inside_is_not_opened() {
        let dir = area("fifo");
        let repo = dir.join("repo");
        let fifo = repo.join("assets/pipe.png");
        let c_path = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o644) }, 0);
        std::os::unix::fs::symlink("pipe.png", repo.join("assets/to-pipe.png")).unwrap();
        let root = repo.to_str().unwrap();
        for path in ["assets/pipe.png", "assets/to-pipe.png"] {
            assert_eq!(
                read_regular_file_within(root, path, 100),
                Err(Refusal::NotRegular),
                "{path}"
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
