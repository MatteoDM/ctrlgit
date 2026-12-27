//! A file brought back as a commit or a branch has it (`git restore --source`, what
//! `git checkout <rev> -- <path>` does), and a version of a file saved somewhere else.

use super::working_tree_preview::WorkingTreePreview;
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

/// What [`restore_file_reporting`] did: to the file, and whether the bin took what it replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileRestored {
    pub file: RestoredFile,
    /// The bin took the version the restore replaced (or what stood where it goes) first.
    pub binned: bool,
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
/// when it is asked, not from a snapshot), the files under a path that is a folder of the
/// working tree (a restore of the file `x` over an untracked folder `x/` deletes what is in
/// it), and a file or a link where a folder of a path is (a restore of `d/x` over a file `d`
/// deletes it, code review 2026-11-26, section 13, R2). A restore of one of them replaces work
/// no commit holds. A `stat` per folder above the paths, each once.
///
/// Where the disk ignores case, a file that has another case of a path is that path's, and is named as
/// git lists it ([`super::letter_case::other_names`]).
pub fn uncommitted_paths(root: &str, paths: &[String]) -> AppResult<Vec<String>> {
    let files: Vec<(&str, bool)> = paths.iter().map(|path| (path.as_str(), false)).collect();
    let in_the_way: Vec<String> = super::working_tree_guard::in_the_way(root, &files)
        .into_iter()
        .filter_map(|way| match way {
            super::working_tree_guard::InTheWay::File { at, .. } => Some(at),
            super::working_tree_guard::InTheWay::Folder { .. } => None,
        })
        .collect();
    let mut in_the_way = in_the_way;
    in_the_way.extend(super::letter_case::other_names(root, &in_the_way)?);
    let mut paths = paths.to_vec();
    paths.extend(super::letter_case::other_names(root, &paths)?);
    let paths = &paths[..];
    let pathspecs: Vec<String> = paths
        .iter()
        .chain(&in_the_way)
        .map(|p| format!(":(literal){p}"))
        .collect();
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
    // Where the file goes there is a folder now: git deletes it with the files in it marked Skip
    // Worktree or Assume Unchanged, which no status lists (RESTOREFILE-2 of the search for lost work); so
    // it does a marked file where a folder goes.
    let folders: Vec<String> = paths
        .iter()
        .filter(|path| {
            std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|meta| meta.is_dir())
        })
        .map(|path| format!("{}/", path.trim_end_matches('/')))
        .collect();
    if !folders.is_empty() || !in_the_way.is_empty() {
        let (assumed, skipped) = super::working_tree_guard::locally_marked_files(root)?;
        found.extend(
            assumed
                .union(&skipped)
                .filter(|path| {
                    in_the_way.contains(path)
                        || folders.iter().any(|folder| path.starts_with(folder))
                })
                .filter(|path| std::fs::symlink_metadata(Path::new(root).join(path)).is_ok())
                .cloned(),
        );
    }
    // A path asked for, a file under one that is a folder now, or one in the way of a folder.
    found.retain(|path| {
        in_the_way.contains(path)
            || paths.iter().any(|asked| {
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

/// The files of `paths` (given exactly, from the top) marked *Skip Worktree* or *Assume
/// Unchanged* that are a file or a link on disk: no `git status` lists them, so whether they
/// hold local changes is not known ([`uncommitted_paths`] misses them), and a restore writes
/// over them (`git restore --staged --worktree` does; it takes the mark off when the version
/// differs from the index's). Their
/// restore asks first, naming them (the roadmap's *Trovati dalla fase 4*, 02/12/2026). A file
/// with both marks is *Skip Worktree*. In process, or one `git ls-files -v`; a `stat` per marked
/// file given. One marked under another case of a path is named so, as in [`uncommitted_paths`].
pub fn marked_paths(root: &str, paths: &[String]) -> AppResult<Vec<LocalIgnoredFile>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let (assumed, skipped) = super::working_tree_guard::locally_marked_files(root)?;
    if assumed.is_empty() && skipped.is_empty() {
        return Ok(Vec::new());
    }
    let others = super::letter_case::other_names(root, paths)?;
    Ok(paths
        .iter()
        .chain(&others)
        .filter_map(|path| {
            let kind = if skipped.contains(path) {
                LocalIgnoreKind::SkipWorktree
            } else if assumed.contains(path) {
                LocalIgnoreKind::AssumeUnchanged
            } else {
                return None;
            };
            std::path::Path::new(root)
                .join(path)
                .symlink_metadata()
                .is_ok_and(|meta| !meta.is_dir())
                .then(|| LocalIgnoredFile {
                    path: path.clone(),
                    kind,
                })
        })
        .collect())
}

/// Brings `path` back as `rev` has it, in the index and in the working tree, as
/// `git checkout <rev> -- <path>` does (`git restore --source=<rev> --staged --worktree`): the
/// filters, the line endings and the mode of a checkout, and the file staged as restored. What
/// the file had uncommitted is replaced: the caller asks first ([`uncommitted_paths`]), and with
/// the bin on it goes there.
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
    restore_file_reporting(root, rev, path, remove_if_absent).map(|done| done.file)
}

/// [`restore_file_from`], saying whether the bin took what the restore replaced: the status
/// bar says so (the screen tests of 2026-12-01: a file marked *Skip Worktree* went there, and
/// nothing said it).
pub fn restore_file_reporting(
    root: &str,
    rev: &str,
    path: &str,
    remove_if_absent: bool,
) -> AppResult<FileRestored> {
    restore_file_known(root, rev, path, remove_if_absent, None)
}

/// [`restore_file_reporting`], refused with nothing changed when the restore would now replace work no
/// commit holds that is not in `known`: the paths the window read, or named in its question
/// ([`uncommitted_paths`], [`marked_paths`]). One saved after git was asked, while the bin took it, is
/// left as saved, and said.
pub fn restore_file_known(
    root: &str,
    rev: &str,
    path: &str,
    remove_if_absent: bool,
    known: Option<&[String]>,
) -> AppResult<FileRestored> {
    not_an_option(rev, "revision")?;
    if get_unresolved_conflict_paths(root)?
        .iter()
        .any(|conflicted| conflicted == path)
    {
        return Err(AppError::General(format!(
            "'{path}' is in conflict: resolve it, or abort the operation in progress, before restoring it."
        )));
    }
    // *Take File from Branch…* names a branch: the branch, not a tag of its name, which git takes
    // first. What the messages say is what the user picked.
    let (shown, rev) = (rev, &super::named_revision(root, rev));
    let restored = match entry_at(root, rev, path)? {
        Some((_, kind)) if kind == "blob" => RestoredFile::Written,
        Some((_, kind)) if kind == "tree" => {
            return Err(AppError::General(format!(
                "'{path}' is a folder in '{shown}', not a file."
            )));
        }
        Some(_) => {
            return Err(AppError::General(format!(
                "'{path}' is a submodule in '{shown}': update the submodule instead."
            )));
        }
        None if remove_if_absent => {
            if std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|meta| meta.is_dir())
            {
                // As `git checkout <rev> -- <path>`: `git restore` would take the whole folder out.
                return Err(AppError::General(format!(
                    "'{path}' is a folder now, not the file '{shown}' lacks: nothing was removed."
                )));
            }
            RestoredFile::Removed
        }
        None => {
            return Err(AppError::General(format!(
                "'{shown}' has no file '{path}'."
            )));
        }
    };
    let mut guard = super::working_tree_guard::Guard::new(root);
    if restored == RestoredFile::Written {
        guard.names_from_git([&path.to_string()]);
    }
    guard.plan_a_restore(rev, &[path.to_string()], "Nothing was restored")?;
    guard.check_known(known, "Nothing was restored")?;
    let done = put_back_from(&mut guard, rev, &[format!(":(literal){path}")]);
    guard.finish(done)?;
    Ok(FileRestored {
        file: restored,
        binned: guard.binned(),
    })
}

/// The bin, then git: `pathspecs`, each a file, back as `rev` has them, but those saved again while the
/// bin took them, which are left as saved and said.
fn put_back_from(
    guard: &mut super::working_tree_guard::Guard<'_>,
    rev: &str,
    pathspecs: &[String],
) -> AppResult<()> {
    guard.bin_planned("Nothing was restored")?;
    guard.look_for_saves(true, &[])?;
    guard.restore(super::working_tree_guard::Restore::From(rev), pathspecs)?;
    let saved: Vec<&String> = guard.saved_meanwhile().iter().collect();
    if saved.is_empty() {
        return Ok(());
    }
    let (was, it) = match saved.len() {
        1 => ("was", "it is"),
        _ => ("were", "they are"),
    };
    let bin = crate::trash::bin_name();
    let versions = match saved.iter().filter(|path| guard.bins(path)).count() {
        0 => String::new(),
        1 => format!(" The version before is in the {bin}."),
        _ => format!(" The versions before are in the {bin}."),
    };
    Err(AppError::PartlyDone(format!(
        "{} {was} saved while the restore ran, so {it} left as saved.{versions}",
        super::working_tree_guard::quoted_names(&saved)
    )))
}

/// What [`restore_files_from`] did: the files written as the revision has them, and the ones
/// it lacks that were removed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestoredFiles {
    pub written: Vec<String>,
    pub removed: Vec<String>,
    /// The bin took what the restore replaced first.
    pub binned: bool,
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
    restore_files_known(root, rev, paths, remove_if_absent, None)
}

