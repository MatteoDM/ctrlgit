//! The permissions of a file git writes again. git keeps one bit of them, whether it is executable: a
//! private key (`0600`) set aside in a stash, or changed by a `git apply`, came back readable by everyone
//! (CHECKOUT-11 of the search for lost work). Where CtrlGit has git write a file of the user's again, on
//! its own, the others go back as they were. On Windows there are none.

use super::*;

/// The permissions of the files with changes, the untracked ones too, read before they are set aside.
pub(crate) struct Permissions {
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
                    let path = Path::new(root).join(std::ffi::OsStr::from_bytes(path));
                    let meta = std::fs::symlink_metadata(&path).ok()?;
                    meta.is_file().then(|| (path, meta.permissions().mode()))
                })
                .collect();
            Self { of }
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
            as_they_were(path, *mode);
        }
    }
}

/// Gives the file at `path` the permissions `mode` it had, when git wrote it again. Not when what git has
/// of them changed: the file became executable, or no longer is.
#[cfg(unix)]
pub(crate) fn as_they_were(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    let now = meta.permissions().mode();
    let executable = |mode: u32| mode & 0o100 != 0;
    if !meta.is_file() || now == mode || executable(now) != executable(mode) {
        return;
    }
    if let Err(error) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)) {
        log::warn!("the permissions of {} stay git's: {error}", path.display());
    }
}
