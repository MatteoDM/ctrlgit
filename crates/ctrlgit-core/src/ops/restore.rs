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

/// The `paths` whose content in the working tree or the index is not in `HEAD`: changed,
/// staged, untracked or ignored (`git status --ignored`, one process per command line, read
/// when it is asked, not from a snapshot), and the files under a path that is a folder of the
/// working tree (a restore of the file `x` over an untracked folder `x/` deletes what is in
/// it). A restore of one of them replaces work no commit holds.
pub fn uncommitted_paths(root: &str, paths: &[String]) -> AppResult<Vec<String>> {
    let pathspecs: Vec<String> = paths.iter().map(|p| format!(":(literal){p}")).collect();
    let mut found = Vec::new();
    for batch in command_line_batches(&pathspecs) {
        let mut args = vec![
            "status",
            "--porcelain=v1",
            "-z",
            // Each ignored file, not only the folder a pattern ignores whole (`secrets/`).
            "--ignored=traditional",
            "--untracked-files=all",
            "--",
        ];
        args.extend(batch.iter().map(String::as_str));
        let output = git_exec(root, &args)?;
        let mut entries = output.split('\0');
        while let Some(entry) = entries.next() {
            if entry.len() < 4 {
                continue;
            }
            let (code, path) = entry.split_at(3);
            if code.starts_with('R') || code.starts_with('C') {
                // The name it had, which follows: not a file of the working tree.
                entries.next();
            }
            found.push(path.to_string());
        }
    }
    // A path asked for, or a file under one that is a folder now.
    found.retain(|path| {
        paths.iter().any(|asked| {
            path == asked
                || path
                    .strip_prefix(asked.trim_end_matches('/'))
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    });
    found.sort();
    found.dedup();
    Ok(found)
}

/// With *Move discarded files to the bin* on, the `paths` with work no commit holds go to the
/// bin as they are, before a restore replaces them, as a discard does. When the bin refuses
/// them nothing is restored, and the error says so, starting with `nothing_done` ("Nothing was
/// restored", "Nothing was undone"), and why: the bin's answer, and the files it took before it
/// refused (a bin moves them one by one), which are no longer where they were.
pub(super) fn trash_before_restoring(
    root: &str,
    paths: &[String],
    nothing_done: &str,
) -> AppResult<()> {
    if !crate::trash::discards_go_to_trash() {
        return Ok(());
    }
    let listed = uncommitted_paths(root, paths)?;
    let files: Vec<(&String, std::path::PathBuf)> = listed
        .iter()
        .map(|path| (path, std::path::Path::new(root).join(path)))
        .filter(|(_, path)| path.symlink_metadata().is_ok_and(|meta| meta.is_file()))
        .collect();
    let full: Vec<std::path::PathBuf> = files.iter().map(|(_, path)| path.clone()).collect();
    crate::trash::move_to_trash(&full).map_err(|error| {
        let bin = crate::trash::bin_name();
        // One look at the disk per file, only once the bin refused.
        let taken: Vec<&str> = files
            .iter()
            .filter(|(_, path)| path.symlink_metadata().is_err())
            .map(|(name, _)| name.as_str())
            .collect();
        let off = format!(
            "turn off Settings → Confirmations → Move discarded files to the {bin} (the palette's Preferences: Confirmations)"
        );
        AppError::General(match taken.as_slice() {
            [] => format!(
                "{nothing_done}: the {bin} refused the files it would replace ({error}), so git did not run and every file is as it was. To go on without the {bin}, {off}."
            ),
            [one] => format!(
                "{nothing_done} by git: the {bin} took '{one}', then refused the other files ({error}). '{one}' is in the {bin}; the rest is as it was. Put it back from the {bin}, or {off}."
            ),
            [first, ..] => format!(
                "{nothing_done} by git: the {bin} took {} of the files ('{first}'…), then refused the others ({error}). Those are in the {bin}; the rest is as it was. Put them back from the {bin}, or {off}.",
                taken.len()
            ),
        })
    })
}

/// Brings `path` back as `rev` has it, in the index and in the working tree, as
/// `git checkout <rev> -- <path>` does (`git restore --source=<rev> --staged --worktree`): the
/// filters, the line endings and the mode of a checkout, and the file staged as restored, as
/// GitKraken's *Checkout file* and GitLens's *Restore* leave it. What the file had uncommitted
/// is replaced: the caller asks first ([`uncommitted_paths`]), and with the bin on it goes
/// there.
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
    trash_before_restoring(root, &[path.to_string()], "Nothing was restored")?;
    let source = format!("--source={rev}");
    let pathspec = format!(":(literal){path}");
    git_exec(
        root,
        &[
            "restore",
            super::index::NO_RECURSE_SUBMODULES,
            &source,
            "--staged",
            "--worktree",
            "--",
            &pathspec,
        ],
    )?;
    Ok(restored)
}

/// What [`restore_files_from`] did: the files written as the revision has them, and the ones
/// it lacks that were removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestoredFiles {
    pub written: Vec<String>,
    pub removed: Vec<String>,
}

