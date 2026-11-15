//! Branches: checkout (with autostash), fast-forward, create, rename, delete and their upstream.

use super::*;

/// Whether the reference `name` exists, read in process when possible:
/// `git show-ref --verify <name>`.
fn reference_exists(root: &str, name: &str) -> bool {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::reference_exists(root, name) {
            Ok(exists) => return exists,
            Err(e) => log::debug!("in-process show-ref of {name} fell back to git: {e}"),
        }
    }
    git_exec(root, &["show-ref", "--verify", name]).is_ok()
}

/// Checks out `ref_name` and returns the status line to show.
///
/// A remote-tracking branch (`origin/feat`) is checked out as its local branch, as git's
/// `checkout feat` does: created tracking it when missing. An existing local branch is
/// fast-forwarded only when it tracks that remote branch and has no commits of its own; when it
/// has diverged, or tracks another remote, it is left where it is and the line says so.
pub fn checkout(root: &str, ref_name: &str) -> AppResult<String> {
    not_an_option(ref_name, "reference")?;
    let is_remote_ref = !reference_exists(root, &format!("refs/heads/{ref_name}"))
        && reference_exists(root, &format!("refs/remotes/{ref_name}"));
    if !is_remote_ref {
        git_exec(root, &["checkout", ref_name])?;
        return Ok(format!("Checked out '{ref_name}'"));
    }

    let branch_name = local_name_of_remote_branch(ref_name);
    if !reference_exists(root, &format!("refs/heads/{branch_name}")) {
        if git_exec(root, &["checkout", "-b", branch_name, "--track", ref_name]).is_ok() {
            return Ok(format!("Checked out '{branch_name}' tracking '{ref_name}'"));
        }
        // A remote-tracking ref whose remote is not configured cannot be tracked.
        git_exec(root, &["checkout", "-b", branch_name, ref_name])?;
        return Ok(format!("Checked out '{branch_name}' from '{ref_name}'"));
    }

    git_exec(root, &["checkout", branch_name])?;
    let counts = git_exec(
        root,
        &[
            "rev-list",
            "--left-right",
            "--count",
            &format!("{branch_name}...{ref_name}"),
        ],
    )?;
    let mut counts = counts
        .split_whitespace()
        .map(|n| n.parse::<usize>().unwrap_or(0));
    let (ahead, behind) = (counts.next().unwrap_or(0), counts.next().unwrap_or(0));
    if behind == 0 {
        return Ok(format!("Checked out '{branch_name}'"));
    }
    let upstream = git_exec(
        root,
        &[
            "rev-parse",
            "--symbolic-full-name",
            &format!("{branch_name}@{{upstream}}"),
        ],
    )
    .map(|name| name.trim().to_string())
    .unwrap_or_default();
    if upstream != format!("refs/remotes/{ref_name}") {
        let tracks = match upstream.strip_prefix("refs/remotes/") {
            Some(other) => format!("it tracks '{other}'"),
            None => "it tracks no remote branch".to_string(),
        };
        return Ok(format!(
            "Checked out '{branch_name}', {behind} commit(s) behind '{ref_name}': {tracks}, so it was not moved"
        ));
    }
    if ahead > 0 {
        return Ok(format!(
            "Checked out '{branch_name}', which has diverged from '{ref_name}' ({ahead} ahead, {behind} behind): pull to integrate, or reset it to '{ref_name}'"
        ));
    }
    match git_exec(root, &["merge", "--ff-only", ref_name]) {
        Ok(_) => Ok(format!(
            "Checked out '{branch_name}' and fast-forwarded it to '{ref_name}'"
        )),
        Err(e) => Ok(format!(
            "Checked out '{branch_name}', but could not fast-forward it to '{ref_name}': {e}"
        )),
    }
}

/// The local branch a remote-tracking branch is checked out as: `feat` for `origin/feat`, as
/// [`checkout`] names it.
pub fn local_name_of_remote_branch(remote_branch: &str) -> &str {
    remote_branch
        .split_once('/')
        .map_or(remote_branch, |(_, branch)| branch)
}

