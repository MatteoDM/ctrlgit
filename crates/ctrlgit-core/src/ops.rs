use crate::error::{AppError, AppResult};
use crate::git::exec::{
    git_exec, git_exec_bytes, git_exec_env, git_exec_stdin, git_exec_stdin_raw, git_exec_stream,
};
use crate::git::parse::*;
use crate::types::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// `git fetch --all`; with `prune` (the Auto-Prune setting) `--prune` too, removing the
/// remote-tracking branches whose branch is gone from the remote. Without it git's own
/// `fetch.prune` / `remote.<name>.prune` decide.
pub fn fetch(root: &str, prune: bool) -> AppResult<()> {
    let mut args = vec!["fetch", "--all"];
    if prune {
        args.push("--prune");
    }
    git_exec(root, &args)?;
    // Tags removed locally are not fetched again; list what the remotes still have.
    let _ = crate::remote_tags::refresh_remote_tags(root);
    Ok(())
}

/// Fetches every remote without user interaction, for the periodic background fetch.
///
/// Nothing may ask the user — not CtrlGit's dialog, not ssh, not a credential manager: a remote
/// that needs an answer fails instead, and the user's next fetch or pull asks. `FETCH_HEAD` is not written, so a fetch that brings nothing new leaves the
/// repository untouched and does not trigger a refresh.
/// `prune` as for [`fetch`].
pub fn fetch_in_background(root: &str, prune: bool) -> AppResult<()> {
    let mut args = vec!["fetch", "--all", "--no-write-fetch-head", "--quiet"];
    if prune {
        args.push("--prune");
    }
    crate::git::exec::git_exec_without_prompts(root, &args)?;
    crate::remote_tags::refresh_remote_tags(root)
}

/// How a pull integrates the remote's commits, from the `ctrlgit.pull.mode` setting or a
/// toolbar choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullMode {
    /// What git would do: `pull.rebase`, `pull.ff` and `branch.<name>.rebase` decide. With none
    /// of them set, a merge (git's own default), passed explicitly so git ≥ 2.33 does not stop
    /// with "Need to specify how to reconcile divergent branches".
    GitConfig,
    Merge,
    /// `--rebase`, or `--rebase=merges` when git is configured to keep merges.
    Rebase,
    FastForwardOnly,
}

impl PullMode {
    /// Reads a setting or action value: `gitConfig`, `merge`, `rebase`, `ffOnly`, or the older
    /// action names (`pull`, `pullRebase`, `pullFfOnly`, ...), with or without `Autostash`.
    pub fn from_setting(value: &str) -> Self {
        let value = value.strip_suffix("Autostash").unwrap_or(value);
        match value {
            "merge" | "pullMerge" => PullMode::Merge,
            "rebase" | "pullRebase" => PullMode::Rebase,
            "ffOnly" | "pullFfOnly" => PullMode::FastForwardOnly,
            _ => PullMode::GitConfig,
        }
    }

    pub fn setting_value(self) -> &'static str {
        match self {
            PullMode::GitConfig => "gitConfig",
            PullMode::Merge => "merge",
            PullMode::Rebase => "rebase",
            PullMode::FastForwardOnly => "ffOnly",
        }
    }

    /// The menu label, saying what the pull does.
    pub fn label(self) -> &'static str {
        match self {
            PullMode::GitConfig => "Pull",
            PullMode::Merge => "Pull (merge)",
            PullMode::Rebase => "Pull (rebase)",
            PullMode::FastForwardOnly => "Pull (fast-forward only)",
        }
    }
}

/// What every pull takes from the settings besides its mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PullOptions {
    /// `--autostash`: uncommitted changes are stashed before and applied again after.
    pub autostash: bool,
    /// `--prune` (the Auto-Prune setting): the fetch removes the remote-tracking branches
    /// whose branch is gone from the remote.
    pub prune: bool,
}

/// The `git pull` arguments for `mode`, reading the user's git configuration (one
/// `git config --list`) where the mode depends on it.
pub fn pull_args(root: &str, mode: PullMode, options: PullOptions) -> Vec<String> {
    // (the rebase setting that applies, whether pull.ff is set). Later entries win, as in git,
    // and the branch's own branch.<name>.rebase beats pull.rebase.
    let config = || {
        let branch = git_exec(root, &["branch", "--show-current"]).unwrap_or_default();
        let branch_rebase = format!("branch.{}.rebase", branch.trim());
        let (mut pull_rebase, mut branch_value, mut ff) = (None, None, false);
        for line in git_exec(root, &["config", "--list"])
            .unwrap_or_default()
            .lines()
        {
            match line.split_once('=') {
                Some(("pull.rebase", value)) => pull_rebase = Some(value.to_string()),
                Some((key, value)) if key == branch_rebase => {
                    branch_value = Some(value.to_string())
                }
                Some(("pull.ff", _)) => ff = true,
                _ => {}
            }
        }
        (branch_value.or(pull_rebase), ff)
    };
    let mut args = vec!["pull".to_string()];
    match mode {
        PullMode::GitConfig => {
            let (rebase, ff) = config();
            if rebase.is_none() && !ff {
                args.push("--no-rebase".into());
            }
        }
        PullMode::Merge => args.push("--no-rebase".into()),
        PullMode::Rebase => {
            let keep_merges = config()
                .0
                .is_some_and(|value| value == "merges" || value == "m");
            args.push(
                if keep_merges {
                    "--rebase=merges"
                } else {
                    "--rebase"
                }
                .into(),
            );
        }
        PullMode::FastForwardOnly => args.push("--ff-only".into()),
    }
    if options.autostash {
        args.push("--autostash".into());
    }
    if options.prune {
        args.push("--prune".into());
    }
    args
}

pub fn pull(root: &str, mode: PullMode, options: PullOptions) -> AppResult<()> {
    let args = pull_args(root, mode, options);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    git_exec(root, &args)?;
    Ok(())
}

/// Refuses a revision, reference or remote name that git would read as an option. git accepts
/// reference names that start with `-` (`refs/tags/--output=<file>`), and a remote hands them out
/// with any fetch; passed on a command line, `--output=<file>` makes `git diff` or `git log`
/// write over that file, and a branch named `-f` makes `git checkout` throw changes away.
pub(crate) fn not_an_option<'a>(value: &'a str, what: &str) -> AppResult<&'a str> {
    if value.starts_with('-') {
        return Err(AppError::General(format!(
            "'{value}' is not a valid {what}: git would read it as an option."
        )));
    }
    Ok(value)
}

/// `git pull <remote> <branch>`: what `mode` says, with `remote`'s `branch` instead of the
/// upstream. The upstream is left as it is.
pub fn pull_from(
    root: &str,
    mode: PullMode,
    options: PullOptions,
    remote: &str,
    branch: &str,
) -> AppResult<()> {
    let (remote, branch) = (remote.trim(), branch.trim());
    if remote.is_empty() || branch.is_empty() {
        return Err(AppError::General(
            "Choose a remote and a branch to pull from.".to_string(),
        ));
    }
    if remote.starts_with('-') || branch.starts_with('-') {
        return Err(AppError::General(format!(
            "'{remote} {branch}' is not a remote branch."
        )));
    }
    let mut args = pull_args(root, mode, options);
    args.push(remote.to_string());
    args.push(branch.to_string());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    git_exec(root, &args)?;
    Ok(())
}

/// Whether a failed `git push` is git refusing to guess where to push: with `push.default`
/// `simple` (git's default) the upstream's name must be the branch's, and here it isn't.
/// Messages are in English (`git::exec::english_messages`).
pub fn is_upstream_name_mismatch(error: &str) -> bool {
    error.contains("upstream branch of your current branch does not match")
}

/// `git push [--set-upstream] <remote> refs/heads/<branch>:refs/heads/<remote_branch>`: the
/// current branch sent to a branch the user named, which may have another name, as
/// `git push origin HEAD:main` does. With `set_upstream` it becomes the branch's upstream.
pub fn push_to(root: &str, remote: &str, remote_branch: &str, set_upstream: bool) -> AppResult<()> {
    let branch = git_exec(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .map_err(|_| {
            AppError::GitError(
                "Cannot push from detached HEAD; check out a local branch first.".to_string(),
            )
        })?
        .trim()
        .to_string();
    let (remote, remote_branch) = (remote.trim(), remote_branch.trim());
    let remote_branch = remote_branch
        .strip_prefix("refs/heads/")
        .unwrap_or(remote_branch);
    if remote.is_empty() || remote.starts_with('-') {
        return Err(AppError::General("Choose a remote to push to.".to_string()));
    }
    if git_exec(root, &["check-ref-format", "--branch", remote_branch]).is_err()
        || remote_branch.starts_with('-')
    {
        return Err(AppError::General(format!(
            "'{remote_branch}' is not a valid branch name."
        )));
    }
    let refspec = format!("refs/heads/{branch}:refs/heads/{remote_branch}");
    let mut args = vec!["push"];
    if set_upstream {
        args.push("--set-upstream");
    }
    args.extend([remote, refspec.as_str()]);
    git_exec(root, &args)?;
    Ok(())
}

/// Pushes any local branch (even if not checked out) to a specific remote and remote branch.
/// Optional force mode ("force", "forceWithLease").
pub fn push_branch_to(
    root: &str,
    local_branch: &str,
    remote: &str,
    remote_branch: &str,
    set_upstream: bool,
    force: Option<&str>,
) -> AppResult<String> {
    let local_branch = local_branch.trim();
    let remote = remote.trim();
    let remote_branch = remote_branch
        .trim()
        .strip_prefix("refs/heads/")
        .unwrap_or(remote_branch);
    if remote.is_empty() || remote.starts_with('-') {
        return Err(AppError::General("Choose a remote to push to.".to_string()));
    }
    if git_exec(root, &["check-ref-format", "--branch", local_branch]).is_err()
        || local_branch.starts_with('-')
    {
        return Err(AppError::General(format!(
            "'{local_branch}' is not a valid local branch name."
        )));
    }
    if git_exec(root, &["check-ref-format", "--branch", remote_branch]).is_err()
        || remote_branch.starts_with('-')
    {
        return Err(AppError::General(format!(
            "'{remote_branch}' is not a valid remote branch name."
        )));
    }
    let refspec = format!("refs/heads/{local_branch}:refs/heads/{remote_branch}");
    let mut args = vec!["push"];
    if set_upstream {
        args.push("--set-upstream");
    }
    // Never a bare `--force-with-lease`: the background fetch moves the remote-tracking branch,
    // which would make it always pass (see `lease_on_integrated_tip`).
    let lease;
    match force {
        Some("force") | Some("--force") => args.push("--force"),
        Some("forceWithLease") | Some("--force-with-lease") => {
            let tracking = format!("refs/remotes/{remote}/{remote_branch}");
            let remote_ref = format!("refs/heads/{remote_branch}");
            lease = lease_on_integrated_tip(root, local_branch, &tracking, Some(&remote_ref))?;
            args.push(lease.as_str());
        }
        _ => {}
    }
    args.extend([remote, refspec.as_str()]);
    let output = git_exec(root, &args)?;
    let msg = if output.trim().is_empty() {
        format!("Pushed '{local_branch}' to '{remote}/{remote_branch}'")
    } else {
        format!(
            "Pushed '{local_branch}' to '{remote}/{remote_branch}': {}",
            output.trim()
        )
    };
    Ok(msg)
}

pub fn push(root: &str, force: Option<&str>) -> AppResult<()> {
    let with_lease = matches!(force, Some("forceWithLease") | Some("--force-with-lease"));
    let mut force_args: Vec<String> = Vec::new();
    match force {
        Some("force") | Some("--force") => force_args.push("--force".into()),
        _ if with_lease => force_args.push("--force-with-lease".into()),
        _ => {}
    }

    let branch = git_exec(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .map_err(|_| {
            AppError::GitError(
                "Cannot push from detached HEAD; check out a local branch first.".to_string(),
            )
        })?
        .trim()
        .to_string();

    let upstream_ref = git_exec(
        root,
        &[
            "for-each-ref",
            "--format=%(upstream)",
            &format!("refs/heads/{}", branch),
        ],
    )?;
    let upstream_ref = upstream_ref.trim();
    if !upstream_ref.is_empty() {
        if with_lease {
            force_args = vec![lease_on_integrated_tip(root, &branch, upstream_ref, None)?];
        }
        let mut args = vec!["push"];
        args.extend(force_args.iter().map(String::as_str));
        git_exec(root, &args)?;
        return Ok(());
    }

    let remote = push_remote(root, Some(&branch)).map_err(|_| {
        let message = if git_exec(root, &["remote"]).is_ok_and(|remotes| remotes.trim().is_empty()) {
            "No remote is configured; add a remote before pushing."
        } else {
            "This branch has no upstream and multiple remotes are configured. Set branch.<name>.pushRemote or remote.pushDefault."
        };
        AppError::GitError(message.to_string())
    })?;

    // No upstream yet, but the remote may have a branch of that name already, which a fetch
    // brought as `<remote>/<branch>`: the lease is on that, never a bare one.
    if with_lease {
        let tracking = format!("refs/remotes/{remote}/{branch}");
        let remote_ref = format!("refs/heads/{branch}");
        force_args = vec![lease_on_integrated_tip(
            root,
            &branch,
            &tracking,
            Some(&remote_ref),
        )?];
    }
    let mut args = vec!["push"];
    args.extend(force_args.iter().map(String::as_str));
    args.extend(["--set-upstream", remote.as_str(), branch.as_str()]);
    git_exec(root, &args)?;
    Ok(())
}

/// The remote `git push` sends `branch` to: `branch.<name>.pushRemote`, `remote.pushDefault`,
/// `branch.<name>.remote`, then `origin`, as git chooses, or the only remote when there is no
/// `origin`. Without a branch (detached HEAD) only `remote.pushDefault` applies. An error when
/// none of those gives one: no remote, or several and none chosen.
pub fn push_remote(root: &str, branch: Option<&str>) -> AppResult<String> {
    if let Some(value) = branch {
        not_an_option(value, "branch")?;
    }
    let mut keys = vec!["remote.pushDefault".to_string()];
    if let Some(branch) = branch {
        keys.insert(0, format!("branch.{branch}.pushRemote"));
        keys.push(format!("branch.{branch}.remote"));
    }
    let configured = keys
        .iter()
        .find_map(|key| git_exec(root, &["config", "--get", key]).ok())
        .map(|remote| remote.trim().to_string())
        .filter(|remote| !remote.is_empty() && remote != ".");
    if let Some(remote) = configured {
        return Ok(remote);
    }
    let remotes = git_exec(root, &["remote"])?;
    let names: Vec<&str> = remotes
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    match names[..] {
        [] => Err(AppError::GitError(
            "No remote is configured; add a remote first.".to_string(),
        )),
        [only] => Ok(only.to_string()),
        _ if names.contains(&"origin") => Ok("origin".to_string()),
        _ => Err(AppError::GitError(format!(
            "There are several remotes ({}) and none is set for this branch: set remote.pushDefault.",
            names.join(", ")
        ))),
    }
}

/// The remote tags are pushed to and deleted from: the one `git push` uses for the current
/// branch ([`push_remote`]), so a fork whose branch pushes to `upstream`, or a repository with no
/// `origin`, gets its tags in the same place.
pub fn tag_remote(root: &str) -> AppResult<String> {
    push_remote(root, current_branch_name(root).as_deref())
}

/// The `--force-with-lease=<remote ref>:<sha>` of a safe force push of `branch`, after checking
/// that the remote branch's last known tip (`upstream_ref`, e.g. `refs/remotes/origin/main`) is
/// part of what `branch` has been: its tip now or any commit its reflog went through.
///
/// A bare `--force-with-lease` only compares the remote with `origin/main`, which every fetch
/// moves — the background fetch included — so it would overwrite commits the user never saw.
/// This is what git's `--force-if-includes` checks, done here so it works with any git version.
///
/// `remote_ref` is the branch on the remote the lease is on; `None` is the branch's upstream
/// (`branch.<name>.merge`).
fn lease_on_integrated_tip(
    root: &str,
    branch: &str,
    upstream_ref: &str,
    remote_ref: Option<&str>,
) -> AppResult<String> {
    let local = format!("refs/heads/{branch}");
    let remote_ref = match remote_ref {
        Some(remote_ref) => remote_ref.to_string(),
        None => git_exec(
            root,
            &["config", "--get", &format!("branch.{branch}.merge")],
        )
        .map(|merge| merge.trim().to_string())
        .unwrap_or_else(|_| local.clone()),
    };
    let Ok(tip) = git_exec(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{upstream_ref}^{{commit}}"),
        ],
    ) else {
        // No remote-tracking branch: nothing of the remote's is known here, so the push goes
        // only where the remote has no such branch (an empty expected value). Never a bare
        // lease, which would take whatever a fetch brings meanwhile.
        return Ok(format!("--force-with-lease={remote_ref}:"));
    };
    let tip = tip.trim().to_string();
    let mut history: Vec<String> = git_exec(root, &["log", "-g", "--format=%H", &local])
        .unwrap_or_default()
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    history.push(local.clone());
    history.sort();
    history.dedup();
    // `<tip> --not <history>`: prints the tip when no state of the branch contained it.
    let mut input = format!("{tip}\n--not\n");
    for rev in &history {
        input.push_str(rev);
        input.push('\n');
    }
    let missing = git_exec_stdin(root, &["rev-list", "-n", "1", "--stdin"], &input)?;
    if !missing.trim().is_empty() {
        let remote_branch = upstream_ref
            .strip_prefix("refs/remotes/")
            .unwrap_or(upstream_ref);
        let unseen = git_exec(root, &["rev-list", "--count", &tip, "--not", &local])
            .map(|count| count.trim().to_string())
            .unwrap_or_else(|_| "some".to_string());
        return Err(AppError::GitError(format!(
            "'{remote_branch}' has {unseen} commit(s) that '{branch}' never contained, probably \
             pushed by someone else: a force push would delete them. Pull them first, or use \
             Force (--force) if they must go."
        )));
    }
    Ok(format!("--force-with-lease={remote_ref}:{tip}"))
}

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

    let branch_name = ref_name
        .split_once('/')
        .map_or(ref_name, |(_, branch)| branch);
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
            "Checked out '{branch_name}', which has diverged from '{ref_name}' ({ahead} ahead, {behind} behind): pull to integrate"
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

/// Whether git refused to switch branches because uncommitted changes, or untracked files,
/// would be overwritten. Messages are in English (`git::exec::english_messages`).
pub fn is_checkout_blocked_by_changes(error: &str) -> bool {
    error.contains("would be overwritten by checkout")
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

pub fn create_tag(
    root: &str,
    name: &str,
    at: &str,
    message: Option<&str>,
    sign: bool,
) -> AppResult<()> {
    not_an_option(name, "tag name")?;
    not_an_option(at, "revision")?;
    let mut args = vec!["tag"];
    if sign {
        args.push("-s");
    }
    if let Some(msg) = message {
        if !sign {
            args.push("-a");
        }
        args.push("-m");
        args.push(msg);
    } else if sign {
        args.push("-m");
        args.push("");
    }
    args.push(name);
    args.push(at);
    git_exec(root, &args)?;
    Ok(())
}

pub fn create_tag_annotated(root: &str, name: &str, at: &str, message: &str) -> AppResult<()> {
    not_an_option(name, "tag name")?;
    not_an_option(at, "revision")?;
    create_tag(root, name, at, Some(message), false)
}

pub fn create_tag_signed(root: &str, name: &str, at: &str, message: Option<&str>) -> AppResult<()> {
    not_an_option(name, "tag name")?;
    not_an_option(at, "revision")?;
    create_tag(root, name, at, message, true)
}

/// Reads detailed information for a local tag, including annotation and cryptographic signature.
pub fn read_tag_detail(root: &str, tag_name: &str) -> AppResult<TagDetail> {
    not_an_option(tag_name, "tag name")?;
    let format = "%(refname:short)%00%(objecttype)%00%(objectname)%00%(*objectname)%00%(taggername)%00%(taggeremail)%00%(taggerdate:iso)%00%(contents:subject)%00%(contents:body)%00%(contents:signature)";
    let ref_spec = format!("refs/tags/{tag_name}");
    let output = git_exec(
        root,
        &["for-each-ref", &format!("--format={format}"), &ref_spec],
    )?;
    let line = output.trim();
    if line.is_empty() {
        return Err(AppError::GitError(format!("Tag '{tag_name}' not found")));
    }
    let parts: Vec<&str> = line.split('\0').collect();
    if parts.len() < 10 {
        return Err(AppError::GitError(format!(
            "Unexpected tag format for '{tag_name}'"
        )));
    }

    let name = parts[0].to_string();
    let obj_type = parts[1];
    let obj_hash = parts[2].to_string();
    let peeled = parts[3].to_string();
    let tagger_name = if parts[4].is_empty() {
        None
    } else {
        Some(parts[4].to_string())
    };
    let tagger_email = if parts[5].is_empty() {
        None
    } else {
        Some(parts[5].trim_matches(|c| c == '<' || c == '>').to_string())
    };
    let tagger_date = if parts[6].is_empty() {
        None
    } else {
        Some(parts[6].to_string())
    };
    let subject = parts[7];
    let body = parts[8];
    let signature_block = parts[9].trim();

    let is_annotated = obj_type == "tag";
    let is_signed = !signature_block.is_empty();
    let target_commit = if !peeled.is_empty() {
        peeled
    } else {
        obj_hash.clone()
    };

    let message = if is_annotated {
        let mut full_msg = String::new();
        if !subject.is_empty() {
            full_msg.push_str(subject);
        }
        if !body.is_empty() {
            if !full_msg.is_empty() {
                full_msg.push_str(
                    "

",
                );
            }
            full_msg.push_str(body);
        }
        if full_msg.is_empty() {
            None
        } else {
            Some(full_msg)
        }
    } else {
        None
    };

    let (signature_status, signature_signer, signature_key) = if is_signed {
        match crate::git::exec::git_exec_with_stderr(root, &["verify-tag", "-v", tag_name]) {
            Ok((stdout, stderr)) => {
                let combined = format!("{stderr}\n{stdout}");
                let (signer, key) = parse_verify_tag_output(&combined);
                (SignatureStatus::Good, signer, key)
            }
            Err(AppError::GitError(err_msg)) => {
                let err_lower = err_msg.to_lowercase();
                let (signer, key) = parse_verify_tag_output(&err_msg);
                let status =
                    if err_lower.contains("untrusted") || err_lower.contains("unknown validity") {
                        SignatureStatus::GoodUntrusted
                    } else if err_lower.contains("expired") {
                        SignatureStatus::Expired
                    } else if err_lower.contains("revoked") {
                        SignatureStatus::RevokedKey
                    } else if err_lower.contains("bad signature") {
                        SignatureStatus::Bad
                    } else {
                        SignatureStatus::Error
                    };
                (status, signer, key)
            }
            Err(_) => (SignatureStatus::Error, None, None),
        }
    } else {
        (SignatureStatus::None, None, None)
    };

    Ok(TagDetail {
        name,
        hash: obj_hash,
        target_commit,
        is_annotated,
        is_signed,
        tagger_name,
        tagger_email,
        tagger_date,
        message,
        signature_status,
        signature_signer,
        signature_key,
    })
}

/// Whether each of `hashes` is signed and how its signature verifies (`%G?`, checked by git
/// with gpg or ssh-keygen as configured): one `git log --no-walk` for all of them. Checking a
/// signature starts a process per signed commit, which is why the graph asks only for the rows
/// on screen instead of the whole history.
pub fn signature_statuses(
    root: &str,
    hashes: &[String],
) -> AppResult<Vec<(String, SignatureStatus)>> {
    // Unsigned commits are known in process: only the signed ones reach git.
    let signed: Vec<String>;
    let mut answers = Vec::new();
    let hashes = if crate::git::inproc::enabled()
        && let Ok(flags) = crate::git::inproc::signed_commits(root, hashes)
    {
        signed = hashes
            .iter()
            .zip(flags)
            .filter_map(|(hash, is_signed)| {
                if !is_signed {
                    answers.push((hash.clone(), SignatureStatus::None));
                }
                is_signed.then(|| hash.clone())
            })
            .collect();
        &signed[..]
    } else {
        hashes
    };
    if hashes.is_empty() {
        return Ok(answers);
    }
    let mut input = hashes.join("\n");
    input.push('\n');
    let out = git_exec_stdin(
        root,
        &["log", "--no-walk=unsorted", "--stdin", "--format=%H%x1f%G?"],
        &input,
    )?;
    answers.extend(out.lines().filter_map(|line| {
        let (hash, flag) = line.split_once('\x1f')?;
        Some((
            hash.trim().to_string(),
            SignatureStatus::from_flag(flag.chars().next().unwrap_or('N')),
        ))
    }));
    Ok(answers)
}

fn parse_verify_tag_output(output: &str) -> (Option<String>, Option<String>) {
    let mut signer = None;
    let mut key = None;
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(r#"Good "git" signature for "#)
            && let Some((s, k)) = rest.split_once(" with ")
        {
            signer = Some(s.trim().to_string());
            if let Some((_, key_val)) = k.split_once(" key ") {
                key = Some(key_val.trim().to_string());
            }
        }
        if let Some(rest) = trimmed.strip_prefix("gpg: Good signature from ") {
            signer = Some(rest.trim_matches(|c| c == '"' || c == ' ').to_string());
        }
        if let Some(idx) = trimmed.find("using RSA key ") {
            key = Some(trimmed[idx + 14..].trim().to_string());
        } else if let Some(idx) = trimmed.find("using ED25519 key ") {
            key = Some(trimmed[idx + 18..].trim().to_string());
        }
    }
    (signer, key)
}

pub fn delete_tag(root: &str, name: &str) -> AppResult<()> {
    not_an_option(name, "tag name")?;
    git_exec(root, &["tag", "-d", name])?;
    Ok(())
}

/// Pushes tag `name` to [`tag_remote`]; returns that remote.
pub fn push_tag(root: &str, name: &str) -> AppResult<String> {
    not_an_option(name, "tag name")?;
    let remote = tag_remote(root)?;
    git_exec(root, &["push", &remote, &format!("refs/tags/{name}")])?;
    if let Ok(commit) = git_exec(root, &["rev-parse", &format!("{name}^{{commit}}")]) {
        let _ = crate::remote_tags::remember_remote_tag(root, &remote, name, commit.trim());
    }
    Ok(remote)
}

/// Recreates a local tag from a remote, e.g. one that was deleted only locally.
pub fn fetch_remote_tag(root: &str, remote: &str, tag: &str) -> AppResult<()> {
    not_an_option(remote, "remote")?;
    not_an_option(tag, "tag name")?;
    let refspec = format!("refs/tags/{tag}:refs/tags/{tag}");
    git_exec(root, &["fetch", "--no-write-fetch-head", remote, &refspec])?;
    Ok(())
}

/// Deletes tag `tag_name` from `remote`, or from [`tag_remote`] when `remote` is empty.
pub fn delete_remote_tag(root: &str, remote: &str, tag_name: &str) -> AppResult<()> {
    not_an_option(remote, "remote")?;
    not_an_option(tag_name, "tag name")?;
    let remote = match remote.trim() {
        "" => tag_remote(root)?,
        remote => remote.to_string(),
    };
    let tag = tag_name.trim();
    if !tag.is_empty() {
        git_exec(
            root,
            &["push", &remote, "--delete", &format!("refs/tags/{tag}")],
        )?;
        let _ = crate::remote_tags::forget_remote_tag(root, &remote, tag);
    }
    Ok(())
}

pub fn merge(root: &str, ref_name: &str) -> AppResult<()> {
    not_an_option(ref_name, "reference")?;
    git_exec(root, &["merge", ref_name])?;
    Ok(())
}

pub fn rebase(root: &str, onto: &str, branch: Option<&str>) -> AppResult<()> {
    not_an_option(onto, "reference")?;
    if let Some(value) = branch {
        not_an_option(value, "branch")?;
    }
    let mut args = vec!["rebase", onto];
    if let Some(b) = branch {
        args.push(b);
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn reset(root: &str, hash: &str, mode: &str) -> AppResult<()> {
    not_an_option(hash, "revision")?;
    let mode_flag = format!("--{}", mode);
    git_exec(root, &["reset", &mode_flag, hash])?;
    Ok(())
}

pub fn cherry_pick(root: &str, hash: &str) -> AppResult<()> {
    not_an_option(hash, "revision")?;
    git_exec(root, &["cherry-pick", hash])?;
    Ok(())
}

pub fn cherry_pick_multiple(root: &str, hashes: &[String]) -> AppResult<()> {
    cherry_pick_with_mainline(root, hashes, None)
}

/// Cherry-picks `hashes`, oldest first. A merge commit is applied as the changes it brought to
/// its parent number `mainline` (`git cherry-pick -m`: 1 is the branch it was merged into, so
/// the merged branch's changes are picked); without one a merge is refused with a sentence
/// saying so, instead of git's "is a merge but no -m option was given".
pub fn cherry_pick_with_mainline(
    root: &str,
    hashes: &[String],
    mainline: Option<u32>,
) -> AppResult<()> {
    replay_commits(root, "cherry-pick", hashes, mainline, true)
}

pub fn revert(root: &str, hash: &str) -> AppResult<()> {
    not_an_option(hash, "revision")?;
    git_exec(root, &["revert", "--no-edit", hash])?;
    Ok(())
}

pub fn revert_multiple(root: &str, hashes: &[String]) -> AppResult<()> {
    revert_with_mainline(root, hashes, None)
}

/// Reverts `hashes`, newest first. A merge commit is reverted against its parent number
/// `mainline` (`git revert -m`: 1 is the branch it was merged into, so what the merge brought
/// goes away); without one a merge is refused with a sentence saying so.
pub fn revert_with_mainline(root: &str, hashes: &[String], mainline: Option<u32>) -> AppResult<()> {
    replay_commits(root, "revert", hashes, mainline, false)
}

/// The merge commits among `hashes`, each with its parents, first parent first.
pub fn merge_commits_among(root: &str, hashes: &[String]) -> AppResult<Vec<(String, Vec<String>)>> {
    if hashes.is_empty() {
        return Ok(Vec::new());
    }
    let mut args = vec![
        "rev-list",
        "--no-walk=unsorted",
        "--min-parents=2",
        "--parents",
    ];
    args.extend(hashes.iter().map(String::as_str));
    Ok(git_exec(root, &args)?
        .lines()
        .filter_map(|line| {
            let mut ids = line.split_whitespace().map(str::to_string);
            Some((ids.next()?, ids.collect()))
        })
        .collect())
}

fn replay_commits(
    root: &str,
    command: &str,
    hashes: &[String],
    mainline: Option<u32>,
    oldest_first: bool,
) -> AppResult<()> {
    if hashes.is_empty() {
        return Ok(());
    }
    let merges = merge_commits_among(root, hashes)?;
    let mainline_arg = match (merges.first(), mainline) {
        (Some((merge, _)), None) => {
            return Err(AppError::GitError(format!(
                "Commit {} is a merge: choose which parent's side to keep to {command} it.",
                &merge[..7.min(merge.len())]
            )));
        }
        (Some(_), Some(parent)) => {
            if let Some((merge, parents)) = merges
                .iter()
                .find(|(_, parents)| parents.len() < parent as usize)
            {
                return Err(AppError::GitError(format!(
                    "Merge {} has {} parents, not {parent}.",
                    &merge[..7.min(merge.len())],
                    parents.len()
                )));
            }
            // git >= 2.21 takes -m for the commits in the list that are not merges, too.
            Some(parent.to_string())
        }
        (None, _) => None,
    };

    let sorted_hashes = in_graph_order(root, hashes, oldest_first);

    let mut args = vec![command];
    if command == "revert" {
        args.push("--no-edit");
    }
    if let Some(parent) = mainline_arg.as_deref() {
        args.extend(["-m", parent]);
    }
    args.extend(sorted_hashes.iter().map(String::as_str));
    git_exec(root, &args)?;
    Ok(())
}

/// `hashes` as full ids in the graph's order: parents before children with `oldest_first`,
/// children first without. Commit dates alone don't give it: a rebase or a script gives several
/// commits the same second, and a selection comes in any order. The walk goes no further back
/// than the parents of the selection's common ancestor; a commit it does not reach (unrelated
/// histories) follows by date, and when git can't say, the order given stays.
fn in_graph_order(root: &str, hashes: &[String], oldest_first: bool) -> Vec<String> {
    let lines = |output: String| -> Vec<String> {
        output
            .lines()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect()
    };
    let mut by_date = vec!["rev-list", "--no-walk=sorted"];
    if oldest_first {
        by_date.push("--reverse");
    }
    by_date.extend(hashes.iter().map(String::as_str));
    let Ok(dated) = git_exec(root, &by_date).map(lines) else {
        return hashes.to_vec();
    };
    if dated.len() < 2 {
        return if dated.is_empty() {
            hashes.to_vec()
        } else {
            dated
        };
    }
    let mut base_args = vec!["merge-base", "--octopus"];
    base_args.extend(dated.iter().map(String::as_str));
    let Ok(base) = git_exec(root, &base_args).map(|base| base.trim().to_string()) else {
        return dated;
    };
    let parents_of_base = format!("{base}^@");
    let mut walk = vec!["rev-list", "--topo-order"];
    if oldest_first {
        walk.push("--reverse");
    }
    walk.extend(dated.iter().map(String::as_str));
    walk.extend(["--not", parents_of_base.as_str()]);
    let wanted: std::collections::HashSet<&str> = dated.iter().map(String::as_str).collect();
    let mut sorted: Vec<String> = git_exec(root, &walk)
        .map(lines)
        .unwrap_or_default()
        .into_iter()
        .filter(|id| wanted.contains(id.as_str()))
        .collect();
    for id in &dated {
        if !sorted.contains(id) {
            sorted.push(id.clone());
        }
    }
    sorted
}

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
    git_exec(root, &args).map_err(|error| {
        needs_newer_git(
            root,
            error,
            "staged",
            "2.35",
            "Stashing only the staged changes",
        )
    })?;
    let current_stash = latest_stash(root)?;
    if current_stash.trim() == previous_stash.trim() {
        return Err(AppError::GitError(
            "Git reported success but did not create a stash; there may be no stashable changes."
                .to_string(),
        ));
    }
    Ok(())
}

/// `error`, when it is git refusing the option `--<option>` it doesn't know yet, said with the
/// version `what` needs and the one in use (`git --version` in `root`): the README asks for a recent enough git, but nothing checks it, and
/// LTS distributions ship older ones (Ubuntu 22.04 has 2.34).
fn needs_newer_git(
    root: &str,
    error: AppError,
    option: &str,
    version: &str,
    what: &str,
) -> AppError {
    let text = error.to_string();
    let refused = [
        format!("unknown option `{option}'"),
        format!("unknown option '{option}'"),
    ]
    .iter()
    .any(|refusal| text.contains(refusal.as_str()));
    if !refused {
        return error;
    }
    let installed = git_exec(root, &["--version"]).unwrap_or_default();
    let installed = installed.trim();
    AppError::GitError(if installed.is_empty() {
        format!("{what} needs Git {version} or newer.")
    } else {
        format!("{what} needs Git {version} or newer; this is {installed}.")
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictVersions {
    pub base: Option<String>,
    pub current: Option<String>,
    pub incoming: Option<String>,
    pub working: Option<String>,
    pub working_error: Option<String>,
    /// The conflicts of `working` with each side whole (see `conflict_text`), when they could
    /// be worked out.
    pub whole_conflicts: Option<Vec<crate::conflict_text::ConflictPiece>>,
}

/// Labels for the two merge sides, e.g. `Commit 9b67bc on dev`.
/// Falls back to the generic names when the repository has no merge state.
fn short_hash(root: &str, rev: &str) -> Option<String> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::short_id(root, rev) {
            Ok(hash) => return hash,
            Err(e) => log::debug!("in-process rev-parse --short {rev} fell back to git: {e}"),
        }
    }
    git_exec(root, &["rev-parse", "--verify", "--quiet", "--short", rev])
        .ok()
        .map(|hash| hash.trim().to_string())
        .filter(|hash| !hash.is_empty())
}

/// A branch pointing at `rev`, local ones first, or `None`.
fn branch_at(root: &str, rev: &str) -> Option<String> {
    let in_process = crate::git::inproc::enabled()
        .then(|| crate::git::inproc::branches_at(root, rev))
        .and_then(|names| {
            names
                .map_err(|e| {
                    log::debug!("in-process for-each-ref --points-at fell back to git: {e}")
                })
                .ok()
        });
    let mut names: Vec<String> = match in_process {
        Some(names) => names,
        None => git_exec(
            root,
            &[
                "for-each-ref",
                "--points-at",
                rev,
                "--format=%(refname)",
                "refs/heads",
                "refs/remotes",
            ],
        )
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect(),
    };
    names.sort_by_key(|name| !name.starts_with("refs/heads/"));
    names.into_iter().next().map(|name| {
        name.strip_prefix("refs/heads/")
            .or_else(|| name.strip_prefix("refs/remotes/"))
            .unwrap_or(&name)
            .to_string()
    })
}

/// The string that starts a comment line in a commit message: `core.commentString`, else
/// `core.commentChar`, else `#`. `auto` (git picks a character the message does not use) is
/// returned as is.
fn comment_string(root: &str) -> String {
    let get = |key: &str| {
        if crate::git::inproc::enabled() {
            match crate::git::inproc::config_string(root, key) {
                Ok(value) => return value,
                Err(e) => log::debug!("in-process config --get {key} fell back to git: {e}"),
            }
        }
        git_exec(root, &["config", "--get", key]).ok()
    };
    ["core.commentString", "core.commentChar"]
        .iter()
        .find_map(|key| get(key))
        .map(|value| value.trim_end_matches(['\r', '\n']).to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "#".to_string())
}

/// The message git prepared for a stopped merge, rebase, cherry-pick or revert without the
/// comment block it appends at the end (`# Conflicts:` and the conflicted files). Only that
/// block goes: lines of the message itself that start with the comment character, such as a
/// `## Summary` heading or `#123`, stay. `comment` is [`comment_string`]; with `auto`, the
/// character in front of `Conflicts:` is taken.
pub fn without_conflicts_comment(text: &str, comment: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let block = (0..lines.len()).rev().find(|&index| {
        lines[index]
            .strip_suffix(" Conflicts:")
            .is_some_and(|prefix| {
                !prefix.is_empty()
                    && (comment == "auto" || prefix == comment)
                    && lines[index + 1..]
                        .iter()
                        .all(|after| after.trim().is_empty() || after.starts_with(prefix))
            })
    });
    lines[..block.unwrap_or(lines.len())]
        .join("\n")
        .trim()
        .to_string()
}

fn current_branch_name(root: &str) -> Option<String> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::head_branch(root) {
            Ok(branch) => return branch,
            Err(e) => log::debug!("in-process symbolic-ref HEAD fell back to git: {e}"),
        }
    }
    git_exec(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .ok()
        .map(|branch| branch.trim().to_string())
        .filter(|branch| !branch.is_empty())
}

/// Describes the in-progress `kind` operation ("merge", "rebase", "cherry-pick", "revert").
pub fn operation_detail(root: &str, kind: &str) -> Option<OperationDetail> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    let read = |name: &str| std::fs::read_to_string(git_dir.join(name)).ok();
    // A rebase commits the replayed commit with `rebase-merge/message`; am uses `rebase-apply/final-commit` or `rebase-apply/msg`; the others use MERGE_MSG.
    let message_file = if kind == "rebase" && git_dir.join("rebase-merge/message").is_file() {
        "rebase-merge/message"
    } else if kind == "am"
        || git_dir.join("rebase-apply/final-commit").is_file()
        || git_dir.join("rebase-apply/msg").is_file()
    {
        if git_dir.join("rebase-apply/final-commit").is_file() {
            "rebase-apply/final-commit"
        } else {
            "rebase-apply/msg"
        }
    } else {
        "MERGE_MSG"
    };
    let message = read(message_file)
        .map(|text| without_conflicts_comment(&text, &comment_string(root)))
        .filter(|text| !text.is_empty());
    let current = || current_branch_name(root).unwrap_or_else(|| "HEAD".to_string());
    let (source, target) = match kind {
        "merge" => (
            branch_at(root, "MERGE_HEAD")
                .or_else(|| short_hash(root, "MERGE_HEAD"))
                .unwrap_or_else(|| "MERGE_HEAD".to_string()),
            current(),
        ),
        "rebase" => {
            let state = read("rebase-merge/head-name").or_else(|| read("rebase-apply/head-name"));
            let source = state
                .map(|name| name.trim().trim_start_matches("refs/heads/").to_string())
                .filter(|name| !name.is_empty() && name != "detached HEAD")
                .unwrap_or_else(|| "HEAD".to_string());
            let onto = read("rebase-merge/onto").or_else(|| read("rebase-apply/onto"));
            let target = onto
                .map(|hash| hash.trim().to_string())
                .and_then(|hash| branch_at(root, &hash).or_else(|| short_hash(root, &hash)))
                .unwrap_or_else(|| "upstream".to_string());
            (source, target)
        }
        "cherry-pick" | "revert" => {
            let head = if kind == "revert" {
                "REVERT_HEAD"
            } else {
                "CHERRY_PICK_HEAD"
            };
            (
                short_hash(root, head)
                    .map(|hash| format!("commit {hash}"))
                    .unwrap_or_else(|| "a commit".to_string()),
                current(),
            )
        }
        "am" => {
            let msg = read("rebase-apply/final-commit")
                .or_else(|| read("rebase-apply/msg"))
                .map(|s| s.lines().next().unwrap_or("").trim().to_string())
                .unwrap_or_else(|| "patch".to_string());
            (msg, current())
        }
        _ => return None,
    };
    let stopped_at = match kind {
        "rebase" => "REBASE_HEAD",
        "revert" => "REVERT_HEAD",
        "cherry-pick" => "CHERRY_PICK_HEAD",
        _ => "MERGE_HEAD",
    };
    let (current_step, total_steps) = operation_steps(root, &git_dir, kind);
    Some(OperationDetail {
        kind: kind.to_string(),
        source,
        target,
        message,
        commit: short_hash(root, stopped_at),
        current_step,
        total_steps,
    })
}

/// Reads the current (1-based) commit step and total commit count of an in-progress operation
/// from `.git/` state files and in-process commit walk (falling back to `git rev-list` when
/// `ctrlgit.git.inProcessReads` is off), so it survives interrupting or closing the application.
fn operation_steps(root: &str, git_dir: &Path, kind: &str) -> (Option<usize>, Option<usize>) {
    let read = |name: &str| std::fs::read_to_string(git_dir.join(name)).ok();
    let is_commit_cmd = |line: &str| {
        let cmd = line.split_whitespace().next().unwrap_or("");
        matches!(
            cmd,
            "pick"
                | "p"
                | "reword"
                | "r"
                | "edit"
                | "e"
                | "squash"
                | "s"
                | "fixup"
                | "f"
                | "merge"
                | "m"
                | "revert"
        )
    };
    match kind {
        "rebase" => {
            let done_commits = read("rebase-merge/done")
                .map(|text| text.lines().filter(|l| is_commit_cmd(l.trim())).count())
                .unwrap_or(0);
            let todo_commits = read("rebase-merge/git-rebase-todo")
                .map(|text| text.lines().filter(|l| is_commit_cmd(l.trim())).count())
                .unwrap_or(0);
            if done_commits + todo_commits > 0 {
                let total = done_commits + todo_commits;
                let current = done_commits.clamp(1, total);
                return (Some(current), Some(total));
            }
            let cur = read("rebase-merge/msgnum")
                .or_else(|| read("rebase-apply/next"))
                .and_then(|s| s.trim().parse::<usize>().ok());
            let tot = read("rebase-merge/end")
                .or_else(|| read("rebase-apply/last"))
                .and_then(|s| s.trim().parse::<usize>().ok());
            if let (Some(c), Some(t)) = (cur, tot)
                && t > 0
            {
                return (Some(c.clamp(1, t)), Some(t));
            }
            (None, None)
        }
        "cherry-pick" | "revert" => {
            if let Some(todo) = read("sequencer/todo") {
                let todo_commits = todo
                    .lines()
                    .filter(|l| {
                        let t = l.trim();
                        !t.is_empty() && !t.starts_with('#')
                    })
                    .count();
                let seq_head = read("sequencer/head")
                    .or_else(|| read("sequencer/abort-safety"))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                let applied = if !seq_head.is_empty() {
                    let in_process = crate::git::inproc::enabled()
                        .then(|| crate::git::inproc::first_parent_count_since(root, &seq_head))
                        .and_then(|res| {
                            res.map_err(|e| {
                                log::debug!("in-process rev-list --count fell back to git: {e}")
                            })
                            .ok()
                        });
                    match in_process {
                        Some(count) => count,
                        None => git_exec(
                            root,
                            &[
                                "rev-list",
                                "--count",
                                "--first-parent",
                                &format!("{seq_head}..HEAD"),
                            ],
                        )
                        .ok()
                        .and_then(|out| out.trim().parse::<usize>().ok())
                        .unwrap_or(0),
                    }
                } else {
                    0
                };
                let total = applied + todo_commits.max(1);
                let current = (applied + 1).min(total);
                (Some(current), Some(total))
            } else {
                (Some(1), Some(1))
            }
        }
        _ => (None, None),
    }
}

/// Labels for the two sides of a conflict: "Commit <hash> on <branch>" for what is checked out
/// (A) and for what is coming in (B), for merges, rebases, cherry-picks and reverts.
pub fn get_merge_side_labels(root: &str) -> (String, String) {
    crate::git::inproc::config_checked_once(|| merge_side_labels(root))
}

fn merge_side_labels(root: &str) -> (String, String) {
    let kind = crate::git::gitdir::detect_operation(Path::new(root));
    let detail = kind
        .as_deref()
        .and_then(|kind| operation_detail(root, kind));
    let incoming_hash = [
        "MERGE_HEAD",
        "REBASE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
    ]
    .into_iter()
    .find_map(|rev| short_hash(root, rev));

    let label = |hash: Option<String>, joiner: &str, place: Option<&str>, fallback: &str| match (
        hash, place,
    ) {
        (Some(hash), Some(place)) => format!("Commit {hash} {joiner} {place}"),
        (Some(hash), None) => format!("Commit {hash}"),
        _ => fallback.to_string(),
    };
    let (current_place, incoming_place, incoming_joiner) = match &detail {
        Some(detail) if detail.kind == "rebase" => (
            Some(detail.target.as_str()),
            Some(detail.source.as_str()),
            "from",
        ),
        Some(detail) if detail.kind == "merge" => (
            Some(detail.target.as_str()),
            Some(detail.source.as_str()),
            "on",
        ),
        Some(detail) => (Some(detail.target.as_str()), None, "on"),
        None => (None, None, "on"),
    };
    let current_place = current_place
        .map(str::to_string)
        .or_else(|| current_branch_name(root));
    let current = label(
        short_hash(root, "HEAD"),
        "on",
        current_place.as_deref().filter(|place| *place != "HEAD"),
        "Current (ours)",
    );
    let incoming = label(
        incoming_hash,
        incoming_joiner,
        incoming_place,
        "Incoming (theirs)",
    );
    (current, incoming)
}

/// Finishes the in-progress operation once its conflicts are resolved, without an editor. A
/// merge commits with `message` (or git's prepared one). For a rebase, cherry-pick or revert,
/// `message` replaces the message of the commit being replayed: git reads it from
/// `rebase-merge/message` (rebase) or `MERGE_MSG` (cherry-pick, revert) when continuing.
pub fn continue_operation(root: &str, kind: &str, message: Option<&str>) -> AppResult<()> {
    let actual_kind = operation_kind(root, kind);
    continue_operation_with(root, actual_kind, message, false)
}

/// Continues a rebase, cherry-pick or revert that a repository hook stopped (`prepare-commit-msg`
/// on a rebase's detached HEAD, `commit-msg` on another branch's issue id), this once without
/// the hooks.
pub fn continue_operation_without_hooks(
    root: &str,
    kind: &str,
    message: Option<&str>,
) -> AppResult<()> {
    let actual_kind = operation_kind(root, kind);
    if !matches!(actual_kind, "rebase" | "cherry-pick" | "revert" | "am") {
        return Err(AppError::GitError(format!(
            "A {actual_kind} is not continued without hooks."
        )));
    }
    continue_operation_with(root, actual_kind, message, true)
}

fn continue_operation_with(
    root: &str,
    kind: &str,
    message: Option<&str>,
    skip_hooks: bool,
) -> AppResult<()> {
    // "Skip hooks when replaying commits" covers the commit of the stopped step too, which a
    // continue with a typed message makes with `git commit`.
    let skip_hooks = skip_hooks || crate::git::exec::skip_hooks_when_replaying();
    let no_editor = [("GIT_EDITOR", "true")];
    if kind == "rebase"
        && let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root))
    {
        stop_rescheduled_rebase_step(root, &dirs.git_dir.join("rebase-merge"));
    }
    if let (Some(message), true) = (
        message.map(str::trim).filter(|message| !message.is_empty()),
        matches!(kind, "rebase" | "cherry-pick" | "revert" | "am"),
    ) {
        let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))
            .ok_or_else(|| AppError::GitError("Could not find the .git directory".to_string()))?
            .git_dir;
        let file = if kind == "rebase" {
            git_dir.join("rebase-merge/message")
        } else if kind == "am" {
            let _ = std::fs::write(
                git_dir.join("rebase-apply/final-commit"),
                format!("{message}\n"),
            );
            git_dir.join("rebase-apply/msg")
        } else {
            git_dir.join("MERGE_MSG")
        };
        if (kind != "rebase" && kind != "am") || file.is_file() {
            std::fs::write(&file, format!("{message}\n"))?;
        }
    }
    match kind {
        "merge" => match message.map(str::trim).filter(|message| !message.is_empty()) {
            Some(message) => {
                // As typed in the box: its lines starting with `#` are part of it.
                git_exec_stdin(
                    root,
                    &["commit", "--cleanup=whitespace", "-F", "-"],
                    message,
                )?;
            }
            None => {
                git_exec_env(root, &["commit", "--no-edit"], &no_editor)?;
            }
        },
        "am" => {
            let hooks_path = if skip_hooks {
                let dir = crate::git::exec::no_hooks_dir().ok_or_else(|| {
                    AppError::GitError("Could not create an empty hooks folder.".to_string())
                })?;
                Some(format!("core.hooksPath={}", dir.display()))
            } else {
                None
            };
            let mut args: Vec<&str> = match &hooks_path {
                Some(hooks_path) => vec!["-c", hooks_path.as_str()],
                None => Vec::new(),
            };
            args.extend(["am", "--continue"]);
            git_exec_env(root, &args, &no_editor)?;
        }
        "rebase" | "cherry-pick" | "revert" => {
            let hooks_path = if skip_hooks {
                let dir = crate::git::exec::no_hooks_dir().ok_or_else(|| {
                    AppError::GitError("Could not create an empty hooks folder.".to_string())
                })?;
                Some(format!("core.hooksPath={}", dir.display()))
            } else {
                None
            };
            let hooks: Vec<&str> = match &hooks_path {
                Some(hooks_path) => vec!["-c", hooks_path.as_str()],
                None => Vec::new(),
            };
            // The message written above is the one typed in the box, without git's comments:
            // its lines starting with `#` are kept. A rebase commits it through the editor, so
            // `scissors` cuts only the template git appends below its `>8` line. A cherry-pick
            // or revert continued by git commits with `--cleanup=strip` whatever the
            // configuration says: the stopped commit is committed here, as git does it but with
            // `whitespace`, and git goes on with the commits left, if any.
            let typed = message.is_some_and(|message| !message.trim().is_empty());
            let result = if typed && kind != "rebase" {
                let mut commit = hooks.clone();
                commit.extend(["commit", "--no-edit", "--cleanup=whitespace"]);
                git_exec_env(root, &commit, &no_editor).and_then(|_| {
                    if crate::git::gitdir::detect_operation(Path::new(root)).as_deref()
                        != Some(kind)
                    {
                        return Ok(String::new());
                    }
                    let mut next = hooks.clone();
                    next.extend([kind, "--continue"]);
                    git_exec_env(root, &next, &no_editor)
                })
            } else {
                let mut args = hooks.clone();
                if typed {
                    args.extend(["-c", "commit.cleanup=scissors"]);
                }
                args.extend([kind, "--continue"]);
                git_exec_env(root, &args, &no_editor)
            };
            if let Err(ref e) = result
                && e.to_string().contains("'git am' is in progress")
            {
                git_exec_env(root, &["am", "--continue"], &no_editor)?;
                return Ok(());
            }
            if kind == "rebase" {
                crate::interactive_rebase::clean_rebase_work_dir(root);
            }
            result?;
        }
        other => {
            return Err(AppError::GitError(format!(
                "No {other} in progress to continue."
            )));
        }
    }
    Ok(())
}

