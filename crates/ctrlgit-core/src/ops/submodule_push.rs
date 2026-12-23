//! Before a push: the submodule commits that the pushed commits record and that no remote of
//! the submodule has. Whoever clones or pulls the parent then can't check the submodule out
//! ("fatal: remote error: upload-pack: not our ref"), so CtrlGit asks first — what
//! `git push --recurse-submodules=check` refuses, decided as git decides it (commit by commit,
//! see [`unpushed_submodules`]) — unless the user's
//! git configuration already says what a push does with submodules
//! (`push.recurseSubmodules`, `submodule.recurse`): then git decides.
//!
//! Only read when a push is asked, never per frame. The reads run in process
//! ([`crate::git::inproc_push`]: the folders the pushed commits change, so nothing more than that
//! in a repository that never had a submodule) and fall back to the `git` commands below, which
//! give the same answer.

use super::*;
use crate::git::inproc_push::{Gitlink, MAX_WALKED, PushedGitlinks, SubmoduleCommits};
use std::collections::{BTreeMap, BTreeSet};

/// The submodules whose commits a push of `branch` (`None`: the current branch) to `remote`
/// (`None`: where `git push` sends it) would record but which are on none of the submodule's
/// remote-tracking branches, as `git push --recurse-submodules=check` finds them: the gitlinks
/// that change in the commits `refs/remotes/<remote>/*` lacks, each checked in its submodule
/// against all its remote-tracking branches, read locally (a fetch updates them). A commit the
/// submodule doesn't have, or that only its reflog reaches, and a submodule with no
/// remote-tracking branch at all, pass, as in git; but commit by commit, where git passes a whole
/// submodule when one of its commits is missing or only in its reflog: the others are still
/// named. Every gitlink those commits change counts, whatever the pushed tip still has: a
/// submodule added and removed again within them, one moved since, a repository added without a
/// `.gitmodules`; each is checked in the folder it has now ([`folder_of`]). Empty when the user
/// configured `push.recurseSubmodules` or `submodule.recurse` (git decides), on a detached HEAD or
/// a branch without commits, or when git couldn't choose a remote (the push then says why).
///
/// A submodule that can't be read (its `.git` leads to a clone that is gone) is passed, as git's
/// check passes it, and listed with why ([`UnpushedSubmodule::unchecked`], no commits): it never
/// makes the whole check fail (code review 2026-11-26, A2). The question names it only beside
/// another submodule's missing commits.
///
/// Each submodule found is checked the same way in turn (the commits its branch would push to
/// its remote, against its own submodules), down to the last level, unless that submodule's own
/// configuration sets `push.recurseSubmodules` or `submodule.recurse`: then the `git push` that
/// [`push_submodules`] runs there decides, as at the first level. That is where git's `on-demand`
/// stops too (it pushes each submodule with `--recurse-submodules=only-is-on-demand`, which
/// follows the submodule's own setting); where nothing is set, git pushes the submodule without
/// looking below it and CtrlGit looks, so that no submodule commit is published while a commit it
/// records is on none of its remotes. Those levels come first in the list, under their path from
/// `root` (`lib/inner` before `lib`), in the order [`push_submodules`] pushes them. Only read
/// below a submodule that has commits to push, so nothing more is read otherwise.
pub fn unpushed_submodules(
    root: &str,
    branch: Option<&str>,
    remote: Option<&str>,
) -> AppResult<Vec<UnpushedSubmodule>> {
    crate::git::inproc::config_checked_once(|| {
        let branch = match branch {
            Some(branch) => branch.to_string(),
            None => match current_branch_name(root) {
                Some(branch) => branch,
                None => return Ok(Vec::new()),
            },
        };
        if !super::branch::reference_exists(root, &format!("refs/heads/{branch}")) {
            return Ok(Vec::new());
        }
        if push_recursion_configured(root) {
            return Ok(Vec::new());
        }
        let remote = match remote {
            Some(remote) => remote.to_string(),
            None => match remote_of(root, &branch) {
                Some(remote) => remote,
                None => return Ok(Vec::new()),
            },
        };
        let mut out = Vec::new();
        unpushed_here_and_below(root, "", &branch, &remote, 0, &mut out)?;
        Ok(out)
    })
}

/// How many levels of submodules [`unpushed_here_and_below`] and [`push_submodules`] go down:
/// far beyond any real tree of submodules, a bound against a folder that leads back up.
const DEEPEST_LEVEL: usize = 16;

