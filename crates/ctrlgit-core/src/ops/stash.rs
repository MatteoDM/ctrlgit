//! The stash.

use super::*;

pub fn stash_push(
    root: &str,
    paths: Option<&[String]>,
    staged: bool,
    message: Option<&str>,
) -> AppResult<()> {
    stash_push_with_options(root, paths, staged, !staged, message)
}

pub fn stash_push_with_options(
    root: &str,
    paths: Option<&[String]>,
    staged: bool,
    include_untracked: bool,
    message: Option<&str>,
) -> AppResult<()> {
    let unresolved = get_unresolved_conflict_paths(root)?;
    if !unresolved.is_empty() {
        return Err(AppError::GitError(format!(
            "Cannot stash while {} file(s) have unresolved conflicts. Resolve or abort the current operation first.",
            unresolved.len()
        )));
    }

    let has_paths = paths.is_some_and(|p| !p.is_empty());
    let mut args = vec!["stash", "push"];
    if staged && !has_paths {
        args.push("--staged");
    } else if include_untracked {
        args.push("--include-untracked");
    }

    if let Some(msg) = message {
        args.push("-m");
        args.push(msg);
    }

    // `:(literal)`: `a[1].txt` names that file, not `a1.txt` too.
    let literal = paths.map(literal_pathspecs).unwrap_or_default();
    if !literal.is_empty() {
        args.push("--");
        args.extend(literal.iter().map(String::as_str));
    }

    let previous_stash = latest_stash(root)?;
    if let Err(error) = git_exec(root, &args) {
        // Saved, then the files could not be cleaned (one in use by another program): said, so
        // that trying again does not stash the changes twice.
        if latest_stash(root).is_ok_and(|now| now.trim() != previous_stash.trim()) {
            return Err(stash_saved_but_not_cleaned(&git_message(&error)));
        }
        return Err(needs_newer_git(
            root,
            error,
            "staged",
            "2.35",
            "Stashing only the staged changes",
        ));
    }
    let current_stash = latest_stash(root)?;
    if current_stash.trim() == previous_stash.trim() {
        return Err(AppError::GitError(
            "Git reported success but did not create a stash; there may be no stashable changes."
                .to_string(),
        ));
    }
    Ok(())
}

pub fn stash_apply(root: &str, ref_name: &str) -> AppResult<()> {
    not_an_option(ref_name, "stash")?;
    applying_stash(root, ref_name, || {
        git_exec(root, &["stash", "apply", ref_name])
    })
}

pub fn stash_pop(root: &str, ref_name: &str) -> AppResult<()> {
    not_an_option(ref_name, "stash")?;
    applying_stash(root, ref_name, || {
        git_exec(root, &["stash", "pop", ref_name])
    })
}

/// The file in the git dir that remembers a stash CtrlGit applied whose files git left in
/// conflict ([`StashApplied`]), for [`undo_stash_apply`].
const STASH_APPLIED_FILE: &str = "ctrlgit-stash-applied";

/// Beyond this many files, a stash's are not checked before each apply (one `git status` of a
/// few batches of paths, never hundreds) and its undo is not offered.
const MAX_UNDOABLE_PATHS: usize = 2000;

/// A stash CtrlGit applied (Apply, Pop, the changes put back after a checkout) that git left in
/// conflict. git has nothing to abort then (no operation is in progress, and the stash stays in
/// the list), so CtrlGit keeps what is needed to undo it: the stash, `HEAD` when it was applied,
/// the files it brings, and what git put in conflict. Remembered only when none of the stash's
/// files differed from `HEAD` before (changed, staged, or there untracked): putting them back
/// as in `HEAD` is then putting them back as they were.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StashApplied {
    /// The stash's commit.
    pub stash: String,
    /// Its subject: `On main: wip`.
    pub subject: String,
    /// `HEAD` when it was applied.
    pub head: String,
    /// The files git left in conflict then, each with the blob of its stash side (stage 3,
    /// empty when the stash deleted it): conflicts that are not exactly these are not that
    /// apply's.
    pub conflicted: Vec<(String, String)>,
    /// Every file the stash brings (its changes, its staged changes, its untracked files).
    pub paths: Vec<String>,
}

fn stash_applied_path(root: &str) -> Option<std::path::PathBuf> {
    crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .map(|dirs| dirs.git_dir.join(STASH_APPLIED_FILE))
}

