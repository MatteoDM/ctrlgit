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
    /// The reason alone, for a sentence that names the file by itself.
    pub(crate) fn why(&self) -> String {
        match self {
            Refusal::Missing => "it is not there".to_string(),
            Refusal::Folder => "it is a folder".to_string(),
            Refusal::NotRegular => "it is not a regular file".to_string(),
            Refusal::Outside => "it leads out of the repository".to_string(),
            Refusal::TooLarge(len) => format!("it is too large, {} MB", len >> 20),
            Refusal::Unreadable(error) => error.clone(),
        }
    }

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
    crate::git::exec::disk_read("a file of the working tree looked at", || walk(root, path))
}

/// [`metadata_within`], not counted: for the reads that count themselves.
fn walk(root: &str, path: &str) -> Result<(PathBuf, std::fs::Metadata), Refusal> {
    let root = Path::new(root);
    // The names of the folder an absolute link may write it with, asked only when one is met.
    let mut names = RootNames::new(root);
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
            // Absolute: inside `root` by one of its names; never looked at otherwise.
            let inside = names.inside(&target).ok_or(Refusal::Outside)?;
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
///
/// The walk looks at each part of the path, then the file is opened by its path: a process that
/// puts a link or a FIFO in the place of a part in between is never followed nor waited on. The
/// last part is opened without following a link (`O_NOFOLLOW`; on Windows the link itself,
/// `FILE_FLAG_OPEN_REPARSE_POINT`, then refused as not a regular file) and without waiting for a
/// FIFO's writer (`O_NONBLOCK`, taken off once the file is known to be a regular one); on Unix a
/// folder of the path swapped for a link is told by the file opened not being the one the walk
/// found (its device and inode), and nothing of it is read. Such a swap is taken for an editor's
/// save (a new file renamed in place) and the walk made once more; a second one is refused.
pub fn open_regular_file_within(
    root: &str,
    path: &str,
) -> Result<(std::fs::File, std::fs::Metadata), Refusal> {
    crate::git::exec::disk_read("a file of the working tree opened", || {
        open_walk(root, path)
    })
}

/// [`open_regular_file_within`], not counted.
fn open_walk(root: &str, path: &str) -> Result<(std::fs::File, std::fs::Metadata), Refusal> {
    let mut attempts = 0;
    loop {
        attempts += 1;
        let (full, walked) = walk(root, path)?;
        match open_walked(&full, &walked) {
            Ok(Some(opened)) => return Ok(opened),
            Ok(None) => {}
            // What the walk found is gone, or a link or a folder now (a checkout that put a link
            // in its place): the walk, made again, says what it is now.
            Err(Refusal::NotRegular | Refusal::Folder | Refusal::Missing) if attempts == 1 => {
                continue;
            }
            Err(refusal) => return Err(refusal),
        }
        if attempts == 2 {
            return Err(Refusal::Unreadable(
                "it changed while it was opened".to_string(),
            ));
        }
    }
}

/// [`open_regular_file_within`] for writing (the editor's *Save*): the file the walk found, never
/// a link put in its place since nor a file outside reached through a folder swapped for a link
/// (on Unix), and never a FIFO, which would block the thread until someone reads it (code review
/// 2026-11-26, merge of wave 1, phase 6's remainder). Opened without truncating it: the caller
/// goes through `whole_files::overwrite`, which never empties it. On Windows the last part is opened without
/// following a link, as for reading.
pub fn open_regular_file_within_to_write(root: &str, path: &str) -> Result<std::fs::File, Refusal> {
    let (full, walked) = metadata_within(root, path)?;
    let mut options = std::fs::OpenOptions::new();
    // Read too: what it held comes back when the write fails (`whole_files::overwrite`).
    options.read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A FIFO with no reader fails at once (`ENXIO`) instead of waiting for one.
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(&full).map_err(|error| {
        #[cfg(unix)]
        if matches!(error.raw_os_error(), Some(libc::ELOOP | libc::ENXIO)) {
            return Refusal::NotRegular;
        }
        missing_or(error)
    })?;
    let meta = file
        .metadata()
        .map_err(|error| Refusal::Unreadable(error.to_string()))?;
    if meta.is_dir() {
        return Err(Refusal::Folder);
    }
    if !meta.is_file() {
        return Err(Refusal::NotRegular);
    }
    if !same_file(&walked, &meta) {
        return Err(Refusal::Unreadable(
            "it changed while it was opened".to_string(),
        ));
    }
    // A reparse point that is not a link (a OneDrive file): written through its file system
    // filter, opened again as any file and kept only when it is the same file.
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes()
            & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
            != 0
        {
            let first = windows_file_id(&file);
            let again = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&full)
                .map_err(missing_or)?;
            if first.is_none() || first != windows_file_id(&again) {
                return Err(Refusal::Unreadable(
                    "it changed while it was opened".to_string(),
                ));
            }
            return Ok(again);
        }
    }
    Ok(file)
}