/// [`unpushed_at`] of `repo`, which is `depth` levels down at `prefix` (`""`, or its path from
/// the repository checked and a `/`), each submodule found preceded by what its own branch would
/// push without ([`looks_below`]). A submodule with no branch or remote to push is not looked
/// into: *Push Submodules First* refuses it anyway. A submodule below that can't be read is
/// listed with why ([`UnpushedSubmodule::unchecked`]) and passed, as at the first level and as
/// git's check passes it (code review 2026-11-26, merge of wave 1, phase 3's remainder); a level
/// below whose check fails otherwise is left out, never the submodule found above it
/// ([`push_submodules`] reads it again and stops there).
fn unpushed_here_and_below(
    repo: &str,
    prefix: &str,
    branch: &str,
    remote: &str,
    depth: usize,
    out: &mut Vec<UnpushedSubmodule>,
) -> AppResult<()> {
    for found in unpushed_at(repo, branch, remote)? {
        let sub = Path::new(repo).join(&found.path);
        if let (Some(branch), Some(remote)) = (&found.branch, &found.remote)
            && depth < DEEPEST_LEVEL
            && looks_below(&sub.to_string_lossy())
        {
            let below = format!("{prefix}{}/", found.path);
            let mut found_below = Vec::new();
            match unpushed_here_and_below(
                &sub.to_string_lossy(),
                &below,
                branch,
                remote,
                depth + 1,
                &mut found_below,
            ) {
                Ok(()) => out.append(&mut found_below),
                Err(error) => {
                    log::warn!("checking the submodules of '{below}' before a push failed: {error}")
                }
            }
        }
        out.push(UnpushedSubmodule {
            path: format!("{prefix}{}", found.path),
            ..found
        });
    }
    Ok(())
}

/// Whether CtrlGit checks the submodules of the submodule at `sub` before pushing it: its
/// configuration sets neither `push.recurseSubmodules` nor `submodule.recurse` (with one set, the `git push` run there decides, as under git's own
/// `on-demand`: `on-demand` and `only` push them first, `check` refuses, `no` pushes without
/// looking; `only` is read as `on-demand`, [`crate::git::exec::only_as_on_demand`]).
fn looks_below(sub: &str) -> bool {
    !push_recursion_configured(sub)
}

/// The submodules of `repo` (one level) whose commits a push of its `branch` to `remote` would
/// record but no remote of theirs has; paths relative to `repo`.
fn unpushed_at(root: &str, branch: &str, remote: &str) -> AppResult<Vec<UnpushedSubmodule>> {
    let tip = format!("refs/heads/{branch}");
    let pushed = match pushed_gitlinks(root, &tip, remote) {
        Ok(pushed) => pushed,
        // Nothing to check where no submodule ever was: a history that can't be read is the
        // push's to say.
        Err(error) if !may_have_submodules(root, &tip) => {
            log::warn!("the pushed commits could not be read before a push: {error}");
            return Ok(Vec::new());
        }
        Err(error) => return Err(error),
    };
    if pushed.changed.is_empty() {
        return Ok(Vec::new());
    }
    // As git: the name in the commits, the folder here.
    let here = declared_here(root);
    // One submodule recorded at two paths (moved within the pushed commits) is one check.
    let mut folders: BTreeMap<String, (BTreeSet<String>, Option<String>)> = BTreeMap::new();
    for (gitlink, commits) in pushed.changed {
        // Not checked out: nothing to push from here, as git's check.
        let Some(folder) = folder_of(root, &gitlink, &here) else {
            continue;
        };
        let (recorded, at_tip) = folders.entry(folder).or_default();
        recorded.extend(commits);
        if let Some(tip) = pushed.at_tip.get(&gitlink.path) {
            *at_tip = Some(tip.clone());
        }
    }
    let mut out = Vec::new();
    for (path, (commits, at_tip)) in folders {
        let folder = Path::new(root).join(&path);
        let sub = folder.to_string_lossy().into_owned();
        let commits: Vec<String> = commits.into_iter().collect();
        let found = match submodule_commits(&sub, &commits) {
            Ok(found) => found,
            // Only a repository that can't be opened is passed: any other failure (a broken
            // ref) fails the check, which then asks, never pushing as if it had passed.
            Err(error) if opens(&folder) => return Err(error),
            Err(error) => {
                let why = git_message(&error).trim().to_string();
                log::warn!("submodule '{path}' could not be checked before a push: {why}");
                out.push(UnpushedSubmodule {
                    path,
                    commits: Vec::new(),
                    branch: None,
                    remote: None,
                    unchecked: Some(why),
                });
                continue;
            }
        };
        if found.unpushed.is_empty() {
            continue;
        }
        let mut commits: Vec<String> = found.unpushed.iter().cloned().collect();
        if let Some(at_tip) = at_tip
            && let Some(at) = commits.iter().position(|commit| *commit == at_tip)
        {
            let tip = commits.remove(at);
            commits.insert(0, tip);
        }
        let branch = branch_to_push(&sub, &found);
        let remote = branch.as_deref().and_then(|branch| remote_of(&sub, branch));
        out.push(UnpushedSubmodule {
            path,
            commits,
            branch,
            remote,
            unchecked: None,
        });
    }
    Ok(out)
}

/// The paths of the submodules by name, as git finds them in the working tree: in its
/// `.gitmodules`; where that file is missing (deleted, or left out of a sparse checkout), the
/// index's, else HEAD's.
pub(super) fn declared_here(root: &str) -> std::collections::HashMap<String, String> {
    let here = if Path::new(root).join(".gitmodules").is_file() {
        crate::git::parse::declared_names_and_paths(root)
    } else {
        let staged = crate::git::parse::declared_names_and_paths_at(root, "");
        if staged.is_empty() {
            crate::git::parse::declared_names_and_paths_at(root, "HEAD")
        } else {
            staged
        }
    };
    here.into_iter().collect()
}