/// Git before 2.56 reschedules a rebase step whose commit a hook refused: the step goes back to
/// the top of the todo list with its changes still staged, but without the `message` and
/// `stopped-sha` files of a step stopped by a conflict, and `git rebase --continue` then refuses
/// the staged changes. Such a step becomes the stop git 2.56 makes of it, so continuing commits
/// those changes with the replayed commit's message and goes on with the next step. A squash or
/// fixup is left to git: its message depends on the rest of the chain.
fn stop_rescheduled_rebase_step(root: &str, rebase_dir: &Path) {
    if rebase_dir.join("message").exists()
        || rebase_dir.join("stopped-sha").exists()
        || !rebase_dir.join("author-script").is_file()
    {
        return;
    }
    let Ok(stopped) = git_exec(root, &["rev-parse", "--verify", "-q", "REBASE_HEAD"]) else {
        return;
    };
    let stopped = stopped.trim();
    let todo_path = rebase_dir.join("git-rebase-todo");
    let Ok(todo) = std::fs::read_to_string(&todo_path) else {
        return;
    };
    let Some((offset, line)) = todo
        .split_inclusive('\n')
        .scan(0, |offset, line| {
            let start = *offset;
            *offset += line.len();
            Some((start, line))
        })
        .find(|(_, line)| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
    else {
        return;
    };
    let mut words = line.split_whitespace();
    let is_pick = matches!(
        words.next(),
        Some("pick" | "p" | "reword" | "r" | "edit" | "e")
    );
    let is_stopped = words
        .next()
        .is_some_and(|hash| hash.len() >= 4 && stopped.starts_with(hash));
    if !is_pick || !is_stopped || !has_staged_changes(root) {
        return;
    }
    let Ok(message) = git_exec(root, &["log", "-1", "--format=%B", stopped]) else {
        return;
    };
    let rest = format!("{}{}", &todo[..offset], &todo[offset + line.len()..]);
    let _ = std::fs::write(
        rebase_dir.join("message"),
        format!("{}\n", message.trim_end()),
    )
    .and_then(|_| std::fs::write(rebase_dir.join("stopped-sha"), format!("{stopped}\n")))
    .and_then(|_| std::fs::write(&todo_path, rest));
}

/// `kind` as git sees it: a "rebase" whose `rebase-apply` folder was left by `git am` (an
/// `applying` file, or no `rebasing` one) is an `am`, continued and aborted as such.
fn operation_kind<'a>(root: &str, kind: &'a str) -> &'a str {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root)).map(|d| d.git_dir);
    let is_am = kind == "am"
        || (kind == "rebase"
            && git_dir.as_ref().is_some_and(|d| {
                d.join("rebase-apply/applying").exists()
                    || (!d.join("rebase-apply/rebasing").exists()
                        && d.join("rebase-apply").exists())
            }));
    if is_am { "am" } else { kind }
}

/// Aborts the in-progress operation, restoring the state from before it started.
pub fn abort_operation(root: &str, kind: &str) -> AppResult<()> {
    let actual_kind = operation_kind(root, kind);

    match actual_kind {
        "merge" | "rebase" | "cherry-pick" | "revert" | "am" => {
            let res = git_exec(root, &[actual_kind, "--abort"]);
            if let Err(ref e) = res
                && e.to_string().contains("'git am' is in progress")
                && actual_kind != "am"
            {
                return git_exec(root, &["am", "--abort"]).map(|_| ());
            }
            if actual_kind == "rebase" {
                crate::interactive_rebase::clean_rebase_work_dir(root);
            }
            res?;
            Ok(())
        }
        other => Err(AppError::GitError(format!(
            "No {other} in progress to abort."
        ))),
    }
}

/// How old a lock file must be before CtrlGit offers to remove it. Age alone doesn't make a lock
/// stale: git holds `index.lock` for the whole of a checkout, merge or `commit -a` with its hooks
/// (an LFS download, a test suite in `pre-commit`), so the offer also waits for every git CtrlGit
/// runs in the repository, and says that another program may still be at work.
pub const STALE_LOCK_AGE: std::time::Duration = std::time::Duration::from_secs(30);

/// A lock file in the worktree's Git directory (`index.lock`, `HEAD.lock`) left by a Git command
/// that was stopped midway, such as when CtrlGit was closed during a rebase: every later
/// command that writes the index fails until it is removed. Returns its path and age, or `None`
/// when there is none or it is recent enough to belong to a command still running.
pub fn stale_lock_file(root: &str) -> Option<(std::path::PathBuf, std::time::Duration)> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    ["index.lock", "HEAD.lock"].into_iter().find_map(|name| {
        let path = git_dir.join(name);
        let age = std::fs::metadata(&path)
            .ok()?
            .modified()
            .ok()?
            .elapsed()
            .unwrap_or_default();
        (age >= STALE_LOCK_AGE).then_some((path, age))
    })
}

/// Removes the lock file [`stale_lock_file`] found, if it is still there and still stale.
pub fn remove_stale_lock_file(root: &str) -> AppResult<String> {
    let (path, _) = stale_lock_file(root)
        .ok_or_else(|| AppError::General("No stale Git lock file to remove.".to_string()))?;
    std::fs::remove_file(&path)?;
    Ok(path.display().to_string())
}

/// Whether a git error says a lock file is in the way ("Unable to create '.../index.lock':
/// File exists").
pub fn is_lock_file_error(error: &str) -> bool {
    error.contains(".lock")
        && (error.contains("File exists") || error.contains("Another git process"))
}

/// Skips the commit a rebase, cherry-pick or revert stopped at, dropping its changes (and any
/// resolution of them) and going on with the next one. The way past a commit that became empty
/// once its conflicts were resolved, which a cherry-pick or revert cannot continue with.
pub fn skip_operation(root: &str, kind: &str) -> AppResult<()> {
    let actual_kind = operation_kind(root, kind);

    match actual_kind {
        "rebase" | "cherry-pick" | "revert" | "am" => {
            let res = git_exec_env(root, &[actual_kind, "--skip"], &[("GIT_EDITOR", "true")]);
            if let Err(ref e) = res
                && e.to_string().contains("'git am' is in progress")
                && actual_kind != "am"
            {
                return git_exec_env(root, &["am", "--skip"], &[("GIT_EDITOR", "true")])
                    .map(|_| ());
            }
            if actual_kind == "rebase" {
                crate::interactive_rebase::clean_rebase_work_dir(root);
            }
            res?;
            Ok(())
        }
        other => Err(AppError::GitError(format!(
            "A {other} has no commit to skip."
        ))),
    }
}

pub fn get_unresolved_conflict_paths(root: &str) -> AppResult<Vec<String>> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::unmerged_paths(root) {
            Ok(paths) => return Ok(paths),
            Err(e) => log::debug!("in-process ls-files --unmerged fell back to git: {e}"),
        }
    }
    let output = git_exec(root, &["ls-files", "--unmerged", "-z"])?;
    let mut paths = std::collections::BTreeSet::new();
    for entry in output.split('\0').filter(|entry| !entry.is_empty()) {
        if let Some((_, path)) = entry.split_once('\t') {
            paths.insert(path.to_string());
        }
    }
    Ok(paths.into_iter().collect())
}

