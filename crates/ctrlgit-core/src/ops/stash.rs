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
    git_exec(root, &["stash", "apply", ref_name])?;
    Ok(())
}

pub fn stash_pop(root: &str, ref_name: &str) -> AppResult<()> {
    not_an_option(ref_name, "stash")?;
    git_exec(root, &["stash", "pop", ref_name])?;
    Ok(())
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
