//! The files a `git apply` writes, held under a second name while it runs. git deletes every file a
//! patch touches, then writes them one by one: one it cannot write (held open by another program, a
//! full disk, a filter that fails) leaves it empty and the ones after it gone, with the changes no
//! commit has (STAGELINES-7, PICKAPPLY-3, RESTOREFILE-7 of the search for lost work).
//!
//! The second name is a hard link in the Git directory: nothing is copied, so a full disk does not
//! stop it, and Windows makes one of a file another program holds open. git unlinks the file and
//! makes another, so the link keeps the one of before (2.35 to 2.56, `--index` and `--3way` too).

use super::*;
use crate::whole_files;

/// With `-c`, before every `git apply` over held files, and those that look at them after: a second name
/// moves the file's change time, and `--index` and `--3way`, which do not refresh the index, would take
/// each file for a changed one ("does not match index"). Its size, content's time and inode still count.
pub(crate) const HELD: &str = "core.trustctime=false";

/// What was at each path of a patch.
pub(crate) struct Held {
    root: PathBuf,
    /// Deleted when dropped, unless a file could not go back.
    folder: Option<PathBuf>,
    files: Vec<(PathBuf, Before)>,
    /// The folders above them that were not there, the deepest first.
    new_folders: Vec<PathBuf>,
}

enum Before {
    /// Its second name.
    File(PathBuf),
    /// A symbolic link, by where it leads.
    Link(PathBuf),
    /// No file: one there now is git's.
    Nothing,
    /// A folder, or what cannot be held: git's own refusal.
    Other,
}

/// What [`Held::put_back`] did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PutBackNow {
    /// git had changed nothing: it refused before it wrote.
    NothingToDo,
    /// Every file is as it was.
    Done,
    /// These are not, with where what they were is.
    NotAll(String),
}

impl Held {
    /// Holds the files at `paths` of the working tree at `root`. An error, with nothing done, when one
    /// cannot be: no second name can be made of it there, and there is no room for a copy.
    pub(crate) fn of(root: &str, paths: &[PathBuf]) -> std::io::Result<Self> {
        let mut held = Self {
            root: PathBuf::from(root),
            folder: None,
            files: Vec::new(),
            new_folders: Vec::new(),
        };
        for (at, path) in paths.iter().enumerate() {
            let full = held.root.join(path);
            let before = match std::fs::symlink_metadata(&full) {
                Err(_) => {
                    let mut above = full.parent();
                    while let Some(folder) = above.filter(|folder| !folder.exists()) {
                        if !held.new_folders.iter().any(|known| known == folder) {
                            held.new_folders.push(folder.to_path_buf());
                        }
                        above = folder.parent();
                    }
                    Before::Nothing
                }
                Ok(meta) if meta.is_symlink() => Before::Link(std::fs::read_link(&full)?),
                Ok(meta) if meta.is_file() => {
                    let folder = match &held.folder {
                        Some(folder) => folder.clone(),
                        None => {
                            let folder = whole_files::new_folder(root)?;
                            held.folder = Some(folder.clone());
                            folder
                        }
                    };
                    // Not with its name: a long one would be too long.
                    let kept = folder.join(at.to_string());
                    if std::fs::hard_link(&full, &kept).is_err() {
                        super::set_aside::copy_to_new(&full, &kept, &meta)?;
                    }
                    Before::File(kept)
                }
                Ok(_) => Before::Other,
            };
            held.files.push((path.clone(), before));
        }
        held.new_folders
            .sort_by_key(|folder| std::cmp::Reverse(folder.components().count()));
        Ok(held)
    }

    /// After git wrote the files: git gives a file it writes again the permissions of a new one.
    pub(crate) fn keep_permissions(&self) {
        #[cfg(unix)]
        for (path, before) in &self.files {
            use std::os::unix::fs::PermissionsExt;
            if let Before::File(kept) = before
                && let Ok(meta) = std::fs::symlink_metadata(kept)
            {
                super::permissions::as_they_were(&self.root, path, meta.permissions().mode());
            }
        }
    }

