//! Merge, rebase (moving the branches stacked on its commits), reset, cherry-pick and revert,
//! and the order commits are replayed in.

use super::*;

/// Merges `ref_name` into the branch checked out.
///
/// `ref_name` is the branch of that name, local, else remote ([`branch_revision`]), as the menus
/// name it: a tag of the same name, which `git merge <name>` would take, is not it. A name no
/// branch has (a commit, a tag, `refs/tags/<name>`) is passed as it is.
///
/// Refused before git runs when git would refuse it and take files along that it does not save
/// (`ops::refused_merge`); no git process more where there is none.
pub fn merge(root: &str, ref_name: &str) -> AppResult<()> {
    not_an_option(ref_name, "reference")?;
    refuse_during_an_operation(root, "merge")?;
    commit_checked_out(root, "Nothing was merged")?;
    let target = branch_revision(root, ref_name);
    super::refused_merge::before_merging(root, &target, None, None)?;
    super::hidden_autostash::with_the_changes_back(root, ("Merged", "merged"), &target, || {
        git_exec(root, &["merge", &target]).map(|_| ())
    })
}

/// The git that first knows `rebase --update-refs`, `rebase.updateRefs` and the todo's
/// `update-ref` command.
pub const UPDATE_REFS_GIT: (u32, u32) = (2, 38);

/// The version of each git executable CtrlGit ran, by its path: one entry per executable
/// chosen in Settings (the one on PATH, a custom one), so a handful at most.
type GitVersions = std::sync::Mutex<std::collections::HashMap<PathBuf, Option<(u32, u32, u32)>>>;
static GIT_VERSIONS: std::sync::OnceLock<GitVersions> = std::sync::OnceLock::new();

/// Remembers the version of `git` the window's git check read, so [`git_version`] starts no
/// process for it.
pub(crate) fn remember_git_version(git: PathBuf, version: Option<(u32, u32, u32)>) {
    if let Ok(mut versions) = GIT_VERSIONS.get_or_init(Default::default).lock() {
        versions.insert(git, version);
    }
}

/// The version of the git CtrlGit runs, asked once per executable (`git --version`, or the
/// window's git check).
pub fn git_version(root: &str) -> Option<(u32, u32, u32)> {
    let git = crate::git::exec::find_git().ok()?;
    let versions = GIT_VERSIONS.get_or_init(Default::default);
    if let Some(known) = versions.lock().ok()?.get(&git) {
        return *known;
    }
    let version = git_exec(root, &["--version"])
        .ok()
        .and_then(|output| parse_git_version(&output));
    versions.lock().ok()?.insert(git, version);
    version
}

/// `rebase.updateRefs` of the repository's own configuration (`global`: the user's), as
/// Settings shows it; `None` when that file does not set it.
pub fn get_rebase_update_refs(root: &str, global: bool) -> Option<bool> {
    let scope = if global { "--global" } else { "--local" };
    let dir = if root.is_empty() { "." } else { root };
    git_exec(
        dir,
        &["config", scope, "--type=bool", "--get", "rebase.updateRefs"],
    )
    .ok()
    .map(|value| value.trim() == "true")
}

/// Sets `rebase.updateRefs` in the repository's configuration or the user's; `None` removes
/// it, so the other file, or CtrlGit's default, applies.
pub fn set_rebase_update_refs(root: &str, global: bool, value: Option<bool>) -> AppResult<()> {
    let scope = if global { "--global" } else { "--local" };
    let dir = if root.is_empty() { "." } else { root };
    match value {
        Some(value) => git_exec(
            dir,
            &[
                "config",
                scope,
                "--type=bool",
                "rebase.updateRefs",
                if value { "true" } else { "false" },
            ],
        )
        .map(|_| ()),
        None => {
            if get_rebase_update_refs(root, global).is_some() {
                git_exec(dir, &["config", scope, "--unset", "rebase.updateRefs"])?;
            }
            Ok(())
        }
    }
}

/// How a rebase treats the branches stacked on the commits it replays, from git's version and
/// `rebase.updateRefs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackedBranches {
    /// They move with the commits (`--update-refs`): CtrlGit's default while
    /// `rebase.updateRefs` is not set.
    Move,
    /// `rebase.updateRefs` says so: git moves them by itself.
    MoveAsConfigured,
    /// `rebase.updateRefs=false`: they stay where they are.
    StayAsConfigured,
    /// Git older than 2.38 has no `--update-refs`: they stay where they are.
    StayOldGit,
}

