//! Before a push: the submodule commits that the pushed commits record and that no remote of
//! the submodule has. Whoever clones or pulls the parent then can't check the submodule out
//! ("fatal: remote error: upload-pack: not our ref"), so CtrlGit asks first — what
//! `git push --recurse-submodules=check` refuses, decided as git decides it (commit by commit,
//! see [`unpushed_submodules`]) — unless the user's
//! git configuration already says what a push does with submodules
//! (`push.recurseSubmodules`, `submodule.recurse`): then git decides.
//!
//! Only read when a push is asked, never per frame. The reads run in process
//! ([`crate::git::inproc_push`]; without a `.gitmodules` here or in the pushed commit, one file
//! probe and one look at that commit's tree, or one `git config --blob` when reads in process are
//! off) and fall back to the `git` commands below, which give the same answer.

use super::*;
use crate::git::inproc_push::{PushedGitlinks, SubmoduleCommits};

/// The submodules whose commits a push of `branch` (`None`: the current branch) to `remote`
/// (`None`: where `git push` sends it) would record but which are on none of the submodule's
/// remote-tracking branches, as `git push --recurse-submodules=check` finds them: the gitlinks
/// that change in the commits `refs/remotes/<remote>/*` lacks, each checked in its submodule
/// against all its remote-tracking branches, read locally (a fetch updates them). A commit the
/// submodule doesn't have, or that only its reflog reaches, and a submodule with no
/// remote-tracking branch at all, pass, as in git; but commit by commit, where git passes a whole
/// submodule when one of its commits is missing or only in its reflog: the others are still
/// named. Only the submodules a `.gitmodules` declares, the pushed commit's or the working tree's,
/// each checked in the folder it has now ([`submodule_folders`]; git also checks a repository added
/// as a gitlink without one). Empty when the user configured `push.recurseSubmodules` or
/// `submodule.recurse` (git decides), without a `.gitmodules`, on a detached HEAD, or when git
/// couldn't choose a remote (the push then says why).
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
        // Without a `.gitmodules` here or in the pushed commit, nothing more is read.
        let at_tip =
            crate::git::parse::declared_names_and_paths_at(root, &format!("refs/heads/{branch}"));
        if at_tip.is_empty() && !Path::new(root).join(".gitmodules").is_file() {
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
        unpushed_here_and_below(root, "", &branch, &remote, 0, Some(at_tip), &mut out)?;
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
    at_tip: Option<Vec<(String, String)>>,
    out: &mut Vec<UnpushedSubmodule>,
) -> AppResult<()> {
    for found in unpushed_at(repo, branch, remote, at_tip)? {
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
                None,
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
/// `at_tip`: the `.gitmodules` of `branch`'s commit, when the caller has read it already.
fn unpushed_at(
    root: &str,
    branch: &str,
    remote: &str,
    at_tip: Option<Vec<(String, String)>>,
) -> AppResult<Vec<UnpushedSubmodule>> {
    let tip = format!("refs/heads/{branch}");
    let at_tip =
        at_tip.unwrap_or_else(|| crate::git::parse::declared_names_and_paths_at(root, &tip));
    let folders = submodule_folders(root, at_tip);
    if folders.is_empty() {
        return Ok(Vec::new());
    }
    let paths: Vec<&str> = folders.keys().map(String::as_str).collect();
    let pushed = pushed_gitlinks(root, &tip, remote, &paths)?;
    let mut out = Vec::new();
    for (gitlink, commits) in pushed.changed {
        let path = folders
            .get(&gitlink)
            .cloned()
            .unwrap_or_else(|| gitlink.clone());
        let folder = Path::new(root).join(&path);
        if !folder.join(".git").exists() {
            // Not checked out: nothing to push from here, as git's check.
            continue;
        }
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
        if let Some(at_tip) = pushed.at_tip.get(&gitlink)
            && let Some(at) = commits.iter().position(|commit| commit == at_tip)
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

/// The submodules a push records, as the paths of their gitlinks in the pushed commits, each
/// with the folder of `root` it is checked out in. As git's check finds them
/// (`submodule_from_path` at the pushed commit): the ones `at_tip`, the `.gitmodules` of the
/// pushed commit, declares, each in the folder the working tree's `.gitmodules` gives its name (moved since, or
/// on the branch checked out), else at its path; and the ones the working tree's `.gitmodules`
/// declares with a gitlink in the index (added and not committed yet, or on another branch than
/// the one pushed). A submodule added and removed within the pushed commits, in neither, stays
/// out.
fn submodule_folders(
    root: &str,
    at_tip: Vec<(String, String)>,
) -> std::collections::BTreeMap<String, String> {
    let mut folders = std::collections::BTreeMap::new();
    let here = Path::new(root).join(".gitmodules").is_file();
    let by_name: std::collections::HashMap<String, String> = if here {
        crate::git::parse::declared_names_and_paths(root)
            .into_iter()
            .collect()
    } else {
        std::collections::HashMap::new()
    };
    for (name, path) in at_tip {
        let folder = by_name.get(&name).cloned().unwrap_or_else(|| path.clone());
        folders.insert(path, folder);
    }
    if here {
        for (path, _) in crate::git::parse::declared_submodules(root, false).unwrap_or_default() {
            folders.entry(path.clone()).or_insert(path);
        }
    }
    folders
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
                unpushed_here_and_below(&sub, &prefix, branch, &remote, depth + 1, None, &mut below)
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
            Ok(Some(remote)) if !remote.starts_with('-') && !branch.starts_with('-') => {
                return Some(remote);
            }
            Ok(_) => {}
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

fn pushed_gitlinks(
    root: &str,
    tip: &str,
    remote: &str,
    paths: &[&str],
) -> AppResult<PushedGitlinks> {
    if crate::git::inproc::enabled() {
        match crate::git::inproc_push::pushed_gitlinks(root, tip, remote, paths) {
            Ok(found) => return Ok(found),
            Err(e) => log::debug!("in-process pushed gitlinks fell back to git: {e}"),
        }
    }
    pushed_gitlinks_cli(root, tip, remote, paths)
}

/// `git log -c --raw --root <tip> --not --remotes=<remote> -- <paths>` and `git ls-tree <tip>
/// -- <paths>`: the gitlinks at `paths` the commits only `tip` has change, each commit's
/// against all its parents (a merge's change is one from every parent, a root commit's every
/// gitlink it has), and those `tip` records. Both once per batch of paths that fits on a
/// command line.
pub fn pushed_gitlinks_cli(
    root: &str,
    tip: &str,
    remote: &str,
    paths: &[&str],
) -> AppResult<PushedGitlinks> {
    let pathspecs: Vec<String> = paths.iter().map(|p| format!(":(literal){p}")).collect();
    let remotes = format!("--remotes={remote}");
    let mut found = PushedGitlinks::default();
    // A pathspec per submodule, in as few commands as fit on a command line: with hundreds of
    // submodules one command was past Windows' limit, and the push went on unchecked. Each
    // path's changes are the same whatever other paths share its command.
    for batch in crate::git::exec::command_line_runs(&pathspecs) {
        let mut args = vec![
            "log",
            "-z",
            "--format=%x00%H",
            "--raw",
            "-c",
            "--root",
            "--no-abbrev",
            "--no-renames",
            "--full-history",
            // `submodule.<name>.ignore = all` and `diff.ignoreSubmodules` would hide the
            // gitlinks; git's check looks at them whatever those say.
            "--ignore-submodules=none",
            tip,
            "--not",
            remotes.as_str(),
            "--",
        ];
        args.extend(batch.iter().map(String::as_str));
        let log = git_exec(root, &args)?;
        let mut fields = log.split('\0');
        while let Some(field) = fields.next() {
            let meta = field.trim_start_matches('\n');
            if !meta.starts_with(':') {
                continue;
            }
            let Some(path) = fields.next() else { break };
            // `:<modes> <ids> <status>`, one colon, mode and id per parent, then the commit's.
            let parents = meta.chars().take_while(|c| *c == ':').count();
            let words: Vec<&str> = meta[parents..].split(' ').collect();
            let (Some(mode), Some(id)) = (words.get(parents), words.get(2 * parents + 1)) else {
                continue;
            };
            if *mode == "160000" && paths.contains(&path) {
                found
                    .changed
                    .entry(path.to_string())
                    .or_default()
                    .insert(id.to_string());
            }
        }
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
