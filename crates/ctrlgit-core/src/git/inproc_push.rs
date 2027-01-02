//! In-process reads behind the check a push makes before it sends commits that record submodule
//! commits (`ops::unpushed_submodules`): which gitlinks the pushed commits change, and which of
//! those commits a submodule has on none of its remote-tracking branches. Like
//! [`super::inproc`], each function gives exactly what its `git` counterpart in
//! `ops::submodule_push` gives, or an error so the caller runs `git`.

use super::commit_text::{CommitText, texts_from_git};
use super::inproc::{InprocResult, err, open};
use super::inproc_state::walk_supported;
use super::inproc_walk::{Walked, rev_list};
use gix::bstr::ByteSlice;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The gitlinks that the commits `tip` has and no `refs/remotes/<remote>/*` has change, wherever
/// they are, as `git log -c --raw --root <tip> --not --remotes=<remote>` lists them: the commits
/// recorded at a path that differ from every parent's there (a root commit: every gitlink it
/// has), each with the name of its submodule in the `.gitmodules` of the commit that changes it.
/// A deleted gitlink records nothing. Also the commits `tip` records at those paths. `None` past
/// [`MAX_WALKED`] commits, which are not read here.
pub fn pushed_gitlinks(
    root: &str,
    tip: &str,
    remote: &str,
) -> InprocResult<Option<PushedGitlinks>> {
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
    let pushed = match rev_list(&repo, &[tip_id], &hidden, Some(MAX_WALKED))? {
        Walked::Commits(commits) => commits,
        Walked::MoreThan(_) => return Ok(None),
    };
    let mut out = gitlinks_of(&repo, pushed)?;
    let tip_tree = repo.find_commit(tip_id).map_err(err)?.tree().map_err(err)?;
    for gitlink in out.changed.keys() {
        if let Some(id) = gitlink_at(&tip_tree, &gitlink.path)? {
            out.at_tip.insert(gitlink.path.clone(), id);
        }
    }
    Ok(Some(out))
}

/// The gitlinks that the commits the references `new` reach and none of `before` does change, as
/// [`pushed_gitlinks`] gives them for a push (without [`PushedGitlinks::at_tip`]): what a fetch
/// brought, from the ids of the references it moved and of all those there before it. `None` past
/// [`MAX_WALKED`] commits.
pub fn fetched_gitlinks(
    root: &str,
    new: &[String],
    before: &[String],
) -> InprocResult<Option<PushedGitlinks>> {
    let repo = open(root)?;
    walk_supported(&repo)?;
    let commits = |ids: &[String]| -> InprocResult<Vec<gix::ObjectId>> {
        let mut commits = Vec::new();
        for id in ids {
            let id = gix::ObjectId::from_hex(id.as_bytes()).map_err(err)?;
            let object = repo.find_object(id).map_err(err)?;
            let object = object.peel_tags_to_end().map_err(err)?;
            if object.kind == gix::object::Kind::Commit {
                commits.push(object.id);
            }
        }
        Ok(commits)
    };
    match rev_list(&repo, &commits(new)?, &commits(before)?, Some(MAX_WALKED))? {
        Walked::Commits(fetched) => gitlinks_of(&repo, fetched).map(Some),
        Walked::MoreThan(_) => Ok(None),
    }
}

/// The ids the references of the repository at `root` have, each once, as `git for-each-ref`
/// lists them; symbolic ones name another. No object is read.
pub fn reference_ids(root: &str) -> InprocResult<Vec<String>> {
    super::inproc::require_enabled()?;
    let repo = open(root)?;
    let mut ids = BTreeSet::new();
    for reference in repo.references().map_err(err)?.all().map_err(err)? {
        if let Some(id) = reference.map_err(err)?.try_id() {
            ids.insert(id.detach());
        }
    }
    Ok(ids.into_iter().map(|id| id.to_string()).collect())
}