/// The folder of `root` where the submodule of `gitlink` is checked out now, if it is: the one
/// `here`, the working tree's `.gitmodules` (path by name), gives its name; else, on a branch not
/// checked out or for a submodule removed since with its folder left there, the path the
/// pushed commits record it at; else the folder of its name, where git looks then.
fn folder_of(
    root: &str,
    gitlink: &Gitlink,
    here: &std::collections::HashMap<String, String>,
) -> Option<String> {
    let name = gitlink.name.as_ref();
    let declared = name.and_then(|name| here.get(name));
    let candidates = match declared {
        Some(folder) => vec![folder],
        None => std::iter::once(&gitlink.path).chain(name).collect(),
    };
    candidates
        .into_iter()
        .find(|folder| {
            crate::git::parse::is_path_inside(folder)
                && Path::new(root).join(folder).join(".git").exists()
        })
        .cloned()
}

/// Whether the repository at `root` shows a trace of submodules: a `.gitmodules` in the working
/// tree or in the commit of `tip`, or clones of some in its Git directory.
pub(super) fn may_have_submodules(root: &str, tip: &str) -> bool {
    Path::new(root).join(".gitmodules").is_file()
        || crate::git::gitdir::resolve_git_dirs(Path::new(root)).is_some_and(|dirs| {
            dirs.git_dir.join("modules").is_dir() || dirs.common_dir.join("modules").is_dir()
        })
        || !crate::git::parse::declared_names_and_paths_at(root, tip).is_empty()
}

/// Whether the submodule's `.git` at `folder` leads to a Git directory (`HEAD`, `objects`,
/// `refs`): one that doesn't (its clone gone) can't be read, as git finds.
fn opens(folder: &Path) -> bool {
    crate::git::gitdir::resolve_git_dirs(folder).is_some_and(|dirs| {
        dirs.git_dir.join("HEAD").is_file()
            && dirs.common_dir.join("objects").is_dir()
            && dirs.common_dir.join("refs").is_dir()
    })
}

