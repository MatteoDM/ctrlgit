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

    #[cfg(not(windows))]
    fn inside_by_other_names(&mut self, _target: &Path) -> Option<PathBuf> {
        None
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
}
