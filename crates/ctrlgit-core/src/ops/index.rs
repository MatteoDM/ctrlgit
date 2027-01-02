//! The index and the working tree: stage, unstage, discard, assume-unchanged and skip-worktree,
//! commit.

use super::working_tree_guard::{Clean, Conflicts, Guard, Restore, Tracked, is_a_repository};
use super::working_tree_preview::{KeptPath, KeptWhy, WorkingTreePreview};
use super::*;
use crate::whole_files::{LONGEST_ON_A_COMMAND_LINE, LONGEST_ON_STANDARD_INPUT, MessageFile};

pub(crate) use super::working_tree_guard::{discard_changes_in, untracked_pathspecs};

/// Characters of paths one git command line may carry. Windows cuts a command line at 32767
/// characters, so a selection of thousands of files is split over a few commands.
const COMMAND_LINE_BUDGET: usize = 24_000;

#[cfg(test)]
thread_local! {
    /// A smaller [`COMMAND_LINE_BUDGET`] for the tests of this thread, so that a few short paths
    /// already go in several commands.
    pub(crate) static TEST_COMMAND_LINE_BUDGET: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
}

pub(super) fn command_line_budget() -> usize {
    #[cfg(test)]
    if let Some(budget) = TEST_COMMAND_LINE_BUDGET.with(std::cell::Cell::get) {
        return budget;
    }
    COMMAND_LINE_BUDGET
}

/// `paths` in runs that each fit on one command line, next to a few other arguments.
pub(super) fn command_line_batches(paths: &[String]) -> Vec<&[String]> {
    let budget = command_line_budget();
    let mut batches = Vec::new();
    let (mut start, mut length) = (0, 0);
    for (idx, path) in paths.iter().enumerate() {
        // Quotes, a separator and a `:(literal)` prefix.
        let cost = path.len() + 16;
        if idx > start && length + cost > budget {
            batches.push(&paths[start..idx]);
            (start, length) = (idx, 0);
        }
        length += cost;
    }
    if start < paths.len() {
        batches.push(&paths[start..]);
    }
    batches
}

/// Runs `git <command> -- <paths>` once per batch of paths that fits on a command line.
pub(super) fn git_exec_paths(root: &str, command: &[&str], paths: &[String]) -> AppResult<()> {
    refuse_names_not_utf8(root, paths)?;
    git_exec_named_paths(root, command, paths)
}

/// [`git_exec_paths`] for paths whose names were looked at already.
pub(super) fn git_exec_named_paths(
    root: &str,
    command: &[&str],
    paths: &[String],
) -> AppResult<()> {
    for batch in command_line_batches(paths) {
        let mut args: Vec<&str> = command.to_vec();
        args.push("--");
        args.extend(batch.iter().map(String::as_str));
        git_exec(root, &args)?;
    }
    Ok(())
}

/// Runs `git <command> -- <pathspecs>` once, with the pathspecs on standard input
/// (`--pathspec-from-file=- --pathspec-file-nul`, Git 2.25 and later) when they would not fit on
/// one command line: an exclusion (`:(exclude)…`) applies to every pathspec of its command, so
/// pathspecs with exclusions cannot be split over runs as [`git_exec_paths`] splits paths.
pub(super) fn git_exec_pathspecs(
    root: &str,
    command: &[&str],
    pathspecs: &[String],
) -> AppResult<()> {
    let mut args: Vec<&str> = command.to_vec();
    // As `command_line_batches` counts a path.
    let length: usize = pathspecs.iter().map(|pathspec| pathspec.len() + 16).sum();
    if length <= command_line_budget() {
        args.push("--");
        args.extend(pathspecs.iter().map(String::as_str));
        git_exec(root, &args)?;
    } else {
        args.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        let input: String = pathspecs
            .iter()
            .flat_map(|pathspec| [pathspec.as_str(), "\0"])
            .collect();
        git_exec_stdin(root, &args, &input)?;
    }
    Ok(())
}

/// Refuses `paths` (pathspecs, or paths as git listed them) when one stands for a file whose name
/// is not UTF-8 ([`first_not_utf8`]): git would be handed a name that matches nothing.
pub(super) fn refuse_names_not_utf8(root: &str, paths: &[String]) -> AppResult<()> {
    let names = paths
        .iter()
        .map(|path| path.strip_prefix(":(literal)").unwrap_or(path));
    match first_not_utf8(root, names)? {
        Some(path) => Err(AppError::GitError(format!(
            "'{path}' has a name that is not valid UTF-8, which CtrlGit can't hand back to Git. \
             Rename the file, or use Stage All."
        ))),
        None => Ok(()),
    }
}

/// The first of `paths`, as git listed them, that stands for a file whose name is not UTF-8, read with
/// `�` in place of its other bytes. A name that really holds `�` is on disk, or in the index or the
/// last commit when its file is deleted or in the bin already (FORMATS-2 of the data loss hunt);
/// but not while something else on disk reads the same: which of the two git meant can't be told.
/// Nothing is read for names without `�`; for the others each of their folders is listed once, then
/// the index in process and one `git ls-tree` for all those that are not on disk.
pub(super) fn first_not_utf8<'p>(
    root: &str,
    paths: impl IntoIterator<Item = &'p str>,
) -> AppResult<Option<&'p str>> {
    let mut disk = DiskReadAs::new(root);
    let mut not_on_disk: Vec<&str> = Vec::new();
    for path in paths {
        if !path.contains('\u{FFFD}') {
            continue;
        }
        if disk.at(path).is_some() {
            return Ok(Some(path));
        }
        if std::fs::symlink_metadata(Path::new(root).join(path)).is_err() {
            not_on_disk.push(path);
        }
    }
    if not_on_disk.is_empty() {
        return Ok(None);
    }
    let names: Vec<String> = not_on_disk
        .iter()
        .map(|path| path.trim_end_matches('/').to_string())
        .collect();
    let known = names_git_has(root, &names)?;
    Ok(not_on_disk
        .into_iter()
        .find(|path| !known.contains(path.trim_end_matches('/'))))
}

/// The `paths` the index or the last commit has, a folder with something in it too, their bytes
/// compared as they are.
fn names_git_has(root: &str, paths: &[String]) -> AppResult<std::collections::HashSet<String>> {
    let mut known: std::collections::HashSet<String> = Default::default();
    // Each name of a listing with NULs, and the folders above it.
    let add_names = |known: &mut std::collections::HashSet<String>, listed: &[u8]| {
        for name in listed.split(|byte| *byte == 0) {
            let Ok(name) = std::str::from_utf8(name) else {
                continue;
            };
            known.insert(name.to_string());
            known.extend(
                name.match_indices('/')
                    .map(|(at, _)| name[..at].to_string()),
            );
        }
    };
    match crate::git::inproc_state::index_names_under(root, paths) {
        Ok(names) => add_names(&mut known, &names),
        Err(_) => {
            for batch in command_line_batches(&literal_pathspecs(paths)) {
                let mut args = vec!["ls-files", "-z", "--"];
                args.extend(batch.iter().map(String::as_str));
                add_names(&mut known, &git_exec_bytes(root, &args)?);
            }
        }
    }
    let rest: Vec<String> = paths
        .iter()
        .filter(|path| !known.contains(*path))
        .cloned()
        .collect();
    if !rest.is_empty() && commit_checked_out(root, "Nothing was done")?.is_some() {
        for batch in command_line_batches(&rest) {
            // Literal: a name may begin with `:`.
            let mut args = vec!["--literal-pathspecs", "ls-tree", "-z", "--name-only"];
            args.extend(["--full-tree", "HEAD", "--"]);
            args.extend(batch.iter().map(String::as_str));
            // A folder given with a file in it is listed by that file alone.
            add_names(&mut known, &git_exec_bytes(root, &args)?);
        }
    }
    Ok(known)
}

/// What is on disk at `path`, a name read with `�` for bytes that are not UTF-8, compared as read.
pub(super) enum ReadAs {
    /// A file or a link.
    File,
    /// This folder.
    Folder(PathBuf),
    /// A file or a link where a folder of `path` would be.
    FileAbove,
    /// A folder on the way can't be listed: it may hold one.
    Unread,
}

/// Looks for [`ReadAs`], each folder that holds such names listed once.
pub(super) struct DiskReadAs<'r> {
    root: &'r str,
    /// What each folder listed holds under the names that read with `�`, and whether its name is one
    /// that is not UTF-8; `None` for a folder that can't be listed.
    #[allow(clippy::type_complexity)]
    listed: std::collections::HashMap<
        PathBuf,
        Option<std::collections::HashMap<String, Vec<(PathBuf, bool)>>>,
    >,
}

impl<'r> DiskReadAs<'r> {
    pub(super) fn new(root: &'r str) -> Self {
        Self {
            root,
            listed: Default::default(),
        }
    }

    fn named(&mut self, folder: &Path, name: &str) -> Option<Vec<(PathBuf, bool)>> {
        let listed = self.listed.entry(folder.to_path_buf()).or_insert_with(|| {
            use std::io::ErrorKind::{NotADirectory, NotFound};
            let mut odd: std::collections::HashMap<String, Vec<(PathBuf, bool)>> =
                Default::default();
            let entries = match std::fs::read_dir(folder) {
                Ok(entries) => entries,
                Err(error) if matches!(error.kind(), NotFound | NotADirectory) => {
                    return Some(odd);
                }
                Err(_) => return None,
            };
            for entry in entries {
                let entry = entry.ok()?;
                let name = entry.file_name();
                let read = name.to_string_lossy().into_owned();
                if read.contains('\u{FFFD}') {
                    let not_utf8 = name.to_str().is_none();
                    odd.entry(read).or_default().push((entry.path(), not_utf8));
                }
            }
            Some(odd)
        });
        Some(listed.as_ref()?.get(name).cloned().unwrap_or_default())
    }

