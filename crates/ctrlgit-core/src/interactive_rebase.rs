//! Interactive rebases planned in the UI: replaying selected commits on top of HEAD with a new
//! order, messages, squashes, fixups, stops to edit, commands and drops (an interactive
//! cherry-pick), rewriting the current
//! branch from a base the same way, or replaying a branch onto another one (`git rebase -i
//! <onto>`). Each runs as one `git rebase -i` with a todo list written by
//! CtrlGit, so a conflict stops the rebase like any other and is resolved, continued or aborted
//! from the operation banner.

use crate::error::{AppError, AppResult};
use crate::git::exec::{git_exec, git_exec_env, git_exec_stdin};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// What happens to one commit of an interactive rebase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RebaseAction {
    Pick,
    /// Pick it with a new message.
    Reword,
    /// Combine it with the commit applied before it, keeping both messages.
    Squash,
    /// Combine it with the commit applied before it, keeping only that commit's message.
    Fixup,
    /// Combine it with the commit applied before it, keeping only this commit's message
    /// (`fixup -C`): what an `amend!` commit asks for, its `amend! <subject>` line left out.
    FixupUseMessage,
    /// Pick it and stop there, so it can be amended or split; Continue goes on.
    Edit,
    Drop,
}

impl RebaseAction {
    pub fn label(self) -> &'static str {
        match self {
            RebaseAction::Pick => "Pick",
            RebaseAction::Reword => "Reword",
            RebaseAction::Squash => "Squash",
            RebaseAction::Fixup => "Fixup",
            RebaseAction::FixupUseMessage => "Fixup -C",
            RebaseAction::Edit => "Edit",
            RebaseAction::Drop => "Drop",
        }
    }
}

/// One commit of an interactive rebase, in the order the steps are applied (oldest first).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanStep {
    pub hash: String,
    pub action: RebaseAction,
    /// The new message of a reworded commit; ignored for the other actions.
    pub message: Option<String>,
    /// A shell command run once this commit is applied (`exec`), as git runs it: a failure
    /// stops the rebase there.
    #[serde(default)]
    pub exec: Option<String>,
}

impl RebaseAction {
    /// Squash and fixup combine a commit with the one applied before it.
    pub fn melds(self) -> bool {
        matches!(
            self,
            RebaseAction::Squash | RebaseAction::Fixup | RebaseAction::FixupUseMessage
        )
    }
}

/// How an interactive rebase that ran without an error ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebaseOutcome {
    /// Done; `moved` are the branches stacked on its commits that moved with them
    /// (`update-ref`), sorted.
    Finished { moved: Vec<String> },
    /// Stopped at an `edit` step: the commit (short hash) can be amended, then continued.
    StoppedToEdit(String),
}

/// Where the steps are replayed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebaseTarget {
    /// On top of HEAD: an interactive cherry-pick.
    OntoHead,
    /// The current branch rewritten from `base` (exclusive), or from its root commit.
    Branch { base: Option<String> },
    /// `branch`, checked out, replayed onto another branch, `git rebase -i <onto>`: its commits
    /// `onto` lacks ([`onto_rebase_plan`]) on top of `tip`, the commit `onto` (a local or remote
    /// branch, named for the messages) pointed at when the plan was read.
    Onto {
        branch: String,
        onto: String,
        tip: String,
    },
}

/// A commit listed in the interactive rebase editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanCommit {
    pub hash: String,
    pub author: String,
    pub email: String,
    pub date: i64,
    /// The full message: subject and body.
    pub message: String,
}

impl PlanCommit {
    pub fn subject(&self) -> &str {
        self.message.lines().next().unwrap_or("")
    }
}

const RECORD: char = '\u{1e}';
const PLAN_FORMAT: &str = "--format=%H%x00%P%x00%an%x00%ae%x00%at%x00%B%x1e";
/// [`PLAN_FORMAT`] after the `--cherry-mark` mark of each commit (`=` for one already applied).
const MARKED_PLAN_FORMAT: &str = "--format=%m%x00%H%x00%P%x00%an%x00%ae%x00%at%x00%B%x1e";

/// Reads commits printed with `PLAN_FORMAT`, refusing merge commits: they cannot be picked or
/// replayed from a flat todo list.
fn parse_plan_commits(output: &str) -> AppResult<Vec<PlanCommit>> {
    let commits = parse_plan_records(output)?;
    if let Some((merge, _)) = commits.iter().find(|(_, parents)| *parents > 1) {
        return Err(AppError::GitError(format!(
            "Commit {} is a merge; merges cannot be replayed in an interactive rebase.",
            &merge.hash[..7.min(merge.hash.len())]
        )));
    }
    Ok(commits.into_iter().map(|(commit, _)| commit).collect())
}

/// Reads commits printed with `PLAN_FORMAT`, each with how many parents it has.
fn parse_plan_records(output: &str) -> AppResult<Vec<(PlanCommit, usize)>> {
    let mut commits = Vec::new();
    for record in output.split(RECORD) {
        let record = record.trim_start_matches('\n');
        if record.is_empty() {
            continue;
        }
        let fields: Vec<&str> = record.splitn(6, '\0').collect();
        let [hash, parents, author, email, date, message] = fields[..] else {
            return Err(AppError::GitError(format!(
                "Could not read commit: {record}"
            )));
        };
        commits.push((
            PlanCommit {
                hash: hash.to_string(),
                author: author.to_string(),
                email: email.to_string(),
                date: date.trim().parse().unwrap_or(0),
                message: message.trim_end().to_string(),
            },
            parents.split_whitespace().count(),
        ));
    }
    Ok(commits)
}

/// The commits of an interactive cherry-pick, oldest first. Four git commands whatever the
/// number of commits, each reading them from its standard input: a selection can hold thousands
/// of commits, and on Windows a command line holds 32,767 characters.
pub fn cherry_pick_plan(root: &str, hashes: &[String]) -> AppResult<Vec<PlanCommit>> {
    if hashes.is_empty() {
        return Ok(Vec::new());
    }
    let full = resolve_commits(root, hashes)?;
    // Parents before children, which commit dates alone do not guarantee; commits HEAD already
    // contains are not walked and follow by date.
    let walk = stdin_lines(full.iter().map(String::as_str).chain(["^HEAD"]));
    let mut sorted: Vec<String> = git_exec_stdin(
        root,
        &["rev-list", "--topo-order", "--reverse", "--stdin"],
        &walk,
    )
    .unwrap_or_default()
    .lines()
    .map(|line| line.trim().to_string())
    .filter(|hash| full.contains(hash))
    .collect();
    let by_date = git_exec_stdin(
        root,
        &["rev-list", "--no-walk=sorted", "--reverse", "--stdin"],
        &stdin_lines(full.iter().map(String::as_str)),
    )?;
    for hash in by_date.lines().map(str::trim) {
        if !hash.is_empty() && !sorted.iter().any(|known| known == hash) {
            sorted.push(hash.to_string());
        }
    }
    let output = git_exec_stdin(
        root,
        &[
            "log",
            "--no-walk=unsorted",
            "--encoding=UTF-8",
            PLAN_FORMAT,
            "--stdin",
        ],
        &stdin_lines(sorted.iter().map(String::as_str)),
    )?;
    parse_plan_commits(&output)
}

/// One revision per line, for a git command that reads them with `--stdin`.
pub(crate) fn stdin_lines<'a>(revisions: impl IntoIterator<Item = &'a str>) -> String {
    let mut lines = String::new();
    for revision in revisions {
        lines.push_str(revision);
        lines.push('\n');
    }
    lines
}

/// The full hash of the commit each of `hashes` names, in their order, in one git command
/// (`git cat-file --batch-check`, which takes them on its standard input). Refused with the first
/// that names no commit.
fn resolve_commits(root: &str, hashes: &[String]) -> AppResult<Vec<String>> {
    if let Some(hash) = hashes
        .iter()
        .find(|hash| hash.is_empty() || hash.contains(['\n', '\r']))
    {
        return Err(AppError::GitError(format!("'{hash}' is not a commit.")));
    }
    let input: String = hashes
        .iter()
        .map(|hash| format!("{hash}^{{commit}}\n"))
        .collect();
    let output = git_exec_stdin(
        root,
        &["cat-file", "--batch-check=%(objectname) %(objecttype)"],
        &input,
    )?;
    let answers: Vec<&str> = output.lines().collect();
    hashes
        .iter()
        .enumerate()
        .map(
            |(n, hash)| match answers.get(n).and_then(|a| a.split_once(' ')) {
                Some((full, "commit")) => Ok(full.to_string()),
                _ => Err(AppError::GitError(format!(
                    "'{hash}' is not a commit of this repository."
                ))),
            },
        )
        .collect()
}

/// The commit before `oldest`, which a rebase of it and what follows starts from; `None` when it is
/// the first of the repository (`--root`). Refused where a shallow clone's history stops
/// ([`crate::ops::history_stops_at`]), and when it can't be read: neither is a first commit.
fn base_of(root: &str, oldest: &str) -> AppResult<Option<String>> {
    let parents = git_exec(
        root,
        &[
            "log",
            "-1",
            "--no-show-signature",
            "--format=%P",
            oldest,
            "--",
        ],
    )?;
    if let Some(base) = parents.split_whitespace().next() {
        return Ok(Some(base.to_string()));
    }
    match crate::ops::history_stops_at(root, [oldest])? {
        Some(why) => Err(AppError::Refused(why.replacen('c', "C", 1))),
        None => Ok(None),
    }
}

