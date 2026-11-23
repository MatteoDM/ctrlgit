//! In-process reads behind the check a push makes before it sends commits that record submodule
//! commits (`ops::unpushed_submodules`): which gitlinks the pushed commits change, and which of
//! those commits a submodule has on none of its remote-tracking branches. Like
//! [`super::inproc`], each function gives exactly what its `git` counterpart in
//! `ops::submodule_push` gives, or an error so the caller runs `git`.

use super::inproc::{InprocResult, err, open};
use gix::bstr::ByteSlice;
use std::collections::{BTreeMap, BTreeSet};

/// The gitlinks at `paths` that the commits `tip` has and no `refs/remotes/<remote>/*` has
/// change, as `git log -c --raw --root <tip> --not --remotes=<remote> -- <paths>` lists them:
/// for each path, the commits recorded there that differ from every parent (a root commit:
/// every gitlink it has). A deleted gitlink records nothing. Also the gitlinks `tip` records
/// at those paths.
pub fn pushed_gitlinks(
    root: &str,
    tip: &str,
    remote: &str,
    paths: &[&str],
) -> InprocResult<PushedGitlinks> {
    if remote.contains(['*', '?', '[', '\\']) {
        return Err("a remote name git reads as a pattern".into());
    }
    let repo = open(root)?;
    walk_supported(&repo)?;
    let tip_id = match repo.try_find_reference(tip).map_err(err)? {
        Some(mut reference) => reference.peel_to_id().map_err(err)?.detach(),
        None => return Err(format!("no reference '{tip}'")),
    };
    let hidden = commit_tips(&repo, &format!("refs/remotes/{remote}/"))?;
    let mut out = PushedGitlinks::default();
    let tip_tree = repo.find_commit(tip_id).map_err(err)?.tree().map_err(err)?;
    for &path in paths {
        if let Some(id) = gitlink_at(&tip_tree, path)? {
            out.at_tip.insert(path.to_string(), id);
        }
    }
    let walk = repo
        .rev_walk([tip_id])
        .with_hidden(hidden)
        .all()
        .map_err(err)?;
    for (walked, info) in walk.enumerate() {
        if walked == MAX_WALKED {
            return Err(format!(
                "more than {MAX_WALKED} commits to push: git's path-limited log is faster"
            ));
        }
        let info = info.map_err(err)?;
        let commit = repo.find_commit(info.id).map_err(err)?;
        let tree = commit.tree().map_err(err)?;
        let parents = commit
            .parent_ids()
            .map(|id| repo.find_commit(id).map_err(err)?.tree().map_err(err))
            .collect::<InprocResult<Vec<_>>>()?;
        for &path in paths {
            let Some(id) = gitlink_at(&tree, path)? else {
                continue;
            };
            let mut differs = true;
            for parent in &parents {
                if gitlink_at(parent, path)?.as_deref() == Some(id.as_str()) {
                    differs = false;
                    break;
                }
            }
            if differs {
                out.changed.entry(path.to_string()).or_default().insert(id);
            }
        }
    }
    Ok(out)
}

/// The commits [`pushed_gitlinks`] reads before it leaves the rest to git: about 36 µs each in
/// process against 10 µs for git's path-limited `log` (measured on the 1.5 million commits of
/// Linux: 54 s and 15 s), whose process costs up to a second on Windows. A push sends a few
/// commits; only a first push to an empty remote, or to one never fetched, reaches this.
const MAX_WALKED: usize = 20_000;

/// What [`pushed_gitlinks`] (or its `git` counterpart) found.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PushedGitlinks {
    /// Each path's commits recorded by the pushed commits, in id order.
    pub changed: BTreeMap<String, BTreeSet<String>>,
    /// The commit the pushed tip records at each path that is a gitlink there.
    pub at_tip: BTreeMap<String, String>,
}