    /// What is there under a name that is not UTF-8, one of its folders' or its own; `None` when
    /// nothing is, or `path` holds no `�`. A file whose name really holds it is not this.
    pub(super) fn at(&mut self, path: &str) -> Option<ReadAs> {
        if !path.contains('\u{FFFD}') {
            return None;
        }
        let mut folders = vec![(PathBuf::from(self.root), false)];
        let mut parts = path.trim_end_matches('/').split('/').peekable();
        while let Some(part) = parts.next() {
            // (path, whether its name is not UTF-8, whether it is a folder)
            let mut found: Vec<(PathBuf, bool, bool)> = Vec::new();
            for (folder, not_utf8) in &folders {
                let named = match part.contains('\u{FFFD}') {
                    true => match self.named(folder, part) {
                        Some(named) => named,
                        None => return Some(ReadAs::Unread),
                    },
                    false => vec![(folder.join(part), false)],
                };
                found.extend(named.into_iter().filter_map(|(path, odd)| {
                    let meta = std::fs::symlink_metadata(&path).ok()?;
                    Some((path, odd || *not_utf8, meta.is_dir()))
                }));
            }
            let last = parts.peek().is_none();
            if found.iter().any(|(_, odd, folder)| *odd && !folder) {
                return Some(if last {
                    ReadAs::File
                } else {
                    ReadAs::FileAbove
                });
            }
            if last {
                return found
                    .into_iter()
                    .find(|(_, odd, _)| *odd)
                    .map(|(path, ..)| ReadAs::Folder(path));
            }
            folders = found
                .into_iter()
                .filter(|(_, _, folder)| *folder)
                .map(|(path, odd, _)| (path, odd))
                .collect();
        }
        None
    }
}

/// `paths` as `:(literal)` pathspecs, so `[id].tsx` or `*.rs` name one file and match nothing
/// else.
pub(super) fn literal_pathspecs(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .map(|path| format!(":(literal){path}"))
        .collect()
}

pub fn stage_files(root: &str, paths: &[String]) -> AppResult<()> {
    stage_files_keeping(root, paths, &[]).map(|_| ())
}

pub fn stage_all(root: &str) -> AppResult<()> {
    stage_all_keeping(root, &[]).map(|_| ())
}

/// The nested repositories with no commit a `git add` refused, from its error: git stops at
/// the first one ("error: 'empty/' does not have a commit checked out"), failing the whole
/// command. git's messages are read in English (`LC_MESSAGES=C`).
fn refused_without_commit(error: &str) -> Vec<String> {
    error
        .lines()
        .filter_map(|line| {
            // The line may carry CtrlGit's prefix ("Git error: error: '…").
            let start = line.find("error: '")? + "error: '".len();
            let rest = &line[start..];
            let (path, tail) = rest.rsplit_once('\'')?;
            (tail.trim() == "does not have a commit checked out").then(|| path.to_string())
        })
        .collect()
}

/// Runs `add` (given the extra paths to leave out) until git no longer refuses a nested
/// repository with no commit, leaving each one out: `git add` fails for every file because of
/// one, which the list may not even show (`status.showUntrackedFiles=no`). Returns the
/// repositories left out (as git named them, `empty/`). One more process per such repository.
fn add_leaving_out_repositories_without_commit(
    mut add: impl FnMut(&[String]) -> AppResult<()>,
) -> AppResult<Vec<String>> {
    let mut left_out: Vec<String> = Vec::new();
    loop {
        let excluded: Vec<String> = left_out
            .iter()
            .map(|path| path.trim_end_matches('/').to_string())
            .collect();
        match add(&excluded) {
            Ok(()) => return Ok(left_out),
            Err(error) => {
                let refused: Vec<String> = refused_without_commit(&error.to_string())
                    .into_iter()
                    .filter(|path| !left_out.contains(path))
                    .collect();
                if refused.is_empty() || left_out.len() > 1000 {
                    return Err(error);
                }
                left_out.extend(refused);
            }
        }
    }
}

