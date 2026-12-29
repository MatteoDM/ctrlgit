//! A pull in a repository with a nested one that runs commands of its own ([`crate::trust_nested`]),
//! or with a submodule checked out ([`crate::over_repositories`]), as the steps `git pull` takes itself (`builtin/pull.c`): its fetch, then the merge or the
//! rebase of `FETCH_HEAD`. In between CtrlGit looks whether the commit fetched has it as a
//! submodule, git may enter it before the pull ends (an autostash put back ends with a `git
//! status`), and whether it has a file where a repository is, which git deletes: `git pull` leaves
//! no moment to look. So too where a merge git refuses would cost files here
//! (`ops::refused_merge`), and in a sparse checkout, where git writes over untracked files
//! (`ops::sparse_untracked`). Every other pull is `git pull`.
//!
//! Same result as `git pull`, reflog included: `tests/pull_steps_as_git.rs` compares the two, for
//! each mode, setting and shape of history.

use super::remote::{AutostashConfig, pull_autostashes};
use super::*;

/// How the commit fetched is integrated.
struct Plan {
    /// `--ff`, `--no-ff` or `--ff-only`, when something says.
    fast_forward: Option<&'static str>,
    /// `--rebase-merges` or `--interactive`, empty for a plain rebase; `None` for a merge.
    rebase: Option<&'static [&'static str]>,
}

/// The pull to run.
pub(super) struct Pull<'a> {
    pub(super) mode: PullMode,
    pub(super) options: PullOptions,
    /// What [`pull_args`] and the caller give `git pull`.
    pub(super) args: &'a [&'a str],
    /// The remote and the branch in full, when they are named.
    pub(super) from: Option<(&'a str, &'a str)>,
    /// The submodules are updated after it (`submodule.recurse`).
    pub(super) updates: bool,
    /// What its fetch prunes, before the command ([`Pruning`]).
    pub(super) settings: &'a [String],
}

/// Runs `pull`; `rebased` says whether it was one that rebases.
pub(super) fn pull_in_steps(root: &str, pull: Pull<'_>, rebased: &mut bool) -> AppResult<String> {
    let args = pull.args;
    let autostash = pull_autostashes(root, pull.mode, pull.options);
    let mut fetched = false;
    if let Some(done) = in_steps(root, &pull, autostash, rebased, &mut fetched) {
        return done;
    }
    if !fetched
        && super::sparse::is_sparse(root)
        && commit_checked_out(root, "Nothing was pulled")?.is_none()
    {
        // The first pull, on a branch with no commit: fetched apart, so as to look at what it brings. One
        // that fails, fails again in the pull, which says so.
        let mut fetch: Vec<&str> = pull.settings.iter().map(String::as_str).collect();
        fetch.push("fetch");
        fetch.extend(
            pull.from
                .iter()
                .flat_map(|(remote, branch)| [*remote, *branch]),
        );
        fetched = git_exec(root, &fetch).is_ok();
    }
    // What it merges, several branches at once: another way git ends by itself.
    if fetched && let Some(dirs) = crate::git::gitdir::resolve_git_dirs(Path::new(root)) {
        let fetched = all_to_merge(&dirs.git_dir.join("FETCH_HEAD"));
        crate::over_repositories::before_merging(Path::new(root), &fetched)?;
        super::sparse_untracked::before_merging(root, &fetched)?;
    }
    // One git ends before it merges, or does its own way: without an autostash, which is what
    // may enter a submodule that runs commands of its own at its end, whatever git's settings say.
    let mut plain: Vec<&str> = args.to_vec();
    if crate::trust_nested::has_nested(Path::new(root)) {
        plain.retain(|arg| *arg != "--autostash");
        plain.insert(1, "--no-autostash");
    }
    if pull.updates {
        // Updated after it, once looked at.
        plain.splice(0..0, ["-c", "submodule.recurse=false"]);
    }
    plain.splice(0..0, pull.settings.iter().map(String::as_str));
    let reflog = args.join(" ");
    git_exec_env(root, &plain, &[("GIT_REFLOG_ACTION", &reflog)])
}

