//! The index and the working tree: stage, unstage, discard, assume-unchanged and skip-worktree,
//! commit.

use super::*;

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

fn command_line_budget() -> usize {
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
    for batch in command_line_batches(paths) {
        let mut args: Vec<&str> = command.to_vec();
        args.push("--");
        args.extend(batch.iter().map(String::as_str));
        git_exec(root, &args)?;
    }
    Ok(())
}

/// Refuses `paths` (pathspecs, or paths as git listed them) when one stands for a file whose name
/// is not UTF-8 ([`name_not_utf8`]): git would be handed a name that matches nothing.
pub(super) fn refuse_names_not_utf8(root: &str, paths: &[String]) -> AppResult<()> {
    match paths
        .iter()
        .map(|path| path.strip_prefix(":(literal)").unwrap_or(path))
        .find(|path| name_not_utf8(root, path))
    {
        Some(path) => Err(AppError::GitError(format!(
            "'{path}' has a name that is not valid UTF-8, which CtrlGit can't hand back to Git. \
             Rename the file, or use Stage All."
        ))),
        None => Ok(()),
    }
}

/// Whether `path`, as git listed it, stands for a file whose name is not UTF-8: read with `�` in
/// place of its other bytes, it names nothing on disk. (A name that really holds `�` exists.)
fn name_not_utf8(root: &str, path: &str) -> bool {
    path.contains('\u{FFFD}') && std::fs::symlink_metadata(Path::new(root).join(path)).is_err()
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
        // In front of `--`, so every batch of paths carries them (an exclusion alone would
        // mean everything else).
        let mut command = vec!["add"];
        command.extend(excluded.iter().map(String::as_str));
        git_exec_paths(root, &command, &literal_pathspecs(&left))
    })
}

/// [`stage_all`] (`git add -A`), leaving `kept` out, as [`stage_files_keeping`], and a nested
/// repository with no commit (returned).
pub fn stage_all_keeping(root: &str, kept: &[String]) -> AppResult<Vec<String>> {
    add_leaving_out_repositories_without_commit(|refused| {
        let mut kept = kept.to_vec();
        kept.extend(refused.iter().cloned());
        let excluded = excluded_pathspecs(&["."], &kept);
        let mut args = vec!["add", "-A"];
        if !excluded.is_empty() {
            args.extend(["--", "."]);
            args.extend(excluded.iter().map(String::as_str));
        }
        git_exec(root, &args)?;
        Ok(())
    })
}

/// Takes `paths` out of the index. A staged rename is undone by passing both of its paths.
pub fn unstage_files(root: &str, paths: &[String]) -> AppResult<()> {
    // `git reset HEAD -- <paths>` also works before the first commit: it empties those entries.
    git_exec_paths(root, &["reset", "HEAD"], &literal_pathspecs(paths))
}