/// The files `stash` (a stash's commit with its `parents` count) brings: its changes, its
/// staged changes and its untracked files. Reads of git's objects only.
fn stash_paths(root: &str, stash: &str, parents: usize) -> AppResult<Vec<String>> {
    let mut paths: Vec<String> = Vec::new();
    let mut list = |args: &[&str]| -> AppResult<()> {
        for path in git_exec(root, args)?
            .split('\0')
            .filter(|path| !path.is_empty())
        {
            if !paths.iter().any(|known| known == path) {
                paths.push(path.to_string());
            }
        }
        Ok(())
    };
    let (base, index, untracked) = (
        format!("{stash}^1"),
        format!("{stash}^2"),
        format!("{stash}^3"),
    );
    list(&[
        "diff-tree",
        "-r",
        "--name-only",
        "-z",
        "--no-renames",
        &base,
        stash,
    ])?;
    if parents >= 2 {
        list(&[
            "diff-tree",
            "-r",
            "--name-only",
            "-z",
            "--no-renames",
            &base,
            &index,
        ])?;
    }
    if parents >= 3 {
        list(&["ls-tree", "-r", "--name-only", "-z", &untracked])?;
    }
    Ok(paths)
}

/// The files in conflict with the blob of their stage 3 (empty when there is none):
/// `git ls-files --unmerged`.
fn unmerged_theirs(root: &str) -> AppResult<Vec<(String, String)>> {
    let out = git_exec(root, &["ls-files", "--unmerged", "-z"])?;
    let mut files: Vec<(String, String)> = Vec::new();
    for entry in out.split('\0').filter(|entry| !entry.is_empty()) {
        // "<mode> <blob> <stage>\t<path>"
        let Some((info, path)) = entry.split_once('\t') else {
            continue;
        };
        let mut info = info.split_whitespace();
        let (_, blob, stage) = (info.next(), info.next(), info.next());
        let at = match files.iter().position(|(known, _)| known == path) {
            Some(at) => at,
            None => {
                files.push((path.to_string(), String::new()));
                files.len() - 1
            }
        };
        if stage == Some("3") {
            files[at].1 = blob.unwrap_or_default().to_string();
        }
    }
    Ok(files)
}

/// Which of `paths` (files `HEAD` doesn't have) hold exactly what `stash` has for them, in its
/// changes or its untracked files: `git ls-tree` of both and one `git hash-object` of the files.
fn stash_files_matching(root: &str, stash: &str, paths: &[String]) -> AppResult<Vec<String>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let pathspecs = literal_pathspecs(paths);
    let mut blobs: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for tree in [format!("{stash}^3"), stash.to_string()] {
        if git_exec(
            root,
            &["rev-parse", "--verify", "-q", &format!("{tree}^{{tree}}")],
        )
        .is_err()
        {
            continue;
        }
        for batch in command_line_batches(&pathspecs) {
            let mut args = vec!["ls-tree", "-r", "-z", tree.as_str(), "--"];
            args.extend(batch.iter().map(String::as_str));
            for entry in git_exec(root, &args)?.split('\0').filter(|e| !e.is_empty()) {
                // "<mode> blob <oid>\t<path>"
                if let Some((info, path)) = entry.split_once('\t')
                    && let Some(oid) = info.split_whitespace().nth(2)
                {
                    blobs.insert(path.to_string(), oid.to_string());
                }
            }
        }
    }
    // Files only, never a link (hashed, it would be its target's content).
    let present: Vec<String> = paths
        .iter()
        .filter(|path| {
            std::fs::symlink_metadata(Path::new(root).join(path.as_str()))
                .is_ok_and(|meta| meta.is_file())
        })
        .cloned()
        .collect();
    let mut hashes: Vec<String> = Vec::new();
    // As arguments: `--stdin-paths` would unquote a name starting with `"`.
    for batch in command_line_batches(&present) {
        let mut args = vec!["hash-object", "--"];
        args.extend(batch.iter().map(String::as_str));
        hashes.extend(git_exec(root, &args)?.lines().map(str::to_string));
    }
    if hashes.len() != present.len() {
        return Ok(Vec::new());
    }
    Ok(present
        .iter()
        .zip(hashes.iter())
        .filter(|(path, hash)| {
            blobs
                .get(path.as_str())
                .is_some_and(|blob| blob == hash.trim())
        })
        .map(|(path, _)| path.clone())
        .collect())
}

