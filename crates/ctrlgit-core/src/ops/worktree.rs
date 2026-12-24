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

/// `git worktree remove [--force] <path>`. git deletes the worktree's Git directory too, where the
/// clones of its submodules live: refused while one of them has commits or stashes nothing else
/// has ([`refuse_unsent_submodule_work`]). Looked at where git would go on: with `force`, or with
/// the folder already gone; otherwise git refuses a worktree with submodules itself.
pub fn worktree_remove(root: &str, path: &str, force: bool) -> AppResult<()> {
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(path);
    let worktree = Path::new(root).join(path);
    super::removing_worktree(root, &worktree, || {
        if (force || !worktree.exists())
            && let Some(admin) = super::set_aside::linked_git_dir(root, &worktree)
        {
            refuse_unsent_submodule_work(&admin, "Nothing was removed", "remove the worktree")?;
        }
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

/// `git worktree prune`: the Git directories of the worktrees whose folder is gone. Refused, with
/// nothing pruned, while one of them holds what nothing else has: files set aside for a rebase, or
/// commits and stashes of its submodules never sent ([`refuse_unsent_submodule_work`]).
pub fn worktree_prune(root: &str) -> AppResult<()> {
    super::keep_set_aside_of_pruned_worktrees(root)?;
    for admin in super::set_aside::pruned_worktrees(root) {
        refuse_unsent_submodule_work(&admin, "Nothing was pruned", "prune")?;
    }
    git_exec(root, &["worktree", "prune"])?;
    Ok(())
}

/// How many levels of `modules/` below one another, and of folders in a submodule's name, are
/// looked at: far beyond any real tree of submodules.
const DEEPEST_MODULES: usize = 32;

/// The clones of submodules under `modules` (the folder of that name in a Git directory), each with
/// the name git keeps it under (`deps/lib`; one nested in it `deps/lib/inner`): a submodule's name
/// may have folders, and its own submodules are in its own `modules`. No link is followed, as the
/// deletion follows none. A folder that can't be listed is an error: what it holds is not known.
fn submodule_clones(
    modules: &Path,
    name: &str,
    depth: usize,
    found: &mut Vec<(String, PathBuf)>,
) -> std::io::Result<()> {
    if depth > DEEPEST_MODULES || !std::fs::symlink_metadata(modules).is_ok_and(|m| m.is_dir()) {
        return Ok(());
    }
    for entry in std::fs::read_dir(modules)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let here = entry.path();
        let part = entry.file_name().to_string_lossy().into_owned();
        let name = if name.is_empty() {
            part
        } else {
            format!("{name}/{part}")
        };
        let has = |what: &str| std::fs::symlink_metadata(here.join(what)).is_ok();
        if has("HEAD") || (has("objects") && has("config")) {
            submodule_clones(&here.join("modules"), &name, depth + 1, found)?;
            found.push((name, here));
        } else {
            submodule_clones(&here, &name, depth + 1, found)?;
        }
    }
    Ok(())
}

/// What the clone of a submodule at `clone` has that no remote of it has: the commits made here,
/// each with its id and `abc1234 subject`, newest first, and how many stashes.
///
/// `git rev-list --all --not --remotes` is what no remote-tracking branch has: it also gives what
/// was fetched and is on no branch there (a tag of a release off the main line, a commit a
/// submodule records by its id), which is not this clone's to lose. The commits made here are
/// those a reflog has as new by something else than going to a commit that was there
/// ([`goes_to_a_commit`]). With no reflog at all nothing tells them apart, and all count.
/// Two git commands, the second only when the first finds something, and two more when a commit is
/// in no reflog; the working tree is not
/// read, which may be gone (`--work-tree`: the clone's `core.worktree` names it, and git would
/// stop there).
fn unsent_work(clone: &Path) -> AppResult<(Vec<UnsentCommit>, usize)> {
    let read = |args: &[&str]| {
        let mut all = vec!["--git-dir=.", "--work-tree=."];
        all.extend(args);
        git_exec(clone, &all)
    };
    let unsent = read(&["rev-list", "--all", "--not", "--remotes"])?;
    if unsent.trim().is_empty() {
        return Ok((Vec::new(), 0));
    }
    let log = read(&[
        "log",
        "--walk-reflogs",
        "--all",
        "--format=%H%x00%gD%x00%gs%x00%h %s",
    ])?;
    let mut stashes = 0;
    let mut logged = std::collections::HashSet::new();
    let mut stashed = std::collections::HashSet::new();
    let mut made = std::collections::HashMap::new();
    for line in log.lines() {
        let mut parts = line.splitn(4, '\0');
        let (Some(commit), Some(of), Some(how), Some(shown)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        logged.insert(commit);
        if of.starts_with("refs/stash@") {
            stashes += 1;
            stashed.insert(commit);
        } else if !of.starts_with("refs/remotes/") && !goes_to_a_commit(how) {
            made.entry(commit).or_insert(shown);
        }
    }
    let commits = if log.trim().is_empty() {
        read(&["log", "--all", "--format=%H%x00%h %s", "--not", "--remotes"])?
            .lines()
            .filter_map(|line| line.split_once('\0'))
            .map(|(id, shown)| (id.to_string(), shown.to_string()))
            .collect()
    } else {
        let mut commits: Vec<UnsentCommit> = unsent
            .lines()
            .filter(|commit| !stashed.contains(commit))
            .filter_map(|commit| Some((commit.to_string(), made.get(commit)?.to_string())))
            .collect();
        if unsent.lines().any(|commit| !logged.contains(commit)) {
            commits.extend(made_before_the_reflog(&read, &logged)?);
        }
        commits
    };
    Ok((commits, stashes))
}

/// The commits of the local branches no remote has that no entry of the reflog has (`logged`) and
/// the user of the clone made: git forgets an entry after 90 days, not the commit. One of somebody
/// else's came with what was fetched. `read` runs git in the clone.
fn made_before_the_reflog(
    read: &dyn Fn(&[&str]) -> AppResult<String>,
    logged: &std::collections::HashSet<&str>,
) -> AppResult<Vec<UnsentCommit>> {
    let Ok(user) = read(&["config", "user.email"]) else {
        return Ok(Vec::new());
    };
    let format = "--format=%H%x00%ce%x00%h %s";
    let of_branches = ["log", "--branches", format, "--not", "--remotes", "--tags"];
    Ok(read(&of_branches)?
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\0');
            let (id, by, shown) = (parts.next()?, parts.next()?, parts.next()?);
            (!logged.contains(id) && by == user.trim()).then(|| (id.to_string(), shown.to_string()))
        })
        .collect())
}

/// A commit's id, and `abc1234 subject`.
type UnsentCommit = (String, String);

/// Those of `commits` that the main worktree's clone of the same submodule, at `clone`, does not
/// have on any of its branches, remotes or stashes: the others are there when this clone goes.
fn not_in_the_main_clone(clone: &Path, commits: Vec<UnsentCommit>) -> AppResult<Vec<UnsentCommit>> {
    if commits.is_empty() || !clone.join("objects").is_dir() {
        return Ok(commits);
    }
    let ask = |args: &[&str], ids: &[&str]| {
        let mut all = vec!["--git-dir=.", "--work-tree=."];
        all.extend(args);
        git_exec_stdin(clone, &all, &(ids.join("\n") + "\n"))
    };
    let ids: Vec<&str> = commits.iter().map(|(id, _)| id.as_str()).collect();
    let known = ask(&["cat-file", "--batch-check"], &ids)?;
    let known: Vec<&str> = known
        .lines()
        .filter_map(|line| line.split_once(" commit "))
        .map(|(id, _)| id)
        .collect();
    if known.is_empty() {
        return Ok(commits);
    }
    let on_none = ask(&["rev-list", "--stdin", "--not", "--all"], &known)?;
    let on_none: std::collections::HashSet<&str> = on_none.lines().collect();
    let there: std::collections::HashSet<&str> = known
        .into_iter()
        .filter(|id| !on_none.contains(id))
        .collect();
    let missing = commits
        .iter()
        .filter(|(id, _)| !there.contains(id.as_str()));
    Ok(missing.cloned().collect())
}

/// Where to go to send what the clone at `clone` has: the submodule's folder in the worktree
/// (`core.worktree`), or the clone itself once that is gone.
fn folder_of_the_clone(clone: &Path) -> PathBuf {
    let args = ["--git-dir=.", "--work-tree=.", "config", "core.worktree"];
    git_exec(clone, &args)
        .ok()
        .and_then(|to| crate::git::discover::canonical_path(&clone.join(to.trim())).ok())
        .filter(|folder| folder.is_dir())
        .unwrap_or_else(|| clone.to_path_buf())
}

/// Whether the reflog message `how` is of a move to a commit that was there already, not of a
/// commit made: a checkout, a clone, a new branch, a reset, a fast-forward, a rebase's start.
fn goes_to_a_commit(how: &str) -> bool {
    [
        "checkout:",
        "clone:",
        "branch:",
        "reset:",
        "fetch",
        "update by push",
        "push",
        "initial pull",
        "rebase (start)",
        "rebase (finish)",
        "rebase -i (start)",
        "rebase -i (finish)",
        "rebase finished",
    ]
    .iter()
    .any(|start| how.starts_with(start))
        || how.to_ascii_lowercase().ends_with(": fast-forward")
}

/// Refuses to delete `admin`, the Git directory of a linked worktree, while a submodule's clone in
/// it has commits or stashes nothing else has: they would go with it, and no list, bin or undo has
/// them. Refused too when a clone can't be read. `nothing_done` starts the refusal, `again` is what
/// to do after sending them. A commit that the main worktree's clone of the submodule has too is not
/// lost. Nothing is read for a worktree with no submodule checked out.
fn refuse_unsent_submodule_work(admin: &Path, nothing_done: &str, again: &str) -> AppResult<()> {
    let modules = admin.join("modules");
    let mut clones = Vec::new();
    submodule_clones(&modules, "", 0, &mut clones).map_err(|error| {
        AppError::Refused(format!(
            "{nothing_done}: the submodules in {} could not be read, and commits never sent may be there: {error}",
            modules.display()
        ))
    })?;
    clones.sort();
    let mut lost = Vec::new();
    for (name, clone) in &clones {
        let (commits, stashes) = unsent_work(clone).map_err(|error| {
            AppError::Refused(format!(
                "{nothing_done}: the repository of submodule '{name}' in {} could not be read, and commits never sent may be there: {}",
                clone.display(),
                super::git_message(&error).trim()
            ))
        })?;
        let commits = match (admin.ancestors().nth(2), clone.strip_prefix(&modules)) {
            (Some(common), Ok(name)) => {
                not_in_the_main_clone(&common.join("modules").join(name), commits)?
            }
            _ => commits,
        };
        let mut what = Vec::new();
        if !commits.is_empty() {
            let shown: Vec<&str> = commits
                .iter()
                .take(3)
                .map(|(_, shown)| shown.as_str())
                .collect();
            let more = match commits.len() - shown.len() {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            what.push(format!(
                "{} on none of its remotes ({}{more})",
                counted(commits.len(), "commit", "commits"),
                shown.join(", ")
            ));
        }
        if stashes > 0 {
            what.push(counted(stashes, "stash", "stashes"));
        }
        if !what.is_empty() {
            lost.push(format!(
                "submodule '{name}' has {}, in {}",
                what.join(" and "),
                folder_of_the_clone(clone).display()
            ));
        }
    }
    if lost.is_empty() {
        return Ok(());
    }
    Err(AppError::Refused(format!(
        "{nothing_done}: {}. The worktree's clones of its submodules would be deleted with it, and those with them. Push them from there (or delete the branches and stashes you don't need), then {again} again.",
        lost.join("; ")
    )))
}

fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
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
