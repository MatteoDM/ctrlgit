//! What a merge or a rebase would leave in conflict (a conflict preview), computed with
//! `git merge-tree --write-tree` without touching the working tree or the index.

use super::*;
/// The git that first has `merge-tree --write-tree`, which merges without touching the working
/// tree or the index.
pub const MERGE_TREE_GIT: (u32, u32) = (2, 38);

/// The git whose `merge-tree --merge-base` takes trees, which replaying a rebase commit by
/// commit needs: 2.45 (`repo_get_oid_treeish`); 2.44 takes `--merge-base` but wants a commit
/// there ("expected commit type"), and the preview failed with it (0.32 phase 7). A version
/// branch (rule R9.8): before 2.45 git has no way to merge onto a tree; the rebase is then
/// previewed as its merge. It goes once the oldest tested git (`RECOMMENDED_GIT`) is 2.45.
pub const MERGE_TREE_TREES_GIT: (u32, u32) = (2, 45);

/// How many commits a rebase preview replays at most, one git process each.
pub const REBASE_PREVIEW_COMMITS: usize = 20;

/// Why the conflict preview can't run with the git CtrlGit runs, said before it is tried.
pub fn conflict_preview_unavailable(version: Option<(u32, u32, u32)>) -> Option<String> {
    let (major, minor, _) = version?;
    ((major, minor) < MERGE_TREE_GIT).then(|| {
        format!(
            "Previewing conflicts needs Git {}.{} or newer (git merge-tree --write-tree); this is {major}.{minor}",
            MERGE_TREE_GIT.0, MERGE_TREE_GIT.1
        )
    })
}

/// The merge of `ours` and `theirs` (commits, or trees with `base`) as `git merge-tree
/// --write-tree` computes it, written nowhere but in the object store: the tree it gives and
/// the paths left in conflict, as git lists them.
pub(crate) fn merge_tree(
    root: &str,
    base: Option<&str>,
    ours: &str,
    theirs: &str,
) -> AppResult<(String, Vec<String>)> {
    merge_tree_env(root, base, ours, theirs, &[])
}

/// [`merge_tree`] with extra environment variables.
pub(crate) fn merge_tree_env(
    root: &str,
    base: Option<&str>,
    ours: &str,
    theirs: &str,
    env: &[(&str, &str)],
) -> AppResult<(String, Vec<String>)> {
    not_an_option(ours, "revision")?;
    not_an_option(theirs, "revision")?;
    let base_arg = base.map(|base| format!("--merge-base={base}"));
    let mut args = vec![
        "merge-tree",
        "--write-tree",
        "--name-only",
        "--no-messages",
        "-z",
    ];
    args.extend(base_arg.as_deref());
    args.extend([ours, theirs]);
    let output = git_exec_env(root, &args, env)?;
    let mut fields = output.split('\0');
    let tree = fields.next().unwrap_or_default().trim().to_string();
    if tree.is_empty() || !tree.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::GitError(format!(
            "git merge-tree gave no tree for '{ours}' and '{theirs}'"
        )));
    }
    let mut conflicts: Vec<String> = Vec::new();
    for path in fields.filter(|path| !path.is_empty()) {
        if !conflicts.iter().any(|known| known == path) {
            conflicts.push(path.to_string());
        }
    }
    Ok((tree, conflicts))
}

/// What merging `theirs` into `ours` would leave in conflict, the working tree untouched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergePreview {
    /// The paths left in conflict; none for a clean merge.
    pub conflicts: Vec<String>,
}

/// Where rebasing a branch onto another would stop on a conflict, its commits replayed one by
/// one as `git rebase` does, the working tree untouched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RebasePreview {
    /// The commits the rebase replays (merges and those already upstream left out, as git does).
    pub commits: usize,
    /// How many of them were replayed: all, or [`REBASE_PREVIEW_COMMITS`].
    pub checked: usize,
    /// The first commit that conflicts, with its paths.
    pub stop: Option<RebaseStop>,
    /// This git can't replay trees (older than 2.45): only the merge was previewed.
    pub not_replayed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebaseStop {
    /// Its position among the commits replayed, from 1.
    pub index: usize,
    pub hash: String,
    pub subject: String,
    pub conflicts: Vec<String>,
}

/// [`MergePreview`] of merging `theirs` into `ours`: one `git merge-tree --write-tree`.
///
/// Each is the branch of that name, as [`merge`](super::merge) takes it: a tag of the same name
/// is not it.
pub fn preview_merge(root: &str, ours: &str, theirs: &str) -> AppResult<MergePreview> {
    not_an_option(ours, "revision")?;
    not_an_option(theirs, "revision")?;
    let ours = super::branch::branch_revision(root, ours);
    let theirs = super::branch::branch_revision(root, theirs);
    let (_, conflicts) = merge_tree(root, None, &ours, &theirs)?;
    Ok(MergePreview { conflicts })
}

/// [`RebasePreview`] of rebasing `branch` onto `onto`: its commits (`git rev-list
/// --cherry-pick --right-only --no-merges onto...branch`, what `git rebase` replays) merged one
/// by one onto the tree of the one before, with `git merge-tree --merge-base=<parent>`, as a
/// cherry-pick merges them, up to the first conflict or [`REBASE_PREVIEW_COMMITS`] commits.
///
/// `onto` is the branch of that name, as [`rebase`](super::rebase) takes it: a tag of the same
/// name is not it.
pub fn preview_rebase(root: &str, onto: &str, branch: &str) -> AppResult<RebasePreview> {
    not_an_option(onto, "revision")?;
    not_an_option(branch, "revision")?;
    let onto = super::branch::branch_revision(root, onto);
    let onto = onto.as_str();
    let listed = git_exec(
        root,
        &[
            "rev-list",
            "--reverse",
            "--cherry-pick",
            "--right-only",
            "--no-merges",
            "--encoding=UTF-8",
            "--format=%H%x00%s",
            &format!("{onto}...{branch}"),
        ],
    )?;
    let commits: Vec<(String, String)> = listed
        .lines()
        .filter(|line| !line.starts_with("commit "))
        .filter_map(|line| {
            let (hash, subject) = line.split_once('\0')?;
            Some((hash.to_string(), subject.to_string()))
        })
        .collect();
    let mut preview = RebasePreview {
        commits: commits.len(),
        ..RebasePreview::default()
    };
    let replays_trees =
        git_version(root).is_some_and(|(major, minor, _)| (major, minor) >= MERGE_TREE_TREES_GIT);
    if !replays_trees {
        preview.not_replayed = true;
        return Ok(preview);
    }
    let mut current = git_exec(root, &["rev-parse", &format!("{onto}^{{tree}}")])?
        .trim()
        .to_string();
    for (index, (hash, subject)) in commits.iter().take(REBASE_PREVIEW_COMMITS).enumerate() {
        let parent = format!("{hash}^");
        let (tree, conflicts) = merge_tree(root, Some(&parent), &current, hash)?;
        preview.checked = index + 1;
        if !conflicts.is_empty() {
            preview.stop = Some(RebaseStop {
                index: index + 1,
                hash: hash.clone(),
                subject: subject.clone(),
                conflicts,
            });
            break;
        }
        current = tree;
    }
    Ok(preview)
}