/// The steps; `None` when the pull is one git ends before it merges anything (an operation in
/// progress, no commit yet, nothing to merge), or one that is not a plain pull of one branch.
fn in_steps(
    root: &str,
    pull: &Pull<'_>,
    autostash: bool,
    rebased: &mut bool,
    has_fetched: &mut bool,
) -> Option<AppResult<String>> {
    let Pull {
        mode,
        options,
        args,
        from,
        updates,
        settings,
    } = *pull;
    let top = Path::new(root);
    let git_dir = crate::git::gitdir::resolve_git_dirs(top)?.git_dir;
    if crate::git::gitdir::detect_operation(top).is_some()
        || !super::get_unresolved_conflict_paths(root).ok()?.is_empty()
    {
        return None;
    }
    let head = head_of(root)?;
    let branch = current_branch_name(root);
    let plan = plan(root, mode, branch.as_deref())?;
    *rebased = plan.rebase.is_some();
    let changes = ["diff-index", "--quiet", "--ignore-submodules", "HEAD", "--"];
    if plan.rebase.is_some() && !autostash && git_exec(root, &changes).is_err() {
        // Refused before anything is fetched: a rebase wants no changes, or an autostash.
        return None;
    }
    // Where the branch left the upstream, also when that was rewritten since: from the reflog
    // of the remote branch, before the fetch moves it.
    let fork_point = plan.rebase.is_some().then(|| {
        let branch = format!("refs/heads/{}", branch.as_deref()?);
        let upstream = match from {
            Some((remote, from)) => format!(
                "refs/remotes/{remote}/{}",
                from.strip_prefix("refs/heads/")?
            ),
            None => git_exec(root, &["rev-parse", "--symbolic-full-name", "@{upstream}"])
                .ok()?
                .trim()
                .to_string(),
        };
        git_exec(root, &["merge-base", "--fork-point", &upstream, &branch])
            .ok()
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty())
    });
    let mut fetch = vec!["fetch", "--update-head-ok"];
    if options.prune {
        fetch.push("--prune");
    }
    if let Some((remote, branch)) = from {
        fetch.extend([remote, branch]);
    }
    fetch.splice(0..0, settings.iter().map(String::as_str));
    // The remote branch's reflog has the pull, as git writes it.
    let reflog = args.join(" ");
    let action = [("GIT_REFLOG_ACTION", reflog.as_str())];
    let said = match git_exec_env(root, &fetch, &action) {
        Ok(said) => said,
        Err(error) => return Some(Err(error)),
    };
    *has_fetched = true;
    let fetched = to_merge(&git_dir.join("FETCH_HEAD"))?;
    if head_of(root)? != head {
        // The fetch moved the branch checked out itself.
        return None;
    }
    if let Err(refusal) = crate::trust_nested::before_commits(
        top,
        &[&fetched],
        "Fetched, and nothing was pulled into the branch",
    ) {
        return Some(Err(refusal));
    }
    let is_ancestor = |a: &str, b: &str| super::is_in_history_of(root, a, b);
    let can_fast_forward = is_ancestor(&head, &fetched);
    let mut fast_forward = plan.fast_forward;
    let mut rebase = plan.rebase;
    if fast_forward == Some("--ff-only") {
        if !can_fast_forward && !is_ancestor(&fetched, &head) {
            return None;
        }
        rebase = None;
        *rebased = false;
    } else if rebase.is_some() && can_fast_forward {
        fast_forward = Some("--ff-only");
        rebase = None;
    }
    let stash = if autostash {
        "--autostash"
    } else {
        "--no-autostash"
    };
    let onto;
    let command = match rebase {
        None => {
            if fast_forward != Some("--ff-only")
                && let Err(refusal) = super::refused_merge::before_merging(
                    root,
                    &fetched,
                    Some(autostash),
                    fast_forward,
                )
            {
                return Some(Err(not_integrated(refusal)));
            }
            let mut command = vec!["merge"];
            command.extend(fast_forward);
            command.extend([stash, "FETCH_HEAD"]);
            command
        }
        Some(how) => {
            onto = upstream_of(root, &head, &fetched, fork_point.flatten());
            if updates && changes_submodules(root, &onto, &head) {
                return Some(Err(AppError::Refused(
                    "Fetched, and nothing was pulled into the branch: commits not pushed yet \
                     record submodule commits, and git does not rebase them with \
                     submodule.recurse on. Pull with a merge instead."
                        .to_string(),
                )));
            }
            let mut command = vec!["rebase"];
            command.extend(how);
            command.extend([stash, "--onto", &fetched, &onto]);
            command
        }
    };
    Some(
        git_exec_env(root, &command, &action)
            .map_err(not_integrated)
            .map(|integrated| said + &integrated),
    )
}