/// Whether the repository at `root` (a submodule) has each of `commits` in the history of a
/// reference: `git rev-list <commits> --not --all` gives none.
pub fn references_reach(root: &str, commits: &[String]) -> InprocResult<bool> {
    super::inproc::require_enabled()?;
    let repo = open(root)?;
    let mut tips = Vec::new();
    for commit in commits {
        let id = gix::ObjectId::from_hex(commit.as_bytes()).map_err(err)?;
        if !repo.has_object(id) {
            return Ok(false);
        }
        tips.push(id);
    }
    walk_supported(&repo)?;
    let hidden = commit_tips(&repo, "refs/")?;
    Ok(match rev_list(&repo, &tips, &hidden, Some(1))? {
        Walked::Commits(only_here) => only_here.is_empty(),
        Walked::MoreThan(_) => false,
    })
}

/// The commits of the history of `was` that `now` does not reach in the repository at `root`, each with its
/// parents: `git rev-list --parents <was> --not <now>`.
pub(crate) fn no_longer_reached(
    root: &str,
    was: &str,
    now: &str,
) -> InprocResult<Vec<(String, Vec<String>)>> {
    super::inproc::require_enabled()?;
    let repo = open(root)?;
    walk_supported(&repo)?;
    let now = repo.rev_parse_single(now).map_err(err)?.detach();
    let was = gix::ObjectId::from_hex(was.as_bytes()).map_err(err)?;
    let Walked::Commits(gone) = rev_list(&repo, &[was], &[now], Some(MAX_WALKED))? else {
        return Err("too many commits".into());
    };
    (gone.into_iter())
        .map(|id| {
            let commit = repo.find_commit(id).map_err(err)?;
            let parents = commit.parent_ids().map(|id| id.to_string()).collect();
            Ok((id.to_string(), parents))
        })
        .collect()
}

/// The last value git reads of `fetch.recurseSubmodules` and `submodule.recurse`, whichever comes
/// last, with the key it has (in lower case); a key without a value is `true`.
pub fn fetch_recursion(root: &str) -> InprocResult<Option<(String, String)>> {
    super::inproc::require_enabled()?;
    let repo = open(root)?;
    let config = repo.config_snapshot();
    let mut last = None;
    for section in config.plumbing().sections() {
        let header = section.header();
        if header.subsection_name().is_some() {
            continue;
        }
        let key = if header.name().eq_ignore_ascii_case(b"fetch") {
            "recurseSubmodules"
        } else if header.name().eq_ignore_ascii_case(b"submodule") {
            "recurse"
        } else {
            continue;
        };
        if let Some(value) = section.value_implicit(key) {
            last = Some((
                format!("{}.{key}", header.name().to_str_lossy()).to_ascii_lowercase(),
                value.map_or("true".to_string(), |value| {
                    value.to_str_lossy().into_owned()
                }),
            ));
        }
    }
    Ok(last)
}

/// The gitlinks each of `commits` changes against its parents.
fn gitlinks_of(
    repo: &gix::Repository,
    commits: Vec<gix::ObjectId>,
) -> InprocResult<PushedGitlinks> {
    let mut out = PushedGitlinks::default();
    // The `.gitmodules` of the commits that change a gitlink, by blob: mostly one or two.
    let mut declared: HashMap<gix::ObjectId, Vec<(String, String)>> = HashMap::new();
    for id in commits {
        let commit = repo.find_commit(id).map_err(err)?;
        let tree = commit.tree().map_err(err)?;
        let parents = commit
            .parent_ids()
            .map(|id| repo.find_commit(id).map_err(err)?.tree().map_err(err))
            .collect::<InprocResult<Vec<_>>>()?;
        let mut changed = Vec::new();
        gitlinks_changed(repo, &tree, &parents, "", &mut changed)?;
        for (path, id) in changed {
            let gitmodules = tree
                .lookup_entry_by_path(".gitmodules")
                .map_err(err)?
                .filter(|entry| entry.mode().is_blob())
                .map(|entry| entry.object_id());
            let names: &[(String, String)] = match gitmodules {
                None => &[],
                Some(blob) => match declared.entry(blob) {
                    Entry::Occupied(known) => known.into_mut(),
                    Entry::Vacant(new) => {
                        let listing = super::inproc_state::gitmodules_of_blob(repo, blob)?;
                        new.insert(super::parse::names_and_paths(&listing))
                    }
                },
            };
            out.add(path, id, names);
        }
    }
    Ok(out)
}