/// Parses `git ls-files` stage records (`<mode> <hash> <stage>\t<path>\0`) into a map by path.
fn parse_stage_records(
    output: &str,
) -> std::collections::BTreeMap<String, Vec<(String, String, u8)>> {
    let mut by_path: std::collections::BTreeMap<String, Vec<(String, String, u8)>> =
        std::collections::BTreeMap::new();
    for entry in output.split('\0').filter(|entry| !entry.is_empty()) {
        let Some((meta, path)) = entry.split_once('\t') else {
            continue;
        };
        let mut parts = meta.split_whitespace();
        let (Some(mode), Some(hash), Some(stage_str)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Ok(stage) = stage_str.parse::<u8>() else {
            continue;
        };
        by_path.entry(path.to_string()).or_default().push((
            mode.to_string(),
            hash.to_string(),
            stage,
        ));
    }
    by_path
}

/// Restores conflicted files of the current commit/operation back to their initial unmerged state
/// (including files already staged/marked resolved, via Git's `REUC` resolve-undo index records).
/// When `paths` is `None`, resets every conflict of the current commit; otherwise resets only the
/// requested `paths`. Returns how many files were reset.
pub fn restart_conflict_resolution(root: &str, paths: Option<&[String]>) -> AppResult<usize> {
    let unmerged = if crate::git::inproc::enabled() {
        match crate::git::inproc::unmerged_stage_records(root) {
            Ok(records) => records,
            Err(e) => {
                log::debug!("in-process ls-files --unmerged fell back to git: {e}");
                let out = git_exec(root, &["ls-files", "--unmerged", "-z"]).unwrap_or_default();
                parse_stage_records(&out)
            }
        }
    } else {
        let out = git_exec(root, &["ls-files", "--unmerged", "-z"]).unwrap_or_default();
        parse_stage_records(&out)
    };
    let need_resolve_undo = match paths {
        None => true,
        Some(filter) => filter.iter().any(|p| !unmerged.contains_key(p)),
    };
    let resolve_undo = if need_resolve_undo {
        let resolve_undo_out =
            git_exec(root, &["ls-files", "--resolve-undo", "-z"]).unwrap_or_default();
        parse_stage_records(&resolve_undo_out)
    } else {
        std::collections::BTreeMap::new()
    };

    let mut targets: std::collections::BTreeSet<String> = resolve_undo
        .keys()
        .chain(unmerged.keys())
        .cloned()
        .collect();
    if let Some(filter) = paths {
        let wanted: std::collections::HashSet<&str> = filter.iter().map(String::as_str).collect();
        targets.retain(|p| wanted.contains(p.as_str()));
    }
    if targets.is_empty() {
        return Ok(0);
    }

    let target_list: Vec<String> = targets.iter().cloned().collect();
    for batch in command_line_batches(&target_list) {
        let batch_paths: Vec<String> = batch.iter().map(|p| format!(":(literal){p}")).collect();
        if git_exec_paths(root, &["checkout", "--conflict=merge"], &batch_paths).is_ok() {
            continue;
        }
        for (path, literal_path) in batch.iter().zip(&batch_paths) {
            if git_exec_paths(
                root,
                &["checkout", "--conflict=merge"],
                std::slice::from_ref(literal_path),
            )
            .is_ok()
            {
                continue;
            }
            // Modify/delete or add/add conflict where a stage is missing: restore stages from
            // resolve-undo if the file was already staged/removed, then restore the working file.
            if let Some(entries) = resolve_undo.get(path) {
                let mut info = format!("0 0000000000000000000000000000000000000000\t{path}\n");
                for (mode, hash, stage) in entries {
                    info.push_str(&format!("{mode} {hash} {stage}\t{path}\n"));
                }
                git_exec_stdin(root, &["update-index", "--index-info"], &info)?;
            }
            let stages = resolve_undo.get(path).or_else(|| unmerged.get(path));
            if let Some(entries) = stages {
                let has_stage = |s: u8| entries.iter().any(|(_, _, stage)| *stage == s);
                if has_stage(2) {
                    let _ = git_exec_paths(
                        root,
                        &["checkout", "--stage=2"],
                        std::slice::from_ref(literal_path),
                    );
                } else if has_stage(3) {
                    let _ = git_exec_paths(
                        root,
                        &["checkout", "--stage=3"],
                        std::slice::from_ref(literal_path),
                    );
                }
            }
        }
    }
    Ok(targets.len())
}

pub fn get_conflict_versions(root: &str, path: &str) -> AppResult<ConflictVersions> {
    crate::git::inproc::config_checked_once(|| conflict_versions(root, path))
}

fn conflict_versions(root: &str, path: &str) -> AppResult<ConflictVersions> {
    let stage_entries = conflict_stage_entries(root, path)?;
    let is_gitlink = stage_entries.values().any(|(mode, _)| mode == "160000");
    // The three versions in one in-process read; git shows each one otherwise.
    let blobs: Vec<(u8, &str)> = (1..=3)
        .filter_map(|stage| match stage_entries.get(&stage) {
            Some((mode, object_id)) if mode != "160000" => Some((stage, object_id.as_str())),
            _ => None,
        })
        .collect();
    let mut texts: std::collections::HashMap<u8, String> = std::collections::HashMap::new();
    if crate::git::inproc::enabled() && !blobs.is_empty() {
        let ids: Vec<&str> = blobs.iter().map(|(_, id)| *id).collect();
        match crate::git::inproc::blob_texts(root, &ids) {
            Ok(found) => texts = blobs.iter().map(|(stage, _)| *stage).zip(found).collect(),
            Err(e) => log::debug!("in-process conflict versions fell back to git: {e}"),
        }
    }
    let stage_content = |stage: u8| -> AppResult<Option<String>> {
        if let Some((mode, object_id)) = stage_entries.get(&stage) {
            if mode == "160000" {
                return Ok(Some(object_id.clone()));
            }
            if let Some(text) = texts.get(&stage) {
                return Ok(Some(text.clone()));
            }
            git_exec(root, &["show", &format!(":{stage}:{path}")]).map(Some)
        } else {
            Ok(None)
        }
    };

    let relative_path = std::path::Path::new(path);
    if relative_path
        .components()
        .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(AppError::General(
            "Conflict path must be relative to the repository".to_string(),
        ));
    }
    let canonical_root = std::path::Path::new(root).canonicalize()?;
    let full_path = canonical_root.join(relative_path);
    let parent_missing = match full_path
        .parent()
        .ok_or_else(|| AppError::General("Conflict path has no parent directory".to_string()))?
        .canonicalize()
    {
        Ok(parent) if parent.starts_with(&canonical_root) => false,
        Ok(_) => {
            return Err(AppError::General(
                "Conflict path resolves outside the repository".to_string(),
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Err(error) => return Err(AppError::IoError(error)),
    };
    if parent_missing {
        return Ok(ConflictVersions {
            base: stage_content(1)?,
            current: stage_content(2)?,
            incoming: stage_content(3)?,
            working: None,
            working_error: is_gitlink.then(|| {
                "The working-tree entry is a submodule; choose one of its commits.".into()
            }),
            whole_conflicts: None,
        });
    }
    let working_result = if is_gitlink {
        (
            None,
            Some("The working-tree entry is a submodule; choose one of its commits.".into()),
        )
    } else {
        match std::fs::symlink_metadata(&full_path) {
            Ok(metadata) if metadata.is_dir() => (
                None,
                Some("The working-tree entry is not a regular file.".into()),
            ),
            Ok(metadata) if metadata.file_type().is_symlink() => (
                None,
                Some("The working-tree entry is a symbolic link; text preview is disabled.".into()),
            ),
            Ok(metadata) if !metadata.is_file() => (
                None,
                Some("The working-tree entry is not a regular file.".into()),
            ),
            Ok(_) => match std::fs::read_to_string(full_path) {
                Ok(content) if content.contains('\0') => (
                    None,
                    Some(
                        "The working file is binary or not UTF-8; use a side or external editor."
                            .into(),
                    ),
                ),
                Ok(content) => (Some(content), None),
                Err(error) if error.kind() == std::io::ErrorKind::InvalidData => (
                    None,
                    Some(
                        "The working file is binary or not UTF-8; use a side or external editor."
                            .into(),
                    ),
                ),
                Err(error) => return Err(AppError::IoError(error)),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (None, None),
            Err(error) => return Err(AppError::IoError(error)),
        }
    };

    let (base, current, incoming) = (stage_content(1)?, stage_content(2)?, stage_content(3)?);
    // Both sides must exist; a file both added has no base.
    let whole_conflicts = match (
        working_result.0.as_deref(),
        current.as_deref(),
        incoming.as_deref(),
    ) {
        (Some(working), Some(current), Some(incoming)) if working.contains("<<<<<<<") => {
            crate::conflict_text::widen_conflicts(
                working,
                base.as_deref().unwrap_or_default(),
                current,
                incoming,
            )
        }
        _ => None,
    };
    Ok(ConflictVersions {
        base,
        current,
        incoming,
        working: working_result.0,
        working_error: working_result.1,
        whole_conflicts,
    })
}

pub fn resolve_conflict_with_side(root: &str, path: &str, use_current: bool) -> AppResult<()> {
    let stage_entries = conflict_stage_entries(root, path)?;
    let stage = if use_current { 2 } else { 3 };
    let literal_path = format!(":(literal){path}");
    if let Some((mode, object_id)) = stage_entries.get(&stage) {
        if mode == "160000" {
            git_exec(
                root,
                &[
                    "update-index",
                    "--add",
                    "--cacheinfo",
                    "160000",
                    object_id,
                    path,
                ],
            )?;
            git_exec(root, &["submodule", "update", "--", &literal_path])?;
            return Ok(());
        }
        let side = if use_current { "--ours" } else { "--theirs" };
        git_exec(root, &["checkout", side, "--", &literal_path])?;
        git_exec(root, &["add", "--", &literal_path])?;
    } else {
        git_exec(root, &["rm", "-f", "--", &literal_path])?;
    }
    Ok(())
}

/// Keeps the common ancestor of a conflict, as a checkout would write it: `git checkout-index`
/// applies the filters and the mode that writing out the blob would miss.
pub fn resolve_conflict_with_base(root: &str, path: &str) -> AppResult<()> {
    let stage_entries = conflict_stage_entries(root, path)?;
    let Some((mode, object_id)) = stage_entries.get(&1) else {
        return Err(AppError::General(format!(
            "'{path}' has no base version to keep."
        )));
    };
    let literal_path = format!(":(literal){path}");
    if mode == "160000" {
        git_exec(
            root,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                "160000",
                object_id,
                path,
            ],
        )?;
        git_exec(root, &["submodule", "update", "--", &literal_path])?;
        return Ok(());
    }
    git_exec(
        root,
        &["checkout-index", "--stage=1", "--force", "--", path],
    )?;
    git_exec(root, &["add", "--", &literal_path])?;
    Ok(())
}

pub fn mark_conflict_resolved(root: &str, path: &str) -> AppResult<()> {
    let literal_path = format!(":(literal){path}");
    let marker_size = conflict_marker_sizes_to_check(root, &[path])
        .get(path)
        .copied()
        .unwrap_or(7);
    if resolved_file_exists(root, path, Some(marker_size))? {
        git_exec(root, &["add", "--", &literal_path])?;
    } else {
        git_exec(root, &["rm", "-f", "--", &literal_path])?;
    }
    Ok(())
}

/// The error of a file marked resolved with conflict markers still in it; see
/// [`is_conflict_markers_error`].
const CONFLICT_MARKERS_REMAIN: &str =
    "Conflict markers remain in the working file; resolve them before staging.";

/// Whether `error` is the refusal to mark a file resolved because it still has conflict
/// markers, which [`mark_conflicts_resolved_with_markers`] can override.
pub fn is_conflict_markers_error(error: &AppError) -> bool {
    matches!(error, AppError::General(message) if message == CONFLICT_MARKERS_REMAIN)
}

/// Checks that `path` is a conflict that can be staged as it is on disk: whether it still
/// exists (staged with `git add`) or was deleted (`git rm`). Conflict markers of `marker_size`
/// left in it are an error; with `None` they are allowed.
fn resolved_file_exists(root: &str, path: &str, marker_size: Option<usize>) -> AppResult<bool> {
    conflict_stage_numbers(root, path)?;
    let file_path = std::path::Path::new(root).join(path);
    match std::fs::read_to_string(file_path) {
        Ok(content) => {
            if marker_size
                .is_some_and(|size| crate::mergetool::has_conflict_markers_of_size(&content, size))
            {
                return Err(AppError::General(CONFLICT_MARKERS_REMAIN.to_string()));
            }
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::InvalidData => Ok(true),
        Err(error) => Err(AppError::IoError(error)),
    }
}

/// [`mark_conflict_resolved`] on every one of `paths`, with one `git add` (and one `git rm` for
/// deleted files) per command line's worth of paths instead of one per file. A batch git
/// refuses is retried file by file, so the others are still staged. Returns the files that
/// could not be marked, with why.
pub fn mark_conflicts_resolved(root: &str, paths: &[String]) -> Vec<(String, AppError)> {
    mark_conflicts_resolved_checked(root, paths, false)
}

/// [`mark_conflicts_resolved`] even when conflict markers remain in them, as `git add` does:
/// for a file whose content really has marker-like lines, after the user confirmed.
pub fn mark_conflicts_resolved_with_markers(
    root: &str,
    paths: &[String],
) -> Vec<(String, AppError)> {
    mark_conflicts_resolved_checked(root, paths, true)
}

/// The marker size of those of `paths` that have a line that could be a conflict marker, read
/// with one `git check-attr` and only when there is such a file; the others use the default.
fn conflict_marker_sizes_to_check(
    root: &str,
    paths: &[&str],
) -> std::collections::HashMap<String, usize> {
    let suspects: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|path| {
            std::fs::read_to_string(Path::new(root).join(path))
                .is_ok_and(|text| crate::mergetool::may_have_conflict_markers(&text))
        })
        .collect();
    crate::mergetool::conflict_marker_sizes(root, &suspects)
}

fn mark_conflicts_resolved_checked(
    root: &str,
    paths: &[String],
    allow_markers: bool,
) -> Vec<(String, AppError)> {
    let mut failures = Vec::new();
    let (mut add, mut remove) = (Vec::new(), Vec::new());
    let sizes = if allow_markers {
        Default::default()
    } else {
        conflict_marker_sizes_to_check(root, &paths.iter().map(String::as_str).collect::<Vec<_>>())
    };
    for path in paths {
        let marker_size = (!allow_markers).then(|| sizes.get(path).copied().unwrap_or(7));
        match resolved_file_exists(root, path, marker_size) {
            Ok(true) => add.push(path.clone()),
            Ok(false) => remove.push(path.clone()),
            Err(error) => failures.push((path.clone(), error)),
        }
    }
    for (command, paths) in [(&["add"][..], add), (&["rm", "-f"][..], remove)] {
        for batch in command_line_batches(&paths) {
            let literal = |path: &String| format!(":(literal){path}");
            let batch_paths: Vec<String> = batch.iter().map(literal).collect();
            if git_exec_paths(root, command, &batch_paths).is_ok() {
                continue;
            }
            for (path, literal_path) in batch.iter().zip(&batch_paths) {
                if let Err(error) =
                    git_exec_paths(root, command, std::slice::from_ref(literal_path))
                {
                    failures.push((path.clone(), error));
                }
            }
        }
    }
    failures
}

/// `core.autocrlf` as set in this repository's config (`global` false) or the user's global
/// config: `true`, `input`, `false`, or `None` when unset there.
pub fn get_autocrlf(root: &str, global: bool) -> Option<String> {
    let mut args = vec!["config"];
    if global {
        args.push("--global");
    } else {
        args.push("--local");
    }
    args.extend(["--get", "core.autocrlf"]);
    let dir = if root.is_empty() { "." } else { root };
    git_exec(dir, &args)
        .ok()
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

/// Sets `core.autocrlf` in this repository's config or the global one; `None` removes it, so
/// the other level (or git's default, `false`) applies.
pub fn set_autocrlf(root: &str, global: bool, value: Option<&str>) -> AppResult<()> {
    if let Some(value) = value
        && !matches!(value, "true" | "input" | "false")
    {
        return Err(AppError::General(format!(
            "Invalid core.autocrlf value: {value}"
        )));
    }
    let scope = if global { "--global" } else { "--local" };
    let dir = if root.is_empty() { "." } else { root };
    match value {
        Some(value) => git_exec(dir, &["config", scope, "core.autocrlf", value]).map(|_| ()),
        None => {
            if get_autocrlf(root, global).is_some() {
                git_exec(dir, &["config", scope, "--unset", "core.autocrlf"])?;
            }
            Ok(())
        }
    }
}

/// Line endings of a file CtrlGit writes (the `ctrlgit.editor.lineEnding` setting).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    /// Keep the file's own: all LF or all CRLF, as the file on disk has them; a file that mixes
    /// both is written as given.
    Auto,
    Lf,
    Crlf,
}

impl LineEnding {
    pub fn from_setting(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "lf" => LineEnding::Lf,
            "crlf" => LineEnding::Crlf,
            _ => LineEnding::Auto,
        }
    }

    /// `content` with every line ending made `self`; `existing` is the file being replaced.
    pub fn apply(self, content: &str, existing: Option<&str>) -> String {
        let target = match self {
            LineEnding::Lf => LineEnding::Lf,
            LineEnding::Crlf => LineEnding::Crlf,
            LineEnding::Auto => {
                let Some(existing) = existing else {
                    return content.to_string();
                };
                let crlf = existing.matches("\r\n").count();
                let lf = existing.matches('\n').count() - crlf;
                match (crlf, lf) {
                    (0, _) => LineEnding::Lf,
                    (_, 0) => LineEnding::Crlf,
                    _ => return content.to_string(),
                }
            }
        };
        let lf_only = content.replace("\r\n", "\n");
        match target {
            LineEnding::Crlf => lf_only.replace('\n', "\r\n"),
            _ => lf_only,
        }
    }
}

pub fn save_conflict_resolution(root: &str, path: &str, content: &str) -> AppResult<()> {
    save_conflict_resolution_with(root, path, content, LineEnding::Auto)
}

/// Writes the resolved `content` of a conflicted file with the given line endings and stages it.
pub fn save_conflict_resolution_with(
    root: &str,
    path: &str,
    content: &str,
    line_ending: LineEnding,
) -> AppResult<()> {
    conflict_stage_numbers(root, path)?;
    let relative_path = std::path::Path::new(path);
    if relative_path
        .components()
        .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(AppError::General(
            "Conflict path must be relative to the repository".to_string(),
        ));
    }

    let canonical_root = std::path::Path::new(root).canonicalize()?;
    let full_path = canonical_root.join(relative_path);
    let parent = full_path
        .parent()
        .ok_or_else(|| AppError::General("Conflict path has no parent directory".to_string()))?
        .canonicalize()?;
    if !parent.starts_with(&canonical_root) {
        return Err(AppError::General(
            "Conflict path resolves outside the repository".to_string(),
        ));
    }
    if let Ok(metadata) = std::fs::symlink_metadata(&full_path)
        && (metadata.file_type().is_symlink() || !metadata.is_file())
    {
        return Err(AppError::General(
            "The built-in conflict editor only supports regular text files".to_string(),
        ));
    }
    let existing = std::fs::read(&full_path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    std::fs::write(&full_path, line_ending.apply(content, existing.as_deref()))?;
    mark_conflict_resolved(root, path)
}

pub(crate) fn conflict_stage_entries(
    root: &str,
    path: &str,
) -> AppResult<std::collections::HashMap<u8, (String, String)>> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::unmerged_entries(root, path) {
            Ok(entries) => {
                return Ok(entries
                    .into_iter()
                    .map(|(stage, mode, object_id)| (stage, (mode, object_id)))
                    .collect());
            }
            Err(e) => log::debug!("in-process ls-files --unmerged {path} fell back to git: {e}"),
        }
    }
    let literal_path = format!(":(literal){path}");
    let output = git_exec(root, &["ls-files", "--unmerged", "-z", "--", &literal_path])?;
    let stages: std::collections::HashMap<u8, (String, String)> = output
        .split('\0')
        .filter_map(|entry| {
            entry.split_once('\t').and_then(|(metadata, _)| {
                let mut fields = metadata.split_whitespace();
                let mode = fields.next()?.to_string();
                let object_id = fields.next()?.to_string();
                let stage = fields.next()?.parse().ok()?;
                Some((stage, (mode, object_id)))
            })
        })
        .collect();
    if stages.is_empty() {
        return Err(AppError::GitError(format!(
            "'{}' is not an unresolved conflict",
            path
        )));
    }
    Ok(stages)
}