/// Refused before it merges or rebases: the fetch is done.
fn not_integrated(error: AppError) -> AppError {
    match error {
        AppError::Refused(why) => AppError::Refused(format!(
            "Fetched, and nothing was pulled into the branch: {why}"
        )),
        error => error,
    }
}

/// Whether a commit `head` has and `upstream` does not adds a submodule or moves it to another
/// commit, which git does not rebase when it updates them after (`submodule_touches_in_range`: one
/// that only takes a submodule away it does).
fn changes_submodules(root: &str, upstream: &str, head: &str) -> bool {
    let range = format!("{upstream}..{head}");
    let args = [
        "log",
        "--format=",
        "--raw",
        "--no-abbrev",
        "--no-renames",
        "-z",
    ];
    let args = [&args[..], &["--ignore-submodules=none", &range, "--"]].concat();
    git_exec(root, &args).is_ok_and(|changes| {
        changes
            .split('\0')
            .filter_map(|change| change.trim_start().strip_prefix(':'))
            .any(|change| change.split(' ').nth(1) == Some("160000"))
    })
}

/// What `git pull` would do, from `mode` and git's settings; `None` for one git refuses.
fn plan(root: &str, mode: PullMode, branch: Option<&str>) -> Option<Plan> {
    let config = AutostashConfig::read(root, None);
    let boolean = |value: &str| match value.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => Some(true),
        "false" | "no" | "off" | "0" | "" => Some(false),
        _ => None,
    };
    // A rebase or a merge asked for on the command line wins over `pull.ff = only`.
    let asked = matches!(mode, PullMode::Merge | PullMode::Rebase);
    let fast_forward = match (mode, config.text("pull.ff")) {
        (PullMode::FastForwardOnly, _) => Some("--ff-only"),
        (_, None) => None,
        (_, Some(value)) => Some(match (boolean(&value), value.as_str()) {
            (Some(true), _) => "--ff",
            (Some(false), _) => "--no-ff",
            (None, "only") if asked => "--ff",
            (None, "only") => "--ff-only",
            _ => return None,
        }),
    };
    let set = branch
        .and_then(|branch| config.text(&format!("branch.{branch}.rebase")))
        .or_else(|| config.text("pull.rebase"));
    let how: Option<&'static [&'static str]> = match set.as_deref() {
        None => None,
        Some("merges" | "m") => Some(&["--rebase-merges"]),
        Some("interactive" | "i") => Some(&["--interactive"]),
        Some(value) => match boolean(value) {
            Some(true) => Some(&[]),
            Some(false) => None,
            None => return None,
        },
    };
    let rebase: Option<&'static [&'static str]> = match mode {
        PullMode::Merge => None,
        // Left out once it is known to fast-forward, as git does.
        PullMode::FastForwardOnly | PullMode::GitConfig => how,
        // `--rebase`, or `--rebase=merges` when the settings say so (`pull_args`).
        PullMode::Rebase => match set.as_deref() {
            Some("merges" | "m") => Some(&["--rebase-merges"]),
            _ => Some(&[]),
        },
    };
    Some(Plan {
        fast_forward,
        rebase,
    })
}

/// The one commit `FETCH_HEAD` says to merge; `None` for none, or several.
fn to_merge(fetch_head: &Path) -> Option<String> {
    let mut commits = all_to_merge(fetch_head).into_iter();
    let commit = commits.next()?;
    commits.next().is_none().then_some(commit)
}

/// The commits `FETCH_HEAD` says to merge.
fn all_to_merge(fetch_head: &Path) -> Vec<String> {
    let text = crate::git::gitdir::regular_bytes(fetch_head).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let for_merge = |line: &str| {
        let mut fields = line.split('\t');
        let id = fields.next()?;
        (fields.next()? != "not-for-merge" && crate::git::inproc_cache::is_object_id(id))
            .then(|| id.to_string())
    };
    text.lines().filter_map(for_merge).collect()
}

/// What a pull that rebases gives `git rebase` as the upstream (`get_rebase_newbase_and_upstream`):
/// the point the branch forked from, unless the commit fetched and `HEAD` have it in common
/// anyway, else that commit.
fn upstream_of(root: &str, head: &str, fetched: &str, fork_point: Option<String>) -> String {
    let Some(fork_point) = fork_point else {
        return fetched.to_string();
    };
    let common = git_exec(
        root,
        &["merge-base", "--octopus", head, fetched, &fork_point],
    );
    if common.is_ok_and(|common| common.trim() == fork_point) {
        fetched.to_string()
    } else {
        fork_point
    }
}