/// GitKraken's "Reset Local to Here" on a remote branch: checks out its local branch and moves it
/// to the remote branch, dropping the commits only the local one has — what is needed after
/// someone rebased or force-pushed the branch the local one tracks.
///
/// `reset --keep`, not `--hard`: uncommitted changes stay, and git refuses when they touch files
/// the reset would change (with autostash they go through a stash, as for a checkout). The reset
/// is a `reset:` entry of the reflog, so Undo puts the dropped commits back.
pub fn reset_branch_to_remote(root: &str, remote_branch: &str) -> AppResult<String> {
    not_an_option(remote_branch, "remote branch")?;
    if !reference_exists(root, &format!("refs/remotes/{remote_branch}")) {
        return Err(AppError::GitError(format!(
            "'{remote_branch}' is not a remote branch."
        )));
    }
    let branch = local_name_of_remote_branch(remote_branch);
    if !reference_exists(root, &format!("refs/heads/{branch}")) {
        return checkout(root, remote_branch);
    }
    super::undo::refuse_during_operation(root, "resetting a branch")?;
    let current = git_exec(root, &["branch", "--show-current"])?;
    if current.trim() != branch {
        git_exec(root, &["checkout", branch])?;
    }
    let dropped = git_exec(
        root,
        &["rev-list", "--count", &format!("{remote_branch}..HEAD")],
    )?
    .trim()
    .parse::<usize>()
    .unwrap_or(0);
    git_exec(root, &["reset", "--keep", remote_branch])?;
    Ok(if dropped == 0 {
        format!("Reset '{branch}' to '{remote_branch}'")
    } else {
        format!(
            "Reset '{branch}' to '{remote_branch}', dropping {dropped} commit(s) only '{branch}' had (Undo brings them back)"
        )
    })
}

pub fn fast_forward(root: &str, target: &str) -> AppResult<()> {
    not_an_option(target, "reference")?;
    git_exec(root, &["merge", "--ff-only", target])?;
    Ok(())
}

/// Fast-forwards local `branch` to `to` (a branch, remote branch or commit) without checking it
/// out. The checked-out branch goes through `merge --ff-only`; any other branch is moved with a
/// fetch from the repository itself, which refuses non-fast-forward updates and branches checked
/// out in another worktree.
pub fn fast_forward_branch(root: &str, branch: &str, to: &str) -> AppResult<()> {
    not_an_option(branch, "branch")?;
    not_an_option(to, "reference")?;
    let current = git_exec(root, &["branch", "--show-current"])?;
    if current.trim() == branch {
        return fast_forward(root, to);
    }
    let target = git_exec(
        root,
        &["rev-parse", "--verify", &format!("{to}^{{commit}}")],
    )?;
    let target = target.trim();
    let old = git_exec(
        root,
        &["rev-parse", "--verify", &format!("refs/heads/{branch}")],
    )?;
    if git_exec(root, &["merge-base", "--is-ancestor", old.trim(), target]).is_err() {
        return Err(AppError::GitError(format!(
            "Cannot fast-forward '{branch}' to '{to}': '{branch}' has commits that '{to}' does not contain."
        )));
    }
    git_exec(
        root,
        &[
            "fetch",
            "--no-write-fetch-head",
            ".",
            &format!("{target}:refs/heads/{branch}"),
        ],
    )?;
    Ok(())
}

pub fn create_branch(root: &str, name: &str, at: &str, checkout_after: bool) -> AppResult<()> {
    not_an_option(name, "branch name")?;
    not_an_option(at, "revision")?;
    if checkout_after {
        git_exec(root, &["checkout", "-b", name, at])?;
    } else {
        git_exec(root, &["branch", name, at])?;
    }
    Ok(())
}