fn conflict_stage_numbers(root: &str, path: &str) -> AppResult<std::collections::HashSet<u8>> {
    Ok(conflict_stage_entries(root, path)?.into_keys().collect())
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

/// Characters of paths one git command line may carry. Windows cuts a command line at 32767
/// characters, so a selection of thousands of files is split over a few commands.
const COMMAND_LINE_BUDGET: usize = 24_000;

/// `paths` in runs that each fit on one command line, next to a few other arguments.
fn command_line_batches(paths: &[String]) -> Vec<&[String]> {
    let mut batches = Vec::new();
    let (mut start, mut length) = (0, 0);
    for (idx, path) in paths.iter().enumerate() {
        // Quotes, a separator and a `:(literal)` prefix.
        let cost = path.len() + 16;
        if idx > start && length + cost > COMMAND_LINE_BUDGET {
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
fn git_exec_paths(root: &str, command: &[&str], paths: &[String]) -> AppResult<()> {
    if let Some(path) = paths
        .iter()
        .map(|path| path.strip_prefix(":(literal)").unwrap_or(path))
        .find(|path| name_not_utf8(root, path))
    {
        return Err(AppError::GitError(format!(
            "'{path}' has a name that is not valid UTF-8, which CtrlGit can't hand back to Git. \
             Rename the file, or use Stage All."
        )));
    }
    for batch in command_line_batches(paths) {
        let mut args: Vec<&str> = command.to_vec();
        args.push("--");
        args.extend(batch.iter().map(String::as_str));
        git_exec(root, &args)?;
    }
    Ok(())
}

/// Whether `path`, as git listed it, stands for a file whose name is not UTF-8: read with `�` in
/// place of its other bytes, it names nothing on disk. (A name that really holds `�` exists.)
fn name_not_utf8(root: &str, path: &str) -> bool {
    path.contains('\u{FFFD}') && std::fs::symlink_metadata(Path::new(root).join(path)).is_err()
}

/// `paths` as `:(literal)` pathspecs, so `[id].tsx` or `*.rs` name one file and match nothing
/// else.
fn literal_pathspecs(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .map(|path| format!(":(literal){path}"))
        .collect()
}

pub fn stage_files(root: &str, paths: &[String]) -> AppResult<()> {
    git_exec_paths(root, &["add"], &literal_pathspecs(paths))
}

pub fn stage_all(root: &str) -> AppResult<()> {
    git_exec(root, &["add", "-A"])?;
    Ok(())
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
pub fn list_locally_ignored_files(root: &str) -> AppResult<Vec<LocalIgnoredFile>> {
    if crate::git::inproc::enabled()
        && let Ok(files) = crate::git::inproc::locally_ignored_files(root)
    {
        return Ok(files);
    }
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
                b'S' => files.push(LocalIgnoredFile {
                    path,
                    kind: LocalIgnoreKind::SkipWorktree,
                }),
                b's' => {
                    files.push(LocalIgnoredFile {
                        path: path.clone(),
                        kind: LocalIgnoreKind::AssumeUnchanged,
                    });
                    files.push(LocalIgnoredFile {
                        path,
                        kind: LocalIgnoreKind::SkipWorktree,
                    });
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

/// Throws away the changes to `paths`: tracked ones go back to `HEAD` (or out of the index
/// before the first commit), untracked ones are deleted. A staged rename is undone by passing
/// both of its paths. A handful of git commands for any number of paths, not two per path: on
/// Windows each one can take a second.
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

    if !tracked.is_empty() {
        if has_head {
            let restore = ["restore", "--source=HEAD", "--staged", "--worktree"];
            run_or_one_by_one(root, &restore, &tracked)?;
        } else {
            let unstage = ["rm", "--cached", "--force", "--ignore-unmatch", "-r"];
            run_or_one_by_one(root, &unstage, &tracked)?;
            run_or_one_by_one(root, &["clean", "-fd"], &tracked)?;
        }
    }
    if !untracked.is_empty() {
        run_or_one_by_one(root, &["clean", "-fd"], &untracked)?;
    }
    Ok(())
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

/// Throws away the unstaged changes to `paths`, as Discard does in the list of unstaged files:
/// tracked files go back to their staged version (`git restore --worktree`, the index is left
/// as it is) and untracked ones are deleted. A file both staged and changed again keeps what was
/// staged; [`discard_files`] would take that back to `HEAD` too.
pub fn discard_unstaged_files(root: &str, paths: &[String]) -> AppResult<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let (tracked, untracked) = split_tracked(root, paths, false)?;
    if !tracked.is_empty() {
        run_or_one_by_one(root, &["restore", "--worktree"], &tracked)?;
    }
    if !untracked.is_empty() {
        run_or_one_by_one(root, &["clean", "-fd"], &untracked)?;
    }
    Ok(())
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

pub fn discard_all(root: &str) -> AppResult<()> {
    if git_exec(root, &["rev-parse", "--verify", "HEAD"]).is_ok() {
        git_exec(root, &["reset", "HEAD"])?;
        git_exec(root, &["checkout", "--", "."])?;
    } else {
        git_exec(root, &["read-tree", "--empty"])?;
    }
    git_exec(root, &["clean", "-fd"])?;
    Ok(())
}

/// Commits with `message` as typed, with extended options for --signoff and GPG / SSH signing.
pub fn commit_changes_ext(
    root: &str,
    message: &str,
    amend: bool,
    signoff: bool,
    gpg_sign: Option<bool>,
) -> AppResult<()> {
    let mut args = vec!["commit", "--cleanup=whitespace", "-m", message];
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
fn has_staged_changes(root: &str) -> bool {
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

/// After a checkout, moves the submodules the user initialised to the commits the new HEAD
/// records: `git submodule update` without `--init`, so a submodule left out on purpose (a large
/// optional one) is not cloned.
pub fn update_submodules_after_checkout(root: &str, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "update"];
    if recursive {
        args.push("--recursive");
    }
    git_exec(root, &args)?;
    Ok(())
}

pub fn update_submodules(root: &str, paths: Option<&[String]>, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "update", "--init"];
    if recursive {
        args.push("--recursive");
    }
    if let Some(p) = paths {
        for path in p {
            args.push(path.as_str());
        }
    }
    git_exec(root, &args)?;
    Ok(())
}

/// Adds a new submodule to the repository: `git submodule add [-b <branch>] -- <url> <path>`.
/// git refuses the `file` transport for submodules by default since 2.38.1 (CVE-2022-39253);
/// it is allowed here only when the URL the user typed is itself a local repository, never
/// for a remote one whose own content could point there.
pub fn add_submodule(root: &str, url: &str, path: &str, branch: Option<&str>) -> AppResult<()> {
    if let Some(value) = branch {
        not_an_option(value, "branch")?;
    }
    let url = url.trim();
    let is_local = url.starts_with("file://")
        || url.starts_with('/')
        || url.starts_with("./")
        || url.starts_with("../")
        || url.starts_with('~')
        || (url.len() > 2
            && url.as_bytes()[1] == b':'
            && matches!(url.as_bytes()[2], b'\\' | b'/'));
    let mut args = if is_local {
        vec!["-c", "protocol.file.allow=always", "submodule", "add"]
    } else {
        vec!["submodule", "add"]
    };
    let b_str;
    if let Some(b) = branch.filter(|b| !b.trim().is_empty()) {
        args.push("-b");
        b_str = b.trim();
        args.push(b_str);
    }
    args.push("--");
    args.push(url);
    args.push(path);
    git_exec(root, &args)?;
    Ok(())
}

/// Deinitializes a submodule: `git submodule deinit [-f] -- <path>`.
pub fn deinit_submodule(root: &str, path: &str, force: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "deinit"];
    if force {
        args.push("-f");
    }
    args.push("--");
    args.push(path);
    git_exec(root, &args)?;
    Ok(())
}

/// Synchronizes submodules' remote URL configuration: `git submodule sync [--recursive] [-- <paths>]`.
pub fn sync_submodules(root: &str, paths: Option<&[String]>, recursive: bool) -> AppResult<()> {
    let mut args = vec!["submodule", "sync"];
    if recursive {
        args.push("--recursive");
    }
    if let Some(p) = paths {
        args.push("--");
        for path in p {
            args.push(path.as_str());
        }
    }
    git_exec(root, &args)?;
    Ok(())
}

static DIFF_FULL_CONTEXT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Follows the "Collapse unchanged regions" setting (`ctrlgit.flowDiff.collapseUnchanged`):
/// collapsed, diffs show 5 lines around each change; expanded, the whole file.
pub fn set_collapse_unchanged(collapse: bool) {
    DIFF_FULL_CONTEXT.store(!collapse, std::sync::atomic::Ordering::Relaxed);
}

/// Lines of context around each change in the diffs CtrlGit shows.
pub fn diff_context_lines() -> u32 {
    if DIFF_FULL_CONTEXT.load(std::sync::atomic::Ordering::Relaxed) {
        // More than any file a diff is shown for: every unchanged line stays.
        1_000_000
    } else {
        5
    }
}

/// `-U<context>` for the `git diff` commands, matching [`diff_context_lines`].
fn context_flag() -> String {
    format!("-U{}", diff_context_lines())
}

/// The two commits a diff of `source` compares, when both are fixed (full object ids) and its
/// result can be cached: `(from, to)`, `from` being `None` for the empty tree.
fn fixed_revisions(source: &DiffSource) -> Option<(Option<&str>, &str)> {
    use crate::git::inproc_cache::is_object_id;
    let (from, to) = match source {
        DiffSource::Commit { hash, parent } => (parent.as_deref(), hash.as_str()),
        DiffSource::Compare { from, to } => (Some(from.as_str()), to.as_str()),
        _ => return None,
    };
    (is_object_id(to) && from.is_none_or(is_object_id)).then_some((from, to))
}

/// A file's diff. Diffs between two commits are remembered, so opening a file seen before, or
/// one [`prefetch_file_diff`] read, is instant.
pub fn get_file_diff(
    root: &str,
    source: &DiffSource,
    file_path: &str,
    status: &str,
) -> AppResult<String> {
    get_change_diff(
        root,
        source,
        &FileChange {
            status: status.to_string(),
            path: file_path.to_string(),
            old_path: None,
        },
    )
}

/// [`get_file_diff`] of a listed change: a rename (`old_path`) is diffed against its old
/// name, not shown as a new file.
pub fn get_change_diff(root: &str, source: &DiffSource, file: &FileChange) -> AppResult<String> {
    crate::git::inproc::config_checked_once(|| change_diff(root, source, file))
}

fn change_diff(root: &str, source: &DiffSource, file: &FileChange) -> AppResult<String> {
    if let Some(old_path) = file.old_path.as_deref() {
        // Read by git (the in-process reader looks a path up under one name), never cached:
        // the same commits list the new name as an added file where renames aren't detected.
        return renamed_file_diff_cli(root, source, old_path, &file.path);
    }
    let (file_path, status) = (file.path.as_str(), file.status.as_str());
    use crate::git::inproc_cache;
    let fixed = fixed_revisions(source).filter(|_| status != "?");
    if let Some((from, to)) = fixed
        && let Some(diff) = inproc_cache::file_diff(root, from, to, file_path)
    {
        return Ok(diff);
    }
    let mode = inproc_cache::read_mode();
    let diff = read_file_diff(root, source, file_path, status)?;
    // An empty result may be git failing to start; it is cheap to read again anyway.
    if let Some((from, to)) = fixed
        && !diff.is_empty()
    {
        inproc_cache::put_file_diff(root, mode, from, to, file_path, &diff);
    }
    Ok(diff)
}

/// A diff reading more than this is not read unless asked ([`change_diff_size`]): its lines
/// take several times their size in memory, in the reader and again in the view.
pub const DIFF_SIZE_LIMIT: u64 = 50 * 1024 * 1024;

/// What the diff of `file` would read, as far as it can be known without reading it: the file
/// in the working tree for a diff against it (the staged version is the same file most of the
/// time), the two versions in the commits otherwise. `None` when it can't be known cheaply, and
/// for a binary file, whose diff git sums up in a line (the hex view has its own limit).
pub fn change_diff_size(root: &str, source: &DiffSource, file: &FileChange) -> Option<u64> {
    if crate::hex_diff::is_binary_path(&file.path) {
        return None;
    }
    let in_commits = |from: Option<&str>, to: &str| {
        let path = file.path.as_str();
        crate::git::inproc::enabled()
            .then(|| crate::git::inproc::tree_file_sizes(root, from, to, path).ok())
            .flatten()
    };
    match source {
        DiffSource::Commit { hash, parent } => in_commits(parent.as_deref(), hash),
        DiffSource::Compare { from, to } => in_commits(Some(from), to),
        DiffSource::Worktree | DiffSource::Unstaged | DiffSource::Staged | DiffSource::Conflict => {
            let path = Path::new(root).join(&file.path);
            let size = std::fs::metadata(&path)
                .ok()
                .filter(|metadata| metadata.is_file())?
                .len();
            // Its first bytes tell a binary file, as git tells it.
            use std::io::Read;
            let mut head = Vec::with_capacity(8192);
            std::fs::File::open(&path)
                .ok()?
                .take(8192)
                .read_to_end(&mut head)
                .ok()?;
            (!crate::hex_diff::is_binary_content(&head)).then_some(size)
        }
    }
}

/// The diff of a file between two commits if it is already cached; never reads the repository.
pub fn cached_file_diff(root: &str, source: &DiffSource, file_path: &str) -> Option<String> {
    let (from, to) = fixed_revisions(source)?;
    crate::git::inproc_cache::file_diff(root, from, to, file_path)
}

/// [`cached_file_diff`] of a listed change; renames are never cached.
pub fn cached_change_diff(root: &str, source: &DiffSource, file: &FileChange) -> Option<String> {
    if file.old_path.is_some() {
        return None;
    }
    cached_file_diff(root, source, &file.path)
}

/// Reads and caches the diff of a file between two commits in process, for a later click;
/// does nothing for other sources or when that would take a `git` process.
pub fn prefetch_file_diff(root: &str, source: &DiffSource, file_path: &str) {
    use crate::git::{inproc, inproc_cache};
    let Some((from, to)) = fixed_revisions(source) else {
        return;
    };
    let mode = inproc_cache::read_mode();
    if !inproc::enabled() || inproc_cache::has_file_diff(root, from, to, file_path) {
        return;
    }
    if let Ok(diff) = inproc::tree_file_diff(root, from, to, file_path)
        && !diff.is_empty()
    {
        inproc_cache::put_file_diff(root, mode, from, to, file_path, &diff);
    }
}

fn read_file_diff(
    root: &str,
    source: &DiffSource,
    file_path: &str,
    status: &str,
) -> AppResult<String> {
    // Everything but a conflicted file's combined diff runs in process when it can.
    use crate::git::inproc::{self, WorktreeDiff};
    if inproc::enabled() {
        let diff = match source {
            DiffSource::Commit { hash, parent } => Some(inproc::tree_file_diff(
                root,
                parent.as_deref(),
                hash,
                file_path,
            )),
            DiffSource::Compare { from, to } => {
                Some(inproc::tree_file_diff(root, Some(from), to, file_path))
            }
            DiffSource::Staged => Some(inproc::worktree_file_diff(
                root,
                WorktreeDiff::Staged,
                file_path,
            )),
            DiffSource::Unstaged => {
                let which = if status == "?" {
                    WorktreeDiff::Untracked
                } else {
                    WorktreeDiff::Unstaged
                };
                Some(inproc::worktree_file_diff(root, which, file_path))
            }
            DiffSource::Worktree => Some(inproc::worktree_file_diff(
                root,
                WorktreeDiff::Head,
                file_path,
            )),
            DiffSource::Conflict => None,
        };
        match diff {
            Some(Ok(diff)) => return Ok(diff),
            Some(Err(e)) => log::debug!("in-process diff of {file_path} fell back to git: {e}"),
            None => {}
        }
    }
    get_file_diff_cli(root, source, file_path, status)
}

/// [`get_file_diff`] through `git diff`; tests compare both paths.
#[doc(hidden)]
pub fn get_file_diff_cli(
    root: &str,
    source: &DiffSource,
    file_path: &str,
    status: &str,
) -> AppResult<String> {
    file_diff_cli_bytes(root, source, file_path, status).map(lossy_utf8)
}

/// `git diff` of a file as git printed it, in the file's own encoding.
fn file_diff_cli_bytes(
    root: &str,
    source: &DiffSource,
    file_path: &str,
    status: &str,
) -> AppResult<Vec<u8>> {
    let context_arg = context_flag();
    let mut args = vec![
        "diff",
        &context_arg,
        "--no-color",
        "--no-ext-diff",
        "--submodule=short",
    ];

    push_diff_revisions(&mut args, source);
    args.push("--");
    args.push(file_path);

    if status == "?" {
        let untracked_diff = git_exec_bytes(
            root,
            &[
                "diff",
                &context_arg,
                "--no-color",
                "--no-ext-diff",
                "--no-index",
                "/dev/null",
                file_path,
            ],
        );
        match untracked_diff {
            Ok(diff) => return Ok(diff),
            // Added to the index since the list was read: its diff is the staged one below.
            Err(error) => {
                let output = git_exec_bytes(root, &args)?;
                return if output.is_empty() {
                    Err(error)
                } else {
                    Ok(output)
                };
            }
        }
    }

    // An error (a path git refuses, a repository it cannot read) is not "no differences".
    git_exec_bytes(root, &args).or_else(|error| {
        // Against HEAD on a branch with no commit yet: against the empty tree, which is what
        // HEAD holds (`git diff HEAD` says "bad revision").
        if !matches!(source, DiffSource::Worktree)
            || git_exec(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok()
        {
            return Err(error);
        }
        let empty_tree = git_exec_stdin(root, &["hash-object", "-t", "tree", "--stdin"], "")?;
        let args: Vec<&str> = args
            .iter()
            .map(|arg| {
                if *arg == "HEAD" {
                    empty_tree.trim()
                } else {
                    arg
                }
            })
            .collect();
        git_exec_bytes(root, &args)
    })
}

/// [`get_change_diff`] read in another encoding than UTF-8: `encoding` names it, or is
/// [`crate::encoding::GUESS`] to guess it from the changed lines. Returns the diff and the name
/// of the encoding it was read in. Always runs `git diff`, which hands over the file's bytes.
pub fn get_change_diff_in_encoding(
    root: &str,
    source: &DiffSource,
    file: &FileChange,
    encoding: &str,
) -> AppResult<(String, &'static str)> {
    let bytes = match file.old_path.as_deref() {
        Some(old_path) => renamed_file_diff_cli_bytes(root, source, old_path, &file.path)?,
        None => file_diff_cli_bytes(root, source, &file.path, &file.status)?,
    };
    Ok(crate::encoding::decode_diff(&bytes, encoding))
}

fn lossy_utf8(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// The revisions (or `--cached`) `git diff` compares for `source`.
fn push_diff_revisions<'a>(args: &mut Vec<&'a str>, source: &'a DiffSource) {
    match source {
        DiffSource::Commit { hash, parent } => {
            // A root commit is compared against the empty tree.
            args.push(parent.as_deref().unwrap_or(EMPTY_TREE_SHA1));
            args.push(hash);
        }
        DiffSource::Worktree => args.push("HEAD"),
        DiffSource::Staged => args.push("--cached"),
        // The index against the working tree.
        DiffSource::Unstaged | DiffSource::Conflict => {}
        DiffSource::Compare { from, to } => {
            args.push(from);
            args.push(to);
        }
    }
}

/// The diff of a file renamed from `old_path` to `new_path`, as one change: `git diff -M`
/// limited to both names pairs them.
fn renamed_file_diff_cli(
    root: &str,
    source: &DiffSource,
    old_path: &str,
    new_path: &str,
) -> AppResult<String> {
    renamed_file_diff_cli_bytes(root, source, old_path, new_path).map(lossy_utf8)
}

fn renamed_file_diff_cli_bytes(
    root: &str,
    source: &DiffSource,
    old_path: &str,
    new_path: &str,
) -> AppResult<Vec<u8>> {
    let context_arg = context_flag();
    let mut args = vec![
        "diff",
        &context_arg,
        "-M",
        "--no-color",
        "--no-ext-diff",
        "--submodule=short",
    ];
    push_diff_revisions(&mut args, source);
    args.extend(["--", old_path, new_path]);
    git_exec_bytes(root, &args)
}

pub fn get_commit_diff(root: &str, hash: &str) -> AppResult<Vec<FilePatch>> {
    not_an_option(hash, "revision")?;
    let context_arg = context_flag();
    let files_out = git_exec(
        root,
        &[
            "diff-tree",
            "-r",
            "--root",
            "--no-commit-id",
            "--name-status",
            "-z",
            "-m",
            "--first-parent",
            hash,
        ],
    )?;

    let files = parse_diff_stat(&files_out);

    let patch_out = git_exec(
        root,
        &[
            "show",
            "--patch",
            &context_arg,
            "-m",
            "--first-parent",
            "--no-color",
            "--submodule=short",
            hash,
        ],
    )?;

    let patches = parse_patch(&files, &patch_out, 5000).unwrap_or_default();
    Ok(patches)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectedPatchMode {
    Stage,
    Unstage,
    Discard,
}

pub fn stage_hunk(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(root, &["apply", "--cached", "--recount", "-"], patch)?;
    Ok(())
}

pub fn unstage_hunk(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(
        root,
        &["apply", "--cached", "--reverse", "--recount", "-"],
        patch,
    )?;
    Ok(())
}

pub fn discard_hunk(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(root, &["apply", "--reverse", "--recount", "-"], patch)?;
    Ok(())
}

pub fn stage_selected_patch(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(root, &["apply", "--cached", "--recount", "-"], patch)?;
    Ok(())
}

pub fn unstage_selected_patch(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(
        root,
        &["apply", "--cached", "--reverse", "--recount", "-"],
        patch,
    )?;
    Ok(())
}

pub fn discard_selected_patch(root: &str, patch: &str) -> AppResult<()> {
    git_exec_stdin(root, &["apply", "--reverse", "--recount", "-"], patch)?;
    Ok(())
}

fn parse_hunk_header_starts(header: &str) -> (usize, usize) {
    let mut old_start = 1;
    let mut new_start = 1;
    if let Some(minus_pos) = header.find('-') {
        let after_minus = &header[minus_pos + 1..];
        let num_str: String = after_minus
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(n) = num_str.parse::<usize>() {
            old_start = n;
        }
    }
    if let Some(plus_pos) = header.find('+') {
        let after_plus = &header[plus_pos + 1..];
        let num_str: String = after_plus
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(n) = num_str.parse::<usize>() {
            new_start = n;
        }
    }
    (old_start, new_start)
}

/// The lines of a hunk with the index the diff view gives them: "\ No newline at end of file"
/// lines take the index of the line after them, as the view leaves them out.
fn numbered_hunk_lines(lines: &[String]) -> impl Iterator<Item = (usize, &String)> {
    let mut next = 0usize;
    lines.iter().map(move |line| {
        let index = next;
        if !line.starts_with('\\') {
            next += 1;
        }
        (index, line)
    })
}

/// A path in a `---`/`+++` line as git writes it: between double quotes, with C escapes, when
/// it has a tab, a newline, another control character, a double quote or a backslash; as it is
/// otherwise. Unquoted, `git apply` reads a name only up to a tab, so `a\tb.txt` became `a`.
fn patch_path(prefix: &str, path: &str) -> String {
    if !path
        .chars()
        .any(|c| c.is_control() || c == '"' || c == '\\')
    {
        return format!("{prefix}{path}");
    }
    let mut quoted = format!("\"{prefix}");
    for c in path.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\t' => quoted.push_str("\\t"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            c if c.is_control() => {
                let mut bytes = [0; 4];
                for byte in c.encode_utf8(&mut bytes).bytes() {
                    quoted.push_str(&format!("\\{byte:03o}"));
                }
            }
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

pub fn build_selected_patch(
    diff_text: &str,
    file_path: &str,
    selected_lines: &std::collections::HashSet<(usize, usize)>,
    mode: SelectedPatchMode,
) -> Option<String> {
    if selected_lines.is_empty() {
        return None;
    }

    let mut is_new_file = false;
    let mut is_deleted_file = false;

    let mut hunks_data: Vec<(String, usize, usize, Vec<String>)> = Vec::new();
    let mut current_header = String::new();
    let mut current_old_start = 0usize;
    let mut current_new_start = 0usize;
    let mut current_lines = Vec::new();
    let mut in_hunk = false;

    // Split on `\n` only: a `\r` ending a line of a CRLF file is part of its text, and has
    // to reach the patch as it is for git to find the line.
    for line in diff_text.split_terminator('\n') {
        // The header (`diff --git`, `index`, `---`, `+++`) is what comes before the first
        // `@@`; inside a hunk, `--- x` is a removed line `-- x`, as the diff view reads it.
        if line.starts_with("diff ") {
            if in_hunk {
                hunks_data.push((
                    std::mem::take(&mut current_header),
                    current_old_start,
                    current_new_start,
                    std::mem::take(&mut current_lines),
                ));
            }
            in_hunk = false;
            continue;
        }
        if !in_hunk && !line.starts_with("@@") {
            is_new_file |= line.starts_with("--- /dev/null");
            is_deleted_file |= line.starts_with("+++ /dev/null");
            continue;
        }

        if line.starts_with("@@") {
            if in_hunk {
                hunks_data.push((
                    current_header,
                    current_old_start,
                    current_new_start,
                    current_lines,
                ));
                current_lines = Vec::new();
            }
            in_hunk = true;
            current_header = line.to_string();
            let (old_s, new_s) = parse_hunk_header_starts(line);
            current_old_start = old_s;
            current_new_start = new_s;
        } else if in_hunk {
            current_lines.push(line.to_string());
        }
    }
    if in_hunk {
        hunks_data.push((
            current_header,
            current_old_start,
            current_new_start,
            current_lines,
        ));
    }

    // A patch that creates or deletes the file holds no context. When some lines of a new
    // file stay (unstaging or discarding part of it) or some of a deleted one go (staging
    // part of the deletion), the file remains on both sides: the patch changes it instead.
    let all_selected = |kind: char| {
        hunks_data
            .iter()
            .enumerate()
            .all(|(hunk_idx, (_, _, _, lines))| {
                numbered_hunk_lines(lines).all(|(line_idx, line)| {
                    !line.starts_with(kind) || selected_lines.contains(&(hunk_idx, line_idx))
                })
            })
    };
    let new_file_kept = is_new_file && mode != SelectedPatchMode::Stage && !all_selected('+');
    if new_file_kept {
        is_new_file = false;
    }
    if is_deleted_file && mode == SelectedPatchMode::Stage && !all_selected('-') {
        is_deleted_file = false;
    }

    let mut patch_hunks = Vec::new();
    let mut cumulative_delta: isize = 0;

    for (hunk_idx, (_header, orig_old_start, _orig_new_start, lines)) in
        hunks_data.into_iter().enumerate()
    {
        let mut out_lines: Vec<String> = Vec::new();
        let mut has_changes = false;

        // Each line with the "\ No newline at end of file" line after it, numbered as the
        // diff view numbers them: "\" lines don't count.
        let mut entries: Vec<(usize, &str, Option<&str>)> = Vec::new();
        for (line_idx, line) in numbered_hunk_lines(&lines) {
            match entries.last_mut() {
                Some(last) if line.starts_with('\\') => last.2 = Some(line),
                _ if line.starts_with('\\') => {}
                _ => entries.push((line_idx, line, None)),
            }
        }
        let emit = |out: &mut Vec<String>,
                    prefix: char,
                    (_, line, no_eol): (usize, &str, Option<&str>)| {
            out.push(format!("{prefix}{}", line.get(1..).unwrap_or_default()));
            out.extend(no_eol.map(str::to_string));
        };

        // A run of removed lines and the added lines after it pair up row by row, as the
        // side-by-side view shows them: the k-th removed line with the k-th added one. The
        // patch keeps that order, so what is staged or kept of a row lands where the row is,
        // not after the rest of the run.
        let mut at = 0;
        while at < entries.len() {
            let kind = |i: usize| entries.get(i).and_then(|e| e.1.chars().next());
            if !matches!(kind(at), Some('-' | '+')) {
                let (_, line, no_eol) = entries[at];
                out_lines.push(if line.starts_with(' ') {
                    line.to_string()
                } else {
                    format!(" {line}")
                });
                out_lines.extend(no_eol.map(str::to_string));
                at += 1;
                continue;
            }
            let dels = at;
            while kind(at) == Some('-') {
                at += 1;
            }
            let adds = at;
            while kind(at) == Some('+') {
                at += 1;
            }
            let (del_count, add_count) = (adds - dels, at - adds);
            for k in 0..del_count.max(add_count) {
                let old = (k < del_count).then(|| entries[dels + k]);
                let new = (k < add_count).then(|| entries[adds + k]);
                let is_sel =
                    |e: &(usize, &str, Option<&str>)| selected_lines.contains(&(hunk_idx, e.0));
                if let Some(old) = old {
                    if is_sel(&old) {
                        emit(&mut out_lines, '-', old);
                        has_changes = true;
                    } else if mode == SelectedPatchMode::Stage {
                        // Not staged: it stays in the index.
                        emit(&mut out_lines, ' ', old);
                    }
                }
                if let Some(new) = new {
                    if is_sel(&new) {
                        emit(&mut out_lines, '+', new);
                        has_changes = true;
                    } else if mode != SelectedPatchMode::Stage {
                        // Not unstaged or discarded: it stays in the file.
                        emit(&mut out_lines, ' ', new);
                    }
                }
            }
        }

        if !has_changes {
            continue;
        }

        let old_count = out_lines
            .iter()
            .filter(|l| l.starts_with(' ') || l.starts_with('-'))
            .count();
        let new_count = out_lines
            .iter()
            .filter(|l| l.starts_with(' ') || l.starts_with('+'))
            .count();

        let hunk_old_start = if new_file_kept && old_count > 0 {
            // The lines of a new file that stay start at its first line.
            orig_old_start.max(1)
        } else {
            orig_old_start
        };
        let hunk_new_start = (hunk_old_start as isize + cumulative_delta).max(1) as usize;
        cumulative_delta += new_count as isize - old_count as isize;

        let hunk_header = if hunk_old_start == 0 {
            format!("@@ -0,0 +{},{} @@", hunk_new_start, new_count)
        } else if is_deleted_file {
            format!("@@ -{},{} +0,0 @@", hunk_old_start, old_count)
        } else {
            format!(
                "@@ -{},{} +{},{} @@",
                hunk_old_start, old_count, hunk_new_start, new_count
            )
        };

        let mut hunk_body = String::new();
        hunk_body.push_str(&hunk_header);
        hunk_body.push('\n');
        for l in out_lines {
            hunk_body.push_str(&l);
            hunk_body.push('\n');
        }
        patch_hunks.push(hunk_body);
    }

    if patch_hunks.is_empty() {
        return None;
    }

    let (old_name, new_name) = (patch_path("a/", file_path), patch_path("b/", file_path));
    let mut full_patch = String::new();
    if is_new_file {
        full_patch.push_str(&format!("--- /dev/null\n+++ {new_name}\n"));
    } else if is_deleted_file {
        full_patch.push_str(&format!("--- {old_name}\n+++ /dev/null\n"));
    } else {
        full_patch.push_str(&format!("--- {old_name}\n+++ {new_name}\n"));
    }

    for h in patch_hunks {
        full_patch.push_str(&h);
    }

    Some(full_patch)
}

/// Builds a unified diff patch for an entire hunk by index (`hunk_index`, 0-based),
/// keeping the file header and recounting offsets for git apply.
pub fn build_hunk_patch(
    diff_text: &str,
    file_path: &str,
    hunk_index: usize,
    mode: SelectedPatchMode,
) -> Option<String> {
    let mut selected_lines = std::collections::HashSet::new();
    let mut current_hunk = 0usize;
    let mut in_hunk = false;
    let mut line_in_hunk = 0usize;

    for line in diff_text.split_terminator('\n') {
        if line.starts_with("diff ") {
            if in_hunk {
                current_hunk += 1;
            }
            in_hunk = false;
            continue;
        }
        if line.starts_with("@@") {
            if in_hunk {
                current_hunk += 1;
            }
            in_hunk = true;
            line_in_hunk = 0;
            continue;
        }
        if in_hunk {
            if current_hunk == hunk_index && !line.starts_with('\\') {
                selected_lines.insert((hunk_index, line_in_hunk));
            }
            if !line.starts_with('\\') {
                line_in_hunk += 1;
            }
        }
    }

    if selected_lines.is_empty() {
        return None;
    }

    build_selected_patch(diff_text, file_path, &selected_lines, mode)
}

/// Options for ignoring a file in `.gitignore`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitignoreOptions {
    /// Exact file anchored to repository root, e.g. `"/src/main.rs"`.
    pub file_pattern: String,
    /// Wildcard for all files with the same extension, e.g. `"*.rs"`.
    pub ext_pattern: Option<String>,
    /// Immediate folder containing the file, e.g. `"/src/"`.
    pub dir_pattern: Option<String>,
    /// Top-level folder if nested in multiple subdirectories, e.g. `"/target/"`.
    pub top_dir_pattern: Option<String>,
}

/// `text` as `.gitignore` reads it literally: `[`, `]`, `*`, `?`, `\`, `!` and `#` escaped, and
/// so are spaces at the end, which git would drop. `/` is left as the separator it is.
pub fn gitignore_escape(text: &str) -> String {
    let kept = text.trim_end_matches(' ');
    let mut out = String::with_capacity(text.len() + 4);
    for ch in kept.chars() {
        if matches!(ch, '[' | ']' | '*' | '?' | '\\' | '!' | '#') {
            out.push('\\');
        }
        out.push(ch);
    }
    for _ in kept.len()..text.len() {
        out.push_str("\\ ");
    }
    out
}

/// The `.gitignore` pattern for exactly the file (or, with `dir`, the folder) at `path` from
/// the repository's root: `/pages/\[id\].tsx`, never a pattern that matches other names too.
pub fn gitignore_path_pattern(path: &str, dir: bool) -> String {
    let clean = path.trim_matches('/');
    format!("/{}{}", gitignore_escape(clean), if dir { "/" } else { "" })
}

impl GitignoreOptions {
    pub fn for_path(path: &str) -> Self {
        let clean = path.trim_start_matches('/');
        let file_pattern = gitignore_path_pattern(clean, false);

        let file_name = clean.rsplit('/').next().unwrap_or(clean);
        let ext_pattern = if let Some(dot_idx) = file_name.rfind('.') {
            if dot_idx > 0 && dot_idx < file_name.len() - 1 {
                Some(format!("*.{}", gitignore_escape(&file_name[dot_idx + 1..])))
            } else {
                None
            }
        } else {
            None
        };

        let (dir_pattern, top_dir_pattern) = if let Some(last_slash) = clean.rfind('/') {
            let immediate = gitignore_path_pattern(&clean[..last_slash], true);
            let top = if let Some(first_slash) = clean.find('/') {
                if first_slash < last_slash {
                    Some(gitignore_path_pattern(&clean[..first_slash], true))
                } else {
                    None
                }
            } else {
                None
            };
            (Some(immediate), top)
        } else {
            (None, None)
        };

        Self {
            file_pattern,
            ext_pattern,
            dir_pattern,
            top_dir_pattern,
        }
    }
}

/// Appends multiple patterns to `.gitignore` at `root`, skipping any already present.
/// Creates `.gitignore` if it does not exist, and preserves CRLF if already used.
pub fn add_patterns_to_gitignore(root: &str, patterns: &[String]) -> AppResult<()> {
    let gitignore_path = std::path::Path::new(root).join(".gitignore");
    let mut content = if gitignore_path.exists() {
        std::fs::read_to_string(&gitignore_path)?
    } else {
        String::new()
    };

    let eol = if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut modified = false;

    for pattern in patterns {
        // Spaces at the end go, but not one escaped with `\` (a name that ends with a space).
        let pattern = pattern.trim_start();
        let mut trimmed = pattern.trim_end();
        if trimmed.ends_with('\\') && trimmed.len() < pattern.len() {
            trimmed = &pattern[..trimmed.len() + 1];
        }
        if trimmed.is_empty() {
            continue;
        }
        if content.lines().any(|line| line.trim() == trimmed) {
            continue;
        }
        if !content.is_empty() && !content.ends_with('\n') {
            content.push_str(eol);
        }
        content.push_str(trimmed);
        content.push_str(eol);
        modified = true;
    }

    if modified || !gitignore_path.exists() {
        std::fs::write(&gitignore_path, content)?;
    }
    Ok(())
}

/// Appends a single pattern to `.gitignore` at `root`, skipping it if already present.
pub fn add_to_gitignore(root: &str, pattern: &str) -> AppResult<()> {
    add_patterns_to_gitignore(root, &[pattern.to_string()])
}

pub fn get_blame(root: &str, file_path: &str) -> AppResult<String> {
    let output = git_exec(root, &["blame", "--line-porcelain", "--", file_path])?;
    Ok(output)
}

pub fn get_compare_diff(root: &str, base: &str, target: &str) -> AppResult<String> {
    not_an_option(base, "revision")?;
    not_an_option(target, "revision")?;
    let context_arg = context_flag();
    let output = git_exec(
        root,
        &[
            "diff",
            &context_arg,
            "--stat",
            "--patch",
            "--no-color",
            base,
            target,
        ],
    )?;
    Ok(output)
}

/// The files changed between `base` and `target`, with renames as `git diff` detects them;
/// remembered when both are full commit ids.
/// The full id of the commit `rev` names. A comparison resolves its two sides once, so the
/// diff of each file neither looks them up again nor shows a branch that moved meanwhile, and
/// its results are cached by commit (see `inproc_cache`).
pub fn resolve_commit(root: &str, rev: &str) -> AppResult<String> {
    not_an_option(rev, "revision")?;
    if crate::git::inproc::enabled() {
        match crate::git::inproc::resolve_commit(root, rev) {
            Ok(id) => return Ok(id),
            Err(e) => log::debug!("in-process rev-parse of {rev} fell back to git: {e}"),
        }
    }
    let output = git_exec(
        root,
        &["rev-parse", "--verify", &format!("{rev}^{{commit}}")],
    )?;
    Ok(output.trim().to_string())
}

/// The files on disk as a side of a comparison (the Compare tab's *Working Tree*): never a
/// revision, as a reference name can't hold a space.
pub const WORKING_TREE: &str = "Working Tree";

/// The revision compared with the working tree, and whether the working tree is the older side
/// (`git diff -R`); `None` when neither side is the working tree.
fn working_tree_side<'a>(base: &'a str, target: &'a str) -> Option<(&'a str, bool)> {
    if target == WORKING_TREE {
        Some((base, false))
    } else if base == WORKING_TREE {
        Some((target, true))
    } else {
        None
    }
}

pub fn get_compare_files(root: &str, base: &str, target: &str) -> AppResult<Vec<FileChange>> {
    not_an_option(base, "revision")?;
    not_an_option(target, "revision")?;
    if let Some((rev, reverse)) = working_tree_side(base, target) {
        // Tracked files only, as `git diff <rev>`: the files on disk change, nothing is cached.
        if rev == WORKING_TREE {
            return Ok(Vec::new());
        }
        let mut args = vec!["diff", "--name-status", "-z"];
        if reverse {
            args.push("-R");
        }
        args.extend([rev, "--"]);
        return Ok(parse_diff_stat(&git_exec(root, &args)?));
    }
    crate::git::inproc::config_checked_once(|| compare_files(root, base, target))
}

/// A file's diff between a revision and the working tree (either way round).
fn working_tree_change_diff(
    root: &str,
    rev: &str,
    reverse: bool,
    file: &FileChange,
) -> AppResult<String> {
    let context_arg = context_flag();
    let mut args = vec![
        "diff",
        &context_arg,
        "--no-color",
        "--no-ext-diff",
        "--submodule=short",
    ];
    if reverse {
        args.push("-R");
    }
    if file.old_path.is_some() {
        args.push("-M");
    }
    args.extend([rev, "--"]);
    if let Some(old_path) = file.old_path.as_deref() {
        args.push(old_path);
    }
    args.push(&file.path);
    git_exec(root, &args)
}

fn compare_files(root: &str, base: &str, target: &str) -> AppResult<Vec<FileChange>> {
    use crate::git::inproc_cache;
    if let Some(files) = inproc_cache::compare_files(root, base, target) {
        return Ok(files);
    }
    let mode = inproc_cache::read_mode();
    let output = git_exec(root, &["diff", "--name-status", "-z", base, target])?;
    let files = parse_diff_stat(&output);
    inproc_cache::put_compare_files(root, mode, base, target, &files);
    Ok(files)
}

/// [`get_compare_file_diff`] of a listed change: a rename is diffed against its old name.
pub fn get_compare_change_diff(
    root: &str,
    base: &str,
    target: &str,
    file: &FileChange,
) -> AppResult<String> {
    not_an_option(base, "revision")?;
    not_an_option(target, "revision")?;
    if let Some((rev, reverse)) = working_tree_side(base, target) {
        return working_tree_change_diff(root, rev, reverse, file);
    }
    match file.old_path.as_deref() {
        Some(old_path) => {
            let source = DiffSource::Compare {
                from: base.to_string(),
                to: target.to_string(),
            };
            renamed_file_diff_cli(root, &source, old_path, &file.path)
        }
        None => get_compare_file_diff(root, base, target, &file.path),
    }
}

/// The diff of `path` between `base` and `target`; remembered when both are full commit ids.
pub fn get_compare_file_diff(
    root: &str,
    base: &str,
    target: &str,
    path: &str,
) -> AppResult<String> {
    not_an_option(base, "revision")?;
    not_an_option(target, "revision")?;
    crate::git::inproc::config_checked_once(|| compare_file_diff(root, base, target, path))
}

fn compare_file_diff(root: &str, base: &str, target: &str, path: &str) -> AppResult<String> {
    use crate::git::inproc_cache;
    if let Some(diff) = inproc_cache::compare_file_diff(root, base, target, path) {
        return Ok(diff);
    }
    let mode = inproc_cache::read_mode();
    let diff = read_compare_file_diff(root, base, target, path)?;
    if !diff.is_empty() {
        inproc_cache::put_compare_file_diff(root, mode, base, target, path, &diff);
    }
    Ok(diff)
}

fn read_compare_file_diff(root: &str, base: &str, target: &str, path: &str) -> AppResult<String> {
    let context_arg = context_flag();
    if crate::git::inproc::enabled() {
        match crate::git::inproc::tree_file_diff(root, Some(base), target, path) {
            Ok(diff) => return Ok(diff),
            Err(e) => log::debug!("in-process compare diff of {path} fell back to git: {e}"),
        }
    }
    // The same command as the commit view's (`get_file_diff_cli`), so both print the same diff.
    let output = git_exec(
        root,
        &[
            "diff",
            &context_arg,
            "--no-color",
            "--no-ext-diff",
            "--submodule=short",
            base,
            target,
            "--",
            path,
        ],
    )?;
    Ok(output)
}

/// The last 100 commits whose message (or author, or hash) contains `query` as text.
pub fn search_commits(root: &str, query: &str, mode: &str) -> AppResult<Vec<String>> {
    let mut args = vec!["log", "--format=%H", "-n", "100", "--fixed-strings"];
    let pattern;
    match mode {
        "author" => {
            pattern = format!("--author={}", query);
            args.push(&pattern);
        }
        "hash" => {
            args.push(query);
        }
        _ => {
            pattern = format!("--grep={}", query);
            args.push(&pattern);
        }
    }

    let output = git_exec(root, &args).unwrap_or_default();
    let hashes: Vec<String> = output
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Ok(hashes)
}

pub fn rebase_continue(root: &str) -> AppResult<()> {
    continue_operation(root, "rebase", None)
}

pub fn rebase_abort(root: &str) -> AppResult<()> {
    abort_operation(root, "rebase")
}

pub fn merge_abort(root: &str) -> AppResult<()> {
    git_exec(root, &["merge", "--abort"])?;
    Ok(())
}

pub fn merge_continue(root: &str) -> AppResult<()> {
    git_exec(root, &["commit", "--no-edit"])?;
    Ok(())
}

/// Tags appended to the reflog entries Undo and Redo write, so Redo knows there is something to
/// restore. Checkout entries keep git's "checkout: moving from A to B" form, which `@{-1}` reads.
const UNDO_TAG: &str = "[ctrlgit-undo]";
const REDO_TAG: &str = "[ctrlgit-redo]";
const UNDO_RESET: &str = "ctrlgit-undo reset";
const REDO_RESET: &str = "ctrlgit-redo reset";

/// What `git reset` writes when HEAD stays where it is: a stash, Unstage All, Discard All.
const RESET_IN_PLACE: &str = "reset: moving to HEAD";

/// How many reflog entries are read to find the last one that moved HEAD.
const HEAD_ACTIONS_READ: usize = 50;

/// The last reflog entry of HEAD that Undo and Redo act on, and its position (`HEAD@{n}` is
/// the state it led to, `HEAD@{n+1}` the one before). A `reset: moving to HEAD` that left HEAD
/// on the same commit (a stash, Unstage All, Discard All) changed only files, which the reflog
/// cannot bring back: it is passed over, so it neither claims to be undone nor hides the commit
/// before it.
fn last_head_action(root: &str) -> (String, usize) {
    let count = HEAD_ACTIONS_READ.to_string();
    let log = git_exec(
        root,
        &["reflog", "-n", &count, "--format=%H%x00%gs", "HEAD"],
    )
    .unwrap_or_default();
    let entries: Vec<(&str, &str)> = log
        .lines()
        .filter_map(|line| line.split_once('\0'))
        .collect();
    for (index, (commit, subject)) in entries.iter().enumerate() {
        let stayed = entries
            .get(index + 1)
            .is_some_and(|(before, _)| before == commit);
        if !(subject.trim() == RESET_IN_PLACE && stayed) {
            return (subject.trim().to_string(), index);
        }
    }
    (String::new(), 0)
}

/// The `(from, to)` of a "checkout: moving from A to B" reflog entry, without a trailing tag.
fn parse_checkout_entry(entry: &str) -> Option<(&str, &str)> {
    let rest = entry.strip_prefix("checkout: moving from ")?;
    let rest = rest
        .strip_suffix(UNDO_TAG)
        .or_else(|| rest.strip_suffix(REDO_TAG))
        .unwrap_or(rest)
        .trim_end();
    rest.split_once(" to ")
}

/// Checks out the branch a checkout entry moved away from, recording `tag` in the reflog.
fn reverse_checkout(root: &str, from: &str, to: &str, tag: &str) -> AppResult<()> {
    let message = format!("checkout: moving from {to} to {from} {tag}");
    git_exec_env(
        root,
        &["checkout", from],
        &[("GIT_REFLOG_ACTION", message.as_str())],
    )?;
    Ok(())
}

fn was_undo(entry: &str) -> bool {
    entry.ends_with(UNDO_TAG) || entry.starts_with(UNDO_RESET)
}

/// How a reflog move of HEAD is reversed, recorded after `ctrlgit-undo reset` / `ctrlgit-redo
/// reset` in the entry so Redo (and an Undo after a Redo) moves back the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeadMove {
    /// A commit or amend: `reset --soft`, so its changes come back staged and the rest of the
    /// staging area is left as it is.
    Commit,
    /// A reset: `reset --keep` restores the working tree a hard reset changed, and refuses
    /// when local changes are in the way; then `reset --mixed`, which never touches the files.
    Reset,
}

impl HeadMove {
    fn tag(self) -> &'static str {
        match self {
            HeadMove::Commit => "commit",
            HeadMove::Reset => "reset",
        }
    }

    /// The move recorded in an entry Undo or Redo wrote.
    fn of_entry(entry: &str) -> Self {
        let rest = entry
            .strip_prefix(UNDO_RESET)
            .or_else(|| entry.strip_prefix(REDO_RESET))
            .unwrap_or_default();
        if rest.trim_start().starts_with(HeadMove::Reset.tag()) {
            HeadMove::Reset
        } else {
            HeadMove::Commit
        }
    }

    /// Moves HEAD back to where it was before the reflog entry `at` (`HEAD@{at+1}`), writing
    /// `<action> <tag>` in the reflog.
    fn run(self, root: &str, action: &str, at: usize) -> AppResult<()> {
        let reflog = format!("{action} {}", self.tag());
        let env = [("GIT_REFLOG_ACTION", reflog.as_str())];
        let before = format!("HEAD@{{{}}}", at + 1);
        match self {
            HeadMove::Commit => git_exec_env(root, &["reset", "--soft", &before], &env).map(|_| ()),
            HeadMove::Reset => git_exec_env(root, &["reset", "--keep", &before], &env)
                .or_else(|_| git_exec_env(root, &["reset", "--mixed", &before], &env))
                .map(|_| ()),
        }
    }
}

/// Undo and Redo move HEAD back along the reflog, which a merge, rebase, cherry-pick, revert or
/// bisect in progress also uses: moving it would throw the operation away (its `MERGE_HEAD`,
/// the resolved conflicts) and leave the branch one commit behind.
fn refuse_during_operation(root: &str, what: &str) -> AppResult<()> {
    let dir = Path::new(root);
    let operation = crate::git::gitdir::detect_operation(dir).or_else(|| {
        crate::git::gitdir::resolve_git_dirs(dir)
            .is_some_and(|dirs| dirs.git_dir.join("BISECT_LOG").is_file())
            .then(|| "bisect".to_string())
    });
    match operation {
        Some(kind) => Err(AppError::GitError(format!(
            "A {kind} is in progress: finish or abort it before {what}."
        ))),
        None => Ok(()),
    }
}

/// `" (it is already on origin/main: pushing it again needs a force push)"` when `commit` is
/// on a remote branch, else nothing.
fn published_note(root: &str, commit: &str) -> String {
    let remotes = git_exec(
        root,
        &[
            "branch",
            "-r",
            "--contains",
            commit,
            "--format=%(refname:short)",
        ],
    )
    .unwrap_or_default();
    let short = &commit[..7.min(commit.len())];
    match remotes.lines().map(str::trim).find(|name| !name.is_empty()) {
        Some(remote) => {
            format!(" ({short} is already on {remote}: pushing again needs a force push)")
        }
        None => String::new(),
    }
}

/// Undoes the last thing that moved HEAD, when CtrlGit can put it back exactly: a commit or
/// amend (its changes come back staged), a reset, or a branch checkout. Anything else — a
/// merge, pull, rebase, cherry-pick or revert, the first commit, or anything while one of those
/// is in progress — is refused with the reason, since moving HEAD back would leave its changes
/// in the working tree as if they were the user's own.
pub fn undo(root: &str) -> AppResult<String> {
    refuse_during_operation(root, "undoing")?;
    let (last, at) = last_head_action(root);
    if was_undo(&last) {
        return Err(AppError::GitError(
            "The last action was an undo; use Redo to restore it.".to_string(),
        ));
    }
    if let Some((from, to)) = parse_checkout_entry(&last) {
        reverse_checkout(root, from, to, UNDO_TAG)?;
        return Ok("Undid branch checkout".to_string());
    }
    let head_move = if last.starts_with("commit:") || last.starts_with("commit (amend):") {
        HeadMove::Commit
    } else if last.starts_with("reset:") {
        HeadMove::Reset
    } else if last.starts_with(REDO_RESET) {
        HeadMove::of_entry(&last)
    } else {
        let what = last.split(':').next().unwrap_or("").trim();
        let what = if what.is_empty() {
            "the last change"
        } else {
            what
        };
        return Err(AppError::GitError(format!(
            "Cannot undo \"{what}\": only a commit, an amend, a reset or a checkout can be undone. \
             Use Reset on a commit of the graph to move the branch."
        )));
    };
    let head = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
    head_move.run(root, UNDO_RESET, at)?;
    let note = match head_move {
        HeadMove::Commit => published_note(root, &head),
        HeadMove::Reset => String::new(),
    };
    Ok(match head_move {
        HeadMove::Commit => format!("Undid the last commit; its changes are staged{note}"),
        HeadMove::Reset => "Undid the reset".to_string(),
    })
}

/// Whether the last HEAD movement was an Undo that Redo can restore.
pub fn can_redo(root: &str) -> bool {
    was_undo(&last_head_action(root).0)
}

/// Restores what the last Undo reverted. Fails when the last HEAD movement was not an Undo.
pub fn redo(root: &str) -> AppResult<String> {
    refuse_during_operation(root, "redoing")?;
    let (last, at) = last_head_action(root);
    if !was_undo(&last) {
        return Err(AppError::GitError(
            "Nothing to redo: the last action was not an undo.".to_string(),
        ));
    }
    if let Some((from, to)) = parse_checkout_entry(&last) {
        reverse_checkout(root, from, to, REDO_TAG)?;
        Ok("Redid branch checkout".to_string())
    } else {
        HeadMove::of_entry(&last).run(root, REDO_RESET, at)?;
        Ok("Redid the undone commit / reset".to_string())
    }
}

/// The full message of a commit (subject and body).
pub fn commit_message(root: &str, hash: &str) -> AppResult<String> {
    not_an_option(hash, "revision")?;
    Ok(git_exec(root, &["log", "-1", "--format=%B", hash])?
        .trim_end()
        .to_string())
}

/// What rewording `hash` involves: how many commits after it are replayed, and whether it is
/// already on a remote branch (so the branch will need a force push).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewordImpact {
    pub commits_after: usize,
    pub published: bool,
}

pub fn reword_impact(root: &str, hash: &str) -> AppResult<RewordImpact> {
    not_an_option(hash, "revision")?;
    let commits_after = git_exec(root, &["rev-list", "--count", &format!("{hash}..HEAD")])?
        .trim()
        .parse()
        .unwrap_or(0);
    let published = !git_exec(root, &["branch", "-r", "--contains", hash])
        .unwrap_or_default()
        .trim()
        .is_empty();
    Ok(RewordImpact {
        commits_after,
        published,
    })
}

/// Changes a commit's message. HEAD is amended; for an older commit of the current branch, it
/// and every commit after it are written again with the same tree, author and message (only
/// the reworded one's message changes), their parents pointing at the new commits, and the
/// branch is moved to the new tip. Nothing is replayed: a `rebase --rebase-merges` merges
/// again, which changes the files when a merge was not what an automatic merge gives (`-s ours`,
/// a merge fixed by hand). No tree changes, so the working tree and the index are left as they
/// are and uncommitted changes need no stash.
pub fn reword_commit(root: &str, hash: &str, message: &str) -> AppResult<()> {
    not_an_option(hash, "revision")?;
    let message = message.trim();
    if message.is_empty() {
        return Err(AppError::General(
            "The commit message cannot be empty.".to_string(),
        ));
    }
    let target = git_exec(
        root,
        &["rev-parse", "--verify", &format!("{hash}^{{commit}}")],
    )?
    .trim()
    .to_string();
    let head = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
    if target == head {
        // `--only` with no paths: the message alone, whatever is staged stays staged.
        git_exec_stdin(
            root,
            &[
                "commit",
                "--amend",
                "--only",
                "--cleanup=whitespace",
                "-F",
                "-",
            ],
            message,
        )?;
        return Ok(());
    }
    let branch = current_branch_name(root).ok_or_else(|| {
        AppError::GitError("Check out a branch to reword one of its older commits.".to_string())
    })?;
    if git_exec(root, &["merge-base", "--is-ancestor", &target, &head]).is_err() {
        return Err(AppError::GitError(format!(
            "Commit {} is not part of '{branch}', so it cannot be reworded from here.",
            &target[..7.min(target.len())]
        )));
    }

    refuse_during_operation(root, "rewording a commit")?;

    // The reworded commit and every commit descending from it up to HEAD, parents first.
    let mut ids = vec![target.clone()];
    ids.extend(
        git_exec(
            root,
            &[
                "rev-list",
                "--topo-order",
                "--reverse",
                "--ancestry-path",
                &format!("{target}..{head}"),
            ],
        )?
        .lines()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string),
    );
    let objects = read_commit_objects(root, &ids)?;
    let committer = git_exec(root, &["var", "GIT_COMMITTER_IDENT"])?
        .trim()
        .to_string();

    let mut new_ids: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut rewritten: Vec<(String, Vec<u8>)> = Vec::with_capacity(ids.len());
    let message = format!("{message}\n");
    for (id, object) in ids.iter().zip(&objects) {
        let new_message = (*id == target).then_some(message.as_bytes());
        let bytes = rewrite_commit_object(object, &new_ids, &committer, new_message);
        let new_id = compute_commit_id(&bytes, id.len())
            .unwrap_or_else(|| format!("pending-{}", rewritten.len()));
        new_ids.insert(id.clone(), new_id.clone());
        rewritten.push((new_id, bytes));
    }
    let new_head = write_commit_objects(root, rewritten)?;

    let subject = message.lines().next().unwrap_or_default();
    git_exec(
        root,
        &[
            "update-ref",
            "-m",
            &format!("reword: {subject}"),
            &format!("refs/heads/{branch}"),
            &new_head,
            &head,
        ],
    )?;
    Ok(())
}

/// The raw content of the commit objects `ids`, in that order: `git cat-file --batch`.
fn read_commit_objects(root: &str, ids: &[String]) -> AppResult<Vec<Vec<u8>>> {
    let mut input = ids.join("\n");
    input.push('\n');
    let output = crate::git::exec::git_exec_stdin_bytes(root, &["cat-file", "--batch"], &input)?;
    let mut objects = Vec::with_capacity(ids.len());
    let mut rest = output.as_slice();
    for id in ids {
        let bad = || AppError::GitError(format!("Could not read commit {id}"));
        let line_end = rest.iter().position(|b| *b == b'\n').ok_or_else(bad)?;
        let header = std::str::from_utf8(&rest[..line_end]).map_err(|_| bad())?;
        let mut fields = header.split(' ');
        let (Some(_), Some("commit"), Some(size)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(bad());
        };
        let size: usize = size.parse().map_err(|_| bad())?;
        let body_start = line_end + 1;
        let body = rest.get(body_start..body_start + size).ok_or_else(bad)?;
        objects.push(body.to_vec());
        rest = rest.get(body_start + size + 1..).unwrap_or_default();
    }
    Ok(objects)
}

/// `object` (a commit's raw content) with its parents replaced by their rewritten ids, the
/// committer set to `committer` (as a rebase does), its signature dropped (it signed the old
/// content), and, when given, a new UTF-8 message (without the old `encoding` header).
fn rewrite_commit_object(
    object: &[u8],
    new_ids: &std::collections::HashMap<String, String>,
    committer: &str,
    new_message: Option<&[u8]>,
) -> Vec<u8> {
    let split = object
        .windows(2)
        .position(|pair| pair == b"\n\n")
        .unwrap_or(object.len());
    let (headers, message) = (
        &object[..split],
        object.get(split + 2..).unwrap_or_default(),
    );
    let mut out = Vec::with_capacity(object.len() + 64);
    let mut skipping = false;
    for line in headers.split(|b| *b == b'\n') {
        if line.starts_with(b" ") {
            // A continuation of a multi-line header (a signature, a merged tag).
            if !skipping {
                out.extend_from_slice(line);
                out.push(b'\n');
            }
            continue;
        }
        skipping = false;
        if let Some(parent) = line.strip_prefix(b"parent ") {
            let parent = String::from_utf8_lossy(parent);
            let parent = new_ids
                .get(parent.as_ref())
                .map_or(parent.as_ref(), String::as_str);
            out.extend_from_slice(format!("parent {parent}\n").as_bytes());
        } else if line.starts_with(b"committer ") {
            out.extend_from_slice(format!("committer {committer}\n").as_bytes());
        } else if line.starts_with(b"gpgsig")
            || (new_message.is_some() && line.starts_with(b"encoding "))
        {
            skipping = true;
        } else {
            out.extend_from_slice(line);
            out.push(b'\n');
        }
    }
    out.push(b'\n');
    out.extend_from_slice(new_message.unwrap_or(message));
    out
}

/// The id git will give the commit object `bytes`, computed in process so a chain of commits
/// can be written with one `git hash-object`; `None` for an unknown hash (by id length).
fn compute_commit_id(bytes: &[u8], hex_len: usize) -> Option<String> {
    let kind = match hex_len {
        40 => gix::hash::Kind::Sha1,
        _ => return None,
    };
    gix::objs::compute_hash(kind, gix::objs::Kind::Commit, bytes)
        .ok()
        .map(|id| id.to_string())
}

/// Writes the rewritten commits (each with the id computed for it, or `pending-<n>` when it
/// could not be computed) into the object database, and returns the id of the last one. With
/// every id known, one `git hash-object` writes them all and its ids are checked against the
/// computed ones; otherwise each is written in turn and the ids are patched into its children.
fn write_commit_objects(root: &str, commits: Vec<(String, Vec<u8>)>) -> AppResult<String> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))
        .ok_or_else(|| AppError::GitError("Could not find the .git directory".to_string()))?
        .git_dir;
    let work_dir = git_dir.join("ctrlgit-reword");
    let _ = std::fs::remove_dir_all(&work_dir);
    std::fs::create_dir_all(&work_dir)?;
    let result = (|| {
        let all_known = commits.iter().all(|(id, _)| !id.starts_with("pending-"));
        if all_known {
            let mut paths = String::new();
            for (index, (_, bytes)) in commits.iter().enumerate() {
                let file = work_dir.join(format!("commit-{index}"));
                std::fs::write(&file, bytes)?;
                paths.push_str(&file.to_string_lossy());
                paths.push('\n');
            }
            let written = git_exec_stdin(
                root,
                &[
                    "hash-object",
                    "-w",
                    "-t",
                    "commit",
                    "--no-filters",
                    "--stdin-paths",
                ],
                &paths,
            )?;
            let written: Vec<&str> = written.lines().map(str::trim).collect();
            let expected: Vec<&str> = commits.iter().map(|(id, _)| id.as_str()).collect();
            if written != expected {
                return Err(AppError::GitError(
                    "The rewritten commits did not get the expected ids; nothing was changed."
                        .to_string(),
                ));
            }
            return Ok(expected.last().map(|id| id.to_string()).unwrap_or_default());
        }
        let mut replaced: Vec<(String, String)> = Vec::new();
        let mut last = String::new();
        for (index, (pending, bytes)) in commits.into_iter().enumerate() {
            let mut bytes = bytes;
            for (from, to) in &replaced {
                let needle = format!("parent {from}\n");
                let replacement = format!("parent {to}\n");
                bytes = replace_bytes(&bytes, needle.as_bytes(), replacement.as_bytes());
            }
            let file = work_dir.join(format!("commit-{index}"));
            std::fs::write(&file, &bytes)?;
            let id = git_exec(
                root,
                &[
                    "hash-object",
                    "-w",
                    "-t",
                    "commit",
                    "--no-filters",
                    &file.to_string_lossy(),
                ],
            )?
            .trim()
            .to_string();
            replaced.push((pending, id.clone()));
            last = id;
        }
        Ok(last)
    })();
    let _ = std::fs::remove_dir_all(&work_dir);
    result
}