/// The base and commits of an interactive rebase of the current branch that reaches back to the
/// oldest of `hashes`: every commit from it to HEAD, oldest first. The base is its parent, or
/// `None` when it is the root commit.
pub fn branch_rebase_plan(
    root: &str,
    hashes: &[String],
) -> AppResult<(Option<String>, Vec<PlanCommit>)> {
    let branch = current_branch(root)?;
    let head = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
    let mut oldest: Option<String> = None;
    let mut oldest_depth = 0usize;
    for hash in hashes {
        if git_exec(root, &["merge-base", "--is-ancestor", hash, &head]).is_err() {
            return Err(AppError::GitError(format!(
                "Commit {} is not part of '{branch}', so it cannot be rebased from here.",
                &hash[..7.min(hash.len())]
            )));
        }
        let depth = git_exec(root, &["rev-list", "--count", &format!("{hash}..HEAD")])?
            .trim()
            .parse()
            .unwrap_or(0);
        if oldest.is_none() || depth > oldest_depth {
            oldest = Some(hash.clone());
            oldest_depth = depth;
        }
    }
    let oldest = oldest.ok_or_else(|| AppError::General("No commit selected.".to_string()))?;
    let base = base_of(root, &oldest)?;
    let range = match &base {
        Some(base) => format!("{base}..HEAD"),
        None => "HEAD".to_string(),
    };
    let output = git_exec(
        root,
        &[
            "log",
            "--reverse",
            "--topo-order",
            "--encoding=UTF-8",
            PLAN_FORMAT,
            &range,
        ],
    )?;
    Ok((base, parse_plan_commits(&output)?))
}

/// The plan of an interactive rebase of a branch onto another one ([`onto_rebase_plan`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OntoPlan {
    /// The commit the other branch points at: where the commits go.
    pub tip: String,
    /// The commits of the branch the other one lacks, oldest first, as `git rebase -i <onto>`
    /// lists them.
    pub commits: Vec<PlanCommit>,
    /// The oldest commit the rebase takes off the branch, listed or not (one whose change the
    /// other branch has, a merge of it): whether it is on a remote says a force push is to come.
    pub oldest: String,
}

/// The commits `git rebase -i <onto>` would list for `branch`, oldest first, read without checking
/// `branch` out (git checks it out first, `git rebase -i <onto> <branch>`): see
/// [`onto_commits`]. Refused, as git refuses it, when `branch` is checked out in another
/// worktree; refused before the editor opens with nothing to replay, a merge bringing commits
/// `onto` lacks, or an operation in progress. A handful of git commands, whatever the branch.
pub fn onto_rebase_plan(root: &str, branch: &str, onto: &str) -> AppResult<OntoPlan> {
    crate::ops::not_an_option(branch, "branch")?;
    crate::ops::not_an_option(onto, "reference")?;
    if crate::git::gitdir::detect_operation(Path::new(root)).is_some() {
        return Err(AppError::Refused(
            "Finish or abort the operation in progress first.".to_string(),
        ));
    }
    if let Some(why) = checked_out_elsewhere(root, branch)? {
        return Err(AppError::Refused(why));
    }
    let tip = branch_tip(root, onto)?
        .ok_or_else(|| AppError::Refused(format!("'{onto}' does not exist.")))?;
    let (commits, oldest) = onto_commits(root, &tip, branch, onto)?;
    let Some(oldest) = oldest.filter(|_| !commits.is_empty()) else {
        return Err(AppError::Refused(format!(
            "Nothing to rebase: '{onto}' already has every commit of '{branch}'."
        )));
    };
    Ok(OntoPlan {
        tip,
        commits,
        oldest,
    })
}

/// The commit branch `name` points at: the local branch of that name, else the remote branch,
/// as the menus name them (a tag of the same name, which `rev-parse` would take first, is not
/// it: [`crate::ops::branch_ref`]), else whatever `name` is. `None` when there is none.
fn branch_tip(root: &str, name: &str) -> AppResult<Option<String>> {
    let wanted = crate::ops::branch_ref(root, name).unwrap_or_else(|| name.to_string());
    Ok(git_exec(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{wanted}^{{commit}}"),
        ],
    )
    .ok()
    .map(|hash| hash.trim().to_string())
    .filter(|hash| !hash.is_empty()))
}

/// The commits of `branch` that `git rebase -i <tip>` lists, oldest first, as git's sequencer
/// makes its todo: those `tip` lacks, without merges (git flattens them), less those whose change
/// `tip` already has (`--cherry-mark`, "skipped previously applied commit") unless they are empty,
/// which git keeps whatever their patch id. A merge bringing commits `tip` lacks is refused:
/// flattened, they would be replayed on the branch, and a merge resolved by hand lost. One that
/// only brings what `tip` has (`onto` merged into the branch) loses nothing and is left out.
/// With the oldest commit the rebase takes off the branch.
fn onto_commits(
    root: &str,
    tip: &str,
    branch: &str,
    onto: &str,
) -> AppResult<(Vec<PlanCommit>, Option<String>)> {
    let only_here = format!("{tip}..refs/heads/{branch}");
    let lacking = git_exec(
        root,
        &["rev-list", "--topo-order", "--parents", &only_here, "--"],
    )?;
    let lacking: Vec<Vec<&str>> = lacking
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .filter(|hashes| !hashes.is_empty())
        .collect();
    let lacked: std::collections::HashSet<&str> = lacking.iter().map(|hashes| hashes[0]).collect();
    if let Some(merge) = lacking
        .iter()
        .find(|hashes| hashes.len() > 2 && hashes[2..].iter().any(|p| lacked.contains(p)))
    {
        return Err(AppError::Refused(format!(
            "Commit {} is a merge bringing commits '{onto}' lacks: an interactive rebase would flatten it. Merge '{onto}' instead, or rebase from a commit after the merge.",
            short(merge[0])
        )));
    }
    let oldest = lacking.last().map(|hashes| hashes[0].to_string());
    let symmetric = format!("{tip}...refs/heads/{branch}");
    let output = git_exec(
        root,
        &[
            "log",
            "--reverse",
            "--topo-order",
            "--cherry-mark",
            "--right-only",
            "--no-merges",
            "--encoding=UTF-8",
            MARKED_PLAN_FORMAT,
            &symmetric,
            "--",
        ],
    )?;
    let mut marks = Vec::new();
    let mut records = String::new();
    for record in output.split(RECORD) {
        let record = record.trim_start_matches('\n');
        if record.is_empty() {
            continue;
        }
        let (mark, rest) = record.split_once('\0').unwrap_or(("", record));
        marks.push(mark == "=");
        records.push_str(rest);
        records.push(RECORD);
    }
    let commits = parse_plan_commits(&records)?;
    let applied: Vec<&str> = commits
        .iter()
        .zip(&marks)
        .filter(|(_, applied)| **applied)
        .map(|(commit, _)| commit.hash.as_str())
        .collect();
    let empty = empty_commits(root, &applied)?;
    let commits = commits
        .into_iter()
        .zip(marks)
        .filter(|(commit, applied)| !applied || empty.contains(&commit.hash))
        .map(|(commit, _)| commit)
        .collect();
    Ok((commits, oldest))
}

/// The commits of `hashes` that change nothing (the tree of their parent): git keeps those in a
/// rebase, whatever their patch id says. One git command, none without commits; the hashes go on
/// its standard input, as a rebase onto a branch that already has hundreds of them lists them
/// all (41 characters each: from about 800, too long for a Windows command line).
fn empty_commits(root: &str, hashes: &[&str]) -> AppResult<std::collections::HashSet<String>> {
    let mut empty = std::collections::HashSet::new();
    if hashes.is_empty() {
        return Ok(empty);
    }
    let args = [
        "log",
        "--no-walk=unsorted",
        "--format=%x01%H",
        "--shortstat",
        "--ignore-submodules=none",
        "--no-ext-diff",
        "--no-textconv",
        "--stdin",
        "--",
    ];
    let output = git_exec_stdin(root, &args, &stdin_lines(hashes.iter().copied()))?;
    for block in output.split('\u{1}') {
        let mut lines = block.lines();
        let Some(hash) = lines.next().map(str::trim).filter(|h| !h.is_empty()) else {
            continue;
        };
        if !lines.any(|line| line.contains("changed")) {
            empty.insert(hash.to_string());
        }
    }
    Ok(empty)
}

/// Why `branch` can't be rebased here when it is checked out in another worktree, or held there
/// by a rebase or a bisect (HEAD detached there: `%(worktreepath)` leaves it out): git refuses
/// to check it out here, and so to rebase it.
fn checked_out_elsewhere(root: &str, branch: &str) -> AppResult<Option<String>> {
    let output = git_exec(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(HEAD)%00%(worktreepath)",
            &format!("refs/heads/{branch}"),
        ],
    )?;
    let wanted = format!("refs/heads/{branch}");
    let Some((head, folder)) = output
        .lines()
        .filter_map(|line| line.split_once('\0'))
        .find(|(reference, _)| *reference == wanted)
        .and_then(|(_, rest)| rest.split_once('\0'))
    else {
        return Err(AppError::Refused(format!("'{branch}' does not exist.")));
    };
    if head != "*" && !folder.trim().is_empty() {
        return Ok(Some(format!(
            "'{branch}' is checked out in the worktree at '{}': rebase it there.",
            folder.trim()
        )));
    }
    // A branch a rebase's `update-refs` holds is checked out and rebased here as git does it.
    Ok(crate::repo::held_branches(root)
        .remove(&wanted)
        .filter(|(_, by, here)| !here && by.refuses_checkout())
        .map(|(folder, by, _)| {
            format!(
                "'{branch}' is {} in the worktree at '{folder}': finish the {} there to rebase it.",
                by.being(),
                by.operation()
            )
        }))
}