/// Pushes the branch of each of `submodules` that holds its missing commits
/// ([`UnpushedSubmodule::branch`]), as *Push* would there: the checked-out branch with CtrlGit's
/// Push; another branch to its upstream when that is on the remote it pushes to, else under its
/// own name, which becomes its upstream only when it has none (an upstream elsewhere, as in a
/// fork's triangular setup, is kept). Nothing is pushed when one of them has no such branch: the
/// message says which commit is on no branch and what to do. A push that fails stops there (the
/// submodules before it stay pushed), with an error [`is_submodule_push_failure`] recognises,
/// so it is never taken for the parent's.
///
/// Before each push, the submodules of that submodule are checked as [`unpushed_submodules`]
/// checks them (where its configuration leaves it to CtrlGit, [`looks_below`]), and pushed first
/// when their commits are missing, down to the last level: no submodule commit is published while
/// a commit it records is on none of its remotes. [`unpushed_submodules`] lists those levels
/// already (deepest first), so this finds nothing more unless something changed since; one below
/// that can't be read is passed, as at the first level, and a level below whose check fails
/// otherwise stops the push there. An error after some submodules were pushed names them.
pub fn push_submodules(root: &str, submodules: &[UnpushedSubmodule]) -> AppResult<String> {
    let mut pushed = Vec::new();
    let said = |pushed: &[(String, String)]| {
        pushed
            .iter()
            .map(|(_, said)| said.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match push_each(root, submodules, 0, &mut pushed) {
        Ok(()) => Ok(format!("Pushed submodule {}", said(&pushed))),
        Err(AppError::Refused(message)) if !pushed.is_empty() => Err(AppError::Refused(format!(
            "{message} Already pushed: submodule {}.",
            said(&pushed)
        ))),
        Err(error) => Err(error),
    }
}

/// [`push_submodules`] of `submodules`, `depth` levels below the first, adding to `pushed` each
/// path pushed and how it is said; one already pushed (the same branch) is not pushed again.
fn push_each(
    root: &str,
    submodules: &[UnpushedSubmodule],
    depth: usize,
    pushed: &mut Vec<(String, String)>,
) -> AppResult<()> {
    // One that could not be checked is not pushed, as git's `on-demand` can't push it either.
    let submodules: Vec<&UnpushedSubmodule> = submodules
        .iter()
        .filter(|s| s.unchecked.is_none())
        .collect();
    if let Some(stuck) = submodules.iter().find(|s| s.branch.is_none()) {
        let commit = stuck.commits.first().map(|c| short(c)).unwrap_or_default();
        return Err(AppError::Refused(format!(
            "Commit {commit} of submodule '{}' is on no branch there, or on several: create or \
             choose the branch to push in the submodule, push it, then push here.",
            stuck.path
        )));
    }
    for submodule in submodules {
        // Pushed already, this branch of it (a push that moved no remote-tracking branch, found
        // again below the next one).
        if pushed.iter().any(|(path, said)| {
            *path == submodule.path
                && *said
                    == format!(
                        "'{}' ({})",
                        submodule.path,
                        submodule.branch.as_deref().unwrap_or_default()
                    )
        }) {
            continue;
        }
        let sub = Path::new(root)
            .join(&submodule.path)
            .to_string_lossy()
            .into_owned();
        let branch = submodule.branch.as_deref().unwrap_or_default();
        let failed = |error: AppError| {
            let error = error.to_string();
            let hint = if error.contains("[rejected]") {
                " Its remote has commits that branch lacks: open the submodule and pull there first."
            } else {
                ""
            };
            AppError::Refused(format!(
                "{SUBMODULE_PUSH_FAILED} ('{branch}' of '{}'), so this repository was not pushed: {}{hint}",
                submodule.path,
                error.trim_start_matches("Git error: ").trim_end()
            ))
        };
        // Its own submodules first: the commits this branch records that no remote of theirs has.
        let remote_here = submodule.remote.clone().or_else(|| remote_of(&sub, branch));
        if let Some(remote) = remote_here
            && depth < DEEPEST_LEVEL
            && looks_below(&sub)
        {
            let mut below = Vec::new();
            crate::git::inproc::config_checked_once(|| {
                let prefix = format!("{}/", submodule.path);
                // One below that can't be read is passed, as at the first level ([`push_each`]
                // leaves it out); a check that fails otherwise stops the push.
                unpushed_here_and_below(&sub, &prefix, branch, &remote, depth + 1, &mut below)
            })
            .map_err(|error| {
                AppError::Refused(format!(
                    "{SUBMODULE_PUSH_FAILED} ('{branch}' of '{}'): its own submodules could not \
                     be checked, so neither it nor this repository was pushed: {}",
                    submodule.path,
                    error
                        .to_string()
                        .trim_start_matches("Git error: ")
                        .trim_end()
                ))
            })?;
            if !below.is_empty() {
                push_each(root, &below, depth + 1, pushed)?;
            }
        }
        // Pushed as git's `on-demand` pushes a submodule: its own setting decides below it, and
        // `only` there is read as `on-demand`, so that the submodule itself is pushed too.
        let only =
            !looks_below(&sub) && push_recurse_submodules_value(&sub).as_deref() == Some("only");
        let as_git_does = |push: &dyn Fn() -> AppResult<()>| {
            if only {
                crate::git::exec::only_as_on_demand(push)
            } else {
                push()
            }
        };
        if current_branch_name(&sub).as_deref() == Some(branch) {
            as_git_does(&|| push(&sub, None)).map_err(failed)?;
        } else {
            let remote = match &submodule.remote {
                Some(remote) => remote.clone(),
                None => push_remote(&sub, Some(branch)).map_err(failed)?,
            };
            let config = |key: String| {
                git_exec(&sub, &["config", "--get", &key])
                    .ok()
                    .map(|value| value.trim().to_string())
            };
            let upstream_remote = config(format!("branch.{branch}.remote"));
            let merge = config(format!("branch.{branch}.merge"));
            let target = merge
                .as_deref()
                .filter(|_| upstream_remote.as_deref() == Some(remote.as_str()))
                .map(|merge| merge.strip_prefix("refs/heads/").unwrap_or(merge))
                .unwrap_or(branch)
                .to_string();
            let set_upstream = upstream_remote.is_none() || merge.is_none();
            as_git_does(&|| {
                push_branch_to(&sub, branch, &remote, &target, set_upstream, None).map(|_| ())
            })
            .map_err(failed)?;
        }
        pushed.push((
            submodule.path.clone(),
            format!("'{}' ({branch})", submodule.path),
        ));
    }
    Ok(())
}

/// The start of the error a failed push of a submodule ends with ([`push_submodules`]).
pub const SUBMODULE_PUSH_FAILED: &str = "Pushing a submodule failed";

/// Whether `error` is a submodule's push failing in [`push_submodules`]: its rejection is not
/// the parent's, whose *Pull* or *Force Push* would act on the wrong repository.
pub fn is_submodule_push_failure(error: &str) -> bool {
    error.contains(SUBMODULE_PUSH_FAILED)
}

fn short(commit: &str) -> &str {
    &commit[..commit.len().min(7)]
}

/// The local branch of the submodule at `sub` to push for `found`: the checked-out one when it
/// holds every missing commit, else the only branch that does.
fn branch_to_push(sub: &str, found: &SubmoduleCommits) -> Option<String> {
    let holding = |branch: &str| {
        found.unpushed.iter().all(|commit| {
            found
                .branches
                .get(commit)
                .is_some_and(|branches| branches.iter().any(|b| b == branch))
        })
    };
    if let Some(current) = crate::git::gitdir::read_head_branch(Path::new(sub))
        && holding(&current)
    {
        return Some(current);
    }
    let first = found.unpushed.iter().next()?;
    let candidates: Vec<&String> = found
        .branches
        .get(first)?
        .iter()
        .filter(|branch| holding(branch))
        .collect();
    match candidates[..] {
        [only] => Some(only.clone()),
        _ => None,
    }
}

/// [`push_remote`], read in process when it can; `None` when git would choose none.
fn remote_of(root: &str, branch: &str) -> Option<String> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc_push::push_remote(root, branch) {
            // None, or a name git would read as an option: what `push_remote` refuses, saying
            // why, which nobody reads here.
            Ok(remote) => {
                return remote
                    .filter(|remote| !remote.starts_with('-') && !branch.starts_with('-'));
            }
            Err(e) => log::debug!("in-process push remote fell back to git: {e}"),
        }
    }
    push_remote(root, Some(branch)).ok()
}