/// Whether git refused to switch branches, or to `reset --keep`, because uncommitted changes,
/// or untracked files, would be overwritten. Messages are in English
/// (`git::exec::english_messages`).
pub fn is_checkout_blocked_by_changes(error: &str) -> bool {
    error.contains("would be overwritten by checkout")
        || error.contains("not uptodate. Cannot merge")
}

/// Runs `checkout`, a step that switches to `target`, and when git refuses because uncommitted
/// changes would be overwritten does what GitKraken does: stashes them (untracked files too),
/// runs the step again and applies them back on the branch it switched to, the staged ones
/// staged. A step that still fails gets the changes back where they were.
///
/// Returns the step's result and, when the changes went through a stash, what happened to
/// them for the status line: applying them can conflict with the new branch, and then they are
/// left with conflict markers and kept in the stash too, as `git stash pop` leaves them.
pub fn checkout_with_autostash<T>(
    root: &str,
    target: &str,
    checkout: impl Fn() -> AppResult<T>,
) -> AppResult<(T, Option<String>)> {
    not_an_option(target, "reference")?;
    let refused = match checkout() {
        Ok(done) => return Ok((done, None)),
        Err(error) if is_checkout_blocked_by_changes(&error.to_string()) => error,
        Err(error) => return Err(error),
    };
    // `for-each-ref`, not `rev-parse --verify`: no stash yet is an empty answer, not a failed
    // command in the Git Console.
    let stash_tip = || {
        git_exec(
            root,
            &["for-each-ref", "--format=%(objectname)", "refs/stash"],
        )
        .ok()
    };
    let before = stash_tip();
    let message = format!("CtrlGit autostash before checking out '{target}'");
    git_exec(
        root,
        &["stash", "push", "--include-untracked", "-m", &message],
    )
    .map_err(|e| AppError::General(format!("{refused}\nStashing the changes failed: {e}")))?;
    if stash_tip() == before {
        // Nothing was stashed: popping now would apply a stash of the user's.
        return Err(refused);
    }
    match checkout() {
        Ok(done) => {
            let note = match pop_autostash(root) {
                Ok(()) => "your uncommitted changes were stashed and applied again".to_string(),
                Err(_)
                    if git_exec(root, &["ls-files", "--unmerged"])
                        .is_ok_and(|out| !out.trim().is_empty()) =>
                {
                    format!(
                        "your uncommitted changes conflict with it: resolve the conflicts (they are also kept in the stash '{message}')"
                    )
                }
                Err(e) => format!(
                    "your uncommitted changes could not be applied again and are kept in the stash '{message}': {e}"
                ),
            };
            Ok((done, Some(note)))
        }
        Err(error) => Err(match pop_autostash(root) {
            Ok(()) => error,
            Err(e) => AppError::General(format!(
                "{error}\nYour uncommitted changes are kept in the stash '{message}': {e}"
            )),
        }),
    }
}