/// Why `steps` can't be replayed when one of them is the commit a shallow clone's history stops at
/// ([`crate::ops::history_stops_at`]): git would replay it as a first commit, with every file it has.
/// Dropping it is fine onto another commit (its files are there already), and cuts the history of the
/// branch itself.
fn replays_where_history_stops(
    root: &str,
    target: &RebaseTarget,
    steps: &[PlanStep],
) -> AppResult<Option<String>> {
    let of_the_branch = matches!(target, RebaseTarget::Branch { .. });
    crate::ops::history_stops_at(
        root,
        steps
            .iter()
            .filter(|step| of_the_branch || step.action != RebaseAction::Drop)
            .map(|step| step.hash.as_str()),
    )
}

/// Why a plan of `branch` onto `tip` no longer fits, if it does not: an operation started since,
/// `onto` moved (a fetch, a commit) or gone, or the commits to replay are no longer exactly the
/// plan's. Read from `branch`'s ref, so it holds before `branch` is checked out too.
pub fn onto_plan_out_of_date(
    root: &str,
    target: &RebaseTarget,
    steps: &[PlanStep],
) -> AppResult<Option<String>> {
    let RebaseTarget::Onto { branch, onto, tip } = target else {
        return Ok(None);
    };
    crate::ops::not_an_option(onto, "reference")?;
    crate::ops::not_an_option(branch, "branch")?;
    if crate::git::gitdir::detect_operation(Path::new(root)).is_some() {
        return Ok(Some(
            "Finish or abort the operation in progress first.".to_string(),
        ));
    }
    match branch_tip(root, onto)? {
        None => {
            return Ok(Some(format!(
                "'{onto}' no longer exists. Open the editor again."
            )));
        }
        Some(now) if now != *tip => {
            return Ok(Some(format!(
                "'{onto}' moved since this plan was made. Open the editor again."
            )));
        }
        Some(_) => {}
    }
    let (commits, _) = match onto_commits(root, tip, branch, onto) {
        Ok(read) => read,
        Err(AppError::Refused(why)) => return Ok(Some(why)),
        Err(error) => return Err(error),
    };
    // Said here too, before `branch` is checked out.
    if let Some(why) = replays_where_history_stops(root, target, steps)? {
        return Ok(Some(format!("Nothing was changed: {why}")));
    }
    Ok(commits_out_of_plan(
        commits.into_iter().map(|commit| commit.hash),
        steps,
    ))
}

fn current_branch(root: &str) -> AppResult<String> {
    crate::ops::current_branch_name(root)
        .ok_or_else(|| AppError::GitError("Check out a branch to rebase it.".to_string()))
}

/// What the reflog entries of a drop are named (`GIT_REFLOG_ACTION`): `ctrlgit-drop (finish): …`
/// after a rebase, `ctrlgit-drop: updating HEAD` after a reset. Undo knows a drop by it and puts
/// the branch back where it was (`ops::undo`).
pub const DROP_REFLOG_ACTION: &str = "ctrlgit-drop";

/// In the Git directory once a drop's rebase stopped (in git's own `rebase-merge` folder, which
/// git removes when the rebase ends or is aborted, from CtrlGit or a terminal), holding the tip it
/// started from and its base: the operation panel says it is a drop, and its continue keeps the
/// drop's reflog name, while git's `rebase-merge/orig-head` and `onto` are those
/// ([`is_drop_in_progress`]).
pub const DROP_MARKER: &str = "rebase-merge/ctrlgit-drop";

/// In the Git directory once a cherry-pick of the graph stopped (the `git rebase -i HEAD` of
/// [`RebaseTarget::OntoHead`], decision D27), in git's own `rebase-merge` folder as
/// [`DROP_MARKER`], holding the tip it started from: the window calls the stop a cherry-pick
/// while git sees a rebase ([`is_cherry_pick_in_progress`]).
pub const CHERRY_PICK_MARKER: &str = "rebase-merge/ctrlgit-cherry-pick";

/// The command of the `exec` line that gives a reworded commit its new message, before the
/// message file's path. `--no-verify` skips `pre-commit` and `commit-msg`, as git's own `reword`
/// does not run `pre-commit`; `prepare-commit-msg` still runs, as for `git commit -F`.
pub(crate) const REWORD_EXEC: &str = "GIT_REFLOG_ACTION='rebase (reword)' git commit --amend --allow-empty --cleanup=whitespace --no-verify -F ";

/// The same, as CtrlGit up to 0.35 wrote it: a rebase it began may still be stopped. The reflog
/// then read `commit (amend)`, as an amend made by hand.
pub(crate) const REWORD_EXEC_BEFORE: &str =
    "git commit --amend --allow-empty --cleanup=whitespace --no-verify -F ";

/// The file of the message in `line` of a todo list, when the whole of it is what [`build_todo`]
/// writes for a reword: [`REWORD_EXEC`], then the quoted path of a `message-<n>`, and nothing else.
fn reword_file(line: &str) -> Option<PathBuf> {
    // `x` once git wrote the list again (`--edit-todo` with `rebase.abbreviateCommands`).
    let line = line.trim();
    let command = line
        .strip_prefix("exec ")
        .or_else(|| line.strip_prefix("x "))?;
    let quoted = command
        .strip_prefix(REWORD_EXEC)
        .or_else(|| command.strip_prefix(REWORD_EXEC_BEFORE))?;
    let path = quoted.strip_prefix('\'')?.strip_suffix('\'')?;
    let path = PathBuf::from(path.replace(r"'\''", "'"));
    let number = path.file_name()?.to_str()?.strip_prefix("message-")?;
    let is_number = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit());
    // Quoted again it is the same: no quote in it ends the path for the shell.
    (is_number && shell_quote(&path) == quoted).then_some(path)
}

/// The lines CtrlGit wrote for the rewords of the rebase in progress in a Git directory.
pub(crate) struct OwnRewords {
    /// The folder of their messages, when it is one and no link.
    folder: Option<PathBuf>,
    /// The folder a line named last, and whether it is that one: they all name the same.
    named: std::cell::RefCell<Option<(PathBuf, bool)>>,
}

impl OwnRewords {
    pub(crate) fn of(git_dir: &Path) -> Self {
        let folder = git_dir.join("ctrlgit-rebase");
        let is_folder = std::fs::symlink_metadata(&folder).is_ok_and(|meta| meta.is_dir());
        Self {
            folder: is_folder.then(|| folder.canonicalize().ok()).flatten(),
            named: std::cell::RefCell::new(None),
        }
    }

    /// [`reword_file`] of `line` when CtrlGit wrote it for this rebase: a file, no link, in the folder
    /// of its messages.
    pub(crate) fn file_of(&self, line: &str) -> Option<PathBuf> {
        let folder = self.folder.as_deref()?;
        let path = reword_file(line)?;
        let dir = path.parent()?;
        let mut named = self.named.borrow_mut();
        let ours = match &*named {
            Some((last, ours)) if last == dir => *ours,
            _ => {
                let ours = dir.canonicalize().is_ok_and(|dir| dir == folder);
                *named = Some((dir.to_path_buf(), ours));
                ours
            }
        };
        let is_file = std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file());
        (ours && is_file).then_some(path)
    }
}

/// The reflog action of the rebase in progress in `root` when it is a drop's
/// ([`is_drop_in_progress`]), for the `git rebase --continue` or `--skip` that finishes it: its
/// `(finish)` entry is then a drop's, which Undo knows.
pub(crate) fn drop_reflog_action(root: &str) -> Option<(&'static str, &'static str)> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    is_drop_in_progress(&git_dir).then_some(("GIT_REFLOG_ACTION", DROP_REFLOG_ACTION))
}

/// The rebase whose `rebase-merge` folder is `rebase_dir` stopped right after the `exec` line of
/// a reword of CtrlGit's (a `prepare-commit-msg` hook refused the amend, or left a file changed):
/// that line, and the file holding the new message. From the files alone, no git call.
fn stopped_at_reword(rebase_dir: &Path) -> Option<(String, PathBuf)> {
    let done = crate::git::gitdir::list_text(&rebase_dir.join("done")).ok()?;
    let last = done
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())?
        .trim();
    // *Continue* writes the message there.
    let path = OwnRewords::of(rebase_dir.parent()?).file_of(last)?;
    Some((last.to_string(), path))
}

/// [`stopped_at_reword`] when its amend did not happen: HEAD is still the commit the `pick`
/// before the `exec` made — the picked commit's message, author and author date. Not when the
/// amend went through (a hook that changed the message and left a file changed), nor once the
/// user committed or amended at the stop: their own commit is never renamed. One git call, only
/// while the rebase stands right after such a line.
pub(crate) fn failed_reword(root: &str, rebase_dir: &Path) -> Option<(String, PathBuf)> {
    let (line, path) = stopped_at_reword(rebase_dir)?;
    let done = crate::git::gitdir::list_text(&rebase_dir.join("done")).ok()?;
    let mut lines = done
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .rev();
    lines.next()?;
    let mut pick = lines.next()?.split_whitespace();
    if !matches!(pick.next(), Some("pick" | "p")) {
        return None;
    }
    let picked = pick
        .next()
        .filter(|id| crate::git::gitdir::is_id_of_a_list(id))?;
    let shown = git_exec(
        root,
        &[
            "show",
            "-s",
            "--format=%an%x00%ae%x00%ad%x00%B%x1e",
            "HEAD",
            picked,
            "--",
        ],
    )
    .ok()?;
    let commits: Vec<&str> = shown
        .split('\u{1e}')
        .map(str::trim)
        .filter(|commit| !commit.is_empty())
        .collect();
    // One record: HEAD is the picked commit itself (a pick fast-forwarded), which git shows once.
    let unchanged = match commits[..] {
        [_] => true,
        [head, picked] => head == picked,
        _ => false,
    };
    unchanged.then_some((line, path))
}