    /// After git failed: each file as it was, those git had made taken away. Again after another try.
    pub(crate) fn put_back(&mut self) -> PutBackNow {
        let mut changed = false;
        let mut left = Vec::new();
        for (path, before) in &self.files {
            let full = self.root.join(path);
            let there = std::fs::symlink_metadata(&full).ok();
            let done = match before {
                Before::Other => continue,
                Before::Nothing => match there {
                    Some(meta) if !meta.is_dir() => std::fs::remove_file(&full),
                    _ => continue,
                },
                Before::Link(target) => {
                    if std::fs::read_link(&full).is_ok_and(|now| now == *target) {
                        continue;
                    }
                    make_link(target, &full, there.is_some())
                }
                Before::File(kept) => {
                    if there.is_some() && is_same_file(kept, &full) {
                        continue;
                    }
                    again(kept, &full, there.is_some())
                }
            };
            changed = true;
            if let Err(error) = done {
                let path = path.display();
                left.push(match before {
                    Before::File(kept) => {
                        format!(
                            "'{path}' ({error}; as it was, it is in '{}')",
                            kept.display()
                        )
                    }
                    _ => format!("'{path}' ({error})"),
                });
            }
        }
        for folder in &self.new_folders {
            // Only when it is empty.
            let _ = std::fs::remove_dir(folder);
        }
        if !left.is_empty() {
            // What it holds is the only one now.
            self.folder = None;
            return PutBackNow::NotAll(left.join(", "));
        }
        if changed {
            PutBackNow::Done
        } else {
            PutBackNow::NothingToDo
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(folder) = self.folder.take() {
            let _ = std::fs::remove_dir_all(&folder);
            let _ = folder.parent().map(std::fs::remove_dir);
        }
    }
}

/// The file `kept` at `full` too, in place of what git left there. It stays held, for another try.
fn again(kept: &Path, full: &Path, there: bool) -> std::io::Result<()> {
    if there {
        std::fs::remove_file(full)?;
    } else if let Some(folder) = full.parent() {
        // git takes away a folder it empties.
        std::fs::create_dir_all(folder)?;
    }
    if std::fs::hard_link(kept, full).is_ok() {
        return Ok(());
    }
    super::set_aside::copy_to_new(kept, full, &std::fs::symlink_metadata(kept)?)
}

fn make_link(target: &Path, full: &Path, there: bool) -> std::io::Result<()> {
    if there {
        std::fs::remove_file(full)?;
    } else if let Some(folder) = full.parent() {
        std::fs::create_dir_all(folder)?;
    }
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, full);
    #[cfg(windows)]
    return if std::fs::metadata(full.parent().unwrap_or(full).join(target))
        .is_ok_and(|meta| meta.is_dir())
    {
        std::os::windows::fs::symlink_dir(target, full)
    } else {
        std::os::windows::fs::symlink_file(target, full)
    };
}

/// Whether the held file `kept` is still the one at `full`: never replaced by git. On Windows, and
/// where `kept` is a copy, by what they hold.
fn is_same_file(kept: &Path, full: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let id = |path: &Path| {
            std::fs::symlink_metadata(path)
                .ok()
                .map(|meta| (meta.dev(), meta.ino()))
        };
        if id(kept).is_some() && id(kept) == id(full) {
            return true;
        }
    }
    let read = |path: &Path| std::fs::read(path).ok();
    let size = |path: &Path| std::fs::metadata(path).ok().map(|meta| meta.len());
    size(kept) == size(full) && read(kept).is_some_and(|kept| Some(kept) == read(full))
}

/// The paths `patch` names, as git reads them with `-p1`, bytes that are not UTF-8 included: rather one
/// more (a line of a hunk that looks like a header) than one less, as one that is not there costs a look.
pub(crate) fn paths_of(patch: &[u8]) -> Vec<PathBuf> {
    let mut paths = std::collections::BTreeSet::new();
    let mut add = |name: &[u8], strip: bool| {
        let name = super::sparse::c_unquoted_bytes(name);
        let name = if strip {
            match name.iter().position(|byte| *byte == b'/') {
                Some(at) => &name[at + 1..],
                None => return,
            }
        } else {
            &name[..]
        };
        let path = path_of_bytes(name);
        // Never out of the working tree: git refuses such a patch.
        let inside = path
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)));
        if inside && !name.is_empty() {
            paths.insert(path);
        }
    };
    for line in patch.split(|byte| *byte == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let starts = |starts: &[&str]| {
            starts
                .iter()
                .find_map(|start| line.strip_prefix(start.as_bytes()))
        };
        if let Some(name) = starts(&["--- ", "+++ "]) {
            let whole = name.split(|byte| *byte == b'\t').next().unwrap_or(name);
            if whole == b"/dev/null" {
                continue;
            }
            add(whole, true);
            // The date `diff -u` writes after the name follows a tab, or spaces: git tells one from a
            // name by its form, here every place it may start at.
            if whole.len() == name.len() && !name.starts_with(b"\"") {
                for (at, _) in name.iter().enumerate().filter(|(_, byte)| **byte == b' ') {
                    add(&name[..at], true);
                }
            }
        } else if let Some(name) = starts(&["rename from ", "rename to ", "copy from ", "copy to "])
        {
            add(name, false);
        } else if let Some(names) = starts(&["diff --git "]) {
            // The only name of a binary file, of an empty one or of a change of mode: twice the same.
            if let Some(quoted) = names.strip_prefix(b"\"") {
                let mut escaped = false;
                let end = quoted.iter().position(|byte| {
                    let ends = *byte == b'"' && !escaped;
                    escaped = *byte == b'\\' && !escaped;
                    ends
                });
                if let Some(end) = end {
                    add(&names[..end + 2], true);
                }
            } else if names.len() % 2 == 1 {
                add(&names[..names.len() / 2], true);
            }
        }
    }
    paths.into_iter().collect()
}