/// `:(exclude,literal)` pathspecs for the paths of `kept` that one of `paths` covers (itself or
/// a folder of it, `.` for everything).
fn excluded_pathspecs(paths: &[&str], kept: &[String]) -> Vec<String> {
    let covers = |given: &str, path: &str| {
        let given = given.trim_end_matches('/');
        given == "."
            || path
                .strip_prefix(given)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    kept.iter()
        .filter(|path| paths.iter().any(|given| covers(given, path)))
        .map(|path| format!(":(exclude,literal){path}"))
        .collect()
}

/// [`stage_files`], leaving `kept` out where a folder given covers one of them: the submodules
/// `ignore = all` hides from the list (`WorkingState::hidden_submodules`), whose new commit
/// `git add` would stage although nothing showed it. A nested repository with no commit, which
/// git refuses failing every file, is left out too: returned.
pub fn stage_files_keeping(
    root: &str,
    paths: &[String],
    kept: &[String],
) -> AppResult<Vec<String>> {
    let given: Vec<&str> = paths.iter().map(String::as_str).collect();
    add_leaving_out_repositories_without_commit(|refused| {
        // A repository given itself is not passed at all: an exclusion of the only path given
        // would match nothing, which git refuses.
        let left: Vec<String> = paths
            .iter()
            .filter(|path| !refused.iter().any(|r| r == path.trim_end_matches('/')))
            .cloned()
            .collect();
        if left.is_empty() {
            return Ok(());
        }
        let mut kept = kept.to_vec();
        kept.extend(refused.iter().cloned());
        let excluded = excluded_pathspecs(&given, &kept);
        let mut pathspecs = literal_pathspecs(&left);
        if excluded.is_empty() {
            return git_exec_paths(root, &["add"], &pathspecs);
        }
        // One command: an exclusion goes with every path it excludes from (alone it would mean
        // everything else), and hundreds of them would not fit beside every batch of paths.
        refuse_names_not_utf8(root, &pathspecs)?;
        pathspecs.extend(excluded);
        git_exec_pathspecs(root, &["add"], &pathspecs)
    })
}

/// [`stage_all`] (`git add -A`), leaving `kept` out, as [`stage_files_keeping`], and a nested
/// repository with no commit (returned).
pub fn stage_all_keeping(root: &str, kept: &[String]) -> AppResult<Vec<String>> {
    add_leaving_out_repositories_without_commit(|refused| {
        let mut kept = kept.to_vec();
        kept.extend(refused.iter().cloned());
        let excluded = excluded_pathspecs(&["."], &kept);
        if excluded.is_empty() {
            git_exec(root, &["add", "-A"])?;
            return Ok(());
        }
        let mut pathspecs = vec![".".to_string()];
        pathspecs.extend(excluded);
        git_exec_pathspecs(root, &["add", "-A"], &pathspecs)
    })
}

/// Takes `paths` out of the index. A staged rename is undone by passing both of its paths.
pub fn unstage_files(root: &str, paths: &[String]) -> AppResult<()> {
    // `git reset HEAD -- <paths>` also works before the first commit: it empties those entries, and
    // with a branch git can't read, where every file would look new.
    commit_checked_out(root, "Nothing was unstaged")?;
    git_exec_paths(root, &["reset", "HEAD"], &literal_pathspecs(paths))
}

/// Takes everything out of the index, the files as they are. While an operation is stopped only the
/// staged files, named one by one: a bare `git reset` forgets the merge, cherry-pick or revert, and
/// takes the files in conflict for resolved. One git process more, there alone.
pub fn unstage_all(root: &str) -> AppResult<()> {
    if stopped_operation(root).is_some() {
        let unmerged: std::collections::HashSet<String> =
            get_unresolved_conflict_paths(root)?.into_iter().collect();
        let staged: Vec<String> = super::replay::staged_files(root, "Nothing was unstaged")?
            .into_iter()
            .filter(|path| !unmerged.contains(path))
            .collect();
        if !staged.is_empty() {
            return unstage_files(root, &staged);
        }
        // With no commit yet (a `git am` there) nothing was read, and a bare reset ends no patch.
        if commit_checked_out(root, "Nothing was unstaged")?.is_some() {
            return Ok(());
        }
    }
    commit_checked_out(root, "Nothing was unstaged")?;
    // Without `HEAD`: `git reset HEAD` fails before the first commit, a bare reset empties
    // the index there.
    git_exec(root, &["reset"])?;
    Ok(())
}

/// Lists all files marked as `--assume-unchanged` or `--skip-worktree` in the repository index.
/// In a sparse checkout git sets and clears `skip-worktree` itself, for the files left out (and
/// clears it from any file present, so none can be kept there by hand): those are not listed,
/// and *Restore all* can't bring a sparse checkout's files back as deleted ones.
pub fn list_locally_ignored_files(root: &str) -> AppResult<Vec<LocalIgnoredFile>> {
    if crate::git::inproc::enabled()
        && let Ok(files) = crate::git::inproc::locally_ignored_files(root)
    {
        return Ok(files);
    }
    let sparse = git_exec(
        root,
        &["config", "--type=bool", "--get", "core.sparseCheckout"],
    )
    .is_ok_and(|value| value.trim() == "true");
    let out = git_exec_bytes(root, &["ls-files", "-v", "-z"])?;
    let mut files = Vec::new();
    for entry in out.split(|&b| b == 0) {
        if entry.len() >= 3 && entry[1] == b' ' {
            let tag = entry[0];
            let path = String::from_utf8_lossy(&entry[2..]).into_owned();
            match tag {
                b'h' => files.push(LocalIgnoredFile {
                    path,
                    kind: LocalIgnoreKind::AssumeUnchanged,
                }),
                b'S' if !sparse => files.push(LocalIgnoredFile {
                    path,
                    kind: LocalIgnoreKind::SkipWorktree,
                }),
                b's' => {
                    files.push(LocalIgnoredFile {
                        path: path.clone(),
                        kind: LocalIgnoreKind::AssumeUnchanged,
                    });
                    if !sparse {
                        files.push(LocalIgnoredFile {
                            path,
                            kind: LocalIgnoreKind::SkipWorktree,
                        });
                    }
                }
                _ => {}
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Sets or clears `--assume-unchanged` for the given files.
pub fn set_assume_unchanged(root: &str, paths: &[String], assume: bool) -> AppResult<()> {
    let flag = if assume {
        "--assume-unchanged"
    } else {
        "--no-assume-unchanged"
    };
    git_exec_paths(root, &["update-index", flag], paths)
}

/// Sets or clears `--skip-worktree` for the given files.
pub fn set_skip_worktree(root: &str, paths: &[String], skip: bool) -> AppResult<()> {
    let flag = if skip {
        "--skip-worktree"
    } else {
        "--no-skip-worktree"
    };
    git_exec_paths(root, &["update-index", flag], paths)
}

/// Clears all `--assume-unchanged` flags in the repository.
pub fn clear_all_assume_unchanged(root: &str) -> AppResult<usize> {
    let ignored = list_locally_ignored_files(root)?;
    let paths: Vec<String> = ignored
        .into_iter()
        .filter(|f| f.kind == LocalIgnoreKind::AssumeUnchanged)
        .map(|f| f.path)
        .collect();
    let count = paths.len();
    if count > 0 {
        set_assume_unchanged(root, &paths, false)?;
    }
    Ok(count)
}

/// Clears all `--skip-worktree` flags in the repository.
pub fn clear_all_skip_worktree(root: &str) -> AppResult<usize> {
    let ignored = list_locally_ignored_files(root)?;
    let paths: Vec<String> = ignored
        .into_iter()
        .filter(|f| f.kind == LocalIgnoreKind::SkipWorktree)
        .map(|f| f.path)
        .collect();
    let count = paths.len();
    if count > 0 {
        set_skip_worktree(root, &paths, false)?;
    }
    Ok(count)
}

/// Puts back the files a checkout stopped halfway had already written, `paths` as the list of
/// changes showed them once it stopped (docs/reviews/GIT_SEMANTICS_AUDIT.md, 46). git moves HEAD
/// and writes the index last, so both are still those of the branch of before: a tracked file
/// goes back to its version in the index (`git restore --worktree`, the index untouched), and a
/// file git had created, untracked now, is deleted (it is in the commit git was checking out).
/// Not to the bin: what goes is the target's version, which the target still has. A handful of
/// git commands for any number of paths.
///
/// `paths` are what the list shows now and did not before, and "before" is the list on screen,
/// which may not have seen a change saved a moment earlier (code review 2026-11-21, 1): only a
/// file whose content is the version `target` has (or a tracked file git had removed, which
/// `restore` brings back) is git's, and put back. Any other is left as it is and named in
/// [`PutBack::kept`]. Two more git commands, each reading its paths on its standard input.
pub fn put_back_half_done(root: &str, target: &str, paths: &[String]) -> AppResult<PutBack> {
    if paths.is_empty() {
        return Ok(PutBack::default());
    }
    let PutBackPlan {
        mut guard,
        restore,
        index_of,
        staged,
        clean,
        mut kept,
    } = plan_put_back(root, target, paths)?;
    if !staged.is_empty() {
        super::working_tree_guard::go_back_from_a_written_index(root, &index_of)?;
    }
    guard.restore(Restore::Worktree, &restore)?;
    guard.clean(Clean::Untracked, &clean)?;
    // In the order the list showed them.
    let order: std::collections::HashMap<&str, usize> = paths
        .iter()
        .enumerate()
        .map(|(at, path)| (path.as_str(), at))
        .collect();
    kept.sort_by_key(|path| order.get(path.as_str()).copied());
    Ok(PutBack {
        put_back: restore.len() + staged.len() + clean.len(),
        kept,
        repositories: guard.kept_paths(),
        repositories_note: guard.kept_note(),
    })
}

/// The files among `paths` a checkout of `target` that failed had written: those
/// [`put_back_half_done`] would put back. The others are the user's.
pub fn written_by_a_failed_checkout(
    root: &str,
    target: &str,
    paths: &[String],
) -> AppResult<Vec<String>> {
    let kept = plan_put_back(root, target, paths)?.kept;
    let written = paths.iter().filter(|path| !kept.contains(path));
    Ok(written.cloned().collect())
}

/// What [`put_back_half_done`] would do, changing nothing.
pub(crate) fn put_back_preview(
    root: &str,
    target: &str,
    paths: &[String],
) -> AppResult<WorkingTreePreview> {
    if paths.is_empty() {
        return Ok(WorkingTreePreview::default());
    }
    let plan = plan_put_back(root, target, paths)?;
    let mut preview = plan.guard.preview();
    preview.kept.extend(plan.kept.iter().map(|path| KeptPath {
        path: path.clone(),
        why: KeptWhy::ChangedSince,
    }));
    preview.kept.sort();
    preview.kept.dedup();
    Ok(preview)
}

/// What [`put_back_half_done`] reads before its first command.
struct PutBackPlan<'r> {
    guard: Guard<'r>,
    /// The tracked paths written back from the index.
    restore: Vec<String>,
    /// The paths git had written in the index too, and the commit they are of: git itself goes back.
    index_of: String,
    staged: Vec<String>,
    /// The untracked paths deleted.
    clean: Vec<String>,
    /// The paths left as they are.
    kept: Vec<String>,
}

fn plan_put_back<'r>(root: &'r str, target: &str, paths: &[String]) -> AppResult<PutBackPlan<'r>> {
    let target = not_an_option(target.trim(), "revision")?;
    let commit = git_exec(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{target}^{{commit}}"),
        ],
    )
    .map_err(|_| AppError::General(format!("'{target}' names no commit any more")))?;
    let commit = commit.trim();
    // git writes the index after the files and the branch last: a checkout that failed on the branch (one
    // of its name with a `/` more) has done both, and going back to the index would change nothing.
    let mut staged = std::collections::BTreeSet::new();
    let literal = literal_pathspecs(paths);
    let differ = |from: &str, batch: &[String]| -> AppResult<Vec<String>> {
        let mut args = vec![
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
            "--ignore-submodules=all",
            from,
            "--",
        ];
        args.extend(batch.iter().map(String::as_str));
        Ok(nul_separated(&git_exec(root, &args)?))
    };
    for batch in command_line_batches(&literal) {
        match differ("HEAD", batch) {
            Ok(paths) => staged.extend(paths),
            Err(error) if commit_checked_out(root, "Nothing was put back")?.is_some() => {
                return Err(error);
            }
            // None before the first commit.
            Err(_) => break,
        }
        if !staged.is_empty() {
            for path in differ(commit, batch)? {
                staged.remove(&path);
            }
        }
    }
    // git writes the index whole: with a file still as `HEAD` has it there, those that are the target's
    // the user staged. (One that is neither, the user staged since: git then refuses to go back.)
    let mut staged_by_the_user = Vec::new();
    if !staged.is_empty() {
        let args = ["diff-tree", "-r", "-z", "--name-only", "HEAD", commit, "--"];
        let changes: std::collections::HashSet<String> =
            nul_separated(&git_exec(root, &args)?).into_iter().collect();
        let written: std::collections::HashSet<String> = differ("HEAD", &[])?.into_iter().collect();
        if !changes.is_subset(&written) {
            staged_by_the_user = std::mem::take(&mut staged).into_iter().collect();
        }
    }
    let rest: Vec<String> = paths
        .iter()
        .filter(|path| !staged.contains(*path) && !staged_by_the_user.contains(path))
        .cloned()
        .collect();
    let Split {
        tracked, untracked, ..
    } = split_tracked(root, &rest, true)?;
    let plain = |literal: &String| {
        literal
            .strip_prefix(":(literal)")
            .unwrap_or(literal)
            .to_string()
    };

    // The untracked files under each untracked path (git lists a new folder as `dir/`).
    let mut untracked_files = std::collections::BTreeSet::new();
    for batch in command_line_batches(&untracked) {
        let mut args = vec!["ls-files", "-z", "--others", "--exclude-standard", "--"];
        args.extend(batch.iter().map(String::as_str));
        untracked_files.extend(
            git_exec(root, &args)?
                .split('\0')
                .filter(|file| !file.is_empty())
                .map(str::to_string),
        );
    }
    // A repository in a folder the checkout created (a broken clone that was there before,
    // which no list shows, or a bare one, whose files git lists as untracked) stays, and is named
    // (code review 2026-11-26, C6): its files are not compared, and the clean keeps it out.
    let mut guard = Guard::new(root);
    guard.keep_repositories_under(&untracked)?;
    let kept_repositories = guard.kept_paths();
    let files_under = |path: &str| -> Vec<String> {
        if path.ends_with('/') {
            untracked_files
                .range(path.to_string()..)
                .take_while(|file| file.starts_with(path))
                .filter(|file| {
                    !kept_repositories
                        .iter()
                        .any(|kept| file.starts_with(kept.as_str()))
                })
                .cloned()
                .collect()
        } else {
            untracked_files.get(path).into_iter().cloned().collect()
        }
    };

    // Which files are the target's version: their content hashed as git would store it (with
    // the attributes' filters), against the target's blob at the same path.
    let mut to_compare: Vec<String> = tracked.iter().map(plain).collect();
    for path in untracked.iter().map(plain) {
        to_compare.extend(files_under(&path));
    }
    let is_regular_file = |path: &str| {
        std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|meta| meta.is_file())
    };
    // `--stdin-paths` and `--batch-check` read lines, a `\r` at the end dropped: a name with a
    // line break is kept, never compared (code review 2026-11-25, counter-review of B6).
    to_compare.retain(|path| !path.contains(['\n', '\r']) && is_regular_file(path));
    let targets_version = same_as_in_commit(root, commit, &to_compare)?;

    // git takes a file away to write the target's version, or because the target has none: one the target
    // has as it was before is missing because the user deleted it.
    let gone = |path: &String| std::fs::symlink_metadata(Path::new(root).join(path)).is_err();
    let missing: Vec<String> = tracked
        .iter()
        .filter(|path| gone(&plain(path)))
        .cloned()
        .collect();
    let mut changes = std::collections::HashSet::new();
    for batch in command_line_batches(&missing) {
        changes.extend(differ(commit, batch)?);
    }
    let mut kept = staged_by_the_user;
    let mut restore = Vec::new();
    for literal in &tracked {
        let path = plain(literal);
        if changes.contains(&path) || targets_version.contains(&path) {
            restore.push(literal.clone());
        } else {
            kept.push(path);
        }
    }
    let mut clean = Vec::new();
    let mut lost = Vec::new();
    for literal in &untracked {
        let path = plain(literal);
        let files = files_under(&path);
        if files.iter().all(|file| targets_version.contains(file)) {
            clean.push(literal.clone());
            lost.extend(files);
        } else {
            kept.push(path);
        }
    }
    // A file or a link of the user's where the folder of one of them goes stays, with that path
    // (the guard keeps it out of the restore: code review 2026-11-26, section 13, R2).
    guard.look_in_the_way(&restore);
    let (left, restore): (Vec<String>, Vec<String>) = restore
        .into_iter()
        .partition(|literal| guard.leaves(&plain(literal)));
    kept.extend(left.iter().map(plain));
    lost.extend(restore.iter().map(plain));
    lost.extend(staged.iter().cloned());
    guard.also_lost(&lost);
    Ok(PutBackPlan {
        guard,
        restore,
        index_of: commit.to_string(),
        staged: staged.into_iter().collect(),
        clean,
        kept,
    })
}