/// A reword whose `exec` line failed (a `prepare-commit-msg` hook refused the amend) left the
/// commit with its old message, and git goes on *after* the `exec` on continue: the new message
/// would be lost. The line goes back to the top of the todo list, as
/// `--reschedule-failed-exec` does, so continuing gives the commit its new message (without
/// hooks when continued so). Only CtrlGit's own reword line, and only while its amend has not
/// happened ([`failed_reword`]); a command the user added is left as git leaves it.
pub(crate) fn reschedule_failed_reword(root: &str, rebase_dir: &Path) -> AppResult<()> {
    let Some((line, _)) = failed_reword(root, rebase_dir) else {
        return Ok(());
    };
    let todo_path = rebase_dir.join("git-rebase-todo");
    let Some(todo) = crate::ops::list_to_change(&todo_path) else {
        return Ok(());
    };
    if todo.lines().next().map(str::trim) == Some(line.as_str()) {
        return Ok(());
    }
    crate::ops::write_the_list(&todo_path, &format!("{line}\n{todo}"))
}

/// The reword of a commit that does not go on the branch goes with it: its `exec` line, next on the
/// todo list, would amend the commit before, one the plan never named (a commit of the branch
/// rebased onto, maybe pushed). Called before a *Skip*, and before a *Continue* with nothing staged,
/// which git takes for a commit dropped. Not when the commit is there already, committed by hand at
/// the stop or by git, stopped (*Cancel*) before the `exec`; nor for a command of the user's own.
pub(crate) fn drop_the_reword_of_a_commit_left_out(root: &str, rebase_dir: &Path) -> AppResult<()> {
    let read =
        |name: &str| crate::git::gitdir::list_text(&rebase_dir.join(name)).unwrap_or_default();
    let done = read("done");
    let stopped = done.lines().map(str::trim).rfind(|line| !line.is_empty());
    if !stopped.is_some_and(|line| line.starts_with("pick ") || line.starts_with("p ")) {
        return Ok(());
    }
    let todo = read("git-rebase-todo");
    let Some(line) = todo
        .split_inclusive('\n')
        .find(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
    else {
        return Ok(());
    };
    let ours = reword_file(line).is_some();
    if !ours
        || crate::ops::stopped_commit_is_head(root, rebase_dir)
        || crate::ops::last_pick_is_made(root, rebase_dir)
    {
        return Ok(());
    }
    crate::ops::write_the_list(
        &rebase_dir.join("git-rebase-todo"),
        &todo.replacen(line, "", 1),
    )
}

/// What dropping some commits of the current branch does, read before asking: what the
/// confirmation says, and the steps [`drop_commits`] runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropPlan {
    pub branch: String,
    /// The commit the branch was on when the plan was read: [`drop_planned`] runs only on it.
    pub head: String,
    /// The parent of the oldest commit dropped; `None` when that is the root commit.
    pub base: Option<String>,
    /// The commits dropped, oldest first.
    pub dropped: Vec<PlanCommit>,
    /// The commits after the oldest one dropped that stay: they are replayed and get new ids.
    pub rewritten: usize,
    /// The oldest commit dropped is already on a remote branch: the branch will need a force push.
    pub published: bool,
    /// Every commit from the base to HEAD, oldest first: Drop or Pick.
    pub steps: Vec<PlanStep>,
}

impl DropPlan {
    /// Every commit from the base to HEAD is dropped: nothing is replayed, the branch is reset
    /// to the base (`git reset --keep`).
    pub fn resets(&self) -> bool {
        self.rewritten == 0
    }
}

fn short(hash: &str) -> &str {
    &hash[..7.min(hash.len())]
}

/// Commands with one argument per selected commit run in pieces of this many: a range selected
/// with Shift+click can hold thousands, and a command line has 32,767 characters on Windows.
const COMMITS_PER_COMMAND: usize = 200;

/// `git merge-base --octopus` of `commits`, which has no `--stdin`: in pieces of
/// [`COMMITS_PER_COMMAND`], then of theirs. Empty without commits.
pub(crate) fn octopus_merge_base(root: &str, commits: &[String]) -> AppResult<String> {
    let mut bases = commits.to_vec();
    while bases.len() > 1 {
        bases = bases
            .chunks(COMMITS_PER_COMMAND)
            .map(|chunk| {
                if chunk.len() == 1 {
                    return Ok(chunk[0].clone());
                }
                let mut octopus = vec!["merge-base", "--octopus"];
                octopus.extend(chunk.iter().map(String::as_str));
                Ok(git_exec(root, &octopus)?.trim().to_string())
            })
            .collect::<AppResult<Vec<String>>>()?;
    }
    Ok(bases.pop().unwrap_or_default())
}

/// What dropping `hashes` from the current branch would do, or why it can't: a commit not on the
/// branch, a merge among them or after them (a flat rebase would flatten it, losing what it
/// resolved; see `docs/reviews/GIT_SEMANTICS_AUDIT.md`), every commit of the branch, detached
/// HEAD, an operation in progress. A handful of git commands, whatever the number of commits.
pub fn drop_plan(root: &str, hashes: &[String]) -> AppResult<DropPlan> {
    if hashes.is_empty() {
        return Err(AppError::Refused("No commit is selected.".to_string()));
    }
    if let Some(hash) = hashes
        .iter()
        .find(|hash| hash.len() < 4 || !hash.chars().all(|c| c.is_ascii_hexdigit()))
    {
        return Err(AppError::Refused(format!("'{hash}' is not a commit id.")));
    }
    if let Some(operation) = crate::git::gitdir::detect_operation(Path::new(root)) {
        return Err(AppError::Refused(format!(
            "A {operation} is in progress: finish or abort it before dropping commits."
        )));
    }
    // Files in conflict with nothing in progress (a stash applied in conflict): git would refuse
    // the drop only after the question, `--autostash` or `reset --keep` failing on them (code
    // review of 2026-11-25, M7). Read in process when possible.
    if !crate::ops::get_unresolved_conflict_paths(root)?.is_empty() {
        return Err(AppError::Refused(
            "Some files are in conflict: resolve or undo the conflicts first, then drop the commits."
                .to_string(),
        ));
    }
    let branch = current_branch(root)
        .map_err(|_| AppError::Refused("Check out a branch to drop commits from it.".into()))?;
    let head = git_exec(root, &["rev-parse", "HEAD"])?.trim().to_string();
    let mut selected: Vec<String> = Vec::new();
    let mut known = std::collections::HashSet::new();
    for chunk in hashes.chunks(COMMITS_PER_COMMAND) {
        let mut resolve = vec!["rev-parse".to_string()];
        resolve.extend(chunk.iter().map(|hash| format!("{hash}^{{commit}}")));
        let resolve: Vec<&str> = resolve.iter().map(String::as_str).collect();
        for hash in git_exec(root, &resolve)?.lines().map(str::trim) {
            if !hash.is_empty() && known.insert(hash.to_string()) {
                selected.push(hash.to_string());
            }
        }
    }
    // Reachable from a selected commit and not from HEAD: a selected commit off the branch.
    for chunk in selected.chunks(COMMITS_PER_COMMAND) {
        let mut off = vec!["rev-list"];
        off.extend(chunk.iter().map(String::as_str));
        off.extend(["--not", "HEAD", "--"]);
        let off_branch = git_exec(root, &off)?;
        if let Some(hash) = off_branch
            .lines()
            .map(str::trim)
            .find(|hash| known.contains(*hash))
        {
            return Err(AppError::Refused(format!(
                "Commit {} is not part of '{branch}', so it cannot be dropped from here.",
                short(hash)
            )));
        }
    }
    // On a straight line the common ancestor of the selection is its oldest commit; otherwise
    // a merge joins them, which the range read below finds.
    let oldest = octopus_merge_base(root, &selected)?;
    let base = base_of(root, &oldest)?;
    let range = match &base {
        Some(base) => format!("{base}..HEAD"),
        None => "HEAD".to_string(),
    };
    let commits = parse_plan_records(&git_exec(
        root,
        &[
            "log",
            "--reverse",
            "--topo-order",
            "--encoding=UTF-8",
            PLAN_FORMAT,
            &range,
        ],
    )?)?;
    let is_selected = |hash: &str| known.contains(hash);
    if let Some((merge, _)) = commits.iter().find(|(_, parents)| *parents > 1) {
        return Err(AppError::Refused(if is_selected(&merge.hash) {
            format!(
                "Commit {} is a merge: dropping a merge is not offered. Revert it instead, which undoes what it brought and keeps the history.",
                short(&merge.hash)
            )
        } else {
            format!(
                "Commit {} after the commits to drop is a merge: dropping them would replay it and could change what it resolved. Revert them instead, which keeps the history.",
                short(&merge.hash)
            )
        }));
    }
    let in_range: std::collections::HashSet<&str> = commits
        .iter()
        .map(|(commit, _)| commit.hash.as_str())
        .collect();
    if let Some(missing) = selected
        .iter()
        .find(|hash| !in_range.contains(hash.as_str()))
    {
        return Err(AppError::Refused(format!(
            "Commit {} is not part of '{branch}', so it cannot be dropped from here.",
            short(missing)
        )));
    }
    let dropped: Vec<PlanCommit> = commits
        .iter()
        .filter(|(commit, _)| is_selected(&commit.hash))
        .map(|(commit, _)| commit.clone())
        .collect();
    let rewritten = commits.len() - dropped.len();
    if base.is_none() && rewritten == 0 {
        return Err(AppError::Refused(format!(
            "Dropping every commit of '{branch}' would leave it with none."
        )));
    }
    let steps = commits
        .iter()
        .map(|(commit, _)| PlanStep {
            hash: commit.hash.clone(),
            action: if is_selected(&commit.hash) {
                RebaseAction::Drop
            } else {
                RebaseAction::Pick
            },
            message: None,
            exec: None,
        })
        .collect();
    let published = !git_exec(root, &["branch", "-r", "--contains", &oldest])
        .unwrap_or_default()
        .trim()
        .is_empty();
    Ok(DropPlan {
        branch,
        head,
        base,
        dropped,
        rewritten,
        published,
        steps,
    })
}