pub fn unstage_all(root: &str) -> AppResult<()> {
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
    let (tracked, untracked) = split_tracked(root, paths, true)?;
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
    let files_under = |path: &str| -> Vec<String> {
        if path.ends_with('/') {
            untracked_files
                .range(path.to_string()..)
                .take_while(|file| file.starts_with(path))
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

    let mut kept = Vec::new();
    let mut restore = Vec::new();
    for literal in &tracked {
        let path = plain(literal);
        let missing = std::fs::symlink_metadata(Path::new(root).join(&path)).is_err();
        if missing || targets_version.contains(&path) {
            restore.push(literal.clone());
        } else {
            kept.push(path);
        }
    }
    let mut clean = Vec::new();
    for literal in &untracked {
        let path = plain(literal);
        let files = files_under(&path);
        if files.iter().all(|file| targets_version.contains(file)) {
            clean.push(literal.clone());
        } else {
            kept.push(path);
        }
    }
    if !restore.is_empty() {
        run_or_one_by_one(root, &RESTORE_WORKTREE, &restore)?;
    }
    if !clean.is_empty() {
        run_or_one_by_one(root, &["clean", "-fd"], &clean)?;
    }
    // In the order the list showed them.
    let order: std::collections::HashMap<&str, usize> = paths
        .iter()
        .enumerate()
        .map(|(at, path)| (path.as_str(), at))
        .collect();
    kept.sort_by_key(|path| order.get(path.as_str()).copied());
    Ok(PutBack {
        put_back: restore.len() + clean.len(),
        kept,
    })
}

/// The files of `files` (regular files, paths from the top of the working tree) whose content
/// is the blob `commit` has at the same path: `git hash-object --stdin-paths` (no `-w`: nothing
/// is written) against `git cat-file --batch-check`.
fn same_as_in_commit(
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
}

/// Throws away the changes to `paths`: tracked ones go back to `HEAD` (or out of the index
/// before the first commit), untracked ones are deleted. A staged rename is undone by passing
/// both of its paths. A submodule at another commit goes back to the one `HEAD` records, as in
/// [`discard_unstaged_files`]. A handful of git commands for any number of paths, not two per
/// path: on Windows each one can take a second. A path that is a repository of its own is
/// refused; one nested deeper in an untracked folder stays, as `git clean -fd` keeps it, and
/// the error says which ([`AppError::PartlyDone`]).
pub fn discard_files(root: &str, paths: &[String]) -> AppResult<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let has_head =
        match crate::git::inproc::enabled().then(|| crate::git::inproc_state::head_commit(root)) {
            Some(Ok(head)) => head.is_some(),
            _ => git_exec(root, &["rev-parse", "--verify", "HEAD"]).is_ok(),
        };
    // A path removed from the index but still in `HEAD` (the old name of a staged rename)
    // counts as tracked: it is restored.
    let (tracked, untracked) = split_tracked(root, paths, has_head)?;
    refuse_nested_repositories(root, paths.len(), &untracked)?;
    let mut binned = false;
    if crate::trash::discards_go_to_trash() {
        let changed = if has_head {
            changed_files(root, Some("HEAD"), &tracked)?
        } else {
            index_files(root, &tracked)?
        };
        binned = trash_before_discarding(root, changed, &untracked)?;
    }

    if !tracked.is_empty() {
        if has_head {
            let restore = [
                "restore",
                NO_RECURSE_SUBMODULES,
                "--source=HEAD",
                "--staged",
                "--worktree",
            ];
            run_or_one_by_one(root, &restore, &tracked)?;
        } else {
            let unstage = ["rm", "--cached", "--force", "--ignore-unmatch", "-r"];
            run_or_one_by_one(root, &unstage, &tracked)?;
            clean_reporting(root, &["clean", "-fd"], &tracked)?;
        }
    }
    let removed = clean_reporting(root, &["clean", "-fd"], &untracked)?;
    let tracked_given = tracked.len();
    // Without a commit the tracked folders were cleaned too, once out of the index.
    let mut cleaned = untracked;
    if !has_head {
        cleaned.extend(tracked);
    }
    let kept = repositories_left(root, &cleaned)?;
    let embedded = super::nested::embedded_left(root, paths);
    // What else went: an embedded repository given is restored by git to no effect.
    let anything_else = tracked_given > embedded.exactly || binned || removed;
    // What `put_back` weighs against the submodules it keeps: the tracked paths but the embedded
    // ones, and one for the untracked files when any went (a folder of nothing but a repository
    // kept is nothing discarded).
    let others = tracked_given.saturating_sub(embedded.exactly) + usize::from(binned || removed);
    let put_back = super::submodule::put_back_discarded_submodules(root, paths, others);
    say_repositories_left(
        root,
        super::nested::say_embedded_left(embedded, anything_else, put_back),
        &kept,
        anything_else,
    )
}

/// `paths` as `:(literal)` pathspecs, split into those git tracks (a directory counts when it
/// holds a tracked file) and the others. Tracked means in the index, or with `with_head` also in
/// `HEAD`.
fn split_tracked(
    root: &str,
    paths: &[String],
    with_head: bool,
) -> AppResult<(Vec<String>, Vec<String>)> {
    let literal = literal_pathspecs(paths);
    let mut tracked_files = std::collections::BTreeSet::new();
    for batch in command_line_batches(&literal) {
        let mut args = vec!["ls-files", "-z"];
        if with_head {
            args.push("--with-tree=HEAD");
        }
        args.push("--");
        args.extend(batch.iter().map(String::as_str));
        let output = git_exec(root, &args)?;
        tracked_files.extend(
            output
                .split('\0')
                .filter(|f| !f.is_empty())
                .map(str::to_string),
        );
    }
    let is_tracked = |path: &str| {
        let dir = if path.ends_with('/') {
            path.to_string()
        } else {
            format!("{path}/")
        };
        tracked_files.contains(path)
            || tracked_files
                .range(dir.clone()..)
                .next()
                .is_some_and(|file| file.starts_with(&dir))
    };
    let (mut tracked, mut untracked) = (Vec::new(), Vec::new());
    for (path, literal) in paths.iter().zip(literal) {
        if is_tracked(path) {
            tracked.push(literal);
        } else {
            untracked.push(literal);
        }
    }
    Ok((tracked, untracked))
}

/// Refuses a discard whose `untracked` pathspecs (out of `selected` paths) name a repository of
/// its own (`?? nested/`): `git clean -fd` keeps it and exits 0, so the discard would say it
/// was done while the folder stays. Asking `-ff` would delete its history, which no GUI does
/// (GitHub Desktop and VS Code leave nested repositories alone). One `stat` per untracked path,
/// on the job's thread.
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

/// Whether `dir` is a repository's working tree: it has a `.git` folder or file (a worktree, a
/// submodule's).
fn is_a_repository(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(".git")).is_ok()
}

