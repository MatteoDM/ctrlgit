//! Where a worktree's (or a submodule's) `HEAD` was, as its reflog has it, and what it left there.
//!
//! The reflog of a linked worktree, and all those of a submodule's clone, go with them. So every commit
//! `HEAD` ever was on is asked about ([`only_here`]): those it left where no branch was are work
//! ([`live_tips`]), and the others, which their author replaced or threw away on purpose (an amend, a
//! reset, an abort, a rebase of that same history) or left on a branch, are counted apart.

use super::left_behind::{CommitsLeft, MOST, OFFLINE, Row, detached_at, read_in};
use super::*;
use std::collections::{HashMap, HashSet};

/// One move of `HEAD`, or of a branch.
pub(super) struct Move {
    pub(super) from: String,
    pub(super) to: String,
    /// In seconds.
    pub(super) at: u64,
    pub(super) how: String,
}

/// The moves of one reference, oldest first, and the emails of who made them.
#[derive(Default)]
pub(super) struct Moves {
    pub(super) steps: Vec<Move>,
    emails: HashSet<String>,
    /// The branch the rebase stopped there is of, which its reflog says only at the end.
    stopped_of: Option<String>,
}

/// What `HEAD` left where no branch was checked out.
#[derive(Default)]
pub(super) struct Left {
    /// The commits it left, none replaced since.
    pub(super) tips: Vec<String>,
    /// Those it left with no word of where it was: on a branch perhaps.
    unsaid: Vec<String>,
    /// Those a rebase began from, with no branch to say whether it was of them or of others.
    rebased: Vec<Rebased>,
}

/// A rebase, as the reflog of `HEAD` has it.
struct Rebased {
    from: String,
    /// Where it put the commits.
    onto: String,
    made: Vec<String>,
    /// How many it melded in the one before (`squash`, `fixup`).
    melds: usize,
}

impl Moves {
    /// Of `HEAD` in the Git directory `git_dir` (a linked worktree's own, a submodule's clone): its
    /// `logs/HEAD`, and with a reftable, where that is no file, one git. None without a reflog; an error when
    /// there is one that can't be read.
    pub(super) fn read(git_dir: &Path) -> AppResult<Self> {
        let mut moves = Self::of(git_dir, "HEAD")?;
        let name = |folder| {
            let name = crate::git::gitdir::state_text(&git_dir.join(folder).join("head-name"));
            let name = name.ok()?;
            name.trim().strip_prefix("refs/heads/").map(str::to_string)
        };
        moves.stopped_of = name("rebase-merge").or_else(|| name("rebase-apply"));
        Ok(moves)
    }