/// [`restore_files_from`] with what the question knew, as [`restore_file_known`].
pub fn restore_files_known(
    root: &str,
    rev: &str,
    paths: &[String],
    remove_if_absent: bool,
    known: Option<&[String]>,
) -> AppResult<RestoredFiles> {
    let Some((mut guard, done)) = plan_restore_files(root, rev, paths, remove_if_absent)? else {
        return Ok(RestoredFiles::default());
    };
    let all: Vec<String> = done.written.iter().chain(&done.removed).cloned().collect();
    // Each file is given exactly: a file of the user's marked Assume Unchanged in it is restored
    // too, as asked (and in the bin first, with the bin on).
    guard.check_known(known, "Nothing was restored")?;
    let restored = put_back_from(&mut guard, rev, &super::index::literal_pathspecs(&all));
    guard.finish(restored)?;
    Ok(RestoredFiles {
        binned: guard.binned(),
        ..done
    })
}

/// What [`restore_files_from`] (and [`restore_file_from`], one path) would do, changing nothing.
pub(crate) fn restore_preview(
    root: &str,
    rev: &str,
    paths: &[String],
    remove_if_absent: bool,
) -> AppResult<WorkingTreePreview> {
    let previewed = plan_restore_files(root, rev, paths, remove_if_absent)
        .map(|plan| plan.map(|(guard, _)| guard.preview()).unwrap_or_default());
    // Its refusals are general errors, said in the dialog before it asks.
    match previewed {
        Err(AppError::General(why)) => Ok(WorkingTreePreview::refused(why)),
        other => other,
    }
}

