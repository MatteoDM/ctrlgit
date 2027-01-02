//! The user's files, written whole or left as they were: the editor's *Save*, a conflict's, a
//! `.gitignore`, the files exported. `std::fs::write` empties the file first, so a full disk left a
//! piece of the new text and nothing of the old one (EDITOR-3, CONFLICT-7, EDITOR-5 and EDITOR-6 of
//! the search for lost work). `tests/whole_files.rs` reads the sources: nothing else writes one.
//!
//! A file of the working tree ([`overwrite`]) keeps its place: a copy of the new text first, which
//! finds out that the disk is full before the file is touched, then the file itself, never emptied,
//! its old bytes back when that fails. Not a new file renamed over it: on Windows that fails where
//! another program reads the file and lets others write it, which works today, and loses the
//! permissions and the streams of the file (measured on 25/12/2026); on Unix it cuts hard links.
//!
//! A file exported ([`export`]) is written beside its destination, then takes its place.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Where the copies are while a file is written, in the Git directory: a CtrlGit killed meanwhile
/// leaves one ([`left`]).
const COPIES: &str = "ctrlgit-saving";

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// `path`, a file of the working tree at `root`, made `bytes`, or as it was with an error that says
/// so. Created when it is not there; a link is followed, as a write follows it.
pub fn write(root: &str, path: &Path, bytes: &[u8]) -> io::Result<()> {
    match OpenOptions::new().read(true).write(true).open(path) {
        Ok(mut file) => overwrite(root, path, &mut file, bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let file = OpenOptions::new().write(true).create_new(true).open(path)?;
            create(path, file, bytes)
        }
        Err(error) => Err(error),
    }
}

/// `bytes` in `file`, just made at `path`: taken away again when they do not all go in.
pub fn create(path: &Path, mut file: File, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(path);
    })
}

/// `file`, open for reading and writing at `path` in the working tree at `root`, made `bytes`: the
/// file that was opened, whatever has its name since. See the module.
pub fn overwrite(root: &str, path: &Path, file: &mut File, bytes: &[u8]) -> io::Result<()> {
    let old = Overwritten::of(file, bytes.len())?;
    let copy = Copy::of(root, path, bytes)?;
    let Err(error) = put(file, bytes, bytes.len() as u64) else {
        return Ok(());
    };
    if old.back_in(file).is_ok() {
        return Err(as_it_was(&error));
    }
    Err(match copy.and_then(Copy::kept) {
        Some(copy) => io::Error::new(
            error.kind(),
            format!(
                "{error}. The file is not whole any more: your text is in '{}'",
                copy.display()
            ),
        ),
        None => io::Error::new(
            error.kind(),
            format!("{error}. The file is not whole any more: save it again once this is solved"),
        ),
    })
}

/// Written over what is there, made `len` long last: what was there needs no room more to come back.
fn put(file: &mut File, bytes: &[u8], len: u64) -> io::Result<()> {
    file.rewind()?;
    file.write_all(bytes)?;
    file.set_len(len)?;
    file.flush()
}

/// What a write of `len` bytes goes over in a file: its first `len` bytes, no more (a file of any size
/// may be in conflict), and how long it was.
struct Overwritten {
    bytes: Vec<u8>,
    len: u64,
}

impl Overwritten {
    fn of(file: &mut File, len: usize) -> io::Result<Self> {
        let mut bytes = Vec::new();
        file.rewind()?;
        Read::by_ref(file)
            .take(len as u64)
            .read_to_end(&mut bytes)?;
        Ok(Self {
            bytes,
            len: file.metadata()?.len(),
        })
    }

    /// The rest was never touched: the file is cut to length last.
    fn back_in(&self, file: &mut File) -> io::Result<()> {
        put(file, &self.bytes, self.len)
    }
}

fn as_it_was(error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{error}. The file is as it was."))
}

/// The new text, whole, in the Git directory while the file is written. Deleted when dropped.
struct Copy(Option<PathBuf>);