/// The repositories nested deeper in the untracked folders `cleaned` (`:(literal)` pathspecs,
/// `.` for the whole tree) that `git clean -fd` just kept, as git lists them (`tools/vendor/`):
/// it skips a repository at any depth and exits 0, so a discard would say it was done while the
/// folder stays (code review 2026-11-21). One `stat` per pathspec, on the job's thread; only for
/// a folder still there, one `git ls-files --others` of those folders, whose answer after the
/// clean holds little else than the repositories (git never lists what is inside one, nor the
/// ignored files the clean kept), and a probe of each one's `.git`.
fn repositories_left(root: &str, cleaned: &[String]) -> AppResult<Vec<String>> {
    let left: Vec<String> = cleaned
        .iter()
        .filter(|pathspec| {
            let path = pathspec.strip_prefix(":(literal)").unwrap_or(pathspec);
            std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|meta| meta.is_dir())
        })
        .cloned()
        .collect();
    let mut repositories = Vec::new();
    for batch in command_line_batches(&left) {
        let mut args = vec!["ls-files", "-z", "--others", "--exclude-standard", "--"];
        args.extend(batch.iter().map(String::as_str));
        repositories.extend(
            nul_separated(&git_exec(root, &args)?)
                .into_iter()
                .filter(|path| path.ends_with('/') && is_a_repository(&Path::new(root).join(path))),
        );
    }
    repositories.sort_unstable();
    repositories.dedup();
    Ok(repositories)
}

/// The end of a discard that `git clean -fd` left the nested `repositories` of
/// ([`repositories_left`]): `done`, what the rest of the discard said, with what stayed and
/// why, as an [`AppError::PartlyDone`] when `anything_else` was discarded, else as a refusal.
/// Nothing changes without one. A linked worktree (its `.git` a file naming a `worktrees/`
/// folder) is said as such: deleting its folder would leave git's record of it behind.
fn say_repositories_left(
    root: &str,
    done: AppResult<()>,
    repositories: &[String],
    anything_else: bool,
) -> AppResult<()> {
    if repositories.is_empty() {
        return done;
    }
    let (worktrees, others): (Vec<&String>, Vec<&String>) = repositories
        .iter()
        .partition(|path| is_a_linked_worktree(&Path::new(root).join(path)));
    let names = |list: &[&String]| {
        let quoted: Vec<String> = list.iter().map(|r| format!("'{r}'")).collect();
        match quoted.len() {
            n if n <= 4 => quoted.join(", "),
            n => format!("{} and {} more", quoted[..4].join(", "), n - 4),
        }
    };
    let mut sentences = Vec::new();
    if !others.is_empty() {
        let (is, it) = if others.len() == 1 {
            ("it is a Git repository", "it")
        } else {
            ("they are Git repositories", "them")
        };
        sentences.push(format!(
            "{} stayed: {is}, which CtrlGit does not delete. Delete {it} from the file manager \
             if you mean to.",
            names(&others)
        ));
    }
    if !worktrees.is_empty() {
        let (is, it) = if worktrees.len() == 1 {
            ("it is a worktree", "it")
        } else {
            ("they are worktrees", "them")
        };
        sentences.push(format!(
            "{} stayed: {is}, which CtrlGit does not delete. Remove Worktree… in the sidebar \
             of the repository {it} belongs to removes {it} (`git worktree remove`).",
            names(&worktrees)
        ));
    }
    let text = sentences.join(" ");
    match done {
        Ok(()) if !anything_else => {
            Err(AppError::Refused(format!("Nothing was discarded: {text}")))
        }
        Ok(()) => {
            let bin = if crate::trash::discards_go_to_trash() {
                format!(" (in the {})", crate::trash::bin_name())
            } else {
                String::new()
            };
            Err(AppError::PartlyDone(format!(
                "Discarded the other changes{bin}, but {text}"
            )))
        }
        Err(AppError::PartlyDone(message)) => {
            let stop = if message.trim_end().ends_with('.') {
                ""
            } else {
                "."
            };
            Err(AppError::PartlyDone(format!(
                "{}{stop} Also, {text}",
                message.trim_end()
            )))
        }
        // Refused by what came before (a submodule or an embedded repository was all the
        // rest): still nothing discarded, and these are said too.
        Err(AppError::Refused(message)) => {
            let stop = if message.trim_end().ends_with('.') {
                ""
            } else {
                "."
            };
            Err(AppError::Refused(format!(
                "{}{stop} Also, {text}",
                message.trim_end()
            )))
        }
        Err(other) => Err(other),
    }
}

