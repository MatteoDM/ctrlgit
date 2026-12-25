//! Moving files to the system's Recycle Bin (Trash on macOS and Linux), where a discard puts
//! the files it would delete, so they can be taken back.
//!
//! All the files of one discard go in one call, in process: on Windows the shell's
//! `ITransferSource::RecycleItem`, file by file (no process, no dialog; it only recycles: what it
//! cannot recycle stays where it is), on macOS `NSFileManager`, on Linux the freedesktop.org
//! trash (`~/.local/share/Trash`, or the `.Trash-<uid>` of another drive).
//! Only the app's window uses the system's bin ([`use_system_trash`], called by `main`): tests
//! get a folder of their own under the temp directory, never the user's bin.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static SYSTEM: AtomicBool = AtomicBool::new(false);

static DISCARD_TO_TRASH: AtomicBool = AtomicBool::new(false);

/// Whether the discards (`ops::discard_*`, not the discard of selected lines) move what they
/// throw away to the bin first: `ctrlgit.discard.moveToTrash`, given by the app at each frame.
/// Off by default, as git does.
pub fn set_discard_to_trash(on: bool) {
    DISCARD_TO_TRASH.store(on, Ordering::Relaxed);
}

pub fn discards_go_to_trash() -> bool {
    AS_ASKED
        .with(std::cell::Cell::get)
        .unwrap_or_else(|| DISCARD_TO_TRASH.load(Ordering::Relaxed))
}

thread_local! {
    /// The bin as a discard's question said it, for the discard it runs on this thread
    /// ([`with_the_bin_as_asked`]); `None` everywhere else.
    static AS_ASKED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Runs `discard`, a discard confirmed after a question that said its files go to the bin, with
/// the bin on whatever the setting is now (code review 2026-12-01, B2: the setting turned off
/// between the question and the discard, which waited behind another job, deleted for good what
/// the question said went to the bin). Only on this thread, and only for `discard`. The submodule
/// dialogs (*Discard Submodule Changes*, *Delete This Submodule…*, *Deinitialize*) say the bin as
/// they draw it, and their jobs run in it (counter-review of the merge of review 2026-12-01, F2).
pub fn with_the_bin_as_asked<T>(asked_the_bin: bool, discard: impl FnOnce() -> T) -> T {
    if !asked_the_bin {
        return discard();
    }
    struct Back(Option<bool>);
    impl Drop for Back {
        fn drop(&mut self) {
            AS_ASKED.with(|asked| asked.set(self.0));
        }
    }
    let _back = Back(AS_ASKED.with(|asked| asked.replace(Some(true))));
    discard()
}

/// Sends what is moved to the trash to the system's bin from now on. `main` calls it, and
/// `bench_discard`'s `CTRLGIT_BENCH_SYSTEM_BIN`; no test does.
pub fn use_system_trash() {
    SYSTEM.store(true, Ordering::Relaxed);
}

/// What the system calls its bin, as its file manager does.
pub fn bin_name() -> &'static str {
    if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    }
}

/// Where the bin of the user's home keeps the files it was given, on Linux.
pub(crate) fn files_folder() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|data| data.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))?;
    Some(data.join("Trash/files"))
}

/// Whether the bin may stop inside the folder at `path` with part of it taken: on Linux, one on
/// another disk than the bin of the user's home, which copies it there, then deletes it file by file.
/// Anywhere else a folder moves whole.
pub(crate) fn may_stop_inside(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let Some(bin) = files_folder() else {
            return false;
        };
        let bin = bin.ancestors().find_map(|above| above.metadata().ok());
        match (bin, path.symlink_metadata()) {
            (Some(bin), Ok(path)) => path.is_dir() && bin.dev() != path.dev(),
            _ => false,
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        false
    }
}

/// Moves `paths` (absolute: files, links or folders) to the bin, in one call. An error is a
/// sentence; then the files that were not moved are where they were. Nothing is moved when, on
/// Windows, one of them has a name the shell could take for another file (`aux.txt`). On Linux a
/// symbolic link does not go to a Trash on another file system: links go first, so nothing is
/// moved then either.
pub fn move_to_trash(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    if SYSTEM.load(Ordering::Relaxed) {
        system_trash(paths)
    } else {
        stand_in_trash(paths)
    }
}