/// Opens `full`, the file the walk found (`walked`, its `lstat`), never following a link put in
/// its place nor waiting on a FIFO; `None` when the file opened is another one (a folder of the
/// path swapped for a link, or a new file renamed in place).
fn open_walked(
    full: &Path,
    walked: &std::fs::Metadata,
) -> Result<Option<(std::fs::File, std::fs::Metadata)>, Refusal> {
    let (file, meta) = open_regular(full, false)?;
    Ok(same_file(walked, &meta).then_some((file, meta)))
}

/// The bytes of `path`, a small file git keeps (a `.git` file, `commondir`, `HEAD`, a `config`),
/// at most `max_bytes`, read as git reads a `.git` file (`read_gitfile_gently`): only when it is
/// a regular file, its links followed. A FIFO, a device or a socket is opened without waiting for
/// anyone and refused before anything is read ([`Refusal::NotRegular`]), and a file larger than
/// `max_bytes` is refused ([`Refusal::TooLarge`]) without reading more than that: a `.git` that
/// is a FIFO waited forever for a writer, and a link to `/dev/zero` would have been read until
/// memory ran out (review 2026-11-26, M5). One open and one `fstat`, as `fs::read` makes.
pub(crate) fn read_small_file(path: &Path, max_bytes: u64) -> Result<Vec<u8>, Refusal> {
    let (file, meta) = open_regular(path, true)?;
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

/// Opens `path` for reading without ever waiting on it, and its metadata from the file opened
/// (`fstat`), when it is a regular file. On Unix `O_NONBLOCK`, so a FIFO opens at once instead of
/// waiting for a writer, and `O_NOCTTY`; without `follow`, `O_NOFOLLOW`, so a link as the last
/// part fails to open. On Windows, without `follow`, the link itself is opened
/// (`FILE_FLAG_OPEN_REPARSE_POINT`), which is not a regular file. `O_NONBLOCK` is taken off the
/// file before it is returned: a regular file reads the same with it, but whoever reads it next
/// expects a file that blocks.
pub(crate) fn open_regular(
    path: &Path,
    follow: bool,
) -> Result<(std::fs::File, std::fs::Metadata), Refusal> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let nofollow = if follow { 0 } else { libc::O_NOFOLLOW };
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY | nofollow);
    }
    #[cfg(windows)]
    if !follow {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path).map_err(|error| {
        // A link met with `O_NOFOLLOW`.
        #[cfg(unix)]
        if !follow && error.raw_os_error() == Some(libc::ELOOP) {
            return Refusal::NotRegular;
        }
        missing_or(error)
    })?;
    let meta = file
        .metadata()
        .map_err(|error| Refusal::Unreadable(error.to_string()))?;
    if meta.is_dir() {
        return Err(Refusal::Folder);
    }
    if !meta.is_file() {
        return Err(Refusal::NotRegular);
    }
    // A reparse point that is not a link (a OneDrive file, a deduplicated one) is read through
    // its file system filter, which the flag above bypasses: opened once more as any file (one
    // open more, for these files only), and refused unless it is the same file (its volume and
    // file index), the first one kept open meanwhile.
    #[cfg(windows)]
    if !follow {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes()
            & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
            != 0
        {
            let first = windows_file_id(&file);
            let (again, meta) = open_regular(path, true)?;
            if first.is_none() || first != windows_file_id(&again) {
                return Err(Refusal::Unreadable(
                    "it changed while it was opened".to_string(),
                ));
            }
            return Ok((again, meta));
        }
    }
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let fd = file.as_raw_fd();
        // SAFETY: `fd` is the open file descriptor `file` owns, for as long as these calls run.
        let blocking = unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            flags != -1 && libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK) != -1
        };
        if !blocking {
            return Err(Refusal::Unreadable(
                std::io::Error::last_os_error().to_string(),
            ));
        }
    }
    Ok((file, meta))
}

/// The volume and file index of an open file on Windows (`GetFileInformationByHandle`).
#[cfg(windows)]
fn windows_file_id(file: &std::fs::File) -> Option<(u32, u32, u32)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    // SAFETY: a plain C struct, all zeros a valid value.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the handle `file` owns, open for the call; `info` is writable.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    (ok != 0).then_some((
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}