/// Whether `HEAD` renamed one of `paths`, or the folder of one, since the commit `stash` was
/// made on (`git diff -M` of the two trees): git then applied the stash's change to the new
/// name, which putting the stash's files back would leave. `true` when it can't be read.
fn renamed_since(root: &str, stash: &str, paths: &[String]) -> bool {
    let Ok(out) = git_exec(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "-z",
            "--name-status",
            "-M",
            "--diff-filter=R",
            &format!("{stash}^1"),
            "HEAD",
            "--",
        ],
    ) else {
        return true;
    };
    let folder = |path: &str| path.rsplit_once('/').map(|(folder, _)| folder.to_string());
    let folders: std::collections::HashSet<String> =
        paths.iter().filter_map(|path| folder(path)).collect();
    let mut fields = out.split('\0').filter(|field| !field.is_empty());
    // "R<score>", then the old name and the new one.
    while let (Some(_), Some(from), Some(_)) = (fields.next(), fields.next(), fields.next()) {
        if paths.iter().any(|path| path == from)
            || folder(from).is_some_and(|parent| folders.contains(&parent))
        {
            return true;
        }
    }
    false
}

/// Runs `apply` (a `git stash apply` or `pop` of `stash`) and, when git leaves files in conflict,
/// remembers what [`undo_stash_apply`] needs. A record of an earlier apply goes either way.
pub(super) fn applying_stash(
    root: &str,
    stash: &str,
    apply: impl FnOnce() -> AppResult<String>,
) -> AppResult<()> {
    forget_stash_apply(root);
    // Before git runs: HEAD, the stash and its files, and whether one of them already differs
    // from HEAD (git status of those files only). Nothing is remembered when one can't be read,
    // or when one differs: undoing could not put it back as it was.
    let before = (|| {
        let head = git_exec(root, &["rev-parse", "--verify", "-q", "HEAD"]).ok()?;
        let line = git_exec(root, &["log", "-1", "--format=%H%x00%P%x00%s", stash, "--"]).ok()?;
        let mut fields = line.trim_end_matches(['\r', '\n']).split('\0');
        let (id, parents, subject) = (fields.next()?, fields.next()?, fields.next()?);
        let paths = stash_paths(root, id, parents.split_whitespace().count()).ok()?;
        // A stash of a whole build folder (`git stash -a`) is not checked file by file before
        // each apply: its undo is not offered.
        if paths.is_empty() || paths.len() > MAX_UNDOABLE_PATHS {
            return None;
        }
        let pathspecs = literal_pathspecs(&paths);
        for batch in command_line_batches(&pathspecs) {
            let mut args = vec![
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--ignored=matching",
                "--ignore-submodules=all",
                "--",
            ];
            args.extend(batch.iter().map(String::as_str));
            if !git_exec(root, &args).ok()?.is_empty() {
                return None;
            }
        }
        Some((
            head.trim().to_string(),
            id.to_string(),
            subject.to_string(),
            paths,
        ))
    })();
    let result = apply();
    // A conflict on a file the stash doesn't name (git followed a rename to it): putting the
    // stash's files back would leave that one as git left it.
    if result.is_err()
        && let Some((head, id, subject, paths)) = before
        && let Ok(conflicted) = unmerged_theirs(root)
        && !conflicted.is_empty()
        && conflicted.iter().all(|(path, _)| paths.contains(path))
        && !renamed_since(root, &id, &paths)
        && let Some(file) = stash_applied_path(root)
    {
        let count = conflicted.len().to_string();
        let record = [id, head, subject, count]
            .into_iter()
            .chain(conflicted.into_iter().flat_map(|(path, blob)| [path, blob]))
            .chain(paths)
            .collect::<Vec<_>>()
            .join("\0");
        if let Err(e) = std::fs::write(&file, record) {
            log::debug!("could not remember the stash applied: {e}");
        }
    }
    result.map(|_| ())
}

/// The stash CtrlGit applied here that git left in conflict, if one is remembered and the
/// files in conflict now, `conflicted`, were all its conflicts. Read with the state only while
/// files are in conflict and no operation is in progress: one small file, no git. That they
/// are still its conflicts (not ones made since on the same files) is checked by
/// [`undo_stash_apply`].
pub fn stash_applied_with(root: &str, conflicted: &[String]) -> Option<StashApplied> {
    if conflicted.is_empty() {
        return None;
    }
    let text = std::fs::read_to_string(stash_applied_path(root)?).ok()?;
    let mut fields = text.split('\0');
    let stash = fields.next()?.to_string();
    let head = fields.next()?.to_string();
    let subject = fields.next()?.to_string();
    let count: usize = fields.next()?.parse().ok()?;
    let mut then = Vec::with_capacity(count);
    for _ in 0..count {
        then.push((fields.next()?.to_string(), fields.next()?.to_string()));
    }
    let record = StashApplied {
        stash,
        head,
        subject,
        conflicted: then,
        paths: fields
            .filter(|path| !path.is_empty())
            .map(str::to_string)
            .collect(),
    };
    conflicted
        .iter()
        .all(|path| record.conflicted.iter().any(|(known, _)| known == path))
        .then_some(record)
}

