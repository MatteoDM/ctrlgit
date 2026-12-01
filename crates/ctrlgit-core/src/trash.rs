//! Moving files to the system's Recycle Bin (Trash on macOS and Linux), where a discard puts
//! the files it would delete, as GitHub Desktop does, so they can be taken back.
//!
//! All the files of one discard go in one operation of the system, in process: on Windows one
//! `IFileOperation` (no process, no dialog), on macOS `NSFileManager`, on Linux the
//! freedesktop.org trash (`~/.local/share/Trash`, or the `.Trash-<uid>` of another drive).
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

/// Sends what is moved to the trash to the system's bin from now on. Only `main` calls it.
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

/// Moves `paths` (absolute: files, links or folders) to the bin, in one operation. An error
/// is a sentence; then the files that were not moved are where they were.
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

fn system_trash(paths: &[PathBuf]) -> Result<(), String> {
    // A network drive has no Recycle Bin: Windows deletes the files there for good, and would
    // still say they were moved. Refused before anything is touched, with why.
    #[cfg(windows)]
    if let Some(path) = paths.iter().find(|path| on_a_network_drive(path)) {
        return Err(format!(
            "the Recycle Bin does not take files on a network drive ({}): they would be deleted for good",
            path.display()
        ));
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
    #[cfg(not(target_os = "macos"))]
    {
        trash::delete_all(paths)
    }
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

/// Tests' bin: each operation's files go to a numbered folder of [`stand_in_folder`], with
/// their names, by rename, as a bin on the same drive does.
fn stand_in_trash(paths: &[PathBuf]) -> Result<(), String> {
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