/// Whether the file opened (`opened`) is the one the walk found (`walked`): on Unix the same
/// device and inode. On Windows the standard library gives no file id from a path's metadata:
/// the last part is opened without following a link, but a folder on the way swapped for a link
/// between the walk and the open is followed (a residual of review 2026-11-26, B15).
fn same_file(walked: &std::fs::Metadata, opened: &std::fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        walked.dev() == opened.dev() && walked.ino() == opened.ino()
    }
    #[cfg(not(unix))]
    {
        let _ = (walked, opened);
        true
    }
}

/// The names the repository's folder goes by, for the absolute targets of its links: as written,
/// as the system names it (its own links followed), and on Windows in any letter case, by the
/// 8.3 names of its folders and through a `subst` drive ([`windows_names`]). Each one is asked
/// of the system only when a target is not inside by the names before it, and only when the
/// target may need it.
struct RootNames<'a> {
    root: &'a Path,
    canonical: Option<Option<PathBuf>>,
    /// The 8.3 form of the canonical folder, asked for a target with a `~`.
    #[cfg(windows)]
    short: Option<Option<PathBuf>>,
    /// The `subst` drives, asked for a target on a drive the folder is not on.
    #[cfg(windows)]
    drives: Option<Vec<(String, PathBuf)>>,
}

impl<'a> RootNames<'a> {
    fn new(root: &'a Path) -> Self {
        Self {
            root,
            canonical: None,
            #[cfg(windows)]
            short: None,
            #[cfg(windows)]
            drives: None,
        }
    }

    /// What follows the folder in the absolute `target`, when `target` is inside it.
    fn inside(&mut self, target: &Path) -> Option<PathBuf> {
        if let Ok(inside) = target.strip_prefix(self.root) {
            return Some(inside.to_path_buf());
        }
        // Without Windows' `\\?\` prefix, which a link's target never has.
        let root = self.root;
        let canonical = self
            .canonical
            .get_or_insert_with(|| crate::git::discover::canonical_path(root).ok());
        if let Some(inside) = canonical
            .as_deref()
            .and_then(|canonical| target.strip_prefix(canonical).ok())
        {
            return Some(inside.to_path_buf());
        }
        self.inside_by_other_names(target)
    }

    /// Windows compares names without regard to letter case, and a folder has other names: the
    /// 8.3 ones, and a drive `subst` made. A target that names the folder so is inside it too.
    /// What follows is then looked for from the folder as the walk goes, so a target taken for
    /// the folder that is not leads inside it all the same, never out.
    #[cfg(windows)]
    fn inside_by_other_names(&mut self, target: &Path) -> Option<PathBuf> {
        let canonical = self.canonical.as_ref().and_then(Option::as_deref);
        let short = if windows_names::may_have_short_names(target) {
            self.short
                .get_or_insert_with(|| canonical.and_then(windows_names::short_name))
                .as_deref()
        } else {
            None
        };
        let drives: &[(String, PathBuf)] = if windows_names::on_another_drive(target, canonical) {
            self.drives
                .get_or_insert_with(windows_names::substituted_drives)
        } else {
            &[]
        };
        let spellings = windows_names::spellings(self.root, canonical, short, drives);
        windows_names::inside(target, &spellings)
    }

    /// macOS's file system (APFS, as HFS+ before it) compares names without regard to letter
    /// case by default, and to how a letter with an accent is written (`é` as one character, NFC,
    /// or as `e` and the accent, NFD): a target that names the folder so is inside it too (review
    /// 2026-11-26, B16). On a volume formatted case-sensitive such a target may be another
    /// folder: what follows it is looked for from the folder as the walk goes, so it leads inside
    /// all the same, never out.
    #[cfg(target_os = "macos")]
    fn inside_by_other_names(&mut self, target: &Path) -> Option<PathBuf> {
        let canonical = self.canonical.as_ref().and_then(Option::as_deref);
        folded_names::inside(target, &[Some(self.root), canonical])
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    fn inside_by_other_names(&mut self, _target: &Path) -> Option<PathBuf> {
        None
    }
}

/// The names of a folder compared as macOS compares them ([`RootNames::inside_by_other_names`]).
/// Built on every system for its tests, used on macOS only.
#[cfg(any(target_os = "macos", test))]
mod folded_names {
    use std::ffi::OsStr;
    use std::path::{Component, Path, PathBuf};