    /// Of `reference` (`HEAD`, or in full), whose reflog is in `git_dir`.
    pub(super) fn of(git_dir: &Path, reference: &str) -> AppResult<Self> {
        if crate::git::reftable::tables(git_dir).is_some() {
            return Self::read_with_git(git_dir, reference);
        }
        let file = git_dir.join("logs").join(reference);
        match std::fs::read(&file) {
            Ok(log) => Ok(Self::of_a_log(&log)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => {
                let file = file.display();
                Err(AppError::General(format!("{file}: {error}")))
            }
        }
    }

    /// Of a reflog's file.
    fn of_a_log(log: &[u8]) -> Self {
        let mut moves = Self::default();
        for line in String::from_utf8_lossy(log).lines() {
            // `<old> <new> <name> <<email>> <seconds> <zone>\t<how>`
            let (who, how) = line.split_once('\t').unwrap_or((line, ""));
            let mut ids = who.splitn(3, ' ');
            let (Some(from), Some(to), Some(who)) = (ids.next(), ids.next(), ids.next()) else {
                continue;
            };
            let Some(at) = who.rsplit(' ').nth(1).and_then(|at| at.parse().ok()) else {
                continue;
            };
            if let Some((email, _)) = who.rsplit_once('>')
                && let Some((_, email)) = email.rsplit_once('<')
            {
                moves.emails.insert(email.to_string());
            }
            moves.steps.push(Move {
                from: from.to_string(),
                to: to.to_string(),
                at,
                how: how.to_string(),
            });
        }
        moves
    }

    fn read_with_git(git_dir: &Path, reference: &str) -> AppResult<Self> {
        let args = [
            "log",
            "--walk-reflogs",
            "--date=unix",
            "--format=%H%x00%gd%x00%ge%x00%gs",
            reference,
            "--",
        ];
        let log = read_in(git_dir, &args)?;
        let mut moves = Self::default();
        for line in log.lines().rev() {
            let parts: Vec<&str> = line.splitn(4, '\0').collect();
            let [to, at, email, how] = parts[..] else {
                continue;
            };
            // `HEAD@{1798216076}`.
            let at = at
                .rsplit_once("@{")
                .and_then(|(_, at)| at.trim_end_matches('}').parse().ok())
                .unwrap_or_default();
            let from = moves.steps.last().map(|last| last.to.clone());
            moves.emails.insert(email.to_string());
            moves.steps.push(Move {
                from: from.unwrap_or_default(),
                to: to.to_string(),
                at,
                how: how.to_string(),
            });
        }
        Ok(moves)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Whether `email` is of somebody who moved it: the user, under any address they had here.
    pub(super) fn moved_by(&self, email: &str) -> bool {
        self.emails.contains(email)
    }

    /// Every commit it was on.
    pub(super) fn all(&self) -> HashSet<&str> {
        self.steps
            .iter()
            .flat_map(|step| [step.from.as_str(), step.to.as_str()])
            .filter(|id| is_commit(id))
            .collect()
    }

    /// The commits made here since `since` (in seconds): where it went by something else than going to a
    /// commit that was there.
    pub(super) fn made(&self, since: u64) -> HashSet<&str> {
        (self.steps.iter())
            // A new worktree's first entry has no message.
            .filter(|step| !step.how.trim().is_empty() && !goes_to_a_commit(&step.how))
            .filter(|step| step.at >= since)
            .map(|step| step.to.as_str())
            .collect()
    }

    /// Whether `commit` (an id, or the start of one) was made here. With no reflog nothing tells, and it
    /// counts as made.
    pub(super) fn has_made(&self, commit: &str) -> bool {
        self.is_empty() || self.made(0).iter().any(|made| made.starts_with(commit))
    }

    /// What was left since `since` (in seconds) where no branch was checked out, by the last move off each
    /// commit. `was_of`: whether the branch named had that commit, which its own reflog says; `None` with
    /// no reflog.
    pub(super) fn left(&self, since: u64, was_of: &dyn Fn(&str, &str) -> Option<bool>) -> Left {
        enum How {
            Left,
            Unsaid,
            /// By the rebase that begins at this step, of other commits perhaps.
            Rebase(usize),
            /// Replaced, thrown away or still in what came after.
            Passed,
        }
        let mut last: HashMap<&str, How> = HashMap::new();
        for (at, step) in self.steps.iter().enumerate() {
            if step.at < since {
                continue;
            }
            // `HEAD` was pointed elsewhere with no word of it (`git checkout --orphan`).
            if at > 0
                && let was_at = &self.steps[at - 1].to
                && *was_at != step.from
            {
                last.insert(was_at, How::Unsaid);
            }
            if step.from == step.to {
                continue;
            }
            let moved = step.how.split_once(": moving from ");
            let moved = moved.map(|(by, moved)| (by, moved.split(' ').next().unwrap_or_default()));
            let how = match moved {
                // git names the branch left, or the whole id of a commit on none, whoever ran it
                // (`GIT_REFLOG_ACTION`).
                Some((_, name)) if name == step.from => How::Left,
                // CtrlGit's Undo up to 0.37 wrote what had been typed, a short id perhaps.
                Some(("checkout", name))
                    if step.how.contains(super::undo::TAG)
                        && was_of(name, &step.from) != Some(true) =>
                {
                    How::Unsaid
                }
                Some(("checkout", _)) => How::Passed,
                _ if rebase_part(&step.how) == Some("start")
                    && !step
                        .how
                        .starts_with(crate::interactive_rebase::DROP_REFLOG_ACTION) =>
                {
                    How::Rebase(at)
                }
                // As that, in a reftable's log, which gives no `from`.
                _ if step.how.starts_with("commit (initial)") => How::Unsaid,
                _ if !is_known(&step.how) => How::Unsaid,
                _ => How::Passed,
            };
            if rebase_part(&step.how) == Some("abort") || step.how == "am --abort" {
                // What is given up is git's own copy: made in the same second, it may be one left before.
                last.entry(step.from.as_str()).or_insert(how);
            } else {
                last.insert(step.from.as_str(), how);
            }
        }
        let mut left = Left::default();
        for (commit, how) in last {
            if !is_commit(commit) {
                continue;
            }
            match how {
                How::Passed => {}
                How::Left => left.tips.push(commit.to_string()),
                How::Unsaid => left.unsaid.push(commit.to_string()),
                How::Rebase(at) => {
                    let (made, melds, returned) = self.rebase_from(at);
                    let only_checked_out = self.steps[at].how.contains("rebase: checkout ");
                    if only_checked_out && made.is_empty() {
                        left.unsaid.push(commit.to_string());
                        continue;
                    }
                    let of_it = match returned {
                        // With no reflog of it, not of it after a move elsewhere; one to its name may have
                        // been to its commit alone (`git switch --detach`), and what was made tells.
                        Returned::To(branch) => was_of(branch, commit)
                            .or_else(|| (self.branch_before(at)? != branch).then_some(false)),
                        Returned::Aborted(to) => Some(to == commit),
                        Returned::Nowhere => None,
                    };
                    match of_it {
                        // Of the branch checked out then, whose reflog has where it was.
                        Some(true) => {}
                        Some(false) => left.unsaid.push(commit.to_string()),
                        None => left.rebased.push(Rebased {
                            from: commit.to_string(),
                            onto: self.steps[at].to.clone(),
                            made,
                            melds,
                        }),
                    }
                }
            }
        }
        left.tips.sort();
        left.rebased.sort_by(|one, other| one.from.cmp(&other.from));
        left
    }

    /// The name `HEAD` was last moved to before step `at`; `None` where no move says it, or it has another
    /// name since.
    fn branch_before(&self, at: usize) -> Option<&str> {
        self.steps[..at].iter().rev().find_map(|step| {
            if step.how.starts_with("Branch: renamed") {
                return Some(None);
            }
            if let Some((_, to)) = step.how.split_once("returning to refs/heads/") {
                return Some(Some(to));
            }
            let (_, moved) = step.how.split_once("checkout: moving from ")?;
            Some(moved.split(' ').nth(2))
        })?
    }

    /// The commits the rebase begun at step `start` made, how many it melded in another, and where it ended.
    fn rebase_from(&self, start: usize) -> (Vec<String>, usize, Returned<'_>) {
        let (mut made, mut melds) = (Vec::new(), 0);
        for step in &self.steps[start + 1..] {
            match rebase_part(&step.how) {
                Some(end @ ("abort" | "finish")) => {
                    // An abort goes back to what was rebased, which may not be where it began.
                    let to = step.how.split_once("returning to refs/heads/");
                    let on_none = match end {
                        "abort" => Returned::Aborted(&step.to),
                        _ => Returned::Nowhere,
                    };
                    let returned = to.map_or(on_none, |(_, b)| Returned::To(b));
                    return (made, melds, returned);
                }
                Some("start") => return (made, melds, Returned::Nowhere),
                Some(part) => {
                    melds += usize::from(matches!(part, "squash" | "fixup"));
                    made.push(step.to.clone());
                }
                // git before 2.26 names no step.
                None if step.how.starts_with("rebase: ") => made.push(step.to.clone()),
                // After a rebase of no branch, which says no end.
                None if goes_to_a_commit(&step.how) => return (made, melds, Returned::Nowhere),
                // Made at a stop, or after that end: with a date of its own.
                None => {}
            }
        }
        let stopped = self.stopped_of.as_deref();
        let returned = stopped.map_or(Returned::Nowhere, Returned::To);
        (made, melds, returned)
    }
}

/// Whether `how` is a message of git's or CtrlGit's own, of a move that leaves no work: it goes on from the
/// commit, or replaces it. Another's (`GIT_REFLOG_ACTION`, `git update-ref`) may be anything.
fn is_known(how: &str) -> bool {
    let word = how.split([' ', ':']).next().unwrap_or_default();
    let of_git = matches!(
        word,
        "am" | "cherry-pick"
            | "clone"
            | "commit"
            | "merge"
            | "pull"
            | "rebase"
            | "reset"
            | "revert"
    );
    // git 2.56's `git history`; and `Branch: renamed …`, in which `HEAD` stays.
    of_git
        || matches!(word, "drop" | "fixup" | "reword" | "split" | "Branch")
        || word.starts_with("ctrlgit-")
}

/// Whether the id of a reflog is of a commit, not the zeros it has for none.
fn is_commit(id: &str) -> bool {
    id.bytes().any(|digit| digit != b'0')
}

/// Where a rebase left `HEAD`.
enum Returned<'a> {
    To(&'a str),
    /// Aborted, to this commit on no branch.
    Aborted(&'a str),
    /// On no branch.
    Nowhere,
}

/// `start`, `pick`, `finish`… of a reflog message a rebase writes: `rebase (pick): …`, `pull --rebase
/// (start): …`, `rebase finished: …` before git 2.26. `rebase: checkout <branch>`, of a branch with nothing to
/// rebase (and how every rebase began before 2.26), is a start.
fn rebase_part(how: &str) -> Option<&str> {
    let (action, what) = how.split_once(": ").unwrap_or((how, ""));
    if action == "rebase finished" {
        return Some("finish");
    }
    if action.ends_with("rebase") && what.starts_with("checkout ") {
        return Some("start");
    }
    let (_, part) = action.strip_suffix(')')?.rsplit_once('(')?;
    Some(part)
}

/// Whether the reflog message `how` is of a move to a commit that was there already, not of a
/// commit made: a checkout, a clone, a new branch, a reset, a fast-forward, a rebase's start.
pub(super) fn goes_to_a_commit(how: &str) -> bool {
    [
        "checkout:",
        "clone:",
        "branch:",
        "reset:",
        "fetch",
        "update by push",
        "push",
        "initial pull",
    ]
    .iter()
    .any(|start| how.starts_with(start))
        || matches!(rebase_part(how), Some("start" | "finish" | "abort"))
        || (!how.starts_with("commit") && how.to_ascii_lowercase().ends_with(": fast-forward"))
}

/// Where work was left on no branch.
#[derive(Default)]
pub(super) struct Live {
    pub(super) tips: Vec<String>,
    /// On a branch perhaps, which its reflog tells ([`on_branches`]).
    unsaid: Vec<String>,
}

/// The commits where work was left on no branch in the repository of the Git directory `git_dir` (a linked
/// worktree's, a submodule's clone), and where it is now: what the reflog of its `HEAD`, `moves`, says it
/// left ([`Moves::left`]), `HEAD` itself, and what a stopped operation began from or brings in. Some may
/// have a name all the same. Files, and a few gits only after a rebase of no branch.
///
/// In a stopped rebase `HEAD` is on git's copies, which are not among them.
fn live_tips(git_dir: &Path, moves: &Moves) -> AppResult<Live> {
    let common = common_dir(git_dir);
    let read = std::cell::RefCell::new(HashMap::<String, Moves>::new());
    let was_of = |branch: &str, commit: &str| {
        let mut read = read.borrow_mut();
        let moves = read.entry(branch.to_string()).or_insert_with(|| {
            // Unread as with none: what the rebase made tells.
            Moves::of(&common, &format!("refs/heads/{branch}")).unwrap_or_default()
        });
        (!moves.is_empty()).then(|| {
            let on_it = |step: &Move| step.from == commit || step.to == commit;
            moves.steps.iter().any(on_it)
        })
    };
    let left = moves.left(0, &was_of);
    let mut live = Live {
        tips: left.tips,
        unsaid: left.unsaid,
    };
    live.unsaid.extend(not_made_again(git_dir, &left.rebased)?);
    let mut rebasing = false;
    for folder in ["rebase-merge", "rebase-apply"] {
        let folder = git_dir.join(folder);
        rebasing |= folder.join("onto").is_file();
        (live.tips).extend(crate::git::gitdir::id_in_file(&folder.join("orig-head")));
    }
    for brought_in in ["MERGE_HEAD", "CHERRY_PICK_HEAD"] {
        let ids = crate::git::gitdir::state_text(&git_dir.join(brought_in)).unwrap_or_default();
        live.tips.extend(ids.lines().map(str::to_string));
    }
    if !rebasing {
        match detached_at(git_dir)? {
            Some(head) => live.tips.push(head),
            // On a branch: that one's commit, or `HEAD` was pointed elsewhere.
            None => (live.unsaid).extend(moves.steps.last().map(|last| last.to.clone())),
        }
    }
    if let Some(branch) = super::worktree_loss::branch_of(git_dir) {
        (live.unsaid).retain(|commit| was_of(&branch, commit) != Some(true));
    }
    live.tips.retain(|tip| is_commit(tip));
    Ok(live)
}

/// [`live_tips`] of the clone of a submodule at `clone`, whose branches go with it: without an earlier
/// version of one, which its author replaced.
pub(super) fn live_tips_of_a_clone(clone: &Path, moves: &Moves) -> AppResult<Vec<String>> {
    let Live { mut tips, unsaid } = live_tips(clone, moves)?;
    if !unsaid.is_empty() {
        let of_branches = on_branches(clone, &unsaid.iter().map(String::as_str).collect());
        tips.extend(unsaid.into_iter().filter(|id| !of_branches.contains(id)));
    }
    tips.sort();
    tips.dedup();
    Ok(tips)
}

/// Those of `ids` a branch of the repository of `git_dir` was on, as their reflogs have it: its files, or one
/// git with a reftable. A reflog that can't be read has none, and a commit then counts as on no branch.
fn on_branches(git_dir: &Path, ids: &HashSet<&str>) -> HashSet<String> {
    let mut found = HashSet::new();
    let common = common_dir(git_dir);
    if crate::git::reftable::tables(&common).is_some() {
        let args = ["log", "--walk-reflogs", "--format=%H", "--branches", "--"];
        let listed = read_in(git_dir, &args).unwrap_or_default();
        let of_them = listed.lines().filter(|id| ids.contains(id));
        found.extend(of_them.map(str::to_string));
        return found;
    }
    let mut folders = vec![common.join("logs/refs/heads")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(entry.path());
            } else if let Ok(log) = std::fs::read(entry.path()) {
                let moves = Moves::of_a_log(&log);
                let of_them = moves.all().into_iter().filter(|id| ids.contains(id));
                found.extend(of_them.map(str::to_string));
            }
        }
    }
    found
}

/// A commit in the lines a rebase is judged by.
struct Lined<'a> {
    id: &'a str,
    parents: &'a str,
    /// Its author and their date, which a rebase keeps.
    by: &'a str,
    subject: &'a str,
}