impl StackedBranches {
    pub fn read(root: &str) -> Self {
        let configured = config_bool(root, "rebase.updateRefs");
        let has_update_refs =
            git_version(root).is_some_and(|(major, minor, _)| (major, minor) >= UPDATE_REFS_GIT);
        match (has_update_refs, configured) {
            (false, _) => StackedBranches::StayOldGit,
            (true, None) => StackedBranches::Move,
            (true, Some(true)) => StackedBranches::MoveAsConfigured,
            (true, Some(false)) => StackedBranches::StayAsConfigured,
        }
    }

    pub fn moves(self) -> bool {
        matches!(
            self,
            StackedBranches::Move | StackedBranches::MoveAsConfigured
        )
    }

    /// The option the rebase command gets: only when git would not move them by itself.
    pub fn option(self) -> Option<&'static str> {
        (self == StackedBranches::Move).then_some("--update-refs")
    }
}

/// The tip of every local branch, `refs/heads/<name>` → commit, to tell what a rebase moved.
pub(crate) fn local_branch_tips(
    root: &str,
) -> AppResult<std::collections::HashMap<String, String>> {
    Ok(git_exec(
        root,
        &[
            "for-each-ref",
            "--format=%(refname:strip=2)%00%(objectname)",
            "refs/heads",
        ],
    )?
    .lines()
    .filter_map(|line| {
        let (name, hash) = line.split_once('\0')?;
        Some((name.to_string(), hash.to_string()))
    })
    .collect())
}

/// The branches whose tip changed from `before` to `after`, but `rebased`, sorted.
pub(crate) fn moved_branches(
    before: &std::collections::HashMap<String, String>,
    after: &std::collections::HashMap<String, String>,
    rebased: &str,
) -> Vec<String> {
    let mut moved: Vec<String> = before
        .iter()
        .filter(|(name, hash)| {
            name.as_str() != rebased && after.get(name.as_str()).is_some_and(|now| now != *hash)
        })
        .map(|(name, _)| name.clone())
        .collect();
    moved.sort();
    moved
}

/// Rebases `branch` (the one checked out when `None`) onto `onto`. The branches stacked on
/// its commits move with them (`--update-refs`) unless `rebase.updateRefs=false` or git is
/// older than 2.38; returns the ones that moved, sorted.
///
/// `onto` is the branch of that name, local, else remote ([`branch_revision`]), as the menus
/// name it: a tag of the same name, which `git rebase <name>` would take, is not it. A name no
/// branch has (a commit, a tag, `refs/tags/<name>`) is passed as it is.
pub fn rebase(root: &str, onto: &str, branch: Option<&str>) -> AppResult<Vec<String>> {
    not_an_option(onto, "reference")?;
    if let Some(value) = branch {
        not_an_option(value, "branch")?;
    }
    refuse_during_an_operation(root, "rebase")?;
    let onto = branch_revision(root, onto);
    let onto = onto.as_str();
    // git checks out `<branch>` as the local branch of that name first, and rebases a commit
    // otherwise: the commits to replay are read from the same one, not from a tag of its name.
    let branch_rev = branch.map(|name| {
        let local = format!("refs/heads/{name}");
        if reference_exists(root, &local) {
            local
        } else {
            name.to_string()
        }
    });
    // Two branches whose common commit is beyond where a shallow clone stops: git would replay the
    // commit there as a first one, with every file it has, those `onto` deleted since too, and say
    // that it succeeded. One git process more, in a shallow clone alone.
    if is_shallow(root) {
        let replayed = branch_rev.as_deref().unwrap_or("HEAD");
        let replayed = git_exec(root, &["rev-list", replayed, "--not", onto, "--"])?;
        refuse_where_history_stops(root, replayed.lines(), "Nothing was rebased")?;
    }
    let stacked = StackedBranches::read(root);
    let before = if stacked.moves() {
        Some(local_branch_tips(root)?)
    } else {
        None
    };
    let mut args = vec!["rebase"];
    args.extend(stacked.option());
    args.push(onto);
    if let Some(b) = branch {
        args.push(b);
    }
    // Untracked files the replayed commits track only on their way (a folder the branch's first
    // commits tracked and a later one ignored) wait in the Git directory meanwhile.
    let replay = super::Replay {
        base: Some(onto.to_string()),
        revisions: vec![format!(
            "{onto}...{}",
            branch_rev.as_deref().unwrap_or("HEAD")
        )],
        no_walk: false,
        skip_applied: true,
        fast_forward: usize::MAX,
    };
    let (result, kept) = super::with_files_set_aside(root, &replay, || {
        super::hidden_autostash::after_a_rebase(root, git_exec(root, &args))
    });
    if let Err(error) = result {
        return Err(super::error_with_kept(error, kept));
    }
    let Some(before) = before else {
        return match kept {
            Some(kept) => Err(AppError::PartlyDone(format!(
                "The rebase finished, but {kept}"
            ))),
            None => Ok(Vec::new()),
        };
    };
    let rebased = match branch {
        Some(branch) => branch.to_string(),
        None => git_exec(root, &["branch", "--show-current"])?
            .trim()
            .to_string(),
    };
    let moved = moved_branches(&before, &local_branch_tips(root)?, &rebased);
    match kept {
        // Said with the branches that moved along, which the status line would have named.
        Some(kept) if moved.is_empty() => Err(AppError::PartlyDone(format!(
            "The rebase finished, but {kept}"
        ))),
        Some(kept) => Err(AppError::PartlyDone(format!(
            "The rebase finished and moved the branches stacked on it ({}), but {kept}",
            moved.join(", ")
        ))),
        None => Ok(moved),
    }
}