    /// What follows one of `folders` (absolute) in the absolute `target`, each name compared by
    /// [`fold`]. A `..` on the way never matches: the target is then not inside by these names.
    pub(super) fn inside(target: &Path, folders: &[Option<&Path>]) -> Option<PathBuf> {
        if !target.has_root() {
            return None;
        }
        folders.iter().flatten().find_map(|folder| {
            if !folder.has_root() {
                return None;
            }
            let mut components = target
                .components()
                .filter(|c| !matches!(c, Component::CurDir));
            for part in folder
                .components()
                .filter(|c| !matches!(c, Component::CurDir))
            {
                match (part, components.next()?) {
                    (Component::RootDir, Component::RootDir) => {}
                    (Component::Normal(a), Component::Normal(b)) if fold(a) == fold(b) => {}
                    _ => return None,
                }
            }
            Some(components.map(Component::as_os_str).collect())
        })
    }

    /// A name as it is compared: its letters with an accent composed (NFC, as git's
    /// `core.precomposeUnicode`), then each character in capitals when that is one character
    /// (`ß` stays `ß`), as `contained`'s Windows names are. Two names equal here and not on the
    /// disk only make a link taken for one inside the folder, never out of it.
    pub(super) fn fold(name: &OsStr) -> String {
        gix::utils::str::precompose(name.to_string_lossy())
            .chars()
            .map(|c| {
                let mut upper = c.to_uppercase();
                match (upper.next(), upper.next()) {
                    (Some(one), None) => one,
                    _ => c,
                }
            })
            .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_folder_is_named_in_any_letter_case_and_either_unicode_form() {
            // `é` composed (NFC) in the folder, decomposed (NFD) in one target.
            let folder = Path::new("/Users/matteo/Progetti/Caff\u{e9}/repo");
            let canonical = Some(Path::new(
                "/System/Volumes/Data/Users/matteo/Caff\u{e9}/repo",
            ));
            for (target, rest) in [
                ("/users/MATTEO/progetti/CAFF\u{c9}/Repo/x.png", "x.png"),
                (
                    "/Users/matteo/Progetti/Caffe\u{301}/repo/img/x.png",
                    "img/x.png",
                ),
                ("/USERS/matteo/./progetti/caffe\u{301}/REPO/x.png", "x.png"),
                (
                    "/system/volumes/data/users/matteo/caff\u{e9}/repo/x.png",
                    "x.png",
                ),
                (
                    "/Users/matteo/Progetti/Caff\u{e9}/repo/../x.png",
                    "../x.png",
                ),
            ] {
                assert_eq!(
                    inside(Path::new(target), &[Some(folder), canonical]),
                    Some(PathBuf::from(rest)),
                    "{target}"
                );
            }
            for target in [
                "/Users/matteo/Progetti/Caffe/repo/x.png",
                "/Users/matteo/Progetti/Caff\u{e9}/repos/x.png",
                "/Users/matteo/Progetti/Caff\u{e9}",
                "/Users/matteo/x/../Progetti/Caff\u{e9}/repo/x.png",
                "Users/matteo/Progetti/Caff\u{e9}/repo/x.png",
                "/Users/matteo/Progetti/Stra\u{df}e/repo/x.png",
            ] {
                assert_eq!(
                    inside(Path::new(target), &[Some(folder), canonical]),
                    None,
                    "{target}"
                );
            }
            // `ß` is not `SS`, as in the Windows names.
            assert_ne!(fold(OsStr::new("stra\u{df}e")), fold(OsStr::new("STRASSE")));
        }
    }
}

/// The names of a folder on Windows, compared as Windows compares them (`contained` on Windows,
/// a roadmap entry of the counter-review of the merge of the phases 7–9 of review 2026-11-25).
#[cfg(windows)]
mod windows_names {
    use std::ffi::{OsStr, OsString};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Component, Path, PathBuf, Prefix};
    use windows_sys::Win32::Storage::FileSystem::{
        GetLogicalDrives, GetShortPathNameW, QueryDosDeviceW,
    };

    /// One way of writing the folder: its drive or share, then each folder down to it, each
    /// part with the names it goes by (its long name and its 8.3 one), in capitals.
    pub(super) type Spelling = Vec<Vec<String>>;