/// The files of `files` (regular files, paths from the top of the working tree) whose content
/// is the blob `commit` has at the same path: `git hash-object --stdin-paths` (no `-w`: nothing
/// is written) against `git cat-file --batch-check`.
pub(super) fn same_as_in_commit(
    root: &str,
    commit: &str,
    files: &[String],
) -> AppResult<std::collections::HashSet<String>> {
    if files.is_empty() {
        return Ok(Default::default());
    }
    // `--stdin-paths` reads a line that starts with `"` as a C-quoted path (code review
    // 2026-11-25, B6): such a name goes quoted, as git writes it.
    let mut paths: String = files
        .iter()
        .map(|file| {
            if file.starts_with('"') {
                super::patch_path("", file)
            } else {
                file.clone()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    paths.push('\n');
    let hashed = git_exec_stdin(root, &["hash-object", "--stdin-paths"], &paths)?;
    let names: String = files
        .iter()
        .map(|file| format!("{commit}:{file}\n"))
        .collect();
    let blobs = git_exec_stdin(
        root,
        &["cat-file", "--batch-check=%(objectname) %(objecttype)"],
        &names,
    )?;
    Ok(files
        .iter()
        .zip(hashed.lines().zip(blobs.lines()))
        .filter(|(_, (hash, blob))| {
            blob.strip_suffix(" blob")
                .is_some_and(|blob| blob == hash.trim())
        })
        .map(|(file, _)| file.clone())
        .collect())
}

/// What [`put_back_half_done`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PutBack {
    /// How many of the paths were put back.
    pub put_back: usize,
    /// The paths left as they are: not what the checkout target has, so not written by git.
    pub kept: Vec<String>,
    /// The repositories in the folders put back that stayed, which `git clean` would have
    /// deleted (a broken or half-copied clone, a bare repository), ending in `/`.
    pub repositories: Vec<String>,
    /// The sentence that says why [`PutBack::repositories`] stayed, `None` without any.
    pub repositories_note: Option<String>,
}

/// Throws away the changes to `paths`: tracked ones go back to `HEAD` (or out of the index
/// before the first commit), untracked ones are deleted. A staged rename is undone by passing
/// both of its paths. A submodule at another commit goes back to the one `HEAD` records, as in
/// [`discard_unstaged_files`]. A handful of git commands for any number of paths, not two per
/// path: on Windows each one can take a second. A path that is a repository of its own is
/// refused; one nested deeper in an untracked folder stays, as `git clean -fd` keeps it, and
/// the error says which ([`AppError::PartlyDone`]).
pub fn discard_files(root: &str, paths: &[String]) -> AppResult<()> {
    discard_files_as(root, paths, None)
}

/// [`discard_files`] after a confirmation that showed `shown` ([`WorkingTreeAction::DiscardFiles`]
/// of the same paths): read again before its first command, and refused with nothing changed
/// when it would now lose what `shown` did not name (*changed since the question*). When `shown`
/// said its files go to the bin, they do, whatever the setting is now.
pub fn discard_files_asked(
    root: &str,
    paths: &[String],
    shown: &WorkingTreePreview,
) -> AppResult<()> {
    crate::trash::with_the_bin_as_asked(shown.said_the_bin(), || {
        discard_files_as(root, paths, Some(shown))
    })
}

/// What [`discard_files`] would do, changing nothing.
pub(crate) fn discard_files_preview(root: &str, paths: &[String]) -> AppResult<WorkingTreePreview> {
    if paths.is_empty() {
        return Ok(WorkingTreePreview::default());
    }
    Ok(plan_discard_files(root, paths)?.guard.preview())
}

/// What [`discard_files`] reads before its first command.
struct FilesPlan<'r> {
    guard: Guard<'r>,
    has_head: bool,
    split: Split,
    /// Whether a tracked folder holding a gitlink has anything else changed.
    folders_changed: bool,
}

fn plan_discard_files<'r>(root: &'r str, paths: &[String]) -> AppResult<FilesPlan<'r>> {
    let has_head = commit_checked_out(root, "Nothing was discarded")?.is_some();
    // A path removed from the index but still in `HEAD` (the old name of a staged rename)
    // counts as tracked: it is restored.
    let split = split_tracked(root, paths, has_head)?;
    refuse_nested_repositories(root, paths.len(), &split.untracked)?;
    // Without a commit the tracked folders are cleaned too, once out of the index.
    let mut cleaned = split.untracked.clone();
    if !has_head {
        cleaned.extend(split.tracked.iter().cloned());
    }
    let mut guard = Guard::new(root);
    guard.keep_repositories_under(&cleaned)?;
    // A bare or broken repository holding a path given (a file of one, as the list shows them
    // with `status.showUntrackedFiles=all`) or a file of the index under one (a broken
    // repository's files staged with `git add -A`, which a restore to `HEAD` deletes).
    guard.keep_repositories_holding(paths)?;
    guard.keep_repositories_holding(&split.index_files)?;
    // With a commit the tracked files go back to it; before the first, every file of the index
    // under them goes (a gitlink's folder stays).
    let (restored, added) = if has_head {
        let restored = Tracked {
            pathspecs: &split.tracked,
            base: Some("HEAD"),
            files: &split.index_files,
            only_in_head: &split.only_in_head,
            gitlinks: &split.gitlink_paths,
            conflicts: Conflicts::Restored,
            // `git restore --source=HEAD --staged --worktree`.
            writes_skip_worktree: true,
        };
        (Some(restored), Vec::new())
    } else {
        let added: Vec<String> = split
            .index_files
            .iter()
            .filter(|file| !split.gitlink_paths.contains(*file))
            .cloned()
            .collect();
        (None, added)
    };
    // Before the first commit the tracked folders are cleaned too: their untracked files go to
    // the bin as those of the untracked folders do.
    guard.plan_discarding(restored, added, &cleaned, "Nothing was discarded")?;
    guard.refuse_when_every_row_stays(paths)?;
    let folders_changed = changed_besides_gitlinks(
        root,
        &split.holding_gitlinks,
        true,
        &split.gitlink_paths,
        |path| guard.leaves(path),
    )?;
    Ok(FilesPlan {
        guard,
        has_head,
        split,
        folders_changed,
    })
}