fn replace_bytes(haystack: &[u8], needle: &[u8], replacement: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(haystack.len());
    let mut at = 0;
    while at < haystack.len() {
        if haystack[at..].starts_with(needle) {
            out.extend_from_slice(replacement);
            at += needle.len();
        } else {
            out.push(haystack[at]);
            at += 1;
        }
    }
    out
}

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
    let mut args = vec!["worktree", "add"];
    if let Some(branch) = new_branch.map(str::trim).filter(|b| !b.is_empty()) {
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
fn make_link(target: &Path, link: &Path, _folder: bool) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}
#[cfg(windows)]
fn make_link(target: &Path, link: &Path, folder: bool) -> std::io::Result<()> {
    // Windows tells a link to a folder from a link to a file.
    if folder {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    }
}
#[cfg(not(any(unix, windows)))]
fn make_link(_: &Path, _: &Path, _: bool) -> std::io::Result<()> {
    Err(std::io::Error::other("links are not supported here"))
}

/// Copies the link `from` to `to` with `make_link`. Where links cannot be made (Windows without
/// Developer Mode or the right to create them), a link to a file becomes a copy of that file; a
/// link to a folder stays an error, since following it could copy a folder into itself.
fn copy_link_with(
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
/// `feature-login`, one folder rather than two, as VS Code names them.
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
/// `~/src/app.worktrees/feature-login`, as VS Code does.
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
    git_exec(root, &args)?;
    Ok(())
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
    git_exec(root, &["worktree", "prune"])?;
    Ok(())
}

/// Blame of the working-tree file `file_path`, remembered until `HEAD` or the file changes.
pub fn get_file_blame(root: &str, file_path: &str) -> AppResult<FileBlameResult> {
    get_file_blame_with(root, file_path, false)
}

/// [`get_file_blame`], with `-w -M` when `ignore_whitespace_and_moves` (the
/// `ctrlgit.blame.ignoreWhitespaceAndMoves` setting): whitespace-only changes and lines moved
/// within the file keep the commit that wrote them.
pub fn get_file_blame_with(
    root: &str,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
) -> AppResult<FileBlameResult> {
    crate::git::inproc::config_checked_once(|| {
        file_blame_with(root, file_path, ignore_whitespace_and_moves)
    })
}

fn file_blame_with(
    root: &str,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
) -> AppResult<FileBlameResult> {
    use crate::git::inproc_cache;
    if let Some(blame) = inproc_cache::file_blame(root, file_path, ignore_whitespace_and_moves) {
        return Ok(blame);
    }
    // Read the key first: a commit or an edit while git runs then misses the cache.
    let key = inproc_cache::blame_cache_key(root, file_path, ignore_whitespace_and_moves);
    let blame = read_file_blame(root, file_path, ignore_whitespace_and_moves)?;
    if let Some(key) = key {
        inproc_cache::put_file_blame(key, &blame);
    }
    Ok(blame)
}

fn read_file_blame(
    root: &str,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
) -> AppResult<FileBlameResult> {
    let mut args = vec!["blame", "--line-porcelain"];
    if ignore_whitespace_and_moves {
        args.extend(["-w", "-M"]);
    }
    args.extend(["--", file_path]);
    let raw = git_exec(root, &args)?;
    let lines = parse_blame(&raw);
    let full_path = std::path::Path::new(root).join(file_path);
    let content = if full_path.exists() {
        std::fs::read_to_string(&full_path)
            .unwrap_or_default()
            .lines()
            .map(|s| s.to_string())
            .collect()
    } else {
        git_exec(root, &["show", &format!("HEAD:{}", file_path)])
            .unwrap_or_default()
            .lines()
            .map(|s| s.to_string())
            .collect()
    };
    Ok(FileBlameResult {
        path: file_path.to_string(),
        revision: None,
        lines,
        content,
    })
}

/// Blame of `file_path` as committed in `rev`: what a commit's diff shows, which need not be
/// what the working tree has, or even have the file. Remembered, as a commit never changes.
pub fn get_file_blame_at(
    root: &str,
    rev: &str,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
) -> AppResult<FileBlameResult> {
    not_an_option(rev, "revision")?;
    use crate::git::inproc_cache;
    crate::git::inproc::config_checked_once(|| {
        let commit = checked_commit(root, rev)?;
        if let Some(blame) =
            inproc_cache::file_blame_at(root, &commit, file_path, ignore_whitespace_and_moves)
        {
            return Ok(blame);
        }
        let mode = inproc_cache::read_mode();
        let blame = read_file_blame_at(root, &commit, file_path, ignore_whitespace_and_moves)?;
        inproc_cache::put_file_blame_at(root, mode, &commit, &blame, ignore_whitespace_and_moves);
        Ok(blame)
    })
}

fn read_file_blame_at(
    root: &str,
    commit: &str,
    file_path: &str,
    ignore_whitespace_and_moves: bool,
) -> AppResult<FileBlameResult> {
    let mut args = vec!["blame", "--line-porcelain"];
    if ignore_whitespace_and_moves {
        args.extend(["-w", "-M"]);
    }
    args.extend([commit, "--", file_path]);
    let raw = git_exec(root, &args)?;
    Ok(FileBlameResult {
        path: file_path.to_string(),
        revision: Some(commit.to_string()),
        lines: parse_blame(&raw),
        // `--line-porcelain` repeats each line of the file after a tab.
        content: raw
            .lines()
            .filter_map(|line| line.strip_prefix('\t'))
            .map(str::to_string)
            .collect(),
    })
}

/// The files git tracks, as they are named on disk: not quoted (`-z`), each once (a file in
/// conflict has several stages), and without submodules, which are folders of their own
/// repository (mode `160000`).
pub fn get_repo_files(root: &str) -> AppResult<Vec<String>> {
    let output = git_exec(root, &["ls-files", "--stage", "-z"])?;
    let mut files: Vec<String> = output
        .split('\0')
        .filter_map(|entry| {
            let (meta, path) = entry.split_once('\t')?;
            (!meta.starts_with("160000") && !path.is_empty()).then(|| path.to_string())
        })
        .collect();
    files.dedup();
    Ok(files)
}

pub fn get_file_content(root: &str, file_path: &str) -> AppResult<String> {
    get_file_bytes(root, file_path).map(lossy_utf8)
}

/// A file's bytes: the working tree copy, or the committed one when it isn't on disk.
pub fn get_file_bytes(root: &str, file_path: &str) -> AppResult<Vec<u8>> {
    if let Ok(bytes) = std::fs::read(Path::new(root).join(file_path)) {
        return Ok(bytes);
    }
    git_exec_bytes(root, &["show", &format!("HEAD:{}", file_path)])
}

/// The commit `rev` names, after refusing what git would take for an option.
fn checked_commit(root: &str, rev: &str) -> AppResult<String> {
    resolve_commit(root, not_an_option(rev, "revision")?)
}

/// Where to read a file's history from, for the commit `at` on screen, `None` for the working
/// tree: `HEAD` when it holds that commit, or else the newest local branch that does, or else
/// the newest remote one, or else the commit itself (a stash, a commit left behind by a reset).
/// A file only another branch has has no history from `HEAD`, and `at` alone would leave out
/// the commits after it. The other branches that hold it are given to choose from.
pub fn file_history_start(root: &str, at: Option<&str>) -> AppResult<FileHistoryStart> {
    if let Some(value) = at {
        not_an_option(value, "revision")?;
    }
    let head = || FileHistoryStart {
        rev: "HEAD".to_string(),
        branches: Vec::new(),
    };
    let Some(at) = at else { return Ok(head()) };
    let commit = checked_commit(root, at)?;
    if git_exec(root, &["merge-base", "--is-ancestor", &commit, "HEAD"]).is_ok() {
        return Ok(head());
    }
    let refs = git_exec(
        root,
        &[
            "for-each-ref",
            "--contains",
            &commit,
            "--sort=-committerdate",
            "--format=%(committerdate:unix) %(objectname) %(refname)",
            "refs/heads",
            "refs/remotes",
        ],
    )
    .unwrap_or_default();
    // `origin/HEAD` only names one of the others.
    let refs = refs.lines().filter_map(|line| {
        let mut fields = line.splitn(3, ' ');
        Some((fields.next()?, fields.next()?, fields.next()?))
    });
    let refs =
        refs.filter(|(_, _, name)| !(name.starts_with("refs/remotes/") && name.ends_with("/HEAD")));
    let (mut branches, mut remote): (Vec<_>, Vec<_>) =
        refs.partition(|(_, _, name)| name.starts_with("refs/heads/"));
    bring_the_furthest_first(
        root,
        if branches.is_empty() {
            &mut remote
        } else {
            &mut branches
        },
    );
    branches.extend(remote);
    let rev = branches
        .first()
        .map_or(commit.as_str(), |(_, _, name)| *name)
        .to_string();
    Ok(FileHistoryStart {
        rev,
        branches: branches
            .into_iter()
            .map(|(_, _, name)| name.to_string())
            .collect(),
    })
}

/// Of the branches (date, commit, name) that share the newest date, puts first the one that has
/// the others behind it. Commits made in one second, as a rebase makes them, would otherwise go
/// by name, and a branch further back hides the commits after it.
fn bring_the_furthest_first(root: &str, branches: &mut [(&str, &str, &str)]) {
    let tied = branches
        .iter()
        .take_while(|branch| branch.0 == branches[0].0)
        .count();
    if tied < 2 {
        return;
    }
    let mut args = vec!["rev-list", "--topo-order", "-n1"];
    args.extend(branches[..tied].iter().map(|branch| branch.1));
    let Ok(furthest) = git_exec(root, &args) else {
        return;
    };
    if let Some(found) = branches[..tied]
        .iter()
        .position(|branch| branch.1 == furthest.trim())
    {
        branches[..=found].rotate_right(1);
    }
}

/// The commits that changed `path` seen from `rev`, newest first and followed across renames
/// (`git log --follow`), GitKraken's and VS Code's file history, handed to `on_entries` as git
/// finds them: there is no limit to wait for, and it can take long to reach the first commits
/// of a file. `cancel` ends the walk.
pub fn read_file_history(
    root: &str,
    rev: &str,
    path: &str,
    cancel: &AtomicBool,
    on_entries: &mut dyn FnMut(Vec<FileHistoryEntry>),
) -> AppResult<()> {
    not_an_option(rev, "revision")?;
    let mut parser = FileHistoryParser::new(path);
    git_exec_stream(
        root,
        &[
            "log",
            "--follow",
            "-M",
            "--no-color",
            "--format=%x1e%H%x00%P%x00%an%x00%ae%x00%at%x00%s",
            "--name-status",
            rev,
            "--",
            path,
        ],
        // A path is a path, not a pattern; the paths listed are not quoted ("café.txt" would
        // come out as "caf\303\251.txt", a file that doesn't exist).
        &[
            ("GIT_LITERAL_PATHSPECS", "1"),
            ("GIT_CONFIG_COUNT", "1"),
            ("GIT_CONFIG_KEY_0", "core.quotePath"),
            ("GIT_CONFIG_VALUE_0", "false"),
        ],
        cancel,
        &mut |bytes| {
            let entries = parser.feed(bytes);
            if !entries.is_empty() {
                on_entries(entries);
            }
        },
    )?;
    let last = parser.finish();
    if !last.is_empty() && !cancel.load(Ordering::Relaxed) {
        on_entries(last);
    }
    Ok(())
}