/// Whether `push.recurseSubmodules` or `submodule.recurse` is set, in process when it can.
fn push_recursion_configured(root: &str) -> bool {
    if crate::git::inproc::enabled() {
        match crate::git::inproc_push::push_recursion_configured(root) {
            Ok(set) => return set,
            Err(e) => log::debug!("in-process push recursion config fell back to git: {e}"),
        }
    }
    push_recursion_configured_cli(root)
}

/// The value `push.recurseSubmodules` has in `root` (its last one), as written; `None` when it
/// is not set. Read in process when it can.
fn push_recurse_submodules_value(root: &str) -> Option<String> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc_push::push_recurse_submodules(root) {
            Ok(value) => return value,
            Err(e) => log::debug!("in-process push.recurseSubmodules fell back to git: {e}"),
        }
    }
    git_exec(root, &["config", "--get", "push.recurseSubmodules"])
        .ok()
        .map(|value| value.trim().to_string())
}

/// `git config --get-regexp` of `push.recurseSubmodules` and `submodule.recurse`: whether
/// either is set.
pub fn push_recursion_configured_cli(root: &str) -> bool {
    git_exec(
        root,
        &[
            "config",
            "--get-regexp",
            r"^(push\.recursesubmodules|submodule\.recurse)$",
        ],
    )
    .is_ok_and(|output| !output.trim().is_empty())
}

pub(super) fn pushed_gitlinks(root: &str, tip: &str, remote: &str) -> AppResult<PushedGitlinks> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc_push::pushed_gitlinks(root, tip, remote) {
            Ok(Some(found)) => return Ok(found),
            Ok(None) => return gitlinks_of_a_long_push(root, tip, remote),
            Err(e) => log::debug!("in-process pushed gitlinks fell back to git: {e}"),
        }
    }
    // A partial clone without every tree: git would download them one commit at a time (300
    // commits, 300 fetches), for hours or for ever without a network. No submodule ever was
    // here: nothing to check. With one, git's own check reads them too.
    if is_partial_clone(root) && !may_have_submodules(root, tip) {
        log::info!("a partial clone with no submodules: not checked before the push");
        return Ok(PushedGitlinks::default());
    }
    pushed_gitlinks_cli(root, tip, remote)
}

/// Whether a remote of `root` is a promisor: git downloads the objects missing here as it reads
/// them.
pub(crate) fn is_partial_clone(root: &str) -> bool {
    if crate::git::inproc::enabled() {
        match crate::git::inproc::speedup_config(root) {
            Ok(config) => {
                return config
                    .iter()
                    .any(|(key, value)| key.ends_with(".promisor") && value == "true");
            }
            Err(e) => log::debug!("in-process promisor remotes fell back to git: {e}"),
        }
    }
    git_exec(
        root,
        &[
            "config",
            "--type=bool",
            "--get-regexp",
            r"^remote\..*\.promisor$",
        ],
    )
    .is_ok_and(|found| found.lines().any(|line| line.ends_with(" true")))
}

/// `git log -c --raw --root <tip> --not --remotes=<remote>`, the gitlinks the commits only `tip`
/// has change, each commit's against all its parents (a merge's change is one from every parent,
/// a root commit's every gitlink it has); the `.gitmodules` of those commits
/// ([`gitmodules_of_commits`]); and `git ls-tree <tip> -- <paths>`, those `tip` records there.
///
/// Past [`MAX_WALKED`] commits, [`gitlinks_of_a_long_push`].
pub fn pushed_gitlinks_cli(root: &str, tip: &str, remote: &str) -> AppResult<PushedGitlinks> {
    let at_most = format!("--max-count={}", MAX_WALKED + 1);
    let (read, changes) = gitlink_changes(&pushed_log(root, tip, remote, &at_most, &[])?);
    if read > MAX_WALKED {
        return gitlinks_of_a_long_push(root, tip, remote);
    }
    named_gitlinks(root, tip, changes)
}

/// [`pushed_gitlinks_cli`] for more than [`MAX_WALKED`] commits (a first push of a long history),
/// whose whole log would be read for minutes and held in memory: asked only for the paths the
/// `.gitmodules` of those commits declare, and for nothing where no submodule ever was.
fn gitlinks_of_a_long_push(root: &str, tip: &str, remote: &str) -> AppResult<PushedGitlinks> {
    if !may_have_submodules(root, tip) {
        return Ok(PushedGitlinks::default());
    }
    // In as few commands as fit on a command line: with hundreds of submodules one command was
    // past Windows' limit, and the push went on unchecked. Each path's changes are the same
    // whatever other paths share its command.
    let declared = paths_ever_declared(root, tip, remote)?;
    let mut changes = Vec::new();
    for batch in crate::git::exec::command_line_runs(&declared) {
        changes.extend(gitlink_changes(&pushed_log(root, tip, remote, "--raw", batch)?).1);
    }
    named_gitlinks(root, tip, changes)
}