/// `git reset --<mode> <hash>` for the modes that keep the working tree: `soft`, `mixed` and
/// `keep` (which refuses rather than lose a change). A Hard Reset throws files away and goes
/// through the working tree's guard: [`hard_reset`], refused here.
pub fn reset(root: &str, hash: &str, mode: &str) -> AppResult<()> {
    not_an_option(hash, "revision")?;
    let flag = match mode {
        "soft" => "--soft",
        "mixed" => "--mixed",
        "keep" => "--keep",
        "hard" => {
            return Err(AppError::General(
                "A Hard Reset goes through the working tree's guard (ops::hard_reset), which \
                 reads what it throws away and moves it to the bin first."
                    .to_string(),
            ));
        }
        other => {
            return Err(AppError::General(format!(
                "'{other}' is not a mode of git reset CtrlGit runs."
            )));
        }
    };
    refuse_but_at_an_applied_step(root, "reset")?;
    if flag == "--keep" {
        super::working_tree_guard::refuse_repositories_a_move_deletes(root, hash, false)?;
        super::sparse::refuse_to_write_over_untracked(root, hash)?;
    }
    git_exec(root, &["reset", flag, hash])?;
    Ok(())
}

/// The current branch (or a detached `HEAD`) moved to `hash` with the index and the working tree
/// made its: `git -c submodule.recurse=false reset --hard <hash>`, through the working tree's
/// guard (`working_tree_guard::plan_hard_reset`). What goes that no commit holds (the staged and
/// unstaged changes, the files staged as new or with `git add -N`, the files in conflict, a
/// local change of a file marked *Assume Unchanged* git writes over, the untracked and ignored
/// files where the commit has a file or that stand where it writes one) goes to the bin first
/// with *Move discarded files to the bin* on. Refused, with nothing touched and the reason said
/// ([`AppError::Refused`], "Nothing was reset: …"): a repository in a folder the reset deletes or
/// writes into, sound or with a broken `.git` (the bin does not take repositories), and a file
/// marked *Skip Worktree* or *Assume Unchanged* with local changes that the commit changes (git
/// refuses it). The work inside submodules stays.
pub fn hard_reset(root: &str, hash: &str) -> AppResult<Discarded> {
    hard_reset_as(root, hash, None)
}

/// [`hard_reset`] after a question that showed `shown` (the read of
/// [`WorkingTreeAction::HardReset`]): refused with nothing changed when it would now lose what
/// `shown` did not name (*changed since the question*); to the bin when `shown` said so. With
/// the confirmation turned off, `shown` is an empty preview: the reset runs only when it loses
/// nothing.
pub fn hard_reset_asked(
    root: &str,
    hash: &str,
    shown: &WorkingTreePreview,
) -> AppResult<Discarded> {
    crate::trash::with_the_bin_as_asked(shown.said_the_bin(), || {
        hard_reset_as(root, hash, Some(shown))
    })
}

