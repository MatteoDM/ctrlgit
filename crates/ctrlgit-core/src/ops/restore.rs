//! A file brought back as a commit or a branch has it (`git restore --source`, what
//! `git checkout <rev> -- <path>` does), and a version of a file saved somewhere else.

use super::*;

/// What [`restore_file_from`] did to the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoredFile {
    /// The file is now the revision's, in the index and the working tree.
    Written,
    /// The revision has no such file, and removing it was asked for: it is gone from the index
    /// and the working tree, as before the commit that added it.
    Removed,
}

/// What `rev` has at `path`: `Some((mode, type))` of the entry named exactly `path`
/// (`git ls-tree`, one process, whatever the path's characters: its paths are matched as
/// written, never as patterns), `None` when `rev` has nothing there.
fn entry_at(root: &str, rev: &str, path: &str) -> AppResult<Option<(String, String)>> {
    let output = git_exec_bytes(root, &["ls-tree", "-z", rev, "--", path])?;
    Ok(output.split(|b| *b == 0).find_map(|record| {
        let record = std::str::from_utf8(record).ok()?;
        let (meta, name) = record.split_once('\t')?;
        if name != path {
            return None;
        }
        let mut fields = meta.split(' ');
        let mode = fields.next()?.to_string();
        let kind = fields.next()?.to_string();
        Some((mode, kind))
    }))
}

/// Brings `path` back as `rev` has it, in the index and in the working tree, as
/// `git checkout <rev> -- <path>` does (`git restore --source=<rev> --staged --worktree`): the
/// filters, the line endings and the mode of a checkout, and the file staged as restored, as
/// GitKraken's *Checkout file* and GitLens's *Restore* leave it. What the file had uncommitted
/// is lost: the caller asks first.
///
/// Refused, with nothing changed: a revision that reads as an option, a file in conflict (a
/// merge or rebase in progress decides it), a path that is a folder or a submodule in `rev`,
/// and a path `rev` doesn't have — unless `remove_if_absent`, for the version before the commit
/// that added the file: then the file is removed, as it was.
pub fn restore_file_from(
    root: &str,
    rev: &str,
    path: &str,
    remove_if_absent: bool,
) -> AppResult<RestoredFile> {
    not_an_option(rev, "revision")?;
    if get_unresolved_conflict_paths(root)?
        .iter()
        .any(|conflicted| conflicted == path)
    {
        return Err(AppError::General(format!(
            "'{path}' is in conflict: resolve it, or abort the operation in progress, before restoring it."
        )));
    }
    let restored = match entry_at(root, rev, path)? {
        Some((_, kind)) if kind == "blob" => RestoredFile::Written,
        Some((_, kind)) if kind == "tree" => {
            return Err(AppError::General(format!(
                "'{path}' is a folder in '{rev}', not a file."
            )));
        }
        Some(_) => {
            return Err(AppError::General(format!(
                "'{path}' is a submodule in '{rev}': update the submodule instead."
            )));
        }
        None if remove_if_absent => RestoredFile::Removed,
        None => {
            return Err(AppError::General(format!("'{rev}' has no file '{path}'.")));
        }
    };
    let source = format!("--source={rev}");
    let pathspec = format!(":(literal){path}");
    git_exec(
        root,
        &[
            "restore",
            &source,
            "--staged",
            "--worktree",
            "--",
            &pathspec,
        ],
    )?;
    Ok(restored)
}

/// Saves `path` as `rev` has it to `destination`, as a checkout would write it
/// (`git cat-file --filters`: line endings and `smudge` filters such as Git LFS's, so an LFS
/// file is saved with its content, not its pointer). Nothing in the repository changes.
pub fn save_file_at_revision(
    root: &str,
    rev: &str,
    path: &str,
    destination: &Path,
) -> AppResult<()> {
    not_an_option(rev, "revision")?;
    match entry_at(root, rev, path)? {
        Some((_, kind)) if kind == "blob" => {}
        Some(_) => {
            return Err(AppError::General(format!(
                "'{path}' is not a file in '{rev}'."
            )));
        }
        None => {
            return Err(AppError::General(format!("'{rev}' has no file '{path}'.")));
        }
    }
    let bytes = git_exec_bytes(root, &["cat-file", "--filters", &format!("{rev}:{path}")])?;
    std::fs::write(destination, bytes)
        .map_err(|e| AppError::General(format!("Could not write '{}': {e}", destination.display())))
}
