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
        super::letter_case::refuse_taken_in_another_case(root, "refs/heads/", branch, None)?;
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

/// `git worktree remove [--force] <path>` with no question: [`worktree_remove_asked`] of nothing shown.
/// git deletes the worktree's Git directory too, where the clones of its submodules live: refused while
/// one of them has commits or stashes nothing else has. Looked at where git would go on: with `force`,
/// or with the folder already gone; otherwise git refuses a worktree with submodules itself.
pub fn worktree_remove(root: &str, path: &str, force: bool) -> AppResult<()> {
    let worktree = Path::new(root).join(path);
    super::removing_worktree(root, &worktree, || {
        if (force || !worktree.exists())
            && let Some(admin) = super::set_aside::linked_git_dir(root, &worktree)
        {
            super::worktree_loss::unsent_submodule_work(&admin, Some(&worktree)).map_err(
                |why| {
                    AppError::Refused(format!(
                        "Nothing was removed: {why} Then remove the worktree again."
                    ))
                },
            )?;
        }
        remove(root, path, force)
    })
}

/// *Remove Worktree*, as its question showed it: what goes is read again ([`worktree_loss`]), and when
/// something is there that `shown` did not name nothing is removed.
///
/// [`worktree_loss`]: super::worktree_loss()
pub fn worktree_remove_asked(
    root: &str,
    path: &str,
    force: bool,
    shown: &WorktreeLoss,
) -> AppResult<()> {
    let worktree = Path::new(root).join(path);
    super::removing_worktree(root, &worktree, || {
        let now = super::worktree_loss(root, path);
        refuse_beyond(&now.beyond(shown), "Nothing was removed", "remove")?;
        if now.needs_force && !force {
            return Err(AppError::Refused(format!(
                "Nothing was removed: {NEEDS_FORCE}"
            )));
        }
        remove(root, path, force)
    })
}

/// Why git keeps a worktree that holds work, and the way on.
const NEEDS_FORCE: &str = "git refuses to remove a worktree with uncommitted or untracked files, or with \
     submodules, without --force. Remove it again and tick Force.";