/// Drops `hashes` from the current branch, as `git rebase -i` with `drop` on their lines does:
/// the commits after them are replayed (uncommitted changes stashed meanwhile, `--autostash`),
/// and a conflict stops the rebase there, in progress, like any other. When they are every
/// commit from the oldest of them to HEAD nothing is replayed: `git reset --keep` to its parent,
/// which keeps uncommitted changes and refuses when the files they touch would be lost. Refused
/// as [`drop_plan`] says. The reflog entries are named [`DROP_REFLOG_ACTION`], so Undo puts the
/// branch back.
pub fn drop_commits(root: &str, hashes: &[String]) -> AppResult<RebaseOutcome> {
    run_drop(root, &drop_plan(root, hashes)?)
}

/// [`drop_commits`] of the commits `plan` drops, refused when the branch checked out or its tip
/// changed since the plan was read (the question the user answered named them): a checkout or a
/// commit made meanwhile, in a terminal, say.
pub fn drop_planned(root: &str, plan: &DropPlan) -> AppResult<RebaseOutcome> {
    let hashes: Vec<String> = plan
        .dropped
        .iter()
        .map(|commit| commit.hash.clone())
        .collect();
    let now = drop_plan(root, &hashes)?;
    if now.branch != plan.branch || now.head != plan.head {
        return Err(AppError::Refused(format!(
            "Nothing was dropped: '{}' changed since the question (now '{}' at {}). Ask again.",
            plan.branch,
            now.branch,
            short(&now.head)
        )));
    }
    run_drop(root, &now)
}

fn run_drop(root: &str, plan: &DropPlan) -> AppResult<RebaseOutcome> {
    crate::ops::refuse_during_an_operation(root, "drop the commits")?;
    if plan.resets() {
        let base = plan.base.as_deref().unwrap_or_default();
        let count = plan.dropped.len();
        crate::ops::checkout_step(
            root,
            &["reset", "--keep", base],
            &[("GIT_REFLOG_ACTION", DROP_REFLOG_ACTION)],
            || format!("Dropped {count} commit(s)"),
            "branch's",
            None,
        )
        .map_err(|error| match error {
            AppError::GitError(message) if keep_refused(&message) => AppError::Refused(format!(
                "Nothing was dropped: your uncommitted changes, or untracked files, are in the way of files these commits change, and the reset would lose them. Commit, stash or move them first. ({})",
                message.trim()
            )),
            other => other,
        })?;
        // The branches stacked on the dropped commits go where the rebase's `update-ref` lines
        // would take them: the base.
        let mut moved = Vec::new();
        if crate::ops::StackedBranches::read(root).moves() {
            for (hash, references) in stacked_branch_refs(root, &plan.steps)? {
                for reference in references {
                    git_exec(
                        root,
                        &[
                            "update-ref",
                            "-m",
                            DROP_REFLOG_ACTION,
                            &reference,
                            base,
                            &hash,
                        ],
                    )?;
                    moved.push(reference.trim_start_matches("refs/heads/").to_string());
                }
            }
        }
        moved.sort();
        return Ok(RebaseOutcome::Finished { moved });
    }
    run_interactive_rebase_as(
        root,
        &RebaseTarget::Branch {
            base: plan.base.clone(),
        },
        &plan.steps,
        Some(DROP_REFLOG_ACTION),
    )
}

/// Whether the rebase in progress in the Git directory `git_dir` is a drop's: [`DROP_MARKER`]
/// names the tip and the base git's `rebase-merge/orig-head` and `onto` hold (no base for a
/// drop of the root commit).
pub fn is_drop_in_progress(git_dir: &Path) -> bool {
    let read = |name: &str| crate::git::gitdir::state_text(&git_dir.join(name)).ok();
    let (Some(marker), Some(orig)) = (read(DROP_MARKER), read("rebase-merge/orig-head")) else {
        return false;
    };
    let mut lines = marker.lines().map(str::trim);
    let (head, base) = (lines.next().unwrap_or(""), lines.next().unwrap_or(""));
    !head.is_empty()
        && head == orig.trim()
        && (base.is_empty() || read("rebase-merge/onto").is_some_and(|onto| onto.trim() == base))
}

/// Whether the rebase in progress in the Git directory `git_dir` is a cherry-pick of the graph:
/// [`CHERRY_PICK_MARKER`] names the tip git's `rebase-merge/orig-head` holds (a rebase started
/// later in a terminal has its own `rebase-merge` folder, without the marker).
pub fn is_cherry_pick_in_progress(git_dir: &Path) -> bool {
    let read = |name: &str| crate::git::gitdir::state_text(&git_dir.join(name)).ok();
    let (Some(marker), Some(orig)) = (read(CHERRY_PICK_MARKER), read("rebase-merge/orig-head"))
    else {
        return false;
    };
    let head = marker.lines().next().unwrap_or("").trim();
    !head.is_empty() && head == orig.trim()
}

/// The cherry-pick of the graph in progress in `root` ([`is_cherry_pick_in_progress`]): the tip
/// it started from and the branch checked out then, `None` on a detached `HEAD`. Two small files
/// of the Git directory, no git: read before a continue or a skip, which may take them away.
pub fn cherry_pick_started_at(root: &str) -> Option<(String, Option<String>)> {
    let git_dir = crate::git::gitdir::resolve_git_dirs(Path::new(root))?.git_dir;
    if !is_cherry_pick_in_progress(&git_dir) {
        return None;
    }
    let read = |name: &str| crate::git::gitdir::state_text(&git_dir.join(name)).ok();
    let tip = crate::git::gitdir::id_in_file(&git_dir.join("rebase-merge/orig-head"))?;
    let branch = read("rebase-merge/head-name")
        .and_then(|name| name.trim().strip_prefix("refs/heads/").map(str::to_string));
    Some((tip, branch))
}

/// Whether `git reset --keep` refused because uncommitted changes are in the way ("Entry 'f' not
/// uptodate", "would be overwritten").
pub(crate) fn keep_refused(message: &str) -> bool {
    message.contains("not uptodate") || message.contains("would be overwritten")
}

/// Why `steps` cannot run, as a sentence for the editor, or `None` when they can.
pub fn validate_rebase_steps(steps: &[PlanStep], target: &RebaseTarget) -> Option<String> {
    let kept: Vec<&PlanStep> = steps
        .iter()
        .filter(|s| s.action != RebaseAction::Drop)
        .collect();
    if kept.is_empty() && *target == RebaseTarget::OntoHead {
        return Some("Every commit is dropped: there is nothing to cherry-pick.".to_string());
    }
    if kept.first().is_some_and(|step| step.action.melds()) {
        return Some(
            "The oldest commit cannot be squashed or fixed up: there is no earlier commit to combine it with."
                .to_string(),
        );
    }
    if kept.iter().any(|step| {
        step.exec
            .as_deref()
            .is_some_and(|command| command.contains(['\n', '\r']))
    }) {
        return Some("A command to run must fit on one line.".to_string());
    }
    if kept.iter().any(|step| {
        step.action == RebaseAction::Reword
            && step
                .message
                .as_deref()
                .is_none_or(|message| message.trim().is_empty())
    }) {
        return Some("A reworded commit needs a message.".to_string());
    }
    None
}

/// Quotes `path` for the POSIX shell git runs editors and `exec` lines with (Git for Windows
/// included, which also takes forward slashes).
fn shell_quote(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    format!("'{}'", path.replace('\'', r"'\''"))
}

/// The todo list for `steps`, writing each new message to a file in `message_dir` that the
/// `exec` line after its pick amends the commit with. A branch of `stacked` (commit → its
/// `refs/heads/…`) gets an `update-ref` once its commit and the fixups and squashes melded into
/// it are done, as `git rebase --update-refs` places them.
fn build_todo(
    steps: &[PlanStep],
    message_dir: &Path,
    stacked: &HashMap<String, Vec<String>>,
) -> AppResult<String> {
    let mut todo = String::new();
    let mut pending: Vec<&str> = Vec::new();
    let flush = |todo: &mut String, pending: &mut Vec<&str>| {
        for reference in pending.drain(..) {
            todo.push_str(&format!("update-ref {reference}\n"));
        }
    };
    for (index, step) in steps.iter().enumerate() {
        if !step.action.melds() {
            flush(&mut todo, &mut pending);
        }
        match step.action {
            RebaseAction::Pick => todo.push_str(&format!("pick {}\n", step.hash)),
            RebaseAction::Squash => todo.push_str(&format!("squash {}\n", step.hash)),
            RebaseAction::Fixup => todo.push_str(&format!("fixup {}\n", step.hash)),
            // git drops the `amend! <subject>` line of the message it takes.
            RebaseAction::FixupUseMessage => todo.push_str(&format!("fixup -C {}\n", step.hash)),
            RebaseAction::Edit => todo.push_str(&format!("edit {}\n", step.hash)),
            RebaseAction::Drop => todo.push_str(&format!("drop {}\n", step.hash)),
            RebaseAction::Reword => {
                let file = message_dir.join(format!("message-{index}"));
                let message = step.message.as_deref().unwrap_or("").trim();
                std::fs::write(&file, format!("{message}\n"))?;
                todo.push_str(&format!("pick {}\n", step.hash));
                todo.push_str(&format!("exec {REWORD_EXEC}{}\n", shell_quote(&file)));
            }
        }
        if step.action != RebaseAction::Drop
            && let Some(command) = step
                .exec
                .as_deref()
                .map(str::trim)
                .filter(|c| !c.is_empty())
        {
            todo.push_str(&format!("exec {command}\n"));
        }
        if let Some(references) = stacked.get(&step.hash) {
            pending.extend(references.iter().map(String::as_str));
        }
    }
    flush(&mut todo, &mut pending);
    if todo.is_empty() {
        todo.push_str("noop\n");
    }
    Ok(todo)
}