/// What [`restore_files_from`] reads before its first command: its guard, which has read what
/// goes, and the files it writes and removes; `None` with no path.
fn plan_restore_files<'r>(
    root: &'r str,
    rev: &str,
    paths: &[String],
    remove_if_absent: bool,
) -> AppResult<Option<(super::working_tree_guard::Guard<'r>, RestoredFiles)>> {
    not_an_option(rev, "revision")?;
    let mut paths: Vec<String> = paths.to_vec();
    paths.sort();
    paths.dedup();
    if paths.is_empty() {
        return Ok(None);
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
    // Not the files of a folder that has the name of one `rev` lacks: that file is not there.
    let asked: std::collections::HashSet<&String> = absent.iter().collect();
    removed.retain(|path| asked.contains(path));
    removed.sort();
    removed.dedup();
    let all: Vec<String> = written.iter().chain(&removed).cloned().collect();
    let mut guard = super::working_tree_guard::Guard::new(root);
    guard.names_from_git(&written);
    guard.plan_a_restore(rev, &all, "Nothing was restored")?;
    Ok(Some((
        guard,
        RestoredFiles {
            written,
            removed,
            binned: false,
        },
    )))
}

/// Saves `path` as `rev` has it to `destination`, as a checkout would write it
/// (`git cat-file --filters`: line endings and `smudge` filters such as Git LFS's, so an LFS
/// file is saved with its content, not its pointer). A pointer all the same, with Git LFS missing or
/// set not to download (`git lfs install --skip-smudge`), is refused. Nothing in the repository changes.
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
    if crate::repo::lfs_pointer_oid(&bytes).is_some() {
        // Tracked by Git LFS now, or in that version (Git 2.40 reads the attributes of one).
        let in_it = format!("--source={rev}");
        let in_it = super::replay::git_version(root)
            .is_some_and(|(major, minor, _)| (major, minor) >= (2, 40))
            .then_some(in_it.as_str());
        let by_lfs = |source: Option<&str>| {
            let mut args = vec!["check-attr", "-z"];
            args.extend(source);
            args.extend(["filter", "--", path]);
            git_exec(root, &args).is_ok_and(|filter| filter.split('\0').nth(2) == Some("lfs"))
        };
        if by_lfs(None) || in_it.is_some_and(|source| by_lfs(Some(source))) {
            return Err(AppError::Refused(format!(
                "Nothing was saved: Git gave the Git LFS pointer of '{path}', not its content. Git LFS is \
                 not installed for this repository, or is set not to download files (--skip-smudge)."
            )));
        }
    }
    crate::whole_files::export(destination, &bytes)
        .map_err(|e| AppError::General(format!("Could not write '{}': {e}", destination.display())))
}