impl<'a> Lined<'a> {
    const FORMAT: &'static str = "--format=%H%x00%P%x00%ae %at%x00%s";

    fn all(listed: &'a str) -> Vec<Self> {
        let read = |line: &'a str| {
            let mut parts = line.splitn(4, '\0');
            Some(Self {
                id: parts.next()?,
                parents: parts.next()?,
                by: parts.next()?,
                subject: parts.next()?,
            })
        };
        listed.lines().filter_map(read).collect()
    }

    fn graph(all: &[Self]) -> Graph<'a> {
        Graph::of(all.iter().map(|one| (one.id, one.parents.split(' '))))
    }
}

/// Of the commits `line` of `graph`, newest first, those a rebase left: neither made again (`made`: how many it made by
/// each author and date), nor found `there`, by their subject too, nor melded (`melds`, a squash or a fixup)
/// in one made again. With more that come after those than it melded, nothing tells which were dropped, and
/// all count as left.
fn left_of<'a>(
    line: &[&Lined<'a>],
    graph: &Graph<'a>,
    made: &HashMap<&str, usize>,
    there: &HashSet<(&str, &str)>,
    melds: usize,
) -> Vec<&'a str> {
    let mut made = made.clone();
    let mut again = HashSet::new();
    for one in line {
        if let Some(more) = made.get_mut(one.by)
            && *more > 0
        {
            *more -= 1;
            again.insert(one.id);
        }
    }
    let mut others = (line.iter())
        .filter(|one| !again.contains(one.id) && !there.contains(&(one.by, one.subject)))
        .peekable();
    if others.peek().is_none() {
        return Vec::new();
    }
    let after = graph.after(again.iter().copied());
    let (after, before): (Vec<&str>, Vec<&str>) =
        others.map(|one| one.id).partition(|id| after.contains(id));
    match after.len() <= melds {
        true => before,
        false => [before, after].concat(),
    }
}