fn path_of_bytes(name: &[u8]) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(name))
    }
    // git takes names for UTF-8 there.
    #[cfg(not(unix))]
    PathBuf::from(String::from_utf8_lossy(name).into_owned())
}

/// Runs `git apply` (`run`) with the files of `paths` held. When it fails after it began to write, they
/// go back, and the error says so, starting with `nothing_done` ("Nothing was discarded").
pub(crate) fn applying<T>(
    held: &mut Held,
    nothing_done: &str,
    run: impl FnOnce() -> AppResult<T>,
) -> Result<T, Failed> {
    let done = run().inspect(|_| held.keep_permissions());
    done.map_err(|error| match held.put_back() {
        PutBackNow::NothingToDo => Failed {
            error,
            had_begun: false,
        },
        PutBackNow::Done => Failed {
            error: AppError::Refused(format!(
                "{nothing_done}, and every file is as it was. {error}"
            )),
            had_begun: true,
        },
        PutBackNow::NotAll(left) => Failed {
            error: AppError::General(format!(
                "{nothing_done}, but git had begun, and could not be put back: {left}. {error}"
            )),
            had_begun: true,
        },
    })
}

/// A `git apply` that failed.
pub(crate) struct Failed {
    pub(crate) error: AppError,
    /// It was writing the files, now as they were: a patch that applies, so no other way to apply it
    /// would do better.
    pub(crate) had_begun: bool,
}

/// Holds the files at `paths`, or says why nothing was done.
pub(crate) fn hold(root: &str, paths: &[PathBuf], nothing_done: &str) -> AppResult<Held> {
    Held::of(root, paths).map_err(|error| {
        AppError::Refused(format!(
            "{nothing_done}: the files could not be kept aside first ({error})."
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paths_of_a_patch_are_read_as_git_writes_them() {
        let patch = "diff --git a/dir/a b.txt b/dir/a b.txt\nindex 1..2 100644\n--- a/dir/a b.txt\t\n+++ b/dir/a b.txt\t\n@@ -1 +1 @@\n-x\n+y\n\
            diff --git a/old.txt b/new.txt\nsimilarity index 90%\nrename from old.txt\nrename to new.txt\n\
            diff --git \"a/t\\tab\" \"b/t\\tab\"\nold mode 100644\nnew mode 100755\n\
            diff --git a/pic.bin b/pic.bin\nindex 1..2\nGIT binary patch\n\
            diff --git a/gone b/gone\ndeleted file mode 100644\n--- a/gone\n+++ /dev/null\n\
            diff --git a/caf\u{e9} b/caf\u{e9}\nnew file mode 100644\n--- /dev/null\r\n+++ b/caf\u{e9}\r\n\
            --- a/../out\n";
        assert_eq!(
            paths_of(patch.as_bytes()),
            [
                "caf\u{e9}",
                "dir/a b.txt",
                "gone",
                "new.txt",
                "old.txt",
                "pic.bin",
                "t\tab"
            ]
            .map(PathBuf::from)
        );
        // A date after spaces, and a name that is not UTF-8.
        let dated = paths_of(b"--- a/my file.c  2020-01-01 00:00:00.0 +0000\n");
        assert!(dated.contains(&PathBuf::from("my file.c")), "{dated:?}");
        #[cfg(unix)]
        assert_eq!(
            paths_of(b"--- \"a/caf\\351\"\n+++ b/caf\xe9\n"),
            [path_of_bytes(b"caf\xe9")]
        );
    }
}