/// Forgets the stash applied ([`applying_stash`]): its conflicts are resolved, or undone.
pub fn forget_stash_apply(root: &str) {
    if let Some(file) = stash_applied_path(root)
        && file.exists()
    {
        let _ = std::fs::remove_file(file);
    }
}

/// Takes back a stash CtrlGit applied that git left in conflict ([`StashApplied`]): its files
/// go back as in `HEAD`, as they were before (index and working tree; the ones `HEAD` doesn't
/// have removed), and every other change stays. The stash stays in the list, so nothing of it
/// is lost. Refused when `HEAD` moved since, when a file is in conflict that was not, or not
/// so, after that apply (a conflict made since on the same file), or when the stash is no
/// longer in the list.
pub fn undo_stash_apply(root: &str) -> AppResult<StashApplyUndone> {
    let conflicted = unmerged_theirs(root)?;
    let paths: Vec<String> = conflicted.iter().map(|(path, _)| path.clone()).collect();
    let record = stash_applied_with(root, &paths).ok_or_else(|| {
        AppError::Refused(
            "Nothing to undo: no stash applied here by CtrlGit has its files in conflict."
                .to_string(),
        )
    })?;
    let head = git_exec(root, &["rev-parse", "--verify", "-q", "HEAD"])?;
    if head.trim() != record.head {
        return Err(AppError::Refused(
            "HEAD moved since the stash was applied: undoing it now would take back other changes. Resolve the conflicts instead.".to_string(),
        ));
    }
    if conflicted
        .iter()
        .any(|file| !record.conflicted.contains(file))
    {
        forget_stash_apply(root);
        return Err(AppError::Refused(format!(
            "These conflicts are no longer those the stash '{}' left: undoing it would take back other changes. Resolve them instead.",
            record.subject
        )));
    }
    let listed = git_exec(root, &["stash", "list", "--format=%H"])?;
    if !listed.lines().any(|line| line.trim() == record.stash) {
        return Err(AppError::Refused(format!(
            "The stash '{}' is no longer in the stash list: undoing its apply would lose its changes. Resolve the conflicts instead.",
            record.subject
        )));
    }
    // Everything read before anything changes: a read that fails leaves the conflicts as they
    // are, to undo again or resolve.
    let pathspecs = literal_pathspecs(&record.paths);
    let mut in_head = Vec::new();
    for batch in command_line_batches(&pathspecs) {
        let mut args = vec!["ls-tree", "-r", "--name-only", "-z", "HEAD", "--"];
        args.extend(batch.iter().map(String::as_str));
        let out = git_exec(root, &args)?;
        in_head.extend(
            out.split('\0')
                .filter(|path| !path.is_empty())
                .map(str::to_string),
        );
    }
    let added: Vec<String> = record
        .paths
        .iter()
        .filter(|path| !in_head.contains(path))
        .cloned()
        .collect();
    // A file HEAD doesn't have goes only when it is the stash's, byte for byte: one written
    // since, or one of the user's git kept (`already exists, no checkout`), stays.
    let theirs = stash_files_matching(root, &record.stash, &added)?;
    let kept: Vec<String> = added
        .iter()
        .filter(|path| {
            !theirs.contains(path)
                && std::fs::symlink_metadata(Path::new(root).join(path.as_str())).is_ok()
        })
        .cloned()
        .collect();
    git_exec_paths(root, &["reset", "-q", "HEAD"], &pathspecs)?;
    if !in_head.is_empty() {
        git_exec_paths(root, &["checkout", "HEAD"], &literal_pathspecs(&in_head))?;
    }
    if !theirs.is_empty() {
        // `-x`: one ignored since goes too.
        git_exec_paths(
            root,
            &["clean", "-f", "-x", "-q"],
            &literal_pathspecs(&theirs),
        )?;
    }
    forget_stash_apply(root);
    Ok(StashApplyUndone {
        subject: record.subject,
        kept,
    })
}