/// [`read_file_history`] from [`file_history_start`], all of it at once.
pub fn file_history(root: &str, path: &str, at: Option<&str>) -> AppResult<Vec<FileHistoryEntry>> {
    if let Some(value) = at {
        not_an_option(value, "revision")?;
    }
    let start = file_history_start(root, at)?;
    let mut history = Vec::new();
    read_file_history(
        root,
        &start.rev,
        path,
        &AtomicBool::new(false),
        &mut |entries| history.extend(entries),
    )?;
    Ok(history)
}

/// What separates the commits in the file history's format.
const FILE_HISTORY_SEPARATOR: u8 = 0x1e;

/// Reads `git log --follow --name-status` as it arrives. A commit is taken as soon as its line
/// of changes is there, not when the next one starts: that can be the whole walk away.
struct FileHistoryParser {
    /// The file's path in the commits seen so far, which a merge (listed without its changes)
    /// inherits from the commit after it.
    current: String,
    /// Output not taken yet.
    pending: Vec<u8>,
}

impl FileHistoryParser {
    fn new(path: &str) -> Self {
        Self {
            current: path.to_string(),
            pending: Vec::new(),
        }
    }

    fn feed(&mut self, bytes: &[u8]) -> Vec<FileHistoryEntry> {
        self.pending.extend_from_slice(bytes);
        let mut entries = Vec::new();
        let mut taken = 0;
        while let Some((start, end)) = next_file_history_record(&self.pending[taken..]) {
            let record =
                String::from_utf8_lossy(&self.pending[taken + start..taken + end]).into_owned();
            taken += end;
            entries.extend(self.parse(&record));
        }
        self.pending.drain(..taken);
        entries
    }

    /// What is left at the end of the output: a commit without changes.
    fn finish(&mut self) -> Vec<FileHistoryEntry> {
        let rest = String::from_utf8_lossy(&std::mem::take(&mut self.pending)).into_owned();
        let record = rest.trim_matches(|c| c == '\n' || c == char::from(FILE_HISTORY_SEPARATOR));
        self.parse(record).into_iter().collect()
    }

    fn parse(&mut self, record: &str) -> Option<FileHistoryEntry> {
        let (header, changes) = record.split_once('\n').unwrap_or((record, ""));
        let fields: Vec<&str> = header.splitn(6, '\0').collect();
        let [hash, parents, author, email, date, subject] = fields[..] else {
            return None;
        };
        let (mut status, mut old_path) = (String::new(), None);
        if let Some(line) = changes.lines().find(|l| !l.trim().is_empty()) {
            let parts: Vec<&str> = line.split('\t').collect();
            status = parts[0].chars().take(1).collect();
            match parts[..] {
                [_, old, new] => {
                    old_path = Some(old.to_string());
                    self.current = new.to_string();
                }
                [_, file] => self.current = file.to_string(),
                _ => {}
            }
        }
        let entry = FileHistoryEntry {
            hash: hash.to_string(),
            parents: parents.split_whitespace().map(str::to_string).collect(),
            author: author.to_string(),
            email: email.to_string(),
            date: date.trim().parse().unwrap_or(0),
            subject: subject.to_string(),
            status,
            path: self.current.clone(),
            old_path: old_path.clone(),
        };
        // Older commits know the file by its name before the rename.
        if let Some(old) = old_path {
            self.current = old;
        }
        Some(entry)
    }
}

/// Where the first whole record of `bytes` starts and ends: a commit's line, then its line of
/// changes or, a merge, the next commit's separator.
fn next_file_history_record(bytes: &[u8]) -> Option<(usize, usize)> {
    let is_gap = |b: &u8| *b == FILE_HISTORY_SEPARATOR || *b == b'\n';
    let start = bytes.iter().position(|b| !is_gap(b))?;
    let header_end = start + bytes[start..].iter().position(|b| *b == b'\n')? + 1;
    let changes = header_end + bytes[header_end..].iter().position(|b| *b != b'\n')?;
    if bytes[changes] == FILE_HISTORY_SEPARATOR {
        return Some((start, changes));
    }
    let end = changes + bytes[changes..].iter().position(|b| *b == b'\n')? + 1;
    Some((start, end))
}

/// A file's bytes as committed in `rev` (`git show <rev>:<path>`).
pub fn file_at_revision(root: &str, rev: &str, file_path: &str) -> AppResult<Vec<u8>> {
    not_an_option(rev, "revision")?;
    if rev.starts_with('-') {
        return Err(AppError::General(format!("'{rev}' is not a revision")));
    }
    git_exec_bytes(root, &["show", &format!("{rev}:{file_path}")])
}

pub fn open_terminal(path: &str) -> Result<(), String> {
    let clean_path = if path.trim().is_empty() || !std::path::Path::new(path).exists() {
        "."
    } else {
        path
    };

    #[cfg(target_os = "windows")]
    {
        if std::process::Command::new("wt.exe")
            .arg("-d")
            .arg(clean_path)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
        // Hidden: `start` gives the new `cmd.exe` a console of its own, and this one would first
        // flash a window of its own (tried on Windows 11: one window less, the real one opens).
        let mut start = std::process::Command::new("cmd.exe");
        crate::git::exec::hide_console_window(&mut start);
        start
            .args(["/c", "start", "cmd.exe"])
            .current_dir(clean_path)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-a", "Terminal", clean_path])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    #[cfg(target_os = "linux")]
    {
        #[cfg(unix)]
        use std::os::unix::process::CommandExt;
        use std::process::Stdio;

        let spawn_detached = |mut cmd: std::process::Command| -> bool {
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(unix)]
            cmd.process_group(0);
            cmd.spawn().is_ok()
        };

        if let Ok(term) = std::env::var("TERMINAL")
            && !term.trim().is_empty()
        {
            let mut cmd = std::process::Command::new(&term);
            cmd.current_dir(clean_path);
            if spawn_detached(cmd) {
                return Ok(());
            }
        }

        if which::which("xdg-terminal-exec").is_ok() {
            let mut cmd = std::process::Command::new("xdg-terminal-exec");
            cmd.current_dir(clean_path);
            cmd.arg(format!("--dir={}", clean_path));
            if spawn_detached(cmd) {
                return Ok(());
            }
        }

        let candidates = [
            "foot",
            "x-terminal-emulator",
            "gnome-terminal",
            "ptyxis",
            "alacritty",
            "kitty",
            "konsole",
            "wezterm",
            "xfce4-terminal",
            "xterm",
        ];

        for &cand in &candidates {
            if which::which(cand).is_ok() {
                let mut cmd = std::process::Command::new(cand);
                cmd.current_dir(clean_path);
                match cand {
                    "foot" => {
                        cmd.arg(format!("--working-directory={}", clean_path));
                    }
                    "gnome-terminal" | "xfce4-terminal" | "ptyxis" => {
                        cmd.arg(format!("--working-directory={}", clean_path));
                    }
                    "alacritty" => {
                        cmd.arg("--working-directory").arg(clean_path);
                    }
                    "kitty" => {
                        cmd.arg("--directory").arg(clean_path);
                    }
                    "konsole" => {
                        cmd.arg("--workdir").arg(clean_path);
                    }
                    _ => {}
                }
                if spawn_detached(cmd) {
                    return Ok(());
                }
            }
        }

        if open::that(clean_path).is_ok() {
            return Ok(());
        }

        Err("No terminal emulator found. Set $TERMINAL or install foot/xterm.".to_string())
    }
}

/// How old a cached answer of [`is_editor_available`] may get before it is checked again.
const EDITOR_RECHECK: std::time::Duration = std::time::Duration::from_secs(30);

/// Whether the editor command resolves to a program. The toolbar and the status bar ask on every
/// frame, and the PATH lookup behind the answer probes every PATH directory: tens of
/// milliseconds on Windows, where an antivirus inspects each probe. So the first ask for a
/// command looks it up, and later ones get the remembered answer; once it is older than
/// [`EDITOR_RECHECK`] it is looked up again on a background thread (an editor installed or
/// removed meanwhile shows up a moment later).
pub fn is_editor_available(command: &str) -> bool {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Instant;

    struct Known {
        available: bool,
        checked: Instant,
        rechecking: bool,
    }
    static KNOWN: OnceLock<Arc<Mutex<HashMap<String, Known>>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);

    // Never the PATH lookup on each frame: a poisoned map is still a map.
    let mut map = known
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match map.get_mut(command) {
        Some(entry) => {
            if !entry.rechecking && entry.checked.elapsed() >= EDITOR_RECHECK {
                entry.rechecking = true;
                let (known, command) = (Arc::clone(known), command.to_string());
                let spawned = std::thread::Builder::new()
                    .name("ctrlgit-editor-lookup".into())
                    .spawn(move || {
                        let available = get_editor_detected_path(&command).is_some();
                        known
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .insert(
                                command,
                                Known {
                                    available,
                                    checked: Instant::now(),
                                    rechecking: false,
                                },
                            );
                    });
                if spawned.is_err() {
                    entry.rechecking = false;
                    entry.checked = Instant::now();
                }
            }
            entry.available
        }
        None => {
            drop(map);
            let available = get_editor_detected_path(command).is_some();
            known
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(
                    command.to_string(),
                    Known {
                        available,
                        checked: Instant::now(),
                        rechecking: false,
                    },
                );
            available
        }
    }
}

/// The program and the arguments of an editor command (*Settings → Editor*): the whole text when
/// it is a file (a path with spaces), else its words split as a shell would, quotes included
/// (`"C:\Program Files\Sublime Text\subl.exe" -n`), a `\` staying as written since it is
/// Windows' separator. "code" when empty, as [`open_in_editor`] runs.
pub fn editor_program_and_args(command: &str) -> (String, Vec<String>) {
    let command = command.trim();
    if command.is_empty() {
        return ("code".to_string(), Vec::new());
    }
    if std::path::Path::new(command).is_file() {
        return (command.to_string(), Vec::new());
    }
    let mut words = crate::mergetool::split_command(command).into_iter();
    match words.next() {
        Some(program) => (program, words.collect()),
        None => ("code".to_string(), Vec::new()),
    }
}

pub fn get_editor_detected_path(command: &str) -> Option<String> {
    let (program, _) = editor_program_and_args(command);
    let p = std::path::Path::new(&program);
    if p.is_file() {
        return Some(p.to_string_lossy().to_string());
    }

    let bin = program.as_str();

    if let Ok(p) = which::which(bin) {
        return Some(p.to_string_lossy().to_string());
    }

    #[cfg(target_os = "macos")]
    {
        if bin == "code" {
            for cand in &[
                "/Applications/Visual Studio Code.app",
                "/usr/local/bin/code",
                "/opt/homebrew/bin/code",
            ] {
                if std::path::Path::new(cand).exists() {
                    return Some(cand.to_string());
                }
            }
        } else if bin == "cursor" {
            if std::path::Path::new("/Applications/Cursor.app").exists() {
                return Some("/Applications/Cursor.app".to_string());
            }
        } else if bin == "subl" {
            if std::path::Path::new("/Applications/Sublime Text.app").exists() {
                return Some("/Applications/Sublime Text.app".to_string());
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(p) = which::which(format!("{}.cmd", bin)) {
            return Some(p.to_string_lossy().to_string());
        }
        if let Ok(p) = which::which(format!("{}.exe", bin)) {
            return Some(p.to_string_lossy().to_string());
        }
    }

    None
}

pub fn build_editor_args(bin_name: &str, mut args: Vec<String>) -> Vec<String> {
    // Windows installs these as `code.cmd`, `cursor.cmd`, ... next to `.exe` variants.
    let stem = [".exe", ".cmd", ".bat"]
        .iter()
        .find_map(|ext| bin_name.strip_suffix(ext))
        .unwrap_or(bin_name);
    let is_vscode_family = matches!(
        stem,
        "code" | "code-insiders" | "cursor" | "vscodium" | "codium"
    );

    let has_window_flag = args
        .iter()
        .any(|arg| arg == "-n" || arg == "--new-window" || arg == "-r" || arg == "--reuse-window");

    // When launching VS Code / Cursor on a submodule or repository, passing -n forces VS Code
    // to open a dedicated workspace window with the submodule root, rather than ignoring it and focusing
    // an already-opened parent workspace.
    if is_vscode_family && !has_window_flag {
        args.push("-n".to_string());
    }

    args
}

/// The editor as menus and messages name it: its program, without folders or arguments
/// (`/usr/local/bin/subl -n` is "subl"); "code" when none is set, as [`open_in_editor`] runs.
///
/// The toolbar and the status bar ask every frame, and telling a path with spaces from a
/// command with arguments looks at the disk: the names of the last few commands are kept.
pub fn editor_display_name(command: &str) -> String {
    static KNOWN: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());
    let mut known = KNOWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, name)) = known.iter().find(|(asked, _)| asked == command) {
        return name.clone();
    }
    let name = editor_name_of(command);
    if known.len() >= 8 {
        known.remove(0);
    }
    known.push((command.to_string(), name.clone()));
    name
}

fn editor_name_of(command: &str) -> String {
    let (program, _) = editor_program_and_args(command);
    std::path::Path::new(&program)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or(&program)
        .to_string()
}

pub fn open_in_editor(path: &str, command: &str) -> Result<(), String> {
    let clean_path = if path.trim().is_empty() || !std::path::Path::new(path).exists() {
        return Err("Repository path does not exist".to_string());
    } else {
        path
    };

    let (bin, mut args) = editor_program_and_args(command);

    let resolved_bin = which::which(&bin)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| bin.clone());

    let bin_name = std::path::Path::new(&resolved_bin)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&bin)
        .to_lowercase();

    args = build_editor_args(&bin_name, args);

    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new(&resolved_bin);
        // Editors installed as `.cmd`/`.bat` shims (e.g. `code.cmd`) run through cmd.exe;
        // hide that console. Console editors shipped as `.exe` keep their window.
        if crate::git::exec::runs_through_cmd(std::path::Path::new(&resolved_bin)) {
            crate::git::exec::hide_console_window(&mut cmd);
        }
        cmd.current_dir(clean_path);
        for a in &args {
            cmd.arg(a);
        }
        cmd.arg(clean_path);
        let mut attempts = 0;
        loop {
            match cmd.spawn() {
                Ok(_) => break Ok(()),
                Err(e) if e.raw_os_error() == Some(26) && attempts < 10 => {
                    attempts += 1;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => break Err(format!("Failed to launch '{}': {}", resolved_bin, e)),
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if which::which(&bin).is_ok() || std::path::Path::new(&resolved_bin).is_file() {
            let mut cmd = std::process::Command::new(&resolved_bin);
            cmd.current_dir(clean_path);
            for a in &args {
                cmd.arg(a);
            }
            cmd.arg(clean_path);
            cmd.spawn()
                .map_err(|e| format!("Failed to launch '{}': {}", resolved_bin, e))?;
            return Ok(());
        }
        let app_name = match bin.as_str() {
            "code" => "Visual Studio Code",
            "cursor" => "Cursor",
            "subl" => "Sublime Text",
            "zed" => "Zed",
            "idea" => "IntelliJ IDEA",
            "charm" => "PyCharm",
            other => other,
        };
        std::process::Command::new("open")
            .args(["-a", app_name, clean_path])
            .spawn()
            .map_err(|e| format!("Failed to launch app '{}': {}", app_name, e))?;
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        #[cfg(unix)]
        use std::os::unix::process::CommandExt;
        use std::process::Stdio;

        let mut cmd = std::process::Command::new(&resolved_bin);
        cmd.current_dir(clean_path);
        for a in &args {
            cmd.arg(a);
        }
        cmd.arg(clean_path);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        cmd.process_group(0);

        cmd.spawn()
            .map_err(|e| format!("Failed to launch '{}': {}", resolved_bin, e))?;
        Ok(())
    }
}

/// Extracts the base repository name from a git clone URL.
/// Handles https, ssh, git@, and local file URLs.
pub fn extract_repo_name_from_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return String::new();
    }
    // `\`: a repository on a disk or a share, written as Windows writes it (`C:\work\proj`).
    let last_segment = if let Some(slash_idx) = trimmed.rfind(['/', '\\']) {
        &trimmed[slash_idx + 1..]
    } else if let Some(colon_idx) = trimmed.rfind(':') {
        &trimmed[colon_idx + 1..]
    } else {
        trimmed
    };

    let name = last_segment.trim_end_matches(".git");
    name.to_string()
}

/// Clones a remote repository into `target_dir`.
/// If `recurse_submodules` is true, `--recurse-submodules` is passed to git clone.
pub fn clone_repository(
    url: &str,
    target_dir: &str,
    recurse_submodules: bool,
) -> AppResult<String> {
    let never = std::sync::atomic::AtomicBool::new(false);
    clone_repository_with_progress(url, target_dir, recurse_submodules, &never, |_| {})
}

/// The error a clone stopped with [`clone_repository_with_progress`]'s `cancel` returns.
pub const CLONE_CANCELLED: &str = "Error: Clone cancelled";

/// Removes what a killed process left. On Windows its files stay locked for a moment, by the
/// processes it started or an antivirus, so a first failure is tried again for a short while.
fn remove_after_kill(path: &Path) {
    for attempt in 0..30 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = if path.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
        if !path.exists() {
            return;
        }
    }
}

/// Clones like [`clone_repository`], reporting what git prints as it goes ("Receiving objects:
/// 45% (450/1000)", one line at a time, to `on_progress`) and stopping when `cancel` is set.
///
/// A cancelled clone leaves nothing behind: the folder it was cloning into is removed when
/// the clone created it, emptied when it was an empty folder already. It returns
/// [`CLONE_CANCELLED`].
pub fn clone_repository_with_progress(
    url: &str,
    target_dir: &str,
    recurse_submodules: bool,
    cancel: &std::sync::atomic::AtomicBool,
    mut on_progress: impl FnMut(&str),
) -> AppResult<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    let clean_url = url.trim();
    if clean_url.is_empty() {
        return Err(AppError::General(
            "Repository URL cannot be empty".to_string(),
        ));
    }

    let clean_target = target_dir.trim();
    if clean_target.is_empty() {
        return Err(AppError::General(
            "Destination directory cannot be empty".to_string(),
        ));
    }

    let target_path = Path::new(clean_target);
    let target_existed = target_path.exists();
    if target_existed {
        if target_path.is_dir() {
            if let Ok(entries) = std::fs::read_dir(target_path)
                && entries.count() > 0
            {
                return Err(AppError::General(format!(
                    "Destination directory '{}' already exists and is not empty.",
                    clean_target
                )));
            }
        } else {
            return Err(AppError::General(format!(
                "Destination path '{}' already exists and is a file.",
                clean_target
            )));
        }
    }

    let parent_dir = target_path
        .parent()
        .filter(|p| p.exists())
        .unwrap_or_else(|| Path::new("."));

    let mut args = vec!["clone".to_string(), "--progress".to_string()];
    if recurse_submodules {
        args.push("--recurse-submodules".to_string());
    }
    // `--`: a URL that starts with `-` (`--upload-pack=<command>`) is not an option.
    args.push("--".to_string());
    args.push(clean_url.to_string());
    args.push(clean_target.to_string());
    let str_args: Vec<&str> = args.iter().map(String::as_str).collect();

    let start = Instant::now();
    let git_bin = crate::git::exec::find_git()?;
    let mut cmd = Command::new(&git_bin);
    crate::git::exec::hide_console_window(&mut cmd);
    crate::git::exec::english_messages(&mut cmd);
    crate::askpass::let_git_ask(&mut cmd);
    cmd.current_dir(parent_dir)
        .args(&str_args)
        // Questions go to CtrlGit's dialog, never to a terminal.
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::GitError(format!("Failed to start git process: {e}")))?;

    // git rewrites its progress line with '\r': each rewrite is a line of its own here.
    let (tx, rx) = crossbeam_channel::unbounded::<String>();
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut line = Vec::new();
        while let Ok(n) = stderr.read(&mut buf) {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                if b == b'\r' || b == b'\n' {
                    if !line.is_empty() {
                        let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
                        line.clear();
                    }
                } else {
                    line.push(b);
                }
            }
        }
        if !line.is_empty() {
            let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
        }
    });

    // The lines that are not progress, for the error message (progress lines repeat a lot).
    let mut messages: Vec<String> = Vec::new();
    let mut handle_line = |line: String, messages: &mut Vec<String>| {
        on_progress(&line);
        if !is_progress_line(&line) {
            messages.push(line);
            if messages.len() > 40 {
                messages.remove(0);
            }
        }
    };
    let mut cancelled = false;
    let status = loop {
        while let Ok(line) = rx.recv_timeout(Duration::from_millis(50)) {
            handle_line(line, &mut messages);
            if cancel.load(Ordering::Relaxed) {
                break;
            }
        }
        if cancel.load(Ordering::Relaxed) && !cancelled {
            cancelled = true;
            let _ = child.kill();
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
    };
    let _ = reader.join();
    for line in rx.try_iter() {
        handle_line(line, &mut messages);
    }

    let stderr_text = messages.join("\n");
    let success = !cancelled && status.is_some_and(|s| s.success());
    log_git_command_for_clone(parent_dir, &str_args, start, success, status, &stderr_text);

    if cancelled {
        // git cleans up after itself when it fails, not when it is killed.
        if target_existed {
            if let Ok(entries) = std::fs::read_dir(target_path) {
                for entry in entries.flatten() {
                    remove_after_kill(&entry.path());
                }
            }
        } else {
            remove_after_kill(Path::new(target_path));
        }
        return Err(AppError::General("Clone cancelled".to_string()));
    }
    if success {
        Ok(stderr_text)
    } else if !stderr_text.trim().is_empty() {
        Err(AppError::GitError(stderr_text.trim().to_string()))
    } else {
        Err(AppError::GitError(format!(
            "git clone exited with status {}",
            status.and_then(|s| s.code()).unwrap_or(-1)
        )))
    }
}

/// Whether a line git prints while cloning is a progress report ("Receiving objects:  45% …").
fn is_progress_line(line: &str) -> bool {
    clone_progress_percent(line).is_some()
}

/// The percentage in a progress line git prints while cloning: 45 for
/// "Receiving objects:  45% (450/1000), 1.20 MiB | 2.00 MiB/s".
pub fn clone_progress_percent(line: &str) -> Option<u8> {
    let percent_at = line.find('%')?;
    let digits: String = line[..percent_at]
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse::<u8>().ok().filter(|p| *p <= 100)
}

fn log_git_command_for_clone(
    dir: &Path,
    args: &[&str],
    start: std::time::Instant,
    success: bool,
    status: Option<std::process::ExitStatus>,
    stderr: &str,
) {
    crate::git::exec::log_git_command(
        dir,
        args,
        start.elapsed().as_millis() as u64,
        success,
        status.and_then(|s| s.code()),
        "",
        stderr,
    );
}

#[cfg(test)]
mod editor_name_tests {
    #[test]
    fn an_editor_is_named_by_its_program() {
        assert_eq!(super::editor_display_name(""), "code");
        assert_eq!(super::editor_display_name("/usr/local/bin/subl -n"), "subl");
        assert_eq!(super::editor_display_name("code --wait"), "code");
    }

    /// Asked every frame, the name looks at the disk once per command: a command that is
    /// the path of an existing file keeps the name it got while the command stays the same.
    #[test]
    fn an_editor_name_is_looked_up_once_per_command() {
        let dir = std::env::temp_dir().join(format!("ctrlgit-editor-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let program = dir.join("My Editor.exe");
        std::fs::write(&program, "").expect("write program");
        let command = program.to_string_lossy().to_string();
        assert_eq!(super::editor_display_name(&command), "My Editor");
        std::fs::remove_dir_all(&dir).expect("remove program");
        assert_eq!(
            super::editor_display_name(&command),
            "My Editor",
            "the disk is not looked at again for the same command"
        );
        let other = format!("{command} --wait");
        assert_ne!(
            super::editor_display_name(&other),
            "My Editor",
            "another command is looked up: no such file, so a program with arguments"
        );
    }
}

/// What depends on Windows or macOS, checked on every platform (docs/CODE_REVIEW_2026-11.md,
/// phase 7).
#[cfg(test)]
mod platform_tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ctrlgit-platform-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("scratch folder");
        dir
    }

    /// Git for Windows keeps `git-lfs.exe` in `mingw64\bin` (`ucrt64\bin` from 2.56, where it
    /// moved its programs), off `PATH`; `PATH` alone took Git LFS for missing (7.1).
    #[test]
    fn git_lfs_is_found_where_git_for_windows_keeps_it() {
        let exe = |name: &str| format!("{name}{}", std::env::consts::EXE_SUFFIX);
        for tools in ["mingw64", "ucrt64"] {
            let installation = scratch(&format!("lfs-{tools}"));
            let tools_bin = format!("{tools}/bin");
            let git_dirs = ["cmd", "bin", tools_bin.as_str()];
            for dir in git_dirs {
                std::fs::create_dir_all(installation.join(dir)).expect("folder");
                std::fs::write(installation.join(dir).join(exe("git")), "").expect("git");
            }
            assert_eq!(
                lfs_next_to_git(&installation.join("cmd").join(exe("git"))),
                None
            );

            let lfs = installation.join(&tools_bin).join(exe("git-lfs"));
            std::fs::write(&lfs, "").expect("git-lfs");
            for git in git_dirs {
                assert_eq!(
                    lfs_next_to_git(&installation.join(git).join(exe("git"))),
                    Some(lfs.clone()),
                    "git in {git}"
                );
            }
            std::fs::remove_dir_all(&installation).expect("remove scratch folder");
        }

        // Elsewhere, next to git.
        let dir = scratch("lfs-next");
        std::fs::write(dir.join(exe("git-lfs")), "").expect("git-lfs");
        assert_eq!(
            lfs_next_to_git(&dir.join(exe("git"))),
            Some(dir.join(exe("git-lfs")))
        );
        std::fs::remove_dir_all(&dir).expect("remove scratch folder");
    }

    /// An editor command was split at every space: a path with spaces and an argument, the
    /// common case on Windows (`Program Files`) and macOS (`… .app/…`), did not start (7.3).
    #[test]
    fn an_editor_command_is_split_as_a_shell_would() {
        let split = |command: &str| editor_program_and_args(command);
        let words =
            |words: &[&str]| -> Vec<String> { words.iter().map(|w| w.to_string()).collect() };
        assert_eq!(split(""), ("code".to_string(), words(&[])));
        assert_eq!(
            split("code --wait"),
            ("code".to_string(), words(&["--wait"]))
        );
        assert_eq!(
            split(r#""C:\Program Files\Sublime Text\subl.exe" -n"#),
            (
                r"C:\Program Files\Sublime Text\subl.exe".to_string(),
                words(&["-n"])
            )
        );
        assert_eq!(
            split("'/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code' --wait"),
            (
                "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code".to_string(),
                words(&["--wait"])
            )
        );
        assert_eq!(
            split(r"C:\tools\edit.exe -n"),
            (r"C:\tools\edit.exe".to_string(), words(&["-n"])),
            "a Windows path keeps its backslashes"
        );

        // A path with spaces and no quotes, that is a file: the whole text.
        let dir = scratch("editor");
        std::fs::create_dir_all(dir.join("My Editor")).expect("folder");
        let program = dir.join("My Editor").join("edit");
        std::fs::write(&program, "").expect("program");
        let whole = program.to_string_lossy().to_string();
        assert_eq!(split(&whole), (whole.clone(), words(&[])));
        let quoted = format!("\"{whole}\" -n");
        assert_eq!(split(&quoted), (whole.clone(), words(&["-n"])));
        assert_eq!(editor_display_name(&quoted), "edit");
        assert_eq!(get_editor_detected_path(&quoted), Some(whole));
        std::fs::remove_dir_all(&dir).expect("remove scratch folder");
    }

    /// The editor with spaces in its path and an argument starts, and gets the argument.
    #[cfg(unix)]
    #[test]
    fn an_editor_with_spaces_in_its_path_and_arguments_starts() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("editor-run");
        std::fs::create_dir_all(dir.join("My Editor")).expect("folder");
        let program = dir.join("My Editor").join("edit");
        let marker = dir.join("ran");
        std::fs::write(
            &program,
            format!("#!/bin/sh\nprintf '%s ' \"$@\" > '{}'\n", marker.display()),
        )
        .expect("program");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
            .expect("executable");
        let command = format!("'{}' --flag", program.display());
        open_in_editor(dir.to_str().expect("UTF-8"), &command).expect("the editor starts");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !marker.is_file() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let given = std::fs::read_to_string(&marker).expect("the editor ran");
        assert!(given.starts_with("--flag "), "{given}");
        std::fs::remove_dir_all(&dir).expect("remove scratch folder");
    }