/// Whether `dir` is a linked worktree: its `.git` is a file whose `gitdir:` names a folder in a
/// repository's `worktrees/`. One read of a file of a few bytes.
fn is_a_linked_worktree(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join(".git")).is_ok_and(|text| {
        text.strip_prefix("gitdir:").is_some_and(|gitdir| {
            let gitdir = gitdir.trim().replace('\\', "/");
            gitdir
                .rsplit_once('/')
                .is_some_and(|(parent, _)| parent.ends_with("/worktrees"))
        })
    })
}

/// Given to every `restore` and `checkout` that discards or restores: with `submodule.recurse=true`
/// git would force each submodule back to the commit recorded (`read-tree --reset` inside it),
/// throwing away the uncommitted work there with nothing in the bin. A submodule at another
/// commit is moved back by `put_back_discarded_submodules`, only when that costs none of its work.
pub(crate) const NO_RECURSE_SUBMODULES: &str = "--no-recurse-submodules";

/// `git restore --worktree` from the index, submodules left as they are ([`NO_RECURSE_SUBMODULES`]).
const RESTORE_WORKTREE: [&str; 3] = ["restore", NO_RECURSE_SUBMODULES, "--worktree"];

/// Throws away the unstaged changes to `paths`, as Discard does in the list of unstaged files:
/// tracked files go back to their staged version (`git restore --worktree`, the index is left
/// as it is) and untracked ones are deleted. A file both staged and changed again keeps what was
/// staged; [`discard_files`] would take that back to `HEAD` too. A submodule at another commit
/// goes back to the commit the index records, unless that would cost its own work
/// (`put_back_discarded_submodules`, which says why it stayed). Repositories nested in the
/// folders given are kept and named, as in [`discard_files`].
pub fn discard_unstaged_files(root: &str, paths: &[String]) -> AppResult<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let (tracked, untracked) = split_tracked(root, paths, false)?;
    refuse_nested_repositories(root, paths.len(), &untracked)?;
    let mut binned = false;
    if crate::trash::discards_go_to_trash() {
        let changed = changed_files(root, None, &tracked)?;
        binned = trash_before_discarding(root, changed, &untracked)?;
    }
    if !tracked.is_empty() {
        run_or_one_by_one(root, &RESTORE_WORKTREE, &tracked)?;
    }
    let removed = clean_reporting(root, &["clean", "-fd"], &untracked)?;
    let kept = repositories_left(root, &untracked)?;
    let embedded = super::nested::embedded_left(root, paths);
    // An embedded repository given is restored by git to no effect: not something else.
    let anything_else = tracked.len() > embedded.exactly || binned || removed;
    // As in `discard_files`: a folder of nothing but a repository kept counts as nothing.
    let others = tracked.len().saturating_sub(embedded.exactly) + usize::from(binned || removed);
    let put_back = super::submodule::put_back_discarded_submodules(root, paths, others);
    say_repositories_left(
        root,
        super::nested::say_embedded_left(embedded, anything_else, put_back),
        &kept,
        anything_else,
    )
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
) -> AppResult<()> {
    if crate::trash::discards_go_to_trash() {
        let whole_tree = [".".to_string()];
        // A file in conflict stays as it is (`--ignore-unmerged` below): its resolution so far
        // must not go to the bin, which git would then not put back.
        let unmerged = nul_separated(&git_exec(
            root,
            &["diff", "--name-only", "-z", "--diff-filter=U", "--", "."],
        )?);
        let changed: Vec<String> = changed_files(root, None, &whole_tree)?
            .into_iter()
            .filter(|path| !unmerged.contains(path))
            .collect();
        let untracked: &[String] = if unstaged.iter().any(|f| f.status == "?") {
            &whole_tree
        } else {
            &[]
        };
        trash_before_discarding(root, changed, untracked)?;
    }
    let added = |status: &str| matches!(status, "A" | "R" | "C");
    let intent_to_add: Vec<String> = unstaged
        .iter()
        .filter(|f| added(&f.status))
        .map(|f| f.path.clone())
        .collect();
    if !intent_to_add.is_empty() {
        run_or_one_by_one(
            root,
            &["rm", "--cached", "-q"],
            &literal_pathspecs(&intent_to_add),
        )?;
    }
    // A rename's old name is a tracked file; with no tracked change at all the index may be
    // empty, and git refuses a pathspec that matches nothing in it.
    if unstaged
        .iter()
        .any(|f| f.status != "?" && (f.status != "A" || f.old_path.is_some()))
    {
        git_exec(
            root,
            &[
                "restore",
                NO_RECURSE_SUBMODULES,
                "--worktree",
                "--ignore-unmerged",
                "--",
                ".",
            ],
        )?;
    }
    let whole_tree = [".".to_string()];
    let mut kept = Vec::new();
    if unstaged.iter().any(|f| f.status == "?") {
        git_exec(root, &["clean", "-fd", "--", "."])?;
        kept = repositories_left(root, &whole_tree)?;
    } else if !intent_to_add.is_empty() {
        // No untracked file shown: only the ones that just left the index go.
        run_or_one_by_one(
            root,
            &["clean", "-f", "-q"],
            &literal_pathspecs(&intent_to_add),
        )?;
    }
    // The submodules the list showed at another commit: back at the commit the index records.
    let tracked: Vec<String> = unstaged
        .iter()
        .filter(|f| f.status != "?")
        .map(|f| f.path.clone())
        .collect();
    let embedded = super::nested::embedded_left(root, &tracked);
    // A list of nothing but the repositories kept (nested in untracked folders, or embedded at
    // another commit): nothing was discarded.
    let anything_else = unstaged
        .iter()
        .any(|f| !kept.contains(&f.path) && !embedded.contains(&f.path));
    let others = unstaged
        .iter()
        .filter(|f| !kept.contains(&f.path) && !embedded.contains(&f.path))
        .count();
    let put_back = super::submodule::put_back_discarded_submodules(root, &tracked, others);
    say_repositories_left(
        root,
        super::nested::say_embedded_left(embedded, anything_else, put_back),
        &kept,
        anything_else,
    )
}