/// `changes` with the names the `.gitmodules` of their commits give them, and what `tip` records
/// at their paths.
fn named_gitlinks(root: &str, tip: &str, changes: Vec<GitlinkChange>) -> AppResult<PushedGitlinks> {
    let mut found = with_names(root, changes)?;
    let pathspecs: Vec<String> = found
        .changed
        .keys()
        .map(|gitlink| format!(":(literal){}", gitlink.path))
        .collect();
    for batch in crate::git::exec::command_line_runs(&pathspecs) {
        let mut args = vec!["ls-tree", "-z", tip, "--"];
        args.extend(batch.iter().map(String::as_str));
        for entry in git_exec(root, &args)?.split('\0') {
            let Some((meta, path)) = entry.split_once('\t') else {
                continue;
            };
            let words: Vec<&str> = meta.split(' ').collect();
            if let [mode, _, id] = words[..]
                && mode == "160000"
            {
                found.at_tip.insert(path.to_string(), id.to_string());
            }
        }
    }
    Ok(found)
}

/// `changes` with the names the `.gitmodules` of their commits give them.
fn with_names(root: &str, changes: Vec<GitlinkChange>) -> AppResult<PushedGitlinks> {
    let mut found = PushedGitlinks::default();
    if changes.is_empty() {
        return Ok(found);
    }
    let commits: BTreeSet<&str> = changes
        .iter()
        .map(|change| change.commit.as_str())
        .collect();
    let declared = gitmodules_of_commits(root, &commits.into_iter().collect::<Vec<_>>())?;
    for change in changes {
        let names = declared.get(&change.commit).map_or(&[][..], |names| names);
        found.add(change.path, change.id, names);
    }
    Ok(found)
}

/// The gitlinks changed by the commits the references `new` reach and none of `before` does,
/// what a fetch brought: in process, else the log of a push
/// ([`pushed_gitlinks_cli`]) of those commits, given on standard input. Past [`MAX_WALKED`]
/// commits, only at the paths a `.gitmodules` of `new`, or the one here, declares.
pub(super) fn fetched_gitlinks(
    root: &str,
    new: &[String],
    before: &[String],
) -> AppResult<PushedGitlinks> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc_push::fetched_gitlinks(root, new, before) {
            Ok(Some(found)) => return Ok(found),
            Ok(None) => return fetched_gitlinks_declared(root, new, before),
            Err(e) => log::debug!("in-process fetched gitlinks fell back to git: {e}"),
        }
    }
    let at_most = format!("--max-count={}", MAX_WALKED + 1);
    let (read, changes) = gitlink_changes(&fetched_log(root, new, before, &at_most, &[])?);
    if read > MAX_WALKED {
        return fetched_gitlinks_declared(root, new, before);
    }
    with_names(root, changes)
}

/// [`fetched_gitlinks`] of more than [`MAX_WALKED`] commits.
fn fetched_gitlinks_declared(
    root: &str,
    new: &[String],
    before: &[String],
) -> AppResult<PushedGitlinks> {
    let new_ones: Vec<&str> = new.iter().map(String::as_str).collect();
    let mut declared: BTreeSet<String> = declared_here(root).into_values().collect();
    for listing in gitmodules_of_commits(root, &new_ones)?.into_values() {
        declared.extend(listing.iter().map(|(_, path)| path.clone()));
    }
    let declared: Vec<String> = declared
        .into_iter()
        .map(|path| format!(":(literal){path}"))
        .collect();
    let mut changes = Vec::new();
    for batch in crate::git::exec::command_line_runs(&declared) {
        changes.extend(gitlink_changes(&fetched_log(root, new, before, "--raw", batch)?).1);
    }
    with_names(root, changes)
}

/// [`pushed_log`] of the commits `new` reaches and `before` does not.
fn fetched_log(
    root: &str,
    new: &[String],
    before: &[String],
    option: &str,
    pathspecs: &[String],
) -> AppResult<String> {
    let mut args = LOG_OF_GITLINKS.to_vec();
    args.extend([option, "--stdin", "--"]);
    args.extend(pathspecs.iter().map(String::as_str));
    let commits: String = new
        .iter()
        .map(|id| format!("{id}\n"))
        .chain(before.iter().map(|id| format!("^{id}\n")))
        .collect();
    git_exec_stdin(root, &args, &commits)
}

/// The `git log` that lists the gitlinks commits change, without which commits.
const LOG_OF_GITLINKS: &[&str] = &[
    "log",
    "-z",
    "--format=%x00%H",
    "--raw",
    "-c",
    "--root",
    "--no-abbrev",
    "--no-renames",
    "--no-show-signature",
    "--full-history",
    // `submodule.<name>.ignore = all` and `diff.ignoreSubmodules` would hide the gitlinks;
    // git's check looks at them whatever those say.
    "--ignore-submodules=none",
];