fn discard_files_as(
    root: &str,
    paths: &[String],
    shown: Option<&WorkingTreePreview>,
) -> AppResult<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let FilesPlan {
        mut guard,
        has_head,
        split,
        folders_changed,
    } = plan_discard_files(root, paths)?;
    guard.check_asked(shown, "Nothing was discarded")?;
    let (tracked, untracked) = (&split.tracked, &split.untracked);
    let mut discard = || -> AppResult<()> {
        guard.bin_planned("Nothing was discarded")?;
        let binned = guard.binned();
        // With the bin off the untracked files go first, while the ignore rules are still there.
        let mut removed = false;
        if has_head {
            let then = (!tracked.is_empty()).then_some("Nothing was discarded");
            removed = guard.clean_first(Clean::Untracked, untracked, then)?;
        }
        if !tracked.is_empty() {
            if has_head {
                guard.look_for_saves(true, tracked)?;
                guard.restore(Restore::From("HEAD"), tracked)?;
                guard.unstage_assumed()?;
            } else {
                for batch in command_line_batches(tracked) {
                    let unstage = ["rm", "--cached", "--force", "--ignore-unmatch", "-r"];
                    if git_exec_paths(root, &unstage, batch).is_err() {
                        for path in batch {
                            git_exec_paths(root, &unstage, std::slice::from_ref(path))?;
                        }
                    }
                }
            }
        }
        if !has_head {
            // Untracked all of them once out of the index, and together: a `.gitignore` among
            // them is not gone before the others are looked at.
            let all: Vec<String> = untracked.iter().chain(tracked).cloned().collect();
            removed = guard.clean_first(Clean::Untracked, &all, None)?;
        }
        removed |= guard.clean_last()?;
        let kept = guard.nested_repositories();
        let embedded = super::nested::embedded_left(root, paths);
        // What went besides the submodules and embedded repositories given, which `git restore`
        // leaves as they are: a tracked file or folder (not one the guard kept out of the
        // restore), one holding a gitlink only when a file of its changed, what went to the bin
        // or a clean removed.
        let restored = !has_head || guard.restored();
        let discarded_else =
            (split.plain_tracked() > 0 && restored) || folders_changed || binned || removed;
        let (put_back, anything_else) =
            super::submodule::put_back_discarded_submodules_in(root, paths, discarded_else, binned);
        guard.say(
            super::nested::say_embedded_left(embedded, anything_else, put_back, binned),
            &kept,
            anything_else,
        )
    };
    let done = discard();
    guard.finish(done)
}

/// The paths of a discard of files, as [`split_tracked`] sorts them.
struct Split {
    /// Those git tracks, as `:(literal)` pathspecs (a folder counts when it holds a tracked file).
    tracked: Vec<String>,
    /// The others, as `:(literal)` pathspecs.
    untracked: Vec<String>,
    /// How many of `tracked` are a gitlink (a submodule, an embedded repository) that the
    /// discard leaves as it is: `git restore` leaves what is inside one and the commit checked
    /// out there, so it is nothing discarded by itself. Not one whose folder is gone (restored),
    /// nor, with `HEAD`, one staged at another commit (taken back).
    gitlinks: usize,
    /// The tracked folders of `tracked` holding a gitlink: whether a discard of one changed
    /// anything besides the gitlinks takes a look at its files ([`changed_besides_gitlinks`]).
    holding_gitlinks: Vec<String>,
    /// Every gitlink of the index under the paths given.
    gitlink_paths: std::collections::BTreeSet<String>,
    /// Every file of the index (and with `HEAD`, of `HEAD`) under the paths given.
    index_files: Vec<String>,
    /// Of the paths given, those only `HEAD` has (a deletion staged, the old name of a rename),
    /// sorted: what [`Tracked::only_in_head`] takes.
    only_in_head: Vec<String>,
    /// Files of the index with nothing in it: staged empty, or added with `git add -N`.
    empty: Vec<String>,
}

impl Split {
    /// How many of the tracked paths are files or folders a restore takes back for sure: not a
    /// gitlink, nor a folder holding one.
    fn plain_tracked(&self) -> usize {
        self.tracked.len() - self.gitlinks - self.holding_gitlinks.len()
    }
}

/// `paths` sorted into those git tracks (a directory counts when it holds a tracked file) and
/// the others ([`Split`]). Tracked means in the index, or with `with_head` also in `HEAD`. One
/// `git ls-files --stage` per command line, whose modes tell the gitlinks; with `with_head` a
/// path the index lacks (the old name of a staged rename) costs one more `ls-files` for those.
fn split_tracked(root: &str, paths: &[String], with_head: bool) -> AppResult<Split> {
    use std::collections::BTreeSet;
    let literal = literal_pathspecs(paths);
    let mut tracked_files = BTreeSet::new();
    let mut gitlinks = BTreeSet::new();
    let mut gitlink_ids = std::collections::HashMap::new();
    let mut empty = Vec::new();
    for batch in command_line_batches(&literal) {
        let mut args = vec!["ls-files", "-z", "--stage", "--"];
        args.extend(batch.iter().map(String::as_str));
        // `<mode> <id> <stage>\t<path>`
        for entry in git_exec(root, &args)?.split('\0') {
            if let Some((meta, path)) = entry.split_once('\t') {
                if let Some(id) = meta.strip_prefix("160000 ") {
                    gitlinks.insert(path.to_string());
                    gitlink_ids.insert(
                        path.to_string(),
                        id.split(' ').next().unwrap_or_default().to_string(),
                    );
                } else if super::working_tree_guard::EMPTY_BLOBS
                    .iter()
                    .any(|empty| meta.contains(empty))
                {
                    empty.push(path.to_string());
                }
                tracked_files.insert(path.to_string());
            }
        }
    }
    let under = |set: &BTreeSet<String>, path: &str| {
        let dir = format!("{}/", path.trim_end_matches('/'));
        set.range(dir.clone()..)
            .next()
            .is_some_and(|file| file.starts_with(&dir))
    };
    let is_tracked = |files: &BTreeSet<String>, path: &str| {
        files.contains(path.trim_end_matches('/')) || under(files, path)
    };
    // Only in `HEAD` (removed from the index): `ls-files --with-tree` tells, without modes.
    let missing: Vec<String> = paths
        .iter()
        .filter(|path| with_head && !is_tracked(&tracked_files, path))
        .cloned()
        .collect();
    let mut only_in_head = Vec::new();
    for batch in command_line_batches(&literal_pathspecs(&missing)) {
        let mut args = vec!["ls-files", "-z", "--with-tree=HEAD", "--"];
        args.extend(batch.iter().map(String::as_str));
        only_in_head.extend(nul_separated(&git_exec(root, &args)?));
    }
    tracked_files.extend(only_in_head.iter().cloned());
    only_in_head.sort_unstable();
    only_in_head.dedup();
    // The gitlinks given whose commit `HEAD` records: a restore to `HEAD` changes no other.
    let given_gitlinks: Vec<&str> = paths
        .iter()
        .map(|path| path.trim_end_matches('/'))
        .filter(|path| gitlinks.contains(*path))
        .collect();
    let in_head = if with_head && !given_gitlinks.is_empty() {
        head_gitlink_ids(root, &given_gitlinks)?
    } else {
        Default::default()
    };
    let mut split = Split {
        tracked: Vec::new(),
        untracked: Vec::new(),
        gitlinks: 0,
        holding_gitlinks: Vec::new(),
        gitlink_paths: BTreeSet::new(),
        index_files: Vec::new(),
        only_in_head,
        empty,
    };
    for (path, literal) in paths.iter().zip(literal) {
        if !is_tracked(&tracked_files, path) {
            split.untracked.push(literal);
            continue;
        }
        let exact = path.trim_end_matches('/');
        if gitlinks.contains(exact) {
            let restored = !Path::new(root).join(exact).is_dir();
            let unstaged = with_head && in_head.get(exact) != gitlink_ids.get(exact);
            if !restored && !unstaged {
                split.gitlinks += 1;
            }
        } else if under(&gitlinks, path) {
            split.holding_gitlinks.push(literal.clone());
        }
        split.tracked.push(literal);
    }
    split.gitlink_paths = gitlinks;
    split.index_files = tracked_files.into_iter().collect();
    Ok(split)
}

/// The commits `HEAD` records at the gitlinks `paths`: read in process, or with one `git ls-tree`
/// when in-process reads are off or fail. Only for a discard back to `HEAD` given gitlinks.
fn head_gitlink_ids(
    root: &str,
    paths: &[&str],
) -> AppResult<std::collections::HashMap<String, String>> {
    if crate::git::inproc::enabled()
        && let Ok(ids) = crate::git::inproc_state::gitlinks(root, paths)
    {
        return Ok(ids);
    }
    let owned: Vec<String> = paths.iter().map(|path| path.to_string()).collect();
    let mut ids = std::collections::HashMap::new();
    for batch in command_line_batches(&literal_pathspecs(&owned)) {
        let mut args = vec!["ls-tree", "-z", "HEAD", "--"];
        args.extend(batch.iter().map(String::as_str));
        // `<mode> <type> <id>\t<path>`
        for entry in git_exec(root, &args)?.split('\0') {
            if let Some((meta, path)) = entry.split_once('\t')
                && let Some(id) = meta.strip_prefix("160000 commit ")
            {
                ids.insert(path.to_string(), id.to_string());
            }
        }
    }
    Ok(ids)
}

