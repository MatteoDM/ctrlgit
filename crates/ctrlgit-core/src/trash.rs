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
    DISCARD_TO_TRASH.load(Ordering::Relaxed)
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
    // On a thread of its own: on Windows the bin is a COM object, and the thread that asks
    // must not be one whose COM was set up otherwise (the window's runs OLE for drag and drop).
    let paths = paths.to_vec();
    let moved = std::thread::Builder::new()
        .name("ctrlgit-trash".into())
        .spawn(move || trash::delete_all(&paths))
        .map_err(|error| format!("Could not start moving to the {}: {error}", bin_name()))?
        .join()
        .map_err(|_| format!("Moving to the {} stopped unexpectedly", bin_name()))?;
    moved.map_err(|error| describe(&error))
}

fn describe(error: &trash::Error) -> String {
    format!("the {} refused them ({error})", bin_name())
}

/// The folder the tests' bin keeps what is moved to it in: one per process.
pub fn stand_in_folder() -> PathBuf {
    std::env::temp_dir().join(format!("ctrlgit-trash-{}", std::process::id()))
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