/// What the rebases `rebased` left that they did not make again ([`left_of`]): a line it was not of, the
/// commits `--onto` leaves out, those it never came to. Two gits, and a third, of a part of the history, when
/// one of them did not make all of its line again; none without one.
fn not_made_again(git_dir: &Path, rebased: &[Rebased]) -> AppResult<Vec<String>> {
    if rebased.is_empty() {
        return Ok(Vec::new());
    }
    let most = format!("--max-count={MOST}");
    let args = [
        "log",
        "--ignore-missing",
        "--topo-order",
        Lined::FORMAT,
        &most,
        "--stdin",
    ];
    let from: Vec<&str> = rebased.iter().map(|one| one.from.as_str()).collect();
    let listed = read_ids_in(git_dir, &[&args, NOT_NAMED].concat(), &from)?;
    let unnamed = Lined::all(&listed);
    let unnamed_graph = Lined::graph(&unnamed);
    let asked: Vec<&str> = (rebased.iter())
        .flat_map(|one| std::iter::once(&one.onto).chain(&one.made))
        .map(String::as_str)
        .collect();
    let no_walk = [
        "log",
        "--no-walk=unsorted",
        "--ignore-missing",
        Lined::FORMAT,
        "--stdin",
    ];
    let listed = read_ids_in(git_dir, &no_walk, &asked)?;
    let known: HashMap<&str, Lined> = (Lined::all(&listed).into_iter())
        .map(|one| (one.id, one))
        .collect();
    // How many it made by each: a commit and what was melded in it, or a new message, are one.
    let made_by = |one: &Rebased| -> HashMap<&str, usize> {
        let made = one.made.iter().filter_map(|id| known.get(id.as_str()));
        let made: HashSet<(&str, &str)> = made.map(|one| (one.parents, one.by)).collect();
        let mut by = HashMap::new();
        for (_, each) in made {
            *by.entry(each).or_default() += 1;
        }
        by
    };

    let mut left = Vec::new();
    let mut unsettled = Vec::new();
    for one in rebased {
        let line = unnamed_graph.before([one.from.as_str()].into_iter());
        let line: Vec<&Lined> = (unnamed.iter().filter(|one| line.contains(one.id))).collect();
        // With none it has a name.
        if !left_of(
            &line,
            &unnamed_graph,
            &made_by(one),
            &HashSet::new(),
            one.melds,
        )
        .is_empty()
        {
            unsettled.push(one);
        }
    }
    if unsettled.is_empty() {
        return Ok(left);
    }
    // Their whole lines, and what was there where they were put.
    let asked: Vec<&str> = (unsettled.iter())
        .flat_map(|one| [one.from.as_str(), one.onto.as_str()])
        .collect();
    // Down to what they all come from, and no further: nothing is told by that.
    const AT_ONCE: usize = 300;
    let bases = match asked.len() <= AT_ONCE {
        true => {
            let all = [&["merge-base", "--octopus", "--all"], &asked[..]].concat();
            read_in(git_dir, &all).unwrap_or_default()
        }
        false => String::new(),
    };
    let without: Vec<String> = bases.lines().map(|base| format!("^{base}")).collect();
    let asked = [
        &asked[..],
        &without.iter().map(String::as_str).collect::<Vec<_>>(),
    ]
    .concat();
    let listed = read_ids_in(git_dir, &args, &asked)?;
    let mut history = Lined::all(&listed);
    for base in bases.lines() {
        // Where one was put on a commit of its own.
        history.extend(known.get(base).map(|one| Lined { ..*one }));
    }
    let graph = Lined::graph(&history);
    for one in unsettled {
        let here = graph.before([one.from.as_str()].into_iter());
        let onto = graph.before([one.onto.as_str()].into_iter());
        let made = made_by(one);
        // Put on one of its own commits, where git made that one again with what came after it.
        let own = (known.get(one.onto.as_str())).is_some_and(|onto| made.contains_key(onto.by));
        let in_line = |id: &str| here.contains(id) && (!onto.contains(id) || own && id == one.onto);
        let line: Vec<&Lined> = history.iter().filter(|one| in_line(one.id)).collect();
        let there: HashSet<(&str, &str)> = (history.iter())
            .filter(|one| onto.contains(one.id) && !here.contains(one.id))
            .map(|one| (one.by, one.subject))
            .collect();
        if line.is_empty() {
            // Further back than what was listed.
            left.push(one.from.clone());
            continue;
        }
        left.extend(
            left_of(&line, &graph, &made, &there, one.melds)
                .into_iter()
                .map(str::to_string),
        );
    }
    Ok(left)
}