    /// The ways of writing the folder `root`: as written; as the system names it (`canonical`),
    /// each folder also by its 8.3 name (from `short`, the 8.3 form of `canonical`); and from
    /// each of the `subst` `drives` that leads to the folder or one above it. Asks the system
    /// nothing.
    pub(super) fn spellings(
        root: &Path,
        canonical: Option<&Path>,
        short: Option<&Path>,
        drives: &[(String, PathBuf)],
    ) -> Vec<Spelling> {
        let mut out: Vec<Spelling> = Vec::new();
        if let Some(written) = parts(root) {
            out.push(written.into_iter().map(|part| vec![part]).collect());
        }
        let Some(long) = canonical.and_then(parts) else {
            return out;
        };
        let short = short
            .and_then(parts)
            .filter(|short| short.len() == long.len());
        let full: Spelling = match short {
            Some(short) => long
                .into_iter()
                .zip(short)
                .map(|(long, short)| {
                    if long == short {
                        vec![long]
                    } else {
                        vec![long, short]
                    }
                })
                .collect(),
            None => long.into_iter().map(|part| vec![part]).collect(),
        };
        for (drive, target) in drives {
            let Some(target) = parts(target) else {
                continue;
            };
            if target.len() <= full.len()
                && target
                    .iter()
                    .zip(&full)
                    .all(|(part, names)| names.contains(part))
            {
                let mut through = vec![vec![capitals(OsStr::new(drive))]];
                through.extend(full[target.len()..].iter().cloned());
                out.push(through);
            }
        }
        out.push(full);
        out
    }

    /// What follows the folder in `target`, when one of `spellings` begins it. A target
    /// relative to a drive's current folder (`C:x`) is never inside.
    pub(super) fn inside(target: &Path, spellings: &[Spelling]) -> Option<PathBuf> {
        if !target.has_root() {
            return None;
        }
        spellings.iter().find_map(|spelling| {
            let mut components = target
                .components()
                .filter(|c| !matches!(c, Component::RootDir | Component::CurDir));
            for names in spelling {
                if !names.contains(&name(components.next()?)?) {
                    return None;
                }
            }
            Some(components.map(Component::as_os_str).collect())
        })
    }

    /// Whether a part of `target` may be an 8.3 name (`PROGRA~1`): only then are the folder's
    /// own asked for.
    pub(super) fn may_have_short_names(target: &Path) -> bool {
        target.components().any(|component| {
            matches!(component, Component::Normal(name) if name.as_encoded_bytes().contains(&b'~'))
        })
    }

    /// Whether `target` is on another drive or share than the folder as the system names it
    /// (`canonical`): only then may a `subst` drive name the folder, also the one it was opened
    /// through.
    pub(super) fn on_another_drive(target: &Path, canonical: Option<&Path>) -> bool {
        let drive = |path: &Path| path.components().next().and_then(name);
        match (drive(target), canonical.and_then(drive)) {
            (Some(target), Some(folder)) => target != folder,
            _ => false,
        }
    }

    /// The parts of an absolute `path` as they are compared: its drive (`C:`) or share
    /// (`\\HOST\SHARE`), then each name, in capitals. `None` without a drive or a share, or
    /// with a `..`.
    fn parts(path: &Path) -> Option<Vec<String>> {
        let mut components = path.components();
        let first = components.next()?;
        if !matches!(first, Component::Prefix(_)) {
            return None;
        }
        let mut out = vec![name(first)?];
        for component in components {
            match component {
                Component::RootDir | Component::CurDir => {}
                other => out.push(name(other)?),
            }
        }
        Some(out)
    }