/// The gitlinks under `tree` (at `prefix`, `""` or a folder and its `/`) that none of `before`,
/// the same folder of each parent, has as they are, `(path, commit)`. Only the folders that
/// differ from every parent's are read: one that is a parent's holds nothing a merge changed.
fn gitlinks_changed(
    repo: &gix::Repository,
    tree: &gix::Tree<'_>,
    before: &[gix::Tree<'_>],
    prefix: &str,
    out: &mut Vec<(String, String)>,
) -> InprocResult<()> {
    if before.iter().any(|parent| parent.id == tree.id) {
        return Ok(());
    }
    // The folders and gitlinks of the parents, by name.
    let mut old: HashMap<&[u8], Vec<(bool, gix::ObjectId)>> = HashMap::new();
    for parent in before {
        for entry in parent.iter() {
            let entry = entry.map_err(err)?;
            if entry.mode().is_tree() || entry.mode().is_commit() {
                old.entry(entry.inner.filename.as_bytes())
                    .or_default()
                    .push((entry.mode().is_tree(), entry.object_id()));
            }
        }
    }
    for entry in tree.iter() {
        let entry = entry.map_err(err)?;
        let (folder, gitlink) = (entry.mode().is_tree(), entry.mode().is_commit());
        if !folder && !gitlink {
            continue;
        }
        let was = old
            .get(entry.inner.filename.as_bytes())
            .map_or(&[][..], |was| was);
        if was.contains(&(folder, entry.object_id())) {
            continue;
        }
        let path = format!("{prefix}{}", super::inproc::lossy(entry.filename()));
        if gitlink {
            out.push((path, entry.object_id().to_string()));
            continue;
        }
        let find = |id| repo.find_tree(id).map_err(err);
        let before = was
            .iter()
            .filter(|(folder, _)| *folder)
            .map(|(_, id)| find(*id))
            .collect::<InprocResult<Vec<_>>>()?;
        gitlinks_changed(
            repo,
            &find(entry.object_id())?,
            &before,
            &format!("{path}/"),
            out,
        )?;
    }
    Ok(())
}

/// The commits to push that are read whole, folder by folder, here and by the `git` counterpart
/// (`ops::pushed_gitlinks_cli`, which past them looks only at the paths a `.gitmodules` of those
/// commits declares). A push sends a few commits; only a first push to an empty remote, or to
/// one never fetched, reaches this.
pub const MAX_WALKED: usize = 20_000;

/// A gitlink the pushed commits change.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Gitlink {
    /// Where the commits record it.
    pub path: String,
    /// The submodule's name in the `.gitmodules` of those commits; `None` when it declares none
    /// at that path (a repository added with `git add`).
    pub name: Option<String>,
}

/// What [`pushed_gitlinks`] (or its `git` counterpart) found.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PushedGitlinks {
    /// Each gitlink's commits recorded by the pushed commits, in id order.
    pub changed: BTreeMap<Gitlink, BTreeSet<String>>,
    /// The commit the pushed tip records at each of those paths that is a gitlink there.
    pub at_tip: BTreeMap<String, String>,
}