/// What names a commit: every reference but those of a worktree alone.
const NOT_NAMED: &[&str] = &[
    "--not",
    "--exclude=refs/bisect/*",
    "--exclude=refs/worktree/*",
    "--exclude=refs/rewritten/*",
    "--glob=refs/*",
];

/// A git that only reads in the Git directory `git_dir`, given `ids` on its standard input.
pub(super) fn read_ids_in(git_dir: &Path, args: &[&str], ids: &[&str]) -> AppResult<String> {
    let all = [&["--git-dir=.", "--work-tree=."], args].concat();
    crate::git::exec::git_exec_stdin_env(git_dir, &all, &(ids.join("\n") + "\n"), OFFLINE)
}

fn common_dir(git_dir: &Path) -> PathBuf {
    let shared = crate::git::gitdir::state_text(&git_dir.join("commondir")).ok();
    shared.map_or_else(
        || git_dir.to_path_buf(),
        |shared| git_dir.join(shared.trim_end_matches(['\r', '\n'])),
    )
}

/// The commits only the worktree of a Git directory has: no branch, remote branch, tag or stash.
#[derive(Default)]
pub(super) struct OnlyHere {
    /// Work on no branch ([`live_tips`]) of the user's, with what came before it.
    pub(super) work: CommitsLeft,
    /// The others its reflog alone brings back: earlier versions, commits thrown away, somebody else's
    /// that were looked at.
    pub(super) others: CommitsLeft,
}