/// Whether the bin files are given to may refuse them ([`why_the_bin_would_not_keep_them`]): the
/// Recycle Bin of Windows, and the tests' bin. The Trash of macOS and Linux never does, so a
/// question has nothing to read for it: its git processes would buy nothing there (counter-review
/// of the 0.33 plan, phase 8).
pub fn the_bin_may_refuse() -> bool {
    !SYSTEM.load(Ordering::Relaxed) || cfg!(windows)
}

/// Why the system's bin would not keep `paths` (absolute), which [`move_to_trash`] then refuses
/// before touching anything: a network drive, and on Windows a removable drive, a bin set to
/// delete at once or turned off by a group policy, or one smaller than what it is given, which
/// Windows empties to make room, the files just moved included (Windows verification of
/// 2026-12-02). A discard's question reads it with what goes to the bin, so that it says it
/// before the click. `None` where the bin keeps them; with the tests' bin, only what
/// [`refuse_under_for_tests`] refuses.
pub fn why_the_bin_would_not_keep_them(paths: &[PathBuf]) -> Option<String> {
    if paths.is_empty() {
        return None;
    }
    if !SYSTEM.load(Ordering::Relaxed) {
        return refused_for_tests(paths);
    }
    #[cfg(windows)]
    {
        // A network drive has no Recycle Bin: Windows deletes the files there for good, and
        // would still say they were moved.
        if let Some(path) = paths.iter().find(|path| on_a_network_drive(path)) {
            return Some(format!(
                "the Recycle Bin does not take files on a network drive ({}): they would be deleted for good",
                path.display()
            ));
        }
        windows_bin::why_it_would_not_keep(paths)
    }
    #[cfg(not(windows))]
    None
}

fn system_trash(paths: &[PathBuf]) -> Result<(), String> {
    // Refused before anything is touched, with why.
    if let Some(why) = why_the_bin_would_not_keep_them(paths) {
        return Err(why);
    }
    // On a thread of its own: on Windows the bin is a COM object, and the thread that asks
    // must not be one whose COM was set up otherwise (the window's runs OLE for drag and drop).
    let paths = paths.to_vec();
    let moved = std::thread::Builder::new()
        .name("ctrlgit-trash".into())
        .spawn(move || delete_all(&paths))
        .map_err(|error| format!("Could not start moving to the {}: {error}", bin_name()))?
        .join()
        .map_err(|_| format!("Moving to the {} stopped unexpectedly", bin_name()))?;
    moved.map_err(|error| describe(&error))
}

/// The system's bin. On macOS through `NSFileManager`, in process: the crate's default asks
/// Finder through `osascript`, a process per discard that needs the *Automation* permission
/// (refused, every discard fails) and takes every path in one argument (a discard of thousands
/// of files is over the system's limit). Finder's *Put Back* is what that way loses.
fn delete_all(paths: &[PathBuf]) -> Result<(), trash::Error> {
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut context = trash::TrashContext::new();
        context.set_delete_method(DeleteMethod::NsFileManager);
        context.delete_all(paths)
    }
    #[cfg(windows)]
    {
        trash::delete_all(paths)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        trash::delete_all(links_first(paths))
    }
}

/// `paths` with the symbolic links before the others, each group in its order. A link does not go
/// to a Trash on another file system, and the crate stops at the first file refused: first, the
/// link stops the move before any other file is in the Trash.
#[cfg(not(any(windows, target_os = "macos")))]
fn links_first(paths: &[PathBuf]) -> Vec<&PathBuf> {
    let (mut ordered, others): (Vec<_>, Vec<_>) = paths.iter().partition(|path| {
        path.symlink_metadata()
            .is_ok_and(|meta| meta.file_type().is_symlink())
    });
    ordered.extend(others);
    ordered
}

