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

/// Runs `git <command> -- <pathspecs>` once, with the pathspecs on standard input
/// (`--pathspec-from-file=- --pathspec-file-nul`, Git 2.25 and later) when they would not fit on
/// one command line: an exclusion (`:(exclude)…`) applies to every pathspec of its command, so
/// pathspecs with exclusions cannot be split over runs as [`git_exec_paths`] splits paths.
fn git_exec_pathspecs(root: &str, command: &[&str], pathspecs: &[String]) -> AppResult<()> {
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
    let Split {
        tracked, untracked, ..
    } = split_tracked(root, paths, true)?;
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
    let split = split_tracked(root, paths, has_head)?;
    refuse_nested_repositories(root, paths.len(), &split.untracked)?;
    // Without a commit the tracked folders are cleaned too, once out of the index.
    let mut cleaned = split.untracked.clone();
    if !has_head {
        cleaned.extend(split.tracked.iter().cloned());
    }
    let broken = broken_repositories(root, &cleaned)?;
    let folders_changed =
        changed_besides_gitlinks(root, &split.holding_gitlinks, true, &split.gitlink_paths)?;
    let (tracked, untracked) = (&split.tracked, &split.untracked);
    let mut binned = false;
    if crate::trash::discards_go_to_trash() {
        let changed = if has_head {
            changed_files(root, Some("HEAD"), tracked)?
        } else {
            index_files(root, tracked)?
        };
        binned = trash_before_discarding(root, changed, untracked)?;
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
            run_or_one_by_one(root, &restore, tracked)?;
        } else {
            let unstage = ["rm", "--cached", "--force", "--ignore-unmatch", "-r"];
            run_or_one_by_one(root, &unstage, tracked)?;
            clean_reporting(root, &["clean", "-fd"], tracked, &broken)?;
        }
    }
    let removed = clean_reporting(root, &["clean", "-fd"], untracked, &broken)?;
    let kept = repositories_left(root, &cleaned)?;
    let embedded = super::nested::embedded_left(root, paths);
    // What went besides the submodules and embedded repositories given, which `git restore`
    // leaves as they are: a tracked file or folder, one holding a gitlink only when a file of its
    // changed, what went to the bin or a clean removed.
    let discarded_else = split.plain_tracked() > 0 || folders_changed || binned || removed;
    let (put_back, anything_else) =
        super::submodule::put_back_discarded_submodules(root, paths, discarded_else);
    say_repositories_left(
        root,
        super::nested::say_embedded_left(embedded, anything_else, put_back),
        &kept,
        &broken,
        anything_else,
    )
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
    for batch in command_line_batches(&literal_pathspecs(&missing)) {
        let mut args = vec!["ls-files", "-z", "--with-tree=HEAD", "--"];
        args.extend(batch.iter().map(String::as_str));
        tracked_files.extend(nul_separated(&git_exec(root, &args)?));
    }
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
/// is gone (restored), or with `with_head` staged at another commit (taken back). `git status`
/// with the work inside submodules ignored. Read before the discard; one command, only for such
/// folders (none in the common case).
fn changed_besides_gitlinks(
    root: &str,
    folders: &[String],
    with_head: bool,
    gitlinks: &std::collections::BTreeSet<String>,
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
            if gitlinks.contains(entry.get(3..).unwrap_or_default()) {
                // At another commit: put back or kept by `put_back_discarded_submodules`.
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

/// The folders under the untracked `pathspecs` (`:(literal)` ones, `.` for the whole tree) that
/// hold a `.git` git does not take for a repository ([`git_keeps_as_a_repository`]): `git clean
/// -fd` deletes such a folder with its `.git`, all the objects of a broken repository (one with
/// no `HEAD`, a half-copied clone) included. CtrlGit keeps them as it keeps every repository
/// (decided by Matteo on 2026-11-26): the discard leaves them out (`git clean -e`,
/// [`keep_out`]) and names them. As paths from `root` ending in `/`. A walk of the untracked
/// folders, stopping at every `.git`; for `.` one `git ls-files --others --directory` lists
/// them first.
fn broken_repositories(root: &str, pathspecs: &[String]) -> AppResult<Vec<String>> {
    let mut pending: Vec<String> = Vec::new();
    for pathspec in pathspecs {
        let path = pathspec.strip_prefix(":(literal)").unwrap_or(pathspec);
        if path == "." {
            pending.extend(
                nul_separated(&git_exec(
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
                .filter(|path| path.ends_with('/')),
            );
        } else if std::fs::symlink_metadata(Path::new(root).join(path)).is_ok_and(|m| m.is_dir()) {
            pending.push(format!("{}/", path.trim_end_matches('/')));
        }
    }
    pending.sort_unstable();
    pending.dedup();
    let mut broken = Vec::new();
    while let Some(folder) = pending.pop() {
        let dir = Path::new(root).join(&folder);
        if std::fs::symlink_metadata(dir.join(".git")).is_ok() {
            if !git_keeps_as_a_repository(&dir) {
                broken.push(folder);
            }
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            // A link is never followed (`git clean` deletes the link alone); a name that is not
            // UTF-8 can't be handed to git.
            if entry.file_type().is_ok_and(|kind| kind.is_dir())
                && let Some(name) = entry.file_name().to_str()
            {
                pending.push(format!("{folder}{name}/"));
            }
        }
    }
    // Folders given one inside another reach the same repositories twice.
    broken.sort_unstable();
    broken.dedup();
    Ok(broken)
}

/// Whether `git clean -fd` keeps the folder `dir` that holds a `.git` as a repository: git's
/// `is_nonbare_repository_dir` (Git 2.55, `setup.c`). A `.git` file whose `gitdir:` names a git
/// directory, or that can't be read; else a git directory: a `HEAD` that is a `refs/…` link, a
/// `ref: refs/…` or an object id, and `objects` and `refs` in its common directory (its
/// `commondir`, for a worktree's).
fn git_keeps_as_a_repository(dir: &Path) -> bool {
    let dot_git = dir.join(".git");
    let gitdir = match std::fs::symlink_metadata(&dot_git) {
        Err(_) => return false,
        Ok(meta) if meta.is_file() => {
            let Ok(text) = std::fs::read(&dot_git) else {
                return true;
            };
            let text = String::from_utf8_lossy(&text);
            let Some(path) = text.strip_prefix("gitdir: ") else {
                return false;
            };
            dir.join(path.trim_end())
        }
        Ok(_) => dot_git,
    };
    let head = gitdir.join("HEAD");
    let head_valid = match std::fs::symlink_metadata(&head) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::read_link(&head)
            .is_ok_and(|target| target.to_string_lossy().starts_with("refs/")),
        Ok(_) => std::fs::read(&head).is_ok_and(|bytes| {
            let text = String::from_utf8_lossy(&bytes[..bytes.len().min(255)]).into_owned();
            let symbolic = text
                .strip_prefix("ref:")
                .is_some_and(|name| name.trim_start().starts_with("refs/"));
            let hex = text.chars().take_while(char::is_ascii_hexdigit).count();
            symbolic || hex >= 40
        }),
        Err(_) => false,
    };
    if !head_valid {
        return false;
    }
    let common = match std::fs::read_to_string(gitdir.join("commondir")) {
        Ok(text) => gitdir.join(text.trim_end_matches(['\n', '\r'])),
        Err(_) => gitdir,
    };
    common.join("objects").is_dir() && common.join("refs").is_dir()
}

/// `git clean` arguments that keep the `folders` ([`broken_repositories`]) out: an exclude
/// pattern each, anchored at the top (`/tools/broken/`) with git's wildcards escaped. `clean`
/// keeps what is excluded, `-x` or not.
fn keep_out<S: AsRef<str>>(folders: &[S]) -> Vec<String> {
    folders
        .iter()
        .flat_map(|folder| {
            let mut pattern = String::from("/");
            for c in folder.as_ref().trim_end_matches('/').chars() {
                if matches!(c, '\\' | '*' | '?' | '[' | ' ') {
                    pattern.push('\\');
                }
                pattern.push(c);
            }
            pattern.push('/');
            ["-e".to_string(), pattern]
        })
        .collect()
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
/// folder) is said as such: deleting its folder would leave git's record of it behind. So is a
/// `broken` one ([`broken_repositories`]), which the discard kept out of the clean.
fn say_repositories_left(
    root: &str,
    done: AppResult<()>,
    repositories: &[String],
    broken: &[String],
    anything_else: bool,
) -> AppResult<()> {
    if repositories.is_empty() && broken.is_empty() {
        return done;
    }
    let (worktrees, others): (Vec<&String>, Vec<&String>) = repositories
        .iter()
        .filter(|path| !broken.contains(path))
        .partition(|path| is_a_linked_worktree(&Path::new(root).join(path)));
    let broken: Vec<&String> = broken.iter().collect();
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
    if !broken.is_empty() {
        let (holds, it) = if broken.len() == 1 {
            ("it holds a .git", "it")
        } else {
            ("they hold a .git", "them")
        };
        sentences.push(format!(
            "{} stayed: {holds} that git cannot open (a broken or half-copied repository), \
             which git clean would delete with all it holds, and CtrlGit does not delete \
             repositories. Delete {it} from the file manager if you mean to.",
            names(&broken)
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
    let split = split_tracked(root, paths, false)?;
    refuse_nested_repositories(root, paths.len(), &split.untracked)?;
    let broken = broken_repositories(root, &split.untracked)?;
    let folders_changed =
        changed_besides_gitlinks(root, &split.holding_gitlinks, false, &split.gitlink_paths)?;
    let (tracked, untracked) = (&split.tracked, &split.untracked);
    let mut binned = false;
    if crate::trash::discards_go_to_trash() {
        let changed = changed_files(root, None, tracked)?;
        binned = trash_before_discarding(root, changed, untracked)?;
    }
    if !tracked.is_empty() {
        run_or_one_by_one(root, &RESTORE_WORKTREE, tracked)?;
    }
    let removed = clean_reporting(root, &["clean", "-fd"], untracked, &broken)?;
    let kept = repositories_left(root, untracked)?;
    let embedded = super::nested::embedded_left(root, paths);
    // As in `discard_files`: the submodules and embedded repositories given are nothing
    // discarded by themselves, nor is a folder of nothing but a repository kept.
    let discarded_else = split.plain_tracked() > 0 || folders_changed || binned || removed;
    let (put_back, anything_else) =
        super::submodule::put_back_discarded_submodules(root, paths, discarded_else);
    say_repositories_left(
        root,
        super::nested::say_embedded_left(embedded, anything_else, put_back),
        &kept,
        &broken,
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
    let whole_tree = [".".to_string()];
    let cleans = unstaged.iter().any(|f| f.status == "?");
    let mut binned = false;
    if crate::trash::discards_go_to_trash() {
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
        let untracked: &[String] = if cleans { &whole_tree } else { &[] };
        binned = trash_before_discarding(root, changed, untracked)?;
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
    let mut kept = Vec::new();
    let mut removed = false;
    // Read once the files added with `-N` left the index, before the clean.
    let broken = if cleans {
        broken_repositories(root, &whole_tree)?
    } else {
        Vec::new()
    };
    if cleans {
        removed = clean_reporting(root, &["clean", "-fd"], &whole_tree, &broken)?;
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
                && !is_a_repository(&Path::new(root).join(&f.path))
        });
    let (put_back, anything_else) =
        super::submodule::put_back_discarded_submodules(root, &tracked, discarded_else);
    say_repositories_left(
        root,
        super::nested::say_embedded_left(embedded, anything_else, put_back),
        &kept,
        &broken,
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
                // Its files one by one, without the nested repositories (listed as `sub/`), the
                // ignored files and those of a broken repository the clean keeps out (git lists
                // them as any file: [`broken_repositories`], a walk of this folder only).
                let inside = format!(":(literal){path}");
                let broken = broken_repositories(root, std::slice::from_ref(&inside))?;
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
                    .filter(|path| {
                        !path.ends_with('/')
                            && !broken
                                .iter()
                                .any(|folder| path.starts_with(folder.as_str()))
                    }),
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
/// tree stay as they were (any the bin took are there). Nothing of a broken repository the
/// clean keeps out ([`broken_repositories`]) goes ([`untracked_files`]). Returns whether there
/// was anything to move.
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

/// Whether `git clean` of `pathspec` reaches the `folder` (one of [`broken_repositories`], found
/// under the pathspecs it is given): the whole tree, the folder itself, or one above it.
fn pathspec_reaches(pathspec: &str, folder: &str) -> bool {
    let path = pathspec
        .strip_prefix(":(literal)")
        .unwrap_or(pathspec)
        .trim_end_matches('/');
    let folder = folder.trim_end_matches('/');
    path == "."
        || path.is_empty()
        || folder == path
        || folder
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// `paths` in runs for `git clean`, each with the excludes ([`keep_out`]) of the `broken` folders
/// its paths reach and no other: excludes and paths both count toward the command line
/// ([`command_line_batches`]), so hundreds of broken repositories never push a run past what
/// Windows takes. One path whose own excludes are over the budget still goes alone.
fn clean_batches<'a>(paths: &'a [String], broken: &[String]) -> Vec<(&'a [String], Vec<String>)> {
    let budget = command_line_budget();
    // `-e`, the pattern's `/`s and escapes, quotes and separators.
    let exclude_cost = |folder: &str| folder.len() + 12;
    let mut batches = Vec::new();
    let (mut start, mut length) = (0, 0);
    let mut reached: Vec<&str> = Vec::new();
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for (idx, path) in paths.iter().enumerate() {
        let its: Vec<&str> = broken
            .iter()
            .map(String::as_str)
            .filter(|folder| pathspec_reaches(path, folder))
            .collect();
        let new_cost: usize = its
            .iter()
            .filter(|folder| !seen.contains(*folder))
            .map(|folder| exclude_cost(folder))
            .sum();
        let cost = path.len() + 16 + new_cost;
        if idx > start && length + cost > budget {
            batches.push((&paths[start..idx], keep_out(&reached)));
            (start, length) = (idx, 0);
            reached.clear();
            seen.clear();
            length += path.len() + 16 + its.iter().map(|f| exclude_cost(f)).sum::<usize>();
        } else {
            length += cost;
        }
        for folder in its {
            if seen.insert(folder) {
                reached.push(folder);
            }
        }
    }
    if start < paths.len() {
        batches.push((&paths[start..], keep_out(&reached)));
    }
    batches
}

/// A `git clean` (`command`) of `paths` run as [`run_or_one_by_one`] runs it; returns whether it
/// removed anything, from its `Removing …` lines (git's messages are in English here: the
/// environment sets `LC_MESSAGES=C`). A clean of no paths runs nothing. The `broken`
/// repositories ([`broken_repositories`]) are kept out ([`keep_out`]), each by the commands
/// whose paths reach it ([`clean_batches`]).
fn clean_reporting(
    root: &str,
    command: &[&str],
    paths: &[String],
    broken: &[String],
) -> AppResult<bool> {
    let clean = |batch: &[String], excludes: &[String]| -> AppResult<bool> {
        refuse_names_not_utf8(root, batch)?;
        let mut args: Vec<&str> = command.to_vec();
        args.extend(excludes.iter().map(String::as_str));
        args.push("--");
        args.extend(batch.iter().map(String::as_str));
        Ok(git_exec(root, &args)?
            .lines()
            .any(|line| line.starts_with("Removing ")))
    };
    let mut removed = false;
    for (batch, excludes) in clean_batches(paths, broken) {
        match clean(batch, &excludes) {
            Ok(any) => removed |= any,
            Err(_) => {
                for path in batch {
                    for (one, excludes) in clean_batches(std::slice::from_ref(path), broken) {
                        removed |= clean(one, &excludes)?;
                    }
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
    let discarded = discard_changes_in(root, true, &everything)?;
    let embedded = super::nested::embedded_left(root, &everything);
    let (put_back, anything_else) =
        super::submodule::put_back_discarded_submodules(root, &everything, discarded.anything_else);
    say_repositories_left(
        root,
        super::nested::say_embedded_left(embedded, anything_else, put_back),
        &discarded.kept,
        &discarded.broken,
        anything_else,
    )
}

/// What [`discard_changes_in`] did.
pub(crate) struct DiscardedIn {
    /// The nested repositories the clean kept ([`repositories_left`]).
    pub kept: Vec<String>,
    /// The folders holding a `.git` git does not take for a repository, kept out of the clean
    /// ([`broken_repositories`]).
    pub broken: Vec<String>,
    /// Whether anything else was discarded.
    pub anything_else: bool,
}

/// The changes of the repository at `root` thrown away: with `restore_tracked` every tracked
/// file back to `HEAD` (out of the index before the first commit), and the untracked files
/// under the pathspecs `untracked` deleted (`git clean -fd`, in as few commands as fit), `.`
/// for all of them. The folders the files named by a `:(literal)` pathspec leave empty go too,
/// as `git clean -fd` of the whole tree takes them. Returns the nested repositories the clean
/// kept under `untracked` ([`repositories_left`]) and those it was kept from deleting
/// ([`broken_repositories`]), and whether anything else was discarded: a file moved to the bin,
/// one `reset` left changed, which `checkout` then restores (its list of *Unstaged changes after
/// reset*, but a gitlink, which neither moves), a gitlink whose staged commit `reset` took back,
/// or one a clean removed.
pub(crate) fn discard_changes_in(
    root: &str,
    restore_tracked: bool,
    untracked: &[String],
) -> AppResult<DiscardedIn> {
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
            let gitlinks = staged_gitlinks(root);
            // `--no-quiet` over a `reset.quiet=true`: its list is what this reads. A gitlink in
            // it (a submodule or an embedded repository at another commit) is left by the
            // `checkout`: not something discarded, unless `reset` took back its staged commit.
            let unstaged = git_exec(
                root,
                &["-c", "core.quotePath=false", "reset", "--no-quiet", "HEAD"],
            )?;
            anything_else |= match &gitlinks {
                Some(gitlinks) => {
                    gitlinks.staged
                        || unstaged
                            .lines()
                            .filter_map(|line| line.split_once('\t'))
                            // A gitlink whose folder is gone is restored by the checkout.
                            .any(|(status, path)| status == "D" || !gitlinks.paths.contains(path))
                }
                None => !unstaged.trim().is_empty(),
            };
            git_exec(root, &["checkout", NO_RECURSE_SUBMODULES, "--", "."])?;
        } else {
            git_exec(root, &["read-tree", "--empty"])?;
        }
    }
    // Read now the index no longer holds what it added: a folder of a broken repository whose
    // files were staged (`git add -A` takes them, not its `.git`) is untracked only from here.
    let broken = broken_repositories(root, untracked)?;
    // `-x` for these files alone: one added with `git add -f` may be ignored, which `clean`
    // keeps otherwise. Each pathspec is one file of the index.
    anything_else |= clean_reporting(root, &["clean", "-f", "-x"], &added, &broken)?;
    anything_else |= clean_reporting(root, &["clean", "-fd"], untracked, &broken)?;
    let gone: Vec<String> = added.into_iter().chain(untracked.iter().cloned()).collect();
    remove_folders_left_empty(root, &gone);
    Ok(DiscardedIn {
        kept: repositories_left(root, untracked)?,
        broken,
        anything_else,
    })
}

/// The gitlinks of the index before a `git reset HEAD` ([`discard_changes_in`]).
struct StagedGitlinks {
    /// Their paths.
    paths: std::collections::HashSet<String>,
    /// Whether one of them records another commit than `HEAD` does at its path (or `HEAD` has
    /// none there): the reset takes that staged change back.
    staged: bool,
}

/// [`StagedGitlinks`], read in process (the index, and `HEAD`'s tree at those paths): no git
/// process. `None` when in-process reads are off or fail: every line of the reset then counts,
/// as before. A gitlink of `HEAD` taken out of the index (`git rm --cached`) is not seen.
fn staged_gitlinks(root: &str) -> Option<StagedGitlinks> {
    if !crate::git::inproc::enabled() {
        return None;
    }
    let index = crate::git::inproc_state::index_gitlinks_with_ids(root).ok()?;
    if index.is_empty() {
        return Some(StagedGitlinks {
            paths: Default::default(),
            staged: false,
        });
    }
    let paths: Vec<&str> = index.iter().map(|(path, _)| path.as_str()).collect();
    let in_head = crate::git::inproc_state::gitlinks(root, &paths).ok()?;
    let staged = index.iter().any(|(path, id)| in_head.get(path) != Some(id));
    Some(StagedGitlinks {
        paths: index.into_iter().map(|(path, _)| path).collect(),
        staged,
    })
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