/// The commits only the linked worktree of the Git directory `admin` has, whose reflog is `moves`. One git,
/// which may walk the history, a few where it has references of its own or a rebase began on no branch.
pub(super) fn only_here(admin: &Path, moves: &Moves) -> AppResult<OnlyHere> {
    let Live { tips, unsaid } = live_tips(admin, moves)?;
    let mut live = [tips, unsaid].concat();
    if admin.join("refs/worktree").is_dir() || crate::git::reftable::tables(admin).is_some() {
        let format = "--format=%(objectname) %(*objectname)";
        let own = read_in(admin, &["for-each-ref", format, "refs/worktree/"])?;
        // A tag's commit, after the tag.
        live.extend(own.lines().filter_map(|line| {
            let id = line.split(' ').rfind(|id| !id.is_empty())?;
            Some(id.to_string())
        }));
    }
    let mut asked: HashSet<&str> = moves.all();
    asked.extend(live.iter().map(String::as_str));
    asked.extend(["HEAD", "ORIG_HEAD"]);
    let mut asked: Vec<&str> = asked.into_iter().collect();
    asked.sort_unstable();
    let most = format!("--max-count={MOST}");
    let args = [
        "log",
        "--no-show-signature",
        "--encoding=UTF-8",
        "--ignore-missing",
        // Each before its parents, also those of one second.
        "--topo-order",
        &most,
        Row::FORMAT,
        "--stdin",
        "--glob=refs/bisect/*",
        "--glob=refs/worktree/*",
        "--glob=refs/rewritten/*",
    ];
    let listed = read_ids_in(admin, &[&args, NOT_NAMED].concat(), &asked)?;
    let rows: Vec<Row> = listed.lines().filter_map(Row::read).collect();
    if rows.is_empty() {
        return Ok(OnlyHere::default());
    }
    if rows.len() >= MOST {
        // Not all of them: nothing tells what the rest are.
        return Ok(OnlyHere {
            work: CommitsLeft::of(rows.iter()),
            others: CommitsLeft::default(),
        });
    }
    let graph = Graph::new(&rows);

    // Of the user's: work that holds a commit of theirs, whoever made the others.
    let made = moves.made(0);
    let user = std::cell::OnceCell::new();
    let mine = |row: &&Row| {
        moves.is_empty()
            || made.contains(row.id)
            || moves.moved_by(row.by)
            || *row.by == **user.get_or_init(|| user_of(admin))
    };
    let of_the_user = graph.after(rows.iter().filter(mine).map(|row| row.id));
    // What a branch was on stays in its reflog.
    let of_branches = on_branches(admin, &rows.iter().map(|row| row.id).collect());
    let live = (live.iter().filter(|id| !of_branches.contains(*id))).map(String::as_str);
    let work = graph.before(live.filter(|id| of_the_user.contains(id)));

    // That reflog, or the main worktree's, brings back what this one does.
    let rest = |row: &&Row| !work.contains(row.id);
    let mut elsewhere = HashSet::new();
    if rows.iter().any(|row| rest(&row)) {
        elsewhere = graph.before(of_branches.iter().map(String::as_str));
        let main = Moves::of(&common_dir(admin), "HEAD").unwrap_or_default();
        elsewhere.extend(graph.before(main.all().into_iter()));
        // git's copies, in a rebase that is named as such.
        if admin.join("rebase-merge").is_dir() || admin.join("rebase-apply").is_dir() {
            let head = read_in(admin, &["rev-parse", "HEAD"])?;
            elsewhere.extend(graph.before([head.trim()].into_iter()));
        }
    }
    Ok(OnlyHere {
        work: CommitsLeft::of(rows.iter().filter(|row| work.contains(row.id))),
        others: CommitsLeft::of(
            (rows.iter()).filter(|row| rest(row) && !elsewhere.contains(row.id)),
        ),
    })
}

