//! Linked worktrees.

use super::*;

/// Adds a linked worktree at `path` checked out at `reference` (a branch, a remote branch, a tag
/// or a commit; empty for `HEAD`), as `git worktree add` does: with `new_branch`, a new branch
/// starts there (`-b`, tracking `reference` when it is a remote branch, per
/// `branch.autoSetupMerge`); without, a local branch is checked out as itself and anything else
/// is detached. Missing parent folders are created by git.
pub fn worktree_add(
    root: &str,
    path: &str,
    reference: &str,
    new_branch: Option<&str>,
) -> AppResult<()> {
    not_an_option(reference, "reference")?;
    if let Some(value) = new_branch {
        not_an_option(value, "branch name")?;
    }
    let path = path.trim();
    if path.is_empty() {
        return Err(AppError::GitError(
            "Name the folder of the new worktree".to_string(),
        ));
    }
    let reference = Some(reference.trim())
        .filter(|r| !r.is_empty())
        .unwrap_or("HEAD");
    let new_branch = new_branch.map(str::trim).filter(|b| !b.is_empty());
    // Without a new branch, git checks out a local branch `b` before a tag `b`, and
    // `refs/heads/b` would detach it: a local branch's name stays as it is. A new branch starts
    // where git reads the name (`-b new b` is refused, "ambiguous object name", with a tag `b`
    // too), so the branch is named as the menus mean it; so is a tag beside `refs/<name>`.
    let named;
    let reference = if new_branch.is_none()
        && super::branch::reference_exists(root, &format!("refs/heads/{reference}"))
    {
        reference
    } else {
        named = named_revision(root, reference);
        named.as_str()
    };
    let mut args = vec!["worktree", "add"];
    if let Some(branch) = new_branch {
        args.extend(["-b", branch]);
    }
    args.extend([path, reference]);
    git_exec(root, &args)?;
    Ok(())
}

/// Gives a new worktree the untracked files of the main one it needs to run
/// (`ctrlgit.worktrees.copyFiles` / `linkFolders`): copies each of `copy` (a file or a folder,
/// relative to the main worktree, such as `.env`) and links each of `link` (a folder such as
/// `node_modules`, shared rather than copied). What is missing in the main worktree or already
/// in the new one is left alone. Returns what was done, or what could not be.
pub fn worktree_bring_files(
    main_root: &str,
    worktree: &str,
    copy: &[String],
    link: &[String],
) -> Result<String, String> {
    // A link is copied as a link, as `cp -R` does: following one to a folder above would copy
    // the folder into itself until the system stops at 40 links.
    fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
        let meta = std::fs::symlink_metadata(from)?;
        if meta.file_type().is_symlink() {
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            return copy_link(from, to);
        }
        if meta.is_dir() {
            std::fs::create_dir_all(to)?;
            for entry in std::fs::read_dir(from)? {
                let entry = entry?;
                copy_all(&entry.path(), &to.join(entry.file_name()))?;
            }
            Ok(())
        } else {
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(from, to).map(|_| ())
        }
    }
    fn copy_link(from: &Path, to: &Path) -> std::io::Result<()> {
        copy_link_with(from, to, make_link)
    }
    #[cfg(unix)]
    fn link_folder(from: &Path, to: &Path) -> std::io::Result<()> {
        std::os::unix::fs::symlink(from, to)
    }
    #[cfg(windows)]
    fn link_folder(from: &Path, to: &Path) -> std::io::Result<()> {
        // Needs Developer Mode or the right to create symbolic links.
        std::os::windows::fs::symlink_dir(from, to)
    }
    #[cfg(not(any(unix, windows)))]
    fn link_folder(_: &Path, _: &Path) -> std::io::Result<()> {
        Err(std::io::Error::other("links are not supported here"))
    }

    let (main, new) = (Path::new(main_root), Path::new(worktree));
    let entries = |list: &[String]| -> Vec<String> {
        list.iter()
            .map(|e| e.trim().trim_matches('/').to_string())
            .filter(|e| !e.is_empty())
            .collect()
    };
    let (mut copied, mut linked, mut problems) = (Vec::new(), Vec::new(), Vec::new());
    for (entries, linking) in [(entries(copy), false), (entries(link), true)] {
        for entry in entries {
            let (from, to) = (main.join(&entry), new.join(&entry));
            if !from.exists() || to.symlink_metadata().is_ok() {
                continue;
            }
            if let Some(parent) = to.parent()
                && let Err(e) = std::fs::create_dir_all(parent)
            {
                problems.push(format!("{entry}: {e}"));
                continue;
            }
            let done = if linking {
                link_folder(&from, &to)
            } else {
                copy_all(&from, &to)
            };
            match done {
                Ok(()) if linking => linked.push(entry),
                Ok(()) => copied.push(entry),
                Err(e) => problems.push(format!("{entry}: {e}")),
            }
        }
    }
    let mut said = Vec::new();
    if !copied.is_empty() {
        said.push(format!("copied {}", copied.join(", ")));
    }
    if !linked.is_empty() {
        said.push(format!("linked {}", linked.join(", ")));
    }
    if problems.is_empty() {
        Ok(said.join("; "))
    } else {
        Err(format!("could not bring {}", problems.join("; ")))
    }
}