/// Whether a discard of the tracked `folders` (`:(literal)` pathspecs, each holding a gitlink)
/// changes anything besides leaving those gitlinks: a file of theirs changed in the working
/// tree, or with `with_head` also in the index; a gitlink among `gitlinks` only when its folder
/// is gone (restored), or with `with_head` staged at another commit (taken back). A path that
/// `leaves` says the discard leaves as it is (in git's way, or in a kept repository) does not
/// count. `git status` with the work inside submodules ignored. Read before the discard, once
/// planned; one command, only for such
/// folders (none in the common case).
fn changed_besides_gitlinks(
    root: &str,
    folders: &[String],
    with_head: bool,
    gitlinks: &std::collections::BTreeSet<String>,
    leaves: impl Fn(&str) -> bool,
) -> AppResult<bool> {
    for batch in command_line_batches(folders) {
        let mut args = vec![
            "status",
            "--porcelain",
            "-z",
            "--untracked-files=no",
            "--ignore-submodules=dirty",
            "--no-renames",
            "--",
        ];
        args.extend(batch.iter().map(String::as_str));
        // `XY <path>`: X the index, Y the working tree.
        let changed = git_exec(root, &args)?.split('\0').any(|entry| {
            let mut status = entry.chars();
            let (index, worktree) = (status.next(), status.next());
            let staged = with_head && index.is_some_and(|x| x != ' ');
            let path = entry.get(3..).unwrap_or_default();
            if path.is_empty() || leaves(path) {
                // What the discard leaves (in the way, or in a kept repository) is not discarded.
                false
            } else if gitlinks.contains(path) {
                // At another commit: put back or kept by `put_back_discarded_submodules_in`.
                staged || worktree == Some('D')
            } else {
                worktree.is_some_and(|y| y != ' ') || staged
            }
        });
        if changed {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Refuses a discard whose `untracked` pathspecs (out of `selected` paths) name a repository of
/// its own (`?? nested/`): `git clean -fd` keeps it and exits 0, so the discard would say it
/// was done while the folder stays. Asking `-ff` would delete its history, which no git GUI
/// does: they leave nested repositories alone. One `stat` per untracked path, on the job's
/// thread.
fn refuse_nested_repositories(root: &str, selected: usize, untracked: &[String]) -> AppResult<()> {
    let repositories: Vec<String> = untracked
        .iter()
        .map(|path| path.strip_prefix(":(literal)").unwrap_or(path))
        .filter(|path| is_a_repository(&Path::new(root).join(path)))
        .map(|path| format!("'{}/'", path.trim_end_matches('/')))
        .collect();
    let Some(first) = repositories.first() else {
        return Ok(());
    };
    let (names, is, it) = match repositories.len() {
        1 => (first.clone(), "is a Git repository", "it"),
        _ => (repositories.join(", "), "are Git repositories", "them"),
    };
    let rest = if selected > repositories.len() {
        format!(" Nothing was discarded: leave {it} out to discard the rest.")
    } else {
        String::new()
    };
    Err(AppError::Refused(format!(
        "{names} {is}: CtrlGit does not delete repositories. Delete {it} from the file \
         manager if you mean to.{rest}"
    )))
}

/// What a discard that went through did, for its message: whether the bin took anything, so that
/// "(in the Trash)" is said only then (code review 2026-11-26, B3, and merge of wave 1, U4). A
/// discard that went through only in part says it in its [`AppError::PartlyDone`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Discarded {
    /// Whether the bin took any file of this discard.
    pub binned: bool,
    /// What stood where git put back a file (a folder where a file goes, a file where a folder
    /// goes) and went to the bin too, from the top (code review 2026-11-26, section 13, R1, R2).
    pub aside: Vec<String>,
}

impl Discarded {
    /// ` (in the Trash)` when the bin took something, naming what stood in the way of a file and
    /// went there too; else nothing.
    pub fn in_the_bin(&self) -> String {
        super::working_tree_guard::in_the_bin_with(self.binned, &self.aside)
    }
}

/// Throws away the unstaged changes to `paths`, as Discard does in the list of unstaged files:
/// tracked files go back to their staged version (`git restore --worktree`, the index is left
/// as it is) and untracked ones are deleted. A file both staged and changed again keeps what was
/// staged; [`discard_files`] would take that back to `HEAD` too. A submodule at another commit
/// goes back to the commit the index records, unless that would cost its own work
/// (`put_back_discarded_submodules_in`, which says why it stayed). Repositories nested in the
/// folders given are kept and named, as in [`discard_files`].
pub fn discard_unstaged_files(root: &str, paths: &[String]) -> AppResult<Discarded> {
    discard_unstaged_files_as(root, paths, None)
}

/// [`discard_unstaged_files`] after a confirmation that showed `shown`
/// ([`WorkingTreeAction::DiscardUnstagedFiles`] of the same paths): refused with nothing changed
/// when it would now lose what `shown` did not name; to the bin when `shown` said so.
pub fn discard_unstaged_files_asked(
    root: &str,
    paths: &[String],
    shown: &WorkingTreePreview,
) -> AppResult<Discarded> {
    crate::trash::with_the_bin_as_asked(shown.said_the_bin(), || {
        discard_unstaged_files_as(root, paths, Some(shown))
    })
}

/// What [`discard_unstaged_files`] would do, changing nothing.
pub(crate) fn discard_unstaged_files_preview(
    root: &str,
    paths: &[String],
) -> AppResult<WorkingTreePreview> {
    if paths.is_empty() {
        return Ok(WorkingTreePreview::default());
    }
    Ok(plan_discard_unstaged_files(root, paths)?.0.preview())
}

/// Of `split`'s files, those added with `git add -N`: git has no version of one, and a restore to the
/// index empties it (DISCARD-7 of the search for lost work). One `git diff-files`, only when a file of
/// the index is empty there and not on disk.
fn added_with_no_content(root: &str, split: &Split) -> AppResult<Vec<String>> {
    let candidates: Vec<String> = split
        .empty
        .iter()
        .filter(|path| {
            std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|meta| meta.len() > 0)
        })
        .cloned()
        .collect();
    let mut found = Vec::new();
    for batch in command_line_batches(&literal_pathspecs(&candidates)) {
        let mut args = vec!["diff-files", "--name-only", "-z", "--diff-filter=A", "--"];
        args.extend(batch.iter().map(String::as_str));
        found.extend(nul_separated(&git_exec(root, &args)?));
    }
    Ok(found)
}

fn plan_discard_unstaged_files<'r>(
    root: &'r str,
    paths: &[String],
) -> AppResult<(Guard<'r>, Split, bool)> {
    let split = split_tracked(root, paths, false)?;
    refuse_nested_repositories(root, paths.len(), &split.untracked)?;
    let mut guard = Guard::new(root);
    guard.keep_repositories_under(&split.untracked)?;
    guard.keep_repositories_holding(paths)?;
    guard.keep_repositories_holding(&split.index_files)?;
    let restored = Tracked {
        pathspecs: &split.tracked,
        base: None,
        files: &split.index_files,
        only_in_head: &[],
        gitlinks: &split.gitlink_paths,
        // `git restore --worktree` refuses a file in conflict: the bin must not take it first.
        conflicts: Conflicts::Refused,
        writes_skip_worktree: false,
    };
    let restored = (!split.tracked.is_empty()).then_some(restored);
    guard.plan_discarding(
        restored,
        Vec::new(),
        &split.untracked,
        "Nothing was discarded",
    )?;
    guard.refuse_when_every_row_stays(paths)?;
    let folders_changed = changed_besides_gitlinks(
        root,
        &split.holding_gitlinks,
        false,
        &split.gitlink_paths,
        |path| guard.leaves(path),
    )?;
    Ok((guard, split, folders_changed))
}

fn discard_unstaged_files_as(
    root: &str,
    paths: &[String],
    shown: Option<&WorkingTreePreview>,
) -> AppResult<Discarded> {
    if paths.is_empty() {
        return Ok(Discarded::default());
    }
    let (mut guard, split, folders_changed) = plan_discard_unstaged_files(root, paths)?;
    guard.check_asked(shown, "Nothing was discarded")?;
    let added = added_with_no_content(root, &split)?;
    guard.bin_planned("Nothing was discarded")?;
    let binned = guard.binned();
    let (tracked, untracked) = (&split.tracked, &split.untracked);
    let mut discard = || -> AppResult<()> {
        // As *Discard All* does: out of the index, then gone as the untracked files are.
        for batch in command_line_batches(&literal_pathspecs(&added)) {
            git_exec_paths(root, &["rm", "--cached", "-q"], batch)?;
        }
        let gone: std::collections::HashSet<&String> = added.iter().collect();
        let restores = |pathspec: &&String| {
            let path = pathspec
                .strip_prefix(":(literal)")
                .unwrap_or(pathspec)
                .trim_end_matches('/');
            let folder = format!("{path}/");
            added.is_empty()
                || split
                    .index_files
                    .iter()
                    .any(|file| (file == path || file.starts_with(&folder)) && !gone.contains(file))
        };
        let tracked: Vec<String> = tracked.iter().filter(restores).cloned().collect();
        let then = (!tracked.is_empty()).then_some("Nothing was discarded");
        let mut removed = guard.clean_first(Clean::Untracked, untracked, then)?;
        if !added.is_empty() && !binned {
            removed |= guard.clean(Clean::FilesEvenIgnored, &literal_pathspecs(&added))?;
        }
        guard.look_for_saves(false, &tracked)?;
        guard.restore(Restore::Worktree, &tracked)?;
        removed |= guard.clean_last()?;
        let kept = guard.nested_repositories();
        let embedded = super::nested::embedded_left(root, paths);
        // As in `discard_files`: the submodules and embedded repositories given are nothing
        // discarded by themselves, nor is a folder of nothing but a repository kept, nor what
        // the guard kept out of the restore.
        let discarded_else =
            (split.plain_tracked() > 0 && guard.restored()) || folders_changed || binned || removed;
        let (put_back, anything_else) =
            super::submodule::put_back_discarded_submodules_in(root, paths, discarded_else, binned);
        guard.say(
            super::nested::say_embedded_left(embedded, anything_else, put_back, binned),
            &kept,
            anything_else,
        )
    };
    let done = discard();
    guard.finish(done).map(|()| Discarded {
        binned,
        aside: guard.aside().to_vec(),
    })
}