fn refuse_beyond(beyond: &[String], nothing_done: &str, again: &str) -> AppResult<()> {
    if beyond.is_empty() {
        return Ok(());
    }
    let shown: Vec<&str> = beyond.iter().take(3).map(String::as_str).collect();
    let more = match beyond.len() - shown.len() {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    Err(AppError::Refused(format!(
        "{nothing_done}: it has changed since the question, which did not name {}{more}. Look at what \
         goes, then {again} again.",
        shown.join(", ")
    )))
}

/// `git worktree remove`, which trusts neither setting that hides an untracked file from the look git takes
/// before it deletes without `--force`: `status.showUntrackedFiles=no`, and a cache of the untracked files
/// that missed one (WORKTREE-4 and BIGREPO-3 of the search for lost work).
///
/// git deletes the files first, then its record of the worktree, and with one it could not delete (open
/// in another program, or the folder of a terminal on Windows) it exits with an error all the same:
/// then it is said as removed, with what is left on the disk (WORKTREE-5).
fn remove(root: &str, path: &str, force: bool) -> AppResult<()> {
    let worktree = Path::new(root).join(path);
    let admin = super::set_aside::linked_git_dir(root, &worktree);
    let mut args = vec![
        "-c",
        "status.showUntrackedFiles=normal",
        "-c",
        "core.untrackedCache=false",
        "worktree",
        "remove",
    ];
    if force {
        args.push("--force");
    }
    args.push(path);
    let Err(error) = git_exec(root, &args) else {
        return Ok(());
    };
    if admin.is_none_or(|admin| admin.exists()) {
        let said = super::git_message(&error);
        let of_work = ["use --force", "containing submodules"];
        return Err(
            if !force && of_work.iter().any(|words| said.contains(words)) {
                AppError::Refused(format!("Nothing was removed: {NEEDS_FORCE}"))
            } else {
                error
            },
        );
    }
    let mut left: Vec<String> = std::fs::read_dir(&worktree)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| format!("'{}'", entry.file_name().to_string_lossy()))
        .collect();
    left.sort();
    // git stops at the first it can't delete: what it had not come to is there too.
    let what = match left.as_slice() {
        [] => "its empty folder is still there".to_string(),
        [a, b, c, d, rest @ ..] if !rest.is_empty() => format!(
            "its folder still holds {a}, {b}, {c}, {d} and {} more",
            rest.len()
        ),
        few => format!("its folder still holds {}", few.join(", ")),
    };
    Err(AppError::PartlyDone(format!(
        "{}'{path}', but {what}: another program may have a file there open, or be in that folder. \
         Close it, then delete the folder by hand. ({})",
        super::partial::REMOVED_THE_WORKTREE,
        super::git_message(&error).trim()
    )))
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

/// `git worktree prune` with no question: the Git directories of the worktrees whose folder is gone. One
/// whose submodules have commits or stashes nothing else has is kept and named, and the others are pruned.
pub fn worktree_prune(root: &str) -> AppResult<()> {
    let gone = super::set_aside::pruned_worktrees(root);
    super::set_aside::keep_files_set_aside(&gone)?;
    let (mut chosen, mut kept) = (Vec::new(), Vec::new());
    for admin in gone {
        match super::worktree_loss::unsent_submodule_work(&admin, None) {
            Ok(()) => chosen.push(admin),
            Err(why) => {
                let worktree = super::set_aside::worktree_named_by(&admin);
                let folder = worktree.as_deref().and_then(Path::parent).unwrap_or(&admin);
                kept.push(format!("the worktree {} is kept: {why}", folder.display()));
            }
        }
    }
    let why = format!("{} Then prune again.", kept.join(" Also, "));
    if chosen.is_empty() && !kept.is_empty() {
        return Err(AppError::Refused(format!("Nothing was pruned: {why}")));
    }
    prune_only(root, &chosen)?;
    if kept.is_empty() {
        return Ok(());
    }
    Err(AppError::PartlyDone(format!(
        "{}{why}",
        super::partial::PRUNED_THE_OTHERS
    )))
}

/// *Prune Worktrees*, as its question showed them ([`super::forgotten_worktrees`]): those of `shown` whose
/// Git directories are in `prune` are forgotten, the others stay. Each is read again, and with something
/// there the question did not name, or a worktree gone since, nothing is pruned. Returns how many were: one
/// whose folder is back is no worktree to forget.
pub fn worktree_prune_asked(
    root: &str,
    shown: &[ForgottenWorktree],
    prune: &[PathBuf],
) -> AppResult<usize> {
    let mut chosen = Vec::new();
    for now in super::forgotten_worktrees(root) {
        let beyond = match shown.iter().find(|one| one.admin == now.admin) {
            Some(shown) if prune.contains(&now.admin) => now.loss.beyond(&shown.loss),
            Some(_) => continue,
            None => vec![format!("the worktree {}", now.folder.display())],
        };
        refuse_beyond(&beyond, "Nothing was pruned", "prune")?;
        chosen.push(now.admin);
    }
    super::set_aside::keep_files_set_aside(&chosen)?;
    prune_only(root, &chosen)
}

/// `git worktree prune` of the Git directories `chosen` and no other: git prunes more than the worktrees
/// whose folder is gone (of two that name one folder, which `git worktree repair` can make, it takes either
/// for a duplicate), so it is asked first what it would, and the others are locked meanwhile. Returns how
/// many went.
fn prune_only(root: &str, chosen: &[PathBuf]) -> AppResult<usize> {
    if chosen.is_empty() {
        return Ok(0);
    }
    let all = || -> Vec<PathBuf> {
        let dirs = crate::git::gitdir::resolve_git_dirs(Path::new(root));
        let list = dirs.and_then(|dirs| std::fs::read_dir(dirs.common_dir.join("worktrees")).ok());
        (list.into_iter().flatten().flatten())
            .map(|entry| entry.path())
            .filter(|admin| admin.is_dir())
            .collect()
    };
    let would_go = || -> AppResult<Vec<PathBuf>> {
        let args = ["worktree", "prune", "--dry-run", "--verbose"];
        let (out, err) = crate::git::exec::git_exec_with_stderr(root, &args)?;
        // `Removing worktrees/<name>: <why>`.
        let named = |admin: &PathBuf| {
            let name = admin.file_name().unwrap_or_default().to_string_lossy();
            let start = format!("worktrees/{name}: ");
            (out.lines().chain(err.lines())).any(|line| line.contains(&start))
        };
        Ok(all().into_iter().filter(named).collect())
    };
    let refused = |why: String| AppError::Refused(format!("Nothing was pruned: {why}"));
    let mut locks = Vec::new();
    // A record locked is no longer another's duplicate: git may then take one it had left.
    for _ in 0..=all().len() {
        let others: Vec<PathBuf> = (would_go()?.into_iter())
            .filter(|admin| !chosen.contains(admin))
            .collect();
        if others.is_empty() {
            git_exec(root, &["worktree", "prune"])?;
            drop(locks);
            return Ok(chosen.iter().filter(|admin| !admin.exists()).count());
        }
        for admin in others {
            locks.push(KeptFromPrune::new(&admin).map_err(|error| {
                refused(format!("{} could not be locked: {error}", admin.display()))
            })?);
        }
    }
    Err(refused(
        "git would forget a worktree that was not chosen.".to_string(),
    ))
}

/// A worktree's Git directory locked as `git worktree lock` does while git prunes the others.
struct KeptFromPrune(PathBuf);

impl KeptFromPrune {
    fn new(admin: &Path) -> std::io::Result<Self> {
        use std::io::Write;
        let lock = admin.join("locked");
        let mut file = std::fs::File::create_new(&lock)?;
        let lock = Self(lock);
        // Read only if CtrlGit is stopped before it takes the lock away.
        file.write_all(b"Kept while CtrlGit prunes the others")?;
        Ok(lock)
    }
}

impl Drop for KeptFromPrune {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_file(&self.0) {
            log::warn!("could not unlock {}: {error}", self.0.display());
        }
    }
}

/// Removes the linked worktree at `path` (`git worktree remove [--force]`), then the branch it
/// had checked out with `git branch -d`, which keeps a branch not merged, and then that
/// branch on its remote, `upstream` = `(remote, branch)`, once the local one is gone. Each step
/// runs only after the one before it succeeded, and the error says what was done already.
/// Returns the sentence of what was done. `shown`: what the question named of what goes with it
/// ([`worktree_remove_asked`]); none without one.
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
    shown: Option<&WorktreeLoss>,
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
    let removed = match shown {
        Some(shown) => worktree_remove_asked(root, path, force, shown),
        None => worktree_remove(root, path, force),
    };
    removed.map_err(|error| match error {
        AppError::PartlyDone(message) => AppError::PartlyDone(match branch {
            Some(branch) => format!("{message} Branch '{branch}' was not deleted."),
            None => message,
        }),
        // Why first: the status bar has room for little, and a path is long.
        AppError::Refused(message) => {
            AppError::General(format!("Could not remove the worktree. {message} ({path})"))
        }
        error => AppError::General(format!("Could not remove worktree '{path}': {error}")),
    })?;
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