/// `git stash pop --index`, or without `--index` when the staged changes cannot be staged again
/// (git then applies nothing and says so).
fn pop_autostash(root: &str) -> Result<(), String> {
    match git_exec(root, &["stash", "pop", "--index"]) {
        Ok(_) => Ok(()),
        Err(e) if e.to_string().contains("Try without --index") => {
            git_exec(root, &["stash", "pop"])
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

pub fn delete_branch(root: &str, name: &str, force: bool) -> AppResult<()> {
    not_an_option(name, "branch name")?;
    let flag = if force { "-D" } else { "-d" };
    git_exec(root, &["branch", flag, name])?;
    Ok(())
}

pub fn rename_branch(root: &str, old_name: &str, new_name: &str) -> AppResult<()> {
    not_an_option(old_name, "branch name")?;
    not_an_option(new_name, "branch name")?;
    git_exec(root, &["branch", "-m", old_name, new_name])?;
    Ok(())
}

/// Makes local `branch` track `upstream` (a remote branch, `origin/feat`) without pushing
/// anything: `git branch --set-upstream-to=<upstream> <branch>`, Fork's, Tower's and
/// GitKraken's *Set Upstream*. Pull, push and the ahead / behind counts follow it from then on.
pub fn set_upstream(root: &str, branch: &str, upstream: &str) -> AppResult<()> {
    not_an_option(branch, "branch name")?;
    not_an_option(upstream, "upstream")?;
    git_exec(
        root,
        &["branch", &format!("--set-upstream-to={upstream}"), branch],
    )?;
    Ok(())
}

/// Stops local `branch` tracking its upstream: `git branch --unset-upstream <branch>`. Both
/// branches stay as they are; only `branch.<name>.remote` and `.merge` go.
pub fn unset_upstream(root: &str, branch: &str) -> AppResult<()> {
    not_an_option(branch, "branch name")?;
    git_exec(root, &["branch", "--unset-upstream", branch])?;
    Ok(())
}

pub fn delete_remote_branch(root: &str, remote_branch: &str) -> AppResult<()> {
    not_an_option(remote_branch, "remote branch")?;
    let clean = remote_branch
        .strip_prefix("refs/remotes/")
        .or_else(|| remote_branch.strip_prefix("remotes/"))
        .unwrap_or(remote_branch)
        .trim();
    let parts: Vec<&str> = clean.splitn(2, '/').collect();
    let (remote, branch) = if parts.len() == 2 {
        (parts[0].to_string(), parts[1])
    } else {
        (push_remote(root, Some(clean))?, clean)
    };
    if !branch.is_empty() {
        git_exec(root, &["push", &remote, "--delete", branch])?;
    }
    Ok(())
}

/// The existing branch (or tag) `name` can't live beside: git keeps `feature` as a file where
/// `feature/x` needs a folder, so it refuses one while the other exists ("cannot lock ref").
/// Said while the name is typed, as the other problems of a name; no process is started.
pub fn ref_folder_clash<'a>(
    name: &str,
    existing: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    if name.is_empty() {
        return None;
    }
    let below = |outer: &str, inner: &str| {
        inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.starts_with('/'))
    };
    existing
        .into_iter()
        .find(|other| *other != name && (below(other, name) || below(name, other)))
}

/// Why git would refuse `name` as a branch or tag name (`git check-ref-format`'s rules), as a
/// short sentence to show under the field while it is typed, or `None` for a name git takes.
/// It starts no process, so a dialog can ask on every frame. An empty name has no problem to
/// tell yet. Whether the name is already taken is for git to say: this knows no repository.
pub fn ref_name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return None;
    }
    if name == "@" {
        return Some("\"@\" alone is not a name");
    }
    if name.starts_with('-') {
        return Some("A name can't start with \"-\"");
    }
    if name.contains(' ') {
        return Some("A name can't contain spaces: use \"-\" or \"_\"");
    }
    if name.chars().any(|c| c.is_ascii_control()) {
        return Some("A name can't contain control characters");
    }
    if let Some(c) = name.chars().find(|c| "~^:?*[\\".contains(*c)) {
        return Some(match c {
            '~' => "A name can't contain \"~\"",
            '^' => "A name can't contain \"^\"",
            ':' => "A name can't contain \":\"",
            '?' => "A name can't contain \"?\"",
            '*' => "A name can't contain \"*\"",
            '[' => "A name can't contain \"[\"",
            _ => "A name can't contain a backslash",
        });
    }
    if name.contains("..") {
        return Some("A name can't contain \"..\"");
    }
    if name.contains("@{") {
        return Some("A name can't contain \"@{\"");
    }
    if name.starts_with('/') || name.ends_with('/') || name.contains("//") {
        return Some("A name can't start or end with \"/\", nor contain \"//\"");
    }
    if name.ends_with('.') {
        return Some("A name can't end with \".\"");
    }
    for part in name.split('/') {
        if part.starts_with('.') {
            return Some("No part of a name can start with \".\"");
        }
        if part.ends_with(".lock") {
            return Some("No part of a name can end with \".lock\"");
        }
    }
    None
}