/// Throws away every change of `unstaged`, the list of unstaged files — *Discard all* there —
/// and keeps what is staged, in a few git commands however long the list:
///
/// - the files added with `git add -N` (shown as added, or as the new name of a rename), all of
///   whose content is unstaged, leave the index (`git rm --cached` without `--force`, which
///   refuses a file that has staged content of its own: then nothing is discarded) and go as
///   the untracked files do;
/// - the tracked files go back to their staged version, `git restore --worktree` of the whole
///   tree from the index (`--ignore-unmerged`: a conflict stays as it is);
/// - the untracked files and folders are deleted (`git clean -fd`), only when the list shows
///   some: with `status.showUntrackedFiles=no` it shows none, and none is deleted. The
///   repositories nested in them stay, and the error says which ([`AppError::PartlyDone`]).
pub fn discard_unstaged_changes(
    root: &str,
    unstaged: &[crate::types::FileChange],
) -> AppResult<Discarded> {
    discard_unstaged_changes_as(root, unstaged, None)
}

/// [`discard_unstaged_changes`] after a confirmation that showed `shown`
/// ([`WorkingTreeAction::DiscardUnstagedChanges`] of the same list): refused with nothing
/// changed when it would now lose what `shown` did not name; to the bin when `shown` said so.
pub fn discard_unstaged_changes_asked(
    root: &str,
    unstaged: &[crate::types::FileChange],
    shown: &WorkingTreePreview,
) -> AppResult<Discarded> {
    crate::trash::with_the_bin_as_asked(shown.said_the_bin(), || {
        discard_unstaged_changes_as(root, unstaged, Some(shown))
    })
}

/// What [`discard_unstaged_changes`] would do, changing nothing.
pub(crate) fn discard_unstaged_changes_preview(
    root: &str,
    unstaged: &[crate::types::FileChange],
) -> AppResult<WorkingTreePreview> {
    Ok(plan_discard_unstaged_changes(root, unstaged)?.0.preview())
}

/// The files of `unstaged` added with `git add -N`, which leave the index and go.
fn intent_to_add(unstaged: &[crate::types::FileChange]) -> Vec<String> {
    unstaged
        .iter()
        .filter(|f| matches!(f.status.as_str(), "A" | "R" | "C"))
        .map(|f| f.path.clone())
        .collect()
}

fn plan_discard_unstaged_changes<'r>(
    root: &'r str,
    unstaged: &[crate::types::FileChange],
) -> AppResult<(Guard<'r>, bool)> {
    let whole_tree = [".".to_string()];
    let cleans = unstaged.iter().any(|f| f.status == "?");
    let mut guard = Guard::new(root);
    let no_gitlinks = std::collections::BTreeSet::new();
    let restored = Tracked {
        pathspecs: &whole_tree,
        base: None,
        files: &[],
        only_in_head: &[],
        gitlinks: &no_gitlinks,
        // A file in conflict stays as it is (`--ignore-unmerged` below): its resolution so far
        // must not go to the bin, which git would then not put back.
        conflicts: Conflicts::Kept,
        writes_skip_worktree: false,
    };
    let untracked: &[String] = if cleans { &whole_tree } else { &[] };
    guard.keep_repositories_under(untracked)?;
    // A broken repository's files added with `git add -N` are untracked once they leave the
    // index: read now, before anything runs.
    guard.keep_repositories_holding(&intent_to_add(unstaged))?;
    guard.plan_discarding(
        Some(restored),
        Vec::new(),
        untracked,
        "Nothing was discarded",
    )?;
    guard.also_lost(&intent_to_add(unstaged));
    let rows: Vec<String> = unstaged.iter().map(|file| file.path.clone()).collect();
    guard.refuse_when_every_row_stays(&rows)?;
    Ok((guard, cleans))
}

fn discard_unstaged_changes_as(
    root: &str,
    unstaged: &[crate::types::FileChange],
    shown: Option<&WorkingTreePreview>,
) -> AppResult<Discarded> {
    let whole_tree = [".".to_string()];
    let (mut guard, cleans) = plan_discard_unstaged_changes(root, unstaged)?;
    guard.check_asked(shown, "Nothing was discarded")?;
    guard.bin_planned("Nothing was discarded")?;
    let binned = guard.binned();
    let mut discard = || -> AppResult<()> {
        let intent_to_add = intent_to_add(unstaged);
        if !intent_to_add.is_empty() {
            let unstage = ["rm", "--cached", "-q"];
            for batch in command_line_batches(&literal_pathspecs(&intent_to_add)) {
                if git_exec_paths(root, &unstage, batch).is_err() {
                    for path in batch {
                        git_exec_paths(root, &unstage, std::slice::from_ref(path))?;
                    }
                }
            }
        }
        let restores = unstaged
            .iter()
            .any(|f| f.status != "?" && (f.status != "A" || f.old_path.is_some()));
        let then = restores.then_some("Nothing was discarded");
        let mut kept = Vec::new();
        let mut removed = false;
        if cleans {
            removed = guard.clean_first(Clean::Untracked, &whole_tree, then)?;
            kept = guard.nested_repositories();
        } else if !intent_to_add.is_empty() {
            // No untracked file shown: only the ones that just left the index go.
            let added = literal_pathspecs(&intent_to_add);
            guard.clean_first(Clean::Files, &added, then)?;
        }
        // A rename's old name is a tracked file; with no tracked change at all the index may be
        // empty, and git refuses a pathspec that matches nothing in it.
        if restores {
            // A file marked Assume Unchanged is left out: its changes are listed nowhere (C4).
            guard.look_for_saves(false, &whole_tree)?;
            guard.restore(Restore::WorktreeKeepingConflicts, &whole_tree)?;
        }
        removed |= guard.clean_last()?;
        // The submodules the list showed at another commit: back at the commit the index records.
        let tracked: Vec<String> = unstaged
            .iter()
            .filter(|f| f.status != "?")
            .map(|f| f.path.clone())
            .collect();
        let embedded = super::nested::embedded_left(root, &tracked);
        // What went besides the repositories kept: a tracked row that is no gitlink (a submodule or
        // an embedded repository, which `git restore` leaves; one at another commit is put back
        // below), a file added with `-N`, what went to the bin or a clean removed. A probe of a
        // row's `.git`, up to the first row that counts.
        let discarded_else = binned
            || removed
            || !intent_to_add.is_empty()
            || unstaged.iter().any(|f| {
                f.status != "?"
                    && !embedded.contains(&f.path)
                    && !guard.leaves(&f.path)
                    && !is_a_repository(&Path::new(root).join(&f.path))
            });
        let (put_back, anything_else) = super::submodule::put_back_discarded_submodules_in(
            root,
            &tracked,
            discarded_else,
            binned,
        );
        guard.say(
            super::nested::say_embedded_left(embedded, anything_else, put_back, binned),
            &kept,
            anything_else,
        )
    };
    let done = discard();
    guard.finish(done).map(|()| Discarded {
        binned,
        aside: guard.aside().to_vec(),
    })
}

pub(super) fn nul_separated(output: &str) -> Vec<String> {
    output
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect()
}

/// Every uncommitted change thrown away, the graph's *Discard all changes*: the files back to
/// `HEAD`, the untracked ones deleted, and the submodules at another commit back at the commit
/// `HEAD` records (`put_back_discarded_submodules_in`). The repositories nested in untracked
/// folders stay, as `git clean -fd` keeps them, and so does an embedded repository at another
/// commit (`nested::say_embedded_left`): the error says which ([`AppError::PartlyDone`]).
pub fn discard_all(root: &str) -> AppResult<Discarded> {
    discard_all_as(root, None)
}

/// [`discard_all`] after a confirmation that showed `shown` ([`WorkingTreeAction::DiscardAll`]):
/// refused with nothing changed when it would now lose what `shown` did not name; to the bin
/// when `shown` said so.
pub fn discard_all_asked(root: &str, shown: &WorkingTreePreview) -> AppResult<Discarded> {
    crate::trash::with_the_bin_as_asked(shown.said_the_bin(), || discard_all_as(root, Some(shown)))
}

fn discard_all_as(root: &str, shown: Option<&WorkingTreePreview>) -> AppResult<Discarded> {
    let everything = [".".to_string()];
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root)).map(|dirs| dirs.git_dir);
    let picks = || {
        crate::git::gitdir::detect_operation(Path::new(root))
            .filter(|kind| matches!(kind.as_str(), "cherry-pick" | "revert"))
    };
    let at_a_commit = || {
        git_dir.as_ref().is_some_and(|git_dir| {
            ["CHERRY_PICK_HEAD", "REVERT_HEAD"]
                .iter()
                .any(|head| git_dir.join(head).exists())
        })
    };
    let (stopped, was_at_a_commit) = (picks(), at_a_commit());
    let discarded = super::working_tree_guard::plan_changes_in(root, true, &everything)?.run(shown);
    // The reset ends a cherry-pick or a revert of one commit; of several, git keeps the list of the
    // commits left, and an *Abort* days later would throw away what was staged since. Ended here,
    // as the question says: the commits already made stay. Not when nothing was discarded.
    let done = matches!(discarded, Ok(_) | Err(AppError::PartlyDone(_)))
        || (was_at_a_commit && !at_a_commit());
    if let Some(kind) = stopped.filter(|_| done)
        && picks().as_deref() == Some(kind.as_str())
    {
        let ended = git_exec(root, &[kind.as_str(), "--quit"]);
        if discarded.is_ok() {
            ended?;
        }
    }
    let discarded = discarded?;
    let embedded = super::nested::embedded_left(root, &everything);
    let binned = discarded.binned();
    let (put_back, anything_else) = super::submodule::put_back_discarded_submodules_in(
        root,
        &everything,
        discarded.anything_else,
        binned,
    );
    discarded
        .say(
            root,
            super::nested::say_embedded_left(embedded, anything_else, put_back, binned),
            anything_else,
        )
        .map(|()| Discarded {
            binned,
            aside: discarded.outcome.aside.clone(),
        })
}