impl Copy {
    /// `None` where there is no Git directory to write in: the old bytes alone protect the file.
    /// An error when the disk of the file has no room, with the file not touched.
    fn of(root: &str, path: &Path, bytes: &[u8]) -> io::Result<Option<Self>> {
        let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
            return Ok(None);
        };
        let folder = dirs.git_dir.join(COPIES);
        // The end of a long name goes: with the numbers it would be too long for the disk.
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name: String = name.chars().take(50).collect();
        let copy = folder.join(format!(
            "{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let written = std::fs::create_dir_all(&folder).and_then(|()| {
            let mut file = private().open(&copy)?;
            file.write_all(bytes)
        });
        let copy = Self(Some(copy));
        match written {
            Ok(()) => Ok(Some(copy)),
            Err(error) if is_full(&error) && same_disk(&folder, path) => Err(as_it_was(&error)),
            Err(_) => Ok(None),
        }
    }

    /// Left where it is.
    fn kept(mut self) -> Option<PathBuf> {
        self.0.take()
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        if let Some(copy) = self.0.take() {
            let _ = std::fs::remove_file(&copy);
            // Only when it is empty.
            let _ = copy.parent().map(std::fs::remove_dir);
        }
    }
}

/// A new file only its user reads: the text may be a `.env`.
fn private() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

/// No room: the disk, the user's quota, or the largest file allowed.
fn is_full(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded | io::ErrorKind::FileTooLarge
    )
}

/// Whether `a` and `b` are on one disk, as far as can be told: yes when it can't.
fn same_disk(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (std::fs::metadata(a), std::fs::metadata(b)) {
            (Ok(a), Ok(b)) => a.dev() == b.dev(),
            _ => true,
        }
    }
    #[cfg(not(unix))]
    {
        let drive = |path: &Path| {
            let path = crate::git::discover::canonical_path(path).ok()?;
            Some(path.components().next()?.as_os_str().to_ascii_lowercase())
        };
        match (drive(a), drive(b)) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        }
    }
}

/// The longest message given to git on a command line, in bytes: Windows cuts one at 32 767 characters, and
/// a quote takes two.
pub(crate) const LONGEST_ON_A_COMMAND_LINE: usize = 10_000;

/// The longest message given to git on standard input, in bytes: what the smallest pipe holds. git reads
/// it only once `pre-commit` has ended, and what does not fit waits in CtrlGit until then: closed
/// meanwhile, git took the piece it had for the message and committed it.
pub(crate) const LONGEST_ON_STANDARD_INPUT: usize = 4_096;

/// A commit message too long for its way to git, whole in a file of the Git directory before git starts
/// (`git commit -F <file>`). Deleted when dropped; a CtrlGit closed meanwhile leaves it, for the git
/// still running.
pub(crate) struct MessageFile {
    path: PathBuf,
    /// The path as git is given it.
    name: String,
}