/// The files under `pathspecs` whose content in the working tree differs from `base` (`HEAD`),
/// or from the index without one, and still exists there: what restoring them throws away.
/// Submodules are left out (their folder is never moved), and so are deletions.
fn changed_files(root: &str, base: Option<&str>, pathspecs: &[String]) -> AppResult<Vec<String>> {
    let mut files = Vec::new();
    for batch in command_line_batches(pathspecs) {
        let mut args = vec![
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--ignore-submodules=all",
            "--diff-filter=d",
        ];
        args.extend(base);
        args.push("--");
        args.extend(batch.iter().map(String::as_str));
        files.extend(nul_separated(&git_exec(root, &args)?));
    }
    Ok(files)
}

/// The files of the index under `pathspecs`, submodules aside: before the first commit, what
/// a discard takes out of the index and deletes.
fn index_files(root: &str, pathspecs: &[String]) -> AppResult<Vec<String>> {
    let mut files = Vec::new();
    for batch in command_line_batches(pathspecs) {
        let mut args = vec!["ls-files", "-z", "--stage", "--"];
        args.extend(batch.iter().map(String::as_str));
        let output = git_exec(root, &args)?;
        files.extend(
            output
                .split('\0')
                .filter_map(|entry| entry.split_once('\t'))
                .filter(|(mode, _)| !mode.starts_with("160000"))
                .map(|(_, path)| path.to_string()),
        );
    }
    files.dedup();
    Ok(files)
}