/// A link with the same target as `link` (`folder` when it points to a folder): what `cp -R`
/// makes of a link.
#[cfg(unix)]
pub(super) fn make_link(target: &Path, link: &Path, _folder: bool) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
pub(super) fn make_link(target: &Path, link: &Path, folder: bool) -> std::io::Result<()> {
    // Windows tells a link to a folder from a link to a file.
    if folder {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    }
}

#[cfg(not(any(unix, windows)))]
pub(super) fn make_link(_: &Path, _: &Path, _: bool) -> std::io::Result<()> {
    Err(std::io::Error::other("links are not supported here"))
}

/// Copies the link `from` to `to` with `make_link`. Where links cannot be made (Windows without
/// Developer Mode or the right to create them), a link to a file becomes a copy of that file; a
/// link to a folder stays an error, since following it could copy a folder into itself.
pub(super) fn copy_link_with(
    from: &Path,
    to: &Path,
    make_link: impl FnOnce(&Path, &Path, bool) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let target = std::fs::read_link(from)?;
    let pointed = std::fs::metadata(from);
    let folder = pointed.as_ref().is_ok_and(|meta| meta.is_dir());
    match make_link(&target, to, folder) {
        Ok(()) => Ok(()),
        Err(_) if pointed.as_ref().is_ok_and(|meta| meta.is_file()) => {
            std::fs::copy(from, to).map(|_| ())
        }
        Err(error) => Err(error),
    }
}

/// The folder name of a worktree for `name` (a branch or a ref): `feature/login` becomes
/// `feature-login`, one folder rather than two.
pub fn worktree_folder_name(name: &str) -> String {
    // git allows `<>:"|?*` in branch names, Windows not in file names.
    let folder = name
        .trim()
        .trim_start_matches("refs/heads/")
        .replace(['/', '\\', '<', '>', ':', '"', '|', '?', '*'], "-");
    // Windows' device names, with any extension (`nul`, `aux.txt`, `com1`), are no folders there.
    let stem = folder
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    match folder.split_once('.') {
        Some((stem, rest)) if device => format!("{stem}-.{rest}"),
        _ if device => format!("{folder}-"),
        _ => folder,
    }
}

/// Where a new worktree goes when the user names no folder: in the folder `template`
/// (`ctrlgit.worktrees.folder`, `${repo}.worktrees` by default, `${repo}` being the main
/// worktree's folder name) next to the main worktree, or at `template` itself when absolute,
/// then [`worktree_folder_name`]: `~/src/app` puts `feature/login` in
/// `~/src/app.worktrees/feature-login`.
pub fn default_worktree_path(main_root: &Path, template: &str, name: &str) -> PathBuf {
    let repo = main_root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let template = Some(template.trim())
        .filter(|t| !t.is_empty())
        .unwrap_or("${repo}.worktrees");
    let folder = PathBuf::from(template.replace("${repo}", &repo));
    let base = if folder.is_absolute() {
        folder
    } else {
        main_root.parent().unwrap_or(main_root).join(folder)
    };
    base.join(worktree_folder_name(name))
}

/// Clones and checks out every submodule of the new worktree at `worktree`, recursively
/// (`git submodule update --init --recursive`): a linked worktree starts with empty submodule
/// folders, its own clones of them living in its own Git directory. `false` when the worktree
/// has no submodules.
pub fn worktree_update_submodules(worktree: &str) -> AppResult<bool> {
    if !Path::new(worktree).join(".gitmodules").is_file() {
        return Ok(false);
    }
    update_submodules(worktree, None, true)?;
    Ok(true)
}

pub fn worktree_remove(root: &str, path: &str, force: bool) -> AppResult<()> {
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(path);
    super::removing_worktree(root, &Path::new(root).join(path), || {
        git_exec(root, &args)?;
        Ok(())
    })
}

pub fn worktree_lock(root: &str, path: &str, reason: Option<&str>) -> AppResult<()> {
    let mut args = vec!["worktree", "lock"];
    if let Some(r) = reason {
        let trimmed = r.trim();
        if !trimmed.is_empty() {
            args.push("--reason");
            args.push(trimmed);
        }
    }
    args.push(path);
    git_exec(root, &args)?;
    Ok(())
}

pub fn worktree_unlock(root: &str, path: &str) -> AppResult<()> {
    git_exec(root, &["worktree", "unlock", path])?;
    Ok(())
}

pub fn worktree_prune(root: &str) -> AppResult<()> {
    super::keep_set_aside_of_pruned_worktrees(root)?;
    git_exec(root, &["worktree", "prune"])?;
    Ok(())
}