/// The commit `tree` records at `path` when the entry there is a gitlink.
fn gitlink_at(tree: &gix::Tree<'_>, path: &str) -> InprocResult<Option<String>> {
    Ok(tree
        .lookup_entry_by_path(path)
        .map_err(err)?
        .filter(|entry| entry.mode().is_commit())
        .map(|entry| entry.object_id().to_string()))
}

/// What a submodule has of the commits a push records ([`submodule_commits`]).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SubmoduleCommits {
    /// The submodule has at least one remote-tracking branch. Without one git's check passes
    /// whatever it records, and so does CtrlGit's.
    pub has_remote_branches: bool,
    /// The commits among those asked about that a branch, tag or `HEAD` of the submodule
    /// reaches and none of its remote-tracking branches does: what nobody could fetch.
    pub unpushed: BTreeSet<String>,
    /// For each of `unpushed`, the local branches (short names, sorted) that contain it.
    pub branches: BTreeMap<String, Vec<String>>,
}

/// Which of `commits` the repository at `root` (a submodule) has only locally, as
/// `git rev-list --all --not --remotes` and `git for-each-ref --contains <c> refs/heads/` say.
/// A commit it doesn't have, or that only its reflogs reach, is not counted: git's check passes
/// it too, nobody can push it from here.
pub fn submodule_commits(root: &str, commits: &[String]) -> InprocResult<SubmoduleCommits> {
    let repo = open(root)?;
    walk_supported(&repo)?;
    if repo.common_dir().join("worktrees").exists() {
        return Err("linked worktrees: git's --all reaches their HEADs too".into());
    }
    let remote_tips = commit_tips(&repo, "refs/remotes/")?;
    // Those that resolve, as git counts them: a symbolic one left pointing at nothing (an
    // `origin/HEAD` whose branch went) is skipped.
    let mut out = SubmoduleCommits {
        has_remote_branches: has_resolving_reference(&repo, "refs/remotes/")?,
        ..Default::default()
    };
    if !out.has_remote_branches {
        return Ok(out);
    }
    let mut local_tips = Vec::new();
    if let Ok(id) = repo.head_id() {
        local_tips.push(id.detach());
    }
    let platform = repo.references().map_err(err)?;
    for reference in platform.all().map_err(err)? {
        let mut reference = reference.map_err(err)?;
        if reference.name().as_bstr().starts_with(b"refs/remotes/") {
            continue;
        }
        if let Some(id) = peeled_commit(&repo, &mut reference)? {
            local_tips.push(id);
        }
    }
    let wanted: BTreeSet<gix::ObjectId> = commits
        .iter()
        .filter_map(|c| gix::ObjectId::from_hex(c.as_bytes()).ok())
        .collect();
    let reached = |tips: Vec<gix::ObjectId>| -> InprocResult<BTreeSet<gix::ObjectId>> {
        let mut found = BTreeSet::new();
        if tips.is_empty() {
            return Ok(found);
        }
        for info in repo
            .rev_walk(tips)
            .with_hidden(remote_tips.iter().copied())
            .all()
            .map_err(err)?
        {
            let id = info.map_err(err)?.id;
            if wanted.contains(&id) {
                found.insert(id);
            }
        }
        Ok(found)
    };
    let unpushed = reached(local_tips)?;
    if unpushed.is_empty() {
        return Ok(out);
    }
    for reference in platform.prefixed(b"refs/heads/".as_bstr()).map_err(err)? {
        let mut reference = reference.map_err(err)?;
        let name = reference.name().shorten().to_string();
        let Some(tip) = peeled_commit(&repo, &mut reference)? else {
            continue;
        };
        for id in reached(vec![tip])? {
            out.branches
                .entry(id.to_string())
                .or_default()
                .push(name.clone());
        }
    }
    for branches in out.branches.values_mut() {
        branches.sort();
    }
    out.unpushed = unpushed.iter().map(|id| id.to_string()).collect();
    Ok(out)
}