/// [`hard_reset_asked`] with nothing asked, as the app runs it with the Hard Reset confirmation
/// turned off: an empty preview, so the reset runs only when it throws nothing away. Refused
/// otherwise, with nothing touched, naming what would go and how to go on (Matteo, 2026-12-05:
/// the setting turns off the question, not the guard). One read, as the asked reset's.
pub fn hard_reset_unasked(root: &str, hash: &str) -> AppResult<Discarded> {
    let plan = super::working_tree_guard::plan_hard_reset(root, hash)?;
    let read = plan.preview();
    // What is on disk, and the staged versions no commit and no file on disk holds.
    let mut would_go: Vec<String> = read.lost;
    would_go.extend(read.lost_staged);
    would_go.sort();
    would_go.dedup();
    if !would_go.is_empty() {
        let names: Vec<&String> = would_go.iter().collect();
        let it = if names.len() == 1 { "it" } else { "them" };
        return Err(AppError::Refused(format!(
            "Nothing was reset: it would throw away {}, which no commit holds, and the Hard \
             Reset confirmation is off, so nothing was asked. Commit {it}, or stash {it} with \
             the untracked files included, first; or turn the confirmation on (Settings → \
             Confirmations → Hard Reset, the palette's Preferences: Confirmations) to see what \
             goes and be asked.",
            super::working_tree_guard::quoted_names(&names)
        )));
    }
    let aside = plan.aside();
    let binned = plan.run(Some(&WorkingTreePreview::default()))?;
    Ok(Discarded { binned, aside })
}

fn hard_reset_as(
    root: &str,
    hash: &str,
    shown: Option<&WorkingTreePreview>,
) -> AppResult<Discarded> {
    let plan = super::working_tree_guard::plan_hard_reset(root, hash)?;
    let aside = plan.aside();
    let binned = plan.run(shown)?;
    Ok(Discarded { binned, aside })
}

pub fn cherry_pick(root: &str, hash: &str) -> AppResult<()> {
    not_an_option(hash, "revision")?;
    refuse_during_an_operation(root, "cherry-pick")?;
    refuse_where_history_stops(root, [hash], "Nothing was cherry-picked")?;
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
    replay_commits(root, "cherry-pick", hashes, mainline, true, false)
}

/// Cherry-picks `hashes`, oldest first, each message saying which commit it was picked from
/// (`git cherry-pick -x`): *Integrate and Replace*, whose next explanation of a refused push
/// knows them by it. A commit that is empty, or becomes empty because the branch already makes
/// its change, is kept as an empty commit with that line (`--allow-empty
/// --keep-redundant-commits`, both in git 2.35): skipped, it would be offered again at the next
/// push, with nothing left but a force push without a lease (code review of 2026-11-25, M1).
/// Merges are refused, as by [`cherry_pick_multiple`].
pub fn cherry_pick_recording_origin(root: &str, hashes: &[String]) -> AppResult<()> {
    replay_commits(root, "cherry-pick", hashes, None, true, true)
}

pub fn revert(root: &str, hash: &str) -> AppResult<()> {
    not_an_option(hash, "revision")?;
    refuse_during_an_operation(root, "revert")?;
    refuse_where_history_stops(root, [hash], "Nothing was reverted")?;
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
    replay_commits(root, "revert", hashes, mainline, false, false)
}

/// The merge commits among `hashes`, each with its parents, first parent first. One git
/// command, the hashes on its standard input: a selection can hold thousands of commits, and
/// on Windows a command line holds 32,767 characters.
pub fn merge_commits_among(root: &str, hashes: &[String]) -> AppResult<Vec<(String, Vec<String>)>> {
    if hashes.is_empty() {
        return Ok(Vec::new());
    }
    let args = [
        "rev-list",
        "--no-walk=unsorted",
        "--min-parents=2",
        "--parents",
        "--stdin",
    ];
    Ok(git_exec_stdin(root, &args, &hash_lines(hashes))?
        .lines()
        .filter_map(|line| {
            let mut ids = line.split_whitespace().map(str::to_string);
            Some((ids.next()?, ids.collect()))
        })
        .collect())
}

/// `hashes`, one per line, for `--stdin`.
fn hash_lines(hashes: &[String]) -> String {
    crate::interactive_rebase::stdin_lines(hashes.iter().map(String::as_str))
}