/// The untracked files and folders under `pathspecs` that `git clean -fd` deletes: not the
/// ignored ones, nor a repository nested in a folder (`clean -fd` keeps both). A folder that is
/// untracked as a whole is one entry (`dir/`), so a build folder of 50 000 files goes to the bin
/// as one item, not 50 000; one that holds a nested repository or an ignored file (a `.env`, a
/// `node_modules/`) is listed file by file instead, so the bin gets only what git deletes.
fn untracked_files(root: &str, pathspecs: &[String]) -> AppResult<Vec<String>> {
    let mut files = Vec::new();
    for batch in command_line_batches(pathspecs) {
        let mut args = vec![
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--directory",
            "--",
        ];
        args.extend(batch.iter().map(String::as_str));
        let untracked = nul_separated(&git_exec(root, &args)?);
        // The ignored files and folders of the same paths, which `git clean -fd` keeps: a folder
        // holding one goes file by file. One process for the batch, and only when a folder is
        // listed.
        let ignored = if untracked.iter().any(|path| path.ends_with('/')) {
            let mut ignored_args = vec![
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
                "--",
            ];
            ignored_args.extend(batch.iter().map(String::as_str));
            nul_separated(&git_exec(root, &ignored_args)?)
        } else {
            Vec::new()
        };
        for path in untracked {
            if !path.ends_with('/') {
                files.push(path);
            } else if !holds_a_repository(&std::path::Path::new(root).join(&path))
                && !ignored.iter().any(|kept| kept.starts_with(&path))
            {
                files.push(path.trim_end_matches('/').to_string());
            } else {
                // Its files one by one, without the nested repositories (listed as `sub/`) and
                // the ignored files.
                let inside = format!(":(literal){path}");
                files.extend(
                    nul_separated(&git_exec(
                        root,
                        &[
                            "ls-files",
                            "-z",
                            "--others",
                            "--exclude-standard",
                            "--",
                            &inside,
                        ],
                    )?)
                    .into_iter()
                    .filter(|path| !path.ends_with('/')),
                );
            }
        }
    }
    Ok(files)
}

/// Whether `dir` or a folder under it is a git repository (has a `.git`), which `git clean -fd`
/// keeps; stops at the first one found.
fn holds_a_repository(dir: &std::path::Path) -> bool {
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_name() == ".git" {
                return true;
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(entry.path());
            }
        }
    }
    false
}

fn nul_separated(output: &str) -> Vec<String> {
    output
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect()
}

/// Moves to the system's bin, in one operation, what a discard is about to throw away: the
/// `changed` files as they are in the working tree, and the untracked files under `untracked`
/// (as GitHub Desktop does). Git then restores the tracked ones and the folders left empty go
/// with `git clean`. When the bin refuses them git does not run: the files still in the working
/// tree stay as they were (any the bin took are there). Returns whether there was anything to
/// move.
fn trash_before_discarding(
    root: &str,
    changed: Vec<String>,
    untracked: &[String],
) -> AppResult<bool> {
    let mut files = changed;
    if !untracked.is_empty() {
        files.extend(untracked_files(root, untracked)?);
    }
    files.sort_unstable();
    files.dedup();
    let paths: Vec<std::path::PathBuf> = files
        .iter()
        .map(|file| std::path::Path::new(root).join(file))
        .collect();
    if paths.is_empty() {
        return Ok(false);
    }
    crate::trash::move_to_trash(&paths).map_err(|error| {
        crate::error::AppError::General(format!(
            "Discard stopped before git ran: the files could not be moved to the {}: {error}. To go on without it, turn off Settings → Confirmations → Move discarded files to the {} (the palette's Preferences: Confirmations).",
            crate::trash::bin_name(),
            crate::trash::bin_name()
        ))
    })?;
    Ok(true)
}

/// Runs `git <command> -- <paths>` in as few commands as fit; when one fails (a path vanished
/// meanwhile, say) its paths are tried one at a time, so the others are still handled and
/// the error is the failing path's.
fn run_or_one_by_one(root: &str, command: &[&str], paths: &[String]) -> AppResult<()> {
    for batch in command_line_batches(paths) {
        if git_exec_paths(root, command, batch).is_err() {
            for path in batch {
                git_exec_paths(root, command, std::slice::from_ref(path))?;
            }
        }
    }
    Ok(())
}