    /// A repository written as Windows writes it has no `/`: the folder was named after what
    /// follows the drive's `:`, or the whole path (7.7).
    #[test]
    fn a_clone_from_a_windows_path_is_named_after_its_last_folder() {
        for (url, name) in [
            (r"C:\work\proj.git", "proj"),
            (r"C:\work\proj\", "proj"),
            (r"\\server\share\repo.git", "repo"),
            ("C:/work/proj", "proj"),
            ("file:///C:/work/proj.git", "proj"),
            ("git@host:group/example.git", "example"),
            ("git@host:example.git", "example"),
        ] {
            assert_eq!(extract_repo_name_from_url(url), name, "{url}");
        }
    }

    /// git takes `nul`, `aux.txt` or `fix|bug` as branch names; Windows cannot make those
    /// folders (7.8).
    #[test]
    fn a_worktree_folder_has_a_name_windows_can_make() {
        for (branch, folder) in [
            ("feature/login", "feature-login"),
            ("fix|bug", "fix-bug"),
            ("a<b>", "a-b-"),
            ("q\"x", "q-x"),
            ("nul", "nul-"),
            ("aux.txt", "aux-.txt"),
            ("COM1", "COM1-"),
            ("lpt9.old", "lpt9-.old"),
            ("com0", "com0"),
            ("console", "console"),
            ("nullable", "nullable"),
            ("refs/heads/release/1.0", "release-1.0"),
        ] {
            assert_eq!(worktree_folder_name(branch), folder, "{branch}");
        }
        assert_eq!(
            default_worktree_path(Path::new("/w/app"), "", "nul"),
            Path::new("/w/app.worktrees").join("nul-")
        );
    }

    /// *Stash staged* passes `--staged`, which git knows from 2.35: an older git's refusal says
    /// which version is needed (7.10).
    #[test]
    fn an_option_an_old_git_does_not_know_says_the_version_needed() {
        let refusal = AppError::GitError(
            "error: unknown option `staged'\nusage: git stash [push] [-p | --patch]".to_string(),
        );
        let here = std::env::temp_dir();
        let here = here.to_str().expect("UTF-8");
        let said = needs_newer_git(
            here,
            refusal,
            "staged",
            "2.35",
            "Stashing only the staged changes",
        )
        .to_string();
        assert!(
            said.contains("Stashing only the staged changes needs Git 2.35 or newer"),
            "{said}"
        );
        assert!(!said.contains("usage:"), "{said}");
        assert!(
            said.contains("this is git version"),
            "the git in use is named: {said}"
        );

        let other = AppError::GitError("error: unknown option `keep'".to_string());
        assert_eq!(
            needs_newer_git(here, other, "staged", "2.35", "x").to_string(),
            "Git error: error: unknown option `keep'",
            "any other error stays as git said it"
        );
    }

    /// `code.cmd` runs through `cmd.exe`, whose console is hidden for the editor and, now, the
    /// merge tool too (7.4).
    #[test]
    fn shims_that_run_through_cmd_are_told_apart() {
        use crate::git::exec::runs_through_cmd;
        for program in [
            r"C:\Users\me\AppData\Local\Programs\Microsoft VS Code\bin\code.cmd",
            "code.CMD",
            "tool.bat",
        ] {
            assert!(runs_through_cmd(Path::new(program)), "{program}");
        }
        for program in ["code", "Code.exe", "/usr/bin/meld", "cmd"] {
            assert!(!runs_through_cmd(Path::new(program)), "{program}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `git log --follow --name-status`'s output for three commits, the middle one a merge.
    fn file_history_output() -> Vec<u8> {
        let commit =
            |hash: &str, subject: &str| format!("\u{1e}{hash}\0p\0Ann\0a@b\x001\0{subject}\n");
        let mut output = commit("c3", "edit é");
        output.push_str("\nM\tnew.txt\n");
        output.push_str(&commit("c2", "merge"));
        output.push_str(&commit("c1", "rename"));
        output.push_str("\nR100\told.txt\tnew.txt\n");
        output.push_str(&commit("c0", "create"));
        output.push_str("\nA\told.txt\n");
        output.into_bytes()
    }

    #[test]
    fn the_file_history_reads_the_same_however_git_output_is_cut() {
        let output = file_history_output();
        let read = |cuts: &[usize]| {
            let mut parser = FileHistoryParser::new("new.txt");
            let (mut entries, mut from) = (Vec::new(), 0);
            for cut in cuts.iter().copied().chain([output.len()]) {
                entries.extend(parser.feed(&output[from..cut]));
                from = cut;
            }
            entries.extend(parser.finish());
            entries
        };
        let whole = read(&[]);
        let summary: Vec<_> = whole
            .iter()
            .map(|e| (e.hash.as_str(), e.status.as_str(), e.path.as_str()))
            .collect();
        assert_eq!(
            summary,
            [
                ("c3", "M", "new.txt"),
                ("c2", "", "new.txt"),
                ("c1", "R", "new.txt"),
                ("c0", "A", "old.txt")
            ]
        );
        assert_eq!(whole[0].subject, "edit é");
        for cut in 0..output.len() {
            assert_eq!(read(&[cut]), whole, "cut at {cut}");
        }
        let every_byte: Vec<usize> = (1..output.len()).collect();
        assert_eq!(read(&every_byte), whole);
    }

    #[test]
    fn a_commit_is_taken_as_soon_as_its_changes_are_there() {
        // The next one can be the whole walk away.
        let mut parser = FileHistoryParser::new("a.txt");
        let first = "\u{1e}c1\0\0Ann\0a@b\x001\0subject\n\nM\ta.txt\n";
        assert_eq!(parser.feed(first.as_bytes()).len(), 1);
        assert!(parser.finish().is_empty());
        // Without them it could still be either.
        let mut parser = FileHistoryParser::new("a.txt");
        assert!(
            parser
                .feed("\u{1e}c1\0\0Ann\0a@b\x001\0subject\n".as_bytes())
                .is_empty()
        );
        assert_eq!(parser.finish().len(), 1);
    }
    use std::collections::HashSet;

    #[test]
    fn a_new_worktree_goes_next_to_the_repository_by_default() {
        let main = Path::new("/src/app");
        assert_eq!(
            default_worktree_path(main, "${repo}.worktrees", "feature/login"),
            PathBuf::from("/src/app.worktrees/feature-login")
        );
        assert_eq!(
            default_worktree_path(main, "", "main"),
            PathBuf::from("/src/app.worktrees/main")
        );
        assert_eq!(
            default_worktree_path(main, "trees/${repo}", "x"),
            PathBuf::from("/src/trees/app/x")
        );
        #[cfg(unix)]
        assert_eq!(
            default_worktree_path(main, "/wt/${repo}", "refs/heads/a/b"),
            PathBuf::from("/wt/app/a-b")
        );
    }

    #[test]
    fn only_the_conflicts_block_git_appends_is_cut_from_the_message() {
        let git_wrote = "Fix it\n\n## Summary\n#123 fixed\n\n# Conflicts:\n#\ta.txt\n#\tb.txt\n";
        assert_eq!(
            without_conflicts_comment(git_wrote, "#"),
            "Fix it\n\n## Summary\n#123 fixed"
        );
        // core.commentChar=; and auto: the block starts with that character.
        let semicolon = "Fix it\n#123\n\n; Conflicts:\n;\ta.txt\n";
        assert_eq!(without_conflicts_comment(semicolon, ";"), "Fix it\n#123");
        assert_eq!(without_conflicts_comment(semicolon, "auto"), "Fix it\n#123");
        assert_eq!(
            without_conflicts_comment(semicolon, "#"),
            semicolon.trim(),
            "another character's block is text"
        );
        // No block: nothing is cut, not even a last line starting with `#`.
        assert_eq!(
            without_conflicts_comment("Merge x\n\n#7\n", "#"),
            "Merge x\n\n#7"
        );
    }

    #[test]
    fn paths_git_would_quote_are_quoted_in_patch_headers() {
        assert_eq!(patch_path("a/", "my file.txt"), "a/my file.txt");
        assert_eq!(patch_path("b/", "caffè.txt"), "b/caffè.txt");
        assert_eq!(patch_path("a/", "tab\there.txt"), r#""a/tab\there.txt""#);
        assert_eq!(patch_path("b/", "q\"uote\\x\u{1}"), r#""b/q\"uote\\x\001""#);
    }

    #[test]
    fn autocrlf_is_set_and_removed_in_the_repository_config() {
        let tmp = std::env::temp_dir().join(format!("ctrlgit_autocrlf_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create temp dir");
        let root = tmp.to_str().unwrap();
        git_exec(root, &["init", "-q"]).expect("git init");

        assert_eq!(get_autocrlf(root, false), None);
        set_autocrlf(root, false, Some("input")).expect("set autocrlf");
        assert_eq!(get_autocrlf(root, false).as_deref(), Some("input"));
        set_autocrlf(root, false, None).expect("unset autocrlf");
        assert_eq!(get_autocrlf(root, false), None);
        set_autocrlf(root, false, None).expect("unsetting twice is fine");
        assert!(set_autocrlf(root, false, Some("yes")).is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn line_endings_follow_the_setting_or_the_existing_file() {
        let mixed = "a\r\nb\nc\n";
        assert_eq!(LineEnding::Lf.apply(mixed, None), "a\nb\nc\n");
        assert_eq!(LineEnding::Crlf.apply(mixed, None), "a\r\nb\r\nc\r\n");
        assert_eq!(
            LineEnding::Auto.apply(mixed, Some("x\r\ny\r\n")),
            "a\r\nb\r\nc\r\n"
        );
        assert_eq!(LineEnding::Auto.apply(mixed, Some("x\ny\n")), "a\nb\nc\n");
        // A file that already mixes both, or a new one, is written as given.
        assert_eq!(LineEnding::Auto.apply(mixed, Some("x\r\ny\n")), mixed);
        assert_eq!(LineEnding::Auto.apply(mixed, None), mixed);
        assert_eq!(LineEnding::from_setting("CRLF"), LineEnding::Crlf);
        assert_eq!(LineEnding::from_setting("anything"), LineEnding::Auto);
    }

    #[test]
    fn a_rewritten_commit_drops_its_signature_and_keeps_merged_tags() {
        let object = b"tree 1111111111111111111111111111111111111111\n\
parent aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n\
parent bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\n\
author Ada <ada@example.invalid> 1000000000 +0100\n\
committer Ada <ada@example.invalid> 1000000000 +0100\n\
encoding ISO-8859-1\n\
mergetag object cccccccccccccccccccccccccccccccccccccccc\n type commit\n tag v1\n\
gpgsig -----BEGIN PGP SIGNATURE-----\n \n abc\n -----END PGP SIGNATURE-----\n\
\n\
message\n";
        let new_ids: std::collections::HashMap<String, String> =
            [("a".repeat(40), "d".repeat(40))].into_iter().collect();
        let kept = rewrite_commit_object(object, &new_ids, "Me <me@example.invalid> 2 +0000", None);
        let kept = String::from_utf8(kept).unwrap();
        assert_eq!(
            kept,
            format!(
                "tree {}\nparent {}\nparent {}\nauthor Ada <ada@example.invalid> 1000000000 +0100\n\
committer Me <me@example.invalid> 2 +0000\nencoding ISO-8859-1\n\
mergetag object {}\n type commit\n tag v1\n\nmessage\n",
                "1".repeat(40),
                "d".repeat(40),
                "b".repeat(40),
                "c".repeat(40)
            )
        );
        // A new message is UTF-8: the old encoding header goes with the old message.
        let reworded = rewrite_commit_object(
            object,
            &new_ids,
            "Me <me@example.invalid> 2 +0000",
            Some(b"new\n"),
        );
        let reworded = String::from_utf8(reworded).unwrap();
        assert!(
            !reworded.contains("encoding") && reworded.ends_with("\n\nnew\n"),
            "{reworded}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn where_links_cannot_be_made_a_link_to_a_file_is_copied_and_one_to_a_folder_is_not() {
        let dir =
            std::env::temp_dir().join(format!("ctrlgit_copy_link_fallback_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("from/folder")).unwrap();
        std::fs::create_dir_all(dir.join("to")).unwrap();
        std::fs::write(dir.join("from/file.txt"), "content\n").unwrap();
        std::os::unix::fs::symlink("file.txt", dir.join("from/alias.txt")).unwrap();
        std::os::unix::fs::symlink("folder", dir.join("from/alias-dir")).unwrap();
        // As on Windows without Developer Mode.
        let refused =
            |_: &Path, _: &Path, _: bool| Err(std::io::Error::other("privilege not held"));

        copy_link_with(
            &dir.join("from/alias.txt"),
            &dir.join("to/alias.txt"),
            refused,
        )
        .expect("a copy of the file");
        let copied = dir.join("to/alias.txt");
        assert!(!copied.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(&copied).unwrap(), "content\n");
        copy_link_with(
            &dir.join("from/alias-dir"),
            &dir.join("to/alias-dir"),
            refused,
        )
        .expect_err("a link to a folder is never followed");
        assert!(dir.join("to/alias-dir").symlink_metadata().is_err());
        // Where links can be made, a link stays a link.
        copy_link_with(
            &dir.join("from/alias.txt"),
            &dir.join("to/link.txt"),
            make_link,
        )
        .expect("a link");
        assert_eq!(
            std::fs::read_link(dir.join("to/link.txt")).unwrap(),
            Path::new("file.txt")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn gitignore_patterns_name_one_file_literally() {
        assert_eq!(gitignore_escape("a[1]*?.txt"), r"a\[1\]\*\?.txt");
        assert_eq!(gitignore_escape("#x!y\\z"), r"\#x\!y\\z");
        assert_eq!(gitignore_escape("end  "), r"end\ \ ");
        assert_eq!(
            gitignore_path_pattern("/src/[slug]/", true),
            r"/src/\[slug\]/"
        );
        let options = GitignoreOptions::for_path("app/[id]/page.t?x");
        assert_eq!(options.file_pattern, r"/app/\[id\]/page.t\?x");
        assert_eq!(options.ext_pattern.as_deref(), Some(r"*.t\?x"));
        assert_eq!(options.dir_pattern.as_deref(), Some(r"/app/\[id\]/"));
    }

    #[test]
    fn test_gitignore_options_for_various_paths() {
        let opt1 = GitignoreOptions::for_path("notes.txt");
        assert_eq!(opt1.file_pattern, "/notes.txt");
        assert_eq!(opt1.ext_pattern.as_deref(), Some("*.txt"));
        assert_eq!(opt1.dir_pattern, None);
        assert_eq!(opt1.top_dir_pattern, None);

        let opt2 = GitignoreOptions::for_path("target/debug/app.log");
        assert_eq!(opt2.file_pattern, "/target/debug/app.log");
        assert_eq!(opt2.ext_pattern.as_deref(), Some("*.log"));
        assert_eq!(opt2.dir_pattern.as_deref(), Some("/target/debug/"));
        assert_eq!(opt2.top_dir_pattern.as_deref(), Some("/target/"));

        let opt3 = GitignoreOptions::for_path(".env");
        assert_eq!(opt3.file_pattern, "/.env");
        assert_eq!(opt3.ext_pattern, None);
        assert_eq!(opt3.dir_pattern, None);

        let opt4 = GitignoreOptions::for_path("a/b/c/binary");
        assert_eq!(opt4.file_pattern, "/a/b/c/binary");
        assert_eq!(opt4.ext_pattern, None);
        assert_eq!(opt4.dir_pattern.as_deref(), Some("/a/b/c/"));
        assert_eq!(opt4.top_dir_pattern.as_deref(), Some("/a/"));
    }

    #[test]
    fn test_add_to_gitignore_creates_and_appends() {
        let temp =
            std::env::temp_dir().join(format!("ctrlgit_gitignore_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).expect("create temp dir");
        let root = temp.to_str().unwrap();

        // 1. Creates new .gitignore
        add_to_gitignore(root, "*.log").expect("add *.log");
        let path = temp.join(".gitignore");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "*.log
"
        );

        // 2. Appends another pattern
        add_to_gitignore(root, "/target/").expect("add /target/");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "*.log
/target/
"
        );

        // 3. Idempotent: adding existing does not duplicate
        add_to_gitignore(root, "*.log").expect("duplicate add");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "*.log
/target/
"
        );

        // 4. Multiple patterns
        add_patterns_to_gitignore(root, &["/secret.env".into(), "*.tmp".into()])
            .expect("add multiple");
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains(
            "/secret.env
"
        ));
        assert!(content.contains(
            "*.tmp
"
        ));
    }

    #[test]
    fn test_build_hunk_patch_stage_and_unstage() {
        let diff = r#"diff --git a/multi.txt b/multi.txt
index 84275f9..1913d68 100644
--- a/multi.txt
+++ b/multi.txt
@@ -1,4 +1,4 @@
 line1
-line2
+line2_mod
 line3
 line4
@@ -10,4 +10,4 @@
 line10
-line11
+line11_mod
 line12
 line13
"#;

        // Stage Hunk 0 only
        let patch0 = build_hunk_patch(diff, "multi.txt", 0, SelectedPatchMode::Stage)
            .expect("hunk 0 patch should be generated");
        assert!(patch0.contains("+line2_mod"));
        assert!(!patch0.contains("+line11_mod"));

        // Stage Hunk 1 only
        let patch1 = build_hunk_patch(diff, "multi.txt", 1, SelectedPatchMode::Stage)
            .expect("hunk 1 patch should be generated");
        assert!(!patch1.contains("+line2_mod"));
        assert!(patch1.contains("+line11_mod"));

        // Unstage Hunk 1
        let unstage_patch1 = build_hunk_patch(diff, "multi.txt", 1, SelectedPatchMode::Unstage)
            .expect("unstage hunk 1 patch");
        assert!(unstage_patch1.contains("+line11_mod"));
    }

    #[test]
    fn test_build_selected_patch_stage_partial() {
        let diff = r#"diff --git a/foo.txt b/foo.txt
index 84275f9..1913d68 100644
--- a/foo.txt
+++ b/foo.txt
@@ -1,4 +1,5 @@
 line1
-line2
-line3
+line2_mod
+line3_mod
 line4
+line5_add
"#;

        let mut sel = HashSet::new();
        // Hunk 0:
        // line 0: line1
        // line 1: -line2 (select)
        // line 2: -line3
        // line 3: +line2_mod (select)
        // line 4: +line3_mod
        // line 5: line4
        // line 6: +line5_add
        sel.insert((0, 1));
        sel.insert((0, 3));

        let patch = build_selected_patch(diff, "foo.txt", &sel, SelectedPatchMode::Stage)
            .expect("patch should be generated");

        assert!(patch.starts_with("--- a/foo.txt\n+++ b/foo.txt\n@@ -1,4 +1,4 @@\n"));
        // The row -line2 | +line2_mod is staged where it is, before line3 which stays.
        assert!(patch.contains(" line1\n-line2\n+line2_mod\n line3\n line4\n"));
        assert!(!patch.contains("+line3_mod"));
        assert!(!patch.contains("+line5_add"));
    }

    #[test]
    fn test_build_selected_patch_crlf_preserves_line_endings() {
        // git ends the header with `\n` and the lines of a CRLF file with `\r\n`.
        let diff = "diff --git a/foo.txt b/foo.txt\n\
index 84275f9..1913d68 100644\n\
--- a/foo.txt\n\
+++ b/foo.txt\n\
@@ -1,4 +1,5 @@\n\
 line1\r\n\
-line2\r\n\
-line3\r\n\
+line2_mod\r\n\
+line3_mod\r\n\
 line4\r\n\
+line5_add\r\n";

        let mut sel = HashSet::new();
        sel.insert((0, 1));
        sel.insert((0, 3));

        let patch = build_selected_patch(diff, "foo.txt", &sel, SelectedPatchMode::Stage)
            .expect("patch should be generated");

        assert_eq!(
            patch,
            "--- a/foo.txt\n+++ b/foo.txt\n@@ -1,4 +1,4 @@\n line1\r\n-line2\r\n+line2_mod\r\n line3\r\n line4\r\n"
        );
    }

    #[test]
    fn test_build_selected_patch_discard_partial() {
        let diff = r#"--- a/foo.txt
+++ b/foo.txt
@@ -1,4 +1,5 @@
 line1
-line2
-line3
+line2_mod
+line3_mod
 line4
+line5_add
"#;

        let mut sel = HashSet::new();
        // Discarding only line2 changes: -line2 and +line2_mod
        sel.insert((0, 1));
        sel.insert((0, 3));

        let patch = build_selected_patch(diff, "foo.txt", &sel, SelectedPatchMode::Discard)
            .expect("patch should be generated");

        assert!(patch.starts_with("--- a/foo.txt\n+++ b/foo.txt\n@@ -1,5 +1,5 @@\n"));
        assert!(patch.contains(" line1\n-line2\n+line2_mod\n line3_mod\n line4\n"));
        assert!(!patch.contains("-line3"));
    }

    #[test]
    fn test_build_selected_patch_empty_or_context_only() {
        let diff = r#"--- a/foo.txt
+++ b/foo.txt
@@ -1,4 +1,4 @@
 line1
-line2
+line2_mod
 line3
"#;

        let sel_empty = HashSet::new();
        assert!(
            build_selected_patch(diff, "foo.txt", &sel_empty, SelectedPatchMode::Stage).is_none()
        );

        let mut sel_context_only = HashSet::new();
        sel_context_only.insert((0, 0)); // line1 is context
        sel_context_only.insert((0, 3)); // line3 is context
        assert!(
            build_selected_patch(diff, "foo.txt", &sel_context_only, SelectedPatchMode::Stage)
                .is_none()
        );
    }

    #[test]
    fn test_build_selected_patch_new_file() {
        let diff = r#"--- /dev/null
+++ b/new_file.txt
@@ -0,0 +1,3 @@
+first
+second
+third
"#;

        let mut sel = HashSet::new();
        sel.insert((0, 0)); // +first
        sel.insert((0, 2)); // +third

        let patch = build_selected_patch(diff, "new_file.txt", &sel, SelectedPatchMode::Stage)
            .expect("patch should be generated");

        assert!(patch.starts_with("--- /dev/null\n+++ b/new_file.txt\n@@ -0,0 +1,2 @@\n"));
        assert!(patch.contains("+first\n+third\n"));
        assert!(!patch.contains("+second"));
    }

    #[test]
    fn test_live_selected_patch_operations() {
        let tmp = std::env::temp_dir().join(format!(
            "ctrlgit_selected_patch_test_{}",
            std::process::id()
        ));
        if tmp.exists() {
            let _ = std::fs::remove_dir_all(&tmp);
        }
        std::fs::create_dir_all(&tmp).expect("create temp dir");
        let root = tmp.to_str().unwrap();

        git_exec(root, &["init"]).expect("git init");
        git_exec(root, &["config", "user.name", "test"]).expect("git config name");
        git_exec(root, &["config", "user.email", "test@test.com"]).expect("git config email");

        let file_path = tmp.join("foo.txt");
        std::fs::write(&file_path, "line1\nline2\nline3\nline4\n").expect("write file");
        git_exec(root, &["add", "foo.txt"]).expect("git add");
        git_exec(root, &["commit", "-m", "init"]).expect("git commit");

        std::fs::write(
            &file_path,
            "line1\nline2_mod\nline3_mod\nline4\nline5_add\n",
        )
        .expect("write file");

        let diff = get_file_diff(root, &DiffSource::Unstaged, "foo.txt", "M").expect("get diff");
        let mut sel = HashSet::new();
        // Select only line2 changes: -line2 (idx 1), +line2_mod (idx 3)
        sel.insert((0, 1));
        sel.insert((0, 3));

        let stage_patch = build_selected_patch(&diff, "foo.txt", &sel, SelectedPatchMode::Stage)
            .expect("build stage patch");
        stage_selected_patch(root, &stage_patch).expect("stage patch");

        let staged_diff =
            get_file_diff(root, &DiffSource::Staged, "foo.txt", "M").expect("staged diff");
        assert!(staged_diff.contains("+line2_mod"));
        assert!(!staged_diff.contains("+line3_mod"));
        assert!(!staged_diff.contains("+line5_add"));

        // The modified line is staged in its place, line3 after it.
        let index = git_exec(root, &["show", ":foo.txt"]).expect("index content");
        assert_eq!(
            index.as_bytes(),
            "line1\nline2_mod\nline3\nline4\n".as_bytes()
        );

        // Now unstage line2_mod
        // In the staged diff the row is -line2 (idx 1), +line2_mod (idx 2).
        let sel: HashSet<(usize, usize)> = [(0, 1), (0, 2)].into_iter().collect();
        let unstage_patch =
            build_selected_patch(&staged_diff, "foo.txt", &sel, SelectedPatchMode::Unstage)
                .expect("build unstage patch");
        unstage_selected_patch(root, &unstage_patch).expect("unstage patch");

        let staged_diff_after =
            get_file_diff(root, &DiffSource::Staged, "foo.txt", "M").unwrap_or_default();
        assert!(!staged_diff_after.contains("+line2_mod"));

        // Now discard line5_add
        let unstaged_diff =
            get_file_diff(root, &DiffSource::Unstaged, "foo.txt", "M").expect("unstaged diff");
        let mut sel_discard = HashSet::new();
        sel_discard.insert((0, 6)); // +line5_add
        let discard_patch = build_selected_patch(
            &unstaged_diff,
            "foo.txt",
            &sel_discard,
            SelectedPatchMode::Discard,
        )
        .expect("build discard patch");
        discard_selected_patch(root, &discard_patch).expect("discard patch");

        let content_after = std::fs::read_to_string(&file_path).expect("read content");
        assert!(!content_after.contains("line5_add"));
        assert!(content_after.contains("line2_mod"));
        assert!(content_after.contains("line3_mod"));
    }

    #[test]
    fn test_live_selected_patch_operations_crlf() {
        let tmp = std::env::temp_dir().join(format!(
            "ctrlgit_selected_patch_crlf_test_{}",
            std::process::id()
        ));
        if tmp.exists() {
            let _ = std::fs::remove_dir_all(&tmp);
        }
        std::fs::create_dir_all(&tmp).expect("create temp dir");
        let root = tmp.to_str().unwrap();

        git_exec(root, &["init"]).expect("git init");
        git_exec(root, &["config", "user.name", "test"]).expect("git config name");
        git_exec(root, &["config", "user.email", "test@test.com"]).expect("git config email");
        git_exec(root, &["config", "core.autocrlf", "false"]).expect("git config autocrlf false");

        let file_path = tmp.join("crlf_file.txt");
        std::fs::write(&file_path, b"line1\r\nline2\r\nline3\r\nline4\r\n").expect("write file");
        git_exec(root, &["add", "crlf_file.txt"]).expect("git add");
        git_exec(root, &["commit", "-m", "init"]).expect("git commit");

        std::fs::write(
            &file_path,
            b"line1\r\nline2_mod\r\nline3_mod\r\nline4\r\nline5_add\r\n",
        )
        .expect("write modified crlf file");

        let diff =
            get_file_diff(root, &DiffSource::Unstaged, "crlf_file.txt", "M").expect("get diff");
        assert!(
            diff.contains("\r\n"),
            "diff must preserve CRLF line endings from repository file"
        );

        let mut sel = HashSet::new();
        // Select line2 modification: -line2 (idx 1), +line2_mod (idx 3)
        sel.insert((0, 1));
        sel.insert((0, 3));

        let stage_patch =
            build_selected_patch(&diff, "crlf_file.txt", &sel, SelectedPatchMode::Stage)
                .expect("build stage patch");
        assert!(stage_patch.contains("\r\n"), "patch must preserve CRLF");
        stage_selected_patch(root, &stage_patch).expect("stage patch on CRLF file must succeed");

        let staged_diff =
            get_file_diff(root, &DiffSource::Staged, "crlf_file.txt", "M").expect("staged diff");
        assert!(staged_diff.contains("+line2_mod"));
        assert!(!staged_diff.contains("+line3_mod"));

        // The modified line is staged in its place, line3 after it.
        let index = git_exec(root, &["show", ":crlf_file.txt"]).expect("index content");
        assert_eq!(
            index.as_bytes(),
            b"line1\r\nline2_mod\r\nline3\r\nline4\r\n"
        );

        // Unstage line2_mod
        // In the staged diff the row is -line2 (idx 1), +line2_mod (idx 2).
        let sel: HashSet<(usize, usize)> = [(0, 1), (0, 2)].into_iter().collect();
        let unstage_patch = build_selected_patch(
            &staged_diff,
            "crlf_file.txt",
            &sel,
            SelectedPatchMode::Unstage,
        )
        .expect("build unstage patch");
        unstage_selected_patch(root, &unstage_patch)
            .expect("unstage patch on CRLF file must succeed");

        let staged_diff_after =
            get_file_diff(root, &DiffSource::Staged, "crlf_file.txt", "M").unwrap_or_default();
        assert!(!staged_diff_after.contains("+line2_mod"));

        // Discard line5_add
        let unstaged_diff = get_file_diff(root, &DiffSource::Unstaged, "crlf_file.txt", "M")
            .expect("unstaged diff");
        let mut sel_discard = HashSet::new();
        sel_discard.insert((0, 6)); // +line5_add
        let discard_patch = build_selected_patch(
            &unstaged_diff,
            "crlf_file.txt",
            &sel_discard,
            SelectedPatchMode::Discard,
        )
        .expect("build discard patch");
        discard_selected_patch(root, &discard_patch)
            .expect("discard patch on CRLF file must succeed");

        let content_after = std::fs::read(&file_path).expect("read content");
        let content_str = String::from_utf8_lossy(&content_after);
        assert!(!content_str.contains("line5_add"));
        assert!(content_str.contains("line2_mod"));
        assert!(content_str.contains("line3_mod"));
    }

    #[test]
    fn test_live_checkout_and_fast_forward() {
        let tmp = std::env::temp_dir().join(format!("ctrlgit_ff_test_{}", std::process::id()));
        if tmp.exists() {
            let _ = std::fs::remove_dir_all(&tmp);
        }
        std::fs::create_dir_all(&tmp).expect("create temp dir");
        let root = tmp.to_str().unwrap();

        git_exec(root, &["init"]).expect("git init");
        git_exec(root, &["config", "user.name", "test"]).expect("git config name");
        git_exec(root, &["config", "user.email", "test@test.com"]).expect("git config email");

        std::fs::write(tmp.join("file.txt"), "v1\n").expect("write file");
        git_exec(root, &["add", "file.txt"]).expect("git add");
        git_exec(root, &["commit", "-m", "commit 1"]).expect("git commit");

        // Create a simulated remote ref `refs/remotes/origin/feat`
        std::fs::write(tmp.join("file.txt"), "v2\n").expect("write file");
        git_exec(root, &["commit", "-am", "commit 2"]).expect("git commit");
        let commit2 = git_exec(root, &["rev-parse", "HEAD"])
            .expect("rev-parse")
            .trim()
            .to_string();

        git_exec(root, &["update-ref", "refs/remotes/origin/feat", &commit2]).expect("update-ref");

        // Reset local branch to commit 1
        git_exec(root, &["reset", "--hard", "HEAD~1"]).expect("reset");
        let commit1 = git_exec(root, &["rev-parse", "HEAD"])
            .expect("rev-parse")
            .trim()
            .to_string();
        assert_ne!(commit1, commit2);

        // 1. Checkout origin/feat when local 'feat' does not exist -> creates tracking branch
        checkout(root, "origin/feat").expect("checkout origin/feat");
        let current_branch =
            git_exec(root, &["rev-parse", "--abbrev-ref", "HEAD"]).expect("rev-parse");
        assert_eq!(current_branch.trim(), "feat");
        let current_hash = git_exec(root, &["rev-parse", "HEAD"])
            .expect("rev-parse")
            .trim()
            .to_string();
        assert_eq!(current_hash, commit2);

        // Switch back to master/main
        let default_branch =
            if git_exec(root, &["rev-parse", "--verify", "refs/heads/main"]).is_ok() {
                "main"
            } else {
                "master"
            };
        checkout(root, default_branch).expect("checkout default");

        // 2. Test fast_forward function: fast-forward default branch to commit 2
        fast_forward(root, &commit2).expect("fast_forward");
        let head_after_ff = git_exec(root, &["rev-parse", "HEAD"])
            .expect("rev-parse")
            .trim()
            .to_string();
        assert_eq!(head_after_ff, commit2);
    }

    #[test]
    fn test_live_stash_operations() {
        let tmp = std::env::temp_dir().join(format!("ctrlgit_stash_test_{}", std::process::id()));
        if tmp.exists() {
            let _ = std::fs::remove_dir_all(&tmp);
        }
        std::fs::create_dir_all(&tmp).expect("create temp dir");
        let root = tmp.to_str().unwrap();

        git_exec(root, &["init"]).expect("git init");
        git_exec(root, &["config", "user.name", "test"]).expect("git config name");
        git_exec(root, &["config", "user.email", "test@test.com"]).expect("git config email");

        std::fs::write(tmp.join("base.txt"), "hello base\n").expect("write file");
        git_exec(root, &["add", "base.txt"]).expect("git add");
        git_exec(root, &["commit", "-m", "initial"]).expect("git commit");

        // Create dirty working tree change
        std::fs::write(tmp.join("work.txt"), "stashed work\n").expect("write work file");
        assert!(tmp.join("work.txt").exists());

        // 1. Stash push
        stash_push(root, None, false, Some("test stash 1")).expect("stash push");
        assert!(
            !tmp.join("work.txt").exists(),
            "untracked work.txt should be stashed"
        );

        let stash_list = git_exec(root, &["stash", "list"]).expect("stash list");
        assert!(stash_list.contains("test stash 1"));

        // 2. Stash apply
        stash_apply(root, "stash@{0}").expect("stash apply");
        assert!(
            tmp.join("work.txt").exists(),
            "work.txt should be restored after apply"
        );

        // Discard applied changes so stash_branch can restore cleanly
        std::fs::remove_file(tmp.join("work.txt")).expect("remove file");

        // 3. Stash branch
        stash_branch(root, "stash-test-branch", "stash@{0}").expect("stash branch");
        let current_branch =
            git_exec(root, &["rev-parse", "--abbrev-ref", "HEAD"]).expect("rev-parse");
        assert_eq!(current_branch.trim(), "stash-test-branch");
        assert!(
            tmp.join("work.txt").exists(),
            "work.txt should exist on new branch"
        );

        // Create another stash and clear
        std::fs::write(tmp.join("temp.txt"), "temp\n").expect("write temp");
        stash_push(root, None, false, Some("temp stash")).expect("stash push");
        stash_clear(root).expect("stash clear");
        let list_after_clear = git_exec(root, &["stash", "list"]).expect("stash list");
        assert!(
            list_after_clear.trim().is_empty(),
            "stash list should be empty after clear"
        );
    }

    #[test]
    fn test_stash_push_options_include_untracked_flag() {
        let tmp =
            std::env::temp_dir().join(format!("ctrlgit_stash_options_{}", std::process::id()));
        if tmp.exists() {
            let _ = std::fs::remove_dir_all(&tmp);
        }
        std::fs::create_dir_all(&tmp).expect("create repo");
        let root = tmp.to_str().unwrap();

        git_exec(root, &["init"]).expect("git init");
        git_exec(root, &["config", "user.name", "test"]).expect("git config name");
        git_exec(root, &["config", "user.email", "test@test.com"]).expect("git config email");
        // Keep LF checkouts so content assertions also hold on Windows runners.
        git_exec(root, &["config", "core.autocrlf", "false"]).expect("git config autocrlf");
        std::fs::write(tmp.join("tracked.txt"), "base\n").expect("write tracked file");
        git_exec(root, &["add", "tracked.txt"]).expect("git add");
        git_exec(root, &["commit", "-m", "initial"]).expect("git commit");

        std::fs::write(tmp.join("tracked.txt"), "changed\n").expect("modify tracked file");
        std::fs::write(tmp.join("untracked.txt"), "new\n").expect("write untracked file");
        stash_push_with_options(root, None, false, false, Some("tracked only"))
            .expect("stash tracked only");
        assert!(
            tmp.join("untracked.txt").exists(),
            "untracked file should remain when disabled"
        );
        assert_eq!(
            std::fs::read_to_string(tmp.join("tracked.txt")).unwrap(),
            "base\n"
        );

        stash_apply(root, "stash@{0}").expect("apply tracked stash");
        std::fs::remove_file(tmp.join("untracked.txt")).expect("remove untracked file");
        stash_push_with_options(root, None, false, true, Some("including untracked"))
            .expect("stash with untracked");
        assert!(
            !tmp.join("untracked.txt").exists(),
            "untracked file should be stashed when enabled"
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_editor_detection_and_open_in_editor() {
        // Non-existent command should return false / None
        assert!(!is_editor_available("non_existent_binary_foo_bar_xyz"));
        assert_eq!(
            get_editor_detected_path("non_existent_binary_foo_bar_xyz"),
            None
        );

        // Path that does not exist should return error on open_in_editor
        let err = open_in_editor("/path/that/does/not/exist/99999", "code");
        assert!(err.is_err());

        // Test with a known system binary like 'sh' or 'ls'
        assert!(is_editor_available("sh"));
        let sh_path = get_editor_detected_path("sh");
        assert!(sh_path.is_some());

        // Test build_editor_args automatically adds -n for VS Code family
        let args = build_editor_args("code", vec![]);
        assert_eq!(args, vec!["-n"]);

        let args_cursor = build_editor_args("cursor", vec![]);
        assert_eq!(args_cursor, vec!["-n"]);

        // Windows launchers
        for bin in ["code.cmd", "code.exe", "cursor.cmd", "codium.bat"] {
            assert_eq!(build_editor_args(bin, vec![]), vec!["-n"], "{bin}");
        }

        // Does not duplicate -n or override -r
        let args_existing_n = build_editor_args("code", vec!["-n".to_string()]);
        assert_eq!(args_existing_n, vec!["-n"]);

        let args_reuse = build_editor_args("code", vec!["-r".to_string()]);
        assert_eq!(args_reuse, vec!["-r"]);

        // Other editors are untouched
        let args_zed = build_editor_args("zed", vec![]);
        assert!(args_zed.is_empty());
    }

    #[test]
    fn test_clone_repository_and_name_extraction() {
        assert_eq!(
            extract_repo_name_from_url("https://github.com/rust-lang/rust.git"),
            "rust"
        );
        assert_eq!(
            extract_repo_name_from_url("https://github.com/rust-lang/rust"),
            "rust"
        );
        assert_eq!(
            extract_repo_name_from_url("https://github.com/rust-lang/rust/"),
            "rust"
        );
        assert_eq!(
            extract_repo_name_from_url("git@github.com:torvalds/linux.git"),
            "linux"
        );
        assert_eq!(
            extract_repo_name_from_url("ssh://git@gitlab.com/group/subgroup/project.git"),
            "project"
        );
        assert_eq!(extract_repo_name_from_url(""), "");

        // Empty URL or target directory should return error
        assert!(clone_repository("", "/tmp/some_dir", false).is_err());
        assert!(clone_repository("https://example.com/repo.git", "", false).is_err());
    }

    #[test]
    fn test_tag_lifecycle() {
        let tmp = std::env::temp_dir().join(format!(
            "ctrlgit_tag_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let tmp_str = tmp.to_string_lossy().to_string();

        let _ = git_exec(&tmp_str, &["init"]);
        let _ = git_exec(&tmp_str, &["config", "user.name", "Tester"]);
        let _ = git_exec(&tmp_str, &["config", "user.email", "test@example.com"]);
        let test_file = tmp.join("file.txt");
        std::fs::write(&test_file, "hello").unwrap();
        let _ = git_exec(&tmp_str, &["add", "file.txt"]);
        let _ = git_exec(&tmp_str, &["commit", "-m", "initial"]);

        // Create tag
        assert!(create_tag(&tmp_str, "v1.0.0", "HEAD", Some("Release 1.0.0"), false).is_ok());
        let tags_out = git_exec(&tmp_str, &["tag"]).unwrap();
        assert!(tags_out.contains("v1.0.0"));

        // Delete tag
        assert!(delete_tag(&tmp_str, "v1.0.0").is_ok());
        let tags_out2 = git_exec(&tmp_str, &["tag"]).unwrap();
        assert!(!tags_out2.contains("v1.0.0"));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}

// --- Remote Management Operations ---

/// Adds a new git remote: `git remote add <name> <url>`.
pub fn add_remote(root: &str, name: &str, url: &str) -> AppResult<()> {
    let name = name.trim();
    let url = url.trim();
    if name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    if name.starts_with("-")
        || name.contains(" ")
        || name.contains("	")
        || name.contains(
            "
",
        )
    {
        return Err(AppError::General(format!(
            "Invalid remote name: \x27{name}\x27"
        )));
    }
    if url.is_empty() {
        return Err(AppError::General("Remote URL cannot be empty".to_string()));
    }
    git_exec(root, &["remote", "add", name, url])?;
    Ok(())
}

/// Renames an existing git remote: `git remote rename <old_name> <new_name>`.
pub fn rename_remote(root: &str, old_name: &str, new_name: &str) -> AppResult<()> {
    let old_name = old_name.trim();
    let new_name = new_name.trim();
    if old_name.is_empty() || new_name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    if new_name.starts_with("-")
        || new_name.contains(" ")
        || new_name.contains("	")
        || new_name.contains(
            "
",
        )
    {
        return Err(AppError::General(format!(
            "Invalid remote name: \x27{new_name}\x27"
        )));
    }
    git_exec(root, &["remote", "rename", old_name, new_name])?;
    Ok(())
}

/// Changes the fetch and optional push URL for a remote:
/// `git remote set-url <name> <new_url>` and optionally `--push`.
pub fn set_remote_url(
    root: &str,
    name: &str,
    new_url: &str,
    push_url: Option<&str>,
) -> AppResult<()> {
    let name = name.trim();
    let new_url = new_url.trim();
    if name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    if new_url.is_empty() {
        return Err(AppError::General("Remote URL cannot be empty".to_string()));
    }
    git_exec(root, &["remote", "set-url", name, new_url])?;
    if let Some(push) = push_url
        .map(str::trim)
        .filter(|p| !p.is_empty() && *p != new_url)
    {
        git_exec(root, &["remote", "set-url", "--push", name, push])?;
    }
    Ok(())
}

/// Removes a git remote: `git remote remove <name>`.
pub fn remove_remote(root: &str, name: &str) -> AppResult<()> {
    not_an_option(name, "remote")?;
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    git_exec(root, &["remote", "remove", name])?;
    Ok(())
}

/// Prunes stale remote-tracking branches: `git remote prune <name>`.
pub fn prune_remote(root: &str, name: &str) -> AppResult<String> {
    not_an_option(name, "remote")?;
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    git_exec(root, &["remote", "prune", name])
}

/// Fetches a specific remote, optionally pruning stale branches:
/// `git fetch [--prune] <name>`.
pub fn fetch_remote_named(root: &str, name: &str, prune: bool) -> AppResult<String> {
    not_an_option(name, "remote")?;
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::General("Remote name cannot be empty".to_string()));
    }
    let mut args = vec!["fetch"];
    if prune {
        args.push("--prune");
    }
    args.push(name);
    git_exec(root, &args)
}

/// Prunes stale branches for all configured remotes: one `git remote prune <remotes>...`.
pub fn prune_all_remotes(root: &str) -> AppResult<String> {
    let remotes_out = git_exec(root, &["remote"])?;
    let remotes: Vec<&str> = remotes_out
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if remotes.is_empty() {
        return Ok("No remote is configured".to_string());
    }
    let mut args = vec!["remote", "prune"];
    args.extend(remotes);
    let out = git_exec(root, &args)?;
    let pruned: Vec<&str> = out.lines().filter(|l| l.contains("[pruned]")).collect();
    Ok(if pruned.is_empty() {
        "No stale remote branches to prune".to_string()
    } else {
        format!("Pruned {} stale remote branch(es)", pruned.len())
    })
}

/// Splits a remote branch reference name (e.g. `origin/feature/x`) into (`origin`, `feature/x`).
pub fn split_remote_branch(remotes: &[String], name: &str) -> Option<(String, String)> {
    remotes
        .iter()
        .filter(|remote| {
            name.len() > remote.len() + 1
                && name.starts_with(remote.as_str())
                && name.as_bytes()[remote.len()] == b'/'
        })
        .max_by_key(|remote| remote.len())
        .map(|remote| (remote.clone(), name[remote.len() + 1..].to_string()))
}

/// Reads reflog entries for the given target reference (defaults to "HEAD").
pub fn read_reflog(
    root: &str,
    target_ref: Option<&str>,
    max_count: usize,
) -> AppResult<Vec<ReflogEntry>> {
    let target = target_ref.unwrap_or("HEAD");
    let count_str = max_count.to_string();
    let format = "%gd%x00%h%x00%H%x00%gs%x00%gn%x00";
    let args = [
        "reflog",
        "show",
        "--date=unix",
        "-n",
        &count_str,
        &format!("--format={format}"),
        target,
        "--",
    ];
    let out = git_exec(root, &args)?;
    Ok(crate::git::parse::parse_reflog(&out, target))
}

/// Exports a commit as a formatted patch file (`git format-patch -1 <rev>`).
/// If `output_path` is a directory, writes into that directory; if it is a file path, writes to that file.
pub fn export_commit_patch(root: &str, rev: &str, output_path: &Path) -> AppResult<PathBuf> {
    not_an_option(rev, "revision")?;
    let rev = rev.trim();
    if rev.is_empty() {
        return Err(AppError::General(
            "Commit revision cannot be empty".to_string(),
        ));
    }
    if output_path.is_dir() {
        let out_str = git_exec(
            root,
            &[
                "format-patch",
                "-1",
                rev,
                "-o",
                &output_path.to_string_lossy(),
            ],
        )?;
        let written = out_str
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                output_path.join(format!("{}.patch", rev.chars().take(8).collect::<String>()))
            });
        Ok(written)
    } else {
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let patch_bytes = git_exec_bytes(root, &["format-patch", "-1", rev, "--stdout"])?;
        std::fs::write(output_path, patch_bytes)?;
        Ok(output_path.to_path_buf())
    }
}

/// Exports uncommitted working tree changes as a unified binary patch.
pub fn export_working_patch(
    root: &str,
    staged_only: bool,
    output_path: &Path,
) -> AppResult<PathBuf> {
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let patch_bytes = if staged_only {
        git_exec_bytes(root, &["diff", "--cached", "--binary"])?
    } else {
        git_exec_bytes(root, &["diff", "HEAD", "--binary"])
            .or_else(|_| git_exec_bytes(root, &["diff", "--binary"]))?
    };
    std::fs::write(output_path, patch_bytes)?;
    Ok(output_path.to_path_buf())
}

/// Verifies whether a patch file applies cleanly without making changes (`git apply --check`).
/// git's exit status decides: warnings it prints (trailing whitespace) don't stop a patch.
pub fn check_patch(root: &str, patch_path: &Path) -> AppResult<()> {
    let patch_str = patch_path.to_string_lossy();
    git_exec(root, &["apply", "--check", &patch_str])?;
    Ok(())
}

/// What git said about a patch it applied: its output, or `done` when it said nothing.
fn patch_outcome(stdout: &str, stderr: &str, done: String) -> String {
    let said: Vec<&str> = [stdout.trim(), stderr.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if said.is_empty() {
        done
    } else {
        said.join("\n")
    }
}

/// Applies a patch to the working copy or index (`git apply [--3way] [--index] <patch>`).
pub fn apply_patch(
    root: &str,
    patch_path: &Path,
    three_way: bool,
    index: bool,
) -> AppResult<String> {
    let mut args = vec!["apply".to_string()];
    if three_way {
        args.push("--3way".to_string());
    }
    if index {
        args.push("--index".to_string());
    }
    args.push(patch_path.to_string_lossy().to_string());
    // `--3way` reports "Applied patch to 'x' cleanly." on stderr: only the exit status fails.
    let (stdout, stderr) = crate::git::exec::git_exec_with_stderr(root, &args)?;
    Ok(patch_outcome(
        &stdout,
        &stderr,
        format!("Patch applied from {}", patch_path.display()),
    ))
}

/// Applies a mailbox/format-patch patch as a commit (`git am [--3way] <patch>`).
pub fn am_patch(root: &str, patch_path: &Path, three_way: bool) -> AppResult<String> {
    let mut args = vec!["am".to_string()];
    if three_way {
        args.push("--3way".to_string());
    }
    args.push(patch_path.to_string_lossy().to_string());
    let (stdout, stderr) = crate::git::exec::git_exec_with_stderr(root, &args)?;
    Ok(patch_outcome(
        &stdout,
        &stderr,
        format!("Patch committed from {}", patch_path.display()),
    ))
}

/// Exports a repository commit or tree-ish as a compressed archive (`git archive`).
/// Supports `.zip`, `.tar.gz`, `.tgz`, `.tar`.
pub fn export_archive(
    root: &str,
    tree_ish: &str,
    output_path: &Path,
    prefix: Option<&str>,
) -> AppResult<PathBuf> {
    let tree_ish = tree_ish.trim();
    if tree_ish.is_empty() {
        return Err(AppError::General(
            "Tree-ish revision cannot be empty".to_string(),
        ));
    }
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let out_str = output_path.to_string_lossy();
    let fmt = if out_str.ends_with(".tar.gz") || out_str.ends_with(".tgz") {
        "tar.gz"
    } else if out_str.ends_with(".tar") {
        "tar"
    } else {
        "zip"
    };

    let mut args = vec![
        "archive".to_string(),
        format!("--format={fmt}"),
        format!("--output={out_str}"),
    ];
    if let Some(pfx) = prefix {
        let p = pfx.trim();
        if !p.is_empty() {
            let normalized = if p.ends_with("/") {
                p.to_string()
            } else {
                format!("{p}/")
            };
            args.push(format!("--prefix={normalized}"));
        }
    }
    args.push(tree_ish.to_string());

    git_exec(root, &args)?;
    Ok(output_path.to_path_buf())
}

// -----------------------------------------------------------------------------
// Git Rerere (Reuse Recorded Resolution)
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, PartialEq, Eq)]
pub struct RerereInfo {
    pub enabled: bool,
    pub cache_count: usize,
    pub active_files: Vec<String>,
}

/// A boolean of the configuration git reads for `root` (every file, includes):
/// `git config --type=bool --get <key>`, read in process when possible. `None` when unset.
pub fn config_bool(root: &str, key: &str) -> Option<bool> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc_state::config_bool(root, key) {
            Ok(value) => return value,
            Err(e) => log::debug!("in-process config {key} fell back to git: {e}"),
        }
    }
    git_exec(root, &["config", "--type=bool", "--get", key])
        .ok()
        .map(|value| value.trim() == "true")
}

/// Whether git signs commits here by default (`commit.gpgSign`).
pub fn is_commit_gpgsign_enabled(root: &str) -> bool {
    config_bool(root, "commit.gpgSign").unwrap_or(false)
}

pub fn get_rerere_info(root: &str) -> RerereInfo {
    let dirs = crate::git::gitdir::resolve_git_dirs(Path::new(root));
    let git_dir = dirs
        .as_ref()
        .map(|d| d.git_dir.clone())
        .unwrap_or_else(|| Path::new(root).join(".git"));
    let common_dir = dirs
        .as_ref()
        .map(|d| d.common_dir.clone())
        .unwrap_or_else(|| git_dir.clone());

    let rr_cache = if common_dir.join("rr-cache").is_dir() {
        common_dir.join("rr-cache")
    } else {
        git_dir.join("rr-cache")
    };
    let cache_count = if rr_cache.is_dir() {
        std::fs::read_dir(&rr_cache)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|e| e.path().is_dir())
                    .count()
            })
            .unwrap_or(0)
    } else {
        0
    };

    let mut active_files = Vec::new();
    for merge_rr in [git_dir.join("MERGE_RR"), rr_cache.join("MERGE_RR")] {
        if let Ok(bytes) = std::fs::read(&merge_rr) {
            let content = String::from_utf8_lossy(&bytes);
            for record in content.split('\0') {
                for line in record.lines() {
                    if let Some((_, path)) = line.split_once('\t') {
                        let clean = path.trim().to_string();
                        if !clean.is_empty() && !active_files.contains(&clean) {
                            active_files.push(clean);
                        }
                    }
                }
            }
        }
    }

    // As git: `rerere.enabled`, or, when it is unset, whether `rr-cache` exists.
    let enabled = config_bool(root, "rerere.enabled").unwrap_or_else(|| rr_cache.is_dir());

    RerereInfo {
        enabled,
        cache_count,
        active_files,
    }
}

pub fn rerere_set_enabled(root: &str, enabled: bool) -> AppResult<()> {
    git_exec(
        root,
        &[
            "config",
            "rerere.enabled",
            if enabled { "true" } else { "false" },
        ],
    )?;
    Ok(())
}

pub fn rerere_run(root: &str) -> AppResult<String> {
    git_exec(root, &["rerere"])
}

pub fn rerere_forget(root: &str, path: &str) -> AppResult<String> {
    git_exec(root, &["rerere", "forget", path])
}

// -----------------------------------------------------------------------------
// Git LFS (Large File Storage) & File Locking
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq, Default)]
pub struct LfsLock {
    pub id: String,
    pub path: String,
    pub owner: String,
    /// When the lock was taken, as the server says it (RFC 3339).
    #[serde(default)]
    pub locked_at: String,
    /// Whether the lock is the user's own: `None` when the server does not say (it does not
    /// answer `git lfs locks --verify`), and then only a forced unlock is sure to work.
    #[serde(default)]
    pub ours: Option<bool>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, PartialEq, Eq)]
pub struct LfsState {
    pub installed: bool,
    pub has_lfs_attributes: bool,
    pub tracked_patterns: Vec<String>,
    pub locks: Vec<LfsLock>,
    /// Whether git runs the LFS filter (`filter.lfs.process` is set, by `git lfs install`):
    /// without it LFS files are committed whole and checked out as pointers. `None` until read.
    #[serde(default)]
    pub filters_configured: Option<bool>,
    /// The LFS files of the checked-out commit (`git lfs ls-files`), and how many of them are
    /// only pointers in the working tree because their content was never downloaded.
    #[serde(default)]
    pub files: usize,
    #[serde(default)]
    pub files_not_downloaded: usize,
}

/// Checks once per process whether `git-lfs` is available: on `PATH`, or next to the git
/// CtrlGit runs ([`lfs_next_to_git`]), where Git for Windows keeps it.
pub fn is_lfs_installed() -> bool {
    static LFS_INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LFS_INSTALLED.get_or_init(|| {
        which::which("git-lfs").is_ok()
            || crate::git::exec::find_git().is_ok_and(|git| lfs_next_to_git(&git).is_some())
    })
}

/// `git-lfs` next to the executable `git`: in its folder or, for Git for Windows (`git.exe` in
/// `cmd`, `bin`, or the `bin` of its tools folder), in the installation's `ucrt64\bin` (from
/// Git for Windows 2.56), `mingw64\bin` (before) or `clangarm64\bin` (Arm). Those are not on `PATH`, and git finds `git lfs` there by itself, so a
/// look at `PATH` alone takes Git LFS for missing. Only looks at the disk.
pub fn lfs_next_to_git(git: &Path) -> Option<PathBuf> {
    let name = format!("git-lfs{}", std::env::consts::EXE_SUFFIX);
    let dir = git.parent()?;
    let installation_roots = [dir.parent(), dir.parent().and_then(Path::parent)];
    std::iter::once(dir.join(&name))
        .chain(installation_roots.into_iter().flatten().flat_map(|root| {
            ["ucrt64", "mingw64", "clangarm64"]
                .map(|tools| root.join(tools).join("bin").join(&name))
        }))
        .find(|candidate| candidate.is_file())
}

/// Reads LFS configuration from `.gitattributes` without spawning any subprocess or network call.
/// Safe to call from UI context menus.
pub fn get_lfs_local_state(root: &str) -> LfsState {
    let installed = is_lfs_installed();
    let gitattrs = std::path::Path::new(root).join(".gitattributes");
    let mut has_lfs_attributes = false;
    let mut tracked_patterns = Vec::new();
    if gitattrs.is_file()
        && let Ok(content) = std::fs::read_to_string(&gitattrs)
    {
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('#') || trimmed.is_empty() {
                continue;
            }
            if trimmed.contains("filter=lfs") {
                has_lfs_attributes = true;
                if let Some(pat) = trimmed.split_whitespace().next()
                    && !tracked_patterns.iter().any(|p| p == pat)
                {
                    tracked_patterns.push(pat.to_string());
                }
            }
        }
    }

    LfsState {
        installed,
        has_lfs_attributes,
        tracked_patterns,
        ..LfsState::default()
    }
}

/// The locks of `git lfs locks --json`, or of `--verify --json` (`{"ours": [..], "theirs": [..]}`),
/// which also says whose they are.
pub fn parse_lfs_locks_json(json: &str) -> Option<Vec<LfsLock>> {
    #[derive(serde::Deserialize)]
    struct Owner {
        #[serde(default)]
        name: String,
    }
    #[derive(serde::Deserialize)]
    struct Lock {
        id: String,
        path: String,
        #[serde(default)]
        owner: Option<Owner>,
        #[serde(default)]
        locked_at: String,
    }
    #[derive(serde::Deserialize)]
    struct Verified {
        #[serde(default)]
        ours: Vec<Lock>,
        #[serde(default)]
        theirs: Vec<Lock>,
    }
    let lock = |l: Lock, ours: Option<bool>| LfsLock {
        id: l.id,
        path: l.path,
        owner: l.owner.map(|o| o.name).unwrap_or_default(),
        locked_at: l.locked_at,
        ours,
    };
    let json = json.trim();
    let mut locks: Vec<LfsLock> = if json.starts_with('{') {
        let verified: Verified = serde_json::from_str(json).ok()?;
        let ours = verified.ours.into_iter().map(|l| lock(l, Some(true)));
        ours.chain(verified.theirs.into_iter().map(|l| lock(l, Some(false))))
            .collect()
    } else {
        let list: Vec<Lock> = serde_json::from_str(json).ok()?;
        list.into_iter().map(|l| lock(l, None)).collect()
    };
    locks.sort_by(|a, b| crate::types::natural_path_cmp(&a.path, &b.path));
    Some(locks)
}

/// The files locked on the LFS server, with whose they are when the server says it (`git lfs
/// locks --verify`; otherwise the plain list). A network request, never for the UI thread.
pub fn lfs_locks(root: &str) -> AppResult<Vec<LfsLock>> {
    let unreadable = |out: &str| {
        AppError::GitError(format!(
            "unexpected answer from git lfs locks: {}",
            out.trim()
        ))
    };
    match git_exec(root, &["lfs", "locks", "--verify", "--json"]) {
        Ok(out) => parse_lfs_locks_json(&out).ok_or_else(|| unreadable(&out)),
        Err(_) => {
            let out = git_exec(root, &["lfs", "locks", "--json"])?;
            parse_lfs_locks_json(&out).ok_or_else(|| unreadable(&out))
        }
    }
}

/// How many files `git lfs ls-files` lists, and how many of them are only pointers in the
/// working tree (`-` instead of `*`).
pub fn parse_lfs_ls_files(out: &str) -> (usize, usize) {
    let mut files = 0;
    let mut missing = 0;
    for line in out.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(_oid), Some(marker)) = (parts.next(), parts.next()) {
            files += 1;
            if marker == "-" {
                missing += 1;
            }
        }
    }
    (files, missing)
}

/// [`get_lfs_local_state`] with whether git runs the LFS filter, the files of the checked-out
/// commit and the server's locks, when the repository uses LFS.
pub fn get_lfs_state(root: &str) -> LfsState {
    let mut state = get_lfs_local_state(root);
    if !state.installed {
        return state;
    }
    state.filters_configured = Some(
        git_exec(root, &["config", "--get", "filter.lfs.process"])
            .is_ok_and(|out| !out.trim().is_empty()),
    );
    if state.has_lfs_attributes {
        if let Ok(out) = git_exec(root, &["lfs", "ls-files"]) {
            (state.files, state.files_not_downloaded) = parse_lfs_ls_files(&out);
        }
        if let Ok(locks) = lfs_locks(root) {
            state.locks = locks;
        }
    }
    state
}

pub fn lfs_track(root: &str, pattern: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "track", pattern])
}