/// The address the commits of the repository of `git_dir` are made with.
pub(super) fn user_of(git_dir: &Path) -> String {
    read_in(git_dir, &["config", "user.email"])
        .map(|user| user.trim().to_string())
        .unwrap_or_default()
}

/// Commits listed with their parents.
pub(super) struct Graph<'a> {
    parents: HashMap<&'a str, Vec<&'a str>>,
    children: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> Graph<'a> {
    fn new(rows: &'a [Row<'a>]) -> Self {
        Self::of((rows.iter()).map(|row| (row.id, row.parents.split(' '))))
    }

    /// Of commits, each with its parents.
    pub(super) fn of<P: Iterator<Item = &'a str>>(
        listed: impl Iterator<Item = (&'a str, P)>,
    ) -> Self {
        let parents: HashMap<&str, Vec<&str>> = listed.map(|(id, of)| (id, of.collect())).collect();
        let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
        for (&id, of) in &parents {
            for parent in of {
                children.entry(parent).or_default().push(id);
            }
        }
        Self { parents, children }
    }

    /// Those listed of `from`, and the ones before them.
    pub(super) fn before<'b>(&self, from: impl Iterator<Item = &'b str>) -> HashSet<&'a str> {
        self.walk(from, &self.parents)
    }

    /// Those listed of `from`, and the ones after them.
    fn after<'b>(&self, from: impl Iterator<Item = &'b str>) -> HashSet<&'a str> {
        self.walk(from, &self.children)
    }

    fn walk<'b>(
        &self,
        from: impl Iterator<Item = &'b str>,
        to: &HashMap<&'a str, Vec<&'a str>>,
    ) -> HashSet<&'a str> {
        let listed = |id: &str| self.parents.get_key_value(id).map(|(&id, _)| id);
        let mut pending: Vec<&str> = from.filter_map(listed).collect();
        let mut found = HashSet::new();
        while let Some(id) = pending.pop() {
            if found.insert(id) {
                let next = to.get(id).into_iter().flatten();
                pending.extend(next.filter_map(|id| listed(id)));
            }
        }
        found
    }

    /// Those of `of` that no other of them comes after: a name at each keeps them all.
    pub(super) fn tips(&self, of: &[&str]) -> Vec<String> {
        let parents = of.iter().filter_map(|id| self.parents.get(id)).flatten();
        let before = self.before(parents.copied());
        (of.iter().filter(|id| !before.contains(*id)))
            .map(|id| id.to_string())
            .collect()
    }
}

#[cfg(test)]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
mod tests {
    use super::*;

    fn moves(steps: &[(&str, &str, &str)]) -> Moves {
        let log: String = (steps.iter())
            .map(|(from, to, how)| {
                let (from, to) = (from.repeat(40), to.repeat(40));
                format!("{from} {to} A <a@b> 1700000000 +0000\t{how}\n")
            })
            .collect();
        Moves::of_a_log(log.replace('#', &"a".repeat(40)).as_bytes())
    }

    /// (the commits left, those a rebase of something began from), by their first letter.
    fn left(steps: &[(&str, &str, &str)]) -> (String, String) {
        let was_of = |branch: &str, _: &str| (branch != "deleted").then_some(branch == "own");
        let left = moves(steps).left(0, &was_of);
        let first = |id: &String| id.chars().next().unwrap();
        let rebased = left.rebased.iter().map(|one| first(&one.from)).collect();
        let tips = left.tips.iter().chain(&left.unsaid);
        (tips.map(first).collect(), rebased)
    }