/// A `git clean` (`command`) of `paths` run as [`run_or_one_by_one`] runs it; returns whether it
/// removed anything, from its `Removing …` lines (git's messages are in English here: the
/// environment sets `LC_MESSAGES=C`). A clean of no paths runs nothing.
fn clean_reporting(root: &str, command: &[&str], paths: &[String]) -> AppResult<bool> {
    let clean = |batch: &[String]| -> AppResult<bool> {
        refuse_names_not_utf8(root, batch)?;
        let mut args: Vec<&str> = command.to_vec();
        args.push("--");
        args.extend(batch.iter().map(String::as_str));
        Ok(git_exec(root, &args)?
            .lines()
            .any(|line| line.starts_with("Removing ")))
    };
    let mut removed = false;
    for batch in command_line_batches(paths) {
        match clean(batch) {
            Ok(any) => removed |= any,
            Err(_) => {
                for path in batch {
                    removed |= clean(std::slice::from_ref(path))?;
                }
            }
        }
    }
    Ok(removed)
}

/// Every uncommitted change thrown away, the graph's *Discard all changes*: the files back to
/// `HEAD`, the untracked ones deleted, and the submodules at another commit back at the commit
/// `HEAD` records (`put_back_discarded_submodules`). The repositories nested in untracked
/// folders stay, as `git clean -fd` keeps them, and so does an embedded repository at another
/// commit (`nested::say_embedded_left`): the error says which ([`AppError::PartlyDone`]).
pub fn discard_all(root: &str) -> AppResult<()> {
    let everything = [".".to_string()];
    let (kept, anything_else) = discard_changes_in(root, true, &everything)?;
    let embedded = super::nested::embedded_left(root, &everything);
    say_repositories_left(
        root,
        super::nested::say_embedded_left(
            embedded,
            anything_else,
            super::submodule::put_back_discarded_submodules(root, &everything, usize::MAX),
        ),
        &kept,
        anything_else,
    )
}

/// The changes of the repository at `root` thrown away: with `restore_tracked` every tracked
/// file back to `HEAD` (out of the index before the first commit), and the untracked files
/// under the pathspecs `untracked` deleted (`git clean -fd`, in as few commands as fit), `.`
/// for all of them. The folders the files named by a `:(literal)` pathspec leave empty go too,
/// as `git clean -fd` of the whole tree takes them. Returns the nested repositories the clean
/// kept under `untracked` ([`repositories_left`]), and whether anything else was discarded: a
/// file moved to the bin, one `reset` left changed, which `checkout` then restores (its list of
/// *Unstaged changes after reset*), or one a clean removed.
pub(crate) fn discard_changes_in(
    root: &str,
    restore_tracked: bool,
    untracked: &[String],
) -> AppResult<(Vec<String>, bool)> {
    let has_head = git_exec(root, &["rev-parse", "--verify", "HEAD"]).is_ok();
    // Whether anything goes: to the bin first, then restored or removed by git.
    let mut anything_else = false;
    if crate::trash::discards_go_to_trash() {
        let changed = if !restore_tracked {
            Vec::new()
        } else if has_head {
            changed_files(root, Some("HEAD"), &[".".to_string()])?
        } else {
            index_files(root, &[".".to_string()])?
        };
        anything_else = trash_before_discarding(root, changed, untracked)?;
    }
    // The files the index adds, which `HEAD` lacks: their committed version is none, so they go
    // as a discard of files deletes them (`reset` alone would leave them untracked). A clean of
    // the whole tree takes them anyway.
    let added = if !restore_tracked || untracked.iter().any(|path| path == ".") {
        Vec::new()
    } else if has_head {
        literal_pathspecs(&nul_separated(&git_exec(
            root,
            &[
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--no-renames",
                "--ignore-submodules=all",
                "--diff-filter=A",
                "--ita-visible-in-index",
                "HEAD",
            ],
        )?))
    } else {
        literal_pathspecs(&index_files(root, &[".".to_string()])?)
    };
    // Only what is still a file or a link: with a pathspec `git clean` deletes a folder (`-d` or
    // not), and one now where an added file was holds files the discard never listed, ignored
    // ones too under `-x`. Its untracked files are listed on their own.
    let added: Vec<String> = added
        .into_iter()
        .filter(|pathspec| {
            let path = pathspec.strip_prefix(":(literal)").unwrap_or(pathspec);
            std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|meta| !meta.is_dir())
        })
        .collect();
    refuse_names_not_utf8(root, &added)?;
    if restore_tracked {
        if has_head {
            // `--no-quiet` over a `reset.quiet=true`: its list is what this reads.
            anything_else |= !git_exec(root, &["reset", "--no-quiet", "HEAD"])?
                .trim()
                .is_empty();
            git_exec(root, &["checkout", NO_RECURSE_SUBMODULES, "--", "."])?;
        } else {
            git_exec(root, &["read-tree", "--empty"])?;
        }
    }
    // `-x` for these files alone: one added with `git add -f` may be ignored, which `clean`
    // keeps otherwise. Each pathspec is one file of the index.
    anything_else |= clean_reporting(root, &["clean", "-f", "-x"], &added)?;
    anything_else |= clean_reporting(root, &["clean", "-fd"], untracked)?;
    let gone: Vec<String> = added.into_iter().chain(untracked.iter().cloned()).collect();
    remove_folders_left_empty(root, &gone);
    Ok((repositories_left(root, untracked)?, anything_else))
}