/// Whether a reference under `prefix` points to an object.
fn has_resolving_reference(repo: &gix::Repository, prefix: &str) -> InprocResult<bool> {
    let platform = repo.references().map_err(err)?;
    for reference in platform
        .prefixed(prefix.as_bytes().as_bstr())
        .map_err(err)?
    {
        if reference.map_err(err)?.peel_to_id().is_ok() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The commits the references under `prefix` point to, through tags; references to other
/// objects are left out (`rev-list` walks no history from them).
fn commit_tips(repo: &gix::Repository, prefix: &str) -> InprocResult<Vec<gix::ObjectId>> {
    let mut tips = Vec::new();
    let platform = repo.references().map_err(err)?;
    for reference in platform
        .prefixed(prefix.as_bytes().as_bstr())
        .map_err(err)?
    {
        let mut reference = reference.map_err(err)?;
        if let Some(id) = peeled_commit(repo, &mut reference)? {
            tips.push(id);
        }
    }
    Ok(tips)
}

fn peeled_commit(
    repo: &gix::Repository,
    reference: &mut gix::Reference<'_>,
) -> InprocResult<Option<gix::ObjectId>> {
    let id = match reference.peel_to_id() {
        Ok(id) => id.detach(),
        // A symbolic reference to nothing (`refs/remotes/origin/HEAD` after its branch went):
        // git skips it with a warning.
        Err(_) => return Ok(None),
    };
    let object = repo.find_object(id).map_err(err)?;
    let object = object.peel_tags_to_end().map_err(err)?;
    Ok((object.kind == gix::object::Kind::Commit).then_some(object.id))
}

/// Histories git would walk differently: a shallow clone, grafts, replace refs.
fn walk_supported(repo: &gix::Repository) -> InprocResult<()> {
    let common = repo.common_dir();
    if common.join("shallow").exists() || repo.git_dir().join("shallow").exists() {
        return Err("shallow clone: git hides the cut-off parents".into());
    }
    if common.join("info").join("grafts").exists() {
        return Err("grafts".into());
    }
    if repo
        .references()
        .map_err(err)?
        .prefixed(b"refs/replace/".as_bstr())
        .map_err(err)?
        .next()
        .is_some()
    {
        return Err("replace refs change parents".into());
    }
    Ok(())
}

/// Whether the user's git configuration says what a push does with submodules:
/// `push.recurseSubmodules` or `submodule.recurse`, set to any value in any file git reads (as
/// `git config --get-regexp` finds them). Then git decides, and CtrlGit checks nothing.
pub fn push_recursion_configured(root: &str) -> InprocResult<bool> {
    let repo = open(root)?;
    let config = repo.config_snapshot();
    let file = config.plumbing();
    Ok(["push.recurseSubmodules", "submodule.recurse"]
        .iter()
        .any(|key| file.raw_value(*key).is_ok()))
}

/// The remote `git push` sends `branch` to, chosen as `ops::push_remote` chooses it from
/// `git config --get` and `git remote`: `branch.<name>.pushRemote`, `remote.pushDefault`,
/// `branch.<name>.remote` (none of them empty or `.`), then the only remote, or `origin`
/// among several. `None` where that gives none; the caller then asks git, which says why.
pub fn push_remote(root: &str, branch: &str) -> InprocResult<Option<String>> {
    let repo = open(root)?;
    let config = repo.config_snapshot();
    let configured = [
        format!("branch.{branch}.pushRemote"),
        "remote.pushDefault".to_string(),
        format!("branch.{branch}.remote"),
    ]
    .iter()
    .find_map(|key| {
        config
            .string(key.as_str())
            .map(|value| super::inproc::lossy(value.as_ref()).trim().to_string())
    })
    .filter(|remote| !remote.is_empty() && remote != ".");
    if configured.is_some() {
        return Ok(configured);
    }
    let names: Vec<String> = repo
        .remote_names()
        .iter()
        .map(|name| name.to_string())
        .collect();
    Ok(match &names[..] {
        [only] => Some(only.clone()),
        _ if names.iter().any(|name| name == "origin") => Some("origin".to_string()),
        _ => None,
    })
}