/// The files staged, one added with `git add -N` too; none on a branch with no commit yet, where
/// git says by itself what it refuses. `nothing_done` starts the refusal when that can't be read.
pub(super) fn staged_files(root: &str, nothing_done: &str) -> AppResult<Vec<String>> {
    let staged = git_exec(
        root,
        &[
            "diff-index",
            "--cached",
            "--ita-visible-in-index",
            "--name-only",
            "-z",
            "HEAD",
            "--",
        ],
    );
    let staged = match staged {
        Ok(staged) => staged,
        Err(error) => match commit_checked_out(root, nothing_done)? {
            Some(_) => return Err(error),
            None => return Ok(Vec::new()),
        },
    };
    Ok(staged
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect())
}

/// Refuses to replay several commits while something is staged, before git runs. git refuses the
/// first step ("your local changes would be overwritten by revert"), whatever is staged, but
/// leaves the operation in progress all the same, and its *Abort* or *Skip* then resets what was
/// staged before it: the work is gone, with nothing replayed. With one commit git refuses and
/// leaves nothing behind. A file added with `git add -N` counts, as for git.
fn refuse_with_staged_changes(root: &str, command: &str) -> AppResult<()> {
    let (done, does) = match command {
        "revert" => ("reverted", "reverts"),
        _ => ("cherry-picked", "cherry-picks"),
    };
    let staged = staged_files(root, &format!("Nothing was {done}"))?;
    if staged.is_empty() {
        return Ok(());
    }
    let (is, them) = match staged.len() {
        1 => ("is", "it"),
        _ => ("are", "them"),
    };
    Err(AppError::Refused(format!(
        "Nothing was {done}: {} {is} staged, and git {does} several commits only with nothing staged. Commit, stash or unstage {them} first.",
        super::working_tree_guard::quoted_names(&staged.iter().collect::<Vec<_>>())
    )))
}

fn replay_commits(
    root: &str,
    command: &str,
    hashes: &[String],
    mainline: Option<u32>,
    oldest_first: bool,
    record_origin: bool,
) -> AppResult<()> {
    if hashes.is_empty() {
        return Ok(());
    }
    refuse_during_an_operation(root, command)?;
    let nothing_done = match command {
        "revert" => "Nothing was reverted",
        _ => "Nothing was cherry-picked",
    };
    refuse_where_history_stops(root, hashes.iter().map(String::as_str), nothing_done)?;
    if hashes.len() > 1 {
        refuse_with_staged_changes(root, command)?;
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
    if record_origin {
        args.extend(["-x", "--allow-empty", "--keep-redundant-commits"]);
    }
    if let Some(parent) = mainline_arg.as_deref() {
        args.extend(["-m", parent]);
    }
    // A long selection on git's standard input (`setup_revisions` reads `--stdin` for
    // `cherry-pick` and `revert` too, proved with Git 2.45 and 2.56), in the order given; a
    // short one on the command line, as before.
    let length: usize = sorted_hashes.iter().map(|hash| hash.len() + 3).sum();
    if length > crate::git::exec::COMMAND_LINE_BUDGET {
        args.push("--stdin");
        git_exec_stdin(root, &args, &hash_lines(&sorted_hashes))?;
    } else {
        args.extend(sorted_hashes.iter().map(String::as_str));
        git_exec(root, &args)?;
    }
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
    let mut by_date = vec!["rev-list", "--no-walk=sorted", "--stdin"];
    if oldest_first {
        by_date.push("--reverse");
    }
    let Ok(dated) = git_exec_stdin(root, &by_date, &hash_lines(hashes)).map(lines) else {
        return hashes.to_vec();
    };
    if dated.len() < 2 {
        return if dated.is_empty() {
            hashes.to_vec()
        } else {
            dated
        };
    }
    let Ok(base) = crate::interactive_rebase::octopus_merge_base(root, &dated) else {
        return dated;
    };
    let mut walk = vec!["rev-list", "--topo-order", "--stdin"];
    if oldest_first {
        walk.push("--reverse");
    }
    // The base's parents excluded with a `^` of their own, as every git reads it on the
    // standard input: `--not` there stopped git 2.39 ("options not supported in --stdin mode")
    // and was ignored by 2.42, which walked the whole history, so a cherry-pick of commits made
    // in the same second kept the order of the selection (the release review of 0.31, minor 11).
    let walked = format!("{}^{base}^@\n", hash_lines(&dated));
    let wanted: std::collections::HashSet<&str> = dated.iter().map(String::as_str).collect();
    let mut sorted: Vec<String> = git_exec_stdin(root, &walk, &walked)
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