/// Commits with `message` as typed, with extended options for --signoff and GPG / SSH signing.
pub fn commit_changes_ext(
    root: &str,
    message: &str,
    amend: bool,
    signoff: bool,
    gpg_sign: Option<bool>,
) -> AppResult<()> {
    commit_with(root, message, amend, signoff, gpg_sign, &[])
}

/// Commits as [`commit_changes_ext`] after a hook of the repository refused the commit, this once
/// without it: `git commit --no-verify`, which skips `pre-commit` and `commit-msg`. With
/// `all_hooks` (when `prepare-commit-msg` refused it, which `--no-verify` still runs) every hook
/// is skipped (`-c core.hooksPath=` an empty place).
pub fn commit_changes_without_hooks(
    root: &str,
    message: &str,
    amend: bool,
    signoff: bool,
    gpg_sign: Option<bool>,
    all_hooks: bool,
) -> AppResult<()> {
    let run = || commit_with(root, message, amend, signoff, gpg_sign, &["--no-verify"]);
    if all_hooks {
        crate::git::exec::without_hooks(run)
    } else {
        run()
    }
}

fn commit_with(
    root: &str,
    message: &str,
    amend: bool,
    signoff: bool,
    gpg_sign: Option<bool>,
    extra: &[&str],
) -> AppResult<()> {
    // A commit is how a merge ends, and a step of a rebase; an amend there takes a revert's changes
    // into the commit before it, or a rebase's step into the one it follows.
    if amend {
        refuse_but_at_an_applied_step(root, "amend the last commit")?;
        let last = commit_checked_out(root, "Nothing was amended")?;
        refuse_where_history_stops(root, last.as_deref(), "Nothing was amended")?;
    } else {
        // git takes a branch that is lost for one with no commit yet, and makes a first commit of it all.
        commit_checked_out(root, "Nothing was committed")?;
    }
    let long = MessageFile::of_a_long_one(root, message, LONGEST_ON_A_COMMAND_LINE)?;
    let (given, what) = match &long {
        Some(file) => ("-F", file.name()),
        None => ("-m", message),
    };
    let mut args = vec!["commit", "--cleanup=whitespace", given, what];
    args.extend_from_slice(extra);
    if amend {
        args.push("--amend");
    }
    if signoff {
        args.push("--signoff");
    }
    match gpg_sign {
        Some(true) => args.push("-S"),
        Some(false) => args.push("--no-gpg-sign"),
        None => {}
    }
    git_exec(root, &args)?;
    Ok(())
}

/// Runs `args`, a `git commit` that ends in `-F`, with `message`: on standard input, or the file a long
/// one is in.
pub(super) fn commit_with_the_message(
    root: &str,
    args: Vec<&str>,
    message: &str,
) -> AppResult<String> {
    let long = MessageFile::of_a_long_one(root, message, LONGEST_ON_STANDARD_INPUT)?;
    let mut args = args;
    match &long {
        Some(file) => {
            args.push(file.name());
            git_exec(root, &args)
        }
        None => {
            args.push("-");
            git_exec_stdin(root, &args, message)
        }
    }
}

/// Commits with `message` as typed: lines starting with `#` are kept, whatever
/// `commit.cleanup` says (it is meant for the editor, where such lines are git's comments).
pub fn commit_changes(root: &str, message: &str, amend: bool) -> AppResult<()> {
    commit_changes_ext(root, message, amend, false, None)
}

/// Whether the index differs from `HEAD`: something staged to commit.
pub(super) fn has_staged_changes(root: &str) -> bool {
    git_exec(root, &["diff", "--cached", "--quiet"]).is_err()
}

/// Creates a `fixup!` commit of the staged changes for `target_hash`
/// (`git commit --fixup <target_hash>`), with the repository's hooks, as git does. Nothing
/// staged is refused with a sentence instead of committing every tracked change behind the
/// user's back.
pub fn create_fixup_commit(root: &str, target_hash: &str) -> AppResult<String> {
    not_an_option(target_hash, "revision")?;
    refuse_but_at_an_applied_step(root, "commit for another one")?;
    if !has_staged_changes(root) {
        return Err(AppError::General(
            "Nothing is staged: stage the changes that belong in the fixup commit first."
                .to_string(),
        ));
    }
    git_exec(
        root,
        &["commit", "--cleanup=whitespace", "--fixup", target_hash],
    )
}

/// Creates a `squash!` commit of the staged changes for `target_hash`
/// (`git commit --squash <target_hash>`), its message after git's `squash! <subject>` line.
pub fn create_squash_commit(
    root: &str,
    target_hash: &str,
    custom_message: Option<&str>,
) -> AppResult<String> {
    not_an_option(target_hash, "revision")?;
    refuse_but_at_an_applied_step(root, "commit for another one")?;
    if !has_staged_changes(root) {
        return Err(AppError::General(
            "Nothing is staged: stage the changes that belong in the squash commit first."
                .to_string(),
        ));
    }
    let mut args = vec!["commit", "--cleanup=whitespace", "--squash", target_hash];
    if let Some(msg) = custom_message.map(str::trim).filter(|m| !m.is_empty()) {
        args.extend(["-m", msg]);
    }
    git_exec(root, &args)
}

/// Whether git signs commits here by default (`commit.gpgSign`).
pub fn is_commit_gpgsign_enabled(root: &str) -> bool {
    config_bool(root, "commit.gpgSign").unwrap_or(false)
}

/// How commits are signed, as *Settings → Git & Identity → Commit Signing* writes it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SigningSettings {
    /// `gpg.format`: `openpgp`, `ssh` or `x509`.
    pub format: String,
    /// `user.signingKey`: a GPG key id, an SSH public key file or `key::` literal, or empty for
    /// git's default (the GPG key of the committer's email).
    pub key: String,
    /// `commit.gpgSign`: sign every commit.
    pub sign_commits: bool,
}

/// The signing formats git knows (`gpg.format`).
pub const SIGNING_FORMATS: &[&str] = &["openpgp", "ssh", "x509"];

/// Writes `settings` with `git config`, in the repository (`root`) or for every repository of
/// the user (`global`). An empty key removes `user.signingKey` from that file, so git's
/// default (or a value of another file) applies again. `root` may be any folder when `global`.
pub fn set_signing_settings(root: &str, global: bool, settings: &SigningSettings) -> AppResult<()> {
    let format = settings.format.trim();
    if !SIGNING_FORMATS.contains(&format) {
        return Err(AppError::General(format!(
            "'{format}' is not a signing format git knows: openpgp, ssh or x509"
        )));
    }
    let key = settings.key.trim();
    if format == "ssh" && key.is_empty() {
        return Err(AppError::General(
            "SSH signing needs a key: choose a public key file (.pub) or paste the key".into(),
        ));
    }
    let scope: &[&str] = if global { &["--global"] } else { &[] };
    let set = |name: &str, value: &str| -> AppResult<()> {
        let mut args = vec!["config"];
        args.extend_from_slice(scope);
        args.extend(["--", name, value]);
        git_exec(root, &args).map(|_| ())
    };
    set("gpg.format", format)?;
    if key.is_empty() {
        // Removed only from a file that sets it: `--unset-all` of a missing key fails.
        if config_value(root, scope, "user.signingkey").is_some() {
            let mut args = vec!["config"];
            args.extend_from_slice(scope);
            args.extend(["--unset-all", "user.signingkey"]);
            git_exec(root, &args)?;
        }
    } else {
        set("user.signingkey", key)?;
    }
    set(
        "commit.gpgsign",
        if settings.sign_commits {
            "true"
        } else {
            "false"
        },
    )?;
    Ok(())
}

/// Writes `commit.gpgSign` alone, in the repository (`root`) or for every repository of the
/// user (`global`): the *Sign every commit* switch of Settings, which takes effect when switched
/// as the other switches do. `root` may be any folder when `global`.
pub fn set_sign_commits(root: &str, global: bool, sign: bool) -> AppResult<()> {
    let mut args = vec!["config"];
    if global {
        args.push("--global");
    }
    args.extend(["--", "commit.gpgsign", if sign { "true" } else { "false" }]);
    git_exec(root, &args).map(|_| ())
}

/// The value of `key` in one configuration file (`--global`, or the repository's own with no
/// scope): `None` when that file doesn't set it.
pub fn config_value(root: &str, scope: &[&str], key: &str) -> Option<String> {
    let mut args = vec!["config"];
    if scope.is_empty() {
        args.push("--local");
    } else {
        args.extend_from_slice(scope);
    }
    args.extend(["--get", key]);
    git_exec(root, &args)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