impl MessageFile {
    /// `None` for a message of `longest` bytes at most: it goes by itself.
    pub(crate) fn of_a_long_one(
        root: &str,
        message: &str,
        longest: usize,
    ) -> io::Result<Option<Self>> {
        if message.len() <= longest {
            return Ok(None);
        }
        let dirs = crate::git::gitdir::resolve_git_dirs(Path::new(root))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no Git directory"))?;
        // Whole, and not in the form Windows gives (`\\?\C:\…`): git does not open that one.
        let git_dir = crate::git::discover::canonical_path(&dirs.git_dir)?;
        let (path, mut file) = loop {
            let path = git_dir.join(format!(
                "ctrlgit-message-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match private().open(&path) {
                Ok(file) => break (path, file),
                // Left by a CtrlGit that had the same number of process.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        };
        let name = path.to_string_lossy().into_owned();
        let message_file = Self { path, name };
        file.write_all(message.as_bytes())?;
        Ok(Some(message_file))
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }
}

impl Drop for MessageFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A new, empty folder beside the copies, for files held while git writes them
/// (`ops::held_files`): one a CtrlGit killed meanwhile leaves is found with them ([`left`]).
pub(crate) fn new_folder(root: &str) -> io::Result<PathBuf> {
    let dirs = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no Git directory"))?;
    let folder = dirs.git_dir.join(COPIES).join(format!(
        "{}-{}-files",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// The copies a CtrlGit killed as it wrote a file left in the Git directory of `root`: each has the
/// text whole, the file may not. One look at a folder that is not there.
pub fn left(root: &str) -> Vec<PathBuf> {
    let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) else {
        return Vec::new();
    };
    let own = format!("{}-", std::process::id());
    let mut left: Vec<PathBuf> = std::fs::read_dir(dirs.git_dir.join(COPIES))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with(&own))
        .map(|entry| entry.path())
        .collect();
    left.sort();
    left
}

/// The file at `destination` made `bytes`, or as it was: written beside it, then in its place.
pub fn export(destination: &Path, bytes: &[u8]) -> io::Result<()> {
    export_with(destination, |beside| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(beside)?;
        file.write_all(bytes)
    })
}

/// [`export`] of what `write` puts in the path it is given, a new file beside `destination`.
pub fn export_with<E: From<io::Error>>(
    destination: &Path,
    write: impl FnOnce(&Path) -> Result<(), E>,
) -> Result<(), E> {
    // Through a link: the file it leads to, there or not.
    // Not in the form Windows gives (`\\?\C:\…`), which git does not open.
    let target = crate::git::discover::canonical_path(destination).unwrap_or_else(|_| {
        let mut target = destination.to_path_buf();
        // As many as Linux follows.
        for _ in 0..40 {
            match (std::fs::read_link(&target), target.parent()) {
                (Ok(to), Some(folder)) => target = folder.join(to),
                _ => break,
            }
        }
        target
    });
    let there = std::fs::metadata(&target).ok();
    // A rename goes over a read-only file, which a write does not.
    if there.as_ref().is_some_and(|meta| meta.is_file()) {
        OpenOptions::new().write(true).open(&target)?;
    }
    if there.as_ref().is_some_and(|meta| !meta.is_file()) {
        // A device or a pipe has no content to lose; a folder is refused as ever.
        return write(&target);
    }
    let name = format!(
        ".ctrlgit-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let mut beside = target.with_file_name(&name);
    let mut elsewhere = None;
    // A folder that takes no new file: from another one, over the file there.
    if there.is_some() {
        match private().open(&beside) {
            Ok(_) => std::fs::remove_file(&beside)?,
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                let folder = crate::mergetool::private_temp_dir("ctrlgit-export")
                    .map_err(|error| io::Error::other(error.to_string()))?;
                beside = folder.join(&name);
                elsewhere = Some(folder);
            }
            Err(_) => {}
        }
    }
    let done = write(&beside).and_then(|()| {
        if let Some(there) = &there {
            #[cfg(unix)]
            std::fs::set_permissions(&beside, there.permissions())?;
            #[cfg(not(unix))]
            let _ = there;
        }
        take_the_place(&beside, &target).map_err(E::from)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    if let Some(folder) = elsewhere {
        let _ = std::fs::remove_dir_all(folder);
    }
    done
}

/// Renames `beside` over `target`; where Windows does not let it (a program reads the file and lets
/// others write it), copies its bytes into it.
fn take_the_place(beside: &Path, target: &Path) -> io::Result<()> {
    let Err(error) = std::fs::rename(beside, target) else {
        return Ok(());
    };
    let Ok(mut file) = OpenOptions::new().read(true).write(true).open(target) else {
        return Err(error);
    };
    let bytes = std::fs::read(beside)?;
    let old = Overwritten::of(&mut file, bytes.len())?;
    if let Err(error) = put(&mut file, &bytes, bytes.len() as u64) {
        return Err(match old.back_in(&mut file) {
            Ok(()) => as_it_was(&error),
            Err(_) => error,
        });
    }
    let _ = std::fs::remove_file(beside);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file left by a CtrlGit that had the same process number is passed over, and stays.
    #[test]
    #[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
    fn commit_create__a_message_file_left_by_another_ctrlgit_stops_nothing() {
        let root = std::env::temp_dir().join(format!(
            "ctrlgit_message_left_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let git_dir = root.join(".git");
        std::fs::create_dir_all(&git_dir).unwrap();
        let next = NEXT.load(Ordering::Relaxed);
        let left = |n: usize| git_dir.join(format!("ctrlgit-message-{}-{n}", std::process::id()));
        for n in next..next + 100 {
            std::fs::write(left(n), "left").unwrap();
        }
        let message = "m".repeat(LONGEST_ON_STANDARD_INPUT + 1);
        let root_text = root.to_str().unwrap();
        let file = MessageFile::of_a_long_one(root_text, &message, LONGEST_ON_STANDARD_INPUT)
            .expect("the next number")
            .expect("a long one");
        assert_eq!(std::fs::read_to_string(file.name()).unwrap(), message);
        let name = PathBuf::from(file.name());
        drop(file);
        assert!(!name.exists());
        for n in next..next + 100 {
            assert_eq!(std::fs::read_to_string(left(n)).unwrap(), "left");
        }
        let short = &message[1..];
        assert!(
            MessageFile::of_a_long_one(root_text, short, LONGEST_ON_STANDARD_INPUT)
                .unwrap()
                .is_none()
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