/// `git log -c --raw` of the commits `tip` has and `remote` lacks, with `option` (`--raw`, again,
/// for none), under `pathspecs` when there are any.
fn pushed_log(
    root: &str,
    tip: &str,
    remote: &str,
    option: &str,
    pathspecs: &[String],
) -> AppResult<String> {
    let remotes = format!("--remotes={remote}");
    let mut args = LOG_OF_GITLINKS.to_vec();
    args.extend([option, tip, "--not", &remotes, "--"]);
    args.extend(pathspecs.iter().map(String::as_str));
    git_exec(root, &args)
}

/// A gitlink a commit changes, at `path` to `id`.
struct GitlinkChange {
    commit: String,
    path: String,
    id: String,
}

/// How many commits `log` ([`pushed_log`]) lists, and the gitlinks they change.
fn gitlink_changes(log: &str) -> (usize, Vec<GitlinkChange>) {
    let (mut commits, mut changes) = (0, Vec::new());
    let mut commit = "";
    let mut fields = log.split('\0');
    while let Some(field) = fields.next() {
        let meta = field.trim_start_matches('\n');
        if !meta.starts_with(':') {
            if !meta.is_empty() {
                commit = meta;
                commits += 1;
            }
            continue;
        }
        let Some(path) = fields.next() else { break };
        // `:<modes> <ids> <status>`, one colon, mode and id per parent, then the commit's.
        let parents = meta.chars().take_while(|c| *c == ':').count();
        let words: Vec<&str> = meta[parents..].split(' ').collect();
        if let (Some(&"160000"), Some(id)) = (words.get(parents), words.get(2 * parents + 1)) {
            changes.push(GitlinkChange {
                commit: commit.to_string(),
                path: path.to_string(),
                id: id.to_string(),
            });
        }
    }
    (commits, changes)
}

/// The paths the `.gitmodules` of the commits `tip` has and `remote` lacks ever declare, as
/// pathspecs: the tip's, and at each commit that changes the file, after it and before.
fn paths_ever_declared(root: &str, tip: &str, remote: &str) -> AppResult<Vec<String>> {
    let remotes = format!("--remotes={remote}");
    let changed = git_exec(
        root,
        &[
            "log",
            "--format=%H",
            "--full-history",
            tip,
            "--not",
            &remotes,
            "--",
            ".gitmodules",
        ],
    )?;
    let mut commits = vec![tip.to_string()];
    for commit in changed.lines() {
        commits.extend([commit.to_string(), format!("{commit}^")]);
    }
    let commits: Vec<&str> = commits.iter().map(String::as_str).collect();
    let paths: BTreeSet<String> = gitmodules_of_commits(root, &commits)?
        .into_values()
        .flat_map(|declared| {
            declared
                .iter()
                .map(|(_, path)| path.clone())
                .collect::<Vec<_>>()
        })
        .collect();
    Ok(paths
        .into_iter()
        .map(|path| format!(":(literal){path}"))
        .collect())
}

/// The submodules, `(name, path)`, that a `.gitmodules` declares.
type Declared = std::rc::Rc<Vec<(String, String)>>;

/// What the `.gitmodules` of each of `commits` declares; a commit without one, or whose file git
/// can't read, is left out. Three processes at most however many the commits: the files' ids
/// (`git cat-file --batch-check`), their contents, and one `git config` that reads them all, a
/// marker before each. Where a file can't be read in that company, `git config --blob` reads
/// each alone.
fn gitmodules_of_commits(
    root: &str,
    commits: &[&str],
) -> AppResult<std::collections::HashMap<String, Declared>> {
    let asked: String = commits
        .iter()
        .map(|commit| format!("{commit}:.gitmodules\n"))
        .collect();
    let ids = git_exec_stdin(root, &["cat-file", "--batch-check"], &asked)?;
    let of_commit: Vec<Option<&str>> = ids
        .lines()
        .map(|line| match line.split(' ').collect::<Vec<_>>()[..] {
            [id, "blob", _] => Some(id),
            _ => None,
        })
        .collect();
    let blobs: BTreeSet<&str> = of_commit.iter().flatten().copied().collect();
    let blobs: Vec<&str> = blobs.into_iter().collect();
    let together = if blobs.len() > 1 {
        gitmodules_together(root, &blobs)
    } else {
        None
    };
    let listings = together.unwrap_or_else(|| {
        blobs
            .iter()
            .map(|blob| {
                let args = [
                    "config",
                    "-z",
                    "--blob",
                    blob,
                    "--get-regexp",
                    "^submodule\\.",
                ];
                git_exec(root, &args).unwrap_or_default()
            })
            .collect()
    });
    let declared: std::collections::HashMap<&str, Declared> = blobs
        .into_iter()
        .zip(listings)
        .map(|(blob, listing)| {
            let declared = crate::git::parse::names_and_paths(&listing);
            (blob, std::rc::Rc::new(declared))
        })
        .collect();
    Ok(commits
        .iter()
        .zip(of_commit)
        .filter_map(|(commit, blob)| Some((commit.to_string(), declared.get(blob?)?.clone())))
        .collect())
}