fn rebase_work_dir(root: &str) -> AppResult<PathBuf> {
    let git_dir = git_exec(root, &["rev-parse", "--absolute-git-dir"])?;
    Ok(PathBuf::from(git_dir.trim()).join("ctrlgit-rebase"))
}

/// Removes the message files of an interactive rebase once it is over (finished, aborted or
/// skipped to its end, from CtrlGit or a terminal); kept while it is still in progress, since
/// its remaining `exec` lines read them.
pub fn clean_rebase_work_dir(root: &str) {
    let Some(git_dir) =
        crate::git::gitdir::resolve_git_dirs(Path::new(root)).map(|dirs| dirs.git_dir)
    else {
        return;
    };
    let work_dir = git_dir.join("ctrlgit-rebase");
    if crate::git::gitdir::rebase_in(&git_dir) {
        return;
    }
    crate::ops::commands_ahead::forget_commands(root);
    if work_dir.exists() {
        let _ = std::fs::remove_dir_all(&work_dir);
    }
}

/// Why a plan of the current branch no longer fits it, if it does not: the commits from `base`
/// (exclusive; `None`, the whole history) to HEAD must be exactly the plan's. A commit made, pulled
/// or checked out after the plan was read is not in its todo, and git drops what a todo leaves
/// out.
fn plan_out_of_date(
    root: &str,
    base: Option<&str>,
    steps: &[PlanStep],
) -> AppResult<Option<String>> {
    let range = match base {
        Some(base) => format!("{base}..HEAD"),
        None => "HEAD".to_string(),
    };
    let on_branch = git_exec(root, &["rev-list", &range])?;
    Ok(commits_out_of_plan(
        on_branch
            .lines()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty()),
        steps,
    ))
}

/// Why `steps` are no longer exactly the commits `to_replay`, if they are not.
fn commits_out_of_plan(
    to_replay: impl Iterator<Item = String>,
    steps: &[PlanStep],
) -> Option<String> {
    let on_branch: std::collections::HashSet<String> = to_replay.collect();
    let planned: std::collections::HashSet<&str> =
        steps.iter().map(|step| step.hash.as_str()).collect();
    let unplanned = on_branch
        .iter()
        .filter(|hash| !planned.contains(hash.as_str()))
        .count();
    let gone = planned
        .iter()
        .filter(|hash| !on_branch.contains(**hash))
        .count();
    match (unplanned, gone) {
        (0, 0) => None,
        (0, _) => Some(
            "The branch changed since this plan was made: some of its commits are no longer on the branch. Open the editor again."
                .to_string(),
        ),
        (count, _) => Some(format!(
            "The branch changed since this plan was made: {count} commit(s) on it are not in the plan and would be dropped. Open the editor again."
        )),
    }
}