/// Removes the linked worktree at `path` (`git worktree remove [--force]`), then the branch it
/// had checked out with `git branch -d`, which keeps a branch not merged, and then that
/// branch on its remote, `upstream` = `(remote, branch)`, once the local one is gone. Each step
/// runs only after the one before it succeeded, and the error says what was done already.
/// Returns the sentence of what was done.
///
/// The remote branch is kept when its commits are on no other branch: those of the local
/// branch, and those of the remote branch as last fetched (a colleague's, pushed there). It is
/// deleted with a lease on the commit last fetched (`git push --force-with-lease`), so one that
/// moved on the server since is refused rather than deleted with commits never seen here (code
/// review 2026-11-21, 3).
pub fn remove_worktree_and_branch(
    root: &str,
    path: &str,
    force: bool,
    branch: Option<&str>,
    upstream: Option<(&str, &str)>,
) -> AppResult<String> {
    if let Some((remote, remote_branch)) = upstream {
        not_an_option(remote, "remote")?;
        not_an_option(remote_branch, "remote branch")?;
    }
    let remote_branch = upstream.map(|(remote, branch)| format!("{remote}/{branch}"));
    // Read before anything goes: once the local branch is deleted its tip has no name.
    let remote_tip = remote_branch
        .as_deref()
        .and_then(|remote_branch| tip_of(root, &format!("refs/remotes/{remote_branch}")));
    let only_there = match (branch, &remote_branch) {
        (Some(branch), Some(remote_branch)) => {
            let own = [
                format!("refs/heads/{branch}"),
                format!("refs/remotes/{remote_branch}"),
            ];
            match (tip_of(root, &own[0]), &remote_tip) {
                (Some(local), Some(remote)) => {
                    commits_only_on(root, &local, &own).unwrap_or(true)
                        || commits_only_on(root, remote, &own).unwrap_or(true)
                }
                _ => true,
            }
        }
        _ => false,
    };
    worktree_remove(root, path, force)
        .map_err(|e| AppError::General(format!("Could not remove worktree '{path}': {e}")))?;
    let Some(branch) = branch else {
        return Ok(format!("Removed worktree '{path}'"));
    };
    if let Err(e) = delete_branch(root, branch, false) {
        return Err(AppError::General(format!(
            "Could not delete branch '{branch}' (worktree '{path}' was removed): {e}"
        )));
    }
    let (Some(remote_branch), Some((remote, branch_there))) = (remote_branch, upstream) else {
        return Ok(format!(
            "Removed worktree '{path}' and deleted branch '{branch}'"
        ));
    };
    if only_there {
        return Err(AppError::General(format!(
            "Could not delete '{remote_branch}' on the remote: its commits are on no other branch, and deleting it would lose them (worktree '{path}' and branch '{branch}' were removed)"
        )));
    }
    // Never `None` here (`only_there` is true without it): said rather than guessed.
    let Some(remote_tip) = remote_tip else {
        return Err(AppError::General(format!(
            "Could not delete '{remote_branch}' on the remote: it was never fetched here (worktree '{path}' and branch '{branch}' were removed)"
        )));
    };
    let lease = format!("--force-with-lease=refs/heads/{branch_there}:{remote_tip}");
    let delete = format!(":refs/heads/{branch_there}");
    if let Err(e) = git_exec(root, &["push", &lease, remote, &delete]) {
        let why = if e.to_string().contains("stale info") {
            "it changed on the server since it was last fetched here (commits pushed since it \
             was last fetched, or the branch deleted there): fetch, and look at it first"
                .to_string()
        } else {
            e.to_string()
        };
        return Err(AppError::General(format!(
            "Could not delete '{remote_branch}' on the remote (worktree '{path}' and branch '{branch}' were removed): {why}"
        )));
    }
    Ok(format!(
        "Removed worktree '{path}' and deleted branch '{branch}' and '{remote_branch}'"
    ))
}

/// The commit `reference` (a full ref name) points to, `None` when it does not exist.
fn tip_of(root: &str, reference: &str) -> Option<String> {
    git_exec(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{reference}^{{commit}}"),
        ],
    )
    .ok()
    .map(|tip| tip.trim().to_string())
    .filter(|tip| !tip.is_empty())
}

/// Whether the commit `tip` is in no branch, remote branch or tag but the refs of `own` (the
/// branch and its remote branch, full names): `git branch -d` deletes a branch merged into its
/// upstream only, so deleting that upstream too would leave its commits to the reflog.
fn commits_only_on(root: &str, tip: &str, own: &[String]) -> AppResult<bool> {
    let holders = git_exec(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "--contains",
            tip,
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ],
    )?;
    Ok(!holders
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.ends_with("/HEAD"))
        .any(|name| !own.iter().any(|own| own == name)))
}