/// What [`undo_stash_apply`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashApplyUndone {
    /// The stash's subject: `On main: wip`.
    pub subject: String,
    /// Files the stash added that were left, as they are no longer exactly the stash's (changed
    /// since, a link, line endings converted otherwise): untracked now.
    pub kept: Vec<String>,
}

/// Brings one file of a stash back into the working tree, as `git stash apply` does for every
/// file, and leaves the stash as it is (GitKraken's "Apply stash for this file"). `stash` is the
/// stash's commit; `untracked` says the file is one of its untracked files (`git stash -u`, in
/// its third parent). A file the stash added is added to the index again, as `git stash apply`
/// does. When the change does not apply to the file as it is now, git merges it in three ways
/// (`git apply --3way`) and may leave the file in conflict. Returns whether it did.
pub fn stash_apply_file(
    root: &str,
    stash: &str,
    file: &FileChange,
    untracked: bool,
) -> AppResult<bool> {
    not_an_option(stash, "stash")?;
    // Plumbing: the patch git apply reads, whatever the user's diff settings (prefixes, external
    // diffs). A rename is its old path's deletion and its new path's creation.
    let (from, to) = (format!("{stash}^1"), format!("{stash}^3"));
    let mut args = vec![
        "diff-tree",
        "-p",
        "--binary",
        "--full-index",
        "--no-commit-id",
        "--no-renames",
    ];
    if untracked {
        args.extend(["--root", to.as_str()]);
    } else {
        args.extend([from.as_str(), stash]);
    }
    let pathspecs: Vec<String> = std::iter::once(file.path.as_str())
        .chain(file.old_path.as_deref())
        .map(|path| format!(":(literal){path}"))
        .collect();
    args.push("--");
    args.extend(pathspecs.iter().map(String::as_str));
    let patch = git_exec_bytes(root, &args)?;
    if patch.is_empty() {
        return Err(AppError::GitError(format!(
            "'{}' has no changes in this stash",
            file.path
        )));
    }

    let added = !untracked && file.status.starts_with('A');
    let apply: &[&str] = if added {
        &["apply", "--index", "-"]
    } else {
        &["apply", "-"]
    };
    let Err(error) = git_exec_stdin_raw(root, apply, &patch) else {
        return Ok(false);
    };
    // A new file has nothing to merge with: it already exists, or the index differs.
    if added || untracked {
        return Err(error);
    }
    match git_exec_stdin_raw(root, &["apply", "--3way", "-"], &patch) {
        Ok(_) => Ok(false),
        Err(merge_error) => {
            let unmerged = git_exec(root, &["ls-files", "--unmerged", "--", &pathspecs[0]])?;
            if unmerged.trim().is_empty() {
                Err(AppError::GitError(format!(
                    "The stashed changes of '{}' do not apply to the file as it is now. {merge_error}",
                    file.path
                )))
            } else {
                Ok(true)
            }
        }
    }
}

/// The newest stash's commit, empty when there is none: `git stash list -1 --format=%H`.
fn latest_stash(root: &str) -> AppResult<String> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::reference_target(root, "refs/stash") {
            Ok(id) => return Ok(id.unwrap_or_default()),
            Err(e) => log::debug!("in-process stash lookup fell back to git: {e}"),
        }
    }
    git_exec(root, &["stash", "list", "-1", "--format=%H"])
}

pub fn stash_drop(root: &str, ref_name: &str) -> AppResult<()> {
    not_an_option(ref_name, "stash")?;
    git_exec(root, &["stash", "drop", ref_name])?;
    Ok(())
}

/// Puts a stash commit back at the top of the stash list (`git stash store`), as
/// `git stash drop` left it: a dropped stash found again. git refuses a commit that is not a
/// stash.
pub fn stash_store(root: &str, commit: &str, message: &str) -> AppResult<()> {
    not_an_option(commit, "commit")?;
    git_exec(root, &["stash", "store", "-m", message, commit])?;
    Ok(())
}

pub fn stash_branch(root: &str, branch_name: &str, ref_name: &str) -> AppResult<()> {
    not_an_option(branch_name, "branch name")?;
    not_an_option(ref_name, "stash")?;
    git_exec(root, &["stash", "branch", branch_name, ref_name])?;
    Ok(())
}

pub fn stash_clear(root: &str) -> AppResult<()> {
    git_exec(root, &["stash", "clear"])?;
    Ok(())
}