impl PushedGitlinks {
    /// Adds the gitlink at `path` that a commit changes to `id`, with the name that commit's
    /// `.gitmodules` (`declared`, name and path) gives it. One it doesn't declare, at a path
    /// that is another submodule's name, is left out, as git's check skips it (with a warning).
    pub(crate) fn add(&mut self, path: String, id: String, declared: &[(String, String)]) {
        let name = declared
            .iter()
            .find(|(_, at)| *at == path)
            .map(|(name, _)| name.clone());
        if name.is_none() && declared.iter().any(|(name, _)| *name == path) {
            return;
        }
        self.changed
            .entry(Gitlink { path, name })
            .or_default()
            .insert(id);
    }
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
    // `--all` as git gives it, every reference in name order then `HEAD` (the remote ones too,
    // hidden again by `--not --remotes`): with dates out of order, which commits git's walk
    // gives depends on that order (counter-review of 2026-11-25).
    let mut local_tips = Vec::new();
    let platform = repo.references().map_err(err)?;
    for reference in platform.all().map_err(err)? {
        let mut reference = reference.map_err(err)?;
        if let Some(id) = peeled_commit(&repo, &mut reference)? {
            local_tips.push(id);
        }
    }
    if let Ok(id) = repo.head_id() {
        local_tips.push(id.detach());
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
        let Walked::Commits(commits) = rev_list(&repo, &tips, &remote_tips, None)? else {
            return Err("a walk without a cap stopped".into());
        };
        for id in commits {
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

/// The value of `push.recurseSubmodules` as `git config --get` gives it (the last one set, in any
/// file git reads); `None` when it is not set.
pub fn push_recurse_submodules(root: &str) -> InprocResult<Option<String>> {
    let repo = open(root)?;
    let config = repo.config_snapshot();
    Ok(config
        .string("push.recurseSubmodules")
        .map(|value| super::inproc::lossy(value.as_ref()).to_string()))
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

/// The branch `branch`, checked out, when it was rewritten here after it was pushed (amend,
/// reword, rebase, squash, reset, undo): every commit only its remote-tracking branch has is the
/// user's (`user.email`) and was in the branch (its tip or its reflog), what
/// `ops::explain_push_refusal` calls `RefusalKind::Rewritten` for the same branch, read without
/// a process so the refresh can turn the toolbar's Push into *Force Push*. `ahead` is how many
/// commits the branch has that its upstream hasn't (the refresh already counted them).
///
/// `None` whenever it isn't so, and also whenever the push goes somewhere this read doesn't
/// follow, which a refused push still explains with git: a push remote other than the
/// upstream's, a push refspec (`remote.<name>.push`), a mirror, `push.default` other than
/// `simple` / `upstream` / `current` (or `simple` / `current` with an upstream of another name),
/// or more than [`crate::ops::REFUSAL_LIST`] commits only on the remote. The caller reads it
/// only when the branch is behind its upstream.
pub fn rewritten_here(
    root: &str,
    branch: &str,
    ahead: usize,
) -> InprocResult<Option<crate::ops::PushRefusal>> {
    let repo = open(root)?;
    walk_supported(&repo)?;
    let config = repo.config_snapshot();
    let value = |key: &str| {
        config
            .string(key)
            .map(|v| super::inproc::lossy(v.as_ref()).trim().to_string())
    };
    let (Some(remote), Some(merge)) = (
        value(&format!("branch.{branch}.remote")),
        value(&format!("branch.{branch}.merge")),
    ) else {
        return Ok(None);
    };
    if remote.is_empty() || remote == "." || push_remote(root, branch)?.as_deref() != Some(&remote)
    {
        return Ok(None);
    }
    let file = config.plumbing();
    if file
        .raw_value(format!("remote.{remote}.push").as_str())
        .is_ok()
        || file
            .raw_value(format!("remote.{remote}.mirror").as_str())
            .is_ok()
    {
        return Ok(None);
    }
    let merge = if merge.starts_with("refs/") {
        merge
    } else {
        format!("refs/heads/{merge}")
    };
    let same_name = merge == format!("refs/heads/{branch}");
    let push_default = value("push.default")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let pushes_to_upstream = match push_default.as_str() {
        "upstream" | "tracking" => merge.starts_with("refs/heads/"),
        "" | "simple" | "current" => same_name,
        _ => false,
    };
    if !pushes_to_upstream {
        return Ok(None);
    }
    let me = value("user.email").unwrap_or_default().to_lowercase();
    if me.is_empty() {
        return Ok(None);
    }

    let local_name = format!("refs/heads/{branch}");
    let Some(mut local) = repo.try_find_reference(local_name.as_str()).map_err(err)? else {
        return Ok(None);
    };
    let local_tip = local.peel_to_id().map_err(err)?.detach();
    let full_name: &gix::refs::FullNameRef = local.name();
    let tracking =
        match repo.branch_remote_tracking_ref_name(full_name, gix::remote::Direction::Fetch) {
            Some(name) => name.map_err(err)?.as_bstr().to_string(),
            None => return Ok(None),
        };
    let Some(tracking_tip) = repo
        .try_find_reference(tracking.as_str())
        .map_err(err)?
        .and_then(|mut r| r.peel_to_id().ok().map(|id| id.detach()))
    else {
        return Ok(None);
    };
    let Some(remote_branch) = tracking.strip_prefix("refs/remotes/") else {
        return Ok(None);
    };

    // The commits only the remote-tracking branch has, newest first: all the user's, or no
    // rewrite to speak of.
    let only_remote = match rev_list(
        &repo,
        &[tracking_tip],
        &[local_tip],
        Some(crate::ops::REFUSAL_LIST),
    )? {
        Walked::Commits(commits) => commits,
        Walked::MoreThan(_) => return Ok(None),
    };
    // Each commit's email, author and subject in UTF-8 as git prints them: converted here from
    // ISO-8859-1, or given by git for another encoding (`commit_text`), so a commit is named as
    // the refused push names it. A commit read here that is not the user's ends it before git
    // is asked for the others.
    let mut named = Vec::new();
    let mut left_to_git = Vec::new();
    for id in only_remote {
        let commit = repo.find_commit(id).map_err(err)?;
        let merge = commit.parent_ids().count() > 1;
        let named_here = match CommitText::of(&commit.data) {
            Some(text) => {
                let author = commit.author().map_err(err)?;
                let email = super::inproc::lossy(&text.text(author.email));
                if email.trim().to_lowercase() != me {
                    return Ok(None);
                }
                let message = commit.message_raw().map_err(err)?;
                Some((
                    email,
                    super::inproc::lossy(&text.text(author.name)),
                    git_subject(&text.text(message.as_ref())),
                ))
            }
            None => {
                left_to_git.push(id.to_string());
                None
            }
        };
        named.push((id, merge, named_here));
    }
    let mut texts = if left_to_git.is_empty() {
        Default::default()
    } else {
        texts_from_git(root, &left_to_git)?
    };
    let mut remote_only = Vec::new();
    for (id, merge, named_here) in named {
        let (email, author, summary) = match named_here {
            Some(named) => named,
            None => {
                let text = texts
                    .remove(&id.to_string())
                    .ok_or("a commit git did not give")?;
                (text.email, text.author, text.subject)
            }
        };
        if email.trim().to_lowercase() != me {
            return Ok(None);
        }
        remote_only.push(crate::ops::RemoteOnlyCommit {
            id: id.to_string(),
            summary,
            author,
            mine: true,
            had: true,
            reapplied: false,
            merge,
        });
    }
    if remote_only.is_empty() {
        return Ok(None);
    }

    // Every commit only the remote has is an ancestor of its tip: when that tip was the
    // branch's own at some point (its reflog, newest first, where a push or a pull put it),
    // the branch had them all. When it was not, a walk from every state of the branch would
    // say (`git rev-list <tip> --not <reflog>`), and gix paints down to the oldest of them,
    // seconds on Linux with a long reflog (third counter-review of 24/11/2026, F5): the
    // refresh says nothing then, and a refused push explains it with git.
    // The newest REFLOG_LOOKED entries only: about 0.5 µs each (10 ms for 20 000), and a tip
    // pushed or pulled further back than that is left to the refused push too.
    let mut found = false;
    if let Some(entries) = local.log_iter().rev().map_err(err)? {
        for entry in entries.take(REFLOG_LOOKED) {
            if entry.map_err(err)?.new_oid == tracking_tip {
                found = true;
                break;
            }
        }
    }
    if !found {
        return Ok(None);
    }
    Ok(Some(crate::ops::PushRefusal {
        branch: branch.to_string(),
        remote_branch: remote_branch.to_string(),
        tip: tracking_tip.to_string(),
        remote_only,
        more: false,
        ahead,
    }))
}

/// How many of the newest entries of the branch's reflog [`rewritten_here`] looks through for
/// the upstream's tip.
const REFLOG_LOOKED: usize = 5_000;

/// `%s` of a commit message: its first paragraph, its lines joined with a space, trimmed of
/// ASCII whitespace as git trims them (the graph's subject, `inproc_state::subject`).
fn git_subject(message: &[u8]) -> String {
    super::inproc_state::subject(message.as_bstr())
}