/// Whether `path` is on a network drive (a share's `\\server\share` path, or a drive letter
/// mapped to one), where Windows has no Recycle Bin.
#[cfg(windows)]
fn on_a_network_drive(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    // `GetDriveTypeW`'s answer for a network drive (`DRIVE_REMOTE`).
    const REMOTE: u32 = 4;
    let text = path.to_string_lossy();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    if text.starts_with(r"\\") || text.starts_with("UNC\\") {
        return true;
    }
    let Some(root) = text.get(..3).filter(|root| root.ends_with(":\\")) else {
        return false;
    };
    let wide: Vec<u16> = std::ffi::OsStr::new(root)
        .encode_wide()
        .chain(Some(0))
        .collect();
    // SAFETY: a NUL-terminated wide string that lives across the call.
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(wide.as_ptr()) == REMOTE }
}

/// What a drive's Recycle Bin does with what it is given, from Windows' settings for it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
struct BinOfDrive {
    /// A removable drive (a USB stick, a memory card) has no Recycle Bin.
    removable: bool,
    /// *Don't move files to the Recycle Bin. Remove files immediately when deleted.*
    nuke_on_delete: bool,
    /// The group policy *Do not move deleted files to the Recycle Bin*, of the user or the
    /// machine.
    off_by_policy: bool,
    /// The bin's *Custom size*, in MB, when Windows has it for the drive.
    max_capacity_mb: Option<u64>,
}

/// Why the bin of `drive` (`I:`) would not keep `bytes` of files (as they take room on the
/// disk): Windows would delete them for good, and the discard's question said they go to the
/// bin. `None` when it keeps them. Said inside "the Recycle Bin refused the files (…)".
#[cfg_attr(not(windows), allow(dead_code))]
fn why_the_bin_would_not_keep(drive: &str, bin: BinOfDrive, bytes: u64) -> Option<String> {
    const MB: u64 = 1024 * 1024;
    if bin.removable {
        return Some(format!(
            "{drive} is a removable drive, which has none: Windows would delete them for good"
        ));
    }
    if bin.off_by_policy {
        return Some(
            "a group policy of this computer turns it off: Windows would delete them for good"
                .to_string(),
        );
    }
    if bin.nuke_on_delete {
        return Some(format!(
            "on {drive} it is set to \"Remove files immediately when deleted\": Windows would delete them for good"
        ));
    }
    match bin.max_capacity_mb {
        // The files are measured only until they are past it: no size of theirs to say.
        Some(capacity) if bytes > capacity.saturating_mul(MB) => Some(format!(
            "on {drive} it holds at most {}, less than these files take on the disk: Windows would make room by deleting them for good. Make it larger in its Properties, or throw fewer files away at a time",
            megabytes(capacity.saturating_mul(MB))
        )),
        _ => None,
    }
}

/// `bytes` in MB, or GB past a thousand MB, with one decimal.
#[cfg_attr(not(windows), allow(dead_code))]
fn megabytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{mb:.1} MB")
    }
}

/// What Windows' Recycle Bin of each drive would do with the files: Windows' settings for it
/// (the registry keys its *Properties* and the group policies write, read only) and the room the
/// files take on the disk.
#[cfg(windows)]
mod windows_bin {
    use super::{BinOfDrive, why_the_bin_would_not_keep};
    use std::collections::HashMap;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    /// `GetDriveTypeW`'s answer for a removable drive (`DRIVE_REMOVABLE`).
    const REMOVABLE: u32 = 2;

    /// A cluster when the disk does not say: 4 KB, NTFS's. Counting the bytes alone, a thousand
    /// 1 KB files would pass for 1 MB where they take 4 MB (counter-review); counting more only
    /// refuses sooner.
    const CLUSTER: u64 = 4096;