    #[test]
    fn worktree_remove__what_head_left_is_told_from_what_its_author_replaced() {
        let none = (String::new(), String::new());
        let tip = |id: &str| (id.to_string(), String::new());
        // `#`: the whole id of `a`.
        assert_eq!(
            left(&[("a", "b", "checkout: moving from # to main")]),
            tip("a")
        );
        assert_eq!(
            left(&[("a", "b", "checkout: moving from topic to main")]),
            none
        );
        for passed in [
            "commit: more",
            "commit (amend): better",
            "reset: moving to HEAD~1",
            "ctrlgit-undo reset soft: moving to HEAD~1",
            "rebase (abort): returning to refs/heads/topic",
            "am: a patch",
        ] {
            assert_eq!(left(&[("a", "b", passed)]), none, "{passed}");
        }
        for said in [
            "checkout: moving from aaaaaaa to main [ctrlgit-undo]",
            "checkout: moving from v1 to main [ctrlgit-undo]",
            "another-tool: moving from # to main",
            "another-tool",
            "",
        ] {
            assert_eq!(left(&[("a", "b", said)]), tip("a"), "{said}");
        }
        let undone = "checkout: moving from own to main [ctrlgit-undo]";
        assert_eq!(left(&[("a", "b", undone)]), none);
        // The word in a name is no abort; what one gives up may be a copy of the same second.
        let away = ("a", "b", "checkout: moving from # to main");
        let named = ("a", "b", "checkout: moving from # to abort-retry");
        assert_eq!(
            left(&[
                ("a", "b", "reset: moving to b"),
                ("b", "a", "reset: moving to #"),
                named
            ]),
            tip("a")
        );
        let gives_up = ("a", "b", "rebase (abort): returning to refs/heads/own");
        assert_eq!(
            left(&[away, ("b", "a", "rebase (pick): x"), gives_up]),
            tip("a")
        );
        // Left, taken up again, then replaced; replaced, then left all the same.
        let back = ("b", "a", "checkout: moving from main to #");
        let amend = ("a", "c", "commit (amend): better");
        assert_eq!(left(&[away, back, amend]), none);
        assert_eq!(
            left(&[amend, ("c", "a", "reset: moving to #"), away]),
            tip("a")
        );
    }

    #[test]
    fn worktree_remove__a_rebase_leaves_where_it_began_unless_it_was_of_it() {
        let start = ("a", "b", "rebase (start): checkout main");
        let pick = ("b", "c", "rebase (pick): one");
        let end = |branch: &str| format!("rebase (finish): returning to refs/heads/{branch}");
        let (own, other, deleted) = (end("own"), end("other"), end("deleted"));
        let none = (String::new(), String::new());
        let of_a = (String::new(), "a".to_string());
        assert_eq!(left(&[start, pick, ("c", "c", &own)]), none);
        let a = ("a".to_string(), String::new());
        assert_eq!(left(&[start, pick, ("c", "c", &other)]), a);
        // With no reflog of it, what the rebase made tells.
        assert_eq!(left(&[start, pick, ("c", "c", &deleted)]), of_a);
        // Of no branch: no end is written, and what it made tells.
        let steps = [start, pick, ("c", "d", "checkout: moving from x to y")];
        assert_eq!(left(&steps), of_a);
        let found = moves(&steps).left(0, &|_, _| None);
        assert_eq!(found.rebased[0].made, ["c".repeat(40)]);
        // Of a branch deleted since: the one checked out, or another.
        let on = |name: &str| format!("checkout: moving from x to {name}");
        let (own_then, not_then) = (on("deleted"), on("another"));
        assert_eq!(
            left(&[("b", "a", &own_then), start, pick, ("c", "c", &deleted)]),
            of_a
        );
        assert_eq!(
            left(&[("b", "a", &not_then), start, pick, ("c", "c", &deleted)]),
            a
        );
        // A copy made after it is none of its own.
        let steps = [start, pick, ("c", "d", "cherry-pick: one")];
        let found = moves(&steps).left(0, &|_, _| None);
        assert_eq!(found.rebased[0].made, ["c".repeat(40)]);
        let abort = ("c", "a", "rebase (abort): returning to #");
        assert_eq!(left(&[start, pick, abort]), none);
        let abort = ("c", "d", "rebase (abort): returning to refs/heads/other");
        assert_eq!(left(&[start, pick, abort]), a);
        // Of a branch with nothing to rebase, which is only checked out.
        assert_eq!(left(&[("a", "b", "rebase: checkout topic")]), a);
        let pulled = ("a", "b", "pull --rebase origin main (start): checkout x");
        assert_eq!(left(&[pulled]), of_a);
    }
}