    /// A part of a path as it is compared: a drive (`C:`, also `\\?\C:`), a share
    /// (`\\HOST\SHARE`, also `\\?\UNC\…`) or a name, in capitals. `None` for a device (`\\.\`),
    /// a volume (`\\?\Volume{…}`) and a `..`.
    fn name(component: Component) -> Option<String> {
        match component {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    Some(format!("{}:", char::from(letter.to_ascii_uppercase())))
                }
                Prefix::UNC(host, share) | Prefix::VerbatimUNC(host, share) => {
                    Some(format!(r"\\{}\{}", capitals(host), capitals(share)))
                }
                _ => None,
            },
            Component::Normal(name) => Some(capitals(name)),
            _ => None,
        }
    }

    /// As Windows compares names, without regard to letter case: each character in capitals
    /// when that is one character, as the file system's table maps them (`ß` stays `ß`, never
    /// `SS`). Two names that compare equal here and not on the disk only make a link taken for
    /// one inside the folder: what follows it is looked for inside the folder.
    fn capitals(name: &OsStr) -> String {
        name.to_string_lossy()
            .chars()
            .map(|c| {
                let mut upper = c.to_uppercase();
                match (upper.next(), upper.next()) {
                    (Some(one), None) => one,
                    _ => c,
                }
            })
            .collect()
    }

    /// The 8.3 form of `path` (`GetShortPathNameW`), which asks the file system about the
    /// folders of `path` only.
    pub(super) fn short_name(path: &Path) -> Option<PathBuf> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut buffer = vec![0u16; 512];
        loop {
            // SAFETY: `wide` ends with a NUL, and `buffer` holds `buffer.len()` characters.
            let len = unsafe {
                GetShortPathNameW(wide.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32)
            } as usize;
            if len == 0 {
                return None;
            }
            if len < buffer.len() {
                buffer.truncate(len);
                return Some(PathBuf::from(OsString::from_wide(&buffer)));
            }
            // Too small: `len` is the size needed, with its NUL.
            buffer.resize(len, 0);
        }
    }

    /// The drives `subst` made (`X:`) and the folder each leads to. A network drive or a
    /// volume's own leads to a device (`\Device\…`) and is not listed. Asks the system's names
    /// only (`QueryDosDeviceW`), never a disk or the network.
    pub(super) fn substituted_drives() -> Vec<(String, PathBuf)> {
        // SAFETY: no arguments.
        let present = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|bit| present & (1 << bit) != 0)
            .filter_map(|bit| {
                let drive = format!("{}:", char::from(b'A' + bit));
                let device: Vec<u16> = drive.encode_utf16().chain(Some(0)).collect();
                let mut target = vec![0u16; 1024];
                // SAFETY: `device` ends with a NUL, and `target` holds `target.len()` characters.
                let len = unsafe {
                    QueryDosDeviceW(device.as_ptr(), target.as_mut_ptr(), target.len() as u32)
                } as usize;
                let first = target.get(..len)?.split(|&c| c == 0).next()?;
                let target = String::from_utf16(first).ok()?;
                // `subst X: D:\folder` leads to `\??\D:\folder`.
                let folder = target.strip_prefix(r"\??\")?;
                let folder = match folder.strip_prefix(r"UNC\") {
                    Some(share) => format!(r"\\{share}"),
                    None => folder.to_string(),
                };
                Some((drive, PathBuf::from(folder)))
            })
            .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn inside_of(
            target: &str,
            canonical: &str,
            short: Option<&str>,
            drives: &[(&str, &str)],
        ) -> Option<PathBuf> {
            let drives: Vec<(String, PathBuf)> = drives
                .iter()
                .map(|(drive, folder)| (drive.to_string(), PathBuf::from(folder)))
                .collect();
            let spellings = spellings(
                Path::new(canonical),
                Some(Path::new(canonical)),
                short.map(Path::new),
                &drives,
            );
            inside(Path::new(target), &spellings)
        }

        #[test]
        fn a_folder_is_named_in_any_letter_case_and_by_its_8_3_names() {
            let canonical = r"C:\Program Files\Straße\repo";
            let short = Some(r"C:\PROGRA~1\STRAE~1\repo");
            for target in [
                r"c:\program files\STRASSE\repo\x.png",
                r"C:\Program Files\strasse\repo\x.png",
            ] {
                assert_eq!(inside_of(target, canonical, short, &[]), None, "{target}");
            }
            for target in [
                r"c:\PROGRAM FILES\straße\REPO\x.png",
                r"C:\progra~1\STRAE~1\repo\x.png",
                r"C:\PROGRA~1\Straße\repo\x.png",
                r"\\?\C:\Program Files\Straße\repo\x.png",
            ] {
                assert_eq!(
                    inside_of(target, canonical, short, &[]),
                    Some(PathBuf::from("x.png")),
                    "{target}"
                );
            }
            // An 8.3 form that does not have the same parts is not used.
            assert_eq!(
                inside_of(
                    r"C:\PROGRA~1\repo\x.png",
                    canonical,
                    Some(r"C:\PROGRA~1\repo"),
                    &[]
                ),
                None
            );
            // `..` after the folder stays for the walk, which refuses it at the folder.
            assert_eq!(
                inside_of(
                    r"\\?\C:\Program Files\Straße\repo\..\x",
                    canonical,
                    short,
                    &[]
                ),
                Some(PathBuf::from(r"..\x"))
            );
        }

        #[test]
        fn what_is_not_a_drive_path_with_its_root_is_never_the_folder() {
            let canonical = r"C:\work\repo";
            for target in [
                r"C:work\repo\x.png",
                r"\work\repo\x.png",
                r"\\.\C:\work\repo\x.png",
                r"\\?\Volume{01234567-89ab-cdef-0123-456789abcdef}\work\repo\x.png",
                r"\\?\GLOBALROOT\Device\HarddiskVolume1\work\repo\x.png",
                r"C:\work\..\work\repo\x.png",
                r"C:\work\repos\x.png",
                r"C:\work",
            ] {
                assert_eq!(inside_of(target, canonical, None, &[]), None, "{target}");
            }
        }

        #[test]
        fn a_subst_drive_names_the_folder_or_one_above_it() {
            let canonical = r"\\nas\share\work\repo";
            let drives = [
                ("X:", r"\\nas\share\work"),
                ("Y:", r"\\NAS\SHARE\work\repo"),
                ("Z:", r"\\nas\share\work\repo\sub"),
                ("W:", r"D:\work"),
            ];
            assert_eq!(
                inside_of(r"x:\REPO\x.png", canonical, None, &drives),
                Some(PathBuf::from("x.png"))
            );
            assert_eq!(
                inside_of(r"Y:\x.png", canonical, None, &drives),
                Some(PathBuf::from("x.png"))
            );
            for target in [r"Z:\x.png", r"W:\repo\x.png", r"X:\x.png"] {
                assert_eq!(
                    inside_of(target, canonical, None, &drives),
                    None,
                    "{target}"
                );
            }
        }

        #[test]
        fn the_system_is_asked_only_for_a_target_that_may_need_it() {
            let canonical = Some(Path::new(r"C:\work\repo"));
            assert!(!on_another_drive(Path::new(r"c:\other\x"), canonical));
            assert!(on_another_drive(Path::new(r"X:\repo\x"), canonical));
            // Opened through `X:`, a drive `subst` made: its targets on `X:` are looked up.
            assert!(on_another_drive(
                Path::new(r"X:\REPOSI~1\x"),
                Some(Path::new(r"D:\area\repository folder"))
            ));
            assert!(!may_have_short_names(Path::new(r"D:\other\x")));
            assert!(may_have_short_names(Path::new(r"C:\WORK~1\repo\x")));
        }
    }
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
/// part with a drive (`C:x` on Windows) is refused: joined to a folder it replaces it. On
/// Windows that holds for a drive after the first part too (`docs/C:x`, which `components`
/// gives as a name): it would read relative to that drive's current folder, or a network
/// drive's. So is any name with `:` there, a file's stream included: git never checks one out.
fn push_front(pending: &mut Vec<std::ffi::OsString>, path: &Path) -> Result<(), Refusal> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            #[cfg(windows)]
            Component::Normal(name) if name.as_encoded_bytes().contains(&b':') => {
                return Err(Refusal::Outside);
            }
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

    /// Between the walk and the open, a process puts a link, a FIFO or a folder link in the place
    /// of a part of the path (review 2026-11-26, B15): the file opened is never one out of the
    /// repository, and a FIFO is not waited on. Each swap is made between the two steps of
    /// [`open_regular_file_within`]: the walk, then [`open_walked`].
    #[cfg(unix)]
    #[test]
    fn a_part_swapped_after_the_walk_is_neither_followed_nor_waited_on() {
        use std::os::unix::fs::symlink;
        let dir = area("swap");
        let repo = dir.join("repo");
        std::fs::create_dir_all(dir.join("outside")).unwrap();
        std::fs::write(dir.join("outside/a.png"), b"secret").unwrap();
        let root = repo.to_str().unwrap().to_string();
        let walk = || {
            std::fs::write(repo.join("assets/a.png"), b"png").unwrap();
            metadata_within(&root, "assets/a.png").unwrap()
        };
        let read = |opened: Result<Option<(std::fs::File, std::fs::Metadata)>, Refusal>| {
            opened.map(|opened| {
                opened.map(|(mut file, _)| {
                    let mut bytes = Vec::new();
                    file.read_to_end(&mut bytes).unwrap();
                    bytes
                })
            })
        };

        // Nothing swapped: the file walked to.
        let (full, walked) = walk();
        assert_eq!(read(open_walked(&full, &walked)), Ok(Some(b"png".to_vec())));

        // The file itself swapped for a link out.
        let (full, walked) = walk();
        std::fs::remove_file(&full).unwrap();
        symlink(dir.join("outside/a.png"), &full).unwrap();
        assert_eq!(read(open_walked(&full, &walked)), Err(Refusal::NotRegular));
        std::fs::remove_file(&full).unwrap();

        // A folder of the path swapped for a link out: another file is opened, and not read.
        let (full, walked) = walk();
        std::fs::rename(repo.join("assets"), repo.join("assets.old")).unwrap();
        symlink(dir.join("outside"), repo.join("assets")).unwrap();
        assert_eq!(read(open_walked(&full, &walked)), Ok(None));
        std::fs::remove_file(repo.join("assets")).unwrap();
        std::fs::rename(repo.join("assets.old"), repo.join("assets")).unwrap();

        // The file swapped for a FIFO: opened without waiting for a writer, and refused.
        let (full, walked) = walk();
        std::fs::remove_file(&full).unwrap();
        let c_path = std::ffi::CString::new(full.to_str().unwrap()).unwrap();
        // SAFETY: a valid NUL-terminated path.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o644) }, 0);
        let (tx, rx) = std::sync::mpsc::channel();
        let fifo = full.clone();
        std::thread::spawn(move || {
            let _ = tx.send(open_walked(&fifo, &walked).map(|opened| opened.is_some()));
        });
        let answer = rx.recv_timeout(std::time::Duration::from_secs(20));
        {
            // Lets an open left waiting go, whatever happened.
            use std::os::unix::fs::OpenOptionsExt;
            let _ = std::fs::OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&full);
        }
        assert_eq!(
            answer.expect("the open waited on the FIFO"),
            Err(Refusal::NotRegular)
        );
        std::fs::remove_file(&full).unwrap();

        // The file now a link inside (a checkout put one in its place): the walk made again
        // follows it, instead of refusing the link the open met.
        std::fs::write(repo.join("brand.png"), b"brand").unwrap();
        let (full, walked) = walk();
        std::fs::remove_file(&full).unwrap();
        symlink("../brand.png", &full).unwrap();
        assert_eq!(read(open_walked(&full, &walked)), Err(Refusal::NotRegular));
        let (mut file, _) = open_regular_file_within(&root, "assets/a.png").unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"brand");
        std::fs::remove_file(&full).unwrap();

        // The file returned reads as one that blocks (`O_NONBLOCK` taken off).
        walk();
        let (file, _) = open_regular_file_within(&root, "assets/a.png").unwrap();
        use std::os::fd::AsRawFd;
        // SAFETY: the descriptor `file` owns.
        let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
        assert_eq!(flags & libc::O_NONBLOCK, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// On macOS (APFS, case-insensitive by default) an absolute link that names the repository's
    /// folder with other capitals, or with its accented letter decomposed (NFD), leads inside it
    /// (review 2026-11-26, B16); one to a folder beside it still does not.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_link_naming_the_folder_as_macos_does_is_inside() {
        use std::os::unix::fs::symlink;
        let dir = area("macos-names");
        let repo = dir.join("caff\u{e9}");
        std::fs::create_dir_all(repo.join("brand")).unwrap();
        std::fs::write(repo.join("brand/logo.png"), b"logo").unwrap();
        std::fs::create_dir_all(dir.join("other")).unwrap();
        std::fs::write(dir.join("other/logo.png"), b"secret").unwrap();
        let written = repo.join("brand/logo.png").to_str().unwrap().to_string();
        let upper = written.to_uppercase();
        let decomposed = written.replace('\u{e9}', "e\u{301}");
        std::fs::create_dir_all(repo.join("assets")).unwrap();
        symlink(&upper, repo.join("assets/upper.png")).unwrap();
        symlink(&decomposed, repo.join("assets/nfd.png")).unwrap();
        symlink(dir.join("other/logo.png"), repo.join("assets/out.png")).unwrap();
        let root = repo.to_str().unwrap();
        for inside in ["assets/upper.png", "assets/nfd.png"] {
            assert_eq!(
                read_regular_file_within(root, inside, 100).as_deref(),
                Ok(&b"logo"[..]),
                "{inside}"
            );
        }
        assert_eq!(
            read_regular_file_within(root, "assets/out.png", 100),
            Err(Refusal::Outside)
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A small file git keeps is read only when it is a regular file, and within its limit
    /// ([`read_small_file`], review 2026-11-26, M5).
    #[cfg(unix)]
    #[test]
    fn a_small_file_is_read_only_when_regular_and_within_its_limit() {
        let dir = area("small");
        std::fs::write(dir.join("HEAD"), b"ref: refs/heads/main\n").unwrap();
        std::os::unix::fs::symlink("HEAD", dir.join("link")).unwrap();
        std::os::unix::fs::symlink("/dev/zero", dir.join("zero")).unwrap();
        assert_eq!(
            read_small_file(&dir.join("HEAD"), 100).as_deref(),
            Ok(&b"ref: refs/heads/main\n"[..])
        );
        // Its links followed, as git's `stat`.
        assert!(read_small_file(&dir.join("link"), 100).is_ok());
        assert_eq!(
            read_small_file(&dir.join("HEAD"), 4),
            Err(Refusal::TooLarge(21))
        );
        assert_eq!(
            read_small_file(&dir.join("zero"), 100),
            Err(Refusal::NotRegular)
        );
        assert_eq!(
            read_small_file(&dir.join("repo"), 100),
            Err(Refusal::Folder)
        );
        assert_eq!(
            read_small_file(&dir.join("none"), 100),
            Err(Refusal::Missing)
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