    /// Why the bin would not keep `paths`, for the first drive where it would not; `None` when
    /// it keeps them, or what it does could not be read (then it is left to the bin, as before).
    /// The files are measured only on a drive whose bin has a size set, only until they are
    /// over it, and from the listings of their folders: one listing per folder, no file opened
    /// (a file open per path cost 1.2–2.5 s for 20 000 files under Defender).
    pub(super) fn why_it_would_not_keep(paths: &[PathBuf]) -> Option<String> {
        const MB: u64 = 1024 * 1024;
        // The policy is the user's or the machine's, whatever the drive.
        let off_by_policy = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
            .into_iter()
            .any(|hive| {
                dword(
                    hive,
                    r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer",
                    "NoRecycleFiles",
                )
                .is_some_and(|value| value != 0)
            });
        let mut drives: Vec<(String, Vec<&PathBuf>)> = Vec::new();
        for path in paths {
            let Some(drive) = drive_of(path) else {
                continue;
            };
            match drives.iter_mut().find(|(seen, _)| *seen == drive) {
                Some((_, on_it)) => on_it.push(path),
                None => drives.push((drive, vec![path])),
            }
        }
        for (drive, on_it) in drives {
            let mut bin = bin_of(&drive).unwrap_or(BinOfDrive {
                removable: false,
                nuke_on_delete: false,
                off_by_policy: false,
                max_capacity_mb: None,
            });
            bin.off_by_policy = off_by_policy;
            // A drive or a bin that keeps nothing refuses whatever the size.
            if let Some(why) = why_the_bin_would_not_keep(&drive, bin, 0) {
                return Some(why);
            }
            let Some(capacity) = bin.max_capacity_mb else {
                continue;
            };
            let limit = capacity.saturating_mul(MB);
            let bytes = room_taken(&on_it, cluster_of(&drive), limit);
            if let Some(why) = why_the_bin_would_not_keep(&drive, bin, bytes) {
                return Some(why);
            }
        }
        None
    }

