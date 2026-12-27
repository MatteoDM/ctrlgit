//! The permissions of a file git writes again. git keeps one bit of them, whether it is executable: a
//! private key (`0600`) set aside in a stash, or changed by a `git apply`, came back readable by everyone
//! (CHECKOUT-11 of the search for lost work). Where CtrlGit has git write a file of the user's again, on
//! its own, the others go back as they were. On Windows there are none.

#[cfg(unix)]
use super::*;

/// The permissions of the files with changes, the untracked ones too, read before they are set aside.
pub(crate) struct Permissions {
    #[cfg(unix)]
    root: PathBuf,
    #[cfg(unix)]
    of: Vec<(PathBuf, u32)>,
}

impl Permissions {
    /// One `git status`, on a system that has permissions.
    pub(crate) fn of_the_changes(root: &str) -> Self {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            use std::os::unix::fs::PermissionsExt;
            let args = [
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--ignore-submodules=all",
                "--no-renames",
            ];
            // Not read: they come back as git writes them.
            let listed = git_exec_bytes(root, &args).unwrap_or_default();
            let of = listed
                .split(|byte| *byte == 0)
                .filter_map(|entry| entry.get(3..))
                .filter_map(|path| {
                    let path = PathBuf::from(std::ffi::OsStr::from_bytes(path));
                    let meta = std::fs::symlink_metadata(Path::new(root).join(&path)).ok()?;
                    meta.is_file().then(|| (path, meta.permissions().mode()))
                })
                .collect();
            Self {
                root: PathBuf::from(root),
                of,
            }
        }
        #[cfg(not(unix))]
        {
            let _ = root;
            Self {}
        }
    }

    /// Gives them back, once the files are.
    pub(crate) fn put_back(&self) {
        #[cfg(unix)]
        for (path, mode) in &self.of {
            as_they_were(&self.root, path, *mode);
        }
    }
}

/// Gives the file at `path` of the working tree at `root` the permissions `mode` it had, when git wrote it
/// again: read, write and execute, on the file itself, never one reached through a link. Not when what git
/// has of them changed: the file became executable, or no longer is.
#[cfg(unix)]
pub(crate) fn as_they_were(root: &Path, path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let (Some(root), Some(path)) = (root.to_str(), path.to_str()) else {
        return;
    };
    let Ok((file, meta)) = crate::contained::open_regular_file_within(root, path) else {
        return;
    };
    let now = meta.permissions().mode();
    let executable = |mode: u32| mode & 0o100 != 0;
    let before = now & !0o777 | mode & 0o777;
    if now == before || executable(now) != executable(mode) {
        return;
    }
    if let Err(error) = file.set_permissions(std::fs::Permissions::from_mode(before)) {
        log::warn!("the permissions of {path} stay git's: {error}");
    }
}