/// The pathspecs that make `git clean -fd` delete the untracked `files` (relative to `root`, as
/// the repository's status lists them) and nothing else: a folder git lists as untracked as a
/// whole (`ls-files --others --directory`) goes as one pathspec, so a `node_modules` of 20 000
/// files is one `git clean` and one item in the bin, not thousands; the others one by one.
/// A folder goes whole only when it holds one of `files`, every untracked file git finds in it
/// now is one of `files` (`git clean -fd` keeps the ignored ones), and no `.git` is inside it:
/// git lists nothing of a `.git`, and `clean` deletes one that is not a valid repository (a
/// half-copied clone). Two `git ls-files` for two files or more.
pub(crate) fn untracked_pathspecs(root: &str, files: &[String]) -> AppResult<Vec<String>> {
    if files.len() < 2 {
        return Ok(literal_pathspecs(files));
    }
    let folders: std::collections::HashSet<String> = nul_separated(&git_exec(
        root,
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--directory",
        ],
    )?)
    .into_iter()
    .filter(|path| path.ends_with('/'))
    .collect();
    // The outermost folder git lists that holds each file, if any.
    let folder_of = |file: &str| -> Option<String> {
        file.match_indices('/')
            .map(|(at, _)| &file[..=at])
            .find(|folder| folders.contains(*folder) && file.len() > folder.len())
            .map(str::to_string)
    };
    let mut candidates: Vec<String> = files
        .iter()
        .filter_map(|file| folder_of(file))
        .filter(|folder| !holds_a_repository(&Path::new(root).join(folder)))
        .collect();
    candidates.sort_unstable();
    candidates.dedup();
    // What git finds untracked in them now: a folder holding anything not among `files` goes file
    // by file instead.
    let listed: std::collections::HashSet<&str> = files.iter().map(String::as_str).collect();
    let mut whole: std::collections::HashSet<String> = candidates.iter().cloned().collect();
    for batch in command_line_batches(&candidates) {
        let mut args = vec!["ls-files", "-z", "--others", "--exclude-standard", "--"];
        let pathspecs = literal_pathspecs(batch);
        args.extend(pathspecs.iter().map(String::as_str));
        for found in nul_separated(&git_exec(root, &args)?) {
            if !listed.contains(found.as_str())
                && let Some(folder) = folder_of(&found)
            {
                whole.remove(&folder);
            }
        }
    }
    let mut pathspecs = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for file in files {
        match folder_of(file).filter(|folder| whole.contains(folder)) {
            Some(folder) => {
                if taken.insert(folder.clone()) {
                    pathspecs.push(format!(":(literal){folder}"));
                }
            }
            None => pathspecs.push(format!(":(literal){file}")),
        }
    }
    Ok(pathspecs)
}

/// Removes the folders above the files `pathspecs` named (`:(literal)` ones) that are empty now,
/// up to `root`: `git clean` of a file leaves its folder. Only empty folders, each the first time.
fn remove_folders_left_empty(root: &str, pathspecs: &[String]) {
    let root = Path::new(root);
    let mut folders = std::collections::BTreeSet::new();
    for path in pathspecs
        .iter()
        .filter_map(|p| p.strip_prefix(":(literal)"))
    {
        let mut folder = Path::new(path.trim_end_matches('/')).parent();
        while let Some(dir) = folder.filter(|dir| !dir.as_os_str().is_empty()) {
            if !folders.insert(dir.to_path_buf()) {
                break;
            }
            folder = dir.parent();
        }
    }
    // The deepest first, each once: a folder empty only once all those under it went is tried
    // after them. One that still holds something stays (`remove_dir` refuses it).
    let mut folders: Vec<_> = folders.into_iter().collect();
    folders.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));
    for dir in folders {
        let _ = std::fs::remove_dir(root.join(dir));
    }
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
    let mut args = vec!["commit", "--cleanup=whitespace", "-m", message];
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