    /// `C:` for `C:\…` or `\\?\C:\…`; `None` for any other form (a share is refused before).
    fn drive_of(path: &Path) -> Option<String> {
        let text = path.to_string_lossy();
        let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
        let bytes = text.as_bytes();
        (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
            .then(|| text[..2].to_ascii_uppercase())
    }

    /// The room `paths` take on the disk, in whole clusters, stopping once past `limit`. Each
    /// path's size comes from the listing of its folder, which Windows gives with the names; a
    /// folder is listed whole (links not followed).
    fn room_taken(paths: &[&PathBuf], cluster: u64, limit: u64) -> u64 {
        let on_disk = |len: u64| len.div_ceil(cluster).max(1).saturating_mul(cluster);
        let mut by_folder: HashMap<&Path, Vec<&PathBuf>> = HashMap::new();
        for path in paths {
            if let Some(parent) = path.parent() {
                by_folder.entry(parent).or_default().push(path);
            }
        }
        let mut bytes = 0u64;
        let mut folders: Vec<PathBuf> = Vec::new();
        for (parent, wanted) in by_folder {
            let Ok(entries) = std::fs::read_dir(parent) else {
                continue;
            };
            // Names compared without case, as Windows does.
            let wanted: std::collections::HashSet<String> = wanted
                .iter()
                .filter_map(|path| path.file_name())
                .map(|name| name.to_string_lossy().to_lowercase())
                .collect();
            for entry in entries.flatten() {
                if !wanted.contains(&entry.file_name().to_string_lossy().to_lowercase()) {
                    continue;
                }
                match entry.metadata() {
                    Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
                        folders.push(entry.path());
                    }
                    Ok(meta) => bytes = bytes.saturating_add(on_disk(meta.len())),
                    Err(_) => {}
                }
                if bytes > limit {
                    return bytes;
                }
            }
        }
        while let Some(folder) = folders.pop() {
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries.flatten() {
                match entry.metadata() {
                    Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
                        folders.push(entry.path());
                    }
                    Ok(meta) => bytes = bytes.saturating_add(on_disk(meta.len())),
                    Err(_) => {}
                }
                if bytes > limit {
                    return bytes;
                }
            }
        }
        bytes
    }

    fn wide(text: &str) -> Vec<u16> {
        std::ffi::OsStr::new(text)
            .encode_wide()
            .chain(Some(0))
            .collect()
    }

    /// The cluster of `drive` (`I:`), as its file system says; [`CLUSTER`] when it does not.
    fn cluster_of(drive: &str) -> u64 {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceW;
        let root = wide(&format!("{drive}\\"));
        let (mut sectors, mut bytes, mut free, mut total) = (0u32, 0u32, 0u32, 0u32);
        // SAFETY: a NUL-terminated wide string and four `u32`s, alive across the call.
        let read = unsafe {
            GetDiskFreeSpaceW(
                root.as_ptr(),
                &mut sectors,
                &mut bytes,
                &mut free,
                &mut total,
            )
        };
        match u64::from(sectors) * u64::from(bytes) {
            size if read != 0 && size > 0 => size,
            _ => CLUSTER,
        }
    }

    /// The bin of `drive` (`I:`), as Windows' settings for it say; `None` when they can't be
    /// read. The group policy is read by the caller, for every drive.
    fn bin_of(drive: &str) -> Option<BinOfDrive> {
        use windows_sys::Win32::Storage::FileSystem::{
            GetDriveTypeW, GetVolumeNameForVolumeMountPointW,
        };
        let root = wide(&format!("{drive}\\"));
        // SAFETY: a NUL-terminated wide string, alive across the call.
        let removable = unsafe { GetDriveTypeW(root.as_ptr()) } == REMOVABLE;
        if removable {
            return Some(BinOfDrive {
                removable,
                nuke_on_delete: false,
                off_by_policy: false,
                max_capacity_mb: None,
            });
        }
        let mut name = [0u16; 64];
        // SAFETY: a NUL-terminated wide string and a buffer with its length, alive across the
        // call.
        let named = unsafe {
            GetVolumeNameForVolumeMountPointW(root.as_ptr(), name.as_mut_ptr(), name.len() as u32)
        };
        if named == 0 {
            return None;
        }
        let name = String::from_utf16_lossy(&name[..name.iter().position(|&c| c == 0)?]);
        // `\\?\Volume{…}\`: the bin's settings are under the volume's id, braces included.
        let id = name.get(name.find('{')?..=name.find('}')?)?;
        let key =
            format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{id}");
        Some(BinOfDrive {
            removable,
            nuke_on_delete: dword(HKEY_CURRENT_USER, &key, "NukeOnDelete")
                .is_some_and(|value| value != 0),
            off_by_policy: false,
            max_capacity_mb: dword(HKEY_CURRENT_USER, &key, "MaxCapacity").map(u64::from),
        })
    }

    /// A `REG_DWORD` of the registry, read only; `None` when it is not there.
    fn dword(hive: HKEY, key: &str, value: &str) -> Option<u32> {
        use windows_sys::Win32::System::Registry::{RRF_RT_REG_DWORD, RegGetValueW};
        let (key, value) = (wide(key), wide(value));
        let mut data = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: NUL-terminated wide strings, and a `u32` with its size as the buffer.
        let read = unsafe {
            RegGetValueW(
                hive,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&raw mut data).cast(),
                &mut size,
            )
        };
        (read == 0).then_some(data)
    }
}
fn describe(error: &trash::Error) -> String {
    format!("the {} refused them ({error})", bin_name())
}

/// Where the tests' bin keeps what is moved to it instead of [`stand_in_folder`]'s default: the
/// app's end-to-end tests point it inside their own temporary area, removed with it.
pub const STAND_IN_DIR_ENV: &str = "CTRLGIT_TRASH_DIR";

/// The folder the tests' bin keeps what is moved to it in: one per process, [`STAND_IN_DIR_ENV`]
/// when it is set. Named by the process id and its start: Windows reuses ids, and a folder left
/// by an earlier process with the same id would hold its files.
pub fn stand_in_folder() -> PathBuf {
    static FOLDER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    FOLDER
        .get_or_init(|| {
            if let Some(folder) = std::env::var_os(STAND_IN_DIR_ENV) {
                return PathBuf::from(folder);
            }
            let started = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_nanos());
            std::env::temp_dir().join(format!("ctrlgit-trash-{}-{started}", std::process::id()))
        })
        .clone()
}