/// The listings of the `.gitmodules` files `blobs`, in their order, read by one `git config`;
/// `None` when that fails (a file that is no configuration, or not UTF-8).
fn gitmodules_together(root: &str, blobs: &[&str]) -> Option<Vec<String>> {
    let asked: String = blobs.iter().map(|blob| format!("{blob}\n")).collect();
    let contents = git_exec_stdin(root, &["cat-file", "--batch"], &asked).ok()?;
    let mut rest = contents.as_str();
    let mut all = String::new();
    for blob in blobs {
        let (header, after) = rest.split_once('\n')?;
        let size: usize = header
            .strip_prefix(blob)?
            .strip_prefix(" blob ")?
            .parse()
            .ok()?;
        all.push_str(&format!("[{VERSION_MARKER}]\n\tblob = {blob}\n"));
        all.push_str(after.get(..size)?);
        // A last line without its end, or continued, ends here.
        all.push_str("\n\n");
        rest = after.get(size..)?.strip_prefix('\n')?;
    }
    let listed = git_exec_stdin(
        root,
        &[
            "config",
            "-z",
            "--file",
            "-",
            "--get-regexp",
            &format!("^(submodule|{VERSION_MARKER})\\."),
        ],
        &all,
    )
    .ok()?;
    let marker = format!("{VERSION_MARKER}.blob\n");
    let mut listings: Vec<String> = Vec::new();
    for entry in listed.split('\0').filter(|entry| !entry.is_empty()) {
        match entry.strip_prefix(&marker) {
            Some(blob) if blobs.get(listings.len()) == Some(&blob) => listings.push(String::new()),
            _ => {
                let listing = listings.last_mut()?;
                listing.push_str(entry);
                listing.push('\0');
            }
        }
    }
    (listings.len() == blobs.len()).then_some(listings)
}

/// The section [`gitmodules_together`] puts before each file.
const VERSION_MARKER: &str = "ctrlgitfile";

fn submodule_commits(sub: &str, commits: &[String]) -> AppResult<SubmoduleCommits> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc_push::submodule_commits(sub, commits) {
            Ok(found) => return Ok(found),
            Err(e) => log::debug!("in-process submodule commits fell back to git: {e}"),
        }
    }
    submodule_commits_cli(sub, commits)
}

/// `git for-each-ref refs/remotes/`, `git rev-list --all --not --remotes` and, for each commit
/// found, `git for-each-ref --contains <commit> refs/heads/` in the submodule at `sub`: which of
/// `commits` a branch, tag or `HEAD` there reaches and no remote-tracking branch does, and the
/// branches that hold each.
pub fn submodule_commits_cli(sub: &str, commits: &[String]) -> AppResult<SubmoduleCommits> {
    let mut found = SubmoduleCommits {
        has_remote_branches: !git_exec(
            sub,
            &[
                "for-each-ref",
                "--count=1",
                "--format=%(refname)",
                "refs/remotes/",
            ],
        )?
        .trim()
        .is_empty(),
        ..Default::default()
    };
    if !found.has_remote_branches {
        return Ok(found);
    }
    let local_only: std::collections::HashSet<String> =
        git_exec(sub, &["rev-list", "--all", "--not", "--remotes"])?
            .lines()
            .map(str::to_string)
            .collect();
    found.unpushed = commits
        .iter()
        .filter(|commit| local_only.contains(*commit))
        .cloned()
        .collect();
    for commit in &found.unpushed {
        let contains = format!("--contains={commit}");
        let mut branches: Vec<String> = git_exec(
            sub,
            &[
                "for-each-ref",
                "--format=%(refname)",
                contains.as_str(),
                "refs/heads/",
            ],
        )?
        .lines()
        .filter_map(|name| name.strip_prefix("refs/heads/"))
        .map(str::to_string)
        .collect();
        if !branches.is_empty() {
            branches.sort();
            found.branches.insert(commit.clone(), branches);
        }
    }
    Ok(found)
}

/// What `push.recurseSubmodules` is set to in the repository's configuration (`global` false)
/// or the user's (`global` true), as written; `None` when it is not set there.
pub fn get_push_recurse_submodules(root: &str, global: bool) -> Option<String> {
    let scope = if global { "--global" } else { "--local" };
    let dir = if root.is_empty() { "." } else { root };
    git_exec(dir, &["config", scope, "--get", "push.recurseSubmodules"])
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Sets `push.recurseSubmodules` (`check`, `on-demand`, `only` or `no`) in the repository's
/// configuration or the user's; `None` removes it there, so the other file decides, or, in
/// neither, CtrlGit asks before a push sends submodule commits no remote has.
pub fn set_push_recurse_submodules(root: &str, global: bool, value: Option<&str>) -> AppResult<()> {
    let scope = if global { "--global" } else { "--local" };
    let dir = if root.is_empty() { "." } else { root };
    match value {
        Some(value) => {
            if !["check", "on-demand", "only", "no"].contains(&value) {
                return Err(AppError::General(format!(
                    "'{value}' is not a value of push.recurseSubmodules: check, on-demand, only or no."
                )));
            }
            git_exec(dir, &["config", scope, "push.recurseSubmodules", value]).map(|_| ())
        }
        None => {
            if get_push_recurse_submodules(root, global).is_some() {
                git_exec(
                    dir,
                    &["config", scope, "--unset-all", "push.recurseSubmodules"],
                )?;
            }
            Ok(())
        }
    }
}