/// [`restore_file_from`] for many files at once (a folder, a whole comparison): a few git
/// processes whatever their number, not two per file. With `remove_if_absent` a file `rev`
/// doesn't have is removed when it is tracked, and left alone when it is neither in `rev` nor
/// in the index (nothing to do); without it, such a file refuses the whole restore.
///
/// Refused, with nothing changed: a revision that reads as an option, a file in conflict, a
/// path that is a folder or a submodule in `rev`.
pub fn restore_files_from(
    root: &str,
    rev: &str,
    paths: &[String],
    remove_if_absent: bool,
) -> AppResult<RestoredFiles> {
    not_an_option(rev, "revision")?;
    let mut paths: Vec<String> = paths.to_vec();
    paths.sort();
    paths.dedup();
    if paths.is_empty() {
        return Ok(RestoredFiles::default());
    }
    let conflicted: std::collections::HashSet<String> =
        get_unresolved_conflict_paths(root)?.into_iter().collect();
    if let Some(path) = paths.iter().find(|p| conflicted.contains(*p)) {
        return Err(AppError::General(format!(
            "'{path}' is in conflict: resolve it, or abort the operation in progress, before restoring it."
        )));
    }
    // What `rev` has at each path, one `git ls-tree` per command line.
    let mut kinds: std::collections::HashMap<String, String> = Default::default();
    for batch in command_line_batches(&paths) {
        let mut args = vec!["ls-tree", "-z", rev, "--"];
        args.extend(batch.iter().map(String::as_str));
        let output = git_exec_bytes(root, &args)?;
        for record in output.split(|b| *b == 0) {
            let Ok(record) = std::str::from_utf8(record) else {
                continue;
            };
            if let Some((meta, name)) = record.split_once('\t')
                && let Some(kind) = meta.split(' ').nth(1)
            {
                kinds.insert(name.to_string(), kind.to_string());
            }
        }
    }
    if let Some((path, kind)) = paths
        .iter()
        .find_map(|p| kinds.get(p).filter(|k| *k != "blob").map(|k| (p, k)))
    {
        return Err(AppError::General(if kind == "tree" {
            format!("'{path}' is a folder in '{rev}', not a file.")
        } else {
            format!("'{path}' is a submodule in '{rev}': update the submodule instead.")
        }));
    }
    let (written, absent): (Vec<String>, Vec<String>) =
        paths.into_iter().partition(|p| kinds.contains_key(p));
    if !absent.is_empty() && !remove_if_absent {
        return Err(AppError::General(format!(
            "'{rev}' has no file '{}'{}.",
            absent[0],
            match absent.len() {
                1 => String::new(),
                n => format!(" (and {} more)", n - 1),
            }
        )));
    }
    // A file `rev` lacks is removed only when it is tracked: `git restore` refuses a pathspec
    // that matches nothing.
    let mut removed = Vec::new();
    for batch in command_line_batches(&absent) {
        let mut args = vec!["ls-files".to_string(), "-z".into(), "--".into()];
        args.extend(batch.iter().map(|p| format!(":(literal){p}")));
        let output = git_exec_bytes(root, &args)?;
        removed.extend(
            output
                .split(|b| *b == 0)
                .filter_map(|p| std::str::from_utf8(p).ok())
                .filter(|p| !p.is_empty())
                .map(str::to_string),
        );
    }
    removed.sort();
    removed.dedup();
    let source = format!("--source={rev}");
    let all: Vec<String> = written.iter().chain(&removed).cloned().collect();
    trash_before_restoring(root, &all, "Nothing was restored")?;
    for batch in command_line_batches(&all) {
        let mut args = vec![
            "restore".to_string(),
            super::index::NO_RECURSE_SUBMODULES.into(),
            source.clone(),
            "--staged".into(),
            "--worktree".into(),
            "--".into(),
        ];
        args.extend(batch.iter().map(|p| format!(":(literal){p}")));
        git_exec(root, &args)?;
    }
    Ok(RestoredFiles { written, removed })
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