pub fn lfs_untrack(root: &str, pattern: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "untrack", pattern])
}

pub fn lfs_lock(root: &str, path: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "lock", path])
}

/// Unlocks a file on the LFS server; `force` takes away someone else's lock.
pub fn lfs_unlock(root: &str, path: &str, force: bool) -> AppResult<String> {
    let mut args = vec!["lfs", "unlock"];
    if force {
        args.push("--force");
    }
    args.push(path);
    git_exec(root, &args)
}

pub fn lfs_install(root: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "install", "--local"])
}

/// Deletes the local LFS objects nothing needs any more, keeping those of the checked-out
/// commit, of unpushed commits, and of the commits of the last `keep_days` days on every branch
/// (`lfs.fetchrecentrefsdays` and `lfs.fetchrecentcommitsdays`, which the prune also reads).
pub fn lfs_prune(root: &str, keep_days: u32) -> AppResult<String> {
    let days = keep_days.to_string();
    git_exec(
        root,
        &[
            "-c",
            &format!("lfs.fetchrecentrefsdays={days}"),
            "-c",
            &format!("lfs.fetchrecentcommitsdays={days}"),
            "-c",
            "lfs.pruneoffsetdays=0",
            "lfs",
            "prune",
        ],
    )
}

pub fn lfs_pull(root: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "pull"])
}

pub fn lfs_fetch_all(root: &str) -> AppResult<String> {
    git_exec(root, &["lfs", "fetch", "--all"])
}

#[cfg(test)]
mod rerere_and_lfs_tests {
    use super::*;

    #[test]
    fn lfs_locks_say_whose_they_are_when_the_server_verifies_them() {
        let verified = r#"{"ours":[{"id":"7","path":"b.bin","owner":{"name":"Me"},"locked_at":"2026-11-04T08:44:55Z"}],
            "theirs":[{"id":"1","path":"art/hero.psd","owner":{"name":"Alice"},"locked_at":"2026-11-01T10:00:00Z"}]}"#;
        let locks = parse_lfs_locks_json(verified).unwrap();
        assert_eq!(locks.len(), 2);
        assert_eq!(
            (
                locks[0].path.as_str(),
                locks[0].owner.as_str(),
                locks[0].ours
            ),
            ("art/hero.psd", "Alice", Some(false))
        );
        assert_eq!(
            (locks[1].path.as_str(), locks[1].id.as_str(), locks[1].ours),
            ("b.bin", "7", Some(true))
        );
        assert_eq!(locks[1].locked_at, "2026-11-04T08:44:55Z");

        let plain = r#"[{"id":"1","path":"a b.psd","owner":{"name":"Alice"},"locked_at":"2026-11-01T10:00:00Z"}]"#;
        let locks = parse_lfs_locks_json(plain).unwrap();
        assert_eq!((locks[0].path.as_str(), locks[0].ours), ("a b.psd", None));
        assert_eq!(parse_lfs_locks_json("[]"), Some(Vec::new()));
        assert_eq!(parse_lfs_locks_json("not json"), None);
    }

    #[test]
    fn lfs_files_not_downloaded_are_counted() {
        let out = "d64f725be7 * big.bin\n6a1b2c3d4e - art/hero.psd\n0f0f0f0f0f - a b.bin\n";
        assert_eq!(parse_lfs_ls_files(out), (3, 2));
        assert_eq!(parse_lfs_ls_files(""), (0, 0));
    }

    #[test]
    fn test_rerere_and_lfs_queries() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_rerere_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.to_str().unwrap();

        let _ = git_exec(root, &["init"]);
        let info = get_rerere_info(root);
        assert_eq!(info.cache_count, 0);

        let lfs = get_lfs_state(root);
        assert!(!lfs.has_lfs_attributes);

        // Test LFS tracking writes to .gitattributes
        if is_lfs_installed() {
            let _ = lfs_track(root, "*.psd");
            let lfs_after = get_lfs_state(root);
            assert!(lfs_after.has_lfs_attributes);
            assert!(lfs_after.tracked_patterns.contains(&"*.psd".to_string()));
            let _ = lfs_untrack(root, "*.psd");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