/// The commits HEAD has and `before` has not, newest first: those a cherry-pick from `before`
/// just made on the branch checked out. One `git rev-list`.
pub fn commits_since(root: &str, before: &str) -> AppResult<Vec<String>> {
    crate::ops::not_an_option(before, "revision")?;
    Ok(
        git_exec(root, &["rev-list", &format!("{before}..HEAD"), "--"])?
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

/// Runs `steps` as one interactive rebase. Uncommitted changes are stashed meanwhile. When a
/// commit conflicts, or a command fails, the rebase stops there, in progress, and the error
/// says so; at an `edit` step it stops without an error, as git does.
pub fn run_interactive_rebase(
    root: &str,
    target: &RebaseTarget,
    steps: &[PlanStep],
) -> AppResult<RebaseOutcome> {
    run_interactive_rebase_as(root, target, steps, None)
}

/// [`run_interactive_rebase`], its reflog entries named `reflog_action` (`GIT_REFLOG_ACTION`)
/// instead of `rebase` when given: `ctrlgit-drop (finish): …`, which Undo knows.
fn run_interactive_rebase_as(
    root: &str,
    target: &RebaseTarget,
    steps: &[PlanStep],
    reflog_action: Option<&str>,
) -> AppResult<RebaseOutcome> {
    if let Some(problem) = validate_rebase_steps(steps, target) {
        return Err(AppError::General(problem));
    }
    if crate::git::gitdir::detect_operation(Path::new(root)).is_some() {
        return Err(AppError::GitError(
            "Finish or abort the operation in progress first.".to_string(),
        ));
    }
    // Git reads the commits of the plan from a file: a command line names none of them.
    let replayed: Vec<&str> = steps.iter().map(|step| step.hash.as_str()).collect();
    crate::trust_nested::before_commits(Path::new(root), &replayed, "Nothing was changed")?;
    if let Some(why) = replays_where_history_stops(root, target, steps)? {
        return Err(AppError::Refused(format!("Nothing was changed: {why}")));
    }
    let mut args = vec!["rebase", "-i", "--autostash"];
    match target {
        RebaseTarget::OntoHead => args.push("HEAD"),
        RebaseTarget::Branch { base: Some(base) } => args.push(base),
        RebaseTarget::Branch { base: None } => args.push("--root"),
        // The commit planned on, which `onto` is checked to still point at.
        RebaseTarget::Onto { tip, .. } => args.push(tip),
    }
    if let RebaseTarget::Branch { base } = target {
        current_branch(root)?;
        if let Some(problem) = plan_out_of_date(root, base.as_deref(), steps)? {
            return Err(AppError::GitError(problem));
        }
    }
    if let RebaseTarget::Onto { branch, .. } = target {
        if current_branch(root).ok().as_deref() != Some(branch.as_str()) {
            return Err(AppError::Refused(format!(
                "Nothing was rebased: '{branch}' is no longer checked out. Check it out and rebase again."
            )));
        }
        if let Some(problem) = onto_plan_out_of_date(root, target, steps)? {
            return Err(AppError::Refused(problem));
        }
    }

    // The branches stacked on the commits move with them (`update-ref`), as `--update-refs`
    // does, unless `rebase.updateRefs=false` or git predates it; never for commits picked onto
    // HEAD from elsewhere.
    let stacked_branches = match target {
        RebaseTarget::OntoHead => crate::ops::StackedBranches::StayAsConfigured,
        RebaseTarget::Branch { .. } | RebaseTarget::Onto { .. } => {
            crate::ops::StackedBranches::read(root)
        }
    };
    let (stacked, before) = if stacked_branches.moves() {
        (
            stacked_branch_refs(root, steps)?,
            Some(crate::ops::local_branch_tips(root)?),
        )
    } else {
        (HashMap::new(), None)
    };
    if let Some(option) = stacked_branches.option() {
        args.insert(2, option);
    }

    // Those dropped are not applied.
    let applied: Vec<&str> = steps
        .iter()
        .filter(|step| step.action != RebaseAction::Drop)
        .map(|step| step.hash.as_str())
        .collect();
    let onto = match target {
        RebaseTarget::OntoHead => Some("HEAD"),
        RebaseTarget::Branch { base } => base.as_deref(),
        RebaseTarget::Onto { tip, .. } => Some(tip.as_str()),
    };
    // git starts after the first ones, when they stay as they are.
    let as_they_are = fast_forwardable(steps, &stacked).min(applied.len());
    crate::over_repositories::before_picks(Path::new(root), onto, &applied, as_they_are)?;

    let work_dir = rebase_work_dir(root)?;
    let _ = std::fs::remove_dir_all(&work_dir);
    std::fs::create_dir_all(&work_dir)?;
    let todo_file = work_dir.join("todo");
    std::fs::write(&todo_file, build_todo(steps, &work_dir, &stacked)?)?;
    // The tip the rebase starts from and its base, as git's `rebase-merge/orig-head` and `onto`
    // hold them: written in `rebase-merge` if the drop or the cherry-pick (D27) stops, so it
    // goes with the rebase.
    let marker = if reflog_action == Some(DROP_REFLOG_ACTION) {
        let head = git_exec(root, &["rev-parse", "HEAD"])?;
        let base = match target {
            RebaseTarget::Branch { base: Some(base) } => base.as_str(),
            _ => "",
        };
        Some(format!("{}\n{base}\n", head.trim()))
    } else if *target == RebaseTarget::OntoHead {
        let head = git_exec(root, &["rev-parse", "HEAD"])?;
        Some(format!("{}\n", head.trim()))
    } else {
        None
    };
    let marker_file = if *target == RebaseTarget::OntoHead {
        CHERRY_PICK_MARKER
    } else {
        DROP_MARKER
    };
    let sequence_editor = format!("cp {}", shell_quote(&todo_file));

    let mut env = vec![
        ("GIT_SEQUENCE_EDITOR", sequence_editor.as_str()),
        // Squashes keep both messages without asking.
        ("GIT_EDITOR", "true"),
    ];
    if let Some(action) = reflog_action {
        env.push(("GIT_REFLOG_ACTION", action));
    }
    // Untracked files the replayed commits track only on their way (a folder an early commit
    // tracked and a later one ignored) wait in the Git directory meanwhile.
    let replay = crate::ops::Replay {
        base: match target {
            RebaseTarget::Branch { base: Some(base) } => Some(base.clone()),
            RebaseTarget::Onto { tip, .. } => Some(tip.clone()),
            _ => None,
        },
        revisions: steps
            .iter()
            .filter(|step| step.action != RebaseAction::Drop)
            .map(|step| step.hash.clone())
            .collect(),
        no_walk: true,
        skip_applied: false,
        fast_forward: fast_forwardable(steps, &stacked),
    };
    let typed = (steps.iter())
        .filter(|step| step.action != RebaseAction::Drop)
        .filter_map(|step| step.exec.as_deref())
        .filter(|command| !command.trim().is_empty());
    crate::ops::commands_ahead::typed_in_a_plan(root, typed);
    let (result, kept) = crate::ops::with_files_set_aside(root, &replay, || {
        crate::ops::sparse_untracked::before_picks(root, onto, &applied, as_they_are)?;
        crate::ops::after_a_rebase(root, git_exec_env(root, &args, &env))
    });
    let in_progress = || crate::git::gitdir::rebase_in_progress(Path::new(root));
    if let (Some(marker), Some(git_dir)) = (&marker, work_dir.parent())
        && in_progress()
    {
        let _ = std::fs::write(git_dir.join(marker_file), marker);
    }
    match result {
        // Stopped at an `edit`: the message files stay for the `exec` lines still to run.
        Ok(_) if in_progress() => {
            let head = git_exec(root, &["rev-parse", "--short", "HEAD"])
                .map(|hash| hash.trim().to_string())
                .unwrap_or_default();
            // Files an earlier rebase left aside that could not go back: said now, once.
            if let Some(kept) = kept {
                return Err(AppError::PartlyDone(format!(
                    "Stopped at {head} to edit it: amend the commit (or commit more), then Continue. Note: {kept}"
                )));
            }
            Ok(RebaseOutcome::StoppedToEdit(head))
        }
        Ok(_) => {
            clean_rebase_work_dir(root);
            // git exits 0 when putting the stashed changes back conflicts, saying so on stderr
            // only: the files are left in conflict and the changes kept in the stash.
            let conflicted =
                git_exec(root, &["diff", "--name-only", "--diff-filter=U"]).unwrap_or_default();
            let conflicted: Vec<&str> = conflicted
                .lines()
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .collect();
            if !conflicted.is_empty() {
                return Err(crate::ops::error_with_kept(
                    AppError::PartlyDone(format!(
                        "The commits were rewritten,{} {}: resolve them. Your changes are also kept in the stash (its 'autostash' entry): drop it once they are back.",
                        crate::ops::AUTOSTASH_CONFLICTED,
                        conflicted
                            .iter()
                            .take(5)
                            .map(|path| format!("'{path}'"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )),
                    kept,
                ));
            }
            let moved = match before {
                Some(before) => {
                    let rebased = current_branch(root).unwrap_or_default();
                    crate::ops::moved_branches(
                        &before,
                        &crate::ops::local_branch_tips(root)?,
                        &rebased,
                    )
                }
                None => Vec::new(),
            };
            if let Some(kept) = kept {
                return Err(AppError::PartlyDone(format!(
                    "The commits were rewritten, but {kept}"
                )));
            }
            Ok(RebaseOutcome::Finished { moved })
        }
        // The message files stay: the remaining `exec` lines read them on continue.
        Err(error) if in_progress() => {
            let conflicts = git_exec(root, &["diff", "--name-only", "--diff-filter=U"])
                .is_ok_and(|paths| !paths.trim().is_empty());
            let stopped = AppError::GitError(if conflicts {
                format!(
                    "The rebase stopped on a conflict; resolve it and continue, or abort. {error}"
                )
            } else {
                format!("The rebase stopped; fix what made it stop and continue, or abort. {error}")
            });
            Err(crate::ops::error_with_kept(stopped, kept))
        }
        Err(error) => {
            clean_rebase_work_dir(root);
            Err(crate::ops::error_with_kept(error, kept))
        }
    }
}

/// How many of the first commits of `steps` git may fast-forward over (`skip_unnecessary_picks`):
/// the leading `pick`s (a reword is a `pick`, then its `exec`), drops passed over as git passes
/// over them; a line after a commit (`exec`, `update-ref`) ends it after that commit, any other
/// command, or the `update-ref` a dropped commit with a branch on it leaves, before it.
fn fast_forwardable(steps: &[PlanStep], stacked: &HashMap<String, Vec<String>>) -> usize {
    let mut count = 0;
    // A dropped commit with a branch on it leaves an `update-ref` before the next step.
    let mut update_ref_pending = false;
    for step in steps {
        if step.action == RebaseAction::Drop {
            update_ref_pending |= stacked.contains_key(&step.hash);
            continue;
        }
        if update_ref_pending {
            break;
        }
        if !matches!(step.action, RebaseAction::Pick | RebaseAction::Reword) {
            break;
        }
        count += 1;
        let has_exec = step.exec.as_deref().is_some_and(|c| !c.trim().is_empty());
        if step.action == RebaseAction::Reword || has_exec || stacked.contains_key(&step.hash) {
            break;
        }
    }
    count
}

/// The local branches pointing at commits of `steps`, commit → `refs/heads/…`: those an
/// interactive rebase moves with their commits. Not the branch checked out, nor one checked
/// out in another worktree or held there by a rebase or a bisect, which git refuses to move
/// (`--update-refs` leaves them out too).
fn stacked_branch_refs(root: &str, steps: &[PlanStep]) -> AppResult<HashMap<String, Vec<String>>> {
    let planned: std::collections::HashSet<&str> =
        steps.iter().map(|step| step.hash.as_str()).collect();
    let mut stacked: HashMap<String, Vec<String>> = HashMap::new();
    let mut held = None;
    let output = git_exec(
        root,
        &[
            "for-each-ref",
            "--format=%(objectname)%00%(refname)%00%(HEAD)%00%(worktreepath)",
            "refs/heads",
        ],
    )?;
    for line in output.lines() {
        let fields: Vec<&str> = line.split('\0').collect();
        let [hash, reference, head, worktree] = fields[..] else {
            continue;
        };
        if head == "*" || !worktree.is_empty() || !planned.contains(hash) {
            continue;
        }
        // Listed only once a branch is a candidate: most plans have none.
        if held
            .get_or_insert_with(|| crate::repo::held_branches(root))
            .contains_key(reference)
        {
            continue;
        }
        stacked
            .entry(hash.to_string())
            .or_default()
            .push(reference.to_string());
    }
    Ok(stacked)
}

/// Strips repeated `fixup!`, `amend!` or `squash!` prefixes from a commit subject, returning
/// the target subject and the meld action the first prefix asks for, as git's autosquash:
/// Fixup, FixupUseMessage (`amend!`, `fixup -C`) or Squash.
pub fn strip_autosquash_prefix(subject: &str) -> Option<(&str, RebaseAction)> {
    let mut s = subject.trim();
    let mut action = None;
    loop {
        if let Some(rest) = s.strip_prefix("fixup!") {
            if action.is_none() {
                action = Some(RebaseAction::Fixup);
            }
            s = rest.trim_start();
        } else if let Some(rest) = s.strip_prefix("amend!") {
            if action.is_none() {
                action = Some(RebaseAction::FixupUseMessage);
            }
            s = rest.trim_start();
        } else if let Some(rest) = s.strip_prefix("squash!") {
            if action.is_none() {
                action = Some(RebaseAction::Squash);
            }
            s = rest.trim_start();
        } else {
            break;
        }
    }
    if s.is_empty() {
        return None;
    }
    action.map(|act| (s, act))
}

/// Rearranges `commits` (oldest first) applying Git autosquash rules:
/// commits with subjects starting with `fixup! <subject>`, `amend! <subject>` or
/// `squash! <subject>` are moved directly after the target commit whose subject matches
/// `<subject>`, with their action set to `Fixup`, `FixupUseMessage` or `Squash`.
pub fn apply_autosquash(commits: &[PlanCommit]) -> Vec<PlanStep> {
    let mut steps: Vec<PlanStep> = Vec::with_capacity(commits.len());
    let mut fixups: Vec<(usize, PlanStep)> = Vec::new();

    for commit in commits {
        let subject = commit.subject();
        if let Some((target_subject, action)) = strip_autosquash_prefix(subject) {
            // As git's `rearrange_squash`: a commit with that subject, else one whose id starts
            // with it, else one whose subject starts with it; the earliest of each.
            let subject_of = |step: &PlanStep| {
                commits
                    .iter()
                    .find(|c| c.hash == step.hash)
                    .map(PlanCommit::subject)
                    .unwrap_or_default()
            };
            let is_id =
                target_subject.len() >= 4 && target_subject.chars().all(|c| c.is_ascii_hexdigit());
            let target_pos = steps
                .iter()
                .position(|s| {
                    let c_subj = subject_of(s);
                    c_subj == target_subject
                        || strip_autosquash_prefix(c_subj)
                            .is_some_and(|(base, _)| base == target_subject)
                })
                .or_else(|| {
                    is_id
                        .then(|| {
                            steps
                                .iter()
                                .position(|s| s.hash.starts_with(&target_subject.to_lowercase()))
                        })
                        .flatten()
                })
                .or_else(|| {
                    steps
                        .iter()
                        .position(|s| subject_of(s).starts_with(target_subject))
                });

            if let Some(target_idx) = target_pos {
                fixups.push((
                    target_idx,
                    PlanStep {
                        hash: commit.hash.clone(),
                        action,
                        message: None,
                        exec: None,
                    },
                ));
                continue;
            }
        }

        steps.push(PlanStep {
            hash: commit.hash.clone(),
            action: RebaseAction::Pick,
            message: None,
            exec: None,
        });
    }

    if !fixups.is_empty() {
        let mut final_steps = Vec::with_capacity(steps.len() + fixups.len());
        for (i, step) in steps.into_iter().enumerate() {
            final_steps.push(step);
            for (t_idx, f_step) in &fixups {
                if *t_idx == i {
                    final_steps.push(f_step.clone());
                }
            }
        }
        steps = final_steps;
    }

    steps
}

/// Combines `source_hash` into `target_hash` using an interactive rebase.
/// If `is_fixup` is true, keeps target message and discards source message (fixup).
/// If false, combines both commit messages (squash).
pub fn instant_squash_or_fixup(
    root: &str,
    source_hash: &str,
    target_hash: &str,
    is_fixup: bool,
) -> AppResult<RebaseOutcome> {
    if source_hash == target_hash {
        return Err(AppError::General(
            "Cannot squash a commit into itself.".to_string(),
        ));
    }

    let (base, commits) =
        branch_rebase_plan(root, &[source_hash.to_string(), target_hash.to_string()])?;

    let source_idx = commits
        .iter()
        .position(|c| c.hash.starts_with(source_hash))
        .ok_or_else(|| {
            AppError::General(format!(
                "Source commit {source_hash} not found in rebase plan."
            ))
        })?;
    let target_idx = commits
        .iter()
        .position(|c| c.hash.starts_with(target_hash))
        .ok_or_else(|| {
            AppError::General(format!(
                "Target commit {target_hash} not found in rebase plan."
            ))
        })?;

    let mut steps = Vec::with_capacity(commits.len());
    for (idx, c) in commits.iter().enumerate() {
        if idx == source_idx {
            continue;
        }
        steps.push(PlanStep {
            hash: c.hash.clone(),
            action: RebaseAction::Pick,
            message: None,
            exec: None,
        });
        if idx == target_idx {
            steps.push(PlanStep {
                hash: commits[source_idx].hash.clone(),
                action: if is_fixup {
                    RebaseAction::Fixup
                } else {
                    RebaseAction::Squash
                },
                message: None,
                exec: None,
            });
        }
    }

    run_interactive_rebase(root, &RebaseTarget::Branch { base }, &steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(hash: &str, action: RebaseAction, message: Option<&str>) -> PlanStep {
        PlanStep {
            hash: hash.into(),
            action,
            message: message.map(Into::into),
            exec: None,
        }
    }

    #[test]
    fn validation_rejects_squashing_the_oldest_commit_empty_rewords_and_all_drops() {
        let onto = RebaseTarget::OntoHead;
        let branch = RebaseTarget::Branch { base: None };
        assert!(validate_rebase_steps(&[step("a", RebaseAction::Pick, None)], &onto).is_none());
        let squash_first = [
            step("a", RebaseAction::Drop, None),
            step("b", RebaseAction::Squash, None),
        ];
        assert!(
            validate_rebase_steps(&squash_first, &onto)
                .unwrap()
                .contains("squashed")
        );
        let empty = [step("a", RebaseAction::Reword, Some("  "))];
        assert!(
            validate_rebase_steps(&empty, &onto)
                .unwrap()
                .contains("message")
        );
        let dropped = [step("a", RebaseAction::Drop, None)];
        assert!(validate_rebase_steps(&dropped, &onto).is_some());
        assert!(validate_rebase_steps(&dropped, &branch).is_none());
    }

    #[test]
    fn todo_amends_reworded_commits_from_quoted_message_files() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_todo_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let todo = build_todo(
            &[
                step("aaa", RebaseAction::Pick, None),
                step("bbb", RebaseAction::Reword, Some(" new message \n")),
                step("ccc", RebaseAction::Squash, None),
                step("ddd", RebaseAction::Drop, None),
            ],
            &dir,
            &HashMap::new(),
        )
        .unwrap();
        let lines: Vec<&str> = todo.lines().collect();
        assert_eq!(lines[0], "pick aaa");
        assert_eq!(lines[1], "pick bbb");
        assert!(reword_file(lines[2]).is_some());
        assert!(lines[2].ends_with("message-1'"));
        assert_eq!(lines[3], "squash ccc");
        assert_eq!(lines[4], "drop ddd");
        assert_eq!(
            std::fs::read_to_string(dir.join("message-1")).unwrap(),
            "new message\n"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(shell_quote(Path::new("/a/it's")), r"'/a/it'\''s'");
    }

    /// A stacked branch moves once its commit and what is melded into it are done, as
    /// `git rebase --update-refs` writes the todo; a dropped commit's branch goes where the
    /// commit was.
    #[test]
    fn stacked_branches_get_an_update_ref_after_their_commit_and_its_fixups() {
        let dir = std::env::temp_dir().join(format!("ctrlgit_todo_refs_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stacked = HashMap::from([
            ("aaa".to_string(), vec!["refs/heads/one".to_string()]),
            (
                "ccc".to_string(),
                vec!["refs/heads/two".to_string(), "refs/heads/three".to_string()],
            ),
            ("eee".to_string(), vec!["refs/heads/last".to_string()]),
        ]);
        let todo = build_todo(
            &[
                step("aaa", RebaseAction::Pick, None),
                step("bbb", RebaseAction::Fixup, None),
                step("ccc", RebaseAction::Drop, None),
                step("ddd", RebaseAction::Pick, None),
                step("eee", RebaseAction::Pick, None),
            ],
            &dir,
            &stacked,
        )
        .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            todo.lines().collect::<Vec<_>>(),
            [
                "pick aaa",
                "fixup bbb",
                "update-ref refs/heads/one",
                "drop ccc",
                "update-ref refs/heads/two",
                "update-ref refs/heads/three",
                "pick ddd",
                "pick eee",
                "update-ref refs/heads/last",
            ]
        );
    }

    #[test]
    fn autosquash_finds_the_target_as_git_does() {
        // An equal subject wins over an earlier one that only starts with it, then an id,
        // then the start of a subject (CODE_REVIEW_2026-11, 4.11).
        let commit = |hash: &str, message: &str| PlanCommit {
            hash: hash.into(),
            author: "Test".into(),
            email: "test@example.com".into(),
            date: 0,
            message: message.into(),
        };
        let commits = vec![
            commit("aaaa1111", "Add login page"),
            commit("bbbb2222", "Add login"),
            commit("cccc3333", "Fix typo"),
            commit("dddd4444", "fixup! Add login"),
            commit("eeee5555", "fixup! aaaa1"),
            commit("ffff6666", "squash! Fix"),
        ];
        let steps = apply_autosquash(&commits);
        let order: Vec<(&str, RebaseAction)> = steps
            .iter()
            .map(|step| (&step.hash[..4], step.action))
            .collect();
        assert_eq!(
            order,
            [
                ("aaaa", RebaseAction::Pick),
                ("eeee", RebaseAction::Fixup),
                ("bbbb", RebaseAction::Pick),
                ("dddd", RebaseAction::Fixup),
                ("cccc", RebaseAction::Pick),
                ("ffff", RebaseAction::Squash),
            ]
        );
    }

    #[test]
    fn autosquash_prefix_and_plan_reordering() {
        assert_eq!(
            strip_autosquash_prefix("fixup! add auth"),
            Some(("add auth", RebaseAction::Fixup))
        );
        // `amend!` (git commit --fixup=amend:): melded, with its own message (`fixup -C`).
        assert_eq!(
            strip_autosquash_prefix("amend! add auth"),
            Some(("add auth", RebaseAction::FixupUseMessage))
        );
        assert_eq!(
            strip_autosquash_prefix("amend! fixup! add auth"),
            Some(("add auth", RebaseAction::FixupUseMessage)),
            "the first prefix decides"
        );
        assert_eq!(
            strip_autosquash_prefix("squash! add auth"),
            Some(("add auth", RebaseAction::Squash))
        );
        assert_eq!(
            strip_autosquash_prefix("fixup! squash! fixup! add auth"),
            Some(("add auth", RebaseAction::Fixup))
        );
        assert_eq!(strip_autosquash_prefix("regular commit"), None);
        assert_eq!(strip_autosquash_prefix("fixup! "), None);
        assert_eq!(strip_autosquash_prefix("squash!   "), None);
        assert_eq!(
            strip_autosquash_prefix("fixup! squash! feat: login"),
            Some(("feat: login", RebaseAction::Fixup))
        );
        assert_eq!(
            strip_autosquash_prefix("squash! fixup! feat: login"),
            Some(("feat: login", RebaseAction::Squash))
        );

        let commits = vec![
            PlanCommit {
                hash: "111".into(),
                author: "Test".into(),
                email: "test@example.com".into(),
                date: 100,
                message: "feat: add user login".into(),
            },
            PlanCommit {
                hash: "222".into(),
                author: "Test".into(),
                email: "test@example.com".into(),
                date: 200,
                message: "fix: resolve db crash".into(),
            },
            PlanCommit {
                hash: "333".into(),
                author: "Test".into(),
                email: "test@example.com".into(),
                date: 300,
                message: "fixup! feat: add user login".into(),
            },
            PlanCommit {
                hash: "444".into(),
                author: "Test".into(),
                email: "test@example.com".into(),
                date: 400,
                message: "squash! fix: resolve db crash".into(),
            },
        ];

        let steps = apply_autosquash(&commits);
        assert_eq!(steps.len(), 4);
        assert_eq!(steps[0].hash, "111");
        assert_eq!(steps[0].action, RebaseAction::Pick);
        assert_eq!(steps[1].hash, "333");
        assert_eq!(steps[1].action, RebaseAction::Fixup);
        assert_eq!(steps[2].hash, "222");
        assert_eq!(steps[2].action, RebaseAction::Pick);
        assert_eq!(steps[3].hash, "444");
        assert_eq!(steps[3].action, RebaseAction::Squash);
    }
}