/// The folders under which the tests' bin refuses what it is given ([`refuse_under_for_tests`]).
static REFUSED_FOR_TESTS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Makes the tests' bin refuse anything under `folder` from now on, as Windows' bin refuses a
/// file it would not keep ([`why_the_bin_would_not_keep_them`]): the question, and the action
/// after it, then stop before touching anything. For a test of what CtrlGit says then, in its own
/// throwaway folder (other tests are not under it). The app never calls it.
#[doc(hidden)]
pub fn refuse_under_for_tests(folder: &Path) {
    let mut refused = REFUSED_FOR_TESTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    refused.push(folder.to_path_buf());
    // The same folder as the app may write it (macOS `/private/var`, Windows `\\?\`).
    if let Ok(canonical) = folder.canonicalize() {
        refused.push(canonical);
    }
}

/// Why the tests' bin refuses `paths`: one is under a folder of [`refuse_under_for_tests`].
fn refused_for_tests(paths: &[PathBuf]) -> Option<String> {
    let refused = REFUSED_FOR_TESTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    paths
        .iter()
        .find(|path| refused.iter().any(|folder| path.starts_with(folder)))
        .map(|path| {
            format!(
                "the tests' bin is set to refuse {}: it would not keep it",
                path.display()
            )
        })
}

/// Tests' bin: each operation's files go to a numbered folder of [`stand_in_folder`], with
/// their names, by rename, as a bin on the same drive does. It refuses what
/// [`refuse_under_for_tests`] says, before touching anything.
fn stand_in_trash(paths: &[PathBuf]) -> Result<(), String> {
    if let Some(why) = refused_for_tests(paths) {
        return Err(why);
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let folder = stand_in_folder().join(NEXT.fetch_add(1, Ordering::Relaxed).to_string());
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    for (index, path) in paths.iter().enumerate() {
        let name = path.file_name().unwrap_or(path.as_os_str());
        let target = folder.join(format!("{index}-{}", Path::new(name).display()));
        std::fs::rename(path, &target).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{BinOfDrive, why_the_bin_would_not_keep};

    /// What the check before Windows' bin costs on `CTRLGIT_BENCH_REPO`'s first
    /// `CTRLGIT_BENCH_MODIFIED` tracked files (default 20 000), on a drive whose bin is larger
    /// than they are, so that every one is measured. Nothing is moved.
    ///
    /// `CTRLGIT_BENCH_REPO=<repo> cargo test --release -p ctrlgit-core --lib bench_the_check_before_the_bin -- --ignored --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore = "needs CTRLGIT_BENCH_REPO"]
    fn bench_the_check_before_the_bin() {
        let repo = std::env::var("CTRLGIT_BENCH_REPO").expect("CTRLGIT_BENCH_REPO");
        let count = std::env::var("CTRLGIT_BENCH_MODIFIED")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(20_000);
        let listed = crate::git::exec::git_exec(&repo, &["ls-files", "-z"]).expect("ls-files");
        let paths: Vec<std::path::PathBuf> = listed
            .split('\0')
            .filter(|file| !file.is_empty())
            .take(count)
            .map(|file| std::path::Path::new(&repo).join(file))
            .collect();
        for round in 1..=3 {
            let started = std::time::Instant::now();
            let why = super::windows_bin::why_it_would_not_keep(&paths);
            eprintln!(
                "round {round}: {} paths checked in {:.1?} ({why:?})",
                paths.len(),
                started.elapsed()
            );
        }
    }

    /// A name Windows' shell could take for another file (`aux.txt`, one ending with a dot or a
    /// space) refuses the whole move before any file goes: the files before it stay too. The one
    /// test of the normal suite that hands files to the system's bin itself: refused, they never get there. Were it to
    /// fail, two small files of its own would be in the bin.
    #[cfg(windows)]
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn changes_discard__a_name_the_shell_could_mistake_moves_nothing() {
        let folder = std::env::temp_dir().join(format!(
            "ctrlgit_trash_names_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&folder).expect("folder");
        // `\\?\`: the names as they are, which the ordinary form changes.
        let verbatim = folder.canonicalize().expect("canonical");
        let first = verbatim.join("first.txt");
        std::fs::write(&first, "first\n").expect("write");
        for name in ["aux.txt", "odd.", "odd "] {
            let odd = std::path::PathBuf::from(format!(r"{}\{name}", verbatim.display()));
            std::fs::write(&odd, "odd\n").expect("write");
            let said = super::delete_all(&[first.clone(), odd.clone()])
                .map_err(|error| super::describe(&error))
                .expect_err("refused");
            assert!(said.contains(name), "{name:?}: {said}");
            assert!(
                first.symlink_metadata().is_ok() && odd.symlink_metadata().is_ok(),
                "{name:?}: both files stay"
            );
        }
        std::fs::remove_dir_all(&verbatim).expect("clean up");
    }

    /// A link goes to the Trash before the files: refused there (a Trash on another file system),
    /// it leaves every file where it is. A broken link and one to a folder are links too.
    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn changes_discard__links_go_to_the_trash_before_the_files() {
        let folder = std::env::temp_dir().join(format!(
            "ctrlgit_trash_links_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(folder.join("folder")).expect("folder");
        std::fs::write(folder.join("a.txt"), "a\n").expect("write");
        std::fs::write(folder.join("z.txt"), "z\n").expect("write");
        std::os::unix::fs::symlink("folder", folder.join("to_folder")).expect("link");
        std::os::unix::fs::symlink("nowhere", folder.join("broken")).expect("link");
        let paths = ["a.txt", "to_folder", "folder", "broken", "z.txt"].map(|n| folder.join(n));
        let ordered = super::links_first(&paths);
        let expected = ["to_folder", "broken", "a.txt", "folder", "z.txt"].map(|n| folder.join(n));
        assert!(ordered.into_iter().eq(&expected));
        std::fs::remove_dir_all(&folder).expect("clean up");
    }

    const MB: u64 = 1024 * 1024;

    /// Windows' Recycle Bin keeps what it is given only on a fixed drive whose bin is on and
    /// large enough: past its capacity it makes room by deleting for good, the files just moved
    /// included (Windows verification of 2026-12-02: 300 files of 20 KB in a bin of 1 MB were all
    /// gone, the discard said done).
    #[test]
    fn the_bin_is_refused_where_windows_would_not_keep_the_files() {
        let fixed = BinOfDrive {
            removable: false,
            nuke_on_delete: false,
            off_by_policy: false,
            max_capacity_mb: Some(1),
        };
        let policy = BinOfDrive {
            off_by_policy: true,
            ..fixed
        };
        let said = why_the_bin_would_not_keep("I:", policy, 1).expect("refused");
        assert!(said.contains("group policy"), "{said}");
        assert_eq!(why_the_bin_would_not_keep("I:", fixed, MB), None);
        let too_big = why_the_bin_would_not_keep("I:", fixed, 6 * MB).expect("refused");
        assert!(
            too_big.contains("I:") && too_big.contains("1.0 MB") && too_big.contains("for good"),
            "{too_big}"
        );
        // A capacity not set for the drive is Windows' default share of it: not refused.
        let unknown = BinOfDrive {
            max_capacity_mb: None,
            ..fixed
        };
        assert_eq!(
            why_the_bin_would_not_keep("I:", unknown, 500 * 1024 * MB),
            None
        );
        let off = BinOfDrive {
            nuke_on_delete: true,
            ..fixed
        };
        let said = why_the_bin_would_not_keep("I:", off, 1).expect("refused");
        assert!(said.contains("Remove files immediately"), "{said}");
        let removable = BinOfDrive {
            removable: true,
            ..unknown
        };
        let said = why_the_bin_would_not_keep("E:", removable, 1).expect("refused");
        assert!(said.contains("removable drive"), "{said}");
    }
}
